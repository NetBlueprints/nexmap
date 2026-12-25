//! Services that have no box of their own. Each is a small scene on a plate.

use super::*;

pub fn queue(b: &mut Builder) {
    let base = plate(b, 66., 28.);
    b.trace(base, &[[4., 5.], [62., 5.]], b.pick(1.8, 1.4, 1.2), Print);
    b.trace(base, &[[57., 1.6], [62., 5.], [57., 8.4]], b.pick(1.8, 1.4, 1.2), Print);
    for i in 0..4 {
        let own = i == 3;
        let one = b.bevel(
            [5. + i as f32 * 14.6, 5., 2.4],
            [11., 12., 12.],
            0.8,
            if own { Skin::Of(Accent) } else { BODY },
        );
        let ink = if own { BodyTop } else { Port };
        b.trace(one.front, &[[2.6, 8.], [8.4, 8.]], b.pick(1.5, 1.1, 0.9), ink);
        b.trace(one.front, &[[2.6, 5.], [6.4, 5.]], b.pick(1.5, 1.1, 0.9), ink);
        if !own {
            b.led(one.front, [7.6, 1.6], [2., 1.8], if i == 0 { Power } else { Activity });
        }
    }
}

pub fn cache(b: &mut Builder) {
    let base = plate(b, 48., 48.);
    // Something fetched once and kept close.
    for a in [0.12, 1.12] {
        let line = arc([24., 24.], 21.4, a * PI, (a + 0.62) * PI, b.pick(8, 14, 24));
        b.trace(base, &line, b.pick(2., 1.5, 1.3), Print);
    }
    let c = [24., 24.];
    let top = b.cylinder([24., 24., 2.4], 17., 12., BODY);
    b.disc(top, c, 13.4, BodyTop, -0.12, Line::Fine);
    bolt(b, Face { o: top.at(c), u: [1., 0., 0.], v: [0., -1., 0.] }, [-7., -10.], [14., 20.], Accent);
    let a = 0.27 * PI;
    let wall = Face {
        o: [24. + 17. * a.cos(), 24. + 17. * a.sin(), 2.4],
        u: [a.sin(), -a.cos(), 0.],
        v: [0., 0., 1.],
    };
    b.led(wall, [-1.4, 4.4], [2.8, 2.8], Power);
}

pub fn cdn(b: &mut Builder) {
    let base = plate(b, 58., 58.);
    let hosts = [[6., 6.], [44., 6.], [6., 44.], [44., 44.]];
    for [x, y] in hosts {
        b.trace(base, &[[29., 29.], [x + 4., 58. - y - 4.]], b.pick(2., 1.5, 1.3), Accent);
    }
    for (i, [x, y]) in hosts.into_iter().enumerate().take(3) {
        let one = b.bevel([x, y, 2.4], [8., 8., 8.], 0.7, BODY);
        b.led(one.front, [2., 2.8], [4., 2.6], if i == 0 { Power } else { Link });
    }
    b.group(|b| {
        let c = [29., 29., 19.];
        b.ball(c, 14.6, BODY);
        globe_lines(b, c, 14.6);
    });
    let near = b.bevel([44., 44., 2.4], [8., 8., 8.], 0.7, Skin::Of(Accent));
    b.led(near.front, [2., 2.8], [4., 2.6], Activity);
}

pub fn dns(b: &mut Builder) {
    plate(b, 54., 34.);
    // Names on the left, numbers on the right.
    for i in 0..2 {
        b.bevel([5. + i as f32 * 3., 6. + i as f32 * 5., 2.4], [38., 2., 34.], 0., BODY);
    }
    b.group(|b| {
        let card = b.cube([11., 17., 2.4], [38., 2.4, 34.], BODY);
        let f = card.front;
        for i in 0..3 {
            let y = 7. + i as f32 * 9.;
            let own = i == 1;
            let t = b.pick(2.6, 2., 1.8);
            b.trace(f, &[[4., y], [15., y]], t, if own { Accent } else { Print });
            b.trace(f, &[[18.4, y - 2.2], [21., y], [18.4, y + 2.2]], b.pick(1.4, 1., 0.9), Metal);
            for k in 0..3 {
                b.disc(
                    f,
                    [25.6 + k as f32 * 4., y],
                    b.pick(1.5, 1.2, 1.1),
                    if own { Accent } else { Print },
                    0.,
                    Line::None,
                );
            }
        }
        b.lamp(f, [34.4, 31.4], b.pick(1.4, 1., 0.9), Power);
    });
}

pub fn identity(b: &mut Builder) {
    plate(b, 46., 32.);
    b.group(|b| {
        let f = upright(b, [6., 5.], [34., 44.], 3.4, [14., 17.4], BODY);
        b.trace(f, &[[19., 45.4], [27., 45.4]], b.pick(2.4, 2., 1.8), Port);
        b.rect(f, [11., 22.], [24., 19.], BodyTop, -0.25);
        person(b, f, [23., 27.8], 15., Accent);
        b.trace(f, &[[12., 16.4], [34., 16.4]], b.pick(2.2, 1.8, 1.6), Print);
        b.trace(f, &[[12., 11.6], [26., 11.6]], b.pick(1.8, 1.4, 1.2), Metal);
        b.lamp(f, [33.4, 11.4], b.pick(2., 1.6, 1.5), Power);
    });
}

pub fn monitoring(b: &mut Builder) {
    plate(b, 60., 30.);
    b.cube([26., 9., 2.4], [8., 4., 5.], Skin::Of(Metal));
    let screen = b.cube([3., 9., 7.], [54., 3.4, 34.], BODY);
    let f = screen.front;
    glass(b, f, [1.8, 1.8], [50.4, 30.4]);
    pulse(b, f, [5., 14.], [27., 14.], b.pick(2.4, 1.8, 1.5));
    for i in 0..b.pick(3, 5, 5) {
        let w = 26. / b.pick(3., 5., 5.);
        let h = [4., 6.4, 5., 8., 6.][i];
        b.rect(f, [5.6 + i as f32 * w, 4.], [w * 0.62, h], Metal, -0.1);
    }
    // How full, as a dial.
    let c = [42.4, 20.];
    b.trace(f, &arc(c, 6.6, -0.1 * PI, 1.1 * PI, b.pick(8, 12, 22)), b.pick(2.4, 2., 1.8), Metal);
    b.trace(f, &arc(c, 6.6, 0.5 * PI, 1.1 * PI, b.pick(6, 9, 15)), b.pick(2.4, 2., 1.8), Accent);
    b.trace(f, &[c, [c[0] + 1.6, c[1] + 5.]], b.pick(1.8, 1.3, 1.1), BodyTop);
    b.led(f, [38., 5.4], [3.4, 3.4], Power);
    b.led(f, [44., 5.4], [3.4, 3.4], Activity);
}

/// A letter that stands up.
fn letter(b: &mut Builder, [x, y, z]: V3, [w, h]: Pt, skin: Skin) {
    let card = b.cube([x, y, z], [w, 2., h], skin);
    envelope(b, card.front, [0.6, 0.6], [w - 1.2, h - 1.2]);
}

pub fn broker(b: &mut Builder) {
    let base = plate(b, 60., 56.);
    for [x, y] in [[10., 46.], [50., 46.], [10., 10.], [50., 10.]] {
        b.trace(base, &[[30., 28.], [x, y]], b.pick(2., 1.5, 1.3), Print);
    }
    letter(b, [3., 6., 2.4], [15., 10.], BODY);
    letter(b, [42., 6., 2.4], [15., 10.], BODY);
    b.group(|b| {
        // Whoever wants a message hears it from the middle.
        let hex: Vec<Pt> = (0..6).map(|i| point([30., 28.], 12., i as f32 * PI / 3.)).collect();
        let top = b.prism(Axis::Z, &hex, 2.4, 15., Skin::Of(Accent));
        b.disc(top, [30., 28.], 5.4, BodyTop, 0., Line::None);
        b.lamp(top, [30., 28.], b.pick(2.6, 2.2, 2.1), Activity);
    });
    letter(b, [3., 44., 2.4], [15., 10.], BODY);
    letter(b, [42., 44., 2.4], [15., 10.], BODY);
}

pub fn mail(b: &mut Builder) {
    let base = plate(b, 56., 30.);
    b.led(base, [4., 2.4], [6., 2.4], Power);
    letter(b, [9., 7., 2.4], [42., 28.], BODY);
    b.group(|b| {
        letter(b, [4., 14., 2.4], [42., 28.], BODY);
        let seal = Face { o: [25., 16., 14.], u: [1., 0., 0.], v: [0., 0., 1.] };
        b.disc(seal, [0., 0.], 5.4, Accent, 0., Line::None);
        b.trace(seal, &[[-2.4, 0.2], [-0.5, -1.9], [2.8, 2.2]], b.pick(1.6, 1.2, 1.1), BodyTop);
    });
}

pub fn serverless(b: &mut Builder) {
    b.group(|b| {
        // The outline of a server that somebody else keeps.
        b.fade(b.pick(0.3, 0.26, 0.24), Line::Fine, |b| {
            for i in 0..3 {
                b.cube([0., 0., i as f32 * 12.6], [42., 32., 11.2], Skin::Of(Metal));
            }
        });
        let shape = [(0.6, 1.), (0., 0.42), (0.42, 0.42), (0.28, 0.), (1., 0.6), (0.56, 0.6)];
        let shape: Vec<Pt> = shape.iter().map(|(u, v)| [7. + 30. * u, -3. + 48. * v]).collect();
        let f = b.prism(Axis::Y, &wind(shape), 33., 38., Skin::Of(Accent));
        b.lamp(f, [20., 23.], b.pick(2.4, 1.9, 1.8), Activity);
    });
}

/// Puts a profile the right way round for an extrusion.
fn wind(mut p: Vec<Pt>) -> Vec<Pt> {
    let n = p.len();
    let area: f32 = (0..n).map(|i| p[i][0] * p[(i + 1) % n][1] - p[(i + 1) % n][0] * p[i][1]).sum();
    if area < 0. {
        p.reverse();
    }
    p
}

pub fn repository(b: &mut Builder) {
    plate(b, 50., 36.);
    for i in 0..3 {
        b.bevel([4. + i as f32 * 1.4, 5. + i as f32 * 5.6, 2.4], [38., 4.6, 30. - i as f32 * 1.6], 0.5, BODY);
    }
    b.group(|b| {
        let card = b.cube([8., 22., 2.4], [38., 3., 34.], BODY);
        let f = card.front;
        // A branch that leaves and comes back.
        let t = b.pick(2.2, 1.7, 1.5);
        b.trace(f, &[[10., 5.], [10., 29.]], t, Print);
        b.trace(f, &[[10., 9.], [24., 15.], [24., 20.], [10., 26.]], t, Accent);
        for y in [5., 29.] {
            b.disc(f, [10., y], b.pick(2.8, 2.4, 2.3), Print, 0., Line::None);
        }
        b.disc(f, [24., 17.6], b.pick(3., 2.8, 2.7), Accent, 0., Line::None);
        b.lamp(f, [32.6, 5.4], b.pick(1.6, 1.2, 1.1), Power);
        if b.mid() {
            b.trace(f, &[[29., 28.], [34., 28.]], 1.2, Metal);
            b.trace(f, &[[29., 24.6], [32.6, 24.6]], 1.2, Metal);
        }
    });
}

pub fn api_gateway(b: &mut Builder) {
    let base = plate(b, 60., 36.);
    b.trace(base, &[[30., 1.], [30., 35.]], b.pick(2.4, 1.8, 1.6), Accent);
    b.group(|b| {
        // A gate made of the brackets that calls are written in.
        let t = b.pick(4.4, 4., 3.8);
        let f = Face { o: [30., 20., 2.4], u: [1., 0., 0.], v: [0., 0., 1.] };
        b.part_box([6., 16., 2.4], [54., 20., 40.]);
        for (depth, m) in [(-1.8, Metal), (0., Print)] {
            let f = Face { o: [30., 20. + depth, 2.4], ..f };
            for s in [-1., 1.] {
                let mut line = vec![[s * 10., 36.], [s * 14., 36.]];
                line.extend([
                    [s * 17., 33.],
                    [s * 17., 22.],
                    [s * 21.4, 18.],
                    [s * 17., 14.],
                    [s * 17., 3.],
                    [s * 14., 0.],
                    [s * 10., 0.],
                ]);
                b.trace(f, &line, t, m);
            }
        }
    });
    let call = b.bevel([24., 21., 2.4], [12., 9., 10.], 0.8, Skin::Of(Accent));
    b.trace(call.front, &[[3., 6.4], [9., 6.4]], b.pick(1.6, 1.2, 1.), BodyTop);
    b.led(call.front, [3., 2.4], [6., 1.6], Activity);
}

pub fn web_app(b: &mut Builder) {
    plate(b, 60., 28.);
    b.group(|b| {
        let f = upright(b, [3., 5.], [54., 38.], 2.4, [10., 13.4], BODY);
        b.rect(f, [4., 35.6], [52., 6.4], Metal, 0.25);
        for i in 0..3 {
            if i == 0 {
                b.lamp(f, [8.4, 38.8], b.pick(1.6, 1.3, 1.2), Power);
            } else {
                b.disc(f, [8.4 + i as f32 * 4.4, 38.8], b.pick(1.6, 1.3, 1.2), Print, 0., Line::None);
            }
        }
        b.rect(f, [24., 37.4], [28., 2.8], BodyTop, 0.);
        b.rect(f, [7., 21.], [46., 11.4], Accent, 0.);
        for i in 0..3 {
            let x = 7. + i as f32 * 16.;
            b.rect(f, [x, 9.], [14., 9.], Metal, 0.35);
        }
        // The pointer.
        let p = [40., 20.];
        let arrow =
            [[0., 0.], [0., -15.], [3.6, -11.6], [6., -16.6], [8.6, -15.4], [6.4, -10.6], [11., -10.4]];
        let arrow: Vec<Pt> = arrow.iter().map(|q| [p[0] + q[0], p[1] + q[1]]).collect();
        b.mark(f, &arrow, BodyTop, 0., Line::Hair);
    });
}

pub fn secret_store(b: &mut Builder) {
    b.bevel([0., 0., 2.], [42., 34., 40.], 1.4, BODY);
    for x in [2., 35.] {
        b.cube([x, 27., 0.], [5., 5., 2.], Skin::Of(Port));
    }
    b.group(|b| {
        let f = upright(b, [4., 6.], [34., 32.], 2., [34., 36.4], BODY);
        // The wheel that opens it.
        let c = [19., 22.];
        b.disc(f, c, 10., Metal, 0., Line::Hair);
        b.disc(f, c, 7.6, Body, 0.35, Line::Fine);
        for k in 0..3 {
            let a = k as f32 * PI / 3. + PI / 6.;
            b.trace(f, &[point(c, 9.4, a), point(c, 9.4, a + PI)], b.pick(2.4, 1.9, 1.7), Print);
        }
        b.disc(f, c, 3.4, Accent, 0., Line::None);
        b.led(f, [31., 31.], [4., 3.4], Power);
        for z in [11., 31.] {
            b.rect(f, [2.6, z], [2.4, 5.], Port, 0.);
        }
    });
}

pub fn proxy(b: &mut Builder) {
    let base = plate(b, 72., 32.);
    let t = b.pick(2.2, 1.7, 1.5);
    b.trace(base, &[[10., 16.], [36., 16.]], t, Print);
    b.trace(base, &[[36., 16.], [60., 16.]], t * 1.4, Accent);
    let ask = b.bevel([4., 10., 2.4], [12., 12., 12.], 0.8, BODY);
    b.led(ask.front, [3., 6.], [6., 2.6], Link);
    // A screen that speaks for whoever is behind it.
    b.group(|b| {
        upright(b, [27., 2.4], [18., 32.], 3., [6., 26.], BODY);
        let side = Face { o: [45., 26., 2.4], u: [0., -1., 0.], v: [0., 0., 1.] };
        b.disc(side, [10., 18.], 5.6, Print, 0., Line::None);
        b.disc(side, [10., 18.], 3.8, BodySide, 0., Line::None);
        let front = Face { o: [27., 26., 2.4], u: [1., 0., 0.], v: [0., 0., 1.] };
        b.trace(front, &[[4., 20.], [14., 20.], [10.6, 23.4]], t, Print);
        b.trace(front, &[[14., 12.], [4., 12.], [7.4, 8.6]], t, Print);
        b.lamp(front, [9., 27.4], b.pick(1.8, 1.4, 1.3), Power);
    });
    let far = b.bevel([56., 10., 2.4], [12., 12., 12.], 0.8, Skin::Of(Accent));
    b.trace(far.front, &[[3., 7.], [9., 7.]], b.pick(1.6, 1.2, 1.), BodyTop);
}
