//! Copying gear and whole racks, with the cables between what is copied.
//!
//! A copy gets its own ids, names and ports, and none of what belongs to one box:
//! its addresses, serial number, asset tag and lock stay behind. It waits off the
//! network diagram, as new rack gear does.

use std::collections::{HashMap, HashSet};

use nexmap_model::{Anchor, CanvasObject, Device, Document, Id, ObjectContent, PortRef, Rack, RackCable};

use crate::{
    Fleet,
    gear::{Names, PARKED, home_layer},
    notes,
    placement::{Blocked, Slot, Space, runs_full_height},
};

/// What was copied. It keeps no hold on the document it came from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Copied {
    /// Whole racks that were copied, from left to right.
    pub racks: Vec<Rack>,
    pub devices: Vec<Device>,
    /// Cables with both ends among the devices.
    pub cables: Vec<RackCable>,
    /// Notes on the drawings of the copied racks.
    pub notes: Vec<CanvasObject>,
}

/// Where copies of whole racks go.
#[derive(Clone, Copy, Debug)]
pub enum Goes<'a> {
    /// Where each original is.
    Same,
    /// A room, or none. One that comes from a row of that room stays in it.
    Room(Option<&'a Id>),
    /// Places by those of the originals.
    Mapped(&'a HashMap<Id, Id>),
}

/// Why nothing was pasted.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum PasteError {
    #[error("That rack is no longer in the project.")]
    NoRack,
    #[error("{rack} has no room for {device}, so nothing was pasted. {reason}")]
    NoRoom { rack: String, device: String, reason: Blocked },
}

impl Copied {
    /// Takes a copy of racked gear.
    pub fn gear(document: &Document, chosen: &HashSet<Id>) -> Self {
        let devices: Vec<Device> = document
            .devices
            .iter()
            .filter(|d| chosen.contains(&d.id) && (d.ru.is_some() || d.ru_span.is_some()))
            .cloned()
            .collect();
        Self { cables: cables_among(document, &devices), devices, ..Self::default() }
    }

    /// Takes a copy of a rack and everything on it.
    pub fn rack(document: &Document, rack: &str) -> Option<Self> {
        Self::racks(document, &[rack.into()])
    }

    /// Takes a copy of racks, everything on them and the cables between them.
    pub fn racks(document: &Document, chosen: &[Id]) -> Option<Self> {
        let fleet = Fleet::new(document);
        let racks: Vec<Rack> =
            fleet.racks().iter().filter(|r| chosen.contains(&r.id)).map(|r| (*r).clone()).collect();
        let gear = racks.iter().flat_map(|r| fleet.gear_in(r.id.as_str()));
        let devices: Vec<Device> = gear.map(|d| (*d).clone()).collect();
        let notes = racks.iter().flat_map(|r| notes::on_rack(document, r.id.as_str())).cloned().collect();
        let cables = cables_among(document, &devices);
        (!racks.is_empty()).then_some(Self { cables, racks, devices, notes })
    }

    pub fn is_empty(&self) -> bool {
        self.racks.is_empty() && self.devices.is_empty()
    }

    /// Puts copied gear in a rack. It keeps its units where they are free, or
    /// moves up or down together until all of it fits. Failing that, each unit
    /// takes the free place nearest its own. All of it goes in, or none.
    pub fn paste_gear(&self, document: &mut Document, rack: &str) -> Result<Vec<Id>, PasteError> {
        let slots = {
            let space = Space::in_document(document, rack).ok_or(PasteError::NoRack)?;
            self.slots(space)?
        };
        let rack = Id::from(rack);
        Ok(self.add(document, |_| Some(rack.clone()), &slots))
    }

    fn slots<'a>(&'a self, mut space: Space<'a>) -> Result<Vec<Slot>, PasteError> {
        let height = space.height();
        let own: Vec<Slot> = self
            .devices
            .iter()
            .map(|d| {
                let slot = Slot::of(d);
                // A strip as high as its old rack is as high as its new one.
                let own = self.racks.iter().find(|r| d.rack_id.as_ref() == Some(&r.id));
                let full = own.is_some_and(|r| runs_full_height(d, r));
                if full { Slot { ru: 1, span: height, ..slot } } else { slot }
            })
            .collect();
        let apart = own.iter().enumerate().all(|(i, a)| own[..i].iter().all(|b| !a.collides(b, None)));
        if apart {
            let fits = |by: i32| {
                own.iter().all(|s| {
                    let slot = Slot { ru: s.ru.saturating_add(by), ..*s };
                    slot.ru >= 1 && slot.top() <= i64::from(height) && space.fit(&slot, None).is_ok()
                })
            };
            // Down before up: a copy usually joins what is below it.
            if let Some(by) = (0..height).flat_map(|d| [-d, d]).find(|by| fits(*by)) {
                return Ok(own.into_iter().map(|s| Slot { ru: s.ru.saturating_add(by), ..s }).collect());
            }
        }
        let mut out = Vec::new();
        for (device, slot) in self.devices.iter().zip(own) {
            let found = match slot.fixing {
                crate::placement::Fixing::Rail => {
                    space.nearest_free_rail(&Slot { width: crate::Width::Full, ..slot }, slot.ru, None)
                }
                crate::placement::Fixing::Rack => {
                    space.nearest_free(&slot, slot.ru, None).map(|ru| Slot { ru, ..slot })
                }
            };
            let Some(found) = found else {
                let reason = space.fit(&slot, None).err().unwrap_or(Blocked::NotAPosition);
                let rack = space.rack.name.clone();
                return Err(PasteError::NoRoom { rack, device: device.name.clone(), reason });
            };
            space.reserve(found, device);
            out.push(found);
        }
        Ok(out)
    }

    /// Adds a copy of the one rack beside `after`, or at the end of the row. `None` when
    /// no rack was copied.
    pub fn paste_rack(&self, document: &mut Document, after: Option<&str>) -> Option<Id> {
        self.paste_racks(document, &Goes::Same, after.map(Id::from).as_ref()).into_iter().next()
    }

    /// Adds copies of the racks beside `after`, or as the last ones where they go.
    pub fn paste_racks(&self, document: &mut Document, to: &Goes, after: Option<&Id>) -> Vec<Id> {
        crate::areas::keeping_order(document, |d| self.paste_all(d, to, after))
    }

    fn paste_all(&self, document: &mut Document, to: &Goes, after: Option<&Id>) -> Vec<Id> {
        let mut names = Names::of_racks(document);
        let mut now: HashMap<&Id, Id> = HashMap::new();
        let mut made = Vec::with_capacity(self.racks.len());
        let mut row: Vec<Id> = crate::racks_in_order(document).iter().map(|r| r.id.clone()).collect();
        for original in &self.racks {
            let mut rack = original.clone();
            rack.id = Id::new();
            rack.name = names.copy_of(&original.name);
            let own = rack.location_id.filter(|id| document.locations.contains(id.as_str()));
            rack.location_id = match to {
                Goes::Same => own,
                Goes::Mapped(places) => own.and_then(|id| places.get(&id).cloned()),
                Goes::Room(room) => {
                    let there = Rack { location_id: own.clone(), ..original.clone() };
                    let same = crate::areas::area_of(document, &there).map(|l| &l.id) == *room;
                    if same { own } else { room.cloned() }
                }
            };
            now.insert(&original.id, rack.id.clone());
            made.push(rack);
        }
        let ids: Vec<Id> = made.iter().map(|r| r.id.clone()).collect();
        let place = after.and_then(|a| row.iter().position(|r| r == a)).map_or(row.len(), |i| i + 1);
        row.splice(place..place, ids.iter().cloned());
        document.racks.extend(made);
        for (i, id) in row.iter().enumerate() {
            document.racks.update(id.as_str(), |r| r.order = Some(i as f64));
        }
        // Everything stands exactly as it did, so nothing has to be fitted in.
        let slots: Vec<Slot> = self.devices.iter().map(Slot::of).collect();
        let copies = self.add(document, |d| now.get(d.rack_id.as_ref()?).cloned(), &slots);
        // What was said to be in a room of its own went with its rack.
        if !matches!(to, Goes::Same) {
            for id in &copies {
                document.devices.update(id.as_str(), |d| d.location_id = None);
            }
        }
        let new: HashMap<&Id, &Id> = self.devices.iter().map(|d| &d.id).zip(&copies).collect();
        for original in &self.notes {
            let mut note = original.clone();
            note.id = Id::new();
            note.group_id = None;
            if !document.layers.contains(note.layer_id.as_str()) {
                note.layer_id = home_layer(document);
            }
            if let ObjectContent::Text { anchor, rack_scope, .. } = &mut note.content {
                *rack_scope = rack_scope.as_ref().and_then(|id| now.get(id)).cloned();
                if let Some(Anchor::Device { id }) = anchor {
                    match new.get(id) {
                        Some(copy) => *id = (*copy).clone(),
                        None => *anchor = None,
                    }
                }
            }
            document.objects.insert(note);
        }
        for id in &ids {
            notes::refresh(document, id.as_str());
        }
        ids
    }

    fn add(&self, document: &mut Document, rack: impl Fn(&Device) -> Option<Id>, slots: &[Slot]) -> Vec<Id> {
        let layer = home_layer(document);
        let mut names = Names::of(document);
        let mut ports: HashMap<PortRef, PortRef> = HashMap::new();
        let mut ids = Vec::new();
        for (original, slot) in self.devices.iter().zip(slots) {
            let mut copy = original.clone();
            copy.id = Id::new();
            copy.name = names.copy_of(&original.name);
            (copy.x, copy.y) = (PARKED, PARKED);
            if !document.layers.contains(copy.layer_id.as_str()) {
                copy.layer_id = layer.clone();
            }
            copy.location_id = copy.location_id.filter(|id| document.locations.contains(id.as_str()));
            copy.rack_id = rack(original);
            (copy.ru, copy.ru_span) = (Some(slot.ru), Some(slot.span));
            copy.bay = Some(slot.width.into());
            (copy.group_id, copy.locked) = (None, None);
            (copy.management_ip, copy.serial, copy.asset_tag) = (None, None, None);
            let own: HashMap<Id, Id> =
                original.interfaces.iter().map(|p| (p.id.clone(), Id::new())).collect();
            for port in &mut copy.interfaces {
                let new = own.get(&port.id).cloned().unwrap_or_default();
                let at =
                    |device: &Id, port: &Id| PortRef { device_id: device.clone(), iface_id: port.clone() };
                ports.insert(at(&original.id, &port.id), at(&copy.id, &new));
                port.id = new;
                port.ip = None;
                port.through_to = port.through_to.as_ref().and_then(|t| own.get(t)).cloned();
            }
            ids.push(copy.id.clone());
            document.devices.insert(copy);
        }
        for cable in &self.cables {
            let (Some(a), Some(b)) = (ports.get(&cable.a_end), ports.get(&cable.b_end)) else { continue };
            // One that an older file holds is not made a second time.
            if nexmap_engine::fit::check_ports(document, a, b).is_err() {
                continue;
            }
            // A label names one cable, so the copy waits for its own.
            document.rack_cables.insert(RackCable {
                id: Id::new(),
                a_end: a.clone(),
                b_end: b.clone(),
                label: None,
                ..cable.clone()
            });
        }
        ids
    }

    /// "3 devices and 2 cables", or "2 racks with 9 devices".
    pub fn describe(&self) -> String {
        words(self.racks.len(), self.devices.len(), self.cables.len())
    }
}

/// How much a design holds, to tell what a paste has brought.
#[derive(Clone, Copy, Debug)]
pub struct Stock([usize; 3]);

impl Stock {
    pub fn of(document: &Document) -> Self {
        Self([document.racks.len(), document.devices.len(), document.rack_cables.len()])
    }

    /// What has come since, in the words of [`Copied::describe`].
    pub fn since(self, before: Self) -> String {
        let [racks, devices, cables] = std::array::from_fn(|i| self.0[i].saturating_sub(before.0[i]));
        words(racks, devices, cables)
    }
}

fn words(racks: usize, devices: usize, cables: usize) -> String {
    use crate::gear::plural;
    let mut out = plural(devices, "device");
    if racks > 1 {
        out = format!("{} with {out}", plural(racks, "rack"));
    }
    if cables > 0 {
        out += &format!(" and {}", plural(cables, "cable"));
    }
    out
}

fn cables_among(document: &Document, devices: &[Device]) -> Vec<RackCable> {
    let ids: HashSet<&Id> = devices.iter().map(|d| &d.id).collect();
    let inside = |c: &&RackCable| ids.contains(&c.a_end.device_id) && ids.contains(&c.b_end.device_id);
    document.rack_cables.iter().filter(inside).cloned().collect()
}

#[cfg(test)]
mod tests {
    use nexmap_model::{DeviceType::*, PowerFeed};

    use super::*;
    use crate::{testing::*, trace::wired_through};

    fn site() -> Document {
        let mut pp = panel("pp-01", 2);
        (pp.rack_id, pp.ru, pp.ru_span) = (Some("r1".into()), Some(9), Some(1));
        let mut sw = with_ports(racked("sw-01", Switch, 10, 1), 4);
        sw.management_ip = Some("192.0.2.4".into());
        sw.serial = Some("S1".into());
        sw.locked = Some(true);
        let mut doc = document(
            [rack("r1", 12), rack("r2", 12)],
            [sw, pp, with_ports(racked("srv", Server, 5, 2), 2), strip("pdu", PowerFeed::A, 4, 12)],
            [
                cable("in", ("sw-01", "sw-01-0"), ("pp-01", "pp-01f1")),
                cable("out", ("sw-01", "sw-01-1"), ("srv", "srv-0")),
            ],
        );
        doc.racks.update("r1", |r| r.name = "Core 1".into());
        doc
    }
    fn some(ids: &[&str]) -> HashSet<Id> {
        ids.iter().map(|i| Id::from(*i)).collect()
    }
    fn units(doc: &Document, ids: &[Id]) -> Vec<(String, i32)> {
        ids.iter()
            .map(|i| doc.devices.get(i.as_str()).unwrap())
            .map(|d| (d.name.clone(), d.ru.unwrap()))
            .collect()
    }

    fn overlaps(doc: &Document) -> usize {
        let fleet = Fleet::new(doc);
        let among = |gear: &[&Device]| {
            let slots: Vec<Slot> = gear.iter().map(|d| Slot::of(d)).collect();
            (0..slots.len()).filter(|&i| slots[..i].iter().any(|s| s.collides(&slots[i], None))).count()
        };
        fleet.racks().iter().map(|r| among(fleet.gear_in(r.id.as_str()))).sum()
    }

    #[test]
    fn a_copy_leaves_out_a_cable_that_cannot_be() {
        let mut doc = site();
        doc.devices.update("sw-01", |d| d.interfaces[1].name = "Gi1/0/1".into());
        doc.devices.update("srv", |d| d.interfaces[0].name = "PSU-A".into());
        let copied = Copied::gear(&doc, &some(&["sw-01", "srv"]));
        let before = doc.rack_cables.len();
        copied.paste_gear(&mut doc, "r2").unwrap();
        assert_eq!(doc.rack_cables.len(), before);
    }

    #[test]
    fn a_copy_has_its_own_identity_and_keeps_the_cables_inside_it() {
        let mut doc = site();
        let copied = Copied::gear(&doc, &some(&["sw-01", "pp-01"]));
        assert_eq!(copied.describe(), "2 devices and 1 cable");
        let ids = copied.paste_gear(&mut doc, "r2").unwrap();
        assert_eq!(units(&doc, &ids), [("sw-02".into(), 10), ("pp-02".into(), 9)]);
        let sw = doc.devices.get(ids[0].as_str()).unwrap();
        assert_eq!((&sw.management_ip, &sw.serial, &sw.locked), (&None, &None, &None));
        assert!(crate::gear::is_parked(sw));
        let made = doc.rack_cables.at(2).unwrap();
        assert_eq!((&made.a_end.device_id, &made.b_end.device_id), (&ids[0], &ids[1]));
        let panel = doc.devices.get(ids[1].as_str()).unwrap();
        let front = panel.interface(made.b_end.iface_id.as_str()).unwrap();
        assert!(wired_through(panel, front).is_some(), "its faces are still wired");
    }

    #[test]
    fn gear_pasted_where_it_came_from_moves_together_to_free_units() {
        let mut doc = site();
        let ids = Copied::gear(&doc, &some(&["sw-01", "pp-01"])).paste_gear(&mut doc, "r1").unwrap();
        assert_eq!(units(&doc, &ids), [("sw-02".into(), 8), ("pp-02".into(), 7)]);
        assert_eq!(overlaps(&doc), 0);
    }

    #[test]
    fn a_full_rack_takes_nothing_and_says_why() {
        let mut doc = site();
        doc.racks.insert(rack("tiny", 1));
        let before = doc.clone();
        let error = Copied::gear(&doc, &some(&["srv"])).paste_gear(&mut doc, "tiny").unwrap_err();
        assert!(error.to_string().starts_with("tiny has no room for srv"), "{error}");
        assert!(doc == before);
        assert_eq!(Copied::gear(&doc, &some(&["srv"])).paste_gear(&mut doc, "gone"), Err(PasteError::NoRack));
    }

    #[test]
    fn a_cloned_rack_stands_beside_the_first_with_everything_in_it() {
        let mut doc = site();
        notes::add(&mut doc, "r1", Some(&"sw-01".into()), "Move on Friday", "").unwrap();
        let copied = Copied::rack(&doc, "r1").unwrap();
        let id = copied.paste_rack(&mut doc, Some("r1")).unwrap();
        let row: Vec<String> = crate::racks_in_order(&doc).iter().map(|r| r.name.clone()).collect();
        assert_eq!(row, ["Core 1", "Core 2", "r2"]);
        assert_eq!(Fleet::new(&doc).gear_in(id.as_str()).len(), 4);
        assert_eq!(doc.rack_cables.len(), 4);
        let note = notes::on_rack(&doc, id.as_str()).next().unwrap();
        let ObjectContent::Text { anchor: Some(Anchor::Device { id: at }), .. } = &note.content else {
            panic!("it still points at its device")
        };
        assert_eq!(doc.devices.get(at.as_str()).unwrap().name, "sw-02");
        assert_eq!(overlaps(&doc), 0);
    }
}
