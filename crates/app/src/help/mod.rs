//! Help inside the app: the keys, the words, what is new, and what the app is made of.
//! None of it needs a network.

mod glossary;
mod licences;
mod outline;
#[cfg(feature = "frames")]
mod shots;
mod view;

pub use glossary::{GLOSSARY, Word};
pub use licences::{Package, packages};
pub use outline::{Line, OutlineEvent, OutlineView, outline, to_text};
#[cfg(feature = "frames")]
pub use shots::shots;
pub use view::{Help, HelpPage};
