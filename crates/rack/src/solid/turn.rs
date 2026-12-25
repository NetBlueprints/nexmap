//! How a rack hangs that is not upright.

use super::{Box3, Frame, V3, v3};
use crate::mounting::Facing;

/// Moves a rack as a whole from where it is built, upright with its front at z = 0, to
/// where it hangs. Lengths and angles stay as they are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    /// Where the three directions of the upright rack go.
    axes: [V3; 3],
    /// One point of the upright rack, and where it goes.
    from: V3,
    to: V3,
}

impl Turn {
    /// A bracket's gear: up comes to point out of the wall, and the front to where it faces.
    pub fn new(facing: Facing, from: V3, to: V3) -> Self {
        let up = v3(0., 0., 1.);
        let front = match facing {
            Facing::Up => v3(0., 1., 0.),
            Facing::Down => v3(0., -1., 0.),
            Facing::Left => v3(-1., 0., 0.),
            Facing::Right => v3(1., 0., 0.),
        };
        Self { axes: [up.cross(front), up, front], from, to }
    }

    fn there(&self, way: V3) -> V3 {
        self.axes[0] * way.x + self.axes[1] * way.y + self.axes[2] * way.z
    }

    fn back(&self, way: V3) -> V3 {
        v3(way.dot(self.axes[0]), way.dot(self.axes[1]), way.dot(self.axes[2]))
    }

    /// Where a point of the upright rack is in the room.
    pub fn out(&self, point: V3) -> V3 {
        self.to + self.there(point - self.from)
    }

    /// Where a point of the room is in the upright rack.
    pub fn upright(&self, point: V3) -> V3 {
        self.from + self.back(point - self.to)
    }

    pub fn out_box(&self, b: Box3) -> Box3 {
        Box3::new(self.out(b.min), self.out(b.max))
    }

    /// A direction of the room, seen from the upright rack.
    pub fn way_into(&self, way: V3) -> V3 {
        self.back(way)
    }

    /// The side of a box in the room that a side of it in the upright rack becomes. Sides
    /// are counted low and high x, then y, then z.
    pub fn side(&self, side: usize) -> usize {
        let Some(way) = self.axes.get(side / 2) else { return side };
        let axis = (0..3).find(|a| way.on(*a).abs() > 0.5).unwrap_or(0);
        2 * axis + usize::from((way.on(axis) > 0.) == (side % 2 == 1))
    }

    /// The camera as it would have to stand to see the upright rack just the same.
    pub fn frame(&self, frame: &Frame) -> Frame {
        let mut own = *frame;
        own.eye = self.upright(frame.eye);
        for way in [&mut own.right, &mut own.up, &mut own.back] {
            *way = self.back(*way);
        }
        own
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid::Camera;

    #[test]
    fn a_turned_rack_looks_the_same_to_a_camera_that_is_turned_with_it() {
        let frame = Camera::default().frame(800., 600.);
        for facing in Facing::ALL {
            let turn = Turn::new(facing, v3(100., 50., 0.), v3(300., 1400., -20.));
            let own = turn.frame(&frame);
            for p in [v3(0., 0., 0.), v3(480., 90., -300.), v3(-20., 200., 60.)] {
                assert!((turn.upright(turn.out(p)) - p).length() < 1e-2);
                let (a, b) = (frame.project(turn.out(p)).unwrap(), own.project(p).unwrap());
                assert!((a.0 - b.0).abs() < 0.1 && (a.1 - b.1).abs() < 0.1, "{facing:?}: {a:?} {b:?}");
            }
            // The units come out of the wall, and no side of a box is lost.
            let out = turn.out(v3(100., 150., 0.)) - turn.out(v3(100., 50., 0.));
            assert_eq!(out, v3(0., 0., 100.));
            let mut sides: Vec<usize> = (0..6).map(|s| turn.side(s)).collect();
            sides.sort_unstable();
            assert_eq!(sides, [0, 1, 2, 3, 4, 5]);
        }
        let up = Turn::new(Facing::Up, v3(0., 0., 0.), v3(0., 0., 0.));
        assert_eq!((up.out(v3(0., 0., 1.)), up.side(5)), (v3(0., 1., 0.), 3));
    }
}
