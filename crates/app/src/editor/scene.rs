//! Where everything in a design is drawn. Worked out once for each revision, so
//! that panning, zooming and pointing never walk the document again.

use std::{
    cell::OnceCell,
    collections::{BTreeSet, HashMap, HashSet},
    rc::Rc,
};

use gpui_kit::SharedString;
use nexmap_art::Look;
use nexmap_engine::topology::is_parked;
use nexmap_model::{
    Arrow, Device, Document, Id, LineStyle, Link, ObjectContent, Point, Rect, Routing, ShapeKind,
};
use nexmap_plan::colour::parse_vlan_list;

use super::{
    ink::{Ink, vlan_ink},
    notes,
};

/// How far apart links between the same two devices run.
const LANE: f64 = 14.;
/// How far apart the lines of one link's VLANs run.
const STRAND: f64 = 5.;
/// The rough width of a letter of a link's label, in scene units.
pub const LETTER: f64 = 6.3;
pub const LABEL_HEIGHT: f64 = 15.;

/// How the flat drawing is laid out on the plane the viewport looks at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Plane {
    #[default]
    Flat,
    /// The drawing lies on the floor, seen from above a corner.
    Iso,
}

impl Plane {
    const ACROSS: f64 = 0.866;
    const DOWN: f64 = 0.5;

    pub fn project(self, p: Point) -> Point {
        match self {
            Self::Flat => p,
            Self::Iso => Point { x: (p.x - p.y) * Self::ACROSS, y: (p.x + p.y) * Self::DOWN },
        }
    }

    pub fn unproject(self, p: Point) -> Point {
        match self {
            Self::Flat => p,
            Self::Iso => {
                let (a, b) = (p.x / Self::ACROSS, p.y / Self::DOWN);
                Point { x: (a + b) / 2., y: (b - a) / 2. }
            }
        }
    }

    pub fn corners(self, r: Rect) -> [Point; 4] {
        let (right, bottom) = (r.x + r.width, r.y + r.height);
        [(r.x, r.y), (right, r.y), (right, bottom), (r.x, bottom)].map(|(x, y)| self.project(Point { x, y }))
    }
}

pub struct Node {
    pub id: Id,
    pub art: Look,
    /// The square its model is drawn in.
    pub tile: Rect,
    pub name: SharedString,
    /// The line under the name: its address.
    pub detail: Option<SharedString>,
    pub locked: bool,
    /// How far above it the name stands. 0 for a name under it, as is usual.
    pub raised: f64,
    z: (f64, f64),
}

pub struct Strand {
    pub path: Vec<Point>,
    pub ink: Ink,
    /// The VLAN's number and name.
    pub label: SharedString,
}

pub struct Wire {
    pub id: Id,
    pub from: usize,
    pub to: usize,
    pub path: Vec<Point>,
    /// One line for each VLAN, drawn instead of the path. Usually empty.
    pub strands: Vec<Strand>,
    pub area: Rect,
    pub dashed: bool,
    pub width: f64,
    pub ink: Option<Ink>,
    /// Arrow heads: the tip, and a point behind it.
    pub heads: Vec<(Point, Point)>,
    pub label: Option<SharedString>,
    /// Port names, for close up.
    pub ports: [Option<SharedString>; 2],
    label_at: Option<f64>,
    /// How far to the side it runs, when several links join the same devices.
    lane: f64,
}

pub struct Zone {
    pub id: Id,
    pub corners: [Point; 4],
    pub area: Rect,
    pub ellipse: bool,
    pub label: SharedString,
    pub fill: Option<Ink>,
    pub stroke: Option<Ink>,
    flat: Rect,
    z: (f64, f64),
}

/// A note or picture: something upright with its content in the document.
pub struct Card {
    pub id: Id,
    pub area: Rect,
    pub picture: bool,
    /// Where its pointer goes.
    pub points_at: Option<Point>,
    z: (f64, f64),
}

pub struct Scene {
    /// What it was made from, to see what an edit changed.
    document: Document,
    /// What is left out for now.
    veil: Rc<HashSet<Id>>,
    pub plane: Plane,
    /// Back to front.
    pub nodes: Vec<Node>,
    pub wires: Vec<Wire>,
    pub zones: Vec<Zone>,
    pub cards: Vec<Card>,
    pub bounds: Option<Rect>,
    index: HashMap<Id, usize>,
    labels: OnceCell<Vec<Option<Point>>>,
}

fn above(a: (f64, f64), b: (f64, f64)) -> std::cmp::Ordering {
    a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
}

impl Scene {
    pub fn new(document: &Document, plane: Plane) -> Self {
        Self::veiled(document, plane, Rc::default())
    }

    /// A drawing without the devices, notes and zones in `veil`, or links to them.
    pub fn veiled(document: &Document, plane: Plane, veil: Rc<HashSet<Id>>) -> Self {
        let hidden: Vec<&Id> = document.layers.iter().filter(|l| !l.visible).map(|l| &l.id).collect();
        let shown = |layer: &Id| !hidden.contains(&layer);

        let mut nodes: Vec<Node> = document
            .devices
            .iter()
            .filter(|d| shown(&d.layer_id) && !is_parked(d) && !veil.contains(&d.id))
            .map(|d| node(document, d, plane))
            .collect();
        match plane {
            Plane::Flat => nodes.sort_by(|a, b| above(a.z, b.z)),
            // On the floor, what stands nearer hides what is behind it.
            Plane::Iso => nodes.sort_by(|a, b| a.tile.y.total_cmp(&b.tile.y).then(above(a.z, b.z))),
        }
        let index: HashMap<Id, usize> = nodes.iter().enumerate().map(|(i, n)| (n.id.clone(), i)).collect();

        let mut pairs: HashMap<(usize, usize), usize> = HashMap::new();
        let ends: Vec<(&Link, usize, usize)> = document
            .links
            .iter()
            .filter(|l| shown(&l.layer_id))
            .filter_map(|l| Some((l, *index.get(&l.source_id)?, *index.get(&l.target_id)?)))
            .filter(|(_, a, b)| a != b)
            .collect();
        for (_, a, b) in &ends {
            *pairs.entry((*a.min(b), *a.max(b))).or_default() += 1;
        }
        let mut seen: HashMap<(usize, usize), usize> = HashMap::new();
        let flat = |i: usize| {
            let c = nodes[i].tile.center();
            plane.unproject(c)
        };
        let wires: Vec<Wire> = ends
            .into_iter()
            .map(|(link, a, b)| {
                let pair = (a.min(b), a.max(b));
                let total = pairs.get(&pair).copied().unwrap_or(1);
                let lane = if total > 1 {
                    let turn = seen.entry(pair).or_default();
                    *turn += 1;
                    // Lanes are counted from the same side whichever way the link was drawn.
                    let side = if a < b { 1. } else { -1. };
                    (*turn as f64 - 1. - (total as f64 - 1.) / 2.) * LANE * side
                } else {
                    0.
                };
                wire(
                    document,
                    link,
                    (a, b),
                    (flat(a), flat(b)),
                    lane,
                    plane,
                    (&nodes[a].tile, &nodes[b].tile),
                )
            })
            .collect();

        let mut scene = Self {
            document: document.clone(),
            veil,
            plane,
            nodes,
            wires,
            zones: Vec::new(),
            cards: Vec::new(),
            bounds: None,
            index,
            labels: OnceCell::new(),
        };
        scene.place_objects(document);
        scene
    }

    /// Follows an edit that only moved or changed some things already drawn. Far
    /// cheaper than starting again, which is what keeps dragging and typing smooth in
    /// a large design. Returns false when the change goes further than that, and the
    /// scene must then be made afresh.
    pub fn follow(&mut self, document: &Document, veil: &Rc<HashSet<Id>>) -> bool {
        /// Past this many, starting again is no slower.
        const MOST: usize = 400;
        let before = std::mem::replace(&mut self.document, document.clone());
        // On the floor, moving also changes what stands in front of what.
        if self.plane != Plane::Flat
            || !(Rc::ptr_eq(&self.veil, veil) || self.veil == *veil)
            || before.devices.len() != document.devices.len()
            || before.links.len() != document.links.len()
            || !before.layers.same(&document.layers)
            || !before.vlans.same(&document.vlans)
        {
            return false;
        }
        // Storage is shared between revisions, so what did not change is the same object.
        let changed = |(a, b): &(&Device, &Device)| !std::ptr::eq(*a, *b);
        let devices: Vec<(&Device, &Device)> =
            before.devices.iter().zip(document.devices.iter()).filter(changed).take(MOST + 1).collect();
        let links: Vec<(&Link, &Link)> = before
            .links
            .iter()
            .zip(document.links.iter())
            .filter(|(a, b)| !std::ptr::eq(*a, *b))
            .take(MOST + 1)
            .collect();
        let kept = |a: &Device, b: &Device| {
            a.id == b.id && a.layer_id == b.layer_id && a.z == b.z && is_parked(a) == is_parked(b)
        };
        let joined = |a: &Link, b: &Link| {
            a.id == b.id
                && a.layer_id == b.layer_id
                && (&a.source_id, &a.target_id) == (&b.source_id, &b.target_id)
        };
        if devices.len() > MOST
            || links.len() > MOST
            || !devices.iter().all(|(a, b)| kept(a, b))
            || !links.iter().all(|(a, b)| joined(a, b))
        {
            return false;
        }

        let mut touched = vec![false; self.nodes.len()];
        for (_, device) in devices {
            if let Some(&i) = self.index.get(&device.id) {
                self.nodes[i] = node(document, device, self.plane);
                touched[i] = true;
            }
        }
        let edited: HashSet<&Id> = links.iter().map(|(_, l)| &l.id).collect();
        let mut labels = self.labels.take();
        for (i, w) in self.wires.iter_mut().enumerate() {
            if !(touched[w.from] || touched[w.to] || (!edited.is_empty() && edited.contains(&w.id))) {
                continue;
            }
            let Some(link) = document.links.get(w.id.as_str()) else { return false };
            let (a, b) = (self.nodes[w.from].tile, self.nodes[w.to].tile);
            *w = wire(document, link, (w.from, w.to), (a.center(), b.center()), w.lane, self.plane, (&a, &b));
            // The label stays on its link for now. It finds a clear place at the end.
            if let Some(at) = labels.as_mut().and_then(|l| l.get_mut(i)) {
                *at = w.label.is_some().then(|| along(&w.path, w.label_at.unwrap_or(0.5)));
            }
        }
        if let Some(labels) = labels {
            let _ = self.labels.set(labels);
        }
        self.place_objects(document);
        true
    }

    /// Lays out zones, notes and pictures, and measures the whole.
    fn place_objects(&mut self, document: &Document) {
        let hidden: Vec<&Id> = document.layers.iter().filter(|l| !l.visible).map(|l| &l.id).collect();
        let (plane, nodes, index) = (self.plane, &self.nodes, &self.index);
        let mut zones = Vec::new();
        let mut cards = Vec::new();
        let shown = |o: &&nexmap_model::CanvasObject| {
            !hidden.contains(&&o.layer_id) && o.is_on_diagram() && !self.veil.contains(&o.id)
        };
        for o in document.objects.iter().filter(shown) {
            let flat = o.bounds();
            match &o.content {
                ObjectContent::Shape { shape, label, fill, stroke } => {
                    let corners = plane.corners(flat);
                    zones.push(Zone {
                        id: o.id.clone(),
                        area: surrounding(&corners).unwrap_or_default(),
                        corners,
                        ellipse: *shape == ShapeKind::Ellipse,
                        label: one_line(label.as_deref().unwrap_or_default(), 60).into(),
                        fill: fill.as_deref().and_then(Ink::parse),
                        stroke: stroke.as_deref().and_then(Ink::parse),
                        flat,
                        z: height(document, &o.layer_id, o.z),
                    });
                }
                ObjectContent::Text { .. } | ObjectContent::Image { .. } => {
                    let picture = matches!(o.content, ObjectContent::Image { .. });
                    let tall =
                        if picture { o.height } else { o.height.max(notes::height(&o.content, o.width)) };
                    let area = match plane {
                        Plane::Flat => Rect { height: tall, ..flat },
                        Plane::Iso => {
                            let c = plane.project(flat.center());
                            Rect { x: c.x - o.width / 2., y: c.y - tall / 2., width: o.width, height: tall }
                        }
                    };
                    let points_at = match &o.content {
                        ObjectContent::Text { anchor: Some(nexmap_model::Anchor::Device { id }), .. } => {
                            index.get(id).map(|&i| nodes[i].tile.center())
                        }
                        ObjectContent::Text {
                            anchor: Some(nexmap_model::Anchor::Point { x, y }), ..
                        } => Some(plane.project(Point { x: *x, y: *y })),
                        _ => None,
                    };
                    cards.push(Card {
                        id: o.id.clone(),
                        area,
                        picture,
                        points_at,
                        z: height(document, &o.layer_id, o.z),
                    });
                }
                ObjectContent::Unknown { .. } => {}
            }
        }
        zones.sort_by(|a, b| above(a.z, b.z));
        cards.sort_by(|a, b| above(a.z, b.z));

        self.bounds = nodes
            .iter()
            .map(|n| n.tile)
            .chain(zones.iter().map(|z| z.area))
            .chain(cards.iter().map(|c| c.area))
            .chain(self.wires.iter().map(|w| w.area))
            .reduce(|a, b| a.union(&b));
        (self.zones, self.cards) = (zones, cards);
    }

    /// The design it was made from.
    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.zones.is_empty() && self.cards.is_empty()
    }

    pub fn node(&self, id: &Id) -> Option<&Node> {
        self.nodes.get(*self.index.get(id)?)
    }

    /// The box around some things, on the plane.
    pub fn area_of<'a>(&self, ids: impl IntoIterator<Item = &'a Id>) -> Option<Rect> {
        let find = |id: &Id| {
            self.node(id).map(|n| n.tile).or_else(|| {
                let zone = self.zones.iter().find(|z| z.id == *id).map(|z| z.area);
                let card = || self.cards.iter().find(|c| c.id == *id).map(|c| c.area);
                let wire = || self.wires.iter().find(|w| w.id == *id).map(|w| w.area);
                zone.or_else(card).or_else(wire)
            })
        };
        ids.into_iter().filter_map(find).reduce(|a, b| a.union(&b))
    }

    /// A device that is not in the design yet, as it would be drawn. Nothing for gear that
    /// would only be in a rack.
    pub fn ghost(&self, device: &Device) -> Option<Node> {
        (!device.is_parked() && device.rack_id.is_none()).then(|| Node {
            id: device.id.clone(),
            art: super::library::look(device),
            tile: tile(device, self.plane),
            name: one_line(&device.name, 28).into(),
            detail: None,
            locked: false,
            raised: raised(device),
            z: (0., 0.),
        })
    }

    /// The topmost device at a point on the plane. `reach` widens the target, so
    /// small devices stay easy to hit when zoomed out.
    pub fn node_at(&self, p: Point, reach: f64) -> Option<&Node> {
        self.nodes.iter().rev().find(|n| widen(n.tile, reach - n.tile.width * 0.08).contains(p))
    }

    pub fn card_at(&self, p: Point) -> Option<&Card> {
        self.cards.iter().rev().find(|c| c.area.contains(p))
    }

    /// The link nearest a point, if it is within `reach`.
    pub fn wire_at(&self, p: Point, reach: f64) -> Option<&Wire> {
        self.wires
            .iter()
            .filter(|w| widen(w.area, reach + STRAND * w.strands.len() as f64).contains(p))
            .map(|w| {
                let lines = if w.strands.is_empty() { None } else { Some(w.strands.iter().map(|s| &s.path)) };
                let far = match lines {
                    Some(lines) => lines.map(|l| distance(l, p)).fold(f64::INFINITY, f64::min),
                    None => distance(&w.path, p),
                };
                (far, w)
            })
            .filter(|(far, w)| *far <= reach + w.width / 2.)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, w)| w)
    }

    /// The zone whose edge or name is at a point, or, with `inside`, whose area is.
    pub fn zone_at(&self, p: Point, reach: f64, scale: f64, inside: bool) -> Option<&Zone> {
        let flat = self.plane.unproject(p);
        self.zones.iter().rev().find(|z| {
            let within = |r: Rect| {
                if !z.ellipse {
                    return r.contains(flat);
                }
                let c = r.center();
                let (dx, dy) = ((flat.x - c.x) / (r.width / 2.), (flat.y - c.y) / (r.height / 2.));
                r.width > 0. && r.height > 0. && dx * dx + dy * dy <= 1.
            };
            z.name_area(scale).is_some_and(|name| name.contains(p))
                || within(widen(z.flat, reach)) && (inside || !within(widen(z.flat, -reach)))
        })
    }

    /// Where each link's label goes, clear of devices, zone names and other labels.
    /// `None` where there is no label, or no room for it.
    pub fn labels(&self) -> &[Option<Point>] {
        self.labels.get_or_init(|| self.place_labels())
    }

    fn place_labels(&self) -> Vec<Option<Point>> {
        const STEPS: [f64; 13] = [0.5, 0.42, 0.58, 0.34, 0.66, 0.46, 0.54, 0.38, 0.62, 0.27, 0.73, 0.2, 0.8];
        if self.wires.iter().all(|w| w.label.is_none()) {
            return vec![None; self.wires.len()];
        }
        let mut taken = Blocks::default();
        for node in &self.nodes {
            taken.add(node.covers());
        }
        for zone in &self.zones {
            taken.add(zone.label_area());
        }
        self.wires
            .iter()
            .map(|wire| {
                let label = wire.label.as_ref()?;
                let width = label.chars().count() as f64 * LETTER + 18.;
                let boxed = |t: f64| {
                    let p = along(&wire.path, t);
                    let area =
                        Rect { x: p.x - width / 2., y: p.y - LABEL_HEIGHT / 2., width, height: LABEL_HEIGHT };
                    (p, area)
                };
                let (at, area) = match wire.label_at {
                    Some(t) => boxed(t.clamp(0., 1.)),
                    None => STEPS
                        .iter()
                        .map(|t| boxed(*t))
                        // With no room anywhere, a pile of labels says less than none.
                        // This one shows when its link is pointed at or selected.
                        .find(|(_, area)| !taken.touches(area))?,
                };
                taken.add(area);
                Some(at)
            })
            .collect()
    }
}

impl Node {
    /// The area a device takes up with its name.
    pub fn covers(&self) -> Rect {
        let width = self.tile.width.max(self.name.chars().count() as f64 * 6.6);
        let c = self.tile.center();
        let lines = if self.detail.is_some() { 35. } else { 21. };
        named(self.tile, c.x, width, lines, self.raised)
    }
}

impl Zone {
    /// Where the label is written: just inside the top left corner.
    pub fn label_area(&self) -> Rect {
        let width = self.label.chars().count() as f64 * 7. + 12.;
        // On the floor, the top corner is a point, so the label hangs under it.
        let tilted = self.corners[0].y != self.corners[1].y;
        let at = if self.ellipse || tilted {
            let down = if tilted { 14. + width * 0.3 } else { 10. };
            Point { x: self.corners[0].x.midpoint(self.corners[2].x) - width / 2., y: self.area.y + down }
        } else {
            Point { x: self.corners[0].x + 8., y: self.corners[0].y + 8. }
        };
        Rect { x: at.x, y: at.y, width, height: 18. }
    }

    /// Where the name is at this size, if it is drawn there. That of a site is worth reading
    /// from afar, when there is room for it. It is then over the zone, as inside there would
    /// only be room for it on top of the devices.
    pub fn name_area(&self, scale: f64) -> Option<Rect> {
        self.name_at(scale).map(|(area, _)| area)
    }

    /// The same, with the name as it is written there. From afar a long one is cut to the width
    /// of its zone.
    pub fn name_at(&self, scale: f64) -> Option<(Rect, SharedString)> {
        /// Fewer letters than this say nothing.
        const FEWEST: usize = 5;
        let letters = self.label.chars().count();
        if scale >= 0.3 {
            return Some((self.name_inside(letters as f64, scale), self.label.clone()));
        }
        // Dozens of small zones would only be noise from far away, and sites are not.
        if scale < 0.2 && !nexmap_plan::sites::is_site_zone(&self.id) {
            return None;
        }
        // The gap to the next zone is some room as well.
        let room = ((self.area.width * scale + 2.) / 6.) as usize;
        let shown = match letters <= room {
            true => self.label.clone(),
            false if room > FEWEST => {
                let start: String = self.label.chars().take(room - 1).collect();
                format!("{}\u{2026}", start.trim_end()).into()
            }
            false => return None,
        };
        let (width, height) = (shown.chars().count() as f64 * 6. / scale, 13. / scale);
        let x = if self.ellipse { self.area.center().x - width / 2. } else { self.area.x };
        Some((Rect { x, y: self.area.y - height, width, height }, shown))
    }

    /// Where a name of this many letters is inside. It does not get smaller than can be read, so
    /// in a ring it goes further down the smaller that is, or over it.
    fn name_inside(&self, letters: f64, scale: f64) -> Rect {
        let usual = self.label_area();
        if !self.ellipse || self.corners[0].y != self.corners[1].y {
            return usual;
        }
        let size = (11.5 * scale).clamp(9., 20.) / scale;
        let (width, height) = (letters * size * 0.61, size * 1.3);
        let (rx, ry) = (self.area.width / 2., self.area.height / 2.);
        let x = self.area.center().x - width / 2.;
        let half = (width / 2. + 4. / scale) / rx;
        let down = (ry * (1. - (1. - half * half).max(0.).sqrt())).max(10.);
        let y = if half < 1. && down + height < ry * 0.8 { down } else { -height - 2. / scale };
        Rect { x, y: self.area.y + y, width, height }
    }
}

/// Finds overlaps between boxes without comparing every pair.
#[derive(Default)]
pub(super) struct Blocks(HashMap<(i32, i32), Vec<Rect>>);

impl Blocks {
    fn cells(r: &Rect) -> impl Iterator<Item = (i32, i32)> + use<> {
        const CELL: f64 = 120.;
        let cell = |v: f64| (v / CELL).floor() as i32;
        let (left, right) = (cell(r.x), cell(r.x + r.width).min(cell(r.x) + 64));
        let (top, bottom) = (cell(r.y), cell(r.y + r.height).min(cell(r.y) + 64));
        (left..=right).flat_map(move |x| (top..=bottom).map(move |y| (x, y)))
    }

    pub(super) fn add(&mut self, r: Rect) {
        for cell in Self::cells(&r) {
            self.0.entry(cell).or_default().push(r);
        }
    }

    pub(super) fn touches(&self, r: &Rect) -> bool {
        Self::cells(r)
            .any(|cell| self.0.get(&cell).is_some_and(|there| there.iter().any(|b| b.intersects(r))))
    }
}

/// Layers stack in their own order, and things on a layer by their height.
fn height(document: &Document, layer: &Id, z: Option<f64>) -> (f64, f64) {
    (document.layers.get(layer.as_str()).map_or(0., |l| l.order), z.unwrap_or(0.))
}

fn node(document: &Document, d: &Device, plane: Plane) -> Node {
    Node {
        id: d.id.clone(),
        art: super::library::look(d),
        tile: tile(d, plane),
        name: one_line(&d.name, 28).into(),
        detail: d.management_ip.as_deref().filter(|ip| !ip.is_empty()).map(|ip| one_line(ip, 40).into()),
        locked: d.is_locked(),
        raised: raised(d),
        z: height(document, &d.layer_id, d.z),
    }
}

/// The square a device's model is drawn in.
fn tile(device: &Device, plane: Plane) -> Rect {
    let body = device.bounds();
    let side = body.width.max(body.height) * 1.2 * device.icon_scale.unwrap_or(1.).clamp(0.25, 4.);
    let c = plane.project(body.center());
    Rect { x: c.x - side / 2., y: c.y - side / 2., width: side, height: side }
}

/// The area a device takes up on the flat drawing, artwork and name included.
pub fn covers(device: &Device) -> Rect {
    let tile = tile(device, Plane::Flat);
    let width = tile.width.max(device.name.chars().count().min(28) as f64 * 6.6);
    let c = tile.center();
    let lines = if device.management_ip.is_some() { 35. } else { 21. };
    named(tile, c.x, width, lines, raised(device))
}

/// How far above a device its name stands. A height up to 12, which is what the web
/// app gives every device, means the usual place under it.
fn raised(device: &Device) -> f64 {
    device.label_height.filter(|h| *h > 12.).unwrap_or(0.).min(160.)
}

/// The area of a device and its name, under it or above it.
fn named(tile: Rect, middle: f64, width: f64, lines: f64, raised: f64) -> Rect {
    let up = if raised > 0. { raised + lines } else { 0. };
    let down = if raised > 0. { 0. } else { lines };
    Rect { x: middle - width / 2., y: tile.y - up, width, height: tile.height + up + down }
}

/// The port a link uses at one end: the one assigned, or else what is written there.
pub fn port_name<'a>(document: &'a Document, link: &'a Link, source: bool) -> Option<&'a str> {
    let (device, port, written) = if source {
        (&link.source_id, &link.source_iface_id, &link.source_interface)
    } else {
        (&link.target_id, &link.target_iface_id, &link.target_interface)
    };
    let assigned = port
        .as_ref()
        .and_then(|p| Some(document.devices.get(device.as_str())?.interface(p.as_str())?.name.as_str()));
    assigned.or(written.as_deref()).filter(|n| !n.trim().is_empty())
}

/// Text from a file, safe to draw on one line.
pub fn one_line(text: &str, longest: usize) -> String {
    let mut out: String =
        text.trim().chars().map(|c| if c.is_control() { ' ' } else { c }).take(longest).collect();
    if text.trim().chars().nth(longest).is_some() {
        out.push('…');
    }
    out
}

fn wire(
    document: &Document,
    link: &Link,
    (from, to): (usize, usize),
    (a, b): (Point, Point),
    lane: f64,
    plane: Plane,
    (start, end): (&Rect, &Rect),
) -> Wire {
    let lay =
        |lane: f64| -> Vec<Point> { route(link, a, b, lane).into_iter().map(|p| plane.project(p)).collect() };
    let path = lay(lane);
    let vlans: BTreeSet<u16> =
        link.vlan.as_deref().map(|v| parse_vlan_list(v, &BTreeSet::new())).unwrap_or_default();
    let strands = if link.split_vlans == Some(true) && vlans.len() > 1 {
        let middle = (vlans.len() as f64 - 1.) / 2.;
        let strand = |(i, vlan): (usize, &u16)| Strand {
            path: lay(lane + (i as f64 - middle) * STRAND),
            ink: vlan_ink(document, *vlan),
            label: vlan_name(document, *vlan).into(),
        };
        vlans.iter().enumerate().map(strand).collect()
    } else {
        Vec::new()
    };
    let mut heads = Vec::new();
    let backwards = || path.iter().rev().copied().collect::<Vec<_>>();
    match link.arrow {
        // Exports and the web app draw an arrow unless a link says otherwise.
        Some(Arrow::End) | None => heads.extend(head(&path, end)),
        Some(Arrow::Both) => {
            heads.extend(head(&path, end));
            heads.extend(head(&backwards(), start));
        }
        _ => {}
    }
    let mut area = surrounding(&path).unwrap_or_default();
    if !strands.is_empty() {
        area = widen(area, STRAND * strands.len() as f64);
    }
    let port = |source: bool| port_name(document, link, source).map(|n| one_line(n, 18).into());
    Wire {
        id: link.id.clone(),
        from,
        to,
        area,
        path,
        strands,
        dashed: link.style == Some(LineStyle::Dashed) || link.inferred == Some(true),
        width: link.width.unwrap_or(1.5).clamp(0.5, 12.),
        ink: link.color.as_deref().and_then(Ink::parse),
        heads,
        label: label(document, link, &vlans),
        ports: [port(true), port(false)],
        label_at: link.label_at,
        lane,
    }
}

/// Such as "10 Staff", or "VLAN 10" when it has no name.
fn vlan_name(document: &Document, vlan: u16) -> String {
    let named = document.vlans.iter().find(|v| v.vlan_id == i64::from(vlan) && !v.name.trim().is_empty());
    named.map_or_else(|| format!("VLAN {vlan}"), |v| format!("{vlan} {}", one_line(&v.name, 20)))
}

/// A link's label: its name, or else what it carries.
fn label(document: &Document, link: &Link, vlans: &BTreeSet<u16>) -> Option<SharedString> {
    let filled =
        |text: &Option<String>| text.as_deref().map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned);
    let carried = || {
        let vlan = match vlans.len() {
            0 => None,
            1 => vlans.first().map(|v| vlan_name(document, *v)),
            2..=4 => Some(vlans.iter().map(u16::to_string).collect::<Vec<_>>().join(", ")),
            n => Some(format!("{n} VLANs")),
        };
        let parts: Vec<String> = filled(&link.bandwidth).into_iter().chain(vlan).collect();
        (!parts.is_empty()).then(|| parts.join(" · "))
    };
    filled(&link.name).or_else(carried).map(|text| one_line(&text, 32).into())
}

/// The points a link passes through on the flat drawing, moved sideways by `lane`.
fn route(link: &Link, a: Point, b: Point, lane: f64) -> Vec<Point> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx.hypot(dy).max(1.);
    let aside = |p: Point| Point { x: p.x - dy / length * lane, y: p.y + dx / length * lane };
    if let Some(bends) = link.waypoints.as_ref().filter(|w| !w.is_empty()) {
        return [a].into_iter().chain(bends.iter().copied()).chain([b]).map(aside).collect();
    }
    let down = dy.abs() >= dx.abs() * 0.5;
    match link.routing {
        Some(Routing::Orthogonal) if dx.abs() > 1. && dy.abs() > 1. => {
            // Down the middle for rows, across the middle for columns.
            if down {
                let y = (a.y + b.y) / 2. + lane;
                vec![
                    Point { x: a.x + lane, y: a.y },
                    Point { x: a.x + lane, y },
                    Point { x: b.x + lane, y },
                    Point { x: b.x + lane, y: b.y },
                ]
            } else {
                let x = (a.x + b.x) / 2. + lane;
                vec![
                    Point { x: a.x, y: a.y + lane },
                    Point { x, y: a.y + lane },
                    Point { x, y: b.y + lane },
                    Point { x: b.x, y: b.y + lane },
                ]
            }
        }
        Some(Routing::Curved) => {
            const STEPS: usize = 18;
            let (a, b) = (aside(a), aside(b));
            let (c, d) = if dx.abs() < 1. || dy.abs() < 1. {
                // In line with each other there is nothing to bend around, so bow a little.
                let bow = |t: f64| Point { x: a.x + dx * t + dy * 0.12, y: a.y + dy * t - dx * 0.12 };
                (bow(0.3), bow(0.7))
            } else if down {
                (Point { x: a.x, y: a.y + dy * 0.5 }, Point { x: b.x, y: b.y - dy * 0.5 })
            } else {
                (Point { x: a.x + dx * 0.5, y: a.y }, Point { x: b.x - dx * 0.5, y: b.y })
            };
            (0..=STEPS)
                .map(|i| {
                    let t = i as f64 / STEPS as f64;
                    let u = 1. - t;
                    let mix = |a: f64, c: f64, d: f64, b: f64| {
                        u * u * u * a + 3. * u * u * t * c + 3. * u * t * t * d + t * t * t * b
                    };
                    Point { x: mix(a.x, c.x, d.x, b.x), y: mix(a.y, c.y, d.y, b.y) }
                })
                .collect()
        }
        _ => vec![aside(a), aside(b)],
    }
}

/// Where a path comes out of the device it ends at.
fn head(path: &[Point], end: &Rect) -> Option<(Point, Point)> {
    let centre = end.center();
    let clear = end.width * 0.5;
    let away = |p: Point| (p.x - centre.x).hypot(p.y - centre.y);
    for pair in path.windows(2).rev() {
        let (outer, inner) = (pair[0], pair[1]);
        if away(outer) > clear {
            // Halving finds the crossing well inside a hundredth of a pixel.
            let (mut lo, mut hi) = (0., 1.);
            for _ in 0..16 {
                let t = (lo + hi) / 2.;
                if away(mix(outer, inner, t)) > clear { lo = t } else { hi = t }
            }
            return Some((mix(outer, inner, lo), outer));
        }
    }
    None
}

fn mix(a: Point, b: Point, t: f64) -> Point {
    Point { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t }
}

/// The point part of the way along a path, by length.
pub fn along(path: &[Point], t: f64) -> Point {
    let total: f64 = path.windows(2).map(|p| span(p[0], p[1])).sum();
    let mut left = total * t;
    for pair in path.windows(2) {
        let here = span(pair[0], pair[1]);
        if left <= here && here > 0. {
            return mix(pair[0], pair[1], left / here);
        }
        left -= here;
    }
    path.last().copied().unwrap_or_default()
}

fn span(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

fn distance(path: &[Point], p: Point) -> f64 {
    path.windows(2)
        .map(|pair| {
            let (a, b) = (pair[0], pair[1]);
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let square = dx * dx + dy * dy;
            let t = if square > 0. { ((p.x - a.x) * dx + (p.y - a.y) * dy) / square } else { 0. };
            span(p, mix(a, b, t.clamp(0., 1.)))
        })
        .fold(f64::INFINITY, f64::min)
}

pub fn widen(r: Rect, by: f64) -> Rect {
    Rect {
        x: r.x - by,
        y: r.y - by,
        width: (r.width + 2. * by).max(0.),
        height: (r.height + 2. * by).max(0.),
    }
}

pub fn surrounding(points: &[Point]) -> Option<Rect> {
    points.iter().map(|p| Rect { x: p.x, y: p.y, width: 0., height: 0. }).reduce(|a, b| a.union(&b))
}

/// Whether a point is inside a loop drawn by hand.
pub fn encloses(shape: &[Point], p: Point) -> bool {
    let mut inside = false;
    let mut last = shape.len().wrapping_sub(1);
    for i in 0..shape.len() {
        let (a, b) = (shape[i], shape[last]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        last = i;
    }
    inside
}

#[cfg(test)]
mod tests {
    use nexmap_model::DeviceType;

    use super::*;

    fn pair(links: usize) -> Document {
        let mut document = Document::new("Test");
        let layer = document.layers.at(0).unwrap().id.clone();
        for (id, x, y) in [("a", 0., 0.), ("b", 300., 200.)] {
            let device = Device::new(DeviceType::Switch, x, y, layer.clone());
            document.devices.insert(Device { id: id.into(), ..device });
        }
        for i in 0..links {
            // Drawn alternately in each direction.
            let (from, to) = if i % 2 == 0 { ("a", "b") } else { ("b", "a") };
            let link = Link::new(from.into(), to.into(), layer.clone());
            document.links.insert(Link { name: Some(format!("Link {i}")), ..link });
        }
        document
    }

    #[test]
    fn the_isometric_view_can_be_undone() {
        let p = Point { x: 120., y: -45. };
        let back = Plane::Iso.unproject(Plane::Iso.project(p));
        assert!((back.x - p.x).abs() < 1e-9 && (back.y - p.y).abs() < 1e-9);
    }

    #[test]
    fn links_between_the_same_two_devices_run_side_by_side() {
        let scene = Scene::new(&pair(3), Plane::Flat);
        let middles: Vec<Point> = scene.wires.iter().map(|w| along(&w.path, 0.5)).collect();
        for (i, a) in middles.iter().enumerate() {
            for b in &middles[i + 1..] {
                assert!(span(*a, *b) > LANE * 0.9, "{a:?} and {b:?}");
            }
        }
    }

    #[test]
    fn labels_keep_clear_of_devices_and_each_other() {
        let mut document = pair(2);
        let layer = document.layers.at(0).unwrap().id.clone();
        // Right where a label would otherwise go.
        document.devices.insert(Device::new(DeviceType::Server, 150., 100., layer));
        let scene = Scene::new(&document, Plane::Flat);
        let boxes: Vec<Rect> = scene
            .labels()
            .iter()
            .flatten()
            .map(|p| Rect { x: p.x - 20., y: p.y - 7., width: 40., height: 14. })
            .collect();
        assert_eq!(boxes.len(), 2);
        assert!(!boxes[0].intersects(&boxes[1]));
        assert!(scene.nodes.iter().all(|n| boxes.iter().all(|b| !b.intersects(&n.tile))));
    }

    /// The name of a site is inside its zone close up and over it from afar.
    #[test]
    fn the_name_of_a_zone_is_pressed_where_it_is_drawn() {
        use nexmap_plan::sites;
        let plan = sites::Plan { level: sites::Level::Site, zones: true };
        let covers = |d: &Device| Rect { x: d.x - 40., y: d.y - 14., width: d.width + 80., height: 102. };
        let made = sites::arrange(&sites::example::enterprise(), plan, covers, || true).unwrap();
        let scene = Scene::new(&made.document, Plane::Flat);
        assert!(!scene.zones.is_empty());
        let mut over = 0;
        for scale in [0.08, 0.15, 0.29, 0.31, 0.6, 1.] {
            let reach = 5. / scale;
            for zone in &scene.zones {
                let at = |p| scene.zone_at(p, reach, scale, false).map(|z| &z.id);
                let inside = zone.label_area().center();
                match zone.name_area(scale) {
                    Some(name) => assert_eq!(at(name.center()), Some(&zone.id), "{} at {scale}", zone.label),
                    None => over += 1,
                }
                if scale < 0.3 && !widen(zone.area, -reach).contains(inside) {
                    continue;
                }
                assert_eq!(at(inside) == Some(&zone.id), scale > 0.3, "{} at {scale}", zone.label);
            }
        }
        assert!(over < scene.zones.len() * 3, "some names are drawn from afar");
    }

    /// From afar a narrow site has as much of its name as there is room for, and the name in a
    /// ring stays off its edge at every size.
    #[test]
    fn the_name_of_a_zone_is_neither_lost_nor_crossed_by_its_edge() {
        let zone = |id: &str, label: &str, width: f64, height: f64, ellipse: bool| {
            let area = Rect { x: 100., y: 100., width, height };
            let (r, b) = (area.x + width, area.y + height);
            let at = |x, y| Point { x, y };
            Zone {
                id: Id::from(id),
                corners: [at(area.x, area.y), at(r, area.y), at(r, b), at(area.x, b)],
                area,
                ellipse,
                label: label.to_owned().into(),
                fill: None,
                stroke: None,
                flat: area,
                z: (0., 0.),
            }
        };
        let site = zone("site-zone:a", "Harbour branch", 300., 400., false);
        let name = |scale| site.name_at(scale).map(|(_, name)| name.to_string());
        assert_eq!(name(0.29).as_deref(), Some("Harbour branch"));
        assert_eq!(name(0.23).as_deref(), Some("Harbour br\u{2026}"));
        assert_eq!(name(0.1), None);
        let plain = zone("b", "Servers", 300., 400., false);
        assert!(plain.name_at(0.27).is_some() && plain.name_at(0.15).is_none());
        for (width, height) in [(500., 400.), (200., 200.), (90., 60.), (900., 120.)] {
            let ring = zone("c", "Around the tills", width, height, true);
            for scale in [0.31, 0.33, 0.5, 1., 2.] {
                let area = ring.name_area(scale).unwrap();
                let c = ring.area.center();
                let far =
                    |x: f64, y: f64| ((x - c.x) / (width / 2.)).powi(2) + ((y - c.y) / (height / 2.)).powi(2);
                let inside = [area.x, area.x + area.width].iter().all(|x| far(*x, area.y) < 1.);
                assert!(inside || area.y + area.height <= ring.area.y, "{width} at {scale}: {area:?}");
            }
        }
    }

    #[test]
    fn every_route_starts_and_ends_at_its_devices() {
        for routing in [Routing::Straight, Routing::Orthogonal, Routing::Curved] {
            let mut document = pair(1);
            let id = document.links.at(0).unwrap().id.clone();
            document.links.update(id.as_str(), |l| {
                l.routing = Some(routing.clone());
                l.arrow = Some(Arrow::Both);
            });
            let scene = Scene::new(&document, Plane::Flat);
            let wire = &scene.wires[0];
            let (a, b) = (scene.nodes[wire.from].tile, scene.nodes[wire.to].tile);
            assert!(a.contains(wire.path[0]) && b.contains(*wire.path.last().unwrap()), "{routing}");
            assert_eq!(wire.heads.len(), 2);
            let half = along(&wire.path, 0.5);
            assert!(scene.wire_at(half, 3.).is_some());
            assert!(scene.wire_at(Point { x: half.x + 90., y: half.y - 90. }, 3.).is_none());
        }
    }

    #[test]
    fn following_a_move_gives_the_same_drawing_as_starting_again() {
        let mut document = pair(3);
        let mut scene = Scene::new(&document, Plane::Flat);
        document.devices.update("b", |d| (d.x, d.y) = (-140., 420.));
        document.links.update(scene.wires[0].id.as_str(), |l| l.name = Some("Renamed".into()));
        assert!(scene.follow(&document, &Rc::default()));
        let fresh = Scene::new(&document, Plane::Flat);
        assert_eq!(scene.bounds, fresh.bounds);
        for (a, b) in scene.wires.iter().zip(&fresh.wires) {
            assert_eq!((&a.path, a.area, &a.heads, &a.label), (&b.path, b.area, &b.heads, &b.label));
        }
        assert!(scene.nodes.iter().zip(&fresh.nodes).all(|(a, b)| a.tile == b.tile && a.id == b.id));
        // Adding or removing goes further than it can follow.
        document.links.remove(scene.wires[0].id.as_str());
        assert!(!scene.follow(&document, &Rc::default()));
    }

    #[test]
    fn what_is_left_out_takes_its_links_and_zones_along() {
        let mut document = pair(1);
        let layer = document.layers.at(0).unwrap().id.clone();
        let zone = Rect { x: -20., y: -20., width: 90., height: 90. };
        document.objects.insert(nexmap_model::CanvasObject::shape(zone, ShapeKind::Rect, layer));
        let zone = document.objects.at(0).unwrap().id.clone();
        let veil = Rc::new(HashSet::from(["a".into(), zone]));
        let mut scene = Scene::veiled(&document, Plane::Flat, veil.clone());
        assert_eq!((scene.nodes.len(), scene.wires.len(), scene.zones.len()), (1, 0, 0));
        document.devices.update("b", |d| d.x = 50.);
        assert!(scene.follow(&document, &veil));
        assert_eq!((scene.nodes.len(), scene.zones.len()), (1, 0));
        assert!(!scene.follow(&document, &Rc::default()), "showing it all starts again");
    }

    #[test]
    fn a_raised_name_takes_room_above_and_none_below() {
        let mut document = pair(0);
        let below = Scene::new(&document, Plane::Flat).nodes[0].covers();
        document.devices.update("a", |d| d.label_height = Some(12.));
        assert_eq!(Scene::new(&document, Plane::Flat).nodes[0].covers(), below);
        document.devices.update("a", |d| d.label_height = Some(60.));
        let above = Scene::new(&document, Plane::Flat).nodes[0].covers();
        assert_eq!(above.y, below.y - 81.);
        assert_eq!(above.y + above.height, below.y + below.height - 21.);
        assert_eq!(covers(document.devices.get("a").unwrap()).height, above.height);
    }

    #[test]
    fn a_loop_knows_what_is_inside() {
        let square = [(0., 0.), (10., 0.), (10., 10.), (0., 10.)].map(|(x, y)| Point { x, y });
        assert!(encloses(&square, Point { x: 5., y: 5. }));
        assert!(!encloses(&square, Point { x: 15., y: 5. }));
        assert!(!encloses(&[], Point::default()));
    }
}
