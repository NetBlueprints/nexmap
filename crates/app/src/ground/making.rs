//! New devices, straight onto a floor. Each is an ordinary device of the design, so it is on the
//! diagram as well, at a free place beside those of its room.

use gpui_kit::{
    component::{
        Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_ground::placing;
use nexmap_model::{Device, DeviceType, Document, Id, Point as Place, SpotThing};

use super::view::{Floors, Hand, Then, Tool};
use crate::{
    assets::icon,
    audio::{self, Sound},
    editor::{self, Kind, Picker, PickerChoice, PickerEvent},
    ui::Tone,
};

/// The list of kinds, and where the device goes. Without a place it goes into the hand first.
pub(super) struct Picking {
    picker: Entity<Picker>,
    at: Point<Pixels>,
    _heard: Subscription,
}

/// A device that is in the hand and not in the design yet.
pub(super) struct New {
    pub kind: Kind,
    pub device: Device,
}

/// What mostly stands on a floor, in the order it is asked for.
const USUAL: [DeviceType; 8] = {
    use DeviceType::*;
    [AccessPoint, Camera, Printer, IpPhone, EndUser, Laptop, DoorController, Tv]
};

/// Every kind there is, with what one mostly looks for here on top.
fn choices(last: Option<&Kind>) -> Vec<PickerChoice> {
    let mut all = editor::choices();
    for choice in &mut all {
        if USUAL.iter().any(|kind| kind.as_str() == choice.key.as_ref()) {
            choice.detail = "Usual here".into();
        }
    }
    let rank = |choice: &PickerChoice| {
        let usual = USUAL.iter().position(|kind| kind.as_str() == choice.key.as_ref());
        usual.unwrap_or(USUAL.len())
    };
    all.sort_by_key(rank);
    if let Some(at) = last.and_then(|kind| all.iter().position(|c| c.key == kind.key())) {
        let mut own = all.remove(at);
        (own.detail, own.deep) = ("Added last".into(), false);
        all.insert(0, own);
    }
    all
}

impl Floors {
    /// Asks what is to be added. With a place it stands there at once, and else it is put down
    /// with a click or with Enter.
    pub fn begin_device(&mut self, place: Option<Place>, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_plan().is_none() {
            return self.say("Add a floor plan first, then there is somewhere to put it.", Tone::Info, cx);
        }
        self.drop_draft();
        (self.tool, self.hand, self.naming, self.popup) = (Tool::Select, None, None, None);
        let all = choices(self.made_last.as_ref());
        let picker = cx.new(|cx| Picker::new(all, "Add a device", "No device is called that.", window, cx));
        picker.update(cx, |picker, cx| picker.focus(window, cx));
        let heard = cx.subscribe_in(&picker, window, move |this, _, event, window, cx| {
            this.picking = None;
            this.focus.focus(window, cx);
            if let PickerEvent::Picked(key) = event {
                let kind = Kind::from_key(key);
                kind.remember(cx);
                this.begin_kind(kind, place, window, cx);
            }
            cx.notify();
        });
        let middle = || self.origin + point(px((self.size.0 / 2. - 150.).max(8.)), px(66.));
        let at = place.map_or_else(middle, |place| self.window_at(place));
        self.picking = Some(Picking { picker, at, _heard: heard });
        cx.notify();
    }

    /// The same once it is known what it is.
    pub fn begin_kind(
        &mut self,
        kind: Kind,
        place: Option<Place>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.open_plan().is_none() {
            return self.say("Add a floor plan first, then there is somewhere to put it.", Tone::Info, cx);
        }
        self.drop_draft();
        (self.tool, self.naming, self.popup, self.picking) = (Tool::Select, None, None, None);
        let kind = kind.as_last_time(cx);
        self.made_last = Some(kind.clone());
        self.focus.focus(window, cx);
        let Some(new) = self.new_of(kind, cx) else { return };
        match place {
            Some(at) => drop(self.put_new(new, at, cx)),
            None => {
                self.take_new(new, None);
                audio::play(Sound::Select, cx);
            }
        }
        cx.notify();
    }

    fn new_of(&self, kind: Kind, cx: &App) -> Option<New> {
        let device = self.session.read(cx).draft(kind.clone(), Place::default())?;
        Some(New { kind, device })
    }

    fn take_new(&mut self, new: New, at: Option<Place>) {
        let what = SpotThing::device(new.device.id.clone());
        let at = at.unwrap_or_else(|| self.good_place(&what));
        self.hand = Some(Hand { what, at, new: Some(new) });
    }

    /// Puts a new device down where the hand is, and takes another of its kind.
    pub(super) fn put_down_new(&mut self, new: New, at: Place, cx: &mut Context<Self>) {
        let kind = new.kind.clone();
        if !self.put_new(new, at, cx) {
            return;
        }
        if let Some(next) = self.new_of(kind, cx) {
            // It is under the pointer, or beside the last one for the keyboard.
            self.take_new(next, self.pointer.map(|_| at));
        }
    }

    /// Another one like it.
    pub(super) fn begin_another(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        self.said = None;
        self.begin_kind(kind, None, window, cx);
    }

    fn put_new(&mut self, new: New, at: Place, cx: &mut Context<Self>) -> bool {
        let New { kind, mut device } = new;
        let Some(plan) = self.open_plan() else { return false };
        let (id, floor) = (plan.id.clone(), plan.location_id.clone());
        let known = |place: &Id| self.doc.locations.contains(place.as_str());
        let room = self.doc.outline_at(&id, at).and_then(|o| o.location_id.clone()).filter(known);
        // Nothing was said about it before, so it belongs where it is put.
        let home = room.clone().or_else(|| floor.filter(known));
        if home.is_some() {
            device.location_id = home;
        }
        let near = beside(&self.doc, &id, &device);
        (device.x, device.y) = (near.x, near.y);
        let (what, name) = (SpotThing::device(device.id.clone()), device.name.clone());
        let placed = self.change("Add a device", cx, |doc| {
            editor::with_room(doc, |doc| {
                doc.devices.insert(device);
                placing::put(doc, &id, &what, at)
            })
        });
        let Some(placed) = placed else { return false };
        audio::play(Sound::Place, cx);
        self.choose(vec![placed.spot], cx);
        let stands = room.and_then(|id| self.doc.locations.get(id.as_str()).map(|l| l.name.clone()));
        let stands = stands.map_or_else(|| "is placed".into(), |room| format!("is in {room} now"));
        self.say_done(format!("{name} {stands}, and on the diagram as well."), cx);
        if let Some(said) = &mut self.said {
            said.then = Some(Then::Another(kind));
        }
        true
    }

    /// What is in the hand, by name.
    pub(super) fn held_name(&self) -> String {
        match &self.hand {
            Some(Hand { new: Some(new), .. }) => new.device.name.clone(),
            Some(hand) => placing::name(&self.doc, &hand.what),
            None => String::new(),
        }
    }

    pub(super) fn picker(&self) -> Option<AnyElement> {
        let picking = self.picking.as_ref()?;
        let list = div().debug_selector(|| "floor-kinds".into()).occlude().child(picking.picker.clone());
        let floating = anchored().position(picking.at).snap_to_window_with_margin(px(8.)).child(list);
        Some(deferred(floating).with_priority(1).into_any_element())
    }

    /// The button by the list. It is the first thing to press where there is nothing yet.
    pub(super) fn add_button(&self, first: bool, cx: &mut Context<Self>) -> Button {
        Button::new("floor-device")
            .debug_selector(|| "floor-device".into())
            .icon(icon(Icon::Plus))
            .label("Add a device")
            .tooltip("Choose what it is, then click where it stands (A)")
            .w_full()
            .map(|b| if first { b.primary() } else { b.outline().small() })
            .on_click(cx.listener(|this, _, window, cx| this.begin_device(None, window, cx)))
    }
}

/// Where a new device goes on the diagram: beside the last of its room, or of its floor, or
/// under everything. Room for it is made there afterwards.
fn beside(doc: &Document, plan: &Id, new: &Device) -> Place {
    let drawn = |d: &&Device| doc.rack_of(d).is_none();
    let same = |d: &&Device| d.location_id.is_some() && d.location_id == new.location_id;
    let here = |d: &&Device| {
        doc.spot_of(&SpotThing::device(d.id.clone())).is_some_and(|spot| spot.floor_plan_id == *plan)
    };
    let last = doc.devices.iter().rev().filter(drawn).find(same);
    let last = last.or_else(|| doc.devices.iter().rev().filter(drawn).find(here));
    if let Some(last) = last {
        return Place { x: last.x, y: last.y };
    }
    let all = doc.devices.iter().filter(drawn).map(Device::bounds).reduce(|a, b| a.union(&b));
    all.map_or_else(Place::default, |all| Place { x: all.x, y: all.y + all.height + 120. })
}
