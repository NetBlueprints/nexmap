//! A copy of a design to draw from when names are left out: what stands where and what is joined
//! to what, and nobody's words.
//!
//! It is the safe copy, so a name that is not wanted is not there to be written, neither by what
//! draws today nor by what is added later. Unlike the safe copy it keeps the addresses, which have a
//! switch of their own, and what somebody wrote or put on the drawing itself.

use std::collections::{HashMap, HashSet};

use nexmap_model::*;

use crate::{
    redact::{Ids, In, Real, RedactOptions, copy},
    sites::{OUR_ZONE, is_site_zone},
    text::natural_cmp,
};

pub struct Nameless {
    pub document: Document,
    ids: Ids,
    /// What places are called that were only written in words, by those words.
    written: HashMap<String, String>,
}

/// A, B … Z, AA, AB. A number would look like the real one of a VLAN or a floor.
pub fn letters(i: usize) -> String {
    let own = char::from(b'A' + (i % 26) as u8);
    if i < 26 { own.to_string() } else { format!("{}{own}", letters(i / 26 - 1)) }
}

fn word(text: &str) -> String {
    text.trim().to_lowercase()
}

impl Nameless {
    pub fn of(doc: &Document) -> Self {
        Self::made(doc, RedactOptions::default())
    }

    /// With the plans of its floors and the pictures under them, for a drawing of a floor. What is
    /// written on such a picture stays.
    pub fn with_floors(doc: &Document) -> Self {
        let floors =
            RedactOptions { keep_floor_plans: true, keep_floor_pictures: true, ..Default::default() };
        Self::made(doc, floors)
    }

    fn made(doc: &Document, options: RedactOptions) -> Self {
        let mut ids = Ids::numbered();
        // An address that is the name of a port is a name, and goes as one.
        let address = |text: &Option<String>, place| text.clone().filter(|_| place == In::Field);
        let mut document = copy(doc, options, &mut ids, &Real::default(), address).document;
        document.project.name = String::new();
        // In the order that people see them in.
        let mut names = (0..).map(|i| format!("Place {}", letters(i)));
        // Each kind has letters of its own, so that a drawing of rooms begins at A and nobody looks
        // for the ones that are missing.
        let mut taken: HashMap<&str, usize> = HashMap::new();
        for row in crate::places::tree(doc, &HashSet::new()) {
            let Some(id) = ids.get(&row.id) else { continue };
            let word = match doc.locations.get(row.id.as_str()).map(|l| &l.kind) {
                Some(LocationKind::Site) => "Site",
                Some(LocationKind::Building) => "Building",
                Some(LocationKind::Floor) => "Floor",
                Some(LocationKind::Room) => "Room",
                Some(LocationKind::Row) => "Row",
                _ => "Place",
            };
            let name = if word == "Place" {
                names.next().unwrap_or_default()
            } else {
                let i = taken.entry(word).or_default();
                *i += 1;
                format!("{word} {}", letters(*i - 1))
            };
            document.locations.update(id.as_str(), |l| l.name = name);
        }
        let mut it = Self { document, ids, written: HashMap::new() };
        it.places_in_words(doc, names);
        it.objects(doc);
        let views: Vec<Id> = it.document.views.ids().cloned().collect();
        for (i, (id, was)) in views.iter().zip(doc.views.iter()).enumerate() {
            it.document.views.update(id.as_str(), |v| {
                (v.name, v.camera) = (format!("View {}", letters(i)), was.camera);
            });
        }
        it
    }

    pub fn id(&self, id: &Id) -> Option<Id> {
        self.ids.get(id)
    }

    /// What a place written in words is called.
    pub fn written(&self, text: &str) -> Option<&str> {
        self.written.get(&word(text)).map(String::as_str)
    }

    /// "Head Office, First" says two places, one in the other, and what is said of others may be
    /// only the first of them.
    fn places_in_words(&mut self, doc: &Document, mut names: impl Iterator<Item = String>) {
        let of_devices = doc.devices.iter().filter_map(|d| d.location.as_deref());
        let mut texts: Vec<&str> =
            of_devices.chain(doc.racks.iter().filter_map(|r| r.site.as_deref())).collect();
        texts.sort_by(|a, b| natural_cmp(a, b));
        texts.dedup();
        // A name that is also in the list of places is that place, unless two share it.
        let mut called: HashMap<String, usize> = HashMap::new();
        doc.locations.iter().for_each(|l| *called.entry(word(&l.name)).or_default() += 1);
        for l in doc.locations.iter() {
            let once = called.get(&word(&l.name)) == Some(&1);
            let own = self.ids.get(&l.id).and_then(|id| self.document.locations.get(id.as_str()));
            if let Some(own) = own.filter(|_| once) {
                self.written.insert(word(&l.name), own.name.clone());
            }
        }
        for text in texts.into_iter().filter(|t| !t.trim().is_empty()) {
            let mut said: Vec<String> = Vec::new();
            let ends = text.match_indices(',').map(|(at, _)| at).chain([text.len()]);
            for end in ends {
                let up_to = word(&text[..end]);
                let own = match self.written.get(&up_to) {
                    Some(known) => known.clone(),
                    None => {
                        said.extend(names.next());
                        said.join(", ")
                    }
                };
                said = own.split(", ").map(str::to_owned).collect();
                self.written.insert(up_to, own);
            }
        }
        for d in doc.devices.iter() {
            let place = d.location.as_deref().and_then(|t| self.written.get(&word(t))).cloned();
            if let Some(id) = self.ids.get(&d.id) {
                self.document.devices.update(id.as_str(), |own| own.location = place);
            }
        }
        for r in doc.racks.iter() {
            let place = r.site.as_deref().and_then(|t| self.written.get(&word(t))).cloned();
            if let Some(id) = self.ids.get(&r.id) {
                self.document.racks.update(id.as_str(), |own| own.site = place);
            }
        }
    }

    /// Notes, zones and pictures stay, as somebody put them on the drawing. What we wrote there from
    /// the design does not: a title block says whose it is.
    fn objects(&mut self, doc: &Document) {
        self.document.objects.retain(|_| false);
        for o in doc.objects.iter() {
            let mut own = o.clone();
            if matches!(own.content, ObjectContent::Unknown { .. }) {
                continue;
            }
            if let ObjectContent::Text { role, anchor, rack_scope, .. } = &mut own.content {
                if role.is_some() {
                    continue;
                }
                if let Some(rack) = rack_scope {
                    let Some(new) = self.ids.get(rack) else { continue };
                    *rack = new;
                }
                if let Some(Anchor::Device { id }) = anchor {
                    match self.ids.get(id) {
                        Some(new) => *id = new,
                        None => *anchor = None,
                    }
                }
            }
            own.id = self.ids.add(&o.id);
            if is_site_zone(&o.id) {
                // Drawn round a place by tidying, so its label is the name of that place.
                own.id = format!("{OUR_ZONE}{}", own.id).into();
                if let ObjectContent::Shape { label, .. } = &mut own.content {
                    let place =
                        o.id.as_str().strip_prefix(OUR_ZONE).and_then(|key| key.strip_prefix("place:"));
                    let place = place.and_then(|id| self.ids.get(&Id::from(id)));
                    let place = place.and_then(|id| self.document.locations.get(id.as_str()));
                    let written = label.as_deref().and_then(|text| self.written(text));
                    *label = place.map(|l| l.name.clone()).or(written.map(str::to_owned));
                }
            }
            own.layer_id = self.ids.get(&o.layer_id).unwrap_or(own.layer_id);
            (own.group_id, own.other) = (None, Other::new());
            self.document.objects.insert(own);
        }
    }
}
