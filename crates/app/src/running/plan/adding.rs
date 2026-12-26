//! Adding a service where it runs: two letters, and what NexMap knows is offered.

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputEvent, InputState},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_model::{Service, TargetKind};
use nexmap_running::plan::{self, Key, Offer, Part, purpose_of};
use nexmap_services::{Kind, find, search};

use super::{
    screen::{afloat, symbol},
    view::Plan,
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    editor::port_words,
    theme::Signal,
    ui::eyebrow,
};

/// A service on its way in.
pub struct Adding {
    /// What it is to run on.
    pub on: Key,
    pub typed: Entity<InputState>,
    /// The line that Enter takes.
    pub at: usize,
    _typing: Subscription,
}

/// Lines shown at once.
const SHOWN: usize = 5;

impl Plan {
    pub fn start_adding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let on = self.landing().unwrap_or(Key::Nowhere);
        let typed = cx.new(|cx| InputState::new(window, cx).placeholder("What runs here?"));
        let typing = cx.subscribe_in(&typed, window, |this, input, event, window, cx| match event {
            InputEvent::Change => {
                if let Some(adding) = &mut this.adding {
                    adding.at = 0;
                }
                cx.notify();
            }
            InputEvent::PressEnter { .. } => {
                let text = input.read(cx).value().trim().to_owned();
                let Some(at) = this.adding.as_ref().map(|a| a.at) else { return };
                if text.is_empty() {
                    return;
                }
                let kind = search(&text, SHOWN).get(at).copied().ok_or(text);
                this.add_there(kind, window, cx);
            }
            _ => {}
        });
        typed.update(cx, |input, cx| input.focus(window, cx));
        (self.ask, self.picking) = (None, None);
        if self.design.at(&on).is_some() && self.picked.last() != Some(&on) {
            self.choose_key(Some(on.clone()), cx);
        }
        self.follow = true;
        self.adding = Some(Adding { on, typed, at: 0, _typing: typing });
        audio::play(Sound::Open, cx);
        cx.notify();
    }

    fn add_there(
        &mut self,
        kind: Result<&'static Kind, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let on = self.adding.as_ref().map(|a| a.on.clone()).filter(|on| *on != Key::Nowhere);
        self.focus.focus(window, cx);
        self.put(kind, on, cx);
    }

    /// Moves to the next line. Returns whether there is a list.
    pub(super) fn adding_step(&mut self, down: bool, cx: &mut Context<Self>) -> bool {
        let Some(adding) = &mut self.adding else { return false };
        let typed = adding.typed.read(cx).value().to_string();
        // What was typed can be made as one's own, which is the last line.
        let count = search(&typed, SHOWN).len() + usize::from(!typed.trim().is_empty());
        if count > 0 {
            adding.at = if down { (adding.at + 1) % count } else { (adding.at + count - 1) % count };
            cx.notify();
        }
        true
    }

    /// The card beside the place where something is added.
    pub(super) fn adding_card(&self, cx: &mut Context<Self>) -> Option<Div> {
        let adding = self.adding.as_ref()?;
        let spot = self.design.at(&adding.on).and_then(|on| {
            self.sheet.spots.iter().find(|s| s.thing == on && !matches!(s.part, Part::Case | Part::Head))
        });
        let (w, h) = self.size;
        let wide = (w - 24.).clamp(200., 316.);
        let high = 372f32.min(h - 74.).max(120.);
        let (x, y) = match spot {
            Some(spot) => {
                let right = self.over(spot.at[0] + spot.at[2], spot.at[1]);
                let left = self.over(spot.at[0], spot.at[1]).0;
                let x = if right.0 + 14. + wide < w { right.0 + 14. } else { left - wide - 14. };
                (x.clamp(12., (w - wide - 12.).max(12.)), right.1 - 14.)
            }
            None => ((w - wide) / 2., 80.),
        };
        let y = y.clamp(60., (h - high - 14.).max(60.));
        let card = afloat(cx)
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(wide))
            .max_h(px(high))
            .overflow_hidden()
            .flex()
            .flex_col();
        Some(self.finding(card, adding, cx))
    }

    fn finding(&self, card: Div, adding: &Adding, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (muted, accent) = (theme.muted_foreground, theme.accent);
        let typed = adding.typed.read(cx).value().to_string();
        let found = search(&typed, SHOWN);
        let count = found.len();
        let rows: Vec<_> = found
            .into_iter()
            .enumerate()
            .map(|(i, kind)| {
                div()
                    .id(("plan-found", i))
                    .debug_selector(move || format!("plan-found-{i}"))
                    .role(Role::ListBoxOption)
                    .aria_label(format!("{}. {}", kind.name, kind.what))
                    .aria_selected(i == adding.at)
                    .mx_1()
                    .px_2()
                    .py_1p5()
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .rounded(theme.radius)
                    .cursor_pointer()
                    .when(i == adding.at, |el| el.bg(accent))
                    .hover(move |el| el.bg(accent))
                    .child(symbol(kind.slug, kind.group.slug(), 22., cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_sm().truncate().child(kind.name))
                            .child(div().text_xs().text_color(muted).truncate().child(kind.what)),
                    )
                    .when(i == adding.at, |el| el.child(crate::home::pieces::keys("enter", cx)))
                    .on_click(cx.listener(move |this, _, window, cx| this.add_there(Ok(kind), window, cx)))
            })
            .collect();
        let own = typed.trim().to_owned();
        let name = own.clone();
        let last = adding.at == count;
        let title = match self.design.at(&adding.on) {
            Some(on) if adding.on != Key::Nowhere => format!("New on {}", self.path(on)),
            _ => "New, with no machine yet".into(),
        };
        card.child(
            div().p_3().pb_2().flex().flex_col().gap_2().child(eyebrow(title, cx).truncate()).child(
                Input::new(&adding.typed)
                    .aria_label("What runs here?")
                    .prefix(icon(Icon::Search).small().text_color(muted)),
            ),
        )
        .child(
            div()
                .id("plan-finding")
                .role(Role::ListBox)
                .aria_label("What fits")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .children(rows),
        )
        .when(!own.is_empty(), |el| {
            el.child(
                div()
                    .id("plan-make")
                    .debug_selector(|| "plan-make".into())
                    .role(Role::Button)
                    .aria_label(format!("Make “{own}” yourself"))
                    .mt_1()
                    .px_3()
                    .py_2p5()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2p5()
                    .border_t_1()
                    .border_color(theme.border)
                    .cursor_pointer()
                    .when(last, |el| el.bg(accent))
                    .hover(move |el| el.bg(accent))
                    .child(symbol("other", "other", 22., cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_sm().truncate().child(format!("Make “{own}” yourself")))
                            .child(div().text_xs().text_color(muted).child("For what nobody else has")),
                    )
                    .when(last, |el| el.child(crate::home::pieces::keys("enter", cx)))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.add_there(Err(name.clone()), window, cx)),
                    ),
            )
        })
        .when(typed.trim().is_empty(), |el| {
            el.child(
                div()
                    .px_3()
                    .pb_3()
                    .text_xs()
                    .text_color(muted)
                    .child("Type two letters of its name, or what it does: photos, backup, sign-in."),
            )
        })
    }

    /// Where something runs, from the machine inwards.
    fn path(&self, thing: usize) -> String {
        let mut names: Vec<_> =
            self.design.above(thing).iter().rev().map(|i| self.design.things[*i].name.to_string()).collect();
        names.push(self.design.things[thing].name.to_string());
        names.split_off(names.len().saturating_sub(2)).join(" › ")
    }

    // ---- what NexMap filled in ----------------------------------------------------

    /// What NexMap filled in for a service, to be kept or not.
    pub(super) fn offers(&self, own: &Service, cx: &mut Context<Self>) -> Option<Div> {
        let offers = plan::offers(own);
        if offers.is_empty() {
            return None;
        }
        let theme = cx.theme();
        let (muted, border, spark) = (theme.muted_foreground, theme.border, Signal::of(cx).spark);
        let document = self.document(cx);
        let glyph = |i: Icon| {
            div()
                .flex_none()
                .size(px(20.))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(i).size(px(17.)))
        };
        let name = |target: Option<&nexmap_model::Target>| -> Option<(String, Div)> {
            let at = self.design.at(&Key::of(target?)?)?;
            let thing = &self.design.things[at];
            let machine = self.design.machine(at);
            let on = if machine == at {
                String::new()
            } else {
                format!(" on {}", self.design.things[machine].name)
            };
            Some((format!("{}{on}", thing.name), symbol(thing.slug, thing.group, 20., cx)))
        };
        let rows: Vec<_> = offers
            .iter()
            .enumerate()
            .filter_map(|(i, offer)| {
                let (what, value, art, act, missing) = match offer {
                    Offer::Port(id) => {
                        let port = own.ports.iter().find(|p| p.id == *id)?;
                        let what = port.name.clone().unwrap_or_else(|| "Port".into());
                        (what, port_words(port), glyph(Icon::Port), "Keep", None)
                    }
                    Offer::Need(id) => {
                        let need = own.needs.iter().find(|n| n.id == *id)?;
                        let mut what = purpose_of(need, document);
                        if need.is_optional() {
                            what += ", optional";
                        }
                        match name(need.any_of.first()) {
                            Some((value, art)) => {
                                let more = need.any_of.len().saturating_sub(1);
                                let value = if more > 0 { format!("{value}, or {more} more") } else { value };
                                (what, value, art, "Join", None)
                            }
                            None => {
                                let role = need.role.clone().unwrap_or_default();
                                let art =
                                    symbol(&role, find(&role).map_or("other", |k| k.group.slug()), 20., cx);
                                (
                                    what,
                                    "Nothing here does that yet".into(),
                                    art,
                                    "Add one",
                                    Some((id.clone(), role)),
                                )
                            }
                        }
                    }
                    Offer::Field(field) => match field.as_str() {
                        "kind" => {
                            let slug = own.kind.as_deref().unwrap_or_default();
                            let group = find(slug).map_or("other", |k| k.group.slug());
                            let art = symbol(slug, group, 20., cx);
                            ("It looks like".into(), plan::kind_name(slug).into(), art, "Keep", None)
                        }
                        "backupTo" => {
                            let (value, art) = name(own.backup_to.first())?;
                            ("Backed up by".into(), value, art, "Keep", None)
                        }
                        other => (other.to_owned(), String::new(), glyph(Icon::Suggest), "Keep", None),
                    },
                };
                let (keep, leave) = (offer.clone(), offer.clone());
                let (id, gone) = (own.id.clone(), own.id.clone());
                Some(
                    div()
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .child(art)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().text_xs().text_color(muted).truncate().child(what.clone()))
                                .child(div().text_sm().truncate().child(value.clone())),
                        )
                        .child(
                            Button::new(("plan-keep", i))
                                .debug_selector(move || format!("plan-keep-{i}"))
                                .outline()
                                .xsmall()
                                .label(act)
                                .accessibility_label(format!("{act}: {what}, {value}"))
                                .on_click(cx.listener(move |this, _, _, cx| match &missing {
                                    Some((need, role)) => this.fill(&id, need, role, cx),
                                    None => this.keep(&id, &keep, cx),
                                })),
                        )
                        .child(
                            crate::home::pieces::icon_button(
                                ("plan-leave", i),
                                Icon::Close,
                                format!("Leave out: {what}"),
                            )
                            .size(px(20.))
                            .on_click(cx.listener(move |this, _, _, cx| this.leave_out(&gone, &leave, cx))),
                        ),
                )
            })
            .collect();
        let (all, out) = (own.id.clone(), own.id.clone());
        let count = offers.len();
        Some(
            div()
                .m_3()
                .p_3()
                .flex()
                .flex_col()
                .gap_2p5()
                .rounded(theme.radius)
                .border_1()
                .border_dashed()
                .border_color(spark.opacity(0.7))
                .bg(spark.opacity(0.05))
                .child(div().text_sm().font_weight(FontWeight::MEDIUM).child("This is how it usually runs"))
                .children(rows)
                .child(div().h(px(1.)).bg(border))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Button::new("plan-accept")
                                .debug_selector(|| "plan-accept".into())
                                .primary()
                                .small()
                                .flex_1()
                                .label(if count == 1 {
                                    "Accept it".into()
                                } else {
                                    format!("Accept all {count}")
                                })
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.accept_all(&all, cx);
                                    this.focus.focus(window, cx);
                                })),
                        )
                        .child(Button::new("plan-leave-all").outline().small().label("Leave all").on_click(
                            cx.listener(move |this, _, window, cx| {
                                this.leave_all(&out, cx);
                                this.focus.focus(window, cx);
                            }),
                        )),
                ),
        )
    }

    fn keep(&mut self, service: &nexmap_model::Id, offer: &Offer, cx: &mut Context<Self>) {
        if self
            .change("Accept", cx, |d| {
                plan::accept(d, service, offer);
                Ok(())
            })
            .is_some()
        {
            audio::play(Sound::Connect, cx);
        }
    }

    fn leave_out(&mut self, service: &nexmap_model::Id, offer: &Offer, cx: &mut Context<Self>) {
        if self
            .change("Leave out", cx, |d| {
                plan::decline(d, service, offer);
                Ok(())
            })
            .is_some()
        {
            audio::play(Sound::Disconnect, cx);
        }
    }

    pub(super) fn accept_all(&mut self, service: &nexmap_model::Id, cx: &mut Context<Self>) {
        if self
            .change("Accept all", cx, |d| {
                plan::accept_all(d, service);
                Ok(())
            })
            .is_some()
        {
            audio::play(Sound::Connect, cx);
        }
    }

    fn leave_all(&mut self, service: &nexmap_model::Id, cx: &mut Context<Self>) {
        let done = self.change("Leave out", cx, |d| {
            let offers = d.services.get(service.as_str()).map(plan::offers).unwrap_or_default();
            offers.iter().for_each(|offer| plan::decline(d, service, offer));
            Ok(())
        });
        if done.is_some() {
            audio::play(Sound::Disconnect, cx);
        }
    }

    /// Adds what a need asks for beside the service that needs it, and joins the two.
    pub(super) fn fill(
        &mut self,
        service: &nexmap_model::Id,
        need: &nexmap_model::Id,
        role: &str,
        cx: &mut Context<Self>,
    ) {
        let own = Key::Service(service.clone());
        let made = self.change("Add service", cx, |d| {
            let at = d.services.get(service.as_str()).and_then(|s| d.host_of(s)).cloned();
            // One in a container of its own needs its own place, which only somebody can say.
            let on = at.filter(|t| t.kind != TargetKind::Internet);
            let kind = find(role).ok_or("Add it by its name instead.")?;
            let made = plan::add_service(d, Ok(kind), on.as_ref());
            plan::or(d, &own, need, &Key::Service(made.clone()))?;
            plan::accept(d, service, &Offer::Need(need.clone()));
            Ok(made)
        });
        let Some(made) = made else { return };
        audio::play(Sound::Place, cx);
        let words = format!("{} is there now, and joined.", self.name_of(&Key::Service(made)));
        self.say_done(words, cx);
    }
}
