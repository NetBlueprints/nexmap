//! What is in a room, a floor or any other place, for an export of only that. A thing is where it
//! was put, where its rack is, or where it stands on a floor plan.

use std::collections::{HashMap, HashSet};

use gpui_kit::SharedString;
use nexmap_ground::{sheet::Sheet, written::Homes};
use nexmap_model::{Document, Id, LocationKind, SpotKind, SpotThing};
use nexmap_plan::{colour::location_chain, places};
use nexmap_rack::areas;

/// The devices of each place that has some, with those of the places inside it.
pub(super) struct Rooms<'a> {
    design: &'a Document,
    held: HashMap<&'a Id, HashSet<&'a Id>>,
}

impl<'a> Rooms<'a> {
    pub fn of(design: &'a Document) -> Self {
        let homes = Homes::new(design);
        // The rooms and floors that things stand in, as drawn.
        let mut stands: HashMap<(&SpotKind, &Id), Vec<&Id>> = HashMap::new();
        for plan in design.floor_plans.iter() {
            let Some(sheet) = Sheet::new(design, &plan.id) else { continue };
            for spot in &sheet.spots {
                let room = sheet.room_at(spot.at()).and_then(|r| r.outline.location_id.as_ref());
                let at = stands.entry((&spot.what.kind, &spot.what.id)).or_default();
                at.extend(room.into_iter().chain(&plan.location_id));
            }
        }
        let mut held: HashMap<&Id, HashSet<&Id>> = HashMap::new();
        for device in design.devices.iter() {
            let what = match design.rack_of(device) {
                Some(rack) => SpotThing::rack(rack.id.clone()),
                None => SpotThing::device(device.id.clone()),
            };
            let home = homes.of(&what).cloned();
            let drawn = stands.get(&(&what.kind, &what.id)).into_iter().flatten().copied();
            for place in home.iter().chain(drawn).flat_map(|id| location_chain(design, id)) {
                held.entry(&place.id).or_default().insert(&device.id);
            }
        }
        Self { design, held }
    }

    pub fn devices(&self, place: &Id) -> impl Iterator<Item = &'a Id> + '_ {
        self.held.get(place).into_iter().flatten().copied()
    }

    /// Every place that something is in, in the order of the places, by its kind and name. A row
    /// of racks is a part of its room.
    pub fn picks(&self) -> Vec<(Id, SharedString)> {
        let rows = places::tree(self.design, &HashSet::new());
        let own: Vec<_> = rows
            .iter()
            .filter(|row| self.held.contains_key(&row.id))
            .filter_map(|row| self.design.locations.get(row.id.as_str()))
            .filter(|place| place.kind != LocationKind::Row)
            .map(|place| {
                let kind = place.kind.as_str();
                let kind = kind.get(..1).unwrap_or_default().to_uppercase() + kind.get(1..).unwrap_or(kind);
                (&place.id, format!("{kind}: {}", areas::name(self.design, Some(&place.id))))
            })
            .collect();
        let same = |name: &str| own.iter().filter(|(_, n)| n == name).count() > 1;
        own.iter()
            .map(|(id, name)| {
                let within = areas::within(self.design, Some(*id));
                let name = if same(name) && !within.is_empty() { &format!("{name}, {within}") } else { name };
                ((*id).clone(), SharedString::from(name.clone()))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use nexmap_model::{Device, DeviceType, FloorPlan, Location, Point, Rack, RoomOutline, Spot};

    use super::*;

    /// A room means all that is in it: what was put there, what its racks hold, what words say of
    /// it, and what stands in it on the plan.
    #[test]
    fn a_room_has_everything_that_is_in_it() {
        let mut d = Document::new("Office");
        let layer = d.layers.at(0).unwrap().id.clone();
        let floor = Location::new("First", LocationKind::Floor);
        let mut rooms = ["Closet", "Hall"].map(|name| Location::new(name, LocationKind::Room));
        rooms.iter_mut().for_each(|r| r.parent_id = Some(floor.id.clone()));
        let [closet, hall] = rooms;
        let mut rack = Rack::new("Rack 1", 12);
        rack.location_id = Some(closet.id.clone());
        let mut device = |name: &str, change: &dyn Fn(&mut Device)| {
            let mut own = Device::new(DeviceType::Server, 0., 0., layer.clone());
            own.name = name.into();
            change(&mut own);
            d.devices.insert(own.clone());
            own.id
        };
        device("racked", &|x| x.rack_id = Some(rack.id.clone()));
        device("put", &|x| x.location_id = Some(closet.id.clone()));
        device("written", &|x| x.location = Some("closet".into()));
        device("elsewhere", &|x| x.location_id = Some(hall.id.clone()));
        device("nowhere", &|_| {});
        let drawn = device("drawn", &|_| {});
        let plan = FloorPlan::new(Some(floor.id.clone()), 1000., 800.);
        let corners = [(0., 0.), (100., 0.), (100., 100.), (0., 100.)].map(|(x, y)| Point { x, y });
        d.room_outlines.insert(RoomOutline::new(plan.id.clone(), Some(closet.id.clone()), corners.to_vec()));
        d.spots.insert(Spot::new(plan.id.clone(), SpotThing::device(drawn), Point { x: 50., y: 50. }));
        d.floor_plans.insert(plan);
        d.racks.insert(rack);
        let (first, closet_id, hall_id) = (floor.id.clone(), closet.id.clone(), hall.id.clone());
        d.locations.extend([floor, closet, hall]);

        let rooms = Rooms::of(&d);
        let names = |place: &Id| {
            let mut all: Vec<&str> =
                rooms.devices(place).map(|id| d.devices.get(id.as_str()).unwrap().name.as_str()).collect();
            all.sort_unstable();
            all
        };
        assert_eq!(names(&closet_id), ["drawn", "put", "racked", "written"]);
        assert_eq!(names(&hall_id), ["elsewhere"]);
        assert_eq!(names(&first), ["drawn", "elsewhere", "put", "racked", "written"]);
        let said: Vec<SharedString> = rooms.picks().into_iter().map(|p| p.1).collect();
        assert_eq!(said, ["Floor: First", "Room: Closet", "Room: Hall"]);
    }
}
