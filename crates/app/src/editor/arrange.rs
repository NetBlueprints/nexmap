//! Edits that act on whatever is selected.

use std::{
    collections::{HashMap, HashSet},
    sync::{Mutex, PoisonError},
};

use gpui_kit::{ClipboardItem, Context};
use nexmap_engine::{ip::Cidr, topology::is_addressable};
use nexmap_model::{CanvasObject, Device, Document, Id, Layer, Link, Point, Rect, Routing};
use nexmap_plan::{
    address,
    clone::Clipboard,
    layout, nextext, resilience,
    wiring::{self, WiringError},
};

use super::{
    review::{Ask, route_round},
    scene::covers,
    session::{Event, Outcome, Session},
};

/// What was copied last, with the text put on the system's clipboard. Shared by
/// every open design, so that parts can be carried from one to another.
static COPIED: Mutex<Option<(String, Clipboard)>> = Mutex::new(None);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Centre,
    Right,
    Top,
    Middle,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Across,
    Down,
}

/// Changes to boxes, by what they belong to.
fn move_all(document: &mut Document, places: &[(Id, Point)]) {
    for (id, to) in places {
        if document.devices.update(id.as_str(), |d| (d.x, d.y) = (to.x, to.y)).is_none() {
            document.objects.update(id.as_str(), |o| (o.x, o.y) = (to.x, to.y));
        }
    }
}

/// Reads devices and links that another window of NexMap copied.
fn from_text(text: &str) -> Option<Clipboard> {
    let text = text.replace("\r\n", "\n");
    // Only what `copy` writes begins like this. Prose could be a line of NexText by chance.
    if !text.starts_with("# Devices\n") {
        return None;
    }
    let mut document = Document::new("");
    nextext::apply(&mut document, &nextext::parse(&text))?;
    let all = document.devices.ids().cloned().collect();
    Some(Clipboard::copy(&document, &all)).filter(|copied| !copied.is_empty())
}

impl Session {
    /// The selected devices, notes and zones that may move, with their boxes.
    fn movable_boxes(&self) -> Vec<(Id, Rect)> {
        let document = self.document();
        let mut boxes: Vec<(Id, Rect)> = self
            .selection()
            .iter()
            .filter(|id| self.can_move(id))
            .filter_map(|id| {
                let device = document.devices.get(id.as_str()).map(Device::bounds);
                let object = || document.objects.get(id.as_str()).map(CanvasObject::bounds);
                Some((id.clone(), device.or_else(object)?))
            })
            .collect();
        boxes.sort_by(|a, b| a.0.cmp(&b.0));
        boxes
    }

    pub fn selected_devices(&self) -> impl Iterator<Item = &Device> {
        self.selection().iter().filter_map(|id| self.document().devices.get(id.as_str()))
    }

    pub fn selected_links(&self) -> impl Iterator<Item = &Link> {
        self.selection().iter().filter_map(|id| self.document().links.get(id.as_str()))
    }

    pub fn align(&mut self, edge: Edge, cx: &mut Context<Self>) -> bool {
        let boxes = self.movable_boxes();
        if boxes.len() < 2 {
            self.remark("Select two or more things that are not locked to line them up.", cx);
            return false;
        }
        let Some(all) = boxes.iter().map(|(_, b)| *b).reduce(|a, b| a.union(&b)) else { return false };
        let places: Vec<(Id, Point)> = boxes
            .into_iter()
            .map(|(id, b)| {
                let (x, y) = match edge {
                    Edge::Left => (all.x, b.y),
                    Edge::Centre => (all.center().x - b.width / 2., b.y),
                    Edge::Right => (all.x + all.width - b.width, b.y),
                    Edge::Top => (b.x, all.y),
                    Edge::Middle => (b.x, all.center().y - b.height / 2.),
                    Edge::Bottom => (b.x, all.y + all.height - b.height),
                };
                (id, Point { x, y })
            })
            .collect();
        self.edit_or_say("Align", "They are lined up already.", cx, |document| move_all(document, &places))
    }

    /// Evens out the gaps between three or more things. The outer two stay.
    pub fn distribute(&mut self, direction: Direction, cx: &mut Context<Self>) -> bool {
        let mut boxes = self.movable_boxes();
        if boxes.len() < 3 {
            self.remark("Select three or more things that are not locked to space them out.", cx);
            return false;
        }
        let low = |b: &Rect| if direction == Direction::Across { b.x } else { b.y };
        let long = |b: &Rect| if direction == Direction::Across { b.width } else { b.height };
        boxes.sort_by(|a, b| low(&a.1).total_cmp(&low(&b.1)));
        let start = low(&boxes[0].1);
        let end = boxes.iter().map(|(_, b)| low(b) + long(b)).fold(f64::NEG_INFINITY, f64::max);
        let taken: f64 = boxes.iter().map(|(_, b)| long(b)).sum();
        let gap = (end - start - taken) / (boxes.len() - 1) as f64;
        let mut at = start;
        let places: Vec<(Id, Point)> = boxes
            .into_iter()
            .map(|(id, b)| {
                let place = match direction {
                    Direction::Across => Point { x: at, y: b.y },
                    Direction::Down => Point { x: b.x, y: at },
                };
                at += long(&b) + gap;
                (id, place)
            })
            .collect();
        self.edit_or_say("Distribute", "They are evenly spaced already.", cx, |document| {
            move_all(document, &places)
        })
    }

    pub fn tidy(&mut self, cx: &mut Context<Self>) -> bool {
        let selection = self.to_tidy();
        let changed = self.put_in_order("Tidy up", "lined up", &selection, cx, |document| {
            layout::tidy_up(document, &selection, covers);
        });
        // It keeps the places somebody chose, so a tangle stays one. What helps has another name.
        if selection.len() < 2
            && let Some(times) = layout::tangled(self.document())
        {
            self.remark(
                format!("Links still cross {times} times. Arrange in rows lays the drawing out afresh."),
                cx,
            );
        }
        changed
    }

    /// Moves devices, takes the links that then run through one round it, and says what is
    /// still in the way. `chosen` are the devices it is about, or none for all of them.
    fn put_in_order(
        &mut self,
        label: &str,
        already: &str,
        chosen: &HashSet<Id>,
        cx: &mut Context<Self>,
        order: impl FnOnce(&mut Document),
    ) -> bool {
        let mut stuck = 0;
        let outcome = self.attempt(label, cx, |document| {
            order(document);
            let links: Vec<Id> = match chosen.len() {
                0 | 1 => Vec::new(),
                _ => {
                    let own = |l: &&Link| chosen.contains(&l.source_id) || chosen.contains(&l.target_id);
                    document.links.iter().filter(own).map(|l| l.id.clone()).collect()
                }
            };
            if chosen.len() < 2 || !links.is_empty() {
                stuck = route_round(document, &links).1;
            }
        });
        let still = match stuck {
            0 => None,
            1 => Some("1 link still runs behind a device. Move them apart.".to_owned()),
            n => Some(format!("{n} links still run behind a device. Move them apart.")),
        };
        match (outcome, still) {
            (Outcome::Same, None) => self.remark(format!("It is {already} already."), cx),
            (Outcome::Same, Some(still)) => self.remark(format!("It is {already} already. {still}"), cx),
            (Outcome::Changed, Some(still)) => self.remark(still, cx),
            _ => {}
        }
        outcome == Outcome::Changed
    }

    /// Lays the design out afresh: the way in on top and a row for each hop.
    pub fn lay_out(&mut self, cx: &mut Context<Self>) -> bool {
        let chosen = self.to_tidy();
        self.put_in_order("Arrange in rows", "in rows", &chosen, cx, |document| {
            layout::auto_layout(document, (chosen.len() > 1).then_some(&chosen));
        })
    }

    fn update_selected(
        &mut self,
        label: &str,
        cx: &mut Context<Self>,
        device: impl Fn(&mut Device),
        object: impl Fn(&mut CanvasObject),
    ) -> bool {
        let ids: Vec<Id> = self.selection().iter().cloned().collect();
        self.edit(label, cx, |document| {
            for id in &ids {
                document.devices.update(id.as_str(), &device);
                document.objects.update(id.as_str(), &object);
            }
        })
    }

    pub fn group(&mut self, cx: &mut Context<Self>) -> bool {
        let document = self.document();
        let boxes = self.selection().iter().filter(|id| !document.links.contains(id.as_str())).count();
        if boxes < 2 {
            self.remark("Select two or more devices, notes or zones to group them.", cx);
            return false;
        }
        let group = Id::new();
        self.update_selected(
            "Group",
            cx,
            |d| d.group_id = Some(group.clone()),
            |o| o.group_id = Some(group.clone()),
        )
    }

    pub fn ungroup(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.is_grouped() {
            self.remark("Nothing that is selected is in a group.", cx);
            return false;
        }
        self.update_selected("Ungroup", cx, |d| d.group_id = None, |o| o.group_id = None)
    }

    pub fn is_grouped(&self) -> bool {
        let document = self.document();
        self.selection().iter().any(|id| {
            document.devices.get(id.as_str()).is_some_and(|d| d.group_id.is_some())
                || document.objects.get(id.as_str()).is_some_and(|o| o.group_id.is_some())
        })
    }

    /// Whether everything selected that can be locked is.
    pub fn is_locked(&self) -> bool {
        let document = self.document();
        let mut states = self.selection().iter().filter_map(|id| {
            let device = document.devices.get(id.as_str()).map(|d| d.locked);
            device.or_else(|| document.objects.get(id.as_str()).map(|o| o.locked))
        });
        let first = states.next().flatten().unwrap_or(false);
        first && states.all(|locked| locked == Some(true))
    }

    pub fn toggle_lock(&mut self, cx: &mut Context<Self>) -> bool {
        let locked = if self.is_locked() { None } else { Some(true) };
        let label = if locked.is_some() { "Lock" } else { "Unlock" };
        self.update_selected(label, cx, |d| d.locked = locked, |o| o.locked = locked)
    }

    /// Brings the selection in front of everything, or sends it behind.
    pub fn restack(&mut self, front: bool, cx: &mut Context<Self>) -> bool {
        let document = self.document();
        let others = document
            .devices
            .iter()
            .map(|d| (&d.id, d.z))
            .chain(document.objects.iter().map(|o| (&o.id, o.z)))
            .filter(|(id, _)| !self.selection().contains(*id))
            .map(|(_, z)| z.unwrap_or(0.));
        let z = if front { others.fold(0., f64::max) + 1. } else { others.fold(0., f64::min) - 1. };
        let label = if front { "Bring to front" } else { "Send to back" };
        self.update_selected(label, cx, |d| d.z = Some(z), |o| o.z = Some(z))
    }

    /// Gives links one way to run. With nothing chosen, every link gets it.
    pub fn route_links(&mut self, only: &[Id], routing: Routing, cx: &mut Context<Self>) -> bool {
        let ids: Vec<Id> =
            if only.is_empty() { self.document().links.ids().cloned().collect() } else { only.to_vec() };
        self.edit("Link routing", cx, |document| {
            for id in &ids {
                document.links.update(id.as_str(), |l| {
                    l.routing = Some(routing.clone());
                    // Bends made by hand would hide the change.
                    l.waypoints = None;
                });
            }
        })
    }

    pub fn copy(&self, cx: &mut Context<Self>) -> bool {
        let copied = Clipboard::copy(self.document(), self.selection());
        if copied.is_empty() {
            return false;
        }
        // Other programs get the same thing as text that NexMap can read back.
        let mut part = Document::new("");
        part.devices.extend(copied.devices.iter().cloned());
        part.links.extend(copied.links.iter().cloned());
        let text = nextext::serialise(&part);
        *COPIED.lock().unwrap_or_else(PoisonError::into_inner) = Some((text.clone(), copied));
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        true
    }

    /// Pastes with its middle at `at`, or a little beside the original, or as near to that
    /// as it covers nothing. `view` is what is in sight, which it stays in if it can.
    /// Returns false when the clipboard holds nothing from a design.
    pub fn paste(&mut self, at: Option<Point>, view: Option<Rect>, cx: &mut Context<Self>) -> bool {
        let text = crate::clipboard::read(cx).and_then(|item| item.text());
        let held = COPIED.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let (copied, whole) = match held.filter(|(ours, _)| text.as_ref() == Some(ours)) {
            Some((_, copied)) => (copied, true),
            // Another window of NexMap is a program of its own. What it copied comes as text.
            None => match text.as_deref().and_then(from_text) {
                Some(copied) => (copied, false),
                None => return false,
            },
        };
        let offset = match (at, copied.bounds()) {
            (Some(at), Some(area)) => {
                let c = area.center();
                Point { x: at.x - c.x, y: at.y - c.y }
            }
            _ => Point { x: 40., y: 40. },
        };
        let offset = self.room_for(&copied, offset, view);
        let done = self.add_copies("Paste", copied, offset, cx);
        if done && !whole {
            let text = "Pasted from another window. Ports, notes and zones are not copied between windows.";
            self.remark(text, cx);
        }
        done
    }

    pub fn duplicate(&mut self, view: Option<Rect>, cx: &mut Context<Self>) -> bool {
        let copied = Clipboard::copy(self.document(), self.selection());
        let offset = self.room_for(&copied, Point { x: 40., y: 40. }, view);
        self.add_copies("Duplicate", copied, offset, cx)
    }

    fn add_copies(&mut self, label: &str, copied: Clipboard, offset: Point, cx: &mut Context<Self>) -> bool {
        let mut added = Vec::new();
        // What is put into the one place that is shown is in that place.
        let home = self.home();
        let done = self.edit(label, cx, |document| {
            added = copied.paste(document, offset).ids;
            if let Some(home) = &home {
                for id in &added {
                    document.devices.update(id.as_str(), |d| d.location_id = Some(home.clone()));
                }
            }
        });
        if done {
            self.set_selection(added.into_iter().collect(), cx);
        }
        done
    }

    /// Adds a backup beside one device, joined to the same neighbours.
    pub fn add_twin(&mut self, device: &Id, cx: &mut Context<Self>) -> bool {
        let Some(plan) = resilience::plan_twin(self.document(), device) else {
            self.remark("It is not connected to anything, so a second one would back nothing up.", cx);
            return false;
        };
        let mut added = Vec::new();
        let done = self.edit("Add a backup", cx, |document| added = resilience::add_twins(document, &[plan]));
        if done {
            self.reveal(added, cx);
        }
        done
    }

    fn chosen_devices(&self) -> HashSet<Id> {
        self.selected_devices().map(|d| d.id.clone()).collect()
    }

    /// Gives every device in the selection, or in the design, an address, and says
    /// how that went.
    pub fn assign_addresses(&mut self, cx: &mut Context<Self>) -> bool {
        let chosen = self.chosen_devices();
        let plan = address::plan_addresses(self.document(), (!chosen.is_empty()).then_some(&chosen));
        let outcome = self.attempt("Assign addresses", cx, |document| plan.apply(document));
        if outcome == Outcome::Refused {
            return false;
        }
        let some = !chosen.is_empty();
        let without = {
            let document = self.document();
            let addressable = |d: &&Device| !some || chosen.contains(&d.id);
            document.devices.iter().filter(addressable).any(|d| is_addressable(&d.device_type))
        };
        let text = match (plan.assignments.len(), plan.unassigned.len()) {
            (0, 0) if !without && some => "Nothing that is selected can have an address.".to_owned(),
            (0, 0) if !without => "There is no device here that can have an address.".to_owned(),
            (0, 0) if some => "Every selected device that can have an address has one.".to_owned(),
            (0, 0) => "Every device that can have an address has one.".to_owned(),
            (given, 0) => given_addresses(given),
            (given, left) => {
                let why = match self.document().subnets.iter().any(|s| Cidr::parse(&s.cidr).is_some()) {
                    true => "The subnets they could be in are full. Add one in the IP plan.",
                    false => "No subnet in the IP plan can be read. Correct one there first.",
                };
                let left = match left {
                    1 => "One device has no address.".to_owned(),
                    n => format!("{n} devices have no address."),
                };
                if given == 0 {
                    format!("{left} {why}")
                } else {
                    format!("{} {left} {why}", given_addresses(given))
                }
            }
        };
        let done = outcome == Outcome::Changed;
        if done {
            self.notice(text, cx)
        } else {
            self.remark(text, cx)
        }
        done
    }

    /// Puts the selected devices that have no address in a new subnet of their own.
    pub fn segment(&mut self, cx: &mut Context<Self>) -> bool {
        let chosen = self.chosen_devices();
        if chosen.is_empty() {
            self.remark("Select the devices to put in a subnet of their own.", cx);
            return false;
        }
        let document = self.document();
        let Some(plan) = address::plan_segment(document, &chosen) else {
            let text =
                "Every selected device that can have an address has one. Clear those it should not keep.";
            self.remark(text, cx);
            return false;
        };
        let Some(range) = plan.new_subnet.as_ref().map(|s| s.cidr.to_string()) else { return false };
        let taken: HashSet<&str> = document.subnets.iter().filter_map(|s| s.name.as_deref()).collect();
        let name = std::iter::once("Segment".to_owned())
            .chain((2..).map(|n| format!("Segment {n}")))
            .find(|name| !taken.contains(name.as_str()));
        let done = self.edit("Segment into a subnet", cx, |document| {
            plan.apply(document);
            let new = document.subnets.iter().rfind(|s| s.cidr == range).map(|s| s.id.clone());
            if let Some(id) = new {
                document.subnets.update(id.as_str(), |s| s.name = name.clone());
            }
        });
        if done {
            let left = match plan.unassigned.len() {
                0 => String::new(),
                n => format!(" It has no room for {n} more."),
            };
            let given = given_addresses(plan.assignments.len());
            self.notice(format!("{given} They are in {range}, a new subnet.{left}"), cx);
        }
        done
    }

    /// Gives an address to every port without one, on the selected devices or on all.
    pub fn address_ports(&mut self, cx: &mut Context<Self>) -> bool {
        let chosen = self.chosen_devices();
        let plan = address::plan_port_addresses(self.document(), (!chosen.is_empty()).then_some(&chosen));
        match (plan.assignments.len(), plan.unassigned.len()) {
            (0, 0) => {
                let text = "No port needs an address. A port gets one from the subnet its device is in, so give the device an address first.";
                self.remark(text, cx);
                false
            }
            (0, _) => {
                self.remark(
                    "The subnets those devices are in are full, so no port was given an address.",
                    cx,
                );
                false
            }
            (given, full) => {
                let done = self.edit("Address ports", cx, |document| plan.apply(document));
                if done {
                    let ports =
                        if given == 1 { "One port was".into() } else { format!("{given} ports were") };
                    let left = match full {
                        0 => "",
                        _ => " The rest are in a subnet that is full.",
                    };
                    self.notice(format!("{ports} given an address.{left}"), cx);
                }
                done
            }
        }
    }

    /// Joins the selected devices with new links: all into one network, or each to
    /// the one hub among them.
    fn wire(
        &mut self,
        label: &str,
        plan: impl FnOnce(&Document, &HashSet<Id>) -> Result<Vec<(Id, Id)>, WiringError>,
        cx: &mut Context<Self>,
    ) -> bool {
        let links = match plan(self.document(), &self.chosen_devices()) {
            Ok(links) => links,
            Err(why) => {
                self.remark(why.to_string(), cx);
                return false;
            }
        };
        let Some(pattern) = self.link_pattern(cx) else { return false };
        let done = self.edit(label, cx, |document| wiring::add_links(document, &links, &pattern));
        if done {
            let count = links.len();
            let text =
                if count == 1 { "One link was added.".into() } else { format!("{count} links were added.") };
            self.notice(text, cx);
        }
        done
    }

    /// Asks for links to be taken round the devices they run through: those selected,
    /// those between selected devices, or with nothing selected every one.
    pub fn route_around(&mut self, cx: &mut Context<Self>) {
        let mut links: Vec<Id> = self.selected_links().map(|l| l.id.clone()).collect();
        if links.is_empty() {
            links = self.links_between_selected();
        }
        if links.is_empty() && !self.selection().is_empty() {
            let touching = |l: &&Link| {
                self.selection().contains(&l.source_id) || self.selection().contains(&l.target_id)
            };
            links = self.document().links.iter().filter(touching).map(|l| l.id.clone()).collect();
            if links.is_empty() {
                return self.remark("Nothing that is selected has a link.", cx);
            }
        }
        cx.emit(Event::Propose(Ask::Route(links)));
    }

    pub fn weave(&mut self, cx: &mut Context<Self>) -> bool {
        self.wire("Join into one network", wiring::plan_fabric, cx)
    }

    pub fn join_to_hub(&mut self, cx: &mut Context<Self>) -> bool {
        self.wire("Join to the hub", wiring::plan_star, cx)
    }

    /// Connects the design's one way out, or the selected one, to the internet.
    pub fn connect_to_internet(&mut self, cx: &mut Context<Self>) -> bool {
        let chosen = self.chosen_devices();
        let plan = match wiring::plan_uplink(self.document(), (!chosen.is_empty()).then_some(&chosen)) {
            Ok(plan) => plan,
            Err(why) => {
                self.remark(why.to_string(), cx);
                return false;
            }
        };
        let Some(pattern) = self.link_pattern(cx) else { return false };
        let mut internet = None;
        let done = self.edit("Connect to the internet", cx, |document| {
            internet = wiring::add_uplink(document, &plan, &pattern);
        });
        if let Some(id) = internet.filter(|_| done) {
            self.reveal(vec![id, plan.edge], cx);
        }
        done
    }

    /// Fills in the VLANs, speed or routing of every link between selected devices.
    pub fn links_between_selected(&self) -> Vec<Id> {
        let chosen = self.selection();
        self.document()
            .links
            .iter()
            .filter(|l| chosen.contains(&l.source_id) && chosen.contains(&l.target_id))
            .map(|l| l.id.clone())
            .collect()
    }

    pub fn add_layer(&mut self, cx: &mut Context<Self>) {
        let layers = &self.document().layers;
        let taken: HashSet<&str> = layers.iter().map(|l| l.name.as_str()).collect();
        let name = (layers.len() + 1..)
            .map(|n| format!("Layer {n}"))
            .find(|name| !taken.contains(name.as_str()))
            .unwrap_or_default();
        let order = layers.iter().map(|l| l.order).fold(0., f64::max) + 1.;
        self.edit("Add layer", cx, |document| {
            document.layers.insert(Layer::new(name, order));
        });
    }

    /// Removes a layer and moves what is on it to the first one left.
    pub fn remove_layer(&mut self, id: &Id, cx: &mut Context<Self>) -> bool {
        let Some(home) = self.document().layers.ids().find(|l| *l != id).cloned() else { return false };
        self.edit("Remove layer", cx, |document| {
            document.layers.remove(id.as_str());
            document.rehome(id, &home);
        })
    }

    /// Moves a layer up or down the list, which is also the order they are drawn in.
    pub fn move_layer(&mut self, id: &Id, by: isize, cx: &mut Context<Self>) -> bool {
        let mut layers: Vec<Layer> = self.document().layers.iter().cloned().collect();
        layers.sort_by(|a, b| a.order.total_cmp(&b.order));
        let Some(from) = layers.iter().position(|l| l.id == *id) else { return false };
        let to = from.saturating_add_signed(by).min(layers.len() - 1);
        let moved = layers.remove(from);
        layers.insert(to, moved);
        let orders: HashMap<Id, f64> =
            layers.into_iter().enumerate().map(|(i, l)| (l.id, i as f64)).collect();
        self.edit("Move layer", cx, |document| {
            for (id, order) in &orders {
                document.layers.update(id.as_str(), |l| l.order = *order);
            }
        })
    }

    pub fn move_to_layer(&mut self, layer: &Id, cx: &mut Context<Self>) -> bool {
        let layer = layer.clone();
        let links: Vec<Id> = self.selected_links().map(|l| l.id.clone()).collect();
        let boxes: Vec<Id> = self.selection().iter().cloned().collect();
        self.edit("Move to layer", cx, |document| {
            for id in &boxes {
                document.devices.update(id.as_str(), |d| d.layer_id = layer.clone());
                document.objects.update(id.as_str(), |o| o.layer_id = layer.clone());
            }
            for id in &links {
                document.links.update(id.as_str(), |l| l.layer_id = layer.clone());
            }
        })
    }
}

fn given_addresses(count: usize) -> String {
    match count {
        1 => "One device was given an address.".to_owned(),
        n => format!("{n} devices were given addresses."),
    }
}

trait Rehome {
    fn rehome(&mut self, from: &Id, to: &Id);
}

impl Rehome for Document {
    fn rehome(&mut self, from: &Id, to: &Id) {
        let on = |layer: &Id| layer == from;
        let devices: Vec<Id> =
            self.devices.iter().filter(|d| on(&d.layer_id)).map(|d| d.id.clone()).collect();
        let links: Vec<Id> = self.links.iter().filter(|l| on(&l.layer_id)).map(|l| l.id.clone()).collect();
        let objects: Vec<Id> =
            self.objects.iter().filter(|o| on(&o.layer_id)).map(|o| o.id.clone()).collect();
        for id in devices {
            self.devices.update(id.as_str(), |d| d.layer_id = to.clone());
        }
        for id in links {
            self.links.update(id.as_str(), |l| l.layer_id = to.clone());
        }
        for id in objects {
            self.objects.update(id.as_str(), |o| o.layer_id = to.clone());
        }
    }
}
