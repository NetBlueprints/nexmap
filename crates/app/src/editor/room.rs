//! Finds room on the drawing for what is added without a place of its own, so that it
//! covers no device, no name and no note.

use std::collections::HashSet;

use nexmap_model::{CanvasObject, Device, Document, Id, ObjectContent, Point, Rect};
use nexmap_plan::clone::Clipboard;

use super::{
    canvas::Canvas,
    scene::{Blocks, Plane, Scene, covers, widen},
    session::Session,
};

/// Space left between two devices with their names.
const GAP: f64 = 12.;
/// How far apart the places are that are tried.
const STEP: f64 = 32.;
/// Places tried to each side.
const REACH: i32 = 48;
/// What is beside counts as nearer than what is above or below, so that several devices
/// added one after another stand in a row.
const BESIDE: f64 = 2.2;

/// What is on a drawing already.
struct Taken {
    blocks: Blocks,
    /// Zones and pictures. They may lie under things, but not under one just like them.
    grounds: Vec<Rect>,
    bounds: Option<Rect>,
}

impl Taken {
    /// Everything there is, also what is left out of sight for now.
    fn new(document: &Document, plane: Plane) -> Self {
        let whole;
        let mut taken = Self { blocks: Blocks::default(), grounds: Vec::new(), bounds: None };
        let mut add = |r: Rect| {
            taken.blocks.add(r);
            taken.bounds = Some(taken.bounds.map_or(r, |b| b.union(&r)));
        };
        if plane == Plane::Flat {
            document.devices.iter().filter(|d| !d.is_parked()).for_each(|d| add(covers(d)));
        } else {
            whole = Scene::new(document, plane);
            whole.nodes.iter().for_each(|n| add(n.covers()));
        }
        for o in document.objects.iter().filter(|o| o.is_on_diagram()) {
            match o.content {
                ObjectContent::Text { .. } => add(on(o.bounds(), plane)),
                _ => taken.grounds.push(o.bounds()),
            }
        }
        taken
    }
}

/// Something upright, as it lies on the plane.
fn on(r: Rect, plane: Plane) -> Rect {
    let c = plane.project(r.center());
    Rect { x: c.x - r.width / 2., y: c.y - r.height / 2., ..r }
}

fn moved(r: Rect, by: Point) -> Rect {
    Rect { x: r.x + by.x, y: r.y + by.y, ..r }
}

/// The offset nearest to none at which `fits` holds.
fn nearest(step: f64, mut fits: impl FnMut(Point) -> bool) -> Option<Point> {
    let mut tries: Vec<(f64, i32, i32)> = (-REACH..=REACH)
        .flat_map(|j| (-REACH..=REACH).map(move |i| (i, j)))
        .map(|(i, j)| (f64::from(i).hypot(f64::from(j) * BESIDE), i, j))
        .collect();
    // To the right first, and then below.
    tries.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)).then(b.2.cmp(&a.2)));
    tries
        .into_iter()
        .map(|(_, i, j)| Point { x: f64::from(i) * step, y: f64::from(j) * step })
        .find(|by| fits(*by))
}

/// How far to move `things` so that they cover nothing: within `view` if they can be, or
/// else as near as there is room.
fn clear(taken: &Taken, things: &[Rect], view: Option<Rect>) -> Point {
    let Some(all) = things.iter().copied().reduce(|a, b| a.union(&b)) else { return Point::default() };
    let free = |by: Point| things.iter().all(|r| !taken.blocks.touches(&widen(moved(*r, by), GAP)));
    let inside = |by: Point, view: &Rect| {
        let r = moved(all, by);
        view.contains(Point { x: r.x, y: r.y })
            && view.contains(Point { x: r.x + r.width, y: r.y + r.height })
    };
    if let Some(view) = view
        && all.width <= view.width
        && all.height <= view.height
    {
        // From afar a finer search would be about what nobody can tell apart.
        let step = STEP.max(view.width.max(view.height) / f64::from(REACH));
        if let Some(by) = nearest(step, |by| inside(by, &view) && free(by)) {
            return by;
        }
    }
    let past = |b: Rect| Point { x: b.x + b.width + GAP * 2. - all.x, y: 0. };
    nearest(STEP * 2., free).unwrap_or_else(|| taken.bounds.map_or(Point::default(), past))
}

/// Makes a change that may bring devices of its own, such as a converter between two others,
/// and moves those to the nearest place where they cover nothing.
pub fn with_room<T>(document: &mut Document, change: impl FnOnce(&mut Document) -> T) -> T {
    let before: HashSet<Id> = document.devices.ids().cloned().collect();
    let done = change(document);
    let is_new = |d: &&Device| !before.contains(&d.id) && !d.is_parked();
    let new: Vec<Device> = document.devices.iter().filter(is_new).cloned().collect();
    if new.is_empty() {
        return done;
    }
    let mut taken = Taken::new(document, Plane::Flat);
    taken.blocks = Blocks::default();
    let own: HashSet<&Id> = new.iter().map(|d| &d.id).collect();
    let others = document.devices.iter().filter(|d| !d.is_parked() && !own.contains(&d.id));
    others.for_each(|d| taken.blocks.add(covers(d)));
    let notes = document.objects.iter().filter(|o| o.is_on_diagram());
    let notes = notes.filter(|o| matches!(o.content, ObjectContent::Text { .. }));
    notes.for_each(|o| taken.blocks.add(o.bounds()));
    for device in &new {
        let by = clear(&taken, &[covers(device)], None);
        taken.blocks.add(moved(covers(device), by));
        document.devices.update(device.id.as_str(), |d| (d.x, d.y) = (d.x + by.x, d.y + by.y));
    }
    done
}

impl Session {
    /// Where copies go: `want` from where they were, or as near to that as they cover
    /// nothing.
    pub(super) fn room_for(&self, copied: &Clipboard, want: Point, view: Option<Rect>) -> Point {
        let taken = Taken::new(self.document(), Plane::Flat);
        let mut things: Vec<Rect> = copied.devices.iter().map(|d| moved(covers(d), want)).collect();
        // Many of them go together as one block, or it would take too long.
        if things.len() > 300 {
            things = things.into_iter().reduce(|a, b| a.union(&b)).into_iter().collect();
        }
        let (notes, grounds): (Vec<&CanvasObject>, Vec<&CanvasObject>) =
            copied.objects.iter().partition(|o| matches!(o.content, ObjectContent::Text { .. }));
        things.extend(notes.iter().map(|o| moved(o.bounds(), want)));
        let mut by = clear(&taken, &things, view);
        // A zone right on top of its copy looks like one zone.
        let same = |by: Point| {
            let at = |o: &CanvasObject| moved(o.bounds(), Point { x: want.x + by.x, y: want.y + by.y });
            let near = |a: &Rect, b: &Rect| {
                (a.x - b.x).abs()
                    + (a.y - b.y).abs()
                    + (a.width - b.width).abs()
                    + (a.height - b.height).abs()
                    < 8.
            };
            grounds.iter().any(|o| taken.grounds.iter().any(|g| near(g, &at(o))))
        };
        while things.is_empty() && same(by) && by.x < 40. * 1000. {
            by = Point { x: by.x + 40., y: by.y + 40. };
        }
        Point { x: want.x + by.x, y: want.y + by.y }
    }
}

impl Canvas {
    /// The part of the plane that is in sight and clear of the floating controls.
    pub(super) fn in_sight(&self) -> Option<Rect> {
        let (width, height) = self.window_size();
        let (left, top, bottom) = self.insets();
        let (width, height) = (width - left - 24., height - top.max(12.) - bottom.max(12.) - 40.);
        if width <= 0. || height <= 0. {
            return None;
        }
        let corner = self.viewport.to_scene(Point { x: left + 12., y: top.max(12.) + 8. });
        let scale = self.viewport.scale;
        Some(Rect { x: corner.x, y: corner.y, width: width / scale, height: height / scale })
    }

    /// Room for a new device nearest to a place on the flat drawing. `draft` is the device
    /// as it would be there. It stays in sight if there is room, and if `beside`, what it
    /// goes with, is.
    pub(super) fn free_spot(&self, draft: &Device, want: Point, beside: Point, document: &Document) -> Point {
        let taken = Taken::new(document, self.plane);
        let own = covers(draft);
        let (c, at) = (draft.bounds().center(), self.plane.project(want));
        let own = Rect { x: own.x - c.x + at.x, y: own.y - c.y + at.y, ..own };
        let view = self.in_sight().filter(|v| v.contains(self.plane.project(beside)));
        let by = clear(&taken, &[own], view);
        self.plane.unproject(Point { x: at.x + by.x, y: at.y + by.y })
    }

    /// Goes to what was just added, if any of it is out of sight.
    pub(super) fn follow_to(&mut self, ids: &HashSet<Id>, cx: &mut gpui_kit::Context<Self>) {
        self.renew_scene(cx);
        let Some(area) = self.scene.area_of(ids) else { return };
        let (width, height) = self.window_size();
        let view = self.viewport.visible(width, height);
        let end = Point { x: area.x + area.width, y: area.y + area.height };
        if width > 0. && !(view.contains(Point { x: area.x, y: area.y }) && view.contains(end)) {
            self.reveal(&ids.iter().cloned().collect::<Vec<_>>(), cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use nexmap_model::DeviceType;

    use super::*;

    fn row(count: usize) -> Document {
        let mut document = Document::new("Test");
        let layer = document.layers.at(0).unwrap().id.clone();
        for i in 0..count {
            document.devices.insert(Device::new(DeviceType::Switch, i as f64 * 100., 0., layer.clone()));
        }
        document
    }

    #[test]
    fn what_has_room_stays_and_the_rest_goes_to_the_nearest_place() {
        let thing = Rect { x: -30., y: -30., width: 80., height: 100. };
        assert_eq!(clear(&Taken::new(&row(0), Plane::Flat), &[thing], None), Point::default());
        let taken = Taken::new(&row(3), Plane::Flat);
        let by = clear(&taken, &[thing], None);
        assert!(!taken.blocks.touches(&moved(thing, by)));
        assert!(by.x.hypot(by.y) < 200., "{by:?}");
    }

    #[test]
    fn the_view_is_left_only_when_it_is_full() {
        let taken = Taken::new(&row(6), Plane::Flat);
        let thing = Rect { x: 200., y: 0., width: 80., height: 100. };
        let tall = Rect { x: -50., y: -400., width: 700., height: 800. };
        let by = clear(&taken, &[thing], Some(tall));
        assert!((moved(thing, by).y - thing.y).abs() > 80. && by.x.abs() < 1.);
        let slim = Rect { x: -50., y: -60., width: 700., height: 200. };
        let by = clear(&taken, &[thing], Some(slim));
        assert!(!taken.blocks.touches(&moved(thing, by)), "there is always room somewhere");
    }
}
