//! Everything in the editor that has a name and may have a shortcut.

use gpui_kit::{App, actions};

use crate::keys;

actions!(
    canvas,
    [
        Undo,
        Redo,
        SelectAll,
        Delete,
        Cancel,
        Copy,
        Cut,
        Paste,
        Duplicate,
        Group,
        Ungroup,
        ToggleLock,
        BringToFront,
        SendToBack,
        TidyUp,
        ArrangeInRows,
        AlignLeft,
        AlignCentre,
        AlignRight,
        AlignTop,
        AlignMiddle,
        AlignBottom,
        DistributeAcross,
        DistributeDown,
        Rename,
        Fit,
        ZoomIn,
        ZoomOut,
        ActualSize,
        ZoomToSelection,
        SelectTool,
        LassoTool,
        PanTool,
        ConnectTool,
        NoteTool,
        ZoneTool,
        NudgeLeft,
        NudgeRight,
        NudgeUp,
        NudgeDown,
        ShoveLeft,
        ShoveRight,
        ShoveUp,
        ShoveDown,
        NextDevice,
        PreviousDevice,
        ToggleDevice,
        OpenMenu,
        AddTwin,
        AssignAddresses,
        ToggleIsometric,
        ToggleBlueprint,
        ToggleStressTest,
        ToggleMinimap,
        ToggleGridSnap,
        AddDevice
    ]
);

actions!(
    workbench,
    [
        Find,
        Export,
        Import,
        ToggleLibrary,
        ToggleInspector,
        TogglePanel,
        NextRegion,
        PreviousRegion,
        OpenNexText,
        CompareVersions,
        CheckPath,
        ShowIssues
    ]
);

/// Sets up the editor's shortcuts. Call once, at start-up.
pub fn init(cx: &mut App) {
    keys::bind(
        cx,
        "Canvas",
        [
            ("secondary-z", Box::new(Undo)),
            ("secondary-shift-z", Box::new(Redo)),
            ("secondary-y", Box::new(Redo)),
            ("secondary-a", Box::new(SelectAll)),
            ("secondary-c", Box::new(Copy)),
            ("secondary-x", Box::new(Cut)),
            ("secondary-v", Box::new(Paste)),
            ("secondary-d", Box::new(Duplicate)),
            ("secondary-g", Box::new(Group)),
            ("secondary-shift-g", Box::new(Ungroup)),
            ("secondary-]", Box::new(BringToFront)),
            ("secondary-[", Box::new(SendToBack)),
            ("backspace", Box::new(Delete)),
            ("delete", Box::new(Delete)),
            ("escape", Box::new(Cancel)),
            ("f2", Box::new(Rename)),
            ("2", Box::new(ZoomToSelection)),
            ("v", Box::new(SelectTool)),
            ("q", Box::new(LassoTool)),
            ("h", Box::new(PanTool)),
            ("c", Box::new(ConnectTool)),
            ("t", Box::new(NoteTool)),
            ("r", Box::new(ZoneTool)),
            ("a", Box::new(AddDevice)),
            ("left", Box::new(NudgeLeft)),
            ("right", Box::new(NudgeRight)),
            ("up", Box::new(NudgeUp)),
            ("down", Box::new(NudgeDown)),
            ("shift-left", Box::new(ShoveLeft)),
            ("shift-right", Box::new(ShoveRight)),
            ("shift-up", Box::new(ShoveUp)),
            ("shift-down", Box::new(ShoveDown)),
            ("tab", Box::new(NextDevice)),
            ("shift-tab", Box::new(PreviousDevice)),
            ("enter", Box::new(ToggleDevice)),
            ("shift-f10", Box::new(OpenMenu)),
            ("menu", Box::new(OpenMenu)),
        ],
    );
    // These work from the panels too, but never while typing in a field, because
    // a field handles its own keys first.
    for context in ["Canvas", "Workbench"] {
        keys::bind(
            cx,
            context,
            [
                ("secondary-0", Box::new(Fit)),
                ("secondary-1", Box::new(ActualSize)),
                ("secondary-=", Box::new(ZoomIn)),
                ("secondary-+", Box::new(ZoomIn)),
                ("secondary--", Box::new(ZoomOut)),
                ("secondary-shift-l", Box::new(TidyUp)),
            ],
        );
    }
    keys::bind(
        cx,
        "Workbench",
        [
            ("secondary-z", Box::new(Undo)),
            ("secondary-shift-z", Box::new(Redo)),
            ("secondary-y", Box::new(Redo)),
            ("secondary-f", Box::new(Find)),
            ("secondary-e", Box::new(Export)),
            ("secondary-i", Box::new(Import)),
            ("secondary-b", Box::new(ToggleLibrary)),
            ("secondary-alt-b", Box::new(ToggleInspector)),
            ("secondary-j", Box::new(TogglePanel)),
            ("f6", Box::new(NextRegion)),
            ("shift-f6", Box::new(PreviousRegion)),
        ],
    );
}
