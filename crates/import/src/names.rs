//! Finding the one device a name means.

use std::collections::HashMap;

use nexmap_model::Device;

/// Looks devices up by name, whatever order they are in.
///
/// A unique exact name wins. Otherwise case and runs of spaces are ignored, and
/// the match must still be unique: guessing could cable the wrong box.
pub(crate) struct NameIndex<'a> {
    exact: HashMap<&'a str, Vec<&'a Device>>,
    loose: HashMap<String, Vec<&'a Device>>,
}

pub(crate) enum NameMatch<'a> {
    Found(&'a Device),
    Missing,
    Ambiguous(&'a [&'a Device]),
}

impl<'a> NameIndex<'a> {
    pub fn new(devices: impl Iterator<Item = &'a Device>) -> Self {
        let mut index = Self { exact: HashMap::new(), loose: HashMap::new() };
        for device in devices {
            index.exact.entry(device.name.trim()).or_default().push(device);
            index.loose.entry(loose_key(&device.name)).or_default().push(device);
        }
        index
    }

    pub fn find(&self, name: &str) -> NameMatch<'_> {
        let found = self.exact.get(name.trim()).or_else(|| self.loose.get(&loose_key(name)));
        match found.map(Vec::as_slice) {
            None | Some([]) => NameMatch::Missing,
            Some([one]) => NameMatch::Found(one),
            Some(many) => NameMatch::Ambiguous(many),
        }
    }
}

fn loose_key(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// `"core" matches 2 devices: core (Router, HQ) and CORE (Switch)`.
pub(crate) fn describe_ambiguous(name: &str, matches: &[&Device]) -> String {
    // A few are enough to tell them apart, and a crafted file may have thousands.
    const LISTED: usize = 5;
    let each: Vec<String> = matches
        .iter()
        .take(LISTED)
        .map(|d| {
            let about = [Some(d.device_type.label()), d.location.as_deref(), d.management_ip.as_deref()];
            let about: Vec<&str> = about.into_iter().flatten().filter(|t| !t.is_empty()).collect();
            format!("{} ({})", d.name, about.join(", "))
        })
        .collect();
    let more = match matches.len().saturating_sub(LISTED) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    format!("\"{name}\" matches {} devices: {}{more}", matches.len(), each.join("; "))
}
