//! Starting something new: first what it is to be, then what to begin from.

mod art;
#[cfg(feature = "frames")]
mod shots;
mod view;

use gpui_kit::{App, Global, TaskExt as _, actions};
use nexmap_library::Side;
use serde_json::{Value, json};
#[cfg(feature = "frames")]
pub use shots::shots;
pub use view::{Chosen, Starts, first};

use crate::{keys, settings, store::Store};

actions!(start, [Left, Right, Up, Down, First, Last, Back]);

/// Sets up the keys that move between the choices. Call once, at start-up.
pub fn init(cx: &mut App) {
    keys::bind(
        cx,
        "Starts",
        [
            ("left", Box::new(Left)),
            ("right", Box::new(Right)),
            ("up", Box::new(Up)),
            ("down", Box::new(Down)),
            ("home", Box::new(First)),
            ("end", Box::new(Last)),
            ("backspace", Box::new(Back)),
            ("alt-left", Box::new(Back)),
        ],
    );
}

/// What a person can set out to make.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Making {
    #[default]
    Network,
    Racks,
    /// One project with something on each side.
    Both,
    /// What runs on the machines, before any of them is drawn.
    Services,
    /// The plan of a floor, and where things stand on it.
    Floors,
}

impl Making {
    pub const ALL: [Self; 5] = [Self::Network, Self::Racks, Self::Both, Self::Services, Self::Floors];

    /// What there is to choose from. Whoever has Lifelines or the floors off in the settings is
    /// not asked about them.
    pub fn offered(cx: &App) -> Vec<Self> {
        let (lifelines, floors) = settings::with(cx, |s| (s.services, s.floors));
        let offered = |m: &Self| match m {
            Self::Services => lifelines,
            Self::Floors => floors,
            _ => true,
        };
        Self::ALL.into_iter().filter(offered).collect()
    }

    /// The same for somebody who opens NexMap for the first time, and gets an example of it. A
    /// floor begins with a plan of one's own.
    pub fn offered_first(cx: &App) -> Vec<Self> {
        Self::offered(cx).into_iter().filter(|m| *m != Self::Floors).collect()
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Network => "Network diagram",
            Self::Racks => "Rack design",
            Self::Both => "Both together",
            Self::Services => crate::running::name(),
            Self::Floors => "Start from a floor plan",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::Network => {
                "Draw what is connected to what. Give it addresses, check it, and see what a failure would do."
            }
            Self::Racks => {
                "Put gear in racks, unit by unit. Plan its space, power and cables, and hand over the drawings."
            }
            Self::Both => "One project with a diagram and racks that share the same gear.",
            Self::Services => "Write down what runs on your machines, and see what stops when one fails.",
            Self::Floors => "Take a PDF or a picture of a floor, and say where everything stands.",
        }
    }

    /// The word that is stored.
    pub fn word(self) -> &'static str {
        match self {
            Self::Network => "network",
            Self::Racks => "racks",
            Self::Both => "both",
            Self::Services => "services",
            Self::Floors => "floors",
        }
    }

    pub fn from_word(word: &str) -> Self {
        Self::ALL.into_iter().find(|m| m.word() == word).unwrap_or_default()
    }

    /// The side it opens on.
    pub fn side(self) -> Side {
        match self {
            Self::Racks => Side::Racks,
            Self::Services => Side::Services,
            Self::Floors => Side::Floors,
            Self::Network | Self::Both => Side::Diagram,
        }
    }
}

/// Where the library keeps what was made last.
pub const LAST: &str = "start";

struct Remembered(Making);

impl Global for Remembered {}

/// What was made last. It is offered first the next time, and never chosen unasked.
pub fn last(cx: &App) -> Making {
    cx.try_global::<Remembered>().map_or_else(Making::default, |r| r.0)
}

/// Takes over what the library remembers.
pub(crate) fn adopt(stored: Option<&Value>, cx: &mut App) {
    let word = stored.and_then(|v| v["making"].as_str()).unwrap_or_default();
    cx.set_global(Remembered(Making::from_word(word)));
}

/// Remembers what is being made, for the next time.
pub(crate) fn remember(making: Making, cx: &mut App) {
    if cx.try_global::<Remembered>().is_some_and(|r| r.0 == making) {
        return;
    }
    cx.set_global(Remembered(making));
    if let Some(store) = Store::global(cx) {
        let value = json!({ "making": making.word() });
        // Forgetting it costs one press of an arrow key.
        store.read(cx).read(cx, move |l| l.set_setting(LAST, &value)).detach_and_log_err(cx);
    }
}
