//! The people who use the network: slim figures, like those in an architect's model, with
//! just enough face to tell how it is going.

use nexmap_art::{
    Pt,
    solid::{V3, project},
};

use crate::page::{Edge, Shape, Solid, Tone, oval, smooth, stroke, through};

/// Which way somebody faces: to the lower right of the page, the lower left, or away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facing {
    Right,
    Left,
    Away,
}

impl Facing {
    /// Forwards, and to the person's own right.
    fn ways(self) -> ([f32; 2], [f32; 2]) {
        match self {
            Self::Right => ([1., 0.], [0., 1.]),
            Self::Left => ([0., 1.], [-1., 0.]),
            Self::Away => ([0., -1.], [1., 0.]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hair {
    Short,
    Long,
    Bun,
    Curls,
    /// None on top, a white ring round the sides, and glasses.
    Grey,
}

/// What somebody does with their hands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    /// Hands in the lap.
    Resting,
    /// Hands on a keyboard or something held.
    Working,
    /// Holds a phone or a remote control.
    Holding,
    /// Pushes something along, standing.
    Pushing,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Figure {
    pub facing: Facing,
    pub hair: Hair,
    pub doing: Doing,
    pub seated: bool,
    /// The height of the seat.
    pub seat: f32,
    /// How light the clothes above and below are.
    pub clothes: (f32, f32),
}

fn mix(a: V3, b: V3, t: f32) -> V3 {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// Somebody with the middle of their hips over `at`. `lost` goes from 0, busy and content,
/// to 1, looking round for what has gone. `sway` is a small movement, from -1 to 1.
pub fn person(at: V3, f: &Figure, lost: f32, sway: f32) -> Solid {
    let (ahead, right) = f.facing.ways();
    let to = |forward: f32, side: f32, up: f32| -> V3 {
        [
            at[0] + ahead[0] * forward + right[0] * side,
            at[1] + ahead[1] * forward + right[1] * side,
            at[2] + up,
        ]
    };
    let hip = if f.seated { f.seat + 7. } else { 80. };
    let lean = if f.doing == Doing::Working { 7. * (1. - lost) } else { 1. - 3. * lost };
    let chest = hip + 46.;
    let head_at = to(lean + 2. + 2. * lost, sway * 0.7, hip + 69. + lost * 1.5);
    let mut far: Vec<Shape> = Vec::new();
    let mut near: Vec<Shape> = Vec::new();
    let flat = |points: &[V3]| -> Vec<Pt> { points.iter().map(|p| project(*p)).collect() };
    let limb = |points: &[V3], from: f32, end: f32, tone: Tone, light: f32| {
        let line = through(&flat(points));
        Shape::new(crate::page::limb(&line, |t| from + (end - from) * t), tone).shade(light).edge(Edge::Hair)
    };
    // The side that is farther from the eye.
    let behind = if f.facing == Facing::Right { -1. } else { 1. };
    for side in [behind, -behind] {
        let list = if side == behind { &mut far } else { &mut near };
        // Legs and shoes.
        let (up_leg, knee, foot) = if f.seated {
            (to(2., side * 9., hip), to(40., side * 11., hip + 1.), to(42., side * 11., 5.))
        } else {
            let step = if f.doing == Doing::Pushing { side * 9. } else { 0. };
            (to(0., side * 8., hip), to(2. + step, side * 8.5, 42.), to(step, side * 9., 5.))
        };
        let shoe = [foot, std::array::from_fn(|i| foot[i] + [ahead[0], ahead[1], -0.12][i] * 13.)];
        let (dim, lower) = (if side == behind { 0.24 } else { 0. }, f.clothes.1);
        list.push(limb(&shoe, 9., 8., Tone::Hair, 0.55 - dim));
        let bend = if f.seated { mix(knee, mix(up_leg, foot, 0.5), 0.06) } else { knee };
        list.push(limb(
            &[up_leg, mix(up_leg, bend, 0.55), bend, mix(bend, foot, 0.5), foot],
            19.,
            11.,
            Tone::Cloth,
            lower - dim,
        ));
        // Arms: at work, or thrown up a little when it stops.
        let shoulder = to(lean, side * 16.5, chest - 3.);
        let (elbow, hand) = match f.doing {
            Doing::Resting => (to(3., side * 22., hip + 21.), to(20., side * 9., hip + 12.)),
            Doing::Working => (to(12., side * 22., hip + 20.), to(33., side * 9., hip + 24.)),
            Doing::Holding if side > 0. => (to(8., side * 22., hip + 21.), to(24., side * 10., hip + 32.)),
            Doing::Holding => (to(3., side * 22., hip + 21.), to(20., side * 9., hip + 12.)),
            Doing::Pushing => (to(12., side * 20., hip + 24.), to(32., side * 8., hip + 22.)),
        };
        let (open_elbow, open_hand) = (to(7., side * 25., hip + 20.), to(20., side * 33., hip + 37. + sway));
        let (elbow, hand) = (mix(elbow, open_elbow, lost), mix(hand, open_hand, lost));
        let arm = limb(
            &[shoulder, mix(shoulder, elbow, 0.5), elbow, mix(elbow, hand, 0.55), hand],
            12.5,
            8.,
            Tone::Cloth,
            f.clothes.0 - dim,
        );
        let palm = Shape::new(oval(project(mix(elbow, hand, 1.08)), 5.2, 4.6, 0.4), Tone::Skin)
            .shade(0.86 - dim)
            .edge(Edge::Hair);
        list.push(palm);
        list.push(arm);
        // The sleeve is part of the shirt, so no line goes round the shoulder.
        let joint = project(mix(shoulder, to(lean, 0., chest - 7.), 0.22));
        list.push(Shape::new(oval(joint, 6.6, 6.4, 0.), Tone::Cloth).shade(f.clothes.0 - dim));
    }
    // The body.
    let torso = {
        let c = |u: f32, z: f32, w: f32, bulge: f32| -> [Pt; 2] {
            let p = project(to(u, 0., z));
            [[p[0] - w, p[1] - bulge], [p[0] + w, p[1] + bulge]]
        };
        let tilt = match f.facing {
            Facing::Right => -3.5,
            Facing::Left | Facing::Away => 3.5,
        };
        let rows = [
            c(lean, chest + 6., 6., tilt * 0.3),
            c(lean, chest + 2., 15.5, tilt),
            c(lean * 0.8, chest - 12., 17., tilt * 0.8),
            c(lean * 0.4, hip + 16., 14.8, tilt * 0.6),
            c(0., hip - 4., 16.5, tilt * 0.5),
        ];
        let mut points: Vec<Pt> = rows.iter().map(|r| r[1]).collect();
        points.extend(rows.iter().rev().map(|r| r[0]));
        points
    };
    let top = Shape::new(smooth(&torso), Tone::Cloth).shade(f.clothes.0).edge(Edge::Hair);
    // Shade down the side away from the light.
    let shade = {
        let turn: Vec<Pt> = torso.iter().take(5).map(|p| [p[0] - 0.9, p[1]]).collect();
        let mut points = turn.clone();
        points.extend(turn.iter().rev().map(|p| [p[0] - 8., p[1] - 1.]));
        Shape::new(smooth(&points), Tone::Cloth).shade(f.clothes.0 - 0.2)
    };
    let mut shapes = Vec::new();
    let away = f.facing == Facing::Away;
    if away {
        // Seen from behind, the arms and legs are beyond the body.
        shapes.append(&mut far);
        shapes.append(&mut near);
        shapes.extend([top, shade]);
    } else {
        shapes.append(&mut far);
        shapes.extend([top, shade]);
        shapes.append(&mut near);
    }
    shapes.extend(head(head_at, f, lost, sway, project(to(lean, 0., chest + 3.))));
    let (lo, hi) = ([at[0] - 18., at[1] - 18., at[2]], [at[0] + 18., at[1] + 18., at[2] + hip + 84.]);
    Solid { shapes, lo, hi }
}

/// The head, with the face where it can be seen.
fn head(at: V3, f: &Figure, lost: f32, sway: f32, neck: Pt) -> Vec<Shape> {
    let c = project(at);
    let (way, away) = match f.facing {
        Facing::Right => (1., false),
        Facing::Left => (-1., false),
        Facing::Away => (1., true),
    };
    // It turns a little towards us, and tilts when something is wrong.
    let tilt = way * (0.05 + lost * 0.16) + sway * 0.015;
    let (s, k) = tilt.sin_cos();
    let put = |points: &[Pt]| -> Vec<Pt> {
        points
            .iter()
            .map(|p| {
                let (x, y) = (p[0] * way, p[1]);
                [c[0] + x * k - y * s, c[1] + x * s + y * k]
            })
            .collect()
    };
    let skin = |points: Vec<Pt>, light: f32| Shape::new(points, Tone::Skin).shade(light);
    let mut out = Vec::new();
    let pale = f.hair == Hair::Grey;
    let lock = |points: Vec<Pt>| {
        Shape::new(points, if pale { Tone::Cloth } else { Tone::Hair })
            .shade(if pale { 1. } else { 0.6 })
            .edge(Edge::Hair)
    };
    let collar = put(&[[-1.5, 9.]]);
    if f.hair == Hair::Long {
        out.push(lock(smooth(&put(&[
            [-8., -13.],
            [4., -15.5],
            [12., -7.],
            [11., 8.],
            [9., 19.],
            [-3., 22.],
            [-13., 19.],
            [-15.5, 4.],
            [-14., -7.],
        ]))));
    }
    out.push(skin(stroke(&[collar[0], [neck[0], neck[1] + 1.]], |_| 9.5), 0.55).edge(Edge::Hair));
    if away {
        out.push(
            skin(smooth(&put(&[[-13.8, -1.], [-12.6, -3.], [-11., -1.], [-11.4, 4.], [-13.2, 3.]])), 0.6)
                .edge(Edge::Hair),
        );
        out.push(
            skin(smooth(&put(&[[13.8, -1.], [12.6, -3.], [11., -1.], [11.4, 4.], [13.2, 3.]])), 0.6)
                .edge(Edge::Hair),
        );
        let back = [
            [0., -15.],
            [9., -12.5],
            [12.8, -4.],
            [11.8, 6.],
            [7., 11.5],
            [0., 13.],
            [-7., 11.5],
            [-11.8, 6.],
            [-12.8, -4.],
            [-9., -12.5],
        ];
        if pale {
            out.push(skin(smooth(&put(&back)), 0.9).edge(Edge::Hair));
            out.push(lock(smooth(&put(&[
                [-12.4, -3.],
                [-8., 1.],
                [0., 2.5],
                [8., 1.],
                [12.4, -3.],
                [11.6, 6.],
                [6.8, 11.2],
                [0., 12.6],
                [-6.8, 11.2],
                [-11.6, 6.],
            ]))));
        } else {
            out.push(lock(smooth(&put(&back))));
        }
        if f.hair == Hair::Bun {
            out.push(lock(oval(put(&[[0., -15.]])[0], 7., 6.2, 0.)));
        }
        return out;
    }
    if f.hair == Hair::Bun {
        out.push(lock(oval(put(&[[-9., -14.]])[0], 7., 6.2, 0.)));
    }
    // The face, three quarters on.
    let face = [
        [-1., -13.5],
        [7., -12.],
        [11.6, -5.],
        [12., 1.],
        [10.4, 8.],
        [5.6, 13.4],
        [1., 13.6],
        [-5., 10.6],
        [-9.6, 5.],
        [-12.4, -3.],
        [-9., -10.5],
    ];
    out.push(skin(smooth(&put(&face)), 0.98).edge(Edge::Hair));
    let cheek =
        [[-10., 3.], [-5., 7.], [2., 11.], [6.4, 10.6], [4.6, 12.7], [1., 12.8], [-4.8, 9.8], [-9., 5.]];
    out.push(skin(smooth(&put(&cheek)), 0.74));
    // An ear.
    let ear = [[-7.4, -1.6], [-5.4, -3.], [-3.4, -1.], [-4.2, 3.4], [-6.4, 3.2]];
    let hair = match f.hair {
        Hair::Short => vec![
            [8.6, -9.],
            [2., -8.6],
            [-1.6, -5.],
            [-2.8, 0.],
            [-4.2, 3.],
            [-9.8, 5.4],
            [-13.6, -3.],
            [-11., -12.],
            [-2., -16.4],
            [7., -14.8],
            [10.6, -10.6],
        ],
        Hair::Long => vec![
            [9., -8.6],
            [3., -7.],
            [-0.6, -2.],
            [-2.6, 6.],
            [-4.6, 13.],
            [-11., 13.],
            [-14.2, 0.],
            [-11.4, -11.6],
            [-2., -16.4],
            [7.4, -14.4],
            [11., -9.6],
        ],
        Hair::Bun => vec![
            [10., -7.6],
            [4., -8.8],
            [-1.6, -5.],
            [-2.8, 0.],
            [-4.4, 4.],
            [-9.8, 5.6],
            [-13.4, -3.],
            [-11., -11.6],
            [-2., -15.8],
            [7., -14.2],
            [11., -9.],
        ],
        Hair::Curls => vec![
            [11., -6.4],
            [6.6, -7.6],
            [3., -5.6],
            [-0.6, -6.],
            [-2.2, -1.4],
            [-4., 3.],
            [-9.8, 6.6],
            [-14.4, 3.],
            [-16.4, -3.8],
            [-14.6, -10.6],
            [-9.6, -15.8],
            [-2.6, -18.2],
            [5.2, -17.2],
            [11., -13.],
        ],
        Hair::Grey => {
            vec![[-3.4, -6.4], [-2.4, -2.], [-3.4, 3.6], [-8., 7.6], [-12.6, 2.], [-13.4, -5.], [-9.4, -8.6]]
        }
    };
    out.push(lock(smooth(&put(&hair))));
    out.push(skin(smooth(&put(&ear)), 0.8).edge(Edge::Hair));
    let ink = |points: Vec<Pt>| Shape::new(points, Tone::Hair).shade(0.);
    let look = -2.2 * lost;
    for x in [2.6, 9.] {
        out.push(ink(oval(put(&[[x, -0.6 + look * 0.4]])[0], 1.15, 1.5, 0.)));
        let brow = [[x - 2.2, -4.6 - lost * 1.6], [x, -5.6 - lost * 2.2], [x + 2., -4.8 - lost * 1.2]];
        out.push(ink(stroke(&through(&put(&brow)), |_| 0.9)));
        if pale {
            let ring = oval(put(&[[x, -0.4]])[0], 3.1, 3., 0.);
            out.push(Shape::new(ring, Tone::Skin).hollow().edge(Edge::Hair));
        }
    }
    let nose = [[6.6, 0.2], [8.2, 3.6], [6.2, 4.2]];
    out.push(Shape::new(stroke(&through(&put(&nose)), |_| 0.7), Tone::Hair).shade(0.5));
    let bow = 1.1 - 2.1 * lost;
    let mouth = [[3., 7.6 - bow * 0.5], [5.8, 7.8 + bow * 0.6], [8.2, 7.2 - bow * 0.5]];
    out.push(ink(stroke(&through(&put(&mouth)), |_| 0.95)));
    out
}
