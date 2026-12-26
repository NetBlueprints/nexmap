//! The opening scene: one spark wakes a network, and the network becomes the mark.
//!
//! Everything here is a pure function of time, so any instant can be drawn on
//! its own, and a dropped frame never changes what comes next.

use std::collections::HashSet;

use crate::audio::Sound;

/// When, in seconds after the spark wakes, each part of the scene happens. The parts
/// overlap, so that it is short and nothing in it hurries.
pub mod beat {
    /// The spark is there by itself for this long before it wakes.
    pub const WAKE: f32 = 0.45;
    /// The last trace arrives by here.
    pub const GROWN: f32 = 1.9;
    /// Nodes leave the floor for their places in the mark.
    pub const GATHER: f32 = 1.5;
    pub const GATHERED: f32 = 2.45;
    /// The mark is drawn as one stroke.
    pub const MARK: f32 = 2.2;
    pub const MARKED: f32 = 2.9;
    pub const NAME: f32 = 2.45;
    /// The scene has settled and the first question can appear.
    pub const DONE: f32 = 3.5;
}

/// A point on the floor (`x`, `z`) or above it (`y`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point2 {
    pub x: f32,
    pub y: f32,
}

impl Point2 {
    pub fn lerp(self, to: Self, t: f32) -> Self {
        Self { x: self.x + (to.x - self.x) * t, y: self.y + (to.y - self.y) * t }
    }
}

pub struct Node {
    pub at: Point3,
    /// Seconds after the spark when a trace reaches it.
    pub lit_at: f32,
    /// How many hops from the spark.
    pub depth: u32,
}

pub struct Trace {
    /// Floor points, turning at right angles.
    pub path: Vec<Point3>,
    pub starts_at: f32,
    pub ends_at: f32,
}

pub struct Network {
    pub nodes: Vec<Node>,
    pub traces: Vec<Trace>,
}

/// Small deterministic generator: the opening looks the same on every machine.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }

    fn unit(&mut self) -> f32 {
        self.below(10_000) as f32 / 10_000.
    }
}

const FLOOR_RADIUS: i32 = 13;

impl Network {
    /// Grows a network outwards from the origin along a grid.
    pub fn grow(seed: u64, size: usize) -> Self {
        let mut rng = Rng(seed | 1);
        let mut taken = HashSet::from([(0, 0)]);
        let mut cells = vec![(0, 0)];
        let mut nodes = vec![Node { at: Point3 { x: 0., y: 0., z: 0. }, lit_at: 0., depth: 0 }];
        let mut traces = Vec::new();
        let mut attempts = 0;

        while nodes.len() < size && attempts < size * 40 {
            attempts += 1;
            // Mostly extend recent nodes, so arms reach out rather than clump.
            let recent = (nodes.len() as u64).min(26);
            let from = if nodes.len() < 5 { 0 } else { nodes.len() - 1 - rng.below(recent) as usize };
            let (x, z) = cells[from];
            let along = 1 + rng.below(3) as i32;
            let across = rng.below(3) as i32;
            let (sx, sz) = (if rng.below(2) == 0 { 1 } else { -1 }, if rng.below(2) == 0 { 1 } else { -1 });
            let turn_first = rng.below(2) == 0;
            let (corner, end) = if turn_first {
                ((x + sx * along, z), (x + sx * along, z + sz * across))
            } else {
                ((x, z + sz * along), (x + sx * across, z + sz * along))
            };
            let cells_on = |a: (i32, i32), b: (i32, i32)| {
                let steps = (b.0 - a.0).abs().max((b.1 - a.1).abs());
                (1..=steps).map(move |i| (a.0 + (b.0 - a.0).signum() * i, a.1 + (b.1 - a.1).signum() * i))
            };
            let route: Vec<_> = cells_on((x, z), corner).chain(cells_on(corner, end)).collect();
            let blocked = route
                .iter()
                .any(|c| taken.contains(c) || c.0.abs() > FLOOR_RADIUS || c.1.abs() > FLOOR_RADIUS);
            if blocked || route.is_empty() {
                continue;
            }

            let length = route.len() as f32;
            let starts_at = nodes[from].lit_at + 0.04 + rng.unit() * 0.08;
            let ends_at = starts_at + 0.1 + length * 0.06;
            if ends_at > beat::GROWN {
                continue;
            }
            taken.extend(route);
            let floor = |c: (i32, i32)| Point3 { x: c.0 as f32, y: 0., z: c.1 as f32 };
            let mut path = vec![floor((x, z)), floor(corner)];
            if corner != end {
                path.push(floor(end));
            }
            traces.push(Trace { path, starts_at, ends_at });
            let height = if rng.below(3) == 0 { 0.5 + rng.unit() * 1.1 } else { 0. };
            nodes.push(Node {
                at: Point3 { y: height, ..floor(end) },
                lit_at: ends_at,
                depth: nodes[from].depth + 1,
            });
            cells.push(end);
        }
        Self { nodes, traces }
    }
}

/// What is heard during the scene, in order of time. Pings follow the nodes the
/// eye is likely to be on, so sound and picture cannot drift apart.
pub fn cues(network: &Network) -> Vec<(f32, Sound)> {
    let mut cues = vec![(0., Sound::IntroBed)];
    let mut quiet_until = 0.;
    let mut note = 0;
    let mut lit: Vec<f32> = network.nodes.iter().skip(1).map(|node| node.lit_at).collect();
    lit.sort_by(f32::total_cmp);
    for at in lit {
        if at >= quiet_until && note < 6 {
            cues.push((at, Sound::NodePing(note)));
            note += 1;
            quiet_until = at + 0.3;
        }
    }
    cues.push((beat::MARK - 0.2, Sound::TraceSweep));
    cues.push((beat::MARKED, Sound::LogoChord));
    cues
}

/// Looks at the origin from above, and tilts down as the network grows.
pub struct Camera {
    pitch: f32,
    yaw: f32,
    distance: f32,
    pub width: f32,
    pub height: f32,
}

impl Camera {
    pub fn at(t: f32, width: f32, height: f32) -> Self {
        let tilt = ease_in_out(ramp(t, 0.1, 2.5));
        let pull = ease_in_out(ramp(t, 0., 2.8));
        let top_down = std::f32::consts::FRAC_PI_2;
        Self {
            pitch: top_down + (0.42 - top_down) * tilt,
            yaw: 0.5 * tilt + t.min(30.) * 0.018,
            distance: 7. + 8.5 * pull,
            width,
            height,
        }
    }

    /// The screen position and depth of a point, or `None` if it is behind the eye.
    pub fn project(&self, p: Point3) -> Option<(Point2, f32)> {
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        let (x, z) = (p.x * cos_yaw - p.z * sin_yaw, p.x * sin_yaw + p.z * cos_yaw);
        let (sin, cos) = self.pitch.sin_cos();
        let up = p.y * cos + z * sin;
        let depth = self.distance + z * cos - p.y * sin;
        if depth < 0.6 {
            return None;
        }
        let focal = self.height * 1.05;
        let centre = 0.5 + 0.06 * (1. - sin);
        let point =
            Point2 { x: self.width / 2. + x * focal / depth, y: self.height * centre - up * focal / depth };
        Some((point, depth))
    }

    /// How far the view has tilted from straight down: 0 to 1.
    pub fn tilt(&self) -> f32 {
        1. - (self.pitch - 0.42) / (std::f32::consts::FRAC_PI_2 - 0.42)
    }
}

/// The part of a polyline between two fractions of its length.
pub fn slice(path: &[Point3], from: f32, to: f32) -> Vec<Point3> {
    let lengths: Vec<f32> =
        path.windows(2).map(|w| (w[1].x - w[0].x).hypot(w[1].z - w[0].z).hypot(w[1].y - w[0].y)).collect();
    let total: f32 = lengths.iter().sum();
    let (start, end) = (from.clamp(0., 1.) * total, to.clamp(0., 1.) * total);
    let mut out = Vec::with_capacity(path.len() + 1);
    let mut walked = 0.;
    for (segment, length) in path.windows(2).zip(lengths) {
        let (a, b) = (segment[0], segment[1]);
        let at = |distance: f32| {
            let t = if length > 0. { ((distance - walked) / length).clamp(0., 1.) } else { 0. };
            Point3 { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t, z: a.z + (b.z - a.z) * t }
        };
        if walked + length >= start && walked <= end {
            if out.is_empty() {
                out.push(at(start));
            }
            out.push(at(end));
        }
        walked += length;
    }
    out
}

/// Progress of `t` from `from` to `to`, held at 0 before and 1 after.
pub fn ramp(t: f32, from: f32, to: f32) -> f32 {
    ((t - from) / (to - from)).clamp(0., 1.)
}

/// For things that travel, such as a trace being drawn.
pub fn ease_in_out(t: f32) -> f32 {
    if t < 0.5 { 4. * t * t * t } else { 1. - (-2. * t + 2.).powi(3) / 2. }
}

/// For things that arrive.
pub fn ease_out(t: f32) -> f32 {
    1. - (1. - t).powi(4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_network_is_the_same_every_time_and_grows_in_time() {
        let (a, b) = (Network::grow(7, 80), Network::grow(7, 80));
        assert!(a.nodes.len() > 50, "only {} nodes", a.nodes.len());
        assert_eq!(a.nodes.len(), b.nodes.len());
        assert!(a.nodes.iter().zip(&b.nodes).all(|(a, b)| a.at == b.at && a.lit_at == b.lit_at));
        assert!(a.traces.iter().all(|t| t.starts_at < t.ends_at && t.ends_at <= beat::GROWN));
    }

    #[test]
    fn a_node_lights_only_when_its_trace_arrives() {
        let network = Network::grow(3, 70);
        for (node, trace) in network.nodes.iter().skip(1).zip(&network.traces) {
            assert_eq!(node.lit_at, trace.ends_at);
        }
    }

    #[test]
    fn projection_is_finite_for_the_whole_scene() {
        let network = Network::grow(7, 80);
        for step in 0..200 {
            let camera = Camera::at(step as f32 * 0.05, 1440., 900.);
            for node in &network.nodes {
                if let Some((p, depth)) = camera.project(node.at) {
                    assert!(p.x.is_finite() && p.y.is_finite() && depth > 0.);
                }
            }
        }
    }

    #[test]
    fn cues_run_in_order_and_climb() {
        let cues = cues(&Network::grow(7, 80));
        assert!(cues.windows(2).all(|pair| pair[0].0 <= pair[1].0));
        assert!(cues.iter().filter(|(_, s)| matches!(s, Sound::NodePing(_))).count() >= 5);
        assert_eq!(cues.last().map(|c| c.1), Some(Sound::LogoChord));
    }

    #[test]
    fn slicing_keeps_corners() {
        let p = |x, z| Point3 { x, y: 0., z };
        let path = [p(0., 0.), p(2., 0.), p(2., 2.)];
        assert_eq!(slice(&path, 0., 1.), path);
        assert_eq!(slice(&path, 0., 0.25), [p(0., 0.), p(1., 0.)]);
        assert_eq!(slice(&path, 0.25, 0.75), [p(1., 0.), p(2., 0.), p(2., 1.)]);
    }
}
