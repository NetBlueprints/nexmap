//! Rooms that are only written down as words, as a list of equipment brings them. Words that
//! say what a room is called mean that room, whatever their capitals and spaces.

use std::{
    cell::OnceCell,
    collections::{HashMap, HashSet},
};

use nexmap_model::{Document, Id, SpotKind, SpotThing};
use nexmap_plan::{
    colour::location_chain,
    places::{self, Names},
    text::natural_cmp,
};

/// The place a thing was given, when that still exists.
pub(crate) fn given<'a>(doc: &'a Document, what: &SpotThing) -> Option<&'a Id> {
    let id = match what.kind {
        SpotKind::Device => doc.devices.get(what.id.as_str())?.location_id.as_ref(),
        SpotKind::Rack => doc.racks.get(what.id.as_str())?.location_id.as_ref(),
        SpotKind::Other(_) => None,
    }?;
    doc.locations.contains(id.as_str()).then_some(id)
}

/// The words that say where a thing is, when it was given no place.
pub fn words<'a>(doc: &'a Document, what: &SpotThing) -> Option<&'a str> {
    if given(doc, what).is_some() {
        return None;
    }
    let words = match what.kind {
        SpotKind::Device => doc.devices.get(what.id.as_str())?.location.as_deref(),
        SpotKind::Rack => doc.racks.get(what.id.as_str())?.site.as_deref(),
        SpotKind::Other(_) => None,
    };
    words.map(str::trim).filter(|w| !w.is_empty())
}

/// Where each thing of a design belongs, by the place it was given or by words that name one.
pub struct Homes<'a> {
    doc: &'a Document,
    /// Most designs have no words, and need no list of names.
    names: OnceCell<Names>,
}

impl<'a> Homes<'a> {
    pub fn new(doc: &'a Document) -> Self {
        Self { doc, names: OnceCell::new() }
    }

    pub(crate) fn names(&self) -> &Names {
        self.names.get_or_init(|| Names::of(self.doc))
    }

    pub fn of(&self, what: &SpotThing) -> Option<&Id> {
        given(self.doc, what).or_else(|| self.names().find(words(self.doc, what)?))
    }

    /// Whether a thing belongs in a place, or in something that is in it.
    pub fn belongs(&self, what: &SpotThing, room: &Id) -> bool {
        let at = self.of(what);
        at.is_some_and(|at| at == room || location_chain(self.doc, at).iter().any(|l| l.id == *room))
    }
}

/// A room that things say they are in, and that the design does not have.
#[derive(Clone, Debug, PartialEq)]
pub struct Unknown {
    /// As it is written most often.
    pub name: String,
    pub things: Vec<SpotThing>,
}

/// All of those, with the most things first.
pub fn unknown_rooms(doc: &Document, homes: &Homes) -> Vec<Unknown> {
    let mut all: HashMap<String, (HashMap<&str, usize>, Vec<SpotThing>)> = HashMap::new();
    // What is in a rack is where its rack is.
    for device in doc.devices.iter().filter(|d| doc.rack_of(d).is_none()) {
        let what = SpotThing::device(device.id.clone());
        let Some(words) = words(doc, &what).filter(|w| !homes.names().knows(w)) else { continue };
        let (spellings, things) = all.entry(places::plainly(words)).or_default();
        *spellings.entry(words).or_default() += 1;
        things.push(what);
    }
    let mut out: Vec<Unknown> = all
        .into_values()
        .filter_map(|(spellings, things)| {
            let most = spellings.into_iter().max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)))?;
            Some(Unknown { name: most.0.split_whitespace().collect::<Vec<_>>().join(" "), things })
        })
        .collect();
    out.sort_by(|a, b| b.things.len().cmp(&a.things.len()).then_with(|| natural_cmp(&a.name, &b.name)));
    out
}

/// Gives a room to all whose words mean it. They stay as they are written.
pub(crate) fn take_up(doc: &mut Document, room: &Id) {
    let names = Names::of(doc);
    let means = |what: &SpotThing| words(doc, what).and_then(|w| names.find(w)) == Some(room);
    let racks: Vec<SpotThing> =
        doc.racks.iter().map(|r| SpotThing::rack(r.id.clone())).filter(|w| means(w)).collect();
    let loose = doc.devices.iter().filter(|d| doc.rack_of(d).is_none());
    let devices: HashSet<Id> =
        loose.map(|d| SpotThing::device(d.id.clone())).filter(|w| means(w)).map(|w| w.id).collect();
    for rack in &racks {
        let _ = crate::placing::accept(doc, rack, room);
    }
    for id in devices {
        doc.devices.update(id.as_str(), |d| d.location_id = Some(room.clone()));
    }
}
