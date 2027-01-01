//! What a design takes, what of it is there already, what lies in stock, and what is left to
//! order. Every piece of the design is on one line, so that nothing goes without a word.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
};

use nexmap_engine::{
    LengthUnit,
    fit::{self, cable::Family},
};
use nexmap_model::{Device, DeviceType, Document, Id, Lifecycle, PortRef, Purchase, Rack};

use crate::{
    Fleet,
    cabling::Lengths,
    gear::{figure, plural, positive},
    joining::{each_planned_cord, facts, is_inlet, name_in_list, trunk, usual_colours},
    notes::colour_name,
    ordering,
    schedules::Scope,
};

/// What sort of thing a line is, in the order of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Sort {
    Gear,
    /// A rack or a cabinet, without what is in it.
    Rack,
    Module,
    Cable,
    /// Cable that is pulled into a building. It is bought by its length, and not in pieces.
    Wall,
    /// Something the design cannot know, which somebody wrote down.
    Own,
}

/// Which line a piece is on. What somebody typed for a line is found again by this.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key {
    pub sort: Sort,
    /// "Switch", "Module", "Cable"
    pub kind: String,
    pub vendor: String,
    /// The model, or what it is where nobody has said one.
    pub model: String,
    /// In hundredths of a foot, so that two that say the same are one.
    length: Option<u64>,
    /// "Blue", for a cable.
    pub colour: String,
}

const RACK: &str = "Rack";
const MODULE: &str = "Module";
const CABLE: &str = "Cable";
const WALL: &str = "Cable in the wall";

impl Key {
    fn new(sort: Sort, kind: &str, model: &str) -> Self {
        let (kind, model) = (kind.to_owned(), model.to_owned());
        Self { sort, kind, vendor: String::new(), model, length: None, colour: String::new() }
    }

    pub fn length_ft(&self) -> Option<f64> {
        self.length.map(|hundredths| hundredths as f64 / 100.)
    }

    fn of(own: &Purchase) -> Self {
        let sort = match own.kind.as_deref() {
            Some(RACK) => Sort::Rack,
            Some(MODULE) => Sort::Module,
            Some(CABLE) => Sort::Cable,
            Some(WALL) => Sort::Wall,
            _ => Sort::Gear,
        };
        let text = |t: &Option<String>| t.clone().unwrap_or_default();
        Self {
            sort,
            kind: text(&own.kind),
            vendor: text(&own.vendor),
            model: text(&own.model),
            length: own.length_ft.and_then(hundredths),
            colour: text(&own.color),
        }
    }

    fn purchase(&self) -> Purchase {
        let text = |t: &String| Some(t.clone()).filter(|t| !t.is_empty());
        Purchase {
            kind: text(&self.kind),
            vendor: text(&self.vendor),
            model: text(&self.model),
            length_ft: self.length_ft(),
            color: text(&self.colour),
            ..Purchase::new()
        }
    }
}

fn hundredths(feet: f64) -> Option<u64> {
    (feet.is_finite() && feet > 0.).then(|| (feet * 100.).round() as u64)
}

/// Which piece of the design it is, for finding it again in another version.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Which {
    Rack(Id),
    Device(Id),
    Module(PortRef),
    /// The one large plug of a breakout cable, whose legs are cables of their own in a design.
    Trunk(PortRef),
    Cable(Id),
    /// A power cord is known by what it feeds, drawn or not.
    Cord(PortRef),
}

struct Piece<'a> {
    key: Key,
    which: Which,
    /// The devices it is in or hangs on. A list of one rack has it when it has one of them.
    on: Vec<&'a Device>,
    device: Option<&'a Device>,
    rack: Option<&'a Rack>,
    /// The feet of a run in the wall.
    feet: f64,
    /// Its length is an estimate of NexMap.
    is_estimated: bool,
    /// A cord that the plan counts on and nobody has drawn.
    is_planned: bool,
    /// There by its status, and marked as still to come.
    is_marked: bool,
    is_to_come: bool,
    there: bool,
    /// It is there as another one of its like, which the design had elsewhere or has drawn anew.
    is_reused: bool,
}

/// Whether it is there by its status. It counts for what is being repaired and for what is out of use
/// as well, as nobody has to buy it, and one without a status counts as in use, here as everywhere.
fn is_marked(device: &Device) -> bool {
    !is_to_come(device)
}

fn is_to_come(device: &Device) -> bool {
    device.status == Some(Lifecycle::Planned)
}

/// Whether a cable is pulled into the building: from a patch panel or a rack to an outlet, or from a
/// panel to gear that is in no rack.
fn is_in_wall(ends: &[&Device; 2]) -> bool {
    let is = |a: &Device, b: &Device| {
        let is_outlet = |d: &Device| d.device_type.is_wall_outlet();
        let is_panel = a.device_type == DeviceType::PatchPanel;
        is_outlet(b) && (is_panel || a.ru.is_some()) || is_panel && !is_outlet(b) && b.ru.is_none()
    };
    is(ends[0], ends[1]) || is(ends[1], ends[0])
}

fn pieces<'a>(document: &'a Document, unit: LengthUnit) -> Vec<Piece<'a>> {
    let mut out = Vec::new();
    let one = |key, which, on: Vec<&'a Device>| Piece {
        key,
        which,
        is_marked: on.iter().all(|d| is_marked(d)),
        is_to_come: on.iter().any(|d| is_to_come(d)),
        on,
        device: None,
        rack: None,
        feet: 0.,
        is_estimated: false,
        is_planned: false,
        there: false,
        is_reused: false,
    };
    // A rack has no status of its own, so it goes by what is in it, and an empty one by the design.
    let all_to_come = |gear: &[&Device]| !gear.is_empty() && gear.iter().all(|d| is_to_come(d));
    let whole: Vec<&Device> = document.devices.iter().collect();
    for rack in document.racks.iter() {
        let gear: Vec<&Device> =
            whole.iter().filter(|d| d.rack_id.as_ref() == Some(&rack.id)).copied().collect();
        let to_come = all_to_come(if gear.is_empty() { &whole } else { &gear });
        let key = Key::new(Sort::Rack, RACK, &ordering::rack_name(rack));
        let piece = one(key, Which::Rack(rack.id.clone()), Vec::new());
        out.push(Piece { rack: Some(rack), is_marked: !to_come, is_to_come: to_come, ..piece });
    }
    for device in document.devices.iter() {
        if ordering::is_a_part(device) {
            let text = |t: &Option<String>| t.as_deref().unwrap_or_default().trim().to_owned();
            let (vendor, model) = (text(&device.vendor), text(&device.model));
            let model = if model.is_empty() { ordering::name(device) } else { model };
            let key = Key { vendor, ..Key::new(Sort::Gear, &ordering::kind(device), &model) };
            let piece = one(key, Which::Device(device.id.clone()), vec![device]);
            out.push(Piece { device: Some(device), ..piece });
        }
        for port in &device.interfaces {
            let Some(name) = port.module.as_deref().map(str::trim).filter(|m| !m.is_empty()) else {
                continue;
            };
            let name = fit::Module::find(name).map_or(name, |m| m.name);
            let at = PortRef { device_id: device.id.clone(), iface_id: port.id.clone() };
            out.push(one(Key::new(Sort::Module, MODULE, name), Which::Module(at), vec![device]));
        }
    }
    let mut trunks: HashMap<PortRef, usize> = HashMap::new();
    for cable in document.rack_cables.iter() {
        let Some(facts) = facts(document, cable) else { continue };
        let ends = [&cable.a_end, &cable.b_end];
        let on: Vec<&Device> =
            ends.iter().filter_map(|end| document.devices.get(end.device_id.as_str())).collect();
        let which = match facts.family() {
            Family::Breakout => trunk(document, cable).map(|at| Which::Trunk(at.clone())),
            Family::Power => {
                ends.into_iter().find(|at| is_inlet(document, at)).map(|at| Which::Cord(at.clone()))
            }
            _ => None,
        };
        if let Some(Which::Trunk(at)) = &which {
            // Its legs are one cable.
            if let Some(first) = trunks.get(at).and_then(|i| out.get_mut(*i)) {
                first.on.extend(on);
                continue;
            }
            trunks.insert(at.clone(), out.len());
        }
        let feet = cable.length_ft.filter(|l| l.is_finite() && *l > 0.);
        let in_wall =
            matches!(on.as_slice(), [a, b] if is_in_wall(&[a, b])) && facts.family() != Family::Power;
        let key = if in_wall {
            Key::new(Sort::Wall, WALL, &name_in_list(&facts))
        } else {
            let length = feet.and_then(hundredths);
            let colour =
                Some(colour_name(&cable.color)).filter(|c| *c != "Other").unwrap_or_default().to_owned();
            Key { length, colour, ..Key::new(Sort::Cable, CABLE, &name_in_list(&facts)) }
        };
        let piece = one(key, which.unwrap_or_else(|| Which::Cable(cable.id.clone())), on);
        let (is_marked, is_to_come) = match cable.status {
            Some(Lifecycle::Planned) => (false, true),
            Some(_) => (true, false),
            None => (piece.is_marked, piece.is_to_come),
        };
        let is_estimated = feet.is_some() && cable.is_estimated() == Some(true);
        out.push(Piece { feet: feet.unwrap_or(0.), is_estimated, is_marked, is_to_come, ..piece });
    }
    let mut unnamed: HashMap<&Id, usize> = HashMap::new();
    for cord in each_planned_cord(document, Scope::All, unit) {
        // Drawn, it gets the colour of its kind, and it is to stay on its line then.
        let colour = usual_colours().get("power").map_or("", |hex| colour_name(hex)).to_owned();
        let length = cord.length_ft.and_then(hundredths);
        // Gear that does not say what it is built of has them in the order of its feeds.
        let inlet = cord.inlet.unwrap_or_else(|| {
            let count = unnamed.entry(&cord.device.id).or_default();
            *count += 1;
            Id::from(count.to_string())
        });
        let at = PortRef { device_id: cord.device.id.clone(), iface_id: inlet };
        let key = Key { length, colour, ..Key::new(Sort::Cable, CABLE, &cord.name) };
        let piece = one(key, Which::Cord(at), vec![cord.device]);
        out.push(Piece { is_planned: true, is_estimated: length.is_some(), ..piece });
    }
    out
}

/// How to tell what is there already.
#[derive(Clone, Debug, Default)]
pub enum There {
    /// Everything is to be bought.
    #[default]
    Nothing,
    /// What is not planned, by its status.
    Marked,
    /// What an earlier version had.
    Version { id: Id, name: String, design: Arc<Document> },
}

impl PartialEq for There {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            // What a version holds never changes.
            (Self::Version { id, name, .. }, Self::Version { id: other, name: called, .. }) => {
                (id, name) == (other, called)
            }
            _ => std::mem::discriminant(self) == std::mem::discriminant(other),
        }
    }
}

/// Whether a piece is the very one of the version before: nothing was changed but what is written
/// down about it.
fn is_the_same(now: &Piece, then: &Piece) -> bool {
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    // Filled in later, it is still the same thing.
    let fits = |a: &Option<String>, b: &Option<String>| {
        let text = |t: &Option<String>| t.as_deref().unwrap_or_default().trim().to_lowercase();
        let (a, b) = (text(a), text(b));
        a.is_empty() || b.is_empty() || a == b
    };
    match (now.device, then.device) {
        (Some(now), Some(then)) => {
            now.device_type == then.device_type
                && fits(&now.vendor, &then.vendor)
                && fits(&now.model, &then.model)
        }
        _ => {
            let length = |piece: &Piece| piece.key.length.filter(|_| !piece.is_planned);
            let as_long = length(now).zip(length(then)).is_none_or(|(a, b)| a == b);
            let is_planned = now.is_planned || then.is_planned;
            as_long && (is_planned || same(&now.key.model, &then.key.model))
        }
    }
}

fn find_there(now: &mut [Piece], there: &There, unit: LengthUnit) {
    let design = match there {
        There::Nothing => return,
        There::Marked => return now.iter_mut().for_each(|p| p.there = p.is_marked),
        There::Version { design, .. } => design,
    };
    // What was still to come in that version was not there either.
    let then: Vec<Piece> = pieces(design, unit).into_iter().filter(|p| !p.is_to_come).collect();
    let by_id: HashMap<&Which, usize> = then.iter().enumerate().map(|(i, p)| (&p.which, i)).collect();
    let mut taken = HashSet::new();
    for piece in now.iter_mut() {
        if let Some(i) = by_id.get(&piece.which).filter(|i| is_the_same(piece, &then[**i])) {
            piece.there = taken.insert(*i);
        }
    }
    // A cable drawn anew, or a switch that took the place of its like, is the old one again.
    let mut left: HashMap<(&Key, u64), usize> = HashMap::new();
    let what = |piece: &Piece| (hundredths(piece.feet)).unwrap_or(0);
    for (_, piece) in then.iter().enumerate().filter(|(i, _)| !taken.contains(i)) {
        *left.entry((&piece.key, what(piece))).or_default() += 1;
    }
    for piece in now.iter_mut().filter(|p| !p.there) {
        if let Some(count) = left.get_mut(&(&piece.key, what(piece))).filter(|n| **n > 0) {
            (*count, piece.there, piece.is_reused) = (*count - 1, true, true);
        }
    }
}

/// One line of what to buy. Amounts are pieces, and feet for cable in the wall.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub key: Key,
    pub needed: f64,
    /// How much of that is there already.
    pub there: f64,
    /// How many things of the design it stands for.
    pub pieces: usize,
    pub pieces_there: usize,
    /// Runs in the wall whose length nobody knows, which are not in the feet.
    pub unmeasured: usize,
    /// Those whose length is an estimate of NexMap.
    pub estimated: usize,
    /// Cords that nobody has drawn yet.
    pub planned: usize,
    pub have: Option<f64>,
    pub spare: Option<f64>,
    pub note: String,
    /// Where what was typed for it is kept.
    pub purchase: Option<Id>,
    /// Nothing in the design is on it any more.
    pub is_gone: bool,
    /// Gear whose model somebody has said. Otherwise `model` is what the list calls it.
    pub has_model: bool,
    pub watts: f64,
    pub weight_kg: f64,
    /// Only when every piece of it has a price.
    pub price_usd: Option<f64>,
}

impl Line {
    fn new(key: Key) -> Self {
        Self {
            key,
            needed: 0.,
            there: 0.,
            pieces: 0,
            pieces_there: 0,
            unmeasured: 0,
            estimated: 0,
            planned: 0,
            have: None,
            spare: None,
            note: String::new(),
            purchase: None,
            is_gone: false,
            has_model: false,
            watts: 0.,
            weight_kg: 0.,
            price_usd: None,
        }
    }

    /// What is left to order: never less than nothing, and nothing for what has left the design.
    pub fn to_order(&self) -> f64 {
        if self.is_gone {
            return 0.;
        }
        let wanted = self.needed - self.there + self.spare.unwrap_or(0.) - self.have.unwrap_or(0.);
        wanted.max(0.)
    }

    /// What is not there yet, and has to be brought along, from a shelf or from a shop.
    pub fn to_bring(&self) -> f64 {
        if self.is_gone { 0. } else { (self.needed - self.there).max(0.) }
    }

    /// How much of that lies in stock.
    pub fn from_stock(&self) -> f64 {
        self.have.unwrap_or(0.).clamp(0., self.to_bring())
    }

    pub fn is_by_length(&self) -> bool {
        self.key.sort == Sort::Wall
    }

    /// An amount of it: "3", or "596 m".
    pub fn amount(&self, amount: f64, unit: LengthUnit) -> String {
        if self.is_by_length() { unit.text(amount) } else { amount.to_string() }
    }

    /// "Cisco C9200L-48P", or "Patch cable, Cat 6A, 1 m, blue".
    pub fn name(&self, unit: LengthUnit) -> String {
        let Key { vendor, model, colour, .. } = &self.key;
        match self.key.sort {
            Sort::Cable => {
                let length = match self.key.length_ft() {
                    Some(feet) => format!(", {}", unit.text(feet)),
                    // A cord that nobody can plug in says so in its name.
                    None if model.contains("length not known") => String::new(),
                    None => ", length not known".to_owned(),
                };
                let colour =
                    if colour.is_empty() { String::new() } else { format!(", {}", colour.to_lowercase()) };
                format!("{model}{length}{colour}")
            }
            _ => format!("{vendor} {model}").trim().to_owned(),
        }
    }

    /// What has to be said of it beside its numbers.
    pub fn remark(&self) -> String {
        let mut out = Vec::new();
        if self.is_gone {
            out.push("no longer in the design".to_owned());
        }
        if self.key.sort == Sort::Rack && !self.is_gone {
            out.push("rails and screws are not counted".to_owned());
        }
        if self.is_by_length() && self.pieces > 0 {
            out.push(plural(self.pieces, "run"));
        }
        if self.unmeasured > 0 {
            out.push(format!("{} without a length", self.unmeasured));
        }
        match self.estimated {
            0 => {}
            n if n == self.pieces => out.push("length estimated".into()),
            n => out.push(format!("{n} with an estimated length")),
        }
        match self.planned {
            0 => {}
            n if n == self.pieces => out.push("not drawn yet".into()),
            n => out.push(format!("{n} not drawn yet")),
        }
        out.join(", ")
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Buying {
    pub lines: Vec<Line>,
    /// The gear among it, without racks, modules, cables and lines of one's own.
    pub quantity: usize,
    pub watts: f64,
    pub weight_kg: f64,
    /// The sum of the prices there are, and how much of the gear has one.
    pub price_usd: f64,
    pub priced: usize,
    /// Things of the project that stand outside what the list covers.
    pub elsewhere: usize,
    /// What counts as there and why: "12 lines, 41 pieces are there already, as in “As found”."
    pub there: Option<String>,
    /// Devices that count as there only because nobody has said a status.
    pub unsaid: Vec<Id>,
    /// Cables without a length that NexMap can estimate.
    pub to_estimate: usize,
    /// What is on no line, and has to be said beside the list.
    pub left_out: Vec<String>,
}

impl Buying {
    /// What paper says of the cables in the list, if there are any.
    pub fn about_colours(&self) -> Option<&'static str> {
        let has_one = |l: &Line| l.key.sort == Sort::Cable && !l.is_gone;
        self.lines.iter().any(has_one).then_some(USUAL_ONES)
    }

    /// The pieces on it, runs in the wall and own lines among them.
    pub fn pieces(&self) -> usize {
        self.lines.iter().map(|l| l.pieces).sum()
    }
}

/// The list for a scope. Stock is kept for the project as a whole, so what somebody typed, their own
/// lines and what is left to order are only told of all racks.
pub fn buying(document: &Document, scope: Scope, there: &There, unit: LengthUnit) -> Buying {
    let covers = |device: &Device| scope.has(document, device);
    let mut all = pieces(document, unit);
    find_there(&mut all, there, unit);
    let unsaid = all.iter().filter_map(|p| p.device.filter(|d| covers(d) && d.status.is_none()));
    let unsaid: Vec<Id> = unsaid.filter(|_| *there == There::Marked).map(|d| d.id.clone()).collect();
    let mut reused = 0;
    let mut out = Buying::default();
    let mut lines: BTreeMap<Key, Line> = BTreeMap::new();
    let mut prices: HashMap<Key, (f64, usize)> = HashMap::new();
    let is_here = |p: &&Piece| {
        p.on.iter().any(|d| covers(d)) || p.rack.is_some_and(|rack| scope.covers(document, &rack.id))
    };
    for piece in all.iter().filter(is_here) {
        let line = lines.entry(piece.key.clone()).or_insert_with(|| Line::new(piece.key.clone()));
        let amount = if line.is_by_length() { piece.feet } else { 1. };
        line.needed += amount;
        line.pieces += 1;
        if piece.there {
            line.there += amount;
            line.pieces_there += 1;
            reused += usize::from(piece.is_reused);
        }
        line.unmeasured += usize::from(line.is_by_length() && piece.feet == 0.);
        line.estimated += usize::from(piece.is_estimated);
        line.planned += usize::from(piece.is_planned);
        if let Some(device) = piece.device {
            let (watts, weight_kg) = (figure(device.watts), figure(device.weight_kg));
            (line.watts, line.weight_kg) = (line.watts + watts, line.weight_kg + weight_kg);
            (out.watts, out.weight_kg) = (out.watts + watts, out.weight_kg + weight_kg);
            out.quantity += 1;
            line.has_model |= device.model.as_deref().is_some_and(|m| !m.trim().is_empty());
            let price = device.price_usd.filter(|p| *p == 0.).or_else(|| positive(device.price_usd));
            if let Some(price) = price {
                let sum = prices.entry(piece.key.clone()).or_default();
                (sum.0, sum.1) = (sum.0 + price, sum.1 + 1);
                (out.price_usd, out.priced) = (out.price_usd + price, out.priced + 1);
            }
        }
    }
    for (key, (sum, count)) in prices {
        let whole = lines.get_mut(&key).filter(|line| line.pieces == count);
        whole.into_iter().for_each(|line| line.price_usd = Some(sum));
    }
    let mut own = Vec::new();
    if scope == Scope::All {
        for bought in document.purchases.iter() {
            let known = |amount: Option<f64>| amount.filter(|a| a.is_finite() && *a >= 0.);
            let is_own = bought.own == Some(true);
            let mut key = Key::of(bought);
            if is_own {
                key = Key::new(Sort::Own, "", bought.name.as_deref().unwrap_or_default());
            }
            let fresh = || Line { is_gone: !is_own, ..Line::new(key.clone()) };
            let line = if is_own {
                own.push(fresh());
                own.last_mut()
            } else {
                Some(lines.entry(key.clone()).or_insert_with(fresh))
            };
            // The first of two for one line counts, as it is the one that is written to.
            let Some(line) = line.filter(|l| l.purchase.is_none()) else { continue };
            line.purchase = Some(bought.id.clone());
            (line.have, line.spare) = (known(bought.have), known(bought.spare));
            line.note = bought.note.clone().unwrap_or_default();
            if is_own {
                line.needed = known(bought.quantity).unwrap_or(0.);
            }
        }
    }
    // What has to be got comes before what is there. Stock does not move a line, as somebody types it.
    let (there_already, rest): (Vec<_>, Vec<_>) =
        lines.into_values().partition(|l| l.pieces > 0 && l.pieces_there == l.pieces);
    out.lines = rest.into_iter().chain(there_already).chain(own).collect();
    out.there = in_words(&out.lines, there, reused, unsaid.len());
    out.unsaid = unsaid;
    let fleet = Fleet::new(document);
    let lengths = Lengths::new(&fleet, unit);
    let on = |end: &PortRef| document.devices.get(end.device_id.as_str()).is_some_and(covers);
    let missing = document.rack_cables.iter().filter(|c| c.length_ft.is_none());
    out.to_estimate = missing
        .filter(|c| (on(&c.a_end) || on(&c.b_end)) && lengths.between(&c.a_end, &c.b_end).is_some())
        .count();
    (out.elsewhere, out.left_out) = crate::schedules::outside(document, scope);
    out
}

/// Said once of all the cables of a list, as most have the kind and the colour that go with their ports.
pub const USUAL_ONES: &str =
    "Where nobody chose the kind or the colour of a cable, NexMap takes the usual one for its ports.";

fn in_words(lines: &[Line], there: &There, reused: usize, unsaid: usize) -> Option<String> {
    let why = match there {
        There::Nothing => return None,
        There::Marked => "as they are not planned".to_owned(),
        There::Version { name, .. } => format!("as in the version “{name}”"),
    };
    let pieces: usize = lines.iter().map(|l| l.pieces_there).sum();
    let on = lines.iter().filter(|l| l.pieces_there > 0).count();
    let mut out = match pieces {
        0 if matches!(there, There::Marked) => "Nothing is there already: all of it is planned.".to_owned(),
        0 => format!("Nothing is there already: nothing is {why}."),
        1 if matches!(there, There::Marked) => {
            "1 piece counts as there already, as it is not planned.".into()
        }
        1 => format!("1 piece counts as there already, {why}."),
        n => format!("{n} pieces on {} count as there already, {why}.", plural(on, "line")),
    };
    if reused > 0 {
        let is = if reused == 1 { "is one" } else { "are ones" };
        out +=
            &format!(" {reused} of them {is} of the same sort that the design no longer has where it was.");
    }
    // What is new and has no status yet is what one would order, so that comes first.
    Some(match unsaid {
        0 => out,
        1 => format!("1 thing without a status counts as there. {out}"),
        n => format!("{n} things without a status count as there. {out}"),
    })
}

/// Says of these that they are planned, where nobody has said a status. Returns of how many.
pub fn mark_as_planned(document: &mut Document, devices: &[Id]) -> usize {
    let mut count = 0;
    for id in devices {
        let is_open = document.devices.get(id.as_str()).is_some_and(|d| d.status.is_none());
        if is_open {
            document.devices.update(id.as_str(), |d| d.status = Some(Lifecycle::Planned));
            count += 1;
        }
    }
    count
}

/// The column of a line that somebody types in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typed {
    /// These two are only for a line of one's own.
    Name,
    Needed,
    Have,
    Spare,
    Note,
}

impl Typed {
    pub fn is_for(self, line: &Line) -> bool {
        !matches!(self, Self::Name | Self::Needed) || line.key.sort == Sort::Own
    }
}

/// The most anybody buys of one thing. More is a slip of the keyboard.
const MOST: f64 = 1_000_000.;

/// Whether somebody typed what is a thousand in one country and one in the next: "1,500".
pub fn is_unclear(text: &str) -> bool {
    let number = text.trim_end_matches(|c: char| c.is_alphabetic() || c.is_whitespace());
    read_number(number, false).is_none() && read_number(number, true).is_some()
}

/// "1000", "1,000", "1.000", "1 000" and "1'000" are a thousand, "1,5" and "1.5" one and a half. Where
/// three digits follow the only comma or point, either can be meant, unless it has to be `whole`.
fn read_number(text: &str, whole: bool) -> Option<f64> {
    let is_space = |c: char| c.is_whitespace() || matches!(c, '\'' | '’');
    let is_group = |t: &str| t.len() == 3 && t.bytes().all(|b| b.is_ascii_digit());
    let is_first = |t: &str| (1..=3).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit());
    // All of a number in groups of three, whatever stands between them.
    let grouped = |t: &str, between: &dyn Fn(char) -> bool| -> Option<String> {
        let mut parts = t.split(between);
        let first = parts.next()?;
        let rest: Vec<&str> = parts.collect();
        let fits =
            rest.is_empty() || is_first(first) && !first.starts_with('0') && rest.iter().all(|g| is_group(g));
        fits.then(|| first.to_owned() + &rest.concat())
    };
    let signs: Vec<(usize, char)> = text.char_indices().filter(|(_, c)| matches!(c, ',' | '.')).collect();
    let (body, decimals) = match signs.as_slice() {
        [] => (grouped(text, &is_space)?, None),
        [.., (at, last)] => {
            let (before, after) = (&text[..*at], &text[at + 1..]);
            let same = signs.iter().filter(|(_, c)| c == last).count();
            let other = signs.iter().any(|(_, c)| c != last);
            let has_space = before.contains(is_space);
            if same > 1 {
                // The same sign twice only parts groups.
                (grouped(text, &|c| c == *last).filter(|_| !other)?, None)
            } else if other {
                (grouped(before, &|c| matches!(c, ',' | '.') && c != *last)?, Some(after))
            } else if is_group(after) && is_first(before) && !before.starts_with('0') && !has_space {
                if !whole {
                    return None;
                }
                (format!("{before}{after}"), None)
            } else {
                (grouped(before, &is_space)?, Some(after))
            }
        }
    };
    let digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    if !digits(&body) || !decimals.is_none_or(digits) {
        return None;
    }
    format!("{body}.{}", decimals.unwrap_or("0")).parse().ok()
}

/// What somebody typed as an amount: nothing at all, or a number. `None` for what is neither.
fn read_amount(text: &str, line: &Line, unit: LengthUnit) -> Option<Option<f64>> {
    if text.is_empty() {
        return Some(None);
    }
    let text = text.strip_suffix(unit.short()).unwrap_or(text).trim();
    let is_whole = !line.is_by_length() && line.key.sort != Sort::Own;
    let amount = read_number(text, is_whole)?;
    let amount = Some(amount).filter(|n| (0. ..=MOST).contains(n))?;
    if line.is_by_length() {
        return Some(Some(unit.to_feet(amount)));
    }
    // Half a switch is a slip. Tape by the metre is not.
    (amount.fract() == 0. || line.key.sort == Sort::Own).then_some(Some(amount))
}

/// Writes down what somebody typed in a line. One that says nothing any more is forgotten. Whether it
/// could be read.
pub fn write(document: &mut Document, line: &Line, what: Typed, text: &str, unit: LengthUnit) -> bool {
    let text = text.trim();
    let is_text = matches!(what, Typed::Name | Typed::Note);
    let Some(amount) = (if is_text { Some(None) } else { read_amount(text, line, unit) }) else {
        return false;
    };
    if what == Typed::Name && text.is_empty() {
        return false;
    }
    let text = Some(text.to_owned()).filter(|t| !t.is_empty());
    // Somebody may type faster than the list is made anew, so the design is asked and not the line.
    let known = line.purchase.clone().filter(|id| document.purchases.contains(id.as_str()));
    let same = |p: &&Purchase| p.own != Some(true) && Key::of(p) == line.key;
    let id = match known.or_else(|| document.purchases.iter().find(same).map(|p| p.id.clone())) {
        Some(id) => id,
        None if line.key.sort == Sort::Own => return true,
        None => {
            let new = line.key.purchase();
            let id = new.id.clone();
            document.purchases.insert(new);
            id
        }
    };
    let says_nothing = document.purchases.update(id.as_str(), |own| {
        match what {
            Typed::Name => own.name = text,
            Typed::Note => own.note = text,
            Typed::Needed => own.quantity = amount,
            Typed::Have => own.have = amount,
            Typed::Spare => own.spare = amount,
        }
        own.own != Some(true) && own.have.is_none() && own.spare.is_none() && own.note.is_none()
    });
    if says_nothing == Some(true) {
        document.purchases.remove(id.as_str());
    }
    true
}

/// Adds a line for what the design cannot know.
pub fn add_line(document: &mut Document, name: &str) -> Id {
    let line = Purchase { own: Some(true), name: Some(name.trim().to_owned()), ..Purchase::new() };
    let id = line.id.clone();
    document.purchases.insert(line);
    id
}

#[cfg(test)]
mod tests;
