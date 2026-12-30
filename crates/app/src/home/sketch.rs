//! Project covers: a small true drawing of the design when nobody has set a picture.

use std::{fs::File, io::Read, path::Path, rc::Rc};

use gpui_kit::{component::ActiveTheme as _, *};
use nexmap_art::{Device as ArtDevice, Icon};
use nexmap_engine::topology::is_parked;
use nexmap_model::{Document, Logos, Rect};

use crate::theme::Signal;

/// Designs over this size are not opened just to draw a cover.
const MAX_FILE: u64 = 24 * 1024 * 1024;
/// More than this cannot be told apart on a cover, and costs time every frame.
const MAX_DEVICES: usize = 240;
const MAX_LINKS: usize = 360;
/// Devices drawn larger than this, in pixels, show their icon.
const ICON_FROM: f32 = 13.;

/// A design boiled down to what a cover can show, in the design's own units.
#[derive(Debug, Default, PartialEq)]
pub struct Sketch {
    width: f32,
    height: f32,
    /// Middle, and which icon.
    devices: Vec<([f32; 2], Icon)>,
    links: Vec<[[f32; 2]; 2]>,
    zones: Vec<[f32; 4]>,
    /// The best connected device: where the eye should land.
    hub: Option<usize>,
}

/// What a cover shows: the diagram, or the racks of a design that is only racks.
pub enum Drawing {
    Diagram(Sketch),
    /// The design, with no more in it than the picture needs.
    Racks(Box<Document>),
}

/// Reads a project's file for its card: what to draw, and its logo. Nothing where there is
/// nothing, or it cannot be read.
pub fn read(path: &Path) -> (Option<Drawing>, Logos) {
    let document = || {
        let mut bytes = Vec::new();
        File::open(path).ok()?.take(MAX_FILE + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() as u64 > MAX_FILE {
            return None;
        }
        // Whether it may open is for the library to say, and it has.
        Some(nexmap_model::load_any(&bytes).ok()?.document)
    };
    let Some(document) = document() else { return (None, Logos::default()) };
    (Drawing::of(&document), document.logos())
}

impl Drawing {
    pub fn of(document: &Document) -> Option<Self> {
        if nexmap_library::Shape::is_placed(document) {
            return Sketch::of_floor(document).map(Self::Diagram);
        }
        match Sketch::of(document) {
            Some(sketch) => Some(Self::Diagram(sketch)),
            None if document.racks.is_empty() => None,
            None => Some(Self::Racks(Box::new(crate::rack::cut_down(document)))),
        }
    }
}

impl Sketch {
    pub fn of(document: &Document) -> Option<Self> {
        // Gear that is only in a rack has no place on the diagram.
        let mut document = document.clone();
        document.devices.retain(|device| !is_parked(device));
        let whole = document
            .devices
            .iter()
            .map(|d| d.bounds())
            .chain(document.objects.iter().map(|o| o.bounds()))
            .filter(|r| [r.x, r.y, r.width, r.height].iter().all(|v| v.is_finite()))
            .reduce(|a: Rect, b| a.union(&b))?;
        if document.devices.is_empty() || !whole.width.is_finite() || !whole.height.is_finite() {
            return None;
        }
        let at = |x: f64, y: f64| [(x - whole.x) as f32, (y - whole.y) as f32];
        let middle = |r: Rect| at(r.center().x, r.center().y);
        let mut degree = std::collections::HashMap::<&str, usize>::new();
        let every = document.links.len().div_ceil(MAX_LINKS).max(1);
        let mut links = Vec::new();
        for (i, link) in document.links.iter().enumerate() {
            for end in [&link.source_id, &link.target_id] {
                *degree.entry(end.as_str()).or_default() += 1;
            }
            if i % every == 0
                && let (Some(a), Some(b)) = (
                    document.devices.get(link.source_id.as_str()),
                    document.devices.get(link.target_id.as_str()),
                )
            {
                links.push([middle(a.bounds()), middle(b.bounds())]);
            }
        }
        let every = document.devices.len().div_ceil(MAX_DEVICES).max(1);
        let shown: Vec<_> = document.devices.iter().step_by(every).collect();
        let hub = shown
            .iter()
            .enumerate()
            .max_by_key(|(i, d)| (degree.get(d.id.as_str()).copied(), std::cmp::Reverse(*i)))
            .map(|(i, _)| i);
        let devices = shown
            .iter()
            .map(|d| {
                let icon = ArtDevice::from_slug(d.device_type.as_str()).map_or(Icon::Generic, |a| a.icon());
                (middle(d.bounds()), icon)
            })
            .collect();
        let zones = document
            .objects
            .iter()
            .take(24)
            .map(|o| {
                let [x, y] = at(o.x, o.y);
                [x, y, o.width as f32, o.height as f32]
            })
            .collect();
        Some(Self {
            width: (whole.width as f32).max(1.),
            height: (whole.height as f32).max(1.),
            devices,
            links,
            zones,
            hub,
        })
    }

    /// The first floor with something on it: its walls, and what stands there.
    fn of_floor(document: &Document) -> Option<Self> {
        let all = nexmap_ground::plans::in_order(document);
        let holds = |id: &nexmap_model::Id| {
            document.spots.iter().any(|s| s.floor_plan_id == *id)
                || document.room_outlines.iter().any(|o| o.floor_plan_id == *id)
        };
        let plan = all.iter().find(|p| holds(&p.id)).or(all.first())?;
        let at = |x: f64, y: f64| [x as f32, y as f32];
        let mut links = Vec::new();
        for room in document.room_outlines.iter().filter(|o| o.floor_plan_id == plan.id) {
            let ends = room.corners.iter().chain(room.corners.first());
            let ends: Vec<_> = ends.map(|p| at(p.x, p.y)).collect();
            links.extend(
                ends.windows(2).map(|two| [two[0], two[1]]).take(MAX_LINKS - links.len().min(MAX_LINKS)),
            );
        }
        let here = document.spots.iter().filter(|s| s.floor_plan_id == plan.id).take(MAX_DEVICES);
        let devices = here
            .filter_map(|spot| {
                let slug = match spot.what.kind {
                    nexmap_model::SpotKind::Rack => "rack",
                    _ => document.devices.get(spot.what.id.as_str())?.device_type.as_str(),
                };
                let icon = ArtDevice::from_slug(slug).map_or(Icon::Generic, |a| a.icon());
                Some((at(spot.x, spot.y), icon))
            })
            .collect();
        let (width, height) = ((plan.width as f32).max(1.), (plan.height as f32).max(1.));
        Some(Self { width, height, devices, links, zones: vec![[0., 0., width, height]], hub: None })
    }

    /// The gap between neighbours decides how large a device can be drawn.
    fn spacing(&self) -> f32 {
        (self.width * self.height / self.devices.len().max(1) as f32).sqrt()
    }
}

/// Draws a sketch to fill its element, in the theme's own colours.
pub fn sketch(drawing: Rc<Sketch>) -> impl IntoElement {
    canvas(|_, _, _| (), move |bounds, _, window, cx| paint(&drawing, bounds, window, cx)).size_full()
}

fn paint(drawing: &Sketch, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let margin = (height * 0.17).clamp(8., 34.);
    let (room_x, room_y) = (width - margin * 2., height - margin * 2.);
    if room_x <= 0. || room_y <= 0. {
        return;
    }
    // Small designs keep some air around them instead of filling the cover.
    let scale = (room_x / drawing.width).min(room_y / drawing.height).min(height / 420.);
    let left = (width - drawing.width * scale) / 2.;
    let top = (height - drawing.height * scale) / 2.;
    let at = |[x, y]: [f32; 2]| {
        point(bounds.origin.x + px(left + x * scale), bounds.origin.y + px(top + y * scale))
    };
    let theme = cx.theme();
    let (ink, muted, paper) = (theme.foreground, theme.muted_foreground, theme.popover);
    let spark = Signal::of(cx).spark;

    for [x, y, w, h] in &drawing.zones {
        let area = Bounds::new(at([*x, *y]), size(px(w * scale), px(h * scale)));
        window.paint_quad(quad(
            area,
            px(3.),
            muted.opacity(0.05),
            px(1.),
            muted.opacity(0.22),
            BorderStyle::Dashed,
        ));
    }

    let mut lines = PathBuilder::stroke(px(if drawing.links.len() > 80 { 0.75 } else { 1. }));
    for [a, b] in &drawing.links {
        lines.move_to(at(*a));
        lines.line_to(at(*b));
    }
    if let Ok(path) = lines.build() {
        window.paint_path(path, muted.opacity(if drawing.links.len() > 80 { 0.35 } else { 0.55 }));
    }

    let side = (drawing.spacing() * scale * 0.5).clamp(2.5, (height * 0.15).clamp(16., 30.));
    for (i, (middle, icon)) in drawing.devices.iter().enumerate() {
        let middle = at(*middle);
        let box_at =
            |side: f32| Bounds::new(middle - point(px(side / 2.), px(side / 2.)), size(px(side), px(side)));
        let hub = drawing.hub == Some(i);
        if side < ICON_FROM {
            let colour = if hub { spark } else { ink.opacity(0.8) };
            window.paint_quad(fill(box_at(side), colour).corner_radii(px(side * 0.28)));
            continue;
        }
        window.paint_quad(quad(box_at(side), px(3.), paper, px(1.), muted.opacity(0.45), BorderStyle::Solid));
        let path = format!("signal/{}.svg", icon.slug());
        // A missing icon leaves the box, which still says there is a device.
        let _ = window.paint_svg(box_at(side * 0.66), path.into(), None, Default::default(), ink, cx);
        if hub {
            let corner = middle + point(px(side / 2.), px(-side / 2.));
            let dot = |r: f32| Bounds::new(corner - point(px(r), px(r)), size(px(r * 2.), px(r * 2.)));
            window.paint_quad(fill(dot(3.), spark).corner_radii(px(3.)));
        }
    }
}

#[cfg(test)]
mod tests {
    use nexmap_model::{Device, DeviceType, Document, Link};

    use super::{Drawing, MAX_DEVICES, Sketch};

    #[test]
    fn the_cover_of_a_rack_design_is_its_racks() {
        let mut document = nexmap_rack::rooms::ROOMS[4].document(Default::default());
        let Some(Drawing::Racks(small)) = Drawing::of(&document) else { panic!("not the racks") };
        assert_eq!((small.racks.len(), small.devices.len()), (4, document.devices.len()));
        // Notes on a rack are no diagram.
        let rack = document.racks.ids().next().cloned().expect("a rack");
        nexmap_rack::notes::add(&mut document, rack.as_str(), None, "Mind the step", "");
        assert!(matches!(Drawing::of(&document), Some(Drawing::Racks(_))));
        let both = nexmap_rack::rooms::Ready::Room(&nexmap_rack::rooms::ROOMS[4])
            .on_both_sides(Default::default())
            .expect("it has cables");
        assert!(matches!(Drawing::of(&both), Some(Drawing::Diagram(_))));
        assert!(Drawing::of(&Document::new("Blank")).is_none());
    }

    #[test]
    fn a_cover_shows_the_design_and_finds_its_hub() {
        let mut document = Document::new("Test");
        assert_eq!(Sketch::of(&document), None, "nothing to draw");
        let layer = document.layers.at(0).expect("a layer").id.clone();
        for (i, id) in ["a", "b", "c"].into_iter().enumerate() {
            let device = Device::new(DeviceType::Switch, i as f64 * 200., 0., layer.clone());
            document.devices.insert(Device { id: id.into(), ..device });
        }
        for (from, to) in [("a", "b"), ("b", "c")] {
            document.links.insert(Link::new(from.into(), to.into(), layer.clone()));
        }
        let sketch = Sketch::of(&document).expect("a sketch");
        assert_eq!((sketch.devices.len(), sketch.links.len(), sketch.hub), (3, 2, Some(1)));
    }

    #[test]
    fn gear_that_is_only_in_a_rack_does_not_shrink_the_cover() {
        let mut document = Document::new("Test");
        let layer = document.layers.at(0).expect("a layer").id.clone();
        document.devices.insert(Device::new(DeviceType::Router, 100., 100., layer.clone()));
        let alone = Sketch::of(&document);
        document.devices.insert(Device::new(DeviceType::Server, -9999., -9999., layer));
        assert_eq!(Sketch::of(&document), alone);
    }

    #[test]
    fn a_huge_design_is_thinned() {
        let mut document = Document::new("Large");
        let layer = document.layers.at(0).expect("a layer").id.clone();
        for i in 0..2000 {
            document.devices.insert(Device::new(DeviceType::Server, i as f64, 0., layer.clone()));
        }
        assert!(Sketch::of(&document).expect("a sketch").devices.len() <= MAX_DEVICES);
    }
}
