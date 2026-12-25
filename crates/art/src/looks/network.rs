//! Routers, switches, firewalls, access points and their kin.

use super::*;

// ---- routers --------------------------------------------------------------

pub fn router_rack(b: &mut Builder) {
    rack_unit(b, [60., 30., 8.6], 1.2, |b, case| {
        let f = case.front;
        b.led(f, [3., 3.], b.pick([3., 2.8], [2., 2.], [2., 2.]), Power);
        for i in 0..2 {
            b.panel(f, [8. + i as f32 * 15., 1.4], [13.6, 5.8], Metal, 0.3);
            if b.mid() {
                ports(b, f, [9.4 + i as f32 * 15., 2.6], [9., 3.4], [2, 1], 2);
            }
        }
        ports(b, f, [39., 2.4], [18., 4.], [b.pick(3, 4, 4), 1], 9);
        routes(b, case.top, [14., 6.], [32., 17.]);
        if b.high() {
            b.vents(case.side, [4., 2.5], [20., 3.6], 12);
        }
    });
}

pub fn router_desktop(b: &mut Builder) {
    feet(b, [0., 0.], [42., 32.]);
    let case = b.slab([0., 0., 1.2], [42., 32., 8.6], 3.4, BODY);
    b.led(case.front, [5., 3.4], [2.4, 2.4], Power);
    b.led(case.front, [9., 3.4], [2.4, 2.4], Activity);
    ports(b, case.front, [15., 2.4], [22., 4.4], [b.pick(3, 5, 5), 1], 9);
    routes(b, case.top, [6., 7.], [30., 18.]);
    if b.high() {
        b.vents(case.side, [6., 3.], [19., 3.2], 10);
    }
}

pub fn router_chassis(b: &mut Builder) {
    let case = b.bevel([0., 0., 0.], [44., 32., 52.], 1., BODY);
    let f = case.front;
    b.vents(f, [3., 2.], [38., 5.], b.pick(4, 8, 14));
    b.vents(f, [3., 45.], [38., 4.], b.pick(4, 8, 14));
    // Cards stand up, as in the largest routers.
    let cards = b.pick(4, 8, 8);
    let pitch = 40. / cards as f32;
    for i in 0..cards {
        let x = 2. + i as f32 * pitch;
        let own = i == cards / 2;
        b.panel(
            f,
            [x, 9.],
            [pitch * 0.88, 34.],
            if own { Accent } else { Body },
            if own { 0. } else { 0.35 },
        );
        if own {
            b.led(f, [x + pitch * 0.25, 37.], [pitch * 0.4, 2.6], Power);
            continue;
        }
        let sockets = b.pick(1, 4, 6);
        for k in 0..sockets {
            let h = 26. / sockets as f32;
            b.rect(f, [x + pitch * 0.24, 11.5 + k as f32 * h], [pitch * 0.42, h * 0.72], Port, 0.);
        }
        if b.high() {
            b.led(f, [x + pitch * 0.3, 39.4], [pitch * 0.3, 1.4], Link);
        }
    }
    routes(b, case.top, [6., 7.], [32., 18.]);
}

fn rail_box(b: &mut Builder, w: f32, h: f32) -> Block {
    din_rail(b, -13., w + 26., h * 0.4);
    b.bevel([0., 0., 0.], [w, 28., h], 1.2, BODY)
}

pub fn router_rail(b: &mut Builder) {
    aerial(b, [5., 4., 34.], 17.);
    aerial(b, [17., 4., 34.], 17.);
    let case = rail_box(b, 22., 36.);
    b.led(case.front, [4., 29.], [3., 3.], Power);
    b.led(case.front, [9., 29.], [3., 3.], Activity);
    ports(b, case.front, [5., 4.], [13., 21.], [1, b.pick(2, 4, 4)], 9);
    routes(b, case.side, [5., 9.], [18., 18.]);
}

pub fn router_virtual(b: &mut Builder) {
    ghost(b, |b| {
        let puck = b.slab([7., 9., 12.], [26., 22., 7.], 3., BODY);
        b.led(puck.front, [4., 2.4], [2.4, 2.4], Activity);
        routes(b, puck.top, [4., 4.5], [18., 13.]);
    });
}

// ---- switches -------------------------------------------------------------

pub fn switch_desktop(b: &mut Builder) {
    feet(b, [0., 0.], [40., 24.]);
    let case = b.slab([0., 0., 1.2], [40., 24., 9.], 2.6, BODY);
    b.led(case.front, [2.8, 3.4], [2.4, 2.4], Power);
    ports(b, case.front, [7.6, 2.2], [29.6, 5.2], [b.pick(4, 8, 8), 1], 4);
    lanes(b, case.top, [9., 7.], [22., 10.]);
    if b.high() {
        b.vents(case.side, [5., 3.], [13., 3.4], 7);
    }
}

pub fn switch_48(b: &mut Builder) {
    rack_unit(b, [60., 32., 9.6], 1.2, |b, case| {
        let f = case.front;
        b.led(f, [1.2, 6.2], [1.8, 1.8], Power);
        if b.mid() {
            ports(b, f, [4., 1.1], [47., 7.6], [b.pick(24, 16, 24), 2], b.pick(6, 4, 6));
        } else {
            b.rect(f, [4.4, 1.3], [46., 3.2], Port, 0.);
            b.rect(f, [4.4, 5.3], [46., 3.2], Port, 0.);
        }
        // The fast ports that lead away from it.
        b.rect(f, [52.6, 1.1], [6.2, 7.2], Accent, 0.);
        if b.mid() {
            for i in 0..4 {
                b.rect(f, [53.2 + (i % 2) as f32 * 2.8, 1.7 + (i / 2) as f32 * 3.4], [2.1, 2.6], Port, 0.);
            }
        }
        lanes(b, case.top, [14., 9.], [32., 13.]);
    });
}

pub fn switch_fibre(b: &mut Builder) {
    rack_unit(b, [60., 30., 8.6], 1.2, |b, case| {
        let f = case.front;
        b.led(f, [1.6, 3.2], [2.2, 2.2], Power);
        let columns = b.pick(5, 12, 16);
        let pitch = 52. / columns as f32;
        for c in 0..columns {
            let x = 6. + c as f32 * pitch;
            b.rect(f, [x, 0.8], [pitch * 0.86, 7.], Metal, 0.2);
            for y in [1.4, 4.7] {
                if b.mid() || y < 2. {
                    b.rect(f, [x + pitch * 0.12, y], [pitch * 0.6, b.pick(5.6, 2.5, 2.5)], Port, 0.);
                }
            }
        }
        lanes(b, case.top, [14., 8.], [32., 13.]);
    });
    // Glass runs to it in loops, never bent hard.
    for (at, land, m) in [(12., 5., Accent), (22., 17., Print), (33., 30., Accent)] {
        let n = b.pick(6, 10, 20);
        b.tube(&curve([at, 30., 5.], [at, 41., 5.], [at, 40., 0.], [land, 46., 0.], n), 0.8, m);
    }
}

pub fn switch_stack(b: &mut Builder) {
    for i in 0..3 {
        let z = i as f32 * 9.6;
        rack_unit(b, [58., 28., 8.8], z, |b, case| {
            let f = case.front;
            b.led(f, [2., 3.2], [2.2, 2.4], if i == 2 { Power } else { Activity });
            if b.mid() {
                ports(b, f, [6.4, 1.2], [42., 6.], [b.pick(6, 7, 10), b.pick(1, 1, 2)], 6);
                b.panel(f, [50.6, 1.6], [5.4, 5.], Metal, 0.1);
            } else {
                b.rect(f, [7., 2.], [44., 4.8], Port, 0.);
            }
            if i == 2 {
                lanes(b, case.top, [13., 8.], [32., 12.]);
            }
        });
    }
    // The cable that makes them one.
    let n = b.pick(8, 12, 20);
    b.tube(&curve([53.4, 28., 24.], [53.4, 38., 24.], [53.4, 38., 4.], [53.4, 28., 4.], n), 1.2, Accent);
}

pub fn switch_chassis(b: &mut Builder) {
    let case = card_cage(b, [46., 32., 50.], b.pick(4, 6, 7), b.pick(2, 3, 3));
    lanes(b, case.top, [9., 9.], [28., 14.]);
    if b.high() {
        b.vents(case.side, [6., 8.], [20., 30.], 9);
    }
}

pub fn switch_rail(b: &mut Builder) {
    let case = rail_box(b, 20., 40.);
    b.led(case.front, [3.4, 34.], [3., 3.], Power);
    b.led(case.front, [8.4, 34.], [3., 3.], Activity);
    ports(b, case.front, [3.4, 4.], [14., 27.], [2, b.pick(3, 4, 4)], 9);
    lanes(b, case.side, [5., 13.], [18., 13.]);
    if b.high() {
        b.vents(case.top, [3., 5.], [14., 18.], 6);
    }
}

// ---- firewalls ------------------------------------------------------------

pub fn firewall_desktop(b: &mut Builder) {
    feet(b, [0., 0.], [40., 32.]);
    let case = b.slab([0., 0., 1.2], [40., 32., 8.], 3., BODY);
    b.led(case.front, [4.4, 3.], [2.4, 2.4], Power);
    ports(b, case.front, [13., 2.], [23., 4.4], [b.pick(3, 5, 5), 1], 9);
    low_wall(b, [7., 10., 9.2], 26.);
}

pub fn firewall_rack(b: &mut Builder) {
    rack_unit(b, [60., 32., 8.6], 1.2, |b, case| {
        let f = case.front;
        b.led(f, [3., 3.], b.pick([3., 2.8], [2., 2.], [2., 2.]), Power);
        glass(b, f, [8., 1.8], [10., 5.]);
        ports(b, f, [22., 1.6], [35., 5.6], [b.pick(4, 10, 10), b.pick(1, 2, 2)], 5);
        bricks(b, case.top, [11., 6.], [38., 20.]);
    });
}

pub fn firewall_chassis(b: &mut Builder) {
    rack_unit(b, [58., 32., 27.], 0., |b, case| {
        let f = case.front;
        bricks(b, f, [2.4, 3.], [27., 21.]);
        for i in 0..3 {
            let y = 2.6 + i as f32 * 7.6;
            b.panel(f, [32., y], [23.6, 6.6], Body, 0.4);
            b.led(f, [33.4, y + 2.2], [2., 2.2], if i == 2 { Power } else { Activity });
            ports(b, f, [37.4, y + 1.4], [17., 3.6], [b.pick(2, 6, 6), 1], 3);
        }
        if b.high() {
            b.vents(case.side, [5., 6.], [22., 14.], 10);
        }
    });
}

pub fn firewall_virtual(b: &mut Builder) {
    ghost(b, |b| low_wall(b, [7., 16., 10.], 26.));
}

// ---- wireless -------------------------------------------------------------

/// The ring that marks everything that speaks by radio.
fn halo(b: &mut Builder, f: Face, c: Pt, r: f32) {
    b.disc(f, c, r, Accent, 0., Line::None);
    b.disc(f, c, r * b.pick(0.68, 0.78, 0.82), BodyTop, 0., Line::None);
    b.lamp(f, c, r * b.pick(0.32, 0.26, 0.24), Power);
}

pub fn ap_wall(b: &mut Builder) {
    b.cube([-3., -3., -2.], [38., 3., 42.], BODY);
    let f = upright(b, [3., 4.], [26., 32.], 5., [0., 6.], BODY);
    halo(b, f, [16., 23.], 7.);
    ports(b, f, [9., 6.6], [14., 4.4], [2, 1], 9);
    b.waves([16., 6., 42.], &[6., 12., 18.], b.pick(2.4, 1.9, 1.6), Print);
}

pub fn ap_outdoor(b: &mut Builder) {
    mast(b, [6., 0.], 62.);
    for z in [26., 38.] {
        b.cube([1.5, 1., z], [9., 5., 3.], Skin::Of(Metal));
    }
    let f = upright(b, [-7., 18.], [26., 32.], 4., [6., 14.], BODY);
    halo(b, f, [6., 36.], 6.4);
    if b.mid() {
        for x in [-0.5, 6., 12.5] {
            b.disc(f, [x, 23.], 1.6, Port, 0., Line::None);
        }
    }
    b.waves([6., 14., 52.], &[7., 13.], b.pick(2.6, 2.1, 1.8), Print);
}

pub fn ap_omni(b: &mut Builder) {
    for (x, y) in [(3., 2.), (33., 2.), (3., 32.)] {
        b.group(|b| {
            b.tube(&[[x, y, 5.], [x, y, 9.]], 1.8, Port);
            b.tube(&[[x, y, 9.], [x, y, 32.]], 1.3, BodyTop);
        });
    }
    let case = b.slab([0., 0., 0.], [36., 34., 7.], 5., BODY);
    halo(b, Face { o: case.top.at([18., 17.]), ..case.top }, [0., 0.], 8.);
    b.led(case.front, [7., 2.4], [2.4, 2.2], Link);
    b.led(case.front, [11., 2.4], [2.4, 2.2], Activity);
    b.group(|b| {
        b.tube(&[[33., 32., 7.], [33., 32., 9.]], 1.8, Port);
        b.tube(&[[33., 32., 9.], [33., 32., 32.]], 1.3, BodyTop);
    });
}

pub fn ap_sector(b: &mut Builder) {
    mast(b, [0., 0.], 64.);
    for z in [22., 46.] {
        b.cube([-3., 1., z], [6., 6., 3.], Skin::Of(Metal));
    }
    // A long panel, curved across its face.
    let n = b.pick(6, 10, 18);
    let mut plan = vec![[-9., 7.], [9., 7.]];
    plan.extend(arc([0., 9.], 9.5, 0.05 * PI, 0.95 * PI, n));
    b.prism(Axis::Z, &plan, 14., 58., BODY);
    let f = Face { o: [0., 18.6, 0.], u: [1., 0., 0.], v: [0., 0., 1.] };
    b.lamp(f, [0., 20.], b.pick(2., 1.5, 1.4), Power);
    b.trace(f, &[[0., 28.], [0., 52.]], b.pick(2., 1.4, 1.2), Accent);
    b.group(|b| {
        for r in [10., 17., 24.] {
            let w = b.pick(2.6, 2., 1.7);
            let view = facing([10., 24., 34.]);
            let mut band = arc([-4., 0.], r + w / 2., 1.12 * PI, 1.4 * PI, b.pick(6, 9, 14));
            band.extend(arc([-4., 0.], r - w / 2., 1.4 * PI, 1.12 * PI, b.pick(6, 9, 14)));
            b.part_box([10., 24., 20.], [11., 25., 40.]);
            b.mark(view, &band, Print, 0., Line::None);
        }
    });
}

pub fn ap_mesh(b: &mut Builder) {
    b.group(|b| {
        let n = b.pick(20, 28, 44);
        for ((r0, z0), (r1, z1)) in
            [((13., 0.), (15., 3.)), ((15., 3.), (11., 30.)), ((11., 30.), (9., 32.5))]
        {
            b.loft(Axis::Z, &ring([0., 0.], r0, n), &ring([0., 0.], r1, n), z0, z1, BODY);
        }
        let top = Face { o: [0., 0., 32.5], u: [1., 0., 0.], v: [0., -1., 0.] };
        b.disc(top, [0., 0.], 5.4, Accent, 0., Line::None);
        b.lamp(top, [0., 0.], 2.4, Power);
        let wall = Face { o: [9.6, 9.6, 6.], u: [0.707, -0.707, 0.], v: [0., 0., 1.] };
        b.trace(wall, &[[-4., 0.], [4., 0.]], b.pick(1.6, 1.2, 1.), Metal);
    });
    b.waves([0., 0., 37.], &[6., 12., 18.], b.pick(2.4, 1.9, 1.6), Print);
}

pub fn wlc_desktop(b: &mut Builder) {
    feet(b, [0., 0.], [34., 28.]);
    let case = b.slab([0., 0., 1.2], [34., 28., 8.], 3., BODY);
    b.led(case.front, [4., 3.], [2.4, 2.4], Power);
    ports(b, case.front, [12., 2.], [18., 4.4], [b.pick(2, 4, 4), 1], 9);
    let c = [17., 14.];
    let puck = b.cylinder([c[0], c[1], 9.2], 8.4, 3., BODY);
    halo(b, puck, c, 5.);
    b.waves([17., 14., 18.], &[7., 13.], b.pick(2.4, 1.9, 1.6), Print);
}

pub fn wlc_virtual(b: &mut Builder) {
    ghost(b, |b| {
        let puck = b.cylinder([20., 20., 11.], 11., 4., BODY);
        halo(b, puck, [20., 20.], 6.4);
        b.waves([20., 20., 20.], &[6., 11.], b.pick(2., 1.6, 1.4), Print);
    });
}

// ---- balancing, tunnels and checks ----------------------------------------

/// One line becoming three.
fn spread(b: &mut Builder, f: Face, [x, y]: Pt, [w, h]: Pt) {
    let t = b.pick(2., 1.6, 1.3);
    let hub = [x + w * 0.16, y + h / 2.];
    for k in [0., 0.5, 1.] {
        let to = [x + w, y + h * k];
        b.trace(f, &[hub, [x + w * 0.5, to[1]], to], t, Print);
        let s = h * 0.2;
        b.rect(f, [to[0] - s / 2., to[1] - s / 2.], [s, s], Print, 0.);
    }
    b.disc(f, hub, h * 0.2, Accent, 0., Line::None);
}

pub fn balancer_rack(b: &mut Builder) {
    rack_unit(b, [60., 32., 8.6], 1.2, |b, case| {
        let f = case.front;
        b.led(f, [3., 3.], b.pick([3., 2.8], [2., 2.], [2., 2.]), Power);
        glass(b, f, [40., 1.6], [16., 5.6]);
        ports(b, f, [9., 2.4], [27., 4.2], [b.pick(3, 6, 6), 1], 9);
        spread(b, case.top, [13., 7.], [34., 18.]);
    });
}

pub fn balancer_virtual(b: &mut Builder) {
    ghost(b, |b| {
        let hub = b.cylinder([12., 20., 12.], 5.4, 5., Skin::Of(Accent));
        b.disc(hub, [12., 20.], 2.4, BodyTop, 0., Line::None);
        for y in [9., 18., 27.] {
            b.bevel([25., y - 1.5, 12.], [7., 6.4, 7.], 0.6, BODY);
        }
    });
}

pub fn vpn_concentrator(b: &mut Builder) {
    rack_unit(b, [60., 34., 9.], 0., |b, case| {
        b.led(case.front, [3., 3.], b.pick([3., 2.8], [2., 2.], [2., 2.]), Power);
        ports(b, case.front, [12., 2.4], [30., 4.4], [b.pick(3, 6, 6), 1], 9);
        for y in [8., 17., 26.] {
            b.trace(case.top, &[[4., y], [16., y], [26., 17.]], b.pick(1.8, 1.4, 1.2), Print);
        }
    });
    // Many tunnels end at one lock.
    b.group(|b| {
        let hoop: Vec<V3> =
            arc([37., 27.], 5.6, 0., PI, b.pick(8, 12, 20)).iter().map(|p| [p[0], 17., p[1]]).collect();
        let mut shackle = vec![[42.6, 17., 21.]];
        shackle.extend(hoop);
        shackle.push([31.4, 17., 21.]);
        b.tube(&shackle, 1.5, Metal);
        let body = b.bevel([28., 13., 9.], [18., 8., 14.], 0.9, Skin::Of(Accent));
        b.rect(body.front, [8., 3.], [2., 5.], BodyTop, 0.);
        b.disc(body.front, [9., 8.4], 2.6, BodyTop, 0., Line::None);
    });
}

/// A plain appliance for something to stand on.
fn stand(b: &mut Builder) {
    let case = b.bevel([0., 0., 0.], [50., 26., 7.], 0.8, BODY);
    b.led(case.front, [4., 2.2], [2.6, 2.6], Power);
    if b.mid() {
        b.led(case.front, [8., 2.2], [2.6, 2.6], Activity);
        ports(b, case.front, [22., 1.6], [24., 4.], [6, 1], 9);
    }
}

/// A magnifying glass over a line of traffic.
fn lens(b: &mut Builder, c: V3, r: f32) {
    b.group(|b| {
        let view = facing(c);
        b.part_box(c.map(|v| v - r * 0.6), c.map(|v| v + r * 0.6));
        let from = [r * 0.7, -r * 0.7];
        b.trace(view, &[from, [r * 1.5, -r * 1.5]], r * 0.42, Print);
        b.disc(view, [0., 0.], r * 1.12, Print, 0., Line::None);
        b.disc(view, [0., 0.], r * 0.9, Glass, 0.1, Line::None);
        pulse(b, view, [-r * 0.66, -r * 0.4], [r * 1.32, r * 0.9], r * b.pick(0.22, 0.17, 0.14));
    });
}

pub fn ids(b: &mut Builder) {
    stand(b);
    lens(b, [25., 13., 26.], 13.);
}

pub fn ids_virtual(b: &mut Builder) {
    ghost(b, |b| lens(b, [20., 20., 23.], 9.));
}

/// A card with a face on it, held up at a barrier.
fn pass(b: &mut Builder, [x, y, z]: V3, s: f32) {
    let f = upright(b, [x, z], [s, s * 1.25], s * 0.1, [y, y + 2.4], BODY);
    person(b, f, [x + s * 0.5, z + s * 0.52], s * 0.62, Accent);
    b.trace(f, &[[x + s * 0.24, z + s * 0.16], [x + s * 0.76, z + s * 0.16]], s * 0.08, Metal);
    if b.mid() {
        b.trace(f, &[[x + s * 0.36, z + s * 1.13], [x + s * 0.64, z + s * 1.13]], s * 0.07, Port);
    }
}

pub fn nac(b: &mut Builder) {
    stand(b);
    pass(b, [5., 13., 7.], 19.);
    // Whoever it knows is let in.
    let post = b.bevel([31., 10., 7.], [13., 9., 19.], 0.8, BODY);
    let c = [6.5, 10.];
    b.disc(post.front, c, 4.8, Accent, 0., Line::None);
    b.trace(post.front, &[[4.2, 10.], [6., 8.], [9., 12.2]], b.pick(1.7, 1.3, 1.1), BodyTop);
}

pub fn nac_virtual(b: &mut Builder) {
    ghost(b, |b| pass(b, [11., 18., 10.], 18.));
}

/// A browser window with a shield in front of it.
fn guarded_page(b: &mut Builder, [x, y, z]: V3, s: f32) {
    let f = upright(b, [x, z], [s * 1.35, s], 1.4, [y, y + 2.4], BODY);
    b.rect(f, [x + 0.8, z + s * 0.8], [s * 1.35 - 1.6, s * 0.13], Metal, 0.2);
    if b.mid() {
        for i in 0..3 {
            let c = [x + s * (0.1 + 0.09 * i as f32), z + s * 0.865];
            b.disc(f, c, s * 0.03, Port, 0., Line::None);
        }
        for i in 0..3 {
            let y = z + s * (0.62 - 0.16 * i as f32);
            b.trace(f, &[[x + s * 0.12, y], [x + s * 0.55, y]], s * 0.05, Metal);
        }
    }
    let shape = shield(b, x + s * 0.72, z - s * 0.02, s * 0.62, s * 0.74);
    let g = b.prism(Axis::Y, &shape, y + 4.4, y + 7., Skin::Of(Accent));
    let c = [x + s * 1.03, z + s * 0.37];
    let t = s * b.pick(0.1, 0.08, 0.07);
    b.trace(
        g,
        &[
            [c[0] - s * 0.14, c[1] + s * 0.01],
            [c[0] - s * 0.02, c[1] - s * 0.11],
            [c[0] + s * 0.16, c[1] + s * 0.14],
        ],
        t,
        BodyTop,
    );
}

pub fn waf(b: &mut Builder) {
    stand(b);
    guarded_page(b, [8., 11., 7.], 25.);
}

pub fn waf_virtual(b: &mut Builder) {
    ghost(b, |b| guarded_page(b, [7., 15., 11.], 19.));
}

pub fn sdwan(b: &mut Builder) {
    feet(b, [0., 0.], [44., 32.]);
    let case = b.slab([0., 0., 1.2], [44., 32., 8.], 3., BODY);
    b.led(case.front, [4.4, 3.], [2.4, 2.4], Power);
    b.led(case.front, [8.6, 3.], [2.4, 2.4], Link);
    ports(b, case.front, [16., 2.], [24., 4.4], [b.pick(3, 5, 5), 1], 9);
    ways(b, case.top, [6., 6.], [15., 20.]);
    small_cloud(b, [21., 9., 9.4], 21., 7., Skin::Of(Accent));
}

/// Two ways to the same place, one of them in use.
fn ways(b: &mut Builder, f: Face, [x, y]: Pt, [w, h]: Pt) {
    let t = b.pick(1.9, 1.5, 1.2);
    let start = [x, y + h / 2.];
    for k in [0., 1.] {
        b.trace(f, &[start, [x + w * 0.35, y + h * k], [x + w, y + h * k]], t, Print);
    }
    b.disc(f, start, 2.4, Print, 0., Line::None);
}

pub fn sdwan_rack(b: &mut Builder) {
    rack_unit(b, [60., 30., 8.6], 0., |b, case| {
        b.led(case.front, [3., 3.], b.pick([3., 2.8], [2., 2.], [2., 2.]), Power);
        ports(b, case.front, [12., 2.], [44., 4.6], [b.pick(4, 10, 10), 1], 5);
        ways(b, case.top, [8., 6.], [20., 18.]);
    });
    small_cloud(b, [29., 9., 8.8], 22., 7., Skin::Of(Accent));
}

pub fn sdwan_virtual(b: &mut Builder) {
    ghost(b, |b| {
        small_cloud(b, [6., 16., 12.], 27., 8., Skin::Of(Accent));
    });
}
