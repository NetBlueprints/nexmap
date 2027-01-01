//! What the keyboard can do here.

use gpui_kit::*;
use nexmap_rack::{Feed, notes::Written};

use super::view::{RackDesigner, Schedule};
use crate::{
    audio::{self, Sound},
    keys,
};

actions!(
    rack,
    [
        Undo,
        Redo,
        SelectAll,
        Delete,
        Unmount,
        Cancel,
        Confirm,
        Find,
        Fit,
        ZoomIn,
        ZoomOut,
        FlipSide,
        ToggleRow,
        ToggleNames,
        ToggleCables,
        ToggleHalf,
        FailA,
        FailB,
        SelectUp,
        SelectDown,
        ExtendUp,
        ExtendDown,
        RackLeft,
        RackRight,
        MoveUp,
        MoveDown,
        AddRack,
        NewArea,
        FocusArea,
        FoldArea,
        ShowOverview,
        ShowRooms,
        MoveToRoom,
        Rename,
        OpenMenu,
        Copy,
        Paste,
        Duplicate,
        CloneRack,
        UseCableTool,
        ConnectPorts,
        ShowKinds,
        ContinueRun,
        AddNote,
        AddTitleBlock,
        AddLegend,
        NoteLeft,
        NoteRight,
        PasteParts,
        PatchFromDiagram,
        WirePanel,
        EditPorts,
        EstimateLengths,
        EstimateAnew,
        NumberCables,
        ShowCables,
        ShowCords,
        ShowStrips,
        ShowMaterials,
        ShowAreas,
        ShowBetween,
        ShowCompare,
        WhatHelps
    ]
);

/// Sets up the rack designer's shortcuts. Call once, at start-up.
pub fn init(cx: &mut App) {
    super::space::init(cx);
    keys::bind(cx, "RackDesigner", [("escape", Box::new(Cancel))]);
    // Behind a window these would change what one does not look at.
    keys::bind(
        cx,
        "RackDesigner && !RackDialog",
        [("secondary-f", Box::new(Find)), ("secondary-0", Box::new(Fit))],
    );
    keys::bind(
        cx,
        "RackDesigner && !Input && !RackDialog",
        [
            ("secondary-z", Box::new(Undo)),
            ("secondary-shift-z", Box::new(Redo)),
            ("secondary-y", Box::new(Redo)),
            ("secondary-=", Box::new(ZoomIn)),
            ("secondary--", Box::new(ZoomOut)),
        ],
    );
    keys::bind(
        cx,
        "RackStage",
        [
            ("secondary-a", Box::new(SelectAll)),
            ("delete", Box::new(Delete)),
            ("backspace", Box::new(Delete)),
            ("u", Box::new(Unmount)),
            ("enter", Box::new(Confirm)),
            ("/", Box::new(Find)),
            ("f", Box::new(FlipSide)),
            ("v", Box::new(ToggleRow)),
            ("n", Box::new(ToggleNames)),
            ("c", Box::new(ToggleCables)),
            ("h", Box::new(ToggleHalf)),
            ("a", Box::new(FailA)),
            ("b", Box::new(FailB)),
            ("up", Box::new(SelectUp)),
            ("down", Box::new(SelectDown)),
            ("shift-up", Box::new(ExtendUp)),
            ("shift-down", Box::new(ExtendDown)),
            ("left", Box::new(RackLeft)),
            ("right", Box::new(RackRight)),
            ("alt-up", Box::new(MoveUp)),
            ("alt-down", Box::new(MoveDown)),
            ("shift-a", Box::new(AddRack)),
            ("shift-g", Box::new(NewArea)),
            ("g", Box::new(FocusArea)),
            ("t", Box::new(FoldArea)),
            ("o", Box::new(ShowOverview)),
            ("r", Box::new(ShowRooms)),
            ("m", Box::new(MoveToRoom)),
            ("f2", Box::new(Rename)),
            ("shift-f10", Box::new(OpenMenu)),
            ("menu", Box::new(OpenMenu)),
            ("secondary-c", Box::new(Copy)),
            ("secondary-v", Box::new(Paste)),
            ("secondary-d", Box::new(Duplicate)),
            ("w", Box::new(UseCableTool)),
            ("p", Box::new(ConnectPorts)),
            ("e", Box::new(EditPorts)),
            ("k", Box::new(ShowKinds)),
            (".", Box::new(ContinueRun)),
            ("shift-n", Box::new(AddNote)),
            ("alt-left", Box::new(NoteLeft)),
            ("alt-right", Box::new(NoteRight)),
        ],
    );
}

impl RackDesigner {
    pub(super) fn undo(&mut self, cx: &mut Context<Self>) {
        if self.session.update(cx, |session, cx| session.undo(cx)) {
            audio::play(Sound::Undo, cx);
        }
    }

    pub(super) fn redo(&mut self, cx: &mut Context<Self>) {
        if self.session.update(cx, |session, cx| session.redo(cx)) {
            audio::play(Sound::Redo, cx);
        }
    }

    /// Escape undoes the most recent intention: the dialog, the gesture, what
    /// is in the hand, then the selection.
    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.renaming.is_some() {
            self.finish_naming(false, window, cx);
        } else if self.is_typing_stock() {
            self.leave_stock(window, cx);
        } else if self.asking.is_some() {
            self.drop_question(window, cx);
        } else if self.deciding.is_some() {
            self.drop_matter(window, cx);
        } else if self.dialog.is_some() {
            self.close_dialog(window, cx);
        } else if let super::view::Gesture::Note { id, was, .. } = self.gesture.clone() {
            self.stop_gesture();
            let moved = self.document().objects.get(id.as_str()).is_some_and(|o| o.bounds() != was);
            self.session.update(cx, |session, cx| {
                session.finish_drag();
                // The whole drag is one step, if it moved the note at all.
                if moved {
                    session.undo(cx);
                }
            });
        } else if self.stop_gesture() {
            cx.notify();
        } else if self.placing.is_some() || self.cable_from.is_some() {
            self.disarm(cx);
        } else if self.cable_tool {
            self.use_cable_tool(false, cx);
        } else if self.find.read(cx).focus_handle(cx).is_focused(window) {
            self.find.update(cx, |find, cx| find.set_value("", window, cx));
            self.focus.focus(window, cx);
        } else if self.failure.is_some() {
            self.fail_feed(None, cx);
        } else if self.zone.is_some() && self.focus.is_focused(window) && self.nothing_chosen(cx) {
            self.look_at_area(None, cx);
        } else if self.put_back_field(window, cx) {
            self.focus.focus(window, cx);
        } else if self.document().racks.is_empty() && !self.alone && self.nothing_chosen(cx) {
            cx.emit(super::view::RackEvent::GoBack);
        } else if self.focus.is_focused(window) {
            self.clear_selection(cx);
        } else {
            self.focus.focus(window, cx);
        }
    }

    fn nothing_chosen(&self, cx: &App) -> bool {
        self.area.is_none()
            && self.picked.is_empty()
            && self.cable.is_none()
            && self.note.is_none()
            && self.session.read(cx).selection().is_empty()
    }

    fn select_all(&mut self, cx: &mut Context<Self>) {
        let shown = match self.only() {
            Some(index) => self.floor.gear.get(index).cloned().unwrap_or_default(),
            None => {
                let shown = self.floor.gear.iter().enumerate().filter(|(i, _)| self.sees(*i));
                shown.flat_map(|(_, gear)| gear).cloned().collect()
            }
        };
        self.session.update(cx, |session, cx| session.select(shown.into_iter().collect(), false, cx));
    }

    /// Puts every shortcut on the screen's outermost element.
    pub(super) fn listen(&self, el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        self.listen_room(el, cx)
            .on_action(cx.listener(|this, _: &Undo, _, cx| this.undo(cx)))
            .on_action(cx.listener(|this, _: &Redo, _, cx| this.redo(cx)))
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| this.select_all(cx)))
            .on_action(cx.listener(|this, _: &Delete, window, cx| match this.area.clone() {
                Some(Some(place)) => this.delete_room(&place, window, cx),
                Some(None) => this.refuse("These racks have no room, so there is none to delete.", cx),
                None => this.delete(cx),
            }))
            .on_action(cx.listener(|this, _: &Unmount, _, cx| this.unmount_selection(cx)))
            .on_action(cx.listener(|this, _: &Cancel, window, cx| this.cancel(window, cx)))
            .on_action(cx.listener(|this, _: &Confirm, _, cx| {
                if this.placing.is_some() {
                    this.put_down(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Find, window, cx| {
                this.find.update(cx, |find, cx| find.focus(window, cx));
            }))
            .on_action(cx.listener(|this, _: &Fit, _, cx| this.refit(cx)))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.zoom(1.25, None, cx)))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.zoom(0.8, None, cx)))
            .on_action(cx.listener(|this, _: &FlipSide, _, cx| this.show_side(this.side.opposite(), cx)))
            .on_action(cx.listener(|this, _: &ToggleRow, _, cx| this.show_single(!this.single, cx)))
            .on_action(cx.listener(|this, _: &ToggleNames, _, cx| {
                this.names = !this.names;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleCables, _, cx| {
                this.cables = !this.cables;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleHalf, _, cx| {
                use nexmap_rack::Width;
                if let Some(placing) = &this.placing {
                    let half = placing.width == Width::Full;
                    this.set_width(if half { Width::Left } else { Width::Full }, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &FailA, _, cx| this.fail_feed(Some(Feed::A), cx)))
            .on_action(cx.listener(|this, _: &FailB, _, cx| this.fail_feed(Some(Feed::B), cx)))
            .on_action(cx.listener(|this, _: &SelectUp, _, cx| this.step(1, false, cx)))
            .on_action(cx.listener(|this, _: &SelectDown, _, cx| this.step(-1, false, cx)))
            .on_action(cx.listener(|this, _: &ExtendUp, _, cx| this.step(1, true, cx)))
            .on_action(cx.listener(|this, _: &ExtendDown, _, cx| this.step(-1, true, cx)))
            .on_action(cx.listener(|this, _: &RackLeft, _, cx| this.step_across(-1, cx)))
            .on_action(cx.listener(|this, _: &RackRight, _, cx| this.step_across(1, cx)))
            .on_action(cx.listener(|this, _: &MoveUp, _, cx| {
                if !this.nudge_note(0., -10., cx) {
                    this.nudge(1, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &MoveDown, _, cx| {
                if !this.nudge_note(0., 10., cx) {
                    this.nudge(-1, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &NoteLeft, _, cx| {
                if !this.nudge_note(-10., 0., cx) {
                    this.shift_along(-1, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &NoteRight, _, cx| {
                if !this.nudge_note(10., 0., cx) {
                    this.shift_along(1, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &AddRack, window, cx| this.open_templates(window, cx)))
            .on_action(cx.listener(|this, _: &NewArea, window, cx| this.open_new_area(window, cx)))
            .on_action(cx.listener(|this, _: &FocusArea, _, cx| this.toggle_focus(cx)))
            .on_action(cx.listener(|this, _: &FoldArea, _, cx| this.toggle_fold(cx)))
            .on_action(cx.listener(|this, _: &ShowOverview, _, cx| this.toggle_overview(cx)))
            .on_action(cx.listener(|this, _: &ShowRooms, window, cx| this.open_rooms(window, cx)))
            .on_action(cx.listener(|this, _: &MoveToRoom, window, cx| this.open_move(window, cx)))
            .on_action(cx.listener(|this, _: &Rename, window, cx| this.rename(window, cx)))
            .on_action(cx.listener(|this, _: &OpenMenu, window, cx| this.open_menu(window, cx)))
            .on_action(cx.listener(|this, _: &ShowAreas, _, cx| this.open_list(Schedule::Areas, cx)))
            .on_action(cx.listener(|this, _: &ShowBetween, _, cx| this.open_list(Schedule::Between, cx)))
            .on_action(cx.listener(|this, _: &Copy, _, cx| this.copy(cx)))
            .on_action(cx.listener(|this, _: &Paste, _, cx| this.paste(cx)))
            .on_action(cx.listener(|this, _: &Duplicate, _, cx| this.duplicate(cx)))
            .on_action(cx.listener(|this, _: &CloneRack, _, cx| this.clone_rack(cx)))
            .on_action(cx.listener(|this, _: &UseCableTool, _, cx| this.use_cable_tool(!this.cable_tool, cx)))
            .on_action(cx.listener(|this, _: &ConnectPorts, window, cx| this.open_ports(window, cx)))
            .on_action(cx.listener(|this, _: &EditPorts, _, cx| this.edit_ports(cx)))
            .on_action(cx.listener(|this, _: &ShowKinds, _, cx| this.open_kinds(!this.kinds_open, cx)))
            .on_action(cx.listener(|this, _: &ContinueRun, _, cx| this.continue_run(1, cx)))
            .on_action(cx.listener(|this, _: &AddNote, window, cx| this.add_note(window, cx)))
            .on_action(cx.listener(|this, _: &AddTitleBlock, _, cx| {
                this.write_note(Written::TitleBlock, cx);
            }))
            .on_action(cx.listener(|this, _: &AddLegend, _, cx| this.write_note(Written::Legend, cx)))
            .on_action(cx.listener(|this, _: &PasteParts, window, cx| this.open_parts_list(window, cx)))
            .on_action(cx.listener(|this, _: &PatchFromDiagram, window, cx| this.open_patch(window, cx)))
            .on_action(cx.listener(|this, _: &WirePanel, _, cx| this.wire_selected(cx)))
            .on_action(cx.listener(|this, _: &EstimateLengths, _, cx| this.estimate_lengths(cx)))
            .on_action(cx.listener(|this, _: &EstimateAnew, window, cx| this.open_lengths(window, cx)))
            .on_action(cx.listener(|this, _: &NumberCables, window, cx| this.open_numbers(window, cx)))
            .on_action(cx.listener(|this, _: &ShowCables, _, cx| this.open_list(Schedule::Cables, cx)))
            .on_action(cx.listener(|this, _: &ShowCords, _, cx| this.open_list(Schedule::Cords, cx)))
            .on_action(cx.listener(|this, _: &ShowStrips, _, cx| this.open_list(Schedule::Sources, cx)))
            .on_action(cx.listener(|this, _: &ShowMaterials, _, cx| this.open_list(Schedule::Materials, cx)))
            .on_action(cx.listener(|this, _: &WhatHelps, window, cx| this.ask_what_helps(window, cx)))
            .on_action(cx.listener(|this, _: &ShowCompare, _, cx| this.open_list(Schedule::Compare, cx)))
    }

    /// Opens one of the lists. Without a rack there is nothing to list.
    fn open_list(&mut self, list: Schedule, cx: &mut Context<Self>) {
        if self.floor.racks.is_empty() && list != Schedule::Areas {
            return self.refuse("Add a rack first. Its lists are made from what is in it.", cx);
        }
        self.show_schedule(Some(list), cx);
    }

    /// Opens the ports and parts of the device that is selected.
    fn edit_ports(&mut self, cx: &mut Context<Self>) {
        match self.chosen(cx).as_slice() {
            [one] => {
                let id = one.id.clone();
                self.keep_fields(cx);
                cx.emit(super::view::RackEvent::EditPorts(id));
            }
            _ => self.refuse("Select one device first, then open its ports and parts.", cx),
        }
    }

    /// Wires the faces of the patch panel that is selected.
    fn wire_selected(&mut self, cx: &mut Context<Self>) {
        let chosen = self.chosen(cx);
        let panel = chosen.iter().find(|d| nexmap_rack::gear::passes_through(&d.device_type));
        match panel.map(|d| d.id.clone()) {
            Some(id) => self.wire_faces(&id, cx),
            None => self.refuse("Select a patch panel first.", cx),
        }
    }

    fn step(&mut self, up: i32, add: bool, cx: &mut Context<Self>) {
        if self.placing.is_some() {
            self.move_aim(up, 0, cx);
        } else {
            self.step_selection(up < 0, add, cx);
        }
    }

    fn step_across(&mut self, by: isize, cx: &mut Context<Self>) {
        if self.placing.is_some() {
            self.move_aim(0, by, cx);
        } else {
            self.step_rack(by, cx);
        }
    }
}
