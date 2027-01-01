//! Joining two ports that take something in between: one question, where the cable was let
//! go or in the window that is open already, and what follows from the answer.

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        menu::{DropdownMenu as _, PopupMenuItem},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::{
    LengthUnit,
    fit::{Answer, Between, Case, Way, cable, cable::Family},
};
use nexmap_model::{CableKind, Document, Id, PortRef};
use nexmap_rack::{
    cabling::ConnectError,
    joining::{
        self, AS_IS, Joined, ask, colour_by_kind, join, join_all, remembered, settle, settle_all, unsettled,
    },
    moves::move_all,
    reconcile::Settle,
};

use super::{
    bits::{section, tool},
    connect::Moving,
    dialogs::Dialog,
    inspector::count_up,
    view::RackDesigner,
};
use crate::{
    audio::{self, Sound},
    theme::Signal,
    ui::{Tone, eyebrow},
    ways,
};

/// What the answer is for.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum For {
    /// New cables, with the label the first one gets, from the window with the lists or not.
    Join { pairs: Vec<(PortRef, PortRef)>, label: String },
    /// An end of a cable that goes to another port.
    Move { moving: Moving, to: PortRef },
    /// Lines of the comparison that are settled together.
    Settle(Vec<Settle>),
}

/// A question that waits for an answer.
pub(super) struct Asking {
    between: Between,
    what: For,
    chosen: usize,
    /// Do the same without asking from now on, in this design.
    again: bool,
    /// Where the pointer let go, in the window.
    at: gpui_kit::Point<Pixels>,
    focus: FocusHandle,
    focused: bool,
}

/// What a card over the racks is made of, besides what stands in it.
pub(super) struct Card<'a> {
    pub id: &'static str,
    pub close: &'static str,
    pub title: &'static str,
    /// Where the pointer let go, in the window.
    pub at: gpui_kit::Point<Pixels>,
    /// The ports it is about. They stay in sight where there is room, the first above all.
    pub ports: Vec<PortRef>,
    pub height: f32,
    pub focus: &'a FocusHandle,
    pub keys: fn(&mut RackDesigner, &KeyDownEvent, &mut Window, &mut Context<RackDesigner>),
    pub drop: fn(&mut RackDesigner, &mut Window, &mut Context<RackDesigner>),
}

/// Where a card of this size goes: as near to the pointer as it can without lying over the ports, or
/// at least not over the first ones.
fn beside(
    (wide, tall): (f32, f32),
    (width, height): (f32, f32),
    (x, y): (f32, f32),
    ports: &[Bounds<f32>],
) -> (f32, f32) {
    const GAP: f32 = 14.;
    let most = |whole: f32, own: f32| (whole - own - 12.).max(12.);
    let side = if x + 28. + width < wide { x + 28. } else { x - 28. - width };
    let near = (side.clamp(12., most(wide, width)), (y - height * 0.35).clamp(12., most(tall, height)));
    let (mut across, mut down) =
        (vec![near.0, 12., most(wide, width)], vec![near.1, 12., most(tall, height)]);
    for port in ports {
        let (right, foot) = (port.origin.x + port.size.width, port.origin.y + port.size.height);
        across.extend([right + GAP, port.origin.x - GAP - width].map(|x| x.clamp(12., most(wide, width))));
        down.extend([foot + GAP, port.origin.y - GAP - height].map(|y| y.clamp(12., most(tall, height))));
    }
    let hides = |(left, top): (f32, f32)| {
        ports.iter().fold(0u32, |all, port| {
            let is_over = left < port.origin.x + port.size.width + 6.
                && left + width > port.origin.x - 6.
                && top < port.origin.y + port.size.height + 6.
                && top + height > port.origin.y - 6.;
            all * 2 + u32::from(is_over)
        })
    };
    // In a narrow window it keeps to an edge, so that the rest is free on one side of it.
    let is_adrift = |left: f32| wide < width * 3. && left > 12. && left < most(wide, width);
    let far = |(left, top): (f32, f32)| (left - near.0).hypot(top - near.1);
    let places = across.iter().flat_map(|left| down.iter().map(|top| (*left, *top)));
    let rank = |at: (f32, f32)| (hides(at), is_adrift(at.0));
    places.min_by(|a, b| rank(*a).cmp(&rank(*b)).then(far(*a).total_cmp(&far(*b)))).unwrap_or(near)
}

impl RackDesigner {
    /// Whether a question is on the screen. Used by tests.
    pub fn is_asking(&self) -> bool {
        self.asking.is_some() || self.deciding.is_some()
    }

    fn question(
        &mut self,
        document: &Document,
        a: &PortRef,
        b: &PortRef,
        what: For,
        cx: &mut Context<Self>,
    ) -> bool {
        let Answer::Between(between) = ask(document, a, b, self.unit) else { return false };
        if remembered(document, between.case).is_some() {
            return false;
        }
        self.asking = Some(Asking {
            between,
            what,
            chosen: 0,
            again: false,
            at: self.pointer,
            focus: cx.focus_handle(),
            focused: false,
        });
        self.run = None;
        audio::play(Sound::Open, cx);
        cx.notify();
        true
    }

    /// Joins pairs of ports, and asks first if something belongs in between. `more` says the
    /// cables have labels that count up from this one. Returns the cables, or `None` when
    /// there is a question, or a reason why not.
    pub(super) fn join_pairs(
        &mut self,
        pairs: Vec<(PortRef, PortRef)>,
        label: String,
        key: Option<&'static str>,
        cx: &mut Context<Self>,
    ) -> Option<Vec<Id>> {
        let document = self.fitted_out(pairs.iter().flat_map(|(a, b)| [a, b]));
        if key.is_none() {
            // The first pair that needs something speaks for the rest: a run is of one kind.
            let first = pairs.iter().find(|(a, b)| {
                nexmap_rack::cabling::check_connect(&document, a, b).is_ok()
                    && matches!(ask(&document, a, b, self.unit), Answer::Between(b)
                        if remembered(&document, b.case).is_none())
            });
            if let Some((a, b)) = first.cloned() {
                let what = For::Join { pairs, label };
                self.question(&document, &a, &b, what, cx);
                return None;
            }
        }
        self.make(pairs, label, key, None, cx)
    }

    /// `keep` is an answer to go by from now on.
    fn make(
        &mut self,
        pairs: Vec<(PortRef, PortRef)>,
        label: String,
        key: Option<&'static str>,
        keep: Option<(Case, &'static str)>,
        cx: &mut Context<Self>,
    ) -> Option<Vec<Id>> {
        let last = pairs.last().cloned()?;
        let (colour, by_kind, unit) = (self.cable_colour.clone(), self.new_colours(cx), self.unit);
        let step = if pairs.len() == 1 { "Connect ports" } else { "Connect several ports" };
        let (outfits, mut given) = (self.outfits.borrow().clone(), Vec::new());
        let made = self.attempt(step, cx, |d| {
            given = super::view::fit_out(d, &outfits, pairs.iter().flat_map(|(a, b)| [a, b]));
            let done = match pairs.as_slice() {
                [(a, b)] => join_one(d, a, b, key, &colour, unit)?,
                many => join_many(d, many, key, &colour, unit)?,
            };
            if !label.is_empty() {
                for (i, id) in done.cables.iter().enumerate() {
                    d.rack_cables.update(id.as_str(), |c| c.label = Some(count_up(&label, i)));
                }
            }
            if let Some(colours) = &by_kind {
                colour_by_kind(d, &done.cables, colours);
            }
            keep_answer(d, keep);
            Ok::<_, ConnectError>(done)
        })?;
        audio::play(Sound::Connect, cx);
        self.edited(cx);
        self.made = made.cables.len();
        // A run goes on from two ports that are joined by one cable.
        let joined = |a: &PortRef, b: &PortRef| {
            self.document().rack_cables.iter().any(|c| c.a_end == *a && c.b_end == *b)
        };
        if joined(&last.0, &last.1) {
            self.start_run(last.0, last.1, key);
        }
        self.notice = None;
        self.tell(&made, pairs.len(), cx);
        let first = given.first().and_then(|id| self.floor.device(id));
        if self.notice.is_none()
            && let Some((name, kind)) = first.map(|d| (d.name.clone(), d.device_type.clone()))
            && !self.outfitted.contains(&kind)
            && !made.cables.first().is_some_and(|c| self.ends_at_a_panel(c).is_some())
        {
            self.outfitted.push(kind);
            let who = if given.len() > 1 { format!("{name} and the other end") } else { name };
            self.say_done(
                format!(
                    "Connected. {who} got the usual ports of its kind. To change them, choose it and press E."
                ),
                cx,
            );
        }
        Some(made.cables)
    }

    /// Says what was added besides the cable, and what to know of it.
    fn tell(&mut self, made: &Joined, pairs: usize, cx: &mut Context<Self>) {
        let first = made.cables.first().and_then(|id| self.document().rack_cables.get(id.as_str()));
        let ends = first.and_then(|c| {
            let port = |end: &PortRef| {
                let device = self.floor.device(&end.device_id)?;
                Some((device, device.interface(end.iface_id.as_str())?))
            };
            Some((port(&c.a_end)?, port(&c.b_end)?))
        });
        let caution = ends.and_then(|(a, b)| nexmap_engine::fit::between::caution_of(a, b));
        if let Some(caution) = caution.filter(|_| pairs == 1) {
            self.say_done(format!("Connected. {caution}"), cx);
            if let Some(notice) = &mut self.notice {
                notice.tone = Tone::Warning;
            }
            return;
        }
        if let Some(converter) = &made.converter {
            let name = self.floor.device(converter).map_or(String::new(), |d| d.name.clone());
            let words = match made.homeless {
                true => format!(
                    "Added {name}. There is no free place for it in the rack, so put it in one yourself."
                ),
                false => format!("Added {name} beside the gear, with a cable to each side."),
            };
            self.say_done(words, cx);
            return;
        }
        let modules = first.map_or(0, |c| {
            [&c.a_end, &c.b_end]
                .into_iter()
                .filter(|end| {
                    self.floor
                        .device(&end.device_id)
                        .and_then(|d| d.interface(end.iface_id.as_str()))
                        .is_some_and(|p| p.module.is_some())
                })
                .count()
        });
        if modules > 0 && pairs == 1 {
            let words = if modules == 1 {
                "Added the module and the cable."
            } else {
                "Added both modules and the cable."
            };
            self.say_done(words, cx);
        }
    }

    /// The case a patch of the comparison raises, if it does.
    fn settle_needs(&self, document: &Document, way: &Settle) -> Option<Case> {
        let Settle::Patch { a, b, .. } = way else { return None };
        nexmap_rack::cabling::check_connect(document, a, b).ok()?;
        match ask(document, a, b, self.unit) {
            Answer::Between(b) if remembered(document, b.case).is_none() => Some(b.case),
            _ => None,
        }
    }

    /// Settles lines of the comparison, and asks first if a cable takes something in between.
    pub(super) fn settle_or_ask(&mut self, ways: &[Settle], cx: &mut Context<Self>) {
        let document = self.document().clone();
        let first = ways.iter().find(|w| self.settle_needs(&document, w).is_some());
        if let Some(Settle::Patch { a, b, .. }) = first.cloned() {
            self.question(&document, &a, &b, For::Settle(ways.to_vec()), cx);
        } else {
            self.settle_with(ways, None, None, cx);
        }
    }

    fn settle_with(
        &mut self,
        ways: &[Settle],
        key: Option<&'static str>,
        keep: Option<(Case, &'static str)>,
        cx: &mut Context<Self>,
    ) {
        let (colour, by_kind, unit) = (self.cable_colour.clone(), self.new_colours(cx), self.unit);
        let one = |d: &mut Document, way: &Settle| -> Result<(), String> {
            let Settle::Patch { a, b, label } = way else {
                return nexmap_rack::schedules::settle_line(d, way, &colour, unit).map_err(|e| e.to_string());
            };
            let made = join_one(d, a, b, key, &colour, unit).map_err(|e| e.to_string())?;
            for id in &made.cables {
                d.rack_cables.update(id.as_str(), |c| c.label = Some(label.clone()));
            }
            if let Some(colours) = &by_kind {
                colour_by_kind(d, &made.cables, colours);
            }
            Ok(())
        };
        if let [way] = ways {
            let done = self.attempt(way.label(), cx, |d| {
                one(d, way)?;
                keep_answer(d, keep);
                Ok::<_, String>(())
            });
            return self.settled(way, done.is_some(), cx);
        }
        let mut count = 0;
        self.edit("Settle the differences", cx, |d| {
            // Two lines may want one port. The second is left for a person.
            count = ways.iter().filter(|w| one(d, w).is_ok()).count();
            keep_answer(d, keep);
        });
        self.settled_all(count, cx);
    }

    /// The colours new cables get by their kind, unless a colour was chosen for them.
    pub(super) fn new_colours(&self, cx: &App) -> Option<joining::Colours> {
        (!self.own_colour)
            .then(|| crate::settings::with(cx, |s| s.kind_colours.then(|| s.cable_colours())))
            .flatten()
    }

    /// Asks what goes in between before an end of a cable moves to a port that needs it.
    /// Returns whether there is a question.
    pub(super) fn ask_to_move(&mut self, moving: &Moving, to: &PortRef, cx: &mut Context<Self>) -> bool {
        let document = self.fitted_out([to]);
        let Some(cable) = document.rack_cables.get(moving.cable.as_str()) else { return false };
        let far = moving.plug.of(cable).1.clone();
        // Where the cable alone is right it keeps what it is.
        let needs = matches!(ask(&document, to, &far, self.unit), Answer::Between(b) if b.case.is_needed());
        needs
            && nexmap_rack::cabling::check_move(&document, moving.cable.as_str(), moving.plug, to).is_ok()
            && self.question(&document, to, &far, For::Move { moving: moving.clone(), to: to.clone() }, cx)
    }

    /// Chooses an answer of the question on the screen, by its key. Used by tests and
    /// pictures too.
    pub fn choose_way(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(asking) = &mut self.asking
            && let Some(at) = ways::answers(&asking.between).iter().position(|a| a.key == key)
        {
            asking.chosen = at;
            cx.notify();
        }
    }

    pub(super) fn drop_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.asking.take().is_some() {
            audio::play(Sound::Close, cx);
            let focus = if self.dialog.is_some() { &self.dialog_focus } else { &self.focus };
            focus.focus(window, cx);
            cx.notify();
        }
    }

    /// Does what was chosen, as one step.
    pub fn answer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(asking) = self.asking.take() else { return };
        let answers = ways::answers(&asking.between);
        let Some(key) = answers.get(asking.chosen).map(|a| a.key) else { return };
        let keep = asking.again.then_some((asking.between.case, key));
        match asking.what {
            For::Join { pairs, label } => {
                let made = self.make(pairs, label, Some(key), keep, cx);
                if let (Some([one]), None) = (made.as_deref(), &self.dialog) {
                    self.choose_cable(one.clone(), cx);
                }
            }
            For::Settle(ways) => self.settle_with(&ways, Some(key), keep, cx),
            For::Move { moving, to } => {
                let unit = self.unit;
                let outfits = self.outfits.borrow().clone();
                let moved = self.attempt("Move cable end", cx, |d| {
                    super::view::fit_out(d, &outfits, [&to]);
                    let went = move_all(d, &[(moving.cable.clone(), moving.plug, to)], unit)?;
                    keep_answer(d, keep);
                    settle_all(d, std::slice::from_ref(&moving.cable), key, unit)?;
                    Ok::<_, ConnectError>(went)
                });
                if let Some(went) = moved {
                    audio::play(Sound::Connect, cx);
                    self.edited(cx);
                    // With a converter in between there are two cables, and this one is gone.
                    if self.document().rack_cables.contains(moving.cable.as_str()) {
                        self.choose_cable(moving.cable, cx);
                        self.tell_move(went, None, cx);
                    }
                }
            }
        }
        if matches!(self.dialog, Some(Dialog::Ports(_))) {
            self.next_pair(window, cx);
        }
        let focus = if self.dialog.is_some() { &self.dialog_focus } else { &self.focus };
        focus.focus(window, cx);
        cx.notify();
    }

    fn question_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(asking) = &mut self.asking else { return };
        let last = ways::answers(&asking.between).len() - 1;
        match event.keystroke.key.as_str() {
            "down" | "right" => asking.chosen = if asking.chosen == last { 0 } else { asking.chosen + 1 },
            "up" | "left" => asking.chosen = asking.chosen.checked_sub(1).unwrap_or(last),
            "enter" if asking.focus.is_focused(window) => {
                cx.stop_propagation();
                return self.answer(window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// The question itself: why, the answers, and whether to go on like this.
    fn render_question(&self, asking: &Asking, cx: &mut Context<Self>) -> Div {
        let answers = ways::answers(&asking.between);
        let count = match &asking.what {
            For::Join { pairs, .. } => pairs.len(),
            For::Move { .. } => 1,
            For::Settle(ways) => {
                let document = self.document();
                let case = asking.between.case;
                let same = |w: &&Settle| self.settle_needs(document, w).is_some_and(|c| c == case);
                ways.iter().filter(same).count()
            }
        };
        let this = cx.entity().downgrade();
        let choose = move |at: usize, _: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                if let Some(asking) = &mut this.asking {
                    asking.chosen = at;
                    audio::play(Sound::Select, cx);
                    cx.notify();
                }
            });
        };
        div()
            .flex()
            .flex_col()
            .gap_2p5()
            .child(div().text_sm().child(asking.between.why()))
            .when(count > 1, |el| {
                el.child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(format!("The answer is for all {count} cables.")),
                )
            })
            .child(ways::list("rack-way", &answers, asking.chosen, choose, cx))
    }

    /// Whether to go on like this. It stays in sight when the answers have to be scrolled.
    fn render_again(&self, asking: &Asking, cx: &mut Context<Self>) -> Checkbox {
        Checkbox::new("rack-way-again")
            .debug_selector(|| "rack-way-again".into())
            .checked(asking.again)
            .label("Do this from now on in this design, and do not ask")
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                if let Some(asking) = &mut this.asking {
                    asking.again = *on;
                    cx.notify();
                }
            }))
    }

    fn question_buttons(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .justify_end()
            .gap_2()
            .child(
                Button::new("rack-way-cancel")
                    .debug_selector(|| "rack-way-cancel".into())
                    .outline()
                    .small()
                    .label("Cancel")
                    .on_click(cx.listener(|this, _, window, cx| this.drop_question(window, cx))),
            )
            .child(
                Button::new("rack-way-go")
                    .debug_selector(|| "rack-way-go".into())
                    .primary()
                    .small()
                    .label("Connect")
                    .on_click(cx.listener(|this, _, window, cx| this.answer(window, cx))),
            )
    }

    /// The question in place of what the open window shows.
    pub(super) fn question_in_dialog(&self, cx: &mut Context<Self>) -> Option<(AnyElement, AnyElement)> {
        let asking = self.asking.as_ref()?;
        let body = div()
            .id("rack-question")
            .track_focus(&asking.focus)
            .on_key_down(cx.listener(Self::question_key))
            .child(self.render_question(asking, cx))
            .child(div().pt_3().child(self.render_again(asking, cx)));
        Some((body.into_any_element(), self.question_buttons(cx).into_any_element()))
    }

    /// Hands the keyboard to a question that has just opened.
    pub(super) fn attend_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(asking) = &mut self.asking
            && !asking.focused
        {
            asking.focused = true;
            asking.focus.focus(window, cx);
        }
    }

    /// The card where the cable was let go.
    pub(super) fn render_question_card(&self, cx: &mut Context<Self>) -> Option<Div> {
        let asking = self.asking.as_ref().filter(|_| self.dialog.is_none())?;
        let border = cx.theme().border;
        let body = div()
            .id("rack-question-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px_3p5()
            .py_2()
            .child(self.render_question(asking, cx));
        let foot = div()
            .flex_none()
            .px_3p5()
            .pb_3()
            .pt_2()
            .flex()
            .flex_col()
            .gap_2p5()
            .border_t_1()
            .border_color(border)
            .child(self.render_again(asking, cx))
            .child(self.question_buttons(cx));
        let card = Card {
            id: "rack-question",
            close: "rack-way-close",
            title: "What goes in between?",
            at: asking.at,
            ports: match &asking.what {
                For::Join { pairs, .. } => {
                    pairs.first().map_or_else(Vec::new, |(a, b)| vec![b.clone(), a.clone()])
                }
                For::Move { moving, to } => self.ports_of_move(moving, to),
                For::Settle(_) => Vec::new(),
            },
            // About what it takes. It scrolls inside where the window is too low for that.
            height: 226. + ways::answers(&asking.between).len() as f32 * 80.,
            focus: &asking.focus,
            keys: Self::question_key,
            drop: Self::drop_question,
        };
        let mark = crate::tour::mark("rack-question").into_any_element();
        self.render_card(card, vec![mark, body.into_any_element(), foot.into_any_element()], cx)
    }

    /// Where a port is in the window, when it is on the stage.
    fn port_in_window(&self, port: &PortRef) -> Option<Bounds<Pixels>> {
        let stage = self.camera.borrow().bounds;
        let area = if self.space.on {
            Bounds::centered_at(self.port_in_room(port)?, size(px(10.), px(10.)))
        } else {
            let rect = super::paint::find_port(&self.floor, self.side, (self.only(), self.focused()), port)?;
            let far = nexmap_model::Point { x: rect.x + rect.width, y: rect.y + rect.height };
            Bounds::from_corners(
                self.window_point(nexmap_model::Point { x: rect.x, y: rect.y }),
                self.window_point(far),
            )
        };
        stage.contains(&area.center()).then_some(area)
    }

    /// The ports that the move of one end is about: the new one, the other end, and the old one.
    pub(super) fn ports_of_move(&self, moving: &Moving, to: &PortRef) -> Vec<PortRef> {
        let far = self.document().rack_cables.get(moving.cable.as_str());
        let far = far.map(|cable| moving.plug.of(cable).1.clone());
        [Some(to.clone()), far, Some(moving.origin.clone())].into_iter().flatten().collect()
    }

    /// A card beside the ports it is about, over the racks. A press beside it closes it.
    pub(super) fn render_card(
        &self,
        card: Card,
        parts: Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let whole = self.root.get();
        let (wide, tall) = (f32::from(whole.size.width), f32::from(whole.size.height));
        if wide <= 0. {
            return None;
        }
        let Card { id, close, title, at, ports, height, focus, keys, drop } = card;
        let width = 380f32.min(wide - 24.);
        let height = height.min(tall - 24.);
        let from = at - whole.origin;
        let ports: Vec<Bounds<Pixels>> = ports
            .iter()
            .filter_map(|port| self.port_in_window(port))
            .map(|port| Bounds::new(port.origin - whole.origin, port.size))
            .collect();
        let (left, top) = beside(
            (wide, tall),
            (width, height),
            (from.x.into(), from.y.into()),
            &ports.iter().map(|p| p.map(f32::from)).collect::<Vec<_>>(),
        );
        let theme = cx.theme();
        let spark = theme.ring;
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| drop(this, window, cx)),
                )
                .children(ports.into_iter().map(|port| {
                    let ring = port.dilate(px(2.));
                    div()
                        .absolute()
                        .left(ring.left())
                        .top(ring.top())
                        .w(ring.size.width)
                        .h(ring.size.height)
                        .rounded(px(3.))
                        .border_2()
                        .border_color(spark)
                }))
                .child(
                    div()
                        .id(id)
                        .debug_selector(move || id.into())
                        .role(Role::Dialog)
                        .aria_label(title)
                        .track_focus(focus)
                        .on_key_down(cx.listener(keys))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .absolute()
                        .left(px(left))
                        .top(px(top))
                        .w(px(width))
                        .max_h(px((tall - top - 12.).max(120.)))
                        .flex()
                        .flex_col()
                        .rounded(px(6.))
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.popover)
                        .shadow_lg()
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .pl_3p5()
                                .pr_2()
                                .pt_2()
                                .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(title))
                                .child(tool(close, Icon::Close, "Cancel", false).on_click(
                                    cx.listener(move |this, _, window, cx| drop(this, window, cx)),
                                )),
                        )
                        .children(parts),
                ),
        )
    }

    // ---- a cable that is there -------------------------------------------

    /// What a cable is, and what it lacks, for its details.
    pub(super) fn render_cable_kind(&self, id: &Id, cx: &mut Context<Self>) -> Vec<Div> {
        let Some(cable) = self.document().rack_cables.get(id.as_str()) else { return Vec::new() };
        let known = joining::facts(self.document(), cable);
        let muted = cx.theme().muted_foreground;
        let told = known.as_ref().filter(|f| !f.said).map(|f| f.words());
        let now = cable.kind.as_ref().map(|k| cable::name(k).to_owned());
        let shown = match (&now, &told) {
            (Some(said), _) => said.clone(),
            (None, Some(words)) => words.clone(),
            _ => "Not known".into(),
        };
        let current = cable.kind.clone();
        let (this, own) = (cx.entity().downgrade(), id.clone());
        let picker = Button::new("rack-cable-kind")
            .debug_selector(|| "rack-cable-kind".into())
            .outline()
            .small()
            .w_full()
            .label(shown)
            .dropdown_caret(true)
            .accessibility_label("Kind of cable")
            .dropdown_menu(move |menu, _, _| {
                let item = |label: String, kind: Option<CableKind>| {
                    let on = kind == current;
                    let (this, own) = (this.clone(), own.clone());
                    PopupMenuItem::new(label).checked(on).on_click(move |_, _, cx| {
                        let kind = kind.clone();
                        let _ = this.update(cx, |this, cx| this.say_kind(&own, kind, cx));
                    })
                };
                let menu = menu.item(item("Work it out from its ends".into(), None)).separator();
                CableKind::ALL.iter().fold(menu.scrollable(true), |menu, kind| {
                    menu.item(item(cable::name(kind).to_owned(), Some(kind.clone())))
                })
            });
        let feed = known
            .as_ref()
            .filter(|f| f.family() == Family::Power)
            .and_then(|_| joining::feed_of(self.document(), cable));
        let mut kind = section("Kind", cx).child(picker);
        if cable.kind.is_none() && known.as_ref().is_some_and(|f| f.kind.is_some()) {
            let why = known.as_ref().and_then(|f| f.why_optical());
            let words = why.unwrap_or_else(|| "Worked out from its two ends.".into());
            kind = kind.child(div().text_xs().text_color(muted).child(words));
        }
        if let Some(feed) = feed {
            kind = kind.child(super::bits::fact("Feed", feed.to_string(), cx));
        }
        if let Some(long) = known.as_ref().and_then(|f| f.too_long(cable.length_ft)) {
            kind = kind.child(
                div()
                    .flex()
                    .gap_2()
                    .text_xs()
                    .child(
                        div().mt(px(4.)).size(px(6.)).flex_none().rounded_full().bg(Tone::Warning.colour(cx)),
                    )
                    .child(div().min_w_0().child(long.to_string())),
            );
        }
        let mut out = vec![kind];
        if let Some(between) = unsettled(self.document(), cable) {
            let as_is = cable.as_is == Some(true);
            let between = match ask(self.document(), &cable.a_end, &cable.b_end, self.unit) {
                Answer::Between(full) => full,
                _ => between,
            };
            let answers = ways::answers(&between);
            let chosen = if as_is { answers.len() - 1 } else { usize::MAX };
            let keys: Vec<&'static str> = answers.iter().map(|a| a.key).collect();
            let (this, own) = (cx.entity().downgrade(), id.clone());
            let choose = move |at: usize, _: &mut Window, cx: &mut App| {
                let Some(key) = keys.get(at).copied() else { return };
                let _ = this.update(cx, |this, cx| this.put_between(&own, key, cx));
            };
            out.push(
                section(if as_is { "Connected as it is" } else { "Needs something in between" }, cx)
                    .child(div().text_xs().child(between.why()))
                    .child(ways::list("rack-cable-way", &answers, chosen, choose, cx)),
            );
        }
        out
    }

    fn say_kind(&mut self, cable: &Id, kind: Option<CableKind>, cx: &mut Context<Self>) {
        self.edit("Kind of cable", cx, |d| {
            d.rack_cables.update(cable.as_str(), |c| c.kind = kind);
        });
        audio::play(Sound::Select, cx);
    }

    /// Puts what was chosen between the ports of a cable that is there.
    pub(super) fn put_between(&mut self, cable: &Id, key: &'static str, cx: &mut Context<Self>) {
        let unit = self.unit;
        let own = cable.clone();
        let done = self.attempt("Put in what is missing", cx, |d| settle_one(d, &own, key, unit));
        let Some(made) = done else { return };
        audio::play(Sound::Connect, cx);
        self.edited(cx);
        if let Some(first) = made.cables.first() {
            self.choose_cable(first.clone(), cx);
        }
        if key != AS_IS {
            self.tell(&made, 1, cx);
        }
    }

    // ---- answers that are remembered ---------------------------------------

    /// What this design does without asking, each with a way to be asked again.
    pub(super) fn render_remembered(&self, cx: &mut Context<Self>) -> Option<Div> {
        let choices = &self.document().join_choices;
        if choices.is_empty() {
            return None;
        }
        let theme = cx.theme();
        let (muted, spark) = (theme.muted_foreground, Signal::of(cx).spark);
        let _ = spark;
        let rows = choices.iter().map(|(case, way)| {
            let name = Case::of(case).map_or("Two ports", Case::label);
            let key = case.clone();
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_sm().child(name))
                        .child(div().text_xs().text_color(muted).child(joining::choice_words(way))),
                )
                .child(
                    Button::new(super::bits::key("rack-ask-again", case))
                        .debug_selector({
                            let case = case.clone();
                            move || format!("rack-ask-again-{case}")
                        })
                        .outline()
                        .xsmall()
                        .label("Ask again")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.edit("Ask what goes in between", cx, |d| drop(d.join_choices.remove(&key)));
                        })),
                )
        });
        Some(section("Done without asking", cx).children(rows))
    }

    /// The questions of many cables at once, for the window that makes them: each case with
    /// its answers.
    pub(super) fn render_cases(
        &self,
        cases: &[(Between, usize)],
        chosen: &[&'static str],
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if cases.is_empty() {
            return None;
        }
        let this = cx.entity().downgrade();
        Some(div().flex().flex_col().gap_3().children(cases.iter().enumerate().map(
            |(i, (between, count))| {
                let answers = ways::answers(between);
                let at =
                    chosen.get(i).and_then(|key| answers.iter().position(|a| a.key == *key)).unwrap_or(0);
                let keys: Vec<&'static str> = answers.iter().map(|a| a.key).collect();
                let this = this.clone();
                let choose = move |at: usize, _: &mut Window, cx: &mut App| {
                    let Some(key) = keys.get(at).copied() else { return };
                    let _ = this.update(cx, |this, cx| {
                        if let Some(Dialog::Patch(form)) = &mut this.dialog
                            && let Some(own) = form.chosen.get_mut(i)
                        {
                            *own = key;
                            cx.notify();
                        }
                    });
                };
                let need =
                    if *count == 1 { "1 cable needs".to_owned() } else { format!("{count} cables need") };
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(eyebrow(format!("{need} something in between"), cx))
                    .child(div().text_sm().child(between.why()))
                    .child(ways::list(CASE_IDS[i.min(CASE_IDS.len() - 1)], &answers, at, choose, cx))
            },
        )))
    }
}

/// Names for the lists of each case, as an element needs one that never changes.
const CASE_IDS: [&str; 8] = [
    "rack-case-1",
    "rack-case-2",
    "rack-case-3",
    "rack-case-4",
    "rack-case-5",
    "rack-case-6",
    "rack-case-7",
    "rack-case-8",
];

fn keep_answer(document: &mut Document, keep: Option<(Case, &'static str)>) {
    if let Some((case, key)) = keep {
        document.join_choices.insert(case.key().to_owned(), key.to_owned());
    }
}

/// The way a key names for two ports, where there is one.
fn way_for(
    document: &Document,
    a: &PortRef,
    b: &PortRef,
    key: Option<&str>,
    unit: LengthUnit,
) -> Option<Way> {
    let Answer::Between(between) = ask(document, a, b, unit) else { return None };
    let key = key.or_else(|| remembered(document, between.case))?;
    (key != AS_IS).then(|| joining::pick(&between, key).cloned()).flatten()
}

/// Joins two ports by the key that was chosen, or by what the design does without asking.
pub(super) fn join_one(
    document: &mut Document,
    a: &PortRef,
    b: &PortRef,
    key: Option<&str>,
    colour: &str,
    unit: LengthUnit,
) -> Result<Joined, ConnectError> {
    let way = way_for(document, a, b, key, unit);
    join(document, a, b, way.as_ref(), colour, unit)
}

/// Puts between the ports of a cable what the design does without asking.
pub(super) fn settle_remembered(
    document: &mut Document,
    cable: &Id,
    unit: LengthUnit,
) -> Result<(), ConnectError> {
    let Some(between) = document.rack_cables.get(cable.as_str()).and_then(|c| unsettled(document, c)) else {
        return Ok(());
    };
    if let Some(key) = remembered(document, between.case).map(str::to_owned) {
        settle_all(document, std::slice::from_ref(cable), &key, unit)?;
    }
    Ok(())
}

pub(super) fn join_many(
    document: &mut Document,
    pairs: &[(PortRef, PortRef)],
    key: Option<&str>,
    colour: &str,
    unit: LengthUnit,
) -> Result<Joined, ConnectError> {
    if key.is_some() {
        return join_all(document, pairs, key, colour, unit);
    }
    let mut next = document.clone();
    let mut out = Joined::default();
    for (a, b) in pairs {
        let done = join_one(&mut next, a, b, None, colour, unit)?;
        out.cables.extend(done.cables);
        out.homeless |= done.homeless;
        out.converter = done.converter.or(out.converter);
    }
    *document = next;
    Ok(out)
}

fn settle_one(
    document: &mut Document,
    cable: &Id,
    key: &str,
    unit: LengthUnit,
) -> Result<Joined, ConnectError> {
    if key == AS_IS {
        document.rack_cables.update(cable.as_str(), |c| c.as_is = Some(true));
        return Ok(Joined { cables: vec![cable.clone()], ..Joined::default() });
    }
    let own = document.rack_cables.get(cable.as_str()).ok_or(ConnectError::NoPort)?;
    let (a, b) = (own.a_end.clone(), own.b_end.clone());
    let way = way_for(document, &a, &b, Some(key), unit).ok_or(ConnectError::NoPort)?;
    settle(document, cable, &way, unit)
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Bounds, point, size};

    use super::beside;

    fn port(x: f32, y: f32) -> Bounds<f32> {
        Bounds { origin: point(x, y), size: size(8., 8.) }
    }

    #[test]
    fn a_card_lies_over_no_port_it_speaks_of_where_there_is_room() {
        let (window, card) = ((1440., 900.), (380., 240.));
        let covers = |(left, top): (f32, f32), port: &Bounds<f32>| {
            left < port.origin.x + 8.
                && left + card.0 > port.origin.x
                && top < port.origin.y + 8.
                && top + card.1 > port.origin.y
        };
        for (from, to, far) in [
            ((500., 250.), (520., 250.), (480., 190.)),
            ((900., 250.), (520., 250.), (700., 190.)),
            ((500., 800.), (900., 100.), (700., 400.)),
            ((20., 20.), (1420., 880.), (700., 400.)),
        ] {
            let ports = [to, far, from].map(|(x, y)| port(x, y));
            let at = beside(window, card, to, &ports);
            assert!(!ports.iter().any(|p| covers(at, p)), "{to:?} {at:?}");
            assert!(at.0 >= 12. && at.1 >= 12. && at.0 + 380. <= 1428. && at.1 + 240. <= 888., "{at:?}");
        }
        // In a narrow window there is room beside it for the card of a tour.
        let at = beside((880., 566.), (380., 542.), (0., 0.), &[port(135., 174.), port(327., 233.)]);
        assert_eq!(at.0, 488.);
        // Where not all can stay in sight, the port that was let go on does.
        let ports = [port(200., 150.), port(60., 150.), port(340., 150.)];
        let at = beside((420., 420.), card, (200., 150.), &ports);
        assert!(!covers(at, &ports[0]), "{at:?}");
    }
}
