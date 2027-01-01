//! Changes and what-ifs: everything that reads a design and proposes, previews or
//! makes a change to it.
//!
//! Functions either take `&Document` and return plain data the interface can
//! preview, or take `&mut Document` and are meant to run inside `Editor::edit`.
//! Nothing here does input or output.

mod graph;
pub mod text;

pub mod address;
pub mod align;
pub mod blast;
pub mod clone;
pub mod colour;
pub mod detour;
pub mod diff;
pub mod layout;
pub mod nameless;
pub mod naming;
pub mod nextext;
pub mod places;
pub mod practice;
pub mod reach;
pub mod redact;
pub mod repair;
pub mod resilience;
pub mod rules_file;
pub mod running;
pub mod sites;
pub mod subnets;
pub mod templates;
pub mod vlan_moves;
pub mod wiring;

#[cfg(test)]
mod testing;
#[cfg(test)]
mod timing;
