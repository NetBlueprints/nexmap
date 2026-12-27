use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use crate::Document;

const MAX_STEPS: usize = 500;
/// A pause this long ends a run of typing.
const MERGE_WINDOW: Duration = Duration::from_millis(900);

/// Marks edits that belong together. Consecutive edits with equal keys share an
/// undo step.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum MergeKey {
    /// Repeated small changes to one thing, such as letters typed in a field. A
    /// pause starts a new step.
    Typing(String),
    /// One continuous action, such as a drag, however long it pauses. Give each
    /// its own number and call [`Editor::finish_merge`] at the end.
    Gesture(u64),
}

struct Step {
    label: String,
    document: Document,
}

/// The open document with its undo history.
///
/// Documents share storage, so a step costs only what the edit changed.
pub struct Editor {
    document: Document,
    undo: VecDeque<Step>,
    redo: Vec<Step>,
    merging: Option<(MergeKey, Instant)>,
    /// Counts every change, including undo and redo. Use it as a cache key.
    revision: u64,
    saved: Document,
    /// Lines that looked like secrets and were not kept, until somebody is told.
    left_out: usize,
}

impl Editor {
    pub fn new(document: Document) -> Self {
        Self {
            saved: document.clone(),
            document,
            undo: VecDeque::new(),
            redo: Vec::new(),
            merging: None,
            revision: 0,
            left_out: 0,
        }
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Runs `edit` as one undo step. Returns false, and records nothing, when
    /// the document comes out the same.
    pub fn edit(&mut self, label: impl Into<String>, edit: impl FnOnce(&mut Document)) -> bool {
        self.apply(label.into(), None, edit)
    }

    /// Like [`edit`](Self::edit), but joins the previous step if it has the same
    /// key and is recent.
    pub fn edit_merged(
        &mut self,
        label: impl Into<String>,
        key: MergeKey,
        edit: impl FnOnce(&mut Document),
    ) -> bool {
        self.apply(label.into(), Some(key), edit)
    }

    /// Runs `edit`, then `check`. If `check` refuses the result, nothing changes
    /// and the refusal is returned. This is how enforced rules take edits back.
    pub fn try_edit<E>(
        &mut self,
        label: impl Into<String>,
        edit: impl FnOnce(&mut Document),
        check: impl FnOnce(&Document, &Document) -> Result<(), E>,
    ) -> Result<bool, E> {
        let mut next = self.document.clone();
        edit(&mut next);
        check(&self.document, &next)?;
        Ok(self.commit(label.into(), None, next))
    }

    fn apply(&mut self, label: String, key: Option<MergeKey>, edit: impl FnOnce(&mut Document)) -> bool {
        // Working on a copy keeps the open document intact if `edit` panics.
        let mut next = self.document.clone();
        edit(&mut next);
        self.commit(label, key, next)
    }

    fn commit(&mut self, label: String, key: Option<MergeKey>, mut next: Document) -> bool {
        // All that is ever saved, copied or exported comes through here.
        self.left_out += next.leave_out_secrets(Some(&self.document));
        if !next.devices.same(&self.document.devices) || !next.services.same(&self.document.services) {
            next.join_far();
        }
        if next == self.document {
            return false;
        }
        let now = Instant::now();
        let joins = match (&self.merging, &key) {
            (Some((last, at)), Some(key)) => {
                last == key && (matches!(key, MergeKey::Gesture(_)) || now - *at < MERGE_WINDOW)
            }
            _ => false,
        } && !self.undo.is_empty();

        let previous = std::mem::replace(&mut self.document, next);
        if !joins {
            self.undo.push_back(Step { label, document: previous });
            if self.undo.len() > MAX_STEPS {
                self.undo.pop_front();
            }
        } else if self.undo.back().is_some_and(|step| step.document == self.document) {
            // A drag that ended where it began leaves nothing to undo.
            self.undo.pop_back();
        }
        self.redo.clear();
        self.merging = key.map(|key| (key, now));
        self.revision += 1;
        true
    }

    /// How many lines were left out for looking like a password since this was last asked.
    pub fn take_left_out(&mut self) -> usize {
        std::mem::take(&mut self.left_out)
    }

    /// Ends a run of merged edits, for example when the mouse button is released.
    pub fn finish_merge(&mut self) {
        self.merging = None;
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo.back().map(|step| step.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|step| step.label.as_str())
    }

    /// Steps back once. Returns the name of the step undone.
    pub fn undo(&mut self) -> Option<String> {
        let step = self.undo.pop_back()?;
        let undone = std::mem::replace(&mut self.document, step.document);
        self.redo.push(Step { label: step.label.clone(), document: undone });
        self.merging = None;
        self.revision += 1;
        Some(step.label)
    }

    pub fn redo(&mut self) -> Option<String> {
        let step = self.redo.pop()?;
        let previous = std::mem::replace(&mut self.document, step.document);
        self.undo.push_back(Step { label: step.label.clone(), document: previous });
        self.merging = None;
        self.revision += 1;
        Some(step.label)
    }

    /// Records that `document` reached disk. Pass the copy that was written, not
    /// the current one: edits may have happened while it was being saved.
    pub fn mark_saved(&mut self, document: Document) {
        self.saved = document;
    }

    pub fn has_unsaved_changes(&self) -> bool {
        self.saved != self.document
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Device, DeviceType};

    fn editor() -> Editor {
        let mut document = Document::new("Test");
        let layer = document.layers.at(0).unwrap().id.clone();
        document.devices.insert(Device { id: "a".into(), ..Device::new(DeviceType::Router, 0., 0., layer) });
        Editor::new(document)
    }

    fn move_to(editor: &mut Editor, x: f64) {
        editor.edit_merged("Move", MergeKey::Gesture(1), |d| {
            d.devices.update("a", |device| device.x = x);
        });
    }

    fn x(editor: &Editor) -> f64 {
        editor.document().devices.get("a").unwrap().x
    }

    #[test]
    fn undo_and_redo_restore_exactly() {
        let mut e = editor();
        let start = e.document().clone();
        assert!(e.edit("Rename", |d| {
            d.devices.update("a", |device| device.name = "core".into());
        }));
        let renamed = e.document().clone();
        assert_eq!(e.undo().as_deref(), Some("Rename"));
        assert_eq!(*e.document(), start);
        assert_eq!(e.redo().as_deref(), Some("Rename"));
        assert_eq!(*e.document(), renamed);
        assert_eq!(e.redo(), None);
    }

    #[test]
    fn a_drag_is_one_step_and_a_cancelled_drag_is_none() {
        let mut e = editor();
        (1..50).for_each(|x| move_to(&mut e, f64::from(x)));
        e.finish_merge();
        e.undo();
        assert_eq!(x(&e), 0.);
        assert_eq!(e.undo_label(), None);

        move_to(&mut e, 5.);
        move_to(&mut e, 0.);
        assert_eq!(e.undo_label(), None);
    }

    #[test]
    fn a_drag_that_pauses_is_still_one_step() {
        let mut e = editor();
        move_to(&mut e, 1.);
        let long_ago = Instant::now().checked_sub(MERGE_WINDOW * 3);
        if let (Some((_, at)), Some(then)) = (&mut e.merging, long_ago) {
            *at = then;
        }
        move_to(&mut e, 2.);
        e.undo();
        assert_eq!(x(&e), 0.);
    }

    #[test]
    fn separate_drags_are_separate_steps() {
        let mut e = editor();
        move_to(&mut e, 5.);
        e.finish_merge();
        move_to(&mut e, 9.);
        e.undo();
        assert_eq!(x(&e), 5.);
    }

    #[test]
    fn an_edit_that_changes_nothing_leaves_no_step() {
        let mut e = editor();
        assert!(!e.edit("Nothing", |_| {}));
        assert_eq!(e.undo_label(), None);
        assert_eq!(e.revision(), 0);
    }

    #[test]
    fn a_refused_edit_changes_nothing() {
        let mut e = editor();
        let result = e.try_edit("Delete", |d| d.devices.retain(|_| false), |_, _| Err("enforced"));
        assert_eq!(result, Err("enforced"));
        assert_eq!(e.document().devices.len(), 1);
        assert_eq!(e.undo_label(), None);
    }

    #[test]
    fn edits_made_while_saving_stay_unsaved() {
        let mut e = editor();
        move_to(&mut e, 1.);
        let written = e.document().clone();
        move_to(&mut e, 2.);
        e.mark_saved(written);
        assert!(e.has_unsaved_changes());
        e.mark_saved(e.document().clone());
        assert!(!e.has_unsaved_changes());
    }
}
