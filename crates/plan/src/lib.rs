//! Changes and what-ifs: everything that reads a design and proposes, previews or
//! makes a change to it.
//!
//! Functions either take `&Document` and return plain data the interface can
//! preview, or take `&mut Document` and are meant to run inside `Editor::edit`.
//! Nothing here does input or output.

mod graph;
mod text;

pub mod address;
pub mod align;
pub mod blast;
pub mod clone;
pub mod colour;
pub mod diff;
pub mod layout;
pub mod nextext;
pub mod places;
pub mod reach;
pub mod redact;
pub mod resilience;
pub mod subnets;
pub mod templates;

#[cfg(test)]
mod testing;
#[cfg(test)]
mod timing;
