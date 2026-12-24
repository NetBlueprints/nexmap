//! Where everything stands, worked out once per change to the document, and the
//! questions the pointer asks of it.

use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

use nexmap_model::{Device, Document, Id, Point, PortRef, Rack, Rect};
use nexmap_rack::{
    Analysis, Fleet, Focus, Side, Width, analyse,
    cabling::{CablePath, cable_paths},
    faceplate::{Detail, Faceplate, Led, Part, Port, face_seen},
    layout::{Row, cabinet_size, slot_rect},
    placement::{Fixing, Slot},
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
    /// How many notes each rack has.
    pub notes: HashMap<Id, usize>,
}

impl Floor {
    pub fn new(document: &Document) -> Self {
        let fleet = Fleet::new(document);
        let row = Row::new(fleet.racks());
        let racks: Vec<Id> = fleet.racks().iter().map(|r| r.id.clone()).collect();
        let gear = racks
            .iter()
            .map(|r| {
                let mut gear: Vec<&Device> = fleet.gear_in(r.as_str()).to_vec();
                gear.sort_by_key(|d| Slot::of(d).fixing == Fixing::Rail);
                gear.into_iter().map(|d| d.id.clone()).collect()
            })
            .collect();
        let cabled = document.rack_cables.iter().flat_map(|c| [c.a_end.clone(), c.b_end.clone()]).collect();
        let notes = nexmap_rack::notes::counts(document).into_iter().map(|(id, n)| (id.clone(), n)).collect();
        Self { row, racks, gear, cabled, notes, document: document.clone() }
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

    pub fn cabinet(&self, index: usize) -> Option<Rect> {
        self.row.cabinets.get(index).map(|c| c.rect)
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
        if slot.side != view && (slot.fixing == Fixing::Rail || !slot.full_depth) {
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
}

impl Work {
    pub fn new(document: &Document, rack: Option<&str>, device: Option<&str>) -> Self {
        let fleet = Fleet::new(document);
        let row = Row::new(fleet.racks());
        let mut paths = cable_paths(&fleet, &row);
        let ends: HashMap<&Id, [&PortRef; 2]> =
            document.rack_cables.iter().map(|c| (&c.id, [&c.a_end, &c.b_end])).collect();
        for path in &mut paths {
            let Some(ends) = ends.get(&path.cable) else { continue };
            for (i, end) in ends.iter().enumerate() {
                let Some(device) = document.devices.get(end.device_id.as_str()) else { continue };
                let slot = Slot::of(device);
                // The path is worked out as seen from the unit's own side. From
                // behind, a half-width unit is on the other half.
                if slot.width == Width::Full || slot.fixing == Fixing::Rail || path.sides[i] == slot.side {
                    continue;
                }
                let shift = nexmap_rack::layout::PANEL_MM / 2. + 1.;
                let shift = if slot.width == Width::Left { shift } else { -shift };
                let last = path.points.len().saturating_sub(1);
                for at in if i == 0 { [0, 1] } else { [last, last.saturating_sub(1)] } {
                    if let Some(point) = path.points.get_mut(at) {
                        point.x += shift;
                    }
                }
            }
        }
        Self { analysis: analyse(document, Focus { rack, device }), paths }
    }
}

/// A face ready to draw: every part flattened into one list.
pub struct Plan {
    pub parts: Vec<Part>,
    pub ports: Vec<Port>,
    pub leds: Vec<Led>,
    pub label: Option<Rect>,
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
