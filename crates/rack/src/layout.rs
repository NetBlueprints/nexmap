//! Where racks and gear stand, in millimetres. One unit is 44.45 mm.

use std::ops::Range;

use nexmap_model::{Device, Id, Point, Rack, Rect};

use crate::{
    Fleet,
    gear::Width,
    mounting::lift,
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
/// Between one area and the next, where the cables between them can be seen.
pub const AREA_GAP_MM: f64 = 320.;
/// From an area's edge to the first cabinet in it.
pub const AREA_PAD_MM: f64 = 110.;
/// Narrower than this an area could not show its name.
pub const AREA_LEAST_MM: f64 = 820.;
/// Added between two rows of one area.
pub const ROW_GAP_MM: f64 = 170.;
/// The height of a room when there is no rack to measure it by.
const EMPTY_MM: f64 = 2000.;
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
    /// In an area that is closed, so it is not drawn.
    pub hidden: bool,
}

/// The place of one area in the row, over the whole height of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub place: Option<Id>,
    pub racks: Range<usize>,
    pub rect: Rect,
    /// Shown as its name only.
    pub closed: bool,
    /// The rows of the area, when its racks are in any.
    pub rows: Vec<Line>,
}

/// Neighbours in one row of an area, or those of its racks that are in none.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub place: Option<Id>,
    pub racks: Range<usize>,
}

/// Which areas to close, and which to go on showing though they have lost their last rack.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub closed: Vec<Option<Id>>,
    pub empty: Vec<Id>,
}

/// Racks side by side over one floor: those on a wall at their height above it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub cabinets: Vec<Cabinet>,
    /// Empty when no rack has a place and no room waits for one.
    pub areas: Vec<Zone>,
    pub width: f64,
    /// From the top of the highest rack to the floor.
    pub height: f64,
}

impl Row {
    /// Every rack, area by area.
    pub fn new(fleet: &Fleet) -> Self {
        Self::arranged(fleet, &Shown::default())
    }

    pub fn arranged(fleet: &Fleet, shown: &Shown) -> Self {
        let racks = fleet.racks();
        let height = racks.iter().map(|r| lift(r) + cabinet_size(r).1).fold(0., f64::max);
        let height = if racks.is_empty() && !fleet.areas().is_empty() { EMPTY_MM } else { height };
        let mut row = Self { height, ..Self::default() };
        if fleet.areas().is_empty() && shown.empty.is_empty() {
            row.stand(racks, &[], 0., false);
            row.width = row.right();
            return row;
        }
        let mut areas: Vec<(Option<Id>, Range<usize>)> =
            fleet.areas().iter().map(|a| (a.place.clone(), a.racks.clone())).collect();
        if areas.is_empty() && !racks.is_empty() {
            areas.push((None, 0..racks.len()));
        }
        // Those without a rack go before the racks without an area.
        let at = areas.iter().position(|(place, _)| place.is_none()).unwrap_or(areas.len());
        let next = areas.get(at).map_or(racks.len(), |(_, r)| r.start);
        let empty = shown.empty.iter().filter(|id| fleet.document.locations.contains(id.as_str()));
        let empty = empty.filter(|id| areas.iter().all(|(place, _)| place.as_ref() != Some(id)));
        let empty: Vec<_> = empty.map(|id| (Some(id.clone()), next..next)).collect();
        areas.splice(at..at, empty);
        let mut x = 0.;
        for (place, range) in areas {
            let closed = !range.is_empty() && shown.closed.contains(&place);
            let own = racks.get(range.clone()).unwrap_or_default();
            let rows = lines(fleet, own, range.start);
            let apart = rows.len().saturating_sub(1) as f64 * ROW_GAP_MM;
            let wide: f64 = own.iter().map(|r| cabinet_size(r).0 + AISLE_MM).sum::<f64>() - AISLE_MM + apart;
            let width = if closed { AREA_LEAST_MM } else { (wide + 2. * AREA_PAD_MM).max(AREA_LEAST_MM) };
            let rect = Rect { x, y: 0., width, height };
            row.stand(own, &rows, if closed { x + width / 2. } else { x + (width - wide) / 2. }, closed);
            row.areas.push(Zone { place, racks: range, rect, closed, rows });
            x += width + AREA_GAP_MM;
        }
        row.width = x - AREA_GAP_MM;
        row
    }

    fn stand(&mut self, racks: &[&Rack], rows: &[Line], mut x: f64, hidden: bool) {
        for rack in racks {
            let at = self.cabinets.len();
            if !hidden && rows.iter().skip(1).any(|row| row.racks.start == at) {
                x += ROW_GAP_MM;
            }
            let (width, own) = cabinet_size(rack);
            let y = self.height - lift(rack) - own;
            let rect = match hidden {
                true => Rect { x, y: self.height, width: 0., height: 0. },
                false => Rect { x, y, width, height: own },
            };
            self.cabinets.push(Cabinet { rack: rack.id.clone(), rect, hidden });
            if !hidden {
                x += width + AISLE_MM;
            }
        }
    }

    fn right(&self) -> f64 {
        self.cabinets.last().map_or(0., |c| c.rect.x + c.rect.width)
    }

    /// The area of a rack, given by its place in the row.
    pub fn area_of(&self, rack: usize) -> Option<usize> {
        self.areas.iter().position(|a| a.racks.contains(&rack))
    }

    /// The area over or under a point.
    pub fn area_at(&self, x: f64) -> Option<usize> {
        self.areas.iter().position(|a| x >= a.rect.x && x <= a.rect.x + a.rect.width)
    }

    /// The cabinet under a point.
    pub fn cabinet_at(&self, point: Point) -> Option<&Cabinet> {
        let next = self.cabinets.partition_point(|c| c.rect.x <= point.x);
        self.cabinets.get(next.checked_sub(1)?).filter(|c| !c.hidden && c.rect.contains(point))
    }
}

/// The rows some racks of one area are in, from the first at `from`. None when no rack is
/// in any.
fn lines(fleet: &Fleet, racks: &[&Rack], from: usize) -> Vec<Line> {
    let mut rows: Vec<Line> = Vec::new();
    for (i, rack) in racks.iter().enumerate() {
        let (at, place) = (from + i, crate::areas::row_of(fleet.document, rack).map(|l| &l.id));
        match rows.last_mut().filter(|row| row.place.as_ref() == place) {
            Some(row) => row.racks.end = at + 1,
            None => rows.push(Line { place: place.cloned(), racks: at..at + 1 }),
        }
    }
    if rows.iter().all(|row| row.place.is_none()) { Vec::new() } else { rows }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexmap_model::{Location, LocationKind, PostType};

    use crate::testing::{document, rack};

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
        let doc = document([a, b], [], []);
        let row = Row::new(&Fleet::new(&doc));
        let bottom = |i: usize| row.cabinets[i].rect.y + row.cabinets[i].rect.height;
        assert_eq!(bottom(0), bottom(1));
        assert_eq!(row.width, 2. * 600. + AISLE_MM);
        assert_eq!(row.cabinet_at(Point { x: 800., y: row.height - 1. }).unwrap().rack, "b".into());
        assert!(row.cabinet_at(Point { x: 800., y: 1. }).is_none());
        assert!(row.cabinet_at(Point { x: 650., y: row.height - 1. }).is_none());
        assert_eq!(Row::new(&Fleet::new(&document([], [], []))).width, 0.);
    }

    #[test]
    fn a_rack_on_a_wall_hangs_over_the_floor_the_others_stand_on() {
        let wall = Rack { post_type: Some(PostType::Wall), floor_mm: Some(1000.), ..rack("b", 6) };
        let row = Row::new(&Fleet::new(&document([rack("a", 42), wall], [], [])));
        let under = |i: usize| row.height - row.cabinets[i].rect.y - row.cabinets[i].rect.height;
        assert_eq!((under(0), under(1)), (0., 1000.));
        // The highest one sets the height, even off the floor.
        let high = Rack { post_type: Some(PostType::Wall), floor_mm: Some(3000.), ..rack("c", 6) };
        let row = Row::new(&Fleet::new(&document([rack("a", 42), high], [], [])));
        assert_eq!((row.cabinets[1].rect.y.round(), row.height), (0., 3000. + cabinet_size(&rack("c", 6)).1));
    }

    #[test]
    fn areas_stand_apart_and_a_closed_one_is_only_as_wide_as_its_name() {
        let at = |id: &str, place: &str| Rack { location_id: Some(place.into()), ..rack(id, 12) };
        let mut doc = document([at("a", "one"), at("b", "one"), at("c", "two"), rack("d", 12)], [], []);
        for id in ["one", "two", "three"] {
            doc.locations.insert(Location { id: id.into(), ..Location::new(id, LocationKind::Room) });
        }
        let fleet = Fleet::new(&doc);
        let row = Row::new(&fleet);
        assert_eq!(row.areas.len(), 4, "a room without racks waits for one");
        for pair in row.areas.windows(2) {
            assert_eq!(pair[1].rect.x - pair[0].rect.x - pair[0].rect.width, AREA_GAP_MM);
        }
        for area in &row.areas {
            for i in area.racks.clone() {
                let cabinet = row.cabinets[i].rect;
                assert!(cabinet.x >= area.rect.x + AREA_PAD_MM - 1e-9);
                assert!(cabinet.x + cabinet.width <= area.rect.x + area.rect.width - AREA_PAD_MM + 1e-9);
            }
        }
        let shown = Shown { closed: vec![Some("one".into())], empty: vec!["three".into(), "two".into()] };
        let row = Row::arranged(&fleet, &shown);
        let places: Vec<_> = row.areas.iter().map(|a| a.place.as_ref().map(Id::as_str)).collect();
        assert_eq!(places, [Some("one"), Some("two"), Some("three"), None]);
        assert!(row.areas[0].closed && row.cabinets[0].hidden && !row.cabinets[2].hidden);
        assert_eq!(row.areas[0].rect.width, AREA_LEAST_MM);
        assert!(row.areas[2].racks.is_empty());
        // A hidden cabinet is under no point.
        assert!(
            (0..20).all(|i| row.cabinet_at(Point { x: f64::from(i) * 43., y: row.height - 1. }).is_none())
        );
    }
}
