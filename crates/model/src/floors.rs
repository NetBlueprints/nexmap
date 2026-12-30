//! Plans of floors: making them, what is on them, and what goes when something else does.
//! Working on them is for `nexmap-ground`.

use std::collections::HashSet;

use crate::*;

impl FloorPlan {
    pub fn new(location_id: Option<Id>, width: f64, height: f64) -> Self {
        Self {
            id: Id::new(),
            location_id,
            width,
            height,
            metres_per_unit: None,
            north: None,
            picture: None,
            order: None,
            other: Other::new(),
        }
    }
}

impl PlanPicture {
    /// As it is, from the corner of the sheet.
    pub fn new(picture_id: Id) -> Self {
        Self {
            picture_id,
            x: 0.,
            y: 0.,
            scale: 1.,
            turn: None,
            strength: None,
            unsure: None,
            other: Other::new(),
        }
    }

    /// Where a point of the picture is on the plan.
    pub fn onto_plan(&self, p: Point) -> Point {
        let (sin, cos) = self.turn.unwrap_or(0.).to_radians().sin_cos();
        let (u, v) = (p.x * self.scale, p.y * self.scale);
        Point { x: self.x + u * cos - v * sin, y: self.y + u * sin + v * cos }
    }

    /// Where a point of the plan is on the picture.
    pub fn from_plan(&self, p: Point) -> Point {
        let (sin, cos) = self.turn.unwrap_or(0.).to_radians().sin_cos();
        let (x, y) = (p.x - self.x, p.y - self.y);
        Point { x: (x * cos + y * sin) / self.scale, y: (y * cos - x * sin) / self.scale }
    }
}

impl FloorPlan {
    /// Whether some of its picture, which is so wide and high, lies beside the sheet. That is not
    /// shown, but it is there.
    pub fn hides_some(&self, (width, height): (f64, f64)) -> bool {
        let Some(lies) = &self.picture else { return false };
        // Less than a thousandth is rounding, and so is a pixel.
        let edge = (self.width.max(self.height) / 1000.).max(lies.scale * 1.01);
        let corners = [(0., 0.), (width, 0.), (width, height), (0., height)];
        corners.map(|(x, y)| lies.onto_plan(Point { x, y })).iter().any(|p| {
            !(-edge..=self.width + edge).contains(&p.x) || !(-edge..=self.height + edge).contains(&p.y)
        })
    }
}

impl RoomOutline {
    pub fn new(floor_plan_id: Id, location_id: Option<Id>, corners: Vec<Point>) -> Self {
        Self { id: Id::new(), floor_plan_id, location_id, corners, other: Other::new() }
    }

    /// Every side, from corner to corner. The last goes back to the first.
    pub fn sides(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        let next = self.corners.iter().cycle().skip(1);
        self.corners.iter().copied().zip(next.copied())
    }

    pub fn bounds(&self) -> Option<Rect> {
        let dot = |p: &Point| Rect { x: p.x, y: p.y, width: 0., height: 0. };
        self.corners.iter().map(dot).reduce(|a, b| a.union(&b))
    }

    /// In square units of the plan.
    pub fn area(&self) -> f64 {
        // From a corner of its own, so that a room far out loses nothing to rounding.
        let Some(from) = self.corners.first().copied() else { return 0. };
        let at = |p: Point| (p.x - from.x, p.y - from.y);
        let twice: f64 = self
            .sides()
            .map(|(a, b)| {
                let (a, b) = (at(a), at(b));
                a.0 * b.1 - b.0 * a.1
            })
            .sum();
        twice.abs() / 2.
    }

    /// Whether a point is inside it. One on the wall is.
    pub fn contains(&self, p: Point) -> bool {
        let mut inside = false;
        for (a, b) in self.sides() {
            let cross = (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
            let between =
                p.x >= a.x.min(b.x) && p.x <= a.x.max(b.x) && p.y >= a.y.min(b.y) && p.y <= a.y.max(b.y);
            if cross == 0. && between {
                return true;
            }
            if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
                inside = !inside;
            }
        }
        inside
    }
}

impl SpotThing {
    pub fn new(kind: SpotKind, id: Id) -> Self {
        Self { kind, id, other: Other::new() }
    }

    pub fn device(id: Id) -> Self {
        Self::new(SpotKind::Device, id)
    }

    pub fn rack(id: Id) -> Self {
        Self::new(SpotKind::Rack, id)
    }

    /// Whether both mean the same thing, whatever else a later version says of it.
    pub fn is(&self, other: &Self) -> bool {
        self.kind == other.kind && self.id == other.id
    }
}

impl Spot {
    pub fn new(floor_plan_id: Id, what: SpotThing, at: Point) -> Self {
        Self { id: Id::new(), floor_plan_id, what, x: at.x, y: at.y, turn: None, other: Other::new() }
    }

    pub fn at(&self) -> Point {
        Point { x: self.x, y: self.y }
    }
}

impl Document {
    /// Whether something is in the design. A kind that is not known here is not.
    pub fn has_thing(&self, what: &SpotThing) -> bool {
        match what.kind {
            SpotKind::Device => self.devices.contains(what.id.as_str()),
            SpotKind::Rack => self.racks.contains(what.id.as_str()),
            SpotKind::Other(_) => false,
        }
    }

    /// Whether what is at a spot is there to see. What is in a rack stands where the rack does,
    /// so a spot it had before only waits until it is taken out again.
    pub fn is_standing(&self, spot: &Spot) -> bool {
        match spot.what.kind {
            SpotKind::Device => {
                self.devices.get(spot.what.id.as_str()).is_some_and(|d| self.rack_of(d).is_none())
            }
            _ => self.has_thing(&spot.what),
        }
    }

    /// The rack a device is in, when it still exists.
    pub fn rack_of(&self, device: &Device) -> Option<&Rack> {
        self.racks.get(device.rack_id.as_ref()?.as_str())
    }

    /// Where a thing stands. The first, should a damaged design have several.
    pub fn spot_of(&self, what: &SpotThing) -> Option<&Spot> {
        self.spots.iter().find(|s| s.what.is(what))
    }

    /// The room a point of a plan is in: the smallest one round it, as a cupboard is in the
    /// cupboard and not in the hall.
    pub fn outline_at(&self, plan: &Id, p: Point) -> Option<&RoomOutline> {
        let here = self.room_outlines.iter().filter(|o| o.floor_plan_id == *plan && o.contains(p));
        here.min_by(|a, b| a.area().total_cmp(&b.area()))
    }

    /// Takes the spots of things that go.
    pub fn forget_spots(&mut self, kind: &SpotKind, gone: &HashSet<Id>) {
        if !self.spots.is_empty() {
            self.spots.retain(|s| s.what.kind != *kind || !gone.contains(&s.what.id));
        }
    }

    /// What is drawn of places that go stays: somebody took the trouble to draw it.
    pub fn forget_places(&mut self, gone: &HashSet<Id>) {
        let held = |at: &Option<Id>| at.as_ref().is_some_and(|id| gone.contains(id));
        let plans: Vec<Id> =
            self.floor_plans.iter().filter(|p| held(&p.location_id)).map(|p| p.id.clone()).collect();
        for id in plans {
            self.floor_plans.update(id.as_str(), |p| p.location_id = None);
        }
        let outlines: Vec<Id> =
            self.room_outlines.iter().filter(|o| held(&o.location_id)).map(|o| o.id.clone()).collect();
        for id in outlines {
            self.room_outlines.update(id.as_str(), |o| o.location_id = None);
        }
    }

    /// Makes the outlines of one room those of another.
    pub fn move_outlines(&mut self, from: &Id, into: &Id) {
        let own: Vec<Id> = self
            .room_outlines
            .iter()
            .filter(|o| o.location_id.as_ref() == Some(from))
            .map(|o| o.id.clone())
            .collect();
        for id in own {
            self.room_outlines.update(id.as_str(), |o| o.location_id = Some(into.clone()));
        }
    }

    /// Deletes the plan of a floor with what is drawn on it. The floor, its rooms, devices and
    /// racks stay, and are not placed any more.
    pub fn remove_floor_plan(&mut self, id: &Id) -> bool {
        if self.floor_plans.remove(id.as_str()).is_none() {
            return false;
        }
        self.room_outlines.retain(|o| o.floor_plan_id != *id);
        self.spots.retain(|s| s.floor_plan_id != *id);
        true
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn at(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    fn opened(lists: serde_json::Value) -> Loaded {
        let mut file = serde_json::to_value(Document::new("Office")).unwrap();
        for (name, list) in lists.as_object().unwrap() {
            file[name] = list.clone();
        }
        file["devices"] = json!([]);
        load(file.to_string().as_bytes()).unwrap()
    }

    #[test]
    fn a_point_is_in_the_smallest_room_round_it_and_the_wall_belongs_to_it() {
        let mut d = Document::new("Office");
        let plan = FloorPlan::new(None, 100., 100.);
        let hall =
            RoomOutline::new(plan.id.clone(), None, vec![at(0., 0.), at(80., 0.), at(80., 60.), at(0., 60.)]);
        let l = [(10., 10.), (30., 10.), (30., 20.), (20., 20.), (20., 40.), (10., 40.)];
        let cupboard = RoomOutline::new(plan.id.clone(), None, l.map(|(x, y)| at(x, y)).into());
        assert_eq!((hall.area(), cupboard.area()), (4800., 400.));
        for o in [&hall, &cupboard] {
            d.room_outlines.insert(o.clone());
        }
        let room = |x, y| d.outline_at(&plan.id, at(x, y)).map(|o| &o.id);
        assert_eq!(room(15., 30.), Some(&cupboard.id));
        assert_eq!(room(25., 30.), Some(&hall.id));
        assert_eq!((room(10., 25.), room(20., 20.)), (Some(&cupboard.id), Some(&cupboard.id)));
        assert_eq!((room(80., 60.), room(81., 60.)), (Some(&hall.id), None));
        assert!(d.outline_at(&"elsewhere".into(), at(15., 30.)).is_none());
    }

    #[test]
    fn a_picture_is_made_larger_then_turned_then_moved() {
        let lies =
            PlanPicture { x: 100., y: 50., scale: 2., turn: Some(90.), ..PlanPicture::new("p".into()) };
        let p = lies.onto_plan(at(10., 5.));
        assert!((p.x - 90.).abs() < 1e-9 && (p.y - 70.).abs() < 1e-9, "{p:?}");
    }

    #[test]
    fn what_is_damaged_is_mended_and_said() {
        let opened = opened(json!({
            "floorPlans": [
                {"id": "a", "width": 0, "height": "300", "metresPerUnit": -2, "north": 400,
                 "picture": {"pictureId": "x", "x": 1e99, "scale": 0}},
                {"id": "b", "width": 10, "height": 10, "picture": 7, "metresPerUnit": 0.5},
                "no plan",
            ],
            "roomOutlines": [
                {"id": "r", "floorPlanId": "a", "corners": [{"x": 0, "y": 0}, {"x": "9", "y": 0}, 3, {"x": 9, "y": 9}]},
                {"id": "two", "floorPlanId": "a", "corners": [{"x": 0, "y": 0}, {"x": 9, "y": 0}]},
                {"id": "nowhere", "corners": [{"x": 0, "y": 0}, {"x": 9, "y": 0}, {"x": 9, "y": 9}]},
            ],
            "spots": [
                {"id": "1", "floorPlanId": "a", "what": {"kind": "device", "id": "d"}, "x": 4, "y": 5},
                {"id": "2", "floorPlanId": "b", "what": {"kind": "device", "id": "d"}, "x": 6, "y": 7},
                {"id": "3", "floorPlanId": "b", "what": {"kind": "rack", "id": "d"}, "x": 6, "y": 7},
                {"id": "4", "floorPlanId": "b", "what": {"kind": "outlet", "id": "o", "jacks": 2}, "x": 1, "y": 2},
                {"id": "5", "floorPlanId": "b", "what": "d", "x": 1, "y": 2},
            ],
        }));
        let d = &opened.document;
        let a = d.floor_plans.get("a").unwrap();
        assert_eq!((a.width, a.height, a.metres_per_unit, a.north), (1000., 300., None, Some(400.)));
        let lies = a.picture.as_ref().unwrap();
        assert_eq!((lies.x, lies.y, lies.scale), (MAX_COORD, 0., 1.));
        assert_eq!((d.floor_plans.len(), &d.floor_plans.get("b").unwrap().picture), (2, &None));
        assert_eq!(d.room_outlines.ids().map(Id::as_str).collect::<Vec<_>>(), ["r"]);
        assert_eq!(d.room_outlines.get("r").unwrap().corners.len(), 3);
        assert_eq!(d.spots.ids().map(Id::as_str).collect::<Vec<_>>(), ["1", "3", "4"]);
        let said = opened.repairs.join("; ");
        for part in [
            "1 thing was on the floor plans twice and stays where it was first",
            "1 floor plan could not be read",
            "2 outlines of rooms could not be read",
            "1 place on a floor plan could not be read",
        ] {
            assert!(said.contains(part), "{said}");
        }
        // What was mended is sound, and what is not known here is still there.
        let again = load(to_json(d).unwrap().as_bytes()).unwrap();
        assert_eq!((again.repairs, &again.document), (vec![], d));
        assert_eq!(d.spots.get("4").unwrap().what.other["jacks"], 2);
        assert!(!d.has_thing(&d.spots.get("4").unwrap().what));
    }

    #[test]
    fn only_a_design_with_plans_is_written_in_the_new_format() {
        let written = |d: &Document| {
            let file: serde_json::Value = serde_json::from_str(&to_json(d).unwrap()).unwrap();
            (file["schemaVersion"].as_u64().unwrap(), file["minReader"].as_u64())
        };
        let mut d = Document::new("Office");
        assert_eq!(written(&d), (8, None));
        d.floor_plans.insert(FloorPlan::new(None, 10., 10.));
        assert_eq!(written(&d), (14, Some(8)));
        let plan = d.floor_plans.at(0).unwrap().id.clone();
        assert!(d.remove_floor_plan(&plan) && !d.remove_floor_plan(&plan));
        assert_eq!(written(&d), (8, None));
    }
}
