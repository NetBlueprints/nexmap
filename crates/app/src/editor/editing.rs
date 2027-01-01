//! Changing names and notes where they are drawn.

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        input::{Input, InputEvent, InputState},
    },
    *,
};
use nexmap_model::{Id, ObjectContent, Point, Rect};

use super::{
    canvas::Canvas,
    ink::Ink,
    notes,
    writer::{Formats, Writer, WriterEvent},
};

use crate::ui::Held;

pub struct Editing {
    pub id: Id,
    field: Field,
    _typing: Subscription,
}

enum Field {
    Line(Entity<InputState>, Held),
    Note {
        writer: Entity<Writer>,
        /// It was only just added, so it is not worth keeping without words.
        new: bool,
    },
}

impl Canvas {
    /// Opens the name of a device, link or zone, or the text of a note, for typing.
    pub fn edit_text(&mut self, id: &Id, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_editing(true, cx);
        self.renew_scene(cx);
        let session = self.session.read(cx);
        let document = session.document();
        let mut note = None;
        let text = if let Some(d) = document.devices.get(id.as_str()) {
            d.name.clone()
        } else if let Some(l) = document.links.get(id.as_str()) {
            l.name.clone().unwrap_or_default()
        } else if let Some(o) = document.objects.get(id.as_str()) {
            match &o.content {
                ObjectContent::Shape { label, .. } => label.clone().unwrap_or_default(),
                ObjectContent::Text { blocks, .. } => {
                    note = Some(blocks.clone());
                    String::new()
                }
                _ => return,
            }
        } else {
            return;
        };
        self.session.update(cx, |session, cx| session.select([id.clone()].into(), false, cx));
        let (field, typing) = match note {
            Some(blocks) => {
                let writer = cx.new(|cx| Writer::new(&blocks, Formats::Note, "Note", window, cx));
                writer.focus_handle(cx).focus(window, cx);
                let heard = cx.subscribe_in(&writer, window, |this, _, event, window, cx| match event {
                    WriterEvent::Changed => cx.notify(),
                    WriterEvent::Left => this.finish_editing(true, cx),
                    WriterEvent::TooMuch => {
                        this.session.update(cx, |session, cx| session.say(super::writer::too_much(), cx));
                    }
                    // Undo takes the words back. Losing them to one key would be worse.
                    WriterEvent::Escaped => {
                        this.finish_editing(true, cx);
                        this.focus.focus(window, cx);
                    }
                });
                (Field::Note { writer, new: false }, heard)
            }
            None => {
                let state = cx.new(|cx| InputState::new(window, cx).placeholder("Name").default_value(text));
                // Typing replaces the old name, as it does everywhere else.
                state.update(cx, |state, cx| {
                    state.focus(window, cx);
                    state.select_all(window, cx);
                });
                let heard =
                    cx.subscribe_in(&state, window, |this, _, event: &InputEvent, window, cx| match event {
                        InputEvent::PressEnter { .. } => {
                            this.finish_editing(true, cx);
                            this.focus.focus(window, cx);
                        }
                        InputEvent::Blur => this.finish_editing(true, cx),
                        _ => {}
                    });
                let shown = Held::in_field(&state, cx);
                (Field::Line(state, shown), heard)
            }
        };
        self.editing = Some(Editing { id: id.clone(), field, _typing: typing });
        cx.notify();
    }

    /// Opens a note that was just added. It goes again if nothing is written in it.
    pub(super) fn write_new_note(&mut self, id: &Id, window: &mut Window, cx: &mut Context<Self>) {
        self.edit_text(id, window, cx);
        if let Some(Editing { field: Field::Note { new, .. }, .. }) = &mut self.editing {
            *new = true;
        }
    }

    /// Stores a name or a note that is still being typed on the drawing, before the design is saved
    /// or left.
    pub fn keep_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.is_some() {
            self.finish_editing(true, cx);
            self.focus.focus(window, cx);
        }
    }

    /// Keeps what was typed, or puts the old text back.
    pub(super) fn finish_editing(&mut self, keep: bool, cx: &mut Context<Self>) {
        let Some(editing) = self.editing.take() else { return };
        cx.notify();
        let id = editing.id;
        match editing.field {
            Field::Line(state, shown) if keep => {
                let Some(text) = shown.typed(&state, cx).map(|text| text.trim().to_owned()) else { return };
                self.session.update(cx, |session, cx| {
                    session.edit("Rename", cx, |document| {
                        let some = (!text.is_empty()).then(|| text.clone());
                        document.devices.update(id.as_str(), |d| d.name = text);
                        document.links.update(id.as_str(), |l| l.name = some.clone());
                        document.objects.update(id.as_str(), |o| {
                            if let ObjectContent::Shape { label, .. } = &mut o.content {
                                *label = some;
                            }
                        });
                    })
                });
            }
            Field::Line(..) => {}
            Field::Note { writer, new } => {
                let writer = writer.read(cx);
                let (blank, changed) = (writer.is_blank(), writer.is_changed() && keep);
                let blocks = writer.blocks();
                // With the button to take it out beside the drawing, where the note is chosen.
                let text = writer.text();
                // It is judged as it is left, and that has to come before anybody asks.
                if changed {
                    crate::secrets::left_field(&text, cx);
                }
                let count = if changed { crate::secrets::waiting(&text, cx).len() } else { 0 };
                self.session.update(cx, |session, cx| {
                    // A note left empty was not wanted.
                    if (blank || !keep) && new || (blank && changed) {
                        session.edit("Remove empty note", cx, |document| {
                            document.objects.remove(id.as_str());
                        });
                    } else if changed {
                        session.edit("Edit note", cx, |document| {
                            document.objects.update(id.as_str(), |o| {
                                if let ObjectContent::Text { blocks: old, .. } = &mut o.content {
                                    *old = blocks;
                                }
                            });
                        });
                    }
                    if count > 0 {
                        session.remark(crate::secrets::remark(count), cx);
                    }
                });
            }
        }
    }

    /// Where the text being edited is drawn, in canvas pixels.
    fn editor_place(&self, id: &Id) -> Option<Rect> {
        let screen = |r: Rect| {
            let at = self.viewport.to_screen(Point { x: r.x, y: r.y });
            Rect {
                x: at.x,
                y: at.y,
                width: r.width * self.viewport.scale,
                height: r.height * self.viewport.scale,
            }
        };
        let around = |c: Point, width: f64| Rect { x: c.x - width / 2., y: c.y - 13., width, height: 26. };
        if let Some(node) = self.scene.node(id) {
            let tile = screen(node.tile);
            let under = tile.y + tile.height + 13.;
            let above = tile.y - node.raised * self.viewport.scale - 16.;
            let y = if node.raised > 0. { above } else { under };
            let c = Point { x: tile.x + tile.width / 2., y };
            return Some(around(c, 170.));
        }
        if let Some(i) = self.scene.wires.iter().position(|w| w.id == *id) {
            let label = self.scene.labels().get(i).copied().flatten();
            let at = label.unwrap_or_else(|| super::scene::along(&self.scene.wires[i].path, 0.5));
            return Some(around(self.viewport.to_screen(at), 170.));
        }
        if let Some(zone) = self.scene.zones.iter().find(|z| z.id == *id) {
            let label = screen(zone.name_area(self.viewport.scale).unwrap_or(zone.label_area()));
            return Some(Rect { x: label.x - 6., y: label.y - 6., width: 190., height: 26. });
        }
        let card = screen(self.scene.cards.iter().find(|c| c.id == *id)?.area);
        Some(Rect { width: card.width.max(120.), height: card.height.max(40.), ..card })
    }

    pub(super) fn editor_field(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let editing = self.editing.as_ref()?;
        let place = self.editor_place(&editing.id)?;
        let holder = div()
            .absolute()
            .left(px(place.x as f32))
            .top(px(place.y as f32))
            .w(px(place.width as f32))
            .bg(cx.theme().background)
            .rounded(cx.theme().radius)
            .occlude()
            .capture_action(cx.listener(|this, _: &component::input::Escape, window, cx| {
                let note = this.editing.as_ref().is_some_and(|e| matches!(e.field, Field::Note { .. }));
                this.finish_editing(note, cx);
                this.focus.focus(window, cx);
                cx.stop_propagation();
            }));
        Some(match &editing.field {
            Field::Line(state, _) => {
                holder.child(Input::new(state).small().aria_label("Name")).into_any_element()
            }
            Field::Note { writer, .. } => self.note_editor(&editing.id, writer, place, cx)?,
        })
    }

    /// The text of a note over the note itself, set as it will be drawn, with the
    /// formatting buttons above it.
    fn note_editor(
        &self,
        id: &Id,
        writer: &Entity<Writer>,
        place: Rect,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        /// The room that the buttons take.
        const TOOLS: f64 = 34.;
        let object = self.session.read(cx).document().objects.get(id.as_str())?;
        let ObjectContent::Text { font_size, color, .. } = &object.content else { return None };
        let zoom = self.viewport.scale;
        // Small print is made big enough to work in.
        let size = (notes::text_size(*font_size) * zoom).max(11.) as f32;
        let ink = color.as_deref().and_then(Ink::parse).map(|ink| ink.on(cx.theme().is_dark()));
        let tools = writer.update(cx, |writer, cx| {
            (writer.size, writer.ink) = (px(size), ink);
            writer.tools(cx)
        });
        let theme = cx.theme();
        let (page, ring, popover, border) = (theme.background, theme.ring, theme.popover, theme.border);
        // Under the note when there is no room above it.
        let below = place.y < TOOLS + 48.;
        let pad = px((notes::PADDING * zoom).max(6.) as f32);
        let tools = div()
            .flex()
            .flex_none()
            .p_0p5()
            .rounded(theme.radius)
            .border_1()
            .border_color(border)
            .bg(popover)
            .shadow_md()
            .child(tools);
        let text = div()
            .w(px(place.width as f32))
            .min_h(px(place.height as f32))
            .p(pad)
            .rounded(px(4.))
            .border_1()
            .border_color(ring)
            .bg(page)
            .child(writer.clone());
        let holder = div()
            .track_focus(writer.read(cx).frame())
            .absolute()
            .left(px(place.x as f32))
            .top(px((if below { place.y } else { place.y - TOOLS }) as f32))
            .flex()
            .flex_col()
            .items_start()
            .gap(px(4.))
            .occlude();
        Some(
            if below { holder.child(text).child(tools) } else { holder.child(tools).child(text) }
                .into_any_element(),
        )
    }
}
