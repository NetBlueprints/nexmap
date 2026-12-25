//! The NexMap interface.

pub mod app;
pub mod assets;
pub mod audio;
pub mod editor;
#[cfg(feature = "frames")]
pub mod frames;
// The guide lists the keys of Linux and Windows, so it is checked there.
#[cfg(test)]
#[cfg(not(target_os = "macos"))]
mod guide;
pub mod help;
pub mod history;
pub mod home;
pub mod intro;
pub mod keys;
pub mod menus;
pub mod origin;
pub mod overlay;
pub mod palette;
pub mod place;
pub mod present;
pub mod project;
pub mod rack;
pub mod report;
pub mod settings;
pub mod shell;
pub mod start;
pub mod store;
pub mod theme;
pub mod transfer;
pub mod ui;
pub mod updates;
