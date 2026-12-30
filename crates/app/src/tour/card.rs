//! The card of a tour, and the ring round what it points at.

use std::time::Duration;

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;

use super::{Act, Facts, Stands, Step, Tour, marks};
use crate::{
    assets::icon,
    audio::{self, Sound},
    home::pieces::KitScale,
    motion::{self, Beat, MotionExt as _},
    settings,
    shell::Side,
    theme::{SANS, Signal},
    ui::{Tone, eyebrow},
};

/// How long the reply stays before the next step comes: a moment, and time to read it.
fn reading(reply: &str) -> Duration {
    Duration::from_millis(1100 + 38 * reply.chars().count() as u64)
}

/// Between the card and what it points at.
const GAP: f32 = 14.;
/// Between the card and the edge of the window.
const EDGE: f32 = 12.;

pub enum TourEvent {
    /// A step has begun, so what it points at may have to be opened.
    Began,
    /// Do what the step asks for.
    Act(Act),
    /// At the end, or given up.
    Over,
}

pub struct TourCard {
    tour: &'static Tour,
    steps: Vec<&'static Step>,
    at: usize,
    /// How things were when the step began.
    before: Option<Facts>,
    now: Facts,
    done: bool,
    /// The window for typing in a list was open during this step.
    typing: bool,
    /// It is over a design that will be thrown away.
    sample: bool,
    /// Something else has the person's attention, or their hands are full.
    aside: bool,
    /// Where it stood last. It stays there while it says that something is done, as what it
    /// pointed at may have gone, and what came of it should be in sight.
    stood: Option<Point<Pixels>>,
    pub(super) focus: FocusHandle,
    going_on: Task<()>,
}

impl EventEmitter<TourEvent> for TourCard {}

impl Focusable for TourCard {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TourCard {
    pub fn new(tour: &'static Tour, sample: bool, cx: &mut Context<Self>) -> Self {
        // Whoever has Lifelines off is not shown it by a tour of something else.
        let all = tour.side == Side::Services || settings::with(cx, |s| s.services);
        Self {
            tour,
            steps: tour.steps.iter().filter(|step| all || !step.is_of_lifelines()).collect(),
            at: 0,
            before: None,
            now: Facts::default(),
            done: false,
            typing: false,
            sample,
            aside: false,
            stood: None,
            focus: cx.focus_handle().tab_stop(true),
            going_on: Task::ready(()),
        }
    }

    pub fn tour(&self) -> &'static Tour {
        self.tour
    }

    /// The step it is at, counting from 0.
    pub fn at(&self) -> usize {
        self.at
    }

    pub fn step(&self) -> Option<&'static Step> {
        self.steps.get(self.at).copied()
    }

    pub fn is_done(&self) -> bool {
        self.done
    }

    pub fn is_aside(&self) -> bool {
        self.aside
    }

    /// Takes in how things are, before a frame is drawn. The step that is done says so for a
    /// moment, and then the next one comes.
    pub(super) fn follow(&mut self, mut now: Facts, aside: bool, cx: &mut Context<Self>) {
        self.typing |= now.typing_open;
        now.typed = self.typing && !now.typing_open;
        (self.now, self.aside) = (now, aside);
        let before = *self.before.get_or_insert(now);
        let trying = self.step().and_then(|s| s.try_it.as_ref());
        if let Some(t) = trying.filter(|t| !self.done && (t.done)(&before, &now)) {
            self.done = true;
            let stays = reading(t.reply);
            audio::play(Sound::Success, cx);
            // The last one stays: there is no hurry to leave. So does one that opened a list,
            // which is there to be read.
            if self.at + 1 == self.steps.len() || now.checks_open && !before.checks_open {
                return;
            }
            self.going_on = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(stays).await;
                let _ = this.update(cx, |this, cx| this.go(1, cx));
            });
        }
    }

    pub fn go(&mut self, by: isize, cx: &mut Context<Self>) {
        let to = self.at.saturating_add_signed(by);
        self.going_on = Task::ready(());
        if to >= self.steps.len() {
            return cx.emit(TourEvent::Over);
        }
        if to != self.at {
            (self.at, self.before, self.done, self.stood) = (to, None, false, None);
            self.typing = false;
            cx.emit(TourEvent::Began);
            cx.notify();
        }
    }

    /// What it points at now.
    fn target(&self, cx: &App) -> Option<(&'static str, Bounds<Pixels>)> {
        self.step()?.at.iter().find_map(|id| Some((*id, marks::found(id, cx)?)))
    }

    /// Where the card goes, from the top left of the window's own area, and the side of it
    /// that what it points at is on.
    fn place(&self, whole: Bounds<Pixels>, card: Size<Pixels>, cx: &App) -> (Point<Pixels>, Option<Edge>) {
        let (wide, tall) = (f32::from(whole.size.width), f32::from(whole.size.height));
        let (w, h) = (f32::from(card.width), f32::from(card.height));
        let within = |x: f32, y: f32| {
            let x = x.clamp(EDGE, (wide - w - EDGE).max(EDGE));
            point(px(x), px(y.clamp(EDGE, (tall - h - EDGE).max(EDGE))))
        };
        // Gear that waits for its place is dragged from its list, whatever the step is about.
        let clear = |at: Point<Pixels>| {
            let card = Bounds { origin: whole.origin + at, size: card };
            marks::found("rack-unplaced", cx).is_none_or(|list| !list.intersects(&card))
        };
        // Over the wider of the panels at the sides, level with the top of the drawing.
        let away = || match marks::found("tour-stage", cx) {
            Some(stage) => {
                let (before, after) = (stage.left() - whole.left(), whole.right() - stage.right());
                let y = f32::from(stage.top() - whole.top()) + 56.;
                let sides = if before > after { [0., wide] } else { [wide, 0.] };
                // But never over what it is about.
                let hides = |at: Point<Pixels>| {
                    let card = Bounds { origin: whole.origin + at, size: card };
                    self.target(cx).is_some_and(|(_, target)| target.intersects(&card)) || !clear(at)
                };
                let [first, second] = sides.map(|x| within(x, y));
                if hides(first) && !hides(second) { second } else { first }
            }
            None => within(wide, tall),
        };
        let stands = self.step().map_or(Stands::Away, |step| step.stands);
        let Some((_, target)) = self.target(cx).filter(|_| stands != Stands::Away) else {
            return (away(), None);
        };
        let at = target.origin - whole.origin;
        let (left, top) = (f32::from(at.x), f32::from(at.y));
        let (right, bottom) = (left + f32::from(target.size.width), top + f32::from(target.size.height));
        let (middle, centre) = ((left + right) / 2., (top + bottom) / 2.);
        // A tall thing is pointed at near its top, where its name is.
        let centre = centre.min(top + 90.);
        let room = [
            (Edge::Left, wide - right, right + GAP, centre - 40.),
            (Edge::Right, left, left - GAP - w, centre - 40.),
            (Edge::Top, tall - bottom, middle - w / 2., bottom + GAP),
            (Edge::Bottom, top, middle - w / 2., top - GAP - h),
        ];
        let fits = |edge: Edge, room: f32| {
            room >= GAP + EDGE + if matches!(edge, Edge::Left | Edge::Right) { w } else { h }
        };
        // A low, wide thing such as a bar has its card above or below.
        let flat = target.size.width > target.size.height * 1.6 || bottom - top < 48.;
        let order = match stands {
            Stands::Left => [1, 0, 2, 3],
            _ if flat => [2, 3, 0, 1],
            _ => [0, 1, 2, 3],
        };
        let best =
            order.into_iter().filter_map(|i| room.get(i)).find(|r| fits(r.0, r.1) && clear(within(r.2, r.3)));
        match best {
            Some(&(edge, _, x, y)) => (within(x, y), Some(edge)),
            None => (away(), None),
        }
    }
}

/// The side of the card that points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

/// The tip of the card, towards the middle of what it points at.
fn tip(edge: Edge, towards: Point<Pixels>, cx: &App) -> impl IntoElement {
    let (fill_with, line) = (cx.theme().popover, Signal::of(cx).spark);
    canvas(
        |_, _, _| (),
        move |card, (), window, _| {
            const HALF: f32 = 7.;
            let (from, to) = (card.origin, card.bottom_right());
            let keep = |at: Pixels, low: Pixels, high: Pixels| at.max(low + px(16.)).min(high - px(16.));
            let (x, y) = (keep(towards.x, from.x, to.x), keep(towards.y, from.y, to.y));
            let half = px(HALF);
            let points = match edge {
                Edge::Left => [point(from.x, y - half), point(from.x - half, y), point(from.x, y + half)],
                Edge::Right => [point(to.x, y - half), point(to.x + half, y), point(to.x, y + half)],
                Edge::Top => [point(x - half, from.y), point(x, from.y - half), point(x + half, from.y)],
                Edge::Bottom => [point(x - half, to.y), point(x, to.y + half), point(x + half, to.y)],
            };
            let [a, b, c] = points;
            let mut path = PathBuilder::fill();
            path.move_to(a);
            path.line_to(b);
            path.line_to(c);
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, fill_with);
            }
            let mut path = PathBuilder::stroke(px(1.));
            path.move_to(a);
            path.line_to(b);
            path.line_to(c);
            if let Ok(path) = path.build() {
                window.paint_path(path, line);
            }
        },
    )
    .absolute()
    .inset_0()
}

impl Render for TourCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(step) = self.step().filter(|_| !self.aside) else { return div().into_any_element() };
        let whole = marks::found("tour-window", cx)
            .unwrap_or(Bounds { origin: Point::default(), size: window.viewport_size() });
        let measured = marks::found("tour-card", cx).map(|b| b.size);
        let size = measured.unwrap_or(size(px(300.), px(190.)));
        let target = self.target(cx);
        let (at, edge) = match self.stood.filter(|_| self.done) {
            Some(stood) => (stood, None),
            None => self.place(whole, size, cx),
        };
        if measured.is_some() {
            self.stood = Some(at);
        }
        let (count, here) = (self.steps.len(), self.at + 1);
        let last = here == count;
        let theme = cx.theme();
        let (muted, ring, spark) = (theme.muted_foreground, theme.ring, Signal::of(cx).spark);
        let good = Tone::Good.colour(cx);
        let done = self.done;
        let trying = step.try_it.as_ref();

        let dots = (1..=count).map(|n| {
            div().size(px(6.)).rounded_full().bg(if n == here { spark } else { muted.opacity(0.35) })
        });
        let said = match trying {
            Some(t) => format!("{} {} {}", step.title, step.text, t.says(&self.now)),
            None => format!("{} {}", step.title, step.text),
        };
        let card = div()
            .id("tour-card")
            .role(Role::Status)
            .aria_label(format!("{}, step {here} of {count}. {said}", self.tour.name))
            .track_focus(&self.focus)
            .occlude()
            .w(rems(21.4))
            .max_w(px((f32::from(whole.size.width) - EDGE * 2.).max(200.)))
            .p_3p5()
            .flex()
            .flex_col()
            .gap_2()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(spark)
            .bg(theme.popover)
            .shadow_lg()
            .text_color(theme.foreground)
            .font_family(SANS)
            .text_sm()
            .focus_visible(|el| el.border_color(ring))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                // Enter on a button in it is for that button.
                if event.keystroke.key == "enter" && this.focus.is_focused(window) {
                    this.go(1, cx);
                    cx.stop_propagation();
                }
            }))
            .child(eyebrow(self.tour.name, cx))
            // Yours looks different, and whoever looks for it here gets a fright.
            .when(self.sample && here == 1 && !step.text.contains("sample"), |el| {
                el.child(
                    div()
                        .debug_selector(|| "tour-sample".into())
                        .text_xs()
                        .text_color(muted)
                        .child("On a sample project. Yours waits behind it, as you left it."),
                )
            })
            .child(div().text_base().font_weight(FontWeight::SEMIBOLD).child(step.title))
            .child(div().line_height(relative(1.45)).text_color(muted).child(step.text))
            .children(trying.map(|t| {
                let act = t.act;
                div()
                    .flex()
                    .items_start()
                    .gap_2()
                    .p_2()
                    .rounded(theme.radius)
                    .bg(if done { good.opacity(0.1) } else { theme.muted })
                    .child(
                        icon(if done { Icon::Success } else { Icon::Select })
                            .size(px(15.))
                            .mt(px(2.))
                            .flex_none()
                            .text_color(if done { good } else { spark }),
                    )
                    .child(div().flex_1().min_w_0().line_height(relative(1.4)).child(if done {
                        t.reply
                    } else {
                        t.says(&self.now)
                    }))
                    .when(!done, |el| {
                        el.child(
                            Button::new("tour-act")
                                .debug_selector(|| "tour-act".into())
                                .ghost()
                                .xsmall()
                                .flex_none()
                                .label("Show me")
                                .on_click(cx.listener(move |_, _, _, cx| cx.emit(TourEvent::Act(act)))),
                        )
                    })
            }))
            .child(
                div()
                    .pt_1()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1p5()
                    .child(div().flex().items_center().gap_1p5().children(dots))
                    .child(div().flex_1())
                    .when(!last, |el| {
                        el.child(
                            Button::new("tour-skip")
                                .debug_selector(|| "tour-skip".into())
                                .ghost()
                                .small()
                                .label("Skip the tour")
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(TourEvent::Over))),
                        )
                    })
                    .when(here > 1, |el| {
                        el.child(
                            Button::new("tour-back")
                                .debug_selector(|| "tour-back".into())
                                .ghost()
                                .small()
                                .label("Back")
                                .on_click(cx.listener(|this, _, _, cx| this.go(-1, cx))),
                        )
                    })
                    .child(
                        Button::new("tour-next")
                            .debug_selector(|| "tour-next".into())
                            .primary()
                            .small()
                            .label(match (last, self.sample) {
                                (false, _) => "Next",
                                (true, true) => "Back to my work",
                                (true, false) => "Finish",
                            })
                            .tooltip(if last {
                                "Ends the tour (Alt+Enter)"
                            } else {
                                "The next step (Alt+Enter)"
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.go(1, cx))),
                    ),
            );

        // Beside what it is about, so that the eye finds it first.
        let ring_at = target.map(|(_, b)| {
            let at = b.origin - whole.origin;
            div()
                .absolute()
                .left(at.x - px(4.))
                .top(at.y - px(4.))
                .w(b.size.width + px(8.))
                .h(b.size.height + px(8.))
                .rounded(px(7.))
                .border_2()
                .border_color(spark)
        });
        let centre = target.map(|(_, b)| b.center());
        let tip = edge.zip(centre).map(|(edge, centre)| tip(edge, centre, cx));
        // What was found is from the frame before this. If anything has moved, look again.
        let (this, step_at) = (cx.weak_entity(), step.at);
        let used = (target.map(|t| t.1), measured, whole);
        let check = canvas(
            |_, _, _| (),
            move |_, (), window, cx| {
                let near = |a: Option<Bounds<Pixels>>, b: Option<Bounds<Pixels>>| match (a, b) {
                    (Some(a), Some(b)) => {
                        let off = |x: Pixels, y: Pixels| f32::from(x - y).abs() > 0.5;
                        !(off(a.left(), b.left())
                            || off(a.top(), b.top())
                            || off(a.right(), b.right())
                            || off(a.bottom(), b.bottom()))
                    }
                    (None, None) => true,
                    _ => false,
                };
                let there = step_at.iter().find_map(|id| marks::drawing(id, cx));
                let card = marks::drawing("tour-card", cx).map(|b| b.size);
                if !near(used.0, there)
                    || card != used.1
                    || !near(Some(used.2), marks::drawing("tour-window", cx))
                {
                    let this = this.clone();
                    motion::next_frame(window, move |_, cx| {
                        let _ = this.update(cx, |_, cx| cx.notify());
                    });
                }
            },
        )
        .absolute()
        .size_0();
        let arriving = SharedString::from(format!("{}-{here}", self.tour.key));
        let card = div()
            .absolute()
            .left(at.x)
            .top(at.y)
            // Not before its size is known, or it would jump into place.
            .when(measured.is_none(), |el| el.opacity(0.))
            .child(card)
            .child(marks::mark("tour-card"))
            .children(tip);
        KitScale(
            div()
                .absolute()
                .inset_0()
                .child(marks::mark("tour-window"))
                .children(ring_at.map(|ring| {
                    let id = ElementId::Name(format!("ring-{arriving}").into());
                    ring.comes(id, Beat::Open, |el, way| el.opacity(way.clear))
                }))
                .child(card)
                .child(check)
                .into_any_element(),
        )
        .into_any_element()
    }
}
