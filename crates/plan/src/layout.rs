//! Where devices go: a fresh layout for new ones, and tidying what is there.
//!
//! [`auto_layout`] arranges from scratch, so it is for devices nobody has placed.
//! [`tidy_up`] finishes the arrangement the user already made: what is almost a row
//! becomes one, and nothing is rearranged.

mod fresh;
mod tidy;

use std::collections::{HashMap, HashSet};

use nexmap_engine::{
    fit::is_stack_link,
    topology::{is_parked, stacks_as_one},
};
use nexmap_model::{Device, Document, Id, Layer, ObjectContent, Point, Rect};

pub(crate) use fresh::layout_in_blocks;
pub use fresh::{LayoutNode, layout_positions};
pub use tidy::{MAX_PUSH, TidyItem, tidy_positions};

/// Coordinates round halves up, on both sides of zero, so a shifted drawing
/// rounds the same way.
fn round(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// Whether a device is on the diagram and in view.
pub(crate) fn is_shown(doc: &Document, device: &Device) -> bool {
    !is_parked(device) && doc.layers.get(device.layer_id.as_str()).is_none_or(|l| l.visible)
}

pub(crate) fn is_fixed(doc: &Document, device: &Device) -> bool {
    device.is_locked() || layer_locked(doc.layers.get(device.layer_id.as_str()))
}

pub(crate) fn layer_locked(layer: Option<&Layer>) -> bool {
    layer.is_some_and(|l| l.locked)
}

/// Rows of a large design are broken here, so that it is about as wide as high.
fn most_in_a_row(devices: usize) -> usize {
    const LEAST: usize = 24;
    devices.isqrt().max(LEAST)
}

/// Arranges devices afresh: the way in on top, a row per hop below it. With
/// `only`, just those devices move, and the block stays where it was. Locked and
/// hidden devices never move. Bends in links between moved devices are dropped,
/// because they were made for the old places. Returns how many devices moved.
pub fn auto_layout(doc: &mut Document, only: Option<&HashSet<Id>>) -> usize {
    let chosen: Vec<&Device> = doc
        .devices
        .iter()
        .filter(|d| only.is_none_or(|ids| ids.contains(&d.id)))
        .filter(|d| is_shown(doc, d) && !is_fixed(doc, d))
        .collect();
    let index: HashMap<&Id, usize> = chosen.iter().enumerate().map(|(i, d)| (&d.id, i)).collect();
    let links: Vec<(usize, usize, bool)> = doc
        .links
        .iter()
        .filter_map(|l| Some((*index.get(&l.source_id)?, *index.get(&l.target_id)?, is_stack_link(doc, l))))
        .collect();
    let links = stacks_as_one(chosen.len(), &links);
    let nodes: Vec<LayoutNode> = chosen.iter().map(|d| LayoutNode::from(*d)).collect();
    let mut places = layout_in_blocks(&nodes, &links, most_in_a_row(nodes.len()));
    if only.is_some()
        && let Some(was) = chosen.iter().map(|d| d.bounds()).reduce(|a, b| a.union(&b))
    {
        let left = places.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
        let top = places.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
        for p in &mut places {
            p.x += round(was.x) - left;
            p.y += round(was.y) - top;
        }
    }
    let moves: HashMap<Id, Point> = chosen
        .iter()
        .zip(places)
        .filter(|(d, p)| d.x != p.x || d.y != p.y)
        .map(|(d, p)| (d.id.clone(), p))
        .collect();
    for (id, to) in &moves {
        doc.devices.update(id.as_str(), |d| (d.x, d.y) = (to.x, to.y));
    }
    let bent: Vec<Id> = doc
        .links
        .iter()
        .filter(|l| l.waypoints.is_some())
        .filter(|l| moves.contains_key(&l.source_id) || moves.contains_key(&l.target_id))
        .map(|l| l.id.clone())
        .collect();
    for id in bent {
        doc.links.update(id.as_str(), |l| l.waypoints = None);
    }
    moves.len()
}

/// Straightens rows and columns, evens out gaps and separates overlapping names,
/// keeping the user's arrangement. With two or more movable devices in
/// `selection`, only those move. `covers` gives the area a device takes up when
/// drawn, artwork and name included. Returns how many devices moved.
pub fn tidy_up(doc: &mut Document, selection: &HashSet<Id>, covers: impl Fn(&Device) -> Rect) -> usize {
    let shown: Vec<&Device> = doc.devices.iter().filter(|d| is_shown(doc, d)).collect();
    let picked = shown.iter().filter(|d| selection.contains(&d.id) && !is_fixed(doc, d)).count();
    let items: Vec<TidyItem> = shown
        .iter()
        .map(|d| TidyItem {
            bounds: d.bounds(),
            covers: covers(d),
            fixed: is_fixed(doc, d) || (picked > 1 && !selection.contains(&d.id)),
        })
        .collect();
    let zones: Vec<Rect> = doc
        .objects
        .iter()
        .filter(|o| matches!(o.content, ObjectContent::Shape { .. }))
        .filter(|o| doc.layers.get(o.layer_id.as_str()).is_none_or(|l| l.visible))
        .map(|o| o.bounds())
        .collect();
    let moves: HashMap<Id, Point> = shown
        .iter()
        .zip(tidy_positions(&items, &zones))
        .filter_map(|(d, to)| Some((d.id.clone(), to?)))
        .collect();
    if moves.is_empty() {
        return 0;
    }

    let mut bends = Vec::new();
    for link in doc.links.iter() {
        let Some(old) = link.waypoints.as_ref().filter(|w| !w.is_empty()) else { continue };
        if layer_locked(doc.layers.get(link.layer_id.as_str()))
            || !(moves.contains_key(&link.source_id) || moves.contains_key(&link.target_id))
        {
            continue;
        }
        let ends: Vec<(Point, Point)> = [&link.source_id, &link.target_id]
            .into_iter()
            .filter_map(|id| {
                let device = doc.devices.get(id.as_str())?;
                let from = device.bounds().center();
                let to = moves
                    .get(id)
                    .map_or(from, |to| Point { x: to.x + device.width / 2., y: to.y + device.height / 2. });
                Some((from, to))
            })
            .collect();
        bends.push((link.id.clone(), tidy::follow_bends(old, &ends)));
    }
    for (id, to) in &moves {
        doc.devices.update(id.as_str(), |d| (d.x, d.y) = (to.x, to.y));
    }
    for (id, to) in bends {
        doc.links.update(id.as_str(), |l| l.waypoints = Some(to));
    }
    moves.len()
}

/// How often links cross, when rows would leave less than half of it. Tidying keeps the places
/// somebody chose, so it cannot help there. Too large a design is not looked at.
pub fn tangled(doc: &Document) -> Option<usize> {
    const WORTH_A_WORD: usize = 4;
    const MOST_LINKS: usize = 600;
    if doc.links.len() > MOST_LINKS {
        return None;
    }
    let now = crossings(doc);
    if now < WORTH_A_WORD {
        return None;
    }
    let mut rows = doc.clone();
    auto_layout(&mut rows, None);
    (crossings(&rows) * 2 < now).then_some(now)
}

/// How many pairs of links cross on their way from the middle of one device to the next.
fn crossings(doc: &Document) -> usize {
    let middle = |id: &Id| {
        let device = doc.devices.get(id.as_str()).filter(|d| is_shown(doc, d))?;
        let b = device.bounds();
        Some((b.x + b.width / 2., b.y + b.height / 2.))
    };
    let lines: Vec<_> = doc
        .links
        .iter()
        .filter_map(|l| Some(([&l.source_id, &l.target_id], middle(&l.source_id)?, middle(&l.target_id)?)))
        .collect();
    let side =
        |a: (f64, f64), b: (f64, f64), p: (f64, f64)| (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
    let mut found = 0;
    for (i, (ends, a, b)) in lines.iter().enumerate() {
        for (others, c, d) in lines.iter().skip(i + 1) {
            // Two that meet at a device do not cross there.
            let apart = !ends.iter().any(|end| others.contains(end));
            let cross = side(*a, *b, *c) * side(*a, *b, *d) < 0. && side(*c, *d, *a) * side(*c, *d, *b) < 0.;
            found += usize::from(apart && cross);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use nexmap_model::DeviceType;

    use super::*;
    use crate::testing::*;

    fn place(doc: &mut Document, id: &str, x: f64, y: f64) {
        doc.devices.update(id, |d| (d.x, d.y) = (x, y));
    }

    fn at(doc: &Document, id: &str) -> (f64, f64) {
        let d = doc.devices.get(id).unwrap();
        (d.x, d.y)
    }

    #[test]
    fn a_large_design_is_laid_out_about_as_wide_as_high() {
        let mut tree = Document::new("tree");
        add(&mut tree, DeviceType::Switch, "d0");
        let mut loose = tree.clone();
        for i in 1..2000 {
            for doc in [&mut tree, &mut loose] {
                add(doc, DeviceType::Switch, &format!("d{i}"));
            }
            // Forty under the first, and fifty under each of those.
            let above = if i <= 40 { 0 } else { (i - 41) / 50 + 1 };
            join(&mut tree, &format!("d{above}"), &format!("d{i}"));
        }
        for (what, mut doc) in [("tree", tree), ("loose", loose)] {
            auto_layout(&mut doc, None);
            let all = doc.devices.iter().map(Device::bounds).reduce(|a, b| a.union(&b)).unwrap();
            let shape = all.width / all.height;
            assert!((0.4..2.5).contains(&shape), "{what}: {} by {}", all.width, all.height);
        }
    }

    #[test]
    fn a_tangle_is_told_from_a_drawing_in_order() {
        let gear = "switch:S switch:T server:A server:B server:C server:D server:E server:F";
        let mut doc = design(gear, "S-A S-B S-C T-D T-E T-F S-T");
        auto_layout(&mut doc, None);
        assert_eq!(tangled(&doc), None, "rows are no tangle");
        // The servers of one switch stand under the other.
        for (i, id) in ["S", "T"].iter().enumerate() {
            place(&mut doc, id, 200. + 500. * i as f64, 0.);
        }
        for (i, id) in ["D", "E", "F", "A", "B", "C"].iter().enumerate() {
            place(&mut doc, id, 150. * i as f64, 300.);
        }
        assert_eq!(tangled(&doc), Some(9));
    }

    #[test]
    fn tidying_a_selection_moves_only_the_selection() {
        let mut doc = design("switch:A switch:B switch:C", "");
        place(&mut doc, "B", 200., 6.);
        place(&mut doc, "C", 400., 9.);
        assert_eq!(tidy_up(&mut doc, &ids("B C"), Device::bounds), 2);
        assert_eq!((at(&doc, "A").1, at(&doc, "B").1, at(&doc, "C").1), (0., 0., 0.));
        assert_eq!(tidy_up(&mut doc, &ids(""), Device::bounds), 0, "nothing left to do");
    }

    #[test]
    fn locked_and_parked_devices_stay_and_bends_follow() {
        let mut doc = design("switch:A switch:B switch:P", "");
        place(&mut doc, "A", 0., 6.);
        place(&mut doc, "B", 300., 0.);
        place(&mut doc, "P", -9999., -9999.);
        doc.devices.update("B", |d| d.locked = Some(true));
        join_with(&mut doc, "A", "B", |l| l.waypoints = Some(vec![Point { x: 150., y: 26. }]));
        assert_eq!(tidy_up(&mut doc, &ids(""), Device::bounds), 1);
        assert_eq!(at(&doc, "A"), (0., 0.));
        assert_eq!(at(&doc, "P"), (-9999., -9999.));
        assert_eq!(doc.links.at(0).unwrap().waypoints, Some(vec![Point { x: 150., y: 20. }]));
    }

    #[test]
    fn a_fresh_layout_of_a_selection_stays_in_its_place() {
        let mut doc = design("router:R switch:S end-user:A end-user:B", "R-S S-A S-B");
        place(&mut doc, "R", 5000., 5000.);
        for (id, x) in [("S", 100.), ("A", 90.), ("B", 95.)] {
            place(&mut doc, id, x, 200.);
        }
        auto_layout(&mut doc, Some(&ids("S A B")));
        assert_eq!(at(&doc, "R"), (5000., 5000.));
        let s = at(&doc, "S");
        assert_eq!(s.1, 200.);
        assert!(at(&doc, "A").1 > s.1 && at(&doc, "A").1 == at(&doc, "B").1);
        assert_eq!(at(&doc, "A").0.min(at(&doc, "B").0), 90.);
    }
}
