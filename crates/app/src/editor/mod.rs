//! The network designer: an open project, the canvas it is drawn on, and the
//! panels around it.

mod actions;
mod analysis;
mod arrange;
mod canvas;
mod description;
mod editing;
pub(crate) mod fields;
mod fixes;
mod floating;
mod hardware;
mod ink;
mod inspector;
mod lesson;
mod library;
mod menus;
mod moves;
pub(crate) mod notes;
pub mod offers;
mod paint;
mod panels;
mod picker;
mod pictures;
mod ports;
mod review;
mod rich;
mod room;
mod rule_notes;
mod scene;
mod session;
#[cfg(feature = "frames")]
mod shots;
mod sites;
pub(crate) mod spots;
pub(crate) mod sprites;
mod stress;
mod touring;
mod viewport;
mod workbench;
mod writer;

pub use actions::*;
pub(crate) use analysis::Analysis;
pub use canvas::{Canvas, CanvasEvent};
pub(crate) use fields::port_words;
#[cfg(test)]
pub(crate) use hardware::HARDWARE;
pub(crate) use inspector::{Inspector, InspectorEvent, worked_out};
pub use lesson::Step as LessonStep;
#[cfg(test)]
pub(crate) use library::GROUPS as DEVICE_GROUPS;
pub(crate) use library::look;
pub use library::{Kind, choices, described, device_icon, device_looks, device_types};
#[cfg(test)]
pub(crate) use panels::SCORE_EXPLAINED;
pub use panels::{Tab, already_here};
pub(crate) use panels::{copy_log, with_prices};
pub use picker::{Choice as PickerChoice, Picker, PickerEvent};
pub(crate) use pictures::preview as preview_picture;
pub(crate) use review::route_round;
pub use room::with_room;
pub use scene::Plane;
pub use session::{Event, Notice, Outcome, Session, Tool, is_blank};
#[cfg(feature = "frames")]
pub use shots::shots;
pub(crate) use sites::{in_order, zones_to_come};
pub use viewport::{MIN_SCALE, Viewport};
pub use workbench::{Workbench, WorkbenchEvent};
pub use writer::{Bold, InlineCode, Italic, ProseField, Source, Underline};

/// The project's name, to read and to change, for the bar at the top of a designer.
pub(crate) fn project_name(
    session: &gpui_kit::Entity<Session>,
    window: &mut gpui_kit::Window,
    cx: &mut gpui_kit::App,
) -> impl gpui_kit::IntoElement + use<> {
    fields::cell(session, fields::Field::ProjectName, &nexmap_model::Id::from("project"), window, cx)
}
