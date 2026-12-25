//! Areas: racks grouped by where they are. An area is a place of the design, so the tree
//! of places, the colours by location and the lists all say the same.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

use nexmap_engine::LengthUnit;
use nexmap_model::{Document, Id, Location, LocationKind, Rack, RackCable};

use crate::{
    Fleet,
    budget::rack_budget,
    cabling::Lengths,
    mounting::on_wall,
    schedules::{CableRow, Scope, cable_rows},
};

/// What the racks without a place go under.
pub const NOWHERE: &str = "No area yet";

/// Racks that stand together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Area {
    /// `None` for the racks that have no place.
    pub place: Option<Id>,
    /// Its racks, by their place in the row.
    pub racks: Range<usize>,
}

/// The area a rack is in: the nearest room round its place, or that place itself where
/// there is no room, so that the rows of one hall are one area.
pub fn area_of<'a>(document: &'a Document, rack: &Rack) -> Option<&'a Location> {
    let own = document.locations.get(rack.location_id.as_ref()?.as_str())?;
    let mut seen = HashSet::new();
    let mut next = Some(own);
    // A damaged file can have places inside each other.
    while let Some(place) = next.filter(|p| seen.insert(&p.id)) {
        if place.kind == LocationKind::Room {
            return Some(place);
        }
        next = place.parent_id.as_ref().and_then(|id| document.locations.get(id.as_str()));
    }
    Some(own)
}

/// Puts racks that are in their order into their areas, each area where its first rack is
/// and the racks without one at the end. No areas when no rack has a place.
pub(crate) fn grouped<'a>(document: &Document, racks: Vec<&'a Rack>) -> (Vec<&'a Rack>, Vec<Area>) {
    if document.locations.is_empty() {
        return (racks, Vec::new());
    }
    let mut groups: Vec<(Option<&Id>, Vec<&Rack>)> = Vec::new();
    let mut at: HashMap<Option<&Id>, usize> = HashMap::new();
    for rack in racks {
        let place = area_of(document, rack).map(|l| &l.id);
        let index = *at.entry(place).or_insert_with(|| {
            groups.push((place, Vec::new()));
            groups.len() - 1
        });
        groups[index].1.push(rack);
    }
    groups.sort_by_key(|(place, _)| place.is_none());
    let none = groups.iter().all(|(place, _)| place.is_none());
    let mut out = Vec::new();
    let mut areas = Vec::with_capacity(groups.len());
    for (place, racks) in groups {
        let from = out.len();
        out.extend(racks);
        areas.push(Area { place: place.cloned(), racks: from..out.len() });
    }
    (out, if none { Vec::new() } else { areas })
}

/// An area's name.
pub fn name(document: &Document, place: Option<&Id>) -> String {
    let place = place.and_then(|id| document.locations.get(id.as_str()));
    match place {
        Some(place) if !place.name.trim().is_empty() => place.name.trim().to_owned(),
        Some(_) => "Unnamed".into(),
        None => NOWHERE.into(),
    }
}

/// Where an area is, such as "Head office / 1st floor", or nothing for one at the top.
pub fn within(document: &Document, place: Option<&Id>) -> String {
    let mut names = Vec::new();
    let mut next =
        place.and_then(|id| document.locations.get(id.as_str())).and_then(|l| l.parent_id.as_ref());
    while let Some(place) =
        next.and_then(|id| document.locations.get(id.as_str())).filter(|_| names.len() < 12)
    {
        names.push(place.name.trim());
        next = place.parent_id.as_ref();
    }
    names.reverse();
    names.join(" / ")
}

/// Whether a cable's ends are in different areas. Its length cannot be told from the row.
pub fn is_between(fleet: &Fleet, cable: &RackCable) -> bool {
    let area = |id: &Id| {
        let rack = fleet.device(id).filter(|d| fleet.is_mounted(d))?.rack_id.as_ref()?;
        fleet.area_at(fleet.place_of(rack.as_str())?)
    };
    match (area(&cable.a_end.device_id), area(&cable.b_end.device_id)) {
        (Some(a), Some(b)) => a != b,
        _ => false,
    }
}

/// Every cable that leaves one area for another, in file order.
pub fn cables_between(document: &Document, scope: Scope, unit: LengthUnit) -> Vec<CableRow> {
    cable_rows(document, scope, unit).into_iter().filter(CableRow::is_between).collect()
}

/// What an area holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AreaRow {
    pub place: Option<Id>,
    pub name: String,
    /// The places round it.
    pub within: String,
    pub note: String,
    pub colour: Option<String>,
    pub racks: Vec<Id>,
    /// How many of them hang on a wall.
    pub on_wall: usize,
    pub used: i32,
    pub height: i32,
    pub watts: f64,
    pub weight_kg: f64,
    /// Cables to other areas, and how many of those have no length.
    pub runs: usize,
    pub unmeasured: usize,
}

/// Every area with what it holds, in row order. Without areas, nothing.
pub fn area_rows(document: &Document) -> Vec<AreaRow> {
    let fleet = Fleet::new(document);
    let mut rows: Vec<AreaRow> = fleet
        .areas()
        .iter()
        .map(|area| {
            let place = area.place.as_ref().and_then(|id| document.locations.get(id.as_str()));
            let mut row = AreaRow {
                place: area.place.clone(),
                name: name(document, area.place.as_ref()),
                within: within(document, area.place.as_ref()),
                note: place.and_then(|p| p.notes.clone()).unwrap_or_default().trim().to_owned(),
                colour: place.and_then(|p| p.color.clone()),
                ..AreaRow::default()
            };
            for rack in &fleet.racks()[area.racks.clone()] {
                let budget = rack_budget(rack, fleet.gear_in(rack.id.as_str()));
                row.racks.push(rack.id.clone());
                row.on_wall += usize::from(on_wall(rack));
                row.used += budget.used;
                row.height += budget.height;
                row.watts += budget.watts;
                row.weight_kg += budget.weight_kg;
            }
            row
        })
        .collect();
    for cable in document.rack_cables.iter().filter(|c| is_between(&fleet, c)) {
        for end in [&cable.a_end, &cable.b_end] {
            let rack = fleet.device(&end.device_id).and_then(|d| d.rack_id.as_ref());
            let area = rack.and_then(|r| fleet.area_at(fleet.place_of(r.as_str())?));
            if let Some(row) = area.and_then(|i| rows.get_mut(i)) {
                row.runs += 1;
                row.unmeasured += usize::from(cable.length_ft.is_none());
            }
        }
    }
    rows
}

/// Makes a room for racks. Returns its id.
pub fn make(document: &mut Document, name: &str, parent: Option<Id>, colour: Option<String>) -> Id {
    let place =
        Location { parent_id: parent, color: colour, ..Location::new(name.trim(), LocationKind::Room) };
    let id = place.id.clone();
    document.locations.insert(place);
    id
}

/// Gives the racks these places in the row, from left to right.
fn number(document: &mut Document, row: &[Id]) {
    for (i, id) in row.iter().enumerate() {
        let order = Some(i as f64);
        if document.racks.get(id.as_str()).is_some_and(|r| r.order != order) {
            document.racks.update(id.as_str(), |r| r.order = order);
        }
    }
}

/// Puts racks in an area, or in none, before another rack or after the last one there. A
/// rack that is in the area already keeps its own place, such as a row.
///
/// Returns how many cables lost their length, as [`set_place`] does.
pub fn put(document: &mut Document, racks: &[Id], place: Option<&Id>, before: Option<&Id>) -> usize {
    let estimated = estimates(document);
    for id in racks {
        let Some(rack) = document.racks.get(id.as_str()) else { continue };
        if area_of(document, rack).map(|l| &l.id) != place {
            document.racks.update(id.as_str(), |r| r.location_id = place.cloned());
        }
    }
    let fleet = Fleet::new(document);
    let mut row: Vec<Id> = fleet.racks().iter().map(|r| r.id.clone()).collect();
    row.retain(|id| !racks.contains(id));
    let last = || {
        row.iter().rposition(|id| {
            document.racks.get(id.as_str()).is_some_and(|r| area_of(document, r).map(|l| &l.id) == place)
        })
    };
    let at = before.and_then(|b| row.iter().position(|id| id == b)).or_else(|| last().map(|i| i + 1));
    let at = at.unwrap_or(row.len());
    let moved: Vec<Id> = racks.iter().filter(|id| document.racks.contains(id.as_str())).cloned().collect();
    row.splice(at..at, moved);
    number(document, &row);
    let_go(document, estimated)
}

/// Says exactly where a rack is, such as the row of a room. A length that was estimated
/// says nothing once its cable runs between areas, so it goes. Returns how many did.
pub fn set_place(document: &mut Document, rack: &str, place: Option<&Id>) -> usize {
    let estimated = estimates(document);
    document.racks.update(rack, |r| r.location_id = place.cloned());
    let_go(document, estimated)
}

/// The cables whose length is the one that would be estimated.
fn estimates(document: &Document) -> Vec<Id> {
    let fleet = Fleet::new(document);
    let lengths = Lengths::new(&fleet, LengthUnit::default());
    let cables = document.rack_cables.iter().filter(|c| {
        c.length_ft.is_some_and(|feet| lengths.is_estimate(feet, &c.a_end.device_id, &c.b_end.device_id))
    });
    cables.map(|c| c.id.clone()).collect()
}

fn let_go(document: &mut Document, estimated: Vec<Id>) -> usize {
    let fleet = Fleet::new(document);
    let apart = |id: &Id| document.rack_cables.get(id.as_str()).is_some_and(|c| is_between(&fleet, c));
    let gone: Vec<Id> = estimated.into_iter().filter(apart).collect();
    for id in &gone {
        document.rack_cables.update(id.as_str(), |c| c.length_ft = None);
    }
    gone.len()
}

/// Moves a whole area past others along the row. Returns whether it went.
pub fn move_area(document: &mut Document, place: &Id, to: usize) -> bool {
    let fleet = Fleet::new(document);
    let mut areas: Vec<Vec<Id>> = Vec::new();
    let mut from = None;
    for area in fleet.areas() {
        if area.place.as_ref() == Some(place) {
            from = Some(areas.len());
        }
        areas.push(fleet.racks()[area.racks.clone()].iter().map(|r| r.id.clone()).collect());
    }
    // The racks without an area stay at the end.
    let last = fleet.areas().iter().filter(|a| a.place.is_some()).count().saturating_sub(1);
    let (Some(from), to) = (from, to.min(last)) else { return false };
    if from == to {
        return false;
    }
    let area = areas.remove(from);
    areas.insert(to, area);
    number(document, &areas.concat());
    true
}

#[cfg(test)]
mod tests {
    use nexmap_model::DeviceType::Switch;

    use super::*;
    use crate::testing::*;

    fn place(id: &str, kind: LocationKind, parent: Option<&str>) -> Location {
        Location { id: id.into(), parent_id: parent.map(Into::into), ..Location::new(id, kind) }
    }

    /// Racks a to e: a and d in the server room, c in a row of it, b in reception, e nowhere.
    fn office() -> Document {
        let at = |id: &str, place: Option<&str>| Rack { location_id: place.map(Into::into), ..rack(id, 12) };
        let racks = [
            at("e", None),
            at("a", Some("server")),
            at("b", Some("reception")),
            at("c", Some("row")),
            at("d", Some("server")),
        ];
        let gear = |id: &str, rack: &str| nexmap_model::Device {
            rack_id: Some(rack.into()),
            ..with_ports(racked(id, Switch, 1, 1), 3)
        };
        let mut doc = document(
            racks,
            [gear("sa", "a"), gear("sb", "b"), gear("sc", "c"), gear("se", "e")],
            [
                cable("same", ("sa", "sa-0"), ("sc", "sc-0")),
                RackCable { length_ft: None, ..cable("far", ("sa", "sa-1"), ("sb", "sb-1")) },
                cable("out", ("sb", "sb-2"), ("se", "se-2")),
            ],
        );
        doc.locations.extend([
            place("hq", LocationKind::Building, None),
            place("server", LocationKind::Room, Some("hq")),
            place("row", LocationKind::Row, Some("server")),
            place("reception", LocationKind::Room, Some("hq")),
        ]);
        doc
    }

    fn row(doc: &Document) -> Vec<(String, String)> {
        let fleet = Fleet::new(doc);
        let areas = fleet.areas().iter();
        areas
            .map(|a| {
                let racks: Vec<&str> = fleet.racks()[a.racks.clone()].iter().map(|r| r.id.as_str()).collect();
                (name(doc, a.place.as_ref()), racks.join(" "))
            })
            .collect()
    }
    fn pairs(row: &[(String, String)]) -> Vec<(&str, &str)> {
        row.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect()
    }

    #[test]
    fn racks_stand_in_their_rooms_and_those_without_one_at_the_end() {
        let doc = office();
        assert_eq!(pairs(&row(&doc)), [("server", "a c d"), ("reception", "b"), (NOWHERE, "e")]);
        // Without a place on any rack there are no areas, and the row is as it was.
        let mut plain = doc;
        for id in ["a", "b", "c", "d"] {
            plain.racks.update(id, |r| r.location_id = None);
        }
        assert!(row(&plain).is_empty());
        assert_eq!(Fleet::new(&plain).racks()[0].id.as_str(), "e");
    }

    #[test]
    fn places_inside_each_other_in_a_damaged_file_end_the_search() {
        let mut doc = office();
        doc.locations.update("hq", |l| l.parent_id = Some("floor".into()));
        doc.locations.insert(place("floor", LocationKind::Floor, Some("hq")));
        doc.racks.update("e", |r| r.location_id = Some("floor".into()));
        assert_eq!(area_of(&doc, doc.racks.get("e").unwrap()).unwrap().id, "floor".into());
        assert!(within(&doc, Some(&"floor".into())).len() < 200);
        doc.racks.update("e", |r| r.location_id = Some("gone".into()));
        assert!(area_of(&doc, doc.racks.get("e").unwrap()).is_none());
    }

    #[test]
    fn a_rack_goes_into_an_area_where_it_is_let_go() {
        let mut doc = office();
        put(&mut doc, &["b".into()], Some(&"server".into()), Some(&"c".into()));
        assert_eq!(pairs(&row(&doc)), [("server", "a b c d"), (NOWHERE, "e")]);
        // One that only moves along keeps its row.
        put(&mut doc, &["c".into()], Some(&"server".into()), None);
        assert_eq!(pairs(&row(&doc)), [("server", "a b d c"), (NOWHERE, "e")]);
        assert_eq!(doc.racks.get("c").unwrap().location_id, Some("row".into()));
        let new = make(&mut doc, "  Warehouse ", None, None);
        put(&mut doc, &["e".into(), "a".into()], Some(&new), None);
        assert_eq!(pairs(&row(&doc)), [("server", "b d c"), ("Warehouse", "e a")]);
        put(&mut doc, &["a".into()], None, None);
        assert_eq!(pairs(&row(&doc)), [("server", "b d c"), ("Warehouse", "e"), (NOWHERE, "a")]);
    }

    #[test]
    fn an_estimate_goes_when_its_cable_comes_to_run_between_areas() {
        let mut doc = office();
        let estimate =
            Lengths::new(&Fleet::new(&doc), LengthUnit::Metres).between(&"sa".into(), &"sc".into());
        doc.rack_cables.update("same", |c| c.length_ft = estimate);
        doc.rack_cables.insert(cable("measured", ("sa", "sa-2"), ("sc", "sc-2")));
        doc.rack_cables.update("measured", |c| c.length_ft = Some(33.3));
        assert_eq!(put(&mut doc, &["d".into()], Some(&"server".into()), None), 0, "it is there already");
        assert_eq!(put(&mut doc, &["c".into()], Some(&"reception".into()), None), 1);
        let length = |id: &str| doc.rack_cables.get(id).unwrap().length_ft;
        assert_eq!((length("same"), length("measured")), (None, Some(33.3)));
        // And no new one is made up.
        assert_eq!(crate::cabling::fill_lengths(&mut doc.clone(), LengthUnit::Metres), 0);
    }

    #[test]
    fn a_whole_area_moves_past_another() {
        let mut doc = office();
        assert!(move_area(&mut doc, &"reception".into(), 0));
        assert_eq!(pairs(&row(&doc)), [("reception", "b"), ("server", "a c d"), (NOWHERE, "e")]);
        // Not past the racks that have none.
        assert!(move_area(&mut doc, &"reception".into(), 9));
        assert_eq!(pairs(&row(&doc)), [("server", "a c d"), ("reception", "b"), (NOWHERE, "e")]);
        assert!(!move_area(&mut doc, &"reception".into(), 1) && !move_area(&mut doc, &"hq".into(), 0));
    }

    #[test]
    fn cables_between_areas_are_counted_at_both_ends() {
        let doc = office();
        let rows = area_rows(&doc);
        let runs: Vec<_> = rows.iter().map(|r| (r.name.as_str(), r.runs, r.unmeasured)).collect();
        assert_eq!(runs, [("server", 1, 1), ("reception", 2, 1), (NOWHERE, 1, 0)]);
        assert_eq!((rows[0].racks.len(), rows[0].height, rows[0].within.as_str()), (3, 36, "hq"));
        let listed = cables_between(&doc, Scope::Area(Some("server")), LengthUnit::Metres);
        assert_eq!(listed.len(), 1);
        assert_eq!((listed[0].from_area.as_str(), listed[0].to_area.as_str()), ("server", "reception"));
        assert_eq!(listed[0].length, "");
        assert_eq!(cables_between(&doc, Scope::All, LengthUnit::Metres).len(), 2);
    }
}
