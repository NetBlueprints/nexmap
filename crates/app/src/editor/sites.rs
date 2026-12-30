//! A design by site: the overview with a card for each, the question of how to tidy, and
//! the bar over a site that is shown by itself.

use std::{cell::Cell, collections::HashSet, ops::Range, rc::Rc};

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{Escape, Input, InputEvent, InputState, MoveDown, MoveUp},
        menu::{DropdownMenu as _, PopupMenuItem},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::{Icon, Scene as Picture};
use nexmap_engine::{Issue, Severity};
use nexmap_model::{Document, Id, LocationKind, Point, Rect};
use nexmap_plan::sites::{self, Level, Plan, Split};

use super::{
    actions::{LeaveSite, ShowSites, ToggleRackGear},
    analysis::Analysis,
    canvas::Canvas,
    fields::icon_button,
    floating::afloat,
    inspector::tone_of,
    scene::covers,
    session::{Event, Session},
    viewport::{MIN_SCALE, Viewport},
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    overlay::{self, Dismissed},
    settings,
    theme::{MONO, Signal},
    transfer::bits::{segments, toggle},
    ui::{Tone, eyebrow},
};

const ROW: f32 = 40.;
/// Cards never get larger than this.
const LARGEST: f64 = 1.1;

/// What was found in one site.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Found {
    errors: usize,
    warnings: usize,
    notes: usize,
}

impl Found {
    fn tone(self) -> Tone {
        if self.errors > 0 {
            tone_of(Severity::Error)
        } else if self.warnings > 0 {
            tone_of(Severity::Warning)
        } else {
            Tone::Good
        }
    }

    /// The worst, in words.
    fn words(self) -> String {
        match self {
            Self { errors, .. } if errors > 0 => count(errors, "error"),
            Self { warnings, .. } if warnings > 0 => count(warnings, "warning"),
            Self { notes, .. } if notes > 0 => count(notes, "note"),
            _ => "Nothing found".into(),
        }
    }
}

fn count(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// What each site has, worked out once for each revision and set of findings.
struct Known {
    revision: u64,
    level: Level,
    issues: Rc<Vec<Issue>>,
    split: Split,
    map: sites::Overview,
    found: Vec<Found>,
    racks: Vec<usize>,
}

fn look(document: &Document, revision: u64, level: Level, issues: Rc<Vec<Issue>>) -> Known {
    let split = sites::split(document, level);
    let mut found = vec![Found::default(); split.groups.len()];
    for issue in issues.iter() {
        let touched: HashSet<usize> = issue.objects.iter().filter_map(|id| split.of(id)).collect();
        for group in touched {
            let found = &mut found[group];
            *match issue.severity() {
                Severity::Error => &mut found.errors,
                Severity::Warning => &mut found.warnings,
                Severity::Info => &mut found.notes,
            } += 1;
        }
    }
    // The racks that hold what is in a site, without looking at places twice.
    let racks = split.groups.iter().map(|g| {
        let racks = g.devices.iter().filter_map(|id| document.devices.get(id.as_str())?.rack_id.as_ref());
        let own = document.racks.iter().filter(|r| {
            let at = r.location_id.as_ref().map(|id| format!("place:{id}"));
            at.as_ref() == Some(&g.key)
        });
        racks.chain(own.map(|r| &r.id)).collect::<HashSet<_>>().len()
    });
    let racks = racks.collect();
    Known { map: sites::overview(document, &split), revision, level, issues, split, found, racks }
}

/// The ways to split that say something about this design. By site always is one.
pub fn levels(document: &Document) -> Vec<Level> {
    let has = |level: Level| {
        let kind = LocationKind::from(level.one());
        level == Level::Site || document.locations.iter().any(|l| l.kind == kind)
    };
    Level::ALL.into_iter().filter(|l| has(*l)).collect()
}

pub enum OverviewEvent {
    /// Show this one by itself.
    Open(Level, String),
    Close,
    Places,
    Tidy,
}

/// Every site as a card, over the drawing. The drawing under it stays as it is.
pub struct Overview {
    session: Entity<Session>,
    analysis: Entity<Analysis>,
    pub level: Level,
    known: Option<Rc<Known>>,
    search: Entity<InputState>,
    /// Has the keyboard while there is no site to look for.
    focus: FocusHandle,
    /// The groups that match what is typed.
    listed: Vec<usize>,
    /// The one that is chosen, by its key.
    at: Option<String>,
    viewport: Viewport,
    /// The whole is kept in sight until the person moves the view.
    fitted: bool,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    held: Option<gpui_kit::Point<Pixels>>,
    scroll: UniformListScrollHandle,
    _events: Vec<Subscription>,
}

impl EventEmitter<OverviewEvent> for Overview {}

impl Focusable for Overview {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        // Without a site there is no field, and what is not there hears no key.
        let split = sites::split(self.session.read(cx).document(), self.level);
        if split.places() > 0 { self.search.focus_handle(cx) } else { self.focus.clone() }
    }
}

impl Overview {
    pub fn new(
        session: Entity<Session>,
        analysis: Entity<Analysis>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Find a site"));
        let events = vec![
            cx.subscribe(&search, |this, _, event, cx| match event {
                InputEvent::Change => this.filter(cx),
                InputEvent::PressEnter { .. } => this.open(cx),
                _ => {}
            }),
            cx.subscribe(&session, |_, _, event, cx| {
                if matches!(event, Event::Edited) {
                    cx.notify();
                }
            }),
            cx.observe(&analysis, |_, _, cx| cx.notify()),
        ];
        Self {
            session,
            analysis,
            level: Level::default(),
            known: None,
            search,
            focus: cx.focus_handle(),
            listed: Vec::new(),
            at: None,
            viewport: Viewport::default(),
            fitted: true,
            bounds: Rc::default(),
            held: None,
            scroll: UniformListScrollHandle::new(),
            _events: events,
        }
    }

    /// Starts on one site, when it is known which.
    pub fn choose(&mut self, key: Option<String>, cx: &mut Context<Self>) {
        self.at = key.or(self.at.take());
        cx.notify();
    }

    fn known(&mut self, cx: &App) -> Rc<Known> {
        let session = self.session.read(cx);
        let revision = session.editor().revision();
        let issues = self.analysis.read(cx).issues.clone();
        if let Some(known) = &self.known
            && known.revision == revision
            && known.level == self.level
            && Rc::ptr_eq(&known.issues, &issues)
        {
            return known.clone();
        }
        let known = Rc::new(look(session.document(), revision, self.level, issues));
        self.known = Some(known.clone());
        self.listed = self.matching(&known, cx);
        if self.at.as_ref().is_none_or(|key| known.split.position(key).is_none()) {
            self.at = self.listed.first().map(|i| known.split.groups[*i].key.clone());
        }
        known
    }

    fn matching(&self, known: &Known, cx: &App) -> Vec<usize> {
        let typed = self.search.read(cx).value().to_lowercase();
        let words: Vec<&str> = typed.split_whitespace().collect();
        let groups = known.split.groups.iter().enumerate();
        groups
            .filter(|(_, g)| {
                let name = g.name.to_lowercase();
                words.iter().all(|w| name.contains(w))
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn filter(&mut self, cx: &mut Context<Self>) {
        let known = self.known(cx);
        self.listed = self.matching(&known, cx);
        let here = self.at.as_ref().and_then(|key| known.split.position(key));
        if here.is_none_or(|i| !self.listed.contains(&i)) {
            self.at = self.listed.first().map(|i| known.split.groups[*i].key.clone());
        }
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let known = self.known(cx);
        let Some(last) = self.listed.len().checked_sub(1) else { return };
        let here = self.at.as_ref().and_then(|key| known.split.position(key));
        let row = self.listed.iter().position(|i| Some(*i) == here);
        let row = row.map_or(0, |row| row.saturating_add_signed(by).min(last));
        self.select(self.listed[row], &known, true, cx);
    }

    /// Chooses a site, and brings its card into sight.
    fn select(&mut self, group: usize, known: &Known, reveal: bool, cx: &mut Context<Self>) {
        self.at = known.split.groups.get(group).map(|g| g.key.clone());
        if let Some(row) = self.listed.iter().position(|i| *i == group) {
            self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        }
        if let Some(card) = known.map.cards.get(group).filter(|_| reveal) {
            let (width, height) = self.size();
            let shown = self.viewport.visible(width, height);
            let corner = Point { x: card.x + card.width, y: card.y + card.height };
            if !(shown.contains(Point { x: card.x, y: card.y }) && shown.contains(corner)) && width > 0. {
                self.fitted = false;
                let (c, scale) = (card.center(), self.viewport.scale);
                self.viewport.offset = Point { x: width / 2. - c.x * scale, y: height / 2. - c.y * scale };
            }
        }
        cx.notify();
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        if let Some(key) = self.at.clone().filter(|_| !self.listed.is_empty()) {
            cx.emit(OverviewEvent::Open(self.level, key));
        }
    }

    pub fn set_level(&mut self, level: Level, cx: &mut Context<Self>) {
        if self.level != level {
            self.level = level;
            (self.at, self.fitted) = (None, true);
            audio::play(Sound::Toggle, cx);
            cx.notify();
        }
    }

    /// Names, devices and worst finding of what is listed, for tests.
    pub fn cards(&mut self, cx: &App) -> Vec<(String, usize, String)> {
        let known = self.known(cx);
        let card = |i: &usize| {
            let group = &known.split.groups[*i];
            (group.name.clone(), group.devices.len(), known.found[*i].words())
        };
        self.listed.iter().map(card).collect()
    }

    /// Where a card is in the window, for tests.
    pub fn place_of(&mut self, name: &str, cx: &App) -> Option<gpui_kit::Point<Pixels>> {
        let known = self.known(cx);
        let group = known.split.groups.iter().position(|g| g.name == name)?;
        let at = self.viewport.to_screen(known.map.cards.get(group)?.center());
        Some(self.bounds.get().origin + point(px(at.x as f32), px(at.y as f32)))
    }

    fn size(&self) -> (f64, f64) {
        let size = self.bounds.get().size;
        (size.width.into(), size.height.into())
    }

    fn local(&self, position: gpui_kit::Point<Pixels>) -> Point {
        let p = position - self.bounds.get().origin;
        Point { x: p.x.into(), y: p.y.into() }
    }

    /// How far out it goes: until all cards show.
    fn least(&self) -> f64 {
        let (width, height) = self.size();
        let whole = self.known.as_ref().map(|k| Viewport::fit(k.map.bounds, width, height).scale);
        whole.unwrap_or(MIN_SCALE).min(MIN_SCALE)
    }

    fn zoom(&mut self, factor: f64, cx: &mut Context<Self>) {
        let (width, height) = self.size();
        self.fitted = false;
        self.viewport.zoom(factor, Point { x: width / 2., y: height / 2. }, self.least());
        cx.notify();
    }

    fn wheel(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        self.fitted = false;
        let delta = event.delta.pixel_delta(px(20.));
        let (dx, dy) = (f64::from(delta.x), f64::from(delta.y));
        let held = event.modifiers.secondary(cx) || event.modifiers.control;
        if settings::with(cx, |s| s.wheel_zooms(held)) {
            let (factor, at) = (settings::with(cx, |s| s.zoom_factor(dy)), self.local(event.position));
            self.viewport.zoom(factor, at, self.least());
        } else {
            self.viewport.pan(dx, dy);
        }
        cx.notify();
    }

    fn header(&self, known: &Known, narrow: bool, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let ways = levels(self.session.read(cx).document());
        let level = self.level;
        let this = cx.weak_entity();
        let places = known.split.places();
        let counted = match places {
            1 => format!("1 {}", level.one()),
            n => format!("{n} {}", level.many()),
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(px(44.))
            .px_3()
            .border_b_1()
            .border_color(theme.border)
            .child(icon(Icon::Location).small().text_color(theme.muted_foreground))
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Overview"))
            .when(ways.len() > 1, |el| {
                el.child(
                    Button::new("overview-level")
                        .outline()
                        .xsmall()
                        .label(format!("By {}", level.one()))
                        .dropdown_caret(true)
                        .dropdown_menu(move |menu, _, _| {
                            ways.iter().fold(menu, |menu, &way| {
                                let this = this.clone();
                                menu.item(
                                    PopupMenuItem::new(format!("By {}", way.one()))
                                        .checked(way == level)
                                        .on_click(move |_, _, cx| {
                                            let _ = this.update(cx, |this, cx| this.set_level(way, cx));
                                        }),
                                )
                            })
                        }),
                )
            })
            .child(div().text_sm().text_color(theme.muted_foreground).child(counted))
            .child(div().flex_1())
            .when(places > 0, |el| {
                el.child(
                    Button::new("overview-tidy")
                        .outline()
                        .small()
                        .icon(icon(Icon::Tidy))
                        .when(!narrow, |b| b.label(format!("Tidy by {}", level.one())))
                        .accessibility_label(format!("Tidy by {}", level.one()))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::Tidy))),
                )
            })
            .child(
                Button::new("overview-close")
                    .debug_selector(|| "overview-close".into())
                    .outline()
                    .small()
                    .label("Back to the drawing")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::Close))),
            )
    }

    fn list(&self, known: Rc<Known>, width: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, hover, border) = (theme.muted_foreground, theme.accent, theme.border);
        let spark = Signal::of(cx).spark;
        let none = self.listed.is_empty();
        let here = self.at.as_ref().and_then(|key| known.split.position(key)).filter(|_| !none);
        let rows = known.clone();
        let list = uniform_list(
            "overview-rows",
            self.listed.len(),
            cx.processor(move |this, range: Range<usize>, _, cx| {
                range
                    .filter_map(|row| {
                        let i = *this.listed.get(row)?;
                        let group = rows.split.groups.get(i)?;
                        let on = this.at.as_ref() == Some(&group.key);
                        let (devices, found) = (count(group.devices.len(), "device"), rows.found[i]);
                        let selector = format!("overview-row-{}", group.name);
                        let known = rows.clone();
                        Some(
                            div()
                                .id(row)
                                .debug_selector(move || selector)
                                .role(Role::ListBoxOption)
                                .aria_label(format!("{}, {devices}, {}", group.name, found.words()))
                                .aria_selected(on)
                                .relative()
                                .flex()
                                .items_center()
                                .gap_2()
                                .h(px(ROW))
                                .w_full()
                                .px_3()
                                .cursor_pointer()
                                .when(on, |el| {
                                    el.bg(hover).child(
                                        div().absolute().left_0().top_0().bottom_0().w(px(2.)).bg(spark),
                                    )
                                })
                                .hover(|el| el.bg(hover))
                                .child(
                                    div().flex_none().size(px(6.)).rounded_full().bg(found.tone().colour(cx)),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(div().truncate().text_sm().child(group.name.clone()))
                                        .child(
                                            div()
                                                .truncate()
                                                .text_xs()
                                                .text_color(muted)
                                                .child(format!("{devices} · {}", found.words())),
                                        ),
                                )
                                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                                    this.select(i, &known, true, cx);
                                    if event.click_count() == 2 {
                                        this.open(cx);
                                    }
                                })),
                        )
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.scroll)
        .flex_1()
        .min_h_0();
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(width))
            .h_full()
            .border_r_1()
            .border_color(border)
            .child(
                div().p_2().border_b_1().border_color(border).child(
                    Input::new(&self.search)
                        .small()
                        .aria_label("Find a site")
                        .prefix(icon(Icon::Search).small().text_color(muted)),
                ),
            )
            .when(none, |el| {
                el.child(
                    div().px_3().py_3().text_sm().text_color(muted).child("Nothing here is called that."),
                )
            })
            .child(
                div()
                    .id("overview-list")
                    .role(Role::ListBox)
                    .aria_label("Sites")
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(list),
            )
            .children(here.map(|i| self.chosen(&known, i, cx)))
    }

    /// The chosen site in words, with the way in.
    fn chosen(&self, known: &Rc<Known>, group: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        const MOST: usize = 5;
        let theme = cx.theme();
        let (muted, border, hover) = (theme.muted_foreground, theme.border, theme.accent);
        let own = &known.split.groups[group];
        let near = known.split.neighbours(group);
        let held = [
            Some(count(own.devices.len(), "device")),
            (known.racks[group] > 0).then(|| count(known.racks[group], "rack")),
        ];
        let held = held.into_iter().flatten().collect::<Vec<_>>().join(", ");
        let more = near.len().saturating_sub(MOST);
        let links: Vec<Stateful<Div>> = near
            .into_iter()
            .take(MOST)
            .map(|(far, links)| {
                let (known, name) = (known.clone(), known.split.groups[far].name.clone());
                div()
                    .id(("overview-near", far))
                    .role(Role::Button)
                    .aria_label(format!("{name}, {}", count(links, "link")))
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(24.))
                    .px_1()
                    .mx(px(-4.))
                    .rounded(px(3.))
                    .cursor_pointer()
                    .text_xs()
                    .hover(|el| el.bg(hover))
                    .child(div().flex_1().min_w_0().truncate().child(name))
                    .child(div().flex_none().font_family(MONO).text_color(muted).child(links.to_string()))
                    .on_click(cx.listener(move |this, _, _, cx| this.select(far, &known, true, cx)))
            })
            .collect();
        let apart = links.is_empty();
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap_1p5()
            .p_3()
            .border_t_1()
            .border_color(border)
            .child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(own.name.clone()))
            .child(div().text_xs().text_color(muted).child(held))
            .child(eyebrow("Links to", cx))
            .children(links)
            .when(apart, |el| el.child(div().text_xs().text_color(muted).child("No other place")))
            .when(more > 0, |el| {
                el.child(div().text_xs().text_color(muted).child(format!("And {more} more")))
            })
            .child(
                Button::new("overview-open")
                    .debug_selector(|| "overview-open".into())
                    .primary()
                    .small()
                    .mt_1()
                    .label("Open")
                    .on_click(cx.listener(|this, _, _, cx| this.open(cx))),
            )
    }

    fn map(&self, known: &Rc<Known>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let (line, spark, paper, ink) =
            (theme.muted_foreground.opacity(0.7), Signal::of(cx).spark, theme.background, theme.foreground);
        let here = self.at.as_ref().and_then(|key| known.split.position(key));
        let (view, area) = (self.viewport, known.map.bounds);
        let (width, height) = self.size();
        let shown = view.visible(width, height);
        let near: HashSet<usize> =
            here.into_iter().flat_map(|i| known.split.neighbours(i)).map(|(i, _)| i).collect();
        let cards: Vec<AnyElement> = known
            .map
            .cards
            .iter()
            .enumerate()
            .filter(|(_, card)| card.intersects(&shown))
            .map(|(i, card)| {
                let dim = here.is_some() && here != Some(i) && !near.contains(&i);
                self.card(known, i, *card, here == Some(i), dim, cx)
            })
            .collect();
        let bounds = self.bounds.clone();
        let (this, fitted, drawn) = (cx.weak_entity(), self.fitted, known.clone());
        let lines = canvas(
            move |now: Bounds<Pixels>, _, cx| {
                let before = bounds.replace(now);
                let size = (f64::from(now.size.width), f64::from(now.size.height));
                let whole = Viewport::fit(area, size.0, size.1);
                // Once the room is known, and again as it changes.
                let whole = if whole.scale > LARGEST { centred(area, size) } else { whole };
                if (fitted && whole != view) || before.size != now.size {
                    cx.defer(move |cx| {
                        let _ = this.update(cx, |this, cx| {
                            if this.fitted {
                                this.viewport = whole;
                            }
                            cx.notify();
                        });
                    });
                }
            },
            move |bounds, (), window, cx| {
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    let place = |p: Point| {
                        let p = view.to_screen(p);
                        bounds.origin + point(px(p.x as f32), px(p.y as f32))
                    };
                    // Those of the chosen site last, over the others.
                    for own in [false, true] {
                        let mut path = PathBuilder::stroke(px(if own { 2. } else { 1.2 }));
                        let mut any = false;
                        for (tie, way) in drawn.split.ties.iter().zip(&drawn.map.lines) {
                            let of_chosen = here.is_some_and(|i| tie.ends.0 == i || tie.ends.1 == i);
                            if of_chosen != own {
                                continue;
                            }
                            any = true;
                            for (i, p) in way.iter().enumerate() {
                                if i == 0 { path.move_to(place(*p)) } else { path.line_to(place(*p)) }
                            }
                        }
                        let faint = if here.is_some() { 0.45 } else { 1. };
                        let colour = if own { spark } else { line.opacity(faint) };
                        if let Some(path) = path.build().ok().filter(|_| any) {
                            window.paint_path(path, colour);
                        }
                    }
                    if view.scale < 0.45 {
                        return;
                    }
                    for (tie, at) in drawn.split.ties.iter().zip(&drawn.map.counts) {
                        let own = here.is_some_and(|i| tie.ends.0 == i || tie.ends.1 == i);
                        let text = SharedString::from(tie.links.len().to_string());
                        let run = TextRun {
                            len: text.len(),
                            font: font(MONO),
                            color: if own {
                                spark
                            } else {
                                ink.opacity(if here.is_some() { 0.5 } else { 0.8 })
                            },
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        };
                        let text = window.text_system().shape_line(text, px(11.), &[run], None);
                        let at = place(*at);
                        let size = size(text.width + px(8.), px(15.));
                        window.paint_quad(fill(Bounds::centered_at(at, size), paper));
                        let corner = at - point(text.width / 2., px(7.5));
                        let _ = text.paint(corner, px(15.), TextAlign::Left, None, window, cx);
                    }
                });
            },
        )
        .absolute()
        .size_full();
        div()
            .id("overview-map")
            .role(Role::Canvas)
            .aria_label("Map of the sites")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .cursor(if self.held.is_some() { CursorStyle::ClosedHand } else { CursorStyle::Arrow })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, _| this.held = Some(event.position)),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|this, event: &MouseDownEvent, _, _| this.held = Some(event.position)),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                let Some(from) = this.held else { return };
                if event.pressed_button.is_none() {
                    this.held = None;
                    return;
                }
                let by = event.position - from;
                if by.x.abs() + by.y.abs() > px(0.) {
                    this.held = Some(event.position);
                    this.fitted = false;
                    this.viewport.pan(by.x.into(), by.y.into());
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.held = None))
            .on_mouse_up(MouseButton::Middle, cx.listener(|this, _, _, _| this.held = None))
            .on_scroll(cx.listener(|this, event, _, cx| this.wheel(event, cx)))
            .on_pinch(cx.listener(|this, event: &PinchEvent, _, cx| {
                this.fitted = false;
                let (factor, at) = (1. + f64::from(event.delta), this.local(event.position));
                this.viewport.zoom(factor, at, this.least());
                cx.notify();
            }))
            .child(lines)
            .children(cards)
            .child(
                div().absolute().bottom_3().right_3().child(
                    afloat(cx)
                        .flex()
                        .p_0p5()
                        .child(
                            icon_button("overview-out", Icon::ZoomOut, "Zoom out")
                                .xsmall()
                                .on_click(cx.listener(|this, _, _, cx| this.zoom(0.8, cx))),
                        )
                        .child(
                            icon_button("overview-in", Icon::ZoomIn, "Zoom in")
                                .xsmall()
                                .on_click(cx.listener(|this, _, _, cx| this.zoom(1.25, cx))),
                        )
                        .child(icon_button("overview-fit", Icon::Fit, "Show them all").xsmall().on_click(
                            cx.listener(|this, _, _, cx| {
                                this.fitted = true;
                                cx.notify();
                            }),
                        )),
                ),
            )
    }

    fn card(
        &self,
        known: &Rc<Known>,
        i: usize,
        area: Rect,
        on: bool,
        dim: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let (muted, spark) = (theme.muted_foreground, Signal::of(cx).spark);
        let scale = self.viewport.scale;
        let at = self.viewport.to_screen(Point { x: area.x, y: area.y });
        let (group, found) = (&known.split.groups[i], known.found[i]);
        let tone = found.tone().colour(cx);
        let far = known.split.neighbours(i).len();
        let far = if far == 0 { "no links to others".into() } else { format!("links to {far}") };
        let devices = count(group.devices.len(), "device");
        let selector = format!("overview-card-{}", group.name);
        let known = known.clone();
        // Text stays readable as cards get small, and gives way when there is no room.
        let name = (15. * scale).clamp(10.5, 16.) as f32;
        let small = (12.5 * scale).clamp(9.5, 13.) as f32;
        let (roomy, tiny) = (scale > 0.52, scale < 0.24);
        div()
            .id(("overview-card", i))
            .debug_selector(move || selector)
            .role(Role::Button)
            .aria_label(format!("{}, {devices}, {}, {far}", group.name, found.words()))
            .absolute()
            .left(px(at.x as f32))
            .top(px(at.y as f32))
            .w(px((area.width * scale) as f32))
            .h(px((area.height * scale) as f32))
            .overflow_hidden()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px((4. * scale) as f32))
            .px(px((14. * scale).max(4.) as f32))
            .rounded(px((7. * scale).clamp(2., 8.) as f32))
            .border_1()
            .border_color(if on { spark } else { theme.border })
            .bg(theme.popover)
            .when(on, |el| el.shadow_md())
            .when(!on, |el| el.hover(|el| el.border_color(muted)))
            .when(dim, |el| el.opacity(0.5))
            .cursor_pointer()
            .when(!tiny, |el| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(div().flex_none().size(px(6.)).rounded_full().bg(tone))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(px(name))
                                .line_height(px(name * 1.3))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(group.name.clone()),
                        ),
                )
            })
            .when(tiny, |el| el.child(div().mx_auto().size(px(5.)).rounded_full().bg(tone)))
            .when(roomy, |el| {
                let line = |text: String| {
                    div().truncate().text_size(px(small)).line_height(px(small * 1.35)).child(text)
                };
                el.child(line(format!("{devices}, {far}")).text_color(muted)).child(
                    line(found.words()).text_color(if found == Found::default() { muted } else { tone }),
                )
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                this.select(i, &known, false, cx);
                if event.click_count() == 2 {
                    this.open(cx);
                }
            }))
            .into_any_element()
    }

    /// With no place anywhere there is nothing to show, but something to do.
    fn nothing(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let art = if theme.is_dark() { nexmap_art::Theme::Dark } else { nexmap_art::Theme::Light };
        let art = nexmap_art::scene_svg(Picture::NoMatches, art);
        let art = std::sync::Arc::new(Image::from_bytes(ImageFormat::Svg, art.into_bytes()));
        div().size_full().flex().items_center().justify_center().child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .max_w(px(420.))
                .p_4()
                .child(img(art).w(px(180.)).h(px(120.)))
                .child(div().font_weight(FontWeight::SEMIBOLD).child("No device says where it is yet"))
                .child(div().text_sm().text_center().text_color(theme.muted_foreground).child(
                    "Add your sites under Places. Then select devices and put them in one. This shows each site as a card, with its links to the others.",
                ))
                .child(
                    div()
                        .pt_2()
                        .flex()
                        .gap_2()
                        .child(
                            Button::new("overview-places")
                                .debug_selector(|| "overview-places".into())
                                .primary()
                                .small()
                                .label("Go to Places")
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::Places))),
                        )
                        .child(
                            Button::new("overview-back")
                                .outline()
                                .small()
                                .label("Back to the drawing")
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::Close))),
                        ),
                ),
        )
    }
}

/// All of it at the largest size cards have.
fn centred(area: Rect, (width, height): (f64, f64)) -> Viewport {
    let c = area.center();
    let offset = Point { x: width / 2. - c.x * LARGEST, y: height / 2. - c.y * LARGEST };
    Viewport { scale: LARGEST, offset }
}

impl Render for Overview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let known = self.known(cx);
        let narrow = window.viewport_size().width < px(1000.);
        let ground = cx.theme().background;
        let body = if known.split.places() == 0 {
            self.nothing(cx).into_any_element()
        } else {
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(self.list(known.clone(), if narrow { 208. } else { 248. }, cx))
                .child(self.map(&known, cx))
                .into_any_element()
        };
        div()
            .id("overview")
            .key_context("SitesOverview")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|_, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    cx.emit(OverviewEvent::Close);
                    cx.stop_propagation();
                }
            }))
            .role(Role::Region)
            .aria_label("Overview of the sites")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .flex_col()
            .bg(ground)
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                this.step(-1, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                this.step(1, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                // First what was typed goes, then the overview.
                if this.search.read(cx).value().is_empty() {
                    cx.emit(OverviewEvent::Close);
                } else {
                    this.search.update(cx, |search, cx| search.set_value("", window, cx));
                    this.filter(cx);
                }
                cx.stop_propagation();
            }))
            .child(self.header(&known, narrow, cx))
            .child(body)
    }
}

impl Canvas {
    pub(super) fn toggle_rack_gear(&mut self, cx: &mut Context<Self>) {
        self.session.update(cx, |session, cx| {
            let count = session.rack_gear().count();
            if count == 0 && !session.hides_rack_gear() {
                let text = "Nothing on the diagram belongs only in a rack. Say so of a device in the inspector, under Belongs.";
                return session.remark(text, cx);
            }
            session.hide_rack_gear(!session.hides_rack_gear(), cx);
            audio::play(Sound::Toggle, cx);
        });
        self.renew_scene(cx);
        cx.notify();
    }

    /// Says that one site is shown by itself, where its links lead, and the way back.
    pub(super) fn site_bar(&self, width: f64, cx: &mut Context<Self>) -> Option<AnyElement> {
        let session = self.session.read(cx);
        let focus = session.focus()?.clone();
        let devices = count(self.scene.nodes.len(), "device");
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let most = if width > 900. {
            4
        } else if width > 640. {
            2
        } else {
            0
        };
        let level = focus.level;
        let more = focus.near.len().saturating_sub(most);
        let near: Vec<Button> = focus
            .near
            .iter()
            .take(most)
            .enumerate()
            .map(|(i, (key, name, links))| {
                let key = key.clone();
                Button::new(("site-near", i))
                    .outline()
                    .xsmall()
                    .label(name.clone())
                    .tooltip(format!("{} to {name}. Open it", count(*links, "link")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.session.update(cx, |session, cx| {
                            let split = sites::split(session.document(), level);
                            session.focus_on(&split, level, &key, cx);
                        });
                    }))
            })
            .collect();
        let any = !near.is_empty();
        Some(
            div()
                .absolute()
                .top(px(58.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    afloat(cx)
                        .id("site-bar")
                        .debug_selector(|| "site-bar".into())
                        .role(Role::Region)
                        .aria_label(format!("Only {} is shown", focus.name))
                        .flex()
                        .items_center()
                        .gap_2()
                        .max_w(px((width - 24.).max(200.) as f32))
                        .pl_3()
                        .pr_1()
                        .py_1()
                        .text_sm()
                        .child(icon(Icon::Location).small().flex_none().text_color(Signal::of(cx).spark))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(focus.name.clone()),
                        )
                        .child(div().flex_none().text_xs().text_color(muted).child(devices))
                        .when(any, |el| {
                            el.child(div().flex_none().text_xs().text_color(muted).child("Links to"))
                                .children(near)
                        })
                        .when(any && more > 0, |el| {
                            el.child(div().flex_none().text_xs().text_color(muted).child(format!("+{more}")))
                        })
                        .child(self.run_button("site-all", "Overview", Box::new(ShowSites)).outline())
                        .child(
                            self.run_button("site-leave", "Show everything", Box::new(LeaveSite)).primary(),
                        ),
                )
                .into_any_element(),
        )
    }

    fn run_button(&self, id: &'static str, label: &'static str, action: Box<dyn Action>) -> Button {
        let focus = self.focus.clone();
        Button::new(id).debug_selector(move || id.into()).xsmall().flex_none().label(label).on_click(
            move |_, window, cx| {
                focus.focus(window, cx);
                window.dispatch_action(action.boxed_clone(), cx);
            },
        )
    }

    /// Says that rack-only gear is left out for now, and shows it again.
    pub(super) fn left_out(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let session = self.session.read(cx);
        if !session.hides_rack_gear() {
            return None;
        }
        let hidden = session.rack_gear().count();
        let text = match hidden {
            0 => "Rack-only gear is hidden".to_owned(),
            n => format!("{n} hidden, only in the rack"),
        };
        Some(
            afloat(cx)
                .id("left-out")
                .debug_selector(|| "left-out".into())
                .role(Role::Status)
                .aria_label(text.clone())
                .flex()
                .items_center()
                .gap_2()
                .pl_2p5()
                .pr_0p5()
                .py_0p5()
                .text_xs()
                .child(icon(Icon::Rack).xsmall().text_color(cx.theme().muted_foreground))
                .child(text)
                .child(self.run_button("left-out-show", "Show", Box::new(ToggleRackGear)).ghost())
                .into_any_element(),
        )
    }
}

/// How to tidy, before it is done.
pub struct BySite {
    document: Document,
    plan: Plan,
    ways: Vec<Level>,
    focus: FocusHandle,
}

/// Go on with this.
pub struct Chosen(pub Plan);

impl EventEmitter<Dismissed> for BySite {}
impl EventEmitter<Chosen> for BySite {}

impl Focusable for BySite {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl BySite {
    pub fn new(document: Document, level: Level, cx: &mut Context<Self>) -> Self {
        let ways = levels(&document);
        let level = if ways.contains(&level) { level } else { Level::Site };
        let plan = Plan { level, zones: true };
        Self { document, plan, ways, focus: cx.focus_handle() }
    }

    fn go(&mut self, cx: &mut Context<Self>) {
        cx.emit(Chosen(self.plan));
    }
}

impl Render for BySite {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let split = sites::split(&self.document, self.plan.level);
        let (one, many) = (self.plan.level.one(), self.plan.level.many());
        let places = split.places();
        let without = split.groups.iter().filter(|g| !g.has_place()).map(|g| g.devices.len()).sum::<usize>();
        let locked = self.document.devices.iter().filter(|d| !d.is_parked() && d.is_locked()).count();
        let mut facts = vec![match places {
            1 => format!("There is 1 {one} with devices in it."),
            n => format!("There are {n} {many} with devices in them."),
        }];
        match without {
            0 => {}
            1 => facts.push("One device is in no place. It stands by itself.".into()),
            n => facts.push(format!("{n} devices are in no place. They stand together, by themselves.")),
        }
        match locked {
            0 => {}
            1 => facts.push("One device is locked, and stays where it is.".into()),
            n => facts.push(format!("{n} devices are locked, and stay where they are.")),
        }
        let this = cx.weak_entity();
        let theme = cx.theme();
        let (muted, border) = (theme.muted_foreground, theme.border);
        let words: Vec<(Level, &'static str)> = self
            .ways
            .iter()
            .map(|l| {
                let name = match l {
                    Level::Site => "Site",
                    Level::Building => "Building",
                    Level::Floor => "Floor",
                    Level::Room => "Room",
                };
                (*l, name)
            })
            .collect();
        let choose = {
            let this = this.clone();
            move |level: Level, _: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |this, cx| {
                    this.plan.level = level;
                    cx.notify();
                });
            }
        };
        let zones = move |on: bool, _: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                this.plan.zones = on;
                cx.notify();
            });
        };
        let several = words.len() > 1;
        let card = overlay::card("by-site", "Tidy by site", cx)
            .w(px(440.))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .px_5()
                    .py_4()
                    .border_b_1()
                    .border_color(border)
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("Tidy by {one}")),
                    )
                    .child(div().text_sm().text_color(muted).child(format!(
                        "Puts what is in one {one} together, and takes links to elsewhere round the others."
                    ))),
            )
            .child(
                div()
                    .id("by-site-body")
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .px_5()
                    .py_4()
                    .when(several, |el| {
                        el.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1p5()
                                .child(eyebrow("Keep together", cx))
                                .child(segments("by-level", "Keep together", &words, self.plan.level, cx, choose)),
                        )
                    })
                    .child(toggle("by-zones", format!("Draw a zone round each {one}"), self.plan.zones, cx, zones))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .text_xs()
                            .text_color(muted)
                            .children(facts.into_iter().map(|t| div().child(t)))
                            .child(format!(
                                "A {one} that stands by itself already keeps its arrangement. One undo takes it all back."
                            )),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .px_5()
                    .py_3()
                    .border_t_1()
                    .border_color(border)
                    .child(
                        Button::new("by-site-cancel")
                            .outline()
                            .label("Cancel")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Dismissed))),
                    )
                    .child(
                        Button::new("by-site-go")
                            .debug_selector(|| "by-site-go".into())
                            .primary()
                            .label(format!("Tidy by {one}"))
                            .on_click(cx.listener(|this, _, _, cx| this.go(cx))),
                    ),
            );
        let veil = overlay::veil("by-site-veil", card, &self.focus, cx);
        div()
            .absolute()
            .inset_0()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                // Enter on a control is for that control.
                if event.keystroke.key == "enter" && this.focus.is_focused(window) {
                    this.go(cx);
                    cx.stop_propagation();
                }
            }))
            .child(veil)
    }
}

/// Tidies a copy, and says what came of it. `None` when it was called off.
pub(super) fn tidy(document: &Document, plan: Plan, go_on: impl Fn() -> bool) -> Option<(Document, String)> {
    let done = sites::arrange(document, plan, covers, go_on)?;
    if done.document == *document {
        return Some((done.document, format!("Every {} stands by itself already.", plan.level.one())));
    }
    let mut said = match done.places {
        1 => format!("One {} stands by itself now.", plan.level.one()),
        n => format!("{n} {} stand by themselves now.", plan.level.many()),
    };
    match done.locked {
        0 => {}
        1 => said += " One locked device stayed where it was.",
        n => said += &format!(" {n} locked devices stayed where they were."),
    }
    match done.shared_zones {
        0 => {}
        1 => said += " One zone holds several places and was left as it is.",
        n => said += &format!(" {n} zones hold several places and were left as they are."),
    }
    Some((done.document, said))
}

/// A design just after a list was brought into it, put in order: each site by itself, and in
/// rows from the way in down. `None` where somebody has arranged something, where there is
/// little to arrange, or where nothing says what belongs together.
pub(crate) fn in_order(before: &Document, after: &Document, added: &[Id]) -> Option<Document> {
    let many = |d: &Document| (12..=3_000).contains(&d.devices.len());
    let many_sites = |d: &Document| sites::split(d, Level::Site).places() > 1;
    let order = |document: &Document| -> Option<Document> {
        let mut next = document.clone();
        nexmap_plan::layout::auto_layout(&mut next, None);
        if many_sites(&next) {
            next = sites::arrange(&next, Plan { level: Level::Site, zones: true }, covers, || true)?.document;
        }
        Some(next)
    };
    if !many(after) || !after.racks.is_empty() || (after.links.is_empty() && !many_sites(after)) {
        return None;
    }
    let ours = if added.is_empty() {
        // Links for devices that came before them. Whoever has moved one is left in peace.
        let same = |now: &Document| {
            before.devices.iter().zip(now.devices.iter()).all(|(a, b)| (a.x, a.y) == (b.x, b.y))
        };
        let is_grid = |d: &Document| {
            let mut all = d.devices.iter().map(|d| (d.x, d.y));
            let Some(first) = all.next() else { return false };
            all.all(|(x, y)| (x - first.0) % 130. == 0. && (y - first.1) % 130. == 0.)
        };
        before.links.is_empty()
            && !after.links.is_empty()
            && (is_grid(before) && before.objects.is_empty() || order(before).is_some_and(|d| same(&d)))
    } else {
        before.devices.is_empty() && before.objects.is_empty()
    };
    if ours { order(after) } else { None }
}

/// How many zones [`in_order`] draws for a list that goes into an empty design, one round each site.
pub(crate) fn zones_to_come(before: &Document, after: &Document) -> usize {
    let fresh = before.devices.is_empty() && before.objects.is_empty() && after.racks.is_empty();
    if !fresh || !(12..=3_000).contains(&after.devices.len()) {
        return 0;
    }
    Some(sites::split(after, Level::Site).places()).filter(|n| *n > 1).unwrap_or(0)
}

/// The place a device is in, for the overview to begin with.
pub(super) fn key_of(document: &Document, level: Level, device: &Id) -> Option<String> {
    let split = sites::split(document, level);
    Some(split.groups.get(split.of(device)?)?.key.clone())
}
