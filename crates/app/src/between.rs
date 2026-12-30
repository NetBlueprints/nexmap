//! From one side of a design to another, at the same thing, and back again.

use std::collections::HashSet;

use gpui_kit::{prelude::*, *};
use nexmap_ground::{find::Target, placing};
use nexmap_model::{Document, Id, SpotThing};
use nexmap_running::plan::Key;

use crate::{
    ground::Stand,
    notes,
    running::{Face, RunningView},
    settings,
    shell::{Shell, Side},
};

/// A side that somebody was led away from, with what was chosen there.
#[derive(Clone, Debug, PartialEq)]
pub struct Left {
    pub side: Side,
    chosen: HashSet<Id>,
    /// The floors have rooms and racks to choose too, and a part that is looked at.
    floors: Option<Stand>,
}

/// Steps back that are kept.
const STEPS: usize = 12;

/// Whether a design is to speak of the floors: somebody wants them, or it has some.
pub(crate) fn has_floors(document: &Document, cx: &App) -> bool {
    !document.floor_plans.is_empty() || settings::with(cx, |s| s.floors)
}

/// A side as one says it in a sentence.
pub(crate) fn called(side: Side) -> &'static str {
    match side {
        Side::Diagram => "the diagram",
        Side::Racks => "the racks",
        Side::Services => crate::running::name(),
        Side::Floors => crate::ground::name(),
    }
}

/// "Show in Whereabouts".
pub(crate) fn show_words() -> String {
    format!("Show in {}", crate::ground::name())
}

/// What stands on a floor for something of Lifelines: the machine that a service is on, and where
/// somebody works.
fn place_of(key: &Key, running: &RunningView, document: &Document, cx: &App) -> Option<Target> {
    let device = |id: &Id| Target::Thing(SpotThing::device(id.clone()));
    match key {
        Key::Device(id) => Some(device(id)),
        Key::Person(id) => {
            let person = document.people.get(id.as_str())?;
            let own = person.devices.iter().find(|id| document.devices.contains(id.as_str()));
            let room = person.location_id.as_ref().filter(|id| document.locations.contains(id.as_str()));
            let room = room.map(|id| Target::Room(id.clone()));
            Some(own.map(device).or(room).unwrap_or_else(|| Target::Person(id.clone())))
        }
        Key::Service(_) => {
            let design = running.plan().read(cx).design();
            match &design.get(design.machine(design.at(key)?))?.key {
                Key::Device(id) => Some(device(id)),
                _ => None,
            }
        }
        _ => None,
    }
}

impl Shell {
    /// Goes somewhere for somebody who followed a link, and remembers where they were.
    pub(crate) fn led(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        go: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>),
    ) {
        let Some(design) = self.design_mut() else { return go(self, window, cx) };
        let (session, mut came) = (design.session.clone(), std::mem::take(&mut design.came));
        let floors = design.floors.as_ref().filter(|_| design.showing == Side::Floors);
        let floors = floors.map(|floors| floors.read(cx).stand());
        let here = Left { side: design.showing, chosen: session.read(cx).selection().clone(), floors };
        go(self, window, cx);
        let Some(design) = self.design_mut().filter(|d| d.session == session) else { return };
        if design.showing != here.side {
            came.push(here);
            came.drain(..came.len().saturating_sub(STEPS));
        }
        design.came = came;
        cx.notify();
    }

    /// The side that a link led away from.
    pub fn came_from(&self) -> Option<Side> {
        self.design()?.came.last().map(|left| left.side)
    }

    /// Goes back to where a link was followed. Each side still shows what it did.
    pub fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_behind(window, cx) {
            return;
        }
        let Some(design) = self.design_mut() else { return };
        let Some(left) = design.came.pop() else { return };
        let (session, came) = (design.session.clone(), std::mem::take(&mut design.came));
        self.turn_to(left.side, window, cx);
        // What is chosen is the same for all sides, and may be gone by now.
        if matches!(left.side, Side::Diagram | Side::Racks) {
            session.update(cx, |session, cx| {
                let there = |id: &Id| crate::shell::holds(session.document(), id);
                let chosen = left.chosen.into_iter().filter(there).collect();
                session.choose_only(chosen, cx);
            });
        }
        if let Some((floors, stand)) = self.floors().zip(left.floors) {
            floors.update(cx, |floors, cx| floors.stand_again(stand, cx));
        }
        if let Some(design) = self.design_mut() {
            design.came = came;
        }
        cx.notify();
    }

    /// What is chosen on the side that is showing, as something that stands on a floor.
    fn chosen_here(&self, cx: &App) -> Option<Target> {
        let design = self.design()?;
        let session = design.session.read(cx);
        let document = session.document();
        let one = || {
            let mut devices = session.selection().iter().filter(|id| document.devices.contains(id.as_str()));
            let first = devices.next()?;
            devices.next().is_none().then(|| Target::Thing(SpotThing::device(first.clone())))
        };
        match design.showing {
            Side::Diagram => one(),
            Side::Racks => one().or_else(|| design.racks.as_ref()?.read(cx).stands()),
            Side::Floors => design.floors.as_ref()?.read(cx).chosen_target(),
            Side::Services => {
                let running = design.running.as_ref()?.read(cx);
                match running.face() {
                    Face::Rooms => running.rooms()?.read(cx).stands(),
                    Face::Sheet => place_of(running.sheet()?.read(cx).picked()?, running, document, cx),
                    Face::Plan => place_of(running.plan().read(cx).picked().last()?, running, document, cx),
                }
            }
        }
    }

    /// Shows where something stands: that, or else what is chosen.
    pub fn show_on_floor(&mut self, target: Option<Target>, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_behind(window, cx) || self.design().is_none() {
            return;
        }
        if !self.has_floors(cx).1 {
            let words = format!(
                "{} is off in the settings. Turn it on there to say where everything stands.",
                crate::ground::name()
            );
            return notes::tell(component::notification::Notification::info(words), window, cx);
        }
        let Some(target) = target.or_else(|| self.chosen_here(cx)) else {
            let words = "Choose one device, a rack or a room first.";
            return notes::tell(component::notification::Notification::info(words), window, cx);
        };
        self.led(window, cx, |this, window, cx| {
            this.turn_to(Side::Floors, window, cx);
            if let Some(floors) = this.floors() {
                floors.update(cx, |floors, cx| floors.reveal(&target, window, cx));
            }
        });
    }

    /// Shows a room of a floor on another side.
    pub(crate) fn show_room(&mut self, room: Id, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        self.led(window, cx, |this, window, cx| {
            this.turn_to(side, window, cx);
            let Some(design) = this.design() else { return };
            match side {
                Side::Racks => {
                    if let Some(racks) = design.racks.clone() {
                        racks.update(cx, |racks, cx| racks.go_to_room(Some(room), cx));
                    }
                }
                Side::Services => {
                    let document = design.session.read(cx).document();
                    let key = placing::devices_in(document, &room).into_iter().map(Key::Device).next();
                    if let Some(running) = this.running() {
                        running.update(cx, |running, cx| running.go(Face::Rooms, key, window, cx));
                    }
                }
                _ => {}
            }
        });
    }

    /// Shows a machine in Lifelines, with what runs on it.
    pub(crate) fn show_running(&mut self, device: Id, window: &mut Window, cx: &mut Context<Self>) {
        self.led(window, cx, |this, window, cx| {
            this.turn_to(Side::Services, window, cx);
            if let Some(running) = this.running() {
                running.update(cx, |running, cx| running.reveal(&Key::Device(device), cx));
            }
        });
    }
}
