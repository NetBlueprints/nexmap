//! The NexMap document: its types, how objects are made, and undo history.
//!
//! This crate does no input or output and knows nothing about the interface.

mod cell;
mod day;
mod entities;
mod factory;
mod floors;
mod history;
mod id;
mod load;
mod logo;
mod looks;
mod open;
mod origin;
mod pictures;
mod running;
mod secrets;
mod types;
mod upgrade;

pub use cell::{guard_cell, read_cell};
pub use day::local_day;
pub use entities::{Entities, Entity, EntityMut};
pub use factory::*;
pub use history::{Editor, MergeKey};
pub use id::Id;
pub use load::{LoadError, Loaded, is_safe_colour, load, load_any, text_fields, to_json};
pub use logo::{LogoSide, Logos};
pub use looks::Look;
pub use open::OpenName;
pub use origin::{MADE_WITH, MADE_WITH_WEB, MadeHere, Origin};
pub use pictures::{MOST_PICTURES, Picture, TooManyPictures};
pub use running::{GoesWith, Loose, LooseEnd, Running, SYSTEMS, Tally, carries_others, far_words};
pub use secrets::{
    Care, Found, Place, Secret, blanked, clear, hidden, is_secret_name, left_out, look_like, secrets,
    secrets_in, without,
};
pub use types::*;
