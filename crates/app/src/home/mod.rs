//! The project library: every project, and the work around it.

mod board;
mod change;
mod clock;
mod data;
mod dialog;
mod drawer;
mod menu;
mod overview;
mod palette;
mod pieces;
mod projects;
mod rail;
#[cfg(feature = "frames")]
mod shots;
mod sketch;
mod tasks;
mod trash;
mod view;

use gpui_kit::{App, actions};
#[cfg(feature = "frames")]
pub use shots::shots;
pub use view::{Home, HomeEvent, Layout, Page};

use crate::keys;

actions!(
    home,
    [
        Search,
        NewProject,
        OpenFile,
        ShowOverview,
        ShowProjects,
        ShowTasks,
        ShowTrash,
        ShowGrid,
        ShowTable,
        ShowBoard,
        Undo,
        Refresh,
        Dismiss,
        Left,
        Right,
        Up,
        Down,
        ExtendLeft,
        ExtendRight,
        ExtendUp,
        ExtendDown,
        First,
        Last,
        PageUp,
        PageDown,
        SelectAll,
        Open,
        Details,
        Pin,
        Rename,
        Duplicate,
        Trash,
        Previous,
        Next,
        Choose,
        MoveTaskUp,
        MoveTaskDown,
        Submit,
    ]
);

/// Sets up the library's shortcuts. Call once, at start-up, after `gpui_kit::init`.
pub fn init(cx: &mut App) {
    keys::bind(
        cx,
        "Home",
        [
            ("secondary-k", Box::new(Search)),
            ("secondary-f", Box::new(Search)),
            ("secondary-n", Box::new(NewProject)),
            ("secondary-o", Box::new(OpenFile)),
            ("secondary-1", Box::new(ShowOverview)),
            ("secondary-2", Box::new(ShowProjects)),
            ("secondary-3", Box::new(ShowTasks)),
            ("secondary-4", Box::new(ShowTrash)),
            ("alt-1", Box::new(ShowGrid)),
            ("alt-2", Box::new(ShowTable)),
            ("alt-3", Box::new(ShowBoard)),
            ("f5", Box::new(Refresh)),
            ("secondary-r", Box::new(Refresh)),
            ("escape", Box::new(Dismiss)),
        ],
    );
    // Typing has an undo of its own.
    keys::bind(cx, "Home && !Input", [("/", Box::new(Search)), ("secondary-z", Box::new(Undo))]);
    keys::bind(
        cx,
        "HomeList && !Input",
        [
            ("left", Box::new(Left)),
            ("right", Box::new(Right)),
            ("up", Box::new(Up)),
            ("down", Box::new(Down)),
            ("shift-left", Box::new(ExtendLeft)),
            ("shift-right", Box::new(ExtendRight)),
            ("shift-up", Box::new(ExtendUp)),
            ("shift-down", Box::new(ExtendDown)),
            ("home", Box::new(First)),
            ("end", Box::new(Last)),
            ("pageup", Box::new(PageUp)),
            ("pagedown", Box::new(PageDown)),
            ("secondary-a", Box::new(SelectAll)),
            ("enter", Box::new(Open)),
            ("space", Box::new(Details)),
            ("secondary-i", Box::new(Details)),
            ("p", Box::new(Pin)),
            ("f2", Box::new(Rename)),
            ("secondary-d", Box::new(Duplicate)),
            ("delete", Box::new(Trash)),
            ("backspace", Box::new(Trash)),
        ],
    );
    keys::bind(
        cx,
        "HomePalette > Input",
        [
            ("up", Box::new(Previous)),
            ("down", Box::new(Next)),
            ("tab", Box::new(Next)),
            ("shift-tab", Box::new(Previous)),
            ("enter", Box::new(Choose)),
        ],
    );
    keys::bind(cx, "HomeDialog > Input", [("enter", Box::new(Submit))]);
    keys::bind(cx, "HomeTask", [("alt-up", Box::new(MoveTaskUp)), ("alt-down", Box::new(MoveTaskDown))]);
}
