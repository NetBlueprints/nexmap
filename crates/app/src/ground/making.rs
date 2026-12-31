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
use nexmap_engine::LengthUnit;
use nexmap_ground::placing;
use nexmap_model::{Device, DeviceType, Document, Id, Point as Place, Rack, SpotThing};
use nexmap_rack::{
    areas,
    catalogue::{RACK_KINDS, RackKind, rack_kind},
    mounting,
};

use super::{
    panel::tall,
    view::{Floors, Hand, Then, Tool},
};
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

/// What can be added here, to begin another one like it.
#[derive(Clone)]
pub(super) enum Sort {
    Device(Kind),
    Rack(&'static RackKind),
}

/// Something that is in the hand and not in the design yet.
pub(super) enum New {
    Device(Kind, Box<Device>),
    /// A rack is a real one, which is in Racks as well.
    Rack(&'static RackKind, Box<Rack>),
}

impl New {
    fn sort(&self) -> Sort {
        match self {
            Self::Device(kind, _) => Sort::Device(kind.clone()),
            Self::Rack(kind, _) => Sort::Rack(kind),
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Device(_, device) => &device.name,
            Self::Rack(_, rack) => &rack.name,
        }
    }

    fn what(&self) -> SpotThing {
        match self {
            Self::Device(_, device) => SpotThing::device(device.id.clone()),
            Self::Rack(_, rack) => SpotThing::rack(rack.id.clone()),
        }
    }
}

/// What mostly stands on a floor, in the order it is asked for.
const USUAL: [DeviceType; 9] = {
    use DeviceType::*;
    [AccessPoint, Camera, Printer, IpPhone, EndUser, Laptop, DoorController, Tv, DeviceType::Rack]
};

/// The rack that is most likely meant, and why: one of the look that was asked for, the last one
/// added here, or one like most of the others.
fn usual_rack(
    doc: &Document,
    last: Option<&'static RackKind>,
    look: Option<&str>,
) -> (&'static RackKind, &'static str) {
    let by_look = match look {
        Some("two-post") => Some("open-42u"),
        Some("four-post") => Some("frame-42u"),
        Some("wall") => Some("wall-12u"),
        _ => None,
    };
    if let Some(kind) = by_look.and_then(rack_kind) {
        return (kind, "Usual");
    }
    if let Some(last) = last {
        return (last, "Added last");
    }
    let like =
        |kind: &RackKind| doc.racks.iter().filter(|r| r.preset_id.as_deref() == Some(kind.key)).count();
    // The first of those that are equally many.
    let most = RACK_KINDS.iter().rev().max_by_key(|kind| like(kind)).filter(|kind| like(kind) > 0);
    most.map_or((&RACK_KINDS[0], "Usual"), |kind| (kind, "Like the others"))
}

/// How high the rack is, and what kind, with the usual one on top and those without a door last.
fn racks(usual: (&'static RackKind, &'static str), unit: LengthUnit) -> Vec<PickerChoice> {
    let mut all: Vec<&RackKind> = RACK_KINDS.iter().collect();
    all.sort_by_key(|kind| (kind.key != usual.0.key, mounting::is_open(&kind.rack(""))));
    let choice = |kind: &RackKind| PickerChoice {
        key: kind.key.into(),
        icon: Some(editor::device_icon(&DeviceType::Rack)),
        // Nearly all are 19 inches wide, so that is no news.
        title: kind.label.trim_end_matches(", 19-inch").into(),
        detail: match kind.key == usual.0.key {
            true => {
                format!("{}, {}", tall(kind.height, unit).trim_end_matches(" inside"), usual.1.to_lowercase())
                    .into()
            }
            false => tall(kind.height, unit).into(),
        },
        // Without the 19 inches, or a 9 would find every one of them.
        also: format!("{} units {}", kind.height, kind.hint).to_lowercase(),
        deep: false,
    };
    all.into_iter().map(choice).collect()
}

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
        let words = ("Add a device", "No device is called that.");
        self.pick_from(
            choices(self.made_last.as_ref()),
            words,
            place,
            window,
            cx,
            move |this, key, window, cx| {
                let kind = Kind::from_key(key);
                if kind.device_type != DeviceType::Rack {
                    kind.remember(cx);
                }
                this.begin_kind(kind, place, window, cx);
            },
        );
    }

    /// Asks how high the rack is, with the usual one chosen.
    fn begin_rack(&mut self, kind: Kind, place: Option<Place>, window: &mut Window, cx: &mut Context<Self>) {
        let all = racks(usual_rack(&self.doc, self.made_rack, kind.look), Self::unit(cx));
        self.made_last = Some(Kind { look: None, ..kind });
        let title = match Self::unit(cx) {
            LengthUnit::Metres => "How high is the rack? 1U is one unit, about 4.4 cm.",
            LengthUnit::Feet => "How high is the rack? 1U is one unit, 1\u{be} in.",
        };
        let words = (title, "No rack is called that. You can change its height in Racks.");
        self.pick_from(all, words, place, window, cx, move |this, key, window, cx| {
            if let Some(kind) = rack_kind(key) {
                this.begin_sort(Sort::Rack(kind), place, window, cx);
            }
        });
    }

    /// Opens a list where the thing is to stand, and goes on with what is picked.
    pub(super) fn pick_from(
        &mut self,
        all: Vec<PickerChoice>,
        (title, empty): (&'static str, &'static str),
        place: Option<Place>,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl Fn(&mut Self, &str, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.drop_draft();
        (self.tool, self.hand, self.naming, self.popup) = (Tool::Select, None, None, None);
        let picker = cx.new(|cx| Picker::new(all, title, empty, window, cx));
        picker.update(cx, |picker, cx| picker.focus(window, cx));
        let heard = cx.subscribe_in(&picker, window, move |this, _, event, window, cx| {
            this.picking = None;
            this.focus.focus(window, cx);
            if let PickerEvent::Picked(key) = event {
                then(this, key, window, cx);
            }
            cx.notify();
        });
        let middle = || self.origin + point(px((self.size.0 / 2. - 150.).max(8.)), px(66.));
        let mut at = place.map_or_else(middle, |place| self.window_at(place));
        // All of it is to be seen from the start, however long it gets while somebody types.
        at.y = at.y.min(window.viewport_size().height - px(PICKER)).max(px(8.));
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
        if kind.device_type == DeviceType::Rack {
            return self.begin_rack(kind, place, window, cx);
        }
        let kind = kind.as_last_time(cx);
        self.made_last = Some(kind.clone());
        self.begin_sort(Sort::Device(kind), place, window, cx);
    }

    fn begin_sort(&mut self, sort: Sort, place: Option<Place>, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_draft();
        (self.tool, self.naming, self.popup, self.picking) = (Tool::Select, None, None, None);
        if let Sort::Rack(kind) = &sort {
            self.made_rack = Some(kind);
        }
        self.focus.focus(window, cx);
        let Some(new) = self.new_of(sort, cx) else { return };
        match place {
            Some(at) => drop(self.put_new(new, at, cx)),
            None => {
                self.take_new(new, None);
                audio::play(Sound::Select, cx);
            }
        }
        cx.notify();
    }

    fn new_of(&self, sort: Sort, cx: &App) -> Option<New> {
        Some(match sort {
            Sort::Device(kind) => {
                let device = self.session.read(cx).draft(kind.clone(), Place::default())?;
                New::Device(kind, Box::new(device))
            }
            Sort::Rack(kind) => {
                let name = areas::names_from(&self.doc, "Rack 1", 1).pop()?;
                New::Rack(kind, Box::new(kind.rack(name)))
            }
        })
    }

    fn take_new(&mut self, new: New, at: Option<Place>) {
        let what = new.what();
        let at = at.unwrap_or_else(|| self.good_place(&what));
        self.hand = Some(Hand { what, at, new: Some(new) });
    }

    /// Puts something new down where the hand is, and takes another of its kind.
    pub(super) fn put_down_new(&mut self, new: New, at: Place, cx: &mut Context<Self>) {
        let sort = new.sort();
        if !self.put_new(new, at, cx) {
            return;
        }
        if let Some(next) = self.new_of(sort, cx) {
            // It is under the pointer, or beside the last one for the keyboard.
            self.take_new(next, self.pointer.map(|_| at));
        }
    }

    /// Another one like it.
    pub(super) fn begin_another(&mut self, sort: Sort, window: &mut Window, cx: &mut Context<Self>) {
        self.said = None;
        self.begin_sort(sort, None, window, cx);
    }

    fn put_new(&mut self, new: New, at: Place, cx: &mut Context<Self>) -> bool {
        let Some(plan) = self.open_plan() else { return false };
        let (id, floor) = (plan.id.clone(), plan.location_id.clone());
        let known = |place: &Id| self.doc.locations.contains(place.as_str());
        let room = self.doc.outline_at(&id, at).and_then(|o| o.location_id.clone()).filter(known);
        // Nothing was said about it before, so it belongs where it is put.
        let home = room.clone().or_else(|| floor.filter(known));
        let (sort, name) = (new.sort(), new.name().to_owned());
        let (placed, side) = match new {
            New::Device(_, mut device) => {
                if home.is_some() {
                    device.location_id = home;
                }
                let near = beside(&self.doc, &id, &device);
                (device.x, device.y) = (near.x, near.y);
                let what = SpotThing::device(device.id.clone());
                let placed = self.change("Add a device", cx, |doc| {
                    editor::with_room(doc, |doc| {
                        doc.devices.insert(*device);
                        placing::put(doc, &id, &what, at)
                    })
                });
                (placed, "on the diagram")
            }
            New::Rack(kind, rack) => {
                let placed = self.change("Add rack", cx, |doc| {
                    let made = areas::add_racks(doc, kind, vec![rack.name], home.as_ref(), None);
                    let what = SpotThing::rack(made.into_iter().next().unwrap_or_default());
                    placing::put(doc, &id, &what, at)
                });
                (placed, "in Racks")
            }
        };
        let Some(placed) = placed else { return false };
        audio::play(Sound::Place, cx);
        self.choose(vec![placed.spot], cx);
        let stands = room.and_then(|id| self.doc.locations.get(id.as_str()).map(|l| l.name.clone()));
        let stands = stands.map_or_else(|| "is placed".into(), |room| format!("is in {room} now"));
        self.say_done(format!("{name} {stands}, and {side} as well."), cx);
        if let Some(said) = &mut self.said {
            said.then = Some(Then::Another(sort));
        }
        true
    }

    /// What is in the hand, by name.
    pub(super) fn held_name(&self) -> String {
        match &self.hand {
            Some(Hand { new: Some(new), .. }) => new.name().to_owned(),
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

    /// The way in for whoever has a list of them, while there are few.
    pub(super) fn import_button(&self) -> Option<Button> {
        (self.doc.devices.len() < FEW).then(|| {
            Button::new("floor-import")
                .debug_selector(|| "floor-import".into())
                .ghost()
                .small()
                .icon(icon(Icon::Import))
                .label("Have a list? Import it")
                .tooltip("A CSV file or a spreadsheet, or rows you have copied")
                .w_full()
                .on_click(|_, window, cx| window.dispatch_action(Box::new(editor::Import), cx))
        })
    }
}

/// How high the longest list is, with the space below it.
const PICKER: f32 = 316.;

/// With so few devices somebody may well have a list of the others.
const FEW: usize = 12;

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
