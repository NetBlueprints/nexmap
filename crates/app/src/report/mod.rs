//! Telling us about a problem. The app gathers a few facts about the computer, shows
//! them, and hands what the person has agreed to over to their browser. It sends nothing
//! itself, and nothing here ever holds a part of a design.

pub mod crash;
mod facts;
mod form;
mod redact;
#[cfg(feature = "frames")]
mod shots;
pub mod unopened;
mod view;

pub use facts::Facts;
pub use form::{Filled, Form};
pub use redact::Private;
#[cfg(feature = "frames")]
pub use shots::shots;
pub use view::Report;
