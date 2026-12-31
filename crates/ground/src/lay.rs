//! How a plan is shown at a size: how large each thing is drawn, where names go so that none
//! lies on another, and what is only counted from afar.
//!
//! Everything here is in points of the screen, from the corner of the sheet, so that sliding
//! the plan needs none of it again. The order in which places are given away is the order of
//! what matters: things themselves, then the names of rooms, then the names of things.

use std::collections::{BTreeMap, HashMap, HashSet};

use nexmap_model::{
    Device, DeviceType, Document, FloorPlan, Id, Point, Rack, Rect, RoomOutline, SpotKind, SpotThing,
};
use nexmap_plan::text::type_label;

use crate::{placing, shape, sheet::Sheet};

/// Pictures of devices are never smaller or larger than this.
pub const PICTURE: std::ops::RangeInclusive<f64> = 22.0..=44.0;
/// How wide the sign of a thing is that has no room for a picture.
pub const DOT: f64 = 9.;
/// Beside another thing a picture may be this small, before it is only a sign.
const CLOSE: f64 = 14.;
/// How large a device is drawn on a plan with a scale, in metres, while that is in range.
const DEVICE: f64 = 0.7;
/// A rack of which nobody said how deep it is, in metres.
const RACK: (f64, f64) = (0.6, 1.);
/// Below this much on its shorter side, a rack is a sign like anything else.
const LEAST_RACK: f64 = 9.;

/// Left, top, width and height.
pub type Area = [f64; 4];

fn meet(a: Area, b: Area) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

/// What of a plan does not depend on how close one looks. Make it when the design changes.
#[derive(Clone, Debug, Default)]
pub struct Crowd {
    /// For each spot of the sheet, how far the nearest other one is, in units: the longer of
    /// the ways across and down.
    near: Vec<f64>,
    /// The room it stands in, by its place among those of the sheet.
    pub inside: Vec<Option<usize>>,
}

impl Crowd {
    pub fn new(doc: &Document, sheet: &Sheet) -> Self {
        // Racks are drawn as large as they are, so what is beside one has less room.
        let body = |i: usize| {
            let spot = sheet.spots[i];
            let (wide, high) = footprint(doc, sheet.plan, &spot.what).unwrap_or_default();
            let (sin, cos) = spot.turn.unwrap_or(0.).to_radians().sin_cos();
            let (sin, cos) = (sin.abs(), cos.abs());
            ((wide * cos + high * sin) / 2., (wide * sin + high * cos) / 2.)
        };
        let bodies: Vec<(f64, f64)> = (0..sheet.spots.len()).map(body).collect();
        let largest = bodies.iter().map(|b| b.0).fold(0., f64::max);
        let mut order: Vec<usize> = (0..sheet.spots.len()).collect();
        order.sort_by(|a, b| sheet.spots[*a].x.total_cmp(&sheet.spots[*b].x));
        let mut near = vec![f64::INFINITY; order.len()];
        for (n, i) in order.iter().enumerate() {
            let own = sheet.spots[*i];
            let look = |others: &mut dyn Iterator<Item = &usize>, near: &mut f64| {
                for j in others {
                    let (aside, away) =
                        ((sheet.spots[*j].x - own.x).abs(), (sheet.spots[*j].y - own.y).abs());
                    if aside - 2. * largest > *near {
                        break;
                    }
                    let (wide, high) = bodies[*j];
                    let free = (aside - wide).max(away - high);
                    // Twice the way to the edge of a rack is as wide as something may be.
                    *near = near.min(if wide > 0. { free * 2. } else { free }.max(0.));
                }
            };
            look(&mut order[n + 1..].iter(), &mut near[*i]);
            look(&mut order[..n].iter().rev(), &mut near[*i]);
        }
        let inside = sheet.spots.iter().map(|s| sheet.room_index(s.at())).collect();
        Self { near, inside }
    }
}

/// How wide and deep a rack is on its plan, in units. `None` for anything else, and while
/// the plan has no scale.
pub fn footprint(doc: &Document, plan: &FloorPlan, what: &SpotThing) -> Option<(f64, f64)> {
    footprint_of(plan, doc.racks.get(what.id.as_str()).filter(|_| what.kind == SpotKind::Rack)?)
}

/// The same of a rack that need not be in the design yet.
pub fn footprint_of(plan: &FloorPlan, rack: &Rack) -> Option<(f64, f64)> {
    let metres = plan.metres_per_unit.filter(|m| *m > 0.)?;
    let (wide, deep) = in_metres(rack);
    Some((wide / metres, deep / metres))
}

fn in_metres(rack: &Rack) -> (f64, f64) {
    let inches = rack.width_in.filter(|w| (8. ..=40.).contains(w)).unwrap_or(19.);
    // The frame round what is mounted. A 19 inch rack is 600 mm wide outside.
    let wide = inches * 0.0254 + 0.117;
    let deep = rack.depth_mm.filter(|d| (100. ..=2000.).contains(d)).map_or(RACK.1, |d| d / 1000.);
    (wide.max(RACK.0 * 0.6), deep)
}

/// How wide a device is on its plan, in units, before anything limits it.
pub fn natural(plan: &FloorPlan) -> f64 {
    match plan.metres_per_unit.filter(|m| *m > 0.) {
        Some(metres) => DEVICE / metres,
        None => plan.width.max(plan.height) / 26.,
    }
}

/// How much room something takes at a size, with its name under it: `side` is how wide it is in
/// units, before it is drawn as large as can be seen. How wide the words are is only reckoned.
pub fn body(side: f64, name: &str, scale: f64) -> placing::Body {
    const LETTER: f64 = 5.3;
    let wide = (name.chars().count() as f64 * LETTER + 8.).min(WIDEST);
    let side = side.max(PICTURE.start() / scale);
    placing::Body { side, name: (wide / scale, (Words::Thing.height() + 4.) / scale) }
}

/// How wide a device would be drawn at a size, if it had the plan to itself.
pub fn picture(plan: &FloorPlan, scale: f64) -> f64 {
    (natural(plan) * scale).clamp(*PICTURE.start(), *PICTURE.end())
}

/// How a thing is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drawn {
    /// As its picture, this wide.
    Picture(f64),
    /// As a rack from above, this wide and deep before it is turned.
    Rack(f64, f64),
    /// As a small sign.
    Dot,
    /// Only counted, with others.
    Counted,
}

impl Drawn {
    pub fn size(self) -> (f64, f64) {
        match self {
            Self::Picture(side) => (side, side),
            Self::Rack(wide, deep) => (wide, deep),
            Self::Dot => (DOT, DOT),
            Self::Counted => (0., 0.),
        }
    }
}

/// Which words are to be measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Words {
    Room,
    /// How large it is, after its name.
    Extent,
    Thing,
    Count,
}

impl Words {
    pub fn height(self) -> f64 {
        match self {
            Self::Room | Self::Count => 17.,
            Self::Extent => 15.,
            Self::Thing => 14.,
        }
    }
}

/// A name and where it stands.
#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    /// The place of the thing or the room among those of the sheet.
    pub of: usize,
    /// Others that it names too, as racks in a row have one name together where there is no
    /// room for more.
    pub with: Vec<usize>,
    pub text: String,
    /// What stands after it, more quietly.
    pub after: String,
    pub area: Area,
    /// It is shown though something is under it, so it needs ground of its own.
    pub over: bool,
    /// From the thing to its name, where that found no place right beside it.
    pub line: Option<(Point, Point)>,
}

impl Name {
    fn new(of: usize, text: String, area: Area) -> Self {
        Self { of, with: Vec::new(), text, after: String::new(), area, over: false, line: None }
    }

    /// Whether it says all of `name`, on one line or two.
    pub fn is_whole(&self, name: &str) -> bool {
        self.text.split_whitespace().eq(name.split_whitespace())
    }
}

/// Things that are only counted.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub room: Option<usize>,
    pub spots: Vec<usize>,
    pub text: String,
    pub area: Area,
}

/// A plan as it is shown at one size.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laid {
    pub things: Vec<Drawn>,
    pub rooms: Vec<Name>,
    pub names: Vec<Name>,
    pub groups: Vec<Group>,
}

impl Laid {
    /// All of it so many times as large, the words too, for people who look from further away.
    pub fn times(mut self, by: f64) -> Self {
        let large = |area: &mut Area| area.iter_mut().for_each(|n| *n *= by);
        for drawn in &mut self.things {
            match drawn {
                Drawn::Picture(side) => *side *= by,
                Drawn::Rack(wide, deep) => (*wide, *deep) = (*wide * by, *deep * by),
                Drawn::Dot | Drawn::Counted => {}
            }
        }
        for name in self.rooms.iter_mut().chain(&mut self.names) {
            large(&mut name.area);
            if let Some((a, b)) = &mut name.line {
                for p in [a, b] {
                    (p.x, p.y) = (p.x * by, p.y * by);
                }
            }
        }
        self.groups.iter_mut().for_each(|g| large(&mut g.area));
        self
    }
}

/// What a plan is to be laid out for.
pub struct View<'a> {
    /// Points of the screen to one unit.
    pub scale: f64,
    /// Things that are chosen: they always show themselves and their name.
    pub chosen: &'a HashSet<Id>,
    /// How large a room is, in words. Empty when nobody can say.
    pub extent: &'a dyn Fn(&RoomOutline) -> String,
    /// How wide words are.
    pub measure: &'a dyn Fn(&str, Words) -> f64,
    /// Whether something is printed there on the picture under the floor.
    pub is_printed: &'a dyn Fn(Rect) -> bool,
    /// Nobody can come closer, as on paper: each name for which there is any place is wanted, and
    /// whole if it can be.
    pub paper: bool,
}

impl View<'_> {
    fn is_on_print(&self, [x, y, w, h]: Area) -> bool {
        // With the edge of the ground that names have over a picture.
        let own = |n: f64| n / self.scale;
        (self.is_printed)(Rect { x: own(x - 3.), y: own(y - 2.), width: own(w + 6.), height: own(h + 4.) })
    }
}

/// What is taken already, found by where it is.
#[derive(Clone, Default)]
struct Taken<'a> {
    /// What is printed below counts as taken too, for now.
    printed: Option<&'a View<'a>>,
    areas: HashMap<(i32, i32), Vec<Area>>,
    walls: HashMap<(i32, i32), Vec<(Point, Point)>>,
}

const CELL: f64 = 64.;

fn cells(a: Area) -> impl Iterator<Item = (i32, i32)> {
    let cell = |n: f64| (n / CELL).floor().clamp(-1e6, 1e6) as i32;
    let (x, y) = (cell(a[0])..=cell(a[0] + a[2]), cell(a[1])..=cell(a[1] + a[3]));
    y.flat_map(move |y| x.clone().map(move |x| (x, y)))
}

impl Taken<'_> {
    fn take(&mut self, area: Area) {
        for cell in cells(area) {
            self.areas.entry(cell).or_default().push(area);
        }
    }

    fn wall(&mut self, a: Point, b: Point) {
        let steps = ((a.x - b.x).hypot(a.y - b.y) / (CELL / 2.)).ceil().clamp(1., 2000.);
        let mut seen = HashSet::new();
        for n in 0..=steps as usize {
            let t = n as f64 / steps;
            let near = [a.x + (b.x - a.x) * t - 24., a.y + (b.y - a.y) * t - 24., 48., 48.];
            seen.extend(cells(near));
        }
        for cell in seen {
            self.walls.entry(cell).or_default().push((a, b));
        }
    }

    fn is_free(&self, area: Area) -> bool {
        !self.printed.is_some_and(|view| view.is_on_print(area))
            && cells(area)
                .all(|cell| self.areas.get(&cell).is_none_or(|all| all.iter().all(|a| !meet(*a, area))))
    }

    /// Whether a line goes through nothing but `own`.
    fn is_open(&self, line: (Point, Point), own: Area) -> bool {
        let (a, b) = line;
        let round = [a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs()];
        let free = |all: &Vec<Area>| all.iter().all(|a| *a == own || !crosses(line, *a));
        cells(round).all(|cell| self.areas.get(&cell).is_none_or(free))
    }

    /// Whether a line stays on its side of all walls.
    fn is_in_the_room(&self, (a, b): (Point, Point)) -> bool {
        let side = |p: Point, q: Point, r: Point| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
        let round = [a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs()];
        let apart = |(c, d): &(Point, Point)| {
            side(a, b, *c) * side(a, b, *d) > 0. || side(*c, *d, a) * side(*c, *d, b) > 0.
        };
        cells(round).all(|cell| self.walls.get(&cell).is_none_or(|all| all.iter().all(apart)))
    }

    /// So that nothing is written across a line.
    fn take_line(&mut self, (a, b): (Point, Point)) {
        let steps = ((a.x - b.x).hypot(a.y - b.y) / 4.).ceil().clamp(1., 200.);
        for n in 0..=steps as usize {
            let t = n as f64 / steps;
            self.take([a.x + (b.x - a.x) * t - 1., a.y + (b.y - a.y) * t - 1., 2., 2.]);
        }
    }

    fn is_clear_of_walls(&self, area: Area) -> bool {
        let own = [area[0] - 1., area[1] - 1., area[2] + 2., area[3] + 2.];
        cells(own).all(|cell| self.walls.get(&cell).is_none_or(|all| all.iter().all(|w| !crosses(*w, own))))
    }
}

/// Whether a line goes through an area, by clipping it to that.
fn crosses((a, b): (Point, Point), [x, y, w, h]: Area) -> bool {
    let (mut from, mut to) = (0f64, 1f64);
    for (start, way, lo, hi) in [(a.x, b.x - a.x, x, x + w), (a.y, b.y - a.y, y, y + h)] {
        if way.abs() < 1e-9 {
            if start < lo || start > hi {
                return false;
            }
            continue;
        }
        let (s, t) = ((lo - start) / way, (hi - start) / way);
        (from, to) = (from.max(s.min(t)), to.min(s.max(t)));
    }
    from <= to
}

/// Cuts words until they are no wider than there is room.
pub fn cut(text: &str, room: f64, words: Words, measure: &dyn Fn(&str, Words) -> f64) -> Option<String> {
    if measure(text, words) <= room {
        return Some(text.to_owned());
    }
    let letters: Vec<char> = text.chars().collect();
    let shown = |n: usize| {
        let head: String = letters[..n].iter().collect();
        format!("{}…", head.trim_end())
    };
    let (mut fits, mut not) = (0, letters.len());
    while fits + 1 < not {
        let mid = usize::midpoint(fits, not);
        if measure(&shown(mid), words) <= room { fits = mid } else { not = mid }
    }
    (fits > 2).then(|| shown(fits))
}

/// Lays a plan out.
pub fn lay(doc: &Document, sheet: &Sheet, crowd: &Crowd, view: &View) -> Laid {
    let scale = view.scale.max(1e-9);
    let side = picture(sheet.plan, scale);
    let is_chosen = |i: usize| view.chosen.contains(&sheet.spots[i].id);
    let near = |i: usize| crowd.near.get(i).copied().unwrap_or(f64::INFINITY) * scale;
    let mut things: Vec<Drawn> = (0..sheet.spots.len())
        .map(|i| {
            let what = &sheet.spots[i].what;
            if let Some((wide, deep)) = footprint(doc, sheet.plan, what) {
                let (wide, deep) = (wide * scale, deep * scale);
                return if wide.min(deep) >= LEAST_RACK { Drawn::Rack(wide, deep) } else { Drawn::Dot };
            }
            let own = side.min(near(i) * 0.92);
            let own = if is_chosen(i) { own.max(*PICTURE.start()) } else { own };
            match what.kind {
                _ if own < CLOSE => Drawn::Dot,
                SpotKind::Rack => Drawn::Rack(own * 0.66, own),
                _ => Drawn::Picture(own),
            }
        })
        .collect();

    let mut taken = Taken::default();
    for room in &sheet.rooms {
        for (a, b) in room.outline.sides() {
            let own = |p: Point| Point { x: p.x * scale, y: p.y * scale };
            taken.wall(own(a), own(b));
        }
    }
    // On paper which way a camera looks is worth more than how many there are.
    let looks = |i: usize| view.paper && !front_areas(doc, sheet, i, things[i], scale).is_empty();
    let crowded = groups(sheet, crowd, scale, &things, &|i| is_chosen(i) || looks(i));
    for spots in crowded.iter().flat_map(|(_, spots)| spots) {
        things[*spots] = Drawn::Counted;
    }
    for (i, drawn) in things.iter().enumerate() {
        if *drawn != Drawn::Counted {
            taken.take(around(sheet, i, *drawn, scale));
        }
    }

    // Under a picture the name of a room would be read as the name of what is pictured.
    let mut apart = taken.clone();
    for (i, drawn) in things.iter().enumerate() {
        if let Drawn::Picture(_) | Drawn::Rack(..) = drawn {
            let [x, y, w, h] = around(sheet, i, *drawn, scale);
            apart.take([x, y + h, w, Words::Thing.height() + 2.]);
        }
    }
    let fronts: Vec<Vec<Area>> =
        (0..things.len()).map(|i| front_areas(doc, sheet, i, things[i], scale)).collect();
    fronts.iter().flatten().for_each(|a| apart.take(*a));
    // What looks somewhere has fewer places for its name, so those of rooms leave it one.
    for i in (0..things.len()).filter(|i| !fronts[*i].is_empty()) {
        let name = placing::name(doc, &sheet.spots[i].what);
        let Some(text) = cut(&name, WIDEST, Words::Thing, view.measure) else { continue };
        let wide = (view.measure)(&text, Words::Thing);
        let good = |a: &Area| {
            taken.is_free(*a) && taken.is_clear_of_walls(*a) && fronts[i].iter().all(|f| !meet(*f, *a))
        };
        if let Some(area) = ways(sheet, crowd, i, things[i], wide, scale).into_iter().find(good) {
            apart.take([area[0] - 10., area[1], area[2] + 20., area[3]]);
        }
    }
    let mut out = Laid { things, ..Laid::default() };
    let called: Vec<&str> = (0..sheet.rooms.len()).map(|i| called(doc, sheet, i)).collect();
    let (mut own_apart, mut own_taken) = (apart.clone(), taken.clone());
    let mut rooms = room_names(&called, sheet, view, &mut own_apart, &mut own_taken);
    // One that has to go without the beginning that others share takes it from all of them.
    let starts = beginnings(&called);
    let whole: HashSet<usize> = rooms.iter().filter(|n| n.text == called[n.of]).map(|n| n.of).collect();
    if (0..called.len()).any(|i| starts[i] > 0 && !whole.contains(&i)) {
        let short: Vec<&str> = called.iter().zip(&starts).map(|(name, at)| name[*at..].trim()).collect();
        (own_apart, own_taken) = (apart, taken);
        rooms = room_names(&short, sheet, view, &mut own_apart, &mut own_taken);
    }
    taken = own_taken;
    out.rooms = rooms;
    for (room, spots) in crowded {
        let group = count(doc, sheet, room, spots, view, &taken);
        taken.take(group.area);
        out.groups.push(group);
    }
    out.names = names(doc, sheet, crowd, view, &out.things, &fronts, &mut taken);
    out
}

/// Which way a front looks, of length one: a turn of nothing is down the sheet, and it goes
/// round clockwise.
pub fn way(turn: f64) -> (f64, f64) {
    let (sin, cos) = turn.to_radians().sin_cos();
    (-sin, cos)
}

/// What is drawn before a thing to say which way it looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Front {
    /// From where its eye is, seen from its middle, and as far as it goes. It says only which
    /// way, and nothing of how much is seen.
    Cone { eye: (f64, f64), far: f64 },
    /// A line along its face, so far from its middle, and half as long as this.
    Face { ahead: f64, aside: f64 },
}

/// Half of how wide a cone opens, in degrees.
pub const OPENS: f64 = 32.;

/// What says which way a device looks that is drawn so large, when its front matters.
pub fn front(device: &Device, turn: f64, side: f64) -> Option<Front> {
    use DeviceType::*;
    let (x, y) = way(turn);
    match device.device_type {
        Camera => {
            // As its picture is turned: the eye of a long one is at its end.
            let round = matches!(device.look.as_deref(), Some("dome" | "ptz" | "fisheye"));
            let aside = if x > 1e-6 { 1. } else { -1. };
            let eye = match (round, y < -1e-6) {
                (true, _) => (0., 0.),
                (false, false) => (aside * 0.3, 0.06),
                (false, true) => (aside * 0.3, -0.24),
            };
            Some(Front::Cone { eye: (eye.0 * side, eye.1 * side), far: side * 1.3 })
        }
        Tv | DigitalSign | Projector => Some(Front::Face { ahead: side * 0.62, aside: side * 0.42 }),
        _ => None,
    }
}

/// The same of a thing as it is drawn, for one that is only a dot too: which way it looks is
/// not lost with its picture.
pub fn front_of(device: &Device, turn: f64, drawn: Drawn) -> Option<Front> {
    match drawn {
        Drawn::Picture(side) => front(device, turn, side),
        Drawn::Dot => front(device, turn, DOT).map(|front| match front {
            Front::Cone { .. } => Front::Cone { eye: (0., 0.), far: DOT * 2. },
            Front::Face { .. } => Front::Face { ahead: DOT * 0.8, aside: DOT * 0.7 },
        }),
        Drawn::Rack(..) | Drawn::Counted => None,
    }
}

/// The ground that is taken by what says where a thing looks.
fn front_areas(doc: &Document, sheet: &Sheet, i: usize, drawn: Drawn, scale: f64) -> Vec<Area> {
    let spot = sheet.spots[i];
    let (Some(turn), SpotKind::Device) = (spot.turn, &spot.what.kind) else { return Vec::new() };
    let Some(front) = doc.devices.get(spot.what.id.as_str()).and_then(|d| front_of(d, turn, drawn)) else {
        return Vec::new();
    };
    let ((dx, dy), x, y) = (way(turn), spot.x * scale, spot.y * scale);
    let round = |ahead: f64, aside: f64, half: f64| {
        let (x, y) = (x + dx * ahead + dy * aside, y + dy * ahead - dx * aside);
        [x - half, y - half, half * 2., half * 2.]
    };
    match front {
        Front::Face { ahead, aside } => {
            [-1., -0.5, 0., 0.5, 1.].map(|n| round(ahead, aside * n, 2.5)).to_vec()
        }
        Front::Cone { eye, far } => (1..=6)
            .map(|n| {
                let ahead = far * f64::from(n) / 6.5;
                let half = ahead * OPENS.to_radians().sin() * 0.9;
                let area = round(ahead, 0., half);
                [area[0] + eye.0, area[1] + eye.1, area[2], area[3]]
            })
            .collect(),
    }
}

/// What a thing covers, turned as it is.
fn around(sheet: &Sheet, i: usize, drawn: Drawn, scale: f64) -> Area {
    let spot = sheet.spots[i];
    let (wide, high) = drawn.size();
    let (wide, high) = match drawn {
        // Pictures of devices stay upright.
        Drawn::Picture(_) | Drawn::Dot | Drawn::Counted => (wide, high),
        Drawn::Rack(..) => {
            let (sin, cos) = spot.turn.unwrap_or(0.).to_radians().sin_cos();
            let (sin, cos) = (sin.abs(), cos.abs());
            (wide * cos + high * sin, wide * sin + high * cos)
        }
    };
    [spot.x * scale - wide / 2., spot.y * scale - high / 2., wide, high]
}

/// Which signs lie so close that only their number says anything, by the room they are in.
/// What is in no room goes by where it is.
fn groups(
    sheet: &Sheet,
    crowd: &Crowd,
    scale: f64,
    things: &[Drawn],
    is_chosen: &dyn Fn(usize) -> bool,
) -> Vec<(Option<usize>, Vec<usize>)> {
    let mut all: BTreeMap<(Option<usize>, i64, i64), Vec<usize>> = BTreeMap::new();
    for i in (0..things.len()).filter(|i| things[*i] == Drawn::Dot && !is_chosen(*i)) {
        let room = crowd.inside.get(i).copied().flatten();
        let cell = |n: f64| if room.is_some() { 0 } else { (n * scale / 150.).floor() as i64 };
        let spot = sheet.spots[i];
        all.entry((room, cell(spot.x), cell(spot.y))).or_default().push(i);
    }
    let crowded = |spots: &Vec<usize>| {
        let tight = spots
            .iter()
            .filter(|i| crowd.near.get(**i).copied().unwrap_or(f64::INFINITY) * scale < DOT + 1.)
            .count();
        spots.len() > 1 && tight * 3 > spots.len()
    };
    all.into_iter().filter(|(_, spots)| crowded(spots)).map(|((room, ..), spots)| (room, spots)).collect()
}

/// What words of a room may stand on: inside its walls, and on nothing else.
fn fits(sheet: &Sheet, room: usize, area: Area, scale: f64, taken: &Taken) -> bool {
    let own = Rect {
        x: (area[0] - 4.) / scale,
        y: (area[1] - 2.) / scale,
        width: (area[2] + 8.) / scale,
        height: (area[3] + 4.) / scale,
    };
    taken.is_free(area) && taken.is_clear_of_walls(area) && shape::holds(sheet.rooms[room].outline, own)
}

/// The first free place in a room for words so wide, going along from its top left.
fn free(sheet: &Sheet, room: usize, wide: f64, high: f64, scale: f64, taken: &Taken) -> Option<Area> {
    let b = sheet.rooms[room].bounds;
    let (x, y) = (b.x * scale + 8., b.y * scale + 6.);
    let (across, down) = (b.width * scale - 16. - wide, b.height * scale - 12. - high);
    if across < 0. || down < 0. {
        return None;
    }
    // Wider steps in larger rooms, so that there are never many to look at.
    let (step_x, step_y) = ((across / 24.).max(12.), (down / 24.).max(8.));
    let (columns, rows) = ((across / step_x) as usize, (down / step_y) as usize);
    (0..=rows)
        .flat_map(|row| (0..=columns).map(move |column| (row, column)))
        .map(|(row, column)| [x + column as f64 * step_x, y + row as f64 * step_y, wide, high])
        .find(|area| fits(sheet, room, *area, scale, taken))
}

/// What the place is called that an outline is of.
fn called<'a>(doc: &'a Document, sheet: &Sheet, i: usize) -> &'a str {
    let place = sheet.rooms[i].outline.location_id.as_ref();
    place.and_then(|id| doc.locations.get(id.as_str())).map_or("", |l| l.name.trim())
}

/// Where the names of a floor all begin alike, how much of each that is: "Room " for a floor
/// with "Room 1.01" and "Room 1.02". Only where what is left says which one it is.
fn beginnings(names: &[&str]) -> Vec<usize> {
    let mut alike: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, name) in names.iter().enumerate() {
        if let Some((first, _)) = name.split_once(char::is_whitespace) {
            alike.entry(first).or_default().push(i);
        }
    }
    let mut out = vec![0; names.len()];
    for all in alike.values().filter(|all| all.len() > 1) {
        // Word by word, as long as it is the same in all, and never the last word of one.
        let first = names[all[0]];
        let ends = first.char_indices().filter(|(_, c)| c.is_whitespace()).map(|(at, c)| at + c.len_utf8());
        let same = |end: &usize| {
            all.iter().all(|i| names[*i].starts_with(&first[..*end]) && !names[*i][*end..].trim().is_empty())
        };
        let Some(end) = ends.take_while(same).last() else { continue };
        let rest: HashSet<&str> = all.iter().map(|i| names[*i][end..].trim()).collect();
        let numbered = rest.iter().all(|r| r.contains(|c: char| c.is_ascii_digit()));
        // "Meeting room" and "Meeting point" have only a word in common.
        if rest.len() == all.len() && (numbered || all.len() > 2) {
            all.iter().for_each(|i| out[*i] = end);
        }
    }
    out
}

/// From one line of a name to the next.
pub const LINE: f64 = 15.;

/// A name on two lines where that makes it narrower, and how wide that is.
fn in_two(name: &str, measure: &dyn Fn(&str) -> f64) -> Option<(String, f64)> {
    let ways = name.char_indices().filter(|(_, c)| c.is_whitespace()).map(|(at, _)| {
        let (a, b) = (name[..at].trim(), name[at..].trim());
        (format!("{a}\n{b}"), measure(a).max(measure(b)))
    });
    ways.min_by(|a, b| a.1.total_cmp(&b.1))
}

/// Where the name of a room goes: at its top left as a rule, elsewhere in it when something
/// stands there, and shorter only when it fits nowhere as it is.
fn room_name(
    i: usize,
    names: &[&str],
    extent: &str,
    sheet: &Sheet,
    view: &View,
    taken: &Taken,
) -> Option<Name> {
    let name = if names[i].is_empty() { "Room without a name" } else { names[i] };
    let high = Words::Room.height();
    let own = (view.measure)(name, Words::Room);
    let with = if extent.is_empty() { own } else { own + 7. + (view.measure)(extent, Words::Extent) };
    let made =
        |text: String, after: &str, area| Some(Name { after: after.to_owned(), ..Name::new(i, text, area) });
    let b = sheet.rooms[i].bounds;
    let corner = |wide: f64| {
        let area = [b.x * view.scale + 8., b.y * view.scale + 6., wide, high];
        fits(sheet, i, area, view.scale, taken).then_some(area)
    };
    let beside = |wide: f64| free(sheet, i, wide, high, view.scale, taken);
    if let Some(area) = corner(with) {
        return made(name.to_owned(), extent, area);
    }
    if let Some(area) = corner(own) {
        return made(name.to_owned(), "", area);
    }
    if let Some(area) = beside(with) {
        return made(name.to_owned(), extent, area);
    }
    if let Some(area) = beside(own) {
        return made(name.to_owned(), "", area);
    }
    if let Some((text, wide)) = in_two(name, &|line| (view.measure)(line, Words::Room)) {
        let high = LINE + high;
        let area = [b.x * view.scale + 8., b.y * view.scale + 6., wide, high];
        let area = fits(sheet, i, area, view.scale, taken).then_some(area);
        if let Some(area) = area.or_else(|| free(sheet, i, wide, high, view.scale, taken)) {
            return made(text, "", area);
        }
    }
    for share in [0.8, 0.6, 0.45, 0.3] {
        let room = (own * share).max(26.);
        let Some(text) = cut(name, room, Words::Room, view.measure) else { continue };
        // Better none than one that could be another room. Its name is said beside the pointer.
        let start = text.trim_end_matches('\u{2026}');
        if names.iter().enumerate().any(|(j, other)| j != i && other.starts_with(start)) {
            return None;
        }
        let wide = (view.measure)(&text, Words::Room);
        if let Some(area) = free(sheet, i, wide, high, view.scale, taken) {
            return made(text, "", area);
        }
    }
    None
}

/// The names of all rooms, each clear of what `taken` holds, and if it can be of `apart` and of what
/// is printed below too.
fn room_names<'a>(
    names: &[&str],
    sheet: &Sheet,
    view: &'a View<'a>,
    apart: &mut Taken<'a>,
    taken: &mut Taken,
) -> Vec<Name> {
    let mut out = Vec::new();
    // From the smallest, which have the least room to go elsewhere.
    for (i, room) in sheet.rooms.iter().enumerate().rev() {
        let extent = (view.extent)(room.outline);
        let whole = |n: &Name| !n.text.ends_with('\u{2026}');
        apart.printed = Some(view);
        let clear = room_name(i, names, &extent, sheet, view, apart).filter(whole);
        apart.printed = None;
        let made = clear.or_else(|| room_name(i, names, &extent, sheet, view, apart).filter(whole));
        if let Some(name) = made.or_else(|| room_name(i, names, &extent, sheet, view, taken)) {
            taken.take(name.area);
            apart.take(name.area);
            out.push(name);
        }
    }
    out
}

/// "12 desks", or as much of that as there is room for.
fn count(
    doc: &Document,
    sheet: &Sheet,
    room: Option<usize>,
    spots: Vec<usize>,
    view: &View,
    taken: &Taken,
) -> Group {
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for i in &spots {
        *kinds.entry(kind(doc, &sheet.spots[*i].what)).or_default() += 1;
    }
    let mut kinds: Vec<(String, usize)> = kinds.into_iter().collect();
    kinds.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let say =
        |(name, n): &(String, usize)| format!("{n} {}", if *n == 1 { name.clone() } else { several(name) });
    let mut words = Vec::new();
    if kinds.len() <= 3 {
        words.push(kinds.iter().map(say).collect::<Vec<_>>().join(", "));
    }
    let all = spots.len();
    if kinds.len() > 1 {
        words.push(format!("{all} things"));
    }
    words.push(all.to_string());
    let n = all as f64;
    let middle =
        spots.iter().fold((0., 0.), |(x, y), i| (x + sheet.spots[*i].x / n, y + sheet.spots[*i].y / n));
    let (x, y) = (middle.0 * view.scale, middle.1 * view.scale);
    let high = Words::Count.height() + 4.;
    let at = |text: &str| {
        let wide = (view.measure)(text, Words::Count) + 16.;
        [x - wide / 2., y - high / 2., wide, high]
    };
    let good = |area: Area| match room {
        Some(room) => fits(sheet, room, area, view.scale, taken),
        None => taken.is_free(area),
    };
    for text in &words {
        let area = at(text);
        let place = Some(area).filter(|a| good(*a));
        let place = place.or_else(|| free(sheet, room?, area[2], area[3], view.scale, taken));
        if let Some(area) = place {
            return Group { room, spots, text: text.clone(), area };
        }
    }
    let text = words.pop().unwrap_or_default();
    Group { room, spots, area: at(&text), text }
}

fn kind(doc: &Document, what: &SpotThing) -> String {
    let device = doc.devices.get(what.id.as_str()).filter(|_| what.kind == SpotKind::Device);
    let name = device.map_or("Rack", |d| type_label(&d.device_type));
    // "IP phone" stays, and "Camera" becomes "camera".
    let shouts = name.chars().nth(1).is_some_and(char::is_uppercase);
    if shouts { name.to_owned() } else { name.to_lowercase() }
}

fn several(name: &str) -> String {
    let end = |s: &str| name.ends_with(s);
    if end("s") || end("x") || end("ch") || end("sh") {
        format!("{name}es")
    } else if end("y") && !end("ay") && !end("ey") && !end("oy") {
        format!("{}ies", &name[..name.len() - 1])
    } else {
        format!("{name}s")
    }
}

/// How wide the name of a thing may be.
const WIDEST: f64 = 132.;

/// Where the name of a thing may go, the best first: under it, over it, beside it. In a room it
/// does not leave that.
fn ways(sheet: &Sheet, crowd: &Crowd, i: usize, drawn: Drawn, wide: f64, scale: f64) -> Vec<Area> {
    let high = Words::Thing.height();
    let [x, y, w, h] = around(sheet, i, drawn, scale);
    let (mid, middle) = (x + w / 2. - wide / 2., y + h / 2. - high / 2.);
    let (under, over, right, left) = (y + h + 2., y - high - 2., x + w + 4., x - wide - 4.);
    let room = crowd.inside.get(i).copied().flatten().map(|r| sheet.rooms[r].bounds);
    let room = room.map(|b| (b.x * scale + 7., (b.x + b.width) * scale - 7. - wide, b));
    // Moved along so that it stays in the room.
    let along = room.map_or(mid, |(from, to, _)| mid.min(to).max(from));
    let mut all = vec![[mid, under, wide, high], [mid, over, wide, high]];
    all.extend([[along, under, wide, high], [along, over, wide, high]]);
    for y in [middle, y, y + h - high] {
        all.extend([[right, y, wide, high], [left, y, wide, high]]);
    }
    let first = all[0];
    all.retain(|a| {
        room.is_none_or(|(from, to, b)| {
            (from - 3.0..=to + 3.).contains(&a[0])
                && a[1] >= b.y * scale
                && a[1] + high <= (b.y + b.height) * scale
        })
    });
    // One that is chosen has its name in any case.
    if all.is_empty() { vec![first] } else { all }
}

/// The sheet with what reaches over its edge.
fn rooms_and_sheet(sheet: &Sheet, scale: f64) -> Area {
    let whole = Rect { x: 0., y: 0., width: sheet.plan.width, height: sheet.plan.height };
    let (mut x, mut y, mut right, mut foot) = (0f64, 0f64, whole.width, whole.height);
    for b in sheet.rooms.iter().map(|r| r.bounds) {
        (x, y) = (x.min(b.x), y.min(b.y));
        (right, foot) = (right.max(b.x + b.width), foot.max(b.y + b.height));
    }
    [x * scale, y * scale, (right - x) * scale, (foot - y) * scale]
}

/// Places for a name some way from its thing, the nearest first, each with the line to it.
fn away([x, y, w, h]: Area, wide: f64) -> impl Iterator<Item = (Area, (Point, Point))> {
    let high = Words::Thing.height();
    let middle = Point { x: x + w / 2., y: y + h / 2. };
    [7., 14., 24., 36., 50., 68., 90.].into_iter().flat_map(move |far| {
        (0..24).map(move |n| {
            // To the right and down first, then further round.
            let turn = f64::from(if n % 2 == 0 { n / 2 } else { -(n + 1) / 2 }) * 15. + 45.;
            let (sin, cos) = turn.to_radians().sin_cos();
            // Straight over or under it the words are in the middle, else they begin or end there.
            let to = Point { x: middle.x + cos * (w / 2. + far), y: middle.y + sin * (h / 2. + far) };
            let from = Point { x: middle.x + cos * w * 0.46, y: middle.y + sin * h * 0.46 };
            let area = if sin.abs() > 0.3 {
                let top = if sin > 0. { to.y } else { to.y - high };
                [to.x - wide * (0.5 - cos * 0.5), top, wide, high]
            } else {
                let left = if cos > 0. { to.x + 1. } else { to.x - wide - 1. };
                [left, to.y - high * (0.5 - sin * 0.5), wide, high]
            };
            // It ends a little before the words.
            let to = Point { x: to.x - cos * 2., y: to.y - sin * 2. };
            (area, (from, to))
        })
    })
}

/// Racks that stand side by side, none of them chosen.
fn rows(sheet: &Sheet, crowd: &Crowd, view: &View, things: &[Drawn]) -> Vec<Vec<usize>> {
    let area = |i: usize| around(sheet, i, things[i], view.scale);
    let room = |i: usize| crowd.inside.get(i).copied().flatten();
    let mut racks: Vec<usize> = (0..things.len())
        .filter(|i| matches!(things[*i], Drawn::Rack(..)) && !view.chosen.contains(&sheet.spots[*i].id))
        .collect();
    racks.sort_by(|a, b| sheet.spots[*a].x.total_cmp(&sheet.spots[*b].x));
    let mut rows: Vec<Vec<usize>> = Vec::new();
    for i in racks {
        let own = area(i);
        let beside = rows.iter_mut().find(|row| {
            let last = row.last().map_or([f64::MAX; 4], |j| area(*j));
            let gap = own[0] - last[0] - last[2];
            let level = (own[1] + own[3] / 2. - last[1] - last[3] / 2.).abs();
            row.last().is_some_and(|j| room(*j) == room(i)) && level < own[3] * 0.4 && gap < own[2] * 2.
        });
        match beside {
            Some(row) => row.push(i),
            None => rows.push(vec![i]),
        }
    }
    rows.retain(|row| row.len() > 1);
    rows
}

/// What racks in a row are called together, from the most to the least that it says.
fn together(names: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    if names.len() <= 3 {
        out.push(names.join(", "));
    }
    let split = |name: &str| {
        let at = name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        Some((name[..at].to_owned(), name[at..].parse::<u32>().ok()?))
    };
    let numbers: Option<Vec<(String, u32)>> = names.iter().map(|n| split(n)).collect();
    if let Some(all) = numbers
        && all.windows(2).all(|w| w[0].0 == w[1].0 && w[1].1 == w[0].1 + 1)
        && let (Some(first), Some(last)) = (names.first(), all.last())
    {
        out.push(format!("{first} to {}", last.1));
    }
    out.push(format!("{} racks", names.len()));
    out
}

/// The names of racks in a row: each under its own or each over it, and one for all of them
/// where there is no room for that.
fn row_names(
    doc: &Document,
    sheet: &Sheet,
    view: &View,
    things: &[Drawn],
    row: &[usize],
    taken: &Taken,
) -> Vec<Name> {
    let high = Words::Thing.height();
    let areas: Vec<Area> = row.iter().map(|i| around(sheet, *i, things[*i], view.scale)).collect();
    let top = areas.iter().map(|a| a[1]).fold(f64::MAX, f64::min);
    let foot = areas.iter().map(|a| a[1] + a[3]).fold(f64::MIN, f64::max);
    let good = |a: &Area| taken.is_free(*a) && taken.is_clear_of_walls(*a);
    let names: Vec<String> = row.iter().map(|i| placing::name(doc, &sheet.spots[*i].what)).collect();
    for y in [foot + 2., top - high - 2.] {
        let own: Vec<Name> = (row.iter().zip(&areas).zip(&names))
            .filter_map(|((i, a), name)| {
                let text = cut(name, WIDEST, Words::Thing, view.measure).filter(|t| t == name)?;
                let wide = (view.measure)(&text, Words::Thing);
                let area = [a[0] + (a[2] - wide) / 2., y, wide, high];
                Some(Name::new(*i, text, area))
            })
            .collect();
        let clear = own.windows(2).all(|w| w[0].area[0] + w[0].area[2] + 5. <= w[1].area[0]);
        if own.len() == row.len() && clear && own.iter().all(|n| good(&n.area)) {
            return own;
        }
    }
    let (left, right) = (areas[0][0], areas[areas.len() - 1][0] + areas[areas.len() - 1][2]);
    let mut said = together(&names);
    if view.paper {
        // "4 racks" names none of them.
        said.pop();
    }
    for text in said {
        let wide = (view.measure)(&text, Words::Thing);
        let (mid, middle) = (f64::midpoint(left, right) - wide / 2., f64::midpoint(top, foot) - high / 2.);
        let places =
            [(mid, foot + 2.), (mid, top - high - 2.), (right + 5., middle), (left - wide - 5., middle)];
        let place = places.map(|(x, y)| [x, y, wide, high]).into_iter().find(good);
        if let Some(area) = place {
            let with = row[1..].to_vec();
            return vec![Name { with, ..Name::new(row[0], text, area) }];
        }
    }
    Vec::new()
}

/// The names of things, each beside its own and on nothing else. One without a place is left
/// out until one comes closer.
fn names(
    doc: &Document,
    sheet: &Sheet,
    crowd: &Crowd,
    view: &View,
    things: &[Drawn],
    fronts: &[Vec<Area>],
    taken: &mut Taken,
) -> Vec<Name> {
    let mut order: Vec<usize> = (0..things.len()).collect();
    let is_chosen = |i: usize| view.chosen.contains(&sheet.spots[i].id);
    let is_rack = |i: usize| sheet.spots[i].what.kind == SpotKind::Rack;
    // Those with the most room round them come last, as they find a place anyway.
    order.sort_by(|a, b| {
        let near = |i: usize| crowd.near.get(i).copied().unwrap_or(0.);
        (!is_chosen(*a), !is_rack(*a))
            .cmp(&(!is_chosen(*b), !is_rack(*b)))
            .then(near(*b).total_cmp(&near(*a)))
    });
    // Better off everything that looks somewhere, and never on what its own thing looks at.
    let mut looked = Taken::default();
    fronts.iter().flatten().for_each(|a| looked.take(*a));
    let mut out: Vec<Name> = Vec::new();
    let mut done: HashSet<usize> = HashSet::new();
    let mut left: Vec<(usize, String)> = Vec::new();
    let room = |i: usize| crowd.inside.get(i).copied().flatten();
    // How many of a room could have a name, and how many have one.
    let counts =
        |i: usize| matches!(things[i], Drawn::Picture(_) | Drawn::Dot) && !is_rack(i) && !is_chosen(i);
    let shares = |out: &[Name]| {
        let mut count: HashMap<Option<usize>, (usize, usize)> = HashMap::new();
        (0..things.len()).filter(|i| counts(*i)).for_each(|i| count.entry(room(i)).or_default().0 += 1);
        let named = out.iter().filter(|n| counts(n.of));
        named.for_each(|n| count.entry(room(n.of)).or_default().1 += 1);
        count
    };
    let longest = if view.paper { WIDEST * 2.2 } else { WIDEST };
    // Off the sheet there may be no more paper.
    let sheet_area = rooms_and_sheet(sheet, view.scale);
    let within = |a: Area| {
        let [x, y, w, h] = sheet_area;
        a[0] >= x && a[1] >= y && a[0] + a[2] <= x + w && a[1] + a[3] <= y + h
    };
    let mut rows = Some(rows(sheet, crowd, view, things));
    for i in order {
        if !is_chosen(i) {
            // After what is chosen, and before anything else.
            for row in rows.take().into_iter().flatten() {
                let own = row_names(doc, sheet, view, things, &row, taken);
                if !own.is_empty() {
                    done.extend(row);
                    own.iter().for_each(|n| taken.take(n.area));
                    out.extend(own);
                }
            }
        }
        if done.contains(&i) || (things[i] == Drawn::Counted && !is_chosen(i)) {
            continue;
        }
        let name = placing::name(doc, &sheet.spots[i].what);
        let Some(text) = cut(&name, longest, Words::Thing, view.measure) else { continue };
        let wide = (view.measure)(&text, Words::Thing);
        let mut ways = ways(sheet, crowd, i, things[i], wide, view.scale);
        if view.paper {
            ways.retain(|a| within(*a));
        }
        let good = |a: &&Area| {
            taken.is_free(**a) && taken.is_clear_of_walls(**a) && fronts[i].iter().all(|f| !meet(*f, **a))
        };
        let unseen = |a: &&Area| looked.is_free(**a);
        let clear = ways.iter().filter(good).filter(unseen).find(|a| !view.is_on_print(**a));
        let found = clear.or_else(|| ways.iter().filter(good).find(unseen));
        let (area, over) = match found.or_else(|| ways.iter().find(good)) {
            Some(area) => (*area, false),
            // Of several that lie close, a name over another says nothing.
            None if is_chosen(i) && view.chosen.len() == 1 && !ways.is_empty() => (ways[0], true),
            None => {
                left.push((i, name));
                continue;
            }
        };
        taken.take(area);
        out.push(Name { over, ..Name::new(i, text, area) });
    }
    // One that has nothing beside it that is free gets its name a little away, with a line to it.
    // From afar there would be nothing but lines, so there most have to have a name already.
    let mut count = shares(&out);
    for (i, name) in left {
        let (all, named) = count.get(&room(i)).copied().unwrap_or_default();
        if !view.paper && all > 3 && named * 2 < all && !is_chosen(i) {
            continue;
        }
        for room in [longest, WIDEST] {
            let Some(text) = cut(&name, room, Words::Thing, view.measure) else { continue };
            let wide = (view.measure)(&text, Words::Thing);
            let own = around(sheet, i, things[i], view.scale);
            let mut found = None;
            for (strict, clear) in [(true, true), (true, false), (false, true), (false, false)] {
                let good = |(area, line): &(Area, (Point, Point))| {
                    within(*area)
                        && !(clear && view.is_on_print(*area))
                        && taken.is_free(*area)
                        && looked.is_free(*area)
                        && taken.is_clear_of_walls(*area)
                        && taken.is_open(*line, own)
                        && (!strict || taken.is_in_the_room(*line))
                };
                found = found.or_else(|| away(own, wide).find(good));
            }
            if let Some((area, line)) = found {
                taken.take(area);
                taken.take_line(line);
                out.push(Name { line: Some(line), ..Name::new(i, text, area) });
                break;
            }
        }
    }
    if view.paper {
        return out;
    }
    // Where most of a room cannot say their names, a few that do are only confusing.
    count = shares(&out);
    out.retain(|n| {
        let (all, named) = count.get(&room(n.of)).copied().unwrap_or_default();
        !counts(n.of) || all < 4 || named * 4 >= all * 3
    });
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::samples::{large, office};

    fn laid(doc: &Document, plan: &str, scale: f64, chosen: &[&str]) -> (Laid, Vec<Area>) {
        laid_for(doc, plan, scale, chosen, false)
    }

    fn laid_for(doc: &Document, plan: &str, scale: f64, chosen: &[&str], paper: bool) -> (Laid, Vec<Area>) {
        laid_over(doc, plan, scale, chosen, paper, None)
    }

    fn laid_over(
        doc: &Document,
        plan: &str,
        scale: f64,
        chosen: &[&str],
        paper: bool,
        printed: Option<Rect>,
    ) -> (Laid, Vec<Area>) {
        let sheet = Sheet::new(doc, &plan.into()).unwrap();
        let crowd = Crowd::new(doc, &sheet);
        let chosen: HashSet<Id> = chosen.iter().map(|id| Id::from(*id)).collect();
        let measure = |text: &str, words: Words| {
            text.chars().count() as f64 * if words == Words::Room { 7.2 } else { 6. }
        };
        let extent = |o: &RoomOutline| format!("{:.1} m²", o.area() / 1e4);
        let is_printed = |area| printed.is_some_and(|p: Rect| p.intersects(&area));
        let view = View {
            scale,
            chosen: &chosen,
            extent: &extent,
            measure: &measure,
            is_printed: &is_printed,
            paper,
        };
        let laid = lay(doc, &sheet, &crowd, &view);
        let things = laid.things.iter().enumerate().filter(|(_, d)| **d != Drawn::Counted);
        let things = things.map(|(i, d)| around(&sheet, i, *d, scale)).collect();
        (laid, things)
    }

    #[test]
    fn nothing_lies_on_anything_at_any_size() {
        for (doc, plan) in [(office(), "plan"), (large(), "plan-1")] {
            for step in 0..60 {
                let scale = 0.02 * 1.1f64.powi(step);
                let (laid, things) = laid(&doc, plan, scale, &[]);
                let words: Vec<Area> = laid.rooms.iter().chain(&laid.names).map(|n| n.area).collect();
                for (i, a) in words.iter().enumerate() {
                    assert!(words[..i].iter().all(|b| !meet(*a, *b)), "names at {scale}: {laid:?}");
                    assert!(things.iter().all(|b| !meet(*a, *b)), "a name on a thing at {scale}");
                    assert!(laid.groups.iter().all(|g| !meet(*a, g.area)), "a name on a number at {scale}");
                }
                for (i, a) in things.iter().enumerate() {
                    let shrunk = [a[0] + 0.5, a[1] + 0.5, a[2] - 1., a[3] - 1.];
                    let on = things[..i].iter().filter(|b| meet(shrunk, **b)).count();
                    assert!(on < 3, "{on} on each other at {scale}");
                }
            }
        }
    }

    #[test]
    fn names_keep_off_what_is_printed_while_there_is_room() {
        let doc = office();
        let own = |a: Area| Rect { x: a[0], y: a[1], width: a[2], height: a[3] };
        let (before, _) = laid(&doc, "plan", 1., &[]);
        let desk = |laid: &Laid| laid.names.iter().find(|n| n.text == "Desk 3").unwrap().area;
        for was in [before.rooms[0].area, desk(&before)].map(own) {
            let (after, _) = laid_over(&doc, "plan", 1., &[], false, Some(was));
            let all = || after.rooms.iter().chain(&after.names);
            assert!(all().all(|n| !own(n.area).intersects(&was)), "{was:?}: {after:?}");
            assert_eq!(after.names.len(), before.names.len());
        }
        // Where all of it is printed on, as on a photo, they stay where they are best.
        let whole = Rect { x: 0., y: 0., width: 1e5, height: 1e5 };
        assert_eq!(laid_over(&doc, "plan", 1., &[], false, Some(whole)).0, before);
    }

    #[test]
    fn rooms_are_named_at_their_top_left_and_step_aside_for_what_stands_there() {
        let doc = office();
        let (laid, _) = laid(&doc, "plan", 0.6, &[]);
        let sheet = Sheet::new(&doc, &"plan".into()).unwrap();
        let named = |room: &str| {
            let own =
                laid.rooms.iter().find(|n| n.text == room).unwrap_or_else(|| panic!("{room}: {laid:?}"));
            let b = sheet.rooms[own.of].bounds;
            (own.after.clone(), (own.area[0] - b.x * 0.6).round(), (own.area[1] - b.y * 0.6).round())
        };
        assert_eq!(named("Kitchen"), ("25.0 m²".into(), 8., 6.));
        assert_eq!(named("Server room"), ("26.0 m²".into(), 8., 6.));
        // A camera is in that corner.
        assert_ne!((named("Reception").1, named("Reception").2), (8., 6.));
        assert_eq!(laid.rooms.len(), 5);
        assert!(laid.groups.is_empty());
    }

    #[test]
    fn a_rack_is_as_large_as_it_is_and_a_device_as_can_be_seen() {
        let doc = office();
        for (scale, side) in [(0.2, 22.), (0.5, 35.), (1., 44.), (4., 44.)] {
            let (laid, _) = laid(&doc, "plan", scale, &[]);
            let sheet = Sheet::new(&doc, &"plan".into()).unwrap();
            let of =
                |id: &str| laid.things[sheet.spots.iter().position(|s| s.what.id.as_str() == id).unwrap()];
            assert_eq!(of("printer"), Drawn::Picture(side), "{scale}");
            let Drawn::Rack(wide, deep) = of("rack-1") else { panic!("{:?}", of("rack-1")) };
            assert!((wide - 60. * scale).abs() < 0.5 && (deep - 100. * scale).abs() < 1e-6, "{wide} {deep}");
        }
        // Without a scale nobody knows, so a rack is as large as anything.
        let mut doc = office();
        doc.floor_plans.update("plan", |p| p.metres_per_unit = None);
        assert!(footprint(&doc, doc.floor_plans.at(0).unwrap(), &SpotThing::rack("rack-1".into())).is_none());
        let (laid, _) = laid(&doc, "plan", 0.5, &[]);
        assert!(
            laid.things
                .iter()
                .any(|d| matches!(d, Drawn::Rack(_, deep) if *deep == 44. * 0.5 / 0.5 || *deep > 20.))
        );
    }

    #[test]
    fn from_afar_things_are_counted_and_what_is_chosen_still_shows() {
        let doc = large();
        let id = doc.spots.iter().find(|s| s.what.id.as_str() == "device-1-7").unwrap().id.clone();
        let (far, _) = laid(&doc, "plan-1", 0.05, &[]);
        assert!(far.things.iter().all(|d| *d == Drawn::Counted));
        let sum: usize = far.groups.iter().map(|g| g.spots.len()).sum();
        assert_eq!((sum, far.groups.len(), far.names.len()), (400, 60, 0));
        let (nearer, _) = laid(&doc, "plan-1", 0.2, &[id.as_str()]);
        let at = Sheet::new(&doc, &"plan-1".into()).unwrap().spots.iter().position(|s| s.id == id).unwrap();
        assert!(nearer.names.iter().any(|n| n.of == at), "the chosen one says its name");
        assert!(nearer.names.len() < 100, "{}", nearer.names.len());
        let (near, _) = laid(&doc, "plan-1", 0.6, &[]);
        assert!(near.groups.is_empty() && near.names.len() > 300, "{}", near.names.len());
    }

    #[test]
    fn what_is_alike_in_the_names_of_rooms_goes_from_all_of_them_or_from_none() {
        assert_eq!(beginnings(&["Room 1.01", "Room 1.02", "Kitchen"]), [5, 5, 0]);
        assert_eq!(beginnings(&["Office north 1", "Office north 2"]), [13, 13]);
        assert_eq!(beginnings(&["Room Bergen", "Room Oslo", "Room Riga"]), [5, 5, 5]);
        for apart in [["Meeting room", "Meeting point"], ["Room 1", "Room 1"], ["Room", "Room 2"], ["", "A"]]
        {
            assert_eq!(beginnings(&apart), [0, 0], "{apart:?}");
        }
        let mut seen = HashSet::new();
        for step in 0..40 {
            let scale = 0.05 * 1.08f64.powi(step);
            let (laid, _) = laid(&large(), "plan-1", scale, &[]);
            let shown: HashSet<&str> = laid.rooms.iter().map(|n| n.text.as_str()).collect();
            assert_eq!(shown.len(), laid.rooms.len(), "{scale}: two rooms are called the same");
            assert!(shown.iter().all(|n| !n.contains('\u{2026}')), "{scale}: {shown:?}");
            let long = shown.iter().filter(|n| n.starts_with("Room ")).count();
            assert!(long == 0 || long == shown.len(), "{scale}: {shown:?}");
            seen.insert((long > 0, !shown.is_empty()));
        }
        assert!(seen.contains(&(false, true)) && seen.contains(&(true, true)), "both are seen: {seen:?}");
    }

    #[test]
    fn racks_in_a_row_are_named_alike_or_together() {
        assert_eq!(together(&["Rack 1".into(), "Rack 2".into()])[0], "Rack 1, Rack 2");
        let many: Vec<String> = (3..11).map(|n| format!("Rack {n}")).collect();
        assert_eq!(together(&many), ["Rack 3 to 10", "8 racks"]);
        assert_eq!(together(&["A".into(), "B2".into(), "C".into(), "D".into()]), ["4 racks"]);
        for scale in [0.16, 0.2, 0.3, 0.4, 0.6, 1.] {
            let doc = office();
            let (laid, _) = laid(&doc, "plan", scale, &[]);
            let sheet = Sheet::new(&doc, &"plan".into()).unwrap();
            let rack = |i: usize| sheet.spots[i].what.kind == SpotKind::Rack;
            let own: Vec<&Name> = laid.names.iter().filter(|n| rack(n.of)).collect();
            let named: usize = own.iter().map(|n| 1 + n.with.len()).sum();
            assert_eq!(named, 2, "{scale}: {own:?}");
            assert!(own.iter().all(|n| n.area[1] == own[0].area[1]), "{scale}: {own:?}");
        }
    }

    #[test]
    fn a_name_is_never_on_what_its_own_thing_looks_at() {
        let mut doc = office();
        let id = doc.spots.iter().find(|s| s.what.id.as_str() == "camera").unwrap().id.clone();
        let mut named = 0;
        for turn in (0..360).step_by(15) {
            doc.spots.update(id.as_str(), |s| (s.x, s.y, s.turn) = (400., 1000., Some(f64::from(turn))));
            for scale in [0.6, 0.9, 1.2] {
                let sheet = Sheet::new(&doc, &"plan".into()).unwrap();
                let at = sheet.spots.iter().position(|s| s.id == id).unwrap();
                let (laid, _) = laid(&doc, "plan", scale, &[]);
                let Some(name) = laid.names.iter().find(|n| n.of == at) else { continue };
                named += 1;
                let front = front_areas(&doc, &sheet, at, laid.things[at], scale);
                assert!(!front.is_empty() && front.iter().all(|f| !meet(*f, name.area)), "{turn} {scale}");
            }
        }
        assert!(named > 60, "{named} of 72");
    }

    #[test]
    fn numbers_are_put_in_words() {
        let mut doc = office();
        for i in 0..14 {
            let device = nexmap_model::Device::new(nexmap_model::DeviceType::Camera, 0., 0., "l".into());
            doc.devices.insert(nexmap_model::Device { id: format!("c{i}").into(), ..device });
            let at = Point { x: 1600. + f64::from(i) * 8., y: 900. };
            crate::placing::put(&mut doc, &"plan".into(), &SpotThing::device(format!("c{i}").into()), at)
                .unwrap();
        }
        let (laid, _) = laid(&doc, "plan", 0.5, &[]);
        assert_eq!(laid.groups.iter().map(|g| g.text.as_str()).collect::<Vec<_>>(), ["14 cameras"]);
        assert_eq!(
            (several("switch"), several("battery"), several("gateway")),
            ("switches".into(), "batteries".into(), "gateways".into())
        );
        let measure = |t: &str, _: Words| t.chars().count() as f64;
        assert_eq!(cut("Meeting room", 7., Words::Room, &measure).as_deref(), Some("Meetin…"));
        assert_eq!(cut("Meeting room", 3., Words::Room, &measure), None);
    }
}
