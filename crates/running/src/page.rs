//! Shapes on the page: what every prop, machine and guest is drawn with.

use nexmap_art::{
    LedKind, Line, Material, Pt, Rgb, Theme,
    solid::{Builder, V3, project},
};
use nexmap_rack::faceplate::Material as PlateOf;

/// What something is coloured as. The theme decides the colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tone {
    /// The material of a device model.
    Art(Material),
    /// The material of a faceplate in a rack.
    Plate(PlateOf),
    /// Parts of the building. They stay behind the gear.
    Floor,
    Wall,
    /// The cut through a wall.
    Cut,
    Grass,
    Road,
    Earth,
    /// Soft things: cushions, rugs, clothes.
    Cloth,
    Fur,
    /// The face and hands of a person.
    Skin,
    Hair,
    /// Fixed colours, such as those of a cable.
    Own(Rgb),
    Live,
    Good,
    Warning,
    Bad,
    Page,
    Ink,
    Muted,
    /// Light that falls from a lamp or a screen.
    Glow,
}

impl Tone {
    /// Two figures that tell it from every other.
    pub(crate) fn code(self) -> (u32, u32) {
        match self {
            Self::Art(m) => (0, m as u32),
            Self::Plate(m) => (1, m as u32),
            Self::Own([r, g, b]) => (2, u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)),
            Self::Floor => (3, 0),
            Self::Wall => (4, 0),
            Self::Cut => (5, 0),
            Self::Grass => (6, 0),
            Self::Road => (7, 0),
            Self::Earth => (8, 0),
            Self::Cloth => (9, 0),
            Self::Fur => (10, 0),
            Self::Skin => (11, 0),
            Self::Hair => (12, 0),
            Self::Live => (13, 0),
            Self::Good => (14, 0),
            Self::Warning => (15, 0),
            Self::Bad => (16, 0),
            Self::Page => (17, 0),
            Self::Ink => (18, 0),
            Self::Muted => (19, 0),
            Self::Glow => (20, 0),
        }
    }

    /// Whether it is the colour of something that works.
    fn is_alive(self) -> bool {
        matches!(self, Self::Live | Self::Good | Self::Art(Material::Accent | Material::Led))
    }
}

/// How strong an outline is, from the building up to the guests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Edge {
    #[default]
    None,
    Faint,
    Fine,
    Hair,
}

/// What a shape does when its machine stops.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Part {
    #[default]
    Still,
    /// A light, with its place along the device.
    Lamp(LedKind, u16),
    /// What a screen shows. It goes away in the dark.
    Picture,
}

/// One flat, closed shape in the measure of the page: a centimetre is one unit.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub points: Vec<Pt>,
    pub tone: Tone,
    /// Lighter above zero, darker below.
    pub shade: f32,
    pub opacity: f32,
    pub fill: bool,
    pub edge: Edge,
    pub part: Part,
    /// Whose it is, so that it goes dark with it. [`NOBODY`] for the building.
    pub owner: u16,
}

/// The owner of what never goes out.
pub const NOBODY: u16 = u16::MAX;

impl Shape {
    pub fn new(points: Vec<Pt>, tone: Tone) -> Self {
        Self {
            points,
            tone,
            shade: 0.,
            opacity: 1.,
            fill: true,
            edge: Edge::None,
            part: Part::Still,
            owner: NOBODY,
        }
    }

    pub fn shade(self, shade: f32) -> Self {
        Self { shade, ..self }
    }

    pub fn edge(self, edge: Edge) -> Self {
        Self { edge, ..self }
    }

    pub fn clear(self, opacity: f32) -> Self {
        Self { opacity, ..self }
    }

    pub fn part(self, part: Part) -> Self {
        Self { part, ..self }
    }

    /// Only its outline.
    pub fn hollow(self) -> Self {
        Self { fill: false, ..self }
    }

    pub fn bounds(&self) -> [f32; 4] {
        self.points.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| {
            [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]
        })
    }
}

/// Which drawing something belongs to, for the strength of its lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voice {
    /// The building and its furniture.
    Quiet,
    /// Gear, people and guests.
    Clear,
}

/// Something in its place, drawn as one and sorted as one.
#[derive(Clone, Debug, Default)]
pub struct Solid {
    pub shapes: Vec<Shape>,
    /// The box round it, in the room.
    pub lo: V3,
    pub hi: V3,
}

impl Solid {
    /// Draws something in centimetres.
    pub fn made(voice: Voice, tone: Option<Tone>, draw: impl FnOnce(&mut Builder)) -> Self {
        let mut b = Builder::new(nexmap_art::Detail::High);
        draw(&mut b);
        Self::of(b.drawn(), [0.; 3], 1., voice, tone)
    }

    /// Puts a drawing in the room, `scale` centimetres to its unit. `tone` replaces the
    /// casing, for things that are not made of metal.
    pub fn of(drawn: nexmap_art::solid::Drawn, at: V3, scale: f32, voice: Voice, tone: Option<Tone>) -> Self {
        let from = project(at);
        let place = |v: V3| std::array::from_fn(|i| v[i] * scale + at[i]);
        let mut shapes: Vec<Shape> = Vec::with_capacity(drawn.polys.len());
        for poly in drawn.polys {
            let light = match poly.material {
                Material::BodyTop => 1. + poly.shade,
                Material::Body => 0.62 + poly.shade,
                Material::BodySide => 0.2 + poly.shade,
                _ => poly.shade,
            };
            let casing = matches!(poly.material, Material::Body | Material::BodyTop | Material::BodySide);
            let (tone, shade) = match tone {
                Some(tone) if casing => (tone, light),
                _ => (Tone::Art(poly.material), poly.shade),
            };
            let edge = match (poly.line, voice) {
                (Line::None, _) => Edge::None,
                (Line::Fine, Voice::Quiet) => Edge::Faint,
                (Line::Fine, _) | (Line::Hair, Voice::Quiet) => Edge::Fine,
                (Line::Hair, _) => Edge::Hair,
            };
            shapes.push(Shape {
                points: poly.points.iter().map(|p| [0, 1].map(|i| p[i] * scale + from[i])).collect(),
                tone,
                shade,
                opacity: poly.opacity,
                fill: poly.fill,
                edge,
                part: Part::Still,
                owner: NOBODY,
            });
        }
        for (i, (kind, at)) in drawn.leds.iter().enumerate() {
            if let Some(shape) = shapes.get_mut(*at) {
                shape.part = Part::Lamp(*kind, i as u16);
            }
        }
        Self { shapes, lo: place(drawn.lo), hi: place(drawn.hi) }
    }

    /// The parts that lie on a screen go away with its picture.
    pub fn with_screen(mut self) -> Self {
        let glass: Vec<[f32; 4]> = self
            .shapes
            .iter()
            .filter(|s| s.tone == Tone::Art(Material::Glass) && s.fill)
            .map(Shape::bounds)
            .collect();
        for shape in &mut self.shapes {
            let b = shape.bounds();
            let within = |g: &[f32; 4]| {
                b[0] >= g[0] - 0.1 && b[1] >= g[1] - 0.1 && b[2] <= g[2] + 0.1 && b[3] <= g[3] + 0.1
            };
            let on = glass.iter().any(within);
            // So is anything else that lies on the glass.
            let patch = matches!(shape.tone, Tone::Art(m) if m != Material::Port)
                && glass.iter().any(|g| within(g) && (g[2] - g[0]) > (b[2] - b[0]) * 1.2);
            let lit = matches!(shape.tone, Tone::Art(Material::Accent | Material::Print | Material::Metal));
            if on && (lit || patch) && shape.part == Part::Still {
                shape.part = Part::Picture;
            }
        }
        self
    }

    pub fn owned(mut self, owner: u16) -> Self {
        self.shapes.iter_mut().for_each(|s| s.owner = owner);
        self
    }

    /// Several things that stand together.
    pub fn joined(parts: impl IntoIterator<Item = Self>) -> Self {
        let mut all = Self { shapes: Vec::new(), lo: [f32::MAX; 3], hi: [f32::MIN; 3] };
        for part in parts {
            for i in 0..3 {
                all.lo[i] = all.lo[i].min(part.lo[i]);
                all.hi[i] = all.hi[i].max(part.hi[i]);
            }
            all.shapes.extend(part.shapes);
        }
        all
    }

    pub fn moved(mut self, by: V3) -> Self {
        let on = project(by);
        for shape in &mut self.shapes {
            shape.points.iter_mut().for_each(|p| *p = [p[0] + on[0], p[1] + on[1]]);
        }
        for i in 0..3 {
            self.lo[i] += by[i];
            self.hi[i] += by[i];
        }
        self
    }
}

/// A closed curve through points. A point named twice in a row is a corner.
pub fn smooth(points: &[Pt]) -> Vec<Pt> {
    spline(points, true)
}

/// An open curve through points.
pub fn through(points: &[Pt]) -> Vec<Pt> {
    spline(points, false)
}

fn spline(points: &[Pt], closed: bool) -> Vec<Pt> {
    const STEPS: usize = 7;
    let n = points.len();
    if n < 3 {
        return points.to_vec();
    }
    let at = |i: isize| -> Pt {
        if closed {
            points[i.rem_euclid(n as isize) as usize]
        } else {
            points[i.clamp(0, n as isize - 1) as usize]
        }
    };
    let mut out = Vec::with_capacity(n * STEPS);
    let spans = if closed { n } else { n - 1 };
    for i in 0..spans as isize {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        if b == c {
            continue;
        }
        let far = |p: Pt, q: Pt| (p[0] - q[0]).hypot(p[1] - q[1]).sqrt().max(1e-3);
        let (ab, bc, cd) = (far(a, b), far(b, c), far(c, d));
        // Centripetal, so that close points do not make loops.
        let lean = |k: usize| {
            let into =
                if a == b { 0. } else { (b[k] - a[k]) / ab - (c[k] - a[k]) / (ab + bc) + (c[k] - b[k]) / bc };
            let from =
                if c == d { 0. } else { (c[k] - b[k]) / bc - (d[k] - b[k]) / (bc + cd) + (d[k] - c[k]) / cd };
            (into * bc, from * bc)
        };
        for s in 0..STEPS {
            let t = s as f32 / STEPS as f32;
            let (t2, t3) = (t * t, t * t * t);
            out.push([0, 1].map(|k| {
                let (m0, m1) = lean(k);
                (2. * t3 - 3. * t2 + 1.) * b[k]
                    + (t3 - 2. * t2 + t) * m0
                    + (3. * t2 - 2. * t3) * c[k]
                    + (t3 - t2) * m1
            }));
        }
    }
    if !closed {
        out.push(points[n - 1]);
    }
    out
}

/// Points that make a round end.
const CAP: usize = 8;

/// A line with a width of its own at each point, as a closed shape with round ends.
pub fn stroke(points: &[Pt], width: impl Fn(f32) -> f32) -> Vec<Pt> {
    let n = points.len();
    if n < 2 {
        return Vec::new();
    }
    let long: f32 = points.windows(2).map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1])).sum();
    let (mut left, mut right) = (Vec::with_capacity(n * 2 + 8), Vec::with_capacity(n));
    let mut run = 0.;
    let mut ends = [([0.; 2], 0., 0.); 2];
    for i in 0..n {
        let (a, b) = (points[i.saturating_sub(1)], points[(i + 1).min(n - 1)]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dy).max(1e-4);
        if i > 0 {
            run += (points[i][0] - points[i - 1][0]).hypot(points[i][1] - points[i - 1][1]);
        }
        let half = width(run / long.max(1e-4)) / 2.;
        let p = points[i];
        left.push([p[0] - dy / len * half, p[1] + dx / len * half]);
        right.push([p[0] + dy / len * half, p[1] - dx / len * half]);
        if i == 0 {
            ends[0] = (p, dy.atan2(dx), half);
        }
        if i == n - 1 {
            ends[1] = (p, dy.atan2(dx), half);
        }
    }
    let cap = |(p, turn, half): (Pt, f32, f32), out: &mut Vec<Pt>, forward: bool| {
        for k in 1..=CAP {
            let a = turn + if forward { std::f32::consts::FRAC_PI_2 } else { -std::f32::consts::FRAC_PI_2 }
                - std::f32::consts::PI * k as f32 / (CAP + 1) as f32;
            out.push([p[0] + a.cos() * half, p[1] + a.sin() * half]);
        }
    };
    cap(ends[1], &mut left, true);
    right.reverse();
    left.extend(right);
    cap(ends[0], &mut left, false);
    left
}

/// The same with flat ends, for a band that goes round something.
pub fn ribbon(points: &[Pt], width: impl Fn(f32) -> f32) -> Vec<Pt> {
    let mut whole = stroke(points, width);
    let n = points.len();
    // The round ends are the points after each side.
    if whole.len() == (n + CAP) * 2 {
        whole.truncate(n * 2 + CAP);
        whole.drain(n..n + CAP);
    }
    whole
}

/// The same as [`stroke`] for something that bends sharply, such as an arm. What would fold
/// over itself in the bend is left out, so that its outline is clean.
pub fn limb(points: &[Pt], width: impl Fn(f32) -> f32) -> Vec<Pt> {
    let whole = stroke(points, &width);
    let long: f32 = points.windows(2).map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1])).sum();
    let inside = |p: &Pt| {
        let mut run = 0.;
        points.windows(2).any(|pair| {
            let (a, b) = (pair[0], pair[1]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let own = dx.hypot(dy).max(1e-4);
            let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (own * own)).clamp(0., 1.);
            let far = (p[0] - a[0] - dx * t).hypot(p[1] - a[1] - dy * t);
            let half = width((run + own * t) / long.max(1e-4)) / 2.;
            run += own;
            far < half * 0.93
        })
    };
    whole.into_iter().filter(|p| !inside(p)).collect()
}

/// An oval, turned by `turn`.
pub fn oval(c: Pt, rx: f32, ry: f32, turn: f32) -> Vec<Pt> {
    let (s, k) = turn.sin_cos();
    (0..28)
        .map(|i| {
            let a = i as f32 / 28. * std::f32::consts::TAU;
            let (x, y) = (a.cos() * rx, a.sin() * ry);
            [c[0] + x * k - y * s, c[1] + x * s + y * k]
        })
        .collect()
}

// ---- colours ----------------------------------------------------------------

fn towards(from: Rgb, to: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| {
        let (a, b) = (f32::from(from[i]), f32::from(to[i]));
        (a + (b - a) * t.clamp(0., 1.)).round() as u8
    })
}

fn ramp(stops: [u8; 3], light: f32) -> Rgb {
    let (dark, mid, lit) = (stops[0], stops[1], stops[2]);
    let l = light.clamp(0., 1.) * 2.;
    let mix = |a: u8, b: u8, t: f32| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
    [if l < 1. { mix(dark, mid, l) } else { mix(mid, lit, l - 1.) }; 3]
}

/// The colour of a tone. For most, `shade` is how much light falls on it, from 0 to 1.
pub fn colour(tone: Tone, shade: f32, theme: Theme) -> Rgb {
    let dark = theme == Theme::Dark;
    let pick = |light: Rgb, on_dark: Rgb| if dark { on_dark } else { light };
    let grey = |light: [u8; 3], on_dark: [u8; 3]| ramp(if dark { on_dark } else { light }, shade);
    match tone {
        Tone::Art(material) => theme.fill(material, shade),
        Tone::Plate(material) => plate(material, dark),
        Tone::Floor => grey([226, 246, 253], [18, 27, 36]),
        Tone::Wall => grey([226, 238, 250], [20, 30, 44]),
        Tone::Cut => pick([206, 206, 208], [62, 62, 65]),
        Tone::Grass => grey([224, 236, 243], [15, 23, 30]),
        Tone::Road => grey([204, 226, 234], [13, 20, 27]),
        Tone::Earth => grey([198, 212, 224], [15, 22, 31]),
        Tone::Cloth => grey([194, 220, 244], [30, 50, 76]),
        Tone::Fur => grey([172, 212, 249], [58, 92, 128]),
        Tone::Skin => grey([222, 242, 255], [120, 168, 206]),
        Tone::Hair => grey([28, 52, 84], [22, 34, 50]),
        Tone::Own(own) => towards(own, if shade < 0. { [0; 3] } else { [255; 3] }, shade.abs()),
        Tone::Live => towards(theme.accent(), [255; 3], shade),
        Tone::Good => pick([5, 150, 105], [52, 211, 153]),
        Tone::Warning => pick([180, 83, 9], [251, 191, 36]),
        Tone::Bad => pick([225, 29, 72], [255, 92, 122]),
        Tone::Page => theme.page(),
        Tone::Ink => theme.ink(),
        Tone::Muted => pick([98, 102, 109], [162, 166, 173]),
        Tone::Glow => pick([255, 255, 255], [214, 226, 255]),
    }
}

/// How light it is where something is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mood {
    /// How far the thing itself works, from 0 to 1.
    pub level: f32,
    /// How dark the house is, from 0 to 1.
    pub night: f32,
}

impl Mood {
    pub const DAY: Self = Self { level: 1., night: 0. };

    fn over(self, colour: Rgb, theme: Theme) -> Rgb {
        let dark = theme == Theme::Dark;
        let off = if dark { [12, 12, 13] } else { [206, 207, 211] };
        let colour = towards(colour, off, (1. - self.level) * if dark { 0.42 } else { 0.55 });
        let night = if dark { [5, 6, 10] } else { [118, 124, 140] };
        towards(colour, night, self.night * if dark { 0.5 } else { 0.42 })
    }
}

/// The colour of a tone as it is at the moment.
pub fn lit(tone: Tone, shade: f32, mood: Mood, theme: Theme) -> Rgb {
    let own = colour(tone, shade, theme);
    if tone.is_alive() {
        // A light that is out is still there.
        let out = if theme == Theme::Dark { [64, 64, 66] } else { [186, 187, 191] };
        return towards(out, own, mood.level);
    }
    mood.over(own, theme)
}

/// The colour of an outline as it is at the moment.
pub fn lit_edge(edge: Edge, mood: Mood, theme: Theme) -> Option<Rgb> {
    let own = edge_colour(edge, theme)?;
    let out = if theme == Theme::Dark { [92; 3] } else { [150; 3] };
    let own = if edge == Edge::Hair { towards(own, out, 1. - mood.level) } else { own };
    let night = if theme == Theme::Dark { [10; 3] } else { [70, 74, 86] };
    Some(towards(own, night, mood.night * 0.3))
}

pub fn edge_colour(edge: Edge, theme: Theme) -> Option<Rgb> {
    let dark = theme == Theme::Dark;
    match edge {
        Edge::None => None,
        Edge::Faint => Some(if dark { [52; 3] } else { [208, 208, 210] }),
        Edge::Fine => Some(if dark { [76; 3] } else { [160; 3] }),
        Edge::Hair => theme.line(Line::Hair),
    }
}

/// The colours the racks are drawn in. The app has the same table, and a test keeps them alike.
pub fn plate(material: PlateOf, dark: bool) -> Rgb {
    use PlateOf::*;
    let (light, on_dark): (u32, u32) = match material {
        PlateOf::Plate => (0xf8f8f8, 0x2f2f2f),
        Steel => (0xe9e9e9, 0x3d3d3d),
        BackPlate => (0xececec, 0x282828),
        Ear => (0xdadada, 0x222222),
        Screw => (0xa9a9a9, 0x565656),
        Recess => (0x2e2e2e, 0x080808),
        Vent => (0xc4c4c4, 0x161616),
        Fan => (0xd2d2d2, 0x363636),
        FanHub => (0x9c9c9c, 0x565656),
        DriveBay => (0xe6e6e6, 0x202020),
        Latch => (0x8c8c8c, 0x666666),
        Module => (0xe2e2e2, 0x3a3a3a),
        Handle => (0x8f8f8f, 0x666666),
        Screen => (0x1d1d1d, 0x04080f),
        ScreenInk => (0x8fb4ff, 0x4d8dff),
        Button => (0x9a9a9a, 0x5a5a5a),
        Accent => (0x3a3a3a, 0xb4b4b4),
        Bristle => (0xb8b8b8, 0x111111),
        Plastic => (0xd6d6d6, 0x1d1d1d),
        Jack => (0xbdbdbd, 0x484848),
        Cage => (0x9d9d9d, 0x6b6b6b),
        Coupler => (0x86aeab, 0x3f6f6c),
        Outlet => (0xcfcfcf, 0x3a3a3a),
        Contact => (0xd8d8d8, 0x8a8a8a),
        PortBlock => (0x4a4a4a, 0x0d0d0d),
    };
    let c = if dark { on_dark } else { light };
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}
