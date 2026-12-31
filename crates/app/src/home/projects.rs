//! Every project, as covers or as a dense table, with ways to narrow and sort them.

use std::sync::Arc;

use gpui_kit::{
    component::{
        ActiveTheme as _, Selectable as _,
        button::{Button, ButtonVariants as _},
        input::Input,
        menu::{ContextMenuExt as _, DropdownMenu as _},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::{Icon, Scene};
use nexmap_library::{Project, ProjectSort, Status};
use nexmap_model::Id;

use super::{
    data::{Kind, Need, ago, count, due_words, grouped, holds, only_unsaved, overdue},
    drawer::Tab,
    menu,
    pieces::{
        dot, focus_ring, icon_button, key, mono, nothing, panel, quiet, scrolls, segment, segments,
        select_box, status_badge, tag_colour, tip,
    },
    sketch::sketch,
    view::{Cover, DragLabel, Dragged, Home, HomeEvent, Layout},
};
use crate::{
    assets::icon,
    motion::Mark,
    theme::Signal,
    ui::{Tone, eyebrow},
};

const GAP: f32 = 12.;
/// Cards are at least this wide, so a name always has room.
const CARD: f32 = 232.;
/// Height of a card's words, under its cover.
const WORDS: f32 = 98.;
pub const ROW: f32 = 53.;

impl Home {
    pub(super) fn render_projects(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let body = if self.data.projects.is_empty() {
            self.render_first(cx).into_any_element()
        } else if self.shown.is_empty() {
            self.render_no_match(cx).into_any_element()
        } else {
            match self.layout {
                Layout::Grid => self.render_grid(window, cx).into_any_element(),
                Layout::Table => self.render_table(window, cx).into_any_element(),
                Layout::Board => self.render_board(window, cx).into_any_element(),
            }
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .when(!self.data.projects.is_empty(), |el| el.child(self.render_tools(window, cx)))
            .child(
                div()
                    .id("projects")
                    .key_context("HomeList")
                    .track_focus(&self.list)
                    .role(gpui_kit::Role::ListBox)
                    .aria_label("Projects")
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(body)
                    // Clicking beside the cards lets go of them.
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.selected.clear();
                        cx.notify();
                    })),
            )
            .children(self.render_chosen(cx))
    }

    // ---------- narrowing ----------

    fn render_tools(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let home = cx.weak_entity();
        let small = Self::room(window, cx) < 760.;
        let status = self.filter.status;
        let sort = self.filter.sort;
        let by_status = {
            let home = home.clone();
            Button::new("filter-status")
                .label(status.map_or("Status", Status::label))
                .selected(status.is_some())
                .dropdown_caret(true)
                .dropdown_menu(move |menu, _, _| {
                    let menu = menu.item(
                        menu::item("Any status", &home, |home, window, cx| {
                            home.narrow(|f| f.status = None, window, cx);
                        })
                        .checked(status.is_none()),
                    );
                    Status::ALL.iter().fold(menu, |menu, s| {
                        menu.item(
                            menu::item(s.label(), &home, move |home, window, cx| {
                                home.narrow(|f| f.status = Some(*s), window, cx);
                            })
                            .checked(status == Some(*s)),
                        )
                    })
                })
        };
        let by_tag = {
            let (home, tags, now) = (home.clone(), self.data.clone(), self.filter.tag.clone());
            let label = now.as_ref().and_then(|t| self.data.tag(t)).map_or("Tag".into(), |t| t.name.clone());
            Button::new("filter-tag").label(label).selected(now.is_some()).dropdown_caret(true).dropdown_menu(
                move |menu, _, _| {
                    let menu = menu.item(
                        menu::item("Any tag", &home, |home, window, cx| {
                            home.narrow(|f| f.tag = None, window, cx);
                        })
                        .checked(now.is_none()),
                    );
                    tags.tags.iter().fold(menu, |menu, tag| {
                        let id = tag.id.clone();
                        menu.item(
                            menu::item(tag.name.clone(), &home, move |home, window, cx| {
                                home.narrow(|f| f.tag = Some(id.clone()), window, cx);
                            })
                            .checked(now.as_ref() == Some(&tag.id)),
                        )
                    })
                },
            )
        };
        let by_need = {
            let (home, now) = (home.clone(), self.filter.need);
            Button::new("filter-need")
                .label(now.map_or("Needs", Need::label))
                .selected(now.is_some())
                .dropdown_caret(true)
                .dropdown_menu(move |menu, _, _| {
                    let menu = menu.item(
                        menu::item("Anything", &home, |home, window, cx| {
                            home.narrow(|f| f.need = None, window, cx);
                        })
                        .checked(now.is_none()),
                    );
                    Need::ALL.into_iter().fold(menu, |menu, need| {
                        menu.item(
                            menu::item(need.label(), &home, move |home, window, cx| {
                                home.narrow(|f| f.need = Some(need), window, cx);
                            })
                            .checked(now == Some(need)),
                        )
                    })
                })
        };
        let by_kind = {
            let (home, now) = (home.clone(), self.filter.kind);
            // Whoever has one of these sides off finds it here only for the projects that are about it.
            let lifelines = crate::settings::with(cx, |s| s.services)
                || self.data.projects.iter().any(|p| Kind::of(p) == Some(Kind::Services));
            let floors = crate::settings::with(cx, |s| s.floors)
                || self.data.projects.iter().any(|p| Kind::of(p) == Some(Kind::Floors));
            Button::new("filter-kind")
                .label(now.map_or("Kind", Kind::label))
                .selected(now.is_some())
                .dropdown_caret(true)
                .dropdown_menu(move |menu, _, _| {
                    let menu = menu.item(
                        menu::item("Any kind", &home, |home, window, cx| {
                            home.narrow(|f| f.kind = None, window, cx);
                        })
                        .checked(now.is_none()),
                    );
                    let kinds = Kind::ALL.into_iter().filter(|kind| match kind {
                        Kind::Services => lifelines,
                        Kind::Floors => floors,
                        _ => true,
                    });
                    kinds.fold(menu, |menu, kind| {
                        menu.item(
                            menu::item(kind.label(), &home, move |home, window, cx| {
                                home.narrow(|f| f.kind = Some(kind), window, cx);
                            })
                            .checked(now == Some(kind)),
                        )
                    })
                })
        };
        let by_order = Button::new("sort")
            .icon(icon(Icon::Sort).size(px(14.)))
            .when(!small, |b| b.label(sort.label()))
            .tooltip("Order")
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                ProjectSort::ALL.iter().fold(menu.label("Order by"), |menu, s| {
                    menu.item(
                        menu::item(s.label(), &home, move |home, _, cx| home.set_sort(*s, cx))
                            .checked(sort == *s),
                    )
                })
            });
        let mark = Mark::new("mark");
        let layouts = [
            ("layout-grid", Icon::Grid, "Covers", Layout::Grid),
            ("layout-table", Icon::Table, "Table", Layout::Table),
            ("layout-board", Icon::DistributeHorizontal, "Board by status", Layout::Board),
        ];
        div()
            .flex_none()
            .px_6()
            .pt_6()
            .pb_4()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div().w(px(if small { 200. } else { 280. })).flex_shrink_1().child(
                    Input::new(&self.words)
                        .cleanable(true)
                        .prefix(icon(Icon::Filter).size(px(14.)).text_color(cx.theme().muted_foreground))
                        .bg(cx.theme().popover)
                        .aria_label("Filter by name or client"),
                ),
            )
            .child(by_kind)
            .child(by_status)
            // A small window has them in the rail alone.
            .when(!self.data.tags.is_empty() && !small, |el| el.child(by_tag))
            .child(by_need)
            .when(self.filter.narrows(), |el| {
                el.child(
                    Button::new("clear-filter")
                        .ghost()
                        .label("Clear")
                        .on_click(cx.listener(|this, _, window, cx| this.clear_filter(window, cx))),
                )
            })
            .child(div().flex_1())
            .child(by_order)
            .child(
                segments(&mark, cx)
                    .id("layouts")
                    .role(gpui_kit::Role::RadioGroup)
                    .aria_label("Layout")
                    .children(layouts.map(|(id, glyph, label, layout)| {
                        segment(id, label, self.layout == layout, &mark, cx)
                            .w(px(32.))
                            .child(icon(glyph).size(px(15.)))
                            .tooltip(tip(label))
                            .on_click(
                                cx.listener(move |this, _, window, cx| this.set_layout(layout, window, cx)),
                            )
                    })),
            )
    }

    pub(super) fn clear_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.narrow(
            |f| {
                f.status = None;
                f.need = None;
                f.kind = None;
                f.words.clear();
            },
            window,
            cx,
        );
    }

    fn render_first(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div().size_full().p_6().flex().items_center().justify_center().child(
            panel(cx).w(px(480.)).items_center().child(
                nothing(
                    Scene::NoProjects,
                    "No projects yet",
                    "Start a new one, or open a .nexmap file you already have. Files in your library folder appear here by themselves.",
                    cx,
                )
                .child(
                    div()
                        .mt_5()
                        .flex()
                        .gap_2()
                        .child(
                            Button::new("first-new")
                                .primary()
                                .label("New project")
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(HomeEvent::New))),
                        )
                        .child(
                            Button::new("first-open")
                                .label("Open a file")
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(HomeEvent::OpenFile))),
                        ),
                ),
            ),
        )
    }

    fn render_no_match(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let narrows = self.filter.narrows();
        let (title, hint) = if narrows {
            ("Nothing matches", "No project here fits every filter. Try fewer.")
        } else if self.filter.folder.is_some() {
            (
                "This folder is empty",
                "Drag projects onto it in the rail, or use Move to from a project's menu.",
            )
        } else {
            ("Nothing has this tag", "Drag projects onto it in the rail, or tag them from their menu.")
        };
        div().size_full().p_6().flex().items_center().justify_center().child(
            panel(cx).w(px(440.)).items_center().child(nothing(Scene::NoMatches, title, hint, cx).child(
                div().mt_5().child(if narrows {
                    Button::new("no-match-clear")
                        .label("Clear the filters")
                        .on_click(cx.listener(|this, _, window, cx| this.clear_filter(window, cx)))
                } else {
                    Button::new("no-match-all").label("Show all projects").on_click(cx.listener(
                        |this, _, window, cx| {
                            this.narrow(
                                |f| {
                                    f.folder = None;
                                    f.tag = None;
                                },
                                window,
                                cx,
                            );
                        },
                    ))
                }),
            )),
        )
    }

    // ---------- shared by the grid, table and board ----------

    /// What every project answers to, however it is drawn: clicks, drags and its menu.
    pub(super) fn wire(
        &self,
        project: &Arc<Project>,
        el: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = project.id.clone();
        let chosen = self.selected.contains(&id);
        // Dragging one of several takes them all.
        let ids = if chosen { self.chosen() } else { vec![id.clone()] };
        let label: SharedString = self.what(&ids).into();
        let home = cx.weak_entity();
        let selector = format!("project-{}", project.name);
        el.debug_selector(move || selector)
            .role(gpui_kit::Role::ListBoxOption)
            .aria_label(self.spoken(project))
            .aria_selected(chosen)
            .when(self.cursor.as_ref() == Some(&id), |el| el.aria_active_descendant())
            .on_drag(Dragged(ids, label), |dragged, _, _, cx| cx.new(|_| DragLabel(dragged.1.clone())))
            .on_mouse_down(MouseButton::Right, {
                let id = id.clone();
                cx.listener(move |this, _, _, cx| {
                    if !this.selected.contains(&id) {
                        this.select_only(id.clone());
                        cx.notify();
                    }
                })
            })
            .on_click({
                let id = id.clone();
                cx.listener(move |this, event, window, cx| {
                    cx.stop_propagation();
                    this.click(&id, event, window, cx);
                })
            })
            .context_menu(move |menu, window, cx| {
                let ids = home.upgrade().map(|home| home.read(cx).chosen()).unwrap_or_default();
                let ids = if ids.contains(&id) { ids } else { vec![id.clone()] };
                menu::projects(menu, ids, &home, window, cx)
            })
    }

    /// A project in a sentence, for screen readers.
    fn spoken(&self, project: &Project) -> String {
        let mut words = vec![project.name.clone(), project.status.label().to_owned()];
        if let Some(kind) = Kind::of(project) {
            words.extend([kind.label().to_lowercase(), holds(project)]);
        }
        if project.pinned {
            words.push("pinned".into());
        }
        if project.missing {
            words.push("file missing".into());
        }
        if project.locked {
            words.push("protected".into());
        }
        if project.has_draft {
            words.push("unsaved work".into());
        }
        if let Some(due) = project.due {
            words.push(format!("due {}", due_words(due, self.clock.today)));
        }
        words.join(", ")
    }

    /// Whether to ring this project because the keyboard is on it.
    pub(super) fn ringed(&self, id: &Id, window: &Window) -> bool {
        self.cursor.as_ref() == Some(id) && self.list.is_focused(window) && window.last_input_was_keyboard()
    }

    pub(super) fn selector(
        &self,
        project: &Project,
        group: SharedString,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let on = self.selected.contains(&project.id);
        let id = project.id.clone();
        let hidden = !on && self.selected.len() < 2;
        div()
            .id(key("select", &project.id))
            .debug_selector(|| format!("select-{}", project.name))
            .role(gpui_kit::Role::CheckBox)
            .aria_label(format!("Select {}", project.name))
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
            .when(hidden, |el| el.opacity(0.).group_hover(group, |s| s.opacity(1.)))
            .child(select_box(on, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.toggle(&id, cx);
            }))
    }

    pub(super) fn details_button(&self, id: &Id, cx: &mut Context<Self>) -> Button {
        let project = id.clone();
        icon_button(key("details", id), Icon::SidebarRight, "Details").tab_stop(false).on_click(cx.listener(
            move |this, _, window, cx| {
                cx.stop_propagation();
                this.select_only(project.clone());
                this.show_details(project.clone(), Tab::About, window, cx);
            },
        ))
    }

    /// Opens a project from where one has just clicked it, when it is the only one that is chosen.
    fn open_button(&self, project: &Project, cx: &mut Context<Self>) -> Option<Button> {
        let id = project.id.clone();
        let only = self.selected.len() == 1 && self.selected.contains(&id);
        only.then(|| {
            Button::new(key("open", &id))
                .debug_selector(|| "open-chosen".into())
                .primary()
                .h(px(24.))
                .label(if project.missing { "Find the file" } else { "Open" })
                .tab_stop(false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.open(&id, cx);
                }))
        })
    }

    pub(super) fn tag_dots(&self, project: &Project, cx: &App) -> Div {
        div().flex().gap_1().children(
            project
                .tags
                .iter()
                .filter_map(|t| self.data.tag(t))
                .take(4)
                .map(|t| dot(tag_colour(&t.color, cx), 7.)),
        )
    }

    /// The due date, in the colour of how urgent it is. `alone` when nothing beside
    /// it says what the date is.
    pub(super) fn due(&self, project: &Project, alone: bool, cx: &App) -> Option<Div> {
        let due = project.due?;
        let late = overdue(project, self.clock.today);
        let words = match due_words(due, self.clock.today) {
            words if late || !alone => words,
            words => format!("Due {}", if words.starts_with("To") { words.to_lowercase() } else { words }),
        };
        let colour = if late { Signal::of(cx).bad } else { cx.theme().muted_foreground };
        Some(mono(words).text_color(colour).truncate())
    }

    // ---------- covers ----------

    /// The picture on a project, or what stands in its place.
    /// The logo for a project's card. One with a password shows none, whatever is known.
    pub(super) fn logo(&self, project: &Project, window: &mut Window, cx: &mut App) -> Option<Div> {
        if project.protected || project.missing {
            return None;
        }
        let on = cx.theme().popover;
        Some(crate::logo::look(self.logos.get(&project.id)?, on, (64., 17.), window, cx)?.0.draw())
    }

    pub(super) fn render_cover(
        &mut self,
        project: &Arc<Project>,
        large: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let sign = |glyph: Icon, words: &'static str, colour: Hsla| {
            div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .text_color(colour)
                .child(icon(glyph).size(px(if large { 28. } else { 22. })))
                .child(div().text_xs().child(words))
        };
        let muted = cx.theme().muted_foreground;
        let inside = if project.missing {
            sign(Icon::File, "File not found", Signal::of(cx).bad).into_any_element()
        } else if project.locked {
            sign(Icon::Lock, "Protected", muted).into_any_element()
        } else {
            match self.cover(project, cx) {
                Cover::Waiting => div().size_full().into_any_element(),
                Cover::Picture(picture) => {
                    img(picture).size_full().object_fit(ObjectFit::Cover).into_any_element()
                }
                Cover::Drawn(drawing) => sketch(drawing).into_any_element(),
                Cover::Racks(racks) => {
                    let inset = if large { 14. } else { 10. };
                    div().size_full().pt(px(inset)).px_4().child(racks.picture(8.)).into_any_element()
                }
                Cover::Blank => {
                    let words = if only_unsaved(project) { "Nothing saved yet" } else { "Nothing drawn yet" };
                    sign(Icon::Topology, words, muted.opacity(0.7)).into_any_element()
                }
            }
        };
        div().relative().w_full().overflow_hidden().bg(cx.theme().muted.opacity(0.55)).child(inside)
    }

    fn render_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let room = Self::room(window, cx);
        let across = (((room + GAP) / (CARD + GAP)) as usize).max(1);
        self.across = across;
        let card = (room - GAP * (across - 1) as f32) / across as f32;
        let picture = (card * 0.56).round();
        let rows = self.shown.len().div_ceil(across);
        let list = uniform_list(
            "grid",
            rows,
            cx.processor(move |this: &mut Self, range: std::ops::Range<usize>, window, cx| {
                let shown = this.shown.clone();
                range
                    .map(|row| {
                        let cards = shown.iter().skip(row * across).take(across);
                        div()
                            .px_6()
                            .pb(px(GAP))
                            .when(row + 1 == rows, |el| el.pb_6())
                            .h(px(picture + WORDS + GAP))
                            .flex()
                            .gap(px(GAP))
                            .children(cards.map(|p| this.render_card(p, card, picture, window, cx)))
                    })
                    .collect()
            }),
        );
        scrolls(list, &self.list_scroll)
    }

    pub(super) fn render_card(
        &mut self,
        project: &Arc<Project>,
        width: f32,
        picture: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let chosen = self.selected.contains(&project.id);
        let ring = self.ringed(&project.id, window);
        let group: SharedString = key("card", &project.id);
        let cover = self.render_cover(project, false, cx);
        let logo = self.logo(project, window, cx);
        let open = self.open_button(project, cx);
        let flagged = project.has_draft || project.open_issues.is_some_and(|n| n > 0);
        let signal = Signal::of(cx);
        let under = project
            .client
            .clone()
            .or_else(|| project.folder.as_ref().map(|f| self.data.folder_path(f)))
            .map(|under| match project.counts {
                Some(_) => format!("{under} \u{b7} {}", holds(project)),
                None => under,
            })
            .unwrap_or_else(|| holds(project));
        let kind = Kind::of(project);
        let flags = div()
            .absolute()
            .left_2()
            .bottom_2()
            .flex()
            .gap_1()
            .when(project.has_draft, |el| el.child(self.flag(Tone::Warning, "Unsaved work", cx)))
            .when_some(project.open_issues.filter(|n| *n > 0), |el, n| {
                el.child(self.flag(Tone::Bad, count(n as usize, "issue"), cx))
            });
        let el = div()
            .id(key("project", &project.id))
            .group(group.clone())
            .w(px(width))
            .h(px(picture + WORDS))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
            .hover(|s| s.border_color(cx.theme().muted_foreground.opacity(0.55)))
            .when(chosen, |el| el.border_color(cx.theme().foreground))
            .when(ring, |el| el.border_color(cx.theme().ring))
            .child(
                cover
                    .h(px(picture))
                    .flex_none()
                    // Keeps the drawing clear of the words laid over it.
                    .when(flagged, |el| el.pb(px(26.)))
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(flags)
                    .child(div().absolute().top_2().left_2().child(self.selector(project, group.clone(), cx)))
                    .child(
                        div()
                            .absolute()
                            .top_1p5()
                            .right_1p5()
                            .flex()
                            .gap_1()
                            .when(open.is_none(), |el| el.opacity(0.).group_hover(group, |s| s.opacity(1.)))
                            .children(open)
                            .child(
                                div()
                                    .rounded(cx.theme().radius)
                                    .bg(cx.theme().popover)
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .child(self.details_button(&project.id, cx)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .px_3()
                    .py_2p5()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(project.name.clone()),
                            )
                            .children(logo)
                            .when(project.protected, |el| {
                                el.child(
                                    icon(Icon::Lock).size(px(13.)).text_color(cx.theme().muted_foreground),
                                )
                            })
                            .when(project.pinned, |el| {
                                el.child(icon(Icon::Pin).size(px(13.)).text_color(signal.spark))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .children(kind.map(|k| {
                                icon(k.icon())
                                    .size(px(12.))
                                    .flex_none()
                                    .text_color(cx.theme().muted_foreground)
                            }))
                            .child(quiet(under, cx).min_w_0().truncate()),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(status_badge(project.status, cx))
                            .child(self.tag_dots(project, cx))
                            .child(div().flex_1())
                            .map(|el| match self.due(project, true, cx) {
                                Some(due) => el.child(due),
                                None => {
                                    let at = project.opened_at.unwrap_or(project.added_at);
                                    el.child(
                                        mono(ago(at, &self.clock))
                                            .truncate()
                                            .text_color(cx.theme().muted_foreground),
                                    )
                                }
                            }),
                    ),
            );
        self.wire(project, el, cx)
    }

    /// A small word laid over a cover.
    fn flag(&self, tone: Tone, words: impl Into<SharedString>, cx: &App) -> Div {
        div().rounded(px(3.)).bg(cx.theme().popover).child(crate::ui::badge(tone, words, cx))
    }

    // ---------- table ----------

    fn render_table(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let columns = Columns::fit(Self::room(window, cx));
        let all = !self.shown.is_empty() && self.selected.len() == self.shown.len();
        let sort = self.filter.sort;
        let head = |label: &'static str, by: Option<ProjectSort>, cx: &mut Context<Self>| {
            let Some(by) = by else { return eyebrow(label, cx).into_any_element() };
            div()
                .id(label)
                .role(gpui_kit::Role::ColumnHeader)
                .aria_label(format!("Order by {}", by.label().to_lowercase()))
                .tab_index(0)
                .flex()
                .items_center()
                .gap_1()
                .border_1()
                .border_color(cx.theme().popover)
                .focus_visible(|s| focus_ring(s, cx))
                .child(eyebrow(label, cx).when(sort == by, |el| el.text_color(cx.theme().foreground)))
                .when(sort == by, |el| el.child(icon(Icon::ChevronDown).size(px(11.))))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.set_sort(by, cx);
                }))
                .into_any_element()
        };
        let header = columns.lay(
            div().h(px(37.)).flex_none().border_b_1().border_color(cx.theme().border),
            [
                div()
                    .id("select-all")
                    .role(gpui_kit::Role::CheckBox)
                    .aria_label("Select all")
                    .aria_toggled(if all { Toggled::True } else { Toggled::False })
                    .tab_index(0)
                    .child(select_box(all, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.selected = if all {
                            Default::default()
                        } else {
                            this.shown.iter().map(|p| p.id.clone()).collect()
                        };
                        cx.notify();
                    }))
                    .into_any_element(),
                head("Project", Some(ProjectSort::Name), cx),
                head("Status", Some(ProjectSort::Status), cx),
                head("Folder", None, cx),
                head("Tags", None, cx),
                head("Devices", None, cx),
                head("Issues", None, cx),
                head("Tasks", None, cx),
                head("Due", Some(ProjectSort::Due), cx),
                head("Changed", Some(ProjectSort::Modified), cx),
            ],
        );
        let rows = self.shown.len();
        // Short lists end where they end, instead of leaving an empty panel.
        let height = rows as f32 * f32::from(crate::settings::row(ROW, cx)) + 39.;
        div().size_full().px_6().pb_6().child(
            panel(cx).w_full().max_h_full().h(px(height)).overflow_hidden().child(header).child(
                div().flex_1().min_h_0().child(scrolls(
                    uniform_list(
                        "table",
                        rows,
                        cx.processor(move |this: &mut Self, range: std::ops::Range<usize>, window, cx| {
                            let shown = this.shown.clone();
                            range
                                .filter_map(|i| shown.get(i))
                                .map(|project| this.render_row(project, columns, window, cx))
                                .collect()
                        }),
                    ),
                    &self.list_scroll,
                )),
            ),
        )
    }

    fn render_row(
        &mut self,
        project: &Arc<Project>,
        columns: Columns,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let chosen = self.selected.contains(&project.id);
        let ring = self.ringed(&project.id, window);
        let group: SharedString = key("row", &project.id);
        let open = self.open_button(project, cx);
        let muted = cx.theme().muted_foreground;
        let signal = Signal::of(cx);
        let number = |n: Option<u32>, colour: Hsla| match n {
            Some(n) => mono(grouped(n as usize)).text_color(colour),
            None => mono("\u{2013}").text_color(muted),
        };
        let folder = project.folder.as_ref().and_then(|f| self.data.folder(f)).map(|f| f.name.clone());
        let tags: Vec<_> = project.tags.iter().filter_map(|t| self.data.tag(t)).collect();
        let name = div()
            .min_w_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .children(
                        Kind::of(project).map(|k| icon(k.icon()).size(px(13.)).flex_none().text_color(muted)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(project.name.clone()),
                    )
                    .when(project.pinned, |el| {
                        el.child(icon(Icon::Pin).size(px(12.)).text_color(signal.spark))
                    })
                    .when(project.protected, |el| el.child(icon(Icon::Lock).size(px(12.)).text_color(muted))),
            )
            .child(match () {
                () if project.missing => quiet("File not found", cx).text_color(signal.bad),
                () if project.has_draft => quiet("Unsaved work", cx).text_color(signal.warning),
                () => quiet(project.client.clone().unwrap_or_else(|| file_name(project)), cx).truncate(),
            });
        let el = columns.lay(
            div()
                .group(group.clone())
                .relative()
                .h(crate::settings::row(ROW, cx))
                .w_full()
                .border_b_1()
                .border_color(cx.theme().table_row_border)
                .hover(|s| s.bg(cx.theme().table_hover))
                .when(chosen, |el| {
                    el.bg(cx.theme().foreground.opacity(0.07))
                        .child(div().absolute().left_0().top_0().bottom_0().w(px(2.)).bg(signal.spark))
                })
                .when(ring, |el| {
                    el.child(div().absolute().inset_0().border_1().border_color(cx.theme().ring))
                }),
            [
                self.selector(project, group.clone(), cx).into_any_element(),
                name.into_any_element(),
                div().flex().child(status_badge(project.status, cx)).into_any_element(),
                quiet(folder.unwrap_or_else(|| "\u{2013}".into()), cx).truncate().into_any_element(),
                match tags.as_slice() {
                    [] => quiet("\u{2013}", cx).into_any_element(),
                    [only] => div()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(dot(tag_colour(&only.color, cx), 7.))
                        .child(quiet(only.name.clone(), cx).truncate())
                        .into_any_element(),
                    many => div()
                        .id("tags")
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(self.tag_dots(project, cx))
                        .child(quiet(format!("{}", many.len()), cx))
                        .tooltip(tip(many.iter().map(|t| t.name.as_str()).collect::<Vec<_>>().join(", ")))
                        .into_any_element(),
                },
                number(
                    project.counts.filter(|_| !only_unsaved(project)).map(|c| c.devices),
                    cx.theme().foreground,
                )
                .into_any_element(),
                number(
                    project.open_issues,
                    match project.open_issues {
                        Some(1..) => signal.bad,
                        _ => muted,
                    },
                )
                .into_any_element(),
                if project.tasks > 0 {
                    mono(format!("{}/{}", project.tasks - project.open_tasks, project.tasks))
                        .text_color(muted)
                } else {
                    mono("\u{2013}").text_color(muted)
                }
                .into_any_element(),
                self.due(project, false, cx)
                    .unwrap_or_else(|| mono("\u{2013}").text_color(muted))
                    .into_any_element(),
                div()
                    .relative()
                    .flex()
                    .items_center()
                    // It makes way for the button, which is wider than what is left beside it.
                    .when(open.is_none(), |el| {
                        el.child(mono(ago(project.modified_at, &self.clock)).text_color(muted).truncate())
                    })
                    .child(
                        div()
                            .absolute()
                            .right(px(-4.))
                            .flex()
                            .items_center()
                            .gap_1()
                            .rounded(cx.theme().radius)
                            .bg(cx.theme().popover)
                            .when(open.is_none(), |el| el.opacity(0.).group_hover(group, |s| s.opacity(1.)))
                            .children(open)
                            .child(self.details_button(&project.id, cx)),
                    )
                    .into_any_element(),
            ],
        );
        self.wire(project, el.id(key("project", &project.id)), cx)
    }

    // ---------- several at once ----------

    /// What can be done with the projects that are chosen, under the list so it never
    /// hides the last of it.
    fn render_chosen(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let ids = self.chosen();
        if ids.is_empty() {
            return None;
        }
        let home = cx.weak_entity();
        let one = if let [id] = ids.as_slice() { self.data.project(id).cloned() } else { None };
        type Fill = fn(
            gpui_kit::component::menu::PopupMenu,
            &[Id],
            &WeakEntity<Home>,
            &App,
        ) -> gpui_kit::component::menu::PopupMenu;
        let more = |id: &'static str, glyph: Icon, label: &'static str, fill: Fill| {
            let (home, ids) = (home.clone(), ids.clone());
            Button::new(id)
                .ghost()
                .icon(icon(glyph).size(px(15.)))
                .tooltip(label)
                .dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, _, cx| fill(menu, &ids, &home, cx))
        };
        let line = || div().w(px(1.)).h(px(20.)).mx_1().bg(cx.theme().border);
        let bar = div()
            .id("chosen")
            .debug_selector(|| "chosen".into())
            .role(gpui_kit::Role::Toolbar)
            .aria_label("With the chosen projects")
            .h(px(60.))
            .flex_none()
            .px_6()
            .flex()
            .items_center()
            .gap_0p5()
            .border_t_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
            .child(div().max_w(px(200.)).mr_3().truncate().font_weight(FontWeight::MEDIUM).child(
                match &one {
                    Some(project) => project.name.clone(),
                    None => format!("{} chosen", count(ids.len(), "project")),
                },
            ))
            .when_some(one, |el, project| {
                let (open, about) = (project.id.clone(), project.id.clone());
                let label = if project.missing { "Find the file" } else { "Open" };
                el.child(
                    Button::new("chosen-open")
                        .primary()
                        .h(px(30.))
                        .label(label)
                        .on_click(cx.listener(move |this, _, _, cx| this.open(&open, cx))),
                )
                .child(
                    Button::new("chosen-details").ghost().h(px(30.)).label("Details").on_click(cx.listener(
                        move |this, _, window, cx| this.show_details(about.clone(), Tab::About, window, cx),
                    )),
                )
            })
            .child(line())
            .child({
                let ids = ids.clone();
                Button::new("chosen-pin")
                    .ghost()
                    .icon(icon(Icon::Pin).size(px(15.)))
                    .tooltip("Pin or unpin")
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_pin(ids.clone(), cx)))
            })
            .child(more("chosen-status", Icon::Success, "Change the status", menu::statuses))
            .child(more("chosen-folder", Icon::Folder, "Move to a folder", menu::folders))
            .child(more("chosen-tags", Icon::Tag, "Tag", menu::tags))
            .child({
                let ids = ids.clone();
                Button::new("chosen-trash")
                    .ghost()
                    .icon(icon(Icon::Trash).size(px(15.)))
                    .tooltip("Move to the trash")
                    .on_click(cx.listener(move |this, _, _, cx| this.trash(ids.clone(), cx)))
            })
            .child(div().flex_1())
            .child(icon_button("chosen-none", Icon::Close, "Choose none").on_click(cx.listener(
                |this, _, window, cx| {
                    this.selected.clear();
                    this.list.focus(window, cx);
                    cx.notify();
                },
            )));
        Some(bar)
    }
}

fn file_name(project: &Project) -> String {
    project.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Which columns fit, and how wide each is. The name takes what is left.
#[derive(Clone, Copy)]
struct Columns([f32; 10]);

impl Columns {
    fn fit(room: f32) -> Self {
        // Zero hides a column. The least useful go first.
        let mut widths = [30., 0., 112., 132., 112., 72., 64., 64., 92., 108.];
        for (least, column) in [(1040., 3), (930., 4), (820., 7), (720., 5), (640., 6)] {
            if room < least {
                widths[column] = 0.;
            }
        }
        Self(widths)
    }

    fn lay(self, row: Div, cells: [AnyElement; 10]) -> Div {
        row.px_3().flex().items_center().gap_3().children(
            cells.into_iter().zip(self.0).enumerate().filter(|(i, (_, w))| *i == 1 || *w > 0.).map(
                |(i, (cell, width))| {
                    let slot = div().min_w_0().child(cell);
                    if i == 1 { slot.flex_1() } else { slot.w(px(width)).flex_none() }
                },
            ),
        )
    }
}
