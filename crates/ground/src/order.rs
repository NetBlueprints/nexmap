//! Lining things up on a plan, and spacing them out.

use std::collections::HashSet;

use nexmap_model::{Document, Id, Point, Rect, Spot};

use crate::{lay, placing::inside, plans};

/// What is brought into one line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Centre,
    Right,
    Top,
    Middle,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Across,
    Down,
}

/// What a thing covers of its plan. A rack is as large as it is, turned as it is turned. The
/// picture of anything else says nothing about its size, so that counts as a point.
fn covers(doc: &Document, spot: &Spot) -> Rect {
    let plan = doc.floor_plans.get(spot.floor_plan_id.as_str());
    let (wide, deep) = plan.and_then(|p| lay::footprint(doc, p, &spot.what)).unwrap_or_default();
    let (sin, cos) = spot.turn.unwrap_or(0.).to_radians().sin_cos();
    let across = wide * cos.abs() + deep * sin.abs();
    let down = wide * sin.abs() + deep * cos.abs();
    Rect { x: spot.x - across / 2., y: spot.y - down / 2., width: across, height: down }
}

/// The chosen things with what they cover, always in the same order.
fn chosen(doc: &Document, spots: &HashSet<Id>) -> Vec<(Id, Rect)> {
    let mut all: Vec<(Id, Rect)> = spots
        .iter()
        .filter_map(|id| doc.spots.get(id.as_str()))
        .map(|s| (s.id.clone(), covers(doc, s)))
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all
}

/// Puts the middles of things where they are said to be. Returns whether anything moved that
/// can be seen.
fn move_all(doc: &mut Document, places: Vec<(Id, Point)>) -> bool {
    let mut moved = false;
    for (id, to) in places {
        let Some(spot) = doc.spots.get(id.as_str()) else { continue };
        let Some(plan) = doc.floor_plans.get(spot.floor_plan_id.as_str()) else { continue };
        let to = inside(plans::bounds(doc, plan), to);
        if (spot.x - to.x).abs() + (spot.y - to.y).abs() > 1e-6 {
            moved = true;
            doc.spots.update(id.as_str(), |s| (s.x, s.y) = (to.x, to.y));
        }
    }
    moved
}

/// Brings things into one line. Returns false when they are in one already.
pub fn align(doc: &mut Document, spots: &HashSet<Id>, line: Edge) -> bool {
    let all = chosen(doc, spots);
    let Some(round) = all.iter().map(|(_, b)| *b).reduce(|a, b| a.union(&b)) else { return false };
    let middle = round.center();
    let places = all
        .into_iter()
        .map(|(id, b)| {
            let Point { x, y } = b.center();
            let (x, y) = match line {
                Edge::Left => (round.x + b.width / 2., y),
                Edge::Centre => (middle.x, y),
                Edge::Right => (round.x + round.width - b.width / 2., y),
                Edge::Top => (x, round.y + b.height / 2.),
                Edge::Middle => (x, middle.y),
                Edge::Bottom => (x, round.y + round.height - b.height / 2.),
            };
            (id, Point { x, y })
        })
        .collect();
    move_all(doc, places)
}

/// Makes the gaps between three or more things the same. The outer two stay. Returns false
/// when they are the same already.
pub fn space(doc: &mut Document, spots: &HashSet<Id>, way: Way) -> bool {
    let mut all = chosen(doc, spots);
    if all.len() < 3 {
        return false;
    }
    let across = way == Way::Across;
    let low = |b: &Rect| if across { b.x } else { b.y };
    let long = |b: &Rect| if across { b.width } else { b.height };
    all.sort_by(|a, b| low(&a.1).total_cmp(&low(&b.1)));
    let start = low(&all[0].1);
    let end = all.iter().map(|(_, b)| low(b) + long(b)).fold(f64::NEG_INFINITY, f64::max);
    let taken: f64 = all.iter().map(|(_, b)| long(b)).sum();
    let gap = (end - start - taken) / (all.len() - 1) as f64;
    let mut at = start;
    let places = all
        .into_iter()
        .map(|(id, b)| {
            let Point { x, y } = b.center();
            let own = at + long(&b) / 2.;
            at += long(&b) + gap;
            (id, if across { Point { x: own, y } } else { Point { x, y: own } })
        })
        .collect();
    move_all(doc, places)
}

#[cfg(test)]
mod tests {
    use nexmap_model::{Device, DeviceType, FloorPlan, Rack, SpotThing};

    use super::*;

    /// Three devices and a rack of 600 by 1000 mm, on a plan where a unit is a centimetre.
    fn floor() -> (Document, HashSet<Id>) {
        let mut doc = Document::new("Floor");
        let plan =
            FloorPlan { id: "p".into(), metres_per_unit: Some(0.01), ..FloorPlan::new(None, 1000., 800.) };
        doc.floor_plans.insert(plan);
        for (id, x, y) in [("a", 100., 100.), ("b", 420., 130.), ("c", 300., 400.)] {
            let device = Device::new(DeviceType::Camera, 0., 0., "l".into());
            doc.devices.insert(Device { id: id.into(), ..device });
            let spot = Spot::new("p".into(), SpotThing::device(id.into()), Point { x, y });
            doc.spots.insert(Spot { id: id.into(), ..spot });
        }
        let rack = Rack { id: "r".into(), width_in: None, depth_mm: Some(1000.), ..Rack::new("Rack", 42) };
        doc.racks.insert(rack);
        let spot = Spot::new("p".into(), SpotThing::rack("r".into()), Point { x: 700., y: 300. });
        doc.spots.insert(Spot { id: "r".into(), ..spot });
        (doc, ["a", "b", "c"].into_iter().map(Id::from).collect())
    }

    fn at(doc: &Document, id: &str) -> (f64, f64) {
        doc.spots.get(id).map(|s| (s.x.round(), s.y.round())).unwrap()
    }

    #[test]
    fn things_come_into_one_line_and_stay_where_they_are_along_it() {
        for (line, want) in [
            (Edge::Left, [(100., 100.), (100., 130.), (100., 400.)]),
            (Edge::Centre, [(260., 100.), (260., 130.), (260., 400.)]),
            (Edge::Right, [(420., 100.), (420., 130.), (420., 400.)]),
            (Edge::Top, [(100., 100.), (420., 100.), (300., 100.)]),
            (Edge::Middle, [(100., 250.), (420., 250.), (300., 250.)]),
            (Edge::Bottom, [(100., 400.), (420., 400.), (300., 400.)]),
        ] {
            let (mut doc, spots) = floor();
            assert!(align(&mut doc, &spots, line), "{line:?}");
            assert_eq!(["a", "b", "c"].map(|id| at(&doc, id)), want, "{line:?}");
            assert_eq!(at(&doc, "r"), (700., 300.));
            assert!(!align(&mut doc, &spots, line), "{line:?} twice");
        }
    }

    #[test]
    fn the_outer_two_stay_when_things_are_spaced_out() {
        let (mut doc, spots) = floor();
        assert!(space(&mut doc, &spots, Way::Across));
        assert_eq!(["a", "b", "c"].map(|id| at(&doc, id)), [(100., 100.), (420., 130.), (260., 400.)]);
        assert!(space(&mut doc, &spots, Way::Down));
        assert_eq!(["a", "b", "c"].map(|id| at(&doc, id).1), [100., 250., 400.]);
        assert!(!space(&mut doc, &spots, Way::Down));
        let two = ["a", "b"].into_iter().map(Id::from).collect();
        assert!(!space(&mut doc, &two, Way::Across));
    }

    #[test]
    fn a_rack_is_lined_up_by_its_sides_as_it_is_turned() {
        let (mut doc, _) = floor();
        let both: HashSet<Id> = ["a", "r"].into_iter().map(Id::from).collect();
        align(&mut doc, &both, Edge::Bottom);
        // 300 and half of a metre.
        assert_eq!(at(&doc, "a"), (100., 350.));
        let (mut doc, _) = floor();
        doc.spots.update("r", |s| s.turn = Some(90.));
        align(&mut doc, &both, Edge::Right);
        assert_eq!(at(&doc, "a").0, 750.);
        assert_eq!(at(&doc, "r"), (700., 300.));
    }

    #[test]
    fn nothing_leaves_the_plan() {
        let (mut doc, _) = floor();
        doc.spots.update("r", |s| s.x = 5.);
        align(&mut doc, &["a", "r"].into_iter().map(Id::from).collect(), Edge::Left);
        assert!(at(&doc, "a").0 >= 0.);
    }
}
