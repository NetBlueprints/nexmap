//! Plan: a design for people who build and document it. What stands on what is where it
//! stands; what needs what is shown for the thing that is asked about.
//!
//! It keeps nothing of its own: it is worked out from the document, and every change goes
//! into that as one step.

mod adding;
mod compose;
mod menu;
mod own;
mod paint;
mod panel;
mod pick;
mod places;
mod screen;
#[cfg(feature = "frames")]
mod sheet;
mod shelf;
#[cfg(feature = "frames")]
pub mod shots;
mod slide;
mod stage;
mod view;

pub use compose::{ComposeAdded, ComposeView, looks_like_compose, mark_of};
pub use menu::confirm;
pub use own::Pictures;
pub use screen::{afloat, symbol};
pub use slide::PlanSlide;
pub(crate) use stage::Ghost;
pub use view::{Plan, PlanEvent};
