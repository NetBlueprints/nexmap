//! Where everything is: floors, the rooms on them, and the devices and racks that stand there.
//!
//! What a floor holds and how it is laid out is in [`nexmap_ground`]. This is the screen:
//! [`view`] knows what is chosen and does what is asked, [`stage`] hears the pointer, `paint`
//! draws, and `shelf`, `panel` and `naming` are what stands beside the drawing. The picture under
//! a floor is brought in by `adding`, laid right by `lying`, cut for others by
//! `part` or drawn anew by `afresh`, and made for the screen by `below`. What a tour does here is in
//! `touring`.

mod adding;
mod afresh;
mod below;
mod calling;
mod cross;
mod filling;
mod finding;
mod joined;
mod lying;
mod making;
mod naming;
mod paint;
mod panel;
mod part;
mod screen;
mod shelf;
#[cfg(feature = "frames")]
mod shots;
mod stage;
mod touring;
mod view;

pub use adding::Goal;
pub use afresh::{afresh, flat, pictures};
pub use below::Look;
use gpui_kit::{App, actions};
use nexmap_library::Side;
pub use part::only_shown;
#[cfg(feature = "frames")]
pub use shots::shots;
pub(crate) use view::Stand;
pub use view::{Floors, FloorsEvent, Tool};

use crate::keys;

/// What people call this side of a design. It is written in one place, with the names of the
/// other sides, so that it can be changed at once.
pub fn name() -> &'static str {
    Side::Floors.label()
}

actions!(
    floors,
    [
        PutBack,
        Fit,
        ZoomIn,
        ZoomOut,
        Undo,
        Redo,
        Delete,
        SelectTool,
        RoomTool,
        MeasureTool,
        AddDevice,
        AddDeviceHere,
        AddFloor,
        AddPlan,
        AddPage,
        SetScale,
        TurnFloor,
        Straighten,
        Crop,
        LineUp,
        NextFloor,
        PreviousFloor,
        RenameFloor,
        FloorUp,
        FloorDown,
        DeleteFloor,
        PutAllHere,
        SayRoom,
        Connect,
        TurnRight,
        TurnLeft,
        ChooseAll,
        AlignLeft,
        AlignCentre,
        AlignRight,
        AlignTop,
        AlignMiddle,
        AlignBottom,
        SpaceAcross,
        SpaceDown,
        Find,
        ShowDrawn,
        OpenMenu,
        ToggleList,
        TogglePanel,
        NextThing,
        PreviousThing,
        Enter,
        Back,
        Up,
        Down,
        Left,
        Right,
        FurtherUp,
        FurtherDown,
        FurtherLeft,
        FurtherRight,
    ]
);

/// Where the keys work.
pub const FLOORS: &str = "Floors";
/// Where those work that go from thing to thing.
pub const GROUND: &str = "Ground";

/// Sets up the keys. Call once, at start-up.
pub fn init(cx: &mut App) {
    // Letters are for writing while a field has the keyboard.
    keys::bind(
        cx,
        "Floors && !Input",
        [
            ("f", Box::new(Fit)),
            ("shift-1", Box::new(Fit)),
            ("+", Box::new(ZoomIn)),
            ("=", Box::new(ZoomIn)),
            ("-", Box::new(ZoomOut)),
            ("a", Box::new(AddDevice)),
            ("v", Box::new(SelectTool)),
            ("r", Box::new(RoomTool)),
            ("m", Box::new(MeasureTool)),
            ("t", Box::new(TurnRight)),
            ("shift-t", Box::new(TurnLeft)),
            ("p", Box::new(PutAllHere)),
            ("f2", Box::new(SayRoom)),
            ("delete", Box::new(Delete)),
            ("backspace", Box::new(Back)),
            ("pagedown", Box::new(NextFloor)),
            ("pageup", Box::new(PreviousFloor)),
            ("alt-up", Box::new(FloorUp)),
            ("alt-down", Box::new(FloorDown)),
            ("secondary-a", Box::new(ChooseAll)),
            ("secondary-z", Box::new(Undo)),
            ("secondary-shift-z", Box::new(Redo)),
            ("secondary-y", Box::new(Redo)),
        ],
    );
    keys::bind(cx, FLOORS, [("escape", Box::new(PutBack)), ("secondary-f", Box::new(Find))]);
    keys::bind(
        cx,
        GROUND,
        [
            ("enter", Box::new(Enter)),
            ("tab", Box::new(NextThing)),
            ("shift-tab", Box::new(PreviousThing)),
            ("up", Box::new(Up)),
            ("down", Box::new(Down)),
            ("left", Box::new(Left)),
            ("right", Box::new(Right)),
            ("shift-up", Box::new(FurtherUp)),
            ("shift-down", Box::new(FurtherDown)),
            ("shift-left", Box::new(FurtherLeft)),
            ("shift-right", Box::new(FurtherRight)),
            ("shift-f10", Box::new(OpenMenu)),
            ("menu", Box::new(OpenMenu)),
        ],
    );
}
