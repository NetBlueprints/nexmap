//! The first launch: an opening that plays by itself, then two questions.

mod paint;
pub mod scene;
#[cfg(feature = "frames")]
mod shots;
mod view;

#[cfg(feature = "frames")]
pub use shots::shots;
pub use view::{Choices, Finished, Intro, Look, Moment, Place};
