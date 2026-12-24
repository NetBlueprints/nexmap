//! Changing names and notes where they are drawn.

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        input::{Input, InputEvent, InputState, Textarea, TextareaState},
    },
    *,
};
use nexmap_model::{Id, ObjectContent, Point, Rect};

use super::{canvas::Canvas, notes};

pub struct Editing {
    pub id: Id,
    field: Field,
    _typing: Subscription,
}

enum Field {
    Line(Entity<InputState>),
    Note(Entity<TextareaState>),
}

impl Canvas {
    /// Opens the name of a device, link or zone, or the text of a note, for typing.
    pub fn edit_text(&mut self, id: &Id, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_editing(true, cx);
        self.renew_scene(cx);
        let session = self.session.read(cx);
        let document = session.document();
        let (text, note) = if let Some(d) = document.devices.get(id.as_str()) {
            (d.name.clone(), false)
        } else if let Some(l) = document.links.get(id.as_str()) {
            (l.name.clone().unwrap_or_default(), false)
        } else if let Some(o) = document.objects.get(id.as_str()) {
            match &o.content {
                ObjectContent::Shape { label, .. } => (label.clone().unwrap_or_default(), false),
                ObjectContent::Text { .. } => {
                    let (heading, body) = notes::to_plain(&o.content);
                    (if heading.is_empty() { body } else { format!("{heading}\n{body}") }, true)
                }
                _ => return,
            }
        } else {
            return;
        };
        self.session.update(cx, |session, cx| session.select([id.clone()].into(), false, cx));
        let field = if note {
            let state = cx.new(|cx| {
                TextareaState::new(window, cx).placeholder("Heading, then the note").default_value(text)
            });
            state.update(cx, |state, cx| state.focus(window, cx));
            Field::Note(state)
        } else {
            let state = cx.new(|cx| InputState::new(window, cx).placeholder("Name").default_value(text));
            // Typing replaces the old name, as it does everywhere else.
            state.update(cx, |state, cx| {
                state.focus(window, cx);
                state.select_all(window, cx);
            });
            Field::Line(state)
        };
        let typing = match &field {
            Field::Line(state) => {
                cx.subscribe_in(state, window, |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } => {
                        this.finish_editing(true, cx);
                        this.focus.focus(window, cx);
                    }
                    InputEvent::Blur => this.finish_editing(true, cx),
                    _ => {}
                })
            }
            Field::Note(state) => cx.subscribe(state, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Blur) {
                    this.finish_editing(true, cx);
                }
            }),
        };
        self.editing = Some(Editing { id: id.clone(), field, _typing: typing });
        cx.notify();
    }

    /// Keeps what was typed, or puts the old text back.
    pub(super) fn finish_editing(&mut self, keep: bool, cx: &mut Context<Self>) {
        let Some(editing) = self.editing.take() else { return };
        cx.notify();
        if !keep {
            return;
        }
        let id = editing.id;
        match editing.field {
            Field::Line(state) => {
                let text = state.read(cx).value().trim().to_owned();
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
            Field::Note(state) => {
                let text = state.read(cx).value().trim_end().to_owned();
                self.session.update(cx, |session, cx| {
                    // A note left empty was not wanted.
                    if text.trim().is_empty() {
                        session.edit("Remove empty note", cx, |document| {
                            document.objects.remove(id.as_str());
                        });
                        return;
                    }
                    let (heading, body) = match text.split_once('\n') {
                        Some((heading, body)) => (heading, body),
                        None => ("", text.as_str()),
                    };
                    session.edit("Edit note", cx, |document| {
                        document.objects.update(id.as_str(), |o| {
                            // Untouched text keeps its formatting.
                            let (h, b) = notes::to_plain(&o.content);
                            if (h.as_str(), b.as_str()) != (heading, body)
                                && let ObjectContent::Text { blocks, .. } = &mut o.content
                            {
                                *blocks = notes::from_plain(heading, body);
                            }
                        });
                    });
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
            let c = Point { x: tile.x + tile.width / 2., y: tile.y + tile.height + 13. };
            return Some(around(c, 170.));
        }
        if let Some(i) = self.scene.wires.iter().position(|w| w.id == *id) {
            let label = self.scene.labels().get(i).copied().flatten();
            let at = label.unwrap_or_else(|| super::scene::along(&self.scene.wires[i].path, 0.5));
            return Some(around(self.viewport.to_screen(at), 170.));
        }
        if let Some(zone) = self.scene.zones.iter().find(|z| z.id == *id) {
            let label = screen(zone.label_area());
            return Some(Rect { x: label.x - 6., y: label.y - 6., width: 190., height: 26. });
        }
        let card = screen(self.scene.cards.iter().find(|c| c.id == *id)?.area);
        Some(Rect { width: card.width.max(180.), height: card.height.max(76.), ..card })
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
                this.finish_editing(false, cx);
                this.focus.focus(window, cx);
                cx.stop_propagation();
            }));
        Some(match &editing.field {
            Field::Line(state) => {
                holder.child(Input::new(state).small().aria_label("Name")).into_any_element()
            }
            Field::Note(state) => holder
                .child(Textarea::new(state).h(px(place.height as f32)).aria_label("Note"))
                .into_any_element(),
        })
    }
}
