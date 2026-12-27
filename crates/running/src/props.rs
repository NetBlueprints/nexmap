//! The building and what stands in it. All of it is drawn quietly, so that the gear is
//! what one looks at.

use nexmap_art::{
    Detail, Line, Look, Material, Pt,
    solid::{Axis, Builder, Face, Skin, V3, arc, project, round_rect},
    solid_model,
};

use crate::page::{Edge, Shape, Solid, Tone, Voice, smooth, stroke};

const BODY: Skin = Skin::Body;

fn made(tone: Tone, draw: impl FnOnce(&mut Builder)) -> Solid {
    Solid::made(Voice::Quiet, Some(tone), draw)
}

/// A box with one tone, by its low and high corners.
pub fn slab(lo: V3, hi: V3, tone: Tone) -> Solid {
    made(tone, |b| {
        b.cube(lo, std::array::from_fn(|i| hi[i] - lo[i]), BODY);
    })
}

/// A flat shape on the ground.
pub fn flat(points: &[Pt], z: f32, tone: Tone, light: f32) -> Shape {
    Shape::new(points.iter().map(|p| project([p[0], p[1], z])).collect(), tone).shade(light)
}

pub fn rect(lo: Pt, hi: Pt) -> [Pt; 4] {
    [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]]
}

/// A device model whose low corner stands at `at`, `wide` centimetres along the wall.
pub fn device(look: Look, at: V3, wide: f32) -> Solid {
    device_at(look, at, wide, Detail::High)
}

/// The same, with as much of it as can be seen.
pub fn device_at(look: Look, at: V3, wide: f32, detail: Detail) -> Solid {
    let drawn = solid_model(look, detail);
    let scale = wide / (drawn.hi[0] - drawn.lo[0]).max(1.);
    let from = std::array::from_fn(|i| at[i] - drawn.lo[i] * scale);
    Solid::of(drawn, from, scale, Voice::Clear, None).with_screen()
}

/// A sofa along the left wall, facing the lower right.
pub fn sofa(at: V3, deep: f32, long: f32) -> Solid {
    let [x, y, z] = at;
    made(Tone::Cloth, |b| {
        for (fx, fy) in [(x + 4., y + long - 8.), (x + deep - 8., y + long - 8.), (x + deep - 8., y + 4.)] {
            b.cube([fx, fy, z], [4., 4., 7.], Skin::Of(Material::Port));
        }
        // The back, the far arm, the seat with its cushions, and the near arm.
        b.group(|b| {
            b.slab([x, y, z + 7.], [20., long, 68.], 6., BODY);
        });
        b.group(|b| {
            b.slab([x + 4., y, z + 7.], [deep - 6., 16., 48.], 6., BODY);
        });
        let count = 2;
        let each = (long - 32.) / count as f32;
        b.group(|b| {
            b.cube([x + 18., y + 15., z + 7.], [deep - 22., long - 30., 21.], BODY);
            for i in 0..count {
                b.slab([x + 17., y + 16. + i as f32 * each, z + 28.], [deep - 18., each, 13.], 5., BODY);
            }
        });
        b.group(|b| {
            b.slab([x + 4., y + long - 16., z + 7.], [deep - 6., 16., 48.], 6., BODY);
        });
    })
}

/// A chair at a desk, seen from behind: the back of it is towards the lower left.
pub fn desk_chair(at: V3) -> Solid {
    let [x, y, z] = at;
    made(Tone::Cloth, |b| {
        b.group(|b| {
            for a in 0..5 {
                let turn = a as f32 * std::f32::consts::TAU / 5. + 0.3;
                b.tube(
                    &[[x, y, z + 6.], [x + turn.cos() * 24., y + turn.sin() * 24., z + 3.]],
                    2.,
                    Material::Metal,
                );
            }
            b.cylinder([x, y, z + 6.], 2.6, 30., Skin::Of(Material::Metal));
            b.slab([x - 23., y - 22., z + 36.], [46., 44., 8.], 11., BODY);
        });
    })
}

pub fn chair_back(at: V3) -> Solid {
    let [x, y, z] = at;
    made(Tone::Cloth, |b| {
        b.group(|b| {
            b.tube(&[[x, y + 22., z + 38.], [x, y + 28., z + 52.]], 2.4, Material::Metal);
            let back = round_rect(x - 20., z + 52., 40., 42., 10., 8);
            b.prism(Axis::Y, &back, y + 23., y + 29., BODY);
        });
    })
}

/// A plain stool or bench on four legs.
pub fn bench(at: V3, size: V3) -> Solid {
    let ([x, y, z], [w, d, h]) = (at, size);
    made(Tone::Wall, |b| {
        for (lx, ly) in
            [(x + 5., y + 2.), (x + w - 9., y + 2.), (x + 5., y + d - 6.), (x + w - 9., y + d - 6.)]
        {
            b.cube([lx, ly, z], [4., 4., h - 5.], Skin::Of(Material::Metal));
        }
        for i in 0..3 {
            let each = d / 3.;
            b.cube([x, y + i as f32 * each, z + h - 5.], [w, each - 1.6, 5.], BODY);
        }
    })
}

/// A table or a desk with a thin top.
pub fn table(at: V3, size: V3) -> Solid {
    let ([x, y, z], [w, d, h]) = (at, size);
    made(Tone::Wall, |b| {
        for (lx, ly) in
            [(x + 3., y + 3.), (x + w - 7., y + 3.), (x + 3., y + d - 7.), (x + w - 7., y + d - 7.)]
        {
            b.cube([lx, ly, z], [4., 4., h - 5.], Skin::Of(Material::Metal));
        }
        b.slab([x, y, z + h - 5.], [w, d, 5.], 4., BODY);
    })
}

/// A desk with a panel in front and drawers, for a reception.
pub fn counter(at: V3, size: V3) -> Solid {
    let ([x, y, z], [w, d, h]) = (at, size);
    made(Tone::Wall, |b| {
        let case = b.cube([x, y, z], [w, d, h - 6.], BODY);
        for i in 1..(w / 14.) as usize {
            let px = i as f32 * 14.;
            b.trace(case.front, &[[px, 3.], [px, h - 9.]], 0.6, Material::Metal);
        }
        b.slab([x - 4., y - 3., z + h - 6.], [w + 8., d + 8., 6.], 4., BODY);
    })
}

/// Shelves against the far right wall, with books and boxes.
pub fn shelves(at: V3, size: V3, rows: usize) -> Solid {
    let ([x, y, z], [w, d, h]) = (at, size);
    made(Tone::Wall, |b| {
        b.group(|b| {
            let case = b.cube([x, y, z], [w, d, h], BODY);
            let each = (h - 4.) / rows as f32;
            for row in 0..rows {
                let base = 3. + row as f32 * each;
                b.panel(case.front, [3., base], [w - 6., each - 4.], Material::Port, 0.25);
                let mut at = 5.;
                let mut k = row * 7 + 3;
                while at < w - 14. {
                    k = (k * 31 + 17) % 97;
                    let (wide, high) = (3.4 + (k % 4) as f32, (each - 9.) * (0.68 + (k % 5) as f32 * 0.07));
                    if k % 9 != 0 {
                        let light = [-0.5, -0.2, 0.15, 0.4][k % 4];
                        b.panel(case.front, [at, base], [wide, high], Material::Metal, light - 0.35);
                    }
                    at += wide + 0.7;
                }
            }
        });
    })
}

/// A floor lamp. Its shade shines when it is on.
pub fn lamp(at: V3) -> Solid {
    let [x, y, z] = at;
    let mut lamp = Solid::made(Voice::Quiet, Some(Tone::Wall), |b| {
        b.group(|b| {
            b.cylinder([x, y, z], 13., 2.5, BODY);
            b.tube(&[[x, y, z + 2.], [x, y, z + 128.]], 1.3, Material::Metal);
            let n = 40;
            b.loft(
                Axis::Z,
                &nexmap_art::solid::ring([x, y], 21., n),
                &nexmap_art::solid::ring([x, y], 14., n),
                z + 122.,
                z + 150.,
                BODY,
            );
        });
    });
    // The light in it, on the mains.
    let (low, high) = (project([x, y, z + 122.]), project([x, y, z + 150.]));
    let (r, top) = (21. * 1.2247, 14. * 1.2247);
    let mut shade: Vec<Pt> = arc([0., 0.], 1., 0., std::f32::consts::PI, 16)
        .iter()
        .map(|p| [low[0] + p[0] * r, low[1] + p[1] * r * 0.577])
        .collect();
    shade.extend(
        arc([0., 0.], 1., std::f32::consts::PI, std::f32::consts::TAU, 16)
            .iter()
            .map(|p| [high[0] + p[0] * top, high[1] + p[1] * top * 0.577]),
    );
    for k in [1., 0.72, 0.42] {
        let mid = [(low[0] + high[0]) / 2., (low[1] + high[1]) / 2.];
        let points =
            shade.iter().map(|p| [mid[0] + (p[0] - mid[0]) * k, mid[1] + (p[1] - mid[1]) * k]).collect();
        let mut light = Shape::new(points, Tone::Glow).clear(0.4).part(crate::page::Part::Picture);
        light.owner = 0;
        lamp.shapes.push(light);
    }
    lamp
}

/// A plant in a pot, with leaves as drawn strokes.
pub fn plant(at: V3, tall: f32) -> Solid {
    let [x, y, z] = at;
    let mut pot = made(Tone::Wall, |b| {
        let n = 32;
        let ring = nexmap_art::solid::ring;
        b.loft(Axis::Z, &ring([x, y], 10., n), &ring([x, y], 13.5, n), z, z + 24., BODY);
        b.disc(
            Face { o: [0., 0., z + 24.], u: [1., 0., 0.], v: [0., 1., 0.] },
            [x, y],
            11.,
            Material::Port,
            0.2,
            Line::None,
        );
    });
    let root = project([x, y, z + 24.]);
    let leaf = |turn: f32, long: f32, light: f32| {
        let (s, c) = turn.sin_cos();
        let tip = [root[0] + s * long, root[1] - c * long];
        let side = [c, s];
        let mid = |t: f32, w: f32| {
            [root[0] + (tip[0] - root[0]) * t + side[0] * w, root[1] + (tip[1] - root[1]) * t + side[1] * w]
        };
        let bend = s * long * 0.14;
        let points = [
            root,
            mid(0.3, long * 0.1 + bend * 0.4),
            mid(0.65, long * 0.12 + bend),
            tip,
            tip,
            mid(0.65, -long * 0.11 + bend),
            mid(0.3, -long * 0.08 + bend * 0.4),
            root,
        ];
        let vein = [root, mid(0.4, bend * 0.6), mid(0.85, bend * 0.8)];
        [
            Shape::new(smooth(&points), Tone::Cloth).shade(light).edge(Edge::Fine),
            Shape::new(stroke(&vein, |_| 0.7), Tone::Cloth).shade(light - 0.3),
        ]
    };
    for (turn, long, light) in [
        (-0.95, 0.72, 0.3),
        (0.95, 0.74, 0.3),
        (-0.5, 0.92, 0.5),
        (0.55, 0.9, 0.45),
        (0.04, 1., 0.62),
        (-1.25, 0.5, 0.7),
        (1.2, 0.5, 0.62),
        (-0.22, 0.66, 0.8),
        (0.36, 0.6, 0.74),
    ] {
        pot.shapes.extend(leaf(turn, long * tall, light));
    }
    pot.lo = [x - 14., y - 14., z];
    pot.hi = [x + 14., y + 14., z + 24. + tall];
    pot
}

/// A tree with a round crown, in a few clean shapes.
pub fn tree(at: V3, size: f32) -> Solid {
    let [x, y, z] = at;
    let foot = project(at);
    let put = |p: Pt| [foot[0] + p[0] * size, foot[1] + p[1] * size];
    let trunk: Vec<Pt> =
        [[-4., 1.], [-2.6, -24.], [-2., -52.], [3., -52.], [3.6, -24.], [5., 1.], [0.4, 3.2]]
            .map(put)
            .to_vec();
    let crown = |grow: f32, by: Pt| -> Vec<Pt> {
        let points: Vec<Pt> = [
            [-2., -34.],
            [-22., -36.],
            [-37., -48.],
            [-39., -66.],
            [-31., -82.],
            [-27., -98.],
            [-10., -110.],
            [8., -110.],
            [24., -101.],
            [33., -87.],
            [40., -70.],
            [37., -52.],
            [24., -38.],
        ]
        .iter()
        .map(|p| put([(p[0] - 2.) * grow + 2. + by[0], (p[1] + 72.) * grow - 72. + by[1]]))
        .collect();
        smooth(&points)
    };
    let shapes = vec![
        flat(
            &nexmap_art::solid::ring([x + 6. * size, y + 2. * size], 24. * size, 28),
            z + 0.1,
            Tone::Page,
            0.,
        )
        .clear(0.35),
        Shape::new(trunk, Tone::Cloth).shade(0.3).edge(Edge::Fine),
        Shape::new(crown(1., [0., 0.]), Tone::Cloth).shade(0.24).edge(Edge::Fine),
        Shape::new(crown(0.78, [-5., -5.]), Tone::Cloth).shade(0.42),
        Shape::new(crown(0.5, [-10., -14.]), Tone::Cloth).shade(0.6),
    ];
    let r = 12. * size;
    Solid { shapes, lo: [x - r, y - r, z], hi: [x + r, y + r, z + 112. * size] }
}

/// A low, clipped bush.
pub fn bush(at: V3, size: V3) -> Solid {
    let ([x, y, z], [w, d, h]) = (at, size);
    made(Tone::Cloth, |b| {
        b.group(|b| {
            let r = d.min(w) * 0.42;
            let n = 9;
            b.prism(Axis::Z, &round_rect(x, y, w, d, r, n), z, z + h - 5., BODY);
            b.loft(
                Axis::Z,
                &round_rect(x, y, w, d, r, n),
                &round_rect(x + 4., y + 4., w - 8., d - 8., r - 3., n),
                z + h - 5.,
                z + h,
                BODY,
            );
        });
    })
}

/// A window in one of the far walls, with the sky behind it. `along_x` for the wall on the
/// right.
pub fn window(at: V3, wide: f32, high: f32, along_x: bool) -> Vec<Shape> {
    let u: V3 = if along_x { [1., 0., 0.] } else { [0., 1., 0.] };
    let point = |a: f32, z: f32| project([at[0] + u[0] * a, at[1] + u[1] * a, at[2] + z]);
    let pane =
        |a0: f32, a1: f32, z0: f32, z1: f32| vec![point(a0, z0), point(a1, z0), point(a1, z1), point(a0, z1)];
    let mut out =
        vec![Shape::new(pane(-4., wide + 4., -4., high + 4.), Tone::Wall).shade(0.95).edge(Edge::Fine)];
    let half = wide / 2.;
    for a in [0., half + 1.5] {
        out.push(Shape::new(pane(a, a + half - 1.5, 0., high), Tone::Road).shade(0.1).edge(Edge::Faint));
        // The light on the glass.
        let (l, r) = (a + 3., a + half - 5.);
        let slant = vec![
            point(l, high * 0.45),
            point(l, high * 0.3),
            point(r, high * 0.92),
            point(r - 6., high - 1.),
        ];
        out.push(Shape::new(slant, Tone::Ink).clear(0.05));
    }
    out.push(Shape::new(pane(-7., wide + 7., -7., -4.), Tone::Wall).shade(1.).edge(Edge::Fine));
    out
}

/// A picture on a wall.
pub fn frame(at: V3, wide: f32, high: f32, along_x: bool, kind: usize) -> Vec<Shape> {
    let u: V3 = if along_x { [1., 0., 0.] } else { [0., -1., 0.] };
    let point = |a: f32, z: f32| project([at[0] + u[0] * a, at[1] + u[1] * a, at[2] + z]);
    let pane =
        |a0: f32, a1: f32, z0: f32, z1: f32| vec![point(a0, z0), point(a1, z0), point(a1, z1), point(a0, z1)];
    let mut out = vec![
        Shape::new(pane(0., wide, 0., high), Tone::Cloth).shade(0.2).edge(Edge::Fine),
        Shape::new(pane(3., wide - 3., 3., high - 3.), Tone::Wall).shade(1.),
    ];
    let hill = |points: &[Pt], light: f32| {
        Shape::new(
            points.iter().map(|p| point(3. + p[0] * (wide - 6.), 3. + p[1] * (high - 6.))).collect(),
            Tone::Cloth,
        )
        .shade(light)
    };
    match kind {
        0 => {
            out.push(hill(
                &[[0., 0.], [1., 0.], [1., 0.3], [0.7, 0.62], [0.45, 0.28], [0.25, 0.46], [0., 0.2]],
                0.5,
            ));
            out.push(hill(&arc([0.74, 0.78], 0.08, 0., 6., 12), 0.3));
        }
        _ => {
            out.push(hill(&[[0.2, 0.15], [0.8, 0.15], [0.8, 0.45], [0.2, 0.45]], 0.35));
            out.push(hill(&[[0.2, 0.55], [0.55, 0.55], [0.55, 0.85], [0.2, 0.85]], 0.62));
        }
    }
    out
}

/// A socket in the wall on the right, with one plug place for each lead.
pub fn socket(at: V3, count: usize) -> Solid {
    let [x, y, z] = at;
    Solid::made(Voice::Clear, None, |b| {
        b.group(|b| {
            let w = 14. * count as f32;
            let case = b.cube([x, y, z], [w, 1.4, 14.], Skin::Body);
            for i in 0..count {
                let c = [7. + 14. * i as f32, 7.];
                b.disc(case.front, c, 4.6, Material::Port, 0.3, Line::Fine);
                for side in [-1.7, 1.7] {
                    b.disc(case.front, [c[0] + side, c[1]], 0.8, Material::Port, 0., Line::None);
                }
            }
        });
    })
}

/// The power strip a cat can lie on: outlets in a row and a switch that shines.
pub fn strip(at: V3, long: f32) -> Solid {
    let [x, y, z] = at;
    Solid::made(Voice::Clear, None, |b| {
        b.group(|b| {
            let case = b.bevel([x, y, z], [long, 14., 7.], 1.2, Skin::Body);
            let count = ((long - 22.) / 13.) as usize;
            for i in 0..count {
                let c = [8. + i as f32 * 13., 7.];
                b.disc(case.top, c, 4.6, Material::Port, 0.3, Line::Fine);
                for side in [-1.7, 1.7] {
                    b.disc(case.top, [c[0] + side, c[1] - side * 0.4], 0.8, Material::Port, 0., Line::None);
                }
            }
            b.led(case.top, [long - 13., 3.4], [7., 7.], nexmap_art::LedKind::Power);
            b.rect(case.front, [4., 2.4], [16., 0.8], Material::Metal, 0.);
        });
    })
}
