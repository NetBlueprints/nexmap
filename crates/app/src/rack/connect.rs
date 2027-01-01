//! Cabling: the cable tool, moving a cable's end, carrying on a run, and the
//! window that joins ports picked from lists.

use std::{collections::HashMap, rc::Rc, sync::Arc};

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputEvent, InputState},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::fit::{Connector, connector, fits};
use nexmap_model::{Device, DeviceType, Document, Id, PortRef};
use nexmap_rack::{
    Side,
    cabling::{
        COLOURS, ConnectError, Plug, first_free, first_free_behind, following, is_from_a_room, left_without,
        settle_ends, settle_move, used_ports,
    },
    moves::move_all,
    placement::{Slot, belongs_in_a_rack},
    power::nearest_outlet,
    trace::{TraceEnd, Wiring},
};

use super::{
    bits::{key, row, tool},
    dialogs::Dialog,
    floor::Hit,
    inspector::count_up,
    palette::hex,
    view::{Instead, RackDesigner, Waiting},
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    theme::{MONO, Signal},
    ui::{Tone, eyebrow},
};

/// What the button says that wires the ports of a panel that are not.
pub(super) fn wire_words(count: usize) -> String {
    match count {
        1 => "Wire it front to back".into(),
        n => format!("Wire all {n} front to back"),
    }
}

/// Why no cable can begin at something that stands outside the racks and go to a port in one of them.
pub(crate) fn why_no_cable(document: &Document, id: &Id) -> Option<String> {
    let own = document.devices.get(id.as_str())?;
    let cabled = used_ports(document);
    let dressed = |device: &Device| nexmap_rack::layouts::with_usual_ports(device);
    let ready = dressed(own);
    let own = ready.as_ref().unwrap_or(own);
    let Some(start) = first_free(own, &cabled, None) else {
        return Some(match own.interfaces.is_empty() {
            true => format!("{} has no ports. Give it some first.", own.name),
            false => format!("{} has no free port.", own.name),
        });
    };
    let takes = own.interface(start.iface_id.as_str()).map(|port| connector(own, port));
    let has_room = |device: &Device| {
        let ready = dressed(device);
        let device = ready.as_ref().unwrap_or(device);
        first_free_behind(device, &cabled, takes).or_else(|| first_free(device, &cabled, takes)).is_some()
    };
    let in_a_rack = |d: &&Device| d.rack_id.as_ref().is_some_and(|r| document.racks.contains(r.as_str()));
    let there_is = document.devices.iter().filter(in_a_rack).any(has_room);
    (!there_is)
        .then(|| format!("No rack has a free port that {} fits. Add a switch or a panel first.", own.name))
}

/// One end of a cable, out of its port.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Moving {
    pub cable: Id,
    pub plug: Plug,
    /// The port it came out of.
    pub origin: PortRef,
}

/// The cable just made, and the pairs of ports that would carry it on.
pub(super) struct Run {
    pub last: (PortRef, PortRef),
    /// The answer that is given for each pair, when something goes in between.
    pub key: Option<&'static str>,
    pub next: Vec<(PortRef, PortRef)>,
    /// The next supply that no outlet is left for, while there is nothing to go on with.
    pub without: Option<String>,
}

impl RackDesigner {
    /// Turns the cable tool on or off. With it, a press on gear means its first
    /// free port, so nobody has to hit a jack.
    pub fn use_cable_tool(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.floor.racks.is_empty() {
            return self.refuse("Add a rack first, then cable what is in it.", cx);
        }
        self.cable_tool = on;
        self.disarm(cx);
        self.cables |= on;
        audio::play(Sound::Toggle, cx);
        cx.notify();
    }

    pub fn has_cable_tool(&self) -> bool {
        self.cable_tool
    }

    /// The port a press or a drop means. With the cable tool, gear stands for its
    /// first free port of the same kind as the other end.
    pub(super) fn port_meant(&self, hit: &Hit, other: Option<&PortRef>) -> Option<PortRef> {
        match hit {
            Hit::Port(port) => Some(port.clone()),
            Hit::Device(id) if other.is_none_or(|o| o.device_id != *id) => {
                let device = self.floor.device(id)?;
                let from = other.and_then(|at| self.takes(at));
                if super::view::is_bare_gear(device) {
                    // A cable in the hand is enough: there is no port to hit.
                    if !self.cable_tool && other.is_none() {
                        return None;
                    }
                    self.dress(device);
                    return first_free(self.outfits.borrow().get(id)?, &self.floor.cabled, from);
                }
                if !self.cable_tool {
                    return None;
                }
                // A power cord goes in the outlet beside its gear.
                let unit = other.and_then(|at| self.floor.device(&at.device_id));
                let cord = from.filter(|c| c.is_power() && device.device_type == DeviceType::Ups);
                match unit.zip(cord) {
                    Some((unit, takes)) => nearest_outlet(&[device], unit, &self.floor.cabled, takes),
                    None => None,
                }
                // What comes from the room goes to the back of a panel.
                .or_else(|| {
                    unit.filter(|d| !belongs_in_a_rack(d)).and(first_free_behind(
                        device,
                        &self.floor.cabled,
                        from,
                    ))
                })
                .or_else(|| first_free(device, &self.floor.cabled, from))
            }
            _ => None,
        }
    }

    /// Finds the usual ports of gear that was drawn without any. They are given to it with its first
    /// cable.
    fn dress(&self, device: &Device) {
        let mut outfits = self.outfits.borrow_mut();
        let same = |d: &Device| d.device_type == device.device_type && d.ru_span == device.ru_span;
        if !outfits.get(&device.id).is_some_and(same)
            && let Some(outfit) = nexmap_rack::layouts::with_usual_ports(device)
        {
            outfits.insert(device.id.clone(), outfit);
        }
    }

    /// Takes the cable in the hand to gear that no rack shows, such as a phone in a room. Without one,
    /// a cable begins there.
    pub fn plug_in_outside(&mut self, id: &Id, cx: &mut Context<Self>) {
        // It has begun here already, so there is only the other end to choose.
        if self.moving.is_none()
            && self.cable_from.as_ref().is_some_and(|from| from.device_id == *id)
            && let Some(next) = self.next_words()
        {
            return self.say(format!("{next}."), Tone::Info, cx);
        }
        let hit = Hit::Device(id.clone());
        // It has no port to press here, so it is as with the cable tool.
        let tool = std::mem::replace(&mut self.cable_tool, true);
        let ends = match &self.cable_from {
            Some(from) => self.ends_meant(from, &hit).map(|(from, to)| (Some(from), to)),
            None => self.port_meant(&hit, None).map(|to| (None, to)),
        };
        self.cable_tool = tool;
        let held = self.cable_from.is_some();
        let Some((from, to)) = ends else { return self.refuse(self.no_port(id, held), cx) };
        if from.is_some() {
            self.cable_from = from;
        }
        self.cables = true;
        self.pick_port(to, cx);
    }

    /// Begins a cable at gear that no rack shows, for somebody who comes from where it stands. What was
    /// in the hand before is put back.
    pub fn begin_outside(&mut self, id: &Id, cx: &mut Context<Self>) {
        self.disarm(cx);
        self.reveal(id, cx);
        self.plug_in_outside(id, cx);
    }

    /// What to do next with the cable in the hand.
    pub fn next_words(&self) -> Option<String> {
        let from = self.cable_from.as_ref()?;
        let outside = self.floor.device(&from.device_id).filter(|d| !belongs_in_a_rack(d));
        Some(match (&self.moving, outside, self.cable_tool) {
            (Some(_), ..) => "Choose the port to move this end to".into(),
            (None, Some(device), _) => format!("Click the port for {}", device.name),
            (None, None, true) => "Choose the other port, or the gear to plug into".into(),
            (None, None, false) => "Choose the port at the other end".into(),
        })
    }

    /// Both ends of a cable that goes to what is pressed. Where it began at gear and not at a
    /// port, and that one does not fit here, a power port of the gear that does.
    pub(super) fn ends_meant(&self, from: &PortRef, hit: &Hit) -> Option<(PortRef, PortRef)> {
        // On the way it may have been over other gear, and gone to another port for that.
        let found = self.start_found.as_ref().filter(|found| found.device_id == from.device_id);
        let from = found.unwrap_or(from);
        let to = self.port_meant(hit, Some(from));
        // Gear that is pressed, and not a port of it, leaves it to the plan of the power. The port
        // it began at may be of another kind, so that nothing there fits it.
        let gear = match hit {
            Hit::Device(id) if self.cable_tool && *id != from.device_id => {
                Some(PortRef { device_id: id.clone(), iface_id: Id::from("") })
            }
            _ => None,
        };
        let open = [found.is_some(), gear.is_some()];
        if let Some(planned) = gear.as_ref().or(to.as_ref()).and_then(|to| self.as_planned([from, to], open))
        {
            return Some(planned);
        }
        let fits = |a: &PortRef, b: &PortRef| self.may_connect(a, b).is_ok();
        if found.is_some()
            && !to.as_ref().is_some_and(|to| fits(from, to))
            && let Some(device) = self.floor.device(&from.device_id)
        {
            let mut tried = Vec::new();
            for port in &device.interfaces {
                let kind = connector(device, port);
                let at = PortRef { device_id: device.id.clone(), iface_id: port.id.clone() };
                if !kind.is_power() || tried.contains(&kind) || self.floor.cabled.contains(&at) {
                    continue;
                }
                tried.push(kind);
                if let Some(to) = self.port_meant(hit, Some(&at)).filter(|to| fits(&at, to)) {
                    return Some((at, to));
                }
            }
        }
        to.map(|to| (from.clone(), to))
    }

    /// The ends of a power cord where the details and the lists count it, as far as an end is open.
    fn as_planned(&self, ends: [&PortRef; 2], open: [bool; 2]) -> Option<(PortRef, PortRef)> {
        let work = self.work.as_ref()?;
        let planned = |unit: usize| {
            let source = 1 - unit;
            let device = self.floor.device(&ends[unit].device_id)?;
            let power = &work.analysis.rack(device.rack_id.as_ref()?.as_str())?.power;
            power.planned_between(&device.id, &ends[source].device_id).find_map(|(supply, plug)| {
                let inlet = device.ports_of(supply).next()?;
                let mut pair = ends.map(Clone::clone);
                pair[unit].iface_id = inlet.id.clone();
                pair[source].iface_id = plug.port.clone();
                let stays = |i: usize| open[i] || pair[i] == *ends[i];
                let [a, b] = pair.clone();
                (stays(0) && stays(1) && self.may_connect(&a, &b).is_ok()).then_some((a, b))
            })
        };
        planned(0).or_else(|| planned(1))
    }

    /// What a port takes, while it is there.
    pub(super) fn takes(&self, at: &PortRef) -> Option<Connector> {
        let outfits = self.outfits.borrow();
        let own = self.floor.device(&at.device_id)?;
        let of = |device: &Device| Some(connector(device, device.interface(at.iface_id.as_str())?));
        of(own).or_else(|| outfits.get(&at.device_id).and_then(of))
    }

    /// Says why a cable did not go in. Where wiring a panel front to back is all it needs, or going to
    /// the front, it offers that, and the cable goes in with it.
    pub(super) fn refuse_cable(&mut self, why: ConnectError, then: Waiting, cx: &mut Context<Self>) {
        self.refuse(why.to_string(), cx);
        match why {
            ConnectError::NotWired { panel, .. } => self.offer_wiring(panel, then),
            ConnectError::Behind { front, .. } => {
                let then = match then {
                    Waiting::Join(a, b) if a.device_id == front.device_id => Waiting::Join(front, b),
                    Waiting::Join(a, _) => Waiting::Join(a, front),
                    Waiting::Move(moving, _) => Waiting::Move(moving, front),
                    Waiting::Nothing => return,
                };
                self.offer_instead(Instead::InFront(then));
            }
            _ => {}
        }
    }

    /// What is offered without anything done is there until something is.
    fn offer_instead(&mut self, offer: Instead) {
        let Some(notice) = &mut self.notice else { return };
        notice.offer = Some(offer);
        if notice.undo.is_none() {
            self.notice_over = Task::ready(());
        }
    }

    /// Offers the front of a panel port, after a cable from a room went to its back.
    pub(super) fn offer_front(&mut self, moving: Moving, front: PortRef, far: &PortRef) {
        let side = |at: &PortRef| {
            Some(Side::of(self.floor.device(&at.device_id)?.interface(at.iface_id.as_str())?.side.as_ref()))
        };
        let is_free = !self.floor.cabled.contains(&front);
        if is_free && side(&front) == Some(Side::Front) && is_from_a_room(self.document(), far) {
            self.offer_instead(Instead::InFront(Waiting::Move(moving, front)));
        }
    }

    fn offer_wiring(&mut self, panel: Id, then: Waiting) {
        let count = self.floor.device(&panel).map_or(0, nexmap_rack::trace::unwired);
        if count > 0 {
            self.offer_instead(Instead::Wire(panel, count, then));
        }
    }

    /// Does what the message offers, and puts the cable in that waited for it.
    pub(super) fn take_offer(&mut self, cx: &mut Context<Self>) {
        match self.notice.take().and_then(|n| n.offer) {
            Some(Instead::Wire(panel, _, then)) => {
                self.wire_faces(&panel, cx);
                self.edited(cx);
                match then {
                    Waiting::Nothing => {}
                    Waiting::Join(a, b) => {
                        self.connect(a, b, cx);
                    }
                    Waiting::Move(moving, to) => {
                        self.move_plug(&moving, to, cx);
                    }
                }
            }
            // Just there, whatever would be usual.
            Some(Instead::InFront(Waiting::Join(a, b))) => {
                (self.cable_from, self.moving) = (None, None);
                let made = self.join_pairs(vec![(a, b)], String::new(), None, cx);
                if let Some(cable) = made.and_then(|made| made.first().cloned()) {
                    self.choose_cable(cable, cx);
                }
            }
            Some(Instead::InFront(Waiting::Move(moving, to))) => {
                (self.cable_from, self.moving) = (None, None);
                self.move_to(&moving, to, None, cx);
            }
            Some(Instead::Bring(went)) => self.bring(vec![*went], cx),
            Some(Instead::InFront(Waiting::Nothing)) | None => cx.notify(),
        }
    }

    /// Says that a cable is on the other side of a panel port than the one that was pressed.
    pub(super) fn other_side_words(&self, meant: &PortRef, end: &PortRef, far: &PortRef) -> String {
        let ((device, front), (_, behind)) = (self.port_name(meant), self.port_name(end));
        if is_from_a_room(self.document(), far) {
            return format!("{device} port {front}: at the back, where cables from the rooms go.");
        }
        let outfits = self.outfits.borrow();
        let own = self.floor.device(&end.device_id).map(|d| outfits.get(&d.id).unwrap_or(d));
        let side = own.and_then(|d| d.interface(end.iface_id.as_str())).map(|p| Side::of(p.side.as_ref()));
        let (own, other) = match side {
            Some(Side::Front) => ("cable at the back", "in front"),
            _ => ("patch in front", "at the back"),
        };
        format!("{device} port {front} has its {own}. This cable is {other}, in port {behind}.")
    }

    /// What is left to do where a cable from a room ends at a panel with nothing on its other side.
    pub(super) fn ends_at_a_panel(&self, cable: &Id) -> Option<String> {
        let document = self.document();
        let cable = document.rack_cables.get(cable.as_str())?;
        let room = [&cable.a_end, &cable.b_end].into_iter().find(|end| is_from_a_room(document, end))?;
        let run = Wiring::around(document, room).trace(room);
        let last = run.hops.last().filter(|_| run.end == TraceEnd::Open)?;
        if document.devices.get(last.port.device_id.as_str())?.device_type != DeviceType::PatchPanel {
            return None;
        }
        let (panel, port) = self.port_name(&last.port);
        Some(format!("Now join {panel} port {port} to the switch."))
    }

    /// Says why a cable that was let go over gear went in no port.
    pub(super) fn say_miss(&mut self, id: &Id, from: &PortRef, cx: &mut Context<Self>) {
        self.refuse(self.miss(id, from), cx);
        // The back of a panel that is not wired shows no ports to let go on.
        let bare = |d: &Device| d.device_type == DeviceType::PatchPanel && nexmap_rack::trace::unwired(d) > 0;
        if self.side == Side::Rear && self.floor.device(id).is_some_and(bare) {
            let name = self.port_name(from).0;
            let panel = self.floor.device(id).map_or(String::new(), |d| d.name.clone());
            self.refuse(
                format!("{panel} is not wired to the back, so there is no port here for {name}."),
                cx,
            );
            self.offer_wiring(id.clone(), Waiting::Nothing);
        }
    }

    /// What to say when a cable was let go over gear and went in no port.
    fn miss(&self, id: &Id, from: &PortRef) -> String {
        let device = self.floor.device(id);
        // Where all of them are in use there is none to let go on.
        let is_free = |d: &Device| first_free(d, &self.floor.cabled, self.takes(from)).is_some();
        if !self.cable_tool && device.is_some_and(is_free) {
            return format!(
                "Let go on a port of {}, or use the cable tool, which finds one.",
                device.map_or("the gear", |d| d.name.as_str())
            );
        }
        self.no_port(id, true)
    }

    /// Why no cable goes to gear.
    pub(super) fn no_port(&self, id: &Id, held: bool) -> String {
        let Some(device) = self.floor.device(id) else { return "That gear is gone.".into() };
        let name = &device.name;
        match (device.interfaces.is_empty(), held) {
            (true, _) => format!("{name} has no ports. Choose it and press E to give it some."),
            (_, true) => format!("{name} has no free port that this cable fits."),
            _ => format!("{name} has no free port."),
        }
    }

    /// The end of the cable in a port, and the port at its other end.
    pub(super) fn plug_in(&self, port: &PortRef) -> Option<(Moving, PortRef)> {
        let cable = self.cable_on(port)?;
        let plug = if cable.a_end == *port { Plug::A } else { Plug::B };
        let far = plug.of(cable).1.clone();
        Some((Moving { cable: cable.id.clone(), plug, origin: port.clone() }, far))
    }

    /// What to say of a panel port where the cable in the hand would go to its back, and that is not as
    /// its front: taken already where the front is free, or free where the front has its patch.
    pub fn back_words(&self, port: &PortRef) -> Option<String> {
        let from = self.cable_from.as_ref().filter(|from| *from != port)?;
        if !is_from_a_room(self.document(), from) {
            return None;
        }
        let document = self.fitted_out([from, port]);
        let settled = match &self.moving {
            Some(m) => settle_move(&document, m.cable.as_str(), m.plug, port.clone()),
            None => settle_ends(&document, from.clone(), port.clone()).map(|[_, to]| to),
        };
        match settled {
            Err(ConnectError::Behind { back, .. }) => {
                Some(format!("Free in front. At the back it has a cable already, to {back}."))
            }
            Ok(to) if to != *port && self.floor.cabled.contains(port) => {
                Some("In use in front. This cable goes to its back, which is free.".into())
            }
            _ => None,
        }
    }

    /// Whether what is in the hand may end at a port.
    pub(super) fn may_end(&self, from: &PortRef, moving: Option<&Moving>, to: &PortRef) -> bool {
        match moving {
            // One that is in use has a choice of its own.
            Some(m) => match settle_move(&self.fitted_out([to]), m.cable.as_str(), m.plug, to.clone()) {
                Ok(_) => true,
                Err(ConnectError::Taken { cable, .. }) => cable != m.cable,
                Err(ConnectError::Full { .. }) => true,
                Err(_) => false,
            },
            None => self.may_connect(from, to).is_ok(),
        }
    }

    /// Takes one end of a cable in hand, to be put in another port.
    pub(super) fn take_plug(&mut self, port: &PortRef, cx: &mut Context<Self>) {
        if let Some((moving, far)) = self.plug_in(port) {
            self.placing = None;
            self.cable_from = Some(far);
            self.moving = Some(moving);
            cx.notify();
        }
    }

    /// Puts a cable's end in another port. Returns whether it went.
    pub(super) fn move_plug(&mut self, moving: &Moving, to: PortRef, cx: &mut Context<Self>) -> bool {
        if moving.origin == to {
            return true;
        }
        if self.ask_to_move(moving, &to, cx) {
            return true;
        }
        let meant = to;
        let settled =
            settle_move(&self.fitted_out([&meant]), moving.cable.as_str(), moving.plug, meant.clone());
        let to = match settled {
            Ok(to) => to,
            Err(why) if self.offer_places(moving, &meant, &why, cx) => return true,
            Err(why) => {
                self.refuse_cable(why, Waiting::Move(moving.clone(), meant), cx);
                return false;
            }
        };
        let far = self.document().rack_cables.get(moving.cable.as_str()).map(|c| moving.plug.of(c).1.clone());
        let turned = far.filter(|_| to != meant);
        let words = turned.as_ref().map(|far| self.other_side_words(&meant, &to, far));
        if !self.move_to(moving, to.clone(), words, cx) {
            return false;
        }
        if let Some(far) = turned {
            self.offer_front(Moving { origin: to, ..moving.clone() }, meant, &far);
        }
        true
    }

    /// The same, to just this port. `words` say more than where it is now.
    fn move_to(
        &mut self,
        moving: &Moving,
        to: PortRef,
        words: Option<String>,
        cx: &mut Context<Self>,
    ) -> bool {
        let unit = self.unit;
        let outfits = self.outfits.borrow().clone();
        let done = self.attempt("Move cable end", cx, |d| {
            super::view::fit_out(d, &outfits, [&to]);
            let went = move_all(d, &[(moving.cable.clone(), moving.plug, to)], unit)?;
            // What the design does without asking it does here too.
            super::between::settle_remembered(d, &moving.cable, unit)?;
            Ok::<_, ConnectError>(went)
        });
        let Some(went) = done else { return false };
        audio::play(Sound::Connect, cx);
        self.edited(cx);
        self.choose_cable(moving.cable.clone(), cx);
        self.tell_move(went, words, cx);
        true
    }

    /// Remembers a new cable, so the run can be carried on.
    pub(super) fn start_run(&mut self, a: PortRef, b: PortRef, key: Option<&'static str>) {
        let (next, without) = self.after(&a, &b);
        self.run = Some(Run { last: (a, b), key, next, without });
    }

    /// Keeps the run in step with the design. It goes with the cable it began with.
    pub(super) fn check_run(&mut self) {
        let Some(run) = self.run.take() else { return };
        let (a, b) = &run.last;
        if self.document().rack_cables.iter().any(|c| c.a_end == *a && c.b_end == *b) {
            let (next, without) = self.after(a, b);
            self.run = Some(Run { next, without, ..run });
        }
    }

    /// What can follow a cable, or why nothing does where a supply still waits for its cord.
    fn after(&self, a: &PortRef, b: &PortRef) -> (Vec<(PortRef, PortRef)>, Option<String>) {
        // The other ports of a phone are for something else: what follows is another phone.
        let outside = |at: &PortRef| self.floor.device(&at.device_id).is_some_and(|d| !belongs_in_a_rack(d));
        if outside(a) || outside(b) {
            return Default::default();
        }
        let next = following(self.document(), a, b);
        let without = next.is_empty().then(|| left_without(self.document(), a, b)).flatten();
        let words = without.map(|(inlet, feed)| {
            let (device, port) = self.port_name(&inlet);
            format!("No free outlet on feed {feed} for {device} {port}")
        });
        (next, words)
    }

    /// Joins the next pairs of ports like the last one, as one step.
    pub fn continue_run(&mut self, most: usize, cx: &mut Context<Self>) {
        let Some(run) = &self.run else {
            return self.refuse("Connect two ports first. Then the ones after them can follow.", cx);
        };
        let pairs: Vec<_> = run.next.iter().take(most).cloned().collect();
        if pairs.is_empty() {
            if let Some(words) = &run.without {
                return self.refuse(format!("{words}."), cx);
            }
            return self.refuse("There are no more free ports side by side to connect.", cx);
        }
        let key = run.key;
        if let Some(ids) = self.join_pairs(pairs, String::new(), key, cx) {
            let words = if ids.len() == 1 { "1 cable".into() } else { format!("{} cables", ids.len()) };
            if let [only] = ids.as_slice() {
                self.choose_cable(only.clone(), cx);
            }
            self.say_done(format!("Added {words}."), cx);
        }
    }

    /// How many more pairs the last cable could be followed by.
    pub fn run_left(&self) -> usize {
        self.run.as_ref().map_or(0, |r| r.next.len())
    }

    /// Offers the next pair of ports after a cable has been made.
    pub(super) fn render_run(&self, cx: &mut Context<Self>) -> Option<Div> {
        let run = self.run.as_ref()?;
        let left = run.next.len();
        let words = match run.next.first() {
            Some((a, b)) => {
                let [(a, pa), (b, pb)] = [a, b].map(|p| self.port_name(p));
                format!("{a} {pa} → {b} {pb}")
            }
            None => run.without.clone()?,
        };
        let theme = cx.theme();
        Some(
            div()
                .debug_selector(|| "rack-run".into())
                .max_w_full()
                .flex()
                .items_center()
                .gap_2()
                .pl_3()
                .pr_1p5()
                .py_1p5()
                .rounded(px(5.))
                .border_1()
                .border_color(theme.border)
                .bg(theme.popover)
                .shadow_md()
                .text_sm()
                .occlude()
                .map(|el| match left {
                    0 => el.child(div().min_w_0().truncate().child(words)),
                    _ => el
                        .child(div().flex_none().text_color(theme.muted_foreground).child("Next"))
                        .child(div().min_w_0().truncate().font_family(MONO).text_xs().child(words))
                        .child(
                            Button::new("rack-run-one")
                                .outline()
                                .xsmall()
                                .label("Connect")
                                .tooltip("Carry on the run with the next two ports")
                                .on_click(cx.listener(|this, _, _, cx| this.continue_run(1, cx))),
                        ),
                })
                .when(left > 1, |el| {
                    el.child(
                        Button::new("rack-run-all")
                            .outline()
                            .xsmall()
                            .label(format!("All {left}"))
                            .tooltip("Connect every free pair that follows")
                            .on_click(cx.listener(|this, _, _, cx| this.continue_run(usize::MAX, cx))),
                    )
                })
                .child(tool("rack-run-close", Icon::Close, "Stop here", false).xsmall().on_click(
                    cx.listener(|this, _, _, cx| {
                        this.run = None;
                        cx.notify();
                    }),
                )),
        )
    }

    // ---- the window ------------------------------------------------------

    /// Opens the window that joins ports from lists. It starts from the port in
    /// hand, or the device that is selected.
    pub fn open_ports(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let has_ports = |id: &Id| self.floor.device(id).is_some_and(|d| !d.interfaces.is_empty());
        let racked = self.floor.gear.iter().flatten().filter(|id| has_ports(id)).count();
        if racked == 0 || self.document().devices.iter().filter(|d| may_have_ports(d)).count() < 2 {
            return self
                .refuse("Put a device with ports in a rack first, and have another to join it to.", cx);
        }
        let from = self.cable_from.take();
        self.moving = None;
        let device = match (&from, self.chosen(cx).as_slice()) {
            (Some(port), _) => self.floor.device(&port.device_id).map(|d| d.name.clone()),
            (None, [one]) => Some(one.name.clone()),
            _ => None,
        };
        let ends = [device.unwrap_or_default(), String::new()].map(|text| {
            let input = cx.new(|cx| {
                InputState::new(window, cx).placeholder("Search by device, port or rack").default_value(text)
            });
            End { input, found: Arc::default(), chosen: None, searching: Task::ready(()) }
        });
        let events = [0, 1].map(|end| {
            let input: Entity<InputState> = ends[end].input.clone();
            cx.subscribe_in(&input, window, move |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => this.search_ports(end, cx),
                InputEvent::PressEnter { .. } => this.take_first_port(end, window, cx),
                _ => {}
            })
        });
        let label = cx.new(|cx| InputState::new(window, cx).placeholder("Optional, such as P-014"));
        let [first, second] = ends;
        let mut ends = [first, second];
        ends[0].chosen = from;
        let focus = ends[usize::from(ends[0].chosen.is_some())].input.clone();
        self.keep_fields(cx);
        self.dialog = Some(Dialog::Ports(PortDialog {
            ends,
            label,
            all: Arc::default(),
            _reading: None,
            _events: events,
        }));
        focus.update(cx, |input, cx| input.focus(window, cx));
        audio::play(Sound::Open, cx);
        self.read_ports(cx);
        cx.notify();
    }

    /// Lists every port again, after the design has changed.
    pub(super) fn read_ports(&mut self, cx: &mut Context<Self>) {
        let document = self.document().clone();
        document.devices.iter().filter(|d| may_have_ports(d)).for_each(|d| self.dress(d));
        let outfits = self.outfits.borrow().clone();
        let Some(Dialog::Ports(dialog)) = &mut self.dialog else { return };
        let read = cx.background_spawn(async move { list_ports(&document, &outfits) });
        dialog._reading = Some(cx.spawn(async move |this, cx| {
            let all = read.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(Dialog::Ports(dialog)) = &mut this.dialog {
                    dialog.all = Arc::new(all);
                    for end in &mut dialog.ends {
                        // A port that has gone, or been used since, is let go.
                        let there = |p: &PortRef| dialog.all.iter().any(|line| line.port == *p && !line.used);
                        end.chosen = end.chosen.take().filter(there);
                    }
                    this.search_ports(0, cx);
                    this.search_ports(1, cx);
                }
            });
        }));
    }

    fn search_ports(&mut self, end: usize, cx: &mut Context<Self>) {
        let Some(Dialog::Ports(dialog)) = &self.dialog else { return };
        let (all, text) = (dialog.all.clone(), dialog.ends[end].input.read(cx).value().to_lowercase());
        let other = dialog.ends[1 - end].chosen.clone();
        let search = cx.background_spawn(async move {
            let words: Vec<&str> = text.split_whitespace().collect();
            let other = other.and_then(|port| all.iter().find(|l| l.port == port));
            let suits = |line: &PortLine| {
                !line.used
                    && other.is_none_or(|o| o.port != line.port && fits(o.takes, line.takes))
                    && words.iter().all(|w| line.text.contains(w))
            };
            let mut found: Vec<usize> =
                all.iter().enumerate().filter(|(_, l)| suits(l)).map(|(i, _)| i).collect();
            // A cable from a room goes to the back of a panel, so that is what comes first.
            if other.is_some_and(|o| o.outside) {
                found.sort_by_key(|i| all[*i].patch);
            }
            found
        });
        let searching = cx.spawn(async move |this, cx| {
            let found = search.await;
            let _ = this.update(cx, |this, cx| {
                let Some(Dialog::Ports(dialog)) = &mut this.dialog else { return };
                let all = dialog.all.clone();
                let own = &mut dialog.ends[end];
                // What the list no longer has is let go, or Connect would join what nobody sees.
                let listed =
                    |port: &PortRef| found.iter().any(|i| all.get(*i).is_some_and(|l| l.port == *port));
                let gone = !all.is_empty() && own.chosen.as_ref().is_some_and(|port| !listed(port));
                own.found = Arc::new(found);
                if gone {
                    own.chosen = None;
                    this.search_ports(1 - end, cx);
                }
                cx.notify();
            });
        });
        if let Some(Dialog::Ports(dialog)) = &mut self.dialog {
            dialog.ends[end].searching = searching;
        }
    }

    fn take_first_port(&mut self, end: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialog::Ports(dialog)) = &self.dialog else { return };
        let first = dialog.ends[end].found.first().and_then(|i| dialog.all.get(*i));
        let Some(port) = first.map(|l| l.port.clone()) else { return };
        let next = dialog.ends[1 - end].input.clone();
        let waiting = dialog.ends[1 - end].chosen.is_none();
        self.choose_port(end, port, cx);
        if waiting {
            next.update(cx, |input, cx| input.focus(window, cx));
        }
    }

    fn choose_port(&mut self, end: usize, port: PortRef, cx: &mut Context<Self>) {
        let Some(Dialog::Ports(dialog)) = &mut self.dialog else { return };
        dialog.ends[end].chosen = Some(port);
        audio::play(Sound::Select, cx);
        // Only what this can be joined to is left on the other side.
        self.search_ports(1 - end, cx);
        cx.notify();
    }

    /// Picks both ports in the open window. Used by tests and pictures.
    pub fn choose_ports(&mut self, a: PortRef, b: PortRef, cx: &mut Context<Self>) {
        self.choose_port(0, a, cx);
        self.choose_port(1, b, cx);
    }

    /// Joins the chosen ports, and as many of the pairs after them as asked. The
    /// next pair is then chosen, ready to be joined.
    pub fn join_ports(&mut self, more: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialog::Ports(dialog)) = &self.dialog else { return };
        let [Some(a), Some(b)] = [&dialog.ends[0].chosen, &dialog.ends[1].chosen].map(Clone::clone) else {
            return;
        };
        let input = dialog.label.clone();
        let label = input.read(cx).value().trim().to_owned();
        let mut pairs = vec![(a.clone(), b.clone())];
        pairs.extend(following(self.document(), &a, &b).into_iter().take(more));
        if self.join_pairs(pairs, label, None, cx).is_some() {
            self.next_pair(window, cx);
        }
    }

    /// Makes the window with the lists ready for the next cable, after some were made.
    pub(super) fn next_pair(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialog::Ports(dialog)) = &self.dialog else { return };
        let input = dialog.label.clone();
        let label = input.read(cx).value().trim().to_owned();
        let made = self.made;
        self.made = 0;
        if made == 0 {
            return;
        }
        if !label.is_empty() {
            let next = count_up(&label, made);
            input.update(cx, |input, cx| input.set_value(next, window, cx));
        }
        let next = self.run.as_ref().and_then(|r| r.next.first().cloned());
        let last = self.run.as_ref().map(|r| r.last.clone());
        let mut hidden = Vec::new();
        if let Some(Dialog::Ports(dialog)) = &mut self.dialog {
            let next = match (next, last) {
                (Some((a, b)), _) => [Some(a), Some(b)],
                // After a phone it is the next phone.
                (None, Some((a, b))) => {
                    let kinds = |id: &Id| {
                        self.session
                            .read(cx)
                            .document()
                            .devices
                            .get(id.as_str())
                            .map(|d| d.device_type.clone())
                    };
                    let own = [&a, &b];
                    own.map(|port| next_alike(&dialog.all, port, own, &kinds))
                }
                (None, None) => [None, None],
            };
            for (end, port) in next.into_iter().enumerate() {
                let own = &mut dialog.ends[end];
                // What was typed to find the last one may leave the next one out. It goes then, and not
                // the port that is ready.
                let text = own.input.read(cx).value().to_lowercase();
                let line = port.as_ref().and_then(|port| dialog.all.iter().find(|l| l.port == *port));
                if line.is_some_and(|l| !text.split_whitespace().all(|w| l.text.contains(w))) {
                    hidden.push(own.input.clone());
                }
                own.chosen = port;
            }
        }
        for input in hidden {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.search_ports(0, cx);
        self.search_ports(1, cx);
        let words = if made == 1 { "1 cable".into() } else { format!("{made} cables") };
        self.say_done(format!("Added {words}."), cx);
    }

    pub(super) fn render_ports_dialog(&self, dialog: &PortDialog, tall: f32, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let used = dialog.all.iter().filter(|l| l.used).count();
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(div().flex().gap_4().children(
                [(0, "From"), (1, "To")].map(|(end, name)| self.port_list(dialog, end, name, tall, cx)),
            ))
            .child({
                // Always there, so that the window keeps its size once a port is in use.
                let words = match used {
                    0 => "No port is in use yet.".into(),
                    1 => "1 port in use is left out.".into(),
                    _ => format!("{used} ports in use are left out."),
                };
                div().text_xs().text_color(muted).child(words)
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_end()
                    .gap_6()
                    .child(
                        div()
                            .w(px(200.))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(eyebrow("Label", cx))
                            .child(Input::new(&dialog.label).small().aria_label("Label")),
                    )
                    .child({
                        let by_kind = self.new_colours(cx).is_some();
                        let can = crate::settings::with(cx, |s| s.kind_colours);
                        let now = if by_kind { SharedString::default() } else { self.cable_colour.clone() };
                        let choices = self.colours(
                            &now,
                            |this, value, cx| {
                                (this.cable_colour, this.own_colour) = (value.into(), true);
                                cx.notify();
                            },
                            cx,
                        );
                        div().flex().flex_col().gap_1().child(eyebrow("Colour", cx)).child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .when(can, |el| {
                                    el.child(
                                        Button::new("rack-colour-by-kind")
                                            .outline()
                                            .xsmall()
                                            .selected(by_kind)
                                            .label("By kind")
                                            .tooltip("Each cable gets the colour of its kind, as the settings have it")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.own_colour = false;
                                                cx.notify();
                                            })),
                                    )
                                })
                                .child(choices),
                        )
                    }),
            )
    }

    fn port_list(
        &self,
        dialog: &PortDialog,
        end: usize,
        name: &'static str,
        tall: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = cx.theme();
        let (border, muted) = (theme.border, theme.muted_foreground);
        let side = &dialog.ends[end];
        let (all, found, chosen) = (dialog.all.clone(), side.found.clone(), side.chosen.clone());
        let shown = chosen.as_ref().map(|p| self.port_name(p));
        let count = found.len();
        let this = cx.entity().downgrade();
        let list = uniform_list(("rack-ports", end), count, move |range, _, cx| {
            let muted = cx.theme().muted_foreground;
            range
                .filter_map(|i| Some((i, all.get(*found.get(i)?)?)))
                .map(|(i, line)| {
                    let on = chosen.as_ref() == Some(&line.port);
                    let (this, port) = (this.clone(), line.port.clone());
                    let words = format!("{} {}, {}", line.device, line.name, line.place);
                    row(ElementId::Name(format!("rack-port-{end}-{i}").into()), words, on, cx)
                        .w_full()
                        .h(px(28.))
                        .child(
                            div()
                                .size(px(6.))
                                .flex_none()
                                .rounded_full()
                                .when(on, |el| el.bg(Signal::of(cx).spark)),
                        )
                        .child(div().min_w_0().truncate().text_sm().child(line.device.clone()))
                        .child(div().flex_none().font_family(MONO).text_xs().child(line.name.clone()))
                        .child(
                            div()
                                .ml_auto()
                                .flex_none()
                                .font_family(MONO)
                                .text_size(px(10.5))
                                .text_color(muted)
                                .child(line.place.clone()),
                        )
                        .on_click(move |_, _, cx| {
                            let _ = this.update(cx, |this, cx| this.choose_port(end, port.clone(), cx));
                        })
                })
                .collect()
        })
        .size_full();
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div().flex().items_baseline().gap_2().child(eyebrow(name, cx)).child(match shown {
                    Some((device, port)) => div()
                        .min_w_0()
                        .truncate()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(format!("{device} {port}")),
                    None => div().text_sm().text_color(muted).child("Choose a port"),
                }),
            )
            .child(
                Input::new(&side.input)
                    .small()
                    .cleanable(true)
                    .aria_label(format!("{name}: search ports"))
                    .prefix(div().text_color(muted).child(icon(Icon::Search).xsmall())),
            )
            .child(div().h(px(tall)).rounded(px(4.)).border_1().border_color(border).p_1().map(|el| {
                if count == 0 {
                    let words = if dialog.all.is_empty() {
                        "Reading the ports…"
                    } else {
                        "No free port matches and fits. Try a device's name."
                    };
                    el.child(div().p_3().text_sm().text_color(muted).child(words))
                } else {
                    el.child(list)
                }
            }))
    }

    /// The buttons at the foot of the window.
    pub(super) fn ports_actions(&self, dialog: &PortDialog, cx: &mut Context<Self>) -> Div {
        let [a, b] = [&dialog.ends[0].chosen, &dialog.ends[1].chosen];
        let more = match (a, b) {
            (Some(a), Some(b)) => following(self.document(), a, b).len(),
            _ => 0,
        };
        let ready = a.is_some() && b.is_some();
        div()
            .flex()
            .gap_2()
            .when(ready && more > 0, |el| {
                el.child(
                    Button::new("rack-ports-all")
                        .outline()
                        .label(format!("Connect all {}", more + 1))
                        .tooltip("These two ports, and every free pair that follows them")
                        .on_click(cx.listener(|this, _, window, cx| this.join_ports(usize::MAX, window, cx))),
                )
            })
            .child(
                Button::new("rack-ports-join")
                    .primary()
                    .label("Connect")
                    .disabled(!ready)
                    .on_click(cx.listener(|this, _, window, cx| this.join_ports(0, window, cx))),
            )
    }

    /// The colours on offer for a cable, with one of them chosen.
    pub(super) fn colours(
        &self,
        chosen: &str,
        choose: impl Fn(&mut Self, &'static str, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = cx.theme();
        let (edge, ink, muted) = (theme.border, theme.foreground, theme.muted_foreground);
        let spark = Signal::of(cx).spark;
        let choose = Rc::new(choose);
        div().flex().flex_wrap().gap_1p5().children(COLOURS.iter().map(|&(value, name)| {
            let on = chosen.eq_ignore_ascii_case(value);
            let choose = choose.clone();
            div()
                .id(key("rack-colour", name))
                .role(Role::RadioButton)
                .aria_label(name)
                .aria_selected(on)
                .tab_index(0)
                .cursor_pointer()
                .size(px(24.))
                .p(px(3.))
                .rounded(px(4.))
                .border_1()
                .border_color(if on { ink } else { gpui_kit::transparent_black() })
                .focus_visible(|el| el.border_color(spark))
                .child(
                    div()
                        .size_full()
                        .rounded(px(2.))
                        .border_1()
                        .border_color(edge)
                        .bg(hex(value).unwrap_or(muted)),
                )
                .on_click(cx.listener(move |this, _, _, cx| choose(this, value, cx)))
        }))
    }

    /// Wires the free front ports of a panel to its rear ones, and says how many.
    pub fn wire_faces(&mut self, panel: &Id, cx: &mut Context<Self>) {
        let mut count = 0;
        self.edit("Wire panel", cx, |d| {
            d.devices.update(panel.as_str(), |p| count = nexmap_rack::trace::wire_panel(p));
        });
        match count {
            0 => self.say("Every front port is wired to the back.", Tone::Info, cx),
            1 => self.say_done("Wired 1 front port to the back.", cx),
            n => self.say_done(format!("Wired {n} front ports to the back."), cx),
        }
    }

    /// Wires one port of a panel to another, or to nothing.
    pub(super) fn wire_port(&mut self, at: &PortRef, to: Option<Id>, cx: &mut Context<Self>) {
        let wired = self.attempt("Wire panel port", cx, |d| {
            let wire = |panel: &mut Device| nexmap_rack::trace::wire_pair(panel, &at.iface_id, to.as_ref());
            d.devices.update(at.device_id.as_str(), wire).unwrap_or(Err(ConnectError::NoPort))
        });
        if wired.is_some() {
            audio::play(Sound::Connect, cx);
        }
    }
}

/// One port, ready to be listed and searched.
pub(super) struct PortLine {
    port: PortRef,
    device: SharedString,
    name: SharedString,
    place: SharedString,
    /// Everything it can be found by, in lower case.
    text: String,
    takes: Connector,
    used: bool,
    /// Of something in a room.
    outside: bool,
    /// The front of a panel, where the patches go.
    patch: bool,
}

/// The port that comes after one in the list: the next of its like on the same device, or else the
/// first on another device of its kind, as the next phone in a row of them.
fn next_alike(
    all: &[PortLine],
    port: &PortRef,
    taken: [&PortRef; 2],
    kind: &dyn Fn(&Id) -> Option<DeviceType>,
) -> Option<PortRef> {
    let at = all.iter().position(|l| l.port == *port)?;
    let own = &all[at];
    let is_free = |l: &&PortLine| !l.used && !taken.contains(&&l.port) && l.takes == own.takes;
    let on_it = |l: &&PortLine| l.port.device_id == port.device_id;
    // The other ports of a phone are for something else.
    let same = all[at..].iter().filter(is_free).find(|l| !own.outside && on_it(l));
    let of_kind = |l: &&PortLine| {
        let id = &l.port.device_id;
        l.outside == own.outside && !on_it(l) && !is_joined(all, id) && kind(id) == kind(&port.device_id)
    };
    let found = same
        .or_else(|| all[at..].iter().chain(&all[..at]).filter(is_free).find(|l| own.outside && of_kind(l)));
    found.map(|l| l.port.clone())
}

/// Whether a cable is in one of the ports of a device already.
fn is_joined(all: &[PortLine], device: &Id) -> bool {
    all.iter().any(|l| l.used && l.port.device_id == *device)
}

struct End {
    input: Entity<InputState>,
    /// Places in the list of all ports.
    found: Arc<Vec<usize>>,
    chosen: Option<PortRef>,
    searching: Task<()>,
}

/// Joining ports picked from two lists.
pub struct PortDialog {
    ends: [End; 2],
    label: Entity<InputState>,
    all: Arc<Vec<PortLine>>,
    _reading: Option<Task<()>>,
    _events: [Subscription; 2],
}

/// Whether there is something to plug a cable into. What runs on a machine has no ports of its own.
fn may_have_ports(device: &Device) -> bool {
    let runs = matches!(device.device_type, DeviceType::Vm | DeviceType::Container);
    !device.interfaces.is_empty() || super::view::is_bare_gear(device) && !runs
}

/// Every port of every racked device, in the order the racks stand, and then those of what stands
/// outside them, by name. `outfits` has the usual ports of what was drawn without any.
fn list_ports(document: &Document, outfits: &HashMap<Id, Device>) -> Vec<PortLine> {
    let fleet = nexmap_rack::Fleet::new(document);
    let used = used_ports(document);
    let mut out = Vec::new();
    let mut add = |device: &Device, place: SharedString| {
        let bare = super::view::is_bare_gear(device);
        let device = outfits.get(&device.id).filter(|_| bare).unwrap_or(device);
        let name: SharedString = device.name.clone().into();
        for port in &device.interfaces {
            let at = PortRef { device_id: device.id.clone(), iface_id: port.id.clone() };
            let is_front = Side::of(port.side.as_ref()) == Side::Front;
            out.push(PortLine {
                outside: !belongs_in_a_rack(device),
                patch: is_front && device.device_type == DeviceType::PatchPanel,
                text: format!("{} {} {place}", device.name, port.name).to_lowercase(),
                device: name.clone(),
                name: port.name.clone().into(),
                place: place.clone(),
                takes: connector(device, port),
                used: used.contains(&at),
                port: at,
            });
        }
    };
    for rack in fleet.racks() {
        let mut gear = fleet.gear_in(rack.id.as_str()).to_vec();
        gear.sort_by_key(|d| std::cmp::Reverse(Slot::of(d).top()));
        for device in gear {
            add(device, format!("{} U{}", rack.name, Slot::of(device).ru).into());
        }
    }
    let mut outside: Vec<&Device> =
        document.devices.iter().filter(|d| !fleet.is_mounted(d) && may_have_ports(d)).collect();
    outside.sort_by(|a, b| a.name.cmp(&b.name));
    for device in outside {
        add(device, "Not in a rack".into());
    }
    out
}
