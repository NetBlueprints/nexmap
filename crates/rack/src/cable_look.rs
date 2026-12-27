//! How each kind of cable looks, so that kinds are told apart by their form in the row, in
//! the round, in print and without colour. The colour is the cable's own.

use nexmap_engine::fit::cable::Family;
use nexmap_model::Point;

/// A line drawn along a cable, over its body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stripe {
    /// Where it lies across the cable: -1 is one edge, 0 the middle and 1 the other edge.
    pub aside: f64,
    /// How much of the cable's width it takes.
    pub share: f64,
    /// Lighter than the body, or darker.
    pub light: bool,
    /// In dashes, by the cable's width: long and gap.
    pub dash: Option<(f64, f64)>,
}

const fn line(aside: f64, share: f64, light: bool) -> Stripe {
    Stripe { aside, share, light, dash: None }
}

/// The plug at the end of a cable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plug {
    /// Nothing is known, so a plain end.
    Plain,
    /// A clear plug with a latch, for a jack.
    Latch,
    /// Two small plugs side by side.
    Twin,
    /// A long metal end.
    Metal,
    /// A wide, flat metal end.
    Flat,
    /// A block, with room for the letter of the feed.
    Block,
    Round,
}

/// What one kind of cable looks like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Form {
    /// Its width, where a patch cable is 1.
    pub width: f64,
    pub stripes: &'static [Stripe],
    pub plug: Plug,
}

const PLAIN: Form = Form { width: 1., stripes: &[], plug: Plug::Plain };

// Wide and flat, or thin and double: each kind by how the real one looks.
const FIBRE: Form = Form { width: 0.72, stripes: &[line(0., 0.34, false)], plug: Plug::Twin };
const DAC: Form = Form { width: 1.4, stripes: &[line(0., 0.24, true)], plug: Plug::Metal };
const AOC: Form = Form { width: 0.8, stripes: &[line(0., 0.34, false)], plug: Plug::Metal };
const BREAKOUT: Form =
    Form { width: 1.5, stripes: &[line(-0.36, 0.14, false), line(0.36, 0.14, false)], plug: Plug::Metal };
const STACKING: Form =
    Form { width: 2.4, stripes: &[line(-0.6, 0.12, true), line(0.6, 0.12, true)], plug: Plug::Flat };
const CONSOLE: Form = Form {
    width: 1.3,
    stripes: &[Stripe { dash: Some((2.2, 2.2)), ..line(0., 0.5, false) }],
    plug: Plug::Latch,
};
const COAX: Form = Form { width: 1.35, stripes: &[line(0., 0.46, true)], plug: Plug::Round };
const PHONE: Form =
    Form { width: 0.8, stripes: &[Stripe { dash: Some((1., 2.)), ..line(0., 1., true) }], plug: Plug::Latch };

/// The look of a family of cables.
pub fn form(family: Family) -> Form {
    match family {
        Family::Copper => Form { plug: Plug::Latch, ..PLAIN },
        Family::Fibre => FIBRE,
        Family::Dac => DAC,
        Family::Aoc => AOC,
        Family::Breakout => BREAKOUT,
        Family::Stacking => STACKING,
        Family::Power => Form { width: 1.9, plug: Plug::Block, ..PLAIN },
        Family::Console => CONSOLE,
        Family::Coax => COAX,
        Family::Usb => Form { width: 0.85, plug: Plug::Metal, ..PLAIN },
        Family::Phone => PHONE,
        Family::Unknown => PLAIN,
    }
}

/// A line beside a run of straight stretches, moved across its own way by so much. Corners
/// stay corners.
pub fn beside(points: &[Point], by: f64) -> Vec<Point> {
    if by == 0. || points.len() < 2 {
        return points.to_vec();
    }
    let normal = |a: Point, b: Point| {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let long = dx.hypot(dy);
        (long > 1e-9).then_some((-dy / long, dx / long))
    };
    let mut last = (0., 0.);
    (0..points.len())
        .map(|i| {
            let before = i.checked_sub(1).and_then(|j| normal(points[j], points[i]));
            let after = points.get(i + 1).and_then(|next| normal(points[i], *next));
            let (a, b) = (before.or(after).unwrap_or(last), after.or(before).unwrap_or(last));
            last = b;
            // Where the two moved lines meet. Lines that go straight on, or turn back, have
            // no such point, and the first of them does.
            let bend = 1. + a.0 * b.0 + a.1 * b.1;
            let (x, y) = if bend > 0.2 { ((a.0 + b.0) / bend, (a.1 + b.1) / bend) } else { a };
            Point { x: points[i].x + x * by, y: points[i].y + y * by }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without colour, no two kinds look the same.
    #[test]
    fn every_kind_has_a_form_of_its_own() {
        let forms: Vec<Form> = Family::ALL.iter().map(|f| form(*f)).collect();
        for (i, a) in forms.iter().enumerate() {
            for (j, b) in forms.iter().enumerate().skip(i + 1) {
                assert_ne!(a, b, "{:?} and {:?}", Family::ALL[i], Family::ALL[j]);
            }
            assert!(a.stripes.iter().all(|s| s.aside.abs() + s.share / 2. <= 1.));
        }
        let mut signs: Vec<&str> = Family::ALL.iter().map(|f| f.sign()).collect();
        signs.sort_unstable();
        signs.dedup();
        assert_eq!(signs.len(), Family::ALL.len());
    }

    #[test]
    fn a_line_beside_another_keeps_its_distance_and_its_corners() {
        let at = |x: f64, y: f64| Point { x, y };
        let run = [at(0., 0.), at(10., 0.), at(10., 10.)];
        assert_eq!(beside(&run, 1.), [at(0., 1.), at(9., 1.), at(9., 10.)]);
        assert_eq!(beside(&run, 0.), run);
        // The same place twice, and a way that turns back.
        for odd in [vec![at(1., 1.); 3], vec![at(0., 0.), at(5., 0.), at(0., 0.)], vec![]] {
            assert!(beside(&odd, 2.).iter().all(|p| p.x.is_finite() && p.y.is_finite()));
        }
    }
}
