//! Gear into a rack that stands on the plan, without going to Racks for it.

use gpui_kit::*;
use nexmap_model::{Id, SpotThing};
use nexmap_rack::{
    catalogue::{GEAR, Gear, gear},
    placement::{Slot, free_place, mount_new, place, unplaced},
};

use super::view::{Floors, Then};
use crate::{
    audio::{self, Sound},
    editor::{self, PickerChoice},
    rack::gear_words,
};

/// Before the id of a device that is in the design already.
const HAVE: &str = "have:";

impl Floors {
    /// Asks what goes into a rack. What waits for one is on top, and then every kind of gear.
    pub fn begin_gear(&mut self, rack: Id, window: &mut Window, cx: &mut Context<Self>) {
        let have = unplaced(&self.doc).into_iter().map(|device| PickerChoice {
            key: format!("{HAVE}{}", device.id).into(),
            icon: Some(editor::device_icon(&device.device_type)),
            title: device.name.clone().into(),
            detail: "In your project".into(),
            also: nexmap_rack::gear::kind_label(device).to_lowercase(),
            deep: false,
        });
        let new = GEAR.iter().map(|gear| PickerChoice {
            key: gear.key.into(),
            icon: Some(editor::device_icon(gear.device_type)),
            title: gear.label.into(),
            detail: gear.group.label().into(),
            also: gear_words(gear),
            deep: false,
        });
        let words = ("What goes into it?", "No gear is called that. Try a kind, such as switch or patch.");
        let at = self.doc.spot_of(&SpotThing::rack(rack.clone())).map(|spot| spot.at());
        self.pick_from(have.chain(new).collect(), words, at, window, cx, move |this, key, _, cx| {
            match key.strip_prefix(HAVE) {
                Some(id) => this.mount_known(&rack, &id.into(), cx),
                None => {
                    if let Some(gear) = gear(key) {
                        this.mount(&rack, gear, cx);
                    }
                }
            }
        });
    }

    /// Puts new gear where there is room for it.
    pub(super) fn mount(&mut self, rack: &Id, gear: &'static Gear, cx: &mut Context<Self>) {
        let Some(height) = self.doc.racks.get(rack.as_str()).map(|r| r.ru_height) else { return };
        let shape = gear.slot(1, gear.span_in(height));
        let Some(slot) = free_place(&self.doc, rack.as_str(), &shape, Some(gear.weight_kg)) else {
            return self.no_room(rack, gear.label, cx);
        };
        let made = self.change("Add gear", cx, |doc| Ok(mount_new(doc, gear, rack.as_str(), &slot).ok()));
        if let Some(Some(id)) = made {
            self.say_mounted(rack, &id, &slot, cx);
            if let Some(said) = &mut self.said {
                said.then = Some(Then::Mount(rack.clone(), gear));
            }
        }
    }

    /// Puts something of the design into a rack, where there is room for it.
    fn mount_known(&mut self, rack: &Id, id: &Id, cx: &mut Context<Self>) {
        let Some(device) = self.doc.devices.get(id.as_str()) else { return };
        let (shape, name) = (Slot::of(device), device.name.clone());
        let Some(slot) = free_place(&self.doc, rack.as_str(), &shape, device.weight_kg) else {
            return self.no_room(rack, &name, cx);
        };
        let done = self
            .change("Put into a rack", cx, |doc| Ok(place(doc, id.as_str(), rack.as_str(), &slot).is_ok()));
        if done == Some(true) {
            self.say_mounted(rack, id, &slot, cx);
        }
    }

    fn rack_name(&self, rack: &Id) -> String {
        self.doc.racks.get(rack.as_str()).map(|r| r.name.clone()).unwrap_or_default()
    }

    fn no_room(&mut self, rack: &Id, what: &str, cx: &mut Context<Self>) {
        self.refuse(format!("{} has no room left for this: {what}.", self.rack_name(rack)), cx);
    }

    fn say_mounted(&mut self, rack: &Id, id: &Id, slot: &Slot, cx: &mut Context<Self>) {
        audio::play(Sound::Place, cx);
        let name = self.doc.devices.get(id.as_str()).map(|d| d.name.clone()).unwrap_or_default();
        let rack = self.rack_name(rack);
        self.say_done(format!("{name} is in {rack} now, at {}. You can move it in Racks.", slot.units()), cx);
    }
}
