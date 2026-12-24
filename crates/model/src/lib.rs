//! The NexMap document: its types, how objects are made, and undo history.
//!
//! This crate does no input or output and knows nothing about the interface.

mod entities;
mod factory;
mod history;
mod id;
mod types;

pub use entities::{Entities, Entity, EntityMut};
pub use factory::*;
pub use history::{Editor, MergeKey};
pub use id::Id;
pub use types::*;
