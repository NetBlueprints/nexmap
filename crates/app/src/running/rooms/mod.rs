//! Rooms: the same design as a place, with its gear where it stands, its people at what they
//! do, and what happens to them when life does.

mod outline;
mod paint;
#[cfg(feature = "frames")]
mod shots;
mod signs;
mod view;

#[cfg(feature = "frames")]
pub use shots::{shots, turning};
pub use view::{Rooms, RoomsEvent};
