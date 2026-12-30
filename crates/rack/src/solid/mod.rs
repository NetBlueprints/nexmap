//! The racks as solids: where everything stands in three dimensions, how a
//! camera sees it, and in which order to draw it so that near things cover far
//! ones. Plain geometry; colours and pixels are the interface's business.
//!
//! Lengths are millimetres. x runs along the row, y up from the floor, and z
//! towards someone standing in front of the racks. The front of rack-mounted
//! gear is at z = 0.
//!
//! A vertical wall bracket holds its gear turned: the fronts point along the wall. It is
//! built standing up, like any rack, and a [`Turn`] says how it hangs. To look at it, turn
//! the eye instead of the gear.

mod build;
mod camera;
mod order;
mod plug;
mod route;
mod turn;

pub(crate) use build::built_depth;
pub use build::{
    AreaFloor, Art, Block, CORD_LAYER_MM, Cover, Drawing, Face, FaceShot, Flank, Hit, Layer, PortPlace,
    RackSolid, Room, Sheet, Stuff, Thing, Unit,
};
pub use camera::{Camera, Frame, Gaps, MAX_PITCH, MIN_PITCH, NEAR, Outlook, clip_near};
pub use order::{Box3, Loose, Order, Piece};
pub use plug::{End, Front, Plug, Seat, Skin, Slab};
pub use route::{Cord, Lead, Line};
pub use turn::Turn;

/// A point or a direction.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

pub const fn v3(x: f32, y: f32, z: f32) -> V3 {
    V3 { x, y, z }
}

impl V3 {
    /// One of its three figures: 0 for x, 1 for y, 2 for z.
    pub fn on(self, axis: usize) -> f32 {
        match axis {
            0 => self.x,
            1 => self.y,
            _ => self.z,
        }
    }

    /// The same point with one figure changed.
    pub fn with(mut self, axis: usize, value: f32) -> Self {
        match axis {
            0 => self.x = value,
            1 => self.y = value,
            _ => self.z = value,
        }
        self
    }

    pub fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    pub fn cross(self, o: Self) -> Self {
        v3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }

    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    /// The same direction with a length of one, or itself when it has none.
    pub fn unit(self) -> Self {
        let length = self.length();
        if length > 1e-9 { self * (1. / length) } else { self }
    }

    pub fn lerp(self, to: Self, t: f32) -> Self {
        self + (to - self) * t
    }
}

impl std::ops::Add for V3 {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl std::ops::Sub for V3 {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl std::ops::Mul<f32> for V3 {
    type Output = Self;
    fn mul(self, by: f32) -> Self {
        v3(self.x * by, self.y * by, self.z * by)
    }
}
