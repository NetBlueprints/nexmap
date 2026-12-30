//! The two steps. One choice is one press: nothing has to be confirmed.

use gpui_kit::{
    component::{ActiveTheme as _, scroll::ScrollableElement as _},
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::LengthUnit;
use nexmap_library::Side;
use nexmap_model::{Arrow, Document};
use nexmap_plan::{layout::auto_layout, practice, templates};
use nexmap_rack::{
    catalogue::RackKind,
    rooms::{self, Ready},
};
use nexmap_running::examples::Example;

use super::{Back, Down, First, Last, Left, Making, Right, Up, art, last};
use crate::{
    assets::icon,
    audio::{self, Sound},
    editor::route_round,
    home::pieces::{icon_button, quiet},
    overlay::{self, Dismissed},
    settings,
    tour::mark,
    ui::{Tone, eyebrow},
};

/// What to make a project of.
pub struct Chosen {
    pub document: Document,
    pub making: Making,
}

/// One thing that can be pressed.
#[derive(Clone, Copy)]
enum Choice {
    Make(Making),
    Blank,
    /// The example with a mistake to find.
    Guided,
    Template(&'static templates::Template),
    Ready(Ready),
    Empty(&'static RackKind),
    EmptyRoom,
    /// One that says what runs on its machines.
    Runs(Example),
}

impl Choice {
    fn name(self) -> &'static str {
        match self {
            Self::Make(making) => making.name(),
            Self::Blank => "Blank",
            Self::Guided => practice::NAME,
            Self::Template(template) => template.name,
            Self::Ready(ready) => ready.label(),
            Self::Empty(kind) => rooms::plain_name(kind),
            Self::EmptyRoom => "Empty room",
            Self::Runs(example) => example.name(),
        }
    }

    fn about(self, making: Option<Making>) -> SharedString {
        match self {
            Self::Make(making) => making.about().into(),
            Self::Blank if making == Some(Making::Both) => "An empty drawing, and no racks yet.".into(),
            Self::Blank if making == Some(Making::Services) => {
                "No machines yet. Add them, or paste a Docker Compose file.".into()
            }
            Self::Blank => "An empty drawing.".into(),
            Self::Runs(example) => example.about().into(),
            Self::Guided => {
                "A small office with one real mistake. Find it and put it right, in two minutes.".into()
            }
            Self::Template(template) => template.description.into(),
            Self::Ready(ready) => ready.hint().into(),
            Self::Empty(kind) => format!("{}U. {}", kind.height, kind.hint).into(),
            Self::EmptyRoom => format!("{} floor cabinets of 42U, in a row", rooms::EMPTY_ROOM).into(),
        }
    }

    /// The name tests and screen readers' tools find it by.
    fn key(self) -> String {
        match self {
            Self::Make(making) => format!("make-{}", making.word()),
            Self::Blank => "start-blank".into(),
            Self::Guided => "start-guided".into(),
            Self::Template(template) => format!("start-{}", template.key),
            Self::Ready(ready) => format!("start-{}", ready.key()),
            Self::Empty(kind) => format!("start-{}", kind.key),
            Self::EmptyRoom => "start-empty-room".into(),
            Self::Runs(Example::Home) => "start-runs-home".into(),
            Self::Runs(Example::Office) => "start-runs-office".into(),
        }
    }
}

/// A ready-made network. One has a floor too, for whoever wants to see where things stand.
pub fn template(key: &str, cx: &App) -> Option<Document> {
    let mut document = templates::build(key)?;
    if settings::with(cx, |s| s.floors) {
        nexmap_ground::ready::add_floor(key, &mut document);
    }
    Some(document)
}

struct Group {
    title: Option<&'static str>,
    choices: Vec<Choice>,
}

fn groups(step: Option<Making>, offered: Vec<Making>) -> Vec<Group> {
    let group = |title, choices| Group { title, choices };
    match step {
        None => {
            vec![group(None, offered.into_iter().map(Choice::Make).chain([Choice::Guided]).collect())]
        }
        Some(Making::Network) => {
            let ready = templates::TEMPLATES.iter().map(Choice::Template);
            vec![group(None, [Choice::Blank].into_iter().chain(ready).chain([Choice::Guided]).collect())]
        }
        Some(Making::Racks) => {
            let empty = rooms::empty_kinds().into_iter().map(Choice::Empty).chain([Choice::EmptyRoom]);
            let (sites, single): (Vec<Ready>, Vec<Ready>) = rooms::ready().partition(|r| r.is_site());
            vec![
                group(Some(EMPTY), empty.collect()),
                group(Some("Ready-made"), single.into_iter().map(Choice::Ready).collect()),
                group(Some(FLAT), rooms::empty_brackets().into_iter().map(Choice::Empty).collect()),
                group(Some("In several rooms"), sites.into_iter().map(Choice::Ready).collect()),
            ]
        }
        Some(Making::Services) => {
            let ready = Example::ALL.into_iter().map(Choice::Runs);
            vec![group(None, [Choice::Blank].into_iter().chain(ready).collect())]
        }
        // It has no second step: what it begins from is a file.
        Some(Making::Floors) => vec![group(None, vec![Choice::Blank])],
        Some(Making::Both) => {
            // The diagram is made from the cables, so one without any is no start for both.
            let joined = |ready: &Ready| ready.on_both_sides(LengthUnit::default()).is_some();
            let ready = rooms::ready().filter(joined).map(Choice::Ready);
            vec![group(None, [Choice::Blank].into_iter().chain(ready).collect())]
        }
    }
}

const EMPTY: &str = "Empty";
const FLAT: &str = "Flat against a wall";

pub struct Starts {
    /// What is being made, once that is chosen.
    step: Option<Making>,
    groups: Vec<Group>,
    /// Keyboard focus for each choice, in reading order.
    handles: Vec<FocusHandle>,
    /// The choice the keyboard is on, or was last.
    at: usize,
    /// The choices as they stand in rows, for the arrow keys.
    rows: Vec<Vec<usize>>,
    focus: FocusHandle,
    scroll: ScrollHandle,
}

impl EventEmitter<Dismissed> for Starts {}
impl EventEmitter<Chosen> for Starts {}

impl Focusable for Starts {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.handles.get(self.at).unwrap_or(&self.focus).clone()
    }
}

impl Starts {
    /// Asks what to make. Someone who has said so already goes straight to where to begin.
    pub fn new(making: Option<Making>, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            step: None,
            groups: Vec::new(),
            handles: Vec::new(),
            at: 0,
            rows: Vec::new(),
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
        };
        this.lay_out(making, cx);
        this
    }

    pub fn step(&self) -> Option<Making> {
        self.step
    }

    fn lay_out(&mut self, step: Option<Making>, cx: &mut Context<Self>) {
        let came_from = self.step;
        self.step = step;
        let offered = Making::offered(cx);
        self.groups = groups(step, offered.clone());
        self.handles = self.choices().map(|_| cx.focus_handle().tab_stop(true)).collect();
        // Going back lands on what was chosen. The first time, it is what was made last.
        let first = came_from.unwrap_or_else(|| last(cx));
        self.at = match step {
            None => offered.iter().position(|m| *m == first).unwrap_or(0),
            Some(_) => 0,
        };
        self.scroll = ScrollHandle::new();
    }

    fn choices(&self) -> impl Iterator<Item = Choice> + '_ {
        self.groups.iter().flat_map(|g| g.choices.iter().copied())
    }

    fn turn(&mut self, step: Option<Making>, window: &mut Window, cx: &mut Context<Self>) {
        self.lay_out(step, cx);
        self.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.step.is_some() {
            audio::play(Sound::Close, cx);
            self.turn(None, window, cx);
        }
    }

    fn choose(&mut self, choice: Choice, window: &mut Window, cx: &mut Context<Self>) {
        let making = self.step.unwrap_or_default();
        let both = making == Making::Both;
        let unit = settings::length_unit(cx);
        let document = match choice {
            Choice::Make(Making::Floors) => {
                audio::play(Sound::Select, cx);
                return cx.emit(Chosen { document: Document::new("Untitled"), making: Making::Floors });
            }
            Choice::Make(making) => {
                audio::play(Sound::Select, cx);
                return self.turn(Some(making), window, cx);
            }
            Choice::Blank => Document::new("Untitled"),
            Choice::Guided => practice::design(),
            Choice::Template(t) => template(t.key, cx).unwrap_or_else(|| Document::new("Untitled")),
            Choice::Ready(ready) if both => both_sides(ready, unit).unwrap_or_else(|| ready.document(unit)),
            Choice::Ready(ready) => ready.document(unit),
            Choice::Empty(kind) => rooms::empty_rack(kind),
            Choice::EmptyRoom => rooms::empty_room(),
            Choice::Runs(example) => example.document(),
        };
        let making = if matches!(choice, Choice::Guided) { Making::Network } else { making };
        cx.emit(Chosen { document, making });
    }

    /// Where the keyboard is. It can have been moved with Tab too.
    fn here(&self, window: &Window) -> usize {
        self.handles.iter().position(|h| h.is_focused(window)).unwrap_or(self.at)
    }

    fn go(&mut self, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(handle) = self.handles.get(to) else { return };
        handle.focus(window, cx);
        self.at = to;
        if self.step.is_some()
            && let Some(row) = self.rows.iter().position(|r| r.contains(&to))
        {
            // Headings stand between the rows.
            self.scroll.scroll_to_item(self.child_of_row(row));
        }
        cx.notify();
    }

    /// Which child of the scrolling list a row is.
    fn child_of_row(&self, row: usize) -> usize {
        let first = self.rows.get(row).and_then(|r| r.first()).copied().unwrap_or(0);
        let mut seen = 0;
        let mut headings = 0;
        for group in &self.groups {
            if seen <= first {
                headings += usize::from(group.title.is_some());
            }
            seen += group.choices.len();
        }
        row + headings
    }

    fn step_by(&mut self, across: isize, down: isize, window: &mut Window, cx: &mut Context<Self>) {
        let here = self.here(window);
        if across != 0 {
            let to = here.saturating_add_signed(across).min(self.handles.len().saturating_sub(1));
            return self.go(to, window, cx);
        }
        let Some(row) = self.rows.iter().position(|r| r.contains(&here)) else { return };
        let Some(next) = row.checked_add_signed(down).and_then(|r| self.rows.get(r)) else { return };
        // The nearest one above or below, though the rows hold different numbers.
        let own = &self.rows[row];
        let place = own.iter().position(|i| *i == here).unwrap_or(0) as f32 + 0.5;
        let place = (place / own.len() as f32 * next.len() as f32) as usize;
        if let Some(to) = next.get(place.min(next.len() - 1)).copied() {
            self.go(to, window, cx);
        }
    }

    /// The outside of a choice: what it does, how it is read out, and that the keyboard
    /// is on it.
    fn card(&self, index: usize, choice: Choice, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let on = self.here(window) == index;
        let key = choice.key();
        let selector = key.clone();
        div()
            .id(SharedString::from(key))
            .relative()
            .child(mark(selector))
            .role(Role::Button)
            .aria_label(format!("{}. {}", choice.name(), choice.about(self.step)))
            .when_some(self.handles.get(index), |el, handle| el.track_focus(handle))
            .cursor_pointer()
            .overflow_hidden()
            .rounded(px(6.))
            .border_1()
            .border_color(if on { theme.foreground } else { theme.border })
            .bg(theme.background)
            .hover(|el| el.border_color(theme.muted_foreground))
            .focus_visible(|el| el.border_color(theme.ring).shadow_md())
            .on_click(cx.listener(move |this, _, window, cx| this.choose(choice, window, cx)))
    }

    fn render_question(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        // The two large ones side by side, and a row for each of the others.
        let count = self.choices().count();
        self.rows = std::iter::once(vec![0, 1]).chain((2..count).map(|i| vec![i])).collect();
        let lifelines = self.choices().position(|c| matches!(c, Choice::Make(Making::Services)));
        let size = window.viewport_size();
        let small = size.width < px(960.) || size.height < px(700.);
        let tall = (f32::from(size.height) - 536.).clamp(110., 270.);
        let muted = cx.theme().muted_foreground;
        let large = |this: &Self,
                     index: usize,
                     making: Making,
                     picture: AnyElement,
                     cx: &mut Context<Self>| {
            let ground = cx.theme().muted.opacity(0.55);
            this.card(index, Choice::Make(making), window, cx)
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div().h(px(tall)).flex_none().px_5().pt_4().overflow_hidden().bg(ground).child(picture),
                )
                .child(
                    div()
                        .px_5()
                        .pt_4()
                        .pb_5()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(17.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(making.name()),
                                )
                                .child(icon(Icon::ArrowRight).size(px(16.)).text_color(muted)),
                        )
                        .child(
                            div()
                                .when(small, |el| el.text_xs())
                                .when(!small, |el| el.text_sm())
                                .text_color(muted)
                                .child(making.about()),
                        ),
                )
        };
        let network = large(self, 0, Making::Network, art::network(tall - 24., cx), cx);
        let racks = large(self, 1, Making::Racks, art::hall(6.).into_any_element(), cx);
        let both = self
            .card(2, Choice::Make(Making::Both), window, cx)
            .flex()
            .items_center()
            .gap_3()
            .px_5()
            .py_3()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap_1p5()
                    .text_color(muted)
                    .child(icon(Icon::Topology).size(px(17.)))
                    .child(icon(Icon::Plus).size(px(11.)).mt(px(3.)))
                    .child(icon(Icon::Rack).size(px(17.))),
            )
            .child(div().flex_none().font_weight(FontWeight::MEDIUM).child(Making::Both.name()))
            .child(quiet(Making::Both.about(), cx).flex_1().min_w_0())
            .child(icon(Icon::ArrowRight).size(px(14.)).text_color(muted));
        let floors = self.choices().position(|c| matches!(c, Choice::Make(Making::Floors)));
        let row = |at: usize, making: Making, glyph: Icon, cx: &mut Context<Self>| {
            self.card(at, Choice::Make(making), window, cx)
                .flex()
                .items_center()
                .gap_3()
                .px_5()
                .py_3()
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .justify_center()
                        .w(px(57.))
                        .text_color(muted)
                        .child(icon(glyph).size(px(17.))),
                )
                .child(div().flex_none().font_weight(FontWeight::MEDIUM).child(making.name()))
                .child(quiet(making.about(), cx).flex_1().min_w_0())
                .child(icon(Icon::ArrowRight).size(px(14.)).text_color(muted))
        };
        let services = lifelines.map(|at| row(at, Making::Services, Icon::Isometric, cx));
        let floors = floors.map(|at| row(at, Making::Floors, Icon::Location, cx));
        let guided = self
            .card(count - 1, Choice::Guided, window, cx)
            .flex()
            .items_center()
            .gap_3()
            .px_5()
            .py_3()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .justify_center()
                    .w(px(57.))
                    .text_color(muted)
                    .child(icon(Icon::Validate).size(px(17.))),
            )
            .child(div().flex_none().font_weight(FontWeight::MEDIUM).child("New to NexMap?"))
            .child(quiet(Choice::Guided.about(None), cx).flex_1().min_w_0())
            .child(icon(Icon::ArrowRight).size(px(14.)).text_color(muted));
        div()
            .p_5()
            .flex()
            .flex_col()
            .gap_4()
            .child(div().flex().gap_4().child(network).child(racks))
            .child(both)
            .children(services)
            .children(floors)
            .child(guided)
    }

    fn render_points(&mut self, making: Making, window: &Window, cx: &mut Context<Self>) -> Div {
        let width = f32::from(window.viewport_size().width).min(1100.) * 0.94;
        self.rows.clear();
        let mut lines: Vec<AnyElement> = Vec::new();
        let mut index = 0;
        for group in std::mem::take(&mut self.groups) {
            if let Some(title) = group.title {
                let first = lines.is_empty();
                lines.push(div().when(!first, |el| el.pt_2()).child(eyebrow(title, cx)).into_any_element());
            }
            // Empty racks say little, so more of them stand in a row.
            let slim = matches!(group.title, Some(EMPTY | FLAT));
            let least = if slim {
                112.
            } else if making == Making::Network {
                214.
            } else if making == Making::Racks {
                138.
            } else {
                200.
            };
            let most = match making {
                _ if slim => 8,
                Making::Racks => 5,
                Making::Network => 4,
                Making::Both | Making::Services | Making::Floors => 3,
            };
            let across = ((width - 40.) / (least + 12.)).floor().clamp(1., most as f32) as usize;
            // Two even rows read better than one with a straggler below it.
            let across = if slim && across < group.choices.len() {
                across.min(group.choices.len().div_ceil(2))
            } else {
                across
            };
            for part in group.choices.chunks(across) {
                let mut row = Vec::new();
                let mut cells: Vec<AnyElement> = Vec::new();
                for &choice in part {
                    cells.push(self.render_point(index, choice, making, slim, window, cx).into_any_element());
                    row.push(index);
                    index += 1;
                }
                // A short last row keeps the width of the others.
                cells.extend((part.len()..across).map(|_| div().flex_1().min_w_0().into_any_element()));
                self.rows.push(row);
                lines.push(div().flex().flex_none().gap_3().children(cells).into_any_element());
            }
            self.groups.push(group);
        }
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .id("starts-list")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .p_5()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .children(lines),
            )
            .vertical_scrollbar(&self.scroll)
    }

    fn render_point(
        &self,
        index: usize,
        choice: Choice,
        making: Making,
        slim: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        let (border, ground, muted) = (theme.border, theme.muted.opacity(0.55), theme.muted_foreground);
        let short = window.viewport_size().height < px(700.);
        let tall = match making {
            _ if slim => 96.,
            Making::Racks if short => 150.,
            Making::Racks => 196.,
            Making::Both => 150.,
            Making::Services | Making::Floors => 200.,
            Making::Network => 118.,
        };
        // Racks in one group share a scale, so their sizes can be compared.
        let unit = |units: f64| (f64::from(tall) - 14.) / units;
        let picture = match choice {
            Choice::Template(template) => art::template(template.key),
            Choice::Ready(room) if making == Making::Both => div()
                .size_full()
                .flex()
                .child(div().flex_1().min_w_0().h_full().child(art::diagram_of(room)))
                .child(div().w(relative(0.4)).h_full().px_4().pt_3().child(art::room(room, 5.)))
                .into_any_element(),
            Choice::Ready(room) => {
                div().size_full().px_3().pt_2().child(art::room(room, 9.)).into_any_element()
            }
            Choice::Empty(kind) => {
                let flat = nexmap_rack::mounting::bracket(&kind.rack("")).is_some();
                let units = if flat { 24. } else { 48. };
                div().size_full().px_2().pt_2().child(art::empty(kind, unit(units))).into_any_element()
            }
            Choice::EmptyRoom => {
                div().size_full().px_2().pt_2().child(art::empty_room(unit(48.))).into_any_element()
            }
            Choice::Guided => div()
                .relative()
                .size_full()
                .child(art::template("small-office"))
                .child(
                    div()
                        .absolute()
                        .top_2()
                        .right_2()
                        .child(icon(Icon::Validate).size(px(18.)).text_color(Tone::Bad.colour(cx))),
                )
                .into_any_element(),
            Choice::Runs(example) => art::runs(example, cx),
            Choice::Blank | Choice::Make(_) => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(icon(Icon::NewFile).size(px(26.)).text_color(muted))
                .into_any_element(),
        };
        self.card(index, choice, window, cx)
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(div().h(px(tall)).flex_none().bg(ground).child(picture))
            .child(
                div()
                    .flex_1()
                    .px_3()
                    .py_2p5()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .border_t_1()
                    .border_color(border)
                    .child(
                        div()
                            .when(slim, |el| el.text_xs())
                            .when(!slim, |el| el.text_sm())
                            .font_weight(FontWeight::MEDIUM)
                            .child(choice.name()),
                    )
                    .child(
                        div()
                            .text_size(px(if slim { 11. } else { 12. }))
                            .line_height(px(if slim { 14. } else { 16. }))
                            .text_color(muted)
                            .child(choice.about(self.step)),
                    ),
            )
    }
}

impl Render for Starts {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (border, muted) = (cx.theme().border, cx.theme().muted_foreground);
        let (title, about) = match self.step {
            None => ("What would you like to make?", "You can add another side to it whenever you like."),
            Some(Making::Network) => {
                ("New network diagram", "Start empty, or from one that is close to yours.")
            }
            Some(Making::Racks) => {
                ("New rack design", "Start from one that is close to yours, or pick an empty rack.")
            }
            Some(Making::Both) => {
                ("New project with both", "The same gear stands in the racks and on the diagram.")
            }
            Some(Making::Services) => {
                ("What runs on your machines", "Start empty, or from one that is close to yours.")
            }
            Some(Making::Floors) => ("Where everything stands", "Start from the plan of a floor."),
        };
        let body = match self.step {
            None => div().flex_1().min_h_0().child(
                div()
                    .id("starts-question")
                    .size_full()
                    .overflow_y_scroll()
                    .child(self.render_question(window, cx)),
            ),
            Some(making) => self.render_points(making, window, cx),
        };
        let card = overlay::card("starts", title, cx)
            .key_context("Starts")
            .w(px(if self.step.is_none() { 960. } else { 1100. }))
            .when(self.step.is_some(), |el| {
                el.h(px(match self.step {
                    Some(Making::Both) => 570.,
                    Some(Making::Services) => 400.,
                    _ => 660.,
                }))
            })
            .flex()
            .flex_col()
            .on_action(cx.listener(|this, _: &Left, window, cx| this.step_by(-1, 0, window, cx)))
            .on_action(cx.listener(|this, _: &Right, window, cx| this.step_by(1, 0, window, cx)))
            .on_action(cx.listener(|this, _: &Up, window, cx| this.step_by(0, -1, window, cx)))
            .on_action(cx.listener(|this, _: &Down, window, cx| this.step_by(0, 1, window, cx)))
            .on_action(cx.listener(|this, _: &First, window, cx| this.go(0, window, cx)))
            .on_action(cx.listener(|this, _: &Last, window, cx| {
                this.go(this.handles.len().saturating_sub(1), window, cx);
            }))
            .on_action(cx.listener(|this, _: &Back, window, cx| this.back(window, cx)))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_3()
                    .pl_5()
                    .pr_4()
                    .py_4()
                    .border_b_1()
                    .border_color(border)
                    .when(self.step.is_some(), |el| {
                        el.child(
                            icon_button("starts-back", Icon::ArrowLeft, "Back to what to make")
                                .debug_selector(|| "starts-back".into())
                                .on_click(cx.listener(|this, _, window, cx| this.back(window, cx))),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .id("starts-title")
                                    .role(Role::Heading)
                                    .aria_label(title)
                                    .text_size(px(18.))
                                    .line_height(px(24.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .child(div().text_sm().text_color(muted).child(about)),
                    )
                    .child(
                        icon_button("starts-close", Icon::Close, "Close")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Dismissed))),
                    ),
            )
            .child(body);
        overlay::veil("starts-veil", card, &self.focus, cx)
    }
}

/// A ready-made room with its gear on the diagram as well, laid out to be read: no link runs
/// through a device, and none has an arrow, because a cable has no direction.
pub fn both_sides(ready: Ready, unit: LengthUnit) -> Option<Document> {
    let mut document = ready.on_both_sides(unit)?;
    let links: Vec<_> = document.links.ids().cloned().collect();
    for link in &links {
        document.links.update(link.as_str(), |l| l.arrow = Some(Arrow::None));
    }
    auto_layout(&mut document, None);
    route_round(&mut document, &links);
    Some(document)
}

/// A design for someone who has just said what they want to make, and for what.
pub fn first(making: Making, place: crate::intro::Place, unit: LengthUnit) -> (Document, Side) {
    use crate::intro::Place;
    let room = match place {
        Place::Home | Place::Learning | Place::Shop => "home-lab",
        Place::Office => "office-wall",
        Place::Campus => "edge-site",
        Place::DataCentre => "data-centre-row",
    };
    let document = match (making, rooms::room(room)) {
        (Making::Services, _) => match place {
            Place::Home | Place::Learning => Example::Home.document(),
            Place::Shop => crate::shell::starter(place),
            _ => Example::Office.document(),
        },
        (Making::Network | Making::Floors, _) | (_, None) => crate::shell::starter(place),
        (Making::Racks, Some(room)) => room.document(unit),
        (Making::Both, Some(room)) => {
            both_sides(Ready::Room(room), unit).unwrap_or_else(|| room.document(unit))
        }
    };
    (document, making.side())
}

#[cfg(test)]
mod tests {
    use super::{Arrow, LengthUnit, Ready, both_sides, rooms, route_round};

    #[test]
    fn a_diagram_made_from_racks_can_be_read() {
        let ready = rooms::ready().chain(rooms::ROOMS.iter().map(Ready::Room));
        for ready in ready {
            let Some(mut document) = both_sides(ready, LengthUnit::Metres) else { continue };
            assert!(document.links.iter().all(|l| l.arrow == Some(Arrow::None)), "{}", ready.key());
            assert_eq!(route_round(&mut document, &[]), (0, 0), "{}: links run through devices", ready.key());
        }
    }
}
