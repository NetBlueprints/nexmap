//! What runs on the machines of a design, who uses it, and what stops when something fails.
//! It has two views of the same: [`plan`], for those who build and document it, and
//! [`rooms`], which shows it as a place.

pub mod plan;
pub mod rooms;
mod view;

use gpui_kit::{
    App, Div, InteractiveElement as _, IntoElement as _, ParentElement as _, Role, Stateful,
    StatefulInteractiveElement as _, Styled as _, actions, px,
};
use nexmap_art::Icon;
use nexmap_library::Side;
pub use view::{RunningEvent, RunningView};

use crate::{
    assets::icon,
    home::pieces::{segment, segments},
    keys,
    motion::Mark,
};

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
        Find,
        Turn,
        JoinTool,
        ToPlan,
        ToRooms,
        Unplug,
        ToggleLibrary,
        TogglePanel,
        Up,
        Down,
        Left,
        Right,
    ]
);

/// Where the keys of Plan work, and those of Rooms.
pub const PLAN: &str = "Plan";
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
            ("secondary-shift-2", Box::new(ToRooms)),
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

/// The two views of a design, one press apart.
pub fn faces(plan: bool, tight: bool, mark: &Mark, cx: &App) -> Stateful<Div> {
    segments(mark, cx).id("running-faces").role(Role::RadioGroup).aria_label("View").children(
        [("Plan", Icon::Blueprint, true), ("Rooms", Icon::Isometric, false)].map(|(label, glyph, own)| {
            let part = segment(format!("running-face-{label}"), label, own == plan, mark, cx)
                .tab_index(0)
                .px_2p5()
                .child(icon(glyph).size(px(13.)));
            if tight { part } else { part.child(label) }.into_any_element()
        }),
    )
}

#[cfg(feature = "frames")]
pub fn shots() -> Vec<crate::frames::Shot> {
    plan::shots::shots().into_iter().chain(rooms::shots()).collect()
}
