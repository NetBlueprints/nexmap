use std::collections::HashSet;

use gpui_kit::{Context, EventEmitter, SharedString};
use nexmap_engine::{rules, topology::is_parked};
use nexmap_library::VersionReason;
use nexmap_model::{
    CanvasObject, Device, Document, Editor, Id, Link, MAX_COORD, MergeKey, ObjectContent, Point, Rect, View,
};
use nexmap_plan::naming::new_name;

use super::{library::Kind, review::Ask};
use crate::settings::{self, LinkArrow, LinkShape};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Select,
    Lasso,
    Pan,
    Connect,
    Note,
    Zone,
}

/// Something happened that other parts of the app may react to.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Edited,
    /// Something large changed the design. [`Session::take_earlier`] has it as it was.
    Outgrown,
    SelectionChanged,
    /// Show these on the canvas. They are already selected.
    Reveal(Vec<Id>),
    /// A few words for the person, such as why an edit was taken back.
    Notice(Notice),
    /// Work out a change and show it before it is made.
    Propose(Ask),
}

/// Something worth telling the person, with no answer needed.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub text: SharedString,
    pub refused: bool,
}

/// What became of an edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Changed,
    /// The design came out the same.
    Same,
    /// An enforced rule took it back, and the person has been told.
    Refused,
}

/// An edit that enforced rules took back, kept in case the person wants it anyway.
struct Refused {
    label: String,
    before: Document,
    after: Document,
    rules: Vec<String>,
    /// Set for a change too large to lose the design before it.
    large: Option<VersionReason>,
}

/// A field being typed in. All of it becomes one undo step.
struct Typing {
    field: String,
    before: Document,
}

/// An open project: the document, its history, and what is selected.
/// Views read it and change it only through these methods.
pub struct Session {
    editor: Editor,
    selection: HashSet<Id>,
    pub tool: Tool,
    /// Numbers each drag, so two never share an undo step.
    gesture: u64,
    typing: Option<Typing>,
    refused: Option<Refused>,
    /// The design as it was before each large change, until the project keeps it.
    earlier: Vec<(VersionReason, Document)>,
}

/// Large changes made before a design has a file, as many as are worth keeping.
const MOST_EARLIER: usize = 20;

impl EventEmitter<Event> for Session {}

impl Session {
    pub fn new(document: Document) -> Self {
        Self {
            editor: Editor::new(document),
            selection: HashSet::new(),
            tool: Tool::default(),
            gesture: 0,
            typing: None,
            refused: None,
            earlier: Vec::new(),
        }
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

    fn can_edit(&self, layer: &Id, locked: Option<bool>) -> bool {
        !locked.unwrap_or(false) && self.document().layers.get(layer.as_str()).is_none_or(|l| !l.locked)
    }

    /// Whether a device, note or zone may be moved. False for anything else.
    pub fn can_move(&self, id: &Id) -> bool {
        let document = self.document();
        if let Some(d) = document.devices.get(id.as_str()) {
            return self.can_edit(&d.layer_id, d.locked);
        }
        document.objects.get(id.as_str()).is_some_and(|o| self.can_edit(&o.layer_id, o.locked))
    }

    /// Whether a device is on the diagram: on a shown layer and already placed.
    pub fn is_drawn(&self, device: &Device) -> bool {
        self.is_visible(&device.layer_id) && !is_parked(device)
    }

    /// The box around every visible device and object, or `None` for an empty design.
    pub fn bounds(&self) -> Option<Rect> {
        let document = self.document();
        let devices = document.devices.iter().filter(|d| self.is_drawn(d)).map(Device::bounds);
        let objects = document.objects.iter().filter(|o| self.is_visible(&o.layer_id) && on_diagram(o));
        let objects = objects.map(CanvasObject::bounds);
        devices.chain(objects).reduce(|a, b| a.union(&b))
    }

    /// Adds every member of any group touched by `ids`.
    fn with_groups(&self, ids: HashSet<Id>) -> HashSet<Id> {
        let (devices, objects) = (&self.document().devices, &self.document().objects);
        let group = |id: &str| match devices.get(id) {
            Some(d) => d.group_id.as_ref(),
            None => objects.get(id)?.group_id.as_ref(),
        };
        let groups: HashSet<&Id> = ids.iter().filter_map(|id| group(id.as_str())).collect();
        if groups.is_empty() {
            return ids;
        }
        let is_member = |group: &Option<Id>| group.as_ref().is_some_and(|g| groups.contains(g));
        let mut all = ids.clone();
        all.extend(devices.iter().filter(|d| is_member(&d.group_id)).map(|d| d.id.clone()));
        all.extend(objects.iter().filter(|o| is_member(&o.group_id)).map(|o| o.id.clone()));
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
            .filter(|d| self.is_drawn(d))
            .map(|d| d.id.clone())
            .chain(
                self.document()
                    .objects
                    .iter()
                    .filter(|o| self.is_visible(&o.layer_id) && on_diagram(o))
                    .map(|o| o.id.clone()),
            )
            .collect();
        self.set_selection(all, cx);
    }

    /// Selects things and brings them into view.
    pub fn reveal(&mut self, ids: Vec<Id>, cx: &mut Context<Self>) {
        self.set_selection(ids.iter().cloned().collect(), cx);
        cx.emit(Event::Reveal(ids));
    }

    pub fn notice(&self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        cx.emit(Event::Notice(Notice { text: text.into(), refused: false }));
    }

    pub(super) fn set_selection(&mut self, next: HashSet<Id>, cx: &mut Context<Self>) {
        if next != self.selection {
            self.finish_typing(cx);
            self.selection = next;
            cx.emit(Event::SelectionChanged);
            cx.notify();
        }
    }

    /// Runs an edit as one undo step. An edit that would break an enforced rule is
    /// taken back, and the person is told which rule.
    pub fn edit(&mut self, label: &str, cx: &mut Context<Self>, edit: impl FnOnce(&mut Document)) -> bool {
        self.attempt(label, cx, edit) == Outcome::Changed
    }

    /// Like [`Self::edit`], and says whether nothing changed or a rule refused it.
    pub fn attempt(
        &mut self,
        label: &str,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Document),
    ) -> Outcome {
        self.finish_typing(cx);
        let before = self.document().clone();
        let mut after = None;
        let check = |before: &Document, next: &Document| {
            rules::check_enforced(before, next).inspect_err(|_| after = Some(next.clone()))
        };
        match self.editor.try_edit(label, edit, check) {
            Ok(changed) => {
                if self.after_change(changed, cx) {
                    Outcome::Changed
                } else {
                    Outcome::Same
                }
            }
            Err(blocked) => {
                self.refuse(label, before, after, &blocked, cx);
                Outcome::Refused
            }
        }
    }

    /// Like [`Self::edit`], for a change too large to lose the design before it: the
    /// project keeps that one as a version.
    pub fn edit_large(
        &mut self,
        reason: VersionReason,
        label: &str,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Document),
    ) -> bool {
        self.finish_typing(cx);
        let before = self.document().clone();
        let changed = match self.attempt(label, cx, edit) {
            Outcome::Changed => true,
            Outcome::Same => false,
            Outcome::Refused => {
                // The person may still have it made anyway.
                if let Some(refused) = &mut self.refused {
                    refused.large = Some(reason);
                }
                false
            }
        };
        if changed && !is_blank(&before) {
            if self.earlier.len() >= MOST_EARLIER {
                self.earlier.remove(0);
            }
            self.earlier.push((reason, before));
            cx.emit(Event::Outgrown);
        }
        changed
    }

    /// Hands over the designs from before large changes, the oldest first.
    pub fn take_earlier(&mut self) -> Vec<(VersionReason, Document)> {
        std::mem::take(&mut self.earlier)
    }

    /// Runs an edit that a person asked for by name. When it has nothing to do, it
    /// says so.
    pub fn edit_or_say(
        &mut self,
        label: &str,
        nothing: impl Into<SharedString>,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Document),
    ) -> bool {
        let outcome = self.attempt(label, cx, edit);
        if outcome == Outcome::Same {
            self.notice(nothing, cx);
        }
        outcome == Outcome::Changed
    }

    fn refuse(
        &mut self,
        label: &str,
        before: Document,
        after: Option<Document>,
        blocked: &rules::Blocked,
        cx: &mut Context<Self>,
    ) {
        let rules = blocked.violations.iter().map(|v| v.rule.clone()).collect();
        self.refused =
            after.map(|after| Refused { label: label.to_owned(), before, after, rules, large: None });
        cx.emit(Event::Notice(Notice { text: blocked.to_string().into(), refused: true }));
        cx.notify();
    }

    /// Whether the last edit was taken back and can still be made anyway.
    pub fn has_refused(&self) -> bool {
        self.refused.is_some()
    }

    /// Makes the edit that enforced rules took back, and stops enforcing those rules.
    /// Both are one step, so undoing it brings the rules back too.
    pub fn allow_refused(&mut self, cx: &mut Context<Self>) -> bool {
        self.finish_typing(cx);
        let Some(refused) = self.refused.take() else {
            self.notice("No change has been taken back.", cx);
            return false;
        };
        if *self.document() != refused.before {
            self.notice("The design has changed since. Make that change again.", cx);
            return false;
        }
        let Refused { label, mut after, rules, large, .. } = refused;
        stop_enforcing(&mut after, &rules);
        let make = |document: &mut Document| *document = after;
        let done = match large {
            Some(reason) => self.edit_large(reason, &label, cx, make),
            None => self.edit(&label, cx, make),
        };
        if done {
            let which = if rules.len() == 1 { "that rule is" } else { "those rules are" };
            self.notice(format!("Done, and {which} no longer enforced. Undo takes both back."), cx);
        }
        done
    }

    /// Runs one keystroke's edit. All edits with the same `field` make one step,
    /// however long the person pauses, until [`Self::finish_typing`].
    pub fn type_in(
        &mut self,
        field: &str,
        label: &str,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Document),
    ) -> bool {
        if self.typing.as_ref().is_none_or(|t| t.field != field) {
            self.finish_typing(cx);
            self.typing = Some(Typing { field: field.to_owned(), before: self.document().clone() });
        }
        let changed = self.editor.edit_merged(label, MergeKey::Gesture(self.gesture), edit);
        self.after_change(changed, cx)
    }

    /// Ends a run of typing. Enforced rules are checked now rather than at each
    /// letter, so a name can be cleared before a new one is typed.
    pub fn finish_typing(&mut self, cx: &mut Context<Self>) {
        let Some(typing) = self.typing.take() else { return };
        self.gesture += 1;
        self.editor.finish_merge();
        if typing.before.enforced_rules.as_ref().is_none_or(Vec::is_empty) {
            return;
        }
        if let Err(blocked) = rules::check_enforced(&typing.before, self.document()) {
            let after = self.document().clone();
            let label = self.editor.undo().unwrap_or_default();
            self.after_change(true, cx);
            self.refuse(&label, typing.before, Some(after), &blocked, cx);
        }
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
            self.refused = None;
            let document = self.editor.document();
            let kept: HashSet<Id> = self
                .selection
                .iter()
                .filter(|id| {
                    let id = id.as_str();
                    document.devices.contains(id)
                        || document.links.contains(id)
                        || document.objects.contains(id)
                        // The rack designer selects these.
                        || document.racks.contains(id)
                        || document.rack_cables.contains(id)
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
        self.finish_typing(cx);
        let changed = self.editor.undo().is_some();
        self.after_change(changed, cx)
    }

    pub fn redo(&mut self, cx: &mut Context<Self>) -> bool {
        self.finish_typing(cx);
        let before = self.document().clone();
        let changed = self.editor.redo().is_some();
        // A refused field edit can still be redone, so it is checked again here.
        if changed && let Err(blocked) = rules::check_enforced(&before, self.document()) {
            let after = self.document().clone();
            let label = self.editor.undo().unwrap_or_default();
            self.refuse(&label, before, Some(after), &blocked, cx);
            return false;
        }
        self.after_change(changed, cx)
    }

    /// Where the selected things that may move are now, for the start of a drag.
    pub fn movable_selection(&self) -> Vec<(Id, Point)> {
        let document = self.document();
        self.selection
            .iter()
            .filter(|id| self.can_move(id))
            .filter_map(|id| {
                let area = match document.devices.get(id.as_str()) {
                    Some(d) => d.bounds(),
                    None => document.objects.get(id.as_str())?.bounds(),
                };
                Some((id.clone(), Point { x: area.x, y: area.y }))
            })
            .collect()
    }

    /// The bends of links that move along because both their ends do.
    pub fn moving_bends(&self, origins: &[(Id, Point)]) -> Vec<(Id, Vec<Point>)> {
        let moving: HashSet<&Id> = origins.iter().map(|(id, _)| id).collect();
        let both = |l: &&Link| moving.contains(&l.source_id) && moving.contains(&l.target_id);
        let links = self.document().links.iter().filter(both);
        links.filter_map(|l| Some((l.id.clone(), l.waypoints.clone()?))).collect()
    }

    /// Places things relative to where a drag began. A whole drag is one step.
    pub fn drag_to(
        &mut self,
        origins: &[(Id, Point)],
        bends: &[(Id, Vec<Point>)],
        dx: f64,
        dy: f64,
        cx: &mut Context<Self>,
    ) {
        self.move_from(origins, bends, dx, dy, MergeKey::Gesture(self.gesture), cx);
    }

    fn move_from(
        &mut self,
        origins: &[(Id, Point)],
        bends: &[(Id, Vec<Point>)],
        dx: f64,
        dy: f64,
        key: MergeKey,
        cx: &mut Context<Self>,
    ) {
        self.finish_typing(cx);
        let moved = |p: &Point| Point {
            x: (p.x + dx).clamp(-MAX_COORD, MAX_COORD),
            y: (p.y + dy).clamp(-MAX_COORD, MAX_COORD),
        };
        let changed = self.editor.edit_merged("Move", key, |document| {
            for (id, from) in origins {
                let to = moved(from);
                if document.devices.update(id.as_str(), |d| (d.x, d.y) = (to.x, to.y)).is_none() {
                    document.objects.update(id.as_str(), |o| (o.x, o.y) = (to.x, to.y));
                }
            }
            for (id, points) in bends {
                document
                    .links
                    .update(id.as_str(), |l| l.waypoints = Some(points.iter().map(moved).collect()));
            }
        });
        self.after_change(changed, cx);
    }

    /// Changes part of the design again and again as one step, such as a resize.
    /// End it with [`Self::finish_drag`].
    pub fn drag_edit(&mut self, label: &str, cx: &mut Context<Self>, edit: impl FnOnce(&mut Document)) {
        let changed = self.editor.edit_merged(label, MergeKey::Gesture(self.gesture), edit);
        self.after_change(changed, cx);
    }

    pub fn finish_drag(&mut self) {
        self.gesture += 1;
        self.editor.finish_merge();
    }

    pub fn nudge(&mut self, dx: f64, dy: f64, cx: &mut Context<Self>) {
        let origins = self.movable_selection();
        if !origins.is_empty() {
            let bends = self.moving_bends(&origins);
            self.move_from(&origins, &bends, dx, dy, MergeKey::Typing("nudge".into()), cx);
        }
    }

    /// What is selected and may be deleted: not locked, nor on a locked layer.
    pub fn deletable(&self) -> HashSet<Id> {
        let links = &self.document().links;
        let free = |id: &&Id| match links.get(id.as_str()) {
            Some(link) => self.can_edit(&link.layer_id, None),
            None => self.can_move(id),
        };
        self.selection.iter().filter(free).cloned().collect()
    }

    /// Asks for the selection to be deleted. When rules rest on it, the person sees
    /// which ones first. Returns true if it has been deleted already.
    pub fn ask_to_delete(&mut self, cx: &mut Context<Self>) -> bool {
        if rules::has_rules(self.document()) && !self.deletable().is_empty() {
            cx.emit(Event::Propose(Ask::Delete));
            return false;
        }
        self.delete_selection(cx)
    }

    /// Deletes the selection, except what is locked.
    pub fn delete_selection(&mut self, cx: &mut Context<Self>) -> bool {
        let gone = self.deletable();
        let kept = self.selection.len() - gone.len();
        let done = self.edit("Delete", cx, |document| delete(document, &gone));
        if kept > 0 && (done || gone.is_empty()) {
            let what = match kept {
                1 => "One thing is locked, so it was not deleted.".to_owned(),
                n => format!("{n} things are locked, so they were not deleted."),
            };
            self.notice(what, cx);
        }
        done
    }

    /// Adds a device centred on a point and selects it.
    pub fn add_device(&mut self, kind: impl Into<Kind>, at: Point, cx: &mut Context<Self>) -> Option<Id> {
        let layer = self.open_layer()?;
        let device = self.new_device(kind.into(), at, layer);
        let id = device.id.clone();
        let added = self.edit("Add device", cx, |document| {
            document.devices.insert(device);
        });
        if added {
            self.set_selection(HashSet::from([id.clone()]), cx);
        }
        added.then_some(id)
    }

    /// Adds a device joined to another, as one step, and selects it.
    pub fn add_joined(
        &mut self,
        kind: impl Into<Kind>,
        at: Point,
        to: &Id,
        cx: &mut Context<Self>,
    ) -> Option<Id> {
        let layer = self.open_layer()?;
        let device = self.new_device(kind.into(), at, layer);
        let id = device.id.clone();
        let link = self.new_link(to, &id, cx)?;
        let added = self.edit("Add device", cx, |document| {
            document.devices.insert(device);
            document.links.insert(link);
        });
        if added {
            self.set_selection(HashSet::from([id.clone()]), cx);
        }
        added.then_some(id)
    }

    /// A device centred on a point, named by the design's naming rules.
    fn new_device(&self, Kind { device_type, look }: Kind, at: Point, layer: Id) -> Device {
        let name = new_name(self.document(), &device_type, None);
        let mut device = Device::new(device_type, at.x, at.y, layer);
        device.set_look(look.unwrap_or_default());
        device.x -= device.width / 2.;
        device.y -= device.height / 2.;
        device.name = name;
        device
    }

    /// How new links look, for a plan that adds some. Its ends mean nothing.
    pub fn link_pattern(&self, cx: &gpui_kit::App) -> Option<Link> {
        self.new_link(&Id::from(""), &Id::from(""), cx)
    }

    /// A link drawn the way the person likes them.
    fn new_link(&self, from: &Id, to: &Id, cx: &gpui_kit::App) -> Option<Link> {
        let mut link = Link::new(from.clone(), to.clone(), self.open_layer()?);
        let (shape, arrow) = settings::with(cx, |s| (s.link_shape, s.link_arrow));
        // What is usual goes without saying in the file.
        link.routing = (shape != LinkShape::default()).then(|| shape.word().into());
        link.arrow = (arrow != LinkArrow::default()).then(|| arrow.word().into());
        Some(link)
    }

    /// Shows and hides layers as a saved view has them.
    pub fn show_layers(&mut self, view: &View, cx: &mut Context<Self>) -> bool {
        let layers: Vec<Id> = self.document().layers.ids().cloned().collect();
        self.edit("Show view", cx, |document| {
            for id in &layers {
                let visible = !view.hidden_layers.contains(id);
                document.layers.update(id.as_str(), |l| l.visible = visible);
            }
        })
    }

    /// Adds a note or zone and selects it.
    pub fn add_object(
        &mut self,
        label: &str,
        make: impl FnOnce(Id) -> CanvasObject,
        cx: &mut Context<Self>,
    ) -> Option<Id> {
        let object = make(self.open_layer()?);
        let id = object.id.clone();
        self.edit(label, cx, |document| {
            document.objects.insert(object);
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
        let Some(link) = self.new_link(from, to, cx) else { return false };
        self.edit("Connect", cx, |document| {
            document.links.insert(link);
        })
    }

    /// The first layer that is shown and unlocked, for new objects.
    pub fn open_layer(&self) -> Option<Id> {
        let layers = &self.document().layers;
        layers.iter().find(|l| l.visible && !l.locked).or_else(|| layers.at(0)).map(|l| l.id.clone())
    }
}

/// Removes devices, links and notes by id, with what cannot be there without them.
pub fn delete(document: &mut Document, gone: &HashSet<Id>) {
    document.remove_devices(gone);
    document.links.retain(|l| !gone.contains(&l.id));
    document.objects.retain(|o| !gone.contains(&o.id));
}

/// Stops enforcing some rules. They stay declared.
pub fn stop_enforcing(document: &mut Document, rules: &[String]) {
    if let Some(enforced) = &mut document.enforced_rules {
        enforced.retain(|id| !rules.contains(id));
        if enforced.is_empty() {
            document.enforced_rules = None;
        }
    }
}

/// Whether nothing has been drawn or listed yet, so that there is nothing to lose.
pub fn is_blank(document: &Document) -> bool {
    document.devices.is_empty()
        && document.objects.is_empty()
        && document.racks.is_empty()
        && document.subnets.is_empty()
        && document.vlans.is_empty()
}

/// Whether an object belongs on the diagram, rather than on a rack drawing or to a
/// newer version.
pub fn on_diagram(object: &CanvasObject) -> bool {
    !matches!(object.content, ObjectContent::Text { rack_scope: Some(_), .. } | ObjectContent::Unknown { .. })
}
