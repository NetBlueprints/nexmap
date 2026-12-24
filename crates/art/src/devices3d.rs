//! The device models. Each is a thin-walled paper object with a cut top edge,
//! ink lines and one blue part. The outline alone should say what it is.

use crate::Device;
use crate::model::LedKind::{Activity, Link, Power};
use crate::model::{Line, Material};
use crate::path::Pt;
use crate::solid::{Axis, Builder, Face, Skin, V3, arc, curve, ring, round_rect};
use Material::{Accent, Body, BodySide, BodyTop, Glass, Metal, Port, Print};
use std::f32::consts::PI;

const BODY: Skin = Skin::Body;

/// Draws a device into the builder.
pub(crate) fn build(device: Device, b: &mut Builder) {
    match device {
        Device::Router => router(b),
        Device::Switch => switch(b),
        Device::Firewall => firewall(b),
        Device::AccessPoint => access_point(b),
        Device::WirelessController => wireless_controller(b),
        Device::Server => server(b),
        Device::Storage => storage(b),
        Device::LoadBalancer => load_balancer(b),
        Device::EndUser => desktop(b),
        Device::Printer => printer(b),
        Device::Iot => iot(b),
        Device::Isp => isp(b),
        Device::Cloud => cloud(b),
        Device::Vm => vm(b),
        Device::Container => container(b),
        Device::Rack => rack(b),
        Device::PatchPanel => patch_panel(b),
        Device::Ups => ups(b),
        Device::Camera => camera(b),
        Device::Laptop => laptop(b),
        Device::IpPhone => ip_phone(b),
        Device::Mobile => mobile(b),
        Device::Modem => modem(b),
        Device::Nas => nas(b),
        Device::Vpc => vpc(b),
        Device::CloudSubnet => cloud_subnet(b),
        Device::InternetGateway => internet_gateway(b),
        Device::NatGateway => nat_gateway(b),
        Device::RouteTable => route_table(b),
        Device::SecurityGroup => security_group(b),
        Device::VpnGateway => vpn_gateway(b),
        Device::Kubernetes => kubernetes(b),
        Device::ManagedDb => managed_db(b),
        Device::ObjectStorage => object_storage(b),
        Device::Generic => generic(b),
    }
}

// ---- shared parts ---------------------------------------------------------

/// Low feet under a case.
fn feet(b: &mut Builder, [x, y]: Pt, [w, d]: Pt) {
    if b.high() {
        for (fx, fy) in [(x + 3., y + d - 6.), (x + w - 6., y + d - 6.), (x + w - 6., y + 3.)] {
            b.cube([fx, fy, 0.], [3., 3., 1.2], Skin::Of(Port));
        }
    }
}

/// A fan behind a round guard.
fn fan(b: &mut Builder, f: Face, c: Pt, r: f32) {
    b.disc(f, c, r, Port, 0., Line::Fine);
    if b.high() {
        for i in 0..5 {
            let a = i as f32 * 2. * PI / 5.;
            let mut blade = arc(c, r * 0.85, a, a + 0.75, 5);
            blade.extend(arc(c, r * 0.25, a + 0.4, a, 3));
            b.mark(f, &blade, Metal, -0.5, Line::None);
        }
        b.disc(f, c, r * 0.3, Metal, 0., Line::None);
    }
}

/// A drive carrier with a handle and its own light.
fn drive(b: &mut Builder, f: Face, at: Pt, size: Pt, live: bool) {
    b.panel(f, at, size, Body, 0.35);
    let tall = size[1] > size[0];
    if b.high() {
        if tall {
            b.vents(f, [at[0] + size[0] * 0.15, at[1] + size[1] * 0.34], [size[0] * 0.7, size[1] * 0.5], 3);
        } else {
            b.vents(f, [at[0] + size[0] * 0.3, at[1] + size[1] * 0.25], [size[0] * 0.6, size[1] * 0.5], 7);
        }
    }
    if b.mid() && live {
        let c = if tall {
            [at[0] + size[0] * 0.5, at[1] + size[1] * 0.16]
        } else {
            [at[0] + size[0] * 0.13, at[1] + size[1] * 0.5]
        };
        b.lamp(f, c, size[0].min(size[1]) * 0.2, Activity);
    }
}

/// The wide, flat outline shared by the two cloud shapes: x, z from the base.
fn cloud_profile(b: &Builder, w: f32) -> Vec<Pt> {
    let k = w / 48.;
    let n = b.pick(8, 11, 16);
    let mut out = vec![[10., 0.], [38., 0.]];
    out.extend(arc([38., 10.], 10., -PI / 2., 0.42 * PI, n));
    out.extend(arc([25.5, 18.5], 13., 0.03 * PI, 0.86 * PI, n + 2));
    out.extend(arc([10., 10.], 10., 0.62 * PI, 1.5 * PI, n));
    out.iter().skip(2).map(|p| [p[0] * k, p[1] * k]).collect()
}

fn small_cloud(b: &mut Builder, at: V3, w: f32, depth: f32, skin: Skin) -> Face {
    let profile: Vec<Pt> = cloud_profile(b, w).iter().map(|p| [p[0] + at[0], p[1] + at[2]]).collect();
    let f = b.prism(Axis::Y, &profile, at[1], at[1] + depth, skin);
    Face { o: f.at([at[0], at[2]]), ..f }
}

/// A flat plate for things that have no case of their own.
fn plate(b: &mut Builder, w: f32, d: f32) -> Face {
    b.slab([0., 0., 0.], [w, d, 2.4], 4., BODY).top
}

// ---- network --------------------------------------------------------------

fn router(b: &mut Builder) {
    feet(b, [0., 0.], [44., 30.]);
    for x in [6., 38.] {
        if b.mid() {
            b.tube(&[[x, 1.5, 6.], [x, 1.5, 13.]], 1.2, Port);
        }
        b.group(|b| {
            let from = b.pick(6., 12., 12.);
            let blade = round_rect(x - 2.2, from, 4.4, 36. - from, 2.1, b.pick(2, 4, 7));
            b.prism(Axis::Y, &blade, 0.6, 2.4, BODY);
        });
    }
    let case = b.slab([0., 4., 1.2], [44., 28., 9.], 5., BODY);
    let (front, top) = (case.front, case.top);
    let lights = b.pick(2, 4, 4);
    for i in 0..lights {
        b.led(front, [7. + i as f32 * 3.6, 3.7], [2.2, 2.2], if i == 0 { Power } else { Activity });
    }
    if b.mid() {
        for i in 0..3 {
            b.port(front, [24. + i as f32 * 5., 2.6], [4., 4.2]);
        }
    }
    // One way in, three ways out: the job of a router, drawn as a trace.
    let w = b.pick(2., 1.5, 1.2);
    let hub = [14., 14.];
    b.trace(top, &[[6., 14.], hub], w, Print);
    for y in [6., 14., 22.] {
        b.trace(top, &[hub, [22., y], [33., y]], w, Print);
        b.disc(top, [35., y], 1.9, Print, 0., Line::None);
    }
    b.disc(top, hub, b.pick(3.4, 3., 3.), Accent, 0., Line::None);
    if b.high() {
        b.disc(top, hub, 1.2, BodyTop, 0., Line::None);
        b.vents(case.side, [6., 3.], [16., 3.4], 9);
    }
}

fn switch(b: &mut Builder) {
    if b.mid() {
        b.cube([-4., 24.6, 1.2], [4., 1.4, 8.6], Skin::Of(Metal));
    }
    let case = b.bevel([0., 0., 1.2], [60., 26., 8.6], 0.9, BODY);
    let front = case.front;
    match b.pick(0, 1, 2) {
        0 => {
            for i in 0..6 {
                b.rect(front, [9. + i as f32 * 7.4, 1.6], [5.4, 5.2], Port, 0.);
            }
            b.led(front, [2.4, 3.], [3., 2.8], Power);
        }
        level => {
            let per_block = 4;
            for i in 0..12 {
                let x = 8. + i as f32 * 3.4 + (i / per_block) as f32 * 1.;
                b.port(front, [x, 0.9], [2.8, 2.7]);
                b.port(front, [x, 4.2], [2.8, 2.7]);
                if level == 2 {
                    b.led(front, [x + 0.3, 7.15], [0.8, 0.5], Link);
                    b.led(front, [x + 1.7, 7.15], [0.8, 0.5], Activity);
                }
            }
            for i in 0..2 {
                b.panel(front, [52.4 + i as f32 * 3.5, 1.4], [2.9, 4.8], Metal, 0.);
                b.rect(front, [52.8 + i as f32 * 3.5, 1.9], [2.1, 1.7], Port, 0.);
                b.rect(front, [52.8 + i as f32 * 3.5, 4.0], [2.1, 1.7], Port, 0.);
            }
            b.lamp(front, [4., 5.4], 1.1, Power);
        }
    }
    // Two lanes passing each other: traffic changing sides.
    let w = b.pick(1.9, 1.4, 1.1);
    for (from, to, y) in [(14., 46., 9.), (46., 14., 16.)] {
        let turn = if to > from { -4. } else { 4. };
        b.trace(case.top, &[[from, y], [to, y]], w, Print);
        b.trace(case.top, &[[to + turn, y - 3.], [to, y], [to + turn, y + 3.]], w, Print);
    }
    if b.high() {
        b.vents(case.side, [4., 2.5], [16., 3.6], 10);
        for x in [2., 58.] {
            b.disc(case.top, [x, 24.], 0.6, Port, 0., Line::None);
        }
    }
    if b.mid() {
        let ear = b.cube([60., 24.6, 1.2], [4., 1.4, 8.6], Skin::Of(Metal));
        for z in [2.2, 6.4] {
            b.disc(ear.front, [2., z], 0.8, Port, 0., Line::None);
        }
    }
}

fn firewall(b: &mut Builder) {
    let case = b.bevel([0., 0., 0.], [50., 20., 7.], 0.8, BODY);
    if b.mid() {
        for i in 0..b.pick(4, 4, 6) {
            b.port(case.front, [22. + i as f32 * 4.3, 1.4], [3.4, 3.4]);
        }
        b.lamp(case.front, [4., 3.1], 1., Power);
        b.lamp(case.front, [7.5, 3.1], 1., Activity);
    }
    let (left, width, back, deep, course) = (2., 46., 5., 10., 8.);
    if !b.mid() {
        let wall = b.cube([left, back, 7.], [width, deep, course * 3.], BODY);
        b.rect(wall.front, [15.5, course], [15., course], Accent, 0.);
        for z in [1., 2.] {
            b.rect(wall.front, [0., course * z - 0.7], [width, 1.4], Port, 0.);
        }
        for (x, row) in [(23., 0.), (15.5, 1.), (30.5, 1.), (23., 2.)] {
            b.rect(wall.front, [x - 0.7, course * row], [1.4, course], Port, 0.);
        }
        b.led(case.front, [4., 2.], [3., 3.], Power);
        return;
    }
    let third = width / 3.;
    let half = third / 2.;
    for row in 0..3 {
        let z = 7. + course * row as f32;
        let widths: &[f32] = if row % 2 == 0 { &[third, third, third] } else { &[half, third, third, half] };
        let mut x = left;
        for (i, w) in widths.iter().enumerate() {
            let hot = row == 1 && i == 1;
            let skin = if hot { Skin::Of(Accent) } else { BODY };
            let brick = b.bevel([x, back, z], [w - 0.5, deep, course - 0.5], 0.7, skin);
            if b.high() && !hot {
                // A little grain, different on each brick.
                let k = (row * 5 + i * 3) % 4;
                b.trace(brick.front, &[[1.5 + k as f32, 2.], [3.8 + k as f32, 2.]], 0.35, Metal);
                b.trace(brick.front, &[[w * 0.5, 5.], [w * 0.5 + 1.8, 5.]], 0.35, Metal);
            }
            x += w;
        }
    }
}

fn access_point(b: &mut Builder) {
    b.cylinder([0., 0., 0.], 18., 2., Skin::Of(Metal));
    b.group(|b| {
        let n = b.pick(20, 28, 48);
        let rings = [(20.5, 2.), (21., 3.5), (20., 6.), (16., 7.8)];
        for pair in rings.windows(2) {
            let [(r0, z0), (r1, z1)] = [pair[0], pair[1]];
            b.loft(Axis::Z, &ring([0., 0.], r0, n), &ring([0., 0.], r1, n), z0, z1, BODY);
        }
        let top = Face { o: [0., 0., 7.8], u: [1., 0., 0.], v: [0., -1., 0.] };
        b.disc(top, [0., 0.], b.pick(8.4, 7.6, 7.4), Accent, 0., Line::None);
        b.disc(top, [0., 0.], b.pick(5.6, 6., 6.2), BodyTop, 0., Line::None);
        b.lamp(top, [0., 0.], b.pick(2.4, 1.9, 1.7), Power);
        if b.high() {
            b.disc(top, [0., 0.], 14., BodyTop, -0.12, Line::Fine);
            b.disc(top, [0., 0.], 7.4, Accent, 0., Line::None);
            b.disc(top, [0., 0.], 6.2, BodyTop, 0., Line::None);
            b.lamp(top, [0., 0.], 1.7, Power);
        }
    });
    b.waves([0., 0., 15.], &[8., 14.5, 21.], b.pick(2.6, 2.1, 1.8), Print);
}

fn wireless_controller(b: &mut Builder) {
    let case = b.bevel([0., 0., 0.], [56., 24., 8.], 0.9, BODY);
    for i in 0..b.pick(0, 6, 8) {
        let pitch = b.pick(8., 5., 4.2);
        b.port(case.front, [18. + i as f32 * pitch, 1.8], [pitch * 0.75, 4.]);
    }
    b.led(case.front, [4., 2.6], [2.6, 2.4], Power);
    if b.mid() {
        b.led(case.front, [8., 2.6], [2.6, 2.4], Link);
        b.led(case.front, [12., 2.6], [2.6, 2.4], Activity);
    }
    for x in [10., 28., 46.] {
        let puck = b.cylinder([x, 12., 8.], 6.4, 2.6, BODY);
        b.disc(puck, [x, 12.], b.pick(2.6, 2.2, 2.2), Accent, 0., Line::None);
        if b.high() {
            b.disc(puck, [x, 12.], 4.6, BodyTop, -0.15, Line::Fine);
            b.lamp(puck, [x, 12.], 1.9, Activity);
        }
    }
    b.waves([28., 12., 16.], &[5.5, 11.], b.pick(2.4, 1.9, 1.6), Print);
}

fn load_balancer(b: &mut Builder) {
    let case = b.bevel([0., 0., 0.], [54., 34., 7.], 0.9, BODY);
    b.led(case.front, [4., 2.], [2.6, 2.6], Power);
    if b.mid() {
        for i in 0..b.pick(4, 5, 7) {
            b.port(case.front, [22. + i as f32 * 4.2, 1.7], [3.3, 3.4]);
        }
    }
    let w = b.pick(2.2, 1.7, 1.5);
    let hub = [15., 17.];
    for y in [6.5, 17., 27.5] {
        b.trace(case.top, &[hub, [25., y], [38., y]], w, Print);
    }
    if b.high() {
        b.vents(case.side, [5., 1.8], [22., 3.2], 12);
    }
    let dome = b.cylinder([14., 17., 7.], 6.4, 4.4, Skin::Of(Accent));
    if b.high() {
        b.disc(dome, [14., 17.], 3.4, Accent, 0.6, Line::None);
    }
    for (i, y) in [6.5, 17., 27.5].into_iter().enumerate() {
        let post = b.bevel([38., y - 4., 7.], [8., 8., 7.], 0.7, BODY);
        if b.mid() {
            b.led(post.front, [2.4, 3.6], [3.2, 1.6], if i == 1 { Activity } else { Link });
            b.trace(post.front, &[[2., 1.8], [6., 1.8]], 0.7, Port);
        }
    }
}

fn modem(b: &mut Builder) {
    b.slab([-3., -1., 0.], [17., 30., 2.], 4., Skin::Of(Metal));
    let lead = curve([5.5, 1., 24.], [5.5, -12., 26.], [5.5, -14., 1.], [22., -14., 1.], b.pick(8, 10, 20));
    b.tube(&lead, 1., Port);
    let case = b.slab([0., 1., 2.], [11., 26., 36.], 3., BODY);
    let lights = b.pick(3, 5, 5);
    for i in 0..lights {
        let z = 30. - i as f32 * b.pick(7., 5., 5.);
        b.lamp(case.front, [5.5, z], b.pick(1.7, 1.25, 1.15), if i == 0 { Power } else { Activity });
    }
    // The wave a modem speaks in.
    let n = b.pick(12, 24, 40);
    let wave: Vec<Pt> = (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            [5. + 16. * t, 20. + 6. * (t * 4. * PI).sin()]
        })
        .collect();
    b.trace(case.side, &wave, b.pick(2., 1.5, 1.3), Print);
    if b.high() {
        b.vents(case.side, [5., 4.], [16., 4.], 9);
        b.trace(case.front, &[[3., 4.5], [8., 4.5]], 0.6, Metal);
    }
}

fn patch_panel(b: &mut Builder) {
    let plate = b.cube([0., 10., 5.], [60., 2.4, 17.], BODY);
    let f = plate.front;
    let count = b.pick(6, 12, 12);
    let pitch = 50. / count as f32;
    for i in 0..count {
        let x = 5. + i as f32 * pitch;
        for z in b.pick(&[5.4][..], &[3., 9.6][..], &[3., 9.6][..]) {
            let h = b.pick(6., 4.2, 4.2);
            b.port(f, [x + pitch * 0.12, *z], [pitch * 0.76, h]);
        }
        if b.high() {
            b.rect(f, [x + pitch * 0.12, 14.6], [pitch * 0.76, 1.], Metal, 0.3);
        }
    }
    if b.mid() {
        for x in [2., 58.] {
            for z in [3.6, 13.4] {
                b.disc(f, [x, z], 0.8, Port, 0., Line::None);
            }
        }
    }
    // A tracer light, for finding the far end of a cable.
    b.led(f, [56.2, 7.4], b.pick([2.8, 3.], [2.2, 2.2], [2., 2.]), Link);
    let n = b.pick(6, 10, 22);
    let leads: &[(f32, f32, Material)] = b.pick(
        &[(1., 6., Print), (4., 40., Accent)],
        &[(1., 6., Print), (4., 26., Accent), (7., 34., Print), (10., 44., Metal)],
        &[(1., 6., Print), (4., 26., Accent), (7., 34., Print), (10., 44., Metal)],
    );
    for (slot, land, colour) in leads {
        let x = 5. + (slot + 0.5) * pitch;
        let z = if b.mid() { 9.6 } else { 11. };
        let start = [x, 13., 5. + z];
        b.group(|b| {
            b.tube(&curve(start, [x, 22., 5. + z], [x, 20., 0.], [*land, 32., 0.], n), 1., *colour);
            if b.mid() {
                b.cube([x - 1.5, 12.4, 3.4 + z], [3., 4., 3.2], Skin::Of(Glass));
            }
        });
    }
}

fn isp(b: &mut Builder) {
    let ground = b.cylinder([0., 0., 0.], 17., 2., BODY);
    b.disc(ground, [0., 0.], 13.6, BodyTop, -0.1, Line::Fine);
    b.group(|b| {
        let top = 50.;
        let at = |sx: f32, sy: f32, z: f32| {
            let r = 9.5 - 7.8 * (z - 2.) / (top - 2.);
            [sx * r, sy * r, z]
        };
        let legs = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)];
        let r = b.pick(0.95, 0.75, 0.75);
        let levels: &[f32] =
            b.pick(&[2., 20., 38.], &[2., 13., 23., 32., 40.], &[2., 13., 23., 32., 40., 46.]);
        for (i, (sx, sy)) in legs.iter().enumerate() {
            b.tube(&[at(*sx, *sy, 2.), at(*sx, *sy, top)], r, Print);
            // Bracing on the two near sides only; the far ones would be a tangle.
            if i == 0 || i == 3 {
                continue;
            }
            let (nx, ny) = legs[(i + 1) % 4];
            for pair in levels.windows(2) {
                b.tube(&[at(*sx, *sy, pair[0]), at(nx, ny, pair[1])], r * 0.55, Print);
                if b.mid() {
                    b.tube(&[at(nx, ny, pair[0]), at(*sx, *sy, pair[1])], r * 0.55, Print);
                }
            }
        }
        b.tube(&[[0., 0., top], [0., 0., top + 6.]], 0.8, Print);
        let lamp = Face { o: [0., 0., top + 8.], u: [0.707, -0.707, 0.], v: [0., 0., 1.] };
        b.lamp(lamp, [0., 0.], 2.6, Power);
    });
    let (c, w) = ([0., 0., 58.], b.pick(2.2, 1.7, 1.5));
    b.group(|b| {
        for (r, from) in [(9., -0.28), (15., -0.28), (9., 0.72), (15., 0.72)] {
            let view = Face { o: c, u: [0.612, -0.612, 0.], v: [0., 0., 1.] };
            let n = b.pick(7, 12, 18);
            let mut band = arc([0., 0.], r + w / 2., from * PI, (from + 0.56) * PI, n);
            band.extend(arc([0., 0.], r - w / 2., (from + 0.56) * PI, from * PI, n));
            b.part_box([-1., -1., 58.], [1., 1., 58.]);
            b.mark(view, &band, Print, 0., Line::None);
        }
    });
}

// ---- compute and storage --------------------------------------------------

fn server(b: &mut Builder) {
    feet(b, [0., 0.], [42., 34.]);
    for i in 0..3 {
        let z = 1.2 + i as f32 * 12.6;
        let case = b.bevel([0., 0., z], [42., 34., 11.6], 0.9, BODY);
        let f = case.front;
        b.led(f, [35.4, 6.8], [3.4, 2.2], if i == 2 { Power } else { Activity });
        if b.mid() {
            for k in 0..4 {
                drive(
                    b,
                    f,
                    [2.4 + (k % 2) as f32 * 11.2, 1.6 + (k / 2) as f32 * 4.3],
                    [10.4, 3.7],
                    k != 3 || i == 1,
                );
            }
            b.vents(f, [26., 2.], [7., 7.4], b.pick(4, 4, 6));
            b.rect(f, [35.4, 2.6], [3.4, 1.4], Port, 0.);
        } else {
            b.rect(f, [3., 3.2], [18., 4.4], Port, 0.);
        }
        if b.high() {
            b.vents(case.side, [5., 3.4], [24., 3.4], 14);
            if i == 2 {
                b.panel(case.top, [3., 5.], [36., 24.], BodyTop, -0.05);
                b.disc(case.top, [21., 27.4], 0.7, Port, 0., Line::None);
                b.trace(case.top, &[[8., 11.], [16., 11.]], 0.8, Metal);
                b.trace(case.top, &[[8., 14.], [13., 14.]], 0.8, Metal);
            }
        }
    }
}

fn storage(b: &mut Builder) {
    let case = b.bevel([0., 0., 0.], [52., 30., 26.], 1., BODY);
    let f = case.front;
    b.panel(f, [2., 2.], [48., 21.6], Port, 0.2);
    let count = b.pick(5, 8, 10);
    let pitch = 46.4 / count as f32;
    let out = b.pick(3, 5, 6);
    for i in 0..count {
        let x = 2.8 + i as f32 * pitch;
        if i != out {
            drive(b, f, [x, 3.], [pitch * 0.88, 19.6], true);
        }
    }
    if b.high() {
        b.vents(case.side, [4., 7.], [22., 11.], 12);
        b.panel(case.top, [3., 4.], [46., 22.], BodyTop, -0.05);
    }
    // One drive half out, the way a person meets a storage shelf.
    let x = 2.8 + out as f32 * pitch;
    let slab = b.cube([x, 29.8, 3.], [pitch * 0.88, 9., 19.6], BODY);
    b.led(slab.front, [pitch * 0.2, 2.4], [pitch * 0.46, 2.6], Activity);
    if b.mid() {
        b.vents(slab.front, [pitch * 0.12, 7.], [pitch * 0.64, 10.], 3);
        b.trace(slab.side, &[[2., 3.], [7.4, 3.]], 0.8, Metal);
        b.trace(slab.side, &[[2., 16.4], [7.4, 16.4]], 0.8, Metal);
    }
}

fn nas(b: &mut Builder) {
    feet(b, [0., 0.], [30., 28.]);
    let case = b.slab([0., 0., 1.2], [30., 28., 31.], 4., BODY);
    let f = case.front;
    b.panel(f, [3.4, 7.], [23.2, 20.6], Port, 0.2);
    let bays = b.pick(2, 4, 4);
    let pitch = 22. / bays as f32;
    for i in 0..bays {
        drive(b, f, [4. + i as f32 * pitch, 7.6], [pitch * 0.9, 19.4], true);
    }
    b.led(f, [4.4, 3.], [2.8, 1.8], Power);
    if b.mid() {
        b.led(f, [8.6, 3.], [2.8, 1.8], Link);
        b.rect(f, [21., 3.], [4.6, 1.8], Port, 0.);
    }
    let count = b.pick(4, 7, 9);
    b.vents(case.side, [6., 9.], [16., 14.], count);
}

fn rack(b: &mut Builder) {
    for (x, y) in [(1., 25.), (24., 25.), (24., 1.)] {
        b.cube([x, y, 0.], [3., 3., 2.], Skin::Of(Port));
    }
    let case = b.bevel([0., 0., 2.], [28., 29., 60.], 1., BODY);
    let f = case.front;
    b.panel(f, [2.6, 2.6], [22.8, 54.], Port, 0.);
    // Gear by height, from the floor up.
    let gear: &[f32] = b.pick(&[14., 7., 10., 5.], &[14., 7., 7., 4., 4., 9.], &[14., 7., 7., 4., 4., 9.]);
    let gap = b.pick(3.4, 1.3, 1.3);
    let mut z = 3.6;
    for (i, h) in gear.iter().enumerate() {
        b.panel(f, [3.6, z], [20.8, *h], Body, 0.4);
        if b.mid() {
            b.lamp(f, [6., z + h / 2.], 0.85, if i == 0 { Power } else { Activity });
        } else {
            b.led(f, [5., z + h / 2. - 1.2], [2.8, 2.4], Activity);
        }
        if b.mid() {
            match i {
                0 => b.vents(f, [9., z + 2.5], [13.6, h - 5.], b.pick(6, 6, 9)),
                1 | 2 => {
                    for k in 0..3 {
                        b.panel(f, [8.6 + k as f32 * 5., z + 1.5], [4.4, h - 3.], Metal, 0.4);
                    }
                }
                3 | 4 => {
                    for k in 0..6 {
                        b.port(f, [8.6 + k as f32 * 2.45, z + 1.], [1.9, h - 2.]);
                    }
                }
                _ => {
                    b.panel(f, [8.6, z + 1.6], [9., h - 3.2], Glass, 0.);
                    b.trace(
                        f,
                        &[[10., z + 3.4], [12.4, z + 5.4], [14., z + 4.2], [16.2, z + 5.8]],
                        0.6,
                        Accent,
                    );
                }
            }
        }
        z += h + gap;
    }
    if b.mid() {
        b.vents(case.side, [5., 46.], [19., 7.], b.pick(8, 8, 12));
        if b.high() {
            b.vents(case.side, [5., 6.], [19., 7.], 12);
            b.panel(case.side, [3., 3.], [23., 53.], BodySide, 0.);
            b.vents(case.side, [5., 46.], [19., 7.], 12);
            b.vents(case.side, [5., 6.], [19., 7.], 12);
            fan(b, case.top, [9., 14.5], 5.);
            fan(b, case.top, [19.6, 14.5], 5.);
        }
    }
}

fn ups(b: &mut Builder) {
    let case = b.slab([0., 0., 0.], [21., 34., 38.], 3., BODY);
    let f = case.front;
    b.panel(f, [3., 20.], [15., 13.], Glass, 0.);
    // Charge, as cells.
    let cells = 4;
    for i in 0..cells {
        let lit = i < 3;
        let at = [4.6 + i as f32 * 3., 23.4];
        if lit {
            b.led(f, at, [2.2, 6.2], Power);
        } else {
            b.rect(f, at, [2.2, 6.2], Glass, 0.5);
        }
    }
    if b.mid() {
        b.rect(f, [16.4, 25.2], [0.9, 2.6], Glass, 0.5);
        b.disc(f, [10.5, 14.], 2.6, Metal, 0., Line::Fine);
        b.disc(f, [10.5, 14.], 1.5, BodyTop, 0., Line::None);
        b.vents(f, [4., 3.], [13., 6.], b.pick(5, 5, 7));
    }
    let bolt = [[19.5, 33.], [8.5, 17.5], [15.6, 17.5], [13., 5.], [25., 21.5], [17.6, 21.5]];
    b.mark(case.side, &bolt, Print, 0., Line::None);
}

fn vm(b: &mut Builder) {
    let base = b.bevel([0., 0., 0.], [40., 40., 7.], 1., BODY);
    b.led(base.front, [4., 2.], [3., 2.6], Power);
    if b.mid() {
        b.vents(base.front, [12., 1.8], [23., 3.2], b.pick(8, 8, 12));
        b.trace(base.top, &[[20., 3.], [20., 37.]], 0.7, Metal);
        b.trace(base.top, &[[3., 20.], [37., 20.]], 0.7, Metal);
    }
    // A clear case holding a machine that is not there in metal.
    b.group(|b| {
        let ([x0, y0, z0], s) = ([6., 6., 11.], 28.);
        let inner = b.bevel([13., 13., 16.], [14., 14., 14.], 1., Skin::Of(Accent));
        if b.mid() {
            b.trace(inner.front, &[[3., 9.4], [11., 9.4]], 1.1, BodyTop);
            b.trace(inner.front, &[[3., 6.4], [11., 6.4]], 1.1, BodyTop);
            b.lamp(inner.front, [3.8, 3.4], 1., Activity);
        }
        b.fade(b.pick(0.16, 0.14, 0.14), Line::Hair, |b| {
            b.cube([x0, y0, z0], [s, s, s], Skin::Of(Metal));
        });
    });
}

fn container(b: &mut Builder) {
    let case = b.cube([0., 0., 0.], [58., 24., 25.], BODY);
    let ribs = b.pick(5, 11, 15);
    let pitch = 52. / ribs as f32;
    for i in 0..ribs {
        let x = 3. + (i as f32 + 0.25) * pitch;
        b.rect(case.front, [x, 3.], [pitch * 0.5, 19.], Body, -0.55);
        if b.high() {
            b.rect(case.front, [x, 3.], [pitch * 0.12, 19.], Body, -1.);
        }
    }
    // Doors at the end, with locking bars.
    b.trace(case.side, &[[12., 1.5], [12., 23.5]], 0.8, Print);
    let bars: &[f32] = b.pick(&[7., 17.], &[4.5, 9., 15., 19.5], &[4.5, 9., 15., 19.5]);
    for y in bars {
        b.trace(case.side, &[[*y, 2.], [*y, 23.]], b.pick(1.4, 1., 0.9), Metal);
        if b.high() {
            b.rect(case.side, [y - 0.9, 9.], [1.8, 2.4], Print, 0.);
        }
    }
    b.rect(case.front, [4., 14.], [15., 6.], Accent, 0.);
    if b.mid() {
        b.lamp(case.front, [6.6, 17.], 1.1, Power);
        b.rect(case.front, [9., 17.6], [8., 0.9], BodyTop, 0.);
        b.rect(case.front, [9., 15.6], [5.6, 0.9], BodyTop, 0.);
        for i in 0..b.pick(5, 5, 9) {
            let x = 6. + i as f32 * b.pick(11., 11., 5.8);
            b.trace(case.top, &[[x, 2.], [x, 22.]], 0.6, Metal);
        }
        for (f, w) in [(case.front, 58.), (case.side, 24.)] {
            for x in [0., w - 2.6] {
                for z in [0., 22.4] {
                    b.panel(f, [x, z], [2.6, 2.6], Metal, 0.);
                }
            }
        }
    } else {
        b.led(case.front, [6., 15.6], [2.8, 2.8], Power);
    }
}

fn kubernetes(b: &mut Builder) {
    let hex = |c: Pt, r: f32| -> Vec<Pt> { (0..6).map(|i| point(c, r, i as f32 * PI / 3.)).collect() };
    let pods: Vec<(Pt, f32)> = {
        let mut all = vec![([0., 0.], 19.)];
        let heights = [6., 5., 7., 8., 6., 7.];
        all.extend((0..6).map(|i| (point([0., 0.], 15.4, (i as f32 + 0.5) * PI / 3.), heights[i])));
        all
    };
    let base = b.prism(Axis::Z, &hex([0., 0.], 29.), 0., 3., BODY);
    if b.mid() {
        for (c, _) in pods.iter().skip(1) {
            b.trace(base, &[[0., 0.], *c], 0.8, Accent);
        }
    } else {
        for (c, _) in pods.iter().skip(1) {
            b.mark(base, &hex(*c, 7.4), Metal, 0., Line::Hair);
        }
    }
    // Hexagons nest closer than their boxes, so sort them here, far to near.
    let mut order: Vec<usize> = (0..b.pick(1, 7, 7)).collect();
    order.sort_by(|i, j| {
        let near = |k: usize| pods.get(k).map_or(0., |(c, _)| c[0] + c[1]);
        near(*i).total_cmp(&near(*j))
    });
    b.group(|b| {
        for i in order {
            let (c, h) = &pods[i];
            let hub = i == 0;
            let skin = if hub { Skin::Of(Accent) } else { BODY };
            let top = b.prism(Axis::Z, &hex(*c, if hub { 7.8 } else { 7.6 }), 3., 3. + h, skin);
            if hub {
                b.disc(top, *c, 2.6, BodyTop, 0., Line::None);
            } else {
                b.lamp(top, *c, 1.5, Link);
                if b.high() {
                    b.mark(top, &hex(*c, 5.2), BodyTop, -0.1, Line::Fine);
                    b.lamp(top, *c, 1.5, Link);
                }
            }
        }
    });
    if !b.mid() {
        b.led(Face { o: [-14.5, 25.1, 0.], u: [1., 0., 0.], v: [0., 0., 1.] }, [12.5, 0.7], [4., 1.6], Power);
    }
}

fn point(c: Pt, r: f32, a: f32) -> Pt {
    [c[0] + r * a.cos(), c[1] + r * a.sin()]
}

fn managed_db(b: &mut Builder) {
    let base = plate(b, 48., 48.);
    let c = [24., 24.];
    b.disc(base, c, 21., Accent, 0., Line::None);
    b.disc(base, c, b.pick(19., 19.6, 19.8), BodyTop, 0., Line::None);
    // Two arrows round the base: something else looks after it.
    let w = b.pick(3.6, 3.4, 3.2);
    for a in b.pick(&[][..], &[PI * 0.62, PI * 1.92][..], &[PI * 0.62, PI * 1.92][..]) {
        let (sin, cos) = a.sin_cos();
        let p = [c[0] + 20.3 * cos, c[1] + 20.3 * sin];
        let (tx, ty) = (-sin, cos);
        let head = [
            [p[0] + tx * w, p[1] + ty * w],
            [p[0] + cos * w * 0.9, p[1] + sin * w * 0.9],
            [p[0] - cos * w * 0.9, p[1] - sin * w * 0.9],
        ];
        b.mark(base, &head, Accent, 0., Line::None);
    }
    for i in 0..3 {
        let z = 2.4 + i as f32 * 11.4;
        let top = b.cylinder([24., 24., z], 15., 10.2, BODY);
        let front = Face { o: [24., 39., z], u: [1., 0., 0.], v: [0., 0., 1.] };
        // Lights sit on the wall where it faces the viewer.
        let spots = b.pick(1, 2, 3);
        for k in 0..spots {
            let a = 0.27 + k as f32 * 0.09;
            let wall = Face {
                o: [24. + 15. * (a * PI).cos(), 24. + 15. * (a * PI).sin(), z],
                u: [(a * PI).sin(), -(a * PI).cos(), 0.],
                v: front.v,
            };
            b.led(wall, [-1.2, 3.8], [2.4, 2.4], if k == 0 { Power } else { Activity });
        }
        if i == 2 && b.mid() {
            b.disc(top, c, 11.4, BodyTop, -0.12, Line::Fine);
            if b.high() {
                b.disc(top, c, 4., Metal, 0., Line::Fine);
                b.disc(top, c, 1.4, Port, 0., Line::None);
            }
        }
    }
}

fn object_storage(b: &mut Builder) {
    let n = b.pick(20, 28, 48);
    let (low, high) = (ring([0., 0.], 14.5, n), ring([0., 0.], 21., n));
    b.group(|b| {
        let inside = Face { o: [0., 0., 32.], u: [1., 0., 0.], v: [0., 1., 0.] };
        b.part_box([-21., -21., 0.], [21., 21., 46.]);
        b.mark(inside, &ring([0., 0.], b.pick(22.8, 22.6, 22.6), n), BodyTop, 0., Line::Hair);
        b.mark(inside, &high, Port, 0., Line::Hair);
        b.ball([-7., -6., 34.], 7.4, BODY);
        let block = b.bevel([1., -9., 27.], [11., 11., 15.], 0.9, Skin::Of(Accent));
        if b.high() {
            b.trace(block.front, &[[3., 11.], [8., 11.]], 0.9, BodyTop);
        }
        b.cylinder([-1.5, 9., 27.], 5.4, 10.5, BODY);
        b.bucket(&low, &high, 0., 32., b.pick(1.8, 1.6, 1.6));
        let a = 0.34 * PI;
        let r = 18.4;
        let wall = Face { o: [r * a.cos(), r * a.sin(), 19.], u: [a.sin(), -a.cos(), 0.], v: [0., 0., 1.] };
        b.lamp(wall, [0., 0.], b.pick(2.2, 1.8, 1.6), Power);
    });
}

// ---- things people hold ---------------------------------------------------

fn desktop(b: &mut Builder) {
    b.slab([13., 5., 0.], [18., 11., 1.6], 2., BODY);
    b.cube([20., 8.4, 1.6], [4., 3., 9.], Skin::Of(Metal));
    let screen = b.cube([0., 8., 9.6], [44., 3.4, 28.], BODY);
    b.panel(screen.front, [1.6, 3.4], [40.8, 23.], Glass, 0.);
    window(b, screen.front, [1.6, 3.4], [40.8, 23.]);
    b.led(screen.front, [20.4, 1.], [3.2, 1.4], Power);
    let keys = b.slab([5., 23., 0.], [28., 10., 1.6], 1.4, BODY);
    keyboard(b, keys.top, [1.4, 1.4], [25.2, 7.2]);
    b.slab([37., 24., 0.], [5., 8., 2.2], 2.2, BODY);
}

/// A small topology on a screen: the app this model lives in.
fn window(b: &mut Builder, f: Face, [x, y]: Pt, [w, h]: Pt) {
    let at = |u: f32, v: f32| [x + w * u, y + h * v];
    let t = h * b.pick(0.07, 0.045, 0.035);
    b.trace(f, &[at(0.16, 0.26), at(0.34, 0.26), at(0.5, 0.7), at(0.84, 0.7)], t, Accent);
    b.disc(f, at(0.16, 0.26), h * 0.085, Accent, 0., Line::None);
    b.disc(f, at(0.84, 0.7), h * 0.085, Accent, 0., Line::None);
    if b.mid() {
        b.trace(f, &[at(0.4, 0.42), at(0.62, 0.32), at(0.84, 0.32)], t * 0.7, Metal);
        b.disc(f, at(0.84, 0.32), h * 0.06, Metal, 0., Line::None);
    }
    if b.high() {
        b.trace(f, &[at(0.08, 0.88), at(0.22, 0.88)], t, Metal);
        b.disc(f, at(0.42, 0.48), h * 0.05, Accent, 0.6, Line::None);
    }
}

fn keyboard(b: &mut Builder, f: Face, [x, y]: Pt, [w, h]: Pt) {
    if !b.mid() {
        return b.rect(f, [x, y], [w, h], Metal, 0.);
    }
    let (rows, cols) = b.pick((3, 1), (3, 1), (4, 11));
    for r in 0..rows {
        for c in 0..cols {
            let (pw, ph) = (w / cols as f32, h / rows as f32);
            if r == 0 && cols > 1 && (3..8).contains(&c) {
                // Space bar.
                if c == 3 {
                    b.rect(f, [x + pw * 3., y + ph * 0.12], [pw * 4.8, ph * 0.76], Metal, 0.1);
                }
                continue;
            }
            b.rect(
                f,
                [x + pw * c as f32, y + ph * (r as f32 + 0.12)],
                [pw * 0.8_f32.max(1. - 0.2 / pw), ph * 0.76],
                Metal,
                0.1,
            );
        }
    }
}

fn laptop(b: &mut Builder) {
    b.group(|b| {
        let (w, z) = (42., 2.2);
        let lean = 7.;
        let tall = 28.;
        let back = [[0., z], [1.4, z], [1.4 - lean, z + tall], [-lean, z + tall]];
        b.prism(Axis::X, &back, 0., w, BODY);
        let len = (lean * lean + tall * tall).sqrt();
        let f = Face { o: [0., 1.4, z], u: [1., 0., 0.], v: [0., -lean / len, tall / len] };
        b.panel(f, [1.6, 2.4], [w - 3.2, len - 4.4], Glass, 0.);
        window(b, f, [1.6, 2.4], [w - 3.2, len - 4.4]);
        let base = b.slab([0., 0., 0.], [w, 27., z], b.pick(0.6, 1.6, 1.6), BODY);
        keyboard(b, base.top, [3., 11.], [w - 6., 12.]);
        b.panel(base.top, [15., 2.], [12., 7.], BodyTop, -0.2);
        b.led(base.front, [w - 7., 0.6], [3., 1.1], Power);
    });
}

fn mobile(b: &mut Builder) {
    b.slab([-5., -3., 0.], [30., 14., 2.4], 5., BODY);
    let n = b.pick(3, 5, 9);
    let shell = round_rect(0., 2.4, 20., 42., 3.4, n);
    let f = b.prism(Axis::Y, &shell, 2., 5., BODY);
    b.mark(f, &round_rect(1.2, 3.6, 17.6, 39.6, 2.4, n), Glass, 0., Line::Fine);
    b.trace(f, &[[7.4, 40.6], [12.6, 40.6]], b.pick(1.4, 1., 0.9), Metal);
    if b.mid() {
        for i in 0..6 {
            let at = [3.4 + (i % 3) as f32 * 4.8, 27. - (i / 3) as f32 * 5.6];
            b.rect(
                f,
                at,
                [3.6, 3.6],
                if i == 1 { Accent } else { Metal },
                if i % 2 == 0 { -0.5 } else { -0.2 },
            );
        }
        b.trace(f, &[[3.4, 34.6], [11., 34.6]], 1.6, BodyTop);
    }
    // Signal, as rising bars.
    let k = b.pick(1.7, 1., 1.);
    for i in 0..4 {
        let i = i as f32;
        let x = b.pick(4., 5., 5.) + i * b.pick(3.2, 2.7, 2.7);
        b.led(
            f,
            [x, b.pick(12., 9., 9.)],
            [b.pick(2., 1.7, 1.7), (2. + i * 2.) * k],
            if i == 0. { Power } else { Activity },
        );
    }
}

fn ip_phone(b: &mut Builder) {
    // A wedge: low at the front, high at the back.
    let wedge = [[0., 0.], [32., 0.], [32., 4.], [4., 17.], [0., 17.]];
    b.prism(Axis::X, &wedge, 0., 40., BODY);
    let len = (28.0_f32 * 28. + 13. * 13.).sqrt();
    let f = Face { o: [0., 32., 4.], u: [1., 0., 0.], v: [0., -28. / len, 13. / len] };
    b.panel(f, [17., 17.], [20., 11.4], Glass, 0.);
    b.trace(f, &[[19.4, 25.], [27., 25.]], b.pick(1.8, 1.3, 1.1), Accent);
    if b.mid() {
        b.trace(f, &[[19.4, 22.4], [33.6, 22.4]], 0.8, Metal);
        b.trace(f, &[[19.4, 20.], [30., 20.]], 0.8, Metal);
    }
    let (cols, rows) = b.pick((2, 2), (3, 4), (3, 4));
    for r in 0..rows {
        for c in 0..cols {
            let (pw, ph) = (20. / cols as f32, 14. / rows as f32);
            let at = [17. + c as f32 * pw, 1.8 + r as f32 * ph];
            b.rect(f, at, [pw * 0.74, ph * 0.66], Print, 0.);
        }
    }
    b.led(f, [33.6, 24.2], [2., 2.], Activity);
    // The handset rests down the left side.
    b.group(|b| {
        let grip = |y0: f32, y1: f32, lift: f32| {
            let z = |y: f32| 4. + (32. - y) * 13. / 28. + lift;
            [[y0, z(y0)], [y1, z(y1)], [y1, z(y1) + 3.4], [y0, z(y0) + 3.4]]
        };
        if b.mid() {
            let cord =
                curve([7., 33., 6.], [4., 46., 0.], [18., 44., -1.], [20., 33., 1.2], b.pick(8, 12, 24));
            b.tube(&cord, 0.8, Port);
        }
        b.prism(Axis::X, &grip(4., 10.5, 0.4), 2.5, 13., BODY);
        b.prism(Axis::X, &grip(25.5, 32., 0.4), 2.5, 13., BODY);
        b.prism(Axis::X, &grip(4., 32., 3.4), 2.5, 13., BODY);
    });
}

fn printer(b: &mut Builder) {
    // Paper waiting at the back.
    let sheet = [[3., 20.], [4., 20.], [-1., 38.], [-2., 38.]];
    b.prism(Axis::X, &sheet, 9., 35., BODY);
    let case = b.bevel([0., 0., 1.], [44., 30., 20.], 1.6, BODY);
    let f = case.front;
    b.rect(f, [6., 9.4], [32., 5.], Port, 0.);
    b.led(f, [38.6, 15.4], [2.6, 2.], Power);
    b.rect(case.top, [6., 6.], [32., 16.], BodyTop, -0.3);
    if b.mid() {
        b.panel(f, [4., 1.6], [36., 5.6], Body, 0.3);
        b.rect(f, [18., 3.6], [8., 1.4], Port, 0.);
        b.panel(case.top, [30., 2.2], [11., 3.], Glass, 0.);
        b.panel(case.top, [6., 6.], [32., 16.], BodyTop, -0.3);
        if b.high() {
            b.vents(case.side, [6., 5.], [18., 5.], 9);
            for i in 0..3 {
                b.disc(case.top, [21. + i as f32 * 3., 3.7], 0.9, Metal, 0., Line::None);
            }
        }
    }
    // The printed page: a trace, still coming out.
    b.group(|b| {
        let out = [[29., 10.6], [44., 8.6], [44., 9.2], [29., 11.2]];
        b.prism(Axis::X, &out, 9., 35., BODY);
        let page = Face { o: [9., 44., 9.2], u: [1., 0., 0.], v: [0., -0.991, 0.132] };
        b.trace(page, &[[4., 4.], [10., 4.], [15., 9.], [22., 9.]], b.pick(1.8, 1.3, 1.1), Accent);
        if b.mid() {
            b.disc(page, [4., 4.], 1.5, Accent, 0., Line::None);
            b.disc(page, [22., 9.], 1.5, Accent, 0., Line::None);
        }
    });
}

fn camera(b: &mut Builder) {
    let foot = b.cylinder([4., -14., 0.], 11., 2.6, BODY);
    b.disc(foot, [4., -14.], 8.6, BodyTop, -0.12, Line::Fine);
    let bend = curve([4., -14., 2.], [4., -14., 16.], [4., -14., 20.], [4., -5., 24.], b.pick(5, 8, 14));
    b.tube(&bend, 2., Metal);
    // The barrel looks out along y, with a hood over the glass.
    let n = b.pick(20, 28, 48);
    let c = [4., 32.];
    b.group(|b| {
        b.prism(Axis::Y, &ring(c, 9.6, n), -16., 22., BODY);
        let hood: Vec<Pt> = arc(c, 12., 0.02 * PI, 0.98 * PI, n / 2);
        let f = b.prism(Axis::Y, &ring(c, 9.6, n), 20., 24., Skin::Of(Glass));
        b.disc(f, c, 6.6, Port, 0., Line::Fine);
        b.disc(f, c, 4.2, Accent, -0.5, Line::None);
        b.lamp(f, c, 2., Power);
        if b.high() {
            for i in 0..8 {
                b.disc(f, point(c, 8.1, i as f32 * PI / 4. + 0.4), 0.55, Metal, 0., Line::None);
            }
            b.disc(f, [c[0] - 2.2, c[1] + 2.4], 1.1, BodyTop, 0., Line::None);
        }
        let mut shell = hood.clone();
        shell.extend(arc(c, 10.4, 0.98 * PI, 0.02 * PI, n / 2));
        b.shell(&shell, n / 2, -12., 30.);
    });
}

fn iot(b: &mut Builder) {
    // A sensor the size of a coin, with legs like a chip and a stub aerial.
    let (lo, s) = (6., 32.);
    let legs = b.pick(2, 4, 5);
    for i in 0..legs {
        let t = lo + s * (i as f32 + 0.5) / legs as f32 - 1.4;
        b.cube([t, lo + s, 0.], [2.8, 5., 1.6], Skin::Of(Metal));
        b.cube([lo + s, t, 0.], [5., 2.8, 1.6], Skin::Of(Metal));
    }
    if b.mid() {
        for i in 0..legs {
            let t = lo + s * (i as f32 + 0.5) / legs as f32 - 1.4;
            b.cube([t, lo - 5., 0.], [2.8, 5., 1.6], Skin::Of(Metal));
            b.cube([lo - 5., t, 0.], [5., 2.8, 1.6], Skin::Of(Metal));
        }
    }
    let case = b.slab([lo, lo, 1.4], [s, s, 10.], 4., BODY);
    if b.high() {
        b.vents(case.side, [8., 3.], [16., 3.6], 8);
        b.rect(case.front, [12., 3.], [8., 3.4], Port, 0.);
    }
    let post = [lo + 6., lo + 6.];
    b.tube(&[[post[0], post[1], 11.], [post[0], post[1], 30.]], 1.3, Port);
    let eye = b.cylinder([lo + 18., lo + 18., 11.4], 9., 3., BODY);
    let c = [lo + 18., lo + 18.];
    b.disc(eye, c, 6.8, Glass, 0., Line::Fine);
    if b.mid() {
        b.disc(eye, c, 4., Accent, 0., Line::None);
        b.disc(eye, c, 2.9, Glass, 0., Line::None);
    }
    b.lamp(eye, c, b.pick(3.6, 1.7, 1.7), Activity);
}

// ---- cloud ----------------------------------------------------------------

fn cloud(b: &mut Builder) {
    let f = small_cloud(b, [0., 0., 0.], 58., 17., BODY);
    // A trace crosses it: somebody else's network, still a network.
    let w = b.pick(2.6, 2., 1.7);
    b.trace(f, &[[11., 11.], [22., 11.], [32., 21.], [41., 21.]], w, Accent);
    b.disc(f, [11., 11.], w * 1.5, Accent, 0., Line::None);
    b.lamp(f, [41., 21.], w * 1.5, Power);
    if b.mid() {
        b.trace(f, &[[27., 16.], [36., 12.], [46., 12.]], w * 0.6, Metal);
        b.disc(f, [46., 12.], w * 0.9, Metal, 0., Line::None);
    }
    if b.high() {
        b.disc(f, [11., 11.], w * 0.6, BodyTop, 0., Line::None);
        b.disc(f, [41., 21.], w * 0.6, BodyTop, 0., Line::None);
    }
}

fn vpc(b: &mut Builder) {
    let top = b.slab([0., 0., 0.], [54., 54., 3.], 3., BODY).top;
    b.trace(top, &[[14., 14.], [27., 14.], [40., 27.], [40., 38.]], b.pick(1.8, 1.4, 1.2), Accent);
    let tall = 9.;
    let glass = |b: &mut Builder, lo: V3, size: V3| {
        b.fade(0.22, Line::Fine, |b| {
            b.cube(lo, size, Skin::Of(Metal));
        });
    };
    // Clear walls all round: private, but not hidden.
    if b.mid() {
        glass(b, [2., 2., 3.], [50., 1.6, tall]);
        glass(b, [2., 3.6, 3.], [1.6, 46.8, tall]);
    }
    small_cloud(b, [9., 14., 6.], 30., 9., BODY);
    let hosts: &[Pt] = b.pick(&[[9., 35.]], &[[9., 35.], [35., 32.]], &[[9., 35.], [35., 32.]]);
    for (i, [x, y]) in hosts.iter().enumerate() {
        let block = b.bevel([*x, *y, 3.], [10., 10., 9.], 0.8, BODY);
        b.led(block.front, [2.4, 4.6], [3., 2.4], if i == 0 { Link } else { Activity });
        if b.mid() {
            b.trace(block.front, &[[2.4, 2.4], [7.6, 2.4]], 0.7, Port);
        }
    }
    if b.mid() {
        glass(b, [50.4, 2., 3.], [1.6, 48.4, tall]);
        glass(b, [2., 50.4, 3.], [50., 1.6, tall]);
    } else {
        glass(b, [2., 2., 3.], [50., 50., tall]);
    }
}

fn cloud_subnet(b: &mut Builder) {
    // An address block, cut in half, then again, then again.
    if b.mid() {
        b.cube([0., 0., 0.], [52., 52., 2.6], Skin::Of(Port));
    }
    let g = 1.;
    let half = b.bevel([g, g, 2.6], [24.5, 50., 6.], 0.8, BODY);
    b.led(half.front, [3., 1.6], [3., 2.4], Power);
    small_cloud(b, [2.6, 9., 8.6], 21., 7., BODY);
    b.bevel([26.5, g, 2.6], [24.5, 24.5, 6.], 0.8, BODY);
    b.bevel([26.5, 26.5, 2.6], [11.75, 24.5, 9.], 0.8, Skin::Of(Accent));
    b.bevel([39.25, 26.5, 2.6], [11.75, 24.5, 4.], 0.8, BODY);
    if b.high() {
        for i in 0..3 {
            let top = Face { o: [27.5, 24.5, 8.6], u: [1., 0., 0.], v: [0., -1., 0.] };
            b.trace(top, &[[3., 5. + i as f32 * 4.], [12. - i as f32 * 2., 5. + i as f32 * 4.]], 0.8, Metal);
        }
    }
}

fn arch(b: &Builder, x: f32, w: f32, spring: f32, z: f32) -> Vec<Pt> {
    let mut out = vec![[x, z], [x + w, z]];
    out.extend(arc([x + w / 2., spring], w / 2., 0., PI, b.pick(12, 20, 36)));
    out
}

fn internet_gateway(b: &mut Builder) {
    let top = plate(b, 52., 38.);
    b.trace(top, &[[26., 2.], [26., 36.]], b.pick(2.4, 1.8, 1.6), Accent);
    b.group(|b| {
        let outer = arch(b, 4., 44., 26., 2.4);
        let f = b.prism(Axis::Y, &outer, 6., 17., BODY);
        let mut hole = arch(b, 10.5, 31., 24., 2.4);
        b.mark(f, &hole, Port, 0.1, Line::Hair);
        // The far wall of the opening catches the light.
        for p in &mut hole {
            *p = [10.5 + (p[0] - 10.5) * 0.9, 2.4 + (p[1] - 2.4) * 0.94];
        }
        if b.mid() {
            b.mark(f, &hole, Port, -0.6, Line::None);
        }
        b.lamp(f, [7.2, 26.], b.pick(1.7, 1.4, 1.3), Power);
        if b.mid() {
            b.lamp(f, [44.8, 26.], 1.4, Power);
        }
    });
    b.group(|b| {
        let (c, r) = ([26., 24., 17.], 12.4);
        b.ball(c, r, BODY);
        globe_lines(b, c, r);
    });
}

/// Meridians and parallels on a ball, as seen by the viewer.
fn globe_lines(b: &mut Builder, c: V3, r: f32) {
    let w = b.pick(1.1, 0.7, 0.6);
    let n = b.pick(8, 14, 24);
    let on = |lat: f32, lon: f32| -> V3 {
        [c[0] + r * lat.cos() * lon.cos(), c[1] + r * lat.cos() * lon.sin(), c[2] + r * lat.sin()]
    };
    let mut lines: Vec<Vec<V3>> = Vec::new();
    for lat in b.pick(&[0.0_f32][..], &[-0.5, 0., 0.5][..], &[-0.8, -0.4, 0., 0.4, 0.8][..]) {
        // The part of each parallel that faces the viewer.
        let k = (-lat.tan() / 2.0_f32.sqrt()).clamp(-1., 1.);
        let reach = k.acos();
        lines.push((0..=n).map(|i| on(*lat, PI / 4. - reach + 2. * reach * i as f32 / n as f32)).collect());
    }
    for k in b.pick(&[0.0_f32, 1.][..], &[-0.5, 0.5, 1.5][..], &[-0.6, 0., 0.6, 1.2][..]) {
        let lon = PI / 4. + k * 0.9;
        let from = (-(lon - PI / 4.).cos() * 2.0_f32.sqrt()).atan();
        lines.push((0..=n).map(|i| on(from + (PI / 2. - from) * i as f32 / n as f32, lon)).collect());
    }
    for line in lines {
        b.wire(&line, w, Print);
    }
}

fn nat_gateway(b: &mut Builder) {
    let top = plate(b, 72., 34.);
    let w = b.pick(1.9, 1.4, 1.2);
    for y in b.pick(&[17.][..], &[6., 17., 28.][..], &[6., 17., 28.][..]) {
        let y = *y;
        b.trace(top, &[[8., y], [20., y], [32., 17.]], w, Print);
    }
    b.trace(top, &[[46., 17.], [64., 17.]], b.pick(2.6, 2.1, 1.8), Accent);
    for (i, y) in [6., 17., 28.].into_iter().enumerate() {
        let host = b.bevel([4., 34. - y - 3.6, 2.4], [7.2, 7.2, 7.2], 0.6, BODY);
        if b.mid() {
            b.lamp(host.front, [3.6, 3.4], 1.1, if i == 1 { Activity } else { Link });
        }
    }
    let gate = b.bevel([32., 7., 2.4], [16., 20., 17.], 1., BODY);
    // Two arrows trading places on the front: one address for another.
    let t = b.pick(2., 1.5, 1.3);
    b.trace(gate.front, &[[3., 10.4], [13., 10.4], [9.8, 13.4]], t, Print);
    b.trace(gate.front, &[[13., 6.4], [3., 6.4], [6.2, 3.4]], t, Print);
    if b.high() {
        b.vents(gate.side, [4., 4.], [12., 8.], 6);
    }
    b.led(gate.front, [2.4, 13.6], [2.4, 1.6], Power);
    let out = b.bevel([58., 12., 2.4], [10., 10., 10.], 0.8, Skin::Of(Accent));
    if b.mid() {
        b.disc(out.front, [5., 4.8], 2., BodyTop, 0., Line::None);
    }
}

fn route_table(b: &mut Builder) {
    let base = b.cylinder([0., 0., 0.], 13., 2.6, BODY);
    if b.mid() {
        b.disc(base, [0., 0.], 9.8, BodyTop, -0.12, Line::Fine);
    }
    b.tube(&[[0., 0., 2.], [0., 0., 58.]], 1.7, Metal);
    // Boards pointing different ways, one live.
    let boards = [(44., true, 21.), (30., false, 17.), (16., true, 14.)];
    for (i, (z, right, reach)) in boards.into_iter().enumerate() {
        let (h, tip, tail) = (10., 5., -9.);
        let mut shape = vec![[tail, z], [reach, z], [reach + tip, z + h / 2.], [reach, z + h], [tail, z + h]];
        if !right {
            shape = shape.iter().rev().map(|p| [-p[0], p[1]]).collect();
        }
        let skin = if i == 0 { Skin::Of(Accent) } else { BODY };
        let f = b.prism(Axis::Y, &shape, 1.4, 4.6, skin);
        let (from, to) = if right { (tail + 3., reach - 2.) } else { (-reach + 2., -tail - 3.) };
        let ink = if i == 0 { BodyTop } else { Print };
        let dot = if right { from + 1. } else { to - 1. };
        if b.mid() || i > 0 {
            b.disc(f, [dot, z + 5.], b.pick(1.8, 1.5, 1.4), ink, 0., Line::None);
        }
        let (a, c) = if right { (from + 5., to) } else { (from, to - 5.) };
        b.trace(f, &[[a, z + 6.4], [c, z + 6.4]], b.pick(1.8, 1.3, 1.1), ink);
        if b.mid() {
            let short = (c - a) * 0.55;
            let (a, c) = if right { (a, a + short) } else { (c - short, c) };
            b.trace(f, &[[a, z + 3.6], [c, z + 3.6]], 1.1, ink);
        }
    }
    if b.mid() {
        let cap = b.cylinder([0., 0., 58.], 2.6, 2., BODY);
        b.lamp(cap, [0., 0.], 1.4, Power);
    } else {
        b.lamp(Face { o: [0., 1.7, 40.], u: [1., 0., 0.], v: [0., 0., 1.] }, [0., 0.], 1.6, Power);
    }
}

fn shield(b: &Builder, x: f32, z: f32, w: f32, h: f32) -> Vec<Pt> {
    let n = b.pick(5, 9, 16);
    let half = w / 2.;
    // Right side from the point up, then the left side down.
    let side = |t: f32| [half * (1. - (1. - t) * (1. - t) * (1. - t * 0.35)), h * 0.56 * t];
    let mut right: Vec<Pt> = (0..=n).map(|i| side(i as f32 / n as f32)).collect();
    right.push([half, h * 0.86]);
    right.push([half * 0.45, h * 0.93]);
    let mut out: Vec<Pt> = right.iter().map(|p| [x + half + p[0], z + p[1]]).collect();
    out.push([x + half, z + h]);
    out.extend(right.iter().rev().filter(|p| p[1] > 0.).map(|p| [x + half - p[0], z + p[1]]));
    out
}

fn security_group(b: &mut Builder) {
    let top = plate(b, 46., 42.);
    if b.mid() {
        let ring = round_rect(3., 3., 40., 36., 3., 4);
        b.mark(top, &ring, BodyTop, 0., Line::Fine);
    }
    for (x, h) in [(6., 13.), (18.4, 17.), (30.8, 13.)] {
        let block = b.bevel([x, 5., 2.4], [9., 9., h], 0.7, BODY);
        if b.mid() {
            b.led(block.side, [2.6, h - 4.6], [3.4, 1.8], Link);
        }
    }
    let shape = shield(b, 6., 4., 34., 40.);
    let f = b.prism(Axis::Y, &shape, 25., 30., BODY);
    let inner: Vec<Pt> =
        shape.iter().map(|p| [23. + (p[0] - 23.) * 0.82, 25. + (p[1] - 25.) * 0.82]).collect();
    b.mark(f, &inner, Accent, 0., Line::None);
    // Keyhole.
    b.disc(f, [23., 28.], 3.8, BodyTop, 0., Line::None);
    b.mark(f, &[[20.6, 17.], [25.4, 17.], [24., 27.], [22., 27.]], BodyTop, 0., Line::None);
    b.lamp(f, [23., 28.], 1.6, Power);
}

fn vpn_gateway(b: &mut Builder) {
    let top = plate(b, 52., 48.);
    b.trace(top, &[[26., 0.5], [26., 16.]], b.pick(3., 2.4, 2.), Accent);
    b.group(|b| {
        let f = b.prism(Axis::Y, &arch(b, 5., 42., 9., 2.4), 2., 32., BODY);
        let rings = b.pick(2, 3, 4);
        for i in 0..rings {
            let t = i as f32 / rings as f32;
            let w = 32. * (1. - t * 0.62);
            b.mark(
                f,
                &arch(b, 26. - w / 2., w, 2.4 + 7. * (1. - t * 0.6), 2.4),
                Port,
                0.55 - t,
                if i == 0 { Line::Hair } else { Line::None },
            );
        }
        b.trace(f, &[[26., 2.4], [26., 5.]], b.pick(2.4, 2., 1.6), Accent);
        if b.high() {
            // Joints between the tunnel's sections.
            for y in [9., 17., 25.] {
                let n = 30;
                let line: Vec<V3> = (0..=n)
                    .map(|i| {
                        let a = PI * (-0.02 + 0.77 * i as f32 / n as f32);
                        [26. + 21.05 * a.cos(), y, 9. + 21.05 * a.sin()]
                    })
                    .collect();
                b.wire(&line, 0.4, Metal);
            }
        }
    });
    // The lock stands in the way out.
    b.group(|b| {
        let n = b.pick(8, 12, 20);
        let shackle: Vec<V3> = arc([41., 18.], 5., 0., PI, n).iter().map(|p| [p[0], 41., p[1]]).collect();
        let mut hoop = vec![[46., 41., 13.]];
        hoop.extend(shackle);
        hoop.push([36., 41., 13.]);
        b.tube(&hoop, 1.3, Metal);
        let body = b.bevel([33., 37.5, 2.4], [16., 7., 12.4], 0.8, Skin::Of(Accent));
        b.rect(body.front, [7.1, 2.8], [1.8, 3.6], BodyTop, 0.);
        b.disc(body.front, [8., 7.], 2.4, BodyTop, 0., Line::None);
        b.lamp(body.front, [8., 7.], 1.1, Power);
    });
}

fn generic(b: &mut Builder) {
    feet(b, [0., 0.], [34., 34.]);
    let case = b.bevel([0., 0., 1.2], [34., 34., 24.], 1.4, BODY);
    b.led(case.front, [4., 17.], [3., 3.], Power);
    if b.mid() {
        b.led(case.front, [9., 17.], [3., 3.], Activity);
        for i in 0..4 {
            b.port(case.front, [4. + i as f32 * 5.4, 5.], [4.2, 4.4]);
        }
        b.vents(case.side, [7., 8.], [20., 8.], b.pick(6, 6, 10));
    } else {
        b.rect(case.front, [4., 5.], [24., 5.], Port, 0.);
    }
    // One node with four leads: any device at all.
    let w = b.pick(1.9, 1.4, 1.2);
    for p in [[5., 17.], [29., 17.], [17., 5.], [17., 29.]] {
        b.trace(case.top, &[[17., 17.], p], w, Print);
    }
    b.disc(case.top, [17., 17.], 5., Accent, 0., Line::None);
    if b.high() {
        b.disc(case.top, [17., 17.], 2., BodyTop, 0., Line::None);
    }
}
