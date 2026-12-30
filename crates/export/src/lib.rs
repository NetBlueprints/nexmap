//! Files made from a design: pictures, documents, lists, labels and device
//! configurations.
//!
//! Every function takes `&Document` and options and returns an [`Export`]: the
//! bytes, a file name to suggest, and anything the person should know. Nothing
//! here writes to disk, starts a program or uses the network.
//!
//! A design may come from anyone. Names, notes and colours are escaped for each
//! format, and colours are parsed into numbers rather than copied.

mod bare;
mod cables;
pub mod colour;
pub mod config;
pub mod csv;
pub mod diagram;
pub mod document;
pub mod draw;
pub mod floors;
pub mod fonts;
mod fronts;
pub mod labels;
pub mod layers;
pub mod logo;
mod names;
pub mod onesheet;
pub mod package;
pub mod pages;
mod pdf;
mod pictures;
pub mod progress;
pub mod racks;
pub mod raster;
pub mod rules;
pub mod services;
pub mod sheet;
pub mod svg;
#[cfg(test)]
mod testing;
mod typefaces;
pub mod viewer;

pub use names::file_name;
pub use sheet::Stamp;

/// A finished file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Export {
    /// Safe to use on every system.
    pub file_name: String,
    pub media_type: &'static str,
    pub bytes: Vec<u8>,
    /// Things to tell the person, such as a picture made smaller than asked.
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ExportError {
    #[error(
        "There is not enough memory for a picture of {width} by {height} pixels. Pick a smaller scale, or export SVG or PDF."
    )]
    PictureTooLarge { width: u32, height: u32 },
    #[error("The drawing could not be made into a picture. Export SVG or PDF instead.")]
    Drawing,
    #[error("The files could not be packed into a ZIP. Export them one at a time instead.")]
    Package,
}
