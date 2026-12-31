//! Short tours that point at the real thing: a card beside it, one step at a time. A step
//! may offer something to try, and goes on by itself once that is done. Nothing is ever
//! blocked.
//!
//! What a tour says is data, in [`steps`]. It points at things by the ids the tests use,
//! which are left on the screen by [`marks`]. A new designer needs a list of steps and a
//! few marks, and nothing else here.

mod card;
mod marks;
mod run;
#[cfg(feature = "frames")]
mod shots;
mod steps;

pub use card::{TourCard, TourEvent};
pub use marks::{found, mark, mark_at, marked, names, turn};
pub(crate) use run::Touring;
#[cfg(feature = "frames")]
pub use shots::shots;
pub use steps::{
    DIAGRAM, FLOORS, LATEST, MOTION, MOVES, NEWS, PORTS, RACKS, SERVICES, TASKS, all, for_version,
    news_sample, ports_in_use, unlike_ports,
};

use gpui_kit::{Context, Window};
use nexmap_model::Document;

use crate::shell::{Shell, Side};

/// What a person can do that a step waits for, counted. A step compares what is with what
/// was when it began.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    pub selected: usize,
    pub devices: usize,
    /// Devices in a rack, whether they are new or were waiting for a place.
    pub racked: usize,
    /// The rack that is shown has no unit free.
    pub rack_full: bool,
    pub links: usize,
    pub cables: usize,
    pub parts: usize,
    /// Devices switched off in a stress test.
    pub failed: usize,
    /// What the checks have found, and the tasks there are.
    pub findings: usize,
    pub tasks: usize,
    /// The project has a logo.
    pub logo: bool,
    pub checks_open: bool,
    /// The list of what helps most is open, and how much of it has been done.
    pub helps_open: bool,
    pub helped: usize,
    pub parts_open: bool,
    pub settings_open: bool,
    pub from_behind: bool,
    pub feed_failed: bool,
    pub key_open: bool,
    /// The question what goes in between two ports is open.
    pub asking: bool,
    /// Which port the ends of all cables are in, as one number.
    pub plugs: u64,
    /// A cable was let go on a port in use, or its new port is in another VLAN, and NexMap asks.
    pub in_use: bool,
    pub other_vlan: bool,
    /// Lines of the materials that say how many are in stock.
    pub in_stock: usize,
    /// Where one says what runs: what is chosen, how many services there are, whether it says
    /// what stops, whether it is by need, and whether it is shown as rooms.
    pub picked: usize,
    pub services: usize,
    pub asked: bool,
    pub by_need: bool,
    pub in_rooms: bool,
    /// The window for typing in a list is open.
    pub typing_open: bool,
    /// It was open since the step began, and is closed again.
    pub typed: bool,
    /// It is shown as a sheet.
    pub on_sheet: bool,
    /// On the floors: what stands somewhere, the rooms that are drawn, what is chosen, and
    /// whether that was looked for.
    pub placed: usize,
    pub drawn: usize,
    pub spot: Option<u64>,
    pub found: bool,
}

/// Where the card stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    /// Next to what it points at.
    Beside,
    /// The same, but on its left if there is room, because something opens on the right.
    Left,
    /// Over a panel at the side, because what is to do is on the drawing.
    Away,
}

type Act = fn(&mut Shell, &mut Window, &mut Context<Shell>);

/// Something to try, after which the tour goes on by itself.
pub struct Try {
    pub words: &'static str,
    /// What it says in place of that while the rack that is shown is full.
    pub if_full: Option<&'static str>,
    /// Whether it is done: what was when the step began, and what is.
    pub done: fn(&Facts, &Facts) -> bool,
    /// Does it for someone who would rather watch, or who cannot drag.
    pub act: Act,
    /// What it says when that is done, for as long as it takes to read.
    pub reply: &'static str,
}

impl Try {
    pub fn says(&self, now: &Facts) -> &'static str {
        self.if_full.filter(|_| now.rack_full).unwrap_or(self.words)
    }
}

pub struct Step {
    /// What it points at. The first of these that is on the screen counts.
    pub at: &'static [&'static str],
    pub stands: Stands,
    pub title: &'static str,
    /// One short sentence.
    pub text: &'static str,
    pub try_it: Option<Try>,
    /// Opens what it points at, if that may be closed.
    pub ready: Option<Act>,
    /// It is about the window with ports and parts, which is over the design.
    pub in_parts: bool,
}

impl Step {
    /// Whether it is about something in Lifelines.
    pub fn is_of_lifelines(&self) -> bool {
        self.at.iter().any(|id| ["running-faces", "sheet-more", "plan-way-table"].contains(id))
    }

    /// The designer it is about.
    pub fn side(&self, tour: &Tour) -> Side {
        if self.is_of_lifelines() { Side::Services } else { tour.side }
    }
}

pub struct Tour {
    /// What it is called in the settings, once it has been shown. Never changes.
    pub key: &'static str,
    pub name: &'static str,
    pub side: Side,
    /// A small design to go through it in when there is none of one's own to begin with.
    pub sample: fn() -> Document,
    pub steps: &'static [Step],
}
