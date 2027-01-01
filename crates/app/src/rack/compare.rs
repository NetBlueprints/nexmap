//! What is drawn on the diagram against what is patched in the racks.

use gpui_kit::{
    component::{Sizable as _, button::Button},
    *,
};
use nexmap_model::{Document, Id};
use nexmap_rack::{
    reconcile::{Line, Settle, State, lines},
    schedules::Scope,
};

use super::view::RackDesigner;
use crate::{
    audio::{self, Sound},
    ui::Tone,
};

pub fn tone(state: State) -> Tone {
    match state {
        State::NotPatched
        | State::OtherPorts
        | State::OtherDevice
        | State::PortInUse
        | State::NotDrawn
        | State::Loose => Tone::Warning,
        State::Agrees => Tone::Good,
        State::Unplugged | State::NotRacked | State::Power | State::Console => Tone::Neutral,
    }
}

/// The lines, and how they add up in words.
pub fn list(document: &Document, scope: Scope) -> (Vec<Line>, String) {
    let lines = lines(document, scope);
    let open = lines.iter().filter(|l| l.state.is_open()).count();
    let agree = lines.iter().filter(|l| l.state == State::Agrees).count();
    let words = match (open, agree) {
        (0, 0) => "Nothing to compare".into(),
        (0, n) => format!("All {n} agree"),
        (open, n) => format!("{open} to settle · {n} agree"),
    };
    (lines, words)
}

impl RackDesigner {
    /// Settles one line, as one step.
    pub fn settle(&mut self, way: &Settle, cx: &mut Context<Self>) {
        self.settle_or_ask(std::slice::from_ref(way), cx);
    }

    /// Says what one line became.
    pub(super) fn settled(&mut self, way: &Settle, done: bool, cx: &mut Context<Self>) {
        if done {
            let (sound, words) = match way {
                Settle::Patch { .. } => (Sound::Connect, "Added the cable."),
                Settle::Draw(_) => (Sound::Connect, "Drawn on the diagram."),
                Settle::UsePorts { .. } => (Sound::Snap, "The link names the ports its cable is in."),
                Settle::GoAlong { .. } => (Sound::Snap, "The link goes to the device its cable goes to."),
                Settle::Join { .. } => (Sound::Snap, "One link is left, with what both of them said."),
                Settle::RemoveLink(_) => (Sound::Disconnect, "Removed the link from the diagram."),
                Settle::RemoveCable(_) => (Sound::Disconnect, "Removed the cable."),
            };
            audio::play(sound, cx);
            self.say_done(words, cx);
        } else {
            // What the list was made from has changed.
            self.think(cx);
        }
    }

    /// Settles every line that can be in the way that adds what is missing.
    pub(super) fn settle_all(&mut self, ways: &[Settle], cx: &mut Context<Self>) {
        self.settle_or_ask(ways, cx);
    }

    pub(super) fn settled_all(&mut self, count: usize, cx: &mut Context<Self>) {
        if count > 0 {
            audio::play(Sound::Success, cx);
            let words = if count == 1 { "1 line".into() } else { format!("{count} lines") };
            self.say_done(format!("Settled {words}."), cx);
        }
    }

    pub(super) fn settle_button(
        this: &WeakEntity<Self>,
        row: usize,
        place: usize,
        way: &Settle,
        about: &str,
    ) -> Button {
        let (this, way) = (this.clone(), way.clone());
        Button::new(ElementId::Name(format!("rack-settle-{row}-{place}").into()))
            .outline()
            .xsmall()
            .label(way.label())
            .accessibility_label(format!("{}: {about}", way.label()))
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                let _ = this.update(cx, |this, cx| this.settle(&way, cx));
            })
    }
}

/// The first way of each open line, where that adds something or puts it right.
/// Removing is never done to several at once.
pub fn additions(lines: &[Line]) -> Vec<Settle> {
    let adds = |w: &&Settle| {
        matches!(w, Settle::Patch { .. } | Settle::Draw(_) | Settle::UsePorts { .. } | Settle::GoAlong { .. })
    };
    lines.iter().filter_map(|l| l.ways.first()).filter(adds).cloned().collect()
}

/// What a line is about, to select when it is pressed.
pub fn objects(document: &Document, line: &Line) -> Vec<Id> {
    if !line.cables.is_empty() {
        return line.cables.clone();
    }
    let link = line.link.as_ref().and_then(|l| document.links.get(l.as_str()));
    link.map(|l| vec![l.source_id.clone(), l.target_id.clone()]).unwrap_or_default()
}
