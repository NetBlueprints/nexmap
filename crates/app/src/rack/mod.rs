//! The rack designer: the racks of an open project, what is in them, how they
//! are powered and cabled, and what to put right.

mod adding;
mod areas;
mod bits;
mod brackets;
mod changes;
mod checks;
mod clipboard;
mod commands;
mod compare;
mod connect;
mod dialogs;
mod floor;
mod inspector;
mod library;
mod notes;
mod onto;
mod paint;
mod palette;
mod picture;
mod room_list;
mod rooms;
mod schedules;
mod screen;
#[cfg(feature = "frames")]
mod shots;
mod stage;
mod view;
mod zones;

#[path = "../rack3d/mod.rs"]
mod space;

pub use changes::{Changes, ShowChange};
pub use commands::*;
pub use onto::{AddToDiagram, Added, Offer};
pub use picture::{RackRow, Racks, cut_down};
#[cfg(feature = "frames")]
pub use shots::{shots, site as hall};
#[cfg(feature = "frames")]
pub use space::shots::hall as busy_hall;
pub use space::{
    ShowIn3d, SlideDown, SlideLeft, SlideRight, SlideUp, TiltDown, TiltUp, ToggleDoors, ToggleSides,
    TurnLeft, TurnRight, ViewCorner, ViewFront, ViewLeft, ViewRear, ViewRight,
};
pub use view::{Lens, RackDesigner, RackEvent, Schedule};
