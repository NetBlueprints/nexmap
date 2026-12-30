//! What can be set, and how it is written down. A value that cannot be read is
//! the default, so a damaged setting never stops the app or its neighbours.

use std::collections::{BTreeMap, BTreeSet};

use nexmap_engine::LengthUnit;
use nexmap_rack::joining::{Colours, USUAL_COLOURS, usual_colours};
use serde_json::{Map, Value, json};

use crate::intro::Look;

/// A setting with a few named choices.
macro_rules! choices {
    ($(#[$doc:meta])* $name:ident { $($(#[$inner:meta])* $choice:ident = $word:literal $label:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub enum $name { $($(#[$inner])* $choice),+ }

        impl $name {
            pub const ALL: &[Self] = &[$(Self::$choice),+];

            /// The word stored for this choice.
            pub fn word(self) -> &'static str {
                match self { $(Self::$choice => $word),+ }
            }

            /// The word shown for this choice.
            pub fn label(self) -> &'static str {
                match self { $(Self::$choice => $label),+ }
            }

            fn read(value: &Value) -> Self {
                let word = value.as_str().unwrap_or_default();
                Self::ALL.iter().copied().find(|c| c.word() == word).unwrap_or_default()
            }
        }
    };
}

choices! {
    /// The one live colour.
    Spark {
        #[default]
        Blue = "blue" "Blue",
        Violet = "violet" "Violet",
        Teal = "teal" "Teal",
        Orange = "orange" "Orange",
        Pink = "pink" "Pink",
    }
}

impl Spark {
    /// The colour on light and on dark.
    pub fn shades(self) -> (u32, u32) {
        match self {
            Self::Blue => (0x2563eb, 0x4d8dff),
            Self::Violet => (0x7c3aed, 0xa78bfa),
            Self::Teal => (0x0f766e, 0x2dd4bf),
            Self::Orange => (0xc2410c, 0xfb923c),
            Self::Pink => (0xbe185d, 0xf472b6),
        }
    }
}

choices! {
    /// How tightly rows are packed.
    Density {
        #[default]
        Comfortable = "comfortable" "Comfortable",
        Compact = "compact" "Compact",
    }
}

choices! {
    /// The size of the interface's own words.
    TextSize {
        Small = "small" "Small",
        #[default]
        Normal = "normal" "Normal",
        Large = "large" "Large",
        Larger = "larger" "Larger",
    }
}

impl TextSize {
    pub fn scale(self) -> f32 {
        match self {
            Self::Small => 0.93,
            Self::Normal => 1.,
            Self::Large => 1.1,
            Self::Larger => 1.2,
        }
    }
}

choices! {
    /// The dots behind a drawing.
    Grid {
        Off = "off" "Off",
        Faint = "faint" "Faint",
        #[default]
        Normal = "normal" "Normal",
        Strong = "strong" "Strong",
    }
}

impl Grid {
    pub fn strength(self) -> f32 {
        match self {
            Self::Off => 0.,
            Self::Faint => 0.12,
            Self::Normal => 0.22,
            Self::Strong => 0.45,
        }
    }
}

choices! {
    /// The size of the names under devices.
    NameSize {
        Small = "small" "Small",
        #[default]
        Normal = "normal" "Normal",
        Large = "large" "Large",
    }
}

impl NameSize {
    pub fn scale(self) -> f64 {
        match self {
            Self::Small => 0.85,
            Self::Normal => 1.,
            Self::Large => 1.2,
        }
    }
}

choices! {
    /// How a new link runs.
    LinkShape {
        #[default]
        Straight = "straight" "Straight",
        RightAngled = "orthogonal" "Right-angled",
        Curved = "curved" "Curved",
    }
}

choices! {
    /// The arrows a new link has.
    LinkArrow {
        None = "none" "None",
        #[default]
        End = "end" "One end",
        Both = "both" "Both ends",
    }
}

choices! {
    /// What turning the wheel does without a key held.
    Wheel {
        #[default]
        Pans = "pan" "Moves the view",
        Zooms = "zoom" "Zooms",
    }
}

choices! {
    /// Whether things move on their way, or are simply there.
    Motion {
        #[default]
        System = "system" "Follow my system",
        Full = "full" "Full",
        /// Fades and colours, but nothing changes its place.
        Subtle = "less" "Subtle",
        /// No fading and no blinking either.
        Off = "off" "Off",
    }
}

impl Motion {
    /// What is stored in a word that every version knows, and whether it is off on top of
    /// that. Versions before form 5 would take an unknown word for the system's choice, and
    /// everything would move again for somebody who wants nothing to.
    fn stored(self) -> (&'static str, bool) {
        match self {
            Self::Off => (Self::Subtle.word(), true),
            other => (other.word(), false),
        }
    }

    /// An older version may have changed the word since, and that is the newer wish.
    fn from_stored(word: &Value, off: &Value) -> Self {
        match Self::read(word) {
            Self::Subtle if off == &Value::Bool(true) => Self::Off,
            // Never written as a word, and yet it can only mean one thing.
            other => other,
        }
    }
}

choices! {
    /// What the lengths of cables are shown and typed in.
    CableLengths {
        #[default]
        System = "system" "Follow my system",
        Metres = "metres" "Metres",
        Feet = "feet" "Feet",
    }
}

impl CableLengths {
    pub fn unit(self) -> LengthUnit {
        match self {
            Self::System => system_unit(),
            Self::Metres => LengthUnit::Metres,
            Self::Feet => LengthUnit::Feet,
        }
    }
}

/// The unit of the region the computer is set to, looked up once.
fn system_unit() -> LengthUnit {
    static UNIT: std::sync::LazyLock<LengthUnit> = std::sync::LazyLock::new(|| {
        // Linux keeps measurements apart from the language, and people do set one alone.
        let set = |name| std::env::var(name).ok().filter(|value| !value.is_empty());
        let measured = if cfg!(target_os = "linux") {
            set("LC_ALL").or_else(|| set("LC_MEASUREMENT")).or_else(|| set("LANG"))
        } else {
            None
        };
        let locale = measured.or_else(sys_locale::get_locale).unwrap_or_default();
        LengthUnit::of_region(&locale)
    });
    *UNIT
}

choices! {
    /// When to look for new versions of the app.
    Updates {
        /// Not at all, until the person has been asked.
        #[default]
        Unasked = "unasked" "Not asked yet",
        Automatic = "automatic" "Once a day",
        Manual = "manual" "Only when I ask",
    }
}

/// Everything the person has chosen.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub look: Look,
    pub spark: Spark,
    pub density: Density,
    pub text: TextSize,

    pub grid: Grid,
    pub snap: bool,
    pub name_size: NameSize,
    pub show_addresses: bool,
    pub show_link_names: bool,
    pub show_ports: bool,
    pub link_shape: LinkShape,
    pub link_arrow: LinkArrow,
    pub minimap: bool,
    pub cable_lengths: CableLengths,
    /// A new cable gets the colour of its kind, and not the colour last used.
    pub kind_colours: bool,
    /// The drawing shows every cable in the colour of its kind.
    pub cables_by_kind: bool,
    /// The colours of kinds that were changed from the usual ones, by
    /// [`nexmap_rack::joining::colour_key`].
    pub cable_kinds: BTreeMap<String, String>,

    /// What runs on the machines is offered for every design, and not only shown for those that
    /// have something there.
    pub services: bool,
    /// Where things stand on the floors, in the same way.
    pub floors: bool,

    pub wheel: Wheel,
    /// 1 is the usual speed.
    pub zoom_speed: f32,
    pub zoom_reversed: bool,

    pub sound: bool,
    /// 0 to 1.
    pub volume: f32,
    /// The view of a design as rooms has sounds of its own, such as a cat.
    pub room_sounds: bool,
    pub motion: Motion,

    /// Agreed to on this computer, so it stays out of a settings file.
    pub updates: Updates,

    /// The tours that have been shown, by their names. They are about this person on this
    /// computer, so they stay out of a settings file too.
    pub tours: BTreeSet<String>,

    /// The person's name, as they gave it.
    pub name: String,
    /// Shortcuts changed by hand: an action's name, and its keys or nothing.
    pub keys: BTreeMap<String, String>,
    /// The look last chosen for each type of device, for the next one.
    pub looks: BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            look: Look::System,
            spark: Spark::default(),
            density: Density::default(),
            text: TextSize::default(),
            grid: Grid::default(),
            snap: false,
            name_size: NameSize::default(),
            show_addresses: true,
            show_link_names: true,
            show_ports: true,
            link_shape: LinkShape::default(),
            link_arrow: LinkArrow::default(),
            minimap: true,
            cable_lengths: CableLengths::default(),
            kind_colours: true,
            cables_by_kind: false,
            cable_kinds: BTreeMap::new(),
            services: true,
            floors: true,
            wheel: Wheel::default(),
            zoom_speed: 1.,
            zoom_reversed: false,
            sound: true,
            volume: 1.,
            room_sounds: true,
            motion: Motion::default(),
            updates: Updates::default(),
            tours: known_tours(),
            name: String::new(),
            keys: BTreeMap::new(),
            looks: BTreeMap::new(),
        }
    }
}

/// What someone needs no tour of: all there was before NexMap had any. Settings that say
/// nothing of tours are from someone who knew it then. The first launch clears it.
fn known_tours() -> BTreeSet<String> {
    ["diagram", "racks"].map(str::to_owned).into()
}

/// The form in which settings are stored and put in a file. docs/FORMAT.md says when to
/// raise it. A newer form can carry `minReader`, as a project can.
pub const FORM: u32 = 6;

/// The oldest form whose readers may use these settings and write them back: they keep the
/// ones they do not know.
const MIN_READER: u32 = 2;

/// The step at index `n` takes settings from form `n + 1` to `n + 2`. Never change one
/// that has shipped: add another. The length says so if one is forgotten.
const STEPS: [fn(&mut Map<String, Value>); FORM as usize - 1] =
    [motion, cable_lengths, cable_kinds, no_motion, floors];

/// Form 2 asks whether to follow the system. Before it only "on" had been asked for:
/// "off" was what it came with. 0.2.0 wrote the new choice and still no form, so what is
/// there already stays.
fn motion(stored: &mut Map<String, Value>) {
    let less = stored.shift_remove("reduceMotion") == Some(Value::Bool(true));
    if less && stored.get("motion").is_none_or(Value::is_null) {
        stored.insert("motion".into(), Motion::Subtle.word().into());
    }
}

/// Form 3 adds the unit of cable lengths. Without it the system is followed.
fn cable_lengths(_: &mut Map<String, Value>) {}

/// Form 4 adds the colours of the kinds of cable, and the tours that were shown. Without
/// them the usual colours are used, and the person is taken to know their way.
fn cable_kinds(_: &mut Map<String, Value>) {}

/// Form 5 can turn motion off altogether, says whether what runs is offered, and has the sounds
/// of the rooms. Without a word about them motion is as it was, and the others are on.
fn no_motion(_: &mut Map<String, Value>) {}

/// Form 6 says whether the floors are offered. Without a word about them they are.
fn floors(_: &mut Map<String, Value>) {}

fn is_hex(colour: &str) -> bool {
    colour.starts_with('#') && nexmap_model::is_safe_colour(colour)
}

/// Settings from a newer version, which this one must leave alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Newer;

/// Why a file gives no settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileProblem {
    /// It is something else.
    NoSettings,
    Newer,
}

impl FileProblem {
    pub fn words(self) -> &'static str {
        match self {
            Self::NoSettings => "That file holds no NexMap settings. Nothing was changed.",
            Self::Newer => {
                "These settings are from a newer version of NexMap. Update NexMap to use them. Nothing was changed."
            }
        }
    }
}

/// Checks that this version may use settings of this form.
fn check_form(form: Option<u64>, least_reader: Option<u64>) -> Result<(), Newer> {
    let ours = u64::from(FORM);
    let is_open = form.is_none_or(|form| form <= ours) || least_reader.is_some_and(|least| least <= ours);
    if is_open { Ok(()) } else { Err(Newer) }
}

/// Stored settings brought up to the present form. Whatever is not known stays in them.
fn up_to_date(stored: &Value) -> Map<String, Value> {
    let mut fields = stored.as_object().cloned().unwrap_or_default();
    let form = fields.get("form").and_then(Value::as_u64).unwrap_or(1);
    for step in STEPS.iter().skip((form as usize).saturating_sub(1)) {
        step(&mut fields);
    }
    fields
}

pub const ZOOM_SPEEDS: (f32, f32) = (0.25, 3.);
/// Longer than any shortcut, and more of them than there are actions.
const LONGEST_KEYS: usize = 64;
const MOST_KEYS: usize = 500;
const LONGEST_NAME: usize = 80;

/// The parts that can be put back by themselves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Appearance,
    Canvas,
    Pointer,
    Sound,
    Library,
    Updates,
    Shortcuts,
}

impl Section {
    pub const ALL: [Self; 7] = [
        Self::Appearance,
        Self::Canvas,
        Self::Pointer,
        Self::Sound,
        Self::Library,
        Self::Updates,
        Self::Shortcuts,
    ];
}

impl Settings {
    /// Reads what was stored. `profile` holds the answers given at first launch, which
    /// older parts of the app read too.
    pub fn read(stored: Option<&Value>, profile: Option<&Value>) -> Self {
        let usual = Self::default();
        let nothing = Value::Null;
        let stored = &Value::Object(up_to_date(stored.unwrap_or(&nothing)));
        let profile = profile.unwrap_or(&nothing);
        let on = |key: &str, usual: bool| stored[key].as_bool().unwrap_or(usual);
        let number = |key: &str, usual: f32, (low, high): (f32, f32)| {
            stored[key].as_f64().map_or(usual, |n| n.clamp(low.into(), high.into()) as f32)
        };
        let keys = stored["keys"].as_object().into_iter().flatten().take(MOST_KEYS);
        Self {
            look: Look::from_word(profile["look"].as_str().unwrap_or_default()),
            spark: Spark::read(&stored["spark"]),
            density: Density::read(&stored["density"]),
            text: TextSize::read(&stored["text"]),
            grid: Grid::read(&stored["grid"]),
            snap: on("snap", usual.snap),
            name_size: NameSize::read(&stored["nameSize"]),
            show_addresses: on("showAddresses", usual.show_addresses),
            show_link_names: on("showLinkNames", usual.show_link_names),
            show_ports: on("showPorts", usual.show_ports),
            link_shape: LinkShape::read(&stored["linkShape"]),
            link_arrow: LinkArrow::read(&stored["linkArrow"]),
            minimap: on("minimap", usual.minimap),
            cable_lengths: CableLengths::read(&stored["cableLengths"]),
            kind_colours: on("kindColours", usual.kind_colours),
            cables_by_kind: on("cablesByKind", usual.cables_by_kind),
            cable_kinds: stored["cableKinds"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(kind, colour)| {
                    let colour = colour.as_str()?;
                    let known = USUAL_COLOURS.iter().any(|(key, ..)| key == kind);
                    (known && is_hex(colour)).then(|| (kind.clone(), colour.to_owned()))
                })
                .collect(),
            services: on("services", usual.services),
            floors: on("floors", usual.floors),
            wheel: Wheel::read(&stored["wheel"]),
            zoom_speed: number("zoomSpeed", usual.zoom_speed, ZOOM_SPEEDS),
            zoom_reversed: on("zoomReversed", usual.zoom_reversed),
            sound: on("sound", usual.sound),
            volume: number("volume", usual.volume, (0., 1.)),
            room_sounds: on("roomSounds", usual.room_sounds),
            motion: Motion::from_stored(&stored["motion"], &stored["motionOff"]),
            updates: Updates::read(&stored["updates"]),
            tours: stored["tours"].as_array().map_or_else(known_tours, |tours| {
                let names = tours.iter().filter_map(Value::as_str).filter(|name| name.len() <= LONGEST_KEYS);
                names.take(MOST_KEYS).map(str::to_owned).collect()
            }),
            name: profile["name"].as_str().unwrap_or_default().chars().take(LONGEST_NAME).collect(),
            keys: keys
                .filter_map(|(action, keys)| Some((action.clone(), keys.as_str()?.to_owned())))
                .filter(|(_, keys)| keys.len() <= LONGEST_KEYS)
                .collect(),
            looks: stored["deviceLooks"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(kind, look)| {
                    // Only what this version can draw. The rest would never be offered.
                    let look = nexmap_model::DeviceType::from(kind.as_str()).look(look.as_str()?)?;
                    Some((kind.clone(), look.key.to_owned()))
                })
                .collect(),
        }
    }

    /// What is stored, apart from what belongs in the profile.
    pub fn write(&self) -> Value {
        json!({
            "form": FORM,
            "minReader": MIN_READER,
            "spark": self.spark.word(),
            "density": self.density.word(),
            "text": self.text.word(),
            "grid": self.grid.word(),
            "snap": self.snap,
            "nameSize": self.name_size.word(),
            "showAddresses": self.show_addresses,
            "showLinkNames": self.show_link_names,
            "showPorts": self.show_ports,
            "linkShape": self.link_shape.word(),
            "linkArrow": self.link_arrow.word(),
            "minimap": self.minimap,
            "cableLengths": self.cable_lengths.word(),
            "kindColours": self.kind_colours,
            "cablesByKind": self.cables_by_kind,
            "cableKinds": self.cable_kinds,
            "services": self.services,
            "floors": self.floors,
            "wheel": self.wheel.word(),
            "zoomSpeed": self.zoom_speed,
            "zoomReversed": self.zoom_reversed,
            "sound": self.sound,
            "volume": self.volume,
            "roomSounds": self.room_sounds,
            "motion": self.motion.stored().0,
            "motionOff": self.motion.stored().1,
            "updates": self.updates.word(),
            "tours": self.tours,
            "keys": self.keys,
            "deviceLooks": self.looks,
        })
    }

    /// Whether stored settings are from a version this one must not write over.
    pub fn check(stored: Option<&Value>) -> Result<(), Newer> {
        let Some(stored) = stored else { return Ok(()) };
        check_form(stored["form"].as_u64(), stored["minReader"].as_u64())
    }

    /// What to store in place of `stored`: what has changed, and otherwise what was
    /// there, with settings and choices that only a later version knows.
    pub fn write_over(&self, stored: Option<&Value>) -> Result<Value, Newer> {
        Self::check(stored)?;
        let stored = stored.unwrap_or(&Value::Null);
        let mut kept = up_to_date(stored);
        let form = stored["form"].as_u64().filter(|form| *form > u64::from(FORM));
        if let (Value::Object(before), Value::Object(now)) =
            (Self::read(Some(stored), None).write(), self.write())
        {
            for (name, value) in now {
                // "Off" counts only beside its word, which an older version may have changed.
                let always = name == "form" || name == "motionOff";
                if always || before.get(&name) != Some(&value) || !kept.contains_key(&name) {
                    kept.insert(name, value);
                }
            }
        }
        if let Some(form) = form {
            kept.insert("form".into(), form.into());
        }
        Ok(kept.into())
    }

    /// The settings as a file to take to another computer. The person's name, the place
    /// of their library, whether to look for new versions and what they have been shown
    /// belong to this one, so they stay out.
    pub fn to_file(&self) -> String {
        let mut settings = self.write();
        if let Some(settings) = settings.as_object_mut() {
            settings.remove("updates");
            settings.remove("tours");
        }
        let file = json!({ "nexmapSettings": FORM, "minReader": MIN_READER, "look": self.look.word(), "settings": settings });
        format!("{file:#}\n")
    }

    /// Reads such a file, keeping the name given here.
    pub fn from_file(&self, bytes: &[u8]) -> Result<Self, FileProblem> {
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        let file: Value = serde_json::from_slice(bytes).map_err(|_| FileProblem::NoSettings)?;
        let Some(form) = file["nexmapSettings"].as_f64() else { return Err(FileProblem::NoSettings) };
        check_form(Some(form as u64), file["minReader"].as_u64()).map_err(|Newer| FileProblem::Newer)?;
        if !file["settings"].is_object() {
            return Err(FileProblem::NoSettings);
        }
        let profile = json!({ "look": file["look"], "name": self.name });
        let tours = self.tours.clone();
        Ok(Self { updates: self.updates, tours, ..Self::read(Some(&file["settings"]), Some(&profile)) })
    }

    /// Puts one part back as it comes. The person's name and the place of the library
    /// are facts rather than preferences, so they stay.
    pub fn reset(&mut self, section: Section) {
        let usual = Self::default();
        match section {
            Section::Appearance => {
                (self.look, self.spark) = (usual.look, usual.spark);
                (self.density, self.text) = (usual.density, usual.text);
            }
            Section::Canvas => {
                (self.grid, self.snap, self.name_size) = (usual.grid, usual.snap, usual.name_size);
                self.show_addresses = usual.show_addresses;
                self.show_link_names = usual.show_link_names;
                self.show_ports = usual.show_ports;
                (self.link_shape, self.link_arrow) = (usual.link_shape, usual.link_arrow);
                self.minimap = usual.minimap;
                self.cable_lengths = usual.cable_lengths;
                (self.kind_colours, self.cables_by_kind) = (usual.kind_colours, usual.cables_by_kind);
                self.cable_kinds.clear();
                self.looks.clear();
                (self.services, self.floors) = (usual.services, usual.floors);
            }
            Section::Pointer => {
                (self.wheel, self.zoom_speed) = (usual.wheel, usual.zoom_speed);
                self.zoom_reversed = usual.zoom_reversed;
            }
            Section::Sound => {
                (self.sound, self.volume) = (usual.sound, usual.volume);
                (self.room_sounds, self.motion) = (usual.room_sounds, usual.motion);
            }
            Section::Library | Section::Updates => {}
            Section::Shortcuts => self.keys.clear(),
        }
    }

    /// Whether a part is as it comes.
    pub fn is_usual(&self, section: Section) -> bool {
        let mut reset = self.clone();
        reset.reset(section);
        reset == *self
    }

    /// The colour of every kind of cable: the usual one, or the one chosen for it.
    pub fn cable_colours(&self) -> Colours {
        let mut colours = usual_colours();
        for (kind, colour) in &self.cable_kinds {
            if let Some(own) = colours.get_mut(kind.as_str()) {
                own.clone_from(colour);
            }
        }
        colours
    }

    /// How far one turn of the wheel zooms, from how far it turned.
    pub fn zoom_factor(&self, turned: f64) -> f64 {
        let way = if self.zoom_reversed { -1. } else { 1. };
        (turned * 0.0055 * f64::from(self.zoom_speed) * way).exp()
    }

    /// Whether turning the wheel zooms, given whether Command or Control is held.
    pub fn wheel_zooms(&self, held: bool) -> bool {
        held != (self.wheel == Wheel::Zooms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unusual() -> Settings {
        Settings {
            look: Look::Light,
            spark: Spark::Teal,
            density: Density::Compact,
            text: TextSize::Large,
            grid: Grid::Off,
            snap: true,
            name_size: NameSize::Large,
            show_addresses: false,
            show_link_names: false,
            show_ports: false,
            link_shape: LinkShape::Curved,
            link_arrow: LinkArrow::Both,
            minimap: false,
            cable_lengths: CableLengths::Feet,
            kind_colours: false,
            cables_by_kind: true,
            cable_kinds: [("dac".to_owned(), "#dc2626".to_owned())].into(),
            services: false,
            floors: false,
            wheel: Wheel::Zooms,
            zoom_speed: 2.,
            zoom_reversed: true,
            sound: false,
            volume: 0.5,
            room_sounds: false,
            motion: Motion::Off,
            updates: Updates::Automatic,
            tours: ["racks".to_owned()].into(),
            name: "Robin".into(),
            looks: [("camera".to_owned(), "dome".to_owned())].into(),
            keys: [("canvas::Fit".to_owned(), "ctrl-9".to_owned())].into(),
        }
    }

    #[test]
    fn every_setting_is_read_back_as_written() {
        let settings = unusual();
        let profile = json!({ "look": "light", "name": "Robin" });
        assert_eq!(Settings::read(Some(&settings.write()), Some(&profile)), settings);
    }

    #[test]
    fn a_settings_file_brings_everything_but_the_name() {
        let theirs = unusual();
        let mine = Settings { name: "Sam".into(), updates: Updates::Manual, ..Settings::default() };
        let file = theirs.to_file();
        assert!(!file.contains("Robin") && !file.contains("updates") && !file.contains("tours"));
        let read = mine.from_file(file.as_bytes()).expect("a settings file");
        let kept =
            Settings { name: "Sam".into(), updates: Updates::Manual, tours: mine.tours.clone(), ..theirs };
        assert_eq!(read, kept);
        for other in ["", "{}", "[1]", "{\"nexmapSettings\":1}", "{\"settings\":{}}", "name,type"] {
            assert_eq!(mine.from_file(other.as_bytes()), Err(FileProblem::NoSettings), "{other}");
        }
    }

    const WHAT_TO_DO: &str = "
The form of the stored settings has changed. Settings of every released version must go on
being read, so do these in order. docs/FORMAT.md says more about each.

  1. If you did not mean to change what is stored, undo the change that did.
  2. Raise FORM in crates/app/src/settings/values.rs, and add a step to STEPS, with a test.
     It may do nothing.
  3. Bring SHAPE, below, up to date.
  4. Run `cargo run -p nexmap-app --example corpus -- write` for sample files.
";

    /// What is stored in form 6.
    const SHAPE: &str = "form number, minReader number, spark text, density text, text text, grid text, snap yes or no, \
        nameSize text, showAddresses yes or no, showLinkNames yes or no, showPorts yes or no, \
        linkShape text, linkArrow text, minimap yes or no, cableLengths text, kindColours yes or no, \
        cablesByKind yes or no, cableKinds list, services yes or no, floors yes or no, wheel text, zoomSpeed number, \
        zoomReversed yes or no, sound yes or no, volume number, roomSounds yes or no, motion text, motionOff yes or no, \
        updates text, tours list, keys list, \
        deviceLooks list";

    #[test]
    fn what_is_stored_changes_only_with_its_form() {
        let Value::Object(stored) = unusual().write() else { panic!("no fields") };
        let kind = |value: &Value| match value {
            Value::Bool(_) => "yes or no",
            Value::Number(_) => "number",
            Value::String(_) => "text",
            _ => "list",
        };
        let now: Vec<String> = stored.iter().map(|(name, v)| format!("{name} {}", kind(v))).collect();
        assert_eq!((FORM, now.join(", ").as_str()), (6, SHAPE), "{WHAT_TO_DO}");
    }

    #[test]
    fn there_is_a_sample_of_every_form() {
        let corpus = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../library/tests/corpus");
        let folders = std::fs::read_dir(corpus).expect("the samples");
        let forms: Vec<u64> = folders
            .filter_map(|folder| std::fs::read(folder.ok()?.path().join("settings.json")).ok())
            .filter_map(|bytes| serde_json::from_slice::<Value>(&bytes).ok()?["nexmapSettings"].as_u64())
            .collect();
        for form in 1..=FORM {
            assert!(forms.contains(&form.into()), "No sample settings have form {form}.\n{WHAT_TO_DO}");
        }
    }

    #[test]
    fn settings_of_a_later_version_are_left_alone_unless_they_let_us_in() {
        let mut later = unusual().write();
        later["form"] = (FORM + 1).into();
        later["minReader"] = (FORM + 1).into();
        later["spark"] = "ultraviolet".into();
        later["hologram"] = json!({ "on": true });
        assert_eq!(Settings::check(Some(&later)), Err(Newer));
        assert_eq!(Settings::default().write_over(Some(&later)), Err(Newer));
        let file = json!({ "nexmapSettings": FORM + 1, "look": "dark", "settings": later }).to_string();
        assert_eq!(Settings::default().from_file(file.as_bytes()), Err(FileProblem::Newer));

        later["minReader"] = FORM.into();
        let read = Settings::read(Some(&later), None);
        let quieter = Settings { volume: 0.25, ..read };
        let mut expected = later.clone();
        expected["volume"] = json!(0.25);
        // Not even the choice this version has never heard of is lost.
        assert_eq!(quieter.write_over(Some(&later)), Ok(expected));
    }

    #[test]
    fn writing_over_older_settings_brings_them_up_to_date() {
        let old = json!({ "reduceMotion": true, "volume": 0.5, "somethingElse": [1] });
        let read = Settings::read(Some(&old), None);
        let written = read.write_over(Some(&old)).expect("settings of an older form");
        assert_eq!((&written["motion"], &written["form"]), (&json!("less"), &json!(FORM)));
        assert_eq!(written["somethingElse"], json!([1]));
        assert!(written.get("reduceMotion").is_none());
        assert_eq!(Settings::read(Some(&written), None), read);
        assert_eq!(read.write_over(None), Ok(read.write()));
    }

    #[test]
    fn settings_without_a_unit_follow_the_system() {
        let old = json!({ "form": 2, "volume": 0.5 });
        let read = Settings::read(Some(&old), None);
        assert_eq!((read.cable_lengths, read.volume), (CableLengths::System, 0.5));
        let written = Settings { cable_lengths: CableLengths::Feet, ..read }.write_over(Some(&old)).unwrap();
        // 0.3.0 may still use them: it keeps what it does not know.
        assert_eq!((&written["form"], &written["minReader"]), (&json!(FORM), &json!(2)));
        assert_eq!(Settings::read(Some(&written), None).cable_lengths.unit(), LengthUnit::Feet);
    }

    #[test]
    fn settings_without_colours_of_cables_have_the_usual_ones() {
        let old = json!({ "form": 3, "volume": 0.5 });
        let read = Settings::read(Some(&old), None);
        assert!(read.kind_colours && !read.cables_by_kind);
        assert_eq!(read.cable_colours(), usual_colours());
        let odd = json!({ "cableKinds": { "dac": "url(x)", "os2": "#fff", "glue": "#fff", "usb": 3 } });
        let read = Settings::read(Some(&odd), None);
        assert_eq!(read.cable_kinds, [("os2".to_owned(), "#fff".to_owned())].into());
        assert_eq!(read.cable_colours()["os2"], "#fff");
    }

    #[test]
    fn settings_that_say_nothing_of_services_offer_them() {
        let old = json!({ "form": 4, "volume": 0.5 });
        let read = Settings::read(Some(&old), None);
        assert!(read.services && read.room_sounds);
        let without = Settings { services: false, ..read };
        let written = without.write_over(Some(&old)).unwrap();
        assert_eq!((&written["form"], &written["services"]), (&json!(FORM), &json!(false)));
        assert_eq!(Settings::read(Some(&written), None), without);
    }

    #[test]
    fn settings_that_say_nothing_of_floors_offer_them() {
        let old = json!({ "form": 5, "services": false });
        let read = Settings::read(Some(&old), None);
        assert!(read.floors && !read.services);
        let without = Settings { floors: false, ..read };
        let written = without.write_over(Some(&old)).unwrap();
        assert_eq!((&written["form"], &written["floors"]), (&json!(FORM), &json!(false)));
        assert_eq!(Settings::read(Some(&written), None), without);
    }

    #[test]
    fn only_someone_new_is_offered_the_tours() {
        let known = Settings::read(Some(&json!({ "form": 3, "volume": 0.5 })), None);
        assert!(known.tours.contains("diagram") && known.tours.contains("racks"));
        let new = Settings { tours: BTreeSet::new(), ..Settings::default() };
        assert!(Settings::read(Some(&new.write()), None).tours.is_empty());
        let odd = Settings::read(Some(&json!({ "tours": [3, "racks", null, "x".repeat(500)] })), None);
        assert_eq!(odd.tours, ["racks".to_owned()].into());
    }

    #[test]
    fn asking_for_less_motion_in_an_older_version_still_counts() {
        let read = |stored| Settings::read(Some(&stored), None).motion;
        assert_eq!(read(json!({ "reduceMotion": true })), Motion::Subtle);
        // "Off" was only ever what it came with.
        assert_eq!(read(json!({ "reduceMotion": false })), Motion::System);
        assert_eq!(read(json!({ "reduceMotion": true, "motion": "full" })), Motion::Full);
    }

    #[test]
    fn motion_that_is_off_is_reduced_for_versions_that_know_no_off() {
        let off = Settings { motion: Motion::Off, ..Settings::default() }.write();
        assert_eq!(
            (&off["motion"], &off["motionOff"], &off["minReader"]),
            (&json!("less"), &json!(true), &json!(2))
        );
        let read = |stored: &Value| Settings::read(Some(stored), None).motion;
        assert_eq!(read(&off), Motion::Off);
        // An older version keeps what it does not know, and may since have allowed motion.
        let mut since = off.clone();
        since["motion"] = "full".into();
        assert_eq!(read(&since), Motion::Full);
        since["motion"] = "system".into();
        assert_eq!(read(&since), Motion::System);
        let subtle = Settings { motion: Motion::Subtle, ..Settings::read(Some(&since), None) };
        assert_eq!(read(&subtle.write_over(Some(&since)).unwrap()), Motion::Subtle);
        // Its own words still mean what they did.
        assert_eq!(read(&json!({ "form": 4, "motion": "less" })), Motion::Subtle);
        assert_eq!(read(&json!({ "form": 4, "motion": "full" })), Motion::Full);
        for other in Motion::ALL {
            let written = Settings { motion: *other, ..Settings::default() }.write();
            assert_eq!(read(&written), *other);
        }
    }

    #[test]
    fn damaged_values_fall_back_one_at_a_time() {
        let stored = json!({
            "spark": "octarine", "density": 7, "text": null, "grid": ["off"], "snap": "yes",
            "zoomSpeed": 1e300, "volume": -4, "keys": { "canvas::Fit": 3, "canvas::Undo": "ctrl-u" },
            "wheel": "zoom", "somethingNew": { "deep": true },
        });
        let read = Settings::read(Some(&stored), Some(&json!([1, 2])));
        let expected = Settings {
            zoom_speed: ZOOM_SPEEDS.1,
            volume: 0.,
            wheel: Wheel::Zooms,
            keys: [("canvas::Undo".to_owned(), "ctrl-u".to_owned())].into(),
            ..Settings::default()
        };
        assert_eq!(read, expected);
        for broken in [json!(null), json!("x"), json!(3), json!([])] {
            assert_eq!(Settings::read(Some(&broken), Some(&broken)), Settings::default());
        }
    }

    #[test]
    fn resetting_every_section_leaves_only_the_name_and_what_was_agreed() {
        let mut settings = unusual();
        for section in Section::ALL {
            settings.reset(section);
            assert!(settings.is_usual(section));
        }
        let updates = Updates::Automatic;
        let tours = unusual().tours;
        assert_eq!(settings, Settings { name: "Robin".into(), updates, tours, ..Settings::default() });
    }

    #[test]
    fn the_wheel_does_the_other_thing_while_a_key_is_held() {
        let pans = Settings::default();
        assert!(!pans.wheel_zooms(false) && pans.wheel_zooms(true));
        let zooms = Settings { wheel: Wheel::Zooms, ..Settings::default() };
        assert!(zooms.wheel_zooms(false) && !zooms.wheel_zooms(true));
        let reversed = Settings { zoom_reversed: true, ..Settings::default() };
        assert!(pans.zoom_factor(10.) > 1. && reversed.zoom_factor(10.) < 1.);
    }
}
