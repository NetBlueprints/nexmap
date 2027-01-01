//! A design by site: which devices are in which site, building, floor or room, how
//! those are joined, and tidying the drawing so that each stands on its own.

mod arrange;
#[doc(hidden)]
pub mod example;
mod shelves;

use std::collections::{HashMap, HashSet};

use nexmap_engine::topology::is_parked;
use nexmap_model::{Device, DeviceType, Document, Id, Location, LocationKind, ObjectContent, Point, Rect};

pub(crate) use arrange::OUR_ZONE;
pub use arrange::{Arranged, Plan, arrange, is_site_zone};

use crate::{
    colour::{location_chain, location_path},
    places::Located,
    text::natural_cmp,
};

/// How finely a design is split.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Level {
    #[default]
    Site,
    Building,
    Floor,
    Room,
}

impl Level {
    pub const ALL: [Self; 4] = [Self::Site, Self::Building, Self::Floor, Self::Room];

    /// Such as "building".
    pub fn one(self) -> &'static str {
        match self {
            Self::Site => "site",
            Self::Building => "building",
            Self::Floor => "floor",
            Self::Room => "room",
        }
    }

    pub fn many(self) -> &'static str {
        match self {
            Self::Site => "sites",
            Self::Building => "buildings",
            Self::Floor => "floors",
            Self::Room => "rooms",
        }
    }

    /// What a place in words says at this level: "Head Office, First, Room 12" is of the site
    /// "Head Office".
    fn of_words(self, text: &str) -> &str {
        let parts = match self {
            Self::Site | Self::Building => 1,
            Self::Floor => 2,
            Self::Room => return text,
        };
        let end = text.match_indices(',').nth(parts - 1).map_or(text.len(), |(at, _)| at);
        Some(text[..end].trim()).filter(|t| !t.is_empty()).unwrap_or(text)
    }

    /// Whether a place of this kind is split further by this level.
    fn holds(self, kind: &LocationKind) -> bool {
        let depth = match kind {
            LocationKind::Site => 0,
            LocationKind::Building => 1,
            LocationKind::Floor => 2,
            LocationKind::Room => 3,
            _ => return false,
        };
        depth <= self as usize
    }
}

/// What stands together: the devices of one site, or those in no place.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// Stays the same between edits. Empty for what is in no place.
    pub key: String,
    pub name: String,
    /// In document order. Only what is on the diagram.
    pub devices: Vec<Id>,
}

impl Group {
    pub fn has_place(&self) -> bool {
        !self.key.is_empty()
    }
}

/// Two groups with links between them.
#[derive(Clone, Debug, PartialEq)]
pub struct Tie {
    /// By place in [`Split::groups`], the lower first.
    pub ends: (usize, usize),
    pub links: Vec<Id>,
}

/// A design split by place. Every device on the diagram is in exactly one group.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Split {
    /// In the order of the list of places. What is in no place comes last.
    pub groups: Vec<Group>,
    /// In the order of their ends.
    pub ties: Vec<Tie>,
    of: HashMap<Id, usize>,
}

/// What the outermost places of a design are called: "site" where each is one, or else "place".
pub fn word_for_places(document: &Document) -> &'static str {
    let mut tops = document.locations.iter().filter(|l| l.parent_id.is_none()).peekable();
    let all = tops.peek().is_some() && tops.all(|l| l.kind == LocationKind::Site);
    if all { "site" } else { "place" }
}

/// A group's own name, and what it is in: "Room 4" and "HQ/Floor 1".
pub fn name_and_way(document: &Document, group: &Group) -> (String, String) {
    let place = group.key.strip_prefix("place:").and_then(|id| document.locations.get(id));
    let own = match place {
        Some(place) => group.name.strip_suffix(place.name.trim()).map(|way| (place.name.trim(), way)),
        None => group.name.rsplit_once(',').map(|(way, own)| (own.trim(), way)),
    };
    let (own, way) = own.filter(|(own, _)| !own.is_empty()).unwrap_or((&group.name, ""));
    (own.to_owned(), way.trim_end_matches('/').trim().to_owned())
}

/// The name for what is in no place.
pub const NO_PLACE: &str = "Without a place";

/// Splits what is on the diagram. Where a device stands on a floor plan counts first, then its own
/// place, that of its rack, and what is written in words. One that stands higher up than the level asked
/// for, such as in a site when splitting by floor, is with that higher place.
pub fn split(document: &Document, level: Level) -> Split {
    split_where(document, level, |d| !is_parked(d))
}

/// The same, for some of the devices.
pub fn split_where(document: &Document, level: Level, takes_part: impl Fn(&Device) -> bool) -> Split {
    // Places have to be looked up for each device, and many devices share one.
    let mut known: HashMap<&Id, Option<&Location>> = HashMap::new();
    let mut of_place = |id: &Id| -> Option<String> {
        let found = match document.locations.get(id.as_str()) {
            Some(place) => *known.entry(&place.id).or_insert_with(|| {
                let chain = location_chain(document, id);
                chain.iter().rfind(|l| level.holds(&l.kind)).or(chain.first()).copied()
            }),
            None => None,
        };
        found.map(|l| format!("place:{}", l.id))
    };
    let mut by_name: HashMap<String, Option<&Id>> = HashMap::new();
    for l in document.locations.iter() {
        by_name.entry(l.name.trim().to_lowercase()).and_modify(|id| *id = None).or_insert(Some(&l.id));
    }
    let mut members: HashMap<String, Vec<Id>> = HashMap::new();
    let mut written: Vec<(String, String)> = Vec::new();
    let located = Located::of(document);
    for d in document.devices.iter().filter(|d| takes_part(d)) {
        let rack = d.rack_id.as_ref().and_then(|id| document.racks.get(id.as_str()));
        let place = located.at(&d.id).or(d.location_id.as_ref()).and_then(&mut of_place);
        let place = place.or_else(|| of_place(rack?.location_id.as_ref()?));
        let key = place.or_else(|| {
            let written_on = [d.location.as_deref(), rack.and_then(|r| r.site.as_deref())];
            let text = written_on.into_iter().flatten().map(str::trim).find(|t| !t.is_empty())?;
            if let Some(Some(id)) = by_name.get(&text.to_lowercase()) {
                return of_place(id);
            }
            let text = level.of_words(text);
            let same = text.to_lowercase();
            if let Some(Some(id)) = by_name.get(&same) {
                return of_place(id);
            }
            let key = format!("text:{same}");
            if !members.contains_key(&key) {
                written.push((key.clone(), text.to_owned()));
            }
            Some(key)
        });
        members.entry(key.unwrap_or_default()).or_default().push(d.id.clone());
    }

    let mut groups = Vec::with_capacity(members.len());
    // As the tree of places has them, so that a person can put them in order.
    for row in crate::places::tree(document, &HashSet::new()) {
        let key = format!("place:{}", row.id);
        if let Some(devices) = members.remove(&key) {
            let name = name_of(document, &row.id, level);
            groups.push(Group { key, name, devices });
        }
    }
    written.sort_by(|a, b| natural_cmp(&a.1, &b.1));
    for (key, name) in written {
        if let Some(devices) = members.remove(&key) {
            groups.push(Group { key, name, devices });
        }
    }
    if let Some(devices) = members.remove("") {
        groups.push(Group { key: String::new(), name: NO_PLACE.into(), devices });
    }
    let of: HashMap<Id, usize> =
        groups.iter().enumerate().flat_map(|(i, g)| g.devices.iter().map(move |d| (d.clone(), i))).collect();
    let mut ties: HashMap<(usize, usize), Vec<Id>> = HashMap::new();
    for l in document.links.iter() {
        if let (Some(&a), Some(&b)) = (of.get(&l.source_id), of.get(&l.target_id))
            && a != b
        {
            ties.entry((a.min(b), a.max(b))).or_default().push(l.id.clone());
        }
    }
    let mut ties: Vec<Tie> = ties.into_iter().map(|(ends, links)| Tie { ends, links }).collect();
    ties.sort_by_key(|t| t.ends);
    Split { groups, ties, of }
}

/// A site by its name, and anything smaller with what it is in.
fn name_of(document: &Document, id: &Id, level: Level) -> String {
    let name = document.locations.get(id.as_str()).map_or("", |l| l.name.trim());
    if name.is_empty() {
        return "Unnamed".into();
    }
    let up = crate::places::parent(document, id).map(|up| location_path(document, up));
    match up.filter(|up| level != Level::Site && !up.is_empty()) {
        Some(up) => format!("{up}/{name}"),
        None => name.into(),
    }
}

impl Split {
    /// Which group a device is in.
    pub fn of(&self, device: &Id) -> Option<usize> {
        self.of.get(device).copied()
    }

    /// The groups that are places. With fewer than two, there is nothing to keep apart.
    pub fn places(&self) -> usize {
        self.groups.iter().filter(|g| g.has_place()).count()
    }

    pub fn position(&self, key: &str) -> Option<usize> {
        self.groups.iter().position(|g| g.key == key)
    }

    /// The groups joined to one, each with how many links, the best joined first.
    pub fn neighbours(&self, group: usize) -> Vec<(usize, usize)> {
        let far = |t: &Tie| match t.ends {
            (a, b) if a == group => Some(b),
            (a, b) if b == group => Some(a),
            _ => None,
        };
        let mut near: Vec<(usize, usize)> =
            self.ties.iter().filter_map(|t| Some((far(t)?, t.links.len()))).collect();
        near.sort_by_key(|(i, n)| (std::cmp::Reverse(*n), *i));
        near
    }

    /// The order to draw groups in, from the top: providers, the places, and the rest.
    fn order(&self, document: &Document) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.groups.len()).collect();
        let outside = |g: &Group| {
            let provider = |id: &Id| {
                let kind = document.devices.get(id.as_str()).map(|d| &d.device_type);
                matches!(kind, Some(DeviceType::Isp | DeviceType::Cloud | DeviceType::InternetGateway))
            };
            !g.has_place() && g.devices.iter().all(provider)
        };
        order.sort_by_key(|&i| !outside(&self.groups[i]));
        order
    }
}

/// An overview of a split: a card for each group, and lines between them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overview {
    /// One for each group, in the same order.
    pub cards: Vec<Rect>,
    /// The way of each tie, in the same order.
    pub lines: Vec<Vec<Point>>,
    /// Where on its line the number of links of each tie is written.
    pub counts: Vec<Point>,
    pub bounds: Rect,
}

/// The size of a card on the overview.
pub const CARD: (f64, f64) = (232., 104.);

/// Lays out cards for the groups of a split. Nothing in the design moves.
pub fn overview(document: &Document, split: &Split) -> Overview {
    let order = split.order(document);
    let mut place = vec![0; order.len()];
    order.iter().enumerate().for_each(|(at, &group)| place[group] = at);
    let blocks: Vec<shelves::Block> = order
        .iter()
        .map(|&i| shelves::Block {
            width: CARD.0,
            height: CARD.1,
            alone: !split.groups[i].has_place() && place[i] == 0 && order.len() > 1,
        })
        .collect();
    // A place with links to many others is the stem of a tree: they share its line as
    // far as they go the same way. The rest leave a card side by side.
    const STEM: usize = 3;
    let mut ties = vec![0_usize; order.len()];
    for t in &split.ties {
        ties[t.ends.0] += 1;
        ties[t.ends.1] += 1;
    }
    let stem = |t: &Tie| {
        let (a, b) = t.ends;
        let more = if ties[a] >= ties[b] { a } else { b };
        (ties[more] >= STEM).then_some(more)
    };
    let lines: Vec<usize> =
        split.ties.iter().enumerate().map(|(i, t)| stem(t).unwrap_or(order.len() + i)).collect();
    let mut leaving: Vec<Vec<usize>> = vec![Vec::new(); order.len()];
    for (t, line) in split.ties.iter().zip(&lines) {
        for end in [t.ends.0, t.ends.1] {
            if !leaving[end].contains(line) {
                leaving[end].push(*line);
            }
        }
    }
    let end = |group: usize, line: usize| {
        let own = &leaving[group];
        let turn = own.iter().position(|l| *l == line).unwrap_or(0) + 1;
        let across = (CARD.0 * turn as f64 / (own.len() + 1) as f64).round();
        shelves::End {
            block: place[group],
            up: vec![(across, 0.)],
            down: vec![(across, CARD.1)],
            shut: (false, false),
        }
    };
    let wires: Vec<(shelves::End, shelves::End)> = split
        .ties
        .iter()
        .zip(&lines)
        .map(|(t, line)| {
            // The far end last, where the number of links is written.
            let (a, b) = if *line == t.ends.1 { (t.ends.1, t.ends.0) } else { t.ends };
            (end(a, *line), end(b, *line))
        })
        .collect();
    let room = shelves::Room { across: 72., down: 60., shape: 2.8 };
    let laid = shelves::lay_out(&blocks, &wires, |tie| lines[tie], room);
    let cards: Vec<Rect> = place
        .iter()
        .map(|&at| Rect { x: laid.corners[at].x, y: laid.corners[at].y, width: CARD.0, height: CARD.1 })
        .collect();
    let points = laid.ways.iter().flatten().map(|p| Rect { x: p.x, y: p.y, width: 0., height: 0. });
    let bounds = cards.iter().copied().chain(points).reduce(|a, b| a.union(&b)).unwrap_or_default();
    Overview { cards, counts: counts(&laid.ways), lines: laid.ways, bounds }
}

/// A place on each line for a number: on the last part, which it shares with no other.
fn counts(lines: &[Vec<Point>]) -> Vec<Point> {
    let middle = |a: &Point, b: &Point| Point { x: a.x.midpoint(b.x), y: a.y.midpoint(b.y) };
    lines
        .iter()
        .map(|line| match line.as_slice() {
            [.., a, b] => middle(a, b),
            _ => Point::default(),
        })
        .collect()
}

/// The notes, zones and pictures that go with some devices: a zone with only these in
/// it, a note that points at one of them, and what lies among them.
pub fn belongings(document: &Document, devices: &HashSet<Id>) -> HashSet<Id> {
    let boxes: Vec<(bool, Rect)> = document
        .devices
        .iter()
        .filter(|d| !is_parked(d))
        .map(|d| (devices.contains(&d.id), d.bounds()))
        .collect();
    let own = boxes.iter().filter(|(own, _)| *own).map(|(_, b)| *b);
    let Some(area) = own.reduce(|a, b| a.union(&b)) else { return HashSet::new() };
    let near =
        Rect { x: area.x - 80., y: area.y - 80., width: area.width + 160., height: area.height + 160. };
    let among = |r: Rect| {
        let c = r.center();
        if !near.contains(c) {
            return false;
        }
        // Where sites lie among each other, it goes with the nearest device.
        let far = |b: &Rect| (b.center().x - c.x).hypot(b.center().y - c.y);
        boxes.iter().min_by(|a, b| far(&a.1).total_cmp(&far(&b.1))).is_some_and(|(own, _)| *own)
    };
    let objects = document.objects.iter().filter(|o| o.is_on_diagram());
    objects
        .filter(|o| match &o.content {
            ObjectContent::Shape { .. } => {
                let zone = o.bounds();
                let mut held = boxes.iter().filter(|(_, b)| zone.contains(b.center())).peekable();
                if held.peek().is_none() { among(zone) } else { held.all(|(own, _)| *own) }
            }
            ObjectContent::Text { anchor: Some(nexmap_model::Anchor::Device { id }), .. }
                if document.devices.contains(id.as_str()) =>
            {
                devices.contains(id)
            }
            _ => among(o.bounds()),
        })
        .map(|o| o.id.clone())
        .collect()
}

#[cfg(test)]
mod tests;
