use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{
    component::{
        input::{Input, InputEvent, InputState},
        *,
    },
    prelude::FluentBuilder as _,
    *,
};

use super::{
    paint::{Frame, paint},
    scene::{Network, beat, cues, ease_in_out, ease_out, ramp},
};
use crate::{
    audio::{self, Sound},
    start::Making,
    theme::{MONO, SANS},
};

/// How long the spark must be held.
const CHARGE: f32 = 0.9;
/// Longest name kept, in characters.
const NAME_LIMIT: usize = 60;

actions!(intro, [Advance, Back, Skip]);

/// What the person told us. It stays on this computer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choices {
    pub name: String,
    pub making: Making,
    pub place: Place,
    pub look: Look,
    pub quiet: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    Home,
    Office,
    Campus,
    DataCentre,
    Learning,
}

impl Place {
    /// The word stored for this choice.
    pub fn word(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Office => "office",
            Self::Campus => "campus",
            Self::DataCentre => "data-centre",
            Self::Learning => "learning",
        }
    }

    const ALL: [Self; 5] = [Self::Home, Self::Office, Self::Campus, Self::DataCentre, Self::Learning];

    fn words(self, making: Making) -> (&'static str, &'static str) {
        let racks = making == Making::Racks;
        let pick = |network, rack| if racks { rack } else { network };
        match self {
            Self::Home => {
                ("A home", pick("Wi-Fi, a few computers, maybe a lab", "A small cabinet on the wall"))
            }
            Self::Office => {
                ("An office", pick("Switches, phones, printers, guests", "A wall rack in a cupboard"))
            }
            Self::Campus => (
                "Several sites",
                pick("Buildings, floors, links between them", "A small rack at each of them"),
            ),
            Self::DataCentre => {
                ("A data centre", pick("Rows, power, cabling, spines", "A row of full-size racks"))
            }
            Self::Learning => ("I am learning", "Start small and see how it works"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    Light,
    #[default]
    Dark,
    System,
}

impl Look {
    /// The word stored for this choice.
    pub fn word(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }

    /// Reads a stored word. Anything unknown follows the system.
    pub fn from_word(word: &str) -> Self {
        Self::ALL.into_iter().find(|look| look.word() == word).unwrap_or(Self::System)
    }

    const ALL: [Self; 3] = [Self::Light, Self::Dark, Self::System];

    fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::Light => ("Light", "Ink on paper"),
            Self::Dark => ("Dark", "Easy at night"),
            Self::System => ("Match my system", "Follows your computer"),
        }
    }
}

const QUESTIONS: usize = 4;

/// What to make, as the opening words it.
fn making_words(making: Making) -> (&'static str, &'static str) {
    match making {
        Making::Network => ("A network diagram", "What is connected to what"),
        Making::Racks => ("A rack design", "Gear in racks, with power and cables"),
        Making::Both => ("Both together", "One project, seen from two sides"),
    }
}

/// Sent once, when the opening is over or skipped.
pub struct Finished(pub Choices);

/// A fixed instant, for drawing the opening off screen.
#[derive(Clone, Copy)]
pub enum Moment {
    Waiting { clock: f32, charge: f32 },
    Woken(f32),
    Question(usize),
}

pub struct Intro {
    network: Rc<Network>,
    /// Sounds still to come, soonest last.
    cues: Vec<(f32, Sound)>,
    opened: Instant,
    /// Set while the spark is held.
    holding: Option<Instant>,
    /// Charge left when the spark was let go, and when. It drains away.
    released: (f32, Instant),
    woken: Option<Instant>,
    asked: Option<Instant>,
    question: usize,
    question_at: Instant,
    choices: Choices,
    name: Entity<InputState>,
    focus: FocusHandle,
    frozen: Option<Moment>,
    finished: bool,
    _name_events: Subscription,
}

impl EventEmitter<Finished> for Intro {}

impl Focusable for Intro {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Intro {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.bind_keys([
            KeyBinding::new("enter", Advance, Some("Intro")),
            KeyBinding::new("space", Advance, Some("Intro && !Input")),
            KeyBinding::new("alt-left", Back, Some("Intro")),
            KeyBinding::new("escape", Skip, Some("Intro")),
        ]);
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Your name, or a nickname"));
        let events = cx.subscribe_in(&name, window, |this, input, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                this.choices.name = input.read(cx).value().trim().chars().take(NAME_LIMIT).collect();
                cx.notify();
            }
        });
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        audio::with(cx, |player| player.prepare());
        let network = Network::grow(7, 110);
        let now = Instant::now();
        let mut this = Self {
            cues: cues(&network).into_iter().rev().collect(),
            network: Rc::new(network),
            opened: now,
            holding: None,
            released: (0., now),
            woken: None,
            asked: None,
            question: 0,
            question_at: now,
            choices: Choices::default(),
            name,
            focus,
            frozen: None,
            finished: false,
            _name_events: events,
        };
        if cx.reduce_motion() {
            this.settle(window, cx);
        }
        this
    }

    pub fn frozen(moment: Moment, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self::new(window, cx);
        if let Moment::Question(question) = moment {
            this.question = question;
        }
        this.frozen = Some(moment);
        this
    }

    /// Starts from answers given before, for someone seeing the opening again.
    pub fn remember(&mut self, name: &str, look: Look, window: &mut Window, cx: &mut Context<Self>) {
        (self.choices.name, self.choices.look) = (name.to_owned(), look);
        self.name.update(cx, |input, cx| input.set_value(name.to_owned(), window, cx));
    }

    pub fn choices(&self) -> &Choices {
        &self.choices
    }

    /// The question being asked, counting from 0.
    pub fn question(&self) -> usize {
        self.question
    }

    /// Plays whatever has come due. After a long stall, stale pings are dropped.
    fn play_cues(&mut self, cx: &App) {
        let Some(t) = self.woken.map(|at| at.elapsed().as_secs_f32()) else { return };
        while let Some((at, sound)) = self.cues.pop_if(|(at, _)| *at <= t) {
            if t - at < 0.25 {
                audio::play(sound, cx);
            }
        }
    }

    /// Goes straight to the questions, with the scene already at rest.
    fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let long_ago = |seconds: f32| {
            Instant::now().checked_sub(Duration::from_secs_f32(seconds)).unwrap_or_else(Instant::now)
        };
        self.cues.clear();
        audio::with(cx, |player| player.fade_out());
        self.woken = Some(long_ago(beat::DONE + 2.));
        self.ask(0, window, cx);
        self.asked = Some(long_ago(2.));
        self.question_at = long_ago(2.);
    }

    fn charge(&self) -> f32 {
        let drained = (self.released.0 - self.released.1.elapsed().as_secs_f32() * 2.).max(0.);
        match self.holding {
            Some(since) => (drained + since.elapsed().as_secs_f32() / CHARGE).min(1.),
            None => drained,
        }
    }

    fn hold(&mut self, cx: &mut Context<Self>) {
        if self.woken.is_none() && self.holding.is_none() {
            self.released.0 = self.charge();
            self.released.1 = Instant::now();
            self.holding = Some(Instant::now());
            cx.notify();
        }
    }

    fn let_go(&mut self, cx: &mut Context<Self>) {
        if self.holding.is_some() {
            self.released = (self.charge(), Instant::now());
            self.holding = None;
            cx.notify();
        }
    }

    fn ask(&mut self, question: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.question = question;
        self.question_at = Instant::now();
        self.asked.get_or_insert_with(Instant::now);
        if question == 0 {
            self.name.update(cx, |name, cx| name.focus(window, cx));
        } else {
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    fn advance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.woken.is_none() {
            // The keyboard cannot hold comfortably, so one press is enough.
            self.woken = Some(Instant::now());
            cx.notify();
        } else if self.asked.is_none() {
            self.settle(window, cx);
        } else if self.question + 1 < QUESTIONS {
            self.ask(self.question + 1, window, cx);
        } else {
            self.finish(cx);
        }
    }

    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.asked.is_some() && self.question > 0 {
            self.ask(self.question - 1, window, cx);
        }
    }

    fn finish(&mut self, cx: &mut Context<Self>) {
        if !std::mem::replace(&mut self.finished, true) {
            audio::with(cx, |player| player.fade_out());
            cx.emit(Finished(self.choices.clone()));
        }
    }

    fn frame(&self) -> Frame {
        match self.frozen {
            Some(Moment::Waiting { clock, charge }) => Frame { clock, charge, woken: None, aside: 0. },
            Some(Moment::Woken(t)) => Frame { clock: t, charge: 0., woken: Some(t), aside: 0. },
            Some(Moment::Question(_)) => {
                Frame { clock: 12., charge: 0., woken: Some(beat::DONE + 3.), aside: 1. }
            }
            None => Frame {
                clock: self.opened.elapsed().as_secs_f32(),
                charge: self.charge(),
                woken: self.woken.map(|at| at.elapsed().as_secs_f32()),
                aside: self.asked.map_or(0., |at| ease_in_out(ramp(at.elapsed().as_secs_f32(), 0., 0.8))),
            },
        }
    }

    fn question_arrival(&self) -> f32 {
        if self.frozen.is_some() {
            return 1.;
        }
        let delay = if self.question == 0 { 0.45 } else { 0. };
        ease_out(ramp(self.question_at.elapsed().as_secs_f32(), delay, delay + 0.5))
    }

    fn render_question(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let arrival = self.question_arrival();
        let (title, hint) = match self.question {
            0 => (
                "What should we call you?",
                "It appears on drawings you export. It never leaves this computer.",
            ),
            1 => ("What would you like to make?", "Each has a designer of its own. You can use both later."),
            2 => (
                match self.choices.making {
                    Making::Network => "What will you map first?",
                    Making::Racks => "Where will the racks stand?",
                    Making::Both => "What is it for?",
                },
                "We will set up a first design to match. You can change everything.",
            ),
            _ => ("How should it look?", "You can switch at any time from the sidebar."),
        };
        let greeting = match (self.question, self.choices.name.as_str()) {
            (0, _) | (_, "") => format!("{} of {QUESTIONS}", self.question + 1),
            (_, name) => format!("{} of {QUESTIONS} · {name}", self.question + 1),
        };

        let body = match self.question {
            0 => div().child(Input::new(&self.name).large().aria_label("Your name")).into_any_element(),
            1 => self
                .options(Making::ALL.map(|m| (making_words(m), self.choices.making == m)), cx, |this, i| {
                    this.choices.making = Making::ALL[i]
                })
                .into_any_element(),
            2 => self
                .options(
                    Place::ALL.map(|p| (p.words(self.choices.making), self.choices.place == p)),
                    cx,
                    |this, i| {
                        this.choices.place = Place::ALL[i];
                    },
                )
                .into_any_element(),
            _ => self
                .options(Look::ALL.map(|l| (l.words(), self.choices.look == l)), cx, |this, i| {
                    this.choices.look = Look::ALL[i];
                })
                .into_any_element(),
        };
        let last = self.question + 1 == QUESTIONS;

        div()
            .id("intro-question")
            .absolute()
            .left_0()
            .right_0()
            .top(relative(0.24))
            .flex()
            .justify_center()
            .opacity(arrival)
            .child(
                div()
                    .relative()
                    .top(px(10. * (1. - arrival)))
                    .w(px(460.))
                    .p_6()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .bg(rgb(0x0a0a0a).alpha(0.94))
                    .border_1()
                    .border_color(rgb(0xffffff).alpha(0.12))
                    .rounded(px(6.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(eyebrow(greeting))
                            .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).child(title))
                            .child(div().text_sm().text_color(rgb(0xa1a1a1)).child(hint)),
                    )
                    .child(body)
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .child(if self.question > 0 {
                                button::Button::new("intro-back")
                                    .label("Back")
                                    .on_click(cx.listener(|this, _, window, cx| this.back(window, cx)))
                                    .into_any_element()
                            } else {
                                div().into_any_element()
                            })
                            .child(
                                button::Button::new("intro-next")
                                    .map(button::ButtonVariants::primary)
                                    .label(if last { "Open my design" } else { "Continue" })
                                    .on_click(cx.listener(|this, _, window, cx| this.advance(window, cx))),
                            ),
                    ),
            )
    }

    fn options<const N: usize>(
        &self,
        options: [((&'static str, &'static str), bool); N],
        cx: &mut Context<Self>,
        choose: fn(&mut Self, usize),
    ) -> impl IntoElement {
        div().flex().flex_col().gap_1p5().children(options.into_iter().enumerate().map(
            |(i, ((title, detail), chosen))| {
                div()
                    .id(("intro-option", i))
                    .debug_selector(move || format!("intro-option-{i}"))
                    .role(Role::RadioButton)
                    .aria_label(title)
                    .aria_selected(chosen)
                    .tab_index(0)
                    .cursor_pointer()
                    .px_3()
                    .py_2p5()
                    .flex()
                    .items_center()
                    .gap_3()
                    .border_1()
                    .rounded(px(4.))
                    .border_color(rgb(0xffffff).alpha(if chosen { 0.55 } else { 0.1 }))
                    .when(chosen, |el| el.bg(rgb(0xffffff).alpha(0.06)))
                    .hover(|el| el.bg(rgb(0xffffff).alpha(0.05)))
                    .child(div().size(px(7.)).rounded_full().bg(if chosen {
                        rgb(0x4d8dff)
                    } else {
                        rgb(0x3a3a3a)
                    }))
                    .child(div().font_weight(FontWeight::MEDIUM).child(title))
                    .child(div().ml_auto().text_sm().text_color(rgb(0x8a8a8a)).child(detail))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        choose(this, i);
                        audio::play(Sound::Select, cx);
                        cx.notify();
                    }))
            },
        ))
    }
}

/// Whether the scene goes on moving. `asked` is how many seconds a question has been there.
/// Without a graphics card the processor draws, and a scene behind a question would keep
/// all of it busy for as long as someone thinks.
fn moves(reduced: bool, software: bool, asked: Option<f32>) -> bool {
    !reduced && !(software && asked.is_some_and(|seconds| seconds > 2.))
}

fn eyebrow(text: impl Into<SharedString>) -> impl IntoElement {
    div()
        .font_family(MONO)
        .text_size(px(10.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(0x8a8a8a))
        .child(text.into().to_uppercase())
}

impl Render for Intro {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.frozen.is_none() {
            if self.woken.is_none() && self.holding.is_some() && self.charge() >= 1. {
                self.holding = None;
                self.woken = Some(Instant::now());
            }
            if self.asked.is_none() && self.woken.is_some_and(|at| at.elapsed().as_secs_f32() >= beat::DONE) {
                cx.on_next_frame(window, |this, window, cx| {
                    if this.asked.is_none() {
                        this.ask(0, window, cx);
                    }
                });
            }
            self.play_cues(cx);
            // At rest the scene still carries traffic, unless motion is reduced.
            let software = window.gpu_specs().is_some_and(|gpu| gpu.is_software_emulated);
            let asked = self.asked.map(|_| self.question_at.elapsed().as_secs_f32());
            if moves(cx.reduce_motion(), software, asked) {
                window.request_animation_frame();
            }
        }

        let frame = self.frame();
        let network = self.network.clone();
        let asking = self.asked.is_some() || matches!(self.frozen, Some(Moment::Question(_)));
        let prompt =
            if frame.woken.is_none() { ramp(frame.clock, 1.6, 2.6) * (1. - frame.charge) } else { 0. };
        let named = frame.woken.map_or(0., |t| ease_out(ramp(t, beat::NAME, beat::NAME + 0.8)))
            * (1. - ramp(frame.aside, 0., 0.4));

        div()
            .id("intro")
            .key_context("Intro")
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(rgb(0x050505))
            .text_color(rgb(0xf4f4f4))
            .font_family(SANS)
            .on_action(cx.listener(|this, _: &Advance, window, cx| this.advance(window, cx)))
            .on_action(cx.listener(|this, _: &Back, window, cx| this.back(window, cx)))
            .on_action(cx.listener(|this, _: &Skip, _, cx| this.finish(cx)))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.hold(cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| this.let_go(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| this.let_go(cx)))
            .child(
                canvas(|_, _, _| (), move |bounds, _, window, _| paint(&network, frame, bounds, window))
                    .absolute()
                    .inset_0()
                    .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(relative(0.62))
                    .flex()
                    .justify_center()
                    .opacity(prompt)
                    .child(eyebrow("Press and hold")),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(relative(0.52))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_2()
                    .opacity(named)
                    .child(
                        div()
                            .relative()
                            .top(px(10. * (1. - named)))
                            .text_size(px(40.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("NexMap"),
                    )
                    .child(div().text_color(rgb(0xa1a1a1)).child("Draw your network. See it think.")),
            )
            .when(asking, |el| el.child(self.render_question(cx)))
            .child(
                div().absolute().bottom_6().right_6().child(
                    button::Button::new("intro-skip")
                        .map(button::ButtonVariants::ghost)
                        .small()
                        .label("Skip")
                        .on_click(cx.listener(|this, _, _, cx| this.finish(cx))),
                ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::moves;

    #[test]
    fn a_question_leaves_a_computer_without_a_graphics_card_in_peace() {
        assert!(moves(false, true, None) && moves(false, true, Some(0.5)));
        assert!(!moves(false, true, Some(3.)));
        assert!(moves(false, false, Some(60.)));
        assert!(!moves(true, false, None));
    }
}
