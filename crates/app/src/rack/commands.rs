//! What the keyboard can do here.

use gpui_kit::*;
use nexmap_rack::Feed;

use super::view::RackDesigner;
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
        AddRack
    ]
);

/// Sets up the rack designer's shortcuts. Call once, at start-up.
pub fn init(cx: &mut App) {
    super::space::init(cx);
    keys::bind(
        cx,
        "RackDesigner",
        [("secondary-f", Box::new(Find)), ("escape", Box::new(Cancel)), ("secondary-0", Box::new(Fit))],
    );
    keys::bind(
        cx,
        "RackDesigner && !Input",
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
        if self.dialog.is_some() {
            self.close_dialog(window, cx);
        } else if self.stop_gesture() {
            cx.notify();
        } else if self.placing.is_some() || self.cable_from.is_some() {
            self.disarm(cx);
        } else if self.find.read(cx).focus_handle(cx).is_focused(window) {
            self.find.update(cx, |find, cx| find.set_value("", window, cx));
            self.focus.focus(window, cx);
        } else if self.failure.is_some() {
            self.fail_feed(None, cx);
        } else if self.focus.is_focused(window) {
            self.clear_selection(cx);
        } else {
            self.focus.focus(window, cx);
        }
    }

    fn select_all(&mut self, cx: &mut Context<Self>) {
        let shown = match self.only() {
            Some(index) => self.floor.gear.get(index).cloned().unwrap_or_default(),
            None => self.floor.gear.iter().flatten().cloned().collect(),
        };
        self.session.update(cx, |session, cx| session.select(shown.into_iter().collect(), false, cx));
    }

    /// Puts every shortcut on the screen's outermost element.
    pub(super) fn listen(&self, el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        self.listen_room(el, cx)
            .on_action(cx.listener(|this, _: &Undo, _, cx| this.undo(cx)))
            .on_action(cx.listener(|this, _: &Redo, _, cx| this.redo(cx)))
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| this.select_all(cx)))
            .on_action(cx.listener(|this, _: &Delete, _, cx| this.delete(cx)))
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
            .on_action(cx.listener(|this, _: &MoveUp, _, cx| this.nudge(1, cx)))
            .on_action(cx.listener(|this, _: &MoveDown, _, cx| this.nudge(-1, cx)))
            .on_action(cx.listener(|this, _: &AddRack, window, cx| this.open_templates(window, cx)))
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
