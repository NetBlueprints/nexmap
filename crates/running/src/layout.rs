//! Sets a design out as a house: rooms from its places and racks, and in each the gear that
//! is there, with furniture and people that suit the kind of room, and cables where they run.
//!
//! What the design does not say is filled in quietly: gear without a place stands in a room
//! for machines or in one for people. What there is too much of is counted, not drawn.

use std::collections::HashMap;

use nexmap_art::{
    Detail, Look, Pt,
    solid::{V3, project},
    solid_model,
};
use nexmap_model::{Device, DeviceType, Document, Id, PortRef, Rack};
use nexmap_plan::colour::location_chain;
use nexmap_rack::{mounting::on_wall, solid::Room};

use crate::{
    net::{Kind, Net},
    people::{Doing, Facing, Figure, Hair},
    plan::{Design, Is, Key},
    props,
    rack::Stand,
    scene::{Cable, Plan, Run, STEP, Setting, Stack, WALL, look_of},
    services::look_of_kind,
};

/// Rooms of one look at the design.
const ROOMS: usize = 4;
/// How deep every room is.
const DEPTH: f32 = 290.;
/// How wide the corridor is between two rows of rooms, and how long one row may be.
const HALL: f32 = 92.;
const STRIP: f32 = 1300.;
/// The widest a room gets. What does not fit is counted.
const WIDE: f32 = 430.;
/// Racks in one room, and shelves over what is in them.
const RACKS: usize = 3;
const SHELVES: usize = 6;
/// Things on one shelf. More are put together by their kind.
const THINGS: usize = 20;
/// Cords and cables drawn. More would be a tangle.
const CORDS: usize = 9;
const CABLES: usize = 14;

/// What a room is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Living,
    Desks,
    Reception,
    Machines,
    /// Nothing says what it is for.
    Plain,
}

/// One room of the design.
#[derive(Clone, Debug, PartialEq)]
struct Part {
    name: String,
    sort: Sort,
    /// Things that stand here, outside of racks.
    loose: Vec<usize>,
    racks: Vec<Id>,
    /// People that are to be here.
    people: Vec<usize>,
}

/// The rooms that are shown together.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub name: String,
    parts: Vec<Part>,
    /// Things under the sky.
    outside: Vec<usize>,
    homely: bool,
}

impl Block {
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    /// What the rooms are called.
    pub fn rooms(&self) -> impl Iterator<Item = &str> {
        self.parts.iter().map(|p| p.name.as_str())
    }

    /// Whether a device is here.
    pub fn holds(&self, design: &Design, thing: usize) -> bool {
        let rack = device_of(design, thing).and_then(|d| d.rack_id.as_ref());
        self.outside.contains(&thing)
            || self
                .parts
                .iter()
                .any(|p| p.loose.contains(&thing) || rack.is_some_and(|r| p.racks.contains(r)))
    }
}

fn device_of(design: &Design, thing: usize) -> Option<&Device> {
    let id = design.things.get(thing)?.key.device()?;
    design.document.as_ref()?.devices.get(id.as_str())
}

/// Where a kind of device is put.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    Wall,
    /// Somebody works at it.
    Desk,
    /// Small, on a table.
    Table,
    Floor,
    Strip,
}

fn spot_of(device: &Device) -> Spot {
    use DeviceType::*;
    if nexmap_rack::gear::is_pdu(device) {
        return Spot::Strip;
    }
    match device.device_type {
        AccessPoint | Camera | DoorController | Intercom | DigitalSign | Thermostat | Ont | Doorbell
        | Sensor | Meter | EvCharger | Projector | Light | WirelessController | PoeInjector => Spot::Wall,
        EndUser | Laptop | PointOfSale | KvmSwitch => Spot::Desk,
        IpPhone | Mobile | SmartSpeaker | Router | Switch | Firewall | Modem | MediaPlayer | SetTopBox
        | GameConsole | Wearable | Nas | Speaker | ConferenceUnit | MediaConverter | IotGateway | Iot
        | VideoRecorder | CellularRouter | SdwanEdge | VpnGateway | TimeServer | PhoneSystem => Spot::Table,
        _ => Spot::Floor,
    }
}

/// How wide a device is drawn, in centimetres. A little larger than life, or nobody would
/// see the small ones.
fn wide_of(device: &Device) -> f32 {
    use DeviceType::*;
    match device.device_type {
        Tv => 132.,
        DigitalSign | Projector => 92.,
        EndUser | PointOfSale => 70.,
        Laptop | Printer | ConferenceUnit => 44.,
        Switch | Router | Firewall | Nas | VideoRecorder | KvmSwitch => 42.,
        Machine | Appliance | Storage => 60.,
        Ups | Server => 36.,
        AccessPoint | Ont | Camera | Intercom | Thermostat | Doorbell | Sensor | Meter | Light => 24.,
        DoorController | Mobile | IpPhone | Wearable | SmartSpeaker => 21.,
        EvCharger => 30.,
        _ => 36.,
    }
}

fn is_network(device: &Device) -> bool {
    use DeviceType::*;
    !nexmap_rack::gear::is_pdu(device)
        && matches!(
            device.device_type,
            Router
                | Switch
                | Firewall
                | Server
                | Nas
                | Storage
                | Ups
                | Ont
                | Modem
                | WirelessController
                | Olt
                | Dslam
        )
}

fn says(name: &str, words: &[&str]) -> bool {
    let name = name.to_lowercase();
    words.iter().any(|w| name.contains(w))
}

const OUTSIDE: [&str; 12] = [
    "garden", "yard", "street", "terrace", "balcony", "outside", "outdoor", "car park", "parking", "roof",
    "gate", "patio",
];

fn sort_of(name: &str, devices: &[&Device], racks: usize) -> Sort {
    use DeviceType::*;
    if says(name, &["reception", "lobby", "foyer", "entrance", "front desk"]) {
        return Sort::Reception;
    }
    if racks > 0
        || says(name, &["server", "comms", "machine", "cupboard", "basement", "cellar", "technical", "rack"])
    {
        return Sort::Machines;
    }
    if says(name, &["living", "lounge", "family", "bedroom", "media"]) {
        return Sort::Living;
    }
    let count = |is: &dyn Fn(&Device) -> bool| devices.iter().filter(|d| is(d)).count();
    let gear = count(&|d| is_network(d));
    let desks = count(&|d| matches!(d.device_type, EndUser | Laptop | Printer | IpPhone | PointOfSale));
    let leisure =
        count(&|d| matches!(d.device_type, Tv | GameConsole | MediaPlayer | SetTopBox | SmartSpeaker));
    if says(name, &["office", "study", "desk", "meeting", "class", "work", "room for people"])
        && gear <= desks
    {
        return Sort::Desks;
    }
    if leisure > 0 && leisure >= desks && leisure >= gear {
        Sort::Living
    } else if gear > desks {
        Sort::Machines
    } else if desks > 0 {
        Sort::Desks
    } else {
        Sort::Plain
    }
}

/// Splits a design into looks of a few rooms each. There is always at least one, which may
/// be empty when there is nothing to put anywhere.
pub fn blocks(design: &Design) -> Vec<Block> {
    let Some(document) = &design.document else { return Vec::new() };
    let shown = |i: usize| {
        let thing = &design.things[i];
        matches!(thing.is, Is::Machine(_) | Is::Strip(_) | Is::Power(Some(_)))
            && device_of(design, i).is_some_and(|d| d.device_type != DeviceType::Cloud)
            && design.node(i).is_some()
    };
    let mut parts: Vec<(Option<Id>, Part)> = Vec::new();
    let mut outside: Vec<usize> = Vec::new();
    let homely = is_homely(design, document);
    for (place, name) in design.places.iter().enumerate() {
        let here: Vec<usize> =
            (0..design.things.len()).filter(|i| design.things[*i].place == place && shown(*i)).collect();
        if here.is_empty() {
            continue;
        }
        if says(name, &OUTSIDE) {
            outside.extend(here);
            continue;
        }
        let mut racks: Vec<Id> = Vec::new();
        let mut loose = Vec::new();
        for &i in &here {
            match device_of(design, i)
                .and_then(|d| d.rack_id.clone())
                .filter(|r| document.racks.get(r.as_str()).is_some())
            {
                Some(rack) if racks.contains(&rack) => {}
                Some(rack) => racks.push(rack),
                None => loose.push(i),
            }
        }
        racks.sort_by(|a, b| {
            let order = |id: &Id| document.racks.get(id.as_str()).and_then(|r| r.order).unwrap_or(f64::MAX);
            order(a).total_cmp(&order(b))
        });
        let above = above_of(document, design, &here, &racks);
        let devices = |of: &[usize]| of.iter().filter_map(|i| device_of(design, *i)).collect::<Vec<_>>();
        if !name.is_empty() && **name != *"Elsewhere" {
            let sort = sort_of(name, &devices(&loose), racks.len());
            parts.push((above, Part { name: name.to_string(), sort, loose, racks, people: Vec::new() }));
            continue;
        }
        // Nobody said where these are: the machines in one room, and the rest where people are.
        let (gear, rest): (Vec<usize>, Vec<usize>) =
            loose.into_iter().partition(|i| device_of(design, *i).is_some_and(is_network));
        if !rest.is_empty() {
            let sort = if homely { Sort::Living } else { Sort::Desks };
            let name = room_for_people(design, document, homely);
            parts.push((
                above.clone(),
                Part { name: name.into(), sort, loose: rest, racks: Vec::new(), people: Vec::new() },
            ));
        }
        if !gear.is_empty() || !racks.is_empty() {
            let name = match homely {
                true => "Cupboard",
                false if is_shop(design, document) => "Back room",
                false => "Machine room",
            };
            parts.push((
                above,
                Part { name: name.into(), sort: Sort::Machines, loose: gear, racks, people: Vec::new() },
            ));
        }
    }
    // Everybody needs a place to be.
    if !parts.is_empty()
        && !design.net.people.is_empty()
        && parts.iter().all(|(_, p)| p.sort == Sort::Machines)
    {
        let name = room_for_people(design, document, homely);
        let sort = if homely { Sort::Living } else { Sort::Desks };
        let above = parts[0].0.clone();
        parts.insert(
            0,
            (
                above,
                Part { name: name.into(), sort, loose: Vec::new(), racks: Vec::new(), people: Vec::new() },
            ),
        );
    }
    let mut out = gathered(document, parts, homely);
    if let Some(first) = out.first_mut() {
        first.outside = outside;
    }
    seat_everybody(design, &mut out);
    out
}

/// Whether a design is of a shop, a bar or the like: there is a till, or something is called so.
fn is_shop(design: &Design, document: &Document) -> bool {
    const WORDS: &[&str] = &["shop", "till", "counter", "bakery", "restaurant", "salon", "checkout"];
    let word = |t: &str| t.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| WORDS.contains(&w));
    document.devices.iter().any(|d| d.device_type == DeviceType::PointOfSale || word(&d.name))
        || word(&document.project.name)
        || design.places.iter().any(|p| word(p))
}

/// Where people are when nobody has said where anything is.
fn room_for_people(design: &Design, document: &Document, homely: bool) -> &'static str {
    match homely {
        true => "Living room",
        false if is_shop(design, document) => "Shop",
        false => "Office",
    }
}

/// Whether a design is of a home: how it is furnished, and who comes to the power strip.
fn is_homely(design: &Design, document: &Document) -> bool {
    use DeviceType::*;
    let leisure = document.devices.iter().any(|d| matches!(d.device_type, Tv | GameConsole | SmartSpeaker));
    let words =
        design.places.iter().any(|p| says(p, &["living", "bedroom", "kitchen", "garden", "cupboard"]));
    let teams = design.net.people.iter().any(|p| p.size > 1);
    let named =
        design.places.iter().any(|p| says(p, &["reception", "server room", "hall", "office", "workshop"]));
    !teams && !named && !is_shop(design, document) && (leisure || words || document.devices.len() < 12)
}

/// What a room is in: its floor or building, by where its gear stands.
fn above_of(document: &Document, design: &Design, here: &[usize], racks: &[Id]) -> Option<Id> {
    let in_rack = |i: &&usize| {
        let rack = device_of(design, **i).and_then(|d| d.rack_id.as_ref());
        racks.first().is_some_and(|first| rack == Some(first))
    };
    let of = |i: &usize| design.stands_in(&device_of(design, *i)?.id);
    let place = here.iter().filter(in_rack).find_map(of).or_else(|| here.iter().find_map(of))?;
    document.locations.get(place.as_str())?.parent_id.clone()
}

/// Puts rooms together that are near each other, a few to a look.
fn gathered(document: &Document, parts: Vec<(Option<Id>, Part)>, homely: bool) -> Vec<Block> {
    let mut groups: Vec<(Option<Id>, Vec<Part>)> = Vec::new();
    for (above, part) in parts {
        match groups.iter_mut().find(|g| g.0 == above) {
            Some(group) => group.1.push(part),
            None => groups.push((above, vec![part])),
        }
    }
    let name_of = |id: &Option<Id>| {
        id.as_ref()
            .and_then(|id| document.locations.get(id.as_str()))
            .map(|l| l.name.clone())
            .unwrap_or_default()
    };
    // The way up from a floor, for floors of one building to stay together.
    let top = |id: &Option<Id>| {
        let id = id.as_ref()?;
        location_chain(document, id).first().map(|l| l.id.clone())
    };
    let mut out: Vec<(Option<Id>, Vec<String>, Block)> = Vec::new();
    for (above, mut group) in groups {
        // Those for people first, as one comes in there.
        group.sort_by_key(|p| match p.sort {
            Sort::Reception => 0,
            Sort::Living => 1,
            Sort::Plain => 2,
            Sort::Desks => 3,
            Sort::Machines => 4,
        });
        let (root, name) = (top(&above), name_of(&above));
        while !group.is_empty() {
            let rest = group.split_off(group.len().min(ROOMS));
            let some = std::mem::replace(&mut group, rest);
            match out.last_mut() {
                Some((r, names, block)) if *r == root && block.parts.len() + some.len() <= ROOMS => {
                    block.parts.extend(some);
                    if !names.contains(&name) {
                        names.push(name.clone());
                    }
                }
                _ => {
                    let block = Block { name: String::new(), parts: some, outside: Vec::new(), homely };
                    out.push((root.clone(), vec![name.clone()], block));
                }
            }
        }
    }
    let mut blocks: Vec<Block> = out
        .into_iter()
        .map(|(_, names, mut block)| {
            let names: Vec<String> = names.into_iter().filter(|n| !n.is_empty()).collect();
            block.name = match (names.as_slice(), block.parts.as_slice()) {
                ([one], _) => one.clone(),
                ([first, .., last], _) => format!("{first} to {last}"),
                ([], [only]) => only.name.clone(),
                ([], [first, .., last]) => format!("{} to {}", first.name, last.name),
                ([], []) => String::new(),
            };
            block
        })
        .collect();
    if blocks.is_empty() {
        blocks.push(Block { name: String::new(), parts: Vec::new(), outside: Vec::new(), homely });
    }
    blocks
}

/// Gives everybody a room: where the device is that they are at, or else where there is a
/// seat to spare.
fn seat_everybody(design: &Design, blocks: &mut [Block]) {
    let seats = |part: &Part| {
        let desks =
            part.loose.iter().filter_map(|i| device_of(design, *i)).filter(|d| spot_of(d) == Spot::Desk);
        match part.sort {
            Sort::Living => 2,
            Sort::Reception => 1,
            Sort::Desks => desks.count().clamp(3, 3),
            Sort::Plain => 1,
            Sort::Machines => 0,
        }
    };
    let mut waiting = Vec::new();
    for (i, who) in design.net.people.iter().enumerate() {
        let at = who.at.and_then(|node| design.thing_of(node));
        let under_the_sky = at.is_some_and(|at| blocks.iter().any(|b| b.outside.contains(&at)));
        let part = at.and_then(|at| {
            let mut all = blocks.iter_mut().flat_map(|b| &mut b.parts);
            all.find(|p| p.loose.contains(&at) && p.sort != Sort::Machines)
        });
        match part {
            Some(part) => part.people.push(i),
            None if under_the_sky => {}
            None => waiting.push(i),
        }
    }
    for i in waiting {
        let mut all = blocks.iter_mut().flat_map(|b| &mut b.parts);
        if let Some(part) = all.find(|p| p.people.len() < seats(p)) {
            part.people.push(i);
        }
    }
}

/// How something stands, for the cables that come to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stands {
    /// Against the far wall, on the floor or on a table.
    Back,
    Front,
    Wall,
    Rack(usize),
}

#[derive(Clone, Copy, Debug)]
struct Placed {
    at: V3,
    size: V3,
    how: Stands,
    /// The left end of its room.
    room: f32,
    /// How far its row of rooms is from the far wall. The rest is as if it were there.
    row: f32,
}

struct Laying<'a> {
    design: &'a Design,
    document: &'a Document,
    net: &'a Net,
    room: &'a Room,
    out: Setting,
    placed: HashMap<usize, Placed>,
    sizes: HashMap<Look, V3>,
    /// Shelves of the room that is being laid out, and services that found no room on one.
    shelves: usize,
    unseen: usize,
    /// Where the row begins that is being laid out.
    row: f32,
}

/// How much there is of everything when a row begins, to move what comes after it.
struct Mark {
    gear: usize,
    racks: usize,
    people: usize,
    furniture: usize,
    hung: usize,
    pools: usize,
    shelves: usize,
    rooms: usize,
    strip: bool,
    coffee: bool,
}

/// Sets out one look at a design: in one row of rooms along the far wall, or in two with a
/// corridor between them where one would be a long strip that nobody can read.
pub fn set_out(design: &Design, block: &Block, room: &Room) -> Setting {
    let Some(document) = &design.document else { return Setting::default() };
    let start = || Laying {
        design,
        document,
        net: &design.net,
        room,
        out: Setting::default(),
        placed: HashMap::new(),
        sizes: HashMap::new(),
        shelves: 0,
        unseen: 0,
        row: 0.,
    };
    let mut l = start();
    let mut x = 0.;
    for (i, part) in block.parts.iter().enumerate() {
        x = l.lay(part, x, i == 0, block.homely);
    }
    if block.parts.len() < 3 || x < STRIP {
        return l.finish(block, x);
    }
    // Machines stand high, so they go behind, and the people in front.
    let mut l = start();
    let (front, back) = block.parts.split_at(block.parts.len() / 2);
    let mut wide = [0f32; 2];
    for (n, row) in [back, front].into_iter().enumerate() {
        let mark = l.mark();
        l.row = n as f32 * (DEPTH + HALL);
        for (i, part) in row.iter().enumerate() {
            wide[n] = l.lay(part, wide[n], i == 0, block.homely);
        }
        l.move_since(&mark);
    }
    let x = wide[0].max(wide[1]);
    // Both rows end at the same wall.
    for n in 0..2 {
        let row = n as f32 * (DEPTH + HALL);
        if let Some(last) = l.out.rooms.iter_mut().rfind(|r| r.lo[1] == row) {
            last.hi[0] = x;
        }
    }
    let hall = Plan { name: String::new(), lo: [0., DEPTH], hi: [x, DEPTH + HALL], more: 0, unseen: 0 };
    l.out.rooms.push(hall);
    l.finish(block, x)
}

/// A stretch of wall that is taken.
type Span = (f32, f32);

fn is_free(taken: &[Span], from: f32, to: f32) -> bool {
    taken.iter().all(|(a, b)| to <= *a || from >= *b)
}

impl Laying<'_> {
    fn mark(&self) -> Mark {
        let o = &self.out;
        Mark {
            gear: o.gear.len(),
            racks: o.racks.len(),
            people: o.people.len(),
            furniture: o.furniture.len(),
            hung: o.hung.len(),
            pools: o.pools.len(),
            shelves: o.shelves.len(),
            rooms: o.rooms.len(),
            strip: o.strip.is_some(),
            coffee: o.coffee.is_some(),
        }
    }

    /// Brings what was laid out since then to its row.
    fn move_since(&mut self, mark: &Mark) {
        let (by, o) = (self.row, &mut self.out);
        o.gear[mark.gear..].iter_mut().for_each(|g| g.1[1] += by);
        o.racks[mark.racks..].iter_mut().for_each(|r| r.1.at[1] += by);
        o.people[mark.people..].iter_mut().for_each(|p| p.1[1] += by);
        for solid in &mut o.furniture[mark.furniture..] {
            *solid = std::mem::take(solid).moved([0., by, 0.]);
        }
        let on = project([0., by, 0.]);
        for p in o.hung[mark.hung..].iter_mut().flat_map(|s| &mut s.points) {
            *p = [p[0] + on[0], p[1] + on[1]];
        }
        o.pools[mark.pools..].iter_mut().flat_map(|p| &mut p.1).for_each(|p| p[1] += by);
        o.shelves[mark.shelves..].iter_mut().for_each(|s| s.1[1] += by);
        for room in &mut o.rooms[mark.rooms..] {
            (room.lo[1], room.hi[1]) = (room.lo[1] + by, room.hi[1] + by);
        }
        if let Some(strip) = o.strip.as_mut().filter(|_| !mark.strip) {
            strip.1[1] += by;
        }
        if let Some(coffee) = o.coffee.as_mut().filter(|_| !mark.coffee) {
            coffee.1[1] += by;
            coffee.2 += by;
        }
    }

    fn node(&self, thing: usize) -> usize {
        self.design.node(thing).unwrap_or(0)
    }

    /// How large a look is when it is so wide.
    fn size(&mut self, look: Look, wide: f32) -> V3 {
        let whole = *self.sizes.entry(look).or_insert_with(|| {
            let drawn = solid_model(look, Detail::Low);
            std::array::from_fn(|i| (drawn.hi[i] - drawn.lo[i]).max(1.))
        });
        let scale = wide / whole[0];
        whole.map(|v| v * scale)
    }

    fn put(&mut self, thing: usize, at: V3, wide: f32, how: Stands, room: f32) {
        let Some(device) = device_of(self.design, thing) else { return };
        let strip = spot_of(device) == Spot::Strip;
        let look = look_of(device);
        let size = if strip { [wide, 14., 8.] } else { self.size(look, wide) };
        let node = self.node(thing);
        self.placed.insert(node, Placed { at, size, how, room, row: self.row });
        self.out.gear.push((node, at, wide));
    }

    /// The services on a machine, as they stand on its shelf. Hosts are left out, as what
    /// one uses is on them.
    fn stacks(&self, thing: usize) -> Vec<Stack> {
        let mut all = Vec::new();
        let mut next = vec![thing];
        while let Some(at) = next.pop() {
            for i in self.design.children(at).iter().rev() {
                let own = &self.design.things[*i];
                // A host that carries nothing yet is a thing of its own.
                if own.is == Is::Service || own.is == Is::Host && self.design.children(*i).is_empty() {
                    all.push(*i);
                }
                next.push(*i);
            }
        }
        all.sort_unstable();
        let node = |i: &usize| self.design.node(*i);
        let look =
            |i: usize| look_of_kind(Some(self.design.things[i].slug), Some(self.design.things[i].group));
        if all.len() <= THINGS {
            let one = |i: &usize| {
                Some(Stack {
                    look: look(*i),
                    name: self.design.things[*i].name.to_string(),
                    nodes: vec![node(i)?],
                })
            };
            return all.iter().filter_map(one).collect();
        }
        let mut groups: Vec<(&str, Stack)> = Vec::new();
        for i in &all {
            let group = self.design.things[*i].group;
            let Some(node) = node(i) else { continue };
            match groups.iter_mut().find(|g| g.0 == group) {
                Some((_, stack)) => stack.nodes.push(node),
                None => {
                    let own = nexmap_services::Group::find(group).unwrap_or(nexmap_services::Group::Other);
                    let look = look_of_kind(None, Some(group));
                    groups.push((group, Stack { look, name: own.label().into(), nodes: vec![node] }));
                }
            }
        }
        groups
            .into_iter()
            .map(|(_, mut stack)| {
                if stack.nodes.len() > 1 {
                    stack.name = format!("{} ({})", stack.name, stack.nodes.len());
                } else if let Some(n) = stack.nodes.first().and_then(|n| self.net.nodes.get(*n)) {
                    stack.name = n.name.clone();
                }
                stack
            })
            .collect()
    }

    fn shelf(&mut self, node: usize, mid: V3, stacks: Vec<Stack>) {
        self.shelves += 1;
        self.out.shelves.push((node, mid, stacks));
    }

    /// One room from `x0`. Returns where it ends.
    fn lay(&mut self, part: &Part, x0: f32, first: bool, homely: bool) -> f32 {
        (self.shelves, self.unseen) = (0, 0);
        let design = self.design;
        let of = |spot: Spot| -> Vec<usize> {
            let is = |i: &&usize| device_of(design, **i).is_some_and(|d| spot_of(d) == spot);
            part.loose.iter().filter(is).copied().collect()
        };
        let (mut wall, desk, mut table, mut floor, strips) =
            (of(Spot::Wall), of(Spot::Desk), of(Spot::Table), of(Spot::Floor), of(Spot::Strip));
        // Those that carry something come first, as what does not fit is the last of them.
        for all in [&mut wall, &mut table, &mut floor] {
            all.sort_by_key(|i| {
                let ups = matches!(self.design.things[*i].is, Is::Power(_));
                (std::cmp::Reverse(self.design.children(*i).len()), !ups, *i)
            });
        }
        let mut more = 0;
        let limit = x0 + WIDE;
        let mut x = x0 + 22.;
        // Far wall: what is behind gear, and what is in the way of something hung there.
        let mut taken: Vec<Span> = vec![(x0, x0 + 6.)];
        let mut air: Vec<Span> = Vec::new();
        let mut front: Vec<Span> = Vec::new();
        let sort = part.sort;

        // Somewhere to sit first, as it goes along the left wall.
        if sort == Sort::Living {
            self.out.furniture.push(props::sofa([x0 + 6., 92., 0.], 84., 176.));
            self.out.furniture.push(props::lamp([x0 + 32., 56., 0.]));
            self.out.furniture.push(props::table([x0 + 132., 138., 0.], [48., 86., 36.]));
            let lamp = [[4., 30.], [30., 6.], [84., 20.], [92., 66.], [60., 96.], [8., 90.]];
            self.out.pools.push((0, lamp.map(|p| [p[0] + x0, p[1]]).to_vec()));
            front.push((x0, x0 + 184.));
            taken.push((x0, x0 + 60.));
            x = x0 + 112.;
            for (n, who) in part.people.iter().take(2).enumerate() {
                let holds = self.net.people.get(*who).is_some_and(|p| p.content.contains("watching"));
                let doing = if holds { Doing::Holding } else { Doing::Resting };
                self.sit(*who, [x0 + 50., 134. + 86. * n as f32, 0.], Facing::Right, doing);
            }
        }
        if sort == Sort::Reception {
            x = self.reception(part, x0, &desk, &mut table);
            front.push((x0, x));
        }

        // A television is what a room is arranged round.
        let is_tv = |i: &usize| device_of(design, *i).is_some_and(|d| d.device_type == DeviceType::Tv);
        if let Some(at) = floor.iter().position(is_tv) {
            let thing = floor.remove(at);
            let at = [x, 12., 0.];
            self.put(thing, at, 132., Stands::Back, x0);
            taken.push((x - 6., x + 138.));
            let light = [[4., 48.], [128., 48.], [150., 128.], [-18., 128.]];
            self.out.pools.push((self.node(thing), light.map(|p| [p[0] + x, p[1]]).to_vec()));
            x += 146.;
        }

        for (n, id) in part.racks.iter().enumerate() {
            let rack = self.document.racks.get(id.as_str());
            let at = self.room.racks.iter().position(|r| r.id == *id);
            let (Some(rack), Some(at)) = (rack, at) else { continue };
            if n >= RACKS || x + 100. > limit {
                more += self.net.nodes.iter().filter(|n| self.is_in(n.device.as_ref(), id)).count();
                continue;
            }
            x = self.rack(rack, at, x, x0, &mut front, &mut taken) + 26.;
        }

        if matches!(sort, Sort::Desks) || (sort != Sort::Reception && !desk.is_empty()) {
            let sofa = if sort == Sort::Living { 2 } else { 0 };
            let people: Vec<usize> = part.people.iter().skip(sofa).copied().collect();
            let seats =
                desk.len().max(people.len()).clamp(if desk.is_empty() { 1 } else { desk.len().min(3) }, 3);
            more += desk.len().saturating_sub(seats);
            x = self.desks(&desk, &mut table, &people, x, x0, seats);
            taken.push((x0, x0 + 1.));
            if homely && sort == Sort::Desks && x + 96. < limit {
                self.out.furniture.push(props::shelves([x + 14., 1., 0.], [88., 27., 158.], 5));
                taken.push((x + 8., x + 108.));
                x += 112.;
            }
        }

        // On a table along the wall.
        if !table.is_empty() {
            let room = ((limit - x) / 50.).floor().max(0.) as usize;
            let here: Vec<usize> = table.drain(..table.len().min(room)).collect();
            more += table.len();
            if !here.is_empty() {
                let long = here.len() as f32 * 50. + 8.;
                self.out.furniture.push(props::table([x, 6., 0.], [long, 48., 72.]));
                for (n, thing) in here.iter().enumerate() {
                    let wide = device_of(self.design, *thing).map_or(30., wide_of).min(42.);
                    let at = [x + 6. + n as f32 * 50., 12., 72.];
                    self.put(*thing, at, wide, Stands::Back, x0);
                    self.over(*thing, &mut air);
                }
                x += long + 12.;
            }
        }

        // The rest stands on the floor, along the wall and then in front.
        let mut ahead = front.iter().fold(x0 + 14., |a: f32, s| a.max(s.1));
        if let Some(strip) = strips.first() {
            // Whoever comes to it needs room to stand.
            ahead += if homely { 0. } else { 52. };
            let at = [ahead, if sort == Sort::Living { 252. } else { 236. }, 0.];
            self.put(*strip, at, 96., Stands::Front, x0);
            if self.out.strip.is_none() && self.net.feeds_any(self.node(*strip)) {
                self.out.strip = Some((self.node(*strip), at, 96.));
            }
            ahead += 122.;
        }
        more += strips.len().saturating_sub(1);
        let gone = floor.len();
        let mut stood = 0;
        for thing in floor {
            let Some(device) = device_of(self.design, thing) else { continue };
            let (wide, look) = (wide_of(device), look_of(device));
            let size = self.size(look, wide);
            let hosts = !self.stacks(thing).is_empty();
            // Work goes in front of a desk, so gear with a shelf over it stands there.
            let deep = matches!(sort, Sort::Machines | Sort::Living) || size[2] > 120.;
            let need = if hosts && self.shelves < SHELVES { wide.max(122.) } else { wide + 16. };
            if deep && x + wide < limit && size[1] < 80. {
                let lead = if need > wide + 16. { (need - wide) / 2. - 8. } else { 0. };
                let at = [x + lead, 12., 0.];
                self.put(thing, at, wide, Stands::Back, x0);
                self.over(thing, &mut air);
                taken.push((at[0] - 6., at[0] + wide + 6.));
                x += need;
            } else if ahead + wide < limit {
                let lead = if hosts { (need - wide) / 2. } else { 8. };
                let at = [ahead + lead, (DEPTH - 12. - size[1]).max(190.), 0.];
                self.put(thing, at, wide, Stands::Front, x0);
                self.over(thing, &mut air);
                ahead += if hosts { need } else { wide + 18. };
            } else {
                continue;
            }
            stood += 1;
        }
        more += gone - stood;

        let least: f32 = match sort {
            Sort::Living => 290.,
            Sort::Desks => 200.,
            Sort::Reception => 236.,
            Sort::Machines | Sort::Plain => 160.,
        };
        let mut x1 = x.max(ahead + 8.).max(x0 + least) + 10.;

        // On the wall, wherever there is room.
        let mut hung = 0;
        for thing in &wall {
            let Some(device) = device_of(self.design, *thing) else { continue };
            let (wide, look) = (wide_of(device), look_of(device));
            let size = self.size(look, wide);
            // What stands out from the wall covers what is beside it.
            let clear = size[1] * 0.7;
            let mut at = x0 + 14.;
            while at + wide + 10. < limit && !is_free(&taken, at - 5., at + wide + 5. + clear) {
                at += 6.;
            }
            if at + wide + 10. >= limit || size[2] > 120. {
                continue;
            }
            hung += 1;
            taken.push((at - 5., at + wide + 5. + clear));
            x1 = x1.max(at + wide + 14.);
            let up = (166. - size[2] / 2.).min(WALL - 12. - size[2]);
            self.put(*thing, [at, 1., up], wide, Stands::Wall, x0);
        }
        more += wall.len() - hung;

        self.dress(sort, (x0, x1), first, homely, &taken, ahead);
        self.out.furniture.push(props::socket([x0 + 10., 0.4, 34.], 1));
        self.out.rooms.push(Plan {
            name: part.name.clone(),
            lo: [x0, 0.],
            hi: [x1, DEPTH],
            more,
            unseen: self.unseen,
        });
        x1
    }

    fn is_in(&self, device: Option<&Id>, rack: &Id) -> bool {
        let device = device.and_then(|id| self.document.devices.get(id.as_str()));
        device.is_some_and(|d| d.rack_id.as_ref() == Some(rack))
    }

    fn sit(&mut self, who: usize, at: V3, facing: Facing, doing: Doing) {
        let hair = [Hair::Short, Hair::Bun, Hair::Curls, Hair::Long, Hair::Grey][who % 5];
        let clothes = [(0.52, 0.2), (0.85, 0.3), (0.7, 0.24), (0.8, 0.35), (0.3, 0.55)][who % 5];
        let figure = Figure { facing, hair, doing, seated: true, seat: 40., clothes };
        self.out.people.push((who, at, figure));
    }

    /// A shelf in the air over something that stands on its own.
    fn over(&mut self, thing: usize, air: &mut Vec<Span>) {
        let node = self.node(thing);
        let Some(own) = self.placed.get(&node).copied() else { return };
        let stacks = self.stacks(thing);
        let count: usize = stacks.iter().map(|s| s.nodes.len()).sum();
        if stacks.is_empty() || self.shelves >= SHELVES {
            self.unseen += count;
            return;
        }
        let (w, d) = crate::services::Grid::of(stacks.len()).size();
        let mid = own.at[0] + own.size[0] / 2.;
        let top = own.at[2] + own.size[2];
        if !is_free(air, mid - w / 2., mid + w / 2.) || top > 160. {
            self.unseen += count;
            return;
        }
        air.push((mid - w / 2. - 3., mid + w / 2. + 3.));
        let y = if own.how == Stands::Front {
            own.at[1] + own.size[1] / 2.
        } else {
            (d / 2. + 8.).max(own.at[1] + 20.)
        };
        self.shelf(node, [mid, y, top + 24.], stacks);
    }

    /// Puts a rack against the wall, with shelves for its busiest hosts in front of it.
    fn rack(
        &mut self,
        rack: &Rack,
        at: usize,
        x: f32,
        x0: f32,
        front: &mut Vec<Span>,
        taken: &mut Vec<Span>,
    ) -> f32 {
        let own = self.room.racks[at].own;
        let (wide, high) = ((own.max.x - own.min.x) * 0.1, (own.max.y - own.min.y) * 0.1);
        let hangs = on_wall(rack);
        // As large as fits under the ceiling, and no larger than reads well.
        let scale =
            1.6f32.min((if hangs { 112. } else { WALL - 22. }) / high.max(1.)).min(150. / wide.max(1.));
        let (wide, high) = (wide * scale, high * scale);
        let corner = if hangs { [x + 8., 0.5, 104f32.min(WALL - 14. - high)] } else { [x + 8., 8., 0.] };
        self.out.racks.push((rack.id.clone(), Stand { at: corner, scale, deep: 0.92 }));
        let index = self.out.racks.len() - 1;
        let deep = (own.max.z - own.min.z) * 0.1 * 0.92;
        taken.push((corner[0] - 8., corner[0] + wide + 8.));
        let mut hosts: Vec<(usize, Vec<Stack>)> = Vec::new();
        for thing in 0..self.design.things.len() {
            if !self.is_in(self.design.things[thing].key.device(), &rack.id) {
                continue;
            }
            let node = self.node(thing);
            self.placed.insert(
                node,
                Placed {
                    at: corner,
                    size: [wide, deep, high],
                    how: Stands::Rack(index),
                    room: x0,
                    row: self.row,
                },
            );
            let stacks = self.stacks(thing);
            if !stacks.is_empty() {
                hosts.push((node, stacks));
            }
        }
        hosts.sort_by_key(|(node, stacks)| {
            (std::cmp::Reverse(stacks.iter().map(|s| s.nodes.len()).sum::<usize>()), *node)
        });
        let start = corner[1] + deep + 14.;
        // In the middle before the rack, a little to the left, where one can see past it.
        let widest = hosts.iter().map(|h| crate::services::Grid::of(h.1.len()).size().0).fold(0., f32::max);
        let first = (corner[0] + wide / 2. - widest / 2. - 20.).max(x0 + 8.);
        let (mut left, mut y, mut end) = (first, DEPTH - 8., first);
        for (node, stacks) in hosts {
            let (w, d) = crate::services::Grid::of(stacks.len()).size();
            if self.shelves >= SHELVES {
                self.unseen += stacks.iter().map(|s| s.nodes.len()).sum::<usize>();
                continue;
            }
            // One behind the other, and beside those when there is no more room.
            if y - d < start.min(130.) {
                (left, y) = (end + 34., DEPTH - 8.);
            }
            self.shelf(node, [left + w / 2., y - d / 2., 44.], stacks);
            end = end.max(left + w);
            y -= d + 10.;
        }
        front.push((x, end));
        end.max(corner[0] + wide)
    }

    /// Desks along the wall, each with a chair, and a computer on it if there is one.
    fn desks(
        &mut self,
        desk: &[usize],
        table: &mut Vec<usize>,
        people: &[usize],
        x: f32,
        x0: f32,
        seats: usize,
    ) -> f32 {
        const EACH: f32 = 122.;
        let x = x + 8.;
        self.out.furniture.push(props::table([x, 6., 0.], [seats as f32 * EACH, 60., 72.]));
        // Whoever has a device sits at it, and the others where there is a place.
        let mut order: Vec<Option<usize>> = desk.iter().take(seats).copied().map(Some).collect();
        order.resize(seats, None);
        let mut free: Vec<usize> = people.to_vec();
        let mut who: Vec<Option<usize>> = vec![None; seats];
        for (seat, thing) in order.iter().enumerate() {
            let node = thing.map(|t| self.node(t));
            if let Some(i) = free.iter().position(|p| node.is_some() && self.net.people[*p].at == node) {
                who[seat] = Some(free.remove(i));
            }
        }
        let mut left = free.into_iter();
        for seat in &mut who {
            if seat.is_none() {
                *seat = left.next();
            }
        }
        for seat in 0..seats {
            let at = x + seat as f32 * EACH;
            self.out.furniture.push(props::desk_chair([at + 46., 100., 0.]));
            self.out.furniture.push(props::chair_back([at + 46., 100., 0.]));
            let mut full = false;
            if let Some(thing) = order[seat] {
                let wide = device_of(self.design, thing).map_or(44., wide_of);
                self.put(thing, [at + 48. - wide / 2., 12., 72.], wide, Stands::Back, x0);
                full = !self.stacks(thing).is_empty();
            }
            // Something small beside it, or else room for a mug.
            let beside = |i: &usize| device_of(self.design, *i).is_some_and(|d| wide_of(d) < 30.);
            if let Some(i) = table.iter().position(beside) {
                let thing = table.remove(i);
                let wide = device_of(self.design, thing).map_or(21., wide_of);
                self.put(thing, [at + 90., 20., 72.], wide, Stands::Back, x0);
            } else if let Some(thing) = order[seat]
                && self.out.coffee.is_none()
                && !full
            {
                self.out.coffee = Some((self.node(thing), [at + 84., 36., 72.], 66.));
            }
            if let Some(who) = who[seat] {
                self.sit(who, [at + 46., 100., 0.], Facing::Away, Doing::Working);
            }
        }
        x + seats as f32 * EACH + 6.
    }

    /// A counter with whoever receives people behind it.
    fn reception(&mut self, part: &Part, x0: f32, desk: &[usize], table: &mut Vec<usize>) -> f32 {
        let x = x0 + 80.;
        self.out.furniture.push(props::counter([x, 170., 0.], [120., 44., 96.]));
        self.out.furniture.push(props::sofa([x0 + 6., 96., 0.], 64., 120.));
        self.out.furniture.push(props::plant([x0 + 30., 40., 0.], 78.));
        for (n, thing) in desk.iter().take(1).chain(table.first()).enumerate() {
            let wide = device_of(self.design, *thing).map_or(30., wide_of).min(44.);
            self.put(*thing, [x + 14. + 60. * n as f32, 178., 96.], wide, Stands::Front, x0);
        }
        if !table.is_empty() {
            table.remove(0);
        }
        table.extend(desk.iter().skip(1));
        if let Some(who) = part.people.first() {
            self.sit(*who, [x + 48., 138., 0.], Facing::Left, Doing::Working);
        }
        x0 + 214.
    }

    /// Windows, pictures and plants where there is room for them.
    fn dress(&mut self, sort: Sort, (x0, x1): Span, first: bool, homely: bool, taken: &[Span], ahead: f32) {
        if sort == Sort::Machines {
            return;
        }
        if first {
            let (y, high) = if sort == Sort::Living { (118., 84.) } else { (60., 92.) };
            let long = if sort == Sort::Living { 104. } else { 150. };
            self.out.hung.extend(props::window([0., y, 102.], long, high, false));
        }
        // The widest stretch of wall that nothing hangs on.
        let mut spans: Vec<Span> = taken.to_vec();
        spans.push((x1 - 8., x1));
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut best, mut from) = ((0., 0.), x0 + 10.);
        for (a, b) in spans {
            if a - from > best.1 - best.0 {
                best = (from, a);
            }
            from = from.max(b);
        }
        let wide = best.1 - best.0;
        // In front of a corridor the wall is glass.
        if self.row > 0. {
        } else if wide > 110. && sort != Sort::Living {
            let long = (wide - 36.).min(170.);
            self.out.hung.extend(props::window([best.0 + (wide - long) / 2., 0., 122.], long, 78., true));
        } else if wide > 80. {
            self.out.hung.extend(props::frame([best.0 + (wide - 62.) / 2., 0., 132.], 62., 44., true, 0));
        }
        if ahead + 40. < x1 {
            let tall = if homely { 62. } else { 78. };
            self.out.furniture.push(props::plant([x1 - 26., DEPTH - 28., 0.], tall));
        }
    }

    fn finish(mut self, block: &Block, x: f32) -> Setting {
        self.row = 0.;
        // One small room by itself would be a tower.
        let house = x.max(if block.parts.len() == 1 { 250. } else { 160. });
        if let [only] = self.out.rooms.as_mut_slice() {
            only.hi[0] = house;
        }
        // How far the front of the house is from where it is with one row.
        let deep = self.out.rooms.iter().fold(DEPTH, |d, r| d.max(r.hi[1]));
        let out = deep - DEPTH;
        // The digger needs room on the road, where there is something to dig for.
        let line = self.net.nodes.iter().any(|n| n.kind == Kind::Line);
        let wide = (house + 24.).max(if line { 560. } else { 330. });
        self.out.house = [house, deep];
        self.out.ground = [wide, out + 494.];
        let ground = -STEP;
        let hole = (wide * 0.3).clamp(150., 420.);
        self.out.trench = (hole, hole + 104.);
        self.out.digger = [hole + 216., out + 450., ground];
        self.out.furniture.push(props::tree([44., out + 322., ground], 0.95));
        self.garden(block, house, out);
        // The line comes up where what it goes to is, and the power at the first socket.
        let lines = self.net.nodes.iter().position(|n| n.kind == Kind::Line);
        if let Some(line) = lines {
            self.out.line = Some((line, [22., out + 372., ground]));
            self.out.gear.push((line, [22., out + 372., ground], 46.));
        }
        let joined = |node: &usize| {
            let lead = |l: &&crate::net::Lead| !l.power && lines.is_some_and(|x| l.from == x || l.to == x);
            self.net.leads.iter().filter(lead).any(|l| l.from == *node || l.to == *node)
        };
        let mut way: Vec<(&usize, &Placed)> = self.placed.iter().filter(|(n, _)| joined(n)).collect();
        way.sort_by_key(|(n, _)| **n);
        let first = way.first().map(|(_, p)| **p);
        let up = first.map_or(house - 30., |p| (p.at[0] + p.size[0] / 2.).clamp(60., house - 20.));
        let far = first.map_or(0., |p| p.row) + 30.;
        self.out.entry = ([up, far], [(up - 26.).max(30.), far]);
        self.cords();
        self.cables();
        if let Some((_, at, _)) = self.out.strip
            && !block.homely
        {
            self.out.cleaner = Some([(at[0] - 46.).max(30.), at[1] - 26., 0.]);
        }
        self.out
    }

    /// What is under the sky, on a bench in front of the house, with whoever is there.
    fn garden(&mut self, block: &Block, house: f32, out: f32) {
        let ground = -STEP;
        let mut x = 150f32;
        for thing in block.outside.iter().take(4) {
            let node = self.node(*thing);
            let Some(device) = device_of(self.design, *thing) else { continue };
            let wide = wide_of(device).min(60.);
            if spot_of(device) == Spot::Desk || spot_of(device) == Spot::Table {
                self.out.furniture.push(props::bench([x, out + 302., ground], [118., 34., 48.]));
                if let Some(who) = self.net.people.iter().position(|p| p.at == Some(node)) {
                    self.sit(who, [x + 62., out + 318., ground], Facing::Left, Doing::Working);
                    self.put(*thing, [x + 44., out + 336., 44.], wide.min(34.), Stands::Front, x);
                } else {
                    self.put(*thing, [x + 44., out + 306., 40.], wide.min(34.), Stands::Front, x);
                }
                x += 160.;
            } else {
                self.put(*thing, [x, out + 318., ground], wide, Stands::Front, x);
                x += wide + 30.;
            }
        }
        if x + 210. < house {
            let long = (house - x - 40.).min(190.);
            self.out.furniture.push(props::bush([house - long - 20., out + 304., ground], [long, 30., 25.]));
        }
    }

    /// Cords along the wall and over the floor, from each room's socket and from strips.
    fn cords(&mut self) {
        let mut drawn = 0;
        let mut racks: Vec<(usize, usize)> = Vec::new();
        let mut beside: HashMap<(usize, usize), usize> = HashMap::new();
        let mut out_of: HashMap<usize, usize> = HashMap::new();
        let mut runs = Vec::new();
        // Strips and batteries first, as they carry the others.
        let mut leads: Vec<(usize, &crate::net::Lead)> =
            self.net.leads.iter().enumerate().filter(|(_, l)| l.power && l.cable).collect();
        leads.sort_by_key(|(i, l)| {
            let gives = matches!(self.net.nodes[l.to].kind, Kind::Strip | Kind::Ups { .. });
            (!gives, l.from != 0, *i)
        });
        for (index, lead) in leads {
            if drawn >= CORDS {
                break;
            }
            let Some(to) = self.placed.get(&lead.to).copied() else { continue };
            let from = self.placed.get(&lead.from).copied();
            // A cord does not go across a corridor.
            if to.how == Stands::Wall || from.is_some_and(|f| f.row != to.row) {
                continue;
            }
            if let Stands::Rack(rack) = to.how {
                // One cord goes into a rack, and the rest are inside of it.
                // What has two of them from outside shows both.
                let other = racks.iter().any(|(r, node)| *r == rack && *node != lead.to);
                if other || from.is_some_and(|f| f.how == to.how) {
                    continue;
                }
                racks.push((rack, lead.to));
            }
            let mut points: Vec<V3> = match (lead.from, from) {
                (0, _) => {
                    let x = to.room + 17.;
                    vec![[x, 2., 41.], [x, 8., 34.], [x, 8., 3.]]
                }
                (_, None) => continue,
                (strip, Some(f)) if self.out.strip.is_some_and(|s| s.0 == strip) => {
                    let n = out_of.entry(strip).or_insert(0);
                    *n += 1;
                    let x = (f.at[0] + 6. + 25. * *n as f32).min(f.at[0] + 86.);
                    vec![[x, f.at[1] + 7., 8.], [x, f.at[1] + 7., 13.], [x + 6., f.at[1] - 14., 2.]]
                }
                (_, Some(f)) => {
                    let x = f.at[0] + f.size[0] * 0.6;
                    match f.how {
                        Stands::Front => vec![[x, f.at[1], 10.], [x, f.at[1] - 10., 2.]],
                        _ => vec![
                            [x, f.at[1] + 2., f.size[2].min(40.)],
                            [x, 5., f.size[2].min(40.)],
                            [x, 5., 3.],
                        ],
                    }
                }
            };
            let last = points.last().copied().unwrap_or_default();
            let (x, y) = (to.at[0], to.at[1]);
            match to.how {
                Stands::Rack(_) if to.at[2] > 20. => {
                    points.extend([
                        [x + 14., last[1].min(8.), 3.],
                        [x + 14., 4., 40.],
                        [x + 14., 4., to.at[2]],
                    ]);
                }
                Stands::Rack(_) => points.extend([[last[0], 30., 3.], [x, 30., 8.]]),
                Stands::Back if to.at[2] > 40. => {
                    // Up the front of the desk beside the chair, or behind it along the wall.
                    if last[1] > 60. {
                        points.extend([
                            [x - 6., 130., 2.],
                            [x - 6., 40., 2.],
                            [x - 6., 40., 74.],
                            [x + 2., 40., 74.],
                        ]);
                    } else {
                        points.extend([[x + 8., 4., 3.], [x + 8., 4., 70.], [x + 8., 13., 75.]]);
                    }
                }
                Stands::Back => points
                    .extend([[x + to.size[0] / 2., last[1].min(8.), 3.], [x + to.size[0] / 2., y + 2., 8.]]),
                Stands::Front if to.at[2] > 40. => continue,
                Stands::Front => {
                    if last[1] < 60. {
                        points.extend([[last[0], 12., 2.], [last[0], (y - 40.).max(60.), 2.]]);
                    }
                    let end = if self.out.strip.is_some_and(|s| s.0 == lead.to) {
                        [[x - 3., y + 5., 2.], [x + 1., y + 7., 3.]]
                    } else {
                        [[x + 6., y - 10., 2.], [x + 8., y + 1., 8.]]
                    };
                    points.extend(end);
                }
                Stands::Wall => {}
            }
            // Two cords between the same two lie beside each other, so that each can be pulled.
            let twins = beside.entry((lead.from, lead.to)).or_insert(0);
            // To the left, where the first one does not hide what is behind it.
            let end = points.len().saturating_sub(1);
            points[..end].iter_mut().for_each(|p| p[0] -= 8. * *twins as f32);
            points.iter_mut().for_each(|p| p[1] += to.row);
            *twins += 1;
            drawn += 1;
            runs.push(Run {
                lead: index,
                from: lead.from,
                to: lead.to,
                look: Cable::Power,
                points,
                port: None,
            });
        }
        self.out.runs.extend(runs);
    }

    /// Which port of a rack a cable goes into, by what the design says.
    fn port(&self, lead: &crate::net::Lead, rack: &Id) -> Option<PortRef> {
        let id = lead.id.as_ref()?;
        let here = |port: &PortRef| self.is_in(Some(&port.device_id), rack);
        if let Some(cable) = self.document.rack_cables.get(id.as_str()) {
            return [&cable.a_end, &cable.b_end].into_iter().find(|p| here(p)).cloned();
        }
        let link = self.document.links.get(id.as_str())?;
        let ends = [(&link.source_id, &link.source_iface_id), (&link.target_id, &link.target_iface_id)];
        ends.into_iter()
            .filter_map(|(device, port)| Some(PortRef { device_id: device.clone(), iface_id: port.clone()? }))
            .find(here)
    }

    /// Cables along the far wall, each at a height of its own.
    fn cables(&mut self) {
        let mut runs: Vec<Run> = Vec::new();
        for (index, lead) in self.net.leads.iter().enumerate().filter(|(_, l)| !l.power && l.cable) {
            if runs.len() >= CABLES {
                break;
            }
            let (Some(a), Some(b)) = (self.placed.get(&lead.from), self.placed.get(&lead.to)) else {
                continue;
            };
            let (mut from, mut to, mut near, mut far) = (lead.from, lead.to, *a, *b);
            // It starts in the rack, where the ports are.
            if matches!(far.how, Stands::Rack(_)) && !matches!(near.how, Stands::Rack(_)) {
                (from, to, near, far) = (to, from, far, near);
            }
            if near.how == far.how && matches!(near.how, Stands::Rack(_)) {
                continue;
            }
            // Out in the garden there is no wall to run along.
            if near.at[1] > DEPTH || far.at[1] > DEPTH {
                continue;
            }
            let z = 82. + 2.6 * runs.len() as f32;
            // To the other row it goes along the left wall.
            let across = near.row != far.row;
            let right = far.at[0] > near.at[0];
            let mut points: Vec<V3> = Vec::new();
            let mut port = None;
            match near.how {
                Stands::Rack(rack) => {
                    let id = self.out.racks[rack].0.clone();
                    port = self.port(lead, &id);
                    let side =
                        if right && !across { near.at[0] + near.size[0] + 7. } else { near.at[0] - 7. };
                    let ahead = near.at[1] + near.size[1] + 6.;
                    if port.is_none() {
                        points.push([side, ahead.min(30.), near.at[2] + near.size[2] * 0.7]);
                    } else {
                        points.push([side, ahead, z]);
                    }
                    points.push([side, 4., z]);
                }
                _ => points.extend(self.leave(&near, z).into_iter().rev()),
            }
            points.iter_mut().for_each(|p| p[1] += near.row);
            if across {
                points.extend([[4., near.row + 4., z], [4., far.row + 4., z]]);
            }
            let mut rest = match far.how {
                Stands::Rack(_) => {
                    let side = if right || across { far.at[0] - 7. } else { far.at[0] + far.size[0] + 7. };
                    vec![[side, 4., z], [side, 30., far.at[2] + far.size[2] * 0.7]]
                }
                _ => self.leave(&far, z),
            };
            rest.iter_mut().for_each(|p| p[1] += far.row);
            points.extend(rest);
            let fibre =
                self.document.links.get(lead.id.as_ref().map_or("", Id::as_str)).is_some_and(|l| {
                    l.link_type.as_deref().is_some_and(|t| t.to_lowercase().contains("fib"))
                });
            let look = if fibre { Cable::Fibre } else { Cable::Copper };
            runs.push(Run { lead: index, from, to, look, points, port });
        }
        self.out.runs.extend(runs);
    }

    /// From the wall to something that stands on its own.
    fn leave(&self, to: &Placed, z: f32) -> Vec<V3> {
        let mid = to.at[0] + to.size[0] * 0.55;
        match to.how {
            Stands::Wall => vec![[mid, 3., z], [mid, 3., to.at[2] + 2.]],
            Stands::Back if to.at[2] > 40. => vec![[mid, 4., z], [mid, 13., to.at[2] + 5.]],
            Stands::Back => {
                let into = (to.size[2] * 0.4).min(z - 10.);
                vec![[mid, 4., z], [mid, 4., into], [mid, to.at[1] + 1., into]]
            }
            _ => {
                let x = to.room + 8.;
                vec![
                    [x, 4., z],
                    [x, 4., 10.],
                    [x, 18., 1.5],
                    [x + 4., (to.at[1] - 50.).max(80.), 1.5],
                    [to.at[0] + 4., to.at[1] - 14., 1.5],
                    [to.at[0] + 6., to.at[1] + 1., (to.at[2] + 10.).min(40.)],
                ]
            }
        }
    }
}

/// Where the name of a room goes: along the front edge of its floor, or on top of the far wall
/// when there are rooms in front of it.
pub fn door(room: &Plan, house: Pt) -> Pt {
    if room.hi[1] < house[1] {
        return project([(room.lo[0] + room.hi[0]) / 2., 0., WALL + 26.]);
    }
    project([room.lo[0] + 10., room.hi[1] + 32., -STEP])
}

/// A thing of the design by its key, for going from a place in the house to the plan.
pub fn key_of(design: &Design, node: usize) -> Option<Key> {
    design.thing_of(node).map(|i| design.things[i].key.clone())
}
