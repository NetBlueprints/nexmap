//! Interface sounds for NexMap, all synthesised in code.
//!
//! [`render`] is pure: it turns a [`Sound`] into samples and needs no device.
//! [`Player`] plays them without ever blocking, failing or panicking in the
//! caller; when there is nowhere to play, it is silent.

mod catalogue;
mod device;
mod level;
mod mixer;
mod player;
mod score;
mod synth;
mod voices;

pub use catalogue::{NODE_PINGS, Sound};
pub use level::{loudness, peak};
pub use player::Player;
pub use score::{INTRO_LENGTH_MS, INTRO_SCORE, render_intro};
pub use voices::{Variation, render};
