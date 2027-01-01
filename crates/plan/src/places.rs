//! Where things are: the tree of sites, buildings, floors, rooms and rows, and
//! what moving or deleting one does to the racks and devices in it.
//!
//! A damaged file can have places inside each other. Every walk here ends all the
//! same, and shows each place once.

use std::{
    cell::OnceCell,
    collections::{HashMap, HashSet},
};

use nexmap_model::{Device, Document, Entities, Id, Location, LocationKind, RoomOutline, Spot, SpotKind};

use crate::{
    colour::{location_chain, location_path},
    text::{natural_cmp, plural},
};

/// Deeper than anything real. It keeps rows from running off the side.
const DEEPEST: usize = 32;
/// As many names as a sentence holds.
const MOST_NAMED: usize = 5;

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

/// What is said of where devices are, the same in the app and in every file made from it: where one
/// stands on a floor plan, or else the place that was set for it or for its rack, and the words that
/// were typed only where there is none of these.
#[derive(Clone, Debug, Default)]
pub struct Located(HashMap<Id, Put>);

#[derive(Clone, Debug)]
struct Put {
    id: Id,
    place: String,
    /// The place, and what is written down where that is another one.
    said: Option<String>,
}

impl Located {
    pub fn of(doc: &Document) -> Self {
        let paths: HashMap<&Id, String> =
            doc.locations.ids().map(|id| (id, path(doc, id).trim().to_owned())).collect();
        // One without a name says nothing.
        let known = |id: &Option<Id>| {
            paths.get_key_value(id.as_ref()?).filter(|(_, p)| !p.is_empty()).map(|(id, _)| *id)
        };
        let mut spots: HashMap<(&SpotKind, &Id), &Spot> = HashMap::new();
        for spot in doc.spots.iter() {
            spots.entry((&spot.what.kind, &spot.what.id)).or_insert(spot);
        }
        let names = OnceCell::new();
        let mut all = HashMap::new();
        for device in doc.devices.iter() {
            let rack = doc.rack_of(device);
            let set = known(&device.location_id).or_else(|| known(&rack?.location_id));
            // What is in a rack stands where that does.
            let spot = spots
                .get(&rack.map_or((&SpotKind::Device, &device.id), |r| (&SpotKind::Rack, &r.id)))
                .copied();
            let Some(place) = spot.and_then(|spot| stands(doc, spot, set, known)).or(set) else { continue };
            let fits = |other: &Id| fits(doc, spot, place, other);
            let words = device.location.as_deref().map(str::trim).filter(|w| !w.is_empty());
            let written = match (set, words) {
                (Some(set), _) if fits(set) => None,
                (Some(set), _) => Some(called_after(doc, place, set, &paths)),
                (None, Some(words)) if is_named(doc, place, words) => None,
                (None, Some(words)) => {
                    let meant = names.get_or_init(|| Names::of(doc)).find(words);
                    meant.is_none_or(|meant| !fits(meant)).then(|| words.to_owned())
                }
                (None, None) => None,
            };
            let (id, place) = (place.clone(), paths[place].clone());
            let said = written.map(|other| format!("{place}, written down for {other}"));
            all.insert(device.id.clone(), Put { id, place, said });
        }
        Self(all)
    }

    /// The place itself. Nothing if none is known, or if it has no name.
    pub fn at(&self, device: &Id) -> Option<&Id> {
        self.0.get(device).map(|put| &put.id)
    }

    /// The place alone, whatever words were typed. Nothing if none is known.
    pub fn put(&self, device: &Id) -> Option<&str> {
        self.0.get(device).map(|put| put.place.as_str())
    }

    /// The place alone or else the words, to list things by it. Nothing if neither is known.
    pub fn heading<'a>(&'a self, device: &'a Device) -> &'a str {
        self.put(&device.id).unwrap_or_else(|| device.location.as_deref().unwrap_or_default().trim())
    }

    /// The same, with what is written down for it if that is somewhere else than it stands.
    pub fn say<'a>(&'a self, device: &'a Device) -> &'a str {
        let said = self.0.get(&device.id).and_then(|put| put.said.as_deref());
        said.unwrap_or_else(|| self.heading(device))
    }
}

/// Whether another place says the same as the one where something is. A place round it is only less
/// exact, and so is where it stands if the other is not drawn.
fn fits(doc: &Document, spot: Option<&Spot>, place: &Id, other: &Id) -> bool {
    let is_in = |spot: &Spot| is_within(doc, other, place) && !is_drawn_below(doc, spot, place, other);
    is_within(doc, place, other) || spot.is_some_and(is_in)
}

/// Words for racks that stand in another place on a floor plan than the one they are set to. Lists of
/// rooms and of the cables between them go by the one that is set, so they say this.
pub fn racks_elsewhere(doc: &Document) -> Option<String> {
    let known = |id: &Option<Id>| {
        let id = &doc.locations.get(id.as_ref()?.as_str())?.id;
        (!path(doc, id).trim().is_empty()).then_some(id)
    };
    let mut spots: HashMap<&Id, &Spot> = HashMap::new();
    for spot in doc.spots.iter().filter(|s| s.what.kind == SpotKind::Rack) {
        spots.entry(&spot.what.id).or_insert(spot);
    }
    let mut all: Vec<(&str, &Id, &Id)> = doc
        .racks
        .iter()
        .filter_map(|rack| {
            let (set, spot) = (known(&rack.location_id)?, *spots.get(&rack.id)?);
            let place = stands(doc, spot, Some(set), known)?;
            (!fits(doc, Some(spot), place, set)).then_some((rack.name.as_str(), set, place))
        })
        .collect();
    all.sort_by(|a, b| natural_cmp(a.0, b.0));
    match all.as_slice() {
        [] => None,
        [(name, set, place)] => Some(format!(
            "{name} is listed in {}, which is set for it, but stands in {} on the floor plan.",
            path(doc, set),
            path(doc, place)
        )),
        many => {
            let named: Vec<&str> = many.iter().map(|m| m.0).take(MOST_NAMED).collect();
            let more = match many.len() - named.len() {
                0 => String::new(),
                n => format!(" and {n} more"),
            };
            Some(format!(
                "{} racks are listed in the room that is set for them, but stand in another one on the floor plan: {}{more}.",
                many.len(),
                named.join(", ")
            ))
        }
    }
}

/// The place that something stands in on a floor plan: the drawn room round it, or else the floor. One
/// that was set and is in there says it more exactly, unless it is drawn and the thing is not in it.
fn stands<'a>(
    doc: &'a Document,
    spot: &Spot,
    set: Option<&'a Id>,
    known: impl Fn(&Option<Id>) -> Option<&'a Id>,
) -> Option<&'a Id> {
    let plan = doc.floor_plans.get(spot.floor_plan_id.as_str())?;
    // The smallest of those round it that have a name, as in [`Document::outline_at`].
    let round = doc.room_outlines.iter().filter(|o| o.floor_plan_id == plan.id && o.contains(spot.at()));
    let named = round.filter_map(|o| Some((o.area(), known(&o.location_id)?)));
    let room = named.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, id)| id);
    let at = room.or_else(|| known(&plan.location_id))?;
    let is_in = |set: &&Id| is_within(doc, set, at) && !is_drawn_below(doc, spot, at, set);
    Some(set.filter(is_in).unwrap_or(at))
}

/// Whether a place, or one between it and where something stands, is drawn on that floor. The thing is
/// not in it then.
fn is_drawn_below(doc: &Document, spot: &Spot, at: &Id, place: &Id) -> bool {
    let chain = location_chain(doc, place);
    let own = |o: &&RoomOutline| o.floor_plan_id == spot.floor_plan_id;
    let drawn: HashSet<&Id> =
        doc.room_outlines.iter().filter(own).filter_map(|o| o.location_id.as_ref()).collect();
    chain.iter().rev().take_while(|l| l.id != *at).any(|l| drawn.contains(&l.id))
}

/// Whether a place is another one, or somewhere in it.
fn is_within(doc: &Document, inner: &Id, outer: &Id) -> bool {
    location_chain(doc, inner).iter().any(|l| l.id == *outer)
}

/// What a second place is called after a first: by its own name if the first is in the
/// same place or is that place, and else in full.
fn called_after(doc: &Document, first: &Id, second: &Id, paths: &HashMap<&Id, String>) -> String {
    let full = paths[second].as_str();
    let above = parent(doc, second).filter(|up| is_within(doc, first, up));
    let own = above.and_then(|up| full.strip_prefix(paths[up].as_str())?.strip_prefix('/'));
    own.unwrap_or(full).to_owned()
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

/// The parts of a place that is written in full, such as "Finch Lane, Ground floor, Reception".
fn parts(words: &str) -> Vec<&str> {
    words.split([',', '/', '>', '\\']).map(str::trim).filter(|part| !part.is_empty()).collect()
}

fn plain_parts(words: &str) -> Vec<String> {
    parts(words).into_iter().map(plainly).collect()
}

/// What the places above one are called, from the top down.
fn above(chain: &[&Location]) -> Vec<String> {
    chain
        .iter()
        .flat_map(|l| plain_parts(&l.name).into_iter().chain(l.code.as_deref().map(plainly)))
        .collect()
}

/// How many of these parts name places from the top down. Places between them may be left out.
fn carried(above: &[String], parts: &[String]) -> usize {
    let mut above = above.iter();
    parts.iter().take_while(|part| above.any(|name| name == *part)).count()
}

/// What is left of a name for something inside a place, without the parts at its front that this
/// place and those above it carry already: "Reception" of "Finch Lane, Ground floor, Reception".
/// All of it, if nothing would be left.
pub fn without_parents<'a>(doc: &Document, parent: &Id, name: &'a str) -> &'a str {
    let own = parts(name);
    let known = carried(&above(&location_chain(doc, parent)), &plain_parts(name));
    match own.get(known) {
        // The part is a slice of the name, so the rest of the name begins where it does.
        Some(first) if known > 0 => name[first.as_ptr() as usize - name.as_ptr() as usize..].trim(),
        _ => name.trim(),
    }
}

/// Whether words name this place.
pub fn is_named(doc: &Document, id: &Id, words: &str) -> bool {
    let plain = plainly(words);
    doc.locations.get(id.as_str()).is_some_and(|place| {
        answers_to(doc, place).any(|name| name == plain)
            || Written::of(doc, place).is_meant(&plain_parts(words))
    })
}

/// A place by its own name and the names of those above it, for words that name them all.
#[derive(Clone, Debug)]
struct Written {
    id: Id,
    own: Vec<String>,
    above: Vec<String>,
}

impl Written {
    fn of(doc: &Document, place: &Location) -> Self {
        let chain = location_chain(doc, &place.id);
        let up = chain.len().saturating_sub(1);
        Self { id: place.id.clone(), own: plain_parts(&place.name), above: above(&chain[..up]) }
    }

    fn is_meant(&self, parts: &[String]) -> bool {
        let Some(front) = parts.strip_suffix(&self.own[..]) else { return false };
        !self.own.is_empty() && !front.is_empty() && carried(&self.above, front) == front.len()
    }
}

/// The places of a design by what they are called.
#[derive(Clone, Debug, Default)]
pub struct Names {
    known: HashMap<String, Option<Id>>,
    /// By the last part of their name.
    written: HashMap<String, Vec<Written>>,
}

impl Names {
    pub fn of(doc: &Document) -> Self {
        // `None` where several places are called the same, so none can be meant.
        let mut known: HashMap<String, Option<Id>> = HashMap::new();
        for place in doc.locations.iter() {
            for name in answers_to(doc, place).collect::<HashSet<_>>() {
                known.entry(name).and_modify(|id| *id = None).or_insert(Some(place.id.clone()));
            }
        }
        let mut written: HashMap<String, Vec<Written>> = HashMap::new();
        for place in doc.locations.iter().filter(|l| l.parent_id.is_some()) {
            let place = Written::of(doc, place);
            if let Some(last) = place.own.last() {
                written.entry(last.clone()).or_default().push(place);
            }
        }
        Self { known, written }
    }

    /// The only place that words name together with places above it.
    fn in_full(&self, words: &str) -> Option<&Id> {
        let parts = plain_parts(words);
        let mut meant = self.written.get(parts.last()?)?.iter().filter(|place| place.is_meant(&parts));
        let first = meant.next()?;
        meant.next().is_none().then_some(&first.id)
    }

    /// The place that is meant by words. `None` if there is none, or more than one.
    pub fn find(&self, words: &str) -> Option<&Id> {
        match self.known.get(&plainly(words)) {
            Some(known) => known.as_ref(),
            None => self.in_full(words),
        }
    }

    /// Whether any place is called that, or several are.
    pub fn knows(&self, words: &str) -> bool {
        self.known.contains_key(&plainly(words)) || self.in_full(words).is_some()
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
        known.known.insert(plainly(words), Some(id.clone()));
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
    use nexmap_model::{DeviceType, FloorPlan, Point, Rack, SpotThing};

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

    #[test]
    fn a_place_that_was_set_is_said_before_the_words() {
        let mut doc = office();
        add_with(&mut doc, DeviceType::Camera, "cam", |d| d.location = Some(" Entrance ".into()));
        let said = |doc: &Document| Located::of(doc).say(doc.devices.get("cam").unwrap()).to_owned();
        assert_eq!(said(&doc), "Entrance");
        doc.devices.update("cam", |d| d.location_id = Some("2".into()));
        assert_eq!(said(&doc), "HQ/A/2");
        // A place that is gone says nothing.
        doc.devices.update("cam", |d| d.location_id = Some("gone".into()));
        assert_eq!(said(&doc), "Entrance");
        assert_eq!(Located::of(&doc).say(doc.devices.get("sw").unwrap()), "HQ/A");
    }

    #[test]
    fn gear_is_where_its_rack_is() {
        let mut doc = office();
        let mut rack = Rack::new("R1", 42);
        rack.location_id = Some("2".into());
        add_with(&mut doc, DeviceType::Server, "srv", |d| {
            (d.rack_id, d.location) = (Some(rack.id.clone()), Some("Closet".into()));
        });
        let said = |doc: &Document| Located::of(doc).say(doc.devices.get("srv").unwrap()).to_owned();
        assert_eq!(said(&doc), "Closet");
        let id = rack.id.clone();
        doc.racks.insert(rack);
        assert_eq!(said(&doc), "HQ/A/2");
        // One with a place of its own is there.
        doc.devices.update("srv", |d| d.location_id = Some("A".into()));
        assert_eq!(said(&doc), "HQ/A");
        // Where only the rack stands on a plan, it is on that floor.
        doc.devices.update("srv", |d| d.location_id = None);
        doc.racks.update(id.as_str(), |r| r.location_id = None);
        let plan = FloorPlan::new(Some("1".into()), 90., 50.);
        let what = SpotThing::rack(id);
        doc.spots.insert(Spot::new(plan.id.clone(), what, Point { x: 9., y: 9. }));
        doc.floor_plans.insert(plan);
        assert_eq!(said(&doc), "HQ/A/1, written down for Closet");
        assert_eq!(Located::of(&doc).put(&"srv".into()), Some("HQ/A/1"));
        doc.devices.update("srv", |d| d.location = None);
        assert_eq!(said(&doc), "HQ/A/1");
    }

    #[test]
    fn a_rack_that_stands_elsewhere_than_it_is_set_is_pointed_out() {
        let mut doc = office();
        let stand = |doc: &mut Document, id: &str, floor: &str| {
            let plan = FloorPlan::new(Some(floor.into()), 90., 50.);
            let what = SpotThing::rack(id.into());
            doc.spots.insert(Spot::new(plan.id.clone(), what, Point { x: 9., y: 9. }));
            doc.floor_plans.insert(plan);
        };
        assert_eq!(racks_elsewhere(&doc), None, "it is on no plan");
        let mut right = doc.clone();
        stand(&mut right, "r", "1");
        assert_eq!(racks_elsewhere(&right), None);
        // A place round the floor is only less exact.
        right.racks.update("r", |r| r.location_id = Some("A".into()));
        assert_eq!(racks_elsewhere(&right), None);
        right.racks.update("r", |r| r.location_id = None);
        assert_eq!(racks_elsewhere(&right), None, "no room is set");

        stand(&mut doc, "r", "2");
        let one = "RK1 is listed in HQ/A/1, which is set for it, but stands in HQ/A/2 on the floor plan.";
        assert_eq!(racks_elsewhere(&doc).as_deref(), Some(one));
        for n in 2..=7 {
            let id = format!("r{n}");
            let rack = Rack::new(format!("RK{n}"), 42);
            doc.racks.insert(Rack { id: id.as_str().into(), location_id: Some("1".into()), ..rack });
            stand(&mut doc, &id, "2");
        }
        let many = racks_elsewhere(&doc).unwrap();
        assert!(many.starts_with("7 racks are listed in the room that is set"), "{many}");
        assert!(many.ends_with(": RK1, RK2, RK3, RK4, RK5 and 2 more."), "{many}");
    }

    #[test]
    fn a_name_loses_only_what_the_places_above_it_carry() {
        let mut doc = office();
        doc.locations.update("HQ", |l| (l.name, l.code) = ("Finch Lane".into(), Some("FL".into())));
        doc.locations.update("1", |l| l.name = "Ground floor".into());
        let floor = Id::from("1");
        for (name, left) in [
            ("Finch Lane, Ground floor, Reception", "Reception"),
            ("finch  lane / a / GROUND floor / Reception", "Reception"),
            ("FL, Reception, left side", "Reception, left side"),
            ("Ground floor", "Ground floor"),
            ("Finch Lane, Ground floor", "Finch Lane, Ground floor"),
            ("Finch Lane Reception", "Finch Lane Reception"),
            ("Reception, Finch Lane", "Reception, Finch Lane"),
            ("Mill Road, Ground floor, Reception", "Mill Road, Ground floor, Reception"),
            (" Reception ", "Reception"),
            (", ", ","),
            ("", ""),
        ] {
            assert_eq!(without_parents(&doc, &floor, name), left, "{name}");
        }
    }

    #[test]
    fn words_that_name_the_places_above_as_well_mean_the_one_inside() {
        use LocationKind::Room;
        let mut doc = office();
        for (id, floor) in [("r1", "1"), ("r2", "2")] {
            let room = Location::new("Reception", Room);
            doc.locations.insert(Location { id: id.into(), parent_id: Some(floor.into()), ..room });
        }
        let names = Names::of(&doc);
        assert_eq!(names.find("HQ, 1, reception"), Some(&"r1".into()));
        assert_eq!(names.find("A > 2 > Reception"), Some(&"r2".into()));
        assert!(is_named(&doc, &"r2".into(), "hq, reception"));
        // One of two, and a place that is somewhere else.
        for words in ["HQ, Reception", "York, Reception", "1, HQ, Reception", ","] {
            assert!(names.find(words).is_none() && !names.knows(words), "{words}");
        }
    }
}
