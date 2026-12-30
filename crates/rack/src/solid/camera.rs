//! A camera that circles a point, and the picture it makes.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::{Box3, V3, v3};

/// How low the camera goes: a little above the floor, never under it.
pub const MIN_PITCH: f32 = 0.;
/// How high it goes. Short of straight down, where turning would mean nothing.
pub const MAX_PITCH: f32 = 1.35;
/// Nothing nearer to the eye than this is drawn.
pub const NEAR: f32 = 40.;
const MIN_DISTANCE: f32 = 260.;
const MAX_DISTANCE: f32 = 400_000.;
/// How near the eye gets to the front and the rear of the gear.
const FACE_GAP: f32 = 120.;
/// And to its sides and top, unless it is smaller than that.
const PLAIN_GAP: f32 = 1300.;
/// The camera's focal length, in heights of the picture. A long lens keeps the
/// uprights near enough parallel to read as a drawing.
const LENS: f32 = 1.9;

/// The places to look from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Outlook {
    #[default]
    Corner,
    Front,
    Rear,
    Left,
    Right,
}

impl Outlook {
    pub const ALL: [Self; 5] = [Self::Corner, Self::Front, Self::Rear, Self::Left, Self::Right];

    /// The turn and tilt of this view.
    pub fn angles(self) -> (f32, f32) {
        match self {
            Self::Corner => (0.62, 0.26),
            Self::Front => (0., 0.02),
            Self::Rear => (PI, 0.02),
            Self::Left => (-FRAC_PI_2, 0.06),
            Self::Right => (FRAC_PI_2, 0.06),
        }
    }
}

/// Where the camera is: `distance` from `target`, turned by `yaw` and raised by
/// `pitch`. With no turn it stands in front of the racks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub target: V3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
}

/// Room to keep free round what is shown, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gaps {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        let (yaw, pitch) = Outlook::Corner.angles();
        Self { target: v3(300., 1000., -400.), yaw, pitch, distance: 6000. }
    }
}

impl Camera {
    /// The three directions of the picture: right, up, and back to the eye.
    fn axes(&self) -> (V3, V3, V3) {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let back = v3(sy * cp, sp, cy * cp);
        let right = v3(cy, 0., -sy);
        (right, back.cross(right), back)
    }

    pub fn eye(&self) -> V3 {
        self.target + self.axes().2 * self.distance
    }

    /// The camera at work on a picture of a given size.
    pub fn frame(&self, width: f32, height: f32) -> Frame {
        let (right, up, back) = self.axes();
        Frame {
            eye: self.target + back * self.distance,
            right,
            up,
            back,
            focal: LENS * height.max(1.),
            width,
            height,
            veil: 0.,
        }
    }

    /// Turns and tilts, staying above the floor.
    pub fn turn(&mut self, yaw: f32, pitch: f32) {
        if yaw.is_finite() && pitch.is_finite() {
            self.yaw = (self.yaw + yaw + PI).rem_euclid(TAU) - PI;
            self.pitch = (self.pitch + pitch).clamp(MIN_PITCH, MAX_PITCH);
        }
    }

    /// Slides the picture by pixels, so what was at the target moves with them.
    pub fn slide(&mut self, dx: f32, dy: f32, height: f32) {
        let (right, up, _) = self.axes();
        let scale = self.distance / (LENS * height.max(1.));
        if (dx * scale).is_finite() && (dy * scale).is_finite() {
            self.target = self.target - right * (dx * scale) + up * (dy * scale);
        }
    }

    /// Moves nearer or farther. What is at a place in the picture stays there.
    pub fn zoom(&mut self, factor: f32, at: (f32, f32), size: (f32, f32)) {
        if !factor.is_finite() || factor <= 0. {
            return;
        }
        let next = (self.distance / factor).clamp(MIN_DISTANCE, MAX_DISTANCE);
        let (right, up, _) = self.axes();
        // The plane through the target keeps its scale under the pointer.
        let shift = (self.distance - next) / (LENS * size.1.max(1.));
        let (dx, dy) = (at.0 - size.0 / 2., at.1 - size.1 / 2.);
        self.target = self.target + right * (dx * shift) - up * (dy * shift);
        self.distance = next;
    }

    /// Keeps the target near what there is to see, and the eye out of the solids.
    pub fn keep_near(&mut self, room: &Box3) {
        let reach = (room.max - room.min).length().max(1000.);
        self.distance = self.distance.clamp(MIN_DISTANCE, (reach * 6.).min(MAX_DISTANCE));
        for axis in 0..3 {
            let (low, high) = (room.min.on(axis), room.max.on(axis));
            self.target = self.target.with(axis, self.target.on(axis).clamp(low, high.max(low)));
        }
        // Back off until the eye is clear of the row. Up close there are ports to see at the front
        // and the rear, but only plain metal at the sides and the top, so they stay farther off.
        let size = room.max - room.min;
        let plain = size.y.min(size.z).clamp(FACE_GAP, PLAIN_GAP);
        let gap = v3(plain, plain, FACE_GAP);
        let back = self.axes().2;
        let clear = (0..3).map(|axis| {
            let (at, gap, way) = (self.target.on(axis), gap.on(axis), back.on(axis));
            let edge = if way > 0. { room.max.on(axis) - at } else { at - room.min.on(axis) };
            (edge + gap) / way.abs().max(1e-6)
        });
        self.distance = self.distance.max(clear.fold(f32::INFINITY, f32::min));
    }

    /// Stands where a box fills the picture, looking the way it looks now.
    pub fn fit(&self, room: &Box3, width: f32, height: f32, gaps: Gaps) -> Self {
        let (right, up, back) = self.axes();
        let focal = LENS * height.max(1.);
        // How far the free part of the picture reaches to either side of its
        // middle, for an eye one millimetre away.
        let reach = |size: f32, before: f32, after: f32| {
            let half = (size - before - after).max(40.) / 2.;
            let off = (before - after) / 2.;
            ((half - off) / focal, (half + off) / focal)
        };
        let (left, wide) = reach(width, gaps.left, gaps.right);
        let (top, low) = reach(height, gaps.top, gaps.bottom);
        let middle = room.middle();
        let corners = room.corners().map(|c| {
            let at = c - middle;
            (at.dot(right), at.dot(up), at.dot(back))
        });
        // Each corner allows some places for the target. They all agree on one
        // once the eye is far enough away.
        let limits = |along: fn(&(f32, f32, f32)) -> f32, less: f32, more: f32| {
            let high = corners.iter().map(|c| along(c) + more * c.2).fold(f32::NEG_INFINITY, f32::max);
            let low = corners.iter().map(|c| along(c) - less * c.2).fold(f32::INFINITY, f32::min);
            (high, low)
        };
        let across = limits(|c| c.0, left, wide);
        let upward = limits(|c| c.1, low, top);
        let distance = ((across.0 - across.1) / (left + wide))
            .max((upward.0 - upward.1) / (low + top))
            .clamp(MIN_DISTANCE, MAX_DISTANCE);
        let place = |(high, below): (f32, f32), less: f32, more: f32| {
            (high - more * distance + below + less * distance) / 2.
        };
        let target = middle + right * place(across, left, wide) + up * place(upward, low, top);
        Self { target, distance, ..*self }
    }

    /// Part of the way to another camera, turning the shorter way round.
    pub fn towards(&self, to: &Self, t: f32) -> Self {
        let turn = (to.yaw - self.yaw + PI).rem_euclid(TAU) - PI;
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Self {
            target: self.target.lerp(to.target, t),
            yaw: self.yaw + turn * t,
            pitch: mix(self.pitch, to.pitch),
            distance: mix(self.distance.max(1.).ln(), to.distance.max(1.).ln()).exp(),
        }
    }
}

/// A camera with a picture to fill.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub eye: V3,
    pub(super) right: V3,
    pub(super) up: V3,
    pub(super) back: V3,
    focal: f32,
    pub width: f32,
    pub height: f32,
    /// How far plain metal is taken away because all of it together would fill the picture, from
    /// 0 to 1: see [`Room::veil`](super::Room::veil).
    pub(super) veil: f32,
}

impl Frame {
    pub(super) fn with_veil(self, veil: f32) -> Self {
        Self { veil, ..self }
    }

    /// How much of the picture a box takes, and how much of the box is in the picture, with
    /// nothing before it.
    pub fn share(&self, b: &Box3) -> (f32, f32) {
        let (mut inside, mut whole) = (0., 0.);
        let (mut a, mut c) = (Vec::with_capacity(9), Vec::with_capacity(9));
        for axis in 0..3 {
            let (low, high) = (b.min.on(axis), b.max.on(axis));
            let at = match self.eye.on(axis) {
                e if e > high => high,
                e if e < low => low,
                _ => continue,
            };
            let corners = side_of(b, axis, at).map(|p| self.look(p));
            clip_near(&corners, &mut a);
            a.iter_mut().for_each(|p| {
                let (x, y) = self.place(*p);
                *p = v3(x, y, 0.);
            });
            whole += area(&a);
            for (axis, limit, below) in
                [(0, 0., false), (0, self.width, true), (1, 0., false), (1, self.height, true)]
            {
                clip_at(&a, &mut c, axis, limit, below);
                std::mem::swap(&mut a, &mut c);
            }
            inside += area(&a);
        }
        (inside / (self.width * self.height).max(1.), if whole > 0. { inside / whole } else { 1. })
    }

    /// A point as the camera has it: across, down, and away from the eye.
    pub fn look(&self, p: V3) -> V3 {
        let d = p - self.eye;
        v3(d.dot(self.right), -d.dot(self.up), -d.dot(self.back))
    }

    /// A direction, the same way.
    pub fn turn(&self, d: V3) -> V3 {
        v3(d.dot(self.right), -d.dot(self.up), -d.dot(self.back))
    }

    /// Where a looked-at point is in the picture. It must not be behind the eye.
    pub fn place(&self, p: V3) -> (f32, f32) {
        let scale = self.focal / p.z;
        (self.width / 2. + p.x * scale, self.height / 2. + p.y * scale)
    }

    /// Where a point is in the picture, if it is in front of the eye.
    pub fn project(&self, p: V3) -> Option<(f32, f32)> {
        let at = self.look(p);
        (at.z >= NEAR).then(|| self.place(at))
    }

    /// Pixels to a millimetre at a depth.
    pub fn scale_at(&self, depth: f32) -> f32 {
        self.focal / depth.max(NEAR)
    }

    /// The direction from the eye through a place in the picture.
    pub fn ray(&self, x: f32, y: f32) -> V3 {
        let (dx, dy) = ((x - self.width / 2.) / self.focal, (y - self.height / 2.) / self.focal);
        self.right * dx - self.up * dy - self.back
    }

    /// Whether any of a box may be in the picture.
    pub fn may_see(&self, b: &Box3) -> bool {
        let (hx, hy) = (self.width / 2. / self.focal, self.height / 2. / self.focal);
        let mut out = [true; 5];
        for corner in b.corners() {
            let p = self.look(corner);
            let outside = [p.x < -hx * p.z, p.x > hx * p.z, p.y < -hy * p.z, p.y > hy * p.z, p.z < NEAR];
            out.iter_mut().zip(outside).for_each(|(all, is)| *all &= is);
        }
        !out.contains(&true)
    }

    /// The most pixels a millimetre of a box can take, going by its nearest part.
    pub fn nearest_scale(&self, b: &Box3) -> f32 {
        let near = v3(
            self.eye.x.clamp(b.min.x, b.max.x),
            self.eye.y.clamp(b.min.y, b.max.y),
            self.eye.z.clamp(b.min.z, b.max.z),
        );
        self.focal / (near - self.eye).length().max(NEAR)
    }
}

/// The corners of one side of a box, in turn.
fn side_of(b: &Box3, axis: usize, at: f32) -> [V3; 4] {
    let (one, two) = ((axis + 1) % 3, (axis + 2) % 3);
    [(b.min, b.min), (b.max, b.min), (b.max, b.max), (b.min, b.max)]
        .map(|(p, q)| b.min.with(axis, at).with(one, p.on(one)).with(two, q.on(two)))
}

/// How large a flat shape in the picture is.
fn area(points: &[V3]) -> f32 {
    let next = points.iter().cycle().skip(1);
    points.iter().zip(next).map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f32>().abs() / 2.
}

/// Keeps the part of a flat shape on one side of an edge of the picture.
fn clip_at(points: &[V3], out: &mut Vec<V3>, axis: usize, limit: f32, below: bool) {
    out.clear();
    let Some(mut from) = points.last().copied() else { return };
    let inside = |p: V3| (p.on(axis) < limit) == below;
    for &to in points {
        if inside(from) != inside(to) {
            out.push(from.lerp(to, (limit - from.on(axis)) / (to.on(axis) - from.on(axis))));
        }
        if inside(to) {
            out.push(to);
        }
        from = to;
    }
}

/// Cuts off the part of a flat shape that is too near the eye to draw. Points
/// are as [`Frame::look`] gives them.
pub fn clip_near(points: &[V3], out: &mut Vec<V3>) {
    out.clear();
    let Some(mut from) = points.last().copied() else { return };
    for &to in points {
        if (from.z >= NEAR) != (to.z >= NEAR) {
            let mut cut = from.lerp(to, (NEAR - from.z) / (to.z - from.z));
            cut.z = NEAR;
            out.push(cut);
        }
        if to.z >= NEAR {
            out.push(to);
        }
        from = to;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: (f32, f32), b: (f32, f32)) -> bool {
        (a.0 - b.0).abs() < 0.5 && (a.1 - b.1).abs() < 0.5
    }

    fn cabinet() -> Box3 {
        Box3 { min: v3(0., 0., -1000.), max: v3(600., 2000., 100.) }
    }

    #[test]
    fn a_ray_goes_back_through_the_point_it_came_from() {
        for outlook in Outlook::ALL {
            let (yaw, pitch) = outlook.angles();
            let frame = Camera { yaw, pitch, ..Camera::default() }.frame(1000., 700.);
            let point = v3(120., 900., -30.);
            let (x, y) = frame.project(point).unwrap();
            let along = frame.ray(x, y).unit();
            let to = point - frame.eye;
            assert!((along * to.length() - to).length() < 1., "{outlook:?}");
        }
    }

    #[test]
    fn each_view_shows_its_own_side_the_right_way_round() {
        let at = |outlook: Outlook, p: V3| {
            let (yaw, pitch) = outlook.angles();
            Camera { yaw, pitch, target: v3(300., 1000., -450.), distance: 5000. }
                .frame(1000., 800.)
                .project(p)
                .unwrap()
        };
        let (left, right) = (v3(0., 1000., 0.), v3(600., 1000., 0.));
        assert!(at(Outlook::Front, left).0 < at(Outlook::Front, right).0);
        assert!(at(Outlook::Rear, left).0 > at(Outlook::Rear, right).0);
        let (front, back) = (v3(300., 1000., 0.), v3(300., 1000., -900.));
        assert!(at(Outlook::Left, back).0 < at(Outlook::Left, front).0);
        assert!(at(Outlook::Right, back).0 > at(Outlook::Right, front).0);
        assert!(at(Outlook::Front, v3(0., 1500., 0.)).1 < at(Outlook::Front, v3(0., 500., 0.)).1);
    }

    #[test]
    fn a_box_that_is_fitted_touches_the_free_space_and_stays_inside_it() {
        let gaps = Gaps { left: 40., right: 200., top: 60., bottom: 100. };
        for outlook in Outlook::ALL {
            let (yaw, pitch) = outlook.angles();
            let camera = Camera { yaw, pitch, ..Camera::default() }.fit(&cabinet(), 1100., 800., gaps);
            let frame = camera.frame(1100., 800.);
            let seen: Vec<_> = cabinet().corners().iter().map(|c| frame.project(*c).unwrap()).collect();
            let edge = |f: fn(f32, f32) -> f32, start: f32, y: bool| {
                seen.iter().map(|p| if y { p.1 } else { p.0 }).fold(start, f)
            };
            let (left, right) = (edge(f32::min, 1e9, false), edge(f32::max, -1e9, false));
            let (top, bottom) = (edge(f32::min, 1e9, true), edge(f32::max, -1e9, true));
            assert!(left > 38. && right < 902. && top > 58. && bottom < 702., "{outlook:?}");
            let tight = (left - 40.).max(900. - right).min((top - 60.).max(700. - bottom));
            assert!(tight < 3., "{outlook:?}: {left} {right} {top} {bottom}");
        }
    }

    #[test]
    fn zooming_keeps_what_is_under_the_pointer() {
        let mut camera = Camera { target: v3(300., 1000., 0.), yaw: 0., pitch: 0., distance: 4000. };
        let point = v3(100., 1400., 0.);
        let at = camera.frame(1000., 800.).project(point).unwrap();
        for factor in [1.4, 0.3, 5.] {
            camera.zoom(factor, at, (1000., 800.));
            assert!(close(camera.frame(1000., 800.).project(point).unwrap(), at), "{factor}");
        }
        let before = camera;
        for bad in [0., -1., f32::NAN, f32::INFINITY] {
            camera.zoom(bad, at, (1000., 800.));
        }
        assert_eq!(camera, before);
    }

    #[test]
    fn dragging_the_picture_moves_it_with_the_pointer() {
        let mut camera = Camera { target: v3(300., 1000., 0.), yaw: 0.4, pitch: 0.2, distance: 4000. };
        let point = camera.target;
        let at = camera.frame(1000., 800.).project(point).unwrap();
        camera.slide(60., -25., 800.);
        assert!(close(camera.frame(1000., 800.).project(point).unwrap(), (at.0 + 60., at.1 - 25.)));
    }

    #[test]
    fn the_camera_stays_above_the_floor_and_out_of_the_racks() {
        let mut camera = Camera::default();
        camera.turn(20., -50.);
        assert!(camera.eye().y > 0. && camera.yaw.abs() <= PI);
        camera.turn(0., 50.);
        assert!(camera.pitch < FRAC_PI_2);
        camera.distance = 1.;
        camera.target = v3(1e9, -1e9, 0.);
        camera.keep_near(&cabinet());
        assert!(!cabinet().holds(camera.eye()));
    }

    #[test]
    fn turning_while_near_never_ends_at_plain_metal() {
        let room = cabinet();
        let close = Camera { target: v3(300., 1000., 80.), yaw: 0., pitch: 0., distance: 400. };
        let mut camera = close;
        camera.keep_near(&room);
        assert_eq!(camera, close, "the ports can be seen from near");
        for _ in 0..200 {
            let before = camera.distance;
            camera.turn(0.03, 0.01);
            camera.keep_near(&room);
            assert!(camera.distance < before * 1.4, "it backs off step by step");
            let eye = camera.eye();
            assert!(!room.grown(FACE_GAP - 1.).holds(eye));
            let over_the_side = eye.z < room.max.z && eye.z > room.min.z;
            assert!(!over_the_side || !room.grown(900.).holds(eye), "{eye:?}");
        }
    }

    #[test]
    fn a_fitted_picture_stays_where_it_is_when_it_is_touched() {
        let wall = Box3 { min: v3(0., 1200., -450.), max: v3(600., 1500., 0.) };
        let row = Box3 { max: v3(2600., 2000., 100.), ..cabinet() };
        for room in [cabinet(), wall, row] {
            for (yaw, pitch) in (0..64).map(|i| ((i % 16) as f32 * 0.4 - PI, (i / 16) as f32 * 0.45)) {
                let fitted =
                    Camera { yaw, pitch, ..Camera::default() }.fit(&room, 1000., 800., Gaps::default());
                let mut camera = fitted;
                camera.keep_near(&room);
                assert_eq!(camera.distance, fitted.distance, "{yaw} {pitch}");
            }
        }
    }

    #[test]
    fn moving_between_views_takes_the_short_way() {
        let a = Camera { yaw: 3., ..Camera::default() };
        let b = Camera { yaw: -3., ..Camera::default() };
        assert!(a.towards(&b, 0.5).yaw.abs() > 3.);
        let end = a.towards(&b, 1.);
        assert!((end.distance - b.distance).abs() < 1. && (end.yaw.cos() - b.yaw.cos()).abs() < 1e-5);
    }

    #[test]
    fn shapes_behind_the_eye_are_cut_off() {
        let mut out = Vec::new();
        clip_near(&[v3(0., 0., 100.), v3(10., 0., 100.), v3(10., 0., -100.)], &mut out);
        assert_eq!(out.len(), 4);
        assert!(out.iter().all(|p| p.z >= NEAR));
        clip_near(&[v3(0., 0., -1.), v3(1., 0., -2.), v3(1., 1., -3.)], &mut out);
        assert!(out.is_empty());
    }
}
