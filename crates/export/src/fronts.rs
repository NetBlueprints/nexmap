//! What the fronts of devices look like and which way their cables run. Both go by the make of a
//! device, the names of its ports, or its own name where nothing else says what it is.
//!
//! Only shapes come out of here. So a drawing without names is made from a copy that has none, and
//! has none to write, and still looks like the racks it is of.

use std::{borrow::Cow, collections::HashMap};

use nexmap_model::{Device, Document, Id, Rack, Rect};
use nexmap_plan::nameless::Nameless;
use nexmap_rack::{
    Fleet, Side,
    cabling::{CablePath, cable_paths},
    faceplate::{Detail, Faceplate, face_seen},
    joining::{Mark, marks},
    layout::{Hung, Row, cabinet_size, device_rect, frame_height, hung},
    placement::{Slot, is_covered},
};

pub(crate) struct Fronts<'a>(Cow<'a, Document>);

impl<'a> Fronts<'a> {
    pub fn of(document: &'a Document) -> Self {
        Self(Cow::Borrowed(document))
    }

    /// The same for a copy without names, by the ids of the copy.
    pub fn without_names(document: &Document, bare: &Nameless) -> Self {
        let mut own = bare.document.clone();
        own.port_layouts = document.port_layouts.clone();
        for d in document.devices.iter() {
            let id = bare.id(&d.id).unwrap_or_default();
            own.devices.update(id.as_str(), |x| {
                (x.name, x.vendor, x.model) = (d.name.clone(), d.vendor.clone(), d.model.clone());
                for (port, was) in x.interfaces.iter_mut().zip(&d.interfaces) {
                    port.name.clone_from(&was.name);
                }
            });
        }
        Self(Cow::Owned(own))
    }

    /// The fronts that one side of a rack shows, what lies under others first, and where each is.
    pub fn seen(&self, rack: &Rack, view: Side, detail: Detail) -> Vec<(Id, Rect, Faceplate)> {
        let fleet = Fleet::new(&self.0);
        let gear = fleet.gear_in(rack.id.as_str());
        let (width, height) = (cabinet_size(rack).0, frame_height(rack));
        // Gear seen from behind lies under what is mounted on this side.
        let mut order: Vec<&&Device> = gear.iter().collect();
        order.sort_by_key(|d| Slot::of(d).side == view);
        let one = |device: &&Device| {
            let face = face_seen(device, view, detail)?;
            let slot = Slot::of(device);
            if slot.side != view && is_covered(device, gear.iter().copied()) {
                return None;
            }
            let mut at = device_rect(rack, device);
            if slot.side != view {
                // Walking round the rack swaps left and right.
                at.x = width - at.x - at.width;
            }
            // Gear placed outside its rack is reported by validation, not drawn over.
            let inside = at.y >= -1. && at.y + at.height <= height + 1.;
            inside.then(|| (device.id.clone(), at, face))
        };
        order.into_iter().filter_map(one).collect()
    }

    /// What hangs in a vertical bracket.
    pub fn hung(&self, rack: &Rack) -> Vec<Hung> {
        hung(rack, Fleet::new(&self.0).gear_in(rack.id.as_str()))
    }

    /// Where each cable runs, past which cabinets, and what it looks like.
    pub fn runs(&self) -> (Row, Vec<CablePath>, HashMap<Id, Mark>) {
        let fleet = Fleet::new(&self.0);
        let row = Row::new(&fleet);
        let paths = cable_paths(&fleet, &row);
        (row, paths, marks(&self.0))
    }
}
