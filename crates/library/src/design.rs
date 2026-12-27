//! Reading and writing design text, and what the catalogue takes from it.

use nexmap_model::{Document, Id, Loaded};

use crate::{Counts, Error, MatchKind, Result, Shape, Warranty, ahead, files, now, search::Item};

/// Longest name kept in the catalogue, in characters.
const MAX_NAME: usize = 200;
/// Longest searchable text kept for one object, in characters.
const MAX_TEXT: usize = 4_000;
/// Most objects of one design in the search index.
const MAX_ITEMS: usize = 200_000;
/// Longest project id accepted from a file, in bytes.
const MAX_ID: usize = 200;

/// Reads, upgrades and repairs a design, from whatever app. For text the catalogue
/// keeps. A file goes through [`crate::origin`].
pub(crate) fn parse(bytes: &[u8]) -> Result<Loaded> {
    let mut loaded = nexmap_model::load_any(bytes).map_err(|e| Error::BadProject(e.to_string()))?;
    let id = &mut loaded.document.project.id;
    if !is_sound(id) {
        return Err(Error::BadProject("Its project id is damaged.".into()));
    }
    // The loader invents an id for a file without one, a new one each time. Take it from
    // the contents instead, so that the next look at the file finds the same project.
    if loaded.repair_count > 0 && !holds(bytes, id.as_str()) {
        let hash: String = files::hash(bytes)[..12].iter().map(|b| format!("{b:02x}")).collect();
        *id = format!("recovered-{hash}").into();
    }
    Ok(loaded)
}

fn holds(bytes: &[u8], word: &str) -> bool {
    bytes.windows(word.len()).any(|w| w == word.as_bytes())
}

fn is_sound(id: &Id) -> bool {
    !id.as_str().is_empty() && id.as_str().len() <= MAX_ID && !id.as_str().contains('\0')
}

/// The text of a `.nexmap` file. Refuses what [`parse`] would not read back, so it is
/// called before anything on disk is replaced.
pub(crate) fn write(doc: &Document) -> Result<String> {
    if !is_sound(&doc.project.id) {
        return Err(Error::BadProject("Its project id is damaged.".into()));
    }
    nexmap_model::to_json(doc).map_err(|e| Error::BadProject(e.to_string()))
}

/// What the catalogue keeps about an unprotected design.
pub(crate) struct Facts {
    pub name: String,
    pub counts: Counts,
    pub shape: Shape,
    pub warranties: Vec<Warranty>,
    pub items: Vec<Item>,
}

impl Facts {
    pub fn of(doc: &Document) -> Self {
        let devices = doc.devices.iter().map(|d| {
            let ports = d.interfaces.iter().filter_map(|i| i.ip.as_deref());
            let fields = [&d.management_ip, &d.serial, &d.asset_tag, &d.vendor, &d.model, &d.role, &d.owner];
            let old_address = d.other.get("ip").and_then(|v| v.as_str());
            let detail = fields.into_iter().filter_map(|f| f.as_deref()).chain(old_address).chain(ports);
            Item::new(MatchKind::Device, Some(&d.id), &d.name, detail)
        });
        let racks = doc
            .racks
            .iter()
            .map(|r| Item::new(MatchKind::Rack, Some(&r.id), &r.name, r.site.as_deref().into_iter()));
        let subnets = doc.subnets.iter().map(|s| {
            let detail = [Some(&*s.cidr), s.gateway.as_deref()].into_iter().flatten();
            Item::new(MatchKind::Subnet, Some(&s.id), s.name.as_deref().unwrap_or(&s.cidr), detail)
        });
        let services = doc.services.iter().map(|s| {
            let ports = s.ports.iter().filter_map(|p| p.port).map(|p| p.to_string());
            let detail: Vec<String> =
                [&s.address, &s.kind, &s.image].into_iter().flatten().cloned().chain(ports).collect();
            Item::new(MatchKind::Service, Some(&s.id), &s.name, detail.iter().map(String::as_str))
        });
        let people = doc
            .people
            .iter()
            .map(|p| Item::new(MatchKind::Person, Some(&p.id), &p.name, p.role.as_deref().into_iter()));
        Self {
            name: tidy_name(&doc.project.name).unwrap_or_else(|| "Untitled".into()),
            counts: Counts::of(doc),
            shape: Shape::of(doc),
            warranties: ahead::warranties(doc, now()),
            items: devices
                .chain(racks)
                .chain(subnets)
                .chain(services)
                .chain(people)
                .take(MAX_ITEMS)
                .collect(),
        }
    }
}

impl Item {
    /// The parts of `detail` go on lines of their own, so a match can name the one it hit.
    pub fn new<'a>(
        kind: MatchKind,
        object: Option<&Id>,
        name: &str,
        detail: impl Iterator<Item = &'a str>,
    ) -> Self {
        let mut text = String::new();
        let mut room = MAX_TEXT;
        for part in detail.map(str::trim).filter(|p| !p.is_empty()) {
            if room == 0 {
                break;
            }
            if !text.is_empty() {
                text.push('\n');
            }
            let before = text.len();
            text.extend(part.chars().take(room));
            room -= text[before..].chars().count();
        }
        Self {
            kind,
            object: object.map(|o| o.as_str().to_owned()).unwrap_or_default(),
            name: name.chars().take(MAX_TEXT).collect(),
            detail: text,
        }
    }
}

/// One line, no control characters, bounded. `None` when nothing is left.
pub(crate) fn tidy_name(raw: &str) -> Option<String> {
    let clean: String = raw.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let line = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = line.chars().take(MAX_NAME).collect();
    let short = short.trim();
    (!short.is_empty()).then(|| short.to_owned())
}
