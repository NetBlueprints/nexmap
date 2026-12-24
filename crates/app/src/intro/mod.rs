//! The first launch: an opening you take part in, then a few questions.

mod paint;
pub mod scene;
#[cfg(feature = "frames")]
mod shots;
mod view;

#[cfg(feature = "frames")]
pub use shots::shots;
pub use view::{Choices, Finished, Intro, Look, Moment, Place};
