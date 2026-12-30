//! What a few things look like from behind, for where they look away from whoever sees them.
//! Only those that have a front which others are in front of.

use super::Look;
use crate::{
    Line,
    model::{Detail, Material::*, Model},
    path::Pt,
    solid::{Axis, Builder, Skin, arc, curve, ring},
};
use std::f32::consts::PI;

const BODY: Skin = Skin::Body;

/// Which way a thing looks on the page. As it is drawn, a front looks down and to the left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Seen {
    /// Its front looks to the right.
    pub mirrored: bool,
    /// Its front looks up the page, away from whoever sees it.
    pub behind: bool,
}

impl Seen {
    /// For a front that looks this way, in points to the right and down.
    pub fn looking(x: f64, y: f64) -> Self {
        Self { mirrored: x > 1e-6, behind: y < -1e-6 }
    }
}

/// A look as it is seen from there. One that has no other side is drawn from the front.
pub fn seen(look: impl Into<Look>, from: Seen, detail: Detail) -> Model {
    let look = look.into();
    let draw = match look.name() {
        "camera" => Some(bullet as fn(&mut Builder)),
        "camera-turret" => Some(turret as fn(&mut Builder)),
        "tv" => Some(tv as fn(&mut Builder)),
        _ => None,
    };
    let mut model = match draw.filter(|_| from.behind) {
        Some(draw) => {
            let build = |detail| {
                let mut b = Builder::new(detail);
                draw(&mut b);
                b.finish()
            };
            let fit = build(Detail::High).fit();
            build(detail).place(fit)
        }
        None => crate::model(look, detail).clone(),
    };
    if from.mirrored {
        let flip = |p: &mut Pt| p[0] = crate::VIEW - p[0];
        model.polys.iter_mut().flat_map(|poly| &mut poly.points).for_each(flip);
    }
    model
}

fn bullet(b: &mut Builder) {
    let foot = b.cylinder([4., 14., 0.], 11., 2.6, BODY);
    b.disc(foot, [4., 14.], 8.6, BodyTop, -0.12, Line::Fine);
    let n = b.pick(20, 28, 48);
    let c = [4., 32.];
    b.group(|b| {
        let outer: Vec<Pt> = arc(c, 12., 0.02 * PI, 0.98 * PI, n / 2);
        let mut hood = outer.clone();
        hood.extend(arc(c, 10.4, 0.98 * PI, 0.02 * PI, n / 2));
        b.shell(&hood, n / 2, -30., 12.);
        let back = b.prism(Axis::Y, &ring(c, 9.6, n), -22., 16., BODY);
        b.disc(back, c, 6.8, Body, -0.16, Line::Fine);
        // Where its cable goes in.
        b.disc(back, [c[0], c[1] - 1.], 2.4, Port, 0., Line::Fine);
    });
    let bend = curve([4., 14., 2.], [4., 14., 16.], [4., 14., 19.], [4., 8., 22.4], b.pick(5, 8, 14));
    b.tube(&bend, 2., Metal);
}

fn turret(b: &mut Builder) {
    b.group(|b| {
        let n = b.pick(20, 28, 48);
        b.cylinder([0., 0., 0.], 19., 4., BODY);
        b.loft(Axis::Z, &ring([0., 0.], 19., n), &ring([0., 0.], 15., n), 4., 12., BODY);
        b.ball([0., 0., 17.], 13., BODY);
    });
}

fn tv(b: &mut Builder) {
    let stand = b.bevel([0., 0., 0.], [66., 18., 11.], 0.8, BODY);
    b.vents(stand.front, [6., 3.], [54., 4.], b.pick(4, 9, 12));
    let foot = [[25., 6., 11.], [30., 7., 12.4]];
    b.cube(foot[0], [16., 7., 1.4], Skin::Of(Metal));
    b.cube(foot[1], [6., 2.4, 3.], Skin::Of(Metal));
    let screen = b.cube([3., 7., 15.], [60., 3., 34.], BODY);
    // The plate it hangs by, and where its plugs are.
    b.panel(screen.front, [20., 9.], [20., 16.], Body, -0.2);
    b.vents(screen.front, [6., 27.], [48., 3.], b.pick(4, 10, 16));
    b.rect(screen.front, [44., 6.], [10., 5.], Port, 0.);
}
