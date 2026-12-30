//! The geometry of outlines.

use nexmap_model::{Point, Rect, RoomOutline};

use crate::away;

/// Corners of one outline at most.
pub const MOST_CORNERS: usize = 500;

/// Why corners do not make a room.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Fault {
    #[error("A room has at least three corners.")]
    TooFew,
    #[error("A room has at most {MOST_CORNERS} corners. Draw it in several parts.")]
    TooMany,
    #[error("Two corners next to each other are in the same place.")]
    SamePlace,
    #[error("This wall would cross or touch another wall of the same room.")]
    Crosses,
    #[error("There is no room inside these walls.")]
    Flat,
}

fn cross(o: Point, a: Point, b: Point) -> f64 {
    (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x)
}

/// Which side of the line `a b` a point is on: -1, 0 when it is as good as on it, or 1.
fn side(a: Point, b: Point, p: Point) -> i8 {
    let long = away(a, b);
    // A billionth of the sizes that are at play.
    let near = 1e-9 * long * (long + away(a, p));
    match cross(a, b, p) {
        c if c.abs() <= near => 0,
        c if c > 0. => 1,
        _ => -1,
    }
}

/// Whether two walls have a point in common.
pub fn meet((a, b): (Point, Point), (c, d): (Point, Point)) -> bool {
    let apart = |a: f64, b: f64, c: f64, d: f64| a.max(b) < c.min(d) || c.max(d) < a.min(b);
    if apart(a.x, b.x, c.x, d.x) || apart(a.y, b.y, c.y, d.y) {
        return false;
    }
    side(a, b, c) * side(a, b, d) <= 0 && side(c, d, a) * side(c, d, b) <= 0
}

/// Whether the wall from `b` to `c` goes back over the one from `a` to `b`.
fn folds(a: Point, b: Point, c: Point) -> bool {
    side(a, b, c) == 0 && (b.x - a.x) * (c.x - b.x) + (b.y - a.y) * (c.y - b.y) < 0.
}

/// What is wrong with walls that go from corner to corner, and back to the first when `closed`.
fn walls(corners: &[Point], closed: bool) -> Option<Fault> {
    let n = corners.len();
    if n > MOST_CORNERS {
        return Some(Fault::TooMany);
    }
    let count = if closed { n } else { n.saturating_sub(1) };
    let wall = |i: usize| (corners[i], corners[(i + 1) % n]);
    if (0..count).any(|i| wall(i).0 == wall(i).1) {
        return Some(Fault::SamePlace);
    }
    for i in 0..count {
        for j in i + 1..count {
            let next = j == i + 1;
            let round = closed && i == 0 && j == count - 1;
            let wrong = match (next, round) {
                (true, _) => folds(wall(i).0, wall(i).1, wall(j).1),
                (_, true) => folds(wall(j).0, wall(j).1, wall(i).1),
                _ => meet(wall(i), wall(j)),
            };
            if wrong {
                return Some(Fault::Crosses);
            }
        }
    }
    None
}

/// What is wrong with the corners of a room, if anything.
pub fn fault(corners: &[Point]) -> Option<Fault> {
    if corners.len() < 3 {
        return Some(Fault::TooFew);
    }
    walls(corners, true).or_else(|| {
        let long = corners.iter().map(|c| away(*c, corners[0])).fold(0., f64::max);
        let area = RoomOutline::new(Default::default(), None, corners.to_vec()).area();
        (area <= long * long * 1e-9).then_some(Fault::Flat)
    })
}

/// The same while it is still being drawn, before it goes back to its first corner.
pub fn fault_of_draft(corners: &[Point]) -> Option<Fault> {
    walls(corners, false)
}

/// The point of a wall that is nearest, and how far along it is, from 0 to 1.
pub fn nearest((a, b): (Point, Point), p: Point) -> (Point, f64) {
    let (x, y) = (b.x - a.x, b.y - a.y);
    let long = x * x + y * y;
    let along = if long > 0. { (((p.x - a.x) * x + (p.y - a.y) * y) / long).clamp(0., 1.) } else { 0. };
    (Point { x: a.x + x * along, y: a.y + y * along }, along)
}

/// Whether a rectangle is inside the walls altogether.
pub fn holds(outline: &RoomOutline, own: Rect) -> bool {
    let (right, bottom) = (own.x + own.width, own.y + own.height);
    let corner = |x, y| Point { x, y };
    let all = [corner(own.x, own.y), corner(right, own.y), corner(right, bottom), corner(own.x, bottom)];
    all.iter().all(|c| outline.contains(*c)) && !outline.sides().any(|wall| passes(wall, own))
}

/// Whether a wall goes through the inside of a rectangle, and not only along its side.
fn passes((a, b): (Point, Point), own: Rect) -> bool {
    let (mut from, mut to) = (0f64, 1f64);
    let axes = [(a.x, b.x - a.x, own.x, own.x + own.width), (a.y, b.y - a.y, own.y, own.y + own.height)];
    for (start, by, low, high) in axes {
        if by == 0. {
            if start <= low || start >= high {
                return false;
            }
        } else {
            let (t1, t2) = ((low - start) / by, (high - start) / by);
            from = from.max(t1.min(t2));
            to = to.min(t1.max(t2));
        }
    }
    to - from > 1e-9
}

/// A point well inside a room, for its name: the middle of it, or of its widest part at that
/// height when the middle is outside, as in a room round a corner.
pub fn middle(outline: &RoomOutline) -> Point {
    let Some(bounds) = outline.bounds() else { return Point::default() };
    let from = bounds.center();
    let (mut x, mut y, mut twice) = (0., 0., 0.);
    for (a, b) in outline.sides() {
        let part = cross(from, a, b);
        twice += part;
        x += part * (a.x + b.x - 2. * from.x);
        y += part * (a.y + b.y - 2. * from.y);
    }
    let centre = Point { x: from.x + x / (3. * twice), y: from.y + y / (3. * twice) };
    if centre.x.is_finite() && centre.y.is_finite() && outline.contains(centre) {
        return centre;
    }
    let mut best: Option<(f64, Point)> = None;
    for step in 1..16 {
        let y = bounds.y + bounds.height * f64::from(step) / 16.;
        let mut cuts: Vec<f64> = outline
            .sides()
            .filter(|(a, b)| (a.y > y) != (b.y > y))
            .map(|(a, b)| a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y))
            .collect();
        cuts.sort_by(f64::total_cmp);
        for pair in cuts.as_chunks::<2>().0 {
            let wide = pair[1] - pair[0];
            if best.as_ref().is_none_or(|(most, _)| wide > *most) {
                best = Some((wide, Point { x: (pair[0] + pair[1]) / 2., y }));
            }
        }
    }
    best.map_or(from, |(_, p)| p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points(all: &[(f64, f64)]) -> Vec<Point> {
        all.iter().map(|(x, y)| Point { x: *x, y: *y }).collect()
    }

    fn room(all: &[(f64, f64)]) -> RoomOutline {
        RoomOutline::new(Default::default(), None, points(all))
    }

    #[test]
    fn walls_that_cross_touch_or_fold_are_no_room() {
        let what = |all: &[(f64, f64)]| fault(&points(all));
        assert_eq!(what(&[(0., 0.), (9., 0.), (9., 9.), (0., 9.)]), None);
        assert_eq!(what(&[(0., 0.), (9., 0.)]), Some(Fault::TooFew));
        assert_eq!(what(&[(0., 0.), (9., 9.), (9., 0.), (0., 9.)]), Some(Fault::Crosses), "a bow tie");
        assert_eq!(what(&[(0., 0.), (9., 0.), (9., 0.), (0., 9.)]), Some(Fault::SamePlace));
        assert_eq!(what(&[(0., 0.), (9., 0.), (4., 0.), (4., 9.)]), Some(Fault::Crosses), "back over itself");
        assert_eq!(
            what(&[(0., 0.), (9., 0.), (9., 9.), (4., 0.), (0., 9.)]),
            Some(Fault::Crosses),
            "touches a wall"
        );
        assert_eq!(
            what(&[(0., 0.), (4., 0.), (9., 0.)]),
            Some(Fault::Crosses),
            "the way back lies on the way there"
        );
        // A corner in the middle of a straight wall is fine.
        assert_eq!(what(&[(0., 0.), (4., 0.), (9., 0.), (9., 9.), (0., 9.)]), None);
        let many = |n: usize| -> Vec<Point> {
            let at = |i: usize| (i as f64 / n as f64 * std::f64::consts::TAU).sin_cos();
            (0..n).map(at).map(|(y, x)| Point { x: x * 1e3, y: y * 1e3 }).collect()
        };
        assert_eq!(
            (fault(&many(MOST_CORNERS)), fault(&many(MOST_CORNERS + 1))),
            (None, Some(Fault::TooMany))
        );
        // Far out, where numbers are coarse, it is the same.
        let far: Vec<Point> = points(&[(0., 0.), (9., 0.), (9., 9.), (0., 9.)])
            .into_iter()
            .map(|p| Point { x: p.x + 9.9e6, y: p.y - 9.9e6 })
            .collect();
        assert_eq!(fault(&far), None);
    }

    #[test]
    fn a_draft_may_be_open_but_not_cross_itself() {
        assert_eq!(fault_of_draft(&points(&[(0., 0.)])), None);
        assert_eq!(fault_of_draft(&[]), None);
        assert_eq!(fault_of_draft(&points(&[(0., 0.), (9., 0.), (9., 9.), (4., 9.)])), None);
        assert_eq!(fault_of_draft(&points(&[(0., 0.), (9., 0.), (9., 9.), (4., -9.)])), Some(Fault::Crosses));
    }

    #[test]
    fn the_name_of_a_room_is_inside_it() {
        assert_eq!(middle(&room(&[(0., 0.), (8., 0.), (8., 4.), (0., 4.)])), Point { x: 4., y: 2. });
        // Rooms round corners, whose middle is in another room.
        for shape in [
            &[(0., 0.), (90., 0.), (90., 90.), (80., 90.), (80., 10.), (0., 10.)][..],
            &[(0., 0.), (90., 0.), (90., 90.), (0., 90.), (0., 80.), (80., 80.), (80., 10.), (0., 10.)],
        ] {
            let room = room(shape);
            assert!(room.contains(middle(&room)), "{:?}", middle(&room));
        }
    }

    #[test]
    fn a_box_is_inside_only_when_no_wall_goes_through_it() {
        let box_at = |x, y, w, h| Rect { x, y, width: w, height: h };
        let notch = room(&[(0., 0.), (40., 0.), (40., 30.), (22., 30.), (20., 5.), (18., 30.), (0., 30.)]);
        assert!(holds(&notch, box_at(0., 0., 10., 10.)), "along the walls");
        assert!(!holds(&notch, box_at(5., 6., 30., 10.)), "its corners are all inside");
        assert!(!holds(&notch, box_at(35., 5., 10., 10.)));
    }
}
