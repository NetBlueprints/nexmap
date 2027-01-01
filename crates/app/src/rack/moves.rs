//! What happens to a cable's end that goes to another port: a choice where the port is in use, and a
//! question where what hangs on the cable needs another VLAN than the port is in.

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        menu::{DropdownMenu as _, PopupMenuItem},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_model::{Document, Id, PortRef};
use nexmap_rack::{
    cabling::{ConnectError, Plug},
    moves::{self, NoteWent, Place, Went, move_all},
};

use super::{
    between::Card,
    bits::section,
    connect::Moving,
    view::{Instead, RackDesigner},
};
use crate::{
    audio::{self, Sound},
    ui::Tone,
};

/// Something to decide about cables that move.
pub(super) enum Matter {
    /// The port is in use. Nothing has changed yet.
    InUse(InUse),
    /// The ends are in their new ports, and need other VLANs than those have.
    OtherVlan(Vec<Went>),
}

pub(super) struct InUse {
    moving: Moving,
    to: PortRef,
    other: (Id, Plug),
    /// What hangs on the cable that is there, and on the one in the hand.
    thing: String,
    ours: String,
    /// Why the two cannot change places, if they cannot.
    no_swap: Option<String>,
    places: Vec<Place>,
}

pub(super) struct Deciding {
    pub matter: Matter,
    /// The state of the design that it is about.
    pub revision: u64,
    pub at: gpui_kit::Point<Pixels>,
    pub focus: FocusHandle,
    pub focused: bool,
}

/// The end of the notice where a port keeps quiet.
fn not_known(went: &Went) -> Option<String> {
    Some(went.not_known()).filter(|all| !all.is_empty()).map(|all| format!("Not known: {all}."))
}

/// "in place of VLAN 10 Staff"
fn sets(went: &Went, port: &str, document: &Document) -> String {
    format!("Sets {port} to {}, in place of {}.", went.needs.words(document), went.replaces(document))
}

impl RackDesigner {
    fn decide(&mut self, matter: Matter, cx: &mut Context<Self>) {
        self.deciding = Some(Deciding {
            matter,
            revision: self.session.read(cx).editor().revision(),
            at: self.pointer,
            focus: cx.focus_handle(),
            focused: false,
        });
        self.run = None;
        audio::play(Sound::Open, cx);
        cx.notify();
    }

    /// Offers what can be done with a port that has a cable. Returns whether there is anything.
    pub(super) fn offer_places(
        &mut self,
        moving: &Moving,
        to: &PortRef,
        why: &ConnectError,
        cx: &mut Context<Self>,
    ) -> bool {
        if !matches!(why, ConnectError::Taken { .. } | ConnectError::Full { .. }) {
            return false;
        }
        let document = self.document();
        let Some(other) = moves::in_port(document, to).filter(|(id, _)| *id != moving.cable) else {
            return false;
        };
        let in_use = InUse {
            thing: moves::thing_on(document, to).unwrap_or_default(),
            ours: moves::thing_on(document, &moving.origin).unwrap_or("Yours".into()),
            no_swap: moves::swap(document, moving.cable.as_str(), moving.plug, to)
                .err()
                .map(|why| why.to_string()),
            places: moves::places(document, other.0.as_str(), other.1),
            moving: moving.clone(),
            to: to.clone(),
            other,
        };
        if in_use.no_swap.is_some() && in_use.places.is_empty() {
            return false;
        }
        self.decide(Matter::InUse(in_use), cx);
        true
    }

    /// The two cables change places.
    pub fn swap_cables(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Matter::InUse(own)) = self.take_matter(window, cx) else { return };
        let (cable, plug) = (own.moving.cable, own.moving.plug);
        match moves::swap(self.document(), cable.as_str(), plug, &own.to) {
            Ok(moves) => self.move_ends("Swap two cables", moves, cx),
            Err(why) => self.refuse(why.to_string(), cx),
        }
    }

    /// The cable that is there goes to a free port, and the one in the hand takes its place.
    pub fn move_the_other(&mut self, place: PortRef, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Matter::InUse(own)) = self.take_matter(window, cx) else { return };
        let moves = vec![(own.other.0, own.other.1, place), (own.moving.cable, own.moving.plug, own.to)];
        self.move_ends("Move two cable ends", moves, cx);
    }

    fn move_ends(&mut self, step: &str, moves: Vec<(Id, Plug, PortRef)>, cx: &mut Context<Self>) {
        let unit = self.unit;
        let done = self.attempt(step, cx, |d| {
            let went = move_all(d, &moves, unit)?;
            for (cable, ..) in &moves {
                super::between::settle_remembered(d, cable, unit)?;
            }
            Ok::<_, ConnectError>(went)
        });
        if let Some(went) = done {
            audio::play(Sound::Connect, cx);
            self.edited(cx);
            if let Some(first) = moves.first() {
                self.choose_cable(first.0.clone(), cx);
            }
            self.tell_move(went, None, cx);
        }
    }

    /// Says what became of the ends that moved, and asks where somebody has to say what is meant.
    /// `words` say more than where an end is now.
    pub(super) fn tell_move(&mut self, went: Vec<Went>, words: Option<String>, cx: &mut Context<Self>) {
        let moved = words.unwrap_or_else(|| {
            let all: Vec<String> = went
                .iter()
                .map(|w| {
                    let (device, port) = self.port_name(&w.to);
                    let what = if went.len() > 1 && !w.thing.is_empty() { &w.thing } else { "" };
                    format!("{what} moved to {device} {port}.").trim_start().replacen(
                        "moved",
                        "Moved",
                        usize::from(what.is_empty()),
                    )
                })
                .collect();
            all.join(" ")
        });
        let mut said = vec![moved];
        let (mut tone, mut offer) = (Tone::Good, None);
        let notes = went.iter().filter(|w| matches!(w.note, NoteWent::Along(_))).count();
        if notes > 1 {
            said.push("Their notes went along.".into());
        }
        for own in &went {
            match &own.note {
                NoteWent::Along(note) if notes == 1 => {
                    said.push(format!("Its note went along: \"{}\".", short(note)));
                }
                NoteWent::Stayed { own: mine, there } => {
                    said.push(format!(
                        "The port has a note of its own, \"{}\", so \"{}\" stayed where it was.",
                        short(there),
                        short(mine)
                    ));
                    offer = Some(Instead::Bring(Box::new(own.clone())));
                }
                NoteWent::Along(_) | NoteWent::None => {}
            }
            // The card says the rest.
            if own.is_question() {
                continue;
            }
            let warnings = own.warnings();
            if !warnings.is_empty() {
                tone = Tone::Warning;
            }
            said.extend(warnings);
            said.extend(not_known(own));
            if own.gives.serves(&own.needs).is_none() {
                offer = Some(Instead::Bring(Box::new(own.clone())));
            }
        }
        if went.iter().any(|w| !w.estimated) {
            said.push("Its length was measured, so check it.".into());
        }
        let asked: Vec<Went> = went.into_iter().filter(Went::is_question).collect();
        self.say_done(said.join(" "), cx);
        if let Some(notice) = &mut self.notice {
            notice.tone = tone;
            notice.offer = offer.filter(|_| asked.is_empty());
        }
        if !asked.is_empty() {
            self.decide(Matter::OtherVlan(asked), cx);
        }
    }

    /// Sets the ports as what hangs on the cables needs them, in one step.
    pub fn take_along(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Matter::OtherVlan(all)) = self.take_matter(window, cx) {
            self.bring(all, cx);
        }
    }

    pub(super) fn bring(&mut self, all: Vec<Went>, cx: &mut Context<Self>) {
        let ports: Vec<String> = all.iter().map(|w| self.port_words(&w.to)).collect();
        if self.edit("Take the VLAN along", cx, |d| all.iter().for_each(|w| w.bring(d))) {
            audio::play(Sound::Success, cx);
            self.edited(cx);
            self.say_done(
                format!("{} is set in the design. Set it on the real switch too.", ports.join(" and ")),
                cx,
            );
        }
    }

    /// What hangs on the cables is in the VLANs of the new ports from now on.
    pub fn accept_vlan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Matter::OtherVlan(all)) = self.take_matter(window, cx) {
            let all = all.into_iter().map(|w| (w.cable, w.plug)).collect();
            self.accept(all, cx);
        }
    }

    fn accept(&mut self, all: Vec<(Id, Plug)>, cx: &mut Context<Self>) {
        let done = self.edit("Change the VLAN", cx, |d| {
            for (cable, plug) in &all {
                moves::accept(d, cable, *plug);
            }
        });
        if done {
            audio::play(Sound::Select, cx);
            self.edited(cx);
            self.say_done("It is in the VLAN of its new port now.", cx);
        }
    }

    /// Takes the move back, with the end in the hand again.
    pub fn choose_another(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.session.read(cx).editor().revision();
        let is_ours = self.deciding.as_ref().is_some_and(|d| d.revision == now);
        let Some(Matter::OtherVlan(all)) = self.take_matter(window, cx).filter(|_| is_ours) else { return };
        self.undo(cx);
        self.edited(cx);
        self.notice = None;
        if let [one] = all.as_slice() {
            self.take_plug(&one.from, cx);
        }
    }

    fn take_matter(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Matter> {
        let matter = self.deciding.take()?.matter;
        self.focus.focus(window, cx);
        cx.notify();
        Some(matter)
    }

    /// Leaves it open. A VLAN stays among the suggestions.
    pub(super) fn drop_matter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.take_matter(window, cx).is_some() {
            audio::play(Sound::Close, cx);
        }
    }

    /// Hands the keyboard to the card that has just opened.
    pub(super) fn attend_matter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(deciding) = &mut self.deciding
            && !deciding.focused
        {
            deciding.focused = true;
            deciding.focus.focus(window, cx);
        }
    }

    fn matter_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(deciding) = &self.deciding else { return };
        if event.keystroke.key != "enter" || !deciding.focus.is_focused(window) {
            return;
        }
        cx.stop_propagation();
        match &deciding.matter {
            Matter::InUse(own) if own.no_swap.is_none() => self.swap_cables(window, cx),
            Matter::InUse(_) => {}
            Matter::OtherVlan(_) => self.take_along(window, cx),
        }
    }

    pub(super) fn port_words(&self, at: &PortRef) -> String {
        let (device, port) = self.port_name(at);
        format!("{device} port {port}")
    }

    /// The card where the cable was let go.
    pub(super) fn render_matter(&self, cx: &mut Context<Self>) -> Option<Div> {
        let deciding = self.deciding.as_ref().filter(|_| self.dialog.is_none())?;
        let (title, height, body) = match &deciding.matter {
            Matter::InUse(own) => ("This port is in use", 240., self.render_in_use(own, cx)),
            Matter::OtherVlan(all) => {
                let warned = all.iter().flat_map(Went::warnings).count();
                let height = 295. + all.len() as f32 * 60. + warned as f32 * 48.;
                ("Another VLAN", height, self.render_other_vlan(all, cx))
            }
        };
        let ports = match &deciding.matter {
            Matter::InUse(own) => self.ports_of_move(&own.moving, &own.to),
            Matter::OtherVlan(all) => {
                let ends =
                    all.iter().filter_map(|w| Some((w, self.document().rack_cables.get(w.cable.as_str())?)));
                let new = all.iter().map(|w| w.to.clone());
                new.chain(ends.map(|(w, cable)| w.plug.of(cable).1.clone())).collect()
            }
        };
        let body = div()
            .id("rack-matter-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px_3p5()
            .pt_1()
            .pb_3p5()
            .child(body);
        let card = Card {
            id: "rack-matter",
            close: "rack-matter-close",
            title,
            at: deciding.at,
            ports,
            height,
            focus: &deciding.focus,
            keys: Self::matter_key,
            drop: Self::drop_matter,
        };
        let mark = crate::tour::mark("rack-matter").into_any_element();
        self.render_card(card, vec![mark, body.into_any_element()], cx)
    }

    /// A button with what it does below it.
    fn way(&self, button: impl IntoElement, words: String, cx: &App) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(button)
            .child(div().px_1().text_xs().text_color(cx.theme().muted_foreground).child(words))
    }

    fn render_in_use(&self, own: &InUse, cx: &mut Context<Self>) -> Div {
        let (port, thing) = (self.port_words(&own.to), own.thing.clone());
        let label = self.document().rack_cables.get(own.other.0.as_str()).and_then(|c| c.label.clone());
        let cable = label.map_or("a cable".to_owned(), |label| format!("cable {label}"));
        let swap = Button::new("rack-swap")
            .debug_selector(|| "rack-swap".into())
            .primary()
            .small()
            .w_full()
            .label("Swap the two")
            .disabled(own.no_swap.is_some())
            .on_click(cx.listener(|this, _, window, cx| this.swap_cables(window, cx)));
        let swapped = match &own.no_swap {
            Some(why) => why.clone(),
            None => {
                let from = self.port_words(&own.moving.origin);
                format!("{} goes in here, and {thing} goes to {from}.", own.ours)
            }
        };
        let names: Vec<(PortRef, String, Option<bool>)> = own
            .places
            .iter()
            .map(|p| {
                let vlans = if p.gives.is_known() {
                    format!(" · {}", p.gives.words(self.document()))
                } else {
                    String::new()
                };
                (p.port.clone(), format!("{}{vlans}", p.name), p.fits)
            })
            .collect();
        let differ = own.places.iter().any(|p| p.fits != Some(true));
        let first = own.places.first();
        let told = match first {
            None => "There is no free port here that it fits.".into(),
            Some(first) if differ && first.fits == Some(true) => "Free ports in its VLAN come first.".into(),
            Some(_) if differ => "No free port here is known to be in its VLAN.".to_owned(),
            Some(_) => "The nearest free ports come first.".into(),
        };
        let this = cx.entity().downgrade();
        let other = Button::new("rack-move-other")
            .debug_selector(|| "rack-move-other".into())
            .outline()
            .small()
            .w_full()
            .label(format!("Move {thing} to\u{2026}"))
            .dropdown_caret(true)
            .disabled(names.is_empty())
            .dropdown_menu(move |menu, _, _| {
                let mut menu = menu.scrollable(true);
                let mut group = None;
                for (port, name, fits) in &names {
                    if differ && group != Some(*fits) {
                        group = Some(*fits);
                        menu = menu.label(match fits {
                            Some(true) => "In its VLAN",
                            None => "VLAN not known",
                            Some(false) => "In another VLAN",
                        });
                    }
                    let (this, port) = (this.clone(), port.clone());
                    menu = menu.item(PopupMenuItem::new(name.clone()).on_click(move |_, window, cx| {
                        let port = port.clone();
                        let _ = this.update(cx, |this, cx| this.move_the_other(port, window, cx));
                    }));
                }
                menu
            });
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().text_sm().child(format!("{port} has {cable}, to {thing}.")))
            .child(self.way(swap, swapped, cx))
            .child(self.way(other, format!("Then {} goes in here. {told}", own.ours), cx))
            .child(
                Button::new("rack-matter-cancel")
                    .debug_selector(|| "rack-matter-cancel".into())
                    .ghost()
                    .small()
                    .label("Cancel")
                    .on_click(cx.listener(|this, _, window, cx| this.drop_matter(window, cx))),
            )
    }

    fn render_other_vlan(&self, all: &[Went], cx: &mut Context<Self>) -> Div {
        let document = self.document();
        let muted = cx.theme().muted_foreground;
        let quiet = |words: String| div().text_xs().text_color(muted).child(words);
        let tagged = all.iter().any(|w| !w.needs.tagged.is_empty());
        let about = if tagged {
            "A VLAN is a network of its own on the switch. Tagged ones share the cable: a phone with a computer \
             behind it, or an access point with several networks."
        } else {
            "A VLAN is a network of its own on the switch. In another one, a thing may not reach what it needs."
        };
        let take = match all {
            [one] => format!("Take {} along", one.needs.short_words()),
            _ => "Take the VLANs along".into(),
        };
        let taken: Vec<String> = all.iter().map(|w| sets(w, &self.port_words(&w.to), document)).collect();
        let accepted = match all {
            [one] => format!("{} is in {} from now on.", one.thing, one.gives.words(document)),
            _ => "Each is in the VLAN of its new port from now on.".into(),
        };
        let another = if all.len() == 1 { "Choose another port" } else { "Take the move back" };
        let warned = all.iter().flat_map(Went::warnings).map(|words| {
            div()
                .flex()
                .gap_2()
                .text_xs()
                .child(div().mt(px(4.)).size(px(6.)).flex_none().rounded_full().bg(Tone::Warning.colour(cx)))
                .child(div().min_w_0().child(words))
        });
        div()
            .flex()
            .flex_col()
            .gap_3()
            .children(all.iter().map(|w| div().text_sm().child(w.words(document))))
            .child(quiet(about.into()))
            .children(warned)
            .children(all.iter().filter_map(not_known).map(quiet))
            .child(
                self.way(
                    Button::new("rack-take-along")
                        .debug_selector(|| "rack-take-along".into())
                        .primary()
                        .small()
                        .w_full()
                        .label(take)
                        .on_click(cx.listener(|this, _, window, cx| this.take_along(window, cx))),
                    taken.join("\n"),
                    cx,
                ),
            )
            .child(
                Button::new("rack-another-port")
                    .debug_selector(|| "rack-another-port".into())
                    .outline()
                    .small()
                    .w_full()
                    .label(another)
                    .on_click(cx.listener(|this, _, window, cx| this.choose_another(window, cx))),
            )
            .child(
                self.way(
                    Button::new("rack-meant")
                        .debug_selector(|| "rack-meant".into())
                        .outline()
                        .small()
                        .w_full()
                        .label("It is meant to change")
                        .on_click(cx.listener(|this, _, window, cx| this.accept_vlan(window, cx))),
                    accepted,
                    cx,
                ),
            )
            .child(
                Button::new("rack-matter-later")
                    .debug_selector(|| "rack-matter-later".into())
                    .ghost()
                    .small()
                    .label("Decide later, in Suggestions")
                    .on_click(cx.listener(|this, _, window, cx| this.drop_matter(window, cx))),
            )
    }

    /// The same question among the details of a cable, for whoever left it open.
    pub(super) fn render_cable_vlan(&self, id: &Id, cx: &mut Context<Self>) -> Option<Div> {
        let document = self.document();
        let cable = document.rack_cables.get(id.as_str())?;
        let wiring = nexmap_rack::trace::Wiring::around(document, &cable.a_end);
        let unsaid = || Some((moves::unsaid(document, &wiring, cable)?, false));
        let (odd, is_other) = moves::odd(document, &wiring, cable).map(|odd| (odd, true)).or_else(unsaid)?;
        let out = section(if is_other { "Another VLAN" } else { "No VLAN" }, cx)
            .child(div().text_xs().child(odd.words));
        let Some(plug) = odd.plug else { return Some(out) };
        let (take, keep) = (id.clone(), id.clone());
        Some(
            out.child(
                Button::new("rack-cable-take-along")
                    .debug_selector(|| "rack-cable-take-along".into())
                    .outline()
                    .small()
                    .label("Take the VLAN along")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let done = this.edit("Take the VLAN along", cx, |d| {
                            moves::take_along(d, &take, plug);
                        });
                        if done {
                            audio::play(Sound::Success, cx);
                            this.say_done(
                                "The port is set in the design. Set it on the real switch too.",
                                cx,
                            );
                        }
                    })),
            )
            .when(is_other, |el| {
                let accept = cx.listener(move |this, _, _, cx| this.accept(vec![(keep.clone(), plug)], cx));
                el.child(
                    Button::new("rack-cable-meant")
                        .debug_selector(|| "rack-cable-meant".into())
                        .outline()
                        .small()
                        .label("It is meant to change")
                        .on_click(accept),
                )
            }),
        )
    }
}

fn short(text: &str) -> String {
    nexmap_rack::suggestions::short(text.lines().next().unwrap_or_default())
}
