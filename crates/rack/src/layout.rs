//! Where racks and gear stand, in millimetres. One unit is 44.45 mm.

use nexmap_model::{Device, Id, Point, Rack, Rect};

use crate::{
    gear::Width,
    placement::{Fixing, Slot, height_of},
};

pub const UNIT_MM: f64 = 44.45;
/// Outer width of 19-inch gear, mounting ears included.
pub const PANEL_MM: f64 = 482.6;
/// Clear space above and below the units of a cabinet.
pub const CABINET_END_MM: f64 = 60.;
/// The side channel on each side of the gear, where rail gear and cables go.
pub const CHANNEL_MM: f64 = 58.7;
/// Width of a strip or vertical manager on the side rail.
pub const STRIP_MM: f64 = 46.;
/// Space between cabinets in the row.
pub const AISLE_MM: f64 = 120.;
/// Keeps stacked faceplates from touching.
const FACE_GAP_MM: f64 = 0.8;

fn panel_width(rack: &Rack) -> f64 {
    if rack.width_in == Some(23.) { 584.2 } else { PANEL_MM }
}

/// The outside of a cabinet.
pub fn cabinet_size(rack: &Rack) -> (f64, f64) {
    let width = panel_width(rack) + 2. * CHANNEL_MM;
    (width, f64::from(height_of(rack)) * UNIT_MM + 2. * CABINET_END_MM)
}

/// The top edge of a unit, from the top of the cabinet.
pub fn unit_top(rack: &Rack, unit: i64) -> f64 {
    CABINET_END_MM + (i64::from(height_of(rack)) - unit) as f64 * UNIT_MM
}

/// The unit under a height measured from the top of the cabinet.
pub fn unit_at(rack: &Rack, y: f64) -> i32 {
    let height = height_of(rack);
    // A float cast saturates, so no height can be out of range.
    let down = ((y - CABINET_END_MM) / UNIT_MM).floor() as i32;
    height.saturating_sub(down).clamp(1, height)
}

/// The size of a unit's face.
pub fn face_size(slot: &Slot) -> (f64, f64) {
    let height = f64::from(slot.span.clamp(1, Rack::MAX_UNITS)) * UNIT_MM - FACE_GAP_MM;
    let width = match (slot.fixing, slot.width) {
        (Fixing::Rail, _) => STRIP_MM,
        (Fixing::Rack, Width::Full) => PANEL_MM,
        (Fixing::Rack, _) => PANEL_MM / 2. - 1.,
    };
    (width, height)
}

/// Where a slot is in its cabinet, seen from the slot's own side.
pub fn slot_rect(rack: &Rack, slot: &Slot) -> Rect {
    let (width, height) = face_size(slot);
    let (cabinet, _) = cabinet_size(rack);
    let gear_left = (cabinet - PANEL_MM) / 2.;
    let inset = (CHANNEL_MM - STRIP_MM) / 2.;
    let x = match (slot.fixing, slot.width) {
        (Fixing::Rail, _) if slot.channel() == Width::Left => inset,
        (Fixing::Rail, _) => cabinet - inset - width,
        (Fixing::Rack, Width::Right) => gear_left + PANEL_MM - width,
        (Fixing::Rack, _) => gear_left,
    };
    Rect { x, y: unit_top(rack, slot.top()), width, height }
}

/// Where a mounted device is in its cabinet.
pub fn device_rect(rack: &Rack, device: &Device) -> Rect {
    slot_rect(rack, &Slot::of(device))
}

/// One cabinet's place in the row.
#[derive(Clone, Debug, PartialEq)]
pub struct Cabinet {
    pub rack: Id,
    pub rect: Rect,
}

/// Racks side by side on one floor.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub cabinets: Vec<Cabinet>,
    pub width: f64,
    pub height: f64,
}

impl Row {
    /// `racks` go from left to right, as [`crate::racks_in_order`] gives them.
    pub fn new(racks: &[&Rack]) -> Self {
        let height = racks.iter().map(|r| cabinet_size(r).1).fold(0., f64::max);
        let mut x = 0.;
        let cabinets = racks
            .iter()
            .map(|rack| {
                let (width, own) = cabinet_size(rack);
                let rect = Rect { x, y: height - own, width, height: own };
                x += width + AISLE_MM;
                Cabinet { rack: rack.id.clone(), rect }
            })
            .collect();
        Self { cabinets, width: (x - AISLE_MM).max(0.), height }
    }

    /// The cabinet under a point.
    pub fn cabinet_at(&self, point: Point) -> Option<&Cabinet> {
        let next = self.cabinets.partition_point(|c| c.rect.x <= point.x);
        self.cabinets.get(next.checked_sub(1)?).filter(|c| c.rect.contains(point))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::rack;

    #[test]
    fn gear_sits_between_the_rails_and_strips_beside_it() {
        let r = rack("r", 42);
        let full = slot_rect(&r, &Slot::new(1, 2));
        assert_eq!(cabinet_size(&r).0, 600.);
        assert!((full.y + 2. * UNIT_MM + CABINET_END_MM - cabinet_size(&r).1).abs() < 1e-9);
        let at = |width, fixing| slot_rect(&r, &Slot { width, fixing, ..Slot::new(1, 1) });
        let (left, right) = (at(Width::Left, Fixing::Rack), at(Width::Right, Fixing::Rack));
        assert!(left.x + left.width <= right.x && right.x + right.width <= full.x + full.width + 1e-9);
        let (left, right) = (at(Width::Left, Fixing::Rail), at(Width::Full, Fixing::Rail));
        assert!(left.x >= 0. && left.x + left.width <= full.x);
        assert!(right.x >= full.x + full.width && right.x + right.width <= 600.);
    }

    #[test]
    fn a_height_maps_back_to_its_unit() {
        let r = rack("r", 42);
        for unit in 1..=42 {
            assert_eq!(unit_at(&r, unit_top(&r, unit.into()) + 5.), unit);
        }
        assert_eq!((unit_at(&r, f64::MAX), unit_at(&r, f64::MIN), unit_at(&r, f64::NAN)), (1, 42, 42));
    }

    #[test]
    fn racks_of_different_heights_stand_on_one_floor() {
        let (a, b) = (rack("a", 42), rack("b", 12));
        let row = Row::new(&[&a, &b]);
        let bottom = |i: usize| row.cabinets[i].rect.y + row.cabinets[i].rect.height;
        assert_eq!(bottom(0), bottom(1));
        assert_eq!(row.width, 2. * 600. + AISLE_MM);
        assert_eq!(row.cabinet_at(Point { x: 800., y: row.height - 1. }).unwrap().rack, "b".into());
        assert!(row.cabinet_at(Point { x: 800., y: 1. }).is_none());
        assert!(row.cabinet_at(Point { x: 650., y: row.height - 1. }).is_none());
        assert_eq!(Row::new(&[]).width, 0.);
    }
}
