//! What a word in a rule stands for.

use nexmap_model::{Device, DeviceType};

use super::normal;
use crate::kinds::{named_look, singular};

/// A word that names devices: a role, or a type by any of the names people have for it.
pub(super) struct Term {
    pub word: String,
    /// "every device" is about all of them, whatever their role.
    every: bool,
    /// The types it names, some only with one look: a tablet is no phone.
    kinds: Vec<(DeviceType, Option<&'static str>)>,
}

impl Term {
    pub fn new(text: &str) -> Self {
        let word = normal(text);
        Self { every: matches!(word.as_str(), "device" | "devices"), kinds: kinds(&word), word }
    }

    /// Whether a normalised role says the same as the word.
    pub fn is_role(&self, role: &str) -> bool {
        self.word == role || (!role.is_empty() && self.is_synonym(role, &kinds(role)))
    }

    fn is_synonym(&self, word: &str, kinds: &[(DeviceType, Option<&'static str>)]) -> bool {
        let told_apart = is_told_apart(&self.word) || is_told_apart(word);
        !self.kinds.is_empty() && self.kinds == kinds && (!told_apart || plain(&self.word) == plain(word))
    }

    /// Whether the word names what the device is.
    pub fn is_kind(&self, device: &Device) -> bool {
        self.every
            || device.device_type.as_str() == self.word
            || self.kinds.iter().any(|(kind, look)| {
                *kind == device.device_type
                    && look.is_none_or(|look| device.shown_look().is_some_and(|shown| shown.key == look))
            })
    }

    /// Whether the word names every device of a type, however it looks.
    pub fn covers(&self, kind: &DeviceType) -> bool {
        self.every || kind.as_str() == self.word || self.kinds.contains(&(kind.clone(), None))
    }

    /// Whether a device goes by this word: by its role, or without one by its type.
    pub fn names(&self, device: &Device, role: &str) -> bool {
        if role.is_empty() || self.every { self.is_kind(device) } else { self.is_role(role) }
    }

    /// Whether both words are about the same devices.
    pub fn same(&self, other: &Self) -> bool {
        self.word == other.word || self.is_synonym(&other.word, &other.kinds)
    }
}

/// The word in the singular, without spaces and signs.
fn plain(word: &str) -> String {
    let one = singular(word);
    one.as_deref().unwrap_or(word).chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Words for one sort of a type. Who has NVRs and DVRs, or workstations beside the PCs,
/// means only the one of them.
fn is_told_apart(word: &str) -> bool {
    matches!(plain(word).as_str(), "workstation" | "nvr" | "dvr" | "ids" | "ips" | "website" | "webapp")
}

/// What a word names in a rule. An import guesses, and shows what it made of a word. A rule
/// can move devices with one press, so here a word names only what it surely means.
fn kinds(word: &str) -> Vec<(DeviceType, Option<&'static str>)> {
    let Some(word) = singular(word) else { return Vec::new() };
    match plain(&word).as_str() {
        "smartphone" | "mobilephone" | "cellphone" => vec![(DeviceType::Mobile, Some("phone"))],
        "tablet" => vec![(DeviceType::Mobile, Some("tablet"))],
        "robot" => vec![(DeviceType::Machine, Some("robot"))],
        "till" => vec![(DeviceType::PointOfSale, Some("till"))],
        // Drawn as a provider or as a cloud, and both are what guests may reach.
        "internet" => vec![(DeviceType::Isp, None), (DeviceType::Cloud, Some("internet"))],
        // The app cannot tell which of the switches are of layer 3, and a SAN is as often the
        // network. "Device" is a type of its own to an import, and any device in a rule.
        "l2switch" | "l3switch" | "dwdm" | "cwdm" | "san" | "device" => Vec::new(),
        _ => named_look(&word).map(|(kind, look)| (kind, look.map(|look| look.key))).into_iter().collect(),
    }
}
