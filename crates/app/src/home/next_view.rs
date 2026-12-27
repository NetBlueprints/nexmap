//! How the lines of what next are drawn, and what they do.

use gpui_kit::{
    component::{
        ActiveTheme as _,
        button::{Button, ButtonVariants as _},
        menu::ContextMenuExt as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_library::{Milestone, Status};

use super::{Act, Line, Step, Tick};
use crate::{
    assets::icon,
    audio::{self, Sound},
    home::{
        change::{Outcome, Said},
        data::Need,
        menu,
        pieces::{go, quiet, tick},
        view::{Home, HomeEvent},
    },
    motion::{Beat, MotionExt as _, clear},
};

/// Where the lines stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Overview,
    /// In the details of one project, which has less room.
    Details,
}

fn glyph(line: &Line) -> Icon {
    match (&line.act, line.step) {
        (Act::Find | Act::ShowMissing, _) => Icon::File,
        (_, Step::AtRisk) => Icon::Save,
        (Act::Separate(_), _) => Icon::Duplicate,
        (_, Step::Design) => Icon::History,
        (_, Step::Left) => Icon::Topology,
        (Act::MarkLive | Act::Date, _) | (_, Step::Now) => Icon::History,
        _ => Icon::Validate,
    }
}

/// The lines, each with the way to do it and the way to put it away. Only the first calls
/// out, so that there is one place to begin.
pub fn lines(lines: &[Line], place: Place, home: &WeakEntity<Home>, cx: &App) -> Vec<AnyElement> {
    lines.iter().enumerate().map(|(i, line)| draw(i, line, place, home, cx)).collect()
}

fn draw(i: usize, line: &Line, place: Place, home: &WeakEntity<Home>, cx: &App) -> AnyElement {
    let is_wide = place == Place::Overview;
    let (muted, border) = (cx.theme().muted_foreground, cx.theme().border);
    // Everything goes to the library screen, once whoever drew this has been let go.
    let act = |line: &Line, act: fn(&mut Home, &Line, &mut Window, &mut Context<Home>)| {
        let (line, home) = (line.clone(), home.clone());
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            cx.stop_propagation();
            let (line, home) = (line.clone(), home.clone());
            window.defer(cx, move |window, cx| {
                let _ = home.update(cx, |home, cx| act(home, &line, window, cx));
            });
        }
    };
    let front = match &line.tick {
        Some(_) => tick(format!("next-tick-{i}").into(), &line.what, false, cx)
            .on_click(act(line, Home::tick_line))
            .into_any_element(),
        None => div()
            .flex_none()
            .size(px(18.))
            .flex()
            .items_center()
            .justify_center()
            .child(icon(glyph(line)).size(px(15.)).text_color(muted))
            .into_any_element(),
    };
    let named = |verb: &str| format!("{verb}: {}", line.what);
    let later = Button::new(("next-later", i))
        .ghost()
        .h(px(30.))
        .px_2p5()
        .accessibility_label(named("Not now"))
        .tooltip("Put it away until tomorrow, or until something about it changes")
        .child(div().text_xs().text_color(muted).child("Not now"))
        .on_click(act(line, Home::put_away));
    let begin = if i == 0 && is_wide {
        go(("next-go", i), line.verb)
    } else {
        Button::new(("next-go", i))
            .outline()
            .h(px(30.))
            .px_2p5()
            .child(div().text_xs().font_weight(FontWeight::MEDIUM).child(line.verb))
    };
    // As wide as each other where they can be, so that the eye runs straight down.
    let begin = begin.when(is_wide, |el| el.min_w(px(92.)));
    let begin = begin.accessibility_label(named(line.verb)).on_click(act(line, Home::do_line));
    let (project, menu_home) = (line.project.clone(), home.clone());
    // The words come with their line, so one that only moves up is there at once.
    let words = div()
        .id("words")
        .role(gpui_kit::Role::ListItem)
        .aria_label(format!("{} {}", line.what, line.why))
        .child(
            div()
                .line_clamp(2)
                .when(i == 0 && is_wide, |el| el.font_weight(FontWeight::MEDIUM))
                .child(line.what.clone()),
        )
        .child(quiet(line.why.clone(), cx).mt_0p5().line_clamp(2))
        .context_menu(move |menu, window, cx| {
            menu::projects(menu, vec![project.clone()], &menu_home, window, cx)
        });
    let words = div().flex_1().min_w_0().child(words).comes(
        SharedString::from(format!("next {}", line.key)),
        Beat::Open,
        |el, way| clear(el, way.clear),
    );
    // The row has no id: the buttons go by their place, and so the keyboard stays where it is
    // while the lines move up under it.
    div()
        .debug_selector(move || format!("next-{i}"))
        .min_h(px(56.))
        .py_2()
        .when(is_wide, |el| el.px_4())
        .flex()
        .items_center()
        .gap_3()
        .when(is_wide || i > 0, |el| el.border_t_1().border_color(border))
        .child(front)
        .child(words)
        .child(div().flex_none().flex().items_center().gap_1().child(later).child(begin))
        .into_any_element()
}

impl Home {
    /// Does what a line says, or goes where it can be done.
    pub(in crate::home) fn do_line(&mut self, line: &Line, window: &mut Window, cx: &mut Context<Self>) {
        let project = line.project.clone();
        match &line.act {
            Act::Open => self.open(&project, cx),
            Act::OpenAt(object) => cx.emit(HomeEvent::OpenAt { project, object: object.clone() }),
            Act::Find => self.find_file(project, cx),
            Act::ShowMissing => self.show_need(Need::Missing, window, cx),
            Act::Details(tab) => self.show_details(project, *tab, window, cx),
            Act::Date => {
                let Some(now) = self.data.project(&project).map(|p| p.due) else { return };
                self.ask_date("When is it due?", now, window, cx, move |home, date, cx| {
                    home.set_due(project.clone(), date, cx);
                });
            }
            Act::MoveMilestone(milestone) => {
                let before = milestone.clone();
                self.ask_date("When will it be?", before.due, window, cx, move |home, due, cx| {
                    home.change_milestone(before.clone(), Milestone { due, ..before.clone() }, cx);
                });
            }
            Act::MarkLive => self.set_status(vec![project], Status::Live, cx),
            Act::Separate(path) => {
                cx.emit(HomeEvent::Separate { path: path.clone(), original: project });
            }
        }
    }

    fn tick_line(&mut self, line: &Line, window: &mut Window, cx: &mut Context<Self>) {
        match &line.tick {
            Some(Tick::Task(task)) => self.tick(task, cx),
            Some(Tick::Milestone(milestone)) => {
                audio::play(Sound::Success, cx);
                let after = Milestone { done_at: Some(self.clock.now), ..milestone.clone() };
                self.reach_milestone(milestone.clone(), after, cx);
            }
            None => return,
        }
        self.keep_focus(window, cx);
    }

    /// Puts a line away until tomorrow.
    pub(in crate::home) fn put_away(&mut self, line: &Line, window: &mut Window, cx: &mut Context<Self>) {
        let (day, id, mark) = (self.clock.today, line.key.clone(), line.mark.clone());
        let shown = (id.clone(), mark.clone());
        self.change(
            Said::new("Put away until tomorrow", line.what.clone()),
            move |data| drop(data.away.insert(shown.0, shown.1)),
            move |l| {
                l.set_away(day, &[(id.clone(), Some(mark.clone()))])?;
                let id = id.clone();
                Ok(Outcome::undone_by(move |l| l.set_away(day, &[(id, None)])))
            },
            cx,
        );
        self.keep_focus(window, cx);
    }

    /// Brings back what was put away today.
    pub(in crate::home) fn bring_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let day = self.clock.today;
        let all: Vec<(String, String)> = self
            .data
            .next
            .away
            .iter()
            .filter_map(|key| Some((key.clone(), self.data.away.get(key)?.clone())))
            .collect();
        self.change(
            Said::new("Back on the list", ""),
            |_| {},
            move |l| {
                let gone: Vec<_> = all.iter().map(|(key, _)| (key.clone(), None)).collect();
                let again: Vec<_> = all.iter().map(|(key, mark)| (key.clone(), Some(mark.clone()))).collect();
                l.set_away(day, &gone)?;
                Ok(Outcome::undone_by(move |l| l.set_away(day, &again)))
            },
            cx,
        );
        self.keep_focus(window, cx);
    }

    /// The buttons keep their places while the lines move up under them, so the keyboard is
    /// on the next line. After the last there is none, and the page has it.
    fn keep_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.data.next.lines.is_empty() && self.drawer.is_none() {
            self.list.focus(window, cx);
        }
    }

    /// Ticks a milestone, and says so.
    fn reach_milestone(&mut self, before: Milestone, after: Milestone, cx: &mut Context<Self>) {
        let gone = before.id.clone();
        self.change(
            Said::new("Reached", before.title.clone()),
            move |data| data.milestones.retain(|m| m.id != gone),
            move |l| {
                l.update_milestone(&after)?;
                let before = before.clone();
                Ok(Outcome::undone_by(move |l| l.update_milestone(&before)))
            },
            cx,
        );
    }

    fn change_milestone(&mut self, before: Milestone, after: Milestone, cx: &mut Context<Self>) {
        self.quietly(
            "Milestone changed",
            move |l| l.update_milestone(&after),
            move |l| l.update_milestone(&before),
            cx,
        );
    }
}
