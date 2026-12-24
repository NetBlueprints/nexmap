//! Search over everything: projects, devices, addresses, serials, notes and tasks.

use std::{ops::Range, time::Duration};

use gpui_kit::{
    base::FocusTrapElement as _,
    component::{
        ActiveTheme as _,
        input::{Input, InputEvent, InputState},
        spinner::Spinner,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::{Icon, Scene};
use nexmap_library::{MatchKind, SearchHit};
use nexmap_model::Id;

use super::{
    Choose, Next, Previous,
    data::Filter,
    drawer::Tab,
    pieces::{arrive, dot, keys, mono, nothing, quiet, status_tone},
    view::{Home, HomeEvent, Page},
};
use crate::{assets::icon, store::Store, theme::MONO, ui::eyebrow};

/// Typing pauses this long before a search starts.
const PAUSE: Duration = Duration::from_millis(70);
const HITS: usize = 60;

#[derive(Clone)]
enum Choice {
    Page(Page, Icon, &'static str, &'static str),
    New,
    OpenFile,
    Project(Id),
    Hit(SearchHit),
}

enum Found {
    /// Nothing typed: places to go and recent projects.
    Start,
    Hits,
    Failed(SharedString),
}

pub struct Palette {
    home: WeakEntity<Home>,
    pub before: Option<FocusHandle>,
    input: Entity<InputState>,
    choices: Vec<Choice>,
    found: Found,
    at: usize,
    searching: bool,
    search: Task<()>,
    /// What the results on screen are for.
    words: Vec<String>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    _events: Subscription,
}

impl Palette {
    pub fn new(
        home: WeakEntity<Home>,
        before: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search names, devices, addresses, serials and tasks")
        });
        let events = cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.look(cx);
            }
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        let mut this = Self {
            home,
            before,
            input,
            choices: Vec::new(),
            found: Found::Start,
            at: 0,
            searching: false,
            search: Task::ready(()),
            words: Vec::new(),
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            _events: events,
        };
        this.choices = Self::places();
        // The library screen is busy opening this, so recent projects come a moment later.
        cx.spawn(async move |this, cx| {
            let _ = this.update(cx, |this, cx| {
                if matches!(this.found, Found::Start) {
                    this.suggest(cx);
                }
            });
        })
        .detach();
        this
    }

    fn places() -> Vec<Choice> {
        vec![
            Choice::Page(Page::Overview, Icon::Dashboard, "Overview", "secondary-1"),
            Choice::Page(Page::Projects, Icon::Topology, "All projects", "secondary-2"),
            Choice::Page(Page::Tasks, Icon::Tasks, "Tasks", "secondary-3"),
            Choice::New,
            Choice::OpenFile,
        ]
    }

    /// What to offer before anything is typed.
    fn suggest(&mut self, cx: &mut Context<Self>) {
        self.found = Found::Start;
        self.choices = Self::places();
        if let Some(home) = self.home.upgrade() {
            let mut recent = home.read(cx).data.projects.clone();
            recent.sort_by_key(|p| std::cmp::Reverse(p.opened_at.unwrap_or(p.added_at)));
            self.choices.splice(0..0, recent.iter().take(5).map(|p| Choice::Project(p.id.clone())));
        }
        self.at = 0;
        cx.notify();
    }

    /// Shows these results as if they had been searched for.
    #[cfg(feature = "frames")]
    pub fn pretend(
        &mut self,
        words: &str,
        hits: Vec<SearchHit>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.input.update(cx, |input, cx| input.set_value(words.to_owned(), window, cx));
        self.words = words.split_whitespace().map(str::to_lowercase).collect();
        self.choices = grouped(hits).into_iter().map(Choice::Hit).collect();
        self.found = Found::Hits;
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value().trim().to_owned();
        if text.is_empty() {
            self.search = Task::ready(());
            self.searching = false;
            self.words.clear();
            return self.suggest(cx);
        }
        let Some(store) = Store::global(cx) else {
            self.found = Found::Failed("The project library is not open.".into());
            return cx.notify();
        };
        self.searching = true;
        cx.notify();
        // Replacing the task drops the search before it, so only the newest is shown.
        self.search = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            let sought = text.clone();
            let read = store.read_with(cx, |store, cx| store.read(cx, move |l| l.search(&sought, HITS)));
            let read = read.await;
            let _ = this.update(cx, |this, cx| {
                this.searching = false;
                this.words = text.split_whitespace().map(str::to_lowercase).collect();
                this.at = 0;
                match read {
                    Ok(hits) => {
                        this.found = Found::Hits;
                        this.choices = grouped(hits).into_iter().map(Choice::Hit).collect();
                    }
                    Err(error) => {
                        this.found = Found::Failed(error.to_string().into());
                        this.choices.clear();
                    }
                }
                this.scroll.scroll_to_item(0);
                cx.notify();
            });
        });
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let n = self.choices.len() as isize;
        if n > 0 {
            self.at = (self.at as isize + by).rem_euclid(n) as usize;
            self.scroll.scroll_to_item(self.line(self.at));
            cx.notify();
        }
    }

    /// Where a choice is in the list, counting the headings above it.
    fn line(&self, at: usize) -> usize {
        let mut headings = 0;
        for i in 0..=at.min(self.choices.len().saturating_sub(1)) {
            if self.heading(i).is_some() {
                headings += 1;
            }
        }
        at + headings
    }

    /// The heading above a choice, if it starts a group.
    fn heading(&self, i: usize) -> Option<&'static str> {
        let group = |choice: &Choice| match choice {
            Choice::Project(_) => "Recent projects",
            Choice::Page(..) => "Go to",
            Choice::New | Choice::OpenFile => "Start",
            Choice::Hit(hit) => match hit.kind {
                MatchKind::Project => "Projects",
                MatchKind::Notes => "Notes",
                MatchKind::Tag => "Tags",
                MatchKind::Task => "Tasks",
                MatchKind::Device => "Devices",
                MatchKind::Rack => "Racks",
                MatchKind::Subnet => "Subnets",
            },
        };
        let own = group(self.choices.get(i)?);
        let above = i.checked_sub(1).and_then(|i| self.choices.get(i)).map(group);
        (above != Some(own)).then_some(own)
    }

    fn choose(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(choice) = self.choices.get(at).cloned() else { return };
        let home = self.home.clone();
        // The library screen closes this, so it has to wait until this is let go.
        window.defer(cx, move |window, cx| {
            let _ = home.update(cx, |home, cx| {
                home.close_palette(window, cx);
                match choice {
                    Choice::Page(page, ..) => home.show(page, window, cx),
                    Choice::New => cx.emit(HomeEvent::New),
                    Choice::OpenFile => cx.emit(HomeEvent::OpenFile),
                    Choice::Project(id) => home.open(&id, cx),
                    Choice::Hit(hit) => home.follow(hit, window, cx),
                }
            });
        });
    }

    fn render_choice(&self, i: usize, choice: &Choice, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let here = self.at == i;
        let row = |glyph: Icon, words: String| {
            div()
                .id(("choice", i))
                .debug_selector(move || format!("choice-{i}"))
                .role(gpui_kit::Role::ListBoxOption)
                .aria_label(words)
                .aria_selected(here)
                .when(here, |el| el.bg(cx.theme().foreground.opacity(0.07)).aria_active_descendant())
                .px_4()
                .flex()
                .items_center()
                .gap_3()
                .child(icon(glyph).size(px(16.)).text_color(if here { cx.theme().foreground } else { muted }))
                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                    if *over && this.at != i {
                        this.at = i;
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |this, _, window, cx| this.choose(i, window, cx)))
        };
        match choice {
            Choice::Page(_, glyph, label, stroke) => row(*glyph, (*label).into())
                .h(px(36.))
                .child(div().flex_1().font_weight(FontWeight::MEDIUM).child(*label))
                .child(keys(stroke, cx))
                .into_any_element(),
            Choice::New => row(Icon::NewFile, "New project".into())
                .h(px(36.))
                .child(div().flex_1().font_weight(FontWeight::MEDIUM).child("New project"))
                .child(keys("secondary-n", cx))
                .into_any_element(),
            Choice::OpenFile => row(Icon::FolderOpen, "Open a file".into())
                .h(px(36.))
                .child(div().flex_1().font_weight(FontWeight::MEDIUM).child("Open a file"))
                .child(keys("secondary-o", cx))
                .into_any_element(),
            Choice::Project(id) => {
                let project = self.home.upgrade().and_then(|h| h.read(cx).data.project(id).cloned());
                let Some(project) = project else { return div().into_any_element() };
                row(Icon::Topology, project.name.clone())
                    .h(px(36.))
                    .child(
                        div().flex_1().truncate().font_weight(FontWeight::MEDIUM).child(project.name.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(dot(status_tone(project.status).colour(cx), 6.))
                            .child(quiet(project.status.label(), cx)),
                    )
                    .into_any_element()
            }
            Choice::Hit(hit) => {
                let glyph = match hit.kind {
                    MatchKind::Project => Icon::Topology,
                    MatchKind::Notes => Icon::Note,
                    MatchKind::Tag => Icon::Tag,
                    MatchKind::Task => Icon::Tasks,
                    MatchKind::Device => Icon::Switch,
                    MatchKind::Rack => Icon::Rack,
                    MatchKind::Subnet => Icon::Address,
                };
                let whole = hit.kind == MatchKind::Project;
                let title = if hit.title.is_empty() { hit.project_name.clone() } else { hit.title.clone() };
                row(glyph, format!("{title}, {}", hit.project_name))
                    .min_h(px(44.))
                    .py_1p5()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div().truncate().font_weight(FontWeight::MEDIUM).child(self.lit(title, cx)),
                            )
                            .when_some(hit.detail.clone(), |el, detail| {
                                el.child(
                                    div()
                                        .truncate()
                                        .font_family(MONO)
                                        .text_xs()
                                        .text_color(muted)
                                        .child(self.lit(detail, cx)),
                                )
                            }),
                    )
                    .when(!whole, |el| {
                        el.child(quiet(hit.project_name.clone(), cx).max_w(px(170.)).flex_none().truncate())
                    })
                    .into_any_element()
            }
        }
    }

    /// Text with the part that was searched for picked out.
    fn lit(&self, text: String, cx: &App) -> StyledText {
        let mark = HighlightStyle {
            background_color: Some(crate::theme::Signal::of(cx).spark.opacity(0.2)),
            color: Some(cx.theme().foreground),
            ..Default::default()
        };
        let ranges = matches(&text, &self.words);
        StyledText::new(text).with_highlights(ranges.into_iter().map(|r| (r, mark)))
    }
}

/// Puts hits of one kind together, kinds in the order of their best hit.
fn grouped(hits: Vec<SearchHit>) -> Vec<SearchHit> {
    let mut kinds: Vec<MatchKind> = Vec::new();
    for hit in &hits {
        if !kinds.contains(&hit.kind) {
            kinds.push(hit.kind);
        }
    }
    let mut hits = hits;
    hits.sort_by_key(|h| kinds.iter().position(|k| *k == h.kind));
    hits
}

/// Where the words occur, in order and never overlapping.
fn matches(text: &str, words: &[String]) -> Vec<Range<usize>> {
    let lower = text.to_lowercase();
    // Lower case can change a letter's length. Then nothing is picked out, rather than
    // the wrong thing.
    if lower.len() != text.len() {
        return Vec::new();
    }
    let mut found: Vec<Range<usize>> =
        words.iter().filter_map(|w| lower.find(w.as_str()).map(|at| at..at + w.len())).collect();
    found.retain(|r| text.is_char_boundary(r.start) && text.is_char_boundary(r.end));
    found.sort_by_key(|r| (r.start, std::cmp::Reverse(r.end)));
    let mut end = 0;
    found.retain(|r| {
        let clear = r.start >= end;
        if clear {
            end = r.end;
        }
        clear
    });
    found
}

impl Home {
    /// Goes to what a search found.
    fn follow(&mut self, hit: SearchHit, window: &mut Window, cx: &mut Context<Self>) {
        match (hit.kind, hit.object) {
            (MatchKind::Device | MatchKind::Rack | MatchKind::Subnet, Some(object)) => {
                cx.emit(HomeEvent::OpenAt { project: hit.project, object });
            }
            (MatchKind::Tag, Some(tag)) => {
                self.narrow(
                    |f| *f = Filter { tag: Some(tag), sort: f.sort, ..Default::default() },
                    window,
                    cx,
                );
            }
            (MatchKind::Task, _) => self.show_details(hit.project, Tab::Tasks, window, cx),
            (MatchKind::Notes, _) => self.show_details(hit.project, Tab::About, window, cx),
            _ => self.open(&hit.project, cx),
        }
    }
}

impl Render for Palette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let room = f32::from(window.viewport_size().height) * 0.86 - 110.;
        let mut rows = Vec::new();
        for (i, choice) in self.choices.iter().enumerate() {
            if let Some(heading) = self.heading(i) {
                rows.push(
                    div()
                        .h(px(32.))
                        .px_4()
                        .pb_1p5()
                        .flex()
                        .items_end()
                        .when(i > 0, |el| el.mt_1())
                        .child(eyebrow(heading, cx))
                        .into_any_element(),
                );
            }
            rows.push(self.render_choice(i, choice, cx));
        }
        let sealed =
            self.home.upgrade().map_or(0, |h| h.read(cx).data.projects.iter().filter(|p| p.locked).count());
        let body = match &self.found {
            Found::Failed(reason) => {
                nothing(Scene::PathBlocked, "The search did not work", reason.clone(), cx).into_any_element()
            }
            Found::Hits if rows.is_empty() => nothing(
                Scene::NoMatches,
                "Nothing found",
                "Try the start of a name, an address or a serial number.",
                cx,
            )
            .into_any_element(),
            _ => div()
                .id("choices")
                .role(gpui_kit::Role::ListBox)
                .aria_label("Results")
                .max_h(px(room.min(440.)))
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .pb_2()
                .children(rows)
                .into_any_element(),
        };
        let hint = |stroke: &'static str, words: &'static str| {
            div().flex().items_center().gap_1p5().child(keys(stroke, cx)).child(quiet(words, cx))
        };
        let card = div()
            .id("palette-card")
            .debug_selector(|| "palette".into())
            .role(gpui_kit::Role::Dialog)
            .aria_label("Search")
            .occlude()
            .w(px(620.))
            .max_w(relative(0.92))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
            .shadow_xl()
            .child(
                div()
                    .h(px(49.))
                    .flex_none()
                    .px_4()
                    .flex()
                    .items_center()
                    .gap_1()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(icon(Icon::Search).size(px(16.)).text_color(cx.theme().muted_foreground))
                    .child(
                        Input::new(&self.input)
                            .appearance(false)
                            .cleanable(true)
                            .aria_label("Search everything"),
                    )
                    .when(self.searching, |el| {
                        el.child(div().text_color(cx.theme().muted_foreground).child(Spinner::new()))
                    }),
            )
            .child(body)
            .child(
                div()
                    .h(px(36.))
                    .flex_none()
                    .px_4()
                    .flex()
                    .items_center()
                    .gap_4()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .child(hint("down", "move"))
                    .child(hint("enter", "open"))
                    .child(hint("escape", "close"))
                    .child(div().flex_1())
                    .when(sealed > 0, |el| {
                        el.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .text_color(cx.theme().muted_foreground)
                                .child(icon(Icon::Lock).size(px(12.)))
                                .child(
                                    mono(format!("{sealed} protected, searched by name only"))
                                        .text_size(px(10.5)),
                                ),
                        )
                    }),
            )
            .with_animation(
                "palette-arrives",
                Animation::new(Duration::from_millis(260)).with_easing(arrive),
                |el, t| el.opacity(t).mt(px(-8. * (1. - t))),
            );
        let home = self.home.clone();
        div()
            .track_focus(&self.focus)
            .key_context("HomePalette")
            .on_action(cx.listener(|this, _: &Previous, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &Next, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &Choose, window, cx| this.choose(this.at, window, cx)))
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .flex_col()
            .items_center()
            .pt(relative(0.11))
            .bg(cx.theme().overlay)
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                let home = home.clone();
                window.defer(cx, move |window, cx| {
                    let _ = home.update(cx, |home, cx| home.close_palette(window, cx));
                });
            })
            .child(card)
            .focus_trap("palette", &self.focus)
    }
}

#[cfg(test)]
mod tests {
    use super::{Range, matches};

    #[test]
    fn what_was_searched_for_is_picked_out_once() {
        let words = |w: &[&str]| w.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
        assert_eq!(matches("Core switch 10.0.4.1", &words(&["core", "10.0"])), [0..4, 12..16]);
        assert_eq!(matches("Switch", &words(&["switch", "swi"])).first(), Some(&(0..6)));
        assert_eq!(matches("Caf\u{e9} \u{130}", &words(&["caf"])), Vec::<Range<usize>>::new());
        assert!(matches("Router", &words(&["ap"])).is_empty());
    }
}
