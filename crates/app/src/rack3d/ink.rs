//! Turns flat shapes into the paths the window paints. Shapes of one colour
//! that follow each other become one path, which is what keeps a room full of
//! racks quick to draw.

use gpui_kit::{FillOptions, FillRule, Hsla, Path, PathBuilder, PathStyle, Pixels, Point, Window, point, px};

pub type P2 = (f32, f32);

/// A path stops growing here, so that one that is off screen in part is not
/// worked out in full.
const MOST_SHAPES: usize = 4000;

#[derive(Default)]
pub struct Ink {
    paths: Vec<(Path, Hsla)>,
    open: Option<(PathBuilder, Hsla)>,
    shapes: usize,
    origin: (f32, f32),
    size: (f32, f32),
    clipped: [Vec<P2>; 2],
}

fn builder() -> PathBuilder {
    PathBuilder::fill().with_style(PathStyle::Fill(FillOptions { fill_rule: FillRule::NonZero }))
}

impl Ink {
    pub fn new(origin: Point<Pixels>, size: (f32, f32)) -> Self {
        Self { origin: (origin.x.into(), origin.y.into()), size, ..Self::default() }
    }

    fn close(&mut self) {
        if let Some((open, colour)) = self.open.take()
            && let Ok(path) = open.build()
        {
            self.paths.push((path, colour));
        }
        self.shapes = 0;
    }

    fn open(&mut self, colour: Hsla) {
        if self.shapes >= MOST_SHAPES || self.open.as_ref().is_some_and(|(_, c)| *c != colour) {
            self.close();
        }
        if self.open.is_none() {
            self.open = Some((builder(), colour));
        }
        self.shapes += 1;
    }

    /// Fills a convex or gently curved shape. Shapes of one colour may overlap:
    /// they come out as one, even when the colour is see-through.
    pub fn fill(&mut self, colour: Hsla, points: &[P2]) {
        if points.len() < 3 || colour.a <= 0. {
            return;
        }
        let (mut low, mut high) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
        let mut area = 0.;
        let mut from = points[points.len() - 1];
        for &to in points {
            low = (low.0.min(to.0), low.1.min(to.1));
            high = (high.0.max(to.0), high.1.max(to.1));
            area += from.0 * to.1 - to.0 * from.1;
            from = to;
        }
        let (w, h) = self.size;
        let seen = high.0 > 0. && high.1 > 0. && low.0 < w && low.1 < h;
        // Not a number compares false, so it is not seen either.
        if !seen || !area.is_finite() {
            return;
        }
        // Far outside the window, shapes would only cost time.
        let near = |low: f32, high: f32, size: f32| low > -80. && high < size + 80.;
        if near(low.0, high.0, w) && near(low.1, high.1, h) {
            self.draw(colour, points, area > 0.);
        } else {
            let [mut a, mut b] = std::mem::take(&mut self.clipped);
            a.clear();
            a.extend_from_slice(points);
            for (across, limit, below) in
                [(true, -60., false), (true, w + 60., true), (false, -60., false), (false, h + 60., true)]
            {
                clip(&a, &mut b, across, limit, below);
                std::mem::swap(&mut a, &mut b);
            }
            if a.len() >= 3 {
                self.draw(colour, &a, area > 0.);
            }
            self.clipped = [a, b];
        }
    }

    /// Fills a shape with bent sides. Each step is where it goes to, and the point it bends
    /// towards on its way.
    pub fn bent(&mut self, colour: Hsla, steps: &[(P2, P2)]) {
        let Some(&(_, first)) = steps.last() else { return };
        let (w, h) = self.size;
        let inside = |p: P2| p.0 > -80. && p.1 > -80. && p.0 < w + 80. && p.1 < h + 80.;
        if !steps.iter().all(|(by, to)| inside(*by) && inside(*to)) {
            // The part outside the window is cut off, which straight sides are enough for.
            let mut from = first;
            let mut points = Vec::with_capacity(steps.len() * 4);
            for &(by, to) in steps {
                points.extend(stretches(from, by, to));
                from = to;
            }
            return self.fill(colour, &points);
        }
        let mut from = first;
        let mut area = 0.;
        for &(by, to) in steps {
            area += from.0 * by.1 - by.0 * from.1 + by.0 * to.1 - to.0 * by.1;
            from = to;
        }
        if !area.is_finite() || colour.a <= 0. {
            return;
        }
        self.open(colour);
        let origin = self.origin;
        let at = |p: P2| point(px(p.0 + origin.0), px(p.1 + origin.1));
        let Some((path, _)) = &mut self.open else { return };
        path.move_to(at(first));
        // Straight lines are quicker to paint, and half a pixel off nobody sees.
        let mut from = first;
        let mut go = |by: P2, to: P2| {
            if strays(from, by, to) < 2. {
                path.line_to(at(to))
            } else {
                path.curve_to(at(to), at(by))
            }
            from = to;
        };
        if area > 0. {
            steps.iter().for_each(|(by, to)| go(*by, *to));
        } else {
            for i in (0..steps.len()).rev() {
                go(steps[i].0, if i == 0 { first } else { steps[i - 1].1 });
            }
        }
        path.close();
    }

    fn draw(&mut self, colour: Hsla, points: &[P2], forward: bool) {
        self.open(colour);
        let origin = self.origin;
        let at = |p: P2| point(px(p.0 + origin.0), px(p.1 + origin.1));
        let Some((path, _)) = &mut self.open else { return };
        // All one way round, so that shapes that overlap do not cancel out.
        let mut each = |i: usize, p: P2| if i == 0 { path.move_to(at(p)) } else { path.line_to(at(p)) };
        if forward {
            points.iter().enumerate().for_each(|(i, p)| each(i, *p));
        } else {
            points.iter().rev().enumerate().for_each(|(i, p)| each(i, *p));
        }
        path.close();
    }

    /// A straight line of a given width.
    pub fn line(&mut self, colour: Hsla, a: P2, b: P2, width: f32) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let long = dx.hypot(dy);
        if long < 0.01 {
            return;
        }
        let (nx, ny) = (-dy / long * width / 2., dx / long * width / 2.);
        self.fill(
            colour,
            &[(a.0 + nx, a.1 + ny), (b.0 + nx, b.1 + ny), (b.0 - nx, b.1 - ny), (a.0 - nx, a.1 - ny)],
        );
    }

    /// The outline of a shape.
    pub fn outline(&mut self, colour: Hsla, points: &[P2], width: f32) {
        let Some(mut from) = points.last().copied() else { return };
        for &to in points {
            self.line(colour, from, to, width);
            from = to;
        }
    }

    /// Draws contours that may have holes, such as letters. They get a path of
    /// their own when the colour changes, like everything else.
    pub fn contours(&mut self, colour: Hsla, draw: impl FnOnce(&mut Contours)) {
        self.close();
        let mut contours = Contours { path: builder(), origin: self.origin, any: false };
        draw(&mut contours);
        if contours.any
            && let Ok(path) = contours.path.build()
        {
            self.paths.push((path, colour));
        }
    }

    /// Paints everything, in the order it was drawn.
    pub fn paint(mut self, window: &mut Window) {
        self.close();
        for (path, colour) in self.paths {
            window.paint_path(path, colour);
        }
    }
}

pub struct Contours {
    path: PathBuilder,
    origin: P2,
    any: bool,
}

impl Contours {
    fn at(&self, p: P2) -> Point<Pixels> {
        point(px(p.0 + self.origin.0), px(p.1 + self.origin.1))
    }
    pub fn start(&mut self, p: P2) {
        self.any = true;
        self.path.move_to(self.at(p));
    }
    pub fn line(&mut self, p: P2) {
        self.path.line_to(self.at(p));
    }
    pub fn curve(&mut self, by: P2, to: P2) {
        self.path.curve_to(self.at(to), self.at(by));
    }
    pub fn close(&mut self) {
        self.path.close();
    }
}

/// A point of a bend.
pub fn along(from: P2, by: P2, to: P2, t: f32) -> P2 {
    let mix = |a: P2, b: P2| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    mix(mix(from, by), mix(by, to))
}

/// Four times as far as a bend is from a straight line.
fn strays(from: P2, by: P2, to: P2) -> f32 {
    (from.0 - 2. * by.0 + to.0).hypot(from.1 - 2. * by.1 + to.1)
}

/// The ends of as many straight stretches as it takes to look like the bend.
pub fn stretches(from: P2, by: P2, to: P2) -> impl Iterator<Item = P2> {
    let count = (strays(from, by, to) * 2.).sqrt().ceil().clamp(1., 32.) as usize;
    (1..=count).map(move |i| along(from, by, to, i as f32 / count as f32))
}

/// Keeps the part of a shape on one side of an upright or level line.
fn clip(from: &[P2], out: &mut Vec<P2>, across: bool, limit: f32, below: bool) {
    out.clear();
    let on = |p: P2| if across { p.0 } else { p.1 };
    let inside = |p: P2| (on(p) < limit) == below;
    let Some(mut a) = from.last().copied() else { return };
    for &b in from {
        if inside(a) != inside(b) {
            let t = (limit - on(a)) / (on(b) - on(a));
            out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
        }
        if inside(b) {
            out.push(b);
        }
        a = b;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_of_one_colour_are_one_path() {
        let (red, blue) = (gpui_kit::red(), gpui_kit::blue());
        let mut ink = Ink::new(point(px(0.), px(0.)), (100., 100.));
        let square = |x: f32| [(x, 0.), (x + 10., 0.), (x + 10., 10.), (x, 10.)];
        for (colour, x) in [(red, 0.), (red, 20.), (blue, 40.), (red, 60.), (red, 5000.)] {
            ink.fill(colour, &square(x));
        }
        ink.fill(red, &[(f32::NAN, 0.), (1., 1.), (2., 0.)]);
        ink.close();
        assert_eq!(ink.paths.iter().map(|p| p.1).collect::<Vec<_>>(), [red, blue, red]);
    }

    #[test]
    fn huge_shapes_are_cut_to_the_window() {
        let mut out = Vec::new();
        clip(&[(-1e7, 0.), (1e7, 0.), (0., 1e7)], &mut out, true, 160., true);
        assert!(out.len() >= 3 && out.iter().all(|p| p.0 <= 160.));
    }
}
