//! Those who get in the way of the network, drawn with the same care as the gear.

use nexmap_art::{
    LedKind, Line, Material, Pt,
    solid::{Axis, Builder, Face, Skin, V3, project, round_rect},
};

use crate::page::{Edge, Shape, Solid, Tone, Voice, ribbon, smooth, stroke, through};

/// Turns a drawing about a point.
fn turned(points: &[Pt], about: Pt, by: f32) -> Vec<Pt> {
    let (s, k) = by.sin_cos();
    let turn = |p: &Pt| {
        let (x, y) = (p[0] - about[0], p[1] - about[1]);
        [about[0] + x * k - y * s, about[1] + x * s + y * k]
    };
    points.iter().map(turn).collect()
}

/// A cat asleep on a power strip that runs from the upper left to the lower right.
/// `breath` and `tail` go from -1 to 1; with both at zero it lies still.
pub fn cat(breath: f32, tail: f32) -> Vec<Shape> {
    const LINE: Edge = Edge::Hair;
    let fur = |points: Vec<Pt>, light: f32| Shape::new(points, Tone::Fur).shade(light);
    // Breathing lifts the back and leaves the paws where they are.
    let up = |p: &Pt| -> Pt {
        let near = 1. - ((p[0] - 56.) / 56.).powi(2).min(1.);
        let high = ((88. - p[1]) / 60.).clamp(0., 1.);
        [p[0], p[1] - breath * 1.4 * near * high]
    };
    let lift = |points: &[Pt]| -> Vec<Pt> { points.iter().map(up).collect() };
    // A stripe is a brush stroke, thin at both ends, that follows the round of the body.
    let stripe = |points: &[Pt], wide: f32| -> Vec<Pt> {
        stroke(&through(points), |t| wide * (0.35 + 0.65 * (t * 2.6 + 0.25).sin().max(0.)) * (1. - t * 0.5))
    };
    // Toes: short lines that start at the edge of the paw.
    let toe = |a: Pt, b: Pt| Shape::new(stroke(&[a, b], |_| 0.9), Tone::Fur).shade(0.);
    const STRIPE: f32 = 0.36;
    let mut out = Vec::new();

    // The tail hangs off the far end and lies on the floor.
    let t = tail * 4.;
    let spine = through(&[
        [20., 50.],
        [6., 53.],
        [-5., 64.],
        [-10., 80.],
        [-4., 93.],
        [9., 98. + t * 0.4],
        [21., 95. + t],
        [28., 87. + t * 1.5],
    ]);
    let thick = |t: f32| 11.5 - 2.6 * t;
    let ring = |from: f32, to: f32| {
        let at = |t: f32| (t * (spine.len() - 1) as f32) as usize;
        ribbon(spine.get(at(from)..=at(to)).unwrap_or_default(), |_| thick(from) - 0.9)
    };
    out.push(fur(stroke(&spine, thick), 0.66).edge(LINE));
    for (from, to) in [(0.3, 0.37), (0.44, 0.51), (0.58, 0.65), (0.72, 0.79)] {
        out.push(fur(ring(from, to), STRIPE));
    }
    let tip = spine.get(spine.len() * 6 / 7..).unwrap_or_default();
    out.push(fur(stroke(tip, |_| 8.2), STRIPE));

    // The far front leg reaches past the head.
    let far = [
        [122., 94.],
        [140., 97.],
        [152., 102.],
        [162., 107.],
        [166., 113.],
        [162., 118.5],
        [152., 118.],
        [138., 113.],
        [120., 107.],
    ];
    out.push(fur(smooth(&far), 0.62).edge(LINE));
    out.push(toe([160.5, 113.], [159., 117.4]));
    out.push(toe([155.5, 112.], [154., 116.8]));

    // The body: lit along the back, in its own shade below.
    let body = lift(&[
        [20., 28.],
        [36., 20.5],
        [56., 22.],
        [76., 30.],
        [96., 40.],
        [114., 51.],
        [128., 66.],
        [132., 90.],
        [122., 105.],
        [104., 104.],
        [82., 93.],
        [58., 81.],
        [34., 72.],
        [16., 60.],
        [11., 43.],
    ]);
    out.push(fur(smooth(&body), 0.92).edge(LINE));
    let flank = lift(&[
        [56., 50.],
        [74., 56.],
        [94., 67.],
        [112., 78.],
        [126., 84.],
        [130.2, 90.],
        [121., 103.6],
        [104., 102.8],
        [82., 91.8],
        [58., 79.8],
        [46., 74.],
    ]);
    out.push(fur(smooth(&flank), 0.72));
    let belly = lift(&[
        [58., 73.],
        [78., 81.],
        [100., 91.5],
        [116., 94.],
        [124., 97.],
        [119., 103.2],
        [104., 102.6],
        [82., 91.6],
        [58., 79.6],
        [50., 75.5],
    ]);
    out.push(fur(smooth(&belly), 0.5));
    for (line, wide) in [
        ([[62., 25.2], [68., 35.], [68.5, 49.]], 5.6),
        ([[75.5, 31.2], [82.5, 42.], [83.5, 57.]], 5.8),
        ([[89., 37.8], [96.5, 49.], [97.5, 64.]], 5.8),
        ([[102.5, 45.2], [109.5, 56.], [110., 69.]], 5.2),
    ] {
        out.push(fur(stripe(&lift(&line), wide), STRIPE));
    }
    // The haunch, and the hind foot under it.
    let haunch = lift(&[
        [25., 33.],
        [36., 29.],
        [49., 34.],
        [58.5, 48.],
        [60., 64.],
        [54., 77.],
        [41., 76.],
        [28., 68.],
        [18.5, 56.],
        [17., 43.],
    ]);
    out.push(fur(smooth(&haunch), 0.95));
    let fold = lift(&[[39., 29.5], [50., 35.], [58.5, 48.5], [60.4, 63.], [57., 75.]]);
    let mut crease = Shape::new(through(&fold), Tone::Fur).hollow().edge(LINE);
    let back: Vec<Pt> = crease.points.iter().rev().copied().collect();
    crease.points.extend(back);
    out.push(crease);
    let thigh = lift(&[
        [56., 56.],
        [58.8, 62.],
        [55., 75.],
        [44., 76.],
        [30., 69.5],
        [22., 62.],
        [31., 67.],
        [44., 69.5],
    ]);
    out.push(fur(smooth(&thigh), 0.74));
    for (line, wide) in
        [([[25., 27.], [27., 38.], [23., 50.]], 5.6), ([[43., 22.4], [46., 33.], [43., 46.]], 5.8)]
    {
        out.push(fur(stripe(&lift(&line), wide), STRIPE));
    }
    let foot = [
        [23., 70.],
        [36., 71.],
        [52., 77.],
        [65., 83.],
        [73., 89.],
        [73., 95.5],
        [65., 98.],
        [51., 93.],
        [32., 84.],
        [21., 77.],
    ];
    out.push(fur(smooth(&foot), 0.8).edge(LINE));
    out.push(toe([68.5, 91.5], [66.8, 96.6]));
    out.push(toe([63., 89.5], [61., 94.8]));

    // The near front leg has slid off and hangs, asleep like the rest.
    let leg = [
        [97., 84.],
        [109., 86.],
        [115., 96.],
        [113., 108.],
        [108., 118.],
        [106.5, 126.],
        [103., 132.],
        [95., 133.5],
        [88.5, 129.],
        [89.5, 121.],
        [94., 110.],
        [94.5, 99.],
        [92., 90.],
    ];
    out.push(fur(smooth(&leg), 0.84).edge(LINE));
    out.push(toe([95.4, 127.], [94.2, 132.2]));
    out.push(toe([100.6, 127.6], [99.8, 132.]));
    let shoulder =
        lift(&[[88., 70.], [106., 74.], [116., 86.], [113.6, 97.], [103., 99.], [96., 94.], [88., 84.]]);
    out.push(fur(smooth(&shoulder), 0.84));
    for (line, wide) in [
        ([[113.6, 101.], [106., 103.5], [97., 101.5]], 3.6),
        ([[111., 110.6], [104.5, 113.], [95.4, 110.8]], 3.4),
    ] {
        out.push(fur(stripe(&line, wide), STRIPE));
    }

    // The head, chin on the switch.
    let c = [134., 80.];
    let head = |points: &[Pt]| turned(points, c, 0.2);
    for (ear, inner, light) in [
        (
            [[111., 72.], [111.5, 63.], [115.5, 47.5], [117., 45.5], [119., 46.5], [132., 58.], [132., 64.]],
            [[114.8, 64.], [118.4, 50.5], [118.4, 50.5], [126.5, 58.]],
            0.86,
        ),
        (
            [[137., 62.], [138., 56.5], [150., 45.4], [152., 44.6], [153.6, 46.4], [157.5, 62.], [157., 70.]],
            [[143., 56.6], [150.6, 49.4], [150.6, 49.4], [153.8, 62.]],
            0.7,
        ),
    ] {
        out.push(fur(smooth(&head(&ear)), light).edge(LINE));
        out.push(fur(smooth(&head(&inner)), 0.2));
    }
    let face = [
        [134., 57.],
        [146., 58.6],
        [155., 65.5],
        [159., 76.],
        [160.5, 85.5],
        [152., 94.5],
        [143., 99.],
        [134., 100.5],
        [125., 99.],
        [116., 94.5],
        [107.5, 85.5],
        [109., 76.],
        [113., 65.5],
        [122., 58.6],
    ];
    out.push(fur(smooth(&head(&face)), 1.).edge(LINE));
    // The lower face turns away from the light.
    let jaw = [
        [111., 88.5],
        [122., 92.5],
        [134., 94.5],
        [146., 92.5],
        [157., 88.5],
        [151.5, 93.6],
        [143., 97.8],
        [134., 99.2],
        [125., 97.8],
        [116.5, 93.6],
    ];
    out.push(fur(smooth(&head(&jaw)), 0.8));
    for (line, wide) in [
        ([[134., 58.4], [134.2, 63.], [134., 69.]], 3.4),
        ([[127.4, 59.4], [128.6, 63.5], [129.4, 68.]], 2.9),
        ([[140.6, 59.4], [139.4, 63.5], [138.6, 68.]], 2.9),
        ([[109.6, 76.6], [113., 78.4], [117., 78.8]], 2.6),
        ([[158.4, 76.6], [155., 78.4], [151., 78.8]], 2.6),
        ([[109.4, 82.6], [113.4, 83.6], [117.6, 83.2]], 2.2),
        ([[158.6, 82.6], [154.6, 83.6], [150.4, 83.2]], 2.2),
    ] {
        out.push(fur(stripe(&head(&line), wide), STRIPE));
    }
    let muzzle = [
        [134., 85.4],
        [139.5, 87.4],
        [142.5, 91.8],
        [139., 95.6],
        [134., 96.4],
        [129., 95.6],
        [125.5, 91.8],
        [128.5, 87.4],
    ];
    out.push(fur(smooth(&head(&muzzle)), 1.));
    let ink = |points: Vec<Pt>| Shape::new(points, Tone::Hair).shade(0.);
    for side in [-1., 1.] {
        let x = |d: f32| 134. + side * d;
        // Closed eyes: a lid that hangs a little towards the nose.
        let eye = head(&[[x(6.4), 82.4], [x(9.), 83.7], [x(12.4), 82.9], [x(15.2), 80.2]]);
        out.push(ink(stroke(&through(&eye), |t| 0.7 + 1.15 * (t * 2.7 + 0.2).sin())));
        let mouth = head(&[[134., 91.2], [x(1.2), 92.8], [x(3.), 93.2], [x(4.6), 92.4]]);
        out.push(ink(stroke(&through(&mouth), |_| 0.75)));
        for (a, b) in [(88.4, 86.4), (90.4, 91.4), (92.2, 96.)] {
            let hair = head(&[[x(9.), a], [x(18.), (a + b) / 2. - 0.8], [x(29.), b]]);
            out.push(Shape::new(stroke(&through(&hair), |t| 0.55 * (1. - t * 0.5)), Tone::Ink).clear(0.62));
        }
    }
    let nose = [
        [131.9, 88.2],
        [134., 87.6],
        [136.1, 88.2],
        [136., 88.8],
        [134.4, 90.8],
        [133.6, 90.8],
        [132., 88.8],
    ];
    out.push(ink(smooth(&head(&nose))));
    out
}

/// A small digger on the road, its arm along the way to the upper left. `at` is the middle
/// between its tracks. `reach` goes from 0, the arm folded, to 1, the bucket in the ground.
pub fn digger(at: V3, reach: f32) -> Solid {
    let [x, y, z] = at;
    let body = Skin::Body;
    let dark = Skin::Of(Material::Port);
    let metal = Skin::Of(Material::Metal);
    let track = |b: &mut Builder, y0: f32| {
        b.group(|b| {
            let n = 14;
            let shape = round_rect(x - 62., z, 124., 30., 14.9, n);
            let f = b.prism(Axis::Y, &shape, y0, y0 + 24., dark);
            // The belt has pads all the way round.
            for i in 0..16 {
                let px = x - 48. + i as f32 * 6.4;
                b.trace(f, &[[px, z + 0.6], [px, z + 3.4]], 1.4, Material::Metal);
                b.trace(f, &[[px, z + 26.6], [px, z + 29.4]], 1.4, Material::Metal);
            }
            let inner = round_rect(x - 57., z + 5., 114., 20., 9.9, n);
            b.mark(f, &inner, Material::Body, 0., Line::Fine);
            for (cx, r) in [(x - 46., 8.), (x + 46., 8.), (x - 22., 5.), (x, 5.), (x + 22., 5.)] {
                let cz = z + if r > 6. { 15. } else { 11. };
                b.disc(f, [cx, cz], r, Material::Metal, -0.2, Line::Fine);
                b.disc(f, [cx, cz], r * 0.35, Material::Port, 0., Line::None);
            }
        });
    };
    let mut parts = Vec::new();
    let drawn = |draw: &mut dyn FnMut(&mut Builder)| Solid::made(Voice::Clear, None, |b| draw(b));
    parts.push(drawn(&mut |b| track(b, y - 42.)));
    // The blade in front of the tracks, and what turns on them.
    parts.push(drawn(&mut |b| {
        b.cube([x - 40., y - 18., z + 12.], [80., 36., 14.], dark);
        b.cylinder([x + 4., y, z + 26.], 24., 6., metal);
    }));
    parts.push(drawn(&mut |b| track(b, y + 20.)));
    // The engine at the back, the cab, and its roof.
    parts.push(drawn(&mut |b| {
        b.group(|b| {
            let deck = b.slab([x - 42., y - 38., z + 32.], [98., 78., 13.], 10., body);
            b.trace(deck.front, &[[10., 6.5], [86., 6.5]], 2.2, Material::Accent);
        });
        b.group(|b| {
            let engine = b.slab([x + 16., y - 36., z + 45.], [40., 74., 34.], 9., body);
            b.vents(engine.front, [12., 7.], [18., 20.], 6);
            b.vents(engine.side, [16., 9.], [42., 16.], 9);
            b.tube(&[[x + 34., y - 20., z + 79.], [x + 34., y - 20., z + 96.]], 2.6, Material::Metal);
        });
    }));
    let boom = arm(x, y, z, reach);
    parts.push(drawn(&mut |b| {
        b.group(|b| {
            // The cab: posts with glass between them.
            let cab = b.bevel([x - 24., y - 2., z + 45.], [40., 40., 62.], 3., body);
            b.panel(cab.front, [4., 24.], [32., 32.], Material::Glass, 0.);
            b.panel(cab.front, [4., 5.], [32., 15.], Material::Body, -0.12);
            b.mark(
                cab.front,
                &[[8., 28.], [16., 28.], [30., 52.], [22., 52.]],
                Material::Metal,
                -0.55,
                Line::None,
            );
            b.trace(cab.front, &[[29., 14.], [33., 14.]], 1.6, Material::Port);
            b.panel(cab.side, [5., 24.], [30., 32.], Material::Glass, 0.);
            b.slab([x - 28., y - 6., z + 107.], [48., 48., 5.], 6., body);
            b.cylinder([x - 4., y + 18., z + 112.], 4.6, 2., Skin::Of(Material::Port));
            // The headlight.
            b.lamp(cab.front, [6., 21.8], 1.4, LedKind::Power);
        });
    }));
    parts.insert(3, Solid::made(Voice::Clear, None, boom));
    parts.push(Solid::made(Voice::Clear, Some(Tone::Warning), |b| {
        b.cylinder([x - 4., y + 18., z + 114.], 3.8, 6., Skin::Body);
    }));
    let mut all = Solid::joined(parts);
    (all.lo, all.hi) = ([x - 150., y - 42., z], [x + 64., y + 44., z + 118.]);
    all
}

/// The arm: a boom, a stick and a bucket, in one upright plane.
fn arm(x: f32, y: f32, z: f32, reach: f32) -> impl FnOnce(&mut Builder) {
    move |b| {
        let mix = |a: f32, b: f32| a + (b - a) * reach;
        let along =
            |from: Pt, turn: f32, long: f32| [from[0] - turn.cos() * long, from[1] + turn.sin() * long];
        let heel = [x - 34., z + 52.];
        let boom = mix(1.2, 0.42);
        let knee = along(heel, boom, 92.);
        let bend = along(heel, boom + 0.34, 50.);
        let stick = mix(-0.55, -1.32);
        let wrist = along(knee, stick, 104.);
        let beam = |b: &mut Builder, points: &[Pt], wide: &[f32], y0: f32, y1: f32, skin: Skin| {
            // A tapered plate through the points, in x and z.
            let n = points.len();
            let (mut left, mut right) = (Vec::new(), Vec::new());
            for i in 0..n {
                let (p, q) = (points[i.saturating_sub(1)], points[(i + 1).min(n - 1)]);
                let (dx, dz) = (q[0] - p[0], q[1] - p[1]);
                let long = dx.hypot(dz).max(1e-3);
                left.push([points[i][0] - dz / long * wide[i], points[i][1] + dx / long * wide[i]]);
                right.push([points[i][0] + dz / long * wide[i], points[i][1] - dx / long * wide[i]]);
            }
            right.reverse();
            left.extend(right);
            let area: f32 = (0..left.len())
                .map(|i| {
                    let (p, q) = (left[i], left[(i + 1) % left.len()]);
                    p[0] * q[1] - q[0] * p[1]
                })
                .sum();
            if area < 0. {
                left.reverse();
            }
            b.prism(Axis::Y, &left, y0, y1, skin)
        };
        let pin = |b: &mut Builder, p: Pt, r: f32, y1: f32| {
            let f = Face { o: [0., y1 + 0.2, 0.], u: [1., 0., 0.], v: [0., 0., 1.] };
            b.disc(f, p, r, Material::Metal, 0., Line::Fine);
            b.disc(f, p, r * 0.4, Material::Port, 0., Line::None);
        };
        let (y0, y1) = (y - 22., y - 11.);
        b.group(|b| {
            // The bucket, open towards the machine, with its teeth.
            let turn = mix(0.5, -0.35);
            let (s, c) = turn.sin_cos();
            let put = |p: Pt| [wrist[0] + p[0] * c - p[1] * s, wrist[1] + p[0] * s + p[1] * c];
            let shell: Vec<Pt> = [
                [-9., 5.],
                [-14., -8.],
                [-12., -24.],
                [-2., -33.],
                [12., -33.],
                [20., -27.],
                [9., -2.],
                [6., 6.],
            ]
            .map(put)
            .to_vec();
            b.prism(Axis::Y, &shell, y0 - 9., y1 + 9., Skin::Body);
            let f = Face { o: [0., y1 + 9.2, 0.], u: [1., 0., 0.], v: [0., 0., 1.] };
            b.trace(
                f,
                &[put([-10., -10.]), put([-9., -22.]), put([-1., -29.]), put([11., -29.])],
                1.2,
                Material::Metal,
            );
            for i in 0..4 {
                let ty = y0 - 7. + i as f32 * 8.;
                let (p, q) = (put([17., -29.]), put([27., -30.]));
                b.tube(&[[p[0], ty, p[1]], [q[0], ty, q[1]]], 1.6, Material::Metal);
            }
            beam(b, &[knee, wrist], &[7., 4.2], y0 + 1.5, y1 - 1.5, Skin::Body);
            // The rams that move it, bright steel in dark sleeves.
            let ram = |b: &mut Builder, p: Pt, q: Pt, yy: f32| {
                let m = [p[0] + (q[0] - p[0]) * 0.58, p[1] + (q[1] - p[1]) * 0.58];
                b.tube(&[[m[0], yy, m[1]], [q[0], yy, q[1]]], 1.5, Material::Print);
                b.tube(&[[p[0], yy, p[1]], [m[0], yy, m[1]]], 2.8, Material::Port);
            };
            let tail = along(knee, stick, -12.);
            beam(b, &[tail, knee], &[3.4, 7.], y0 + 1.5, y1 - 1.5, Skin::Body);
            let ridge = [bend[0] - 1., bend[1] + 12.];
            ram(b, ridge, tail, y - 16.5);
            beam(b, &[heel, bend, knee], &[8., 10., 5.4], y0, y1, Skin::Body);
            ram(b, [x - 44., z + 44.], [bend[0] - 3., bend[1] - 3.], y1 + 3.);
            for (p, r) in [(heel, 4.6), (knee, 4.4)] {
                pin(b, p, r, y1);
            }
            pin(b, wrist, 3.4, y1 - 1.5);
        });
    }
}

/// An upright vacuum cleaner, its handle towards whoever pushes it.
pub fn vacuum(at: V3) -> Solid {
    let [x, y, z] = at;
    Solid::made(Voice::Clear, None, |b| {
        b.group(|b| {
            b.tube(&[[x, y - 4., z + 16.], [x, y - 12., z + 92.]], 2.2, Material::Metal);
            b.tube(&[[x, y - 12., z + 90.], [x, y - 20., z + 99.]], 2.8, Material::Port);
            b.slab([x - 15., y - 4., z], [30., 26., 11.], 6., Skin::Body);
            let bag = b.slab([x - 9., y - 10., z + 12.], [18., 13., 44.], 6., Skin::Body);
            b.panel(bag.front, [4., 6.], [10., 20.], Material::Glass, 0.2);
            b.led(bag.front, [6., 32.], [6., 3.], LedKind::Power);
        });
    })
}

/// The colours of coffee: in the mug, and thin on a desk.
const COFFEE: Tone = Tone::Own([92, 58, 36]);

/// A mug that fell over, its mouth towards the lower right, on a desk whose front edge is at
/// `edge`. `spread` goes from 0, still in the mug, to 1, on the floor as well.
pub fn coffee(at: V3, edge: f32, spread: f32) -> Vec<Shape> {
    let [x, y, z] = at;
    let mut out = Vec::new();
    let wet = |points: &[Pt], high: f32| -> Vec<Pt> {
        smooth(points).iter().map(|p| project([p[0], p[1], high])).collect()
    };
    // The puddle grows out of the mouth, and to the edge of the desk.
    let reach = (spread * 1.6).min(1.);
    let from = [x + 13., y];
    let puddle: Vec<Pt> = [
        [2., -5.],
        [12., -9.],
        [22., -5.],
        [27., 3.],
        [21., 9.],
        [17., 15.],
        [14., edge - y],
        [4., edge - y],
        [1., 14.],
        [-7., 11.],
        [-15., 13.],
        [-20., 8.],
        [-12., 5.],
        [-3., 4.],
    ]
    .iter()
    .map(|p| [from[0] + p[0] * reach, (from[1] + p[1] * reach).min(edge)])
    .collect();
    if reach > 0.05 {
        out.push(Shape::new(wet(&puddle, z + 0.3), COFFEE).edge(Edge::Fine));
        let shine: Vec<Pt> = [[8., -4.], [16., -4.], [21., 1.]]
            .iter()
            .map(|p| project([from[0] + p[0] * reach, from[1] + p[1] * reach, z + 0.4]))
            .collect();
        out.push(Shape::new(stroke(&through(&shine), |_| 1.1), COFFEE).shade(0.45));
    }
    let drip = ((spread - 0.55) / 0.45).clamp(0., 1.);
    if drip > 0. {
        for (off, long) in [(6.5, 0.72), (11., 1.), (15., 0.46)] {
            let (px, low) = (from[0] + off, z - 34. * long * drip);
            let line = [project([px, edge + 0.2, z + 0.5]), project([px, edge + 0.2, low])];
            out.push(Shape::new(stroke(&line, |t| 2.2 - t.min(1.) * 0.7), COFFEE));
            out.push(Shape::new(
                crate::page::oval(project([px, edge + 0.2, low - 2.]), 1.7, 2.4, 0.),
                COFFEE,
            ));
        }
        let floor: Vec<Pt> = [[0., 0.], [9., -4.], [19., 0.], [21., 7.], [11., 11.], [1., 8.]]
            .iter()
            .map(|p| [from[0] + 1. + (p[0] - 4.) * drip, edge + 3. + p[1] * drip])
            .collect();
        out.push(Shape::new(wet(&floor, 0.3), COFFEE).edge(Edge::Fine));
    }
    // The mug on its side: a round body between two discs, and its handle.
    let r = 7.;
    let disc = |along: f32, r: f32| -> Vec<Pt> {
        (0..26)
            .map(|i| {
                let a = i as f32 / 26. * std::f32::consts::TAU;
                project([along, y + a.cos() * r, z + 7. + a.sin() * r])
            })
            .collect()
    };
    let handle: Vec<Pt> = [[2.5, 6.], [0.5, 13.], [9.5, 15.5], [11.5, 6.5]]
        .iter()
        .map(|p| project([x + p[0], y - 1., z + 7. + p[1]]))
        .collect();
    let handle = through(&handle);
    out.push(Shape::new(stroke(&handle, |_| 2.6), Tone::Art(Material::Body)).shade(0.7).edge(Edge::Hair));
    let mut body = disc(x, r);
    body.extend(disc(x + 14., r));
    out.push(Shape::new(around(body), Tone::Art(Material::Body)).shade(0.75).edge(Edge::Hair));
    out.push(Shape::new(disc(x + 14., r), Tone::Art(Material::Body)).shade(0.95).edge(Edge::Hair));
    out.push(Shape::new(disc(x + 14.1, r - 1.5), COFFEE).shade(-0.35));
    out
}

/// Lightning, as bright on a white page as on a black one.
const BOLT: Tone = Tone::Own([250, 190, 40]);

/// The outline round points.
fn around(mut points: Vec<Pt>) -> Vec<Pt> {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let half = |points: &mut dyn Iterator<Item = Pt>| {
        let mut out: Vec<Pt> = Vec::new();
        for p in points {
            while let [.., a, b] = out[..] {
                if (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) > 0. {
                    break;
                }
                out.pop();
            }
            out.push(p);
        }
        out.pop();
        out
    };
    let mut whole = half(&mut points.iter().copied());
    whole.extend(half(&mut points.iter().rev().copied()));
    whole
}

/// A thunder cloud with its middle at `c`, on the page.
fn cloud(c: Pt, size: f32, light: f32) -> Vec<Shape> {
    let puffs = [
        ([-62., 8.], 24., 0.),
        ([-34., -12.], 31., 0.12),
        ([4., -24.], 38., 0.2),
        ([42., -10.], 30., 0.1),
        ([68., 8.], 21., 0.),
        ([-22., 12.], 25., -0.1),
        ([22., 13.], 26., -0.1),
    ];
    let place = |p: Pt| [c[0] + p[0] * size, c[1] + p[1] * size];
    let round = |p: Pt, r: f32| crate::page::oval(place(p), r * size, r * size * 0.82, 0.);
    let base = [[-84., 14.], [84., 14.], [78., 29.], [-78., 29.]].map(place);
    // First all of their outlines, then all of their insides, so that they are one cloud.
    let mut out: Vec<Shape> = puffs
        .iter()
        .map(|(p, r, _)| Shape::new(round(*p, *r), Tone::Cloth).shade(light).edge(Edge::Hair))
        .collect();
    let foot = nexmap_art::solid::round_rect(base[0][0], base[0][1], 168. * size, 16. * size, 8. * size, 6);
    out.push(Shape::new(foot.clone(), Tone::Cloth).shade(light).edge(Edge::Hair));
    out.extend(puffs.iter().map(|(p, r, more)| {
        Shape::new(round(*p, *r - 0.9 / size), Tone::Cloth).shade((light + more).clamp(0., 1.))
    }));
    let inner: Vec<Pt> = foot.iter().map(|p| [c[0] + (p[0] - c[0]) * 0.99, p[1] - 1.1 * size]).collect();
    out.push(Shape::new(inner, Tone::Cloth).shade((light - 0.1).max(0.)));
    out
}

/// A thunderstorm over the street, that strikes at `to`. `here` goes from 0 to 1 as it comes
/// up, `struck` from 0 to 1 as the lightning is there, and `fall` moves the rain along.
pub fn storm(to: V3, here: f32, struck: f32, fall: f32) -> Vec<Shape> {
    let foot = project(to);
    let over = [foot[0] + 34. - (1. - here) * 90., foot[1] - 262.];
    let mut out = Vec::new();
    // Scattered, but always the same.
    let spread = |i: u32, by: u32| {
        let mut n = i.wrapping_mul(0x9E37_79B9) ^ by.wrapping_mul(0x85EB_CA6B);
        n = (n ^ (n >> 15)).wrapping_mul(0x2C1B_3C6D);
        n = (n ^ (n >> 12)).wrapping_mul(0x297A_2D39);
        ((n ^ (n >> 15)) % 1000) as f32 / 1000.
    };
    for i in 0..64 {
        let x = over[0] - 92. + 184. * spread(i, 1);
        let run = (spread(i, 2) + fall * (0.8 + spread(i, 3) * 0.4)).fract();
        let y = over[1] + 30. + 226. * run;
        let long = 9. + 8. * spread(i, 4);
        let line = [[x, y], [x - long * 0.28, y + long]];
        let dim = 1. - ((run - 0.5).abs() * 2.).powi(3);
        out.push(Shape::new(stroke(&line, |_| 0.95), Tone::Muted).clear(0.5 * dim * here));
    }
    if struck > 0. {
        let top = [over[0] + 4., over[1] + 24.];
        let down =
            |t: f32, off: f32| [top[0] + (foot[0] - top[0]) * t + off, top[1] + (foot[1] - top[1]) * t];
        // Down one side and up the other.
        let bolt = vec![
            down(0., -7.),
            down(0.36, -17.),
            down(0.38, -3.),
            down(0.68, -11.),
            down(0.7, 0.),
            down(1., 0.),
            down(0.6, 13.),
            down(0.57, 2.),
            down(0.3, 11.),
            down(0.28, -1.),
            down(0., 12.),
        ];
        let halo: Vec<Pt> = [0., 0.25, 0.5, 0.75, 1.].map(|t| down(t, 0.)).to_vec();
        for (wide, clear) in [(58., 0.05), (34., 0.07)] {
            out.push(Shape::new(stroke(&halo, |_| wide), BOLT).clear(clear * struck));
        }
        out.push(Shape::new(bolt, BOLT).clear(struck).edge(Edge::Hair));
        for a in 0..7 {
            let (s, c) = (a as f32 * 0.9 + 0.3).sin_cos();
            let line = [[foot[0] + c * 15., foot[1] + s * 8.], [foot[0] + c * 25., foot[1] + s * 14.]];
            out.push(Shape::new(stroke(&line, |_| 1.6), BOLT).clear(struck));
        }
    }
    let mut clouds = cloud([over[0] + 74., over[1] - 26.], 0.62, 0.34);
    clouds.extend(cloud(over, 1., 0.16));
    clouds.iter_mut().for_each(|s| s.opacity *= here);
    out.extend(clouds);
    out
}
