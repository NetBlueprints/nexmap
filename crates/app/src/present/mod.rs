//! The design on the whole screen, to show to other people. Nothing in it can be
//! changed: it is drawn from a copy, and takes no tools.

#[cfg(feature = "frames")]
mod shots;

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_ground::plans;
use nexmap_model::{CanvasObject, Document, Id, Projection, View};
use nexmap_rack::Side;
use nexmap_running::plan::Arranged;
#[cfg(feature = "frames")]
pub use shots::shots;

use crate::{
    assets::icon,
    audio::{self, Sound},
    editor::{Canvas, Session},
    ground::Floors,
    home::pieces::{KitScale, quiet},
    keys,
    logo::Followed,
    rack::Racks,
    running::{plan::PlanSlide, rooms::Rooms, sheet::SheetView},
    theme::{MONO, SANS, Signal},
    ui::eyebrow,
};

actions!(present, [Next, Previous, First, Last, Flip, Leave]);

/// Sets up the keys for presenting. Call once, at start-up.
pub fn init(cx: &mut App) {
    keys::bind(
        cx,
        "Presentation",
        [
            ("right", Box::new(Next)),
            ("down", Box::new(Next)),
            ("space", Box::new(Next)),
            ("enter", Box::new(Next)),
            ("pagedown", Box::new(Next)),
            ("left", Box::new(Previous)),
            ("up", Box::new(Previous)),
            ("backspace", Box::new(Previous)),
            ("pageup", Box::new(Previous)),
            ("home", Box::new(First)),
            ("end", Box::new(Last)),
            ("f", Box::new(Flip)),
            ("escape", Box::new(Leave)),
        ],
    );
}

/// The presentation is over.
pub struct Left;

/// One thing to show.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// The whole diagram.
    Diagram,
    View(Id),
    /// A rack, by its place in the row.
    Rack(usize),
    /// All of it on one sheet.
    Sheet,
    /// What runs on the machines.
    Plan(Arranged),
    /// The same as rooms, a few at a time.
    Rooms(usize),
    /// Where things stand.
    Floor(Id),
}

/// What to begin with.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Begin {
    #[default]
    Diagram,
    Rack(Id),
    Sheet,
    Plan(Arranged),
    Rooms(usize),
    Floor(Id),
}

/// Rooms are for looking round, not for every one of a hundred.
const ROOMS: usize = 6;

pub struct Presentation {
    title: SharedString,
    steps: Vec<Step>,
    names: Vec<SharedString>,
    at: usize,
    /// How the diagram stood when the presentation began.
    plain: View,
    /// The size of the canvas the saved views were kept in.
    seen: Option<(f64, f64)>,
    session: Entity<Session>,
    canvas: Entity<Canvas>,
    racks: Racks,
    /// Where something runs on the machines.
    plan: Option<Entity<PlanSlide>>,
    /// Where there is anything to put on it.
    sheet: Option<Entity<SheetView>>,
    rooms: Option<Entity<Rooms>>,
    /// Where there is a floor.
    floors: Option<Entity<Floors>>,
    side: Side,
    logo: Followed,
    focus: FocusHandle,
}

impl EventEmitter<Left> for Presentation {}

impl Focusable for Presentation {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Presentation {
    /// Shows a design. `projection` is how its diagram is drawn now, `seen` the size of
    /// the canvas it is drawn on.
    pub fn new(
        document: &Document,
        projection: Projection,
        seen: Option<(f64, f64)>,
        begin: &Begin,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let racks = Racks::new(document);
        // Notes on a rack's own drawing are not on the diagram.
        let drawn = document.is_drawn();
        let mut steps = Vec::new();
        let mut names: Vec<SharedString> = Vec::new();
        let runs = !document.services.is_empty();
        let others = !racks.ids().is_empty() || runs || !document.floor_plans.is_empty();
        // Symbols without a line between them tell nobody anything, so they come after what does,
        // unless it is the diagram that somebody shows.
        let is_joined =
            !document.links.is_empty() || document.objects.iter().any(CanvasObject::is_on_diagram);
        let last = others && !is_joined && *begin != Begin::Diagram;
        let diagram = |steps: &mut Vec<Step>, names: &mut Vec<SharedString>| {
            steps.push(Step::Diagram);
            names.push("Whole diagram".into());
        };
        if (drawn || !others) && !last {
            diagram(&mut steps, &mut names);
        }
        for view in document.views.iter() {
            steps.push(Step::View(view.id.clone()));
            names.push(view.name.clone().into());
        }
        for (i, id) in racks.ids().iter().enumerate() {
            let name = document.racks.get(id.as_str()).map(|r| r.name.clone()).unwrap_or_default();
            steps.push(Step::Rack(i));
            names.push(name.into());
        }
        for plan in plans::in_order(document) {
            steps.push(Step::Floor(plan.id.clone()));
            names.push(plans::told_apart(document, plan).into());
        }
        let mut plain = View::new("");
        plain.hidden_layers = document.layers.iter().filter(|l| !l.visible).map(|l| l.id.clone()).collect();
        plain.projection = Some(projection);
        // A design of its own, so nothing done here can reach the real one.
        let session = cx.new(|_| Session::new(document.clone()));
        let canvas = cx.new(|cx| Canvas::new(session.clone(), cx));
        // For those who use what runs on the machines, all of it on one sheet as well.
        let sheet = runs.then(|| cx.new(|cx| SheetView::to_show(session.clone(), window, cx)));
        if sheet.is_some() {
            steps.push(Step::Sheet);
            names.push("The whole design".into());
        }
        let (mut plan, mut rooms) = (None, None);
        if runs {
            // As it is on the screen now, or else by machine.
            let way = if let Begin::Plan(way) = begin { *way } else { Arranged::ByMachine };
            steps.push(Step::Plan(way));
            names.push("What runs where".into());
            plan = Some(cx.new(|_| PlanSlide::new(document, way)));
            let shown = cx.new(|cx| Rooms::to_show(session.clone(), cx));
            let looks = shown.read(cx).names();
            for (i, name) in looks.into_iter().enumerate().take(ROOMS) {
                steps.push(Step::Rooms(i));
                names.push(if name.is_empty() { "As rooms".into() } else { name });
            }
            rooms = Some(shown);
        }
        if drawn && last {
            diagram(&mut steps, &mut names);
        }
        let floors = (!document.floor_plans.is_empty())
            .then(|| cx.new(|cx| Floors::to_show(session.clone(), window, cx)));
        let first = match begin {
            Begin::Diagram => None,
            Begin::Rack(id) => racks.ids().iter().position(|r| r == id).map(Step::Rack),
            Begin::Sheet => Some(Step::Sheet),
            Begin::Plan(way) => Some(Step::Plan(*way)),
            Begin::Rooms(i) => Some(Step::Rooms(*i)),
            Begin::Floor(id) => Some(Step::Floor(id.clone())),
        };
        let at = first.and_then(|first| steps.iter().position(|s| *s == first)).unwrap_or(0);
        let mut this = Self {
            title: document.project.name.clone().into(),
            steps,
            names,
            at,
            plain,
            seen,
            session,
            canvas,
            racks,
            plan,
            sheet,
            rooms,
            floors,
            side: Side::Front,
            logo: Followed::default(),
            focus: cx.focus_handle(),
        };
        this.show(cx);
        this
    }

    pub fn step(&self) -> Option<&Step> {
        self.steps.get(self.at)
    }

    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// The copy being shown.
    pub fn document<'a>(&self, cx: &'a App) -> &'a Document {
        self.session.read(cx).document()
    }

    /// Goes to a step, or as near as there is.
    pub fn go_to(&mut self, step: usize, cx: &mut Context<Self>) {
        let step = step.min(self.steps.len().saturating_sub(1));
        if step != self.at {
            self.at = step;
            audio::play(Sound::Toggle, cx);
            self.show(cx);
        }
    }

    /// Shows the plans of floors at once, as they are drawn for the screen already.
    pub fn begin_like(&mut self, open: &Entity<Floors>, cx: &mut Context<Self>) {
        if let Some(own) = &self.floors {
            own.update(cx, |own, cx| own.begin_like(open.read(cx)));
        }
    }

    fn show(&mut self, cx: &mut Context<Self>) {
        let view = match self.step() {
            Some(Step::Diagram) => Some((self.plain.clone(), true)),
            Some(Step::View(id)) => {
                self.session.read(cx).document().views.get(id.as_str()).cloned().map(|v| (v, false))
            }
            _ => None,
        };
        if let (Some(Step::Rooms(i)), Some(rooms)) = (self.step().cloned(), &self.rooms) {
            rooms.update(cx, |rooms, cx| rooms.go(i, cx));
        }
        if let (Some(Step::Floor(id)), Some(floors)) = (self.step().cloned(), &self.floors) {
            floors.update(cx, |floors, cx| floors.present(&id, cx));
        }
        if let (Some(Step::Plan(_)), Some(plan)) = (self.step(), &self.plan) {
            plan.update(cx, |plan, _| plan.fit());
        }
        if let Some((view, whole)) = view {
            self.session.update(cx, |session, cx| session.show_layers(&view, cx));
            let seen = self.seen;
            self.canvas.update(cx, |canvas, cx| {
                canvas.show_view(&view, seen, cx);
                if whole {
                    canvas.fit(cx);
                }
            });
        }
        cx.notify();
    }

    fn by(&mut self, by: isize, cx: &mut Context<Self>) {
        self.go_to(self.at.saturating_add_signed(by), cx);
    }

    fn is_rack(&self) -> bool {
        matches!(self.step(), Some(Step::Rack(_)))
    }

    fn flip(&mut self, cx: &mut Context<Self>) {
        if self.is_rack() {
            self.side = self.side.opposite();
            cx.notify();
        }
    }

    fn bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let document = self.session.read(cx).document().clone();
        let logo = self.logo.badge("present-logo", &document, cx.theme().background, (130., 30.), window, cx);
        let (border, muted, page) = (cx.theme().border, cx.theme().muted_foreground, cx.theme().background);
        let spark = Signal::of(cx).spark;
        let (at, many) = (self.at, self.steps.len());
        let turn = |id: &'static str, glyph: Icon, name: &'static str, off: bool, by: isize| {
            Button::new(id)
                .ghost()
                .small()
                .icon(icon(glyph))
                .tooltip(name)
                .when(off, |b| component::Disableable::disabled(b, true))
                .on_click(cx.listener(move |this, _, _, cx| this.by(by, cx)))
        };
        let kind = match self.step() {
            Some(Step::View(_)) => "View",
            Some(Step::Rack(_)) if self.side == Side::Rear => "Rack, rear",
            Some(Step::Rack(_)) => "Rack, front",
            Some(Step::Sheet) => "Sheet",
            Some(Step::Plan(_)) => crate::running::name(),
            Some(Step::Rooms(_)) => "Rooms",
            Some(Step::Floor(_)) => crate::ground::name(),
            _ => "Diagram",
        };
        div()
            .relative()
            .flex_none()
            .h(px(52.))
            .px_5()
            .flex()
            .items_center()
            .gap_4()
            .bg(page)
            .border_t_1()
            .border_color(border)
            // How far along we are, as a line that follows the edge.
            .when(many > 1, |el| {
                let done = (at + 1) as f32 / many as f32;
                el.child(div().absolute().left_0().top_0().h(px(2.)).w(relative(done)).bg(spark))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(div().flex_none().child(eyebrow(kind, cx)))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.names.get(at).cloned().unwrap_or_default()),
                    ),
            )
            .when(many > 1, |el| {
                el.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_1()
                        .child(turn("present-previous", Icon::ArrowLeft, "Previous", at == 0, -1))
                        .child(
                            div()
                                .w(px(64.))
                                .text_center()
                                .font_family(MONO)
                                .text_xs()
                                .text_color(muted)
                                .child(format!("{} / {many}", at + 1)),
                        )
                        .child(turn("present-next", Icon::ArrowRight, "Next", at + 1 == many, 1)),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_4()
                    .child(quiet(self.title.clone(), cx).min_w_0().truncate())
                    .children(logo)
                    .when(self.is_rack(), |el| {
                        el.child(
                            Button::new("present-flip")
                                .ghost()
                                .small()
                                .icon(icon(Icon::Rotate))
                                .tooltip("See the other side")
                                .on_click(cx.listener(|this, _, _, cx| this.flip(cx))),
                        )
                    })
                    .child(
                        Button::new("present-leave")
                            .outline()
                            .small()
                            .label("Leave")
                            .tooltip_with_action("Leave", &Leave, Some("Presentation"))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Left))),
                    ),
            )
    }
}

impl Render for Presentation {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let words = format!(
            "{}, {} of {}",
            self.names.get(self.at).cloned().unwrap_or_default(),
            self.at + 1,
            self.steps.len()
        );
        let picture = match self.step() {
            Some(Step::Rack(i)) => self.racks.picture(*i, self.side).into_any_element(),
            Some(Step::Sheet) => div().size_full().flex().children(self.sheet.clone()).into_any_element(),
            Some(Step::Plan(_)) => div().size_full().children(self.plan.clone()).into_any_element(),
            Some(Step::Rooms(_)) => div().size_full().flex().children(self.rooms.clone()).into_any_element(),
            Some(Step::Floor(_)) => div().size_full().children(self.floors.clone()).into_any_element(),
            _ => self.canvas.clone().into_any_element(),
        };
        let canvas = self.canvas.clone();
        let (plan, rooms, sheet) = (self.plan.clone(), self.rooms.clone(), self.sheet.clone());
        let floors = self.floors.clone();
        let step = self.step().cloned();
        KitScale(
            div()
                .id("presentation")
                .debug_selector(|| "presentation".into())
                .key_context("Presentation")
                .track_focus(&self.focus)
                .role(gpui_kit::Role::Group)
                .aria_label(words)
                .size_full()
                .flex()
                .flex_col()
                .bg(cx.theme().background)
                .text_color(cx.theme().foreground)
                .font_family(SANS)
                .text_sm()
                .on_action(cx.listener(|this, _: &Next, _, cx| this.by(1, cx)))
                .on_action(cx.listener(|this, _: &Previous, _, cx| this.by(-1, cx)))
                .on_action(cx.listener(|this, _: &First, _, cx| this.go_to(0, cx)))
                .on_action(cx.listener(|this, _: &Last, _, cx| this.go_to(usize::MAX, cx)))
                .on_action(cx.listener(|this, _: &Flip, _, cx| this.flip(cx)))
                .on_action(cx.listener(|_, _: &Leave, _, cx| cx.emit(Left)))
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .child(picture)
                        // A pane of glass: the pointer can look closer, and touch nothing.
                        .child(
                            div()
                                .id("glass")
                                .absolute()
                                .inset_0()
                                .occlude()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.focus.focus(window, cx);
                                    this.by(1, cx);
                                }))
                                .on_scroll(move |event: &ScrollEvent, _, cx| match step {
                                    Some(Step::Rack(_)) => {}
                                    Some(Step::Sheet) => {
                                        if let Some(sheet) = &sheet {
                                            sheet.update(cx, |sheet, cx| sheet.scroll(event, cx));
                                        }
                                    }
                                    Some(Step::Plan(_)) => {
                                        if let Some(plan) = &plan {
                                            plan.update(cx, |plan, cx| plan.scroll(event, cx));
                                        }
                                    }
                                    Some(Step::Rooms(_)) => {
                                        if let Some(rooms) = &rooms {
                                            rooms.update(cx, |rooms, cx| rooms.scroll(event, cx));
                                        }
                                    }
                                    Some(Step::Floor(_)) => {
                                        if let Some(floors) = &floors {
                                            floors.update(cx, |floors, cx| floors.scroll(event, cx));
                                        }
                                    }
                                    _ => canvas.update(cx, |canvas, cx| canvas.scroll(event, cx)),
                                }),
                        ),
                )
                .child(self.bar(window, cx))
                .into_any_element(),
        )
    }
}
