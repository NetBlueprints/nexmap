use nexmap_model::{Point, Rect};

/// The furthest out, unless a design only fits from further away.
pub const MIN_SCALE: f64 = 0.05;
/// Enough for the largest design a file may hold.
const LEAST: f64 = 1e-6;
pub const MAX_SCALE: f64 = 8.;
/// Fitting a tiny design should not blow it up to fill the window.
const MAX_FIT_SCALE: f64 = 1.5;

/// Maps the drawing onto the screen: `screen = scene * scale + offset`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub offset: Point,
    pub scale: f64,
}

impl Default for Viewport {
    fn default() -> Self {
        Self { offset: Point::default(), scale: 1. }
    }
}

impl Viewport {
    pub fn to_screen(self, p: Point) -> Point {
        Point { x: p.x * self.scale + self.offset.x, y: p.y * self.scale + self.offset.y }
    }

    pub fn to_scene(self, p: Point) -> Point {
        Point { x: (p.x - self.offset.x) / self.scale, y: (p.y - self.offset.y) / self.scale }
    }

    pub fn pan(&mut self, dx: f64, dy: f64) {
        self.offset.x += dx;
        self.offset.y += dy;
    }

    /// Zooms by `factor`, keeping what is under `at` (on screen) in place. `least` is how
    /// far out it goes.
    pub fn zoom(&mut self, factor: f64, at: Point, least: f64) {
        if !factor.is_finite() || factor <= 0. {
            return;
        }
        let anchor = self.to_scene(at);
        // The window may have grown since. That is no reason to jump.
        let least = least.min(self.scale).max(LEAST);
        self.scale = (self.scale * factor).clamp(least, MAX_SCALE);
        self.offset = Point { x: at.x - anchor.x * self.scale, y: at.y - anchor.y * self.scale };
    }

    /// Centres `content` in a window of the given size, with room around it.
    pub fn fit(content: Rect, width: f64, height: f64) -> Self {
        // A small window cannot spare as much.
        let margin = |window: f64| (window * 0.12).clamp(16., 72.);
        let room = |window: f64, content: f64| (window - 2. * margin(window)).max(40.) / content.max(1.);
        let scale = room(width, content.width).min(room(height, content.height)).clamp(LEAST, MAX_FIT_SCALE);
        let centre = content.center();
        Self { scale, offset: Point { x: width / 2. - centre.x * scale, y: height / 2. - centre.y * scale } }
    }

    /// Shows an area as large as it goes, with no room around it.
    pub fn fill(area: Rect, (width, height): (f64, f64)) -> Self {
        let scale = (width / area.width.max(1.)).min(height / area.height.max(1.));
        let scale = scale.clamp(LEAST, MAX_SCALE);
        let c = area.center();
        Self { scale, offset: Point { x: width / 2. - c.x * scale, y: height / 2. - c.y * scale } }
    }

    /// The part of the drawing a window of the given size shows.
    pub fn visible(self, width: f64, height: f64) -> Rect {
        let corner = self.to_scene(Point::default());
        Rect { x: corner.x, y: corner.y, width: width / self.scale, height: height / self.scale }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Point, b: Point) -> bool {
        (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer() {
        let mut view = Viewport { offset: Point { x: 30., y: -12. }, scale: 0.8 };
        let at = Point { x: 400., y: 250. };
        let before = view.to_scene(at);
        for factor in [1.3, 0.2, 9., 0.001, 1000.] {
            view.zoom(factor, at, MIN_SCALE);
            assert!(close(view.to_scene(at), before), "factor {factor}");
            assert!((MIN_SCALE..=MAX_SCALE).contains(&view.scale));
        }
    }

    #[test]
    fn bad_zoom_factors_are_ignored() {
        let mut view = Viewport::default();
        for factor in [0., -1., f64::NAN, f64::INFINITY] {
            view.zoom(factor, Point::default(), MIN_SCALE);
        }
        assert_eq!(view, Viewport::default());
    }

    #[test]
    fn fitting_shows_everything_centred() {
        let content = Rect { x: -500., y: 200., width: 4000., height: 900. };
        let view = Viewport::fit(content, 1200., 800.);
        assert!(close(view.to_screen(content.center()), Point { x: 600., y: 400. }));
        let seen = view.visible(1200., 800.);
        assert!(seen.contains(Point { x: -500., y: 200. }) && seen.contains(Point { x: 3500., y: 1100. }));
        // However large it is.
        let far = nexmap_model::MAX_COORD;
        let world = Rect { x: -far, y: -far, width: 2. * far, height: 2. * far };
        let mut view = Viewport::fit(world, 880., 600.);
        let seen = view.visible(880., 600.);
        assert!(seen.contains(Point { x: -far, y: -far }) && seen.contains(Point { x: far, y: far }));
        let fitted = view.scale;
        view.zoom(4., Point::default(), fitted);
        view.zoom(0.001, Point::default(), fitted);
        assert_eq!(view.scale, fitted, "and it can be zoomed back to");
        // An empty design, or a window mid-resize, must still give a usable view.
        assert!(Viewport::fit(Rect::default(), 0., 0.).scale.is_finite());
    }
}
