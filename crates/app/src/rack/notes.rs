//! Notes on a rack's drawing: made, written, moved and drawn beside it.

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::Button,
        input::{Input, InputEvent, InputState, Textarea, TextareaState},
        menu::{DropdownMenu as _, PopupMenuItem},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_model::{Anchor, CanvasObject, Id, ObjectContent, Rect};
use nexmap_rack::{
    layout::UNIT_MM,
    notes::{self as kept, Written},
};

use super::{
    bits::{key, row, section},
    floor::Floor,
    library::element_name,
    view::RackDesigner,
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    editor::notes as text,
    theme::MONO,
    ui::eyebrow,
};

/// Room for the column of names beside a rack, in pixels.
const NAMES_PX: f64 = 196.;

/// How far notes to the right of a cabinet stand off it to clear the names, in
/// millimetres. The names keep their size on screen, so this changes with the zoom.
pub fn beside(names: bool, scale: f64) -> f64 {
    if names && scale * UNIT_MM >= 9. { NAMES_PX / scale } else { 0. }
}

/// Where a note is on the floor.
pub fn place(floor: &Floor, index: usize, note: &CanvasObject, beside: f64) -> Option<Rect> {
    let (rack, cabinet) = (floor.rack(index)?, floor.cabinet(index)?);
    let at = kept::place(rack, note);
    let shift = if at.x >= cabinet.width { beside } else { 0. };
    Some(Rect { x: cabinet.x + at.x + shift, y: cabinet.y + at.y, ..at })
}

/// The first words of a note, for a list.
pub fn title(note: &CanvasObject) -> SharedString {
    let (heading, body) = text::to_plain(&note.content);
    let first = if heading.trim().is_empty() { body.lines().next().unwrap_or_default() } else { &heading };
    let short: String = first.trim().chars().take(60).collect();
    if short.is_empty() { "Empty note".into() } else { short.into() }
}

/// The two fields a note is written in, and what they last held.
pub struct Writing {
    note: Id,
    title: Entity<InputState>,
    body: Entity<TextareaState>,
    known: (String, String),
    _events: [Subscription; 2],
}

/// What typed words come back as once they have been stored.
fn settled((title, body): &(String, String)) -> (String, String) {
    text::to_plain(&ObjectContent::Text {
        blocks: text::from_plain(title, body),
        font_size: None,
        color: None,
        anchor: None,
        leader: None,
        rack_scope: None,
        role: None,
    })
}

impl RackDesigner {
    /// The rack to put a note on. Notes are read and moved close up.
    fn rack_for_notes(&mut self, cx: &mut Context<Self>) -> Option<Id> {
        let rack = self.rack.clone();
        if rack.is_none() {
            self.refuse("Add a rack first, then a note on it.", cx);
        }
        rack
    }

    /// Adds a note beside the rack. It points at the device that is selected.
    pub fn add_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rack) = self.rack_for_notes(cx) else { return };
        let chosen: Vec<Id> = self.chosen(cx).iter().map(|d| d.id.clone()).collect();
        let device = match chosen.as_slice() {
            [one] if self.floor.device(one).is_some_and(|d| d.rack_id.as_ref() == Some(&rack)) => Some(one),
            _ => None,
        };
        let mut added = None;
        let done = self.edit("Add note", cx, |d| added = kept::add(d, rack.as_str(), device, "Note", ""));
        if let Some(note) = added.filter(|_| done) {
            audio::play(Sound::Place, cx);
            self.edited(cx);
            self.show_note(note, cx);
            self.sync_note(window, cx);
            if let Some(writing) = &self.writing {
                writing.title.update(cx, |input, cx| input.focus(window, cx));
                // The word it starts with is there to be typed over.
                window.on_next_frame(|window, cx| {
                    window.dispatch_action(Box::new(component::input::SelectAll), cx);
                });
            }
        }
    }

    /// Adds a title block or a legend, or brings the one that is there up to date.
    pub fn write_note(&mut self, what: Written, cx: &mut Context<Self>) {
        let Some(rack) = self.rack_for_notes(cx) else { return };
        let there = kept::on_rack(self.document(), rack.as_str()).any(|n| Written::of(n) == Some(what));
        let label = match (what, there) {
            (_, true) => "Bring note up to date",
            (Written::TitleBlock, _) => "Add title block",
            (Written::Legend, _) => "Add legend",
        };
        let mut added = None;
        let changed = self.edit(label, cx, |d| added = kept::add_written(d, rack.as_str(), what));
        if changed {
            audio::play(Sound::Place, cx);
            self.edited(cx);
        }
        let name = if what == Written::Legend { "legend" } else { "title block" };
        match (added, changed) {
            (Some(note), true) => {
                self.show_note(note, cx);
                let words = if there { "Brought the {} up to date." } else { "Added a {}." };
                self.say_done(words.replace("{}", name), cx);
            }
            (Some(note), false) => {
                self.show_note(note, cx);
                self.say(format!("The {name} is up to date."), crate::ui::Tone::Info, cx);
            }
            _ => {}
        }
    }

    /// Chooses a note and looks at its rack close up, where notes are drawn.
    pub(super) fn show_note(&mut self, note: Id, cx: &mut Context<Self>) {
        if !self.single {
            self.show_single(true, cx);
        }
        self.choose_note(note, cx);
        self.refit(cx);
    }

    pub(super) fn choose_note(&mut self, note: Id, cx: &mut Context<Self>) {
        self.keep_fields(cx);
        self.session.update(cx, |s, cx| s.select(Default::default(), false, cx));
        self.cable = None;
        self.unfollow(cx);
        self.note = Some(note);
        self.tab = super::view::Tab::Details;
        cx.notify();
    }

    /// The note that is chosen, for tests.
    pub fn chosen_note(&self) -> Option<&Id> {
        self.note.as_ref()
    }

    /// The middle of a note's top edge on the floor. Used by tests.
    pub fn note_point(&self, note: &str) -> Option<nexmap_model::Point> {
        let index = self.only()?;
        let scale = self.camera.borrow().view.scale;
        let note = self.document().objects.get(note)?;
        let at = place(&self.floor, index, note, beside(self.names, scale))?;
        Some(nexmap_model::Point { x: at.x + at.width / 2., y: at.y + 6. })
    }

    /// Puts a note's corner somewhere on the floor, or its right edge there when it
    /// is being made wider. Ends with [`crate::editor::Session::finish_drag`].
    pub(super) fn drag_note(
        &mut self,
        id: &Id,
        at: nexmap_model::Point,
        widen: bool,
        cx: &mut Context<Self>,
    ) {
        let scale = self.camera.borrow().view.scale;
        let Some(index) = self.only() else { return };
        let (Some(rack), Some(cabinet)) = (self.floor.rack(index).cloned(), self.floor.cabinet(index)) else {
            return;
        };
        let aside = beside(self.names, scale);
        let Some(note) = self.document().objects.get(id.as_str()) else { return };
        if widen {
            let Some(area) = place(&self.floor, index, note, aside) else { return };
            let width = ((at.x - area.x) / kept::SCALE).clamp(80., 900.);
            let size = match &note.content {
                ObjectContent::Text { font_size, .. } => font_size.unwrap_or(14.),
                _ => 14.,
            };
            self.session.update(cx, |s, cx| {
                s.drag_edit("Resize note", cx, |d| {
                    d.objects.update(id.as_str(), |o| {
                        o.width = width;
                        if let ObjectContent::Text { blocks, .. } = &o.content {
                            o.height = kept::height_of(blocks, size, width);
                        }
                    });
                });
            });
            return;
        }
        let (mut x, y) = (at.x - cabinet.x, at.y - cabinet.y);
        if x >= cabinet.width {
            // Out of the column of names, which belongs to the names.
            x = (x - aside).max(cabinet.width + 1.);
        }
        let to = kept::to_file(&rack, nexmap_model::Point { x, y });
        self.session.update(cx, |s, cx| {
            s.drag_edit("Move note", cx, |d| {
                d.objects.update(id.as_str(), |o| (o.x, o.y) = (to.x, to.y));
            });
        });
    }

    /// Moves the chosen note by keyboard. Returns whether there was one.
    pub(super) fn nudge_note(&mut self, dx: f64, dy: f64, cx: &mut Context<Self>) -> bool {
        let Some(id) = self.note.clone() else { return false };
        if self.edit("Move note", cx, |d| {
            d.objects.update(id.as_str(), |o| (o.x, o.y) = (o.x + dx, o.y + dy));
        }) {
            audio::play(Sound::Snap, cx);
        }
        true
    }

    // ---- writing ---------------------------------------------------------

    /// Brings the note's fields in line with the note that is chosen.
    pub(super) fn sync_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let note = self.note.as_ref().and_then(|id| self.document().objects.get(id.as_str()));
        let Some(note) = note else {
            self.writing = None;
            return;
        };
        let (id, now) = (note.id.clone(), text::to_plain(&note.content));
        match &mut self.writing {
            Some(writing) if writing.note == id => {
                let (title, body) = (writing.title.clone(), writing.body.clone());
                // A line break just typed is not in the design yet, and must stay.
                let typed = (title.read(cx).value().to_string(), body.read(cx).value().to_string());
                if writing.known != now && settled(&typed) != now {
                    writing.known = now.clone();
                    if title.read(cx).value() != now.0 {
                        title.update(cx, |input, cx| input.set_value(now.0, window, cx));
                    }
                    if body.read(cx).value() != now.1 {
                        body.update(cx, |input, cx| input.set_value(now.1, window, cx));
                    }
                }
            }
            _ => {
                let (heading, words) = now.clone();
                let title =
                    cx.new(|cx| InputState::new(window, cx).placeholder("No heading").default_value(heading));
                let body = cx.new(|cx| TextareaState::new(window, cx).rows(6).default_value(words));
                let typed = |this: &mut Self, event: &InputEvent, cx: &mut Context<Self>| match event {
                    InputEvent::Change => this.type_note(cx),
                    InputEvent::Blur => this.session.update(cx, |s, cx| s.finish_typing(cx)),
                    _ => {}
                };
                let events = [
                    cx.subscribe(&title, move |this, _, event, cx| typed(this, event, cx)),
                    cx.subscribe(&body, move |this, _, event, cx| typed(this, event, cx)),
                ];
                self.writing = Some(Writing { note: id, title, body, known: now, _events: events });
            }
        }
    }

    /// Stores what is typed as it is typed. All of it becomes one step.
    fn type_note(&mut self, cx: &mut Context<Self>) {
        let Some(writing) = &mut self.writing else { return };
        let now = (writing.title.read(cx).value().to_string(), writing.body.read(cx).value().to_string());
        // Setting the fields from the design is not typing.
        if now == writing.known {
            return;
        }
        writing.known.clone_from(&now);
        let id = writing.note.clone();
        let field = format!("rack-note-{id}");
        let blocks = text::from_plain(&now.0, &now.1);
        self.session.update(cx, |s, cx| {
            s.type_in(&field, "Edit note", cx, |d| kept::set_blocks(d, &id, blocks));
        });
    }

    /// Types into the note that is chosen, as a person would. Used by tests.
    pub fn type_in_note(&mut self, words: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_note(window, cx);
        if let Some(writing) = &self.writing {
            let (body, words) = (writing.body.clone(), words.to_owned());
            body.update(cx, |input, cx| input.set_value(words, window, cx));
            self.type_note(cx);
        }
    }

    fn point_at(&mut self, note: &Id, device: Option<Id>, cx: &mut Context<Self>) {
        self.edit("Point note", cx, |d| {
            d.objects.update(note.as_str(), |o| {
                if let ObjectContent::Text { anchor, .. } = &mut o.content {
                    *anchor = device.map(|id| Anchor::Device { id });
                }
            });
        });
        audio::play(Sound::Snap, cx);
    }

    // ---- the inspector ---------------------------------------------------

    pub(super) fn render_note(&mut self, id: &Id, cx: &mut Context<Self>) -> Div {
        let Some(note) = self.document().objects.get(id.as_str()).cloned() else { return div() };
        let Some(writing) = &self.writing else { return div() };
        let (heading, words) = (writing.title.clone(), writing.body.clone());
        let written = Written::of(&note);
        let ObjectContent::Text { rack_scope: Some(rack), .. } = &note.content else { return div() };
        let rack = rack.clone();
        let target = kept::target(self.document(), &note).cloned();
        let muted = cx.theme().muted_foreground;
        let name = match written {
            Some(Written::TitleBlock) => "Title block",
            Some(Written::Legend) => "Legend",
            None => "Note",
        };
        let on = self.document().racks.get(rack.as_str()).map(|r| format!("On {}", r.name));
        let mut page =
            div().flex().flex_col().child(self.title(Icon::Note, name.into(), on.unwrap_or_default(), cx));
        if let Some(what) = written {
            let current = kept::is_current(self.document(), rack.as_str(), &note, what);
            let about = if current {
                "Written from the design. It says what the design says now."
            } else {
                "The design has changed since this was written."
            };
            page = page.child(
                section("From the design", cx).child(div().text_sm().child(about)).child(
                    Button::new("rack-note-refresh")
                        .outline()
                        .small()
                        .icon(icon(Icon::Refresh))
                        .label("Bring up to date")
                        .on_click(cx.listener(move |this, _, _, cx| this.write_note(what, cx))),
                ),
            );
        }
        page = page.child(
            section("Words", cx)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(eyebrow("Heading", cx))
                        .child(Input::new(&heading).small().aria_label("Heading")),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(eyebrow("Text", cx))
                        .child(Textarea::new(&words).aria_label("Text")),
                )
                .child(div().text_xs().text_color(muted).child(
                    if kept::is_formatted(&note) && written.is_none() {
                        "This note has formatting that plain text cannot hold. Typing here takes it out."
                    } else {
                        "A line that starts with a dash is a bullet."
                    },
                )),
        );
        let gear: Vec<(Id, String)> = self
            .floor
            .place_of(&rack)
            .map(|i| self.floor.top_down(i).into_iter().map(|d| (d.id.clone(), d.name.clone())).collect())
            .unwrap_or_default();
        let shown = target.as_ref().and_then(|t| self.floor.device(t)).map(|d| d.name.clone());
        let this = cx.entity().downgrade();
        let own = id.clone();
        page = page.child(
            section("Points at", cx).child(
                Button::new("rack-note-target")
                    .outline()
                    .small()
                    .w_full()
                    .label(shown.unwrap_or_else(|| "Nothing".into()))
                    .dropdown_caret(true)
                    .dropdown_menu(move |menu, _, _| {
                        let choose = |device: Option<Id>, name: String| {
                            let (this, own) = (this.clone(), own.clone());
                            PopupMenuItem::new(name).on_click(move |_, _, cx| {
                                let _ = this.update(cx, |this, cx| this.point_at(&own, device.clone(), cx));
                            })
                        };
                        let menu = menu.scrollable(true).max_h(px(320.)).item(choose(None, "Nothing".into()));
                        gear.iter()
                            .fold(menu, |menu, (id, name)| menu.item(choose(Some(id.clone()), name.clone())))
                    }),
            ),
        );
        page.child(
            div()
                .px_4()
                .py_3()
                .flex()
                .flex_col()
                .gap_2()
                .items_start()
                .child(
                    Button::new("rack-note-delete")
                        .outline()
                        .small()
                        .icon(icon(Icon::Trash))
                        .label("Delete note")
                        .on_click(cx.listener(|this, _, _, cx| this.delete(cx))),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child("Drag it to move it, or its right edge to change its width."),
                ),
        )
    }

    /// The notes on a rack, with ways to add more.
    pub(super) fn render_notes(&self, rack: &Id, cx: &mut Context<Self>) -> Div {
        let notes: Vec<(Id, SharedString, &'static str)> = kept::on_rack(self.document(), rack.as_str())
            .map(|n| {
                let kind = match Written::of(n) {
                    Some(Written::TitleBlock) => "title block",
                    Some(Written::Legend) => "legend",
                    None => "",
                };
                (n.id.clone(), title(n), kind)
            })
            .collect();
        let has = |kind: &str| notes.iter().any(|n| n.2 == kind);
        let (titled, keyed) = (has("title block"), has("legend"));
        let muted = cx.theme().muted_foreground;
        let heading = if notes.is_empty() {
            "On the drawing".into()
        } else {
            format!("On the drawing · {}", notes.len())
        };
        section(heading, cx)
            .when(notes.is_empty(), |el| {
                el.child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child("Notes stand beside the rack here, and on every rack drawing you export."),
                )
            })
            .child(div().flex().flex_col().mx(px(-8.)).children(notes.into_iter().map(|(id, name, kind)| {
                let to = id.clone();
                row(
                    key("rack-note-row", element_name(&id)),
                    name.clone(),
                    self.note.as_ref() == Some(&id),
                    cx,
                )
                .child(icon(Icon::Note).size(px(13.)).flex_none().text_color(muted))
                .child(div().flex_1().min_w_0().truncate().text_sm().child(name))
                .child(div().flex_none().font_family(MONO).text_xs().text_color(muted).child(kind))
                .on_click(cx.listener(move |this, _, _, cx| this.show_note(to.clone(), cx)))
            })))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1p5()
                    .child(
                        Button::new("rack-add-note")
                            .outline()
                            .xsmall()
                            .label("Add a note")
                            .on_click(cx.listener(|this, _, window, cx| this.add_note(window, cx))),
                    )
                    .when(!titled, |el| {
                        el.child(
                            Button::new("rack-add-title").outline().xsmall().label("Title block").on_click(
                                cx.listener(|this, _, _, cx| this.write_note(Written::TitleBlock, cx)),
                            ),
                        )
                    })
                    .when(!keyed, |el| {
                        el.child(
                            Button::new("rack-add-legend")
                                .outline()
                                .xsmall()
                                .label("Legend")
                                .on_click(cx.listener(|this, _, _, cx| this.write_note(Written::Legend, cx))),
                        )
                    }),
            )
    }
}
