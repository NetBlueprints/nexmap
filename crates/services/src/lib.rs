//! The kinds of service that homes and offices run: what each is called and does, the ports
//! it answers on, and what it needs. It knows names and no pictures.
//!
//! The facts are in `catalogue.txt`, and where each was read in `sources.txt`. A field that
//! nobody has checked is empty there, and never guessed.

mod data;
mod offer;
mod search;

pub use data::{Group, How, Kind, Need, Port, all, find, of_image};
pub use offer::{candidates, fills, new_service};
pub use search::{apart, search};
