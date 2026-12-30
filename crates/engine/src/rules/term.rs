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
        self.word == role || (!self.kinds.is_empty() && !role.is_empty() && kinds(role) == self.kinds)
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
        self.word == other.word || (!self.kinds.is_empty() && self.kinds == other.kinds)
    }
}

fn kinds(word: &str) -> Vec<(DeviceType, Option<&'static str>)> {
    let Some(word) = singular(word) else { return Vec::new() };
    let plain: String = word.chars().filter(|c| c.is_alphanumeric()).collect();
    match plain.as_str() {
        // A person who says phone may mean either.
        "phone" | "telephone" => vec![(DeviceType::IpPhone, None), (DeviceType::Mobile, Some("phone"))],
        "smartphone" | "mobilephone" | "cellphone" => vec![(DeviceType::Mobile, Some("phone"))],
        "tablet" => vec![(DeviceType::Mobile, Some("tablet"))],
        // "Device" is a type of its own to an import. In a rule it is any device.
        "device" => Vec::new(),
        _ => named_look(&word).map(|(kind, look)| (kind, look.map(|look| look.key))).into_iter().collect(),
    }
}
