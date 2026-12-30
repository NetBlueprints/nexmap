//! Copying gear and whole racks, here and between projects.

use std::{
    collections::HashSet,
    sync::{Mutex, PoisonError},
};

use gpui_kit::{ClipboardItem, Context};
use nexmap_rack::copy::{Copied, Stock};

use super::view::RackDesigner;
use crate::audio::{self, Sound};

/// What was copied last, with the text put on the system's clipboard. If the text
/// there is no longer ours, something else was copied since.
static COPIED: Mutex<Option<(String, Copied)>> = Mutex::new(None);

impl RackDesigner {
    /// What is selected, or the rack itself when nothing is.
    fn take_copy(&self, cx: &gpui_kit::App) -> Option<(Copied, String)> {
        let chosen: HashSet<_> = self.chosen(cx).iter().map(|d| d.id.clone()).collect();
        if !chosen.is_empty() {
            let copied = Copied::gear(self.document(), &chosen);
            let words = copied.describe();
            return (!copied.is_empty()).then_some((copied, words));
        }
        // A room stands for its racks.
        let racks = match &self.area {
            Some(place) => {
                let area = self.floor.area_with(place.as_ref()).and_then(|i| self.floor.area(i));
                area.and_then(|a| self.floor.racks.get(a.racks.clone())).unwrap_or_default().to_vec()
            }
            None => self.racks_meant(),
        };
        let copied = Copied::racks(self.document(), &racks)?;
        let name = match copied.racks.as_slice() {
            [one] => one.name.clone(),
            many => format!("{} racks", many.len()),
        };
        Some((copied, name))
    }

    pub fn copy(&mut self, cx: &mut Context<Self>) {
        let Some((copied, words)) = self.take_copy(cx) else {
            return self.refuse("There is nothing to copy. Add a rack first.", cx);
        };
        // Other programs get the names, one to a line.
        let names = copied.racks.iter().map(|r| r.name.as_str());
        let names: Vec<&str> = names.chain(copied.devices.iter().map(|d| d.name.as_str())).collect();
        let text = names.join("\n");
        *COPIED.lock().unwrap_or_else(PoisonError::into_inner) = Some((text.clone(), copied));
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.say(format!("Copied {words}."), crate::ui::Tone::Info, cx);
    }

    pub fn paste(&mut self, cx: &mut Context<Self>) {
        let text = crate::clipboard::read(cx).and_then(|item| item.text());
        let held = COPIED.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let Some((_, copied)) = held.filter(|(ours, _)| text.as_ref() == Some(ours)) else {
            let why = "Nothing from a rack is on the clipboard. Copy gear or a rack here first.";
            return self.refuse(why, cx);
        };
        self.put(&copied, "Paste", cx);
    }

    /// Another of what is selected: gear, racks, a room, or the rack when nothing is.
    pub fn duplicate(&mut self, cx: &mut Context<Self>) {
        if let Some(Some(place)) = self.area.clone() {
            return self.duplicate_room(&place, cx);
        }
        if let Some((copied, _)) = self.take_copy(cx) {
            self.put(&copied, "Duplicate", cx);
        }
    }

    /// Another rack like the one being looked at, beside it.
    pub fn clone_rack(&mut self, cx: &mut Context<Self>) {
        let copied = self.rack.as_ref().and_then(|r| Copied::rack(self.document(), r.as_str()));
        match copied {
            Some(copied) => self.put_racks(&copied, "Clone rack", true, cx),
            None => self.refuse("There is no rack to clone. Add one first.", cx),
        }
    }

    fn put(&mut self, copied: &Copied, label: &str, cx: &mut Context<Self>) {
        if !copied.racks.is_empty() {
            return self.put_racks(copied, label, label == "Duplicate", cx);
        }
        let here = self.rack.clone();
        let Some(rack) = here else {
            return self.refuse("Add a rack first, then paste the gear into it.", cx);
        };
        let before = Stock::of(self.document());
        let done = self.attempt(label, cx, |d| copied.paste_gear(d, rack.as_str()));
        if let Some(ids) = done {
            audio::play(Sound::Place, cx);
            self.edited(cx);
            self.session.update(cx, |s, cx| s.select(ids.into_iter().collect(), false, cx));
            let name = self.document().racks.get(rack.as_str()).map(|r| r.name.clone()).unwrap_or_default();
            let came = Stock::of(self.document()).since(before);
            self.say_done(format!("Added {came} to {name}."), cx);
        }
    }
}
