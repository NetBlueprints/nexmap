//! Plans of floors: how large they are, where the rooms are on them, and where devices and
//! racks stand.
//!
//! What is on a plan is measured in units of its own (see [`nexmap_model::FloorPlan`]).
//! Functions either read a design, or change one and are meant to run inside
//! `Editor::edit`, so that each is one step of undo. One that cannot do what is asked says
//! why in words, and has changed nothing.
//!
//! * [`plans`]: adding them, their order, scale and picture
//! * [`part`]: only what a plan shows of its picture, for others
//! * [`outlines`]: drawing rooms and changing them
//! * [`placing`]: putting things down, moving them, and what is not placed yet
//! * [`order`]: lining them up and spacing them out
//! * [`sheet`]: what is under the pointer, and what it snaps to
//! * [`lay`]: how it is shown at a size, with a free place for every name
//! * [`ink`]: what is printed on the picture, for names to keep off
//! * [`find`]: where something is
//! * [`ready`]: the floor of an example that one can begin with
//! * [`written`]: rooms that are only words yet, as from a list
//! * [`units`]: lengths as people write them

pub mod find;
pub mod ink;
pub mod joined;
pub mod lay;
pub mod order;
pub mod outlines;
pub mod part;
pub mod picture;
pub mod placing;
pub mod plans;
pub mod ready;
pub mod samples;
pub mod shape;
pub mod sheet;
pub mod units;
pub mod written;

use nexmap_model::{Point, TooManyPictures};

/// Plans that a design holds at most.
pub const MOST_PLANS: usize = 200;
/// Outlines of rooms that a design holds at most.
pub const MOST_OUTLINES: usize = 10_000;

/// Why something was not done, in words for a person. Nothing has changed then.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum Refusal {
    #[error("That floor plan is not in the project any more.")]
    NoPlan,
    #[error("That room is not drawn on the floor plan any more.")]
    NoOutline,
    #[error("That place is not in the project any more.")]
    NoPlace,
    #[error("That device or rack is not in the project any more.")]
    NoThing,
    #[error("{device} is in {rack}. Place the rack, and all that is in it goes along.")]
    InRack { device: String, rack: String },
    #[error("A project holds at most {MOST_PLANS} floor plans.")]
    TooManyPlans,
    #[error("A project holds at most {MOST_OUTLINES} drawn rooms.")]
    TooManyOutlines,
    #[error("{0}")]
    Outline(#[from] shape::Fault),
    #[error("These two points are too close together. Choose two that are further apart.")]
    TooClose,
    #[error("That is too small a part. Drag round all of the floor.")]
    TooSmall,
    #[error("That would put part of the floor too far away.")]
    TooFar,
    #[error("There is no picture under this floor.")]
    NoPicture,
    #[error("This floor has no scale yet, so nobody can say how long anything is.")]
    NoScale,
    /// The size the floor would have.
    #[error("The whole floor would be {0} then, which cannot be right. Check the length and its unit.")]
    Unlikely(String),
    #[error("{0}")]
    Pictures(#[from] TooManyPictures),
}

pub(crate) fn away(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// A position that a file can hold.
pub(crate) fn sane(p: Point) -> Point {
    let side =
        |n: f64| if n.is_finite() { n.clamp(-nexmap_model::MAX_COORD, nexmap_model::MAX_COORD) } else { 0. };
    Point { x: side(p.x), y: side(p.y) }
}
