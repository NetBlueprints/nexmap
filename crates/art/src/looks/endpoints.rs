//! What people sit at, carry and talk into.

use super::*;

fn mouse_and_keys(b: &mut Builder, x: f32, y: f32) {
    let keys = b.slab([x, y, 0.], [28., 10., 1.6], 1.4, BODY);
    keyboard(b, keys.top, [1.4, 1.4], [25.2, 7.2]);
    b.slab([x + 32., y + 1., 0.], [5., 8., 2.2], 2.2, BODY);
}

/// A screen on a foot. The corner is the lower left of the glass, on the floor.
fn monitor(b: &mut Builder, [x, y]: Pt, [w, h]: Pt) -> Face {
    b.slab([x + w / 2. - 8., y - 3., 0.], [16., 11., 1.4], 2., BODY);
    b.cube([x + w / 2. - 2., y + 0.4, 1.4], [4., 3., 8.], Skin::Of(Metal));
    let screen = b.cube([x, y, 9.], [w, 3.2, h], BODY);
    glass(b, screen.front, [1.4, 1.6], [w - 2.8, h - 3.2]);
    screen.front
}

pub fn pc_tower(b: &mut Builder) {
    let case = b.bevel([48., 0., 0.], [15., 30., 34.], 0.9, BODY);
    b.led(case.front, [3., 27.], [3., 2.6], Power);
    b.rect(case.front, [3., 20.], [9., 3.], Port, 0.);
    b.vents(case.front, [3., 4.], [9., 11.], b.pick(3, 4, 5));
    let f = monitor(b, [0., 7.], [42., 26.]);
    window(b, f, [1.4, 1.6], [39.2, 22.8]);
    mouse_and_keys(b, 2., 23.);
}

pub fn pc_all_in_one(b: &mut Builder) {
    b.slab([11., 2., 0.], [20., 14., 1.4], 3., BODY);
    b.cube([19., 5., 1.4], [4., 2.4, 9.], Skin::Of(Metal));
    let f = upright(b, [0., 7.], [42., 32.], 2.4, [8., 11.], BODY);
    b.mark(f, &round_rect(1.6, 14.4, 38.8, 23., 1.2, b.pick(2, 3, 5)), Glass, 0., Line::Fine);
    window(b, f, [1.6, 14.4], [38.8, 23.]);
    b.lamp(f, [21., 10.6], b.pick(1.7, 1.3, 1.2), Power);
    mouse_and_keys(b, 3., 21.);
}

pub fn pc_dual(b: &mut Builder) {
    let left = monitor(b, [0., 6.], [33., 23.]);
    window(b, left, [1.4, 1.6], [30.2, 19.8]);
    let right = monitor(b, [35., 6.], [33., 23.]);
    if b.mid() {
        for (i, h) in [6., 10., 8., 14.].into_iter().enumerate() {
            b.rect(right, [5. + i as f32 * 6.2, 4.], [4., h], if i == 3 { Accent } else { Metal }, 0.);
        }
    } else {
        b.rect(right, [6., 5.], [20., 7.], Accent, 0.);
    }
    b.led(left, [15., 0.3], [3., 1.1], Power);
    mouse_and_keys(b, 16., 20.);
}

pub fn pc_thin(b: &mut Builder) {
    let box_ = b.slab([42., 4., 0.], [7., 22., 23.], 2., BODY);
    b.lamp(box_.front, [3.5, 18.6], b.pick(1.6, 1.2, 1.1), Power);
    b.rect(box_.front, [2.2, 9.], [2.6, 5.], Port, 0.);
    small_cloud(b, [43.6, 11., 23.4], 14., 4., Skin::Of(Accent));
    let f = monitor(b, [0., 8.], [37., 25.]);
    window(b, f, [1.4, 1.6], [34.2, 21.8]);
    mouse_and_keys(b, 0., 23.);
}

// ---- printers -------------------------------------------------------------

/// A line drawing on paper, still coming out.
fn page_trace(b: &mut Builder, f: Face, [x, y]: Pt, [w, h]: Pt) {
    let t = b.pick(1.8, 1.3, 1.1);
    b.trace(f, &[[x, y], [x + w * 0.32, y], [x + w * 0.62, y + h], [x + w, y + h]], t, Accent);
    if b.mid() {
        b.disc(f, [x, y], 1.4, Accent, 0., Line::None);
        b.disc(f, [x + w, y + h], 1.4, Accent, 0., Line::None);
    }
}

pub fn printer_office(b: &mut Builder) {
    let case = b.bevel([0., 0., 0.], [38., 32., 34.], 1., BODY);
    let f = case.front;
    for i in 0..3 {
        b.panel(f, [2., 2. + i as f32 * 8.4], [34., 7.6], Body, 0.35);
        b.trace(f, &[[14., 6. + i as f32 * 8.4], [24., 6. + i as f32 * 8.4]], b.pick(1.8, 1.3, 1.1), Port);
    }
    b.rect(f, [3., 28.6], [32., 4.], Port, 0.);
    // The scanner stands over the tray where copies land.
    b.cube([0., 0., 34.], [9., 32., 7.], BODY);
    let tray = b.cube([9., 5., 34.], [24., 25., 0.8], BODY);
    page_trace(b, tray.top, [4., 6.], [15., 10.]);
    b.cube([33., 0., 34.], [5., 9., 7.], BODY);
    let lid = b.bevel([0., 0., 41.], [38., 26., 8.], 1.2, BODY);
    b.panel(lid.top, [4., 4.], [30., 18.], BodyTop, -0.2);
    let panel = b.cube([25., 26., 41.], [13., 7., 2.4], BODY);
    glass(b, panel.top, [1.2, 1.2], [8., 4.6]);
    b.led(panel.top, [10., 1.6], [2., 3.6], Power);
}

pub fn printer_plotter(b: &mut Builder) {
    for x in [5., 57.] {
        b.cube([x, 0., 0.], [3., 16., 2.], Skin::Of(Metal));
        b.cube([x, 6., 2.], [3., 3., 22.], Skin::Of(Metal));
    }
    let case = b.bevel([0., 0., 24.], [65., 16., 13.], 2., BODY);
    b.rect(case.front, [4., 1.6], [50., 3.], Port, 0.);
    glass(b, case.front, [56.4, 4.], [6., 5.]);
    b.led(case.front, [56.8, 1.2], [2.6, 1.8], Power);
    b.group(|b| {
        let sheet = [[16.4, 27.], [19.4, 25.], [20.4, 8.], [19.8, 8.], [18.8, 24.6], [16., 26.4]];
        b.prism(Axis::X, &sheet, 6., 52., BODY);
        let f = Face { o: [6., 20.4, 8.], u: [1., 0., 0.], v: [0., -0.06, 1.] };
        b.mark(f, &[[0., 0.], [46., 0.], [46., 16.], [0., 16.]], BodyTop, 0., Line::Hair);
        page_trace(b, f, [6., 4.], [33., 8.]);
    });
}

pub fn printer_label(b: &mut Builder) {
    feet(b, [0., 0.], [28., 34.]);
    let side = [[0., 1.2], [34., 1.2], [34., 12.], [26., 24.], [0., 24.]];
    b.prism(Axis::X, &side, 0., 28., BODY);
    let slope = 14.42;
    let f = Face { o: [0., 34., 12.], u: [1., 0., 0.], v: [0., -8. / slope, 12. / slope] };
    b.rect(f, [4., 1.4], [20., 3.], Port, 0.);
    b.led(f, [21., 9.], [3.4, 2.6], Power);
    b.trace(f, &[[5., 10.4], [15., 10.4]], b.pick(1.6, 1.2, 1.), Metal);
    b.group(|b| {
        let strip = [[31., 15.], [44., 11.], [44.4, 11.8], [31.4, 15.8]];
        b.prism(Axis::X, &strip, 5., 23., BODY);
        let f = Face { o: [5., 44.4, 11.6], u: [1., 0., 0.], v: [0., -0.955, 0.295] };
        let bars = b.pick(5, 8, 11);
        for i in 0..bars {
            let w = 14. / bars as f32;
            let wide = if i % 3 == 0 { 0.7 } else { 0.4 };
            b.rect(f, [2. + i as f32 * w, 2.], [w * wide, 7.], if i == 0 { Accent } else { Print }, 0.);
        }
    });
}

// ---- laptops, phones and handhelds ----------------------------------------

/// A lid that leans back, hinged on the line y = 0.
fn lid(b: &mut Builder, w: f32, z: f32, lean: f32, tall: f32, thick: f32) -> (Face, f32) {
    let back = [[0., z], [thick, z], [thick - lean, z + tall], [-lean, z + tall]];
    b.prism(Axis::X, &back, 0., w, BODY);
    let len = lean.hypot(tall);
    (Face { o: [0., thick, z], u: [1., 0., 0.], v: [0., -lean / len, tall / len] }, len)
}

pub fn laptop_convertible(b: &mut Builder) {
    // Folded back on itself, standing like a tent.
    b.group(|b| {
        let far = [[-13., 0.], [-15., 0.], [-1., 29.], [1., 29.]];
        b.prism(Axis::X, &far, 0., 40., BODY);
        let near = [[15., 0.], [1., 29.], [-1., 29.], [13., 0.]];
        b.prism(Axis::X, &near, 0., 40., BODY);
        let len = 14.0_f32.hypot(29.);
        let f = Face { o: [0., 15., 0.], u: [1., 0., 0.], v: [0., -14. / len, 29. / len] };
        glass(b, f, [2., 2.4], [36., len - 5.]);
        window(b, f, [2., 2.4], [36., len - 5.]);
        b.led(f, [18.4, 0.6], [3.2, 1.2], Power);
        // The pen that comes with it.
        b.tube(&[[47., 22., 0.8], [47., -4., 0.8]], 1.1, Port);
    });
}

pub fn laptop_rugged(b: &mut Builder) {
    b.group(|b| {
        let (f, len) = lid(b, 42., 6., 7., 27., 3.4);
        glass(b, f, [4., 4.], [34., len - 8.]);
        window(b, f, [4., 4.], [34., len - 8.]);
        for x in [0., 38.8] {
            b.rect(f, [x, len - 4.4], [3.2, 4.4], Port, 0.2);
        }
        let base = b.bevel([0., 0., 0.], [42., 28., 6.], 1., BODY);
        keyboard(b, base.top, [3., 12.], [36., 12.]);
        b.panel(base.top, [15., 2.], [12., 7.], BodyTop, -0.2);
        b.led(base.front, [34., 2.], [3., 2.2], Power);
        // Corners that take the fall, and the handle.
        for x in [0., 38.] {
            b.rect(base.front, [x, 0.], [4., 5.], Port, 0.2);
        }
        b.tube(&[[11., 28., 3.], [11., 34., 3.], [31., 34., 3.], [31., 28., 3.]], 1.3, Port);
    });
}

pub fn laptop_docked(b: &mut Builder) {
    let f = monitor(b, [20., -10.], [40., 27.]);
    window(b, f, [1.4, 1.6], [37.2, 23.8]);
    let dock = b.slab([47., 12., 0.], [17., 9., 5.], 2., BODY);
    b.led(dock.front, [3., 1.6], [2.4, 2.], Power);
    ports(b, dock.front, [7., 1.4], [8., 2.6], [2, 1], 9);
    b.tube(
        &curve([47., 17., 2.], [40., 20., 0.8], [38., 27., 0.8], [32., 27., 1.], b.pick(5, 8, 14)),
        0.9,
        Accent,
    );
    // The laptop itself, shut.
    let shut = b.slab([0., 13., 0.], [32., 23., 3.2], 2.2, BODY);
    b.disc(shut.top, [16., 11.5], 2.6, Accent, 0., Line::None);
}

pub fn phone_conference(b: &mut Builder) {
    // Three arms, a speaker in the middle and a pad towards the viewer.
    b.group(|b| {
        let n = b.pick(5, 8, 14);
        let mut plan = Vec::new();
        for k in 0..3 {
            let a = PI / 4. + k as f32 * TAU / 3.;
            let c = point([0., 0.], 21., a);
            plan.extend(arc(c, 6.4, a - 0.5 * PI, a + 0.5 * PI, n));
            plan.push(point([0., 0.], 9.5, a + PI / 3.));
        }
        let top = b.prism(Axis::Z, &plan, 0., 5., BODY);
        b.disc(top, [0., 0.], 8.6, Port, 0., Line::None);
        for r in b.pick(&[5.][..], &[6.4, 4.][..], &[6.8, 5., 3.2][..]) {
            b.disc(top, [0., 0.], *r, Metal, -0.3, Line::None);
            b.disc(top, [0., 0.], r - 0.8, Port, 0., Line::None);
        }
        for k in 0..3 {
            let a = PI / 4. + k as f32 * TAU / 3.;
            b.lamp(
                top,
                point([0., 0.], 12.6, a),
                b.pick(1.8, 1.4, 1.2),
                if k == 0 { Power } else { Activity },
            );
        }
        let u = [0.707, -0.707, 0.];
        let pad = Face { o: [14.8, 14.8, 5.], u, v: [-0.707, -0.707, 0.] };
        b.rect(pad, [-3.4, -3.6], [6.8, 5.4], Accent, 0.);
    });
}

pub fn phone_cordless(b: &mut Builder) {
    let cradle = b.slab([-6., -6., 0.], [30., 24., 6.], 4., BODY);
    b.led(cradle.front, [7., 2.], [2.6, 2.2], Power);
    b.trace(cradle.front, &[[14., 3.], [22., 3.]], b.pick(1.6, 1.2, 1.), Metal);
    b.group(|b| {
        b.tube(&[[13., 5., 46.], [13., 5., 57.]], 1.5, Port);
        let f = upright(b, [1., 5.], [16., 43.], 3.6, [3., 8.], BODY);
        glass(b, f, [3.2, 32.], [11.6, 10.]);
        b.trace(f, &[[5., 38.], [11., 38.]], b.pick(1.6, 1.2, 1.), Accent);
        for r in 0..b.pick(2, 4, 4) {
            for c in 0..b.pick(2, 3, 3) {
                let (w, h) = b.pick((5., 6.), (3.6, 3.6), (3.6, 3.6));
                b.rect(f, [3.6 + c as f32 * w, 14. + r as f32 * h], [w * 0.7, h * 0.62], Print, 0.);
            }
        }
        b.lamp(f, [9., 46.], b.pick(1.2, 0.9, 0.8), Activity);
    });
}

pub fn phone_video(b: &mut Builder) {
    b.slab([4., 10., 0.], [36., 20., 3.], 3., BODY);
    b.group(|b| {
        let len = 9.0_f32.hypot(26.);
        let back = [[18., 3.], [21., 3.], [12., 29.], [9., 29.]];
        b.prism(Axis::X, &back, 0., 46., BODY);
        let f = Face { o: [0., 21., 3.], u: [1., 0., 0.], v: [0., -9. / len, 26. / len] };
        glass(b, f, [12., 3.], [32., len - 5.4]);
        person(b, f, [28., 11.], 13., Metal);
        b.rect(f, [36., 5.], [6., 6.], Accent, 0.);
        b.lamp(f, [28., len - 1.4], b.pick(1., 0.8, 0.7), Power);
        // The handset hangs down the left.
        b.prism(Axis::X, &[[24., 4.], [27., 5.], [17., 32.], [14., 31.]], 1.6, 9.6, BODY);
        let g = Face { o: [1.6, 27., 5.], u: [1., 0., 0.], v: [0., -0.347, 0.938] };
        for y in [2., 21.] {
            b.panel(g, [1., y], [6., 5.], Port, 0.2);
        }
    });
}

pub fn mobile_tablet(b: &mut Builder) {
    b.group(|b| {
        let leg = [[-14., 0.], [-12.6, 0.], [-1., 24.], [-2.4, 24.]];
        b.prism(Axis::X, &leg, 14., 34., Skin::Of(Metal));
        let (lean, tall) = (9., 34.);
        let len = 9.0_f32.hypot(34.);
        let back = [[4., 0.], [6., 0.], [6. - lean, tall], [4. - lean, tall]];
        b.prism(Axis::X, &back, 0., 48., BODY);
        let f = Face { o: [0., 6., 0.], u: [1., 0., 0.], v: [0., -lean / len, tall / len] };
        glass(b, f, [2.4, 2.4], [43.2, len - 4.8]);
        for i in 0..b.pick(3, 8, 8) {
            let (columns, s) = b.pick((3, 9.), (4, 6.6), (4, 6.6));
            let at = [
                8. + (i % columns) as f32 * b.pick(12.4, 9., 9.),
                b.pick(14., 21., 21.) - (i / columns) as f32 * 9.4,
            ];
            b.rect(f, at, [s, s], if i == 1 { Accent } else { Metal }, -0.2);
        }
        b.led(f, [17., 4.4], [14., b.pick(1.6, 1.1, 1.)], Power);
    });
}

pub fn mobile_scanner(b: &mut Builder) {
    b.group(|b| {
        // A phone on a pistol grip, throwing its line ahead.
        let grip = [[6., 0.], [15., 0.], [19., 19.], [9., 19.]];
        b.prism(Axis::X, &grip, 5., 14., BODY);
        let head = [[-14., 18.], [22., 20.], [26., 24.], [25., 30.], [-14., 24.]];
        let side = b.prism(Axis::X, &head, 0., 19., BODY);
        b.trace(side, &[[-6., 21.4], [12., 23.]], b.pick(1.4, 1.1, 1.), Metal);
        let top = Face { o: [0., -14., 24.], u: [1., 0., 0.], v: [0., 0.988, 0.152] };
        glass(b, top, [2., 3.], [15., 20.]);
        b.trace(top, &[[5., 7.], [14., 7.]], b.pick(1.8, 1.3, 1.1), Accent);
        b.trace(top, &[[5., 11.], [11., 11.]], b.pick(1.6, 1., 0.9), Metal);
        for i in 0..b.pick(1, 3, 3) {
            b.rect(top, [3. + i as f32 * 5., 27.], [3.6, 5.], Print, 0.);
        }
        let nose = Face { o: [0., 26., 24.], u: [1., 0., 0.], v: [0., -0.164, 0.986] };
        b.rect(nose, [3., 1.], [13., 4.], Port, 0.);
        b.led(nose, [5., 2.], [9., 2.], Activity);
        b.part_box([-6., 26., 24.], [25., 46., 25.]);
        let ahead = Face { o: [9.5, 27., 26.], u: [1., 0., 0.], v: [0., 1., 0.] };
        b.fade(0.3, Line::None, |b| {
            b.mark(ahead, &[[-4., 0.], [4., 0.], [15., 20.], [-15., 20.]], Accent, 0.3, Line::None)
        });
        b.trace(ahead, &[[-15., 20.], [15., 20.]], b.pick(2.2, 1.7, 1.5), Accent);
    });
}

pub fn modem_flat(b: &mut Builder) {
    let lead = curve([40., 6., 5.], [54., 6., 5.], [52., -8., 0.], [64., -8., 0.], b.pick(6, 10, 18));
    feet(b, [0., 0.], [42., 28.]);
    let case = b.slab([0., 0., 1.2], [42., 28., 8.6], 3.4, BODY);
    for i in 0..b.pick(3, 5, 5) {
        b.led(case.front, [5. + i as f32 * 3.8, 3.4], [2.4, 2.2], if i == 0 { Power } else { Activity });
    }
    b.rect(case.front, [29., 2.4], [6., 4.2], Port, 0.);
    let n = b.pick(12, 24, 40);
    let wave: Vec<Pt> = (0..=n)
        .map(|i| i as f32 / n as f32)
        .map(|t| [7. + 28. * t, 14. + 6. * (t * 4. * PI).sin()])
        .collect();
    b.trace(case.top, &wave, b.pick(2.2, 1.7, 1.4), Print);
    b.tube(&lead, 1.1, Port);
}

pub fn modem_stick(b: &mut Builder) {
    b.group(|b| {
        let plug = b.cube([4., 34., 1.6], [10., 10., 4.4], Skin::Of(Metal));
        for x in [2., 6.] {
            b.rect(plug.top, [x, 3.], [2., 2.4], Port, 0.);
        }
        let case = b.slab([0., 0., 0.], [18., 34., 7.6], 5., BODY);
        let top = case.top;
        for i in 0..4 {
            let h = 3. + i as f32 * 2.6;
            b.rect(top, [4.4 + i as f32 * 2.6, 8.], [1.8, h], if i < 3 { Accent } else { Metal }, 0.);
        }
        b.trace(top, &[[5., 25.], [13., 25.]], b.pick(1.8, 1.4, 1.2), Print);
        let end = b.cube([4., 34., 1.6], [10., 10., 4.4], Skin::Of(Metal));
        if b.mid() {
            b.rect(end.front, [1.4, 2.2], [7.2, 1.4], Port, 0.);
        }
        b.lamp(top, [9., 29.6], b.pick(1.8, 1.4, 1.2), Activity);
    });
    b.waves([9., 6., 14.], &[6., 11.5], b.pick(2.2, 1.7, 1.4), Print);
}

// ---- cameras --------------------------------------------------------------

fn eye(b: &mut Builder, f: Face, r: f32) {
    b.disc(f, [0., 0.], r, Port, 0., Line::Fine);
    b.disc(f, [0., 0.], r * 0.64, Accent, -0.4, Line::None);
    b.lamp(f, [0., 0.], r * 0.3, Power);
}

pub fn camera_dome(b: &mut Builder) {
    b.group(|b| {
        let n = b.pick(20, 28, 48);
        b.cylinder([0., 0., 0.], 21., 5., BODY);
        b.loft(Axis::Z, &ring([0., 0.], 21., n), &ring([0., 0.], 17.4, n), 5., 8., BODY);
        b.cap([0., 0., 8.], 14.4, Skin::Of(Glass));
        let view = facing([5., 5., 17.]);
        eye(b, view, 6.);
    });
}

pub fn camera_turret(b: &mut Builder) {
    b.group(|b| {
        let n = b.pick(20, 28, 48);
        b.cylinder([0., 0., 0.], 19., 4., BODY);
        b.loft(Axis::Z, &ring([0., 0.], 19., n), &ring([0., 0.], 15., n), 4., 12., BODY);
        b.ball([0., 0., 17.], 13., BODY);
        // The eye looks out and down to the left.
        let f = Face { o: [2., 11., 21.], u: [0.88, -0.36, -0.1], v: [-0.2, -0.45, 0.87] };
        b.disc(f, [0., 0.], 9., Port, 0.1, Line::Hair);
        eye(b, f, 5.4);
        for i in 0..b.pick(0, 6, 10) {
            let a = i as f32 * TAU / b.pick(1., 6., 10.);
            b.disc(f, point([0., 0.], 7.2, a), 0.8, Metal, 0.2, Line::None);
        }
    });
}

pub fn camera_ptz(b: &mut Builder) {
    b.cube([-8., -26., 22.], [16., 3., 22.], BODY);
    b.group(|b| {
        b.tube(
            &curve([0., -23., 36.], [0., -10., 38.], [0., 0., 42.], [0., 0., 32.], b.pick(6, 10, 18)),
            2.6,
            Metal,
        );
        b.ball([0., 0., 14.], 12.6, Skin::Of(Glass));
        let n = b.pick(20, 28, 44);
        b.loft(Axis::Z, &ring([0., 0.], 15., n), &ring([0., 0.], 14., n), 16., 30., BODY);
        b.loft(Axis::Z, &ring([0., 0.], 14., n), &ring([0., 0.], 6., n), 30., 35., BODY);
        let view = facing([5., 5., 6.]);
        eye(b, view, 5.4);
        let ring = |b: &mut Builder, from: f32, to: f32| {
            let n = b.pick(8, 12, 20);
            let line = arc([0., 2.], 25., from, to, n);
            b.trace(facing([0., 0., 10.]), &line, b.pick(2., 1.5, 1.3), Print);
        };
        ring(b, 1.02 * PI, 1.24 * PI);
        ring(b, 1.76 * PI, 1.98 * PI);
    });
}

pub fn camera_fisheye(b: &mut Builder) {
    b.group(|b| {
        let n = b.pick(20, 28, 48);
        b.cylinder([0., 0., 0.], 21., 4., BODY);
        let top = b.loft(Axis::Z, &ring([0., 0.], 21., n), &ring([0., 0.], 18.6, n), 4., 6.4, BODY);
        b.disc(top, [0., 0.], 12.4, Port, 0., Line::Hair);
        b.cap([0., 0., 6.4], 8.6, Skin::Of(Glass));
        let view = facing([3., 3., 12.]);
        b.disc(view, [0., 0.], 4.4, Accent, 0., Line::None);
        b.disc(view, [0., 0.], 2.2, Glass, 0., Line::None);
        if b.mid() {
            for i in 0..8 {
                b.disc(top, point([0., 0.], 15.4, i as f32 * PI / 4.), 0.8, Port, 0., Line::None);
            }
        }
        b.lamp(top, point([0., 0.], 15.4, 0.25 * PI), b.pick(1.8, 1.3, 1.2), Power);
        // It sees all the way round.
        let view = facing([0., 0., 8.]);
        for from in [0.62, 0.12] {
            let band = arc([0., 0.], 32., from * PI, (from + 0.26) * PI, b.pick(8, 12, 20));
            b.trace(view, &band, b.pick(2.2, 1.7, 1.4), Print);
        }
    });
}

// ---- things on the network ------------------------------------------------

pub fn iot_hub(b: &mut Builder) {
    b.group(|b| {
        let n = b.pick(20, 28, 48);
        b.cylinder([0., 0., 0.], 18., 2., Skin::Of(Metal));
        b.loft(Axis::Z, &ring([0., 0.], 19., n), &ring([0., 0.], 17., n), 2., 11., BODY);
        let top = Face { o: [0., 0., 11.], u: [1., 0., 0.], v: [0., -1., 0.] };
        // Many small things report to one.
        for k in 0..6 {
            let p = point([0., 0.], 12., k as f32 * PI / 3.);
            b.trace(top, &[[0., 0.], p], b.pick(1.6, 1.2, 1.), Print);
            b.disc(top, p, b.pick(2.2, 1.9, 1.8), Print, 0., Line::None);
        }
        b.disc(top, [0., 0.], 4.6, Accent, 0., Line::None);
        b.lamp(Face { o: [12.9, 12.9, 6.], u: [0.707, -0.707, 0.], v: [0., 0., 1.] }, [0., 0.], 1.6, Power);
    });
}

pub fn iot_plug(b: &mut Builder) {
    b.cube([-5., -3., -6.], [38., 3., 50.], BODY);
    let f = upright(b, [0., 4.], [28., 30.], 8., [0., 11.], BODY);
    b.disc(f, [14., 20.], 10., BodyTop, -0.25, Line::Fine);
    for x in [-3.6, 3.6] {
        b.disc(f, [14. + x, 20.], b.pick(2., 1.6, 1.5), Port, 0., Line::None);
    }
    b.led(f, [11.6, 6.4], [4.8, 1.8], Power);
    if b.mid() {
        for y in [11.4, 28.6] {
            b.rect(f, [12.4, y - 0.8], [3.2, 1.6], Metal, 0.);
        }
    }
    b.waves([14., 10., 40.], &[5., 10.], b.pick(2.2, 1.7, 1.4), Print);
}

pub fn iot_tag(b: &mut Builder) {
    b.group(|b| {
        // A round tag on a cord, lying down.
        let n = b.pick(20, 28, 48);
        b.tube(
            &curve([12., -12., 3.], [26., -26., 3.], [34., -16., 0.8], [38., -4., 0.8], b.pick(6, 10, 18)),
            1.,
            Port,
        );
        b.cylinder([0., 0., 0.], 18., 3.4, BODY);
        let top = b.loft(Axis::Z, &ring([0., 0.], 18., n), &ring([0., 0.], 14.6, n), 3.4, 5.6, BODY);
        b.disc(top, [9.6, -9.6], 1.6, Port, 0., Line::None);
        b.disc(top, [0., 0.], 7., Accent, 0., Line::None);
        b.disc(top, [0., 0.], b.pick(4.4, 5., 5.4), BodyTop, 0., Line::None);
        b.lamp(top, [0., 0.], b.pick(2.4, 2., 1.9), Activity);
    });
    b.waves([0., 0., 11.], &[8., 15.], b.pick(2.4, 1.9, 1.6), Print);
}

pub fn watch(b: &mut Builder) {
    b.group(|b| {
        let n = b.pick(3, 5, 8);
        // The strap stands behind and folds under in front.
        b.prism(Axis::Y, &round_rect(-8., 30., 16., 22., 3., n), -2., 1., Skin::Of(Metal));
        b.prism(Axis::Y, &round_rect(-8., -14., 16., 22., 3., n), -2., 1., Skin::Of(Metal));
        if b.mid() {
            let f = Face { o: [0., 1., 0.], u: [1., 0., 0.], v: [0., 0., 1.] };
            for z in [-9., -5., -1.] {
                b.disc(f, [0., z], 1., Port, 0., Line::None);
            }
        }
        let f = b.prism(Axis::Y, &round_rect(-13., 6., 26., 28., 6., n + 2), -2., 6., BODY);
        b.mark(f, &round_rect(-10.6, 8.4, 21.2, 23.2, 4.4, n + 2), Glass, 0., Line::Fine);
        b.trace(f, &[[0., 27.6], [0., 20.], [5., 16.6]], b.pick(2.4, 1.8, 1.6), BodyTop);
        pulse(b, f, [-8., 10.], [16., 6.], b.pick(1.8, 1.3, 1.1));
        b.lamp(f, [7., 28.], b.pick(1.5, 1.1, 1.), Activity);
        b.cube([13., 0., 18.], [2., 3., 5.], Skin::Of(Metal));
    });
}

pub fn band(b: &mut Builder) {
    b.group(|b| {
        let n = b.pick(16, 26, 44);
        let c = [0., 0.];
        // The far inside of the loop, then its near outside.
        b.part_box([-17., -17., 0.], [17., 17., 12.]);
        let rim = Face { o: [0., 0., 12.], u: [1., 0., 0.], v: [0., 1., 0.] };
        b.cylinder([0., 0., 0.], 18., 12., Skin::Of(Metal));
        b.mark(rim, &ring(c, 16., n), Port, 0., Line::Hair);
        let u = [0.707, -0.707, 0.];
        let f = Face { o: [13.4, 13.4, 0.], u, v: [0., 0., 1.] };
        b.mark(f, &round_rect(-9., 0.6, 18., 11., 3., b.pick(2, 4, 6)), Glass, 0., Line::Hair);
        pulse(b, f, [-6.4, 3.], [9., 6.], b.pick(1.5, 1.1, 1.));
        b.lamp(f, [5.6, 6.], b.pick(1.6, 1.2, 1.1), Activity);
    });
}

pub fn headset(b: &mut Builder) {
    b.group(|b| {
        let n = b.pick(3, 5, 9);
        // The band goes round the back of the head.
        let line: Vec<V3> = arc([0., -8.], 17., 1.02 * PI, 1.98 * PI, b.pick(8, 14, 24))
            .iter()
            .map(|p| [p[0], p[1], 12.])
            .collect();
        b.tube(&line, 2.4, Port);
        b.prism(Axis::Y, &round_rect(-19., 0., 38., 22., 7., n), -8., 8., BODY);
        let f = Face { o: [0., 8., 0.], u: [1., 0., 0.], v: [0., 0., 1.] };
        b.mark(f, &round_rect(-16., 3., 32., 16., 5., n), Glass, 0., Line::Fine);
        for x in [-10., 10.] {
            b.disc(f, [x, 11.], b.pick(3., 2.6, 2.4), Accent, 0., Line::None);
        }
        b.trace(f, &[[-10., 11.], [10., 11.]], b.pick(1.6, 1.2, 1.), Accent);
        b.lamp(f, [0., 20.4], b.pick(1.1, 0.8, 0.7), Power);
    });
}
