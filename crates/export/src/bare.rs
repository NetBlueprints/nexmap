//! What things are called where names are left out, in what stands beside a drawing: a list of
//! links, or what a click shows.

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    sync::Arc,
};

use nexmap_model::{Device, DeviceType, Document, Id, LocationKind, ObjectContent};
use nexmap_plan::{
    colour::{ColourBy, ColourView, Tag},
    redact::plain_port,
    sites::is_site_zone,
};
use nexmap_rack::Fleet;

use crate::{diagram::DiagramOptions, draw::Item, names};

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

/// New ids for the things in one file. The own ones can hold words: a zone that tidying drew has a
/// place in its id, and a design from another program has ids that somebody chose.
#[derive(Default)]
pub(crate) struct Ids(HashMap<String, String>);

impl Ids {
    /// The same for the same thing, whether it is drawn or only spoken of.
    pub fn of(&mut self, id: &str) -> String {
        let next = self.0.len() + 1;
        self.0.entry(id.to_owned()).or_insert_with(|| format!("n{next}")).clone()
    }

    pub fn renew(&mut self, items: &mut [Item]) {
        for item in items {
            if let Item::Group(group) = item {
                group.id = group.id.take().map(|id| self.of(&id));
                self.renew(&mut group.items);
            }
        }
    }
}

/// A, B … Z, AA, AB
pub(crate) fn letters(i: usize) -> String {
    let own = char::from(b'A' + (i % 26) as u8);
    if i < 26 { own.to_string() } else { format!("{}{own}", letters(i / 26 - 1)) }
}

/// What each place is called, the same in every drawing and list: "Room A".
pub(crate) struct Places(HashMap<String, String>);

impl Places {
    pub fn of(document: &Document) -> Self {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        let mut next = |word| {
            let count = counts.entry(word).or_default();
            *count += 1;
            format!("{word} {}", letters(*count - 1))
        };
        let mut out = HashMap::new();
        let mut called: HashMap<String, Vec<String>> = HashMap::new();
        for row in nexmap_plan::places::tree(document, &HashSet::new()) {
            let Some(l) = document.locations.get(row.id.as_str()) else { continue };
            let own = next(match l.kind {
                LocationKind::Site => "Site",
                LocationKind::Building => "Building",
                LocationKind::Floor => "Floor",
                LocationKind::Room => "Room",
                LocationKind::Row => "Row",
                LocationKind::Other(_) => "Place",
            });
            called.entry(l.name.trim().to_lowercase()).or_default().push(own.clone());
            out.insert(format!("place:{}", l.id), own);
        }
        // Some are only written in words. "Head Office, First" may count as "Head Office".
        let of_devices = document.devices.iter().filter_map(|d| d.location.as_deref());
        let of_racks = document.racks.iter().filter_map(|r| r.site.as_deref());
        let mut texts: Vec<String> = of_devices.chain(of_racks).map(|t| t.trim().to_lowercase()).collect();
        texts.sort();
        texts.dedup();
        let commas =
            |t: &String| t.match_indices(',').map(|(at, _)| t[..at].trim().to_owned()).collect::<Vec<_>>();
        let parts: Vec<String> = texts.iter().flat_map(commas).collect();
        for text in texts.into_iter().chain(parts).filter(|t| !t.is_empty()) {
            // The name of a place in the list is that place, unless two share it.
            let known = called.get(&text).filter(|own| own.len() == 1).map(|own| own[0].clone());
            out.entry(format!("text:{text}")).or_insert_with(|| known.unwrap_or_else(|| next("Place")));
        }
        Self(out)
    }

    /// By the key of a group of devices, as pages, legends and the zones that tidying drew have it.
    pub fn said(&self, key: &str) -> String {
        let key = key.strip_prefix("loc:").map_or(Cow::Borrowed(key), |id| format!("place:{id}").into());
        self.0.get(&*key).cloned().unwrap_or_else(|| "Place".into())
    }
}

/// What a diagram is drawn from. Without names that is a design without a project, an author and
/// title blocks, as those say whose it is. Notes and zones are what somebody wrote on the drawing.
pub(crate) fn drawn<'a>(
    document: &'a Document,
    options: &'a DiagramOptions,
) -> (Cow<'a, Document>, Cow<'a, DiagramOptions>) {
    if options.labels {
        return (Cow::Borrowed(document), Cow::Borrowed(options));
    }
    let mut out = document.clone();
    out.project.name.clear();
    out.objects.retain(|o| !is_block(&o.content));
    let zones: Vec<Id> = out.objects.ids().filter(|id| is_site_zone(id)).cloned().collect();
    let places = Places::of(document);
    for id in zones {
        // Its label is the name of the place that it was drawn round.
        let key = id.as_str().split_once(':').map_or("", |(_, key)| key);
        out.objects.update(id.as_str(), |o| {
            if let ObjectContent::Shape { label, .. } = &mut o.content {
                *label = Some(places.said(key));
            }
        });
    }
    (Cow::Owned(out), Cow::Owned(DiagramOptions { author: String::new(), ..options.clone() }))
}

/// Whether we wrote it from the design.
fn is_block(content: &ObjectContent) -> bool {
    matches!(content, ObjectContent::Text { role: Some(_), .. })
}

/// Says the groups of a legend without names: "VLAN A", as "VLAN 1" would look like a real one.
pub(crate) fn legend(view: &mut ColourView, document: &Document) {
    let word = match view.by {
        ColourBy::Vlan => "VLAN",
        ColourBy::Subnet => "Subnet",
        ColourBy::Vendor => "Maker",
        ColourBy::Site | ColourBy::Location => "",
        // We chose these words.
        ColourBy::Status | ColourBy::Cable => return,
    };
    let places = word.is_empty().then(|| Places::of(document));
    let mut said: HashMap<String, String> = HashMap::new();
    for (i, group) in view.groups.iter_mut().enumerate() {
        group.detail = None;
        group.label =
            places.as_ref().map_or_else(|| format!("{word} {}", letters(i)), |all| all.said(&group.key));
        said.insert(group.key.clone(), group.label.clone());
    }
    if places.is_some() {
        // "Site B" before "Site AA".
        view.groups.sort_by_cached_key(|g| {
            let word = g.label.split(' ').next().unwrap_or_default().to_owned();
            (word, g.label.len(), g.label.clone())
        });
    }
    let mut made: HashMap<*const Tag, Arc<Tag>> = HashMap::new();
    for tag in view.devices.values_mut().chain(view.links.values_mut()) {
        let new = made.entry(Arc::as_ptr(tag)).or_insert_with(|| {
            let mut new = Tag::clone(tag);
            let several = new.marks.len() > 1;
            for mark in &mut new.marks {
                let label = said.get(&mark.key).cloned().unwrap_or_default();
                // Of several side by side only the letter fits, as only the number did.
                let short = label.rsplit(' ').next().filter(|_| several).map(str::to_owned);
                mark.text = short.unwrap_or(label);
            }
            new.names =
                new.marks.iter().filter_map(|m| said.get(&m.key).cloned()).collect::<Vec<_>>().join(", ");
            Arc::new(new)
        });
        *tag = Arc::clone(new);
    }
}

/// The design for a drawing of its racks: "Rack 1" in "Room A". Devices keep their names, as what
/// their fronts look like goes by those too, and the drawing does not write them.
pub(crate) fn racks(document: &Document) -> Document {
    let mut out = document.clone();
    out.project.name.clear();
    let places = Places::of(document);
    for id in document.locations.ids() {
        out.locations.update(id.as_str(), |l| {
            l.name = places.said(&format!("place:{id}"));
            (l.notes, l.code) = (None, None);
        });
    }
    // In the order that they are drawn in.
    for (i, rack) in Fleet::new(document).racks().iter().enumerate() {
        out.racks.update(rack.id.as_str(), |r| {
            r.name = format!("Rack {}", i + 1);
            (r.site, r.notes) = (None, None);
        });
    }
    // What a part is called is written on it.
    for d in document.devices.iter().filter(|d| !d.parts.is_empty()) {
        out.devices.update(d.id.as_str(), |d| d.parts.iter_mut().for_each(|p| p.name = None));
    }
    for id in document.rack_cables.ids() {
        out.rack_cables.update(id.as_str(), |c| c.label = None);
    }
    // Notes are what somebody wrote on the drawing. A title block says whose it is.
    out.objects.retain(|o| !is_block(&o.content));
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

#[cfg(test)]
mod tests {
    use nexmap_plan::{colour::colour_view, sites::Level};

    use super::*;
    use crate::pages::{Pages, PdfOptions, build};

    #[test]
    fn a_place_is_called_the_same_on_its_page_and_in_the_legend() {
        let design = nexmap_plan::sites::example::enterprise();
        let mut view = colour_view(&design, ColourBy::Site, None);
        legend(&mut view, &design);
        let said: Vec<&str> = view.groups.iter().map(|g| g.label.as_str()).collect();
        assert!(said.len() > 5 && said.starts_with(&["Site A", "Site B"]), "{said:?}");
        let options = DiagramOptions { labels: false, ..Default::default() };
        let print = PdfOptions { pages: Pages::Sites(Level::Site), ..Default::default() };
        let pages = build(&design, &options, &print).infos;
        assert!(said.iter().all(|name| pages.iter().any(|p| p.title == *name)), "{said:?}");
        let (split, places) = (nexmap_plan::sites::split(&design, Level::Site), Places::of(&design));
        for group in split.groups.iter().filter(|g| g.has_place()) {
            assert!(group.devices.iter().all(|id| view.devices[id].names == places.said(&group.key)));
        }
    }
}
