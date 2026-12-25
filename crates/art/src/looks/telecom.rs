//! Carriers, converters and the small boxes between networks.

use super::*;

// ---- providers and clouds -------------------------------------------------

pub fn isp_exchange(b: &mut Builder) {
    plate(b, 60., 44.);
    let hall = b.bevel([4., 4., 2.4], [34., 34., 26.], 0.8, BODY);
    let rows = b.pick(2, 3, 3);
    for r in 0..rows {
        for c in 0..b.pick(2, 4, 4) {
            let (w, h) = (29. / b.pick(2., 4., 4.), 21. / rows as f32);
            let lit = r == 1 && c == 1;
            b.rect(
                hall.front,
                [3. + c as f32 * w, 3. + r as f32 * h],
                [w * 0.7, h * 0.6],
                if lit { Accent } else { Glass },
                0.,
            );
        }
    }
    let low = b.bevel([38., 10., 2.4], [17., 28., 14.], 0.6, BODY);
    b.vents(low.front, [2.6, 3.], [12., 7.], b.pick(3, 5, 7));
    b.group(|b| {
        b.tube(&[[14., 14., 28.4], [14., 14., 46.]], 1.2, Print);
        let view = facing([14., 14., 41.]);
        b.disc(view, [0., 0.], 7.4, BodyTop, 0., Line::Hair);
        b.disc(view, [0., 0.], 5., BodyTop, -0.18, Line::Fine);
        b.lamp(view, [0., 0.], b.pick(2., 1.6, 1.5), Power);
    });
}

pub fn street_cabinet(b: &mut Builder) {
    b.cube([-2., -2., 0.], [50., 24., 4.], Skin::Of(Metal));
    let case = b.bevel([0., 0., 4.], [46., 20., 42.], 1.2, BODY);
    let f = case.front;
    for x in [2., 23.6] {
        b.panel(f, [x, 3.], [20.4, 35.], Body, 0.35);
        b.vents(f, [x + 3., 29.], [14.4, 5.], b.pick(3, 5, 7));
    }
    b.trace(f, &[[20., 17.], [20., 23.]], b.pick(1.8, 1.2, 1.), Port);
    // Glass in, copper out.
    b.trace(f, &[[27., 12.], [31., 12.], [35., 19.], [40., 19.]], b.pick(2.4, 1.8, 1.5), Accent);
    b.disc(f, [27., 12.], 2., Accent, 0., Line::None);
    b.lamp(f, [40., 19.], b.pick(2.2, 1.9, 1.8), Power);
    if b.high() {
        b.vents(case.side, [3., 28.], [13., 7.], 6);
    }
}

pub fn cloud_internet(b: &mut Builder) {
    b.group(|b| {
        let (c, r) = ([0., 0., 22.], 20.);
        b.ball(c, r, BODY);
        globe_lines(b, c, r);
        let view = facing([14., 14., 36.]);
        b.trace(view, &[[-15., -9.], [-4., 2.], [10., -4.]], b.pick(2.4, 1.8, 1.5), Accent);
        b.disc(view, [-15., -9.], 2.6, Accent, 0., Line::None);
        b.disc(view, [-4., 2.], 2.6, Accent, 0., Line::None);
        b.lamp(view, [10., -4.], b.pick(3., 2.6, 2.4), Power);
    });
}

pub fn cloud_private(b: &mut Builder) {
    let f = small_cloud(b, [0., 0., 0.], 58., 17., BODY);
    b.trace(f, &[[9., 7.], [20., 7.], [28., 15.]], b.pick(2.2, 1.7, 1.5), Metal);
    b.group(|b| {
        let hoop: Vec<V3> =
            arc([35., 21.], 6.4, 0., PI, b.pick(8, 12, 20)).iter().map(|p| [p[0], 22., p[1]]).collect();
        let mut shackle = vec![[41.4, 22., 14.]];
        shackle.extend(hoop);
        shackle.push([28.6, 22., 14.]);
        b.tube(&shackle, 1.7, Metal);
        let body = b.bevel([25., 18.5, -2.], [20., 7., 17.], 0.9, Skin::Of(Accent));
        b.rect(body.front, [9., 3.4], [2., 6.], BodyTop, 0.);
        b.disc(body.front, [10., 10.], 2.8, BodyTop, 0., Line::None);
        b.lamp(body.front, [10., 10.], 1.3, Power);
    });
}

// ---- converters and helpers -----------------------------------------------

/// Copper goes in as a square wave and comes out as light.
fn copper_to_light(b: &mut Builder, f: Face, [x, y]: Pt, [w, h]: Pt) {
    let t = b.pick(2., 1.5, 1.3);
    let wave = [[0., 0.], [0.14, 0.], [0.14, 1.], [0.28, 1.], [0.28, 0.], [0.42, 0.]];
    let wave: Vec<Pt> = wave.iter().map(|p| [x + w * p[0], y + h * (0.1 + p[1] * 0.8)]).collect();
    b.trace(f, &wave, t, Print);
    let (from, to) = ([x + w * 0.56, y + h * 0.5], [x + w, y + h * 0.5]);
    b.trace(f, &[from, to], t * 1.3, Accent);
    b.trace(f, &[[to[0] - h * 0.42, to[1] - h * 0.42], to, [to[0] - h * 0.42, to[1] + h * 0.42]], t, Accent);
}

pub fn converter_box(b: &mut Builder) {
    feet(b, [0., 0.], [34., 26.]);
    let case = b.bevel([0., 0., 1.2], [34., 26., 10.], 1., BODY);
    let f = case.front;
    b.led(f, [2.6, 5.8], [2.2, 2.2], Power);
    b.led(f, [2.6, 2.2], [2.2, 2.2], Link);
    b.port(f, [7., 2.], [8., 6.]);
    b.rect(f, [18.4, 2.], [13., 6.], Metal, 0.);
    b.disc(f, [21.8, 5.], 2.3, Accent, 0., Line::None);
    b.disc(f, [28., 5.], 2.3, Port, 0., Line::None);
    copper_to_light(b, case.top, [5., 8.], [24., 10.]);
    b.tube(
        &curve([22., 26., 6.], [22., 38., 6.], [20., 38., 0.6], [12., 46., 0.6], b.pick(6, 10, 18)),
        0.9,
        Accent,
    );
}

pub fn converter_rail(b: &mut Builder) {
    din_rail(b, -13., 40., 15.);
    let case = b.bevel([0., 0., 0.], [14., 28., 36.], 1., BODY);
    let f = case.front;
    b.led(f, [3., 30.], [2.6, 2.6], Power);
    b.led(f, [8., 30.], [2.6, 2.6], Link);
    b.port(f, [3., 18.], [8., 7.]);
    b.rect(f, [2.4, 3.], [9.2, 11.], Metal, 0.);
    b.disc(f, [7., 11.], 2.1, Accent, 0., Line::None);
    b.disc(f, [7., 6.], 2.1, Port, 0., Line::None);
    copper_to_light(b, case.side, [4., 13.], [20., 9.]);
}

pub fn converter_chassis(b: &mut Builder) {
    rack_unit(b, [56., 28., 19.], 0., |b, case| {
        let f = case.front;
        let cards = b.pick(6, 10, 14);
        let pitch = 51. / cards as f32;
        for i in 0..cards {
            let x = 2.6 + i as f32 * pitch;
            b.rect(
                f,
                [x, 1.8],
                [pitch * 0.86, 15.2],
                if i == 2 { Accent } else { Body },
                if i == 2 { 0. } else { 0.4 },
            );
            if b.mid() {
                b.rect(f, [x + pitch * 0.2, 3.4], [pitch * 0.46, 3.8], Port, 0.);
                b.rect(f, [x + pitch * 0.2, 8.4], [pitch * 0.46, 3.8], Metal, -0.2);
            } else {
                b.rect(f, [x + pitch * 0.2, 4.], [pitch * 0.46, 6.], Port, 0.);
            }
            if i % 3 == 0 {
                b.led(f, [x + pitch * 0.24, 13.8], [pitch * 0.38, 1.8], if i == 0 { Power } else { Link });
            }
        }
        copper_to_light(b, case.top, [12., 9.], [32., 11.]);
    });
}

pub fn kvm_switch(b: &mut Builder) {
    let case = b.slab([0., 0., 0.], [46., 26., 9.], 2.4, BODY);
    let f = case.front;
    let count = b.pick(4, 4, 4);
    for i in 0..count {
        let x = 5. + i as f32 * 9.6;
        b.panel(f, [x, 2.], [7.4, 5.], if i == 1 { Accent } else { Metal }, 0.);
        b.led(f, [x + 2.4, 3.6], [2.6, 1.8], if i == 1 { Power } else { Link });
    }
    // Screen, keys and pointer, one of each for all of them.
    let t = b.pick(1.5, 1.1, 0.9);
    let top = case.top;
    b.panel(top, [6., 8.], [13., 10.], Glass, 0.);
    b.trace(top, &[[9., 5.6], [16., 5.6]], t, Print);
    b.panel(top, [22.4, 8.6], [12.6, 7.], Metal, 0.2);
    if b.mid() {
        for r in 0..2 {
            b.trace(top, &[[24., 10.6 + r as f32 * 3.], [33.4, 10.6 + r as f32 * 3.]], t, Print);
        }
    }
    b.disc(top, [40.4, 12.4], 2.8, Print, 0., Line::None);
}

pub fn kvm_drawer(b: &mut Builder) {
    b.cube([-4., 6., 0.], [68., 1.4, 7.], Skin::Of(Metal));
    b.bevel([0., -20., 0.], [60., 28., 7.], 0.6, BODY);
    b.group(|b| {
        // Slid out, with its lid up.
        let shelf = b.cube([3., 8., 1.6], [54., 24., 3.], BODY);
        keyboard(b, shelf.top, [4., 6.], [33., 14.]);
        b.panel(shelf.top, [40., 7.], [10., 11.], BodyTop, -0.25);
        let back = [[8., 4.6], [10.4, 4.6], [5.4, 35.], [3., 35.]];
        b.prism(Axis::X, &back, 5., 55., BODY);
        let f = Face { o: [5., 10.4, 4.6], u: [1., 0., 0.], v: [0., -0.162, 0.987] };
        glass(b, f, [2.4, 2.6], [45.2, 25.6]);
        window(b, f, [2.4, 2.6], [45.2, 25.6]);
        b.led(shelf.front, [48., 0.8], [3.4, 1.4], Power);
    });
}

pub fn poe_single(b: &mut Builder) {
    b.tube(
        &curve([26., 3., 5.], [26., -12., 5.], [40., -12., 0.8], [50., -18., 0.8], b.pick(6, 10, 18)),
        1.1,
        Port,
    );
    let case = b.slab([0., 0., 0.], [40., 20., 11.], 3., BODY);
    b.port(case.front, [7., 2.4], [8., 6.]);
    b.port(case.front, [18., 2.4], [8., 6.]);
    b.led(case.front, [31., 4.], [3.6, 3.], Power);
    bolt(b, case.top, [15., 3.], [11., 14.], Accent);
    b.tube(
        &curve([11., 20., 5.], [11., 32., 5.], [8., 30., 0.6], [2., 40., 0.6], b.pick(6, 10, 18)),
        0.9,
        Print,
    );
    b.tube(
        &curve([22., 20., 5.], [22., 32., 5.], [20., 32., 0.6], [16., 42., 0.6], b.pick(6, 10, 18)),
        0.9,
        Accent,
    );
}

pub fn poe_midspan(b: &mut Builder) {
    rack_unit(b, [60., 28., 8.6], 0., |b, case| {
        let f = case.front;
        b.led(f, [2., 3.], [2.2, 2.4], Power);
        if b.mid() {
            ports(b, f, [6., 1.2], [51., 6.], [12, 2], 4);
        } else {
            for y in [1.2, 4.8] {
                b.rect(f, [7., y], [48., 2.6], Port, 0.);
            }
        }
        bolt(b, case.top, [23., 5.], [14., 18.], Accent);
        for x in [8., 42.] {
            b.trace(case.top, &[[x, 14.], [x + 10., 14.]], b.pick(1.8, 1.4, 1.2), Print);
        }
    });
}

/// Bars that rise with the signal.
fn bars(b: &mut Builder, f: Face, [x, y]: Pt, [w, h]: Pt) {
    for i in 0..4 {
        let k = i as f32;
        b.rect(
            f,
            [x + w * k * 0.26, y],
            [w * 0.18, h * (0.34 + k * 0.22)],
            if i == 3 { Print } else { Accent },
            0.,
        );
    }
}

fn paddle(b: &mut Builder, x: f32, y: f32, z: f32, h: f32) {
    b.group(|b| {
        b.tube(&[[x, y, z], [x, y, z + 4.]], 1.3, Port);
        b.prism(
            Axis::Y,
            &round_rect(x - 2.4, z + 3., 4.8, h, 2.3, b.pick(2, 4, 7)),
            y - 0.9,
            y + 0.9,
            Skin::Of(Port),
        );
    });
}

pub fn cellular_desktop(b: &mut Builder) {
    paddle(b, 6., 2., 6., 27.);
    paddle(b, 32., 2., 6., 27.);
    let case = b.bevel([0., 4., 0.], [38., 26., 10.], 1., BODY);
    b.led(case.front, [3., 5.6], [2.4, 2.4], Power);
    b.led(case.front, [3., 2.], [2.4, 2.4], Activity);
    ports(b, case.front, [8., 2.2], [19., 5.4], [b.pick(2, 4, 4), 1], 9);
    b.rect(case.front, [29.4, 3.2], [6., 3.], Port, 0.);
    bars(b, case.top, [11., 6.], [18., 14.]);
}

pub fn cellular_rugged(b: &mut Builder) {
    // Fins and lugs, for a vehicle or a machine.
    for y in [4., 18.] {
        b.cube([-6., y, 3.], [6., 6., 2.], Skin::Of(Metal));
    }
    let case = b.bevel([0., 0., 3.], [44., 28., 12.], 0.8, BODY);
    let fins = b.pick(4, 7, 9);
    b.rect(case.top, [19., 2.], [23., 24.], Port, 0.2);
    for i in 0..fins {
        let w = 23. / fins as f32;
        b.rect(case.top, [19. + (i as f32 + 0.2) * w, 2.], [w * 0.55, 24.], BodyTop, 0.);
    }
    bars(b, case.top, [4., 7.], [12., 13.]);
    b.led(case.front, [2.8, 7.], [2.2, 2.4], Power);
    b.led(case.front, [2.8, 3.], [2.2, 2.4], Activity);
    b.port(case.front, [8., 3.], [7., 6.]);
    for i in 0..3 {
        let c = [22. + i as f32 * 7.4, 6.];
        b.disc(case.front, c, 2.9, Metal, 0., Line::Fine);
        b.disc(case.front, c, 1.3, if i == 1 { Accent } else { Port }, 0., Line::None);
    }
    for y in [4., 18.] {
        b.cube([44., y, 3.], [6., 6., 2.], Skin::Of(Metal));
    }
}

pub fn cellular_outdoor(b: &mut Builder) {
    mast(b, [8., 0.], 58.);
    paddle(b, -3., 9., 44., 14.);
    paddle(b, 19., 9., 44., 14.);
    let f = upright(b, [-8., 16.], [32., 30.], 4., [5., 14.], BODY);
    bars(b, f, [0., 24.], [18., 16.]);
    b.lamp(f, [18.6, 20.6], b.pick(1.8, 1.4, 1.3), Power);
    if b.mid() {
        for x in [0., 5.] {
            b.disc(f, [x, 20.4], 1.4, Port, 0., Line::None);
        }
    }
    b.tube(
        &curve([4., 12., 16.], [4., 13., 6.], [2., 18., 0.8], [-10., 22., 0.8], b.pick(6, 10, 18)),
        0.9,
        Port,
    );
}

// ---- dishes and masts -----------------------------------------------------

/// A dish seen three quarters on, looking up and to the left of the viewer.
fn dish(b: &mut Builder, c: V3, r: f32) -> Face {
    let k = 1.22;
    let f = Face { o: c, u: [0.84 * k, -0.5 * k, 0.1], v: [0.12, -0.42 * k, 0.86 * k] };
    let back = Face { o: [c[0], c[1] - 3., c[2] - 2.], ..f };
    b.part_box(c.map(|v| v - r * 0.5), c.map(|v| v + r * 0.5));
    b.disc(back, [0., 0.], r, BodySide, 0., Line::Hair);
    b.disc(f, [0., 0.], r, BodyTop, 0., Line::Hair);
    b.disc(f, [-r * 0.05, r * 0.05], r * 0.84, Body, 0., Line::Fine);
    b.disc(f, [-r * 0.12, r * 0.12], r * 0.56, Body, -0.18, Line::None);
    f
}

fn feed(b: &mut Builder, f: Face, r: f32) {
    let tip = [f.o[0] - r * 0.05, f.o[1] + r * 0.95, f.o[2] + r * 0.5];
    let t = b.pick(0.9, 0.75, 0.7);
    for p in [[-r * 0.72, -r * 0.5], [r * 0.72, -r * 0.5], [0., r * 0.86]] {
        b.tube(&[f.at(p), tip], t, Metal);
    }
    let end = facing(tip);
    b.disc(end, [0., 0.], r * 0.17, Port, 0., Line::Hair);
    b.lamp(end, [0., 0.], r * 0.09, Power);
}

pub fn satellite_dish(b: &mut Builder) {
    let base = b.slab([-14., -12., 0.], [28., 24., 2.6], 4., BODY);
    b.trace(base.top, &[[14., 12.], [14., 2.]], b.pick(2.2, 1.7, 1.5), Accent);
    b.group(|b| {
        b.tube(&[[0., 0., 2.], [0., 0., 20.]], 2.2, Metal);
        let f = dish(b, [0., 4., 28.], 19.);
        b.disc(f, [0., 0.], 3., Accent, 0., Line::None);
        feed(b, f, 19.);
    });
}

pub fn satellite_flat(b: &mut Builder) {
    b.group(|b| {
        b.tube(&[[0., 0., 1.], [0., 0., 18.]], 2., Metal);
        for (x, y) in [(-14., -4.), (12., -8.), (2., 15.)] {
            b.tube(&[[0., 0., 11.], [x, y, 0.]], 1.2, Metal);
        }
        // A flat panel tipped to the sky.
        let tilt = [[-15., 25.], [15., 14.], [15.8, 16.4], [-14.2, 27.4]];
        b.prism(Axis::X, &tilt, -24., 24., BODY);
        let len = 31.95;
        let f = Face { o: [-24., 15.8, 16.4], u: [1., 0., 0.], v: [0., -30. / len, 11. / len] };
        b.mark(f, &round_rect(2., 2., 44., len - 4., 3., b.pick(2, 4, 7)), Glass, 0.2, Line::Fine);
        for i in 0..b.pick(3, 5, 8) {
            let x = 6. + i as f32 * 36. / (b.pick(3., 5., 8.) - 1.);
            b.trace(f, &[[x, 5.], [x, len - 5.]], b.pick(0.9, 0.6, 0.45), Metal);
        }
        b.disc(f, [24., 16.], 5., Accent, 0., Line::None);
        b.lamp(f, [24., 16.], 2., Power);
    });
}

pub fn satellite_radome(b: &mut Builder) {
    let mount = b.slab([-15., -15., 0.], [30., 30., 7.], 4., BODY);
    b.led(mount.front, [6., 2.4], [3., 2.4], Power);
    b.led(mount.front, [11., 2.4], [3., 2.4], Link);
    ports(b, mount.front, [18., 1.8], [8., 3.4], [2, 1], 9);
    b.group(|b| {
        let n = b.pick(20, 28, 44);
        b.cylinder([0., 0., 7.], 12., 3., Skin::Of(Metal));
        b.loft(Axis::Z, &ring([0., 0.], 14., n), &ring([0., 0.], 18., n), 10., 16., BODY);
        b.cap([0., 0., 16.], 18., BODY);
        let view = facing([10., 10., 25.]);
        b.trace(
            view,
            &arc([0., -4.], 9., 0.2 * PI, 0.8 * PI, b.pick(6, 10, 18)),
            b.pick(2.2, 1.7, 1.5),
            Accent,
        );
        b.disc(view, [0., -3.], 2.4, Accent, 0., Line::None);
    });
}

/// Rays that leave towards the lower left, where the far end is.
fn beam(b: &mut Builder, c: V3) {
    b.group(|b| {
        let view = facing(c);
        b.part_box(c, c.map(|v| v + 0.1));
        for r in [6., 12.] {
            let w = b.pick(2.4, 1.9, 1.6);
            let n = b.pick(6, 9, 15);
            let mut band = arc([0., 0.], r + w / 2., 0.92 * PI, 1.42 * PI, n);
            band.extend(arc([0., 0.], r - w / 2., 1.42 * PI, 0.92 * PI, n));
            b.mark(view, &band, Print, 0., Line::None);
        }
    });
}

pub fn microwave_drum(b: &mut Builder) {
    mast(b, [0., 0.], 60.);
    b.cube([-4., -2., 34.], [8., 8., 4.], Skin::Of(Metal));
    let n = b.pick(20, 28, 48);
    let f = b.prism(Axis::Y, &ring([0., 36.], 17., n), 6., 19., BODY);
    b.disc(f, [0., 36.], 14.4, BodyTop, -0.05, Line::Fine);
    b.disc(f, [0., 36.], 5., Accent, 0., Line::None);
    b.lamp(f, [0., 36.], b.pick(2.2, 1.8, 1.7), Activity);
    beam(b, [-8., 34., 36.]);
}

pub fn microwave_flat(b: &mut Builder) {
    mast(b, [0., 0.], 58.);
    for z in [26., 42.] {
        b.cube([-3., -2., z], [6., 8., 3.], Skin::Of(Metal));
    }
    let f = upright(b, [-15., 20.], [30., 30.], 4., [6., 12.], BODY);
    b.mark(f, &round_rect(-11.6, 23.4, 23.2, 23.2, 2., b.pick(2, 4, 6)), BodyTop, -0.12, Line::Fine);
    b.mark(f, &[[0., 41.], [-6., 35.], [0., 29.], [6., 35.]], Accent, 0., Line::None);
    b.lamp(f, [11., 22.4], b.pick(1.6, 1.2, 1.), Power);
    beam(b, [-10., 28., 34.]);
}

pub fn microwave_grid(b: &mut Builder) {
    mast(b, [0., 0.], 62.);
    b.group(|b| {
        let f = Face { o: [0., 8., 38.], u: [1., 0., 0.], v: [0., 0., 1.] };
        b.part_box([-20., 4., 24.], [20., 10., 52.]);
        // A dish of bars, which the wind goes through.
        let bars = b.pick(5, 8, 11);
        for i in 0..bars {
            let z = -14. + 28. * i as f32 / (bars - 1) as f32;
            let half = 20. * (1. - (z / 15.5).powi(2)).max(0.12).sqrt();
            b.trace(f, &[[-half, z], [half, z]], b.pick(1.6, 1.1, 0.9), Print);
        }
        let n = b.pick(16, 26, 44);
        let oval: Vec<Pt> = ring([0., 0.], 1., n).iter().map(|p| [p[0] * 20., p[1] * 15.]).collect();
        let mut line = oval.clone();
        line.push(oval[0]);
        b.trace(f, &line, b.pick(2., 1.5, 1.3), Metal);
        b.tube(&[[0., 8., 38.], [0., 22., 38.]], 1.3, Metal);
        let tip = b.cube([-3.4, 20., 34.6], [6.8, 4., 6.8], Skin::Of(Accent));
        b.lamp(tip.front, [3.4, 3.4], b.pick(1.8, 1.4, 1.3), Power);
    });
}

fn sector(b: &mut Builder, at: V3, h: f32, skin: Skin) {
    b.bevel(at, [7., 5., h], 0.7, skin);
}

pub fn station_mast(b: &mut Builder) {
    b.cylinder([0., 0., 0.], 15., 2.4, BODY);
    let hut = b.bevel([9., 5., 0.], [15., 13., 14.], 0.7, BODY);
    b.led(hut.front, [2.4, 8.4], [3.4, 3.], Power);
    b.vents(hut.front, [2.4, 2.4], [10., 3.6], b.pick(3, 4, 6));
    b.group(|b| {
        b.tube(&[[0., 0., 2.], [0., 0., 68.]], b.pick(2.4, 2.2, 2.2), Metal);
        sector(b, [-3.5, -13., 48.], 20., BODY);
        b.tube(&[[0., 0., 58.], [0., -9., 58.]], 1.1, Print);
        b.tube(&[[-10., 5., 58.], [0., 0., 58.], [10., 5., 58.]], 1.1, Print);
        sector(b, [-15., 5., 48.], 20., BODY);
        sector(b, [8., 5., 48.], 20., Skin::Of(Accent));
        b.lamp(facing([0., 0., 71.]), [0., 0.], b.pick(2.4, 2., 1.9), Activity);
    });
}

pub fn station_small_cell(b: &mut Builder) {
    b.group(|b| {
        b.cylinder([0., 0., 0.], 8., 2., BODY);
        b.tube(&[[0., 0., 2.], [0., 0., 52.]], 2., Metal);
        // A street light with something else on it.
        b.tube(
            &curve([0., 0., 51.], [0., 0., 68.], [0., -4., 70.], [0., -20., 68.], b.pick(6, 10, 18)),
            1.7,
            Metal,
        );
        b.cube([-4., -31., 65.], [8., 13., 3.4], BODY);
    });
    b.group(|b| {
        let n = b.pick(18, 26, 40);
        b.prism(Axis::Z, &ring([0., 0.], 8.6, n), 22., 40., BODY);
        let wall = Face { o: [6.2, 6.2, 22.], u: [0.707, -0.707, 0.], v: [0., 0., 1.] };
        b.trace(wall, &[[-3.6, 5.], [3.6, 5.]], b.pick(2.2, 1.7, 1.5), Accent);
        b.lamp(wall, [0., 12.], b.pick(2.4, 1.9, 1.8), Activity);
    });
    b.group(|b| {
        for from in [0.8, -0.2] {
            let w = b.pick(2.2, 1.8, 1.5);
            let view = facing([2., 2., 33.]);
            b.part_box([9., 9., 30.], [9.1, 9.1, 30.1]);
            for r in [15., 21.] {
                b.trace(view, &arc([0., 0.], r, from * PI, (from + 0.4) * PI, b.pick(6, 9, 15)), w, Print);
            }
        }
    });
}

pub fn station_rooftop(b: &mut Builder) {
    let roof = b.bevel([0., 0., 0.], [52., 40., 16.], 0.8, BODY);
    for i in 0..b.pick(3, 5, 5) {
        let w = 48. / b.pick(3., 5., 5.);
        b.rect(roof.front, [2.6 + i as f32 * w, 4.], [w * 0.66, 7.], if i == 1 { Accent } else { Glass }, 0.);
    }
    b.panel(roof.top, [2., 2.], [48., 36.], BodyTop, -0.12);
    let unit = b.bevel([30., 8., 16.], [15., 13., 11.], 0.6, BODY);
    b.led(unit.front, [2.4, 6.], [3., 2.6], Power);
    b.vents(unit.front, [6.6, 2.], [6.4, 6.4], b.pick(2, 3, 4));
    for (x, y) in [(6., 8.), (8., 28.)] {
        b.group(|b| {
            b.tube(&[[x, y, 16.], [x, y, 50.]], 1.4, Metal);
            b.bevel([x - 3.4, y + 1.6, 28.], [6.8, 4.6, 20.], 0.7, BODY);
        });
    }
    b.group(|b| {
        b.tube(&[[42., 31., 16.], [42., 31., 44.]], 1.4, Metal);
        b.bevel([38.6, 32.6, 23.], [6.8, 4.6, 19.], 0.7, Skin::Of(Accent));
        b.lamp(facing([42., 31., 47.]), [0., 0.], b.pick(2., 1.6, 1.5), Activity);
    });
}

// ---- access networks ------------------------------------------------------

pub fn dslam_chassis(b: &mut Builder) {
    let case = b.bevel([0., 0., 0.], [48., 28., 38.], 1., BODY);
    let f = case.front;
    let cards = b.pick(5, 9, 12);
    let pitch = 44. / cards as f32;
    for i in 0..cards {
        let x = 2. + i as f32 * pitch;
        b.panel(f, [x, 9.], [pitch * 0.9, 26.], Body, 0.4);
        b.rect(f, [x + pitch * 0.22, 11.], [pitch * 0.44, 13.], Port, 0.);
        if i % 2 == 0 || !b.mid() {
            b.led(f, [x + pitch * 0.25, 29.], [pitch * 0.4, 2.4], if i == 0 { Power } else { Activity });
        }
    }
    b.vents(f, [3., 2.], [42., 4.6], b.pick(4, 8, 12));
    // Telephone pairs, a great many of them, in one thick bundle.
    for (at, m) in [(9., Print), (20., Accent), (31., Print)] {
        b.tube(
            &curve([at, 28., 16.], [at, 40., 16.], [at, 38., 0.], [at - 8., 46., 0.], b.pick(6, 10, 18)),
            1.5,
            m,
        );
    }
}

pub fn olt_chassis(b: &mut Builder) {
    let case = b.bevel([0., 0., 0.], [48., 26., 38.], 1., BODY);
    let f = case.front;
    let rows = b.pick(4, 5, 5);
    let pitch = 31. / rows as f32;
    for r in 0..rows {
        let y = 2.4 + r as f32 * pitch;
        b.panel(
            f,
            [2., y],
            [44., pitch * 0.88],
            if r == 2 { Accent } else { Body },
            if r == 2 { 0. } else { 0.4 },
        );
        b.led(f, [3.4, y + pitch * 0.3], [2., pitch * 0.3], if r == 0 { Power } else { Activity });
        if b.mid() {
            for c in 0..8 {
                b.disc(f, [10.6 + c as f32 * 4.6, y + pitch * 0.44], 1.5, Port, 0., Line::None);
            }
        } else {
            b.rect(f, [9., y + pitch * 0.26], [34., pitch * 0.36], Port, 0.);
        }
    }
    fan_out(b, case.top, [9., 5.], [30., 16.]);
}

/// One strand of glass that a splitter shares out.
fn fan_out(b: &mut Builder, f: Face, [x, y]: Pt, [w, h]: Pt) {
    let t = b.pick(1.8, 1.4, 1.2);
    let c = [x + w * 0.42, y + h / 2.];
    b.trace(f, &[[x, c[1]], c], t * 1.4, Accent);
    for k in b.pick(&[0., 0.5, 1.][..], &[0., 0.33, 0.67, 1.][..], &[0., 0.33, 0.67, 1.][..]) {
        b.trace(f, &[c, [x + w, y + h * k]], t * 0.8, Print);
        b.disc(f, [x + w, y + h * k], t * 0.9, Print, 0., Line::None);
    }
    b.mark(
        f,
        &[[c[0] - 3., c[1]], [c[0] + 3.4, c[1] - 4.2], [c[0] + 3.4, c[1] + 4.2]],
        Accent,
        0.,
        Line::None,
    );
}

pub fn olt_compact(b: &mut Builder) {
    rack_unit(b, [60., 28., 8.6], 0., |b, case| {
        let f = case.front;
        b.led(f, [2., 3.2], [2.2, 2.4], Power);
        let count = b.pick(6, 16, 16);
        let pitch = 50. / count as f32;
        for i in 0..count {
            let x = 6.6 + i as f32 * pitch;
            b.rect(f, [x, 1.6], [pitch * 0.8, 5.4], Metal, 0.1);
            b.disc(
                f,
                [x + pitch * 0.4, 4.3],
                pitch * 0.28,
                if i % 5 == 1 { Accent } else { Port },
                0.,
                Line::None,
            );
        }
        fan_out(b, case.top, [13., 6.], [32., 16.]);
    });
}

pub fn ont_wall(b: &mut Builder) {
    b.cube([-6., -3., -6.], [44., 3., 46.], BODY);
    let f = upright(b, [0., 0.], [32., 34.], 4., [0., 8.], BODY);
    for i in 0..b.pick(3, 4, 4) {
        b.lamp(f, [7. + i as f32 * 5.4, 28.], b.pick(1.7, 1.3, 1.2), if i == 0 { Power } else { Link });
    }
    let t = b.pick(2.2, 1.6, 1.4);
    b.trace(f, &[[6., 9.], [16., 9.], [16., 20.], [26., 20.]], t, Print);
    b.disc(f, [26., 20.], 2.2, Print, 0., Line::None);
    b.group(|b| {
        b.tube(
            &curve([6., 4., 1.], [6., 4., -12.], [6., 12., -14.], [-6., 20., -14.], b.pick(6, 10, 18)),
            1.,
            Accent,
        );
        b.cube([4., 2., -4.], [4., 4., 5.], Skin::Of(Accent));
    });
    b.tube(&[[24., 4., 0.], [24., 4., -14.]], 1.1, Port);
}

pub fn ont_desktop(b: &mut Builder) {
    b.slab([-4., -2., 0.], [18., 28., 2.], 4., Skin::Of(Metal));
    let case = b.slab([0., 0., 2.], [10., 24., 32.], 3., BODY);
    for i in 0..b.pick(3, 4, 4) {
        b.lamp(
            case.front,
            [5., 26. - i as f32 * 5.],
            b.pick(1.6, 1.2, 1.1),
            if i == 0 { Power } else { Link },
        );
    }
    fan_out(b, case.side, [3., 9.], [18., 14.]);
    b.tube(
        &curve([5., 24., 5.], [5., 34., 5.], [4., 34., 0.6], [-4., 42., 0.6], b.pick(6, 10, 18)),
        0.9,
        Accent,
    );
}

pub fn ont_module(b: &mut Builder) {
    // The kind that plugs into a switch.
    b.group(|b| {
        let body = b.bevel([0., 0., 0.], [16., 40., 10.], 0.8, Skin::Of(Metal));
        b.panel(body.top, [3., 6.], [10., 20.], BodyTop, 0.);
        b.trace(body.top, &[[5.4, 11.], [10.6, 11.]], b.pick(1.4, 1., 0.9), Metal);
        b.trace(body.top, &[[5.4, 15.], [10.6, 15.]], b.pick(1.4, 1., 0.9), Metal);
        b.lamp(body.top, [8., 21.6], b.pick(1.8, 1.4, 1.3), Link);
        let nose = b.bevel([-1., 40., -1.], [18., 9., 12.], 0.8, BODY);
        b.disc(nose.front, [9., 6.], 3.6, Port, 0., Line::Fine);
        b.disc(nose.front, [9., 6.], 1.7, Accent, 0., Line::None);
        b.tube(
            &curve([8., 49., 5.], [8., 60., 5.], [10., 62., -4.], [24., 68., -4.], b.pick(6, 10, 18)),
            1.5,
            Accent,
        );
    });
}

/// Colours of light that share one strand.
fn prism_sign(b: &mut Builder, f: Face, [x, y]: Pt, [w, h]: Pt) {
    let t = b.pick(1.7, 1.3, 1.1);
    let c = [x + w * 0.5, y + h * 0.5];
    for k in [0., 0.5, 1.] {
        b.trace(f, &[[x, y + h * k], [c[0] - h * 0.2, c[1] + (k - 0.5) * h * 0.4]], t, Print);
    }
    b.trace(f, &[c, [x + w, c[1]]], t * 1.8, Accent);
    b.mark(
        f,
        &[[c[0] - h * 0.42, y - h * 0.04], [c[0] + h * 0.42, c[1]], [c[0] - h * 0.42, y + h * 1.04]],
        Metal,
        0.,
        Line::Hair,
    );
}

pub fn wdm_chassis(b: &mut Builder) {
    rack_unit(b, [56., 28., 27.], 0., |b, case| {
        let f = case.front;
        for i in 0..3 {
            let y = 2.2 + i as f32 * 7.8;
            b.panel(f, [2., y], [52., 7.], Body, 0.4);
            b.led(f, [3.6, y + 2.2], [2.2, 2.4], if i == 2 { Power } else { Activity });
            let count = b.pick(4, 8, 8);
            for c in 0..count {
                let w = 42. / count as f32;
                let at = [9. + c as f32 * w, y + 1.6];
                b.rect(f, at, [w * 0.7, 3.8], if c == i + 1 { Accent } else { Port }, 0.);
            }
        }
        prism_sign(b, case.top, [12., 6.], [32., 16.]);
    });
}

pub fn wdm_passive(b: &mut Builder) {
    let case = b.bevel([0., 0., 0.], [36., 26., 7.], 0.8, BODY);
    prism_sign(b, case.top, [6., 5.], [24., 16.]);
    let count = 4;
    for i in 0..count {
        let x = 5. + i as f32 * 8.;
        b.rect(case.front, [x, 1.6], [5., 3.8], Port, 0.);
    }
    b.led(case.front, [32.4, 2.6], [2., 2.], Link);
    for (at, land, m) in [(7.5, 0., Print), (15.5, 10., Metal), (23.5, 22., Print), (31.5, 34., Accent)] {
        b.tube(
            &curve([at, 26., 3.4], [at, 37., 3.4], [land, 36., 0.6], [land, 48., 0.6], b.pick(5, 9, 16)),
            0.9,
            m,
        );
    }
}

pub fn tap_inline(b: &mut Builder) {
    let case = b.bevel([0., 0., 0.], [40., 24., 9.], 0.9, BODY);
    ports(b, case.front, [4., 2.], [15., 5.], [2, 1], 9);
    ports(b, case.front, [23., 2.], [13., 5.], [2, 1], 9);
    b.led(case.front, [19.4, 3.4], [2.2, 2.2], Power);
    watch_line(b, case.top, [4., 4.], [32., 16.]);
}

/// A line that goes straight through, and a copy that turns off it.
fn watch_line(b: &mut Builder, f: Face, [x, y]: Pt, [w, h]: Pt) {
    let t = b.pick(2., 1.6, 1.3);
    b.trace(f, &[[x, y + h * 0.75], [x + w, y + h * 0.75]], t, Print);
    let end = [x + w * 0.72, y + h * 0.1];
    b.trace(f, &[[x + w * 0.3, y + h * 0.75], [x + w * 0.5, y + h * 0.1], end], t, Accent);
    b.disc(f, [x + w * 0.3, y + h * 0.75], t * 1.4, Accent, 0., Line::None);
    b.disc(f, end, t * 1.7, Accent, 0., Line::None);
    b.disc(f, end, t * 0.8, BodyTop, 0., Line::None);
}

pub fn tap_broker(b: &mut Builder) {
    rack_unit(b, [60., 28., 8.6], 0., |b, case| {
        let f = case.front;
        b.led(f, [2., 3.2], [2.2, 2.4], Power);
        let columns = b.pick(4, 12, 12);
        let pitch = 50. / columns as f32;
        for c in 0..columns {
            for y in [1.2, 4.6] {
                b.rect(
                    f,
                    [6.6 + c as f32 * pitch, y],
                    [pitch * 0.8, 2.6],
                    if c + 1 == columns { Accent } else { Port },
                    0.,
                );
            }
        }
        watch_line(b, case.top, [10., 6.], [38., 16.]);
    });
}

fn clock(b: &mut Builder, f: Face, c: Pt, r: f32) {
    b.disc(f, c, r, Print, 0., Line::None);
    b.disc(f, c, r * 0.84, BodyTop, 0., Line::None);
    if b.mid() {
        for k in 0..b.pick(4, 4, 12) {
            let a = k as f32 * TAU / b.pick(4., 4., 12.);
            b.trace(f, &[point(c, r * 0.76, a), point(c, r * 0.62, a)], r * 0.08, Print);
        }
    }
    b.trace(
        f,
        &[[c[0], c[1] + r * 0.56], c, [c[0] + r * 0.4, c[1] - r * 0.22]],
        r * b.pick(0.2, 0.15, 0.13),
        Accent,
    );
}

pub fn time_rack(b: &mut Builder) {
    rack_unit(b, [56., 26., 9.], 0., |b, case| {
        b.led(case.front, [3., 3.2], [2.6, 2.6], Power);
        glass(b, case.front, [9., 1.8], [22., 5.6]);
        b.trace(case.front, &[[12., 4.6], [27., 4.6]], b.pick(1.8, 1.4, 1.2), Accent);
        ports(b, case.front, [36., 2.2], [17., 4.6], [b.pick(2, 4, 4), 1], 9);
    });
    b.group(|b| {
        let n = b.pick(20, 28, 44);
        let f = b.prism(Axis::Y, &ring([28., 23.], 13., n), 10., 14., BODY);
        clock(b, f, [28., 23.], 11.6);
    });
}

pub fn time_aerial(b: &mut Builder) {
    let case = b.bevel([0., 0., 0.], [44., 28., 9.], 0.9, BODY);
    b.led(case.front, [3., 3.2], [2.6, 2.6], Power);
    ports(b, case.front, [24., 2.2], [17., 4.6], [b.pick(2, 4, 4), 1], 9);
    clock(b, Face { o: case.top.at([14., 14.]), ..case.top }, [0., 0.], 10.);
    b.group(|b| {
        let n = b.pick(16, 24, 36);
        b.tube(&[[35., 12., 9.], [35., 12., 26.]], 1.6, Metal);
        b.cylinder([35., 12., 26.], 7.4, 2., BODY);
        b.loft(Axis::Z, &ring([35., 12.], 7.4, n), &ring([35., 12.], 2., n), 28., 35., BODY);
    });
    b.waves([35., 12., 38.], &[5., 10.], b.pick(2.2, 1.8, 1.5), Print);
}

/// A handset, seen from the side.
fn handset(b: &mut Builder, f: Face, [x, y]: Pt, s: f32, m: Material) {
    let t = s * 0.2;
    b.trace(f, &arc([x, y - s * 0.2], s * 0.52, 0.12 * PI, 0.88 * PI, b.pick(6, 10, 18)), t, m);
    for k in [-1., 1.] {
        let c = [x + k * s * 0.47, y - s * 0.14];
        b.rect(f, [c[0] - s * 0.17, c[1] - s * 0.13], [s * 0.34, s * 0.28], m, 0.);
    }
}

pub fn pbx_rack(b: &mut Builder) {
    rack_unit(b, [56., 30., 17.], 0., |b, case| {
        let f = case.front;
        b.led(f, [2.6, 11.], [2.6, 2.6], Power);
        b.led(f, [2.6, 6.], [2.6, 2.6], Activity);
        for r in 0..2 {
            ports(b, f, [8., 2. + r as f32 * 7.], [44., 5.6], [b.pick(4, 12, 12), 1], 4);
        }
        handset(b, case.top, [28., 16.], 24., Accent);
    });
}

pub fn pbx_wall(b: &mut Builder) {
    b.cube([-5., -3., -5.], [42., 3., 48.], BODY);
    let case = b.bevel([0., 0., 0.], [32., 12., 38.], 1., BODY);
    let f = case.front;
    handset(b, f, [16., 25.], 20., Accent);
    b.led(f, [4., 4.6], [3., 3.], Power);
    ports(b, f, [11., 3.8], [17., 4.8], [b.pick(3, 4, 4), 1], 9);
    if b.mid() {
        b.trace(f, &[[3., 12.], [29., 12.]], 0.7, Metal);
    }
}
