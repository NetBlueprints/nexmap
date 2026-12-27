//! The whole design as one sheet that somebody understands who has never seen it. It is laid
//! out in `nexmap_export::onesheet`, where the paper gets it from as well, and only shown here.

mod paint;
#[cfg(feature = "frames")]
mod shots;
mod view;

#[cfg(feature = "frames")]
pub use shots::shots;
pub use view::{HINT, SheetEvent, SheetView};
