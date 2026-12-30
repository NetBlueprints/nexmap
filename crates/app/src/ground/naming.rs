//! Which room it is that was drawn. Every room of the design can be chosen, the likeliest on
//! top and with the reason for it, and so can a new one, or none for now.

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputEvent, InputState},
        scroll::ScrollableElement as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_ground::{outlines, plans::Choice};
use nexmap_model::{Id, Point as Place};

use super::view::{Floors, Tool};
use crate::{
    assets::icon,
    audio::{self, Sound},
    running::plan::afloat,
};

/// What is to be named.
pub enum Of {
    /// Walls that have just been drawn.
    New(Vec<Place>),
    /// An outline that is there.
    Drawn(Id),
}

pub struct Naming {
    of: Of,
    typed: Entity<InputState>,
    /// The line the keyboard is on.
    at: usize,
    scroll: ScrollHandle,
    _heard: Subscription,
}

impl Naming {
    /// The walls that wait for a name.
    pub fn corners(&self) -> Option<&[Place]> {
        match &self.of {
            Of::New(corners) => Some(corners),
            Of::Drawn(_) => None,
        }
    }
}

/// One line of the list.
#[derive(Clone)]
enum Line {
    Room(Choice),
    New(String),
    None,
}

impl Floors {
    pub(super) fn ask_name(&mut self, corners: Vec<Place>, window: &mut Window, cx: &mut Context<Self>) {
        self.open_naming(Of::New(corners), window, cx);
    }

    /// Says which room the chosen outline is of.
    pub(super) fn rename_room(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.room.clone() {
            Some(room) => self.open_naming(Of::Drawn(room), window, cx),
            None => self.refuse("Choose a drawn room first.", cx),
        }
    }

    fn open_naming(&mut self, of: Of, window: &mut Window, cx: &mut Context<Self>) {
        let typed = cx.new(|cx| InputState::new(window, cx).placeholder("Which room is it?"));
        typed.update(cx, |input, cx| input.focus(window, cx));
        let heard = cx.subscribe_in(&typed, window, |this, _, event, window, cx| match event {
            InputEvent::Change => {
                if let Some(naming) = &mut this.naming {
                    naming.at = 0;
                }
                cx.notify();
            }
            InputEvent::PressEnter { .. } => {
                let at = this.naming.as_ref().map_or(0, |n| n.at);
                if let Some(line) = this.lines(cx).get(at).cloned() {
                    this.name_it(line, window, cx);
                }
            }
            _ => {}
        });
        self.snapped = None;
        self.naming = Some(Naming { of, typed, at: 0, scroll: ScrollHandle::new(), _heard: heard });
        cx.notify();
    }

    fn lines(&self, cx: &App) -> Vec<Line> {
        let (Some(naming), Some(plan)) = (&self.naming, &self.plan) else { return Vec::new() };
        let typed = naming.typed.read(cx).value().trim().to_owned();
        let words = typed.to_lowercase();
        let own = |c: &Choice| c.name.rsplit('/').next().unwrap_or_default().trim().to_lowercase();
        let mut all = outlines::rooms_to_choose(&self.doc, plan);
        all.retain(|c| c.name.to_lowercase().contains(&words));
        let same = all.iter().any(|c| own(c) == words);
        let mut out: Vec<Line> = Vec::new();
        // Whoever types a name that there is not means a new room.
        if !typed.is_empty() && !same && all.is_empty() {
            out.push(Line::New(typed.clone()));
        }
        let fits = !all.is_empty();
        out.extend(all.into_iter().map(Line::Room));
        if !typed.is_empty() && !same && fits {
            out.push(Line::New(typed));
        } else if words.is_empty() {
            out.push(Line::New(String::new()));
        }
        out.push(Line::None);
        out
    }

    /// Up and down in the list, while the keyboard is in its field.
    pub(super) fn naming_step(&mut self, down: bool, cx: &mut Context<Self>) -> bool {
        if self.naming.is_none() {
            return false;
        }
        let count = self.lines(cx).len();
        if let Some(naming) = &mut self.naming {
            naming.at =
                if down { (naming.at + 1).min(count.saturating_sub(1)) } else { naming.at.saturating_sub(1) };
            naming.scroll.scroll_to_item(naming.at);
        }
        cx.notify();
        true
    }

    fn name_it(&mut self, line: Line, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(naming), Some(plan)) = (self.naming.take(), self.plan.clone()) else { return };
        let taken = |name: &str| self.doc.locations.iter().any(|l| l.name == name);
        let next = || (1..).map(|n| format!("Room {n}")).find(|n| !taken(n)).unwrap_or_default();
        let line = match line {
            Line::New(name) if name.is_empty() => Line::New(next()),
            line => line,
        };
        let of = naming.of;
        // The room and its walls are one thing to undo.
        let made = self.change("Draw a room", cx, |doc| {
            let room = match &line {
                Line::Room(choice) => Some(choice.id.clone()),
                Line::New(name) => Some(outlines::new_room(doc, &plan, name)?),
                Line::None => None,
            };
            match &of {
                Of::New(corners) => outlines::draw(doc, &plan, corners, room.as_ref()),
                Of::Drawn(id) => outlines::set_room(doc, id, room.as_ref()).map(|()| id.clone()),
            }
        });
        let Some(made) = made else {
            // Nothing that was drawn is lost over it.
            if let Of::New(corners) = of {
                self.ask_name(corners, window, cx);
            }
            return;
        };
        audio::play(Sound::Place, cx);
        let new = matches!(of, Of::New(_));
        self.draft = outlines::Draft::default();
        self.focus.focus(window, cx);
        self.choose_room(Some(made.clone()), cx);
        let name = self.outline(&made).map(|o| self.room_name(o)).unwrap_or_default();
        // The tool stays, as whoever draws one room mostly draws the next.
        if new && self.tool == Tool::Room {
            self.say_done(format!("{name} is drawn. Go on with the next one, or press Esc."), cx);
        } else {
            self.say_done(format!("This is {name} now."), cx);
        }
    }

    pub(super) fn naming_card(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let naming = self.naming.as_ref()?;
        let theme = cx.theme();
        let (muted, hover, ring) = (theme.muted_foreground, theme.accent, theme.ring);
        let lines = self.lines(cx);
        let drawn = match &naming.of {
            Of::New(corners) => corners.clone(),
            Of::Drawn(id) => self.outline(id).map(|o| o.corners.clone()).unwrap_or_default(),
        };
        let rows = lines.into_iter().enumerate().map(|(i, line)| {
            let (glyph, title, about) = match &line {
                Line::Room(choice) => {
                    // The name first, as places far in are hard to tell apart by their beginning.
                    let (within, own) = choice.name.rsplit_once('/').unwrap_or(("", &choice.name));
                    let about = [choice.reason.as_str(), within].into_iter().filter(|t| !t.is_empty());
                    let about = about.collect::<Vec<_>>().join(" · ");
                    (Icon::Location, own.trim().to_owned(), about)
                }
                Line::New(name) if name.is_empty() => {
                    (Icon::Plus, "New room".into(), "Type its name above, or name it later".into())
                }
                Line::New(name) => (Icon::Plus, format!("New room \u{201c}{name}\u{201d}"), String::new()),
                Line::None => (Icon::Minus, "No name yet".into(), "It can be said later".into()),
            };
            let label = if about.is_empty() { title.clone() } else { format!("{title}. {about}") };
            div()
                .id(("room-choice", i))
                .debug_selector(move || format!("room-choice-{i}"))
                .role(Role::ListBoxOption)
                .aria_label(label)
                .aria_selected(i == naming.at)
                .flex()
                .items_center()
                .gap_2p5()
                .px_2()
                .py_1p5()
                .rounded(px(4.))
                .cursor_pointer()
                .when(i == naming.at, |el| el.bg(hover))
                .hover(move |el| el.bg(hover))
                .child(icon(glyph).size(px(14.)).text_color(muted))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_sm().truncate().child(title))
                        .when(!about.is_empty(), |el| {
                            el.child(div().text_xs().text_color(muted).truncate().child(about))
                        }),
                )
                .on_click(cx.listener(move |this, _, window, cx| this.name_it(line.clone(), window, cx)))
        });
        const WIDE: f32 = 300.;
        let high = (self.size.1 - 40.).clamp(160., 380.);
        let card = afloat(cx)
            .debug_selector(|| "room-naming".into())
            .w(px(WIDE))
            .max_h(px(high))
            .flex()
            .flex_col()
            .overflow_hidden()
            .border_color(ring.opacity(0.6))
            .child(
                div()
                    .p_2()
                    .flex()
                    .gap_1()
                    .items_center()
                    .child(
                        Input::new(&naming.typed)
                            .small()
                            .aria_label("Which room is it?")
                            .prefix(div().text_color(muted).child(icon(Icon::Search).xsmall())),
                    )
                    .child(
                        Button::new("naming-close")
                            .ghost()
                            .small()
                            .icon(icon(Icon::Close))
                            .tooltip("Back to the drawing")
                            .on_click(cx.listener(|this, _, window, cx| this.escape(window, cx))),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("room-choices")
                            .role(Role::ListBox)
                            .aria_label("Rooms")
                            .max_h(px(high - 50.))
                            .overflow_y_scroll()
                            .track_scroll(&naming.scroll)
                            .px_1()
                            .pb_1()
                            .children(rows),
                    )
                    .vertical_scrollbar(&naming.scroll),
            );
        // Beside what was drawn, at whichever side there is room.
        let (left, right, top) = drawn.iter().fold((f64::MAX, f64::MIN, f64::MAX), |(l, r, t), p| {
            let (x, y) = self.eye.over(*p);
            (l.min(x), r.max(x), t.min(y))
        });
        let (w, h) = (f64::from(self.size.0), f64::from(self.size.1));
        let wide = f64::from(WIDE);
        let x = if right + 16. + wide <= w - 8. {
            right + 16.
        } else if left - 16. - wide >= 8. {
            left - 16. - wide
        } else {
            w - wide - 12.
        };
        let y = top.clamp(12., (h - f64::from(high) - 12.).max(12.));
        let _ = window;
        Some(div().absolute().left(px(x as f32)).top(px(y as f32)).child(card))
    }
}
