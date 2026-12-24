use nexmap_model::{Point, Rect};

pub const MIN_SCALE: f64 = 0.05;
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

    /// Zooms by `factor`, keeping what is under `at` (on screen) in place.
    pub fn zoom(&mut self, factor: f64, at: Point) {
        if !factor.is_finite() || factor <= 0. {
            return;
        }
        let anchor = self.to_scene(at);
        self.scale = (self.scale * factor).clamp(MIN_SCALE, MAX_SCALE);
        self.offset = Point { x: at.x - anchor.x * self.scale, y: at.y - anchor.y * self.scale };
    }

    /// Centres `content` in a window of the given size, with room around it.
    pub fn fit(content: Rect, width: f64, height: f64) -> Self {
        // A small window cannot spare as much.
        let margin = |window: f64| (window * 0.12).clamp(16., 72.);
        let room = |window: f64, content: f64| (window - 2. * margin(window)).max(40.) / content.max(1.);
        let scale =
            room(width, content.width).min(room(height, content.height)).clamp(MIN_SCALE, MAX_FIT_SCALE);
        let centre = content.center();
        Self { scale, offset: Point { x: width / 2. - centre.x * scale, y: height / 2. - centre.y * scale } }
    }

    /// Shows an area as large as it goes, with no room around it.
    pub fn fill(area: Rect, (width, height): (f64, f64)) -> Self {
        let scale = (width / area.width.max(1.)).min(height / area.height.max(1.));
        let scale = scale.clamp(MIN_SCALE, MAX_SCALE);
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
            view.zoom(factor, at);
            assert!(close(view.to_scene(at), before), "factor {factor}");
            assert!((MIN_SCALE..=MAX_SCALE).contains(&view.scale));
        }
    }

    #[test]
    fn bad_zoom_factors_are_ignored() {
        let mut view = Viewport::default();
        for factor in [0., -1., f64::NAN, f64::INFINITY] {
            view.zoom(factor, Point::default());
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
        // An empty design, or a window mid-resize, must still give a usable view.
        assert!(Viewport::fit(Rect::default(), 0., 0.).scale.is_finite());
    }
}
