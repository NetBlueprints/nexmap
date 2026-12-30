//! Opening `.nexmap` files safely.
//!
//! A file is untrusted. It is limited in size, depth and count, upgraded, and
//! repaired as loose JSON before any typed object is made. Each object is read
//! on its own, so one that is beyond repair is left out instead of taking the
//! whole file with it. Every repair is counted and told to the person, because
//! the next save makes it permanent.

use std::{collections::HashSet, fmt, io, str::CharIndices};

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{
    Map, Value, json,
    ser::{CompactFormatter, Formatter, PrettyFormatter},
};

use crate::{
    upgrade::{fold_note, upgrade},
    *,
};

/// Files larger than this are refused. Embedded pictures make files large.
const MAX_BYTES: usize = 128 * 1024 * 1024;
/// Real files nest about ten deep. Kept under the parser's own limit of 128.
const MAX_DEPTH: usize = 100;
/// A design with 100,000 devices holds about two million values.
const MAX_VALUES: usize = 10_000_000;
/// Rack positions beyond ten times the tallest rack are damage, and code that
/// walks a rack unit by unit would stall on them.
const MAX_RU: i64 = 10 * Rack::MAX_UNITS as i64;

/// A file that opened.
#[derive(Clone, Debug, PartialEq)]
pub struct Loaded {
    pub document: Document,
    /// The older format the file was upgraded from, if it was.
    pub migrated_from: Option<u32>,
    /// The newer format of the file, if a later version wrote it and says that this one
    /// may open it. Saving keeps that format, and whatever is not understood here.
    pub newer: Option<u32>,
    /// Never foreign when it comes from [`load`].
    pub origin: Origin,
    /// What had to be changed to open it, such as "1 rack height was limited to
    /// 1000U". Empty for a sound file.
    pub repairs: Vec<String>,
    /// How many values the repairs cover.
    pub repair_count: usize,
}

impl Loaded {
    /// One sentence about the repairs, or `None` if there were none.
    pub fn summary(&self) -> Option<String> {
        const SHOWN: usize = 3;
        if self.repairs.is_empty() {
            return None;
        }
        let mut parts = self.repairs.iter().take(SHOWN).cloned().collect::<Vec<_>>();
        if self.repairs.len() > SHOWN {
            parts.push(format!("and {} more kinds of repair", self.repairs.len() - SHOWN));
        }
        let word = if self.repair_count == 1 { "repair" } else { "repairs" };
        Some(format!("Opened with {} {word}: {}.", self.repair_count, parts.join("; ")))
    }
}

/// Why a file did not open. Nothing has been changed when one of these returns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// Not readable as JSON at all.
    Corrupt,
    /// Written by a newer version. Opening it could lose what that version added.
    TooNew {
        schema: u64,
    },
    /// Readable, but not a NexMap document.
    NotNexMap,
    /// A project of the NexMap web app, which has projects of its own.
    FromWeb,
    /// Marked by an app this version does not know.
    FromElsewhere,
    /// An encrypted envelope. Ask for the password and decrypt it first.
    Protected,
    TooLarge,
    TooDeep,
    TooManyValues,
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Corrupt => f.write_str("This file is damaged and could not be read."),
            Self::TooNew { schema } => write!(
                f,
                "This file was made by a newer version of NexMap (format {schema}, this version reads up to {SCHEMA_VERSION}). Update NexMap to open it."
            ),
            Self::NotNexMap => f.write_str("This is not a NexMap document."),
            Self::FromWeb => f.write_str(
                "This project was made with the NexMap web app. Projects from the web app and from NexMap for the desktop do not work with each other. Open it in the web app.",
            ),
            Self::FromElsewhere => f.write_str(
                "This project was made with a different app, so NexMap for the desktop does not open it. Open it in the app it was made with.",
            ),
            Self::Protected => f.write_str("This file is protected by a password."),
            Self::TooLarge => {
                write!(f, "This file is larger than {} MB, which is the most NexMap opens.", MAX_BYTES >> 20)
            }
            Self::TooDeep => write!(
                f,
                "This file is nested more than {MAX_DEPTH} levels deep, which NexMap does not open."
            ),
            Self::TooManyValues => {
                write!(f, "This file holds more than {MAX_VALUES} values, which is the most NexMap opens.")
            }
        }
    }
}

impl std::error::Error for LoadError {}

/// Reads, upgrades and repairs a `.nexmap` file. One marked by another app is refused.
///
/// One without a mark may be from the web app too: see [`Origin::Unclear`] before
/// opening a file the person has not opened here before.
pub fn load(bytes: &[u8]) -> Result<Loaded, LoadError> {
    let loaded = load_any(bytes)?;
    match loaded.origin {
        Origin::Web => Err(LoadError::FromWeb),
        Origin::Elsewhere => Err(LoadError::FromElsewhere),
        Origin::Desktop | Origin::Unclear => Ok(loaded),
    }
}

/// [`load`], whatever app the text says it is from. Only for a caller that judges
/// [`Loaded::origin`] itself, or that wrote the text.
pub fn load_any(bytes: &[u8]) -> Result<Loaded, LoadError> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    if bytes.len() > MAX_BYTES {
        return Err(LoadError::TooLarge);
    }
    check_shape(bytes)?;

    let mut tally = Tally::default();
    let value = serde_json::from_slice(bytes).or_else(|_| {
        let (text, replaced) = rescue(&String::from_utf8_lossy(bytes));
        tally.values += replaced.max(1);
        serde_json::from_str(&text).map_err(|_| LoadError::Corrupt)
    })?;
    let Value::Object(mut root) = value else { return Err(LoadError::NotNexMap) };

    if root.get("format").and_then(Value::as_str) == Some("nexmap-protected") {
        return Err(LoadError::Protected);
    }
    let version = root
        .get("schemaVersion")
        .and_then(Value::as_f64)
        .filter(|v| v.fract() == 0. && *v >= 1.)
        .ok_or(LoadError::NotNexMap)?;
    if version > f64::from(SCHEMA_VERSION) {
        let least = root.get("minReader").and_then(Value::as_u64);
        let is_open_to_us = least.is_some_and(|n| (1..=u64::from(SCHEMA_VERSION)).contains(&n));
        if !is_open_to_us || version > f64::from(u32::MAX) {
            return Err(LoadError::TooNew { schema: version as u64 });
        }
    }
    // Without these there is nothing worth opening, and showing an empty drawing
    // would invite saving it over the file.
    let has = |name: &str, test: fn(&Value) -> bool| root.get(name).is_some_and(test);
    if !has("project", Value::is_object) || !has("devices", Value::is_array) || !has("links", Value::is_array)
    {
        return Err(LoadError::NotNexMap);
    }

    let version = version as u32;
    let origin = Origin::of_fields(&root);
    upgrade(&mut root, version);
    let document = read_document(&mut root, version, &mut tally);
    Ok(Loaded {
        document,
        origin,
        newer: (version > SCHEMA_VERSION).then_some(version),
        migrated_from: (version < PLAIN_VERSION).then_some(version),
        repair_count: tally.total(),
        repairs: tally.describe(),
    })
}

/// Writes a document as a `.nexmap` file, marked as made here and by this version.
///
/// Never returns text that [`load`] would refuse for its size or shape. A design
/// too large to be laid out for reading is written without the spaces, and one
/// that is too large even then is an error.
pub fn to_json(document: &Document) -> serde_json::Result<String> {
    to_json_within(document, MAX_BYTES)
}

/// The oldest format that has everything a design holds. It is written in that, so that
/// older versions go on opening what they can show, and a design without anything new stays
/// as it is.
fn format_of(document: &Document) -> u32 {
    let is_named = |needs: &[Need]| needs.iter().any(|n| n.named.is_some());
    let has_order = |s: &Service| {
        s.start_order.is_some()
            || s.priority.is_some()
            || s.runs_on_named.is_some()
            || s.workaround.is_some()
            || !(s.steps.is_empty() && s.not_needed.is_empty())
            || is_named(&s.needs)
    };
    let has_help = |d: &Device| d.workaround.is_some() || !d.steps.is_empty();
    if document.services.iter().any(has_order)
        || document.people.iter().any(|p| is_named(&p.needs))
        || document.devices.iter().any(has_help)
    {
        return 15;
    }
    if !document.floor_plans.is_empty() || !document.room_outlines.is_empty() || !document.spots.is_empty() {
        return 14;
    }
    let has_parts = |d: &Device| {
        !d.parts.is_empty()
            || d.redundancy.is_some()
            || d.interfaces.iter().any(|p| p.module.is_some() || p.part_id.is_some())
    };
    let has_more = |d: &Device| {
        d.hostname.is_some()
            || d.system.is_some()
            || !(d.hardware.is_empty() && d.pools.is_empty() && d.wifi.is_empty())
            || d.interfaces.iter().any(|p| !p.tagged_vlans.is_empty())
    };
    let is_reached = |s: &Service| {
        s.public_name.is_some()
            || s.reach.is_some()
            || s.through_id.is_some()
            || s.pool_id.is_some()
            || s.size.is_some()
    };
    let has_speeds = |l: &Link| l.poe.is_some() || l.speed_down.is_some() || l.speed_up.is_some();
    if document.devices.iter().any(has_more)
        || document.links.iter().any(has_speeds)
        || document.vlans.iter().any(|v| v.may_reach.is_some())
        || document.subnets.iter().any(|s| s.may_reach.is_some())
        || document.services.iter().any(is_reached)
    {
        13
    } else if !document.services.is_empty()
        || !document.people.is_empty()
        || !document.plugs.is_empty()
        || document.devices.iter().any(|d| d.battery_wh.is_some())
    {
        12
    } else if document.project.logo.is_some() {
        11
    } else if !document.port_layouts.is_empty()
        || !document.join_choices.is_empty()
        || document.links.iter().any(|l| l.as_is.is_some())
        || document.rack_cables.iter().any(|c| c.kind.is_some() || c.as_is.is_some())
        || document.devices.iter().any(has_parts)
    {
        10
    } else if document.racks.iter().any(|r| r.floor_mm.is_some())
        || document.locations.iter().any(|l| l.color.is_some())
    {
        9
    } else {
        PLAIN_VERSION
    }
}

fn to_json_within(document: &Document, limit: usize) -> serde_json::Result<String> {
    let kept = document.assets_to_save().map(|assets| Document { assets, ..document.clone() });
    let document = kept.as_ref().unwrap_or(document);
    let mut plain = None;
    let format = if document.schema_version == SCHEMA_VERSION { format_of(document) } else { SCHEMA_VERSION };
    if format < SCHEMA_VERSION {
        let min_reader = Some(MIN_READER).filter(|least| *least < format);
        plain = Some(Document { schema_version: format, min_reader, ..document.clone() });
    }
    let document = plain.as_ref().unwrap_or(document);
    let bytes = match write(document, PrettyFormatter::new(), limit) {
        Err(e) if e.is_io() => write(document, CompactFormatter, limit)
            .map_err(|e| if e.is_io() { refuse(format!("is larger than {} MB", limit >> 20)) } else { e })?,
        written => written?,
    };
    check_shape(&bytes).map_err(|e| {
        refuse(match e {
            LoadError::TooDeep => format!("is nested more than {MAX_DEPTH} levels deep"),
            _ => format!("holds more than {MAX_VALUES} values"),
        })
    })?;
    String::from_utf8(bytes).map_err(serde::ser::Error::custom)
}

fn refuse(why: String) -> serde_json::Error {
    serde::ser::Error::custom(format!(
        "This design {why}, so NexMap could not open it again. It was not written. Take out some pictures or notes, or undo the last change."
    ))
}

fn write<F: Formatter>(document: &Document, layout: F, limit: usize) -> serde_json::Result<Vec<u8>> {
    let mut out = Bounded { bytes: Vec::new(), limit };
    document.serialize(&mut serde_json::Serializer::with_formatter(&mut out, PlainNumbers(layout)))?;
    Ok(out.bytes)
}

/// Stops at a limit, so that a small file made to grow cannot fill the memory.
struct Bounded {
    bytes: Vec<u8>,
    limit: usize,
}

impl io::Write for Bounded {
    fn write(&mut self, more: &[u8]) -> io::Result<usize> {
        if self.bytes.len() + more.len() > self.limit {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.bytes.extend_from_slice(more);
        Ok(more.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// JSON that writes `120`, not `120.0`, like JavaScript.
struct PlainNumbers<F>(F);

macro_rules! delegate {
    ($($name:ident($($arg:ident: $ty:ty)?)),* $(,)?) => {$(
        fn $name<W: ?Sized + io::Write>(&mut self, writer: &mut W $(, $arg: $ty)?) -> io::Result<()> {
            self.0.$name(writer $(, $arg)?)
        }
    )*};
}

impl<F: Formatter> Formatter for PlainNumbers<F> {
    delegate!(
        begin_array(),
        end_array(),
        begin_array_value(first: bool),
        end_array_value(),
        begin_object(),
        end_object(),
        begin_object_key(first: bool),
        begin_object_value(),
        end_object_value(),
    );

    fn write_f64<W: ?Sized + io::Write>(&mut self, writer: &mut W, value: f64) -> io::Result<()> {
        // Beyond 2^53 neighbouring integers are not exact, so keep the float form.
        if value.fract() == 0. && value.abs() < 9e15 {
            write!(writer, "{}", value as i64)
        } else {
            self.0.write_f64(writer, value)
        }
    }
}

/// Limits nesting and count before the parser allocates anything.
fn check_shape(bytes: &[u8]) -> Result<(), LoadError> {
    let (mut depth, mut values, mut in_string, mut escaped) = (0usize, 0usize, false, false);
    for byte in bytes {
        if in_string {
            match byte {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'[' | b'{' => {
                depth += 1;
                values += 1;
                if depth > MAX_DEPTH {
                    return Err(LoadError::TooDeep);
                }
            }
            b']' | b'}' => depth = depth.saturating_sub(1),
            b',' => values += 1,
            _ => {}
        }
        if values > MAX_VALUES {
            return Err(LoadError::TooManyValues);
        }
    }
    Ok(())
}

/// Fixes the two things JavaScript accepts and our parser refuses: half of an
/// emoji (a name cut short by an older version) and numbers too large to hold.
/// Returns how many it replaced.
fn rescue(text: &str) -> (String, usize) {
    let mut out = String::with_capacity(text.len());
    let mut replaced = 0;
    let mut chars = text.char_indices();
    let mut in_string = false;
    while let Some((at, c)) = chars.next() {
        match c {
            '"' => in_string = !in_string,
            '\\' if in_string => {
                let Some((_, next)) = chars.next() else { break };
                if next != 'u' {
                    out.extend([c, next]);
                    continue;
                }
                let unit = unicode_escape(text, at);
                let paired = matches!(unit, Some(0xD800..=0xDBFF))
                    && matches!(unicode_escape(text, at + 6), Some(0xDC00..=0xDFFF));
                let length = if paired { 12 } else { 6 };
                if !paired && matches!(unit, Some(0xD800..=0xDFFF)) {
                    out.push('\u{FFFD}');
                    replaced += 1;
                } else if unit.is_some() {
                    out.push_str(&text[at..at + length]);
                } else {
                    // Not an escape at all; the parser will refuse it.
                    out.push_str("\\u");
                    continue;
                }
                skip_to(&mut chars, at + length);
                continue;
            }
            '-' | '0'..='9' if !in_string => {
                let rest = &text[at..];
                let end = rest
                    .find(|c: char| !matches!(c, '0'..='9' | '+' | '-' | '.' | 'e' | 'E'))
                    .unwrap_or(rest.len());
                let token = &rest[..end];
                if token.parse::<f64>().is_ok_and(f64::is_infinite) {
                    out.push_str("null");
                    replaced += 1;
                } else {
                    out.push_str(token);
                }
                skip_to(&mut chars, at + end);
                continue;
            }
            _ => {}
        }
        out.push(c);
    }
    (out, replaced)
}

/// The code unit of a `\uXXXX` escape starting at `at`.
fn unicode_escape(text: &str, at: usize) -> Option<u32> {
    let digits = text.get(at..at + 6)?.strip_prefix("\\u")?;
    digits.bytes().all(|b| b.is_ascii_hexdigit()).then(|| u32::from_str_radix(digits, 16).ok())?
}

fn skip_to(chars: &mut CharIndices<'_>, end: usize) {
    while chars.offset() < end && chars.next().is_some() {}
}

/// Counts repairs by kind, to report them in words.
#[derive(Default)]
struct Tally {
    remote_images: usize,
    unusable_images: usize,
    rack_heights: usize,
    geometry: usize,
    colours: usize,
    values: usize,
    new_ids: usize,
    unread_lists: usize,
    /// Things that were on floor plans more than once.
    twice: usize,
    /// Objects left out, by the words for one and for many.
    dropped: Vec<(&'static str, &'static str, usize)>,
}

impl Tally {
    fn drop(&mut self, (one, many): (&'static str, &'static str)) {
        match self.dropped.iter_mut().find(|(name, ..)| *name == one) {
            Some((.., count)) => *count += 1,
            None => self.dropped.push((one, many, 1)),
        }
    }

    fn total(&self) -> usize {
        self.remote_images
            + self.unusable_images
            + self.rack_heights
            + self.geometry
            + self.colours
            + self.values
            + self.new_ids
            + self.unread_lists
            + self.twice
            + self.dropped.iter().map(|(.., count)| count).sum::<usize>()
    }

    fn describe(&self) -> Vec<String> {
        let limit = Rack::MAX_UNITS;
        let kinds: [(usize, &str, &str); 9] = [
            (
                self.remote_images,
                "image linked to an outside address was removed",
                "images linked to an outside address were removed",
            ),
            (
                self.unusable_images,
                "image that was not stored in the file was removed",
                "images that were not stored in the file were removed",
            ),
            (
                self.rack_heights,
                &format!("rack height was limited to {limit}U"),
                &format!("rack heights were limited to {limit}U"),
            ),
            (
                self.geometry,
                "position or size was out of range and was limited",
                "positions or sizes were out of range and were limited",
            ),
            (
                self.colours,
                "colour could not be used and was reset",
                "colours could not be used and were reset",
            ),
            (
                self.values,
                "setting could not be read and was reset",
                "settings could not be read and were reset",
            ),
            (
                self.new_ids,
                "object without an id of its own was given a new one",
                "objects without an id of their own were given new ones",
            ),
            (
                self.unread_lists,
                "part of the file could not be read and was left out",
                "parts of the file could not be read and were left out",
            ),
            (
                self.twice,
                "thing was on the floor plans twice and stays where it was first",
                "things were on the floor plans twice and stay where they were first",
            ),
        ];
        let dropped = self.dropped.iter().map(|(one, many, count)| match count {
            1 => format!("1 {one} could not be read and was left out"),
            _ => format!("{count} {many} could not be read and were left out"),
        });
        kinds
            .into_iter()
            .filter(|(count, ..)| *count > 0)
            .map(|(count, one, many)| format!("{count} {}", if count == 1 { one } else { many }))
            .chain(dropped)
            .collect()
    }
}

type Fields = Map<String, Value>;

/// Units that a device is high at most. What stands beside the units can be as high as the rack.
const MAX_SPAN: i64 = Device::MAX_UNITS as i64;

/// What a field must hold, and what to do when it does not.
#[derive(Clone, Copy)]
enum Rule {
    /// Optional text.
    Text,
    /// Optional id of another object. Blank means none.
    Reference,
    TextOr(&'static str),
    Number(f64, f64),
    NumberOr(f64),
    /// A position or size: required, and limited to the drawing area.
    Geometry(f64),
    Integer(i64, i64),
    IntegerOr(i64),
    /// How many units high something is, and at most.
    Units(i64),
    Flag,
    FlagOr(bool),
    Colour,
    ColourOr(&'static str),
}
use Rule::*;

const ANY: Rule = Number(f64::MIN, f64::MAX);

const LAYER: &[(&str, Rule)] =
    &[("name", TextOr("")), ("visible", FlagOr(true)), ("locked", FlagOr(false)), ("order", ANY)];

const DEVICE: &[(&str, Rule)] = &[
    ("type", TextOr("generic")),
    ("name", TextOr("")),
    ("x", Geometry(0.)),
    ("y", Geometry(0.)),
    ("width", Geometry(DEVICE_WIDTH)),
    ("height", Geometry(DEVICE_HEIGHT)),
    ("layerId", Reference),
    ("vendor", Text),
    ("model", Text),
    ("role", Text),
    ("location", Text),
    ("locationId", Reference),
    ("managementIp", Text),
    ("notes", Text),
    ("descriptionHtml", Text),
    ("iconScale", ANY),
    ("labelHeight", ANY),
    ("fill", Colour),
    ("rackId", Reference),
    ("ru", Integer(-MAX_RU, MAX_RU)),
    ("ruSpan", Units(Rack::MAX_UNITS as i64)),
    ("mount", Text),
    ("side", Text),
    ("bay", Text),
    ("watts", ANY),
    ("weightKg", ANY),
    ("depthMm", ANY),
    ("rackAccessory", Text),
    ("topologyRole", Text),
    ("priceUsd", ANY),
    ("airflow", Text),
    ("powerFeed", Text),
    ("ratedAmps", ANY),
    ("ratedVolts", ANY),
    ("ratedPhases", Integer(0, u8::MAX as i64)),
    ("ratedWatts", ANY),
    ("batteryWh", ANY),
    ("status", Text),
    ("serial", Text),
    ("assetTag", Text),
    ("owner", Text),
    ("warrantyExpiry", Text),
    ("locked", Flag),
    ("z", ANY),
    ("groupId", Reference),
    ("redundancy", Text),
    ("hostname", Text),
    ("system", Text),
    ("workaround", Text),
];

const HARDWARE: &[(&str, Rule)] = &[
    ("kind", TextOr("other")),
    ("name", TextOr("")),
    ("count", Integer(1, u32::MAX as i64)),
    ("size", Text),
    ("notes", Text),
];
const POOL: &[(&str, Rule)] = &[("name", TextOr("")), ("layout", Text), ("size", Text), ("notes", Text)];
const WIFI: &[(&str, Rule)] =
    &[("name", TextOr("")), ("vlan", Integer(i64::MIN, i64::MAX)), ("guests", Flag), ("notes", Text)];
const MAY_REACH: &[(&str, Rule)] = &[("toId", Reference), ("only", Text)];

const PART: &[(&str, Rule)] = &[
    ("kind", TextOr("ports")),
    ("name", Text),
    ("side", Text),
    ("x", Number(0., 10_000.)),
    ("y", Number(0., 100_000.)),
    ("rows", Integer(1, 64)),
    ("pattern", Text),
    ("watts", ANY),
    ("feed", Text),
    ("empty", Flag),
    ("hotSwap", Flag),
];

const PORT_LAYOUT: &[(&str, Rule)] =
    &[("name", TextOr("")), ("type", TextOr("generic")), ("ruSpan", Units(MAX_SPAN)), ("redundancy", Text)];

const INTERFACE: &[(&str, Rule)] = &[
    ("name", TextOr("")),
    ("kind", Text),
    ("speed", Text),
    ("vlan", Integer(0, u16::MAX as i64)),
    ("side", Text),
    ("throughTo", Reference),
    ("ip", Text),
    ("notes", Text),
    ("module", Text),
    ("partId", Reference),
];

const LINK: &[(&str, Rule)] = &[
    ("name", Text),
    ("sourceId", Reference),
    ("targetId", Reference),
    ("sourceIfaceId", Reference),
    ("targetIfaceId", Reference),
    ("sourceInterface", Text),
    ("targetInterface", Text),
    ("linkType", Text),
    ("bandwidth", Text),
    ("mode", Text),
    ("inferred", Flag),
    ("layerId", Reference),
    ("arrow", Text),
    ("style", Text),
    ("color", Colour),
    ("width", ANY),
    ("routing", Text),
    ("splitVlans", Flag),
    ("labelAt", Number(0., 1.)),
    ("vlan", Text),
    ("nativeVlan", Text),
    ("lacp", Text),
    ("circuitId", Text),
    ("poe", Flag),
    ("speedDown", Text),
    ("speedUp", Text),
    ("asIs", Flag),
];

const OBJECT: &[(&str, Rule)] = &[
    ("x", Geometry(0.)),
    ("y", Geometry(0.)),
    ("width", Geometry(100.)),
    ("height", Geometry(40.)),
    ("layerId", Reference),
    ("z", ANY),
    ("locked", Flag),
    ("groupId", Reference),
];
const TEXT: &[(&str, Rule)] =
    &[("fontSize", ANY), ("color", Colour), ("rackScope", Reference), ("role", Text)];
const SHAPE: &[(&str, Rule)] =
    &[("shape", TextOr("rect")), ("label", Text), ("fill", Colour), ("stroke", Colour)];
const IMAGE: &[(&str, Rule)] = &[("opacity", Number(0., 1.))];

const VLAN: &[(&str, Rule)] =
    &[("vlanId", IntegerOr(0)), ("name", TextOr("")), ("color", Colour), ("zone", Text), ("notes", Text)];

const SUBNET: &[(&str, Rule)] = &[
    ("cidr", TextOr("")),
    ("name", Text),
    ("gateway", Text),
    ("vlanId", Integer(i64::MIN, i64::MAX)),
    ("zone", Text),
    ("notes", Text),
];

const RACK: &[(&str, Rule)] = &[
    ("name", TextOr("")),
    ("ruHeight", IntegerOr(42)),
    ("site", Text),
    ("locationId", Reference),
    ("notes", Text),
    ("postType", Text),
    ("widthIn", ANY),
    ("presetId", Text),
    ("maxWatts", ANY),
    ("maxWeightKg", ANY),
    ("depthMm", ANY),
    ("floorMm", ANY),
    ("order", ANY),
    ("hideFaceplateText", Flag),
];

const CABLE: &[(&str, Rule)] = &[
    ("color", ColourOr("#64748b")),
    ("label", Text),
    ("lengthFt", ANY),
    ("estimatedFt", ANY),
    ("givenFt", ANY),
    ("kind", Text),
    ("asIs", Flag),
];
const PORT: &[(&str, Rule)] = &[("deviceId", TextOr("")), ("ifaceId", TextOr(""))];
const LOCATION: &[(&str, Rule)] = &[
    ("name", TextOr("")),
    ("kind", TextOr("site")),
    ("parentId", Reference),
    ("code", Text),
    ("notes", Text),
    ("color", Colour),
];
const VIEW: &[(&str, Rule)] = &[("name", TextOr("")), ("projection", Text)];
const SERVICE: &[(&str, Rule)] = &[
    ("name", TextOr("")),
    ("kind", Text),
    ("group", Text),
    ("pictureId", Reference),
    ("deviceId", Reference),
    ("address", Text),
    ("publicName", Text),
    ("reach", Text),
    ("throughId", Reference),
    ("poolId", Reference),
    ("size", Text),
    ("network", Text),
    ("subnetId", Reference),
    ("data", Text),
    ("backup", Text),
    ("start", Text),
    ("workaround", Text),
    ("startOrder", Text),
    ("priority", Text),
    ("runsOnNamed", Text),
    ("notes", Text),
    ("version", Text),
    ("image", Text),
    ("project", Text),
    ("container", Text),
    ("status", Text),
    ("order", ANY),
];
const NEED: &[(&str, Rule)] = &[
    ("atLeast", Integer(1, u32::MAX as i64)),
    ("optional", Flag),
    ("role", Text),
    ("notes", Text),
    ("named", Text),
    ("suggested", Flag),
];
const SERVICE_PORT: &[(&str, Rule)] = &[("protocol", Text), ("name", Text), ("suggested", Flag)];
const PERSON: &[(&str, Rule)] = &[
    ("name", TextOr("")),
    ("kind", TextOr("person")),
    ("size", Integer(0, u32::MAX as i64)),
    ("role", Text),
    ("contact", Text),
    ("locationId", Reference),
    ("notes", Text),
    ("order", ANY),
];
const PLUG: &[(&str, Rule)] = &[
    ("deviceId", Reference),
    ("intoId", Reference),
    ("outletId", Reference),
    ("supplyId", Reference),
    ("name", Text),
];
const FLOOR_PLAN: &[(&str, Rule)] = &[
    ("locationId", Reference),
    ("width", Geometry(1000.)),
    ("height", Geometry(1000.)),
    ("metresPerUnit", ANY),
    ("north", ANY),
    ("order", ANY),
];
const PLAN_PICTURE: &[(&str, Rule)] = &[
    ("pictureId", Reference),
    ("x", Geometry(0.)),
    ("y", Geometry(0.)),
    ("scale", NumberOr(1.)),
    ("turn", ANY),
    ("strength", ANY),
    ("unsure", Flag),
];
const ROOM_OUTLINE: &[(&str, Rule)] = &[("floorPlanId", Reference), ("locationId", Reference)];
const SPOT: &[(&str, Rule)] =
    &[("floorPlanId", Reference), ("x", Geometry(0.)), ("y", Geometry(0.)), ("turn", ANY)];
const RULE: &[(&str, Rule)] =
    &[("toRole", TextOr("")), ("min", NumberOr(1.)), ("subnet", Text), ("pattern", Text)];
/// Which pictures they name is not looked at here: one that is not there is not shown.
const LOGO: &[(&str, Rule)] = &[("light", Reference), ("dark", Reference), ("organisation", Text)];
const PROJECT: &[(&str, Rule)] = &[
    ("name", TextOr("Untitled")),
    ("createdAt", Text),
    ("updatedAt", Text),
    ("description", TextOr("")),
    ("units", TextOr("px")),
];

/// All the tables above, by what they are of.
const TABLES: &[(&str, &[(&str, Rule)])] = &[
    ("layers", LAYER),
    ("devices", DEVICE),
    ("devices/hardware", HARDWARE),
    ("devices/pools", POOL),
    ("devices/wifi", WIFI),
    ("mayReach", MAY_REACH),
    ("devices/parts", PART),
    ("portLayouts", PORT_LAYOUT),
    ("devices/interfaces", INTERFACE),
    ("links", LINK),
    ("objects", OBJECT),
    ("objects/text", TEXT),
    ("objects/shape", SHAPE),
    ("objects/image", IMAGE),
    ("vlans", VLAN),
    ("subnets", SUBNET),
    ("racks", RACK),
    ("rackCables", CABLE),
    ("rackCables/end", PORT),
    ("locations", LOCATION),
    ("views", VIEW),
    ("services", SERVICE),
    ("services/needs", NEED),
    ("services/ports", SERVICE_PORT),
    ("people", PERSON),
    ("plugs", PLUG),
    ("customRules", RULE),
    ("floorPlans", FLOOR_PLAN),
    ("floorPlans/picture", PLAN_PICTURE),
    ("roomOutlines", ROOM_OUTLINE),
    ("spots", SPOT),
    ("logo", LOGO),
    ("project", PROJECT),
];

/// Whether a field names another object, and so holds no words of a person.
pub(crate) fn is_reference(name: &str) -> bool {
    matches!(name, "id" | "deviceId" | "ifaceId" | "hiddenLayers" | "keepers" | "teams")
        || TABLES.iter().flat_map(|t| t.1).any(|(own, rule)| *own == name && matches!(rule, Reference))
}

/// Every field that holds text, by the table it is in. For tests that must not miss one.
#[doc(hidden)]
pub fn text_fields() -> Vec<(&'static str, &'static str)> {
    let all = TABLES.iter().flat_map(|(table, rules)| rules.iter().map(move |r| (*table, r)));
    all.filter(|(_, (_, rule))| matches!(rule, Text | TextOr(_))).map(|(t, (name, _))| (t, *name)).collect()
}

fn apply(fields: &mut Fields, rules: &[(&str, Rule)], tally: &mut Tally) {
    for (name, rule) in rules {
        apply_one(fields, name, *rule, tally);
    }
}

fn apply_one(fields: &mut Fields, name: &str, rule: Rule, tally: &mut Tally) {
    let old = fields.get(name).filter(|v| !v.is_null());
    let given = old.is_some();
    // The value to store, or `None` to leave the field out.
    let new: Option<Value> = match rule {
        Units(most) => {
            if old.and_then(finite).is_some_and(|n| n > most as f64) {
                tally.geometry += 1;
                fields.insert(name.into(), most.into());
                return;
            }
            return apply_one(fields, name, Integer(-MAX_RU, most), tally);
        }
        Text | Reference | TextOr(_) => match old {
            Some(Value::String(text)) if text.is_empty() && matches!(rule, Reference) => {
                fields.shift_remove(name);
                return;
            }
            Some(Value::String(_)) => return,
            Some(Value::Number(n)) => Some(n.to_string().into()),
            _ => match rule {
                TextOr(default) => Some(default.into()),
                _ => None,
            },
        },
        Number(..) | NumberOr(_) | Geometry(_) => {
            let (low, high) = match rule {
                Number(low, high) => (low, high),
                Geometry(_) => (-MAX_COORD, MAX_COORD),
                _ => (f64::MIN, f64::MAX),
            };
            let read = old.and_then(finite);
            let kept = read.map(|n| n.clamp(low, high));
            if read == kept && old.is_some_and(Value::is_number) {
                return;
            }
            if matches!(rule, Geometry(_)) && kept.is_some() {
                tally.geometry += 1;
                fields.insert(name.into(), json!(kept));
                return;
            }
            let default = match rule {
                NumberOr(default) => Some(default),
                Geometry(default) => {
                    // A missing position is damage too, unlike a missing option.
                    tally.values += usize::from(!given);
                    Some(default)
                }
                _ => None,
            };
            kept.or(default).map(|n| json!(n))
        }
        Integer(..) | IntegerOr(_) => {
            let (low, high) = if let Integer(low, high) = rule { (low, high) } else { (i64::MIN, i64::MAX) };
            if old.and_then(Value::as_i64).is_some_and(|n| (low..=high).contains(&n)) {
                return;
            }
            let read = old.and_then(finite);
            // `as` saturates, and `finite` has ruled out NaN.
            let kept = read.map(|n| (n.round() as i64).clamp(low, high));
            // 42.0 is 42 written differently, not damage.
            if let (Some(read), Some(kept)) = (read, kept)
                && read == kept as f64
                && old.is_some_and(Value::is_number)
            {
                fields.insert(name.into(), kept.into());
                return;
            }
            let default = if let IntegerOr(default) = rule {
                tally.values += usize::from(!given);
                Some(default)
            } else {
                None
            };
            kept.or(default).map(Value::from)
        }
        Flag | FlagOr(_) => match old {
            Some(Value::Bool(_)) => return,
            _ => match rule {
                FlagOr(default) => Some(default.into()),
                _ => None,
            },
        },
        Colour | ColourOr(_) => {
            if old.and_then(Value::as_str).is_some_and(is_safe_colour) {
                return;
            }
            tally.colours += usize::from(given);
            match rule {
                ColourOr(default) => {
                    fields.insert(name.into(), default.into());
                }
                _ => {
                    fields.shift_remove(name);
                }
            }
            return;
        }
    };
    tally.values += usize::from(given);
    match new {
        Some(value) => {
            fields.insert(name.into(), value);
        }
        None => {
            fields.shift_remove(name);
        }
    }
}

/// A finite number, also from text such as `"2"`.
fn finite(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
    .filter(|n: &f64| n.is_finite())
}

/// Whether text is a plain colour. Above all, not `url(…)`: in an exported
/// picture that would make the reader's program fetch something.
pub fn is_safe_colour(text: &str) -> bool {
    let text = text.trim();
    let word = |s: &str, extra: &[char], max: usize| {
        (1..=max).contains(&s.chars().count())
            && s.chars().all(|c| c.is_ascii_alphanumeric() || extra.contains(&c))
    };
    if let Some(hex) = text.strip_prefix('#') {
        return (3..=8).contains(&hex.len()) && hex.bytes().all(|b| b.is_ascii_hexdigit());
    }
    if let Some((name, inside)) = text.strip_suffix(')').and_then(|t| t.split_once('(')) {
        return match name.to_ascii_lowercase().as_str() {
            "rgb" | "rgba" | "hsl" | "hsla" => word(inside, &['-', '+', '.', ',', '%', ' ', '/'], 64),
            "var" => inside.strip_prefix("--").is_some_and(|token| word(token, &['-', '_'], 64)),
            _ => false,
        };
    }
    (1..=32).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_alphabetic())
}

/// Whether an unusable picture address points outside the file.
fn is_remote(href: &str) -> bool {
    let href = href.trim_start();
    let rest = match href.split_once(':') {
        Some((scheme, rest)) if scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c)) => {
            rest
        }
        _ => href,
    };
    rest.starts_with("//")
}

/// Gives every object an id of its own.
fn fix_id(fields: &mut Fields, seen: &mut HashSet<String>, tally: &mut Tally) {
    if let Some(Value::Number(n)) = fields.get("id") {
        let id = n.to_string();
        fields.insert("id".into(), id.into());
        tally.values += 1;
    }
    let sound = fields.get("id").and_then(Value::as_str).filter(|id| !id.is_empty());
    match sound {
        Some(id) if seen.insert(id.to_owned()) => {}
        _ => {
            fields.insert("id".into(), Id::new().as_str().into());
            tally.new_ids += 1;
        }
    }
}

/// Reads one collection. `fix` finishes an entry off; returning false leaves the
/// entry out without counting it here.
fn read_list<T: Entity + DeserializeOwned>(
    root: &mut Fields,
    name: &str,
    words: (&'static str, &'static str),
    rules: &[(&str, Rule)],
    tally: &mut Tally,
    mut fix: impl FnMut(&mut Fields, &mut Tally) -> bool,
) -> Entities<T> {
    let mut seen = HashSet::new();
    let mut entities = Entities::new();
    for value in take_list(root, name, tally) {
        let Value::Object(mut fields) = value else {
            tally.drop(words);
            continue;
        };
        apply(&mut fields, rules, tally);
        if !fix(&mut fields, tally) {
            continue;
        }
        // Last, so an entry that is left out does not claim its id.
        fix_id(&mut fields, &mut seen, tally);
        match serde_json::from_value(Value::Object(fields)) {
            Ok(entity) => {
                entities.insert(entity);
            }
            Err(_) => tally.drop(words),
        }
    }
    entities
}

fn take_list(root: &mut Fields, name: &str, tally: &mut Tally) -> Vec<Value> {
    match root.shift_remove(name) {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(list)) => list,
        Some(_) => {
            tally.unread_lists += 1;
            Vec::new()
        }
    }
}

/// Declared rule ids.
fn take_words(root: &mut Fields, name: &str, tally: &mut Tally) -> Vec<String> {
    let mut words = Vec::new();
    for value in take_list(root, name, tally) {
        match value {
            Value::String(word) => words.push(word),
            _ => tally.values += 1,
        }
    }
    words
}

fn read_document(root: &mut Fields, version: u32, tally: &mut Tally) -> Document {
    let keep = |_: &mut Fields, _: &mut Tally| true;
    let mut next_order = 0;
    let mut layers: Entities<Layer> =
        read_list(root, "layers", ("layer", "layers"), LAYER, tally, |layer, _| {
            layer.entry("order").or_insert(next_order.into());
            next_order += 1;
            true
        });
    if layers.is_empty() {
        layers.insert(Layer::new("Default", 0.));
        tally.values += 1;
    }
    let first_layer = layers.at(0).map(|l| l.id.to_string()).unwrap_or_default();
    let on_a_layer = |fields: &mut Fields| {
        fields.entry("layerId").or_insert_with(|| first_layer.as_str().into());
    };

    let devices = read_list(root, "devices", ("device", "devices"), DEVICE, tally, |device, tally| {
        on_a_layer(device);
        fix_device(device, tally);
        true
    });
    let links = read_list(root, "links", ("link", "links"), LINK, tally, |link, tally| {
        on_a_layer(link);
        if !link.contains_key("sourceId") || !link.contains_key("targetId") {
            tally.drop(("link", "links"));
            return false;
        }
        link.insert("kind".into(), "link".into());
        fix_waypoints(link, tally);
        true
    });
    let objects: Entities<CanvasObject> =
        read_list(root, "objects", ("note or shape", "notes or shapes"), OBJECT, tally, |object, tally| {
            on_a_layer(object);
            fix_object(object, tally)
        });

    let (schema_version, min_reader) = match version > SCHEMA_VERSION {
        // Written back as it was, so that the later version does not upgrade it again.
        true => (version, root.get("minReader").and_then(Value::as_u64).map(|n| n as u32)),
        false => (SCHEMA_VERSION, min_reader()),
    };
    // These say what wrote the file, and the next to write it is this version.
    for name in ["schemaVersion", "minReader", "madeWith", "appVersion"] {
        root.shift_remove(name);
    }
    Document {
        schema_version,
        min_reader,
        made_with: MadeHere,
        app_version: APP_VERSION.to_owned(),
        project: read_project(root, tally),
        layers,
        devices,
        links,
        objects,
        vlans: read_list(root, "vlans", ("VLAN", "VLANs"), VLAN, tally, fix_reach),
        subnets: read_list(root, "subnets", ("subnet", "subnets"), SUBNET, tally, fix_reach),
        racks: read_list(root, "racks", ("rack", "racks"), RACK, tally, |rack, tally| {
            let height = rack.get("ruHeight").and_then(Value::as_i64).unwrap_or(1);
            let limited = height.clamp(1, Rack::MAX_UNITS.into());
            if limited < height {
                tally.rack_heights += 1;
            } else if limited > height {
                tally.values += 1;
            }
            rack.insert("ruHeight".into(), limited.into());
            true
        }),
        rack_cables: read_list(root, "rackCables", ("cable", "cables"), CABLE, tally, |cable, tally| {
            for end in ["aEnd", "bEnd"] {
                match cable.get_mut(end) {
                    Some(Value::Object(port)) => apply(port, PORT, tally),
                    _ => {
                        tally.drop(("cable", "cables"));
                        return false;
                    }
                }
            }
            true
        }),
        locations: read_list(root, "locations", ("location", "locations"), LOCATION, tally, keep),
        views: read_list(root, "views", ("view", "views"), VIEW, tally, |view, tally| {
            fix_view(view, tally);
            true
        }),
        invariants: take_words(root, "invariants", tally),
        custom_rules: read_list(root, "customRules", ("rule", "rules"), RULE, tally, |rule, tally| {
            let sound = ["kind", "fromRole"].iter().all(|f| rule.get(*f).is_some_and(Value::is_string));
            if !sound {
                tally.drop(("rule", "rules"));
            }
            sound
        }),
        enforced_rules: root.contains_key("enforcedRules").then(|| take_words(root, "enforcedRules", tally)),
        port_layouts: read_list(
            root,
            "portLayouts",
            ("port layout", "port layouts"),
            PORT_LAYOUT,
            tally,
            |layout, tally| {
                fix_ports(layout, tally);
                true
            },
        ),
        join_choices: take_choices(root, tally),
        services: read_list(root, "services", ("service", "services"), SERVICE, tally, |service, tally| {
            for list in ["runsOn", "dataOn", "backupTo"] {
                fix_targets(service, list, tally);
            }
            for list in ["keepers", "suggested", "notNeeded"] {
                fix_words(service, list, tally);
            }
            fix_steps(service, tally);
            fix_needs(service, tally);
            fix_service_ports(service, tally);
            true
        }),
        people: read_list(root, "people", ("person", "people"), PERSON, tally, |person, tally| {
            for list in ["devices", "teams"] {
                fix_words(person, list, tally);
            }
            fix_needs(person, tally);
            true
        }),
        plugs: read_list(root, "plugs", ("plug", "plugs"), PLUG, tally, |plug, tally| {
            let sound = plug.contains_key("deviceId");
            if !sound {
                tally.drop(("plug", "plugs"));
            }
            sound
        }),
        floor_plans: read_list(
            root,
            "floorPlans",
            ("floor plan", "floor plans"),
            FLOOR_PLAN,
            tally,
            |plan, tally| {
                fix_floor_plan(plan, tally);
                true
            },
        ),
        room_outlines: read_list(
            root,
            "roomOutlines",
            ("outline of a room", "outlines of rooms"),
            ROOM_OUTLINE,
            tally,
            |outline, tally| {
                let sound = fix_corners(outline, tally) && outline.contains_key("floorPlanId");
                if !sound {
                    tally.drop(("outline of a room", "outlines of rooms"));
                }
                sound
            },
        ),
        spots: {
            let mut placed = HashSet::new();
            read_list(
                root,
                "spots",
                ("place on a floor plan", "places on floor plans"),
                SPOT,
                tally,
                |spot, tally| {
                    let what = spot.get("what");
                    let word =
                        |name: &str| what?.get(name)?.as_str().filter(|t| !t.is_empty()).map(str::to_owned);
                    let (Some(thing), true) =
                        (word("kind").zip(word("id")), spot.contains_key("floorPlanId"))
                    else {
                        tally.drop(("place on a floor plan", "places on floor plans"));
                        return false;
                    };
                    let first = placed.insert(thing);
                    tally.twice += usize::from(!first);
                    first
                },
            )
        },
        // Reserved by the format, so passed through whatever they hold.
        interfaces: take_reserved(root, "interfaces"),
        assets: take_reserved(root, "assets").into(),
        custom_fields: take_reserved(root, "customFields"),
        other: std::mem::take(root),
    }
}

/// Words by words. What is something else is left out.
fn take_choices(root: &mut Fields, tally: &mut Tally) -> std::collections::BTreeMap<String, String> {
    let fields = match root.shift_remove("joinChoices") {
        None | Some(Value::Null) => return Default::default(),
        Some(Value::Object(fields)) => fields,
        Some(_) => {
            tally.values += 1;
            return Default::default();
        }
    };
    let mut out = std::collections::BTreeMap::new();
    for (case, way) in fields {
        match way {
            Value::String(way) => {
                out.insert(case, way);
            }
            _ => tally.values += 1,
        }
    }
    out
}

fn take_reserved(root: &mut Fields, name: &str) -> Vec<Value> {
    match root.shift_remove(name) {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(list)) => list,
        Some(other) => vec![other],
    }
}

fn read_project(root: &mut Fields, tally: &mut Tally) -> ProjectMeta {
    let mut fields = match root.shift_remove("project") {
        Some(Value::Object(fields)) => fields,
        _ => Map::new(),
    };
    apply(&mut fields, PROJECT, tally);
    fix_id(&mut fields, &mut HashSet::new(), tally);
    match fields.get_mut("logo") {
        Some(Value::Object(logo)) => apply(logo, LOGO, tally),
        Some(other) => {
            tally.values += usize::from(!other.is_null());
            fields.shift_remove("logo");
        }
        None => {}
    }
    for stamp in ["createdAt", "updatedAt"] {
        fields.entry(stamp).or_insert_with(|| now().into());
    }
    serde_json::from_value(Value::Object(fields)).unwrap_or_else(|_| {
        tally.values += 1;
        Document::new("Untitled").project
    })
}

fn fix_device(device: &mut Fields, tally: &mut Tally) {
    device.insert("kind".into(), "device".into());
    if device.get("mount").and_then(Value::as_str) != Some("rail") {
        apply_one(device, "ruSpan", Units(MAX_SPAN), tally);
    }

    // Types we do not know draw as a plain device and are kept, but free text has
    // no business being one.
    let is_key = |t: &str| {
        t.len() <= 64
            && t.starts_with(|c: char| c.is_ascii_alphanumeric())
            && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    if !device.get("type").and_then(Value::as_str).is_some_and(is_key) {
        device.insert("type".into(), "generic".into());
        tally.values += 1;
    }
    for (list, words, rules) in [
        ("hardware", ("thing inside a device", "things inside devices"), HARDWARE),
        ("pools", ("storage pool", "storage pools"), POOL),
        ("wifi", ("Wi-Fi network", "Wi-Fi networks"), WIFI),
    ] {
        let mut seen = HashSet::new();
        fix_objects(device, list, words, tally, |item, tally| {
            apply(item, rules, tally);
            fix_id(item, &mut seen, tally);
            true
        });
    }

    fix_steps(device, tally);
    fix_ports(device, tally);
}

/// What a network may reach. An empty list says something, so it stays.
fn fix_reach(network: &mut Fields, tally: &mut Tally) -> bool {
    if network.get("mayReach").is_some_and(|v| !v.is_array()) {
        tally.values += usize::from(network.get("mayReach").is_some_and(|v| !v.is_null()));
        network.shift_remove("mayReach");
    }
    let mut seen = HashSet::new();
    fix_objects(network, "mayReach", ("rule of a network", "rules of networks"), tally, |own, tally| {
        apply(own, MAY_REACH, tally);
        fix_id(own, &mut seen, tally);
        own.get("kind").is_some_and(Value::is_string)
    });
    true
}

/// A sheet has a size, and a scale is more than nothing. Without a picture to name, how one
/// lies says nothing.
fn fix_floor_plan(plan: &mut Fields, tally: &mut Tally) {
    let is_positive = |v: Option<&Value>| v.and_then(Value::as_f64).is_some_and(|n| n > 0.);
    for side in ["width", "height"] {
        if !is_positive(plan.get(side)) {
            plan.insert(side.into(), json!(1000));
            tally.geometry += 1;
        }
    }
    if plan.contains_key("metresPerUnit") && !is_positive(plan.get("metresPerUnit")) {
        plan.shift_remove("metresPerUnit");
        tally.values += 1;
    }
    match plan.get_mut("picture") {
        None => {}
        Some(Value::Object(picture)) if picture.get("pictureId").is_some_and(Value::is_string) => {
            apply(picture, PLAN_PICTURE, tally);
            if !is_positive(picture.get("scale")) {
                picture.insert("scale".into(), json!(1));
                tally.geometry += 1;
            }
        }
        Some(other) => {
            tally.values += usize::from(!other.is_null());
            plan.shift_remove("picture");
        }
    }
}

/// Leaves out corners that are no points. Returns whether enough are left for a room.
fn fix_corners(outline: &mut Fields, tally: &mut Tally) -> bool {
    let corners = match outline.get_mut("corners") {
        Some(Value::Array(corners)) => corners,
        _ => return false,
    };
    corners.retain_mut(|corner| {
        let whole = |c: &Value| ["x", "y"].iter().all(|side| c.get(*side).and_then(finite).is_some());
        if !whole(corner) {
            tally.values += 1;
            return false;
        }
        if let Value::Object(corner) = corner {
            apply(corner, &[("x", Geometry(0.)), ("y", Geometry(0.))], tally);
        }
        true
    });
    corners.len() >= 3
}

/// The ports and the parts of a device, or of a layout.
fn fix_ports(device: &mut Fields, tally: &mut Tally) {
    let parts = take_list(device, "parts", tally);
    let (mut sound, mut seen) = (Vec::with_capacity(parts.len()), HashSet::new());
    for part in parts {
        let Value::Object(mut part) = part else {
            tally.drop(("part", "parts"));
            continue;
        };
        apply(&mut part, PART, tally);
        fix_id(&mut part, &mut seen, tally);
        sound.push(Value::Object(part));
    }
    if !sound.is_empty() {
        device.insert("parts".into(), sound.into());
    }
    let ports = take_list(device, "interfaces", tally);
    let mut kept = Vec::with_capacity(ports.len());
    for port in ports {
        let Value::Object(mut port) = port else {
            tally.drop(("port", "ports"));
            continue;
        };
        apply(&mut port, INTERFACE, tally);
        fix_tags(&mut port, tally);
        // Repeated port ids are left alone: which port a link means is unknowable.
        fix_id(&mut port, &mut HashSet::new(), tally);
        kept.push(Value::Object(port));
    }
    device.insert("interfaces".into(), kept.into());
}

/// The VLANs of a port that carry a tag.
fn fix_tags(port: &mut Fields, tally: &mut Tally) {
    if !port.contains_key("taggedVlans") {
        return;
    }
    let read = |v: &Value| v.as_u64().and_then(|n| u16::try_from(n).ok());
    let all = take_list(port, "taggedVlans", tally);
    let kept: Vec<u16> = all.iter().filter_map(read).collect();
    tally.values += all.len() - kept.len();
    port.insert("taggedVlans".into(), kept.into());
}

/// A list of words or ids, without what is neither.
fn fix_words(fields: &mut Fields, name: &str, tally: &mut Tally) {
    if fields.contains_key(name) {
        let words = take_words(fields, name, tally);
        fields.insert(name.into(), words.into());
    }
}

/// What to do, one after the other: short, and not without end.
fn fix_steps(fields: &mut Fields, tally: &mut Tally) {
    if !fields.contains_key("steps") {
        return;
    }
    let mut steps = take_words(fields, "steps", tally);
    steps.retain(|step| !step.trim().is_empty());
    for _ in MOST_STEPS..steps.len() {
        tally.drop(("step of what to do", "steps of what to do"));
    }
    steps.truncate(MOST_STEPS);
    for step in &mut steps {
        if let Some((end, _)) = step.char_indices().nth(LONGEST_STEP) {
            step.truncate(end);
            tally.values += 1;
        }
    }
    fields.insert("steps".into(), steps.into());
}

/// The objects of a list within an object, each repaired by `fix`.
fn fix_objects(
    fields: &mut Fields,
    name: &str,
    words: (&'static str, &'static str),
    tally: &mut Tally,
    mut fix: impl FnMut(&mut Fields, &mut Tally) -> bool,
) {
    if !fields.contains_key(name) {
        return;
    }
    let mut sound: Vec<Value> = Vec::new();
    for value in take_list(fields, name, tally) {
        match value {
            Value::Object(mut item) => {
                if fix(&mut item, tally) {
                    sound.push(Value::Object(item));
                } else {
                    tally.drop(words);
                }
            }
            _ => tally.drop(words),
        }
    }
    fields.insert(name.into(), sound.into());
}

/// What something runs on or needs. One that names nothing in the design is left as it is:
/// it says that something is missing, and the next version may know what.
fn fix_targets(fields: &mut Fields, name: &str, tally: &mut Tally) {
    fix_objects(fields, name, ("reference", "references"), tally, |target, tally| {
        apply_one(target, "id", Reference, tally);
        target.get("kind").is_some_and(Value::is_string)
    });
}

fn fix_needs(owner: &mut Fields, tally: &mut Tally) {
    let mut seen = HashSet::new();
    fix_objects(owner, "needs", ("need", "needs"), tally, |need, tally| {
        apply(need, NEED, tally);
        fix_targets(need, "anyOf", tally);
        fix_id(need, &mut seen, tally);
        true
    });
}

fn fix_service_ports(service: &mut Fields, tally: &mut Tally) {
    let mut seen = HashSet::new();
    fix_objects(service, "ports", ("port", "ports"), tally, |port, tally| {
        apply(port, SERVICE_PORT, tally);
        for name in ["port", "to", "inside"] {
            // A number that is no port is not put right by taking the nearest that is one.
            let read = port.get(name).filter(|v| !v.is_null()).map(|v| finite(v).unwrap_or(-1.));
            if read.is_some_and(|n| n.fract() != 0. || !(1. ..=65535.).contains(&n)) {
                port.shift_remove(name);
                tally.values += 1;
            }
            apply_one(port, name, Integer(1, u16::MAX as i64), tally);
        }
        fix_id(port, &mut seen, tally);
        true
    });
}

fn fix_waypoints(link: &mut Fields, tally: &mut Tally) {
    if !link.contains_key("waypoints") {
        return;
    }
    let mut points = Vec::new();
    for value in take_list(link, "waypoints", tally) {
        let coordinate = |axis| value.get(axis).and_then(Value::as_f64);
        let (Some(x), Some(y)) = (coordinate("x"), coordinate("y")) else {
            tally.values += 1;
            continue;
        };
        let limited = [x, y].map(|n| n.clamp(-MAX_COORD, MAX_COORD));
        tally.geometry += usize::from(limited[0] != x) + usize::from(limited[1] != y);
        points.push(json!({"x": limited[0], "y": limited[1]}));
    }
    link.insert("waypoints".into(), points.into());
}

/// Returns false for an object that cannot be shown.
fn fix_object(object: &mut Fields, tally: &mut Tally) -> bool {
    match object.get("kind").and_then(Value::as_str) {
        Some("text") => {
            apply(object, TEXT, tally);
            fix_blocks(object, tally);
            fix_leader(object, tally);
            fix_anchor(object, tally);
            true
        }
        Some("shape") => {
            apply(object, SHAPE, tally);
            true
        }
        Some("image") => {
            apply(object, IMAGE, tally);
            let href = object.get("href").and_then(Value::as_str).unwrap_or_default();
            let embedded = is_embedded_image(href);
            if is_remote(href) {
                tally.remote_images += 1;
            } else if !embedded {
                tally.unusable_images += 1;
            }
            embedded
        }
        // A kind from a newer version: not drawn, but kept for it.
        Some(kind) if !kind.is_empty() => true,
        _ => {
            tally.drop(("note or shape", "notes or shapes"));
            false
        }
    }
}

/// A note must have blocks. One without still has its words where format 3 kept them,
/// or none at all.
fn fix_blocks(object: &mut Fields, tally: &mut Tally) {
    let blocks = match object.get_mut("blocks").map(Value::take) {
        Some(Value::Array(blocks)) => {
            blocks.into_iter().filter_map(|block| fix_block(block, tally)).collect::<Vec<_>>().into()
        }
        damaged => {
            tally.values += usize::from(damaged.is_some_and(|v| !v.is_null()));
            fold_note(object)
        }
    };
    object.insert("blocks".into(), blocks);
}

fn fix_block(block: Value, tally: &mut Tally) -> Option<Value> {
    let Value::Object(mut block) = block else {
        tally.values += 1;
        return None;
    };
    apply_one(&mut block, "align", Text, tally);
    let kind = block.get("kind").and_then(Value::as_str).unwrap_or_default().to_owned();
    let sound = match kind.as_str() {
        "code" => block.get("text").is_some_and(Value::is_string),
        "bullets" | "numbers" => match block.get_mut("items").map(Value::take) {
            Some(Value::Array(items)) => {
                let items: Vec<Value> = items.into_iter().filter_map(|item| fix_spans(item, tally)).collect();
                block.insert("items".into(), items.into());
                true
            }
            _ => false,
        },
        _ => {
            let spans = block.get_mut("spans").map(Value::take).unwrap_or_default();
            block.insert("spans".into(), fix_spans(spans, tally)?);
            if !matches!(kind.as_str(), "heading" | "subheading" | "paragraph") {
                block.insert("kind".into(), "paragraph".into());
                tally.values += 1;
            }
            true
        }
    };
    if !sound {
        tally.values += 1;
        return None;
    }
    Some(Value::Object(block))
}

fn fix_spans(spans: Value, tally: &mut Tally) -> Option<Value> {
    let Value::Array(spans) = spans else {
        tally.values += 1;
        return None;
    };
    let mut kept = Vec::with_capacity(spans.len());
    for mut span in spans {
        if !span.get("text").is_some_and(Value::is_string) {
            tally.values += 1;
            continue;
        }
        if let Some(fields) = span.as_object_mut()
            && fields.contains_key("marks")
        {
            let marks = take_words(fields, "marks", tally);
            fields.insert("marks".into(), marks.into());
        }
        kept.push(span);
    }
    Some(kept.into())
}

fn fix_leader(object: &mut Fields, tally: &mut Tally) {
    let Some(leader) = object.get_mut("leader") else { return };
    let sound = leader.get("dash").is_some_and(Value::is_string)
        && leader.get("width").is_some_and(|width| finite(width).is_some());
    match leader {
        Value::Object(fields) if sound => {
            apply(fields, &[("width", ANY), ("color", ColourOr("#2563eb"))], tally);
        }
        damaged => {
            tally.values += usize::from(!damaged.is_null());
            object.shift_remove("leader");
        }
    }
}

fn fix_anchor(object: &mut Fields, tally: &mut Tally) {
    let Some(anchor) = object.get("anchor") else { return };
    let is_number = |axis| anchor.get(axis).is_some_and(Value::is_number);
    let sound = match anchor.get("type").and_then(Value::as_str) {
        Some("device") => anchor.get("id").is_some_and(Value::is_string),
        Some("point") => is_number("x") && is_number("y"),
        _ => false,
    };
    if !sound {
        tally.values += usize::from(!anchor.is_null());
        object.shift_remove("anchor");
    }
}

fn fix_view(view: &mut Fields, tally: &mut Tally) {
    let hidden = take_words(view, "hiddenLayers", tally);
    view.insert("hiddenLayers".into(), hidden.into());

    let Some(camera) = view.get("camera") else { return };
    let within = |field, limit: f64| {
        camera
            .get(field)
            .and_then(Value::as_f64)
            .is_some_and(|n| n.abs() <= limit && (n > 0. || field != "scale"))
    };
    if !(within("tx", 1e12) && within("ty", 1e12) && within("scale", 1e3)) {
        tally.values += usize::from(!camera.is_null());
        view.shift_remove("camera");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_design_too_large_to_lay_out_is_written_compactly_or_refused() {
        let mut document = Document::new("Office");
        document.other.insert("extra".into(), json!(vec![0; 1000]));
        let pretty = to_json(&document).unwrap();
        assert!(pretty.contains("\n  "));
        let compact = to_json_within(&document, pretty.len() - 1).unwrap();
        assert!(!compact.contains('\n'));
        assert_eq!(load(compact.as_bytes()).unwrap().document, document);
        let refusal = to_json_within(&document, compact.len() - 1).unwrap_err();
        assert!(refusal.to_string().contains("could not open it again"), "{refusal}");
    }

    #[test]
    fn a_design_nested_too_deeply_to_open_is_not_written() {
        let mut document = Document::new("Office");
        let deep = (0..MAX_DEPTH).fold(json!(0), |inner, _| json!([inner]));
        document.other.insert("extra".into(), deep);
        assert!(to_json(&document).is_err());
    }
}
