//! The first page: what to do next, what needs attention, the figures, then recent work.

use std::{sync::Arc, time::Duration};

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
use nexmap_library::{ActivityKind, Project, Status};
use nexmap_model::Id;

use super::{
    data::{Filter, Need, When, ago, count, due_words, grouped, overdue},
    drawer::Tab,
    pieces::{SERIES, arrive, bars, dot, framed, go, key, mono, nothing, panel, quiet, section, status_tone},
    view::{Home, HomeEvent, Page},
};
use crate::{
    assets::icon,
    start::Making,
    theme::Signal,
    ui::{Tone, eyebrow},
};

/// Things to do that are named before the rest are only counted.
const NEXT: usize = 4;

type Act = Box<dyn Fn(&mut Home, &mut Window, &mut Context<Home>)>;

struct Step {
    tone: Tone,
    what: SharedString,
    detail: SharedString,
    verb: &'static str,
    act: Act,
    /// A second way to deal with it.
    also: Option<(&'static str, Act)>,
}

impl Home {
    /// Everything waiting for the person, most pressing first.
    fn steps(&self) -> Vec<Step> {
        let mut steps = Vec::new();
        for draft in &self.data.drafts {
            let (open, discard) = (draft.project.clone(), draft.project.clone());
            steps.push(Step {
                tone: Tone::Bad,
                what: format!("{} has unsaved work.", draft.project_name).into(),
                detail: ago(draft.saved_at, &self.clock).into(),
                verb: "Recover",
                act: Box::new(move |_, _, cx| cx.emit(HomeEvent::Open(open.clone()))),
                also: Some((
                    "Throw away",
                    Box::new(move |this, window, cx| this.confirm_discard(discard.clone(), window, cx)),
                )),
            });
        }
        for project in self.data.projects.iter().filter(|p| p.missing) {
            let (find, trash) = (project.id.clone(), project.id.clone());
            steps.push(Step {
                tone: Tone::Bad,
                what: format!("The file for {} is not where it was.", project.name).into(),
                detail: "".into(),
                verb: "Find it",
                act: Box::new(move |this, _, cx| this.find_file(find.clone(), cx)),
                also: Some(("Remove", Box::new(move |this, _, cx| this.trash(vec![trash.clone()], cx)))),
            });
        }
        let mut due: Vec<_> = self
            .data
            .tasks
            .iter()
            .filter(|t| matches!(When::of(t, self.clock.today), When::Overdue | When::Today | When::Tomorrow))
            .collect();
        due.sort_by_key(|t| (t.due, std::cmp::Reverse(t.priority)));
        for task in due {
            let when = When::of(task, self.clock.today);
            let name = self.data.project(&task.project).map_or("", |p| p.name.as_str());
            let words = task.due.map(|d| due_words(d, self.clock.today)).unwrap_or_default();
            let (show, done) = (task.project.clone(), task.clone());
            steps.push(Step {
                tone: match when {
                    When::Overdue => Tone::Bad,
                    When::Today => Tone::Warning,
                    _ => Tone::Neutral,
                },
                what: task.title.clone().into(),
                detail: format!("{name} \u{00b7} {words}").into(),
                verb: "Show",
                act: Box::new(move |this, window, cx| {
                    this.show_details(show.clone(), Tab::Tasks, window, cx)
                }),
                also: Some(("Done", Box::new(move |this, _, cx| this.tick(&done, cx)))),
            });
        }
        for copy in &self.data.copies {
            let name = |p: &std::path::Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let (path, original) = (copy.path.clone(), copy.project.clone());
            steps.push(Step {
                tone: Tone::Neutral,
                what: format!("{} is a copy of {}.", name(&copy.path), name(&copy.original)).into(),
                detail: "".into(),
                verb: "Make it separate",
                act: Box::new(move |_, _, cx| {
                    cx.emit(HomeEvent::Separate { path: path.clone(), original: original.clone() });
                }),
                also: None,
            });
        }
        steps
    }

    pub(super) fn render_overview(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let room = Self::room(window);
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

    fn render_next(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let steps = self.steps();
        let more = steps.len().saturating_sub(NEXT);
        let clear = steps.is_empty();
        let rows: Vec<_> = steps
            .into_iter()
            .take(NEXT)
            .enumerate()
            .map(|(i, step)| {
                let Step { tone, what, detail, verb, act, also } = step;
                div()
                    .id(("step", i))
                    .min_h(px(51.))
                    .px_4()
                    .py_2()
                    .flex()
                    .items_center()
                    .gap_3()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .child(mono((i + 1).to_string()).w(px(16.)).text_color(cx.theme().muted_foreground))
                    .child(dot(tone.colour(cx), 6.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_baseline()
                            .gap_3()
                            .child(div().min_w_0().truncate().child(what))
                            .child(quiet(detail, cx).min_w_0().truncate()),
                    )
                    .when_some(also, |el, (label, act)| {
                        el.child(
                            Button::new(("also", i))
                                .ghost()
                                .h(px(30.))
                                .px_2p5()
                                .accessibility_label(label)
                                .child(div().text_xs().child(label))
                                .on_click(cx.listener(move |this, _, window, cx| act(this, window, cx))),
                        )
                    })
                    .child(
                        go(("step-go", i), verb)
                            .on_click(cx.listener(move |this, _, window, cx| act(this, window, cx))),
                    )
            })
            .collect();
        let signal = Signal::of(cx);
        panel(cx)
            .child(
                div()
                    .h(px(37.))
                    .px_4()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(dot(if clear { signal.good } else { signal.spark }, 8.))
                    .child(eyebrow("Next up", cx).text_color(cx.theme().foreground)),
            )
            .children(rows)
            .when(clear, |el| {
                el.child(
                    div()
                        .h(px(51.))
                        .px_4()
                        .flex()
                        .items_center()
                        .gap_3()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .child(icon(Icon::Success).size(px(16.)).text_color(signal.good))
                        .child("Nothing is waiting for you.")
                        .child(quiet("No task is due, and every file is saved and in place.", cx)),
                )
            })
            .when(more > 0, |el| {
                el.child(
                    div()
                        .h(px(40.))
                        .px_4()
                        .flex()
                        .items_center()
                        .justify_between()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .child(quiet(format!("And {more} more."), cx))
                        .child(
                            Button::new("next-all")
                                .ghost()
                                .h(px(28.))
                                .accessibility_label("See all tasks")
                                .child(div().text_xs().child("See all tasks"))
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.show(Page::Tasks, window, cx)),
                                ),
                        ),
                )
            })
    }

    fn render_attention(&self, room: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (projects, today) = (&self.data.projects, self.clock.today);
        let issues: u32 = projects.iter().filter_map(|p| p.open_issues).sum();
        let with_issues = projects.iter().filter(|p| Need::Issues.of(p, today)).count();
        // A protected project's design stays between the person and its file.
        let unknown = projects.iter().filter(|p| p.open_issues.is_none()).count();
        let sealed = projects.iter().filter(|p| p.open_issues.is_none() && p.protected).count();
        let nothing_known = unknown > 0 && unknown == projects.len();
        let not_known = if sealed == unknown {
            format!("Not known for {}.", count(unknown, "protected project"))
        } else {
            format!("Not known yet for {}.", count(unknown, "project"))
        };
        let late_projects: Vec<&Arc<Project>> = projects.iter().filter(|p| overdue(p, today)).collect();
        let unsaved = self.data.drafts.len();
        let missing = projects.iter().filter(|p| p.missing).count();
        let latest = late_projects.iter().filter_map(|p| Some((p.due?, &p.name))).min();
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
                if late_projects.is_empty() { "None".into() } else { count(late_projects.len(), "project") },
                match latest {
                    Some((due, name)) => format!("{name}, {}.", due_words(due, today).to_lowercase()),
                    None => "Every project is on time.".into(),
                },
                if late_projects.is_empty() { Tone::Good } else { Tone::Warning },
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
                                        .when(bad, |el| el.text_color(tone.colour(cx)))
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
                    if bad {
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
                                .with_animation(
                                    "count",
                                    Animation::new(Duration::from_millis(700)).with_easing(arrive),
                                    move |el, t| {
                                        if t < 1. {
                                            div()
                                                .text_size(px(24.))
                                                .line_height(px(32.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(grouped((value as f32 * t).round() as usize))
                                        } else {
                                            el
                                        }
                                    },
                                ),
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
