//! The rack designer: the racks of an open project, what is in them, how they
//! are powered and cabled, and what to put right.

mod adding;
mod aim;
mod areas;
mod between;
mod bits;
mod brackets;
mod changes;
mod checks;
mod clipboard;
mod commands;
mod compare;
mod connect;
pub(crate) use connect::why_no_cable;
mod dialogs;
mod floor;
mod inspector;
#[cfg(feature = "frames")]
mod kind_shots;
pub(crate) mod kinds;
mod library;
mod many;
mod materials;
mod moves;
mod notes;
mod onto;
mod paint;
mod palette;
mod parts;
mod picture;
mod replace;
mod room_list;
mod rooms;
mod schedules;
mod screen;
#[cfg(feature = "frames")]
mod shots;
mod slides;
mod stage;
pub(crate) mod there;
mod touring;
mod view;
mod zones;

#[path = "../rack3d/mod.rs"]
mod space;

pub use changes::{Changes, ShowChange};
pub use commands::*;
#[cfg(feature = "frames")]
pub use kind_shots::diagram as diagram_of_kinds;
pub use kinds::Shown;
pub(crate) use library::words as gear_words;
pub use onto::{AddToDiagram, Added, Offer, to_do};
pub(crate) use palette::hex;
pub(crate) use space::letters;

/// What faceplates are coloured with here, for a drawing elsewhere that has to look the same.
#[cfg(test)]
pub(crate) fn material_colours(
    materials: &[nexmap_rack::faceplate::Material],
    cx: &gpui_kit::App,
) -> Vec<gpui_kit::Hsla> {
    let palette = palette::Palette::of(cx);
    materials.iter().map(|m| palette.material(*m)).collect()
}
pub use parts::PartsEditor;
pub use picture::{RackRow, Racks, cut_down};
#[cfg(feature = "frames")]
pub use shots::{front_to_back, shots, site as hall};
pub use space::Unhurried;
#[cfg(feature = "frames")]
pub use space::shots::hall as busy_hall;
pub use space::{
    ShowIn3d, SlideDown, SlideLeft, SlideRight, SlideUp, TiltDown, TiltUp, ToggleDoors, ToggleSides,
    TurnLeft, TurnRight, ViewCorner, ViewFront, ViewLeft, ViewRear, ViewRight,
};
pub use view::{Lens, RackDesigner, RackEvent, Schedule};
