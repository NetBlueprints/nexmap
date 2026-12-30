//! The first page: what to do next, what needs attention, the figures, then recent work.

use std::sync::Arc;

use gpui_kit::{
    component::{
        ActiveTheme as _,
        button::{Button, ButtonVariants as _},
        scroll::ScrollableElement as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::{Icon, Scene};
use nexmap_library::{ActivityKind, Project, Status, TaskState};
use nexmap_model::Id;

use super::{
    data::{Filter, Late, Need, When, ago, count, due_words, grouped},
    drawer::Tab,
    next,
    pieces::{SERIES, bars, dot, framed, go, key, mono, nothing, panel, quiet, section, status_tone},
    view::{Home, HomeEvent, Page},
};
use crate::{
    assets::icon,
    motion::{Beat, MotionExt as _},
    start::Making,
    theme::Signal,
    ui::{Tone, eyebrow},
};

impl Home {
    pub(super) fn render_overview(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let room = Self::room(window, cx);
        let recent = self.render_recent(room, window, cx);
        let content =
            div().id("overview").size_full().overflow_y_scroll().track_scroll(&self.overview_scroll).child(
                div()
                    .p_6()
                    .flex()
                    .flex_col()
                    .gap_6()
                    .when(self.data.projects.is_empty(), |el| el.child(self.render_welcome(cx)))
                    .when(!self.data.projects.is_empty(), |el| {
                        el.child(self.render_next(cx))
                            .child(self.render_attention(room, cx))
                            .child(self.render_figures(room, cx))
                            .child(recent)
                            .child(self.render_breakdown(room, cx))
                    }),
            );
        div().size_full().child(content).vertical_scrollbar(&self.overview_scroll)
    }

    fn render_welcome(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let way = |id: &'static str,
                   glyph: Icon,
                   title: &'static str,
                   hint: &'static str,
                   event: HomeEvent,
                   cx: &mut Context<Self>| {
            panel(cx)
                .id(id)
                .debug_selector(move || id.into())
                .role(gpui_kit::Role::Button)
                .aria_label(title)
                .tab_index(0)
                .flex_1()
                .min_w_0()
                .p_5()
                .gap_3()
                .hover(|s| s.border_color(cx.theme().muted_foreground.opacity(0.55)))
                .focus_visible(|s| s.border_color(cx.theme().ring))
                .child(framed(glyph, 40., None, cx))
                .child(
                    div()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                        .child(quiet(hint, cx).mt_1()),
                )
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(event.clone())))
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(panel(cx).items_center().py_4().child(nothing(
                Scene::NoProjects,
                "Your library is ready",
                "Every network and rack you draw will gather here, with its tasks, versions and history.",
                cx,
            )))
            .child(section("Start here", cx).mt_3())
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(way(
                        "start-network",
                        Icon::Topology,
                        "Network diagram",
                        "Draw what is connected to what, and check it as you go.",
                        HomeEvent::Make(Making::Network),
                        cx,
                    ))
                    .child(way(
                        "start-racks",
                        Icon::Rack,
                        "Rack design",
                        "Put gear in racks. Plan the space, the power and the cables.",
                        HomeEvent::Make(Making::Racks),
                        cx,
                    ))
                    .when(Making::offered(cx).contains(&Making::Floors), |el| {
                        el.child(way(
                            "start-floor",
                            Icon::Location,
                            "Floor plan",
                            "Say where everything stands, on a PDF or a picture of your floor.",
                            HomeEvent::Make(Making::Floors),
                            cx,
                        ))
                    })
                    .child(way(
                        "start-open",
                        Icon::FolderOpen,
                        "Open a file",
                        "Bring in a .nexmap file from anywhere on this computer.",
                        HomeEvent::OpenFile,
                        cx,
                    )),
            )
            .child(quiet("Files put in your library folder appear here by themselves.", cx))
    }

    /// What next, or that nothing is waiting and what to go on with then.
    fn render_next(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let next = self.data.next.clone();
        let is_clear = next.lines.is_empty();
        let signal = Signal::of(cx);
        let lines = next::lines(&next.lines, next::Place::Overview, &cx.weak_entity(), cx);
        let foot = |text: String, cx: &App| {
            div()
                .min_h(px(40.))
                .px_4()
                .flex()
                .items_center()
                .gap_2()
                .border_t_1()
                .border_color(cx.theme().border)
                .child(quiet(text, cx).flex_1().min_w_0())
        };
        let small = |id: &'static str, label: &'static str| {
            Button::new(id).ghost().h(px(28.)).accessibility_label(label).child(div().text_xs().child(label))
        };
        let away = next.away.len();
        let words = match (next.more, away) {
            (true, 0) => "More comes up as these are done.".to_owned(),
            (true, away) => format!("More comes up as these are done. {away} put away until tomorrow."),
            (false, away) => format!("{away} put away until tomorrow."),
        };
        let clear = is_clear.then(|| self.render_clear(away > 0, next.go_on.as_ref(), cx));
        let back = (away > 0).then(|| {
            small("next-back", "Bring back")
                .on_click(cx.listener(|this, _, window, cx| this.bring_back(window, cx)))
        });
        let all = next.more.then(|| {
            small("next-all", "See all tasks")
                .on_click(cx.listener(|this, _, window, cx| this.show(Page::Tasks, window, cx)))
        });
        panel(cx)
            .id("next-up")
            .role(gpui_kit::Role::List)
            .aria_label("Next up")
            .child(
                div()
                    .h(px(37.))
                    .px_4()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(dot(if is_clear { signal.good } else { signal.spark }, 8.))
                    .child(eyebrow("Next up", cx).text_color(cx.theme().foreground)),
            )
            .children(lines)
            .children(clear)
            .when(next.more || away > 0, |el| el.child(foot(words, cx).children(back).children(all)))
    }

    fn render_clear(
        &self,
        put_away: bool,
        go_on: Option<&next::GoOn>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let words = if put_away {
            ("That is all for today.", "The rest can wait.")
        } else if self.data.tasks.iter().any(|t| t.state != TaskState::Done) {
            ("Nothing is due.", "Everything is saved, and what is left can wait.")
        } else {
            ("Nothing is waiting for you.", "Everything is saved, and nothing is due.")
        };
        let line = |glyph: AnyElement, what: SharedString, why: SharedString| {
            div()
                .min_h(px(56.))
                .px_4()
                .py_2()
                .flex()
                .items_center()
                .gap_3()
                .border_t_1()
                .border_color(cx.theme().border)
                .child(glyph)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().line_clamp(2).child(what))
                        .child(quiet(why, cx).mt_0p5().line_clamp(2)),
                )
        };
        let sign =
            |glyph, colour| icon(glyph).size(px(18.)).text_color(colour).flex_none().into_any_element();
        let good = Signal::of(cx).good;
        div().child(line(sign(Icon::Success, good), words.0.into(), words.1.into())).children(go_on.map(
            |last| {
                let id = last.project.clone();
                line(
                    sign(Icon::Topology, cx.theme().muted_foreground),
                    last.what.clone().into(),
                    last.why.clone().into(),
                )
                .child(
                    go("next-go-on", "Open")
                        .accessibility_label(format!("Open: {}", last.what))
                        .on_click(cx.listener(move |this, _, _, cx| this.open(&id, cx))),
                )
            },
        ))
    }

    fn render_attention(&self, room: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (projects, today) = (&self.data.projects, self.clock.today);
        let issues: u32 = projects.iter().filter_map(|p| p.open_issues).sum();
        let late = Late::of(&self.data, today);
        let with_issues = projects.iter().filter(|p| Need::Issues.of(p, &late)).count();
        // A protected project's design stays between the person and its file.
        let unknown = projects.iter().filter(|p| p.open_issues.is_none()).count();
        let sealed = projects.iter().filter(|p| p.open_issues.is_none() && p.protected).count();
        let nothing_known = unknown > 0 && unknown == projects.len();
        let not_known = if sealed == unknown {
            format!("Not known for {}.", count(unknown, "protected project"))
        } else {
            format!("Not known yet for {}.", count(unknown, "project"))
        };
        let unsaved = self.data.drafts.len();
        let missing = projects.iter().filter(|p| p.missing).count();
        let only_tasks = late.tasks > 0 && late.milestones + late.own == 0;
        let cards = [
            (
                "attention-issues",
                Icon::Validate,
                "Open issues",
                match issues {
                    0 if nothing_known => "Not known".to_owned(),
                    0 => "None".to_owned(),
                    _ => count(issues as usize, "issue"),
                },
                match (issues, unknown) {
                    (0, 0) => "Nothing to fix.".to_owned(),
                    (0, _) => not_known,
                    (_, 0) => format!("In {}.", count(with_issues, "project")),
                    _ => format!("In {}. {not_known}", count(with_issues, "project")),
                },
                match issues {
                    0 if nothing_known => Tone::Neutral,
                    0 => Tone::Good,
                    _ => Tone::Bad,
                },
                Need::Issues,
            ),
            (
                "attention-overdue",
                Icon::History,
                "Overdue",
                late.how_many().unwrap_or_else(|| "None".into()),
                match &late.first {
                    Some((due, name)) => format!("{name}, {}.", due_words(*due, today).to_lowercase()),
                    None => "No date has passed.".into(),
                },
                if late.first.is_none() { Tone::Good } else { Tone::Warning },
                Need::Overdue,
            ),
            (
                "attention-unsaved",
                Icon::Save,
                "Unsaved work",
                if unsaved == 0 { "None".into() } else { count(unsaved, "project") },
                if unsaved == 0 {
                    "Every change is in its file.".into()
                } else {
                    "Kept safe until you open it.".into()
                },
                if unsaved == 0 { Tone::Good } else { Tone::Warning },
                Need::Unsaved,
            ),
            (
                "attention-missing",
                Icon::File,
                "Files",
                if missing == 0 { "All in place".into() } else { format!("{missing} missing") },
                if missing == 0 {
                    format!("{} checked.", count(projects.len(), "file"))
                } else {
                    "Moved, renamed or deleted.".into()
                },
                if missing == 0 { Tone::Good } else { Tone::Bad },
                Need::Missing,
            ),
        ];
        let wanting = cards.iter().filter(|c| !matches!(c.5, Tone::Good | Tone::Neutral)).count();
        let cards = cards.map(|(id, glyph, label, value, detail, tone, need)| {
            let bad = !matches!(tone, Tone::Good | Tone::Neutral);
            panel(cx)
                .id(id)
                .debug_selector(move || id.into())
                .role(gpui_kit::Role::Button)
                .aria_label(format!("{label}: {value}. {detail}"))
                .tab_index(0)
                .min_h(px(88.))
                .px_4()
                .py_3p5()
                .hover(|s| s.border_color(cx.theme().muted_foreground.opacity(0.55)))
                .focus_visible(|s| s.border_color(cx.theme().ring))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap_3()
                        .child(framed(glyph, 36., Some(tone), cx))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(eyebrow(label, cx).truncate())
                                .child(
                                    div()
                                        .mt_0p5()
                                        .text_lg()
                                        .truncate()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(value),
                                )
                                .child(quiet(detail, cx).when(matches!(need, Need::Overdue), |el| {
                                    // Only this has a name in it, which can be of any length.
                                    el.line_clamp(3)
                                })),
                        )
                        .child(
                            icon(Icon::ArrowRight)
                                .size(px(15.))
                                .text_color(cx.theme().muted_foreground.opacity(0.7)),
                        ),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    if bad && need == Need::Overdue && only_tasks {
                        // They stand together there, at the top.
                        this.show(Page::Tasks, window, cx);
                    } else if bad {
                        this.show_need(need, window, cx);
                    } else {
                        this.narrow(|f| *f = Filter { sort: f.sort, ..Default::default() }, window, cx);
                    }
                }))
        });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(section("Needs attention", cx).when(wanting > 0, |el| {
                let amber = Signal::of(cx).warning;
                el.child(
                    div()
                        .h(px(20.))
                        .px_2()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .rounded_full()
                        .bg(amber.opacity(0.14))
                        .text_color(amber)
                        .text_size(px(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(dot(amber, 6.))
                        .child(format!("{wanting} to look at")),
                )
            }))
            .child(tiles(room).children(cards))
    }

    fn render_figures(&self, room: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (projects, today) = (&self.data.projects, self.clock.today);
        let month_ago = self.clock.now - 30 * 24 * 3_600_000;
        let added = projects.iter().filter(|p| p.added_at > month_ago).count();
        let open = self.data.tasks.iter().filter(|t| t.done_at.is_none()).count();
        let soon = self
            .data
            .tasks
            .iter()
            .filter(|t| matches!(When::of(t, today), When::Today | When::Tomorrow | When::ThisWeek))
            .count();
        let devices: usize = projects.iter().filter_map(|p| p.counts).map(|c| c.devices as usize).sum();
        let racks: usize = projects.iter().filter_map(|p| p.counts).map(|c| c.racks as usize).sum();
        let live = projects.iter().filter(|p| p.status == Status::Live).count();
        let working = projects.iter().filter(|p| p.status != Status::Archived).count();
        let share = if working == 0 { 0. } else { live as f32 / working as f32 };
        let faint = cx.theme().muted_foreground.opacity(0.5);
        let glyph = |g: Icon| icon(g).size(px(16.)).text_color(faint).into_any_element();
        let figures = [
            (
                "Projects",
                projects.len(),
                "",
                format!("{added} added in the last 30 days"),
                glyph(Icon::Topology),
            ),
            ("Open tasks", open, "", format!("{soon} due in the next seven days"), glyph(Icon::Tasks)),
            ("Devices drawn", devices, "", format!("And {}", count(racks, "rack")), glyph(Icon::Switch)),
            (
                "Live",
                (share * 100.).round() as usize,
                "%",
                format!("{live} of {} projects", working),
                bars(share, Tone::Good, cx).into_any_element(),
            ),
        ];
        let cards = figures.map(|(label, value, unit, detail, corner)| {
            panel(cx)
                .id(label)
                .role(gpui_kit::Role::Group)
                .aria_label(format!("{label}: {value}{unit}. {detail}"))
                .px_4()
                .py_3p5()
                .child(
                    div()
                        .h(px(16.))
                        .flex()
                        .items_start()
                        .justify_between()
                        .child(eyebrow(label, cx))
                        .child(corner),
                )
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .child(
                            div()
                                .text_size(px(24.))
                                .line_height(px(32.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(grouped(value))
                                // The headline figure counts up once.
                                .comes("count", Beat::Count, move |el, way| {
                                    if way.left > 0. {
                                        div()
                                            .text_size(px(24.))
                                            .line_height(px(32.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(grouped((value as f32 * way.clear).round() as usize))
                                    } else {
                                        el
                                    }
                                }),
                        )
                        .child(div().text_lg().text_color(cx.theme().muted_foreground).child(unit)),
                )
                .child(quiet(detail, cx).truncate())
        });
        div().flex().flex_col().gap_2().child(section("At a glance", cx)).child(tiles(room).children(cards))
    }

    fn render_recent(
        &mut self,
        room: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let across = if room > 860. { 4 } else { 3 };
        let width = (room - 12. * (across - 1) as f32) / across as f32;
        let mut recent = self.data.projects.clone();
        recent.sort_by_key(|p| std::cmp::Reverse(p.opened_at.unwrap_or(p.added_at)));
        recent.truncate(across);
        let cards: Vec<_> = recent.iter().map(|p| self.render_recent_card(p, width, window, cx)).collect();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                section("Recently opened", cx).justify_between().child(
                    Button::new("all-projects")
                        .ghost()
                        .h(px(24.))
                        .px_2()
                        .accessibility_label("All projects")
                        .child(div().text_xs().child("All projects"))
                        .child(icon(Icon::ArrowRight).size(px(12.)))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.narrow(|f| *f = Filter { sort: f.sort, ..Default::default() }, window, cx);
                        })),
                ),
            )
            .child(div().flex().gap_3().children(cards))
    }

    /// Here one click opens the project: this is a way back in, not a list to manage.
    fn render_recent_card(
        &mut self,
        project: &Arc<Project>,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let cover = self.render_cover(project, false, cx);
        let logo = self.logo(project, window, cx);
        let id: Id = project.id.clone();
        let at = project.opened_at.unwrap_or(project.added_at);
        let name = project.name.clone();
        panel(cx)
            .id(key("recent", &id))
            .debug_selector(move || format!("recent-{name}"))
            .role(gpui_kit::Role::Button)
            .aria_label(format!("Open {}", project.name))
            .tab_index(0)
            .w(px(width))
            .overflow_hidden()
            .hover(|s| s.border_color(cx.theme().muted_foreground.opacity(0.55)))
            .focus_visible(|s| s.border_color(cx.theme().ring))
            .child(cover.h(px((width * 0.5).round())).border_b_1().border_color(cx.theme().border))
            .child(
                div()
                    .px_3()
                    .py_2p5()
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
                            .children(logo),
                    )
                    .child(
                        div()
                            .mt_0p5()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(dot(status_tone(project.status).colour(cx), 6.))
                            .child(quiet(project.status.label(), cx))
                            .child(div().flex_1())
                            .child(mono(ago(at, &self.clock)).text_color(cx.theme().muted_foreground)),
                    ),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.open(&id, cx)))
    }

    fn render_breakdown(&self, room: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let total = self.data.projects.len().max(1);
        let most = Status::ALL.iter().map(|s| self.with_status(*s)).max().unwrap_or(1).max(1);
        let (light, dark) = SERIES[0];
        let blue = rgb(if cx.theme().is_dark() { dark } else { light });
        let by_status =
            Status::ALL.iter().map(|status| {
                let n = self.with_status(*status);
                let status = *status;
                div()
                    .id(status.word())
                    .role(gpui_kit::Role::Button)
                    .aria_label(format!("{}, {}", status.label(), count(n, "project")))
                    .tab_index(0)
                    .px_1()
                    .mx(px(-4.))
                    .pb_1()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().popover)
                    .hover(|s| s.bg(cx.theme().muted.opacity(0.7)))
                    .focus_visible(|s| s.border_color(cx.theme().ring))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(div().flex_1().text_xs().child(status.label()))
                            .child(mono(grouped(n)))
                            .child(
                                mono(format!("{}%", (n * 100 + total / 2) / total))
                                    .w(px(30.))
                                    .text_right()
                                    .text_size(px(10.5))
                                    .text_color(cx.theme().muted_foreground),
                            ),
                    )
                    .child(
                        div().mt_0p5().h(px(6.)).rounded(px(1.)).bg(cx.theme().muted).child(
                            div().h_full().rounded(px(1.)).bg(blue).w(relative(n as f32 / most as f32)),
                        ),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.narrow(
                            |f| *f = Filter { status: Some(status), sort: f.sort, ..Default::default() },
                            window,
                            cx,
                        );
                    }))
            });
        let happened: Vec<_> = self
            .data
            .activity
            .iter()
            .filter_map(|a| Some((a, self.data.project(&a.project)?)))
            .take(6)
            .enumerate()
            .map(|(i, (activity, project))| {
                let id = project.id.clone();
                let words = match (activity.kind, activity.detail.as_str()) {
                    (ActivityKind::Moved, _) | (_, "") => activity.kind.label().to_owned(),
                    (kind, detail) => format!("{}: {detail}", kind.label()),
                };
                div()
                    .id(("activity", i))
                    .role(gpui_kit::Role::Button)
                    .aria_label(format!("{}, {words}", project.name))
                    .tab_index(0)
                    .h(px(33.))
                    .px_1()
                    .mx(px(-4.))
                    .flex()
                    .items_center()
                    .gap_3()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().popover)
                    .hover(|s| s.bg(cx.theme().muted.opacity(0.7)))
                    .focus_visible(|s| s.border_color(cx.theme().ring))
                    .child(dot(cx.theme().muted_foreground.opacity(0.6), 5.))
                    .child(div().max_w(relative(0.4)).flex_none().truncate().child(project.name.clone()))
                    .child(quiet(words, cx).flex_1().min_w_0().truncate())
                    .child(mono(ago(activity.at, &self.clock)).text_color(cx.theme().muted_foreground))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.show_details(id.clone(), Tab::Activity, window, cx);
                    }))
            })
            .collect();
        let title = |text: &'static str| div().mb_3().font_weight(FontWeight::SEMIBOLD).child(text);
        let quiet_week = happened.is_empty();
        div()
            .flex()
            .gap_3()
            .when(room < 760., |el| el.flex_col())
            .child(
                panel(cx)
                    .flex_1()
                    .min_w_0()
                    .p_4()
                    .child(title("By status"))
                    .child(div().flex().flex_col().gap_1().children(by_status)),
            )
            .child(
                panel(cx)
                    .flex_1()
                    .min_w_0()
                    .p_4()
                    .child(title("Lately"))
                    .when(quiet_week, |el| el.child(quiet("Nothing has happened yet.", cx)))
                    .children(happened),
            )
    }

    fn with_status(&self, status: Status) -> usize {
        self.data.projects.iter().filter(|p| p.status == status).count()
    }
}

/// Four cards across, or two when there is not the room.
fn tiles(room: f32) -> Div {
    div().grid().grid_cols(if room > 860. { 4 } else { 2 }).gap_3()
}
