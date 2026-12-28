//! Words on the gear itself: the display of a UPS, and the names on the fronts in a rack.

use gpui_kit::{Hsla, Path};
use nexmap_art::Pt;
use nexmap_running::page::{Shape, Solid, Tone};

use super::paint::Pen;
use crate::rack::letters::{Pen as Face, Stroke, write};

type Drawn = Vec<(Path, Hsla)>;

/// The minutes that are left, in the letters of the display. Says where that is, and how high.
pub fn display(
    pen: &Pen,
    ups: &Solid,
    node: u16,
    minutes: f32,
    level: f32,
    out: &mut Drawn,
) -> Option<(Pt, f32)> {
    // The glass is the largest dark face on its front.
    let glass = ups
        .shapes
        .iter()
        .filter(|s| {
            s.owner == node
                && matches!(
                    s.tone,
                    Tone::Art(nexmap_art::Material::Glass)
                        | Tone::Plate(nexmap_rack::faceplate::Material::Screen)
                )
        })
        .max_by(|a, b| {
            let area = |s: &Shape| {
                let b = s.bounds();
                (b[2] - b[0]) * (b[3] - b[1])
            };
            area(a).total_cmp(&area(b))
        });
    let [a, b, c, d] = <[Pt; 4]>::try_from(glass?.points.get(..4)?).ok()?;
    // Low left, low right, high right, high left.
    let low = a[1] + b[1] > c[1] + d[1];
    let [ll, lr, hl] = if low { [a, b, d] } else { [d, c, a] };
    let (u, v) = ([lr[0] - ll[0], lr[1] - ll[1]], [hl[0] - ll[0], hl[1] - ll[1]]);
    let on = |x: f32, y: f32| [ll[0] + u[0] * x + v[0] * y, ll[1] + u[1] * x + v[1] * y];
    let face = |x0: f32, y0: f32, x1: f32, y1: f32| vec![on(x0, y0), on(x1, y0), on(x1, y1), on(x0, y1)];
    let mut shapes = vec![Shape::new(face(0.03, 0.04, 0.97, 0.96), Tone::Art(nexmap_art::Material::Glass))];
    // The charge, as a bar along the foot.
    let share = (minutes / 40.).clamp(0.02, 1.);
    let tone = if minutes < 5. { Tone::Bad } else { Tone::Warning };
    if level > 0.5 {
        shapes.push(Shape::new(face(0.1, 0.12, 0.9, 0.2), Tone::Muted).clear(0.4));
        shapes.push(Shape::new(face(0.1, 0.12, 0.1 + 0.8 * share, 0.2), tone));
        let text = format!("{}", nexmap_running::lasts::whole(minutes));
        let (long, tall) = (u[0].hypot(u[1]), v[0].hypot(v[1]).max(1e-3));
        let unit = 0.74 * tall / long;
        let wide = write(&text, Face::Mono, 9., |_| {}) * unit;
        let put = |x: f32, y: f32| on(0.5 - wide / 2. + x * unit, 0.33 - y * 0.74);
        shapes.extend(letters(&text, Face::Mono, 9., put, tone, Tone::Art(nexmap_art::Material::Glass)));
    }
    pen.shapes(&shapes, out);
    Some((on(0.5, 1.), v[0].hypot(v[1])))
}

/// Words as shapes on a face. A letter with a hole in it gets the ground back there.
fn letters(
    text: &str,
    face: Face,
    most: f32,
    put: impl Fn(f32, f32) -> Pt,
    ink: Tone,
    ground: Tone,
) -> Vec<Shape> {
    let mut contours: Vec<Vec<Pt>> = Vec::new();
    write(text, face, most, |stroke| match stroke {
        Stroke::Move(x, y) => contours.push(vec![put(x, y)]),
        Stroke::Line(x, y) => {
            if let Some(run) = contours.last_mut() {
                run.push(put(x, y));
            }
        }
        Stroke::Curve((bx, by), (x, y)) => {
            if let Some(run) = contours.last_mut() {
                let (from, by, to) = (run.last().copied().unwrap_or_default(), put(bx, by), put(x, y));
                for i in 1..=5 {
                    let t = i as f32 / 5.;
                    let k = [(1. - t) * (1. - t), 2. * t * (1. - t), t * t];
                    run.push([0, 1].map(|n| k[0] * from[n] + k[1] * by[n] + k[2] * to[n]));
                }
            }
        }
        Stroke::Close => {}
    });
    let turn = |c: &[Pt]| -> f32 {
        (0..c.len())
            .map(|i| {
                let (a, b) = (c[i], c[(i + 1) % c.len()]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum()
    };
    let whole = contours.iter().map(|c| turn(c)).max_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap_or(1.);
    // Holes last, or they would be under the letter.
    let (holes, solid): (Vec<_>, Vec<_>) =
        contours.into_iter().partition(|c| turn(c).signum() != whole.signum());
    let solid = solid.into_iter().map(|c| Shape::new(c, ink));
    solid.chain(holes.into_iter().map(|c| Shape::new(c, ground))).collect()
}

/// The name of a unit on its own front.
pub fn plate(pen: &Pen, name: &str, [ll, lr, hl]: [Pt; 3], level: f32, out: &mut Drawn) {
    let (u, v) = ([lr[0] - ll[0], lr[1] - ll[1]], [hl[0] - ll[0], hl[1] - ll[1]]);
    let (long, tall) = (u[0].hypot(u[1]).max(1e-3), v[0].hypot(v[1]).max(1e-3));
    let size = 0.95;
    let unit = size * tall / long;
    let on = |x: f32, y: f32| [ll[0] + u[0] * x + v[0] * y, ll[1] + u[1] * x + v[1] * y];
    let put = |x: f32, y: f32| on(x * unit, 0.5 - size * 0.34 - y * size);
    let tone = if level > 0.5 { Tone::Ink } else { Tone::Muted };
    pen.shapes(
        &letters(
            name,
            Face::Sans,
            1.7 / unit,
            put,
            tone,
            Tone::Plate(nexmap_rack::faceplate::Material::Plate),
        ),
        out,
    );
}
