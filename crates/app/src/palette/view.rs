//! The palette on screen: a field, and what answers it.

use std::{ops::Range, time::Duration};

use gpui_kit::{
    base::FocusTrapElement as _,
    component::{
        ActiveTheme as _,
        input::{Input, InputEvent, InputState},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::{Icon, Scene};
use nexmap_library::{MatchKind, SearchHit};

use super::{
    Choose, Dismiss, Next, PageDown, PageUp, Previous,
    commands::Scope,
    index::{Around, Choice, Entry, Group, Index, Recent},
};
use crate::{
    assets::icon,
    home::pieces::{KitScale, dot, mono, nothing, quiet, status_tone},
    motion::{self, MotionExt as _, dims},
    settings::{self, keymap},
    store::Store,
    theme::MONO,
    ui::{self, eyebrow},
};

/// Typing pauses this long before the library is searched.
const PAUSE: Duration = Duration::from_millis(70);
/// Hits asked of the library: all it is likely to have on its own screen, and a
/// few of them beside an open design.
const HITS: usize = 60;
const FEW_HITS: usize = 8;

pub enum PaletteEvent {
    Chosen(Choice),
    Closed,
}

pub struct Palette {
    input: Entity<InputState>,
    index: Index,
    entries: Vec<Entry>,
    /// How many answers each group had in all.
    totals: Vec<(Group, usize)>,
    /// What the library found, kept while the next search is under way.
    hits: Vec<Entry>,
    /// Why the library could not be searched.
    failed: Option<SharedString>,
    at: usize,
    searching: bool,
    search: Task<()>,
    /// What the results on screen are for.
    words: Vec<String>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    _events: Subscription,
}

impl EventEmitter<PaletteEvent> for Palette {}

impl Focusable for Palette {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Palette {
    pub fn new(around: Around, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let words = match around.scope {
            Scope::Home | Scope::Everywhere => "Search projects, devices, addresses, serials and tasks",
            _ => "Type what you want to do, or a name or address",
        };
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(words));
        let events = cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.look(cx);
            }
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        // Asked here, so that no screen that opens it can forget to.
        let lifelines = settings::with(cx, |s| s.services);
        let index = Index::new(Around { lifelines, ..around });
        let mut this = Self {
            input,
            entries: index.start(),
            index,
            totals: Vec::new(),
            hits: Vec::new(),
            failed: None,
            at: 0,
            searching: false,
            search: Task::ready(()),
            words: Vec::new(),
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            _events: events,
        };
        if this.index.around().projects.is_empty() {
            this.read_projects(cx);
        }
        this
    }

    /// Fetches the projects there are to open.
    fn read_projects(&mut self, cx: &mut Context<Self>) {
        let Some(store) = Store::global(cx) else { return };
        let read = store.read(cx).read(cx, |library| library.projects(&Default::default()));
        cx.spawn(async move |this, cx| {
            // Without them there is still everything else.
            let Ok(projects) = read.await else { return };
            let _ = this.update(cx, |this, cx| {
                let sealed = projects.iter().filter(|p| p.locked).count();
                this.index.set_projects(Recent::list(&projects), sealed);
                this.answer(cx);
            });
        })
        .detach();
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
        self.hits = grouped(hits);
        self.answer(cx);
    }

    fn typed(&self, cx: &App) -> String {
        self.input.read(cx).value().trim().to_owned()
    }

    /// Answers what is typed from what is known already.
    fn answer(&mut self, cx: &mut Context<Self>) {
        let text = self.typed(cx);
        self.words = text.split_whitespace().map(str::to_lowercase).collect();
        let had = self.entries.len();
        if text.is_empty() {
            (self.entries, self.totals) = (self.index.start(), Vec::new());
        } else {
            (self.entries, self.totals) = self.index.find(&text);
            // The library knows every project by name too, so those are not said twice.
            let known = |e: &Entry| match &e.choice {
                Choice::Hit(hit) if hit.kind == MatchKind::Project => self
                    .entries
                    .iter()
                    .any(|other| matches!(&other.choice, Choice::Project(id) if *id == hit.project)),
                Choice::Hit(hit) => Some(&hit.project) == self.index.around().current.as_ref(),
                _ => false,
            };
            let hits: Vec<Entry> = self.hits.iter().filter(|e| !known(e)).cloned().collect();
            self.entries.extend(hits);
        }
        if self.entries.len() != had {
            self.at = self.at.min(self.entries.len().saturating_sub(1));
        }
        cx.notify();
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        let text = self.typed(cx);
        self.at = 0;
        self.scroll.scroll_to_item(0);
        self.failed = None;
        if text.is_empty() {
            self.search = Task::ready(());
            self.searching = false;
            self.hits.clear();
            return self.answer(cx);
        }
        self.answer(cx);
        let Some(store) = Store::global(cx) else { return };
        self.searching = true;
        let most = if self.index.around().document.is_some() { FEW_HITS } else { HITS };
        // Replacing the task drops the search before it, so only the newest is shown.
        self.search = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            let read = store.read_with(cx, |store, cx| store.read(cx, move |l| l.search(&text, most)));
            let read = read.await;
            let _ = this.update(cx, |this, cx| {
                this.searching = false;
                match read {
                    Ok(hits) => this.hits = grouped(hits),
                    Err(error) => {
                        this.hits.clear();
                        this.failed = Some(error.to_string().into());
                    }
                }
                this.answer(cx);
            });
        });
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let n = self.entries.len() as isize;
        if n > 0 {
            self.go(((self.at as isize + by).rem_euclid(n)) as usize, cx);
        }
    }

    fn leap(&mut self, by: isize, cx: &mut Context<Self>) {
        let last = self.entries.len().saturating_sub(1);
        self.go(self.at.saturating_add_signed(by).min(last), cx);
    }

    fn go(&mut self, to: usize, cx: &mut Context<Self>) {
        self.at = to;
        self.scroll.scroll_to_item(if to == 0 { 0 } else { self.line(to) });
        cx.notify();
    }

    /// Where a choice is in the list, counting the headings above it.
    fn line(&self, at: usize) -> usize {
        at + (0..=at).filter(|i| self.starts_group(*i)).count()
    }

    fn starts_group(&self, i: usize) -> bool {
        let group = |i: usize| self.entries.get(i).map(|e| e.group);
        group(i).is_some() && i.checked_sub(1).and_then(group) != group(i)
    }

    /// The heading above a choice, if it starts a group.
    fn heading(&self, i: usize) -> Option<SharedString> {
        let entry = self.entries.get(i).filter(|_| self.starts_group(i))?;
        let label = match &entry.choice {
            Choice::Hit(hit) => match hit.kind {
                MatchKind::Project => "Projects",
                MatchKind::Notes => "Notes",
                MatchKind::Tag => "Tags",
                MatchKind::Task => "Tasks",
                MatchKind::Device if self.index.around().document.is_some() => "In other projects",
                MatchKind::Device => "Devices",
                MatchKind::Rack => "Racks",
                MatchKind::Subnet => "Subnets",
                MatchKind::Service => "Services",
                MatchKind::Person => "People",
            },
            _ => entry.group.label(),
        };
        let shown = self.entries.iter().filter(|e| e.group == entry.group).count();
        let total = self.totals.iter().find(|(g, _)| *g == entry.group).map_or(0, |(_, n)| *n);
        if total > shown { Some(format!("{label} · {shown} of {total}").into()) } else { Some(label.into()) }
    }

    fn choose(&mut self, at: usize, cx: &mut Context<Self>) {
        if let Some(entry) = self.entries.get(at) {
            cx.emit(PaletteEvent::Chosen(entry.choice.clone()));
        }
    }

    fn render_entry(&self, i: usize, entry: &Entry, cx: &mut Context<Self>) -> AnyElement {
        let (ink, muted) = (cx.theme().foreground, cx.theme().muted_foreground);
        let here = self.at == i;
        let (hit, rule) = match &entry.choice {
            Choice::Hit(hit) => (Some(hit), false),
            Choice::Rule(_) => (None, true),
            _ => (None, false),
        };
        let tall = rule || hit.is_some_and(|h| h.detail.is_some());
        let shortcut = match &entry.choice {
            Choice::Command(command) => keymap::keys_for(&*(command.action)(), cx).into_iter().next(),
            _ => None,
        };
        // Beside the title there is room for one thing: where it is, or what it is.
        let aside: Option<SharedString> = match (hit, rule) {
            (Some(hit), _) if hit.kind != MatchKind::Project => Some(hit.project_name.clone().into()),
            (None, false) => Some(entry.detail.clone()).filter(|d| !d.is_empty()),
            _ => None,
        };
        let figures = matches!(entry.choice, Choice::Device(_));
        div()
            .id(("choice", i))
            .debug_selector(move || format!("choice-{i}"))
            .role(gpui_kit::Role::ListBoxOption)
            .aria_label(match &aside {
                Some(aside) => format!("{}, {aside}", entry.title),
                None => entry.title.to_string(),
            })
            .aria_selected(here)
            .when(here, |el| el.bg(ink.opacity(0.07)).aria_active_descendant())
            .px_4()
            .flex()
            .items_center()
            .gap_3()
            .map(|el| if tall { el.min_h(px(46.)).py_1p5() } else { el.h(crate::settings::row(36., cx)) })
            .child(icon(entry.icon).size(px(16.)).text_color(if here { ink } else { muted }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(self.lit(entry.title.clone(), cx)),
                    )
                    .when(tall, |el| {
                        el.child(
                            div()
                                .truncate()
                                .when(!rule, |el| el.font_family(MONO))
                                .text_xs()
                                .text_color(muted)
                                .child(self.lit(entry.detail.clone(), cx)),
                        )
                    }),
            )
            .when_some(aside, |el, aside| {
                el.child(
                    div()
                        .flex_none()
                        .max_w(px(200.))
                        .truncate()
                        .text_xs()
                        .text_color(muted)
                        .when(figures, |el| el.font_family(MONO))
                        .child(self.lit(aside, cx)),
                )
            })
            .when_some(entry.status, |el, status| {
                el.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_1p5()
                        .child(dot(status_tone(status).colour(cx), 6.))
                        .child(quiet(status.label(), cx)),
                )
            })
            .when_some(shortcut, |el, shortcut| el.child(ui::key_cap(&shortcut, cx)))
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                if *over && this.at != i {
                    this.at = i;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| this.choose(i, cx)))
            .into_any_element()
    }

    /// Text with the part that was searched for picked out.
    fn lit(&self, text: SharedString, cx: &App) -> StyledText {
        let mark = HighlightStyle {
            background_color: Some(crate::theme::Signal::of(cx).spark.opacity(0.2)),
            color: Some(cx.theme().foreground),
            ..Default::default()
        };
        let ranges = matches(&text, &self.words);
        StyledText::new(text).with_highlights(ranges.into_iter().map(|r| (r, mark)))
    }
}

/// What the library found, with one kind together and kinds in the order of their
/// best hit.
fn grouped(hits: Vec<SearchHit>) -> Vec<Entry> {
    let mut kinds: Vec<MatchKind> = Vec::new();
    for hit in &hits {
        if !kinds.contains(&hit.kind) {
            kinds.push(hit.kind);
        }
    }
    let mut hits = hits;
    let place = |hit: &SearchHit| kinds.iter().position(|k| *k == hit.kind).unwrap_or_default();
    hits.sort_by_key(place);
    hits.into_iter()
        .map(|hit| {
            let group = Group::Library(place(&hit) as u8);
            let glyph = match hit.kind {
                MatchKind::Project => Icon::Topology,
                MatchKind::Notes => Icon::Note,
                MatchKind::Tag => Icon::Tag,
                MatchKind::Task => Icon::Tasks,
                MatchKind::Device => Icon::Switch,
                MatchKind::Rack => Icon::Rack,
                MatchKind::Subnet => Icon::Address,
                MatchKind::Service => Icon::Isometric,
                MatchKind::Person => Icon::People,
            };
            let title = if hit.title.is_empty() { hit.project_name.clone() } else { hit.title.clone() };
            let detail = hit.detail.clone().unwrap_or_default();
            Entry::new(Choice::Hit(hit), group, glyph, title, detail, "")
        })
        .collect()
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

impl Render for Palette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let room = f32::from(window.viewport_size().height) * 0.86 - 110.;
        let mut rows = Vec::new();
        for (i, entry) in self.entries.iter().enumerate() {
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
            rows.push(self.render_entry(i, entry, cx));
        }
        let project = self.index.around().document.is_some();
        let sealed = self.index.around().sealed;
        let body = match (&self.failed, rows.is_empty()) {
            (Some(reason), true) => {
                nothing(Scene::PathBlocked, "The search did not work", reason.clone(), cx).into_any_element()
            }
            (_, true) => nothing(
                Scene::NoMatches,
                "Nothing found",
                if project {
                    "Try fewer letters. You can also type a rule, such as: every camera lives in CCTV."
                } else {
                    "Try the start of a name, an address or a serial number."
                },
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
            let stroke =
                div().font_family(MONO).text_xs().text_color(cx.theme().muted_foreground).child(stroke);
            div().flex().items_center().gap_1p5().child(stroke).child(quiet(words, cx))
        };
        let card = div()
            .id("palette-card")
            .debug_selector(|| "palette".into())
            .role(gpui_kit::Role::Dialog)
            .aria_label("Search and commands")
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
            .text_color(cx.theme().foreground)
            .text_sm()
            .shadow_xl()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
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
                        let sign = motion::waits(Some("Searching"), cx);
                        el.child(div().text_color(cx.theme().muted_foreground).children(sign))
                    }),
            )
            .child(body)
            .children(self.index.where_lifelines_is(&self.typed(cx)).map(|words| {
                div().debug_selector(|| "lifelines-off".into()).px_4().pb_3().child(quiet(words, cx))
            }))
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
                    .child(hint("↑↓", "move"))
                    .child(hint("↵", if project { "choose" } else { "open" }))
                    .child(hint("esc", "close"))
                    .child(div().flex_1())
                    .when(sealed > 0 && !project, |el| {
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
            // From the bar at the top, where one also presses for it.
            .opens("palette-arrives", -6.);
        KitScale(
            div()
                .track_focus(&self.focus)
                .key_context("Palette")
                .on_action(cx.listener(|this, _: &Previous, _, cx| this.step(-1, cx)))
                .on_action(cx.listener(|this, _: &Next, _, cx| this.step(1, cx)))
                .on_action(cx.listener(|this, _: &PageUp, _, cx| this.leap(-8, cx)))
                .on_action(cx.listener(|this, _: &PageDown, _, cx| this.leap(8, cx)))
                .on_action(cx.listener(|this, _: &Choose, _, cx| this.choose(this.at, cx)))
                .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(PaletteEvent::Closed)))
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .flex_col()
                .items_center()
                .pt(relative(0.11))
                .font_family(crate::theme::SANS)
                .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(PaletteEvent::Closed)))
                .child(dims("palette-dims", cx))
                .child(card)
                .focus_trap("palette", &self.focus)
                .into_any_element(),
        )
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
