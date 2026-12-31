//! What things are called where names are left out, in what stands beside a drawing: a list of
//! links, or what a click shows.

use std::collections::{HashMap, HashSet};

use nexmap_model::{Device, DeviceType, Document, Id, LocationKind, ObjectContent};
use nexmap_plan::redact::plain_port;
use nexmap_rack::Fleet;

use crate::names;

/// What a drawing is called that does not say whose it is.
pub(crate) const TITLE: &str = "Network diagram";

/// "Switch". A kind that somebody wrote could say anything.
pub(crate) fn kind(device: &Device) -> &str {
    match &device.device_type {
        DeviceType::Other(_) => "Device",
        known => known.label(),
    }
}

/// "Switch 3" for each device, the same on every page.
pub(crate) fn numbered(document: &Document) -> HashMap<&Id, String> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    let mut name = |d| {
        let count = counts.entry(kind(d)).or_default();
        *count += 1;
        format!("{} {count}", kind(d))
    };
    document.devices.iter().map(|d| (&d.id, name(d))).collect()
}

/// A, B … Z, AA, AB
pub(crate) fn letters(i: usize) -> String {
    let own = char::from(b'A' + (i % 26) as u8);
    if i < 26 { own.to_string() } else { format!("{}{own}", letters(i / 26 - 1)) }
}

/// The design for a drawing of its racks: "Rack 1" in "Room A". Devices keep their names, as what
/// their fronts look like goes by those too, and the drawing does not write them.
pub(crate) fn racks(document: &Document) -> Document {
    let mut out = document.clone();
    out.project.name.clear();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for row in nexmap_plan::places::tree(document, &HashSet::new()) {
        out.locations.update(row.id.as_str(), |l| {
            let word = match l.kind {
                LocationKind::Site => "Site",
                LocationKind::Building => "Building",
                LocationKind::Floor => "Floor",
                LocationKind::Room => "Room",
                LocationKind::Row => "Row",
                LocationKind::Other(_) => "Place",
            };
            let count = counts.entry(word).or_default();
            l.name = format!("{word} {}", letters(*count));
            (l.notes, l.code) = (None, None);
            *count += 1;
        });
    }
    // In the order that they are drawn in.
    for (i, rack) in Fleet::new(document).racks().iter().enumerate() {
        out.racks.update(rack.id.as_str(), |r| {
            r.name = format!("Rack {}", i + 1);
            (r.site, r.notes) = (None, None);
        });
    }
    for id in document.rack_cables.ids() {
        out.rack_cables.update(id.as_str(), |c| c.label = None);
    }
    // Notes are what somebody wrote on the drawing. A title block says whose it is.
    out.objects.retain(|o| !matches!(&o.content, ObjectContent::Text { role: Some(_), .. }));
    out
}

/// The design for a list that says "Switch 3" and what its ports are.
pub(crate) fn gear(document: &Document) -> Document {
    let mut out = document.clone();
    for (id, name) in numbered(document) {
        out.devices.update(id.as_str(), |d| {
            d.name = name;
            d.interfaces.iter_mut().for_each(|p| p.name = plain_port(&p.name));
        });
    }
    out
}

/// Says that the rules are not there.
pub(crate) fn without_rules(document: &Document) -> Option<String> {
    let count = document.invariants.len() + document.custom_rules.len();
    let are = if count == 1 { "is" } else { "are" };
    (count > 0).then(|| format!("{} {are} left out, as rules name things.", names::plural(count, "rule")))
}
