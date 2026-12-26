//! Draws the opening scene onto a canvas.

use gpui_kit::{
    Background, Bounds, BoxShadow, Hsla, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, Point,
    StrokeOptions, Window, fill, linear_color_stop, linear_gradient, point, px, rgb, size,
};

use super::scene::{Camera, Network, Point2, Point3, beat, ease_in_out, ease_out, ramp, slice};

const SPARK: u32 = 0x4d8dff;

fn ink(alpha: f32) -> Hsla {
    Hsla::from(rgb(0xffffff)).opacity(alpha.clamp(0., 1.))
}

fn spark(alpha: f32) -> Hsla {
    Hsla::from(rgb(SPARK)).opacity(alpha.clamp(0., 1.))
}

/// What to draw this frame.
#[derive(Clone, Copy)]
pub struct Frame {
    /// Seconds since the spark woke. Before that, below zero.
    pub t: f32,
    /// 0 while the mark holds the centre, 1 once it has made room for a question.
    pub aside: f32,
    /// How much of the traffic there still is, 0 to 1. Without any, nothing moves.
    pub traffic: f32,
}

struct Brush<'a> {
    origin: Point<Pixels>,
    window: &'a mut Window,
}

impl Brush<'_> {
    fn at(&self, p: Point2) -> Point<Pixels> {
        point(self.origin.x + px(p.x), self.origin.y + px(p.y))
    }

    fn line(&mut self, points: &[Point2], width: f32, colour: impl Into<Background>) {
        self.lines(&[points], width, colour);
    }

    /// Lines of one colour, as a single path. Each path costs far more than what is in it,
    /// most of all when the processor draws.
    fn lines(&mut self, lines: &[&[Point2]], width: f32, colour: impl Into<Background>) {
        let style = StrokeOptions {
            line_width: width,
            line_join: LineJoin::Round,
            line_cap: LineCap::Round,
            ..Default::default()
        };
        let mut path = PathBuilder::stroke(px(width)).with_style(PathStyle::Stroke(style));
        let mut any = false;
        for (first, rest) in lines.iter().filter_map(|line| line.split_first()) {
            if !rest.is_empty() {
                any = true;
                path.move_to(self.at(*first));
                for p in rest {
                    path.line_to(self.at(*p));
                }
            }
        }
        if any && let Ok(path) = path.build() {
            self.window.paint_path(path, colour);
        }
    }

    /// White lines, each as strong as it says, in as few paths as the eye allows.
    fn shades(&mut self, lines: &[(Vec<Point2>, f32)], width: f32) {
        const SHADES: f32 = 10.;
        let most = lines.iter().fold(0f32, |most, (_, alpha)| most.max(*alpha));
        if most < 0.004 {
            return;
        }
        for shade in 1..=SHADES as usize {
            let same = |alpha: f32| (alpha / most * SHADES).round() as usize == shade;
            let of: Vec<&[Point2]> =
                lines.iter().filter(|(_, alpha)| same(*alpha)).map(|(line, _)| line.as_slice()).collect();
            self.lines(&of, width, ink(most * shade as f32 / SHADES));
        }
    }

    fn dot(&mut self, at: Point2, radius: f32, colour: Hsla) {
        let bounds = self.square(at, radius);
        self.window.paint_quad(fill(bounds, colour).corner_radii(px(radius)));
    }

    fn ring(&mut self, at: Point2, radius: f32, width: f32, colour: Hsla) {
        let bounds = self.square(at, radius);
        self.window.paint_quad(
            fill(bounds, Hsla::transparent_black())
                .corner_radii(px(radius))
                .border_widths(px(width))
                .border_color(colour),
        );
    }

    fn glow(&mut self, at: Point2, half: Point2, blur: f32, colour: Hsla) {
        let bounds = Bounds {
            origin: self.at(Point2 { x: at.x - half.x, y: at.y - half.y }),
            size: size(px(half.x * 2.), px(half.y * 2.)),
        };
        let shadow = BoxShadow {
            color: colour,
            offset: point(px(0.), px(0.)),
            blur_radius: px(blur),
            spread_radius: px(0.),
            inset: false,
        };
        let radius = px(half.x.min(half.y));
        self.window.paint_drop_shadows(bounds, gpui_kit::Corners::all(radius), &[shadow]);
    }

    fn square(&self, at: Point2, radius: f32) -> Bounds<Pixels> {
        Bounds {
            origin: self.at(Point2 { x: at.x - radius, y: at.y - radius }),
            size: size(px(radius * 2.), px(radius * 2.)),
        }
    }
}

pub fn paint(network: &Network, frame: Frame, bounds: Bounds<Pixels>, window: &mut Window) {
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    window.paint_quad(fill(bounds, rgb(0x050505)));
    let mut brush = Brush { origin: bounds.origin, window };
    let centre = Point2 { x: width / 2., y: height / 2. };

    let t = frame.t;
    if t < 0. {
        return dawn(&mut brush, centre, 1. + t / beat::WAKE);
    }

    let camera = Camera::at(t, width, height);
    horizon(&mut brush, &camera, t, bounds);
    floor(&mut brush, &camera, t);
    traces(&mut brush, network, &camera, t, frame.traffic * (1. - 0.3 * frame.aside));
    flash(&mut brush, centre, t, width);
    nodes(&mut brush, network, &camera, t, &mark_points(width, height, frame.aside));
    mark(&mut brush, t, width, height, frame.aside);
}

/// The spark by itself, before it wakes. `t` goes from 0 to 1.
fn dawn(brush: &mut Brush, centre: Point2, t: f32) {
    let arrive = ease_out(t.clamp(0., 1.));
    brush.glow(centre, Point2 { x: 14., y: 14. }, 46., spark(arrive * 0.5));
    brush.dot(centre, arrive * 6., spark(arrive));
    brush.dot(centre, arrive * 2.4, ink(arrive * 0.95));
}

/// The burst as the spark lets go.
fn flash(brush: &mut Brush, centre: Point2, t: f32, width: f32) {
    let out = ease_out(ramp(t, 0., 1.3));
    if out < 1. {
        brush.ring(centre, 34. + out * width * 0.42, 1.5, ink(0.5 * (1. - out)));
        brush.ring(centre, 20. + out * width * 0.24, 1., spark(0.8 * (1. - out)));
        brush.glow(centre, Point2 { x: 40., y: 40. }, 120., spark(0.7 * (1. - out)));
    }
}

fn horizon(brush: &mut Brush, camera: &Camera, t: f32, bounds: Bounds<Pixels>) {
    let rise = ease_in_out(ramp(t, 0.8, 2.6));
    if rise <= 0. {
        return;
    }
    let y = camera.height * 0.34;
    brush.glow(
        Point2 { x: camera.width / 2., y },
        Point2 { x: camera.width * 0.26, y: 18. },
        150.,
        ink(0.07 * rise),
    );
    // The floor fades into the dark towards the bottom of the window.
    let shade = Bounds {
        origin: point(bounds.origin.x, bounds.origin.y + bounds.size.height * 0.75),
        size: size(bounds.size.width, bounds.size.height * 0.25),
    };
    let dark = Hsla::from(rgb(0x050505));
    brush.window.paint_quad(fill(
        shade,
        linear_gradient(
            180.,
            linear_color_stop(dark.opacity(0.), 0.),
            linear_color_stop(dark.opacity(0.6 * rise), 1.),
        ),
    ));
}

fn floor(brush: &mut Brush, camera: &Camera, t: f32) {
    const REACH: i32 = 24;
    let spread = ease_out(ramp(t, 0., 2.6)) * REACH as f32;
    let strength = 0.115 * ramp(t, 0., 1.);
    if spread < 0.5 {
        return;
    }
    let mut lines = Vec::new();
    for i in -REACH..=REACH {
        let offset = i as f32;
        if offset.abs() > spread {
            continue;
        }
        for along_x in [true, false] {
            // Drawn in short pieces, so each can fade with distance.
            for piece in (-REACH..REACH).step_by(3) {
                let (from, to) = (piece as f32, (piece + 3) as f32);
                if from.abs().max(to.abs()) > spread {
                    continue;
                }
                let make = |along: f32| {
                    if along_x {
                        Point3 { x: along, y: 0., z: offset }
                    } else {
                        Point3 { x: offset, y: 0., z: along }
                    }
                };
                let middle = make((from + to) / 2.);
                let far = 1. - (middle.x.hypot(middle.z) / REACH as f32).min(1.);
                if let (Some((a, _)), Some((b, _))) = (camera.project(make(from)), camera.project(make(to))) {
                    lines.push((vec![a, b], strength * far * far.sqrt()));
                }
            }
        }
    }
    brush.shades(&lines, 1.);
}

fn traces(brush: &mut Brush, network: &Network, camera: &Camera, t: f32, traffic: f32) {
    let project = |points: &[Point3]| -> Vec<Point2> {
        points.iter().filter_map(|p| camera.project(*p)).map(|(p, _)| p).collect()
    };
    let leaving = 1. - 0.72 * ease_in_out(ramp(t, beat::GATHER, beat::GATHERED));
    let mut lines = Vec::new();
    let mut runs = Vec::new();
    for (i, trace) in network.traces.iter().enumerate() {
        let progress = ramp(t, trace.starts_at, trace.ends_at);
        if progress <= 0. {
            continue;
        }
        let head = ease_in_out(progress);
        let settled = 1. - 0.62 * ramp(t, trace.ends_at, trace.ends_at + 0.9);
        let line = project(&slice(&trace.path, 0., head));
        if head < 1. {
            brush.line(&project(&slice(&trace.path, head - 0.45, head)), 2.5, spark(0.95));
            if let Some(tip) = line.last() {
                brush.glow(*tip, Point2 { x: 3., y: 3. }, 14., spark(0.8));
                brush.dot(*tip, 2.4, ink(1.));
            }
        } else if i % 3 == 0 && traffic > 0. {
            // Traffic, once the line is up.
            let phase = ((t - trace.ends_at) * 0.42 + i as f32 * 0.37).fract();
            runs.push(project(&slice(&trace.path, phase - 0.16, phase)));
        }
        lines.push((line, 0.62 * settled * leaving));
    }
    brush.shades(&lines, 1.5);
    let runs: Vec<&[Point2]> = runs.iter().map(Vec::as_slice).collect();
    brush.lines(&runs, 2., spark(0.75 * leaving * traffic));
}

fn nodes(brush: &mut Brush, network: &Network, camera: &Camera, t: f32, mark: &[Point2; 4]) {
    for (i, node) in network.nodes.iter().enumerate() {
        let since = t - node.lit_at;
        if since < 0. {
            continue;
        }
        let rise = ease_out(ramp(since, 0., 0.7));
        let lifted = Point3 { y: node.at.y * rise, ..node.at };
        let (Some((ground, depth)), Some((home, _))) =
            (camera.project(Point3 { y: 0., ..node.at }), camera.project(lifted))
        else {
            continue;
        };
        // Half the nodes become the mark; the rest stay as the city below.
        let joins = i % 2 == 0;
        let near = (13. / depth).clamp(0.35, 1.8);
        let gather = ease_in_out(ramp(
            t,
            beat::GATHER + (i % 23) as f32 * 0.014,
            beat::GATHERED - 0.25 + (i % 23) as f32 * 0.014,
        ));
        let distance = 0.35 + 0.65 * (13. / depth).min(1.);
        let fade = if joins { distance + (1. - distance) * gather } else { distance };
        let stem = if joins { 1. - gather } else { 1. - 0.5 * gather };

        if node.at.y > 0. && stem > 0. {
            brush.line(&[ground, home], 1., ink(0.3 * rise * distance * stem));
            brush.dot(ground, 1.2 * near, ink(0.4 * distance * stem));
        }
        let pulse = ramp(since, 0., 0.75);
        if pulse < 1. && i > 0 {
            brush.ring(home, near * (3. + 17. * ease_out(pulse)), 1., spark(0.85 * (1. - pulse)));
        }

        let at = if joins { arc_between(home, mark[(i / 2) % 4], gather) } else { home };
        let fresh = 1. - ramp(since, 0.1, 0.8);
        let gone = if joins { 1. - ramp(gather, 0.85, 1.) } else { 1. - 0.55 * gather };
        let flight = if joins { (std::f32::consts::PI * gather).sin() } else { 0. };
        let radius = near * (2.2 + 1.8 * fresh) + 1.2 * flight;
        if flight > 0.05 {
            let behind = arc_between(home, mark[(i / 2) % 4], (gather - 0.12).max(0.));
            brush.line(&[behind, at], 1.5, spark(0.6 * flight));
        }
        if fresh > 0. {
            brush.glow(at, Point2 { x: radius, y: radius }, 14. * near, spark(0.7 * fresh * gone));
        }
        brush.dot(at, radius, if fresh > 0.4 { ink(gone) } else { ink(0.85 * fade * gone) });
    }
}

/// A path that swings out a little, so gathering nodes do not move in lockstep.
fn arc_between(from: Point2, to: Point2, t: f32) -> Point2 {
    let straight = from.lerp(to, t);
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let bend = 0.16 * (std::f32::consts::PI * t).sin();
    Point2 { x: straight.x - dy * bend, y: straight.y + dx * bend }
}

/// Places a point of the mark's own grid on the screen.
fn on_screen(p: nexmap_art::Pt, width: f32, height: f32, aside: f32) -> Point2 {
    let unit = (5.4 - 3.5 * aside).max(0.);
    let centre = Point2 { x: width / 2., y: height * (0.42 + (0.13 - 0.42) * aside) };
    let half = nexmap_art::MARK_SIZE / 2.;
    Point2 { x: centre.x + (p[0] - half) * unit, y: centre.y + (p[1] - half) * unit }
}

/// The corners of the mark, where gathering nodes land.
fn mark_points(width: f32, height: f32, aside: f32) -> [Point2; 4] {
    let route = nexmap_art::mark_trace(1.);
    let corner = |i: usize| route.get(i).copied().unwrap_or_default();
    let node = nexmap_art::mark().nodes[1].center;
    [corner(0), corner(1), corner(2), node].map(|p| on_screen(p, width, height, aside))
}

fn mark(brush: &mut Brush, t: f32, width: f32, height: f32, aside: f32) {
    let drawn = ease_in_out(ramp(t, beat::MARK, beat::MARKED));
    if drawn <= 0. {
        return;
    }
    let place = |p| on_screen(p, width, height, aside);
    let unit = place([1., 0.]).x - place([0., 0.]).x;
    let art = nexmap_art::mark();
    let [start, end] = art.nodes;
    let half = nexmap_art::MARK_SIZE / 2.;

    brush.glow(place([half, half]), Point2 { x: 50., y: 50. }, 90., ink(0.10 * drawn * (1. - aside)));
    let line: Vec<_> = nexmap_art::mark_trace(drawn).into_iter().map(place).collect();
    brush.line(&line, art.stroke * unit, ink(1.));
    brush.dot(place(start.center), start.r * unit * ease_out(ramp(drawn, 0., 0.3)), ink(1.));
    if drawn < 1. {
        if let Some(tip) = line.last() {
            brush.glow(*tip, Point2 { x: 8., y: 8. }, 30., spark(1.));
            brush.dot(*tip, 8., spark(1.));
        }
    } else {
        // The spark leaps the gap and comes to rest as the last node.
        let land = ease_out(ramp(t, beat::MARKED, beat::MARKED + 0.5));
        let from = line.last().copied().unwrap_or(place(end.center));
        let at = from.lerp(place(end.center), land);
        let radius = end.r * unit * (0.4 + 0.6 * land);
        brush.glow(at, Point2 { x: radius, y: radius }, 30. - 14. * aside, spark(0.6));
        brush.dot(at, radius, spark(1.));
        let ring = ramp(t, beat::MARKED, beat::MARKED + 1.1);
        if ring < 1. {
            brush.ring(place(end.center), radius + 90. * ease_out(ring), 1.5, spark(0.8 * (1. - ring)));
        }
    }
}
