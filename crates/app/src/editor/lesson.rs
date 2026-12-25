//! A first example with one mistake in it. A card over the drawing says what to look at,
//! and goes along as the person finds it, puts it right and sees the verdict change.
//!
//! Which step it is follows from the design and from what is open. So doing things in
//! another order, or undoing them, is fine.

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::{Severity, topology::display_name};
use nexmap_model::Id;
use nexmap_plan::practice;

use super::{
    fields::{Field, icon_button},
    floating::afloat,
    panels::{PanelEvent, Tab},
    spots::Spot,
    workbench::Workbench,
};
use crate::{
    assets::icon,
    keys::NewProject,
    ui::{Tone, eyebrow},
};

pub(super) struct Lesson {
    /// The device with the mistake.
    device: Id,
    focus: FocusHandle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The verdict at the bottom.
    Look,
    /// The finding in the list.
    Go,
    /// The field that is wrong.
    Fix,
    Done,
}

impl Workbench {
    /// Goes through a design made to be put right. Does nothing with any other.
    pub fn start_lesson(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(device) = practice::device(self.session().read(cx).document()) else { return };
        let focus = cx.focus_handle().tab_stop(true);
        focus.focus(window, cx);
        self.lesson = Some(Lesson { device, focus });
        cx.notify();
    }

    /// Where the person is in the example, while it goes on.
    pub fn lesson_step(&self, cx: &App) -> Option<Step> {
        let lesson = self.lesson.as_ref()?;
        let session = self.session().read(cx);
        let analysis = self.analysis().read(cx);
        let wrong = analysis.issues.iter().any(|i| i.severity() > Severity::Info);
        // The findings are a moment behind what is typed, so the design is asked too.
        let kept = session.document().devices.get(lesson.device.as_str());
        let as_it_was = kept.is_some_and(|d| d.management_ip.as_deref() == Some(practice::WRONG));
        Some(if analysis.ready && !wrong && !as_it_was {
            Step::Done
        } else if session.selection().contains(&lesson.device) {
            Step::Fix
        } else if self.panel().read(cx).is_open(Tab::Checks) {
            Step::Go
        } else {
            Step::Look
        })
    }

    fn end_lesson(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.lesson = None;
        self.canvas().focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// What the button of a step does.
    pub(super) fn next_in_lesson(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(device) = self.lesson.as_ref().map(|l| l.device.clone()) else { return };
        match self.lesson_step(cx) {
            Some(Step::Look) => self.open_tab(Tab::Checks, cx),
            Some(Step::Go | Step::Fix) => {
                self.session().update(cx, |session, cx| session.reveal(vec![device], cx));
                self.point_out(Spot::Field(Field::Address), cx);
                // In a low window the list would leave no room for the device.
                if window.viewport_size().height < px(700.) {
                    self.panel().update(cx, |_, cx| cx.emit(PanelEvent::Close));
                }
            }
            Some(Step::Done) => self.end_lesson(window, cx),
            None => {}
        }
    }

    pub(super) fn lesson_card(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let step = self.lesson_step(cx)?;
        let lesson = self.lesson.as_ref()?;
        let session = self.session().read(cx);
        let document = session.document();
        let device = document.devices.get(lesson.device.as_str());
        let name = device.map_or("the device", display_name).to_owned();
        let now = device.and_then(|d| d.management_ip.clone()).unwrap_or_default();
        let (title, text, button) = match step {
            Step::Look => (
                "One thing here is wrong",
                "This small office has one mistake in it. NexMap checks a design while you draw. What it found is counted at the bottom of the window: 1 error."
                    .to_owned(),
                "Show what was found",
            ),
            Step::Go => (
                "Here it is",
                "The list says what is wrong and where. Choose the line, and it takes you to the field that is wrong.".to_owned(),
                "Take me there",
            ),
            Step::Fix if now == practice::WRONG => (
                "Put it right",
                format!(
                    "No number in an address goes above 255, so nothing could reach {name}. {} was meant. Type that under Management address, on the right.",
                    practice::RIGHT
                ),
                "Show the field",
            ),
            Step::Fix => (
                "Nearly there",
                format!("{name} still has something that is no address. Type {} under Management address.", practice::RIGHT),
                "Show the field",
            ),
            Step::Done => (
                "All clear",
                "That was it, and the bottom of the window says so too. It works like this in every design: draw, look at what was found, put it right."
                    .to_owned(),
                "Go on with this design",
            ),
        };
        let done = step == Step::Done;
        let number = step as usize + 1;
        let theme = cx.theme();
        let (muted, ring, good) = (theme.muted_foreground, theme.ring, Tone::Good.colour(cx));
        let dots = (1..=4).map(|n| {
            let colour = if done { good } else { theme.foreground };
            div().h(px(3.)).flex_1().rounded_full().bg(if n <= number { colour } else { theme.muted })
        });
        Some(
            div()
                .absolute()
                .top(px(58.))
                .left_3()
                .child(
                    afloat(cx)
                        .id("lesson")
                        .debug_selector(|| "lesson".into())
                        .role(Role::Region)
                        .aria_label(format!("Example, step {number} of 4. {title}. {text}"))
                        .track_focus(&lesson.focus)
                        .w(px(276.))
                        .focus_visible(|el| el.border_color(ring))
                        .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                            // Enter on a button in it is for that button.
                            let own = this.lesson.as_ref().is_some_and(|l| l.focus.is_focused(window));
                            match event.keystroke.key.as_str() {
                                "enter" if own => this.next_in_lesson(window, cx),
                                "escape" => this.end_lesson(window, cx),
                                _ => return,
                            }
                            cx.stop_propagation();
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .pl_3()
                                .pr_1()
                                .pt_1()
                                .child(eyebrow(format!("Step {number} of 4"), cx).flex_1())
                                .child(
                                    icon_button("lesson-close", Icon::Close, "End the example")
                                        .xsmall()
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.end_lesson(window, cx);
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1p5()
                                .px_3()
                                .pb_3()
                                .child(div().flex().gap_1().children(dots))
                                .child(
                                    div()
                                        .pt_1()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .when(done, |el| {
                                            el.child(icon(Icon::Success).small().text_color(good))
                                        })
                                        .child(div().font_weight(FontWeight::SEMIBOLD).child(title)),
                                )
                                .child(div().text_xs().line_height(px(17.)).text_color(muted).child(text))
                                .child(
                                    div()
                                        .pt_1()
                                        .flex()
                                        .flex_wrap()
                                        .gap_1p5()
                                        .child(
                                            Button::new("lesson-next")
                                                .debug_selector(|| "lesson-next".into())
                                                .primary()
                                                .small()
                                                .label(button)
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.next_in_lesson(window, cx);
                                                })),
                                        )
                                        .when(done, |el| {
                                            el.child(
                                                Button::new("lesson-own")
                                                    .outline()
                                                    .small()
                                                    .label("Start my own")
                                                    .on_click(|_, window, cx| {
                                                        window.dispatch_action(Box::new(NewProject), cx);
                                                    }),
                                            )
                                        }),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }
}
