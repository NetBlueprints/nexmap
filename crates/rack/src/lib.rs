//! Racks: where gear fits, how it is powered and cabled, what to put right, and
//! what it all looks like. Everything here computes and returns plain data.
//!
//! Start with [`analyse`] for all there is to show about a document's racks, and
//! [`Fleet`] to ask about one thing at a time. Functions that take
//! `&mut Document` make a change that belongs in one undo step.

mod analysis;
pub mod areas;
mod backs;
pub mod budget;
pub mod buying;
pub mod cable_look;
pub mod cabling;
pub mod catalogue;
pub mod checks;
pub mod copy;
pub mod faceplate;
mod fleet;
pub mod gear;
pub mod health;
pub mod joining;
pub mod kinds;
pub mod layout;
pub mod layouts;
pub mod models;
pub mod mounting;
pub mod moves;
pub mod notes;
pub mod numbering;
pub mod onto_diagram;
pub mod ordering;
pub mod parts;
pub mod parts_list;
pub mod patching;
pub mod placement;
pub mod poe;
pub mod power;
pub mod reconcile;
pub mod replace;
pub mod rooms;
pub mod schedules;
pub mod search;
pub mod solid;
pub mod suggestions;
pub mod templates;
#[cfg(test)]
mod testing;
pub mod trace;

pub use analysis::{Analysis, RackReport, analyse, without_power};
pub use fleet::{Fleet, racks_in_order};
pub use gear::{Feed, Side, Width};
pub use suggestions::Focus;
