//! Pieces that several looks share, so that they read as one family.

use super::*;

/// An upright board with round corners, facing front. The face it returns is
/// measured in the model's own x and z.
pub fn upright(b: &mut Builder, [x, z]: Pt, [w, h]: Pt, r: f32, [y0, y1]: Pt, skin: Skin) -> Face {
    let n = b.pick(3, 5, 8);
    b.prism(Axis::Y, &round_rect(x, z, w, h, r, n), y0, y1, skin)
}

/// A face turned straight to the viewer, so that a circle on it is round.
pub fn facing(o: V3) -> Face {
    Face { o, u: [0.707, -0.707, 0.], v: [-0.408, -0.408, 0.816] }
}

/// A rack unit with its ears. What is drawn on it must be drawn by `on`, before
/// the near ear covers it.
pub fn rack_unit(b: &mut Builder, [w, d, h]: V3, z: f32, on: impl FnOnce(&mut Builder, Block)) {
    if b.mid() {
        b.cube([-4., d - 1.4, z], [4., 1.4, h], Skin::Of(Metal));
    }
    let case = b.bevel([0., 0., z], [w, d, h], 0.9, BODY);
    on(b, case);
    if b.mid() {
        let ear = b.cube([w, d - 1.4, z], [4., 1.4, h], Skin::Of(Metal));
        for y in [h * 0.22, h * 0.78] {
            b.disc(ear.front, [2., y], 0.8, Port, 0., Line::None);
        }
    }
}

/// Two rows of sockets, or one, in blocks.
pub fn ports(b: &mut Builder, f: Face, [x, y]: Pt, size: Pt, [columns, rows]: [usize; 2], bank: usize) {
    let bank = bank.max(1);
    let gaps = (columns.max(1) - 1) / bank;
    let pitch = [(size[0] - gaps as f32 * 1.2) / columns as f32, size[1] / rows as f32];
    for c in 0..columns {
        for r in 0..rows {
            let at = [x + c as f32 * pitch[0] + (c / bank) as f32 * 1.2, y + r as f32 * pitch[1]];
            b.port(f, at, [pitch[0] * 0.82, pitch[1] * 0.8]);
        }
    }
}

/// Two lanes passing each other: the sign of a switch.
pub fn lanes(b: &mut Builder, f: Face, [x, y]: Pt, [w, h]: Pt) {
    let t = b.pick(1.9, 1.4, 1.1) * (h / 10.).clamp(0.8, 1.6);
    for (from, to, at) in [(x, x + w, y + h * 0.2), (x + w, x, y + h * 0.8)] {
        let turn = if to > from { -h * 0.4 } else { h * 0.4 };
        b.trace(f, &[[from, at], [to, at]], t, Print);
        b.trace(f, &[[to + turn, at - h * 0.3], [to, at], [to + turn, at + h * 0.3]], t, Print);
    }
}

/// One way in and three ways out: the sign of a router.
pub fn routes(b: &mut Builder, f: Face, [x, y]: Pt, [w, h]: Pt) {
    let t = b.pick(1.9, 1.5, 1.2);
    let hub = [x + w * 0.27, y + h / 2.];
    b.trace(f, &[[x, hub[1]], hub], t, Print);
    for k in [0., 0.5, 1.] {
        let to = [x + w, y + h * k];
        b.trace(f, &[hub, [x + w * 0.52, to[1]], to], t, Print);
        if b.mid() {
            b.disc(f, to, 1.6, Print, 0., Line::None);
        }
    }
    b.disc(f, hub, 3., Accent, 0., Line::None);
}

/// Courses of brick, one of them live: the sign of a firewall.
pub fn bricks(b: &mut Builder, f: Face, [x, y]: Pt, [w, h]: Pt) {
    let (row, third) = (h / 3., w / 3.);
    b.panel(f, [x, y], [w, h], Body, 0.2);
    b.rect(f, [x + third / 2., y + row], [third, row], Accent, 0.);
    let t = b.pick(1.3, 0.9, 0.7);
    for k in [1., 2.] {
        b.trace(f, &[[x, y + row * k], [x + w, y + row * k]], t, Port);
    }
    let joints: &[(f32, f32)] = if b.mid() {
        &[(1., 0.), (2., 0.), (0.5, 1.), (1.5, 1.), (2.5, 1.), (1., 2.), (2., 2.)]
    } else {
        &[(1.5, 0.), (0.5, 1.), (1.5, 1.)]
    };
    for (at, course) in joints {
        let x = x + at * third;
        b.trace(f, &[[x, y + row * course], [x, y + row * (course + 1.)]], t, Port);
    }
}

/// A small wall that stands up, two courses of three bricks.
pub fn low_wall(b: &mut Builder, [x, y, z]: V3, w: f32) {
    let (third, h, d) = (w / 3., w * 0.2, w * 0.2);
    for row in 0..b.pick(1, 3, 3) {
        if !b.mid() {
            let wall = b.cube([x, y, z], [w, d, h * 3.], BODY);
            b.rect(wall.front, [third, h], [third, h], Accent, 0.);
            for k in [1., 2.] {
                b.rect(wall.front, [0., h * k - 0.5], [w, 1.], Port, 0.);
            }
            return;
        }
        let widths: &[f32] =
            if row % 2 == 0 { &[third, third, third] } else { &[third / 2., third, third, third / 2.] };
        let mut at = x;
        for (i, brick) in widths.iter().enumerate() {
            let skin = if row == 1 && i == 1 { Skin::Of(Accent) } else { BODY };
            b.bevel([at, y, z + row as f32 * h], [brick - 0.4, d, h - 0.4], 0.5, skin);
            at += brick;
        }
    }
}

/// A round stick aerial.
pub fn aerial(b: &mut Builder, [x, y, z]: V3, h: f32) {
    b.tube(&[[x, y, z], [x, y, z + h]], 1.4, Port);
}

/// The metal strip that industrial gear clips on to, seen on both sides of it.
pub fn din_rail(b: &mut Builder, from: f32, w: f32, z: f32) {
    let rail = b.cube([from, -2.4, z], [w, 2.4, 8.], Skin::Of(Metal));
    b.rect(rail.front, [0., 3.], [w, 2.], Metal, -0.5);
    if b.mid() {
        for at in [2.5, w - 6.] {
            b.rect(rail.front, [at, 3.2], [3.6, 1.6], Port, 0.);
        }
    }
}

/// A dark screen.
pub fn glass(b: &mut Builder, f: Face, at: Pt, size: Pt) {
    b.panel(f, at, size, Glass, 0.);
}

/// A line that rises and falls, for readings.
pub fn pulse(b: &mut Builder, f: Face, [x, y]: Pt, [w, h]: Pt, t: f32) {
    let line = [(0., 0.4), (0.25, 0.4), (0.38, 0.95), (0.55, 0.05), (0.68, 0.4), (1., 0.4)];
    let line: Vec<Pt> = line.iter().map(|(u, v)| [x + w * u, y + h * v]).collect();
    b.trace(f, &line, t, Accent);
}

/// A lightning bolt in a box.
pub fn bolt(b: &mut Builder, f: Face, [x, y]: Pt, [w, h]: Pt, m: Material) {
    let shape = [(0.62, 1.), (0., 0.44), (0.44, 0.44), (0.32, 0.), (1., 0.58), (0.55, 0.58)];
    let shape: Vec<Pt> = shape.iter().map(|(u, v)| [x + w * u, y + h * v]).collect();
    b.mark(f, &shape, m, 0., Line::None);
}

/// Head and shoulders.
pub fn person(b: &mut Builder, f: Face, [x, y]: Pt, s: f32, m: Material) {
    b.disc(f, [x, y + s * 0.62], s * 0.26, m, 0., Line::None);
    let mut body = arc([x, y - s * 0.12], s * 0.46, 0., PI, b.pick(8, 12, 20));
    body.push([x - s * 0.46, y - s * 0.3]);
    body.push([x + s * 0.46, y - s * 0.3]);
    b.mark(f, &body, m, 0., Line::None);
}

/// The front of an envelope.
pub fn envelope(b: &mut Builder, f: Face, [x, y]: Pt, [w, h]: Pt) {
    let t = b.pick(1.5, 1., 0.8) * (w / 24.).clamp(0.6, 1.6);
    b.trace(f, &[[x, y + h], [x + w / 2., y + h * 0.38], [x + w, y + h]], t, Print);
    if b.mid() {
        b.trace(f, &[[x, y], [x + w * 0.36, y + h * 0.5]], t * 0.7, Metal);
        b.trace(f, &[[x + w, y], [x + w * 0.64, y + h * 0.5]], t * 0.7, Metal);
    }
}

/// A machine that is not there in metal: something small in a clear case.
pub fn ghost(b: &mut Builder, draw: impl FnOnce(&mut Builder)) {
    let base = b.bevel([0., 0., 0.], [40., 40., 5.], 1., BODY);
    b.led(base.front, [4., 1.4], [3., 2.], Power);
    if b.mid() {
        b.vents(base.front, [14., 1.4], [22., 2.2], b.pick(8, 8, 12));
    }
    b.group(|b| {
        draw(b);
        b.fade(b.pick(0.16, 0.13, 0.13), Line::Hair, |b| {
            b.cube([3., 3., 7.], [34., 34., 30.], Skin::Of(Metal));
        });
    });
}

/// A round mast with a foot.
pub fn mast(b: &mut Builder, [x, y]: Pt, h: f32) {
    b.cylinder([x, y, 0.], 10., 2., BODY);
    b.tube(&[[x, y, 2.], [x, y, h]], 1.8, Metal);
}

/// A cabinet full of cards that lie down, each with a row of sockets.
pub fn card_cage(b: &mut Builder, [w, d, h]: V3, cards: usize, live: usize) -> Block {
    let case = b.bevel([0., 0., 0.], [w, d, h], 1., BODY);
    let f = case.front;
    let foot = h * 0.16;
    b.vents(f, [3., 2.], [w - 6., foot - 3.], b.pick(3, 8, 12));
    let pitch = (h - foot - 2.) / cards as f32;
    for i in 0..cards {
        let y = foot + i as f32 * pitch;
        let own = i == live;
        b.panel(
            f,
            [2., y],
            [w - 4., pitch * 0.86],
            if own { Accent } else { Body },
            if own { 0. } else { 0.35 },
        );
        b.led(f, [3.6, y + pitch * 0.25], [2.2, pitch * 0.36], if own { Power } else { Activity });
        let columns = b.pick(1, 8, 10);
        if b.mid() {
            for c in 0..columns {
                let x = 8. + c as f32 * (w - 12.) / columns as f32;
                b.rect(f, [x, y + pitch * 0.2], [(w - 12.) / columns as f32 * 0.72, pitch * 0.44], Port, 0.);
            }
        } else {
            b.rect(f, [9., y + pitch * 0.24], [w - 14., pitch * 0.36], Port, 0.);
        }
    }
    case
}
