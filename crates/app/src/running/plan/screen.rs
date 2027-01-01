//! The parts of the screen round the drawing, and how they are put together.

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::Input,
        menu::{DropdownMenu as _, PopupMenu},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_running::{
    examples::Example,
    plan::{Arranged, Is, stray_words},
};

use super::{
    super::{self as act, Face, faces},
    view::{Plan, PlanEvent, Tool},
};
use crate::{
    assets::{icon, service_paths},
    audio::{self, Sound},
    home::pieces::{dot, icon_button, segment, segments},
    keys,
    theme::{MONO, Signal},
    tour::mark,
    transfer::{SafeCopy, SetPassword},
    ui::{Tone, eyebrow, figures},
};

/// Below this a window has room for one side panel at a time.
const ROOMY: f32 = 1080.;

impl Plan {
    /// Whether the library and the panel are shown in a window so wide.
    fn sides(&self, width: f32) -> (bool, bool) {
        let roomy = width >= ROOMY;
        let library = self.library_open.unwrap_or(roomy);
        let panel = self.panel_open.unwrap_or(width >= 820.);
        (
            library && (roomy || !panel || self.library_open == Some(true)),
            panel && (roomy || !(self.library_open == Some(true))),
        )
    }

    pub(super) fn show_library(&mut self, show: bool, cx: &mut Context<Self>) {
        self.library_open = Some(show);
        cx.notify();
    }

    fn header(&self, width: f32, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let title = crate::editor::project_name(&self.session, window, cx);
        let scale = crate::settings::with(cx, |s| s.text.scale());
        let (roomy, tight) = (width >= 1240., width / scale < 900.);
        let (border, muted) = (cx.theme().border, cx.theme().muted_foreground);
        let line = || div().w(px(1.)).h(px(20.)).mx_1().flex_none().bg(border);
        let (library, panel) = self.sides(width);
        let session = self.session.read(cx);
        let undo = session.editor().undo_label().is_some();
        let redo = session.editor().redo_label().is_some();
        let letters = session.document().project.name.chars().count() as f32;
        let name = (letters * 7.6 + 20.).clamp(76., if tight { 112. } else { 240. });
        let (tone, saved) = self.save_state(cx);
        let typed = !self.find.read(cx).value().trim().is_empty();
        let place = match (typed, self.found.len(), self.found_at) {
            (false, ..) => String::new(),
            (_, 0, _) => "None".into(),
            (_, n, usize::MAX) => n.to_string(),
            (_, n, at) => format!("{}/{n}", at + 1),
        };
        let focus = self.focus.clone();
        div()
            .flex()
            .flex_none()
            .items_center()
            .map(|el| if tight { el.gap_1().px_2() } else { el.gap_2().px_3() })
            .h(px(48.))
            .border_b_1()
            .border_color(border)
            .child(
                icon_button("plan-back", Icon::ArrowLeft, "Back to home")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(PlanEvent::GoHome))),
            )
            .child(
                div()
                    .w(px(name))
                    .min_w(px(if tight { 36. } else { 60. }))
                    .flex_shrink(1.)
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                div()
                    .id("plan-saved")
                    .w(px(8.))
                    .flex_none()
                    .tooltip(crate::home::pieces::tip(saved))
                    .when(tone != Tone::Good, |el| el.child(dot(tone.colour(cx), 6.))),
            )
            .child(line())
            .child(
                div()
                    .relative()
                    .flex_none()
                    .child({
                        let this = cx.entity().downgrade();
                        faces(Face::Plan, tight, &self.face_mark, cx, move |face, _, cx| {
                            let _ = this.update(cx, |_, cx| cx.emit(PlanEvent::Go(face)));
                        })
                    })
                    .child(mark("running-faces")),
            )
            .child(line())
            .when(roomy, |el| el.child(eyebrow("Arranged", cx)))
            .child(
                segments(&self.way_mark, cx)
                    .id("plan-arranged")
                    .role(Role::RadioGroup)
                    .aria_label("Arranged")
                    .children(
                        [
                            (Arranged::ByMachine, "By machine", "Machine"),
                            (Arranged::ByNeed, "By need", "Need"),
                        ]
                        .map(|(direction, label, short)| {
                            segment(
                                format!("plan-{label}"),
                                label,
                                self.direction == direction,
                                &self.way_mark,
                                cx,
                            )
                            .tab_index(0)
                            .px_2p5()
                            .child(if tight { short } else { label })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                audio::play(Sound::Select, cx);
                                this.turn(direction, cx);
                            }))
                        }),
                    ),
            )
            .child(div().flex_1())
            .child(
                div()
                    .w(px(if roomy { 210. } else { 150. }))
                    .flex_shrink(1.)
                    .min_w(px(if tight { 56. } else { 96. }))
                    .child(
                        Input::new(&self.find)
                            .small()
                            .aria_label("Find anything here")
                            .prefix(div().text_color(muted).child(icon(Icon::Search).xsmall()))
                            .suffix(
                                div().font_family(MONO).text_size(px(10.5)).text_color(muted).child(place),
                            ),
                    ),
            )
            .when(!tight, |el| {
                el.child(
                    icon_button("plan-undo", Icon::Undo, "Undo")
                        .disabled(!undo)
                        .on_click(cx.listener(|this, _, _, cx| this.undo(cx))),
                )
            })
            .when(roomy, |el| {
                el.child(
                    icon_button("plan-redo", Icon::Redo, "Redo")
                        .disabled(!redo)
                        .on_click(cx.listener(|this, _, _, cx| this.redo(cx))),
                )
            })
            .child(
                icon_button("plan-more", Icon::More, "More")
                    .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                        more(menu.action_context(focus.clone()))
                    }),
            )
            .child(
                Button::new("plan-export")
                    .outline()
                    .small()
                    .icon(icon(Icon::Export))
                    .accessibility_label("Export")
                    .when(roomy, |b| b.label("Export"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(PlanEvent::Export))),
            )
            .child(
                Button::new("plan-save")
                    .debug_selector(|| "plan-save".into())
                    .primary()
                    .small()
                    .label("Save")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(PlanEvent::Save))),
            )
            .child(line())
            .child(icon_button("plan-left", Icon::SidebarLeft, "The library").toggled(library).on_click(
                cx.listener(move |this, _, _, cx| {
                    this.library_open = Some(!library);
                    if !library && width < ROOMY {
                        this.panel_open = Some(false);
                    }
                    cx.notify();
                }),
            ))
            .child(
                icon_button("plan-right", Icon::SidebarRight, "What is known about it")
                    .toggled(panel)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.panel_open = Some(!panel);
                        if !panel && width < ROOMY {
                            this.library_open = Some(false);
                        }
                        cx.notify();
                    })),
            )
    }

    fn save_state(&self, cx: &App) -> (Tone, SharedString) {
        let unsaved = self.session.read(cx).has_unsaved_changes();
        self.save_note.clone().unwrap_or(if unsaved {
            (Tone::Warning, "Not saved yet".into())
        } else {
            (Tone::Good, "Saved".into())
        })
    }

    pub(super) fn tools(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let edge = cx.theme().border;
        let rule = || div().w(px(1.)).h(px(18.)).mx_1().bg(edge);
        let asks = self.ask.is_some();
        // A narrow drawing has room for the pictures only.
        let words = self.size.0 >= 420. || f32::from(window.viewport_size().width) >= ROOMY;
        let tool =
            |id: &'static str, glyph: Icon, label: &'static str, tool: Tool, cx: &mut Context<Self>| {
                icon_button(id, glyph, label)
                    .toggled(self.tool == tool)
                    .when(self.tool == tool, |b| b.primary())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.tool = tool;
                        this.focus.focus(window, cx);
                        cx.notify();
                    }))
            };
        let strip = afloat(cx)
            .id("plan-tools")
            .role(Role::Toolbar)
            .aria_label("Tools")
            .flex()
            .items_center()
            .gap_0p5()
            .p(px(4.))
            .debug_selector(|| "plan-tools".into())
            .child(tool("plan-select", Icon::Select, "Choose and move things", Tool::Select, cx))
            .child(tool("plan-pan", Icon::Pan, "Move the drawing", Tool::Pan, cx))
            .child(
                div()
                    .relative()
                    .child(tool(
                        "plan-join",
                        Icon::Connect,
                        "Say that one thing needs another",
                        Tool::Join,
                        cx,
                    ))
                    .child(mark("plan-join")),
            )
            .child(rule())
            .child(
                div()
                    .relative()
                    .child(
                        Button::new("plan-add")
                            .debug_selector(|| "plan-add".into())
                            .ghost()
                            .small()
                            .icon(icon(Icon::Plus))
                            .accessibility_label("Add a service")
                            .when(words, |b| b.label("Add"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                if this.adding.take().is_none() {
                                    this.start_adding(window, cx);
                                }
                                cx.notify();
                            })),
                    )
                    .child(mark("plan-add")),
            )
            .child(rule())
            .child(
                div()
                    .relative()
                    .child(
                        Button::new("plan-ask")
                            .debug_selector(|| "plan-ask".into())
                            .ghost()
                            .small()
                            .icon(icon(Icon::StressTest))
                            .label(if words { "What stops if\u{2026}?" } else { "If\u{2026}?" })
                            .accessibility_label("What stops if this fails?")
                            .toggled(asks)
                            .when(asks, |b| b.primary())
                            .on_click(cx.listener(|this, _, _, cx| this.ask_or_calm(cx))),
                    )
                    .child(mark("plan-ask")),
            );
        div().absolute().top(px(12.)).left_0().right_0().flex().justify_center().child(strip)
    }

    /// Says in one line what has stopped, over the drawing.
    pub(super) fn verdict(&self, cx: &mut Context<Self>) -> Option<Div> {
        let ask = self.ask.as_ref()?;
        let bad = Signal::of(cx).bad;
        let name = &self.design.things.get(*ask.at.first()?)?.name;
        let more = ask.at.len() - 1;
        let (now, later, on) = ask.count(&self.design);
        // The worst that is true comes first, and no line says that nothing stops while people notice.
        let some = |n: usize, one: &str, many: &str| {
            (n > 0).then(|| format!("{n} {}", if n == 1 { one } else { many }))
        };
        let dark = ask.dark(&self.design);
        let mut parts: Vec<String> = Vec::new();
        if later > 0 {
            parts.push(format!("{now} stopped · {later} will stop · {on} go on"));
        } else if now > 0 {
            parts.push(format!(
                "{now} {} · {on} go on",
                if now == 1 { "service stops" } else { "services stop" }
            ));
        }
        if now + later == 0 {
            parts.extend(some(dark, "device stops", "devices stop"));
        }
        parts.extend(some(ask.cut.len(), "cut off", "cut off"));
        parts.extend(some(ask.offline.len(), "without internet", "without internet"));
        parts.extend(ask.strays_by_way().into_iter().map(|(way, all)| stray_words(all.len(), way)));
        parts.extend(ask.falls.short());
        parts.extend(ask.open_number(&self.design).map(|n| format!("{n} not known")));
        if parts.is_empty() {
            let people = ask.noticing(&self.design) as usize;
            parts.extend(some(people, "person notices", "people notice"));
        }
        if parts.is_empty() {
            parts.push("Nothing else stops".into());
        }
        let mut text = parts.join(" · ");
        let before = (0..self.design.things.len())
            .filter(|i| self.design.things[*i].is == Is::Service)
            .filter(|i| self.design.is_off(*i) && !self.design.is_planned(*i))
            .count();
        if before > 0 {
            text += &format!(" · {before} off before");
        }
        // Something is known to be missing, so it may well be more.
        if self.design.missing().is_some() && now + later > 0 {
            text = format!("At least {text}");
        }
        let off = match more {
            0 => format!("Without {name}"),
            n => format!("Without {name} and {n} more"),
        };
        let bar = afloat(cx)
            .border_color(bad.opacity(0.8))
            .flex()
            .items_center()
            .gap_3()
            .p(px(6.))
            .text_sm()
            .debug_selector(|| "plan-verdict".into())
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1p5()
                    .px_2()
                    .py_0p5()
                    .rounded(px(3.))
                    .border_1()
                    .border_color(bad.opacity(0.5))
                    .bg(bad.opacity(0.12))
                    .text_color(bad)
                    .child(dot(bad, 6.))
                    .child(off),
            )
            // The panel says the same beside it, and more.
            .when(self.size.0 > 520., |el| el.child(div().min_w_0().truncate().child(text)))
            .child(
                Button::new("plan-calm")
                    .debug_selector(|| "plan-calm".into())
                    .outline()
                    .small()
                    .label("Put it back")
                    .on_click(cx.listener(|this, _, _, cx| this.calm(cx))),
            );
        Some(div().absolute().bottom(px(14.)).left(px(14.)).child(bar))
    }

    pub(super) fn corner(&self, cx: &mut Context<Self>) -> Div {
        // Over what is said there, where the two would lie on each other.
        let up = if self.ask.is_some() && self.size.0 < 760. { 70. } else { 14. };
        div().absolute().right(px(14.)).bottom(px(up)).child(
            afloat(cx)
                .flex()
                .items_center()
                .p(px(3.))
                .gap_0p5()
                .debug_selector(|| "plan-corner".into())
                .child(
                    icon_button("plan-out", Icon::ZoomOut, "Smaller")
                        .on_click(cx.listener(|this, _, _, cx| this.zoom(1. / 1.25, None, cx))),
                )
                .child(
                    div()
                        .debug_selector(|| format!("plan-closeness-{}", self.closeness()))
                        .w(px(42.))
                        .flex()
                        .justify_center()
                        .child(figures(self.closeness())),
                )
                .child(
                    icon_button("plan-in", Icon::ZoomIn, "Larger")
                        .on_click(cx.listener(|this, _, _, cx| this.zoom(1.25, None, cx))),
                )
                .child(
                    icon_button("plan-fit", Icon::Fit, "Show all of it")
                        .on_click(cx.listener(|this, _, _, cx| this.fit(cx))),
                ),
        )
    }

    /// What was just done, with a way to undo it.
    pub(super) fn foot(&self, cx: &mut Context<Self>) -> Option<Div> {
        let said = self.said.as_ref()?;
        let now = self.session.read(cx).editor().revision();
        let undo = said.undo == Some(now);
        let refused = self.session.read(cx).has_refused();
        let theme = cx.theme();
        let words = said.text.clone();
        let room = (self.size.0 - 360.).max(200.);
        let bar = div()
            .max_w(px(room))
            .flex()
            .items_center()
            .gap_2p5()
            .pl_3()
            .pr_1p5()
            .py_1p5()
            .rounded(px(5.))
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .shadow_md()
            .text_sm()
            .occlude()
            .debug_selector(|| "plan-foot".into())
            .child(dot(said.tone.colour(cx), 7.))
            .child(component::live_region::LiveRegion::new("plan-said", words).min_w_0())
            .when(undo, |el| {
                el.child(
                    Button::new("plan-said-undo")
                        .debug_selector(|| "plan-said-undo".into())
                        .outline()
                        .xsmall()
                        .label("Undo")
                        .on_click(cx.listener(|this, _, _, cx| this.undo(cx))),
                )
            })
            .when(refused && !undo, |el| {
                el.child(Button::new("plan-said-allow").outline().xsmall().label("Do it anyway").on_click(
                    cx.listener(|this, _, _, cx| {
                        this.session.update(cx, |session, cx| session.allow_refused(cx));
                    }),
                ))
            })
            .child(icon_button("plan-said-close", Icon::Close, "Close").size(px(20.)).on_click(cx.listener(
                |this, _, _, cx| {
                    this.said = None;
                    cx.notify();
                },
            )));
        let up = if self.ask.is_some() { 66. } else { 14. };
        let place = div().absolute().left_0().right_0().flex().justify_center().child(bar);
        // At the foot is what to begin with, while nothing runs here.
        Some(if self.shows_ways() { place.top(px(62.)) } else { place.bottom(px(up)) })
    }

    fn status(&self, cx: &App) -> Div {
        let muted = cx.theme().muted_foreground;
        let gaps: usize = self.design.gaps().iter().map(|gap| gap.which.len()).sum();
        let gaps = gaps + self.document(cx).open_names().len();
        let (tone, said) = match gaps {
            _ if self.design.is_bare() => (Tone::Neutral, "Nothing runs here yet".to_owned()),
            0 => (Tone::Good, "All written down".to_owned()),
            n => (Tone::Warning, format!("{n} to write down")),
        };
        let mark = |tone: Tone, text: SharedString| {
            div().flex().items_center().gap_1p5().child(dot(tone.colour(cx), 6.)).child(text)
        };
        let (saved, words) = self.save_state(cx);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_4()
            .h(px(26.))
            .px_3()
            .border_t_1()
            .border_color(cx.theme().border)
            .text_xs()
            .text_color(muted)
            .child(mark(saved, words))
            .child(mark(tone, said.into()))
            .child(div().flex_1())
            .child(div().font_family(MONO).child(self.counted(cx)))
    }

    /// How much there is, as it stands at the foot.
    pub fn counted(&self, cx: &App) -> String {
        let count = |n: usize, one: &str, more: &str| format!("{n} {}", if n == 1 { one } else { more });
        let (document, runs) = (self.document(cx), self.document(cx).tally());
        format!(
            "{} · {} · {}",
            count(runs.services, "service", "services"),
            count(runs.hosts, "host", "hosts"),
            count(document.devices.len(), "device", "devices")
        )
    }

    /// Whether the ways to begin are shown over the drawing.
    pub(super) fn shows_ways(&self) -> bool {
        self.design.is_bare() && self.adding.is_none() && self.ask.is_none()
    }

    /// What to do while nothing runs on the machines yet.
    pub(super) fn empty_words(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.shows_ways() {
            return None;
        }
        let blank = self.is_blank(cx);
        let machines = self.design.things.iter().any(|t| matches!(t.is, Is::Machine(_)));
        let theme = cx.theme();
        let (border, muted, hover, ring) = (theme.border, theme.muted_foreground, theme.accent, theme.ring);
        let ink = theme.foreground;
        let way = |id: &'static str, glyph: Icon, title: &'static str, text: &'static str| {
            div()
                .id(id)
                .relative()
                .child(mark(id))
                .role(Role::Button)
                .aria_label(format!("{title}. {text}"))
                .tab_index(0)
                .flex()
                .items_center()
                .gap_3()
                .px_4()
                .py_2p5()
                .border_t_1()
                .border_color(border)
                .cursor_pointer()
                .hover(move |el| el.bg(hover))
                .focus_visible(move |el| el.border_color(ring))
                .child(icon(glyph).size(px(18.)).text_color(ink))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(title))
                        .child(div().text_xs().text_color(muted).child(text)),
                )
                .child(icon(Icon::ChevronRight).size(px(13.)).text_color(muted))
        };
        let words = if machines {
            "These are the machines of your design. Say what runs on them, and NexMap works out what stops when one fails."
        } else {
            "Say which machines you have and what runs on them, and NexMap works out what stops when one fails."
        };
        let card = afloat(cx)
            .debug_selector(|| "plan-ways".into())
            .w(px(460.))
            .max_w(px((self.size.0 - 24.).max(200.)))
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .px_4()
                    .py_3()
                    .child(
                        div()
                            .text_size(px(17.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Nothing runs here yet."),
                    )
                    .child(div().mt_1().text_sm().text_color(muted).child(words)),
            )
            .when(machines, |el| {
                el.child(
                    way(
                        "plan-way-add",
                        Icon::Plus,
                        "Choose a machine and type a name",
                        "Two letters are enough: ne, je, po",
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.start_adding(window, cx))),
                )
            })
            .when(!machines, |el| {
                el.child(
                    way(
                        "plan-way-machine",
                        Icon::Server,
                        "Add a machine",
                        "A server to begin with. There are more in the library",
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.add_machine(nexmap_model::DeviceType::Server, None, cx);
                    })),
                )
            })
            .child(
                way(
                    "plan-way-type",
                    Icon::Keyboard,
                    "Type in what there is",
                    "The whole of it as a list, a line for each thing",
                )
                .on_click(cx.listener(|_, _, window, cx| window.dispatch_action(Box::new(act::TypeIn), cx))),
            )
            .child(
                way(
                    "plan-way-table",
                    Icon::Table,
                    "Bring in a table",
                    "From Excel, CSV or the clipboard: what runs where, and needs what",
                )
                .on_click(cx.listener(|_, _, window, cx| {
                    window.dispatch_action(Box::new(crate::editor::Import), cx);
                })),
            )
            .child(
                way(
                    "plan-way-compose",
                    Icon::Import,
                    "Paste a Compose file",
                    "Its services, ports and needs. Passwords are left out",
                )
                .on_click(cx.listener(|_, _, _, cx| cx.emit(PlanEvent::Compose(None)))),
            )
            .when(blank, |el| {
                el.children(Example::ALL.map(|example| {
                    let id = if example == Example::Home { "plan-way-home" } else { "plan-way-office" };
                    let name = if example == Example::Home {
                        "Start from a home"
                    } else {
                        "Start from an office of 30"
                    };
                    way(id, Icon::Template, name, example.about())
                        .on_click(cx.listener(move |this, _, _, cx| this.begin_with(example, cx)))
                }))
            });
        // Under the machines, or in the middle where there are none.
        let place = div().absolute().left_0().right_0().bottom(px(24.)).flex().justify_center();
        let place = if machines { place } else { place.top(px(64.)).items_center() };
        Some(place.child(card))
    }
}

/// What leads to the order, wherever it stands.
pub(super) const ORDER: &str = "What to start first after a power cut";

/// What can be done here that has no button of its own.
fn more(menu: PopupMenu) -> PopupMenu {
    menu.min_w(px(240.))
        .menu_with_icon("Type in what there is", icon(Icon::Keyboard), Box::new(act::TypeIn))
        .menu_with_icon("Paste a Compose file", icon(Icon::Import), Box::new(act::ReadCompose))
        .menu_with_icon("What helps most?", icon(Icon::Health), Box::new(act::WhatHelps))
        .menu_with_icon(ORDER, icon(Icon::Power), Box::new(act::StartOrder))
        .menu_with_icon("Add people", icon(Icon::People), Box::new(act::AddPeople))
        .menu_with_icon("Import a table or file", icon(Icon::Table), Box::new(crate::editor::Import))
        .menu_with_icon("Export", icon(Icon::Export), Box::new(crate::editor::Export))
        .menu_with_icon("Logo", icon(Icon::Image), Box::new(keys::EditLogo))
        .separator()
        .menu_with_icon("Protect with a password", icon(Icon::Lock), Box::new(SetPassword))
        .menu_with_icon("Save a safe copy", icon(Icon::Redact), Box::new(SafeCopy))
        .separator()
        .menu_with_icon("Version history", icon(Icon::History), Box::new(keys::ShowHistory))
        .separator()
        .menu_with_icon("Commands", icon(Icon::Search), Box::new(keys::OpenPalette))
        .menu_with_icon("Settings", icon(Icon::Settings), Box::new(keys::OpenSettings))
        .menu_with_icon("Take the tour", icon(Icon::Star), Box::new(keys::TakeTour))
        .menu_with_icon("Read the guide", icon(Icon::External), Box::new(keys::ReadGuide))
        .menu_with_icon("Keyboard shortcuts", icon(Icon::Keyboard), Box::new(keys::ShowShortcuts))
        .menu_with_icon("Report a problem", icon(Icon::Warning), Box::new(keys::ReportProblem))
}

/// A panel that floats, so it has a shadow as well as an edge.
pub fn afloat(cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .occlude()
        .bg(theme.popover)
        .border_1()
        .border_color(theme.border)
        .rounded(theme.radius_lg)
        .shadow_md()
}

/// The picture of a service, with its light on.
pub fn symbol(slug: &str, group: &str, side: f32, cx: &App) -> Div {
    symbol_in(slug, group, side, cx.theme().foreground.opacity(0.9), Signal::of(cx).spark)
}

pub fn symbol_in(slug: &str, group: &str, side: f32, ink: Hsla, node: Hsla) -> Div {
    let [body, light] = service_paths(slug, group);
    let part = |path: SharedString, colour: Hsla| {
        svg().path(path).absolute().inset_0().size(px(side)).text_color(colour)
    };
    div().relative().flex_none().size(px(side)).child(part(body, ink)).child(part(light, node))
}

impl Render for Plan {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = f32::from(window.viewport_size().width);
        let (library, panel) = self.sides(width);
        let library = library.then(|| self.shelf(window, cx));
        let panel = panel.then(|| self.panel(window, cx));
        let header = self.header(width, window, cx);
        let stage = self.stage(window, cx);
        div()
            .id("plan")
            .key_context(super::super::PLAN)
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .on_action(cx.listener(|this, _: &act::PutBack, window, cx| this.escape(window, cx)))
            .on_action(cx.listener(|this, _: &act::Fit, _, cx| this.fit(cx)))
            .on_action(cx.listener(|this, _: &act::ZoomIn, _, cx| this.zoom(1.25, None, cx)))
            .on_action(cx.listener(|this, _: &act::ZoomOut, _, cx| this.zoom(1. / 1.25, None, cx)))
            .on_action(cx.listener(|this, _: &act::Undo, _, cx| this.undo(cx)))
            .on_action(cx.listener(|this, _: &act::Redo, _, cx| this.redo(cx)))
            .on_action(cx.listener(|this, _: &act::Copy, _, cx| {
                this.copy(cx);
            }))
            .on_action(cx.listener(|this, _: &act::Paste, _, cx| this.paste(cx)))
            .on_action(cx.listener(|this, _: &act::Duplicate, _, cx| this.duplicate(cx)))
            .on_action(cx.listener(|this, _: &act::Delete, window, cx| this.delete(window, cx)))
            .on_action(cx.listener(|this, _: &act::Rename, window, cx| this.rename(window, cx)))
            .on_action(cx.listener(|this, _: &act::MoveTo, window, cx| {
                if this.picked_services().is_empty() {
                    return this.refuse("Choose a service first, then say where it runs.", cx);
                }
                this.pick(super::pick::Purpose::RunsOn, window, cx);
            }))
            .on_action(cx.listener(|this, _: &act::AddService, window, cx| this.start_adding(window, cx)))
            .on_action(cx.listener(|this, _: &act::AddPeople, _, cx| this.add_people(cx)))
            .on_action(cx.listener(|this, _: &act::WhatStops, _, cx| this.ask_or_calm(cx)))
            .on_action(cx.listener(|this, _: &act::StartOrder, _, cx| this.ask_order(cx)))
            .on_action(cx.listener(|this, _: &act::ShowDrawn, _, cx| this.show_device(cx)))
            .on_action(cx.listener(|this, _: &act::OpenMenu, window, cx| this.open_menu_here(window, cx)))
            .on_action(cx.listener(|this, _: &act::ReadCompose, _, cx| {
                let on = this.landing().filter(|_| this.chosen.is_some());
                let target = on.and_then(|key| this.target_of(&key));
                cx.emit(PlanEvent::Compose(target));
            }))
            .on_action(cx.listener(|this, _: &act::Find, window, cx| {
                this.find.update(cx, |input, cx| input.focus(window, cx));
                window.dispatch_action(Box::new(component::input::SelectAll), cx);
            }))
            .on_action(cx.listener(|this, _: &act::Turn, _, cx| {
                let other = match this.direction {
                    Arranged::ByMachine => Arranged::ByNeed,
                    Arranged::ByNeed => Arranged::ByMachine,
                };
                this.turn(other, cx);
            }))
            .on_action(cx.listener(|this, _: &act::JoinTool, _, cx| {
                this.tool = if this.tool == Tool::Join { Tool::Select } else { Tool::Join };
                cx.notify();
            }))
            .on_action(cx.listener(|_, _: &act::ToRooms, _, cx| cx.emit(PlanEvent::Go(Face::Rooms))))
            .on_action(cx.listener(|_, _: &act::ToSheet, _, cx| cx.emit(PlanEvent::Go(Face::Sheet))))
            .on_action(cx.listener(|this, _: &act::ToggleLibrary, window, cx| {
                let (library, _) = this.sides(f32::from(window.viewport_size().width));
                this.show_library(!library, cx);
            }))
            .on_action(cx.listener(|this, _: &act::TogglePanel, window, cx| {
                let (_, panel) = this.sides(f32::from(window.viewport_size().width));
                this.panel_open = Some(!panel);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &act::Up, _, cx| this.arrow((0., -1.), false, cx)))
            .on_action(cx.listener(|this, _: &act::Down, _, cx| this.arrow((0., 1.), false, cx)))
            .on_action(cx.listener(|this, _: &act::Left, _, cx| this.arrow((-1., 0.), false, cx)))
            .on_action(cx.listener(|this, _: &act::Right, _, cx| this.arrow((1., 0.), false, cx)))
            // In a field these belong to the list under it.
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let down = match event.keystroke.key.as_str() {
                    "down" => true,
                    "up" => false,
                    _ => return,
                };
                if this.adding_step(down, cx) || this.pick_step(down, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(header)
            .child(div().flex_1().min_h_0().flex().children(library).child(stage).children(panel))
            .child(self.status(cx))
    }
}

impl Plan {
    fn arrow(&mut self, by: (f32, f32), extend: bool, cx: &mut Context<Self>) {
        self.step(by, extend, cx);
    }

    /// Puts the keyboard in the name of what is chosen.
    pub(super) fn rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panel_open = Some(true);
        self.naming_it = true;
        window.refresh();
        cx.notify();
    }
}
