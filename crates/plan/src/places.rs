//! Where things are: the tree of sites, buildings, floors, rooms and rows, and
//! what moving or deleting one does to the racks and devices in it.
//!
//! A damaged file can have places inside each other. Every walk here ends all the
//! same, and shows each place once.

use std::collections::{HashMap, HashSet};

use nexmap_model::{Document, Entities, Id, Location, LocationKind};

use crate::{
    colour::{location_chain, location_path},
    text::{natural_cmp, plural},
};

/// Deeper than anything real. It keeps rows from running off the side.
const DEEPEST: usize = 32;

/// A place in full, such as "HQ/Floor 1/Room 4", using short codes where set.
pub fn path(doc: &Document, id: &Id) -> String {
    location_path(doc, id)
}

/// Every place with its path, in the order of their paths.
pub fn paths(doc: &Document) -> Vec<(Id, String)> {
    let mut all: Vec<(Id, String)> = doc.locations.ids().map(|id| (id.clone(), path(doc, id))).collect();
    all.sort_by(|a, b| natural_cmp(&a.1, &b.1));
    all
}

/// One place in the tree as it is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: Id,
    pub depth: usize,
    pub has_places: bool,
    /// What stands right here, not in a place inside it.
    pub racks: usize,
    pub devices: usize,
}

fn inside(doc: &Document) -> HashMap<Option<&Id>, Vec<&Location>> {
    let mut inside: HashMap<Option<&Id>, Vec<&Location>> = HashMap::new();
    for l in doc.locations.iter() {
        // One whose parent is gone is shown at the top.
        let parent = l.parent_id.as_ref().filter(|p| doc.locations.contains(p.as_str()));
        inside.entry(parent).or_default().push(l);
    }
    inside
}

/// The tree from the top down. What is in a place that is `closed` is left out.
pub fn tree(doc: &Document, closed: &HashSet<Id>) -> Vec<Row> {
    let inside = inside(doc);
    let count = |ids: &mut dyn Iterator<Item = &Option<Id>>| {
        let mut held: HashMap<Id, usize> = HashMap::new();
        for id in ids.flatten() {
            *held.entry(id.clone()).or_default() += 1;
        }
        held
    };
    let racks = count(&mut doc.racks.iter().map(|r| &r.location_id));
    let devices = count(&mut doc.devices.iter().map(|d| &d.location_id));
    let mut rows = Vec::with_capacity(doc.locations.len());
    let mut seen: HashSet<&Id> = HashSet::new();
    let roots = inside.get(&None).map(Vec::as_slice).unwrap_or_default();
    // Places in a loop hang from no root, but must not vanish, so all are tried.
    for start in roots.iter().copied().chain(doc.locations.iter()) {
        // The flag is for what is under a closed place: passed, but not shown.
        let mut waiting = vec![(start, 0, true)];
        while let Some((l, depth, shown)) = waiting.pop() {
            if !seen.insert(&l.id) {
                continue;
            }
            let children = inside.get(&Some(&l.id)).map(Vec::as_slice).unwrap_or_default();
            if shown {
                rows.push(Row {
                    id: l.id.clone(),
                    depth,
                    has_places: !children.is_empty(),
                    racks: racks.get(&l.id).copied().unwrap_or(0),
                    devices: devices.get(&l.id).copied().unwrap_or(0),
                });
            }
            let shown = shown && !closed.contains(&l.id);
            waiting.extend(children.iter().rev().map(|c| (*c, (depth + 1).min(DEEPEST), shown)));
        }
    }
    rows
}

/// What a new place inside one of `kind` most likely is.
pub fn kind_inside(kind: Option<&LocationKind>) -> LocationKind {
    match kind {
        None => LocationKind::Site,
        Some(LocationKind::Site) => LocationKind::Building,
        Some(LocationKind::Building) => LocationKind::Floor,
        Some(LocationKind::Floor) => LocationKind::Room,
        _ => LocationKind::Row,
    }
}

/// Whether one place can go inside another without ending up inside itself.
pub fn can_go_in(doc: &Document, id: &Id, parent: Option<&Id>) -> bool {
    let Some(parent) = parent else { return true };
    doc.locations.contains(parent.as_str()) && !location_chain(doc, parent).iter().any(|l| l.id == *id)
}

/// Puts a place inside another, or at the top, after `after` or before everything
/// there. Does nothing when it would end up inside itself.
pub fn move_place(doc: &mut Document, id: &Id, parent: Option<&Id>, after: Option<&Id>) {
    if !can_go_in(doc, id, parent) || after == Some(id) {
        return;
    }
    let Some(moved) = doc.locations.get(id.as_str()) else { return };
    let moved = Location { parent_id: parent.cloned(), ..moved.clone() };
    let mut order: Vec<Location> = doc.locations.iter().filter(|l| l.id != *id).cloned().collect();
    let at = match after {
        Some(after) => order.iter().position(|l| l.id == *after).map(|i| i + 1),
        None => order.iter().position(|l| l.parent_id.as_ref() == parent),
    };
    order.insert(at.unwrap_or(order.len()), moved);
    if order.iter().zip(doc.locations.iter()).any(|(a, b)| a != b) {
        let mut locations = Entities::new();
        order.into_iter().for_each(|l| drop(locations.insert(l)));
        doc.locations = locations;
    }
}

/// The places beside one, itself included, in the order they are shown.
pub fn beside<'a>(doc: &'a Document, id: &Id) -> Vec<&'a Id> {
    let inside = inside(doc);
    let all = inside.values().find(|all| all.iter().any(|l| l.id == *id));
    all.into_iter().flatten().map(|l| &l.id).collect()
}

/// The place that one is in, when it still exists.
pub fn parent<'a>(doc: &'a Document, id: &Id) -> Option<&'a Id> {
    let parent = doc.locations.get(id.as_str())?.parent_id.as_ref()?;
    doc.locations.contains(parent.as_str()).then_some(parent)
}

/// What deleting a place does to the rest, in words.
pub fn what_deleting_does(doc: &Document, id: &Id) -> String {
    let places = doc.locations.iter().filter(|l| l.parent_id.as_ref() == Some(id)).count();
    let racks = doc.racks.iter().filter(|r| r.location_id.as_ref() == Some(id)).count();
    let devices = doc.devices.iter().filter(|d| d.location_id.as_ref() == Some(id)).count();
    let held: Vec<String> = [(places, "place"), (racks, "rack"), (devices, "device")]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, one)| plural(n, one))
        .collect();
    let one = places + racks + devices == 1;
    let held = match &held[..] {
        [] => return "Nothing is in it.".into(),
        [all @ .., last] if !all.is_empty() => format!("{} and {last}", all.join(", ")),
        all => all.join(""),
    };
    match parent(doc, id) {
        Some(up) => {
            let verb = if one { "moves" } else { "move" };
            format!("The {held} in it {verb} up to {}. Nothing else is deleted.", path(doc, up))
        }
        None if racks + devices == 0 => {
            format!(
                "The {held} in it {} at the top. Nothing else is deleted.",
                if one { "goes" } else { "go" }
            )
        }
        None if places == 0 => {
            format!("The {held} in it will have no place. Nothing else is deleted.")
        }
        None => format!("Of the {held} in it, places go at the top and the rest will have no place."),
    }
}

/// Deletes a place. What was in it goes to the place it was in. Its outlines on floor plans
/// stay, and belong to no room until somebody says which.
pub fn remove(doc: &mut Document, id: &Id) {
    let up = parent(doc, id).cloned();
    let held = |at: &Option<Id>| at.as_ref() == Some(id);
    let places: Vec<Id> = doc.locations.iter().filter(|l| held(&l.parent_id)).map(|l| l.id.clone()).collect();
    let racks: Vec<Id> = doc.racks.iter().filter(|r| held(&r.location_id)).map(|r| r.id.clone()).collect();
    let devices: Vec<Id> =
        doc.devices.iter().filter(|d| held(&d.location_id)).map(|d| d.id.clone()).collect();
    for place in places {
        doc.locations.update(place.as_str(), |l| l.parent_id = up.clone());
    }
    for rack in racks {
        doc.racks.update(rack.as_str(), |r| r.location_id = up.clone());
    }
    for device in devices {
        doc.devices.update(device.as_str(), |d| d.location_id = up.clone());
    }
    doc.locations.remove(id.as_str());
    doc.forget_places(&[id.clone()].into());
}

/// How to turn locations written as words into places. The words stay as they are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FromWords {
    /// Sites to add.
    pub new: Vec<Location>,
    /// Racks and devices, each with its place.
    pub racks: Vec<(Id, Id)>,
    pub devices: Vec<(Id, Id)>,
}

impl FromWords {
    pub fn is_empty(&self) -> bool {
        self.racks.is_empty() && self.devices.is_empty()
    }

    pub fn apply(&self, doc: &mut Document) {
        for place in &self.new {
            doc.locations.insert(place.clone());
        }
        for (rack, place) in &self.racks {
            doc.racks.update(rack.as_str(), |r| r.location_id = Some(place.clone()));
        }
        for (device, place) in &self.devices {
            doc.devices.update(device.as_str(), |d| d.location_id = Some(place.clone()));
        }
    }

    /// Such as "3 devices and 1 rack".
    pub fn subject(&self) -> String {
        let parts: Vec<String> = [(self.devices.len(), "device"), (self.racks.len(), "rack")]
            .into_iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, one)| plural(n, one))
            .collect();
        parts.join(" and ")
    }
}

/// Words as they are compared, whatever their capitals and spaces.
pub fn plainly(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// What a place answers to: its name, its short code, and its path.
fn answers_to(doc: &Document, place: &Location) -> impl Iterator<Item = String> {
    [Some(plainly(&place.name)), place.code.as_deref().map(plainly), Some(plainly(&path(doc, &place.id)))]
        .into_iter()
        .flatten()
        .filter(|name| !name.is_empty())
}

/// Whether words name this place.
pub fn is_named(doc: &Document, id: &Id, words: &str) -> bool {
    let words = plainly(words);
    doc.locations.get(id.as_str()).is_some_and(|place| answers_to(doc, place).any(|name| name == words))
}

/// The places of a design by what they are called.
#[derive(Clone, Debug, Default)]
pub struct Names(HashMap<String, Option<Id>>);

impl Names {
    pub fn of(doc: &Document) -> Self {
        // `None` where several places are called the same, so none can be meant.
        let mut known: HashMap<String, Option<Id>> = HashMap::new();
        for place in doc.locations.iter() {
            for name in answers_to(doc, place).collect::<HashSet<_>>() {
                known.entry(name).and_modify(|id| *id = None).or_insert(Some(place.id.clone()));
            }
        }
        Self(known)
    }

    /// The place that is meant by words. `None` if there is none, or more than one.
    pub fn find(&self, words: &str) -> Option<&Id> {
        self.0.get(&plainly(words))?.as_ref()
    }

    /// Whether any place is called that, or several are.
    pub fn knows(&self, words: &str) -> bool {
        self.0.contains_key(&plainly(words))
    }
}

/// Finds racks and devices whose location is only words. Those that say the same,
/// whatever their capitals, share a place, and words that name one place there is
/// use that. Nothing that has a place is moved, and a device takes the place of its
/// rack rather than a second one of its own.
pub fn from_words(doc: &Document) -> FromWords {
    let mut known = Names::of(doc);
    let mut plan = FromWords::default();
    let mut place = |words: &Option<String>, new: &mut Vec<Location>| -> Option<Id> {
        let words = words.as_deref().map(str::trim).filter(|w| !w.is_empty())?;
        if let Some(id) = known.find(words) {
            return Some(id.clone());
        }
        let site = Location::new(words, LocationKind::Site);
        let id = site.id.clone();
        known.0.insert(plainly(words), Some(id.clone()));
        new.push(site);
        Some(id)
    };
    for rack in doc.racks.iter().filter(|r| r.location_id.is_none()) {
        if let Some(id) = place(&rack.site, &mut plan.new) {
            plan.racks.push((rack.id.clone(), id));
        }
    }
    let placed: HashSet<&Id> = doc
        .racks
        .iter()
        .filter(|r| r.location_id.is_some() || plan.racks.iter().any(|(id, _)| *id == r.id))
        .map(|r| &r.id)
        .collect();
    for device in doc.devices.iter().filter(|d| d.location_id.is_none()) {
        if device.rack_id.as_ref().is_some_and(|r| placed.contains(r)) {
            continue;
        }
        if let Some(id) = place(&device.location, &mut plan.new) {
            plan.devices.push((device.id.clone(), id));
        }
    }
    plan
}

#[cfg(test)]
mod tests {
    use nexmap_model::{DeviceType, Rack};

    use super::*;
    use crate::testing::add_with;

    fn doc(places: &[(&str, LocationKind, Option<&str>)]) -> Document {
        let mut doc = Document::new("Test");
        for (id, kind, parent) in places {
            let place = Location::new(*id, kind.clone());
            doc.locations.insert(Location { id: (*id).into(), parent_id: parent.map(Into::into), ..place });
        }
        doc
    }

    fn office() -> Document {
        use LocationKind::*;
        let mut doc = doc(&[
            ("HQ", Site, None),
            ("A", Building, Some("HQ")),
            ("1", Floor, Some("A")),
            ("2", Floor, Some("A")),
            ("York", Site, None),
        ]);
        doc.racks.insert(Rack { id: "r".into(), location_id: Some("1".into()), ..Rack::new("RK1", 42) });
        add_with(&mut doc, DeviceType::Switch, "sw", |d| d.location_id = Some("A".into()));
        doc
    }

    fn shown(doc: &Document, closed: &[&str]) -> Vec<String> {
        let closed = closed.iter().map(|c| Id::from(*c)).collect();
        tree(doc, &closed).iter().map(|r| format!("{}{}", "-".repeat(r.depth), r.id)).collect()
    }

    #[test]
    fn the_tree_is_shown_from_the_top() {
        let doc = office();
        assert_eq!(shown(&doc, &[]), ["HQ", "-A", "--1", "--2", "York"]);
        assert_eq!(shown(&doc, &["A"]), ["HQ", "-A", "York"]);
        let rows = tree(&doc, &HashSet::new());
        assert_eq!((rows[1].devices, rows[2].racks, rows[2].has_places), (1, 1, false));
        assert_eq!(path(&doc, &"2".into()), "HQ/A/2");
    }

    #[test]
    fn a_loop_or_a_lost_parent_hides_nothing() {
        use LocationKind::Room;
        let doc = doc(&[("a", Room, Some("b")), ("b", Room, Some("a")), ("c", Room, Some("gone"))]);
        let mut all = shown(&doc, &[]);
        all.sort();
        assert_eq!(all.len(), 3);
        assert!(!path(&doc, &"a".into()).is_empty());
        assert!(!what_deleting_does(&doc, &"a".into()).is_empty());
    }

    #[test]
    fn a_place_moves_with_what_is_in_it_but_never_into_itself() {
        let mut doc = office();
        move_place(&mut doc, &"A".into(), Some(&"York".into()), None);
        assert_eq!(shown(&doc, &[]), ["HQ", "York", "-A", "--1", "--2"]);
        let before = doc.clone();
        move_place(&mut doc, &"A".into(), Some(&"2".into()), None);
        assert!(!can_go_in(&doc, &"A".into(), Some(&"A".into())));
        assert_eq!(doc, before);
        move_place(&mut doc, &"1".into(), Some(&"A".into()), Some(&"2".into()));
        move_place(&mut doc, &"York".into(), None, None);
        assert_eq!(shown(&doc, &[]), ["York", "-A", "--2", "--1", "HQ"]);
    }

    #[test]
    fn deleting_a_place_loses_only_that_place() {
        let mut doc = office();
        let a = Id::from("A");
        assert_eq!(
            what_deleting_does(&doc, &a),
            "The 2 places and 1 device in it move up to HQ. Nothing else is deleted."
        );
        remove(&mut doc, &a);
        assert_eq!(shown(&doc, &[]), ["HQ", "-1", "-2", "York"]);
        assert_eq!(doc.devices.get("sw").unwrap().location_id, Some("HQ".into()));
        assert_eq!(doc.racks.get("r").unwrap().location_id, Some("1".into()));
        assert_eq!(what_deleting_does(&doc, &"York".into()), "Nothing is in it.");
    }

    #[test]
    fn words_become_places_once_and_nothing_is_overwritten() {
        let mut doc = office();
        for (id, site) in [("r1", "Leeds"), ("r2", " leeds "), ("r3", "")] {
            doc.racks.insert(Rack { id: id.into(), site: Some(site.into()), ..Rack::new(id, 42) });
        }
        add_with(&mut doc, DeviceType::Server, "own", |d| d.location = Some("hq/a/2".into()));
        add_with(&mut doc, DeviceType::Server, "racked", |d| {
            (d.location, d.rack_id) = (Some("Bath".into()), Some("r1".into()));
        });
        add_with(&mut doc, DeviceType::Server, "placed", |d| {
            (d.location, d.location_id) = (Some("Leeds".into()), Some("York".into()));
        });
        let plan = from_words(&doc);
        assert_eq!(plan.new.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Leeds"]);
        assert_eq!(plan.subject(), "1 device and 2 racks");
        plan.apply(&mut doc);
        assert_eq!(doc.devices.get("own").unwrap().location_id, Some("2".into()));
        assert_eq!(doc.devices.get("placed").unwrap().location_id, Some("York".into()));
        assert_eq!(doc.racks.get("r2").unwrap().site.as_deref(), Some(" leeds "));
        assert!(from_words(&doc).is_empty());
    }
}
