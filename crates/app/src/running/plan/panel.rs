//! What is known: about one thing, about the whole, or about what stops.

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        menu::{DropdownMenu as _, PopupMenuItem},
        scroll::ScrollableElement as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_model::{
    DeviceType, Id, Lifecycle, Person, Protocol, Reach, Running, Service, ServicePort, StartOrder, Target,
};
use nexmap_running::{
    lasts::SOMETIME,
    net::{Doubt, Planned},
    plan::{self, Ask, Carries, Is, Key, Need, Way, advice},
};
use nexmap_services::{Group, find};

use super::{
    pick::Purpose,
    screen::{ORDER, symbol, symbol_in},
    view::Plan,
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    editor::{
        fields::{Field, Pick, choice, field},
        offers::offers,
        sprites::Finish,
    },
    home::pieces::{dot, icon_button},
    theme::{MONO, Signal},
    ui::{Tone, eyebrow},
};

pub(super) const WIDE: f32 = 304.;

/// As the diagram says it of devices.
const STATES: [(Lifecycle, &str); 4] = [
    (Lifecycle::Planned, "Planned"),
    (Lifecycle::Active, "Active"),
    (Lifecycle::Maintenance, "Under maintenance"),
    (Lifecycle::Decommissioned, "Taken out of use"),
];

/// A list that is long shows so many, and says how many more there are.
const MOST: usize = 7;

fn minutes(end: f32) -> String {
    if end <= 0. { "at once".into() } else { nexmap_running::lasts::short(end) }
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl Plan {
    pub(super) fn panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let finish = if cx.theme().is_dark() { Finish::Dark } else { Finish::Light };
        self.sprites.borrow_mut().begin(finish, window, cx);
        let inside = match (self.ask.clone(), self.chosen) {
            (Some(ask), _) => self.stops(&ask, window, cx),
            (None, Some(_)) if !self.also.is_empty() => self.several(window, cx),
            (None, Some(thing)) => self.one(thing, window, cx),
            _ => self.whole(window, cx),
        };
        div()
            .relative()
            .w(px(WIDE))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .child(
                div()
                    .id("plan-panel")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.panel_scroll)
                    .child(inside),
            )
            .vertical_scrollbar(&self.panel_scroll)
            .into_any_element()
    }

    /// The picture of a thing, whatever it is.
    pub(super) fn picture(&self, thing: usize, side: f32, window: &mut Window, cx: &mut App) -> Div {
        let Some(own) = self.design.things.get(thing) else { return div() };
        if let Some(id) = &own.picture {
            let found = self.pictures.borrow().get(id, side, window, cx);
            if let Some(picture) = found {
                return picture.element(side, cx);
            }
        }
        let ink = cx.theme().foreground.opacity(0.9);
        let plain = |glyph: Icon| {
            div()
                .size(px(side))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(icon(glyph).size(px(side)).text_color(ink))
        };
        match &own.is {
            Is::Machine(look) | Is::Strip(look) => {
                let image = self.sprites.borrow_mut().get(*look, side * 1.25, window, cx);
                let side = side * 1.25;
                div().size(px(side)).flex_none().children(image.map(|i| img(i).size_full()))
            }
            Is::People(_) => plain(Icon::People),
            Is::Power(None) => plain(Icon::Power),
            Is::Power(Some(_)) => symbol("nut", "monitoring", side, cx),
            Is::Line => symbol("internet-service", "other", side, cx),
            Is::Host | Is::Service => symbol(own.slug, own.group, side, cx),
        }
    }

    /// A part of the panel that can be closed.
    fn section(&self, name: &'static str, title: impl Into<SharedString>, cx: &mut Context<Self>) -> Div {
        self.section_with(name, title, None, cx)
    }

    /// The same, with a button at its right.
    fn section_with(
        &self,
        name: &'static str,
        title: impl Into<SharedString>,
        act: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> Div {
        let shut = self.shut.contains(name);
        let title = title.into();
        let (muted, ring) = (cx.theme().muted_foreground, cx.theme().ring);
        let head = div()
            .flex()
            .items_center()
            .min_h(px(20.))
            .child(
                div()
                    .id(SharedString::from(format!("plan-section-{name}")))
                    .debug_selector(move || format!("plan-section-{name}"))
                    .role(Role::Button)
                    .aria_label(title.clone())
                    .aria_expanded(!shut)
                    .tab_index(0)
                    .flex_1()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .rounded(px(3.))
                    .border_1()
                    .border_color(transparent_black())
                    .focus_visible(move |el| el.border_color(ring))
                    .cursor_pointer()
                    .child(
                        icon(if shut { Icon::ChevronRight } else { Icon::ChevronDown })
                            .size(px(10.))
                            .text_color(muted),
                    )
                    .child(eyebrow(title, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.shut.remove(name) {
                            this.shut.insert(name);
                        }
                        cx.notify();
                    })),
            )
            .children(act);
        div().flex().flex_col().gap_2().px_3().py_3().border_b_1().border_color(cx.theme().border).child(head)
    }

    fn is_open(&self, name: &'static str) -> bool {
        !self.shut.contains(name)
    }

    /// The rest of a list that shows its first few, as a button that opens it in place.
    fn rest(&self, name: &'static str, left: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        (left > 0).then(|| {
            Button::new(SharedString::from(format!("plan-rest-{name}")))
                .debug_selector(move || format!("plan-rest-{name}"))
                .ghost()
                .small()
                .label(format!("Show {left} more"))
                .on_click(cx.listener(move |this, _, _, cx| this.show_whole(name, cx)))
                .into_any_element()
        })
    }

    fn plus(
        &self,
        id: &'static str,
        label: &'static str,
        purpose: Purpose,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on = self.is_picking(&purpose);
        icon_button(id, Icon::Plus, label)
            .size(px(20.))
            .debug_selector(move || id.into())
            .when(on, |b| b.primary())
            .on_click(cx.listener(move |this, _, window, cx| {
                if this.is_picking(&purpose) {
                    this.picking = None;
                    return cx.notify();
                }
                this.pick(purpose.clone(), window, cx);
            }))
            .into_any_element()
    }

    /// The list to choose from, if it is open for this.
    fn list_for(&self, purpose: &Purpose, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        if self.is_picking(purpose) { self.picker(window, cx) } else { None }
    }

    /// One thing on a line, that can be pressed to go there.
    fn link(
        &self,
        thing: usize,
        aside: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (hover, muted, ring) = (cx.theme().accent, cx.theme().muted_foreground, cx.theme().ring);
        let own = self.design.things.get(thing);
        let name = own.map_or_else(String::new, |t| t.name.to_string());
        let small = if matches!(own.map(|t| t.is), Some(Is::Machine(_) | Is::Strip(_))) { 14.5 } else { 17. };
        div()
            .id(("plan-link", thing))
            .role(Role::Button)
            .aria_label(format!("Go to {name}"))
            .tab_index(0)
            .flex_1()
            .min_w_0()
            .mx(px(-6.))
            .px(px(5.))
            .h(px(27.))
            .flex()
            .items_center()
            .gap_2p5()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(transparent_black())
            .focus_visible(move |el| el.border_color(ring))
            .cursor_pointer()
            .hover(move |el| el.bg(hover))
            .child(
                div()
                    .w(px(18.))
                    .flex_none()
                    .flex()
                    .justify_center()
                    .child(self.picture(thing, small, window, cx)),
            )
            .child(div().flex_1().min_w_0().text_sm().truncate().child(name))
            .child(div().flex_none().max_w(px(108.)).truncate().text_xs().text_color(muted).child(aside))
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.ask.is_some() {
                    this.ask(thing, cx)
                } else {
                    this.choose(Some(thing), cx)
                }
                this.follow = true;
            }))
    }

    /// A line with a way to take it away again.
    fn removable(
        &self,
        (id, n): (&'static str, usize),
        line: impl IntoElement,
        label: String,
        cx: &mut Context<Self>,
        gone: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Div {
        div().flex().items_center().gap_1().child(line).child(
            icon_button((id, n), Icon::Close, label)
                .size(px(20.))
                .on_click(cx.listener(move |this, _, _, cx| gone(this, cx))),
        )
    }

    fn text(&self, what: Field, id: &Id, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        field(&self.session, what, std::slice::from_ref(id), window, cx).into_any_element()
    }

    fn quiet(text: impl Into<SharedString>, cx: &App) -> Div {
        div().text_xs().line_height(px(16.)).text_color(cx.theme().muted_foreground).child(text.into())
    }

    // ---- one thing ------------------------------------------------------------

    fn head(&mut self, thing: usize, line: String, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let own = self.design.things[thing].clone();
        let name = match &own.key {
            Key::Service(id) => Some((Field::ServiceName, id.clone())),
            Key::Person(id) => Some((Field::PersonName, id.clone())),
            Key::Device(id) => Some((Field::Name, id.clone())),
            _ => None,
        };
        let name = match name {
            Some((what, id)) => {
                let input = crate::editor::fields::cell(&self.session, what, &id, window, cx);
                if std::mem::take(&mut self.naming_it) {
                    input.focus_handle(cx).focus(window, cx);
                    window.defer(cx, |window, cx| {
                        window.dispatch_action(Box::new(gpui_kit::component::input::SelectAll), cx);
                    });
                }
                input.into_any_element()
            }
            None => div()
                .px_1()
                .font_weight(FontWeight::SEMIBOLD)
                .truncate()
                .child(SharedString::from(own.name.clone()))
                .into_any_element(),
        };
        let picture = self.picture(thing, 30., window, cx);
        let theme = cx.theme();
        let (border, ring, hover) = (theme.border, theme.ring, theme.accent);
        let service = own.key.service().is_some();
        let frame = div()
            .id("plan-picture")
            .debug_selector(|| "plan-picture".into())
            .flex_none()
            .size(px(48.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme.radius)
            .border_1()
            .border_color(border)
            .child(picture)
            .when(service, |el| {
                el.role(Role::Button)
                    .aria_label("Its picture. Choose another")
                    .tab_index(0)
                    .cursor_pointer()
                    .hover(move |el| el.bg(hover))
                    .focus_visible(move |el| el.border_color(ring))
                    .tooltip(crate::home::pieces::tip("Give it a picture of your own"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.picturing = !this.picturing;
                        this.picture_said = None;
                        cx.notify();
                    }))
            });
        div()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_3()
            .border_b_1()
            .border_color(border)
            .child(frame)
            .child(
                div().flex_1().min_w_0().child(div().font_weight(FontWeight::SEMIBOLD).child(name)).child(
                    div()
                        .px_1()
                        .font_family(MONO)
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .truncate()
                        .child(line),
                ),
            )
    }

    fn actions(&self, thing: usize, cx: &mut Context<Self>) -> Div {
        let own = &self.design.things[thing];
        let service = own.key.service().is_some();
        let machine = matches!(own.key, Key::Device(_));
        let kept = !matches!(own.key, Key::Mains | Key::Internet | Key::Nowhere);
        div()
            .flex()
            .items_center()
            .gap_1()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .when(own.key != Key::Nowhere, |el| {
                el.child(
                    Button::new("plan-one-ask")
                        .debug_selector(|| "plan-one-ask".into())
                        .outline()
                        .small()
                        .icon(icon(Icon::StressTest))
                        .label("What stops without it?")
                        .on_click(cx.listener(move |this, _, _, cx| this.ask(thing, cx))),
                )
            })
            .child(div().flex_1())
            .when(machine && crate::between::has_floors(self.session.read(cx).document(), cx), |el| {
                el.child(
                    icon_button("plan-one-floor", Icon::Location, crate::between::show_words()).on_click(
                        |_, window, cx| {
                            window.dispatch_action(Box::new(crate::keys::ShowOnFloor), cx);
                        },
                    ),
                )
            })
            .when(machine, |el| {
                el.child(
                    icon_button("plan-one-drawn", Icon::Topology, "Show where it is drawn")
                        .on_click(cx.listener(|this, _, _, cx| this.show_device(cx))),
                )
            })
            .when(service, |el| {
                el.child(
                    icon_button("plan-one-copy", Icon::Duplicate, "Make another like it")
                        .on_click(cx.listener(|this, _, _, cx| this.duplicate(cx))),
                )
            })
            .when(kept, |el| {
                el.child(
                    icon_button("plan-one-delete", Icon::Trash, "Delete it")
                        .debug_selector(|| "plan-one-delete".into())
                        .on_click(cx.listener(|this, _, window, cx| this.delete(window, cx))),
                )
            })
    }

    fn one(&mut self, thing: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let own = self.design.things[thing].clone();
        let line = match own.is {
            Is::Service | Is::Host => match find(own.slug) {
                Some(kind) => format!("{} · {}", kind.name, kind.group.label()),
                None => "Something of your own".into(),
            },
            Is::Machine(_) => {
                let known = |t: &str| (!t.is_empty()).then(|| t.to_owned());
                let kind = known(if own.slug.is_empty() { "" } else { plan::kind_name(own.slug) });
                let kind = kind.or_else(|| {
                    let device = self.document(cx).devices.get(own.key.device()?.as_str())?;
                    Some(device.device_type.label().to_owned())
                });
                let parts: Vec<String> = [kind, known(&own.address)].into_iter().flatten().collect();
                parts.join(" · ")
            }
            Is::People(1) => "1 person".into(),
            Is::People(count) => format!("{count} people"),
            Is::Power(Some(_)) => self.design.battery_words(thing).0,
            Is::Power(None) => "From the street".into(),
            Is::Strip(_) => "Gives power on".into(),
            Is::Line => "The line from outside".into(),
        };
        let mut all =
            div().flex().flex_col().child(self.head(thing, line, window, cx)).child(self.actions(thing, cx));
        if let Some(off) = self.design.off_words(thing) {
            let bad = Signal::of(cx).bad;
            all = all.child(
                div()
                    .px_3()
                    .pt_2()
                    .flex()
                    .gap_2p5()
                    .debug_selector(|| "plan-off".into())
                    .child(div().pt(px(6.)).child(dot(bad, 7.)))
                    .child(div().flex_1().min_w_0().text_sm().line_height(px(19.)).child(off)),
            );
        }
        if let Some(why) = self.design.battery_words(thing).1.filter(|_| matches!(own.is, Is::Power(Some(_))))
        {
            all = all.child(self.battery_gaps(thing, why, cx));
        }
        match &own.key {
            Key::Service(id) => {
                if let Some(service) = self.service(id, cx).cloned() {
                    all = self.of_service(all, thing, &service, window, cx);
                }
            }
            Key::Person(id) => {
                if let Some(person) = self.person(id, cx).cloned() {
                    all = self.of_person(all, thing, &person, window, cx);
                }
            }
            Key::Device(id) => all = self.of_device(all, thing, &id.clone(), window, cx),
            Key::Nowhere => {
                all = all.child(self.section("nowhere", "Without a machine", cx).child(Self::quiet(
                    "Nobody has said yet where these run. Drag each to its machine.",
                    cx,
                )));
                all = all.children(self.runs(thing, window, cx));
            }
            Key::Mains | Key::Internet => {
                all = all.children(self.runs(thing, window, cx)).children(self.used(thing, window, cx));
            }
        }
        all.into_any_element()
    }

    fn of_service(
        &mut self,
        mut all: Div,
        thing: usize,
        own: &Service,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = own.id.clone();
        all = all.children(self.offers(own, cx));
        if self.picturing || self.reading.is_some() || self.picture_said.is_some() {
            all = all.child(self.pictures_of(thing, own, window, cx));
        }
        let key = Key::Service(id.clone());
        all = all.child(self.needs(thing, &key, "Needs", window, cx)).children(self.used(thing, window, cx));
        if self.design.things[thing].is == Is::Host || !self.design.children(thing).is_empty() {
            all = all.children(self.runs(thing, window, cx));
        }
        all.child(self.where_it_is(thing, own, window, cx))
            .child(self.how_it_is_kept(thing, own, window, cx))
            .child(self.what_it_is(own, window, cx))
    }

    /// What it cannot do without, each with what for.
    fn needs(
        &self,
        thing: usize,
        owner: &Key,
        title: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let needs = self.design.things[thing].needs.clone();
        let purpose = Purpose::Needs(owner.clone());
        let plus = self.plus("plan-need-add", "Say what it needs", purpose.clone(), cx);
        let name = if needs.is_empty() { title.to_owned() } else { format!("{title} {}", needs.len()) };
        let mut section = self.section_with("needs", name, Some(plus), cx);
        if !self.is_open("needs") {
            return section;
        }
        section = section.children(self.list_for(&purpose, window, cx));
        if needs.is_empty() && !self.is_picking(&purpose) {
            let words = if matches!(owner, Key::Person(_)) {
                "Say what they use, and they are told of when it stops."
            } else {
                "Nothing, as far as anybody has said."
            };
            return section.child(Self::quiet(words, cx));
        }
        let rows: Vec<_> =
            needs.iter().enumerate().map(|(n, need)| self.need(owner, n, need, window, cx)).collect();
        section.children(rows)
    }

    fn need(&self, owner: &Key, n: usize, need: &Need, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let several = need.any.len() > 1;
        let (muted, edge) = (cx.theme().muted_foreground, cx.theme().input);
        let warning = Signal::of(cx).warning;
        let other = Purpose::Or(owner.clone(), need.id.clone());
        let rows: Vec<_> = need
            .any
            .iter()
            .enumerate()
            .map(|(i, thing)| {
                let on = self.design.machine(*thing);
                let aside =
                    if on == *thing { String::new() } else { self.design.things[on].name.to_string() };
                let line = self.link(*thing, aside, window, cx);
                let to = self.design.things[*thing].key.clone();
                let (owner, id) = (owner.clone(), need.id.clone());
                let label = format!("Take {} away from it", self.design.things[*thing].name);
                self.removable(("plan-part", n * 64 + i), line, label, cx, move |this, cx| {
                    let done = this.change("Take apart", cx, |d| {
                        plan::part(d, &owner, &id, &to);
                        Ok(())
                    });
                    if done.is_some() {
                        audio::play(Sound::Disconnect, cx);
                    }
                })
            })
            .collect();
        // What somebody uses says itself what it is for, unless they have said more.
        let person = matches!(owner, Key::Person(_));
        let own = match owner {
            Key::Person(id) => self.person(id, cx).map(|p| &p.needs),
            _ => None,
        };
        let said = own.is_none_or(|needs| needs.iter().any(|n| n.id == need.id && n.notes.is_some()));
        let what = match () {
            () if !said => "Uses".into(),
            () if need.what.is_empty() => "It cannot do without".into(),
            () => need.what.clone(),
        };
        let bare = person && !said && !several;
        let state = match (need.optional, several) {
            (true, _) => "goes on without",
            (false, true) if need.least > 1 => "several have to be there",
            (false, true) => "one of these is enough",
            _ => "",
        };
        let naming = self.shut_note(&need.id);
        if bare && !naming && !need.any.is_empty() {
            return div()
                .flex()
                .items_center()
                .gap_1()
                .child(div().flex_1().min_w_0().children(rows))
                .child(self.need_menu(owner, n, need, cx));
        }
        div()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_xs()
                    .text_color(muted)
                    .child(div().flex_1().min_w_0().truncate().child(SharedString::from(what)))
                    .child(div().flex_none().child(state))
                    .child(self.need_menu(owner, n, need, cx)),
            )
            .when(naming, |el| {
                let id = match owner {
                    Key::Service(id) | Key::Person(id) => id.clone(),
                    _ => return el,
                };
                el.child(div().py_1().child(self.text(Field::NeedNotes(need.id.clone()), &id, window, cx)))
            })
            .child(
                div()
                    .when(several, |el| el.ml(px(1.)).pl(px(9.)).border_l_1().border_color(edge))
                    .children(rows),
            )
            .children(need.named.as_ref().map(|name| self.open_name(name, n, cx)))
            .children(
                need.named
                    .as_ref()
                    .and_then(|name| self.list_for(&Purpose::Named(name.to_string()), window, cx)),
            )
            .when(need.any.is_empty() && need.named.is_none(), |el| {
                let words = if need.gone {
                    "It is not in the design any more."
                } else {
                    "Nothing here does that yet."
                };
                let (owner, id, picking) = (owner.clone(), need.id.clone(), other.clone());
                let choices = need.gone.then(|| {
                    let choose = Button::new(("plan-gone-choose", n))
                        .debug_selector(move || format!("plan-gone-choose-{n}"))
                        .outline()
                        .xsmall()
                        .label("Choose another")
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.pick(picking.clone(), window, cx)),
                        );
                    let without = Button::new(("plan-gone-without", n))
                        .debug_selector(move || format!("plan-gone-without-{n}"))
                        .ghost()
                        .xsmall()
                        .label("It no longer needs it")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.change("It no longer needs it", cx, |d| {
                                plan::change_need(d, &owner, &id, |_| false);
                                Ok(())
                            });
                        }));
                    div().flex().flex_wrap().gap_1p5().pb_1().child(choose).child(without)
                });
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .py_1()
                        .text_xs()
                        .text_color(warning)
                        .child(icon(Icon::Warning).size(px(13.)))
                        .child(words),
                )
                .children(choices)
            })
            .children(self.list_for(&other, window, cx))
    }

    /// A name of a table that nobody has explained yet, with the way to do that.
    fn open_name(&self, name: &str, n: usize, cx: &mut Context<Self>) -> Div {
        let purpose = Purpose::Named(name.to_owned());
        div()
            .flex()
            .items_center()
            .gap_1p5()
            .py_1()
            .text_xs()
            .text_color(Signal::of(cx).warning)
            .child(icon(Icon::Warning).size(px(13.)))
            .child(div().flex_1().min_w_0().child("Your table says so. What is it here?"))
            .child(
                Button::new(("plan-need-named", n))
                    .debug_selector(move || format!("plan-need-named-{n}"))
                    .outline()
                    .xsmall()
                    .label("Say what it is")
                    .on_click(cx.listener(move |this, _, window, cx| this.pick(purpose.clone(), window, cx))),
            )
    }

    /// Every name that is still open, with what waits for it. One answer counts for all of that.
    fn open_names(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let all = self.document(cx).open_names();
        if all.is_empty() {
            return None;
        }
        let section = self.section("names", format!("Names from your table {}", all.len()), cx);
        if !self.is_open("names") {
            return Some(section);
        }
        let (muted, hover, ring) = (cx.theme().muted_foreground, cx.theme().accent, cx.theme().ring);
        let radius = cx.theme().radius;
        let shown = self.first_of("names", all.len(), 8);
        let left = all.len() - shown;
        let rows: Vec<_> = all
            .into_iter()
            .take(shown)
            .enumerate()
            .map(|(n, own)| {
                let named = |ids: &[Id], one: &str, many: &str| {
                    let names: Vec<String> = ids
                        .iter()
                        .take(2)
                        .filter_map(|id| {
                            let thing = self.design.at(&Key::Service(id.clone()));
                            let thing = thing.or_else(|| self.design.at(&Key::Person(id.clone())))?;
                            Some(self.design.things[thing].name.to_string())
                        })
                        .collect();
                    let more = ids.len() - names.len();
                    let verb = if ids.len() == 1 { one } else { many };
                    let more = if more > 0 { format!(" and {more} more") } else { String::new() };
                    let names = names.join(if more.is_empty() { " and " } else { ", " });
                    (!ids.is_empty()).then(|| format!("{names}{more} {verb} it"))
                };
                let said = [named(&own.needed_by, "needs", "need"), named(&own.carries, "runs on", "run on")];
                let words = said.into_iter().flatten().collect::<Vec<_>>().join(". ");
                let purpose = Purpose::Named(own.name.clone());
                let list = self.list_for(&purpose, window, cx);
                div()
                    .child(
                        div()
                            .id(("plan-name", n))
                            .debug_selector(move || format!("plan-name-{n}"))
                            .role(Role::Button)
                            .aria_label(format!("Say what {} is. {words}", own.name))
                            .tab_index(0)
                            .mx(px(-6.))
                            .px(px(5.))
                            .py(px(4.))
                            .flex()
                            .items_center()
                            .gap_2p5()
                            .rounded(radius)
                            .border_1()
                            .border_color(transparent_black())
                            .focus_visible(move |el| el.border_color(ring))
                            .cursor_pointer()
                            .hover(move |el| el.bg(hover))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().text_sm().truncate().child(format!("“{}”", own.name)))
                                    .child(div().text_xs().text_color(muted).truncate().child(words)),
                            )
                            .child(icon(Icon::ChevronDown).size(px(11.)).text_color(muted))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if this.is_picking(&purpose) {
                                    this.picking = None;
                                    return cx.notify();
                                }
                                this.pick(purpose.clone(), window, cx);
                            })),
                    )
                    .children(list)
            })
            .collect();
        Some(
            section
                .child(Self::quiet(
                    "Nobody has said yet what these are. One answer counts wherever the name stands.",
                    cx,
                ))
                .children(rows)
                .children(self.rest("names", left, cx)),
        )
    }

    /// Whether the words of a need are being written.
    fn shut_note(&self, need: &Id) -> bool {
        self.naming.as_ref() == Some(need)
    }

    fn need_menu(
        &self,
        owner: &Key,
        n: usize,
        need: &Need,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let view = cx.entity().downgrade();
        let (owner, id, optional) = (owner.clone(), need.id.clone(), need.optional);
        let several = need.any.len();
        let least = need.least;
        icon_button(("plan-need-more", n), Icon::More, format!("More about {}", need.what))
            .size(px(20.))
            .dropdown_menu(move |menu, _, _| {
                let act = |go: fn(&mut Plan, &Key, &Id, &mut Window, &mut Context<Plan>)| {
                    let (view, owner, id) = (view.clone(), owner.clone(), id.clone());
                    move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                        let _ = view.update(cx, |this, cx| go(this, &owner, &id, window, cx));
                    }
                };
                let menu = menu
                    .min_w(px(220.))
                    .item(PopupMenuItem::new("Add one that will do as well").on_click(act(
                        |this, owner, id, window, cx| {
                            this.pick(Purpose::Or(owner.clone(), id.clone()), window, cx);
                        },
                    )))
                    .item(PopupMenuItem::new("Say what it is for").on_click(act(|this, _, id, _, cx| {
                        this.naming = Some(id.clone());
                        cx.notify();
                    })))
                    .separator()
                    .item(PopupMenuItem::new("It goes on without this").checked(optional).on_click(act(
                        |this, owner, id, _, cx| {
                            this.change("It goes on without", cx, |d| {
                                plan::change_need(d, owner, id, |n| {
                                    n.optional = if n.is_optional() { None } else { Some(true) };
                                    n.suggested = None;
                                    true
                                });
                                Ok(())
                            });
                        },
                    )));
                let menu = if several > 2 {
                    menu.item(
                        PopupMenuItem::new("Two of these have to be there").checked(least > 1).on_click(act(
                            |this, owner, id, _, cx| {
                                this.change("How many it needs", cx, |d| {
                                    plan::change_need(d, owner, id, |n| {
                                        n.at_least = if n.at_least.unwrap_or(1) > 1 { None } else { Some(2) };
                                        true
                                    });
                                    Ok(())
                                });
                            },
                        )),
                    )
                } else {
                    menu
                };
                menu.separator().item(PopupMenuItem::new("Remove this need").on_click(act(
                    |this, owner, id, _, cx| {
                        let done = this.change("Remove need", cx, |d| {
                            plan::change_need(d, owner, id, |_| false);
                            Ok(())
                        });
                        if done.is_some() {
                            audio::play(Sound::Disconnect, cx);
                        }
                    },
                )))
            })
    }

    fn used(&self, thing: usize, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let own = &self.design.things[thing];
        let key = own.key.clone();
        let users = self.design.users(thing).to_vec();
        let service = key.service().is_some();
        if users.is_empty() && !service && !matches!(key, Key::Internet) {
            return None;
        }
        let purpose = Purpose::UsedBy(key.clone());
        let plus = service.then(|| self.plus("plan-user-add", "Say who uses it", purpose.clone(), cx));
        let title =
            if users.is_empty() { "Needed by".to_owned() } else { format!("Needed by {}", users.len()) };
        let section = self.section_with("used", title, plus, cx);
        if !self.is_open("used") {
            return Some(section);
        }
        let rows: Vec<_> = users
            .iter()
            .take(MOST)
            .map(|i| {
                let user = &self.design.things[*i];
                let aside = match user.is {
                    Is::People(1) | Is::Machine(_) => String::new(),
                    Is::People(count) => format!("{count} people"),
                    _ => self.design.things[self.design.machine(*i)].name.to_string(),
                };
                div().flex().child(self.link(*i, aside, window, cx))
            })
            .collect();
        let rest = users.len().saturating_sub(MOST);
        Some(
            section
                .children(self.list_for(&purpose, window, cx))
                .when(users.is_empty() && !self.is_picking(&purpose), |el| {
                    el.child(Self::quiet("Nobody has said that they use it.", cx))
                })
                .child(div().flex().flex_col().children(rows))
                .when(rest > 0, |el| el.child(Self::quiet(format!("and {rest} more"), cx))),
        )
    }

    /// What runs on a thing.
    fn runs(&self, thing: usize, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let children = self.design.children(thing).to_vec();
        if !plan::can_carry(&self.design.things[thing].key) {
            return None;
        }
        let add = icon_button("plan-run-add", Icon::Plus, "Add a service on it")
            .size(px(20.))
            .debug_selector(|| "plan-run-add".into())
            .on_click(cx.listener(|this, _, window, cx| this.start_adding(window, cx)))
            .into_any_element();
        let title = if children.is_empty() { "Runs".to_owned() } else { format!("Runs {}", children.len()) };
        let section = self.section_with("runs", title, Some(add), cx);
        if !self.is_open("runs") {
            return Some(section);
        }
        let rows: Vec<_> = children
            .iter()
            .take(40)
            .map(|i| {
                let own = &self.design.things[*i];
                let below = self.design.children(*i).len();
                let aside =
                    if below > 0 { count(below, "service", "services") } else { own.port.to_string() };
                div().flex().child(self.link(*i, aside, window, cx))
            })
            .collect();
        let rest = children.len().saturating_sub(40);
        Some(
            section
                .when(children.is_empty(), |el| {
                    el.child(Self::quiet("Nothing yet. Press + and type two letters.", cx))
                })
                .child(div().flex().flex_col().children(rows))
                .when(rest > 0, |el| el.child(Self::quiet(format!("and {rest} more"), cx))),
        )
    }

    fn where_it_is(&self, thing: usize, own: &Service, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let section = self.section("where", "Where it is", cx);
        if !self.is_open("where") {
            return section;
        }
        let path = self.design.above(thing);
        let place = path.last().and_then(|i| self.design.places.get(self.design.things[*i].place)).cloned();
        let mut words: Vec<String> =
            path.iter().rev().map(|i| self.design.things[*i].name.to_string()).collect();
        if let Some(place) = place.filter(|p| !p.is_empty()) {
            words.insert(0, place.to_string());
        }
        let id = own.id.clone();
        let there: SharedString =
            if words.is_empty() { "Nowhere yet".into() } else { words.join(" › ").into() };
        let (there, place) = match own.open_place() {
            Some(name) => (format!("“{name}”, not known yet").into(), Purpose::Named(name.to_owned())),
            None => (there, Purpose::RunsOn),
        };
        let runs_on = self.pressable("plan-runs-on", "Runs on", there, place.clone(), cx);
        let ports: Vec<_> = own
            .ports
            .iter()
            .enumerate()
            .map(|(n, port)| {
                let (service, gone) = (id.clone(), port.id.clone());
                div()
                    .flex()
                    .items_end()
                    .gap_1()
                    .child(div().w(px(96.)).flex_none().child(self.text(
                        Field::ServicePort(port.id.clone()),
                        &id,
                        window,
                        cx,
                    )))
                    .child(self.text(Field::ServicePortName(port.id.clone()), &id, window, cx))
                    .child(
                        icon_button(("plan-port-gone", n), Icon::Close, "Remove this port")
                            .size(px(20.))
                            .mb(px(4.))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.change("Remove port", cx, |d| {
                                    d.services.update(service.as_str(), |s| s.ports.retain(|p| p.id != gone));
                                    Ok(())
                                });
                            })),
                    )
            })
            .collect();
        let subnets: Vec<Pick> = {
            let subnets = &self.document(cx).subnets;
            let named = subnets.iter().map(|s| {
                let name = s.name.as_deref().filter(|n| !n.trim().is_empty());
                Pick::new(
                    s.id.to_string(),
                    name.map_or_else(|| s.cidr.clone(), |n| format!("{n}, {}", s.cidr)),
                )
            });
            if subnets.is_empty() {
                Vec::new()
            } else {
                std::iter::once(Pick::new("", "Not said")).chain(named.take(200)).collect()
            }
        };
        let subnet = (!subnets.is_empty()).then(|| {
            let now = own.subnet_id.as_ref().map(|s| s.to_string()).unwrap_or_default();
            let (view, service) = (cx.entity().downgrade(), id.clone());
            choice("plan-subnet", "Subnet", Some(now.into()), subnets, cx, move |key, _, cx| {
                let subnet = (!key.is_empty()).then(|| Id::from(key.as_ref()));
                let _ = view.update(cx, |this, cx| {
                    this.change("Subnet", cx, |d| {
                        d.services.update(service.as_str(), |s| s.subnet_id = subnet);
                        Ok(())
                    });
                });
            })
        });
        let elsewhere: Vec<Target> = {
            let now = self.document(cx).host_of(own).cloned();
            own.runs_on.iter().filter(|t| Some(*t) != now.as_ref()).cloned().collect()
        };
        let add = id.clone();
        section
            .child(runs_on)
            .children(self.list_for(&place, window, cx))
            .child(
                // An address is often a name, and long. It has the line to itself.
                self.text(Field::ServiceAddress, &id, window, cx),
            )
            .child(self.text(Field::ServicePublicName, &id, window, cx))
            .child(self.reached(own, cx))
            .children(self.share(own, window, cx))
            .child(self.text(Field::ServiceNetwork, &id, window, cx))
            .children(subnet)
            .children(ports)
            .child(div().flex().child(
                Button::new("plan-port-add").ghost().xsmall().icon(icon(Icon::Plus)).label("Port").on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.change("Add port", cx, |d| {
                            let port = ServicePort { port: None, ..ServicePort::new(1, Protocol::Tcp) };
                            d.services.update(add.as_str(), |s| s.ports.push(port));
                            Ok(())
                        });
                    }),
                ),
            ))
            .child(self.targets(
                ("plan-moves", "Moves to, when that is gone"),
                &elsewhere,
                Purpose::MovesTo(id.clone()),
                "It stays where it is.",
                |s, t| s.runs_on.retain(|o| o != t),
                own,
                window,
                cx,
            ))
    }

    /// From where it is reached, and through what where that is from outside.
    fn reached(&self, own: &Service, cx: &mut Context<Self>) -> Div {
        let id = own.id.clone();
        let picks = vec![
            Pick::new("", "Not said"),
            Pick::new("open", "Open to the internet"),
            Pick::new("inside", "Only inside"),
        ];
        let now = own.reach.as_ref().map(|r| r.as_str().to_owned()).unwrap_or_default();
        let (view, service) = (cx.entity().downgrade(), id.clone());
        let from = choice("plan-reach", "Reached from", Some(now.into()), picks, cx, move |key, _, cx| {
            let reach = (!key.is_empty()).then(|| Reach::from(key.as_ref()));
            let _ = view.update(cx, |this, cx| {
                this.change("Reached from", cx, |d| {
                    // One that is the only way in for others already is most likely this one's too.
                    let others = d.services.iter().filter(|s| s.id != service);
                    let mut doors: Vec<Id> = others.filter_map(|s| s.through_id.clone()).collect();
                    doors.dedup();
                    let door = match doors.as_slice() {
                        [one] if *one != service => Some(one.clone()),
                        _ => None,
                    };
                    d.services.update(service.as_str(), |s| {
                        s.through_id = match reach {
                            Some(Reach::Open) => s.through_id.take().or(door),
                            _ => None,
                        };
                        s.reach = reach;
                    });
                    Ok(())
                });
            });
        });
        let through = (own.reach == Some(Reach::Open)).then(|| {
            let document = self.document(cx);
            // Proxies and tunnels first, as it is nearly always one of them.
            let is_door = |s: &Service| {
                let group = s.kind.as_deref().and_then(find).map(|k| k.group);
                matches!(group, Some(Group::Web | Group::Network))
            };
            let mut all: Vec<&Service> = document.services.iter().filter(|s| s.id != own.id).collect();
            all.sort_by_key(|s| !is_door(s));
            let named = all.into_iter().take(200).map(|s| Pick::new(s.id.to_string(), s.name.clone()));
            let picks = std::iter::once(Pick::new("", "Nothing, it is open itself")).chain(named).collect();
            let now = own.through_id.as_ref().map(ToString::to_string).unwrap_or_default();
            let (view, service) = (cx.entity().downgrade(), id.clone());
            choice("plan-through", "Through", Some(now.into()), picks, cx, move |key, _, cx| {
                let through = (!key.is_empty()).then(|| Id::from(key.as_ref()));
                let _ = view.update(cx, |this, cx| {
                    this.change("Reached through", cx, |d| {
                        d.services.update(service.as_str(), |s| s.through_id = through);
                        Ok(())
                    });
                });
            })
        });
        div().flex().gap_2().child(from).children(through)
    }

    /// Which storage of its machine a share is on, and how large it is.
    fn share(&self, own: &Service, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let is_share = matches!(own.kind.as_deref(), Some("nfs-server" | "samba" | "iscsi-target"));
        if !is_share && own.pool_id.is_none() {
            return None;
        }
        let id = own.id.clone();
        let document = self.document(cx);
        let machine = Running::new(document).machine(&own.id).map(|d| d.id.clone());
        let pools = machine.as_ref().and_then(|m| Some(document.devices.get(m.as_str())?.pools.as_slice()));
        let picks: Vec<Pick> = std::iter::once(Pick::new("", "Not said"))
            .chain(pools.unwrap_or_default().iter().map(|p| Pick::new(p.id.to_string(), p.name.clone())))
            .collect();
        let on = (picks.len() > 1).then(|| {
            let now = own.pool_id.as_ref().map(ToString::to_string).unwrap_or_default();
            let (view, service) = (cx.entity().downgrade(), id.clone());
            choice("plan-pool", "Is on", Some(now.into()), picks, cx, move |key, _, cx| {
                let pool = (!key.is_empty()).then(|| Id::from(key.as_ref()));
                let _ = view.update(cx, |this, cx| {
                    this.change("Storage", cx, |d| {
                        d.services.update(service.as_str(), |s| s.pool_id = pool);
                        Ok(())
                    });
                });
            })
        });
        let size = self.text(Field::ServiceSize, &id, window, cx);
        Some(div().flex().gap_2().children(on).child(size))
    }

    /// A value that is chosen from a list.
    fn pressable(
        &self,
        id: impl Into<SharedString>,
        name: impl Into<SharedString>,
        value: SharedString,
        purpose: Purpose,
        cx: &mut Context<Self>,
    ) -> Div {
        let (id, name): (SharedString, SharedString) = (id.into(), name.into());
        let theme = cx.theme();
        let (ring, hover) = (theme.ring, theme.accent);
        div().flex().flex_col().gap_1().child(eyebrow(name.clone(), cx)).child(
            div()
                .id(id.clone())
                .debug_selector(move || id.to_string())
                .role(Role::Button)
                .aria_label(format!("{name}: {value}. Change it"))
                .tab_index(0)
                .min_h(px(28.))
                .px_2()
                .py(px(4.))
                .flex()
                .items_center()
                .gap_2()
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.input)
                .when(theme.is_dark(), |el| el.bg(theme.foreground.opacity(0.035)))
                .cursor_pointer()
                .hover(move |el| el.bg(hover))
                .focus_visible(move |el| el.border_color(ring))
                .child(div().flex_1().min_w_0().text_sm().line_height(px(18.)).child(value))
                .child(icon(Icon::ChevronDown).size(px(11.)).text_color(theme.muted_foreground))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if this.is_picking(&purpose) {
                        this.picking = None;
                        return cx.notify();
                    }
                    this.pick(purpose.clone(), window, cx);
                })),
        )
    }

    /// A list of things of the design that a service says something about.
    #[allow(clippy::too_many_arguments)]
    fn targets(
        &self,
        (id, name): (&'static str, &'static str),
        targets: &[Target],
        purpose: Purpose,
        nothing: &'static str,
        gone: fn(&mut Service, &Target),
        own: &Service,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let plus = self.plus(id, "Add", purpose.clone(), cx);
        let rows: Vec<_> = targets
            .iter()
            .enumerate()
            .map(|(n, target)| {
                let at = Key::of(target).and_then(|key| self.design.at(&key));
                let (service, target) = (own.id.clone(), target.clone());
                let line = match at {
                    Some(at) => self.link(at, String::new(), window, cx).into_any_element(),
                    None => {
                        div().flex_1().child(Self::quiet("Not in the design any more", cx)).into_any_element()
                    }
                };
                self.removable((id, n), line, "Remove".into(), cx, move |this, cx| {
                    this.change("Remove", cx, |d| {
                        d.services.update(service.as_str(), |s| gone(s, &target));
                        Ok(())
                    });
                })
            })
            .collect();
        let empty = rows.is_empty() && !self.is_picking(&purpose);
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(div().flex().items_center().child(div().flex_1().child(eyebrow(name, cx))).child(plus))
            .children(self.list_for(&purpose, window, cx))
            .children(rows)
            .when(empty && !nothing.is_empty(), |el| el.child(Self::quiet(nothing, cx)))
    }

    fn how_it_is_kept(
        &self,
        _thing: usize,
        own: &Service,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let section = self.section("kept", "How it is kept", cx);
        if !self.is_open("kept") {
            return section;
        }
        let id = own.id.clone();
        let warning = Signal::of(cx).warning;
        let blank = |t: &Option<String>| t.as_deref().is_none_or(|t| t.trim().is_empty());
        let keeps = !blank(&own.data) || !own.data_on.is_empty();
        let bare = keeps && blank(&own.backup) && own.backup_to.is_empty();
        let keeper = Purpose::Keeper(id.clone());
        let plus = self.plus("plan-keeper-add", "Add somebody", keeper.clone(), cx);
        let keepers: Vec<_> = own
            .keepers
            .iter()
            .enumerate()
            .map(|(n, who)| {
                let at = self.design.at(&Key::Person(who.clone()));
                let (service, who) = (id.clone(), who.clone());
                let line = match at {
                    Some(at) => self.link(at, String::new(), window, cx).into_any_element(),
                    None => {
                        div().flex_1().child(Self::quiet("Not in the design any more", cx)).into_any_element()
                    }
                };
                self.removable(("plan-keeper", n), line, "Remove".into(), cx, move |this, cx| {
                    this.change("Who looks after it", cx, |d| {
                        d.services.update(service.as_str(), |s| s.keepers.retain(|k| *k != who));
                        Ok(())
                    });
                })
            })
            .collect();
        section
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .child(div().flex_1().child(eyebrow("Looked after by", cx)))
                            .child(plus),
                    )
                    .children(self.list_for(&keeper, window, cx))
                    .when(keepers.is_empty() && !self.is_picking(&keeper), |el| {
                        el.child(Self::quiet("Nobody yet", cx))
                    })
                    .children(keepers),
            )
            .child(self.text(Field::ServiceData, &id, window, cx))
            .child(self.targets(
                ("plan-data-on", "Kept on"),
                &own.data_on,
                Purpose::DataOn(id.clone()),
                "On what it runs on.",
                |s, t| s.data_on.retain(|o| o != t),
                own,
                window,
                cx,
            ))
            .child(self.text(Field::ServiceBackup, &id, window, cx))
            .child(self.targets(
                ("plan-backup-to", "Backed up by"),
                &own.backup_to,
                Purpose::BackupTo(id.clone()),
                if bare || !blank(&own.backup) { "" } else { "Nothing" },
                |s, t| s.backup_to.retain(|o| o != t),
                own,
                window,
                cx,
            ))
            .when(bare, |el| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .text_xs()
                        .text_color(warning)
                        .child(icon(Icon::Warning).size(px(13.)))
                        .child("It keeps data, and nothing copies it."),
                )
            })
            .child(self.text(Field::ServiceStart, &id, window, cx))
            .child(self.start_order(own, cx))
            .when(own.priority.is_some(), |el| el.child(self.text(Field::ServicePriority, &id, window, cx)))
            .child(self.text(Field::ServiceNotes, &id, window, cx))
    }

    /// When it is started again after a power cut, among the others.
    fn start_order(&self, own: &Service, cx: &mut Context<Self>) -> Div {
        let mut picks = vec![
            Pick::new("", "Not said"),
            Pick::new("first", "First, with all that it needs"),
            Pick::new("soon", "Soon after"),
            Pick::new("later", "It can wait"),
        ];
        // From a later version, perhaps.
        let now = own.start_order.as_ref().map_or("", |o| o.as_str()).to_owned();
        if !now.is_empty() && !StartOrder::ALL.iter().any(|o| o.as_str() == now) {
            picks.push(Pick::new(now.clone(), now.clone()));
        }
        let (view, service) = (cx.entity().downgrade(), own.id.clone());
        choice("plan-order", "After a power cut", Some(now.into()), picks, cx, move |key, _, cx| {
            let order = (!key.is_empty()).then(|| StartOrder::from(key.as_ref()));
            let _ = view.update(cx, |this, cx| {
                this.change("After a power cut", cx, |d| {
                    d.services.update(service.as_str(), |s| s.start_order = order);
                    Ok(())
                });
            });
        })
    }

    fn what_it_is(&self, own: &Service, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let section = self.section("what", "What it is", cx);
        if !self.is_open("what") {
            return section;
        }
        let id = own.id.clone();
        let kind = own.kind.as_deref().and_then(find);
        let value: SharedString = match (&own.kind, kind) {
            (_, Some(kind)) => kind.name.into(),
            // From a later version, perhaps.
            (Some(word), None) => word.clone().into(),
            (None, None) => "Something of your own".into(),
        };
        let purpose = Purpose::Kind(id.clone());
        let picks: Vec<Pick> = Group::ALL.iter().map(|g| Pick::new(g.slug(), g.label())).collect();
        let group = kind.is_none().then(|| {
            let now = own.group.clone().unwrap_or_else(|| Group::Other.slug().into());
            let (view, service) = (cx.entity().downgrade(), id.clone());
            choice("plan-group", "Drawn as", Some(now.into()), picks, cx, move |key, _, cx| {
                let group = (key.as_ref() != Group::Other.slug()).then(|| key.to_string());
                let _ = view.update(cx, |this, cx| {
                    this.change("Drawn as", cx, |d| {
                        d.services.update(service.as_str(), |s| s.group = group);
                        Ok(())
                    });
                });
            })
        });
        let named = STATES.iter().map(|(state, words)| Pick::new(state.as_str().to_owned(), *words));
        let states: Vec<Pick> =
            [Pick::new("", "Not set, counts as in use")].into_iter().chain(named).collect();
        let now = own.status.as_ref().map_or("", Lifecycle::as_str).to_owned();
        let (view, service) = (cx.entity().downgrade(), id.clone());
        let status = choice("plan-status", "Status", Some(now.into()), states, cx, move |key, _, cx| {
            let status = (!key.is_empty()).then(|| Lifecycle::from(key.as_ref()));
            let _ = view.update(cx, |this, cx| {
                this.change("Status", cx, |d| {
                    d.services.update(service.as_str(), |s| s.status = status);
                    Ok(())
                });
            });
        });
        let is_container = own.image.is_some() || own.project.is_some() || own.container.is_some();
        let mine = kind.is_some().then(|| {
            let service = id.clone();
            Button::new("plan-own-kind").ghost().xsmall().label("Make it something of my own").on_click(
                cx.listener(move |this, _, _, cx| {
                    this.change("What it is", cx, |d| {
                        d.services.update(service.as_str(), |s| {
                            s.group = s.kind.take().and_then(|k| Some(find(&k)?.group.slug().to_owned()));
                        });
                        Ok(())
                    });
                }),
            )
        });
        section
            .children(kind.map(|k| Self::quiet(k.what, cx)))
            .child(self.pressable("plan-kind", "Kind", value, purpose.clone(), cx))
            .children(self.list_for(&purpose, window, cx))
            .children(group)
            .child(status)
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(self.text(Field::ServiceVersion, &id, window, cx))
                    .child(self.text(Field::ServiceImage, &id, window, cx)),
            )
            // They tell it from another one of its name, when a Compose file is read again.
            .children(is_container.then(|| {
                div()
                    .flex()
                    .gap_2()
                    .child(self.text(Field::ServiceProject, &id, window, cx))
                    .child(self.text(Field::ServiceContainer, &id, window, cx))
            }))
            .children(mine.map(|b| div().flex().child(b)))
    }

    fn of_person(
        &mut self,
        all: Div,
        thing: usize,
        own: &Person,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = own.id.clone();
        let key = Key::Person(id.clone());
        let keeps: Vec<usize> = self
            .document(cx)
            .services
            .iter()
            .filter(|s| s.keepers.contains(&id))
            .filter_map(|s| self.design.at(&Key::Service(s.id.clone())))
            .collect();
        let kept = (!keeps.is_empty()).then(|| {
            let rows: Vec<_> = keeps
                .iter()
                .take(MOST)
                .map(|i| {
                    let on = self.design.things[self.design.machine(*i)].name.to_string();
                    div().flex().child(self.link(*i, on, window, cx))
                })
                .collect();
            let rest = keeps.len().saturating_sub(MOST);
            let open = self.is_open("keeps");
            self.section("keeps", format!("Looks after {}", keeps.len()), cx).when(open, |el| {
                el.child(div().flex().flex_col().children(rows))
                    .when(rest > 0, |el| el.child(Self::quiet(format!("and {rest} more"), cx)))
            })
        });
        let (at, team) = (Purpose::At(id.clone()), Purpose::Team(id.clone()));
        let list = |this: &Self,
                    ids: &[Id],
                    name: &'static str,
                    of: fn(Id) -> Key,
                    gone: fn(&mut Person, &Id),
                    window: &mut Window,
                    cx: &mut Context<Self>| {
            let rows: Vec<_> = ids
                .iter()
                .enumerate()
                .map(|(n, one)| {
                    let (person, one) = (id.clone(), one.clone());
                    let line = match this.design.at(&of(one.clone())) {
                        Some(at) => this.link(at, String::new(), window, cx).into_any_element(),
                        None => div()
                            .flex_1()
                            .child(Self::quiet("Not in the design any more", cx))
                            .into_any_element(),
                    };
                    this.removable((name, n), line, "Remove".into(), cx, move |this, cx| {
                        this.change("Remove", cx, |d| {
                            d.people.update(person.as_str(), |p| gone(p, &one));
                            Ok(())
                        });
                    })
                })
                .collect();
            rows
        };
        let devices = list(
            self,
            &own.devices,
            "plan-at-gone",
            Key::Device,
            |p, id| p.devices.retain(|d| d != id),
            window,
            cx,
        );
        let teams = list(
            self,
            &own.teams,
            "plan-team-gone",
            Key::Person,
            |p, id| p.teams.retain(|d| d != id),
            window,
            cx,
        );
        let plus_at = self.plus("plan-at-add", "Say what they work at", at.clone(), cx);
        let plus_team = self.plus("plan-team-add", "Put them in a team", team.clone(), cx);
        let about = self.section("who", "Who they are", cx);
        let open = self.is_open("who");
        all.child(self.needs(thing, &key, "Uses", window, cx)).children(kept).child(about.when(open, |el| {
            el.child(
                div()
                    .flex()
                    .gap_2()
                    .child(div().w(px(84.)).flex_none().child(self.text(Field::PersonSize, &id, window, cx)))
                    .child(self.text(Field::PersonRole, &id, window, cx)),
            )
            .child(self.text(Field::PersonContact, &id, window, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(div().flex_1().child(eyebrow("Works at", cx)))
                    .child(plus_at),
            )
            .children(self.list_for(&at, window, cx))
            .children(devices)
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(div().flex_1().child(eyebrow("In the team", cx)))
                    .child(plus_team),
            )
            .children(self.list_for(&team, window, cx))
            .children(teams)
            .child(self.text(Field::PersonNotes, &id, window, cx))
        }))
    }

    fn of_device(
        &mut self,
        mut all: Div,
        thing: usize,
        id: &Id,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let own = self.design.things[thing].clone();
        let machine = matches!(own.is, Is::Machine(_));
        if machine {
            all = all.children(self.runs(thing, window, cx));
        }
        if let Some(system) = own.system {
            let line = div().flex().child(self.link(system, String::new(), window, cx));
            all = all.child(self.section("system", "Its system", cx).child(line));
        }
        all = all.children(self.used(thing, window, cx));
        let carried: Vec<usize> =
            (0..self.design.things.len()).filter(|i| self.design.things[*i].feeds.contains(&thing)).collect();
        if !carried.is_empty() {
            let rows: Vec<_> = carried
                .iter()
                .take(12)
                .map(|i| div().flex().child(self.link(*i, String::new(), window, cx)))
                .collect();
            let rest = carried.len().saturating_sub(12);
            let title = if own.is == Is::Line { "Goes to" } else { "Gives power to" };
            let open = self.is_open("carries");
            all = all.child(self.section("carries", format!("{title} {}", carried.len()), cx).when(
                open,
                |el| {
                    el.child(div().flex().flex_col().children(rows))
                        .when(rest > 0, |el| el.child(Self::quiet(format!("and {rest} more"), cx)))
                },
            ));
        }
        if carried.is_empty() && matches!(own.is, Is::Line | Is::Power(Some(_))) {
            let words = if own.is == Is::Line {
                "Nothing is joined to it yet. Take the joining tool, or press J, and draw a line from it to your router."
            } else {
                "Nothing is plugged into it yet. Take the joining tool, or press J, and draw a line from it to a machine."
            };
            all = all.child(self.section("carries", "What hangs on it", cx).child(Self::quiet(words, cx)));
        }
        let powered =
            self.document(cx).devices.get(id.as_str()).is_some_and(|d| {
                !matches!(d.device_type, DeviceType::Cloud | DeviceType::Isp | DeviceType::Vm)
            });
        if powered {
            let purpose = Purpose::Into(id.clone());
            let document = self.document(cx);
            let net = &self.design.net;
            let written = document.plugs.iter().filter(|p| p.device_id == *id);
            let outlets: Vec<Option<Id>> = written.map(|p| p.outlet_id.clone()).collect();
            let name_of = |into: Option<&Id>| {
                let at = into.map_or(Some(0), |id| net.of(id)).and_then(|n| self.design.thing_of(n));
                at.map_or_else(
                    || "Something without a name".into(),
                    |i| self.design.things[i].name.to_string(),
                )
            };
            let cords: Vec<SharedString> = plan::cords(document, net, id)
                .iter()
                .enumerate()
                .map(|(n, into)| {
                    let port =
                        into.as_ref().zip(outlets.get(n).cloned().flatten()).and_then(|(into, outlet)| {
                            document.devices.get(into.as_str())?.interface(outlet.as_str())
                        });
                    let name = name_of(into.as_ref());
                    port.map_or_else(|| name.clone(), |port| format!("{name}, {}", port.name)).into()
                })
                .collect();
            // What comes over a cable of the network, from the switch.
            let node = self.design.node(thing);
            let over = net.leads.iter().filter(|l| l.power && Some(l.to) == node && l.id.is_some());
            let over: Vec<String> = over
                .filter_map(|l| net.nodes.get(l.from)?.device.as_ref())
                .map(|d| name_of(Some(d)))
                .collect();
            // As in the racks: where nothing says that the switch gives power, it is not known.
            let is_open = !over.is_empty()
                && nexmap_rack::poe::unfed(document)
                    .iter()
                    .any(|own| own.device == *id && own.why == nexmap_rack::poe::Why::NotKnown);
            let is_dark = self.design.is_dark(thing);
            let value: SharedString = match (cords.first(), over.is_empty()) {
                (Some(only), _) => only.clone(),
                (None, false) if is_open => format!("{}, if it gives PoE", over.join(", ")).into(),
                (None, false) => over.join(", ").into(),
                (None, true) if is_dark => "Nothing that gives power".into(),
                (None, true) => "Its own battery".into(),
            };
            // Which outlet is asked in the same place, once it is known of what.
            let outlet = self.picking.as_ref().map(|p| p.purpose.clone());
            let outlet = outlet.filter(|p| matches!(p, Purpose::Outlet(device, _) if device == id));
            let open = self.is_open("power");
            let ups = matches!(own.is, Is::Power(Some(_)));
            let mut fields: Vec<AnyElement> = Vec::new();
            if cords.len() < 2 {
                fields.push(
                    self.pressable("plan-into", "Plugged into", value, purpose.clone(), cx)
                        .into_any_element(),
                );
                fields.extend(self.list_for(&purpose, window, cx).map(IntoElement::into_any_element));
            }
            for (n, value) in cords.iter().enumerate().filter(|_| cords.len() > 1) {
                let (purpose, id) = (Purpose::Cord(id.clone(), n), id.clone());
                let name = format!("Cord {}", n + 1);
                let label = format!("Take cord {} away", n + 1);
                let field =
                    self.pressable(format!("plan-cord-{n}"), name, value.clone(), purpose.clone(), cx);
                let field = div().flex_1().min_w_0().child(field);
                let row = self.removable(("plan-cord-off", n), field, label, cx, move |this, cx| {
                    let done = this.change("Take a cord away", cx, |d| {
                        plan::remove_cord(d, &id, n);
                        Ok(())
                    });
                    if done.is_some() {
                        audio::play(Sound::Disconnect, cx);
                    }
                });
                fields.push(row.items_end().into_any_element());
                fields.extend(self.list_for(&purpose, window, cx).map(IntoElement::into_any_element));
            }
            // A machine with two supplies has two cords, and they are best in two places.
            if over.is_empty() && !cords.is_empty() {
                let another = Purpose::AnotherCord(id.clone());
                let picking = another.clone();
                let button = Button::new("plan-another-cord")
                    .debug_selector(|| "plan-another-cord".into())
                    .ghost()
                    .xsmall()
                    .label("Another cord")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if this.is_picking(&picking) {
                            this.picking = None;
                            return cx.notify();
                        }
                        this.pick(picking.clone(), window, cx);
                    }));
                fields.push(div().flex().child(button).into_any_element());
                fields.extend(self.list_for(&another, window, cx).map(IntoElement::into_any_element));
            }
            all = all.child(self.section("power", "Power", cx).when(open, |el| {
                el.children(fields)
                    .children(outlet.and_then(|purpose| self.list_for(&purpose, window, cx)))
                    .when(ups, |el| el.child(self.text(Field::Battery, id, window, cx)))
                    .when(!ups && !matches!(own.is, Is::Strip(_)), |el| {
                        el.child(self.text(Field::Watts, id, window, cx))
                    })
            }));
        }
        let open = self.is_open("device");
        all.child(self.section("device", "Where it is", cx).when(open, |el| {
            el.children(offers(&self.session, id, cx))
                .child(self.text(Field::Address, id, window, cx))
                .when(machine, |el| {
                    el.child(self.text(Field::Hostname, id, window, cx))
                        .child(self.text(Field::System, id, window, cx))
                        .child(self.text(Field::Inside, id, window, cx))
                        .child(self.text(Field::Storage, id, window, cx))
                })
                .child(self.text(Field::Notes, id, window, cx))
                .child(Self::quiet("The rest is known where it is drawn: on the diagram or in its rack.", cx))
        }))
    }

    /// What is missing to say how long a battery lasts, with the way to where it is written down.
    fn battery_gaps(&self, thing: usize, why: String, cx: &mut Context<Self>) -> Div {
        let open = self.design.without_watts(thing);
        let first = open.first().copied();
        div()
            .px_3()
            .pt_2()
            .flex()
            .flex_col()
            .gap_1()
            .debug_selector(|| "plan-battery-gaps".into())
            .child(
                div()
                    .flex()
                    .gap_2p5()
                    .child(div().pt(px(6.)).child(dot(Signal::of(cx).warning, 7.)))
                    .child(div().flex_1().min_w_0().text_sm().line_height(px(19.)).child(why)),
            )
            .children(first.map(|first| {
                let name = self.design.things[first].name.clone();
                div().flex().pl(px(17.)).child(
                    Button::new("plan-battery-watts")
                        .debug_selector(|| "plan-battery-watts".into())
                        .outline()
                        .xsmall()
                        .label(format!("Write down the watts of {name}"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            // All of them, so that the arrow keys of the search go from one to the next.
                            this.found_set = open.iter().copied().collect();
                            (this.found, this.found_at) = (open.clone(), 0);
                            this.choose(Some(first), cx);
                            this.follow = true;
                        })),
                )
            }))
    }

    /// What is not known, why, and the way to fill it in.
    fn unsaid(&mut self, ask: &Ask, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let design = self.design.clone();
        let all = ask.unsaid(&design);
        if all.is_empty() {
            return None;
        }
        let shown = self.first_of("unsaid", all.len(), 4);
        let more = self.rest("unsaid", all.len() - shown, cx);
        let rows: Vec<Div> = all[..shown]
            .iter()
            .enumerate()
            .map(|(n, own)| {
                let which = &own.which;
                let mut names: Vec<String> =
                    which.iter().take(3).map(|i| design.things[*i].name.to_string()).collect();
                if which.len() > 3 {
                    names.push(format!("{} more", which.len() - 3));
                }
                let at = own.at.map(|at| (at, design.things[at].key.clone()));
                let (label, purpose) = match (own.doubt, &at) {
                    (Doubt::Place(_), Some((_, Key::Service(id)))) => {
                        ("Say where it runs", Some(Purpose::PlaceOf(id.clone())))
                    }
                    (Doubt::Cable(_), Some((_, Key::Device(id)))) => {
                        ("Say what it is cabled to", Some(Purpose::Cable(id.clone())))
                    }
                    (Doubt::Load(_), _) => ("Look at what hangs on it", None),
                    _ => ("Look at it", None),
                };
                let list = purpose.as_ref().and_then(|p| self.list_for(p, window, cx));
                let target = match own.doubt {
                    Doubt::Load(_) => {
                        let open = at.as_ref().and_then(|(at, _)| design.without_watts(*at).first().copied());
                        open.or(at.as_ref().map(|a| a.0))
                    }
                    _ => at.as_ref().map(|a| a.0),
                };
                let button = target.map(|target| {
                    Button::new(("plan-unsaid", n))
                        .debug_selector(move || format!("plan-unsaid-{n}"))
                        .outline()
                        .xsmall()
                        .label(label)
                        .on_click(cx.listener(move |this, _, window, cx| match &purpose {
                            Some(purpose) if this.is_picking(purpose) => {
                                this.picking = None;
                                cx.notify();
                            }
                            Some(purpose) => this.pick(purpose.clone(), window, cx),
                            None => {
                                this.calm(cx);
                                this.choose(Some(target), cx);
                                this.follow = true;
                            }
                        }))
                });
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .pb_1()
                    .child(
                        div()
                            .flex()
                            .gap_2p5()
                            .child(div().pt(px(6.)).child(dot(Signal::of(cx).warning, 7.)))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_sm()
                                    .line_height(px(19.))
                                    .child(own.words.clone()),
                            ),
                    )
                    .child(
                        div()
                            .pl(px(17.))
                            .child(Self::quiet(format!("Hangs on it: {}.", names.join(", ")), cx)),
                    )
                    .children(button.map(|b| div().pl(px(17.)).flex().child(b)))
                    .children(list)
            })
            .collect();
        let open = self.is_open("unsaid");
        let title = ask.open_number(&design).map_or("Not known".into(), |n| format!("Not known, {n}"));
        Some(self.section("unsaid", title, cx).when(open, |el| {
            el.child(Self::quiet(
                "They may stop, be cut off or go on. Something about them is not written down.",
                cx,
            ))
            .children(rows)
            .children(more)
        }))
    }

    /// Things that run on and have lost something, in a list of their own.
    fn lost(
        &mut self,
        (name, title): (&'static str, &str),
        words: &'static str,
        all: &[usize],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        self.few((name, title), words, (all, 8), window, cx)
    }

    /// The same with only so many of them, until somebody opens it.
    fn few(
        &mut self,
        (name, title): (&'static str, &str),
        words: &'static str,
        (all, few): (&[usize], usize),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if all.is_empty() {
            return None;
        }
        let design = self.design.clone();
        let shown = self.first_of(name, all.len(), few);
        let rows: Vec<Div> = all[..shown]
            .iter()
            .map(|i| div().flex().child(self.link(*i, design.things[*i].address.to_string(), window, cx)))
            .collect();
        let more = self.rest(name, all.len() - shown, cx);
        let open = self.is_open(name);
        Some(self.section(name, format!("{title}, {}", all.len()), cx).gap_0p5().when(open, |el| {
            el.when(!words.is_empty(), |el| el.child(div().pb_1().child(Self::quiet(words, cx))))
                .children(rows)
                .children(more)
        }))
    }

    /// Every part that the network falls into, each to open and with the names of its devices.
    fn parts(&mut self, ask: &Ask, window: &mut Window, cx: &mut Context<Self>) -> Vec<Div> {
        const NAMES: [&str; 6] = ["part-1", "part-2", "part-3", "part-4", "part-5", "part-6"];
        let several = ask.falls.first.len() > 1;
        let all: Vec<(usize, usize, &[usize])> = ask.falls.parts().collect();
        let more = all.len().saturating_sub(NAMES.len());
        let mut out: Vec<Div> = Vec::new();
        for (name, (net, part, own)) in NAMES.into_iter().zip(all) {
            let title = match several {
                true => format!("Network {}, part {part}", net + 1),
                false => format!("Part {part}"),
            };
            // Said once for all of them.
            let first = out.is_empty().then_some("They reach each other, and none of the other parts.");
            let words = first.unwrap_or_default();
            out.extend(self.few((name, &title), words, (own, 3), window, cx));
        }
        if let Some(last) = out.pop() {
            let words = match more {
                0 => None,
                1 => Some("There is one more part.".to_owned()),
                n => Some(format!("There are {n} more parts.")),
            };
            out.push(last.children(words.map(|w| div().child(Self::quiet(w, cx)))));
        }
        out
    }

    /// Several at once: what they are, and what can be done with all of them.
    fn several(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let all: Vec<usize> = self.also.iter().copied().chain(self.chosen).collect();
        let services = self.picked_services().len();
        let rows: Vec<_> = all
            .iter()
            .take(24)
            .map(|i| {
                let on = self.design.machine(*i);
                let aside = if on == *i { String::new() } else { self.design.things[on].name.to_string() };
                div().flex().child(self.link(*i, aside, window, cx))
            })
            .collect();
        let rest = all.len().saturating_sub(24);
        let list = self.list_for(&Purpose::RunsOn, window, cx);
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .px_3()
                    .py_3()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("{} chosen", all.len())))
                    .child(Self::quiet(
                        "Drag them to another machine, or ask what stops without all of them.",
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        Button::new("plan-all-ask")
                            .outline()
                            .small()
                            .icon(icon(Icon::StressTest))
                            .label("What stops?")
                            .on_click(cx.listener(|this, _, _, cx| {
                                let keys = this.picked.clone();
                                this.ask_keys(keys, cx);
                            })),
                    )
                    .when(services == all.len(), |el| {
                        el.child(
                            Button::new("plan-all-move").outline().small().label("Move to\u{2026}").on_click(
                                cx.listener(|this, _, window, cx| this.pick(Purpose::RunsOn, window, cx)),
                            ),
                        )
                    })
                    .child(
                        icon_button("plan-all-delete", Icon::Trash, "Delete them")
                            .on_click(cx.listener(|this, _, window, cx| this.delete(window, cx))),
                    ),
            )
            .children(list.map(|l| div().p_3().child(l)))
            .child(
                self.section("several", "These", cx)
                    .children(rows)
                    .when(rest > 0, |el| el.child(Self::quiet(format!("and {rest} more"), cx))),
            )
            .into_any_element()
    }

    /// Our symbol, or a picture of one's own.
    fn pictures_of(&self, thing: usize, own: &Service, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let spark = Signal::of(cx).spark;
        let mine = own.picture_id.is_some();
        let (radius, border, muted, ring) =
            (cx.theme().radius, cx.theme().border, cx.theme().muted_foreground, cx.theme().ring);
        let known = &self.design.things[thing];
        let tile = |id: &'static str, on: bool| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .role(Role::Button)
                .tab_index(0)
                .size(px(46.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(radius)
                .border_1()
                .border_color(if on { spark } else { border })
                .cursor_pointer()
                .focus_visible(move |el| el.border_color(ring))
                .when(on, |el| el.bg(spark.opacity(0.1)))
        };
        let shown = own.picture_id.as_ref().and_then(|id| {
            let found = self.pictures.borrow().get(id, 30., window, cx);
            found.map(|p| p.element(30., cx))
        });
        let damaged = mine && shown.is_none();
        let (off, words) = (own.id.clone(), self.picture_said.clone());
        let busy = self.reading.is_some();
        self.section("picture", "Picture", cx)
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        tile("plan-picture-ours", !mine)
                            .aria_label("Our symbol")
                            .child(symbol(known.slug, known.group, 26., cx))
                            .on_click(cx.listener(move |this, _, _, cx| this.set_picture(&off, None, cx))),
                    )
                    .when(mine, |el| {
                        el.child(tile("plan-picture-own", true).aria_label("Your picture").children(shown))
                    })
                    .child(
                        tile("plan-picture-choose", false)
                            .aria_label("Choose a picture from your computer")
                            .border_dashed()
                            .child(icon(Icon::Plus).size(px(16.)).text_color(muted))
                            .drag_over::<ExternalPaths>(move |el, _, _, _| el.border_color(ring))
                            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                                cx.stop_propagation();
                                if let Some(path) = paths.paths().first() {
                                    this.read_picture(nexmap_images::Source::File(path.clone()), cx);
                                }
                            }))
                            .on_click(cx.listener(|this, _, _, cx| this.choose_picture(cx))),
                    ),
            )
            .child(match (&words, busy) {
                (Some(words), _) => div()
                    .id("plan-picture-said")
                    .role(Role::Alert)
                    .aria_label(words.clone())
                    .text_xs()
                    .line_height(px(16.))
                    .text_color(Tone::Warning.colour(cx))
                    .child(words.clone())
                    .into_any_element(),
                (None, true) => Self::quiet("Reading it", cx).into_any_element(),
                (None, _) => Self::quiet(
                    if damaged {
                        "This picture could not be shown. Choose it again, or use our symbol."
                    } else if mine {
                        "Your own file. It is kept in this design and goes nowhere else."
                    } else {
                        "Our symbol, or a picture from your computer: PNG, JPG, WebP or SVG. Use one you have the right to use."
                    },
                    cx,
                )
                .into_any_element(),
            })
    }

    pub(super) fn set_picture(
        &mut self,
        service: &Id,
        picture: Option<&nexmap_model::Picture>,
        cx: &mut Context<Self>,
    ) {
        let label = if picture.is_some() { "Picture" } else { "Our symbol" };
        // The one it has now makes room for another.
        let room = picture.is_none_or(|p| {
            let mut without = self.document(cx).clone();
            without.set_picture(service, None);
            match without.room_for([p]) {
                Ok(()) => true,
                Err(why) => {
                    self.picture_said = Some(why.to_string().into());
                    false
                }
            }
        });
        if !room {
            audio::play(Sound::Error, cx);
            return cx.notify();
        }
        let done = self.change(label, cx, |d| {
            d.set_picture(service, picture);
            Ok(())
        });
        if done.is_some() {
            audio::play(Sound::Place, cx);
            self.picture_said = None;
        }
        cx.notify();
    }

    fn choose_picture(&mut self, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Use this picture".into()),
        });
        cx.spawn(async move |this, cx| {
            let said = match chosen.await {
                Ok(Ok(Some(paths))) => {
                    let Some(path) = paths.into_iter().next() else { return };
                    let _ = this.update(cx, |this, cx| {
                        this.read_picture(nexmap_images::Source::File(path), cx);
                    });
                    return;
                }
                Ok(Err(_)) => "Your system could not show its file window. Drop the file here instead.",
                _ => return,
            };
            let _ = this.update(cx, |this, cx| {
                this.picture_said = Some(said.into());
                cx.notify();
            });
        })
        .detach();
    }

    /// Reads a picture aside, and gives it to the service that is looked at.
    pub fn read_picture(&mut self, source: nexmap_images::Source, cx: &mut Context<Self>) {
        let Some(Key::Service(service)) = self.picked.last().cloned() else { return };
        if let Some(before) = self.reading.take() {
            before.stop();
        }
        let cancel = nexmap_images::Cancel::default();
        self.reading = Some(cancel.clone());
        self.picture_said = None;
        let work = {
            let cancel = cancel.clone();
            cx.background_spawn(async move { crate::pictures::take(source, &cancel) })
        };
        cx.spawn(async move |this, cx| {
            let made = work.await;
            let _ = this.update(cx, |this, cx| {
                if cancel.is_stopped() {
                    return;
                }
                this.reading = None;
                match made {
                    Ok((picture, notes)) => {
                        this.picturing = true;
                        this.set_picture(&service, Some(&picture), cx);
                        if this.picture_said.is_none() && !notes.is_empty() {
                            this.picture_said = Some(notes.join(" ").into());
                        }
                    }
                    Err(why) => {
                        audio::play(Sound::Error, cx);
                        this.picture_said = Some(why);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    // ---- the whole ---------------------------------------------------------------

    fn whole(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let names = self.open_names(window, cx);
        let theme = cx.theme();
        let (muted, border, ink) = (theme.muted_foreground, theme.border, theme.foreground);
        let (hover, ring, radius) = (theme.accent, theme.ring, theme.radius);
        let services = self.design.count(|i| *i == Is::Service);
        let name = self.document(cx).project.name.clone();
        let words = match services {
            0 if self.design.count(|i| matches!(i, Is::Machine(_))) == 0 => "Nothing here yet".to_owned(),
            0 => "Machines, and nothing on them yet".to_owned(),
            _ => self.design.use_words(),
        };
        let head = div()
            .px_3()
            .py_3()
            .border_b_1()
            .border_color(border)
            .child(div().font_weight(FontWeight::SEMIBOLD).truncate().child(name))
            .child(div().text_sm().text_color(muted).child(words))
            .children(self.design.planned_words().map(|words| Self::quiet(words, cx).pt_1()))
            .children(self.design.granted_words().map(|words| Self::quiet(words, cx).pt_1()));
        let heavy: Vec<Carries> = self
            .weights
            .all
            .iter()
            .filter(|own| {
                own.services > 0
                    && self
                        .design
                        .things
                        .get(own.thing)
                        .is_some_and(|t| t.is != Is::Host && t.key != Key::Internet)
            })
            .copied()
            .collect();
        let most = heavy.iter().map(|w| w.services).max().unwrap_or(1);
        let is_said = self.design.users_said().0 > 0;
        let shown = self.first_of("weight", heavy.len(), 6);
        let heavier = self.rest("weight", heavy.len() - shown, cx);
        let rows: Vec<_> = heavy
            .into_iter()
            .take(shown)
            .map(|own| {
                let (i, count, people) = (own.thing, own.services, own.people);
                let own = &self.design.things[i];
                let share = count as f32 / most as f32;
                div()
                    .id(("plan-weight", i))
                    .role(Role::Button)
                    .aria_label(match is_said || people > 0 {
                        true => format!("What stops without {}: {count} services, {people} people", own.name),
                        false => format!("What stops without {}: {count} services", own.name),
                    })
                    .tab_index(0)
                    .mx(px(-6.))
                    .px(px(5.))
                    .py(px(4.))
                    .rounded(radius)
                    .border_1()
                    .border_color(transparent_black())
                    .focus_visible(move |el| el.border_color(ring))
                    .cursor_pointer()
                    .hover(move |el| el.bg(hover))
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_sm()
                                    .child(SharedString::from(own.name.clone())),
                            )
                            .child(div().font_family(MONO).text_xs().child(format!("{count}")))
                            .children((is_said || people > 0).then(|| {
                                div()
                                    .min_w(px(66.))
                                    .text_right()
                                    .font_family(MONO)
                                    .text_xs()
                                    .text_color(muted)
                                    .flex_none()
                                    .whitespace_nowrap()
                                    .child(self::count(people as usize, "person", "people"))
                            })),
                    )
                    .child(div().h(px(3.)).rounded(px(2.)).bg(border).child(
                        div().h_full().rounded(px(2.)).bg(ink.opacity(0.75)).w(relative(share.max(0.02))),
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| this.ask(i, cx)))
            })
            .collect();
        let gaps: Vec<_> = self
            .design
            .gaps()
            .into_iter()
            .enumerate()
            .map(|(n, gap)| {
                let first = gap.which.first().copied();
                let names: Vec<String> =
                    gap.which.iter().take(3).map(|i| self.design.things[*i].name.to_string()).collect();
                let more = gap.which.len().saturating_sub(3);
                let mut names = names.join(", ");
                if more > 0 {
                    names = format!("{names} and {more} more");
                }
                let which = gap.which.clone();
                div()
                    .id(("plan-gap", n))
                    .role(Role::Button)
                    .aria_label(gap.words.clone())
                    .tab_index(0)
                    .mx(px(-6.))
                    .px(px(5.))
                    .py(px(4.))
                    .flex()
                    .gap_2p5()
                    .rounded(radius)
                    .border_1()
                    .border_color(transparent_black())
                    .focus_visible(move |el| el.border_color(ring))
                    .cursor_pointer()
                    .hover(move |el| el.bg(hover))
                    .child(div().pt(px(7.)).child(dot(Tone::Warning.colour(cx), 6.)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_sm().child(gap.words))
                            .child(div().text_xs().text_color(muted).child(names)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        // The others are one step of the arrow keys in the search away.
                        this.found_set = which.iter().copied().collect();
                        (this.found, this.found_at) = (which.clone(), 0);
                        this.choose(first, cx);
                        this.follow = true;
                    }))
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .child(head)
            // What came in and waits for a word is the first thing to do.
            .children(names)
            .when(services > 0, |el| {
                el.child(
                    div().px_3().py_2().border_b_1().border_color(border).child(
                        Button::new("plan-start-order")
                            .debug_selector(|| "plan-start-order".into())
                            .ghost()
                            .small()
                            .icon(icon(Icon::Power))
                            .label(ORDER)
                            .on_click(cx.listener(|this, _, _, cx| this.ask_order(cx))),
                    ),
                )
            })
            .when(!rows.is_empty(), |el| {
                let open = self.is_open("weight");
                el.child(self.section("weight", "What carries the most", cx).when(open, |el| {
                    el.child(Self::quiet(
                        if is_said {
                            "Services that stop with it, and who notices."
                        } else {
                            "Services that stop with it. Not said who uses them."
                        },
                        cx,
                    ))
                        .children(rows)
                        .children(heavier)
                }))
            })
            .when(!gaps.is_empty(), |el| {
                let open = self.is_open("gaps");
                el.child(
                    self.section("gaps", "Not written down yet", cx).when(open, |el| el.children(gaps)),
                )
            })
            .when(services == 0, |el| {
                el.child(self.section("begin", "How to begin", cx).child(
                    div().text_sm().text_color(muted).line_height(px(20.)).child(
                        "Add your machines, or draw them on the diagram. Press one, then Add. What you leave open can be filled in at any time, and is listed here until it is.",
                    ),
                ))
            })
            .into_any_element()
    }

    // ---- what stops ----------------------------------------------------------------

    /// Who looks after what stops, and what of it. Whether they notice is another matter.
    fn keepers(&mut self, ask: &Ask, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let design = self.design.clone();
        let all = ask.keepers(&design);
        if all.is_empty() {
            return None;
        }
        let shown = self.first_of("keepers", all.len(), 6);
        let more = self.rest("keepers", all.len() - shown, cx);
        let rows: Vec<Div> = all[..shown]
            .iter()
            .map(|(who, services)| {
                let aside = match services.as_slice() {
                    [one] => design.things[*one].name.to_string(),
                    all => count(all.len(), "service", "services"),
                };
                div().flex().child(self.link(*who, aside, window, cx))
            })
            .collect();
        let open = self.is_open("keepers");
        Some(
            self.section("keepers", "Who looks after it", cx)
                .gap_0p5()
                .when(open, |el| el.children(rows).children(more)),
        )
    }

    fn stops(&mut self, ask: &Ask, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(&broken) = ask.at.last() else { return div().into_any_element() };
        let signal = Signal::of(cx);
        let (bad, warning, good) = (signal.bad, signal.warning, signal.good);
        let theme = cx.theme();
        let (muted, border, ink, accent, ring) =
            (theme.muted_foreground, theme.border, theme.foreground, theme.accent, theme.ring);
        let radius = theme.radius;
        let design = self.design.clone();
        let things = &design.things;
        let moments: Vec<_> = ask
            .moments(&design)
            .into_iter()
            .enumerate()
            .map(|(n, moment)| {
                let (time, on) = (moment.minute, ask.minute == moment.minute);
                let past = time <= ask.minute;
                let words = match (moment.services, moment.machines) {
                    (0, 0) if time <= 0. && !ask.cut.is_empty() => format!("{} cut off", ask.cut.len()),
                    (0, 0) if time <= 0. && !ask.offline.is_empty() => {
                        format!("{} without internet", ask.offline.len())
                    }
                    (0, 0) if time <= 0. && ask.falls.at_once().next().is_some() => {
                        ask.falls.short().unwrap_or_default()
                    }
                    (0, 0) => "nothing else".to_owned(),
                    (0, machines) => count(machines, "machine", "machines"),
                    (services, _) => count(services, "service", "services"),
                };
                let when = if time <= 0. {
                    "At once".to_owned()
                } else if time >= SOMETIME {
                    "When the battery is empty".to_owned()
                } else {
                    format!("After {}", minutes(time))
                };
                div()
                    .id(("plan-moment", n))
                    .debug_selector(move || format!("plan-moment-{n}"))
                    .role(Role::RadioButton)
                    .aria_label(format!("{when}: {words}"))
                    .aria_selected(on)
                    .tab_index(0)
                    .mx(px(-6.))
                    .px(px(5.))
                    .h(px(30.))
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .rounded(radius)
                    .border_1()
                    .border_color(transparent_black())
                    .focus_visible(move |el| el.border_color(ring))
                    .cursor_pointer()
                    .when(on, |el| el.bg(accent))
                    .hover(move |el| el.bg(accent))
                    .child(dot(if past { bad } else { warning }, 7.))
                    .child(div().flex_1().text_sm().child(when))
                    .child(div().font_family(MONO).text_xs().child(words))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(ask) = &mut this.ask {
                            ask.minute = time;
                        }
                        audio::play(Sound::Select, cx);
                        cx.notify();
                    }))
            })
            .collect();
        let (_, _, on) = ask.count(&design);
        let goes_on = div()
            .h(px(30.))
            .flex()
            .items_center()
            .gap_2p5()
            .child(dot(good, 7.))
            .child(div().flex_1().text_sm().child(if ask.less.is_empty() {
                "Goes on".to_owned()
            } else {
                let less = ask
                    .less
                    .iter()
                    .filter(|i| things[**i].is == Is::Service && !design.is_planned(**i))
                    .count();
                if less > 0 { format!("Goes on, {less} with less") } else { "Goes on".into() }
            }))
            .child(div().font_family(MONO).text_xs().child(count(on, "service", "services")));

        // Whoever is cut off notices then. Of whom nothing says what they use, nothing is told.
        let mut people: Vec<(f32, usize)> =
            ask.known_people(&design).into_iter().map(|i| (ask.cut_at(i).unwrap_or(ask.end(i)), i)).collect();
        people.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let rows: Vec<_> = people
            .iter()
            .take(12)
            .map(|(end, i)| {
                let own = &things[*i];
                let Is::People(heads) = own.is else { return div() };
                let before = design.is_off(*i);
                let gone = end.is_finite() || before;
                let tone = if before {
                    bad
                } else if !gone {
                    good
                } else if *end <= ask.minute {
                    bad
                } else {
                    warning
                };
                let who = if heads == 1 { own.name.to_string() } else { format!("{}, {heads}", own.name) };
                let missed: Vec<String> =
                    ask.missed(&design, *i).iter().map(|m| things[*m].name.to_string()).collect();
                let lost = match missed.as_slice() {
                    _ if before => "Could not go on before that either.".to_owned(),
                    [] if ask.cut_at(*i).is_some() => {
                        let is_offline = ask.cut.is_empty() && !ask.offline.is_empty();
                        if is_offline { "Is without internet." } else { "Is cut off." }.to_owned()
                    }
                    [] => "Cannot go on.".to_owned(),
                    [one] => format!("Without {one}."),
                    [all @ .., last] => format!("Without {} and {last}.", all.join(", ")),
                };
                div().flex().gap_2p5().child(div().pt(px(6.)).child(dot(tone, 7.))).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_sm()
                        .line_height(px(19.))
                        .child(
                            div()
                                .flex()
                                .child(div().flex_1().when(!gone, |el| el.text_color(muted)).child(who))
                                .when(end.is_finite(), |el| {
                                    el.child(
                                        div()
                                            .font_family(MONO)
                                            .text_xs()
                                            .text_color(muted)
                                            .child(minutes(*end)),
                                    )
                                }),
                        )
                        .when(gone, |el| el.child(div().text_xs().text_color(muted).child(lost))),
                )
            })
            .collect();

        let about: Vec<String> =
            [ask.wish_words(&design), ask.circle_words(&design), ask.left_words(&design)]
                .into_iter()
                .flatten()
                .collect();
        let back = ask.back(&design);
        let shown = self.first_of("back", back.len(), 6);
        let more = back.len() - shown;
        let back: Vec<_> = back
            .iter()
            .take(shown)
            .enumerate()
            .map(|(n, i)| {
                let on = design.runs_on(*i);
                let aside =
                    if on == *i { things[*i].address.to_string() } else { things[on].name.to_string() };
                div()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .w(px(26.))
                            .font_family(MONO)
                            .text_xs()
                            .text_color(muted)
                            .child(format!("{}", n + 1)),
                    )
                    .child(self.link(*i, aside, window, cx))
            })
            .collect();
        let cut = self.lost(
            ("cut", "Cut off"),
            "They run, and are cut off from most of the others.",
            &ask.cut,
            window,
            cx,
        );
        let offline = self.lost(
            ("offline", "Without internet"),
            // Where the network is in parts, or may be, they do not all reach each other.
            match ask.falls.is_none() {
                true => "They run and still reach each other. The internet is gone for them.",
                false => "They run, and the internet is gone for them.",
            },
            &ask.offline,
            window,
            cx,
        );
        let mut strays = Vec::new();
        for (way, all) in ask.strays_by_way() {
            let (name, title, words) = match way {
                Some(Way::Out) => (
                    "strays-out",
                    "Lose the way out",
                    "They run, and the way out of the network is gone for them.",
                ),
                Some(Way::Router) => {
                    ("strays-router", "Reach no router", "They run, and no router is in reach for them.")
                }
                Some(Way::Firewall) => (
                    "strays-firewall",
                    "Reach no firewall",
                    "They run, and no firewall is in reach for them.",
                ),
                Some(Way::LoadBalancer) => (
                    "strays-balancer",
                    "Reach no load balancer",
                    "They run, and no load balancer is in reach for them.",
                ),
                None => (
                    "strays",
                    "Lose the rest of the network",
                    "They run, and most of the others are out of reach for them.",
                ),
            };
            strays.extend(self.lost((name, title), words, &all, window, cx));
        }
        let parts = self.parts(ask, window, cx);
        let unsaid = self.unsaid(ask, window, cx);
        let mut notes = ask.notes(&design);
        if design.net.planned == Planned::All {
            notes.extend(design.planned_words());
        }
        let said = ask.sentence(&design);
        let who = ask.notice_words(&design);
        let keepers = self.keepers(ask, window, cx);
        let art = match things[broken].is {
            Is::Service | Is::Host => symbol_in(things[broken].slug, things[broken].group, 17., bad, bad),
            _ => self.picture(broken, 15., window, cx),
        };
        let names: Vec<String> = ask.at.iter().map(|i| things[*i].name.to_string()).collect();
        let names = if names.len() > 2 {
            format!("{} and {} more", names[0], names.len() - 1)
        } else {
            names.join(" and ")
        };
        let help = advice(&design, ask);
        let order = (!back.is_empty()).then(|| {
            let open = self.is_open("back");
            self.section("back", "Bring back in this order", cx).gap_0p5().when(open, |el| {
                el.children(back)
                    .children(self.rest("back", more, cx))
                    .children(about.into_iter().map(|words| div().pt_1().child(Self::quiet(words, cx))))
            })
        });
        // First for whoever asked for it.
        let (before, after) = if self.order_first { (order, None) } else { (None, order) };
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .px_3()
                    .py_3()
                    .border_b_1()
                    .border_color(border)
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(eyebrow(
                        if ask.at.len() == 1 { "What stops if this does" } else { "What stops if these do" },
                        cx,
                    ))
                    .child(
                        div()
                            .min_h(px(32.))
                            .px_2()
                            .flex()
                            .items_center()
                            .gap_2()
                            .rounded(radius)
                            .border_1()
                            .border_color(bad.opacity(0.7))
                            .bg(bad.opacity(0.08))
                            .child(art)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(names),
                            )
                            .child(
                                icon_button("plan-calm-here", Icon::Close, "Put it back")
                                    .size(px(20.))
                                    .on_click(cx.listener(|this, _, _, cx| this.calm(cx))),
                            ),
                    )
                    .child(
                        div()
                            .id("plan-said")
                            .role(Role::Status)
                            .aria_label(format!("{said} {who}"))
                            .mt_1()
                            .text_size(px(18.))
                            .line_height(px(24.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ink)
                            .child(said),
                    )
                    .child(div().text_sm().text_color(muted).child(who))
                    .children(
                        notes
                            .into_iter()
                            .map(|note| div().text_sm().line_height(px(19.)).text_color(muted).child(note)),
                    )
                    .child(Self::quiet("Press anything to ask about it instead. Hold Shift to add it.", cx)),
            )
            .children(before)
            .child(
                self.section("when", "When", cx)
                    .gap_0p5()
                    .when(self.is_open("when"), |el| el.children(moments).child(goes_on)),
            )
            .children(unsaid)
            .children(cut)
            .children(offline)
            .children(strays)
            .children(parts)
            .when(!rows.is_empty(), |el| {
                let open = self.is_open("notices");
                el.child(self.section("notices", "Who notices", cx).when(open, |el| el.children(rows)))
            })
            .children(keepers)
            .children(help.map(|text| {
                self.section("help", "What would help", cx)
                    .child(div().text_sm().line_height(px(20.)).child(text))
            }))
            .children(after)
            .into_any_element()
    }
}
