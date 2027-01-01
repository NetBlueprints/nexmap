use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};

use gpui_kit::{Context, EventEmitter, SharedString};
use nexmap_engine::{
    rules,
    topology::{Belongs, is_parked},
};
use nexmap_library::VersionReason;
use nexmap_model::{
    CanvasObject, Device, Document, Editor, Id, Link, MAX_COORD, MergeKey, Point, Rect, View,
};
use nexmap_plan::{
    naming::new_name_in,
    sites::{self, Level, Split},
};
use nexmap_rack::buying::There;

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
    /// Other parts of the design are shown now. The design is the same.
    Veiled,
    /// Deleting these devices takes services with it that they do not see here. They are asked
    /// about it in these words, and [`Session::delete_gone`] then does it.
    Going {
        gone: HashSet<Id>,
        words: String,
        rules: bool,
    },
}

/// One site, building, floor or room that is shown by itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Focus {
    pub level: Level,
    /// Of its [`sites::Group`].
    pub key: String,
    pub name: SharedString,
    /// The places its links lead to: which group, its name, and how many links.
    pub near: Vec<(String, SharedString, usize)>,
    /// Where devices added meanwhile are.
    home: Option<Id>,
    /// What was there and belongs elsewhere. Things added later always show.
    hidden: HashSet<Id>,
}

/// Something worth telling the person, with no answer needed.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub text: SharedString,
    pub refused: bool,
    /// Nothing came of it, and nobody is to blame: a remark, and not a success.
    pub remark: bool,
}

impl Notice {
    pub fn done(text: impl Into<SharedString>) -> Self {
        Self { text: text.into(), refused: false, remark: false }
    }

    pub fn refused(text: impl Into<SharedString>) -> Self {
        Self { refused: true, ..Self::done(text) }
    }

    pub fn remark(text: impl Into<SharedString>) -> Self {
        Self { remark: true, ..Self::done(text) }
    }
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

/// What an edit did beside what it was for.
#[derive(Clone, Default)]
struct Beside {
    /// They run between rooms now, so their lengths went.
    lost: usize,
    /// Their new length makes optical ones of them.
    optical: usize,
    /// Gear that is planned, as all else is. Said once, and not with each that is added.
    planned: usize,
    /// The first device in use, while all others are planned. Said once.
    in_use: bool,
    /// What was connected gets no power over its new cable, or nobody knows whether it does.
    power: Option<String>,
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
    /// What the last edit did to cables, and which revision that made.
    beside: (u64, Beside),
    said_planned: bool,
    said_in_use: bool,
    /// Switches of which it was said that nobody knows whether they give power. Once is enough.
    said_power: HashSet<Id>,
    /// VLANs that somebody gave another number, with the one before. What still says that one is
    /// asked about beside the VLAN, until it is answered.
    pub renumbered: HashMap<Id, (u16, u16)>,
    /// The design as it was before each large change, until the project keeps it.
    earlier: Vec<(VersionReason, Document)>,
    /// The place that is shown by itself. How one looks at a design is not part of it.
    focus: Option<Focus>,
    hides_rack_gear: bool,
    /// What counts as there already in the lists of what to buy. It is a way to look at a design,
    /// too, and the choice lasts while the project is open.
    pub there: There,
    /// Its place in the library, once it has one.
    pub project: Option<Id>,
    /// Everything that is not shown now, for either reason.
    veil: Rc<HashSet<Id>>,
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
            beside: (0, Beside::default()),
            said_planned: false,
            said_in_use: false,
            said_power: HashSet::new(),
            renumbered: HashMap::new(),
            earlier: Vec::new(),
            focus: None,
            hides_rack_gear: false,
            there: There::default(),
            project: None,
            veil: Rc::default(),
        }
    }

    /// Devices, notes and zones that are left out of the drawing for now. They are in the
    /// design all the same, and in what is exported.
    pub fn veil(&self) -> &Rc<HashSet<Id>> {
        &self.veil
    }

    pub fn focus(&self) -> Option<&Focus> {
        self.focus.as_ref()
    }

    pub fn hides_rack_gear(&self) -> bool {
        self.hides_rack_gear
    }

    /// Shows one place by itself, just as it is drawn. False when it is gone.
    pub fn focus_on(&mut self, split: &Split, level: Level, key: &str, cx: &mut Context<Self>) -> bool {
        let Some(at) = split.position(key) else { return false };
        let group = &split.groups[at];
        let document = self.document();
        let own: HashSet<Id> = group.devices.iter().cloned().collect();
        let mut shown = sites::belongings(document, &own);
        shown.extend(own);
        let all = document.devices.ids().chain(document.objects.ids());
        let hidden = all.filter(|id| !shown.contains(*id)).cloned().collect();
        let near = split.neighbours(at).into_iter().map(|(i, links)| {
            let far = &split.groups[i];
            (far.key.clone(), far.name.clone().into(), links)
        });
        self.focus = Some(Focus {
            level,
            key: key.to_owned(),
            name: group.name.clone().into(),
            near: near.collect(),
            home: key.strip_prefix("place:").map(Id::from),
            hidden,
        });
        self.set_selection(HashSet::new(), cx);
        self.renew_veil(cx);
        cx.emit(Event::Veiled);
        true
    }

    /// Shows the whole design again.
    pub fn leave_focus(&mut self, cx: &mut Context<Self>) -> bool {
        let left = self.focus.take().is_some();
        if left {
            self.renew_veil(cx);
            cx.emit(Event::Veiled);
        }
        left
    }

    /// Shows or hides devices that belong only in a rack. Nothing in the design changes.
    pub fn hide_rack_gear(&mut self, hide: bool, cx: &mut Context<Self>) {
        if self.hides_rack_gear != hide {
            self.hides_rack_gear = hide;
            self.renew_veil(cx);
            cx.emit(Event::Veiled);
        }
    }

    /// Devices on the diagram that belong only in a rack.
    pub fn rack_gear(&self) -> impl Iterator<Item = &Id> {
        let devices = self.document().devices.iter().filter(|d| !is_parked(d));
        devices.filter(|d| Belongs::of(d) == Belongs::Rack).map(|d| &d.id)
    }

    fn renew_veil(&mut self, cx: &mut Context<Self>) {
        let mut veil = self.focus.as_ref().map(|f| f.hidden.clone()).unwrap_or_default();
        if self.hides_rack_gear {
            veil.extend(self.rack_gear().cloned());
        }
        if *self.veil != veil {
            self.veil = Rc::new(veil);
            cx.notify();
        }
    }

    /// Whether a device, note or zone is on a shown layer and not left out for now.
    fn is_shown(&self, id: &Id, layer: &Id) -> bool {
        self.is_visible(layer) && !self.veil.contains(id)
    }

    /// What to tidy: what is selected, or else all that is shown, when that is not the
    /// whole design. What is not shown must not move unseen.
    pub(super) fn to_tidy(&self) -> HashSet<Id> {
        if self.selected_devices().count() > 1 || self.veil.is_empty() {
            return self.selection.clone();
        }
        self.document().devices.iter().filter(|d| self.is_drawn(d)).map(|d| d.id.clone()).collect()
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
        self.is_shown(&device.id, &device.layer_id) && !is_parked(device)
    }

    /// The box around every visible device and object, or `None` for an empty design.
    pub fn bounds(&self) -> Option<Rect> {
        let document = self.document();
        let devices = document.devices.iter().filter(|d| self.is_drawn(d)).map(Device::bounds);
        let objects =
            document.objects.iter().filter(|o| self.is_shown(&o.id, &o.layer_id) && o.is_on_diagram());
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

    /// Selects these and nothing that is grouped with them on the diagram.
    pub fn choose_only(&mut self, ids: HashSet<Id>, cx: &mut Context<Self>) {
        self.set_selection(ids, cx);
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
                    .filter(|o| self.is_shown(&o.id, &o.layer_id) && o.is_on_diagram())
                    .map(|o| o.id.clone()),
            )
            .collect();
        self.set_selection(all, cx);
    }

    /// Selects things and brings them into view.
    pub fn reveal(&mut self, ids: Vec<Id>, cx: &mut Context<Self>) {
        // Nobody can look at what is not shown.
        if self.focus.as_ref().is_some_and(|f| ids.iter().any(|id| f.hidden.contains(id))) {
            self.leave_focus(cx);
        }
        if self.hides_rack_gear && ids.iter().any(|id| self.veil.contains(id)) {
            self.hide_rack_gear(false, cx);
        }
        self.set_selection(ids.iter().cloned().collect(), cx);
        cx.emit(Event::Reveal(ids));
    }

    /// Has something said as it is.
    pub fn say(&self, notice: Notice, cx: &mut Context<Self>) {
        cx.emit(Event::Notice(notice));
    }

    pub fn tell(&self, notice: Notice, cx: &mut Context<Self>) {
        cx.emit(Event::Notice(notice));
    }

    /// Says that something was done.
    pub fn notice(&self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        cx.emit(Event::Notice(Notice::done(text)));
    }

    /// Says why nothing was done, or something else worth knowing.
    pub fn remark(&self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        cx.emit(Event::Notice(Notice::remark(text)));
    }

    pub(super) fn set_selection(&mut self, next: HashSet<Id>, cx: &mut Context<Self>) {
        if next != self.selection {
            self.finish_typing(cx);
            self.selection = next;
            cx.emit(Event::SelectionChanged);
            cx.notify();
        }
    }

    /// What the last edit did beside what it was for, whichever way it was made. Whoever says
    /// what was done says this too.
    pub fn aside(&self) -> Option<String> {
        let (at, Beside { lost, optical, planned, in_use, power }) = &self.beside;
        if *at != self.editor.revision() {
            return None;
        }
        let lost = match *lost {
            0 => None,
            1 => Some("1 cable now runs between rooms, so its length is not known.".to_owned()),
            n => Some(format!("{n} cables now run between rooms, so their lengths are not known.")),
        };
        let optical = match *optical {
            0 => None,
            1 => Some("1 cable is now an AOC, as it is too long for a DAC.".to_owned()),
            n => Some(format!("{n} cables are now AOCs, as they are too long for a DAC.")),
        };
        let planned = match *planned {
            0 => None,
            1 => Some("It is planned, as all else here is.".to_owned()),
            _ => Some("They are planned, as all else here is.".to_owned()),
        };
        let in_use = in_use.then(|| {
            "This is the first device in use. Lifelines now answers for what is in use, and no longer for the finished job.".to_owned()
        });
        let all: Vec<String> =
            lost.into_iter().chain(optical).chain(planned).chain(in_use).chain(power.clone()).collect();
        (!all.is_empty()).then(|| all.join(" "))
    }

    /// Words for what was just done, with what else it did.
    pub fn with_aside(&self, text: impl Into<SharedString>) -> SharedString {
        let text = text.into();
        match self.aside() {
            Some(aside) if text.is_empty() => aside.into(),
            Some(aside) => format!("{text} {aside}").into(),
            None => text,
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
        self.attempt_as(label, true, cx, edit)
    }

    /// `adds`: what is new has been put in by hand, and not read from gear that is there.
    fn attempt_as(
        &mut self,
        label: &str,
        adds: bool,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Document),
    ) -> Outcome {
        self.finish_typing(cx);
        let before = self.document().clone();
        let (mut after, mut beside) = (None, Beside::default());
        let was = before.clone();
        let edit = |document: &mut Document| {
            edit(document);
            if adds {
                beside.planned = nexmap_engine::planned::stay_planned(&was, document);
            }
            beside.in_use = nexmap_engine::planned::is_first_in_use(&was, document);
            // A cord that is pulled leaves its supply on the feed it was on.
            nexmap_rack::power::keep_feeds(&was, document);
            nexmap_rack::trace::keep_backs(&was, document);
            nexmap_rack::reconcile::keep_links(&was, document);
            beside.lost = nexmap_rack::areas::let_lengths_go(&was, document);
            beside.optical = nexmap_rack::joining::turned_optical(&was, document);
            // Names that are known by now, in whatever way it came. That alone is no change.
            if *document != was {
                document.settle_names();
            }
        };
        let check = |before: &Document, next: &Document| {
            rules::check_enforced(before, next).inspect_err(|_| after = Some(next.clone()))
        };
        match self.editor.try_edit(label, edit, check) {
            Ok(changed) => {
                if beside.planned > 0 && std::mem::replace(&mut self.said_planned, true) {
                    beside.planned = 0;
                }
                beside.in_use = beside.in_use && !std::mem::replace(&mut self.said_in_use, true);
                beside.power = self.power_words(&before);
                self.beside = (self.editor.revision(), beside);
                if self.after_change(changed, cx) { Outcome::Changed } else { Outcome::Same }
            }
            Err(blocked) => {
                self.refuse(label, before, after, &blocked, cx);
                Outcome::Refused
            }
        }
    }

    /// Said of what has just been cabled and lives on the power of that cable.
    fn power_words(&mut self, before: &Document) -> Option<String> {
        use nexmap_rack::poe::{self, Why};
        let document = self.editor.document();
        let new = poe::new_cables(before, document);
        if new.is_empty() {
            return None;
        }
        let mut all = poe::unfed(document);
        all.retain(|own| own.cables.iter().any(|c| new.contains(c)));
        all.retain(|own| own.why != Why::NotKnown || !self.said_power.contains(&own.on));
        let words: Vec<String> = poe::groups(&all).iter().map(|g| poe::words(document, g)).collect();
        self.said_power.extend(all.into_iter().filter(|own| own.why == Why::NotKnown).map(|own| own.on));
        (!words.is_empty()).then(|| words.join(" "))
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
        let adds = reason == VersionReason::BeforeTemplate;
        let changed = match self.attempt_as(label, adds, cx, edit) {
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
            self.remark(nothing, cx);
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
        cx.emit(Event::Notice(Notice::refused(blocked.to_string())));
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
            self.remark("No change has been taken back.", cx);
            return false;
        };
        if *self.document() != refused.before {
            self.remark("The design has changed since. Make that change again.", cx);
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
        let was = self.document().clone();
        let edit = |document: &mut Document| {
            edit(document);
            nexmap_rack::trace::keep_backs(&was, document);
            nexmap_rack::reconcile::keep_links(&was, document);
        };
        let changed = self.editor.edit_merged(label, MergeKey::Gesture(self.gesture), edit);
        self.after_change(changed, cx)
    }

    /// Whether somebody is in the middle of a field.
    pub fn is_typing(&self) -> bool {
        self.typing.is_some()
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
            if self.hides_rack_gear {
                self.renew_veil(cx);
            }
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
        let drawn = self.drawn_selection();
        let label = self.editor.undo();
        self.leave_parked(&drawn, cx);
        let changed = self.after_change(label.is_some(), cx);
        if let Some(label) = label {
            self.say_step("Taken back", &label, cx);
        }
        changed
    }

    pub fn redo(&mut self, cx: &mut Context<Self>) -> bool {
        self.finish_typing(cx);
        let before = self.document().clone();
        let drawn = self.drawn_selection();
        let label = self.editor.redo();
        let changed = label.is_some();
        // A refused field edit can still be redone, so it is checked again here.
        if changed && let Err(blocked) = rules::check_enforced(&before, self.document()) {
            let after = self.document().clone();
            let label = self.editor.undo().unwrap_or_default();
            self.refuse(&label, before, Some(after), &blocked, cx);
            return false;
        }
        self.leave_parked(&drawn, cx);
        let changed = self.after_change(changed, cx);
        if let Some(label) = label {
            self.say_step("Put back", &label, cx);
        }
        changed
    }

    /// "Taken back: Move cable." What changed may be out of view, or in another designer.
    fn say_step(&self, what: &str, label: &str, cx: &mut Context<Self>) {
        cx.emit(Event::Notice(Notice::remark(format!("{what}: {}.", label.trim_end_matches(['.', '…'])))));
    }

    /// The selected devices that are on the diagram.
    fn drawn_selection(&self) -> Vec<Id> {
        let devices = &self.document().devices;
        let drawn = |id: &&Id| devices.get(id.as_str()).is_some_and(|d| !d.is_parked());
        self.selection.iter().filter(drawn).cloned().collect()
    }

    /// What a step took off the diagram is in its rack still, but no longer selected.
    fn leave_parked(&mut self, drawn: &[Id], cx: &mut Context<Self>) {
        let devices = &self.document().devices;
        let gone = |id: &&Id| devices.get(id.as_str()).is_some_and(|d| d.is_parked());
        let gone: HashSet<Id> = drawn.iter().filter(gone).cloned().collect();
        self.set_selection(self.selection.difference(&gone).cloned().collect(), cx);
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
        let gone = self.deletable();
        if self.takes_services(&gone, true, cx) {
            return false;
        }
        self.weigh_and_delete(cx)
    }

    /// Asks before devices go that something runs on. Returns whether it has asked.
    pub fn takes_services(&mut self, gone: &HashSet<Id>, rules: bool, cx: &mut Context<Self>) -> bool {
        let document = self.document();
        let Some(words) = document.goes_with(gone, &HashSet::new()).words(document) else { return false };
        cx.emit(Event::Going { gone: gone.clone(), words, rules });
        true
    }

    /// Deletes what [`Event::Going`] asked about, now that the person has seen what goes too.
    pub fn delete_gone(&mut self, gone: &HashSet<Id>, rules: bool, cx: &mut Context<Self>) -> bool {
        // Rules may rest on it besides, which are shown for what is selected.
        if rules && *gone == self.deletable() {
            return self.weigh_and_delete(cx);
        }
        self.edit("Delete", cx, |document| delete(document, gone))
    }

    fn weigh_and_delete(&mut self, cx: &mut Context<Self>) -> bool {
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
            self.remark(what, cx);
        }
        done
    }

    /// Adds a device centred on a point and selects it.
    pub fn add_device(&mut self, kind: impl Into<Kind>, at: Point, cx: &mut Context<Self>) -> Option<Id> {
        let device = self.draft(kind.into(), at)?;
        self.add_drafted(device, None, cx)
    }

    /// A device as it would be added at a point. The design does not have it yet.
    pub fn draft(&self, kind: Kind, at: Point) -> Option<Device> {
        Some(self.new_device(kind, at, self.open_layer()?))
    }

    /// Adds a device, joined to another if one is named, as one step, and selects it.
    pub fn add_drafted(&mut self, device: Device, to: Option<&Id>, cx: &mut Context<Self>) -> Option<Id> {
        let id = device.id.clone();
        let link = match to {
            Some(to) => Some(self.new_link(to, &id, cx)?),
            None => None,
        };
        let added = self.edit("Add device", cx, |document| {
            document.devices.insert(device);
            document.links.extend(link);
        });
        if added {
            self.set_selection(HashSet::from([id.clone()]), cx);
        }
        added.then_some(id)
    }

    /// A device centred on a point, named by the design's naming rules.
    fn new_device(&self, Kind { device_type, look }: Kind, at: Point, layer: Id) -> Device {
        let name = new_name_in(self.document(), &device_type, look);
        let mut device = Device::new(device_type, at.x, at.y, layer);
        device.set_look(look.unwrap_or_default());
        device.x -= device.width / 2.;
        device.y -= device.height / 2.;
        device.name = name;
        device.location_id = self.home();
        device
    }

    /// The place that is shown by itself, when it is one that is still there.
    pub(super) fn home(&self) -> Option<Id> {
        let home = self.focus.as_ref()?.home.clone()?;
        self.document().locations.contains(home.as_str()).then_some(home)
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
        && document.locations.is_empty()
        && document.floor_plans.is_empty()
}
