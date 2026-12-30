//! The NexMap interface.

pub mod app;
pub mod assets;
pub mod audio;
pub mod beneath;
mod between;
pub mod clipboard;
pub mod editor;
#[cfg(feature = "frames")]
pub mod frames;
pub mod ground;
#[cfg(test)]
mod guide;
pub mod help;
pub mod helps;
pub mod history;
pub mod home;
pub mod intro;
pub mod keys;
pub mod logo;
mod memory;
pub mod menus;
pub mod motion;
pub mod notes;
pub mod origin;
#[cfg(target_os = "linux")]
mod outputs;
pub mod overlay;
pub mod palette;
pub mod pictures;
pub mod place;
pub mod present;
pub mod project;
pub mod rack;
pub mod report;
pub mod running;
pub mod sandbox;
mod secrets;
pub mod settings;
pub mod shell;
pub mod start;
pub mod store;
pub mod theme;
pub mod tour;
pub mod transfer;
pub mod ui;
pub mod updates;
pub mod watch;
mod ways;
