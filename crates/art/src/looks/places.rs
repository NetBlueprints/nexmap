//! Buildings, factories, shops, meeting rooms and homes.

use super::*;

/// The piece of wall that wall gear hangs on.
fn wall(b: &mut Builder, [x, z]: Pt, [w, h]: Pt) {
    // Drawn close round the thing itself, so that the thing is what is seen.
    b.cube([x + 2.6, -3., z + 2.6], [w - 5.2, 3., h - 5.2], BODY);
}

// ---- factory --------------------------------------------------------------

pub fn plc_modular(b: &mut Builder) {
    din_rail(b, -8., 68., 12.);
    let widths = [14., 10., 10., 10.];
    let mut x = 0.;
    for (i, w) in widths.into_iter().enumerate() {
        let unit = b.bevel([x, 0., 0.], [w - 0.6, 24., 32.], 0.7, BODY);
        let f = unit.front;
        if i == 0 {
            b.panel(f, [2., 19.], [9.4, 9.4], Glass, 0.);
            b.led(f, [3.4, 24.6], [2.6, 2.4], Power);
            b.led(f, [7.4, 24.6], [2.6, 2.4], Activity);
            b.port(f, [3., 5.], [7.4, 6.4]);
            b.rect(f, [2., 14.4], [9.4, 2.2], Accent, 0.);
        } else {
            if b.mid() {
                for r in 0..b.pick(3, 4, 7) {
                    let h = 18. / b.pick(3., 4., 7.);
                    for c in 0..2 {
                        b.rect(f, [1.8 + c as f32 * 3.4, 3. + r as f32 * h], [2.4, h * 0.6], Port, 0.);
                    }
                }
                for c in 0..2 {
                    b.led(
                        f,
                        [2. + c as f32 * 3.4, 25.6],
                        [2., 2.4],
                        if c == i % 2 { Activity } else { Link },
                    );
                }
            } else {
                b.rect(f, [2., 4.], [5.4, 18.], Port, 0.);
            }
        }
        x += w;
    }
}

pub fn plc_compact(b: &mut Builder) {
    din_rail(b, -8., 58., 10.);
    let case = b.bevel([0., 0., 0.], [42., 20., 28.], 0.8, BODY);
    let f = case.front;
    for y in [2., 22.] {
        b.rect(f, [2.4, y], [37.2, 4.], Port, 0.);
        for i in 0..b.pick(4, 8, 12) {
            let w = 37.2 / b.pick(4., 8., 12.);
            b.rect(f, [2.4 + (i as f32 + 0.2) * w, y + 0.8], [w * 0.6, 2.4], Metal, 0.);
        }
    }
    b.rect(f, [2.4, 13.6], [14., 2.6], Accent, 0.);
    for i in 0..6 {
        b.led(f, [21. + i as f32 * 3.1, 14.], [2., 2.4], if i == 0 { Power } else { Activity });
    }
    b.port(f, [4., 7.4], [5., 4.4]);
}

pub fn plc_panel(b: &mut Builder) {
    let case = b.bevel([0., 0., 0.], [48., 9., 36.], 1., BODY);
    let f = case.front;
    glass(b, f, [3., 8.], [42., 25.]);
    // A tank, its level and a valve.
    b.rect(f, [8., 13.], [11., 15.], Metal, -0.3);
    b.rect(f, [8., 13.], [11., 8.], Accent, 0.);
    b.trace(f, &[[19., 15.], [28., 15.], [28., 24.], [39., 24.]], b.pick(1.8, 1.3, 1.1), BodyTop);
    b.disc(f, [28., 19.6], 2.6, BodyTop, 0., Line::None);
    for i in 0..b.pick(3, 5, 5) {
        b.rect(f, [5. + i as f32 * 6., 2.4], [4.4, 3.4], Metal, 0.);
    }
    b.lamp(f, [42., 4.2], b.pick(2., 1.5, 1.4), Power);
}

pub fn machine_robot(b: &mut Builder) {
    let base = b.slab([-13., -13., 0.], [26., 26., 4.], 4., BODY);
    b.led(base.front, [5., 1.2], [3., 1.8], Power);
    b.group(|b| {
        b.cylinder([0., 0., 4.], 9., 8., BODY);
        // Two links and a hand, each turning on a joint.
        let link = |b: &mut Builder, from: Pt, to: Pt, r: f32, x: [f32; 2], skin: Skin| {
            let (dx, dy): (f32, f32) = (to[0] - from[0], to[1] - from[1]);
            let a = dy.atan2(dx);
            let n = b.pick(6, 9, 16);
            let mut plan = arc(from, r, a + PI / 2., a + 1.5 * PI, n);
            plan.extend(arc(to, r * 0.8, a - PI / 2., a + PI / 2., n));
            b.prism(Axis::X, &plan, x[0], x[1], skin)
        };
        let low = link(b, [0., 15.], [-9., 41.], 5.4, [-5., 5.], Skin::Of(Accent));
        b.disc(low, [0., 15.], 2.6, BodyTop, 0., Line::Hair);
        let high = link(b, [-9., 41.], [22., 47.], 4.8, [0., 9.], BODY);
        b.disc(high, [-9., 41.], 2.8, Metal, 0., Line::Hair);
        b.tube(&[[4.5, 22., 45.], [4.5, 25., 36.]], 2.2, Metal);
        for x in [1.6, 7.4] {
            b.tube(&[[x, 25., 36.], [x, 26., 29.]], 1.1, Port);
        }
    });
    let part = b.bevel([0., 22., 0.], [10., 10., 9.], 0.7, BODY);
    b.lamp(part.front, [5., 4.6], b.pick(1.8, 1.4, 1.3), Activity);
}

pub fn machine_tool(b: &mut Builder) {
    let case = b.bevel([0., 0., 0.], [48., 30., 40.], 1.4, BODY);
    let f = case.front;
    glass(b, f, [4., 11.], [26., 24.]);
    // The spindle over the work.
    b.rect(f, [14.4, 25.], [5.6, 10.], Metal, 0.);
    b.mark(f, &[[15.4, 25.], [19., 25.], [17.8, 20.], [16.6, 20.]], Metal, 0.4, Line::None);
    b.rect(f, [9., 13.6], [16.4, 5.], Accent, 0.);
    b.panel(f, [33., 17.], [12., 18.], Body, 0.35);
    glass(b, f, [34.6, 26.], [8.8, 7.4]);
    b.led(f, [35., 21.4], [2.6, 2.4], Power);
    b.led(f, [39.4, 21.4], [2.6, 2.4], Activity);
    if b.mid() {
        b.trace(f, &[[31.4, 15.], [31.4, 30.]], 1.1, Metal);
        b.vents(f, [6., 3.], [36., 4.], b.pick(6, 8, 12));
    }
    b.group(|b| {
        b.tube(&[[43., 5., 40.], [43., 5., 46.]], 1.3, Metal);
        b.cylinder([43., 5., 46.], 2.8, 4., Skin::Of(Accent));
        b.cylinder([43., 5., 50.], 2.8, 4., BODY);
    });
}

pub fn machine_vehicle(b: &mut Builder) {
    for (x, y) in [(6., 27.), (34., 27.)] {
        b.cube([x, y, 0.], [9., 4., 7.], Skin::Of(Port));
    }
    b.cube([49., 6., 0.], [2.4, 9., 7.], Skin::Of(Port));
    let case = b.slab([0., 0., 3.], [50., 30., 11.], 5., BODY);
    b.led(case.front, [7., 4.4], [9., 2.4], Power);
    b.led(case.front, [34., 4.4], [9., 2.4], Activity);
    lanes(b, case.top, [8., 5.], [34., 6.]);
    let load = b.bevel([15., 3., 14.], [22., 18., 16.], 0.8, BODY);
    b.rect(load.front, [8.4, 0.], [5., 15.2], Accent, 0.);
    b.rect(load.top, [8.4, 0.], [5., 17.], Accent, 0.);
}

pub fn gateway_desktop(b: &mut Builder) {
    aerial(b, [6., 3., 11.], 23.);
    aerial(b, [30., 3., 11.], 23.);
    let case = b.slab([0., 0., 0.], [36., 30., 11.], 3., BODY);
    b.led(case.front, [5., 6.], [2.4, 2.4], Power);
    b.led(case.front, [5., 2.4], [2.4, 2.4], Activity);
    ports(b, case.front, [12., 2.8], [16., 5.4], [2, 1], 9);
    many_to_one(b, case.top, [5., 5.], [26., 20.]);
}

/// Small things on one side, one line out of the other.
fn many_to_one(b: &mut Builder, f: Face, [x, y]: Pt, [w, h]: Pt) {
    let t = b.pick(1.8, 1.4, 1.2);
    let c = [x + w * 0.62, y + h / 2.];
    for k in [0., 0.5, 1.] {
        b.trace(f, &[[x + 2., y + h * k], [x + w * 0.3, y + h * k], c], t, Print);
        b.disc(f, [x + 2., y + h * k], b.pick(2.2, 1.9, 1.8), Print, 0., Line::None);
    }
    b.trace(f, &[c, [x + w, c[1]]], t * 1.5, Accent);
    b.disc(f, c, 3.6, Accent, 0., Line::None);
}

pub fn gateway_rail(b: &mut Builder) {
    aerial(b, [9., 6., 34.], 18.);
    din_rail(b, -12., 42., 13.);
    let case = b.bevel([0., 0., 0.], [18., 26., 34.], 1., BODY);
    b.led(case.front, [3., 28.], [3., 2.8], Power);
    b.led(case.front, [8., 28.], [3., 2.8], Activity);
    b.port(case.front, [4., 17.], [9., 7.]);
    if b.mid() {
        for i in 0..4 {
            b.rect(case.front, [2.4 + i as f32 * 3.5, 4.], [2.6, 8.], Port, 0.);
        }
    } else {
        b.rect(case.front, [3., 4.], [12., 8.], Port, 0.);
    }
    many_to_one(b, case.side, [3., 8.], [20., 18.]);
}

pub fn gateway_outdoor(b: &mut Builder) {
    mast(b, [6., 0.], 50.);
    b.group(|b| {
        b.tube(&[[6., 9., 42.], [6., 9., 62.]], 1.8, BodyTop);
    });
    let f = upright(b, [-8., 14.], [28., 28.], 5., [4., 14.], BODY);
    many_to_one(b, f, [-4., 20.], [21., 16.]);
    b.lamp(f, [16., 17.6], b.pick(1.8, 1.4, 1.2), Power);
    b.waves([6., 9., 64.], &[6., 11.], b.pick(2.2, 1.8, 1.5), Print);
}

// ---- sensors and meters ---------------------------------------------------

/// A thermometer, part full.
fn thermometer(b: &mut Builder, f: Face, [x, y]: Pt, h: f32) {
    let r = h * 0.16;
    b.trace(f, &[[x, y + r], [x, y + h]], r * 1.2, Print);
    b.disc(f, [x, y + h], r * 0.6, Print, 0., Line::None);
    b.disc(f, [x, y + r], r * 1.14, Print, 0., Line::None);
    b.trace(f, &[[x, y + r], [x, y + h * 0.62]], r * 0.5, Accent);
    b.disc(f, [x, y + r], r * 0.72, Accent, 0., Line::None);
}

pub fn sensor_climate(b: &mut Builder) {
    wall(b, [-6., -6.], [38., 48.]);
    let f = upright(b, [0., 0.], [26., 36.], 5., [0., 7.], BODY);
    thermometer(b, f, [9., 10.], 20.);
    for i in 0..3 {
        b.trace(f, &[[15., 15. + i as f32 * 6.], [20.6, 15. + i as f32 * 6.]], b.pick(1.8, 1.3, 1.1), Metal);
    }
    b.lamp(f, [20., 5.4], b.pick(1.8, 1.3, 1.2), Activity);
    if b.mid() {
        b.vents(f, [6., 3.6], [10., 3.], b.pick(4, 4, 6));
    }
}

pub fn sensor_motion(b: &mut Builder) {
    wall(b, [-6., -4.], [40., 46.]);
    b.group(|b| {
        // A body that narrows, with a white lens that bulges.
        let front = [[4., 0.], [24., 0.], [28., 34.], [0., 34.]];
        let f = b.prism(Axis::Y, &front, 0., 8., BODY);
        let n = b.pick(6, 10, 18);
        let lens: Vec<Pt> = {
            let mut p = vec![[4., 16.], [24., 16.]];
            p.extend(arc([14., 18.], 10.6, 0., PI, n));
            p
        };
        b.mark(f, &lens, Metal, 0.35, Line::Hair);
        for k in 1..b.pick(2, 4, 5) {
            let x = 4. + 20. * k as f32 / b.pick(2., 4., 5.);
            b.trace(f, &[[x, 16.4], [x, 26.]], b.pick(1.1, 0.7, 0.5), Print);
        }
        b.lamp(f, [14., 8.6], b.pick(2., 1.5, 1.4), Activity);
        b.part_box([0., 8., 0.], [28., 9., 34.]);
        let view = facing([10., 12., 18.]);
        for r in [20., 27.] {
            b.trace(
                view,
                &arc([4., 2.], r, 0.98 * PI, 1.32 * PI, b.pick(6, 9, 14)),
                b.pick(2.2, 1.7, 1.4),
                Accent,
            );
        }
    });
}

pub fn sensor_contact(b: &mut Builder) {
    // A door standing a little open, with one half of the sensor on each side.
    b.cube([0., 0., 0.], [4., 6., 60.], BODY);
    b.cube([4., 0., 56.], [30., 6., 4.], BODY);
    b.cube([34., 0., 0.], [4., 6., 60.], BODY);
    b.group(|b| {
        let door = [[4., 6.], [4., 4.4], [32., 13.4], [32., 15.]];
        b.prism(Axis::Z, &door, 0., 55.4, BODY);
        let len = 28.0_f32.hypot(9.);
        let f = Face { o: [4., 6., 0.], u: [28. / len, 9. / len, 0.], v: [0., 0., 1.] };
        b.disc(f, [25., 26.], 1.8, Metal, 0., Line::Hair);
        b.rect(f, [20.6, 43.], [7., 10.], Accent, 0.);
    });
    let half = b.bevel([33.4, 6., 42.], [6., 4., 12.], 0.6, Skin::Of(Accent));
    b.lamp(half.front, [3., 8.4], b.pick(1.6, 1.2, 1.1), Activity);
}

pub fn sensor_probe(b: &mut Builder) {
    let case = b.slab([0., 0., 0.], [30., 22., 9.], 3., BODY);
    glass(b, case.top, [4., 6.], [14., 11.]);
    b.trace(case.top, &[[7., 11.4], [14., 11.4]], b.pick(2.4, 1.8, 1.6), Accent);
    b.lamp(case.top, [23., 11.4], b.pick(2.2, 1.7, 1.6), Activity);
    b.group(|b| {
        let lead = curve([15., 22., 4.], [15., 44., 4.], [44., 20., 0.8], [44., 38., 0.8], b.pick(8, 14, 26));
        b.tube(&lead, 1.1, Port);
        b.tube(&[[44., 37., 1.4], [44., 58., 1.4]], 1.9, Metal);
    });
}

pub fn sensor_smoke(b: &mut Builder) {
    b.group(|b| {
        let n = b.pick(20, 28, 48);
        b.cylinder([0., 0., 0.], 21., 4., BODY);
        b.cylinder([0., 0., 4.], 17., 3., Skin::Of(Port));
        let top = b.loft(Axis::Z, &ring([0., 0.], 19., n), &ring([0., 0.], 14., n), 7., 13., BODY);
        b.disc(top, [0., 0.], 6., BodyTop, -0.2, Line::Fine);
        b.lamp(top, [0., 0.], b.pick(2.4, 1.9, 1.8), Activity);
        let view = facing([-4., -4., 18.]);
        for x in [-6., 2., 10.] {
            let n = b.pick(8, 12, 20);
            let line: Vec<Pt> = (0..=n)
                .map(|i| i as f32 / n as f32)
                .map(|t| [x - 2. + 2.6 * (t * 2. * PI).sin(), 5. + 15. * t])
                .collect();
            b.trace(view, &line, b.pick(2.2, 1.7, 1.5), if x == 2. { Accent } else { Print });
        }
    });
}

pub fn meter_wall(b: &mut Builder) {
    wall(b, [-6., -6.], [42., 56.]);
    b.group(|b| {
        let n = b.pick(20, 28, 48);
        b.cube([3., 0., -2.], [24., 7., 14.], BODY);
        let f = b.prism(Axis::Y, &ring([15., 26.], 17., n), 0., 10., BODY);
        b.disc(f, [15., 26.], 13.6, BodyTop, 0., Line::Fine);
        glass(b, f, [6., 27.], [18., 6.4]);
        for i in 0..b.pick(3, 4, 5) {
            let w = 15. / b.pick(3., 4., 5.);
            b.rect(f, [7.6 + i as f32 * w, 28.6], [w * 0.6, 3.2], BodyTop, 0.);
        }
        bolt(b, f, [11.6, 15.4], [7., 9.6], Accent);
        b.lamp(f, [22., 20.], b.pick(1.8, 1.3, 1.2), Activity);
    });
}

pub fn meter_rail(b: &mut Builder) {
    din_rail(b, -11., 48., 13.);
    let case = b.bevel([0., 0., 0.], [26., 22., 36.], 0.9, BODY);
    let f = case.front;
    for y in [1.6, 30.6] {
        b.rect(f, [2., y], [22., 4.], Port, 0.);
        for i in 0..4 {
            b.rect(f, [3.2 + i as f32 * 5.4, y + 0.8], [3.4, 2.4], Metal, 0.);
        }
    }
    glass(b, f, [3., 19.], [20., 8.]);
    b.trace(f, &[[6., 23.], [18., 23.]], b.pick(2.4, 1.9, 1.7), BodyTop);
    bolt(b, f, [4., 7.6], [7., 9.4], Accent);
    b.led(f, [16., 10.6], [4., 3.], Activity);
}

pub fn charger_wall(b: &mut Builder) {
    wall(b, [-8., -10.], [44., 62.]);
    let f = upright(b, [0., 8.], [26., 36.], 7., [0., 10.], BODY);
    bolt(b, f, [8.6, 24.], [9., 14.], Accent);
    b.disc(f, [13., 15.6], 4.6, Port, 0., Line::Fine);
    b.led(f, [7., 40.], [12., b.pick(2., 1.4, 1.2)], Power);
    b.group(|b| {
        let n = b.pick(8, 14, 26);
        b.tube(&curve([13., 14., 14.], [13., 22., -26.], [32., 14., -26.], [32., 6., 14.], n), 1.6, Port);
        b.tube(&[[13., 10., 15.6], [13., 15., 14.]], 3., Print);
    });
}

pub fn charger_post(b: &mut Builder) {
    let foot = b.slab([-7., -6., 0.], [30., 26., 2.4], 3., BODY);
    b.trace(foot.top, &[[4., 4.], [26., 4.]], b.pick(1.8, 1.4, 1.2), Accent);
    let post = b.slab([0., 0., 2.4], [16., 13., 56.], 3., BODY);
    let f = post.front;
    glass(b, f, [2.6, 40.], [10.8, 11.]);
    b.led(f, [4., 44.4], [8., 2.4], Power);
    bolt(b, f, [4., 21.], [8.4, 13.4], Accent);
    b.group(|b| {
        b.cube([16., 4., 30.], [3., 5., 9.], Skin::Of(Port));
        b.tube(
            &curve([18., 7., 30.], [20., 10., 2.], [26., 0., 0.], [17.4, 3., 14.], b.pick(8, 14, 26)),
            1.4,
            Port,
        );
    });
}

// ---- doors ----------------------------------------------------------------

/// A padlock drawn flat.
fn padlock(b: &mut Builder, f: Face, [x, y]: Pt, s: f32, m: Material, hole: Material) {
    let mut hoop = vec![[x + s * 0.3, y + s * 0.5]];
    hoop.extend(arc([x, y + s * 0.62], s * 0.3, 0., PI, b.pick(6, 10, 18)));
    hoop.push([x - s * 0.3, y + s * 0.5]);
    b.trace(f, &hoop, s * 0.15, m);
    b.rect(f, [x - s * 0.5, y - s * 0.2], [s, s * 0.74], m, 0.);
    b.disc(f, [x, y + s * 0.18], s * 0.13, hole, 0., Line::None);
}

pub fn door_panel(b: &mut Builder) {
    wall(b, [-5., -5.], [46., 50.]);
    let case = b.bevel([0., 0., 0.], [36., 12., 40.], 1., BODY);
    let f = case.front;
    b.panel(f, [2.4, 2.4], [31.2, 35.], Body, 0.3);
    padlock(b, f, [11.6, 22.], 14., Accent, BodyTop);
    for i in 0..4 {
        b.led(f, [23., 28. - i as f32 * 5.6], [3., 2.8], if i == 0 { Power } else { Link });
        b.trace(
            f,
            &[[27.6, 29.4 - i as f32 * 5.6], [31.4, 29.4 - i as f32 * 5.6]],
            b.pick(1.6, 1.2, 1.),
            Metal,
        );
    }
    b.rect(f, [5., 5.6], [26., 3.6], Port, 0.);
}

pub fn door_reader(b: &mut Builder) {
    wall(b, [-7., -6.], [30., 48.]);
    let f = upright(b, [0., 0.], [16., 36.], 4., [0., 6.], BODY);
    b.led(f, [4., 30.], [8., b.pick(2.4, 1.8, 1.6)], Power);
    for r in [4., 7.6] {
        b.trace(f, &arc([5., 17.], r, -0.3 * PI, 0.3 * PI, b.pick(6, 9, 15)), b.pick(2., 1.5, 1.3), Print);
    }
    b.disc(f, [5., 17.], 1.8, Print, 0., Line::None);
    // A card held up to it.
    b.group(|b| {
        let card = upright(b, [-10., 3.], [22., 15.], 1.8, [16., 17.2], BODY);
        b.rect(card, [-8., 8.], [6.4, 7.], Accent, 0.);
        b.trace(card, &[[1., 13.], [9., 13.]], b.pick(1.6, 1.1, 1.), Metal);
        b.trace(card, &[[1., 9.6], [6.4, 9.6]], b.pick(1.6, 1.1, 1.), Metal);
    });
}

pub fn door_keypad(b: &mut Builder) {
    wall(b, [-6., -6.], [38., 48.]);
    let f = upright(b, [0., 0.], [26., 36.], 3., [0., 6.], BODY);
    glass(b, f, [3.4, 27.], [19.2, 5.6]);
    for i in 0..4 {
        let c = [7. + i as f32 * 4., 29.8];
        if i < 3 {
            b.disc(f, c, 1.1, BodyTop, 0., Line::None);
        } else {
            b.lamp(f, c, 1.1, Power);
        }
    }
    let (columns, rows) = b.pick((3, 3), (3, 4), (3, 4));
    let size = [19.8 / columns as f32, 21.4 / rows as f32];
    for i in 0..columns * rows {
        let at = [3.4 + (i % columns) as f32 * size[0], 3. + (i / columns) as f32 * size[1]];
        let own = i == 2;
        b.rect(f, at, [size[0] * 0.8, size[1] * 0.74], if own { Accent } else { Print }, 0.);
    }
}

pub fn door_lock(b: &mut Builder) {
    // The edge of a door, with the lock through it.
    b.cube([-12., 0., 0.], [34., 5., 56.], BODY);
    let f = upright(b, [-1., 14.], [13., 34.], 5., [5., 9.], BODY);
    b.disc(f, [5.5, 41.], 3.8, Accent, 0., Line::None);
    b.lamp(f, [5.5, 41.], b.pick(1.8, 1.4, 1.3), Power);
    if b.mid() {
        for i in 0..6 {
            b.disc(f, [3. + (i % 2) as f32 * 5., 27. + (i / 2) as f32 * 3.6], 1., Port, 0., Line::None);
        }
    }
    b.group(|b| {
        b.tube(&[[5.5, 9., 20.], [5.5, 14., 20.], [-11., 14., 20.]], 2.1, Metal);
    });
    b.cube([22., 1., 28.], [2.6, 3., 8.], Skin::Of(Metal));
}

pub fn intercom_door(b: &mut Builder) {
    wall(b, [-7., -6.], [34., 56.]);
    let f = upright(b, [0., 0.], [20., 44.], 3., [0., 5.], BODY);
    for i in 0..b.pick(3, 5, 6) {
        let h = 11. / b.pick(3., 5., 6.);
        b.trace(f, &[[5., 30. + i as f32 * h], [15., 30. + i as f32 * h]], h * 0.44, Port);
    }
    b.disc(f, [10., 18.], 6.2, Metal, 0., Line::Fine);
    b.disc(f, [10., 18.], 4.4, Accent, 0., Line::None);
    bell(b, f, [10., 18.], 4.6, BodyTop);
    b.lamp(f, [10., 6.6], b.pick(1.8, 1.4, 1.2), Power);
}

/// A bell.
fn bell(b: &mut Builder, f: Face, [x, y]: Pt, s: f32, m: Material) {
    let mut shape = vec![[x - s * 0.56, y - s * 0.3], [x + s * 0.56, y - s * 0.3], [x + s * 0.36, y]];
    shape.extend(arc([x, y + s * 0.18], s * 0.36, 0., PI, b.pick(5, 8, 14)));
    shape.push([x - s * 0.36, y]);
    b.mark(f, &shape, m, 0., Line::None);
    b.disc(f, [x, y - s * 0.46], s * 0.13, m, 0., Line::None);
}

pub fn intercom_video(b: &mut Builder) {
    wall(b, [-7., -6.], [36., 60.]);
    let f = upright(b, [0., 0.], [22., 48.], 3., [0., 5.], BODY);
    b.disc(f, [11., 39.6], 5.4, Port, 0., Line::Fine);
    b.disc(f, [11., 39.6], 3.2, Accent, -0.3, Line::None);
    b.lamp(f, [11., 39.6], 1.4, Power);
    glass(b, f, [3., 16.], [16., 14.6]);
    for i in 0..3 {
        b.trace(
            f,
            &[[5.4, 19.4 + i as f32 * 4.], [16., 19.4 + i as f32 * 4.]],
            b.pick(1.8, 1.4, 1.2),
            if i == 1 { Accent } else { Metal },
        );
    }
    for i in 0..3 {
        b.disc(f, [5.6 + i as f32 * 5.4, 8.6], 1.9, Print, 0., Line::None);
    }
}

pub fn intercom_indoor(b: &mut Builder) {
    wall(b, [-6., -6.], [56., 44.]);
    let f = upright(b, [0., 0.], [44., 32.], 3., [0., 5.], BODY);
    glass(b, f, [2.6, 6.], [31., 23.4]);
    person(b, f, [18., 13.], 18., Metal);
    for i in 0..3 {
        let c = [38.6, 24. - i as f32 * 7.4];
        if i == 0 {
            b.disc(f, c, 2.7, Accent, 0., Line::None);
        } else {
            b.disc(f, c, 2.2, Print, 0., Line::None);
        }
    }
    b.led(f, [16., 2.4], [5., 1.8], Power);
}

// ---- shops ----------------------------------------------------------------

pub fn pos_till(b: &mut Builder) {
    let drawer = b.bevel([0., 0., 0.], [44., 34., 10.], 0.8, BODY);
    b.panel(drawer.front, [2., 1.6], [40., 6.4], Body, 0.35);
    b.trace(drawer.front, &[[17., 4.6], [27., 4.6]], b.pick(1.8, 1.4, 1.2), Port);
    b.led(drawer.front, [36., 3.4], [3., 2.4], Power);
    b.group(|b| {
        b.cube([18., 8., 10.], [8., 5., 9.], Skin::Of(Metal));
        let back = [[12., 14.], [15., 14.], [7., 36.], [4., 36.]];
        b.prism(Axis::X, &back, 3., 37., BODY);
        let len = 8.0_f32.hypot(22.);
        let f = Face { o: [3., 15., 14.], u: [1., 0., 0.], v: [0., -8. / len, 22. / len] };
        glass(b, f, [1.8, 1.8], [30.4, len - 3.6]);
        for i in 0..b.pick(3, 6, 6) {
            let (w, h) = (b.pick(9., 6., 6.), b.pick(9., 6.6, 6.6));
            let c = b.pick(3, 3, 3);
            let at = [4. + (i % c) as f32 * (w + 0.8), 4.4 + (i / c) as f32 * (h + 1.4)];
            b.rect(f, at, [w * 0.86, h * 0.86], if i == 2 { Accent } else { Metal }, -0.2);
        }
        if b.mid() {
            b.trace(f, &[[24.4, 17.], [30., 17.]], 1.2, BodyTop);
            b.trace(f, &[[24.4, 13.], [28.6, 13.]], 1.2, Metal);
        }
    });
    b.group(|b| {
        let slip = b.bevel([37., 10., 10.], [9., 14., 9.], 0.6, BODY);
        b.rect(slip.top, [1.4, 6.], [6., 1.8], Port, 0.);
        b.prism(Axis::X, &[[16., 18.6], [16.6, 18.6], [13.6, 27.], [13., 27.]], 38.6, 44.4, BODY);
    });
}

pub fn pos_tablet(b: &mut Builder) {
    b.cylinder([20., 14., 0.], 12., 2., BODY);
    b.group(|b| {
        b.tube(&[[20., 14., 2.], [20., 12., 17.]], 2.2, Metal);
        let back = [[12., 13.], [14.4, 13.], [4.4, 35.], [2., 35.]];
        b.prism(Axis::X, &back, 2., 38., BODY);
        let len = 10.0_f32.hypot(22.);
        let f = Face { o: [2., 14.4, 13.], u: [1., 0., 0.], v: [0., -10. / len, 22. / len] };
        glass(b, f, [2., 1.8], [32., len - 3.6]);
        b.trace(f, &[[6., 17.], [16., 17.]], b.pick(2.2, 1.7, 1.5), BodyTop);
        b.trace(f, &[[6., 12.6], [13., 12.6]], b.pick(1.8, 1.3, 1.1), Metal);
        b.rect(f, [6., 5.], [24., 4.6], Accent, 0.);
        b.lamp(f, [30., 18.], b.pick(1.6, 1.2, 1.1), Power);
    });
    terminal(b, [32., 30., 0.], 0.62);
}

/// A card terminal lying down, its head a little up.
fn terminal(b: &mut Builder, [x, y, z]: V3, s: f32) {
    b.group(|b| {
        let side =
            [[y - 20. * s, z], [y + 20. * s, z], [y + 20. * s, z + 5. * s], [y - 20. * s, z + 13. * s]];
        b.prism(Axis::X, &side, x, x + 22. * s, BODY);
        let len = 40.0_f32.hypot(8.);
        let f =
            Face { o: [x, y + 20. * s, z + 5. * s], u: [s, 0., 0.], v: [0., -40. / len * s, 8. / len * s] };
        glass(b, f, [2.4, 24.], [17.2, 13.]);
        b.trace(f, &[[5.4, 30.4], [15., 30.4]], b.pick(2.4, 1.8, 1.5), Accent);
        for i in 0..b.pick(4, 9, 9) {
            let c = b.pick(2, 3, 3);
            let w = 17.2 / c as f32;
            let h = 18. / b.pick(2., 3., 3.);
            let at = [2.4 + (i % c) as f32 * w, 3.4 + (i / c) as f32 * h];
            b.rect(f, at, [w * 0.8, h * 0.7], Print, 0.);
        }
    });
}

pub fn pos_kiosk(b: &mut Builder) {
    let foot = b.slab([-4., -4., 0.], [32., 28., 2.6], 3., BODY);
    b.led(foot.front, [12., 0.6], [7., 1.4], Link);
    let post = b.bevel([2., 2., 2.6], [20., 14., 26.], 1., BODY);
    b.rect(post.front, [4., 17.], [12., 2.6], Port, 0.);
    b.rect(post.front, [6., 6.], [8., 7.], Port, 0.);
    b.group(|b| {
        let f = upright(b, [-3., 28.], [30., 40.], 3., [6., 12.], BODY);
        b.mark(f, &round_rect(-0.8, 30.2, 25.6, 35.6, 1.4, b.pick(2, 4, 6)), Glass, 0., Line::Fine);
        for i in 0..4 {
            let at = [2.6 + (i % 2) as f32 * 10., 45. + (i / 2) as f32 * 9.6];
            b.rect(f, at, [8.4, 8.], Metal, -0.2);
        }
        b.rect(f, [2.6, 34.], [18.4, 7.], Accent, 0.);
        b.lamp(f, [12., 66.8], b.pick(1.2, 0.8, 0.7), Power);
    });
}

pub fn pos_terminal(b: &mut Builder) {
    terminal(b, [0., 0., 0.], 1.5);
    b.group(|b| {
        // The card, part way in at the near end.
        let card = b.cube([5., 26., 2.6], [23., 14., 1.2], Skin::Of(Accent));
        b.rect(card.top, [3., 6.], [5., 4.], BodyTop, 0.);
        b.trace(card.top, &[[11., 3.4], [20., 3.4]], b.pick(1.6, 1.2, 1.), BodyTop);
    });
    let lamp = facing([31., 8., 14.]);
    b.lamp(lamp, [0., 0.], b.pick(1.8, 1.4, 1.3), Power);
}

// ---- screens and sound ----------------------------------------------------

/// A picture made of shapes: hills and a sun.
fn scenery(b: &mut Builder, f: Face, [x, y]: Pt, [w, h]: Pt) {
    let at = |u: f32, v: f32| [x + w * u, y + h * v];
    b.mark(f, &[at(0., 0.), at(0.62, 0.), at(0.32, 0.52)], Metal, -0.3, Line::None);
    b.mark(f, &[at(0.36, 0.), at(1., 0.), at(0.7, 0.7)], Accent, 0., Line::None);
    b.disc(f, at(0.24, 0.78), w.min(h) * 0.1, BodyTop, 0., Line::None);
}

pub fn sign_totem(b: &mut Builder) {
    b.slab([-5., -7., 0.], [40., 24., 2.6], 4., BODY);
    let f = upright(b, [0., 2.6], [30., 62.], 3., [0., 8.], BODY);
    b.mark(f, &round_rect(2.4, 12., 25.2, 49.6, 1.6, b.pick(2, 4, 6)), Glass, 0., Line::Fine);
    scenery(b, f, [2.4, 12.], [25.2, 26.]);
    b.trace(f, &[[6., 54.], [23., 54.]], b.pick(3., 2.6, 2.4), BodyTop);
    b.trace(f, &[[6., 48.], [18., 48.]], b.pick(2., 1.6, 1.4), Metal);
    b.lamp(f, [15., 7.4], b.pick(1.7, 1.3, 1.2), Power);
}

pub fn sign_wall(b: &mut Builder) {
    wall(b, [-6., -6.], [70., 48.]);
    let f = upright(b, [0., 0.], [58., 36.], 1.6, [0., 4.], BODY);
    glass(b, f, [1.6, 1.6], [54.8, 32.8]);
    scenery(b, f, [1.6, 1.6], [30., 32.8]);
    for i in 0..3 {
        b.trace(
            f,
            &[[36., 26. - i as f32 * 7.], [52. - i as f32 * 4., 26. - i as f32 * 7.]],
            b.pick(2.8, 2.2, 2.),
            BodyTop,
        );
    }
    b.led(f, [51., 2.4], [4., 1.6], Power);
}

pub fn sign_menu(b: &mut Builder) {
    b.group(|b| {
        for x in [8., 64.] {
            b.tube(&[[x, 2., 34.], [x, 2., 46.]], 1., Metal);
        }
        for i in 0..3 {
            let x = i as f32 * 24.;
            let f = upright(b, [x, 0.], [23., 34.], 1.4, [0., 4.], BODY);
            glass(b, f, [x + 1.4, 1.4], [20.2, 31.2]);
            if i == 1 {
                scenery(b, f, [x + 1.4, 1.4], [20.2, 22.]);
            } else {
                for k in 0..b.pick(3, 4, 4) {
                    let y = 6. + k as f32 * 6.;
                    b.trace(f, &[[x + 4., y], [x + 13., y]], b.pick(1.8, 1.4, 1.2), Metal);
                    b.trace(f, &[[x + 16., y], [x + 19.4, y]], b.pick(1.8, 1.4, 1.2), Accent);
                }
            }
            if i == 0 {
                b.led(f, [x + 9., 0.1], [4., 1.], Power);
            }
        }
    });
}

pub fn tv(b: &mut Builder) {
    // A low stand with a wide screen on it.
    let stand = b.bevel([0., 0., 0.], [66., 18., 11.], 0.8, BODY);
    b.panel(stand.front, [2., 1.6], [30., 7.6], Body, 0.35);
    b.panel(stand.front, [34., 1.6], [30., 7.6], Body, 0.35);
    b.cube([25., 6., 11.], [16., 7., 1.4], Skin::Of(Metal));
    b.cube([30., 8., 12.4], [6., 2.4, 3.], Skin::Of(Metal));
    let screen = b.cube([3., 8., 15.], [60., 3., 34.], BODY);
    glass(b, screen.front, [1.2, 2.2], [57.6, 30.6]);
    // Play.
    b.disc(screen.front, [30., 17.6], 8., BodyTop, -0.6, Line::None);
    b.mark(screen.front, &[[27.4, 12.8], [35., 17.6], [27.4, 22.4]], Accent, 0., Line::None);
    b.led(screen.front, [53., 0.5], [4., 1.2], Power);
}

pub fn conference_bar(b: &mut Builder) {
    b.slab([18., 2., 0.], [24., 10., 2.], 2., Skin::Of(Metal));
    let f = upright(b, [0., 2.], [60., 13.], 6., [0., 12.], BODY);
    b.mark(f, &round_rect(3., 3.6, 17., 9.8, 4., b.pick(3, 4, 6)), Port, 0.2, Line::None);
    b.mark(f, &round_rect(40., 3.6, 17., 9.8, 4., b.pick(3, 4, 6)), Port, 0.2, Line::None);
    if b.high() {
        for x in [6., 9.4, 12.8, 16.2, 43.6, 47., 50.4, 53.8] {
            for y in [6., 8.6, 11.2] {
                b.disc(f, [x, y], 0.6, Metal, -0.2, Line::None);
            }
        }
    }
    b.disc(f, [30., 8.5], 5.4, Port, 0., Line::Fine);
    b.disc(f, [30., 8.5], 3.4, Accent, -0.3, Line::None);
    b.lamp(f, [30., 8.5], 1.5, Power);
    b.waves([30., 6., 17.], &[7., 13.], b.pick(2.4, 1.9, 1.6), Print);
}

pub fn conference_cart(b: &mut Builder) {
    b.group(|b| {
        b.cube([-10., -8., 1.6], [40., 3., 2.4], Skin::Of(Metal));
        b.cube([-10., 12., 1.6], [40., 3., 2.4], Skin::Of(Metal));
        b.cube([8., -6., 1.6], [4., 20., 2.4], Skin::Of(Metal));
        for (x, y) in [(-10., 12.), (27., 12.), (27., -8.)].into_iter().take(b.pick(2, 3, 3)) {
            b.cube([x, y, 0.], [3., 3., 1.6], Skin::Of(Port));
        }
        b.cube([8., 0., 4.], [4., 4., 26.], Skin::Of(Metal));
    });
    let screen = b.cube([-20., 4., 28.], [60., 3.4, 35.], BODY);
    let f = screen.front;
    glass(b, f, [1.6, 1.6], [56.8, 31.8]);
    // Four people, each in a corner.
    for i in 0..4 {
        let at = [3.4 + (i % 2) as f32 * 27., 3.4 + (i / 2) as f32 * 14.6];
        let own = i == 2;
        b.rect(f, at, [25.4, 13.2], if own { Accent } else { Metal }, if own { 0. } else { -0.55 });
        person(b, f, [at[0] + 12.7, at[1] + 4.], 11., if own { BodyTop } else { Metal });
    }
    b.group(|b| {
        let eye = b.bevel([4., 5., 63.], [12., 5., 5.], 1., BODY);
        b.lamp(eye.front, [6., 2.4], b.pick(1.8, 1.5, 1.4), Power);
    });
}

pub fn conference_table(b: &mut Builder) {
    b.group(|b| {
        let n = b.pick(20, 28, 48);
        b.cylinder([0., 0., 0.], 19., 3., BODY);
        let top = b.loft(Axis::Z, &ring([0., 0.], 19., n), &ring([0., 0.], 16., n), 3., 7., BODY);
        b.disc(top, [0., 0.], 13., Port, 0.1, Line::None);
        if b.mid() {
            for (r, count) in
                b.pick(&[][..], &[(10.4, 12), (7., 8)][..], &[(11., 20), (8.6, 16), (6.2, 12)][..])
            {
                for i in 0..*count {
                    b.disc(
                        top,
                        point([0., 0.], *r, i as f32 * TAU / *count as f32),
                        0.75,
                        Metal,
                        -0.1,
                        Line::None,
                    );
                }
            }
        }
        b.disc(top, [0., 0.], 4.2, BodyTop, 0., Line::None);
        // A microphone.
        let view = facing([0., 0., 16.]);
        b.trace(
            view,
            &arc([0., 4.], 7., 1.04 * PI, 1.96 * PI, b.pick(8, 12, 20)),
            b.pick(2.2, 1.7, 1.5),
            Print,
        );
        b.trace(view, &[[0., -3.], [0., -8.]], b.pick(2.4, 1.9, 1.7), Print);
        b.mark(view, &round_rect(-3.8, -0.6, 7.6, 14.6, 3.7, b.pick(4, 6, 10)), Accent, 0., Line::None);
        b.lamp(top, point([0., 0.], 14.4, 0.25 * PI), b.pick(1.6, 1.2, 1.1), Power);
    });
}

fn projector(b: &mut Builder, z: f32) {
    let case = b.slab([0., 0., z], [44., 32., 13.], 4., BODY);
    let f = case.front;
    b.disc(f, [12.6, 6.6], 5.4, Metal, 0., Line::Fine);
    b.disc(f, [12.6, 6.6], 4., Port, 0., Line::None);
    b.disc(f, [12.6, 6.6], 2.4, Accent, 0., Line::None);
    b.vents(f, [23., 3.6], [15., 6.], b.pick(4, 6, 9));
    b.led(case.top, [33., 5.], [4., 3.], Power);
    if b.mid() {
        b.disc(case.top, [35., 13.], 2.6, Metal, 0., Line::Fine);
        b.vents(case.side, [6., 3.6], [19., 5.6], b.pick(6, 7, 10));
    }
}

/// Light spreading from a point near the lens, drawn on its own.
fn throw(b: &mut Builder, c: V3) {
    b.group(|b| {
        b.fade(0.3, Line::None, |b| {
            b.part_box(c, [c[0] + 0.1, c[1] + 28., c[2] + 0.1]);
            let f = Face { o: c, u: [1., 0., 0.], v: [0., 1., 0.] };
            b.mark(f, &[[-3., 0.], [3., 0.], [13., 26.], [-13., 26.]], Accent, 0.3, Line::None);
        });
    });
}

pub fn projector_table(b: &mut Builder) {
    feet(b, [0., 0.], [44., 32.]);
    projector(b, 1.2);
    throw(b, [12.6, 33., 7.8]);
}

pub fn projector_ceiling(b: &mut Builder) {
    projector(b, 0.);
    b.group(|b| {
        b.cube([14., 9., 13.], [16., 14., 2.], Skin::Of(Metal));
        b.tube(&[[22., 16., 15.], [22., 16., 34.]], 2.2, Metal);
        b.slab([10., 6., 34.], [24., 20., 3.], 3., BODY);
    });
    throw(b, [12.6, 33., 6.6]);
}

pub fn box_top(b: &mut Builder) {
    let case = b.slab([0., 0., 0.], [42., 26., 8.], 3., BODY);
    glass(b, case.front, [5., 2.], [15., 4.2]);
    b.led(case.front, [7., 3.2], [8., 1.8], Power);
    play(b, case.top, [21., 13.], 7.);
    b.group(|b| {
        // Its remote.
        let remote = b.slab([49., 8., 0.], [9., 28., 3.], 3., BODY);
        b.disc(remote.top, [4.5, 21.], 2.6, Print, 0., Line::None);
        b.disc(remote.top, [4.5, 21.], 1.1, Accent, 0., Line::None);
        for i in 0..b.pick(2, 6, 6) {
            let c = [3. + (i % 2) as f32 * 3., 5. + (i / 2) as f32 * 4.];
            b.disc(remote.top, c, 1., Port, 0., Line::None);
        }
    });
}

/// The sign for playing something.
fn play(b: &mut Builder, f: Face, [x, y]: Pt, r: f32) {
    b.disc(f, [x, y], r, Print, 0., Line::None);
    b.disc(f, [x, y], r * 0.8, BodyTop, 0., Line::None);
    b.mark(
        f,
        &[[x - r * 0.28, y - r * 0.46], [x + r * 0.5, y], [x - r * 0.28, y + r * 0.46]],
        Accent,
        0.,
        Line::None,
    );
}

pub fn box_stick(b: &mut Builder) {
    b.group(|b| {
        let plug = b.cube([5., 40., 1.4], [12., 9., 5.], Skin::Of(Metal));
        b.rect(plug.front, [1.6, 1.4], [8.8, 2.4], Port, 0.);
        let case = b.slab([0., 0., 0.], [22., 40., 8.], 5., BODY);
        play(b, case.top, [11., 24.], 6.6);
        b.lamp(case.top, [11., 8.], b.pick(1.8, 1.4, 1.3), Power);
        b.tube(
            &curve([11., 0., 4.], [11., -14., 4.], [24., -12., 0.8], [30., -22., 0.8], b.pick(6, 10, 18)),
            1.,
            Port,
        );
    });
}

pub fn player_box(b: &mut Builder) {
    feet(b, [0., 0.], [40., 28.]);
    let case = b.bevel([0., 0., 1.2], [40., 28., 7.], 0.9, BODY);
    b.led(case.front, [4., 2.4], [2.6, 2.4], Power);
    b.rect(case.front, [11., 2.2], [6., 2.8], Port, 0.);
    b.rect(case.front, [20., 2.2], [6., 2.8], Port, 0.);
    b.port(case.front, [30., 1.6], [6., 4.]);
    // A small screen on its lid shows what it plays.
    b.group(|b| {
        let f = upright(b, [6., 8.2], [28., 19.], 1.4, [10., 12.4], BODY);
        glass(b, f, [7.4, 9.6], [25.2, 16.2]);
        b.mark(f, &[[16., 12.6], [26., 17.7], [16., 22.8]], Accent, 0., Line::None);
    });
}

pub fn player_rack(b: &mut Builder) {
    rack_unit(b, [58., 28., 13.], 0., |b, case| {
        let f = case.front;
        b.led(f, [3., 5.], [2.6, 2.8], Power);
        glass(b, f, [8., 3.], [22., 7.4]);
        for (i, h) in [2., 4., 5.4, 3., 4.4, 2.4].into_iter().enumerate() {
            b.rect(f, [10.4 + i as f32 * 3., 4.], [2., h], Accent, 0.);
        }
        b.disc(f, [38., 6.6], 4., Metal, 0., Line::Fine);
        b.trace(f, &[[38., 6.6], [40.4, 9.]], b.pick(1.4, 1., 0.9), Port);
        for i in 0..3 {
            b.disc(f, [46. + i as f32 * 4., 6.6], 1.4, Print, 0., Line::None);
        }
        play(b, case.top, [29., 14.], 8.);
    });
}

pub fn speaker_ceiling(b: &mut Builder) {
    b.group(|b| {
        let n = b.pick(20, 28, 48);
        b.cylinder([0., 0., 0.], 15., 8., Skin::Of(Metal));
        b.cylinder([0., 0., 8.], 20., 2.4, BODY);
        let top = Face { o: [0., 0., 10.4], u: [1., 0., 0.], v: [0., -1., 0.] };
        b.mark(top, &ring([0., 0.], 16.6, n), Port, 0.1, Line::Fine);
        for r in b.pick(&[13., 8.][..], &[14., 10.6, 7.2][..], &[14.6, 12., 9.4, 6.8][..]) {
            b.disc(top, [0., 0.], *r, Metal, 0., Line::None);
            b.disc(top, [0., 0.], r - b.pick(2., 1.5, 1.2), Port, 0.1, Line::None);
        }
        b.disc(top, [0., 0.], 4., Accent, 0., Line::None);
        b.lamp(top, point([0., 0.], 18.3, 1.75 * PI), b.pick(1.4, 1., 0.9), Power);
    });
    b.waves([0., 0., 17.], &[9., 16.], b.pick(2.4, 1.9, 1.6), Print);
}

pub fn speaker_horn(b: &mut Builder) {
    mast(b, [0., -6.], 34.);
    b.group(|b| {
        let n = b.pick(20, 28, 44);
        let c = [0., 36.];
        b.prism(Axis::Y, &ring(c, 7., n), -10., -1., BODY);
        for ((r0, y0), (r1, y1)) in [((5., -1.), (8., 8.)), ((8., 8.), (17., 22.))] {
            b.loft(Axis::Y, &ring(c, r0, n), &ring(c, r1, n), y0, y1, BODY);
        }
        let f = b.prism(Axis::Y, &ring(c, 18., n), 22., 24., BODY);
        b.disc(f, c, 15.6, Port, 0.1, Line::Fine);
        b.disc(f, c, 11., Port, 0.5, Line::None);
        b.disc(f, c, 6., Accent, 0., Line::None);
        b.lamp(f, c, 2., Activity);
    });
}

pub fn speaker_column(b: &mut Builder) {
    wall(b, [-7., -5.], [28., 66.]);
    let case = b.slab([0., 0., 0.], [14., 11., 56.], 3., BODY);
    let f = case.front;
    b.panel(f, [2.4, 4.], [9.2, 48.], Port, 0.1);
    for i in 0..b.pick(4, 5, 5) {
        let pitch = 46. / b.pick(4., 5., 5.);
        let c = [7., 5. + pitch * (i as f32 + 0.5)];
        b.disc(f, c, 3.7, Metal, -0.2, Line::None);
        b.disc(f, c, 1.7, if i == 2 { Accent } else { Port }, 0., Line::None);
    }
    b.led(f, [5.6, 1.2], [2.8, 1.6], Power);
}

// ---- home -----------------------------------------------------------------

/// The lit ring on top of a speaker that listens.
fn listening(b: &mut Builder, r: f32, z: f32) {
    let top = Face { o: [0., 0., z], u: [1., 0., 0.], v: [0., -1., 0.] };
    b.disc(top, [0., 0.], r * 0.84, Accent, 0., Line::None);
    b.disc(top, [0., 0.], r * b.pick(0.64, 0.7, 0.72), BodyTop, 0., Line::None);
    for k in 0..4 {
        b.lamp(top, point([0., 0.], r * 0.36, k as f32 * PI / 2.), b.pick(1.6, 1.1, 1.), Activity);
    }
}

/// Fabric: dots in rows round a drum.
fn weave(b: &mut Builder, r: f32, [z0, z1]: Pt) {
    let (rows, per) = b.pick((2, 5), (4, 7), (6, 11));
    for i in 0..rows * per {
        let a = 0.02 * PI + 0.46 * PI * (i % per) as f32 / (per - 1) as f32;
        let z = z0 + (z1 - z0) * (i / per) as f32 / (rows - 1) as f32;
        let wall = Face { o: [r * a.cos(), r * a.sin(), z], u: [a.sin(), -a.cos(), 0.], v: [0., 0., 1.] };
        b.rect(wall, [-0.8, -0.6], [1.6, 1.2], Port, 0.25);
    }
}

pub fn assistant_round(b: &mut Builder) {
    b.group(|b| {
        let n = b.pick(20, 28, 48);
        b.cylinder([0., 0., 0.], 18., 2., Skin::Of(Port));
        b.loft(Axis::Z, &ring([0., 0.], 19., n), &ring([0., 0.], 20., n), 2., 11., BODY);
        weave(b, 20., [4., 9.]);
        b.loft(Axis::Z, &ring([0., 0.], 20., n), &ring([0., 0.], 16.6, n), 11., 14., BODY);
        listening(b, 16.6, 14.);
    });
}

pub fn assistant_tall(b: &mut Builder) {
    b.group(|b| {
        let n = b.pick(20, 28, 48);
        b.cylinder([0., 0., 0.], 13., 40., BODY);
        weave(b, 13., [4., 22.]);
        b.loft(Axis::Z, &ring([0., 0.], 13., n), &ring([0., 0.], 11.6, n), 40., 42., BODY);
        listening(b, 11.6, 42.);
    });
}

pub fn assistant_display(b: &mut Builder) {
    b.group(|b| {
        b.prism(Axis::X, &[[-8., 0.], [16., 0.], [8., 9.], [-2., 9.]], 8., 36., Skin::Of(Metal));
        let back = [[13., 6.], [16., 6.], [7., 34.], [4., 34.]];
        b.prism(Axis::X, &back, 0., 44., BODY);
        let len = 9.0_f32.hypot(28.);
        let f = Face { o: [0., 16., 6.], u: [1., 0., 0.], v: [0., -9. / len, 28. / len] };
        glass(b, f, [2., 2.], [40., len - 4.]);
        let c = [13., 15.];
        b.disc(f, c, 5.6, BodyTop, 0., Line::None);
        b.disc(f, c, 4.2, Glass, 0., Line::None);
        b.trace(f, &[[13., 18.], [13., 15.], [15.6, 13.6]], b.pick(1.4, 1.1, 1.), BodyTop);
        b.trace(f, &[[23., 19.], [36., 19.]], b.pick(2.2, 1.7, 1.5), BodyTop);
        b.rect(f, [23., 8.], [13., 6.], Accent, 0.);
        b.lamp(f, [22., len - 1.], b.pick(0.9, 0.7, 0.6), Power);
    });
}

pub fn thermostat_round(b: &mut Builder) {
    wall(b, [-7., -7.], [48., 48.]);
    b.group(|b| {
        let n = b.pick(20, 28, 48);
        let c = [17., 17.];
        b.prism(Axis::Y, &ring(c, 18., n), 0., 3., BODY);
        let f = b.prism(Axis::Y, &ring(c, 16., n), 3., 9., Skin::Of(Metal));
        b.disc(f, c, 13.8, Glass, 0., Line::Fine);
        dial(b, f, c, 11.);
        b.lamp(f, [17., 7.], b.pick(1.4, 1.1, 1.), Power);
    });
}

/// A scale part way round, and a reading.
fn dial(b: &mut Builder, f: Face, c: Pt, r: f32) {
    let t = b.pick(2.2, 1.7, 1.5);
    b.trace(f, &arc(c, r, -0.2 * PI, 1.2 * PI, b.pick(10, 16, 28)), t, Metal);
    b.trace(f, &arc(c, r, 0.45 * PI, 1.2 * PI, b.pick(8, 12, 20)), t, Accent);
    let t = r * b.pick(0.17, 0.13, 0.12);
    let [x, y] = c;
    // 21, in strokes.
    let s = r * 0.4;
    b.trace(
        f,
        &[
            [x - s * 1.2, y + s],
            [x - s * 0.3, y + s],
            [x - s * 0.3, y],
            [x - s * 1.2, y],
            [x - s * 1.2, y - s],
            [x - s * 0.3, y - s],
        ],
        t,
        BodyTop,
    );
    b.trace(f, &[[x + s * 0.7, y + s], [x + s * 0.7, y - s]], t, BodyTop);
}

pub fn thermostat_square(b: &mut Builder) {
    wall(b, [-7., -7.], [48., 48.]);
    let f = upright(b, [0., 0.], [34., 34.], 5., [0., 6.], BODY);
    b.mark(f, &round_rect(3., 9.6, 28., 21.4, 3., b.pick(2, 4, 6)), Glass, 0., Line::Fine);
    dial(b, f, [17., 18.6], 8.6);
    for (x, m) in [(8., Print), (26., Accent)] {
        b.disc(f, [x, 5.2], 2.2, m, 0., Line::None);
    }
    b.lamp(f, [17., 5.2], b.pick(1.3, 1., 0.9), Power);
}

pub fn thermostat_valve(b: &mut Builder) {
    b.group(|b| {
        // On the end of a radiator.
        for i in 0..b.pick(3, 4, 4) {
            let x = -34. + i as f32 * 28. / b.pick(3., 4., 4.);
            b.slab([x, -5., 4.], [28. / b.pick(3., 4., 4.) - 1., 9., 34.], 2., BODY);
        }
        b.tube(&[[-6., 0., 9.], [6., 0., 9.]], 2.2, Metal);
        b.tube(&[[6., 0., -8.], [6., 0., 10.]], 2.2, Metal);
    });
    b.group(|b| {
        let n = b.pick(18, 26, 42);
        let c = [6., 11.];
        b.prism(Axis::Y, &ring(c, 8., n), 2., 6., Skin::Of(Metal));
        let f = b.prism(Axis::Y, &ring(c, 10.4, n), 6., 26., BODY);
        b.disc(f, c, 8., Glass, 0., Line::Fine);
        b.trace(f, &arc(c, 5.8, 0.4 * PI, 1.2 * PI, b.pick(6, 10, 18)), b.pick(1.8, 1.4, 1.2), Accent);
        b.lamp(f, c, b.pick(1.8, 1.5, 1.4), Power);
    });
}

pub fn doorbell_slim(b: &mut Builder) {
    wall(b, [-10., -6.], [36., 54.]);
    let f = upright(b, [0., 0.], [15., 42.], 6., [0., 6.], BODY);
    b.mark(f, &round_rect(2., 21., 11., 19., 4.6, b.pick(3, 5, 8)), Glass, 0., Line::Fine);
    b.disc(f, [7.5, 33.4], 3.4, Accent, -0.2, Line::None);
    b.lamp(f, [7.5, 33.4], b.pick(1.5, 1.2, 1.1), Power);
    b.disc(f, [7.5, 10.], 5., Accent, 0., Line::None);
    b.disc(f, [7.5, 10.], b.pick(3., 3.6, 3.8), BodyTop, 0., Line::None);
    bell(b, f, [7.5, 10.], 4.4, Print);
}

pub fn doorbell_wide(b: &mut Builder) {
    wall(b, [-6., -6.], [42., 46.]);
    let f = upright(b, [0., 0.], [30., 34.], 6., [0., 8.], BODY);
    b.mark(f, &round_rect(3., 19., 24., 12., 5., b.pick(3, 5, 8)), Glass, 0., Line::Fine);
    b.disc(f, [15., 25.], 4., Accent, -0.2, Line::None);
    b.lamp(f, [15., 25.], b.pick(1.8, 1.4, 1.3), Power);
    for x in [6.6, 23.4] {
        b.disc(f, [x, 25.], 1.2, Metal, 0., Line::None);
    }
    bell(b, f, [15., 9.6], 10., Print);
}

pub fn light_bulb(b: &mut Builder) {
    b.group(|b| {
        let n = b.pick(16, 24, 40);
        // Standing on its cap, lit from inside.
        for (z, r) in [(0., 4.6), (3., 6.6), (6.2, 6.6), (9.4, 6.6)] {
            b.cylinder([0., 0., z], r, 2.8, Skin::Of(Metal));
        }
        b.loft(Axis::Z, &ring([0., 0.], 7., n), &ring([0., 0.], 13., n), 12.6, 25., BODY);
        b.ball([0., 0., 31.], 15.4, BODY);
        let view = facing([9., 9., 40.]);
        b.disc(view, [0., 0.], 7.4, Accent, 0., Line::None);
        bolt(b, view, [-3.2, -5.], [6.4, 10.], BodyTop);
        b.lamp(facing([4.8, 4.8, 8.]), [0., 0.], b.pick(1.6, 1.3, 1.2), Power);
    });
    b.group(|b| {
        b.part_box([15., 15., 30.], [15.1, 15.1, 30.1]);
        let view = facing([0., 0., 32.]);
        for a in [0.02, 0.26, 0.5, 0.74, 0.98] {
            let (from, to) = (point([0., 0.], 24., a * PI), point([0., 0.], 30., a * PI));
            b.trace(view, &[from, to], b.pick(2.6, 2., 1.7), Print);
        }
    });
}

pub fn light_panel(b: &mut Builder) {
    b.group(|b| {
        for (x, y) in [(6., 6.), (42., 6.), (6., 34.)] {
            b.tube(&[[x, y, 5.], [x, y, 27.]], 0.75, Metal);
        }
        let case = b.bevel([0., 0., 0.], [48., 40., 5.], 0.8, BODY);
        b.panel(case.top, [3., 3.], [42., 34.], BodyTop, 0.);
        let f = case.front;
        b.rect(f, [3., 1.2], [42., 2.2], Accent, 0.);
        b.led(f, [21., 1.2], [6., 2.2], Power);
        b.trace(case.top, &[[24., 3.], [24., 37.]], b.pick(1.2, 0.9, 0.7), Metal);
        b.trace(case.top, &[[3., 20.], [45., 20.]], b.pick(1.2, 0.9, 0.7), Metal);
        b.tube(&[[42., 34., 5.], [42., 34., 27.]], 0.75, Metal);
        // Light falls from under it.
        b.part_box([0., 40., -14.], [48., 40.1, 0.]);
        let under = Face { o: [0., 40., 0.], u: [1., 0., 0.], v: [0., 0., 1.] };
        for i in 0..5 {
            let x = 6. + i as f32 * 9.;
            b.trace(under, &[[x, -4.], [x, -11.]], b.pick(2.4, 1.8, 1.5), Print);
        }
    });
}

pub fn light_street(b: &mut Builder) {
    b.group(|b| {
        b.cylinder([0., 0., 0.], 8., 2.4, BODY);
        b.tube(&[[0., 0., 2.], [0., 0., 50.]], 2., Metal);
        b.tube(
            &curve([0., 0., 49.], [0., 0., 62.], [0., 8., 64.], [0., 20., 62.], b.pick(6, 10, 18)),
            1.7,
            Metal,
        );
        let head = b.slab([-6., 16., 58.], [12., 26., 4.6], 4., BODY);
        b.led(head.front, [3., 1.2], [6., 2.2], Power);
        b.cylinder([0., 27., 62.6], 3., 3.4, Skin::Of(Accent));
        b.fade(0.3, Line::None, |b| {
            b.part_box([0., 30., 20.], [0.1, 30.1, 57.]);
            let f = facing([0., 30., 58.]);
            b.mark(f, &[[-7., -3.], [7., -3.], [15., -34.], [-15., -34.]], Accent, 0.3, Line::None);
        });
    });
}

pub fn light_switch(b: &mut Builder) {
    wall(b, [-7., -7.], [46., 52.]);
    let f = upright(b, [0., 0.], [32., 38.], 3., [0., 4.], BODY);
    b.panel(f, [5., 6.], [10.4, 26.], Body, 0.4);
    b.panel(f, [16.6, 6.], [10.4, 26.], Accent, 0.);
    b.trace(f, &[[8., 12.], [12.4, 12.]], b.pick(1.8, 1.4, 1.2), Port);
    b.trace(f, &[[21.8, 23.], [21.8, 27.6]], b.pick(1.8, 1.4, 1.2), BodyTop);
    b.lamp(f, [21.8, 11.], b.pick(1.8, 1.4, 1.3), Power);
}

pub fn console_upright(b: &mut Builder) {
    b.slab([-3., 2., 0.], [18., 22., 2.], 4., Skin::Of(Metal));
    let case = b.slab([0., 0., 2.], [12., 30., 40.], 3., BODY);
    b.led(case.front, [5., 8.], [2., 24.], Power);
    b.trace(case.side, &[[5., 8.], [25., 34.]], b.pick(2., 1.5, 1.3), Metal);
    pad(b, [24., 26., 0.]);
}

/// A game pad, lying down.
fn pad(b: &mut Builder, [x, y, z]: V3) {
    b.group(|b| {
        let n = b.pick(6, 9, 15);
        let mut plan = arc([x, y], 9., 0.5 * PI, 1.5 * PI, n);
        plan.extend(arc([x + 18., y], 9., -0.5 * PI, 0.5 * PI, n));
        plan.push([x + 9., y + 4.6]);
        let top = b.prism(Axis::Z, &plan, z, z + 5., BODY);
        let t = b.pick(2.8, 2.4, 2.2);
        b.trace(top, &[[x - 4., y], [x + 4., y]], t, Print);
        b.trace(top, &[[x, y - 4.], [x, y + 4.]], t, Print);
        for (i, (dx, dy)) in [(0., -3.4), (3.4, 0.), (0., 3.4), (-3.4, 0.)].into_iter().enumerate() {
            b.disc(top, [x + 18. + dx, y + dy], 1.5, if i == 1 { Accent } else { Print }, 0., Line::None);
        }
    });
}

pub fn console_flat(b: &mut Builder) {
    feet(b, [0., 0.], [46., 32.]);
    let case = b.bevel([0., 0., 1.2], [46., 32., 9.], 1., BODY);
    b.rect(case.front, [6., 4.6], [22., 1.6], Port, 0.);
    b.led(case.front, [37., 3.6], [3.4, 3.], Power);
    b.trace(case.top, &[[18., 2.], [18., 30.]], b.pick(1.6, 1.2, 1.), Metal);
    if b.mid() {
        b.vents(case.top, [23., 6.], [18., 20.], b.pick(5, 6, 9));
    }
    pad(b, [12., 45., 0.]);
}

pub fn console_handheld(b: &mut Builder) {
    b.group(|b| {
        let side = [[0., 0.], [3.6, 0.], [-6.4, 24.], [-10., 24.]];
        b.prism(Axis::X, &side, 0., 58., BODY);
        let len = 10.0_f32.hypot(24.);
        let f = Face { o: [0., 3.6, 0.], u: [1., 0., 0.], v: [0., -10. / len, 24. / len] };
        glass(b, f, [13., 2.4], [32., len - 4.8]);
        // Something in blocks, half way through a jump.
        for (x, y, own) in
            [(17., 6., false), (23., 6., false), (29., 6., false), (35., 11., false), (26., 14., true)]
        {
            b.rect(f, [x, y], [4.6, 3.8], if own { Accent } else { Metal }, 0.);
        }
        b.disc(f, [6.5, 18.], 3.4, Print, 0., Line::None);
        b.trace(f, &[[3.4, 8.6], [9.6, 8.6]], b.pick(2.2, 2., 1.9), Print);
        b.trace(f, &[[6.5, 5.4], [6.5, 11.8]], b.pick(2.2, 2., 1.9), Print);
        for (dx, dy) in [(0., -2.6), (2.6, 0.), (0., 2.6), (-2.6, 0.)] {
            b.disc(f, [51.5 + dx, 17.4 + dy], 1.3, Print, 0., Line::None);
        }
        b.lamp(f, [51.5, 6.6], b.pick(1.7, 1.3, 1.2), Power);
    });
}

pub fn appliance_washer(b: &mut Builder) {
    let case = b.bevel([0., 0., 0.], [36., 32., 42.], 1.2, BODY);
    let f = case.front;
    b.trace(f, &[[1., 33.], [35., 33.]], b.pick(1.2, 0.8, 0.7), Metal);
    b.disc(f, [18., 17.], 13., Metal, 0., Line::Hair);
    b.disc(f, [18., 17.], 10.2, Glass, 0., Line::Fine);
    // Water, tilting as it turns.
    let n = b.pick(8, 12, 20);
    b.mark(f, &arc([18., 17.], 9.2, 0.92 * PI, 2.2 * PI, n), Accent, 0., Line::None);
    b.disc(f, [28.6, 36.8], 2.6, Metal, 0., Line::Fine);
    glass(b, f, [4., 34.8], [12., 4.2]);
    b.led(f, [6., 36.], [5., 1.8], Power);
}

pub fn appliance_fridge(b: &mut Builder) {
    let case = b.bevel([0., 0., 0.], [30., 28., 58.], 1.4, BODY);
    let f = case.front;
    b.panel(f, [1.4, 1.4], [27.2, 20.], Body, 0.3);
    b.panel(f, [1.4, 23.], [27.2, 32.4], Body, 0.3);
    b.trace(f, &[[5., 13.], [5., 19.]], b.pick(2., 1.5, 1.3), Port);
    b.trace(f, &[[5., 26.], [5., 38.]], b.pick(2., 1.5, 1.3), Port);
    glass(b, f, [11., 35.], [13., 15.]);
    // Snow, for the cold side of things.
    let c = [17.5, 42.5];
    for k in 0..3 {
        let a = k as f32 * PI / 3. + PI / 2.;
        b.trace(f, &[point(c, 5., a), point(c, 5., a + PI)], b.pick(1.8, 1.3, 1.1), Accent);
    }
    b.lamp(f, [22., 37.], b.pick(1.2, 0.9, 0.8), Power);
}

pub fn appliance_vacuum(b: &mut Builder) {
    b.group(|b| {
        let n = b.pick(20, 28, 48);
        b.cylinder([0., 0., 0.], 18., 2., Skin::Of(Port));
        b.cylinder([0., 0., 2.], 20., 7., BODY);
        let top = Face { o: [0., 0., 9.], u: [1., 0., 0.], v: [0., -1., 0.] };
        b.mark(top, &ring([0., 0.], 16., n), BodyTop, -0.15, Line::Fine);
        b.cylinder([-5., -5., 9.], 6.6, 4., Skin::Of(Accent));
        let cap = Face { o: [-5., -5., 13.], u: [1., 0., 0.], v: [0., -1., 0.] };
        b.disc(cap, [0., 0.], 3.4, BodyTop, 0., Line::None);
        b.lamp(top, [9., -9.], b.pick(2., 1.6, 1.5), Power);
        // The path it has taken over the floor.
        b.part_box([-20., 21., 0.], [20., 21.1, 0.1]);
        let floor = Face { o: [0., 0., 0.], u: [1., 0., 0.], v: [0., 1., 0.] };
        b.trace(
            floor,
            &[[-10., 24.], [-10., 33.], [16., 33.], [16., 42.], [-10., 42.]],
            b.pick(2.2, 1.7, 1.5),
            Print,
        );
    });
}

// ---- recorders ------------------------------------------------------------

/// Four pictures on one screen.
fn four_views(b: &mut Builder, f: Face, [x, y]: Pt, [w, h]: Pt) {
    glass(b, f, [x, y], [w, h]);
    let g = w * 0.04;
    let (cw, ch) = ((w - 3. * g) / 2., (h - 3. * g) / 2.);
    for i in 0..4 {
        let at = [x + g + (i % 2) as f32 * (cw + g), y + g + (i / 2) as f32 * (ch + g)];
        b.rect(f, at, [cw, ch], if i == 2 { Accent } else { Metal }, if i == 2 { 0. } else { -0.45 });
    }
}

pub fn recorder_desktop(b: &mut Builder) {
    feet(b, [0., 0.], [46., 30.]);
    let case = b.bevel([0., 0., 1.2], [46., 30., 9.], 0.9, BODY);
    b.led(case.front, [4., 3.4], [2.6, 2.6], Power);
    b.led(case.front, [8.4, 3.4], [2.6, 2.6], Activity);
    b.rect(case.front, [34., 3.], [7., 3.], Port, 0.);
    b.trace(case.front, &[[15., 4.6], [28., 4.6]], b.pick(1.6, 1.2, 1.), Metal);
    b.group(|b| {
        let f = upright(b, [7., 10.2], [32., 23.], 1.4, [10., 12.6], BODY);
        four_views(b, f, [8.6, 11.8], [28.8, 19.8]);
    });
}

pub fn recorder_rack(b: &mut Builder) {
    rack_unit(b, [58., 32., 17.], 0., |b, case| {
        let f = case.front;
        for i in 0..b.pick(3, 8, 8) {
            let c = b.pick(3, 4, 4);
            let (w, h) = (38. / c as f32, b.pick(14., 7., 7.));
            let at = [2.4 + (i % c) as f32 * w, 1.4 + (i / c) as f32 * h];
            drive(b, f, at, [w * 0.94, h * 0.92], i % 3 == 0);
        }
        b.led(f, [44., 11.], [3., 3.], Power);
        b.disc(f, [51., 8.4], 4.4, Port, 0., Line::Fine);
        b.disc(f, [51., 8.4], 2., Accent, 0., Line::None);
        four_views(b, case.top, [16., 6.], [26., 20.]);
    });
}
