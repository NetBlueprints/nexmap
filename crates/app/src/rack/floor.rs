//! Where everything stands, worked out once per change to the document, and the
//! questions the pointer asks of it.

use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

use super::kinds::Marks;
use nexmap_model::{Device, Document, Id, Point, PortRef, Rack, Rect};
use nexmap_rack::{
    Analysis, Fleet, Focus, Side, analyse,
    cabling::{CablePath, cable_paths},
    faceplate::{Detail, Faceplate, Led, Part, Port, Tag, face_seen},
    gear::passes_through,
    layout::{Row, Shown, Zone, cabinet_size, slot_rect},
    placement::{Fixing, Slot, is_covered},
};

/// The racks in a row, with the gear in each.
pub struct Floor {
    pub document: Document,
    pub row: Row,
    pub racks: Vec<Id>,
    /// Gear by rack, in the order it is drawn.
    pub gear: Vec<Vec<Id>>,
    /// Ports with a cable in them.
    pub cabled: HashSet<PortRef>,
    /// Panels with something mounted behind them.
    covered: HashSet<Id>,
    /// How many notes each rack has.
    pub notes: HashMap<Id, usize>,
}

impl Floor {
    pub fn new(document: &Document) -> Self {
        Self::arranged(document, &Shown::default())
    }

    /// With some areas closed, or shown though they are empty.
    pub fn arranged(document: &Document, shown: &Shown) -> Self {
        let fleet = Fleet::new(document);
        let row = Row::arranged(&fleet, shown);
        let racks: Vec<Id> = fleet.racks().iter().map(|r| r.id.clone()).collect();
        let gear = racks
            .iter()
            .map(|r| {
                let mut gear: Vec<&Device> = fleet.gear_in(r.as_str()).to_vec();
                gear.sort_by_key(|d| Slot::of(d).fixing == Fixing::Rail);
                gear.into_iter().map(|d| d.id.clone()).collect()
            })
            .collect();
        let covered = racks.iter().flat_map(|r| {
            let gear = fleet.gear_in(r.as_str());
            let covered = gear.iter().filter(|d| is_covered(d, gear.iter().copied()));
            covered.map(|d| d.id.clone()).collect::<Vec<_>>()
        });
        let covered = covered.collect();
        let cabled = document.rack_cables.iter().flat_map(|c| [c.a_end.clone(), c.b_end.clone()]).collect();
        let notes = nexmap_rack::notes::counts(document).into_iter().map(|(id, n)| (id.clone(), n)).collect();
        Self { row, racks, gear, cabled, covered, notes, document: document.clone() }
    }

    pub fn rack(&self, index: usize) -> Option<&Rack> {
        self.document.racks.get(self.racks.get(index)?.as_str())
    }

    pub fn place_of(&self, rack: &Id) -> Option<usize> {
        self.racks.iter().position(|r| r == rack)
    }

    pub fn device(&self, id: &Id) -> Option<&Device> {
        self.document.devices.get(id.as_str())
    }

    /// Where a rack is. Nothing for one whose area is closed.
    pub fn cabinet(&self, index: usize) -> Option<Rect> {
        self.row.cabinets.get(index).filter(|c| !c.hidden).map(|c| c.rect)
    }

    /// The area at a place in the row.
    pub fn area(&self, index: usize) -> Option<&Zone> {
        self.row.areas.get(index)
    }

    /// The area of a rack, given by its place in the row.
    pub fn area_at_rack(&self, rack: usize) -> Option<usize> {
        self.row.area_of(rack)
    }

    /// Where the area of a place is in the row.
    pub fn area_with(&self, place: Option<&Id>) -> Option<usize> {
        self.row.areas.iter().position(|a| a.place.as_ref() == place)
    }

    /// The gear of one rack from the top down, which is how people read a rack.
    pub fn top_down(&self, index: usize) -> Vec<&Device> {
        let mut gear: Vec<&Device> =
            self.gear.get(index).into_iter().flatten().filter_map(|id| self.device(id)).collect();
        gear.sort_by_key(|d| {
            let slot = Slot::of(d);
            (slot.fixing == Fixing::Rail, -i64::from(slot.ru), slot.width)
        });
        gear
    }

    /// Where a unit is on the floor when seen from one side, or nothing when it
    /// cannot be seen from there.
    pub fn seen_at(&self, index: usize, device: &Device, view: Side) -> Option<Rect> {
        let (rack, cabinet) = (self.rack(index)?, self.cabinet(index)?);
        let slot = Slot::of(device);
        let shows =
            slot.full_depth || passes_through(&device.device_type) && !self.covered.contains(&device.id);
        if slot.side != view && (slot.fixing == Fixing::Rail || !shows) {
            return None;
        }
        let mut rect = slot_rect(rack, &slot);
        if slot.side != view {
            // From behind, left and right change places.
            rect.x = cabinet_size(rack).0 - rect.x - rect.width;
        }
        Some(Rect { x: rect.x + cabinet.x, y: rect.y + cabinet.y, ..rect })
    }

    /// Where a slot is on the floor, seen from its own side.
    pub fn slot_at(&self, index: usize, slot: &Slot) -> Option<Rect> {
        let (rack, cabinet) = (self.rack(index)?, self.cabinet(index)?);
        let rect = slot_rect(rack, slot);
        Some(Rect { x: rect.x + cabinet.x, y: rect.y + cabinet.y, ..rect })
    }
}

/// What the background thread works out.
pub struct Work {
    pub analysis: Analysis,
    pub paths: Vec<CablePath>,
    /// What leaves each area for others, in the order of the areas.
    pub runs: Vec<Vec<RunOut>>,
    /// What each cable is.
    pub marks: Marks,
}

/// Cables from one area to one rack of another.
#[derive(Clone, Debug, PartialEq)]
pub struct RunOut {
    /// Leaves on the right.
    pub right: bool,
    pub count: usize,
    /// How many of them have no length.
    pub unmeasured: usize,
    pub rack: String,
    pub area: String,
}

impl RunOut {
    /// Where they go, in at most about `room` letters.
    pub fn words(&self, room: usize) -> String {
        let to = match self.rack == self.area {
            true => self.area.clone(),
            false => format!("{}, {}", self.rack, self.area),
        };
        let unknown = if self.unmeasured > 0 { ", no length" } else { "" };
        let say = |to: &str, more: &str| match self.right {
            true => format!("{} to {to}{more} →", self.count),
            false => format!("← {} to {to}{more}", self.count),
        };
        // The area says more than the rack when only one of them fits.
        let ways = [say(&to, unknown), say(&self.area, unknown), say(&self.area, "")];
        let last = ways[2].clone();
        ways.into_iter().find(|w| w.chars().count() <= room).unwrap_or(last)
    }
}

/// Counts the cables that leave each area, by the rack they go to.
fn runs_out(document: &Document, fleet: &Fleet, row: &Row) -> Vec<Vec<RunOut>> {
    let mut out: Vec<Vec<RunOut>> = vec![Vec::new(); row.areas.len()];
    if out.len() < 2 {
        return out;
    }
    let place = |end: &PortRef| {
        let device = document.devices.get(end.device_id.as_str())?;
        let rack = fleet.place_of(device.rack_id.as_ref()?.as_str())?;
        device.ru?;
        Some((rack, row.area_of(rack)?))
    };
    for cable in document.rack_cables.iter() {
        let (Some(a), Some(b)) = (place(&cable.a_end), place(&cable.b_end)) else { continue };
        if a.1 == b.1 {
            continue;
        }
        for ((_, near), (far, area)) in [(a, b), (b, a)] {
            let (Some(runs), Some(rack), Some(zone)) =
                (out.get_mut(near), fleet.racks().get(far), row.areas.get(area))
            else {
                continue;
            };
            let name = nexmap_rack::areas::name(document, zone.place.as_ref());
            let unmeasured = usize::from(cable.length_ft.is_none());
            match runs.iter_mut().find(|r| r.rack == rack.name && r.area == name) {
                Some(run) => {
                    run.count += 1;
                    run.unmeasured += unmeasured;
                }
                None => runs.push(RunOut {
                    right: area > near,
                    count: 1,
                    unmeasured,
                    rack: rack.name.clone(),
                    area: name,
                }),
            }
        }
    }
    for runs in &mut out {
        runs.sort_by_key(|r| (r.right, std::cmp::Reverse(r.count)));
    }
    out
}

impl Work {
    /// With every area open.
    pub fn new(document: &Document, rack: Option<&str>, device: Option<&str>) -> Self {
        Self::arranged(document, &Shown::default(), rack, device)
    }

    pub fn arranged(document: &Document, shown: &Shown, rack: Option<&str>, device: Option<&str>) -> Self {
        let fleet = Fleet::new(document);
        let row = Row::arranged(&fleet, shown);
        let paths = cable_paths(&fleet, &row);
        let runs = runs_out(document, &fleet, &row);
        let marks = nexmap_rack::joining::marks(document);
        Self { analysis: analyse(document, Focus { rack, device }), paths, runs, marks }
    }
}

/// A face ready to draw: every part flattened into one list.
pub struct Plan {
    pub parts: Vec<Part>,
    pub ports: Vec<Port>,
    pub leds: Vec<Led>,
    pub label: Option<Rect>,
    pub tags: Vec<Tag>,
    pub width: f64,
    pub height: f64,
}

impl From<Faceplate> for Plan {
    fn from(face: Faceplate) -> Self {
        let mut parts = face.parts;
        parts.extend(face.ports.iter().flat_map(Port::parts));
        Self {
            parts,
            ports: face.ports,
            leds: face.leds,
            label: face.label,
            tags: face.tags,
            width: face.width,
            height: face.height,
        }
    }
}

/// Faces already worked out. A device that changes gets a new one.
#[derive(Default)]
pub struct Faces(HashMap<FaceKey, (Arc<Device>, Rc<Plan>)>);

type FaceKey = (Id, Side, Detail);

impl Faces {
    pub fn get(&mut self, device: &Arc<Device>, view: Side, detail: Detail) -> Option<Rc<Plan>> {
        let key = (device.id.clone(), view, detail);
        if let Some((known, plan)) = self.0.get(&key)
            && Arc::ptr_eq(known, device)
        {
            return Some(plan.clone());
        }
        let plan = Rc::new(Plan::from(face_seen(device, view, detail)?));
        self.0.insert(key, (device.clone(), plan.clone()));
        Some(plan)
    }

    /// Forgets devices that are gone.
    pub fn tidy(&mut self, document: &Document) {
        self.0.retain(|(id, ..), _| document.devices.contains(id.as_str()));
    }
}

/// What is under the pointer.
#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    Port(PortRef),
    Cable(Id),
    Device(Id),
    /// A note beside the rack.
    Note(Id),
    /// Inside a cabinet, by its place in the row.
    Cabinet(usize),
    /// The name under a cabinet, or its roof or base: what it is picked up by.
    Plate(usize),
    /// The name over an area, by its place in the row.
    Area(usize),
    /// A button of an area.
    Tool(usize, super::zones::Tool),
}

/// A line with its corners cut as far as their bends do, each of which takes so much of the
/// pieces beside it.
pub fn bent(points: &[Point], bend: f64) -> Vec<Point> {
    let mut out: Vec<Point> = points.first().copied().into_iter().collect();
    for three in points.windows(3) {
        let (from, at, to) = (three[0], three[1], three[2]);
        let long = |p: Point| (p.x - at.x).hypot(p.y - at.y);
        let by = bend.min(long(from) / 2.).min(long(to) / 2.);
        let towards = |p: Point| {
            let share = by / long(p).max(1e-9);
            Point { x: at.x + (p.x - at.x) * share, y: at.y + (p.y - at.y) * share }
        };
        let (start, end) = (towards(from), towards(to));
        let middle = Point { x: (start.x + end.x) / 4. + at.x / 2., y: (start.y + end.y) / 4. + at.y / 2. };
        out.extend([start, middle, end]);
    }
    out.extend(points.last().filter(|_| points.len() > 1));
    out
}

/// How far a point is from a line of straight pieces.
pub fn distance(points: &[Point], to: Point) -> f64 {
    points
        .windows(2)
        .map(|pair| {
            let (a, b) = (pair[0], pair[1]);
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let length = dx * dx + dy * dy;
            let t = if length > 0. {
                (((to.x - a.x) * dx + (to.y - a.y) * dy) / length).clamp(0., 1.)
            } else {
                0.
            };
            (to.x - a.x - t * dx).hypot(to.y - a.y - t * dy)
        })
        .fold(f64::INFINITY, f64::min)
}
