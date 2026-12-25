use std::collections::HashMap;

use nexmap_model::{Device, Document, Id, Rack};

use crate::{
    areas::{Area, arranged, grouped},
    gear::has_slot,
};

/// A document's racks in row order with the gear in each, worked out once so
/// each analysis does not search the whole document again.
pub struct Fleet<'a> {
    pub document: &'a Document,
    racks: Vec<&'a Rack>,
    /// Where each rack is in the row.
    place: HashMap<&'a str, usize>,
    areas: Vec<Area>,
    gear: HashMap<&'a str, Vec<&'a Device>>,
}

impl<'a> Fleet<'a> {
    pub fn new(document: &'a Document) -> Self {
        let mut gear: HashMap<&str, Vec<&Device>> = HashMap::new();
        for device in document.devices.iter().filter(|d| has_slot(d)) {
            if let Some(rack) = &device.rack_id {
                gear.entry(rack.as_str()).or_default().push(device);
            }
        }
        let (racks, areas) = arranged(document, in_order(document));
        let place = racks.iter().enumerate().map(|(i, r)| (r.id.as_str(), i)).collect();
        Self { document, racks, place, areas, gear }
    }

    /// The areas from left to right, also those that wait for a rack. None when no rack has
    /// a place and no room waits.
    pub fn areas(&self) -> &[Area] {
        &self.areas
    }

    /// Where a rack is in the row.
    pub fn place_of(&self, rack: &str) -> Option<usize> {
        self.place.get(rack).copied()
    }

    /// The area of a rack, given by its place in the row, among [`Self::areas`].
    pub fn area_at(&self, rack: usize) -> Option<usize> {
        self.areas.iter().position(|a| a.racks.contains(&rack))
    }

    /// Racks from left to right.
    pub fn racks(&self) -> &[&'a Rack] {
        &self.racks
    }

    /// Gear mounted in a rack, in file order.
    pub fn gear_in(&self, rack: &str) -> &[&'a Device] {
        self.gear.get(rack).map_or(&[], Vec::as_slice)
    }

    /// Gear mounted in any rack that exists.
    pub fn mounted(&self) -> impl Iterator<Item = &'a Device> {
        self.racks.iter().flat_map(|r| self.gear_in(r.id.as_str()).iter().copied())
    }

    /// Whether a device sits in a rack that exists.
    pub fn is_mounted(&self, device: &Device) -> bool {
        has_slot(device) && device.rack_id.as_ref().is_some_and(|r| self.document.racks.contains(r.as_str()))
    }

    pub(crate) fn device(&self, id: &Id) -> Option<&'a Device> {
        self.document.devices.get(id.as_str())
    }

    /// A device's name, for use in a sentence.
    pub(crate) fn name(&self, id: &Id) -> &'a str {
        self.device(id).map_or("a missing device", |d| d.name.as_str())
    }
}

/// Racks from left to right: area by area, and in each by their own order.
pub fn racks_in_order(document: &Document) -> Vec<&Rack> {
    grouped(document, in_order(document)).0
}

/// Racks by their own order where they have one, otherwise where they stand in the file.
fn in_order(document: &Document) -> Vec<&Rack> {
    let mut racks: Vec<_> =
        document.racks.iter().enumerate().map(|(i, r)| (r.order.unwrap_or(i as f64), r)).collect();
    racks.sort_by(|a, b| a.0.total_cmp(&b.0));
    racks.into_iter().map(|(_, r)| r).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::*;

    #[test]
    fn racks_without_an_order_keep_their_place_among_those_with_one() {
        let ordered = |id: &str, order| Rack { order, ..rack(id, 42) };
        let names = |racks: Vec<Rack>| -> Vec<String> {
            racks_in_order(&document(racks, [], [])).iter().map(|r| r.name.clone()).collect()
        };
        assert_eq!(names(vec![rack("a", 1), rack("b", 1), rack("c", 1)]), ["a", "b", "c"]);
        let swapped = vec![ordered("a", None), ordered("b", Some(2.)), ordered("c", Some(1.))];
        assert_eq!(names(swapped), ["a", "c", "b"]);
    }
}
