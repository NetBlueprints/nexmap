//! The rack designer: the racks of an open project, what is in them, how they
//! are powered and cabled, and what to put right.

mod bits;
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
mod schedules;
mod screen;
#[cfg(feature = "frames")]
mod shots;
mod stage;
mod view;

pub use commands::*;
pub use onto::{AddToDiagram, Added, Offer};
pub use picture::Racks;
#[cfg(feature = "frames")]
pub use shots::{shots, site as hall};
pub use view::{Lens, RackDesigner, RackEvent, Schedule};
