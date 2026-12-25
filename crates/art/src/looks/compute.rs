//! Servers, storage, racks and power.

use super::*;

pub fn server_tower(b: &mut Builder) {
    feet(b, [0., 0.], [20., 40.]);
    let case = b.bevel([0., 0., 1.2], [20., 40., 44.], 1.2, BODY);
    let f = case.front;
    b.led(f, [3.4, 38.], [3., 2.6], Power);
    b.led(f, [8.4, 38.], [3., 2.6], Activity);
    for i in 0..b.pick(2, 4, 4) {
        let h = b.pick(7., 3.6, 3.6);
        drive(b, f, [2.4, 20.6 + i as f32 * (h + 0.4)], [15.2, h], i != 1);
    }
    b.vents(f, [3., 4.], [14., 13.], b.pick(4, 5, 7));
    if b.high() {
        b.vents(case.side, [6., 8.], [14., 26.], 7);
    }
}

fn server_unit(b: &mut Builder, h: f32, drives: [usize; 2]) {
    rack_unit(b, [58., 40., h], 0., |b, case| {
        let f = case.front;
        b.led(f, [51.6, h * 0.55], [3.4, h * 0.22], Power);
        b.led(f, [51.6, h * 0.2], [3.4, h * 0.22], Activity);
        let [columns, rows] = if b.mid() { drives } else { [drives[0].min(4), 1] };
        let (w, tall) = (46. / columns as f32, (h - 2.4) / rows as f32);
        for i in 0..columns * rows {
            let at = [2.4 + (i % columns) as f32 * w, 1.2 + (i / columns) as f32 * tall];
            let live = b.high() || i % 3 == 0;
            if b.mid() {
                drive(b, f, at, [w * 0.94, tall * 0.9], live);
                if !b.high() {
                    let flat = w > tall;
                    let (x, y) = if flat { (w * 0.3, tall * 0.26) } else { (w * 0.2, tall * 0.34) };
                    let size = if flat { [w * 0.54, tall * 0.36] } else { [w * 0.52, tall * 0.44] };
                    b.vents(f, [at[0] + x, at[1] + y], size, if flat { 5 } else { 2 });
                }
            } else {
                b.rect(f, at, [w * 0.86, tall * 0.9], Port, 0.);
            }
        }
        if b.mid() {
            b.panel(case.top, [3., 5.], [52., 30.], BodyTop, -0.05);
            b.trace(case.top, &[[8., 12.], [22., 12.]], 0.9, Metal);
            b.trace(case.top, &[[8., 16.], [17., 16.]], 0.9, Metal);
        }
        if b.high() {
            b.vents(case.side, [6., h * 0.3], [28., h * 0.4], 14);
        }
    });
}

pub fn server_1u(b: &mut Builder) {
    server_unit(b, 8.4, [4, 1]);
}

pub fn server_2u(b: &mut Builder) {
    server_unit(b, 17., [8, 1]);
}

pub fn server_gpu(b: &mut Builder) {
    rack_unit(b, [54., 40., 31.], 0., |b, case| {
        let f = case.front;
        for i in 0..b.pick(2, 3, 3) {
            let x = b.pick(14., 9.6, 9.6) + i as f32 * b.pick(26., 17.2, 17.2);
            if b.mid() {
                fan(b, f, [x, 19.8], 7.8);
            } else {
                b.disc(f, [x, 19.4], 9.6, Port, 0., Line::None);
            }
        }
        b.led(f, [48., 3.4], [3.4, 3.], Power);
        for i in 0..b.pick(2, 4, 4) {
            let w = 44. / b.pick(2., 4., 4.);
            b.panel(f, [2.4 + i as f32 * w, 2.2], [w * 0.92, 6.], Body, 0.35);
        }
        b.rect(case.top, [6., 5.], [42., 30.], BodyTop, -0.12);
        for i in 0..b.pick(3, 4, 8) {
            let w = 40. / b.pick(3., 4., 8.);
            b.rect(
                case.top,
                [7. + i as f32 * w, 7.],
                [w * 0.74, 26.],
                if i == 1 { Accent } else { Metal },
                0.,
            );
        }
    });
}

pub fn server_blade(b: &mut Builder) {
    rack_unit(b, [54., 34., 46.], 0., |b, case| {
        let f = case.front;
        let columns = b.pick(5, 8, 8);
        let pitch = 50. / columns as f32;
        for i in 0..columns {
            let x = 2. + i as f32 * pitch;
            let out = i == columns - 3;
            b.panel(
                f,
                [x, 8.6],
                [pitch * 0.92, 35.],
                if out { Port } else { Body },
                if out { 0. } else { 0.4 },
            );
            if out || !b.mid() {
                continue;
            }
            b.vents(f, [x + pitch * 0.2, 13.], [pitch * 0.5, 20.], b.pick(2, 2, 3));
            b.led(f, [x + pitch * 0.28, 38.], [pitch * 0.34, 2.2], Activity);
        }
        b.vents(f, [3., 2.], [38., 4.6], b.pick(4, 10, 14));
        b.led(f, [46., 2.6], [4., 3.2], Power);
        if b.high() {
            b.vents(case.side, [6., 10.], [22., 26.], 9);
        }
    });
    // One blade on its way in.
    let pitch = 50. / b.pick(5., 8., 8.);
    let at = 2. + b.pick(2., 5., 5.) * pitch;
    let blade = b.bevel([at, 33.8, 8.8], [pitch * 0.9, 12., 34.4], 0.6, Skin::Of(Accent));
    b.trace(blade.front, &[[pitch * 0.45, 5.], [pitch * 0.45, 13.]], b.pick(1.8, 1.2, 1.), BodyTop);
}

pub fn server_mini(b: &mut Builder) {
    feet(b, [0., 0.], [34., 34.]);
    let case = b.slab([0., 0., 1.2], [34., 34., 11.], 5., BODY);
    let f = case.front;
    b.lamp(f, [27.6, 5.6], b.pick(1.8, 1.4, 1.3), Power);
    for i in 0..2 {
        b.rect(f, [7. + i as f32 * 7., 4.6], [5., 2.2], Port, 0.);
    }
    let top = case.top;
    b.disc(top, [17., 17.], 9., BodyTop, -0.15, Line::Fine);
    for i in 0..b.pick(3, 5, 7) {
        let n = b.pick(3., 5., 7.);
        let x = 17. - 6. + 12. * i as f32 / (n - 1.);
        let half = (81_f32 - (x - 17.).powi(2)).sqrt() * 0.78;
        b.trace(top, &[[x, 17. - half], [x, 17. + half]], b.pick(1.6, 1.1, 0.8), Port);
    }
}

// ---- storage --------------------------------------------------------------

pub fn storage_flash(b: &mut Builder) {
    rack_unit(b, [58., 32., 17.], 0., |b, case| {
        let f = case.front;
        b.panel(f, [2., 1.4], [54., 13.8], Port, 0.2);
        let count = b.pick(8, 16, 24);
        let pitch = 52.8 / count as f32;
        for i in 0..count {
            let x = 2.6 + i as f32 * pitch;
            let own = i == count / 3;
            b.rect(f, [x, 2.], [pitch * 0.8, 12.6], if own { Accent } else { Body }, 0.);
            if b.high() {
                b.rect(f, [x + pitch * 0.2, 11.6], [pitch * 0.4, 1.6], Metal, -0.3);
            }
        }
        b.led(f, [3., b.pick(4., 3., 3.)], [pitch * 0.6, 1.8], Power);
        bolt(b, case.top, [22., 7.], [14., 18.], Print);
    });
}

pub fn storage_jbod(b: &mut Builder) {
    // A drawer full of drives, pulled out and seen from above.
    b.bevel([0., 0., 0.], [46., 22., 26.], 0.8, BODY);
    let tray = b.bevel([2., 22., 1.6], [42., 26., 20.], 0.6, BODY);
    b.led(tray.front, [3., 14.], [3., 2.6], Power);
    b.led(tray.front, [7.4, 14.], [3., 2.6], Activity);
    b.trace(tray.front, &[[14., 9.], [28., 9.]], b.pick(2.4, 2., 1.8), Metal);
    b.rect(tray.top, [2., 2.], [38., 22.], Port, 0.);
    let (columns, rows) = b.pick((4, 2), (6, 3), (7, 4));
    let size = [37. / columns as f32, 21. / rows as f32];
    for i in 0..columns * rows {
        let at = [2.6 + (i % columns) as f32 * size[0], 2.6 + (i / columns) as f32 * size[1]];
        let own = i == columns + 1;
        b.rect(
            tray.top,
            at,
            [size[0] * 0.84, size[1] * 0.8],
            if own { Accent } else { Metal },
            if own { 0. } else { 0.3 },
        );
    }
}

pub fn storage_tape(b: &mut Builder) {
    let case = b.bevel([0., 0., 0.], [52., 30., 26.], 1., BODY);
    let f = case.front;
    // The window on to the reels, and the slot they go in by.
    glass(b, f, [3., 9.], [32., 14.]);
    for x in [11., 27.] {
        b.disc(f, [x, 16.], 5., Metal, 0.2, Line::None);
        b.disc(f, [x, 16.], 1.9, Accent, 0., Line::None);
        if b.high() {
            for k in 0..3 {
                b.disc(f, point([x, 16.], 3.4, k as f32 * 2.1), 0.7, Port, 0., Line::None);
            }
        }
    }
    b.trace(f, &[[9., 10.8], [29., 10.8]], b.pick(1.2, 0.8, 0.7), Accent);
    b.rect(f, [5., 3.], [28., 2.8], Port, 0.);
    b.led(f, [40., 18.], [3., 3.], Power);
    b.led(f, [45., 18.], [3., 3.], Activity);
    if b.mid() {
        b.vents(f, [39., 4.], [10., 10.], b.pick(4, 4, 5));
    }
}

pub fn storage_cabinet(b: &mut Builder) {
    let case = b.bevel([0., 0., 0.], [36., 28., 58.], 1., BODY);
    let f = case.front;
    b.panel(f, [2.6, 2.6], [30.8, 52.6], Port, 0.);
    let shelves = b.pick(4, 5, 5);
    let pitch = 51.4 / shelves as f32;
    for i in 0..shelves {
        let y = 3.4 + i as f32 * pitch;
        b.panel(f, [3.4, y], [29.2, pitch * 0.88], Body, 0.35);
        let count = b.pick(2, 8, 10);
        for k in 0..count {
            let w = 23. / count as f32;
            if b.mid() || k == 0 {
                let own = i == shelves - 2 && k == 1;
                let w = if b.mid() { w } else { 23. };
                b.rect(
                    f,
                    [4.6 + k as f32 * w, y + pitch * 0.14],
                    [w * 0.74, pitch * 0.6],
                    if own { Accent } else { Port },
                    0.,
                );
            }
        }
        b.led(f, [29.2, y + pitch * 0.32], [2., pitch * 0.26], if i == 0 { Power } else { Activity });
    }
}

pub fn nas_two_bay(b: &mut Builder) {
    feet(b, [0., 0.], [20., 30.]);
    let case = b.slab([0., 0., 1.2], [20., 30., 31.], 4., BODY);
    let f = case.front;
    b.panel(f, [3.2, 8.], [13.6, 19.6], Port, 0.2);
    for i in 0..2 {
        drive(b, f, [3.6 + i as f32 * 6.5, 8.6], [6., 18.4], true);
    }
    b.led(f, [4.2, 3.6], [2.8, 2.], Power);
}

pub fn nas_eight_bay(b: &mut Builder) {
    feet(b, [0., 0.], [46., 28.]);
    let case = b.slab([0., 0., 1.2], [46., 28., 27.], 3.4, BODY);
    let f = case.front;
    b.panel(f, [3., 5.8], [40., 18.6], Port, 0.2);
    let bays = b.pick(4, 8, 8);
    let pitch = 39. / bays as f32;
    for i in 0..bays {
        drive(b, f, [3.5 + i as f32 * pitch, 6.4], [pitch * 0.9, 17.4], i % 2 == 0 || b.high());
    }
    glass(b, f, [31., 1.4], [11., 3.4]);
    b.led(f, [4., 1.8], [2.8, 2.], Power);
}

pub fn nas_rack(b: &mut Builder) {
    rack_unit(b, [58., 32., 12.], 0., |b, case| {
        let f = case.front;
        b.led(f, [2., 6.6], [2.4, 2.4], Power);
        b.led(f, [2., 2.6], [2.4, 2.4], Link);
        for i in 0..4 {
            let x = 6. + i as f32 * 12.6;
            drive(b, f, [x, 1.4], [12., 8.8], true);
            if !b.high() {
                b.rect(f, [x + 3.6, 4.], [7., 3.4], Port, 0.);
            }
        }
    });
}

// ---- racks and patching ---------------------------------------------------

/// Things in a rack, from the floor up, between two sides.
fn shelf_gear(b: &mut Builder, x: f32, w: f32, y: [f32; 2], levels: &[(f32, f32)]) {
    for (i, (z, h)) in levels.iter().enumerate() {
        let unit =
            b.bevel([x, y[0], *z], [w, y[1] - y[0], *h], 0.5, if i == 1 { Skin::Of(Accent) } else { BODY });
        if i == 1 {
            b.trace(unit.front, &[[3., h / 2.], [w - 3., h / 2.]], h * 0.16, BodyTop);
            continue;
        }
        b.led(unit.front, [1.6, h * 0.36], [2., h * 0.3], if i == 0 { Power } else { Activity });
        if b.mid() {
            b.vents(unit.front, [6., h * 0.25], [w - 9., h * 0.5], b.pick(6, 6, 9));
        }
    }
}

pub fn rack_open(b: &mut Builder) {
    b.bevel([0., 0., 0.], [36., 26., 2.], 0.5, BODY);
    b.cube([2., 11., 2.], [3., 4., 56.], Skin::Of(Metal));
    b.cube([2., 11., 58.], [32., 4., 3.], Skin::Of(Metal));
    shelf_gear(b, 5., 26., [8., 19.], &[(7., 10.), (22., 5.), (31., 5.), (42., 9.)]);
    let near = b.cube([31., 11., 2.], [3., 4., 56.], Skin::Of(Metal));
    for i in 0..b.pick(0, 8, 14) {
        let pitch = 52. / b.pick(1., 8., 14.);
        b.disc(near.front, [1.5, 3. + i as f32 * pitch], 0.6, Port, 0., Line::None);
    }
}

pub fn rack_frame(b: &mut Builder) {
    let t = 2.6;
    let (w, d, h) = (34., 30., 58.);
    let post = |b: &mut Builder, x: f32, y: f32| {
        b.cube([x, y, 0.], [t, t, h], Skin::Of(Metal));
    };
    b.group(|b| {
        if b.mid() {
            post(b, 0., 0.);
            b.cube([t, 0., 0.], [w - 2. * t, t, t], Skin::Of(Metal));
            b.cube([0., t, 0.], [t, d - 2. * t, t], Skin::Of(Metal));
        }
        post(b, w - t, 0.);
        b.cube([w - t, t, 0.], [t, d - 2. * t, t], Skin::Of(Metal));
        shelf_gear(b, t, w - 2. * t, [t, d - t], &[(5., 11.), (20., 6.), (36., 10.)]);
        post(b, 0., d - t);
        b.cube([t, d - t, 0.], [w - 2. * t, t, t], Skin::Of(Metal));
        b.cube([0., 0., h], [w, t, t], Skin::Of(Metal));
        b.cube([0., t, h], [t, d - 2. * t, t], Skin::Of(Metal));
        b.cube([w - t, t, h], [t, d - 2. * t, t], Skin::Of(Metal));
        b.cube([0., d - t, h], [w, t, t], Skin::Of(Metal));
        post(b, w - t, d - t);
    });
}

pub fn rack_wall(b: &mut Builder) {
    b.cube([-7., -3., -6.], [50., 3., 50.], BODY);
    let case = b.bevel([0., 0., 0.], [36., 24., 36.], 1., BODY);
    let f = case.front;
    glass(b, f, [3., 3.], [30., 30.]);
    for (i, y) in [6., 14., 22.].into_iter().enumerate() {
        b.rect(f, [5.4, y], [25., 6.], Metal, -0.35);
        b.led(f, [6.6, y + 2.], [2., 2.], if i == 0 { Power } else { Activity });
        if b.mid() {
            for k in 0..6 {
                b.rect(f, [11. + k as f32 * 3.1, y + 1.6], [2.3, 2.8], Port, 0.);
            }
        }
    }
    if b.mid() {
        b.vents(case.side, [5., 25.], [14., 6.], 6);
        b.rect(f, [31., 16.], [1.2, 5.], Metal, 0.3);
    }
}

pub fn patch_48(b: &mut Builder) {
    let board = b.cube([0., 6., 0.], [62., 2.4, 26.], BODY);
    let f = board.front;
    let columns = b.pick(8, 12, 12);
    for (row, y) in [4., 8.6, 14.4, 19.].into_iter().enumerate() {
        if !b.mid() && row % 2 == 1 {
            continue;
        }
        let h = b.pick(7., 3.8, 3.8);
        if b.mid() {
            for c in 0..columns {
                let x = 5. + c as f32 * 4.2 + (c / 6) as f32 * 1.6;
                b.rect(f, [x, y], [3.2, h], Port, 0.);
            }
        } else {
            for c in 0..4 {
                b.rect(f, [5. + c as f32 * 13.2, y], [11.6, h], Port, 0.);
            }
        }
    }
    b.led(f, [57.8, 11.6], [2.4, 2.8], Link);
    for (at, land, m) in [(9., 6., Print), (30., 26., Accent), (47., 44., Print)] {
        b.tube(
            &curve([at, 9., 6.], [at, 18., 6.], [at, 16., -6.], [land, 26., -6.], b.pick(5, 9, 18)),
            0.9,
            m,
        );
    }
}

pub fn patch_fibre(b: &mut Builder) {
    rack_unit(b, [60., 26., 13.], 0., |b, case| {
        let f = case.front;
        let blocks = b.pick(3, 4, 4);
        let pitch = 54. / blocks as f32;
        for i in 0..blocks {
            let x = 3. + i as f32 * pitch;
            b.panel(f, [x, 1.8], [pitch * 0.9, 9.4], Metal, 0.35);
            if b.mid() {
                for k in 0..3 {
                    let at = [x + 1. + k as f32 * pitch * 0.28, 3.4];
                    b.rect(f, at, [pitch * 0.22, 6.2], if i == 1 { Accent } else { Print }, 0.);
                    b.rect(f, [at[0] + 0.5, 4.2], [pitch * 0.22 - 1., 1.8], Port, 0.);
                    b.rect(f, [at[0] + 0.5, 7.], [pitch * 0.22 - 1., 1.8], Port, 0.);
                }
            } else {
                b.rect(f, [x + 2., 3.6], [pitch * 0.66, 5.8], if i == 1 { Accent } else { Print }, 0.);
            }
        }
        b.led(f, [57.4, 5.4], [1.8, 2.4], Link);
        // The spare glass is kept in a coil.
        let c = [30., 13.];
        b.disc(case.top, c, 9.6, Print, 0., Line::None);
        b.disc(case.top, c, b.pick(7.6, 8.2, 8.6), BodyTop, 0., Line::None);
        if b.mid() {
            b.disc(case.top, c, 6.8, Accent, 0., Line::None);
            b.disc(case.top, c, 5.8, BodyTop, 0., Line::None);
        }
    });
}

pub fn patch_angled(b: &mut Builder) {
    // Two halves that meet in a point towards the viewer.
    for (from, to) in [([0., 2.], [30., 16.]), ([30., 16.], [60., 2.])] {
        let (dx, dy): (f32, f32) = (to[0] - from[0], to[1] - from[1]);
        let len = dx.hypot(dy);
        let plan = [from, [from[0], from[1] - 2.4], [to[0], to[1] - 2.4], to];
        b.prism(Axis::Z, &plan, 0., 18., BODY);
        let f = Face { o: [from[0], from[1], 0.], u: [dx / len, dy / len, 0.], v: [0., 0., 1.] };
        let columns = b.pick(4, 6, 6);
        let pitch = (len - 4.) / columns as f32;
        for c in 0..columns {
            for y in b.pick(&[5.][..], &[3., 10.][..], &[3., 10.][..]) {
                b.port(f, [2. + c as f32 * pitch, *y], [pitch * 0.78, b.pick(8., 5., 5.)]);
            }
        }
        if from[0] > 0. {
            b.led(f, [len - 3., 15.2], [2.2, 1.8], Link);
        }
    }
    for (at, y, land, m) in [(20., 12., 14., Accent), (43., 11., 46., Print)] {
        b.tube(
            &curve([at, y, 6.], [at, y + 9., 6.], [at, y + 8., -8.], [land, y + 16., -8.], b.pick(5, 9, 18)),
            0.9,
            m,
        );
    }
}

pub fn patch_wall_box(b: &mut Builder) {
    let f = upright(b, [0., 0.], [34., 38.], 3., [0., 9.], BODY);
    // Its door is open, so the splices show.
    b.mark(f, &round_rect(3., 7., 28., 28., 2., b.pick(2, 4, 6)), Port, 0.1, Line::Fine);
    for (i, r) in b.pick(&[8.5][..], &[10., 7.6, 5.2][..], &[10., 7.6, 5.2][..]).iter().enumerate() {
        b.disc(f, [17., 22.], *r, if i == 1 { Accent } else { Metal }, 0., Line::None);
        b.disc(f, [17., 22.], r - b.pick(1.8, 1.1, 0.9), Port, 0., Line::None);
    }
    b.rect(f, [8., 8.6], [18., 3.], Accent, 0.);
    b.lamp(f, [27.6, 3.6], b.pick(1.6, 1.2, 1.1), Link);
    for x in [9., 17., 25.] {
        b.tube(&[[x, 5., 0.], [x, 5., -13.]], 1.2, if x == 17. { Accent } else { Print });
    }
}

pub fn patch_punch_down(b: &mut Builder) {
    b.cube([-3., -2., -4.], [40., 2., 56.], BODY);
    let block = b.bevel([0., 0., 0.], [34., 8., 48.], 0.6, BODY);
    let f = block.front;
    let rows = b.pick(4, 10, 14);
    let pitch = 42. / rows as f32;
    for r in 0..rows {
        let y = 3. + r as f32 * pitch;
        for x in [3., 19.] {
            b.rect(f, [x, y], [12., pitch * 0.5], Port, 0.);
        }
    }
    b.lamp(f, [17., 45.6], b.pick(1.4, 1., 0.9), Link);
    for (i, z) in [10., 22., 34.].into_iter().enumerate() {
        let m = if i == 1 { Accent } else { Print };
        b.tube(
            &curve([9., 8.5, z], [9., 17., z], [4., 18., z - 9.], [-1., 15., -9.], b.pick(6, 10, 18)),
            0.8,
            m,
        );
    }
}

// ---- power ----------------------------------------------------------------

pub fn ups_rack(b: &mut Builder) {
    rack_unit(b, [58., 36., 17.], 0., |b, case| {
        let f = case.front;
        glass(b, f, [4., 4.], [15., 9.]);
        for i in 0..3 {
            b.led(f, [5.6 + i as f32 * 3., 5.8], [2.2, 5.4], Power);
        }
        for i in 0..2 {
            let x = 22. + i as f32 * 17.;
            b.panel(f, [x, 1.8], [15.6, 13.4], Body, 0.35);
            b.vents(f, [x + 2., 4.], [11.6, 8.6], b.pick(4, 5, 7));
        }
        bolt(b, case.top, [21., 7.], [17., 22.], Print);
    });
}

pub fn ups_block(b: &mut Builder) {
    let case = b.slab([0., 0., 0.], [54., 24., 9.], 4., BODY);
    b.led(case.front, [6., 3.], [3., 3.], Power);
    b.trace(case.front, &[[36., 4.4], [47., 4.4]], b.pick(1.8, 1.2, 1.), Metal);
    for i in 0..4 {
        let x = 12.4 + i as f32 * 10.;
        b.disc(case.top, [x, 11.], 4.2, BodyTop, -0.3, Line::Fine);
        if b.mid() {
            for dx in [-1.5, 1.5] {
                b.disc(case.top, [x + dx, 11.], 0.75, Port, 0., Line::None);
            }
        }
    }
    b.group(|b| {
        let plug = b.cylinder([42.4, 13., 9.], 4., 6.4, Skin::Of(Accent));
        b.disc(plug, [42.4, 13.], 1.7, BodyTop, 0., Line::None);
    });
    b.tube(
        &curve([54., 6., 4.], [66., 6., 4.], [62., -8., 0.], [74., -8., 0.], b.pick(6, 10, 18)),
        1.2,
        Port,
    );
}

pub fn ups_cabinet(b: &mut Builder) {
    let case = b.bevel([0., 0., 0.], [48., 28., 56.], 1., BODY);
    let f = case.front;
    for x in [2., 24.6] {
        b.panel(f, [x, 3.], [21.4, 50.], Body, 0.35);
        b.vents(f, [x + 3., 7.], [15.4, 14.], b.pick(4, 6, 9));
    }
    glass(b, f, [6., 34.], [13.4, 11.]);
    for i in 0..3 {
        b.led(f, [8. + i as f32 * 3.4, 36.6], [2.5, 6.], Power);
    }
    bolt(b, f, [29.6, 27.], [12., 21.], Print);
    if b.mid() {
        b.trace(f, &[[21.6, 24.], [21.6, 31.]], 1.2, Metal);
        b.trace(f, &[[26.6, 24.], [26.6, 31.]], 1.2, Metal);
        b.vents(case.side, [5., 40.], [18., 8.], 8);
    }
}

// ---- what runs on it ------------------------------------------------------

pub fn vm_desktop(b: &mut Builder) {
    ghost(b, |b| {
        b.slab([13., 17., 9.], [14., 9., 1.4], 2., BODY);
        b.cube([18.4, 19.6, 10.4], [3.2, 2.6, 4.4], Skin::Of(Metal));
        let screen = b.cube([7., 20., 14.6], [26., 2.6, 17.], BODY);
        glass(b, screen.front, [1.2, 1.4], [23.6, 14.2]);
        window(b, screen.front, [1.2, 1.4], [23.6, 14.2]);
    });
}

pub fn vm_group(b: &mut Builder) {
    ghost(b, |b| {
        for (i, [x, y, z]) in
            [[6.5, 6.5, 9.], [21., 6.5, 9.], [6.5, 21., 9.], [21., 21., 9.], [13.5, 13.5, 21.4]]
                .into_iter()
                .enumerate()
        {
            let skin = if i == 4 { Skin::Of(Accent) } else { BODY };
            let one = b.bevel([x, y, z], [12.4, 12.4, 12.], 0.8, skin);
            if i > 1 {
                b.trace(
                    one.front,
                    &[[2.6, 8.], [9.8, 8.]],
                    b.pick(1.5, 1.1, 0.9),
                    if i == 4 { BodyTop } else { Port },
                );
            }
        }
    });
}

pub fn container_group(b: &mut Builder) {
    for (i, (at, w)) in
        [([0., 0., 0.], 29.), ([31., 0., 0.], 29.), ([14., 0., 15.], 32.)].into_iter().enumerate()
    {
        let own = i == 2;
        let one = b.cube(at, [w, 24., 14.], if own { Skin::Of(Accent) } else { BODY });
        let ribs = b.pick(3, 7, 9);
        let pitch = (w - 4.) / ribs as f32;
        for k in 0..ribs {
            let x = 2. + (k as f32 + 0.25) * pitch;
            b.rect(one.front, [x, 2.], [pitch * 0.5, 10.], if own { Accent } else { Body }, -0.45);
        }
        if b.mid() {
            for y in [6., 12., 18.] {
                b.trace(one.side, &[[y, 1.6], [y, 12.4]], 0.8, if own { BodyTop } else { Metal });
            }
        }
        b.led(one.front, [2., 9.6], [3., 2.6], if own { Power } else { Activity });
    }
}

pub fn db_replicas(b: &mut Builder) {
    let base = plate(b, 62., 46.);
    for (from, to) in [([22., 29.], [50., 36.]), ([22., 29.], [50., 11.])] {
        b.trace(base, &[from, to], b.pick(2., 1.5, 1.3), Accent);
    }
    let one = |b: &mut Builder, c: Pt, r: f32, skin: Skin| {
        let tiers = b.pick(1, 3, 3);
        for i in 3 - tiers..3 {
            let (z, h) = if b.mid() { (2.4 + i as f32 * r * 0.72, r * 0.64) } else { (2.4, r * 2.08) };
            let top = b.cylinder([c[0], c[1], z], r, h, skin);
            let a = 0.27 * PI;
            let wall = Face {
                o: [c[0] + r * a.cos(), c[1] + r * a.sin(), z],
                u: [a.sin(), -a.cos(), 0.],
                v: [0., 0., 1.],
            };
            if i == 2 || b.high() {
                b.led(wall, [-1., r * 0.2], [2., r * 0.2], if i == 2 { Power } else { Activity });
            }
            if i == 2 && b.mid() {
                b.disc(top, c, r * 0.7, BodyTop, -0.12, Line::Fine);
            }
        }
    };
    one(b, [51., 10.], 7., BODY);
    one(b, [21., 18.], 13., BODY);
    one(b, [51., 34.], 7., BODY);
}

pub fn generic_rack(b: &mut Builder) {
    rack_unit(b, [58., 30., 11.], 0., |b, case| {
        let f = case.front;
        b.led(f, [3., 4.], [3., 3.], Power);
        b.led(f, [7.6, 4.], [3., 3.], Activity);
        ports(b, f, [14., 3.2], [20., 5.], [4, 1], 9);
        b.vents(f, [38., 3.], [17., 5.4], b.pick(4, 6, 8));
        star(b, case.top, [29., 15.], [16., 10.]);
    });
}

/// One node with four leads: any device at all.
fn star(b: &mut Builder, f: Face, c: Pt, [w, h]: Pt) {
    for (x, y) in [(-w, 0.), (w, 0.), (0., -h), (0., h)] {
        b.trace(f, &[c, [c[0] + x, c[1] + y]], b.pick(1.9, 1.4, 1.2), Print);
    }
    b.disc(f, c, 4., Accent, 0., Line::None);
}

pub fn generic_wall(b: &mut Builder) {
    b.cube([-5., -3., -5.], [42., 3., 48.], BODY);
    let case = b.bevel([0., 0., 0.], [32., 14., 38.], 1., BODY);
    let f = case.front;
    b.panel(f, [2.4, 2.4], [27.2, 33.], Body, 0.3);
    b.led(f, [5., 29.], [3., 3.], Power);
    b.led(f, [10., 29.], [3., 3.], Activity);
    star(b, f, [16., 15.], [9., 9.]);
}
