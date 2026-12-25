//! Help inside the app: the keys, the words, what is new, and what the app is made of.
//! None of it needs a network. The guide is on the website, so it opens in the browser.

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
#[cfg(test)]
pub(crate) use view::BY_HAND;
pub use view::{Help, HelpPage};

/// The user guide. The text is in docs/guide, and the website shows it. NexMap only hands
/// this address to the browser, and only when asked.
pub const GUIDE: &str = "https://nexmap.xyz/docs/desktop/";
