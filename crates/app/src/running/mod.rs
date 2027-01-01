//! What runs on the machines of a design, who uses it, and what stops when something fails.
//! It has three views of the same: [`plan`], for those who build and document it, [`sheet`], the
//! whole of it for whoever has never seen it, and [`rooms`], which shows it as a place.

pub mod plan;
pub mod rooms;
pub mod sheet;
mod typing;
mod view;

use gpui_kit::{
    App, Div, InteractiveElement as _, IntoElement as _, ParentElement as _, Role, ScrollEvent, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, actions, px,
};
use nexmap_art::Icon;
use nexmap_library::Side;
pub use sheet::HINT;
pub use typing::{Elsewhere, TypedIn, TypedView, forget_unfinished, is_unfinished};
pub use view::{RunningEvent, RunningView};

use crate::{
    assets::icon,
    home::pieces::{segment, segments},
    keys,
    motion::Mark,
    settings,
};

/// What turning the wheel over a view does, as it is chosen in Settings.
pub(crate) enum Turned {
    Closer(f32),
    Along(f32, f32),
}

pub(crate) fn turned(event: &ScrollEvent, cx: &App) -> Turned {
    let by = event.delta.pixel_delta(px(20.));
    let (dx, dy) = (f32::from(by.x), f32::from(by.y));
    let held = event.modifiers.secondary(cx) || event.modifiers.control;
    settings::with(cx, |s| match () {
        () if s.wheel_zooms(held) => Turned::Closer(s.zoom_factor(dy.into()) as f32),
        () if event.modifiers.shift => Turned::Along(dx + dy, 0.),
        () => Turned::Along(dx, dy),
    })
}

/// What people call this side of a design. It is written in one place, with the names of the
/// other sides, so that it can be changed at once. The guide takes it from here too.
pub fn name() -> &'static str {
    Side::Services.label()
}

actions!(
    plan,
    [
        PutBack,
        Fit,
        ZoomIn,
        ZoomOut,
        Undo,
        Redo,
        Copy,
        Paste,
        Duplicate,
        Delete,
        Rename,
        MoveTo,
        AddService,
        AddPeople,
        WhatStops,
        ShowDrawn,
        OpenMenu,
        ReadCompose,
        TypeIn,
        /// Which single change would keep most going.
        WhatHelps,
        /// What to start first after a power cut.
        StartOrder,
        Find,
        Turn,
        JoinTool,
        ToPlan,
        ToSheet,
        ToRooms,
        NextPage,
        PreviousPage,
        Enter,
        Unplug,
        ToggleLibrary,
        TogglePanel,
        Up,
        Down,
        Left,
        Right,
    ]
);

/// Where the keys of each view work.
pub const PLAN: &str = "Plan";
pub const SHEET: &str = "Sheet";
pub const ROOMS: &str = "Rooms";

/// Sets up the keys. Call once, at start-up.
pub fn init(cx: &mut App) {
    // Letters and the like are for writing while a field has the keyboard.
    keys::bind(
        cx,
        "Plan && !Input",
        [
            ("f", Box::new(Fit)),
            ("shift-1", Box::new(Fit)),
            ("+", Box::new(ZoomIn)),
            ("=", Box::new(ZoomIn)),
            ("-", Box::new(ZoomOut)),
            ("a", Box::new(AddService)),
            ("j", Box::new(JoinTool)),
            ("w", Box::new(WhatStops)),
            ("n", Box::new(Turn)),
            ("f2", Box::new(Rename)),
            ("m", Box::new(MoveTo)),
            ("delete", Box::new(Delete)),
            ("backspace", Box::new(Delete)),
            ("secondary-c", Box::new(Copy)),
            ("secondary-v", Box::new(Paste)),
            ("secondary-d", Box::new(Duplicate)),
            ("secondary-z", Box::new(Undo)),
            ("secondary-shift-z", Box::new(Redo)),
            ("secondary-y", Box::new(Redo)),
            ("up", Box::new(Up)),
            ("down", Box::new(Down)),
            ("left", Box::new(Left)),
            ("right", Box::new(Right)),
            ("shift-f10", Box::new(OpenMenu)),
            ("menu", Box::new(OpenMenu)),
        ],
    );
    keys::bind(
        cx,
        PLAN,
        [
            ("escape", Box::new(PutBack)),
            ("secondary-f", Box::new(Find)),
            ("secondary-shift-2", Box::new(ToSheet)),
            ("secondary-shift-3", Box::new(ToRooms)),
        ],
    );
    keys::bind(
        cx,
        "Sheet && !Input",
        [
            ("f", Box::new(Fit)),
            ("+", Box::new(ZoomIn)),
            ("=", Box::new(ZoomIn)),
            ("-", Box::new(ZoomOut)),
            ("w", Box::new(WhatStops)),
            ("enter", Box::new(Enter)),
            ("pagedown", Box::new(NextPage)),
            ("pageup", Box::new(PreviousPage)),
            ("up", Box::new(Up)),
            ("down", Box::new(Down)),
            ("left", Box::new(Left)),
            ("right", Box::new(Right)),
            ("secondary-z", Box::new(Undo)),
            ("secondary-shift-z", Box::new(Redo)),
            ("secondary-y", Box::new(Redo)),
        ],
    );
    keys::bind(
        cx,
        SHEET,
        [
            ("escape", Box::new(PutBack)),
            ("secondary-f", Box::new(Find)),
            ("secondary-shift-1", Box::new(ToPlan)),
            ("secondary-shift-3", Box::new(ToRooms)),
        ],
    );
    keys::bind(
        cx,
        ROOMS,
        [
            ("escape", Box::new(PutBack)),
            ("f", Box::new(Fit)),
            ("+", Box::new(ZoomIn)),
            ("=", Box::new(ZoomIn)),
            ("-", Box::new(ZoomOut)),
            ("secondary-shift-1", Box::new(ToPlan)),
            ("secondary-shift-2", Box::new(ToSheet)),
            ("secondary-z", Box::new(Undo)),
            ("secondary-shift-z", Box::new(Redo)),
            ("secondary-y", Box::new(Redo)),
            ("up", Box::new(Up)),
            ("down", Box::new(Down)),
            ("left", Box::new(Left)),
            ("right", Box::new(Right)),
            ("u", Box::new(Unplug)),
        ],
    );
}

/// One of the views of a design.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Face {
    #[default]
    Plan,
    Sheet,
    Rooms,
}

impl Face {
    pub const ALL: [Self; 3] = [Self::Plan, Self::Sheet, Self::Rooms];

    pub fn name(self) -> &'static str {
        match self {
            Self::Plan => "Plan",
            Self::Sheet => "Sheet",
            Self::Rooms => "Rooms",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Plan => Icon::Blueprint,
            Self::Sheet => Icon::Docs,
            Self::Rooms => Icon::Isometric,
        }
    }
}

/// The views of a design, one press apart.
pub fn faces(
    own: Face,
    tight: bool,
    mark: &Mark,
    cx: &App,
    go: impl Fn(Face, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    segments(mark, cx).id("running-faces").role(Role::RadioGroup).aria_label("View").children(Face::ALL.map(
        |face| {
            let go = go.clone();
            let part = segment(format!("running-face-{}", face.name()), face.name(), own == face, mark, cx)
                .tab_index(0)
                .px_2p5()
                .child(icon(face.icon()).size(px(13.)))
                .on_click(move |_, window, cx| {
                    if face != own {
                        go(face, window, cx);
                    }
                });
            if tight { part } else { part.child(face.name()) }.into_any_element()
        },
    ))
}

#[cfg(feature = "frames")]
pub fn shots() -> Vec<crate::frames::Shot> {
    plan::shots::shots().into_iter().chain(sheet::shots()).chain(rooms::shots()).collect()
}
