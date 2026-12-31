//! How the picture lies under a floor: how large it is, which part of a page it is, whether it
//! lies straight, and how strongly it shows. Each is a task with words that say what to click.

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::Input,
        slider::Slider,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::LengthUnit;
use nexmap_ground::{plans, sheet::Aim, units};
use nexmap_model::{FloorPlan, Point as Place, Rect};

use super::{
    adding::Goal,
    below::Look,
    view::{Floors, FloorsEvent, Then, Tool},
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    home::pieces::{icon_button, quiet},
    running::plan::afloat,
    ui::eyebrow,
};

/// Larger than houses are, in metres. Somebody has most likely left out a point.
pub(super) const HUGE: f64 = 500.;

/// A scale that the page itself names, and how large the sheet is with it.
struct Offer {
    metres: f64,
    words: String,
    size: String,
}

impl Tool {
    /// Whether it is a task about the picture and the sheet, which is over once it is done.
    pub fn is_task(self) -> bool {
        matches!(self, Self::Scale | Self::LineUp | Self::Straighten | Self::Crop)
    }

    /// Whether what it says is more than fits where the tools are.
    pub fn says_much(self) -> bool {
        matches!(self, Self::Scale | Self::Crop)
    }
}

impl Floors {
    // ---- doing it ---------------------------------------------------------------------

    /// Ends a task or another tool, with nothing half done left over.
    pub(super) fn leave_tools(&mut self, cx: &mut Context<Self>) {
        self.use_tool(Tool::Select, cx);
    }

    /// A click while a task is under way.
    pub(super) fn click_task(&mut self, at: Place, window: &mut Window, cx: &mut Context<Self>) {
        audio::play(Sound::Snap, cx);
        match self.tool {
            Tool::Scale => {
                if self.measured.len() > 1 {
                    self.measured.clear();
                }
                self.measured.push(at);
                self.ask_length(window, cx);
            }
            Tool::Straighten => {
                self.measured.push(at);
                if let [a, b] = *self.measured {
                    self.straighten(a, b, cx);
                }
            }
            Tool::LineUp => {
                // Every second one is a place on the floor, and those are at the rooms there are.
                let at = if self.measured.len() % 2 == 1 { self.near_room(at) } else { at };
                self.measured.push(at);
                if let [a, to, b, too] = *self.measured {
                    self.line_up([a, b], [to, too], cx);
                }
            }
            _ => {}
        }
        cx.notify();
    }

    /// Once both ends are set, the length is what is typed next.
    pub(super) fn ask_length(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tool == Tool::Scale && self.measured.len() > 1 {
            self.long.update(cx, |input, cx| input.focus(window, cx));
        }
    }

    /// A corner or a wall of a room, if there is one so near.
    pub(super) fn near_room(&self, at: Place) -> Place {
        let reach = super::stage::REACH / self.eye.scale;
        let aim = Aim { at, reach, from: &[], before: None, first: None, leave_out: None };
        self.sheet().map_or(at, |sheet| {
            let snapped = sheet.snap(&aim);
            if snapped.to.is_empty() { at } else { snapped.at }
        })
    }

    pub(super) fn straighten(&mut self, a: Place, b: Place, cx: &mut Context<Self>) {
        let Some(id) = self.plan.clone() else { return };
        self.measured.clear();
        let Some(by) = self.change("Straighten the floor", cx, |doc| plans::straighten(doc, &id, a, b))
        else {
            return;
        };
        self.leave_tools(cx);
        self.fits = true;
        audio::play(Sound::Place, cx);
        let slant = match self.is_photo() {
            true => " If other walls still lean, the photo was taken at a slant, and lengths can be off.",
            false => "",
        };
        let by = (by.abs() * 10.).round() / 10.;
        if by == 0. {
            self.say(format!("That was straight already.{slant}"), crate::ui::Tone::Info, cx);
        } else {
            let degrees = if by == 1. { "degree" } else { "degrees" };
            self.say_done(
                format!("The floor is turned by {by} {degrees}, with all that is on it.{slant}"),
                cx,
            );
        }
    }

    fn line_up(&mut self, from: [Place; 2], to: [Place; 2], cx: &mut Context<Self>) {
        let Some(id) = self.plan.clone() else { return };
        self.measured.clear();
        // A hand is off by a pixel or two at each end, and the walls of a plan are straight.
        let from = plans::not_quite(from, to, 2.5 / self.eye.scale);
        if self.change("Line up the picture", cx, |doc| plans::line_up(doc, &id, from, to)).is_some() {
            self.leave_tools(cx);
            self.fits = true;
            audio::play(Sound::Place, cx);
            self.say_done("The picture is lined up. The rooms and things did not move.", cx);
        }
    }

    pub(super) fn crop(&mut self, area: Rect, cx: &mut Context<Self>) {
        let Some(id) = self.plan.clone() else { return };
        if self.change("Keep a part of the page", cx, |doc| plans::crop(doc, &id, area)).is_some() {
            self.leave_tools(cx);
            self.fits = true;
            audio::play(Sound::Place, cx);
            // How large it is follows once one knows which part it is.
            let next = if self.has_scale() { "" } else { " Now say how large it is." };
            if !self.has_scale() {
                self.use_tool(Tool::Scale, cx);
            }
            self.say_done(
                format!("Only this part is shown. The rest of the page stays in the project.{next}"),
                cx,
            );
        }
    }

    pub(super) fn whole_page(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.plan.clone() else { return };
        if self.change("Show the whole page", cx, |doc| plans::whole_page(doc, &id)).is_some() {
            self.fits = true;
        }
    }

    /// Turns the floor by a quarter, with all that is on it.
    pub(super) fn turn_floor(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.plan.clone() else { return };
        if self.change("Turn the floor", cx, |doc| plans::turn(doc, &id, 1)).is_some() {
            self.measured.clear();
            self.fits = true;
            audio::play(Sound::Snap, cx);
        }
    }

    /// The next floor on the same page, which is there again as a whole to choose from.
    pub fn another_part(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.plan.clone() else { return };
        if let Some(new) = self.change("Add floor plan", cx, |doc| plans::another_of(doc, &id)) {
            self.show_floor(&new, cx);
            self.use_tool(Tool::Crop, cx);
        }
    }

    /// Whether the picture of the open floor still has to be lined up.
    fn is_marked(&self) -> bool {
        self.open_plan().is_some_and(plans::is_unsure)
    }

    /// Takes the mark away, as somebody has looked at it.
    fn lies_right(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.plan.clone() else { return };
        self.leave_tools(cx);
        if self.change("The picture lies right", cx, |doc| plans::lies_right(doc, &id)).is_some() {
            audio::play(Sound::Place, cx);
            self.say_done("Good. The drawing stays as it lies.", cx);
        }
    }

    fn take_picture_away(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.plan.clone() else { return };
        if self.change("Take the picture away", cx, |doc| plans::remove_picture(doc, &id)).is_some() {
            audio::play(Sound::Delete, cx);
            self.say_done("The picture is gone. The rooms and all that stands there stayed.", cx);
        }
    }

    pub(super) fn set_strength(&mut self, strength: f64, cx: &mut Context<Self>) {
        self.strong = None;
        let Some(id) = self.plan.clone() else { return };
        self.change("Strength of the picture", cx, |doc| plans::set_strength(doc, &id, strength));
    }

    /// Puts the slider where the open floor has it, unless somebody is moving it.
    pub(super) fn follow_strength(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(lies) = self.open_plan().and_then(|p| p.picture.as_ref()) else { return };
        let now = (plans::strength(lies) * 100.) as f32;
        if self.strong.is_none() && (self.strength.read(cx).value().end() - now).abs() > 0.01 {
            self.strength.update(cx, |slider, cx| slider.set_value(now, window, cx));
        }
    }

    /// Whether the picture is one that a camera may have made. A page of a PDF is flat.
    pub(super) fn is_photo(&self) -> bool {
        let Some(plan) = self.open_plan() else { return false };
        let is_page = plan.picture.as_ref().is_some_and(|p| self.papers.contains_key(&p.picture_id));
        !is_page && plans::may_be_photo(&self.doc, plan)
    }

    // ---- the scale --------------------------------------------------------------------

    fn offers(&self, cx: &App) -> Vec<Offer> {
        let Some(plan) = self.open_plan() else { return Vec::new() };
        let Some(paper) = plan.picture.as_ref().and_then(|p| self.papers.get(&p.picture_id)) else {
            return Vec::new();
        };
        let offer = |scale: &nexmap_images::pdf::Scale| {
            let metres = plans::from_paper(plan, paper.mm, scale.ratio)?;
            let sized = plans::sized(plan, metres).ok()?;
            let ratio = (scale.ratio * 10.).round() / 10.;
            let written = scale.written.split_whitespace().collect::<Vec<_>>().join(" ");
            let words = match scale.meant_for {
                // Printed at another size, so it is not the scale that is written there.
                Some(meant) => format!("1:{ratio}, from {written} on {meant}"),
                None => written,
            };
            Some(Offer { metres, words, size: self.sized(&sized, cx) })
        };
        let same = self.offers_of_file(cx);
        let own = paper.scales.iter().filter_map(offer);
        // Another page says it already.
        own.filter(|o| !same.iter().any(|s| (s.metres / o.metres - 1.).abs() < 0.01)).take(4).collect()
    }

    /// The scales that other pages of the same file have already, by their floors.
    fn offers_of_file(&self, cx: &App) -> Vec<Offer> {
        let paper = |p: &FloorPlan| self.papers.get(&p.picture.as_ref()?.picture_id);
        let Some((plan, own)) = self.open_plan().and_then(|p| Some((p, paper(p)?))) else {
            return Vec::new();
        };
        let mut out: Vec<Offer> = Vec::new();
        for other in plans::in_order(&self.doc).into_iter().filter(|p| p.id != plan.id) {
            let Some(from) = paper(other).filter(|from| from.file == own.file) else { continue };
            let Some(ratio) = plans::on_paper(other, from.mm) else { continue };
            let Some(metres) = plans::from_paper(plan, own.mm, ratio) else { continue };
            let Ok(sized) = plans::sized(plan, metres) else { continue };
            if out.iter().any(|o| (o.metres / metres - 1.).abs() < 0.01) {
                continue;
            }
            // Two points are never clicked quite exactly.
            let near = ratio.round().max(1.);
            let is = if (ratio / near - 1.).abs() < 0.0005 { "" } else { "about " };
            let words = format!("As {}, {is}1:{near}", plans::told_apart(&self.doc, other));
            out.push(Offer { metres, words, size: self.sized(&sized, cx) });
        }
        out.truncate(3);
        out
    }

    fn sized(&self, sized: &plans::Sized, cx: &App) -> String {
        // As the fields for its size show it.
        let show = |n| units::show(n, Self::unit(cx));
        format!("{} by {}", show(sized.width), show(sized.height))
    }

    fn take_offer_of_page(&mut self, metres: f64, cx: &mut Context<Self>) {
        let Some(id) = self.plan.clone() else { return };
        let done = self.change("Set the scale", cx, |doc| plans::set_metres(doc, &id, metres));
        self.scaled(done, None, cx);
    }

    /// What the typed length makes of the floor, or why it does not do.
    fn tried(&self, cx: &App) -> Option<Result<plans::Sized, String>> {
        let ([a, b], Some(id)) = (self.measured.as_slice(), &self.plan) else { return None };
        let text = self.long.read(cx).value();
        if text.trim().is_empty() {
            return None;
        }
        let metres = match units::read(&text, Self::unit(cx)) {
            Ok(metres) => metres,
            Err(why) => return Some(Err(why.to_string())),
        };
        Some(plans::scale_of(&self.doc, id, *a, *b, metres).map_err(|why| why.to_string()))
    }

    pub(super) fn take_length(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let points = self.measured.clone();
        let ([a, b], Some(id)) = (points.as_slice(), self.plan.clone()) else { return };
        match units::read(&self.long.read(cx).value(), Self::unit(cx)) {
            Err(why) => self.refuse(why.to_string(), cx),
            Ok(metres) => {
                let typed = self.long.read(cx).value().trim().to_owned();
                let large = plans::scale_of(&self.doc, &id, *a, *b, metres);
                let large = large.is_ok_and(|s| s.width.max(s.height) > HUGE);
                if large && self.huge.as_ref() != Some(&typed) {
                    audio::play(Sound::Error, cx);
                    self.huge = Some(typed);
                    return cx.notify();
                }
                self.huge = None;
                let done = self.change("Set the scale", cx, |doc| plans::set_scale(doc, &id, *a, *b, metres));
                if done.is_some() {
                    self.long.update(cx, |input, cx| input.set_value("", window, cx));
                    self.focus.focus(window, cx);
                }
                self.scaled(done, Some((*a, *b)), cx);
            }
        }
    }

    /// Says how large the floor is now, and that the wall it was measured by leans, if it does.
    fn scaled(&mut self, done: Option<plans::Sized>, wall: Option<(Place, Place)>, cx: &mut Context<Self>) {
        let Some(sized) = done else { return };
        self.leave_tools(cx);
        audio::play(Sound::Success, cx);
        let size = self.sized(&sized, cx);
        let has_picture = self.open_plan().is_some_and(|p| p.picture.is_some());
        // Less is a hand that is not quite steady, and more is a wall that is meant to be aslant.
        let leans = wall
            .map(|(a, b)| (plans::lean(a, b).abs(), Then::Straighten(a, b)))
            .filter(|(by, _)| has_picture && (0.5..=8.).contains(by));
        let Some((by, then)) = leans else {
            let next = "and everything on it has a length. Press R to draw a room.";
            return self.say_done(format!("The sheet is {size} now, {next}"), cx);
        };
        self.say_done(
            format!("The sheet is {size} now. The wall you measured leans by {by:.1} degrees."),
            cx,
        );
        if let Some(said) = &mut self.said {
            said.then = Some(then);
        }
    }

    // ---- what is said while it is done --------------------------------------------------

    /// What to do now, over the drawing.
    pub(super) fn task_card(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        if !self.tool.is_task() || self.adding.is_some() || self.open_plan().is_none() {
            return None;
        }
        let points = self.measured.len();
        let words = match (self.tool, points) {
            (Tool::Scale, 0) => "Click one end of something whose length you know, such as a wall or a door.",
            (Tool::Scale, 1) => "Now click its other end.",
            (Tool::Scale, _) => match Self::unit(cx) {
                LengthUnit::Metres => "How long is that really? Such as 4.2, 420 cm or 13 ft 9 in.",
                LengthUnit::Feet => "How long is that really? Such as 13 ft 9 in, or 4.2 m.",
            },
            (Tool::Straighten, 0) => "Click one end of a level or upright wall.",
            (Tool::Straighten, _) => "Now click the other end of that wall.",
            (Tool::LineUp, 0) => "Click a corner in the picture.",
            (Tool::LineUp, 1) => "Now click where that corner belongs.",
            (Tool::LineUp, 2) => "Click a second corner, far from the first.",
            (Tool::LineUp, _) => "Now click where that one belongs.",
            _ => "Drag round the part of the page that is this floor.",
        };
        let title = match self.tool {
            Tool::Scale => "How large is this floor?",
            Tool::Straighten => "Straighten",
            Tool::LineUp => "Line up the picture",
            _ => "Only a part of the page",
        };
        let body = match self.tool {
            Tool::Scale => Some(self.scale_body(cx)),
            Tool::Crop => Some(div().child(quiet(
                "The rest of the page stays in the project. It is not in a safe copy, and you can throw it away afterwards.",
                cx,
            ))),
            _ => None,
        };
        // Whoever types a length has set both points.
        let pointing = self.tool != Tool::Scale || points < 2;
        let keys = (pointing && window.last_input_was_keyboard()).then(|| {
            quiet(
                "The arrow keys move a cross, with Shift further. Enter sets a point, and + comes closer.",
                cx,
            )
        });
        let new = self
            .replaced
            .as_ref()
            .filter(|r| self.tool == Tool::LineUp && self.plan.as_ref() == Some(&r.plan) && self.is_marked());
        let fresh = new.map(|r| r.before.picture.is_some());
        // Nothing is lost without a scale, so the way past it is always there.
        let skip = if self.tool == Tool::Scale && !self.has_scale() { "Skip for now" } else { "Cancel" };
        let card = afloat(cx)
            .id("floor-task")
            .debug_selector(|| "floor-task".into())
            .on_drop(cx.listener(|_, paths: &ExternalPaths, _, cx| {
                cx.emit(FloorsEvent::Dropped(paths.clone()));
            }))
            .role(Role::Group)
            .aria_label(title)
            .w(px(420.))
            .max_w(px((self.size.0 - 24.).max(200.)))
            .px_3()
            .py_2p5()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(title))
                            .child(
                                gpui_kit::component::live_region::LiveRegion::new("floor-task-words", words)
                                    .text_sm(),
                            ),
                    )
                    .when(fresh.is_none(), |el| {
                        el.child(
                            Button::new("task-leave")
                                .debug_selector(|| "task-leave".into())
                                .outline()
                                .small()
                                .label(skip)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.leave_tools(cx);
                                    this.focus.focus(window, cx);
                                })),
                        )
                    }),
            )
            // It is not to be left half done by a word that says neither.
            .children(fresh.map(|old| {
                let back = if old { "Keep the old drawing" } else { "Take it away again" };
                let choice = |id: &'static str, words: &'static str| {
                    Button::new(id).debug_selector(move || id.into()).outline().small().label(words)
                };
                let why = if old {
                    "The new drawing has another shape than the old one."
                } else {
                    "It lies under what is drawn already, and may not fit it."
                };
                div().flex().flex_col().gap_2().child(quiet(why, cx)).child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(choice("task-old", back).on_click(cx.listener(|this, _, window, cx| {
                            this.keep_the_old(cx);
                            this.focus.focus(window, cx);
                        })))
                        .child(choice("task-later", "Line it up later").on_click(cx.listener(
                            |this, _, window, cx| {
                                this.line_up_later(cx);
                                this.focus.focus(window, cx);
                            },
                        )))
                        .child(choice("task-right", "It lies right").on_click(cx.listener(
                            |this, _, window, cx| {
                                this.lies_right(cx);
                                this.focus.focus(window, cx);
                            },
                        ))),
                )
            }))
            .children(body)
            .children(keys)
            // The drawing keeps clear of it, however much it says at first. Once a point is set it
            // stays where it is, or the other end would go off as somebody aims at it.
            .child(
                canvas(
                    {
                        let this = cx.entity().downgrade();
                        move |bounds, _, cx| {
                            let again = this.clone();
                            let _ = this.update(cx, |this, cx| {
                                let ends = f32::from(bounds.bottom() - this.origin.y);
                                if ends - this.card_ends > 0.5 && this.measured.is_empty() {
                                    this.card_ends = ends;
                                    cx.defer(move |cx| {
                                        let _ = again.update(cx, |_, cx| cx.notify());
                                    });
                                }
                            });
                        }
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .inset_0(),
            );
        // Where the tools are otherwise.
        Some(div().absolute().top(px(12.)).left_0().right_0().flex().justify_center().child(card))
    }

    fn scale_body(&self, cx: &mut Context<Self>) -> Div {
        let bad = crate::theme::Signal::of(cx).bad;
        let (same, offers) = (self.offers_of_file(cx), self.offers(cx));
        let tried = self.tried(cx);
        let sound = matches!(tried, Some(Ok(_)));
        let slanted = self.measured.is_empty() && self.is_photo();
        let asked = self.huge.as_deref() == Some(self.long.read(cx).value().trim());
        let said = match &tried {
            Some(Ok(sized)) if asked => {
                let words = format!(
                    "The whole sheet is {} then. That is larger than most buildings. Is a point missing?",
                    self.sized(sized, cx)
                );
                Some((words, true))
            }
            Some(Ok(sized)) => Some((format!("The whole sheet is {} then.", self.sized(sized, cx)), false)),
            Some(Err(why)) => Some((why.clone(), true)),
            None if self.measured.len() > 1 => Some(("Drag an end to correct it.".to_owned(), false)),
            None => None,
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .when(self.measured.len() > 1, |el| {
                el.child(
                    div()
                        .debug_selector(|| "scale-length".into())
                        .flex()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .child(Input::new(&self.long).small().aria_label("How long that is")),
                        )
                        .child(
                            Button::new("scale-set")
                                .debug_selector(|| "scale-set".into())
                                .small()
                                .when(sound, |b| b.primary())
                                .when(!sound, |b| b.outline())
                                .label(if asked { "It is that large" } else { "Set the scale" })
                                .on_click(cx.listener(|this, _, window, cx| this.take_length(window, cx))),
                        ),
                )
            })
            .when(slanted, |el| {
                el.child(
                    quiet(
                        "If this is a photo taken at a slant, lengths are off, more so far from what you measure here. A scan or a PDF has them right.",
                        cx,
                    )
                    .debug_selector(|| "scale-photo".into()),
                )
            })
            .children(said.map(|(words, wrong)| quiet(words, cx).when(wrong, |el| el.text_color(bad))))
            .when(!same.is_empty() && self.measured.is_empty(), |el| {
                el.child(eyebrow("Or like another page of this file", cx))
                    .children(self.scales("scale-same", same, cx))
            })
            .when(!offers.is_empty() && self.measured.is_empty(), |el| {
                let one = offers.len() == 1;
                el.child(eyebrow(if one { "Or as the page says" } else { "Or one that the page names" }, cx))
                    .children(self.scales("scale-offer", offers, cx))
            })
    }

    /// Scales to choose from, each with how large the sheet would be.
    fn scales(&self, id: &'static str, offers: Vec<Offer>, cx: &mut Context<Self>) -> Vec<Div> {
        let row = |(i, Offer { metres, words, size }): (usize, Offer)| {
            div()
                .flex()
                .items_center()
                .gap_2p5()
                .child(
                    Button::new((id, i))
                        .debug_selector(move || format!("{id}-{i}"))
                        .outline()
                        .small()
                        .label(words)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.take_offer_of_page(metres, cx);
                            this.focus.focus(window, cx);
                        })),
                )
                .child(quiet(format!("The sheet is {size} then"), cx).flex_1().min_w_0().truncate())
        };
        offers.into_iter().enumerate().map(row).collect()
    }

    // ---- beside the drawing -------------------------------------------------------------

    /// The picture among the details of a floor.
    pub(super) fn about_picture(&self, cx: &mut Context<Self>) -> Div {
        let Some(plan) = self.open_plan() else { return div() };
        let id = plan.id.clone();
        let button = |id: &'static str, glyph: Icon, words: &'static str, tip: &'static str| {
            Button::new(id)
                .debug_selector(move || id.into())
                .outline()
                .small()
                .icon(icon(glyph))
                .label(words)
                .tooltip(tip)
                .flex_1()
        };
        let choose = |b: Button, goal: Goal, cx: &mut Context<Self>| {
            b.on_click(cx.listener(move |this, _, window, cx| this.choose_plan(goal.clone(), window, cx)))
        };
        let task = |b: Button, tool: Tool, cx: &mut Context<Self>| {
            b.on_click(cx.listener(move |this, _, window, cx| {
                this.use_tool(tool, cx);
                this.focus.focus(window, cx);
            }))
        };
        let head = |words: &'static str| div().flex().items_center().child(eyebrow(words, cx));
        let section = div().flex().flex_col().gap_2();
        let row = || div().flex().gap_1p5();
        let Some(look) = self.below(cx) else {
            return section.child(head("Picture")).child(row().child(choose(
                button("picture-add", Icon::Image, "Lay a plan under it", "A PDF or a picture of this floor"),
                Goal::Under(id),
                cx,
            )));
        };
        let cropped = plans::is_cropped(&self.doc, plan);
        let drawn = self.sheet().is_some_and(|s| !s.rooms.is_empty() || !s.spots.is_empty());
        let missing = if let Look::Missing(why) = &look { Some(why.clone()) } else { None };
        let gone = missing.is_some();
        section
            .child(
                div().flex().items_center().child(eyebrow("Picture", cx)).child(div().flex_1()).child(
                    icon_button("picture-off", Icon::Trash, "Take the picture away")
                        .debug_selector(|| "picture-off".into())
                        .on_click(cx.listener(|this, _, _, cx| this.take_picture_away(cx))),
                ),
            )
            .when(self.is_marked(), |el| {
                let choice = |id: &'static str, words: &'static str| {
                    Button::new(id).debug_selector(move || id.into()).small().label(words).flex_1()
                };
                el.child(
                    div()
                        .debug_selector(|| "picture-unsure".into())
                        .flex()
                        .gap_2()
                        .child(div().pt_1p5().child(crate::home::pieces::dot(crate::ui::Tone::Warning.colour(cx), 7.)))
                        .child(quiet(
                            "This drawing is not lined up with the rooms yet, so lengths in it are not true. An export says so too.",
                            cx,
                        ).flex_1().min_w_0()),
                )
                .child(
                    row()
                        .child(task(choice("unsure-line-up", "Line it up").primary(), Tool::LineUp, cx))
                        .child(
                            choice("unsure-right", "It lies right")
                                .outline()
                                .on_click(cx.listener(|this, _, _, cx| this.lies_right(cx))),
                        ),
                )
            })
            .when(look == Look::Coming, |el| el.child(quiet("It is being drawn.", cx)))
            .children(missing.map(|why| {
                div().debug_selector(|| "picture-missing".into()).flex().flex_col().gap_1p5().child(quiet(
                    format!("The picture cannot be shown. {why} All that is on it is still here."),
                    cx,
                ))
            }))
            .when(!gone, |el| {
                el.child(
                    div()
                        .debug_selector(|| "picture-strength".into())
                        .flex()
                        .items_center()
                        .gap_3()
                        .text_sm()
                        .child(div().flex_none().text_color(cx.theme().muted_foreground).child("Strength"))
                        .child(div().flex_1().pr_2().child(
                            Slider::new(&self.strength).accessibility_label("Strength of the picture"),
                        )),
                )
            })
            .child(
                row()
                    .child(choose(
                        button(
                            "picture-replace",
                            Icon::Refresh,
                            "Replace",
                            "Choose another picture. Rooms and things stay where they are.",
                        ),
                        Goal::Under(id),
                        cx,
                    ))
                    .map(|el| {
                        if gone {
                            el.child(
                                button("picture-again", Icon::Refresh, "Try again", "Read it once more")
                                    .on_click(cx.listener(|this, _, _, cx| this.try_again(cx))),
                            )
                        } else {
                            el.child(
                                button(
                                    "floor-turn",
                                    Icon::Rotate,
                                    "Turn",
                                    "Turn the floor to the right by a quarter",
                                )
                                .on_click(cx.listener(|this, _, _, cx| this.turn_floor(cx))),
                            )
                        }
                    }),
            )
            .when(!gone, |el| {
                el.child(
                    row()
                        .child(task(
                            button(
                                "floor-straighten",
                                Icon::AlignMiddle,
                                "Straighten",
                                "For a page that was scanned crooked",
                            ),
                            Tool::Straighten,
                            cx,
                        ))
                        .child(task(
                            button(
                                "floor-crop",
                                Icon::Lasso,
                                "Crop",
                                "Show only the part of the page that is this floor",
                            ),
                            Tool::Crop,
                            cx,
                        )),
                )
                .when(drawn, |el| {
                    el.child(row().child(task(
                        button(
                            "picture-line-up",
                            Icon::Snap,
                            "Line up with the rooms",
                            "Move the picture under what is drawn, by two corners",
                        ),
                        Tool::LineUp,
                        cx,
                    )))
                })
                .when(cropped, |el| {
                    el.child(
                        row().child(
                            button(
                                "floor-whole",
                                Icon::Maximise,
                                "Show the whole page",
                                "Bring back what was left out",
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.whole_page(cx))),
                        ),
                    )
                    .child(
                        row().child(
                            button(
                                "floor-only",
                                Icon::Trash,
                                "Throw the rest away",
                                "Keep only the part that is shown, for good",
                            )
                            .on_click(cx.listener(|this, _, window, cx| this.ask_to_cut(window, cx))),
                        ),
                    )
                    .child(
                        row().child(
                            button(
                                "floor-another",
                                Icon::Plus,
                                "Another floor on this page",
                                "A new floor from the same page, at the same scale",
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.another_part(cx))),
                        ),
                    )
                })
            })
    }

    /// The way to a scale, among the details of a floor.
    pub(super) fn about_scale(&self, cx: &mut Context<Self>) -> Div {
        let (has, pictured) = (self.has_scale(), self.open_plan().is_some_and(|p| p.picture.is_some()));
        div()
            .when(!has, |el| {
                el.child(quiet("This floor has no scale, so nothing on it has a length.", cx).pb_2())
            })
            .when(!has || pictured, |el| {
                let words = if has { "Set the scale again" } else { "Set the scale" };
                el.child(
                    Button::new("floor-scale")
                        .debug_selector(|| "floor-scale".into())
                        .small()
                        .w_full()
                        .icon(icon(Icon::Measure))
                        .label(words)
                        .map(|b| if has { b.outline() } else { b.primary() })
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.use_tool(Tool::Scale, cx);
                            this.focus.focus(window, cx);
                        })),
                )
            })
    }

    /// The pictures that say something about their size, for tests.
    pub fn is_offered_a_scale(&self, cx: &App) -> bool {
        !self.offers(cx).is_empty()
    }
}
