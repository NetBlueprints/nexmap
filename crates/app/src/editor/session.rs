use std::collections::HashSet;

use gpui_kit::{Context, EventEmitter};
use nexmap_model::{Device, DeviceType, Document, Editor, Id, Link, MAX_COORD, MergeKey, Point, Rect};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Select,
    Pan,
    Connect,
}

/// Something happened that other parts of the app may react to.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Edited,
    SelectionChanged,
}

/// An open project: the document, its history, and what is selected.
/// Views read it and change it only through these methods.
pub struct Session {
    editor: Editor,
    selection: HashSet<Id>,
    pub tool: Tool,
    /// Numbers each drag, so two never share an undo step.
    gesture: u64,
}

impl EventEmitter<Event> for Session {}

impl Session {
    pub fn new(document: Document) -> Self {
        Self { editor: Editor::new(document), selection: HashSet::new(), tool: Tool::default(), gesture: 0 }
    }

    pub fn document(&self) -> &Document {
        self.editor.document()
    }

    pub fn editor(&self) -> &Editor {
        &self.editor
    }

    pub fn selection(&self) -> &HashSet<Id> {
        &self.selection
    }

    /// Whether the object's layer is shown. A missing layer counts as shown, so
    /// a damaged file never hides anything.
    pub fn is_visible(&self, layer: &Id) -> bool {
        self.document().layers.get(layer.as_str()).is_none_or(|l| l.visible)
    }

    fn can_move(&self, device: &Device) -> bool {
        !device.is_locked() && self.document().layers.get(device.layer_id.as_str()).is_none_or(|l| !l.locked)
    }

    /// The topmost visible device at a point in the drawing. `reach` widens the
    /// target, so small devices stay easy to hit when zoomed out.
    pub fn device_at(&self, p: Point, reach: f64) -> Option<&Device> {
        self.document()
            .devices
            .iter()
            .enumerate()
            .filter(|(_, d)| {
                let b = d.bounds();
                let wide = Rect {
                    x: b.x - reach,
                    y: b.y - reach,
                    width: b.width + 2. * reach,
                    height: b.height + 2. * reach,
                };
                wide.contains(p) && self.is_visible(&d.layer_id)
            })
            .max_by(|(i, a), (j, b)| a.z.unwrap_or(0.).total_cmp(&b.z.unwrap_or(0.)).then(i.cmp(j)))
            .map(|(_, d)| d)
    }

    /// The box around every visible device and object, or `None` for an empty design.
    pub fn bounds(&self) -> Option<Rect> {
        let document = self.document();
        let devices = document.devices.iter().filter(|d| self.is_visible(&d.layer_id)).map(Device::bounds);
        let objects = document.objects.iter().filter(|o| self.is_visible(&o.layer_id)).map(|o| o.bounds());
        devices.chain(objects).reduce(|a, b| a.union(&b))
    }

    /// Adds every member of any group touched by `ids`.
    fn with_groups(&self, ids: HashSet<Id>) -> HashSet<Id> {
        let devices = &self.document().devices;
        let groups: HashSet<&Id> =
            ids.iter().filter_map(|id| devices.get(id.as_str())?.group_id.as_ref()).collect();
        if groups.is_empty() {
            return ids;
        }
        let members = devices.iter().filter(|d| d.group_id.as_ref().is_some_and(|g| groups.contains(g)));
        let mut all = ids.clone();
        all.extend(members.map(|d| d.id.clone()));
        all
    }

    pub fn select(&mut self, ids: HashSet<Id>, add: bool, cx: &mut Context<Self>) {
        let mut next = self.with_groups(ids);
        if add {
            next.extend(self.selection.iter().cloned());
        }
        self.set_selection(next, cx);
    }

    pub fn toggle(&mut self, id: &Id, cx: &mut Context<Self>) {
        let members = self.with_groups(HashSet::from([id.clone()]));
        let next = if self.selection.contains(id) {
            self.selection.difference(&members).cloned().collect()
        } else {
            self.selection.union(&members).cloned().collect()
        };
        self.set_selection(next, cx);
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        let all = self
            .document()
            .devices
            .iter()
            .filter(|d| self.is_visible(&d.layer_id))
            .map(|d| d.id.clone())
            .collect();
        self.set_selection(all, cx);
    }

    fn set_selection(&mut self, next: HashSet<Id>, cx: &mut Context<Self>) {
        if next != self.selection {
            self.selection = next;
            cx.emit(Event::SelectionChanged);
            cx.notify();
        }
    }

    /// Runs an edit as one undo step.
    pub fn edit(&mut self, label: &str, cx: &mut Context<Self>, edit: impl FnOnce(&mut Document)) -> bool {
        let changed = self.editor.edit(label, edit);
        self.after_change(changed, cx)
    }

    /// Records that `document` reached disk. Edits made since then stay unsaved.
    pub fn mark_saved(&mut self, document: Document, cx: &mut Context<Self>) {
        self.editor.mark_saved(document);
        cx.notify();
    }

    pub fn has_unsaved_changes(&self) -> bool {
        self.editor.has_unsaved_changes()
    }

    fn after_change(&mut self, changed: bool, cx: &mut Context<Self>) -> bool {
        if changed {
            let document = self.editor.document();
            let kept: HashSet<Id> = self
                .selection
                .iter()
                .filter(|id| {
                    let id = id.as_str();
                    document.devices.contains(id)
                        || document.links.contains(id)
                        || document.objects.contains(id)
                })
                .cloned()
                .collect();
            self.set_selection(kept, cx);
            cx.emit(Event::Edited);
            cx.notify();
        }
        changed
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) -> bool {
        let changed = self.editor.undo().is_some();
        self.after_change(changed, cx)
    }

    pub fn redo(&mut self, cx: &mut Context<Self>) -> bool {
        let changed = self.editor.redo().is_some();
        self.after_change(changed, cx)
    }

    /// Where the selected devices that may move are now, for the start of a drag.
    pub fn movable_selection(&self) -> Vec<(Id, Point)> {
        self.selection
            .iter()
            .filter_map(|id| self.document().devices.get(id.as_str()))
            .filter(|d| self.can_move(d))
            .map(|d| (d.id.clone(), Point { x: d.x, y: d.y }))
            .collect()
    }

    /// Places devices relative to where a drag began. A whole drag is one step.
    pub fn drag_to(&mut self, origins: &[(Id, Point)], dx: f64, dy: f64, cx: &mut Context<Self>) {
        self.move_from(origins, dx, dy, MergeKey::Gesture(self.gesture), cx);
    }

    fn move_from(
        &mut self,
        origins: &[(Id, Point)],
        dx: f64,
        dy: f64,
        key: MergeKey,
        cx: &mut Context<Self>,
    ) {
        let changed = self.editor.edit_merged("Move", key, |document| {
            for (id, from) in origins {
                document.devices.update(id.as_str(), |d| {
                    d.x = (from.x + dx).clamp(-MAX_COORD, MAX_COORD);
                    d.y = (from.y + dy).clamp(-MAX_COORD, MAX_COORD);
                });
            }
        });
        self.after_change(changed, cx);
    }

    pub fn finish_drag(&mut self) {
        self.gesture += 1;
        self.editor.finish_merge();
    }

    pub fn nudge(&mut self, dx: f64, dy: f64, cx: &mut Context<Self>) {
        let origins = self.movable_selection();
        if !origins.is_empty() {
            self.move_from(&origins, dx, dy, MergeKey::Typing("nudge".into()), cx);
        }
    }

    /// Deletes the selection, except devices that are locked.
    pub fn delete_selection(&mut self, cx: &mut Context<Self>) -> bool {
        let gone: HashSet<Id> = self
            .selection
            .iter()
            .filter(|id| self.document().devices.get(id.as_str()).is_none_or(|d| self.can_move(d)))
            .cloned()
            .collect();
        self.edit("Delete", cx, |document| {
            document.remove_devices(&gone);
            document.links.retain(|l| !gone.contains(&l.id));
            document.objects.retain(|o| !gone.contains(&o.id));
        })
    }

    /// Adds a device centred on a point and selects it.
    pub fn add_device(&mut self, device_type: DeviceType, at: Point, cx: &mut Context<Self>) -> Option<Id> {
        let layer = self.open_layer()?;
        let mut device = Device::new(device_type, at.x, at.y, layer);
        device.x -= device.width / 2.;
        device.y -= device.height / 2.;
        let id = device.id.clone();
        self.edit("Add device", cx, |document| {
            document.devices.insert(device);
        });
        self.set_selection(HashSet::from([id.clone()]), cx);
        Some(id)
    }

    /// Links two devices. Linking a device to itself does nothing.
    pub fn connect(&mut self, from: &Id, to: &Id, cx: &mut Context<Self>) -> bool {
        let devices = &self.document().devices;
        if from == to || !devices.contains(from.as_str()) || !devices.contains(to.as_str()) {
            return false;
        }
        let Some(layer) = self.open_layer() else { return false };
        let link = Link::new(from.clone(), to.clone(), layer);
        self.edit("Connect", cx, |document| {
            document.links.insert(link);
        })
    }

    /// The first layer that is shown and unlocked, for new objects.
    fn open_layer(&self) -> Option<Id> {
        let layers = &self.document().layers;
        layers.iter().find(|l| l.visible && !l.locked).or_else(|| layers.at(0)).map(|l| l.id.clone())
    }
}
