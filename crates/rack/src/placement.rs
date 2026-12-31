//! Where gear fits: collisions by face, half, depth and rail, the nearest free
//! slot, moves between racks, and what stands in the way.

use std::collections::HashSet;

use nexmap_model::{Device, Document, Id, Mount, PowerFeed, Rack};

use crate::{
    Fleet,
    catalogue::Gear,
    gear::{
        Feed, Names, Side, Width, feed_of_source, has_slot, home_layer, is_full_depth, is_pdu,
        is_transfer_switch, positive, span_of,
    },
    mounting::{BRACKET_UNITS, bracket},
};

/// Whether a unit takes rack units or hangs on the side rail.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Fixing {
    #[default]
    Rack,
    /// Takes no rack units. Each face has a left and a right channel.
    Rail,
}

/// A place in a rack.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    /// Lowest unit taken, counting from 1 at the bottom.
    pub ru: i32,
    pub span: i32,
    pub fixing: Fixing,
    pub side: Side,
    pub width: Width,
    /// Fills the rack from front to rear, unless measured depths say otherwise.
    pub full_depth: bool,
    pub depth_mm: Option<f64>,
}

impl Slot {
    /// A full-width, full-depth slot on the front.
    pub fn new(ru: i32, span: i32) -> Self {
        Self {
            ru,
            span,
            fixing: Fixing::Rack,
            side: Side::Front,
            width: Width::Full,
            full_depth: true,
            depth_mm: None,
        }
    }

    /// Where a device sits, with the defaults older files rely on.
    pub fn of(device: &Device) -> Self {
        Self {
            ru: device.ru.unwrap_or(1),
            span: span_of(device),
            fixing: if device.mount == Some(Mount::Rail) { Fixing::Rail } else { Fixing::Rack },
            side: Side::of(device.side.as_ref()),
            width: Width::of(device.bay.as_ref()),
            full_depth: is_full_depth(&device.device_type),
            depth_mm: positive(device.depth_mm),
        }
    }

    /// Highest unit taken.
    pub fn top(&self) -> i64 {
        i64::from(self.ru) + i64::from(self.span) - 1
    }

    /// The rail channel. Older files did not name one, which means the right.
    pub fn channel(&self) -> Width {
        if self.width == Width::Left { Width::Left } else { Width::Right }
    }

    /// "U20", or "U20–U21".
    pub fn units(&self) -> String {
        if self.span > 1 { format!("U{}–U{}", self.ru, self.top()) } else { format!("U{}", self.ru) }
    }

    /// "U20 · front · left half", or "U1–U42 · rear · right rail".
    pub fn describe(&self) -> String {
        let across = match (self.fixing, self.width) {
            (Fixing::Rail, _) => format!("{} rail", self.channel()),
            (_, Width::Full) => "full width".into(),
            (_, half) => format!("{half} half"),
        };
        format!("{} · {} · {across}", self.units(), self.side)
    }

    /// Whether the two take any unit in common.
    pub fn shares_units(&self, other: &Self) -> bool {
        i64::from(self.ru) <= other.top() && i64::from(other.ru) <= self.top()
    }

    /// Whether the two take the same space. `rack_depth` lets measured units
    /// share a unit from front and rear when they fit together.
    pub fn collides(&self, other: &Self, rack_depth: Option<f64>) -> bool {
        if !self.shares_units(other) {
            return false;
        }
        match (self.fixing, other.fixing) {
            (Fixing::Rail, Fixing::Rail) => self.side == other.side && self.channel() == other.channel(),
            (Fixing::Rail, _) | (_, Fixing::Rail) => false,
            _ if self.side != other.side => self.too_deep_beside(other, rack_depth),
            _ => self.width == Width::Full || other.width == Width::Full || self.width == other.width,
        }
    }

    /// Judged in millimetres when both units and the rack have a depth, and by
    /// kind otherwise, so recording depths only ever frees up space.
    fn too_deep_beside(&self, other: &Self, rack_depth: Option<f64>) -> bool {
        if !self.full_depth || !other.full_depth {
            return false;
        }
        match (self.depth_mm, other.depth_mm, rack_depth) {
            (Some(a), Some(b), Some(limit)) => a + b > limit,
            _ => true,
        }
    }
}

/// Whether the back of a panel cannot be seen, as something is mounted behind it. Panels are
/// thin, so both have room.
pub fn is_covered<'a>(device: &Device, gear: impl IntoIterator<Item = &'a Device>) -> bool {
    let own = Slot::of(device);
    let behind = |other: Slot| {
        let beside =
            [own.width, other.width] == [Width::Left; 2] || [own.width, other.width] == [Width::Right; 2];
        other.fixing == Fixing::Rack && other.side != own.side && own.shares_units(&other) && !beside
    };
    !own.full_depth && gear.into_iter().any(|other| behind(Slot::of(other)))
}

/// Why a unit cannot go in a slot. The message can be shown as it is.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum Blocked {
    #[error("That is not a position in a rack. Pick a unit from U1 up.")]
    NotAPosition,
    #[error("{units} is outside {rack}, which has units U1 to U{height}.")]
    OutsideRack { units: String, rack: String, height: i32 },
    #[error("{name} is in {units} on the {side}.")]
    Taken { by: Id, name: String, units: String, side: Side },
    #[error("{name} has half of {units} on the {side}, so there is no room for full-width gear.")]
    HalfTaken { by: Id, name: String, units: String, side: Side },
    #[error("{name} in {units} on the {side} fills the rack from front to rear.")]
    BackToBack { by: Id, name: String, units: String, side: Side },
    #[error(
        "{name} is behind it on the {side}. Together they need {need:.0} mm and the rack has {have:.0} mm."
    )]
    TooDeep { by: Id, name: String, side: Side, need: f64, have: f64 },
    #[error("{rack} is a vertical bracket, which has no side rails. Use a power strip that takes a unit.")]
    NoRails { rack: String },
    #[error("{rack} is a vertical bracket, which holds gear by its front only.")]
    NoRear { rack: String },
    #[error("{name} is on the {channel} rail at the {side}, {units}.")]
    RailTaken { by: Id, name: String, units: String, side: Side, channel: Width },
}

impl Blocked {
    /// The device in the way, if one is.
    pub fn device(&self) -> Option<&Id> {
        match self {
            Self::NotAPosition | Self::OutsideRack { .. } | Self::NoRails { .. } | Self::NoRear { .. } => {
                None
            }
            Self::Taken { by, .. }
            | Self::HalfTaken { by, .. }
            | Self::BackToBack { by, .. }
            | Self::TooDeep { by, .. }
            | Self::RailTaken { by, .. } => Some(by),
        }
    }
}

/// One rack and what is in it, ready to answer where things fit.
#[derive(Clone)]
pub struct Space<'a> {
    pub rack: &'a Rack,
    height: i32,
    depth: Option<f64>,
    taken: Vec<(Slot, &'a Device)>,
}

impl<'a> Space<'a> {
    /// `gear` may hold devices from elsewhere; they are left out.
    pub fn new(rack: &'a Rack, gear: impl IntoIterator<Item = &'a Device>) -> Self {
        Self {
            rack,
            height: height_of(rack),
            depth: positive(rack.depth_mm),
            taken: gear
                .into_iter()
                .filter(|d| d.ru.is_some() && d.rack_id.as_ref() == Some(&rack.id))
                .map(|d| (Slot::of(d), d))
                .collect(),
        }
    }

    pub fn in_document(document: &'a Document, rack: &str) -> Option<Self> {
        Some(Self::new(document.racks.get(rack)?, document.devices.iter()))
    }

    pub fn height(&self) -> i32 {
        self.height
    }

    /// Whether `slot` is free. Pass the device being moved as `moving` so it is
    /// not in its own way.
    pub fn fit(&self, slot: &Slot, moving: Option<&Id>) -> Result<(), Blocked> {
        if slot.span < 1 {
            return Err(Blocked::NotAPosition);
        }
        if slot.fixing == Fixing::Rack && (slot.ru < 1 || slot.top() > i64::from(self.height)) {
            return Err(Blocked::OutsideRack {
                units: slot.units(),
                rack: self.rack.name.clone(),
                height: self.height,
            });
        }
        if bracket(self.rack).is_some() {
            let rack = self.rack.name.clone();
            match (slot.fixing, slot.side) {
                (Fixing::Rail, _) => return Err(Blocked::NoRails { rack }),
                (_, Side::Rear) => return Err(Blocked::NoRear { rack }),
                _ => {}
            }
        }
        let in_the_way =
            self.taken.iter().find(|(s, d)| Some(&d.id) != moving && s.collides(slot, self.depth));
        in_the_way.map_or(Ok(()), |(other, device)| Err(self.blocked_by(slot, other, device)))
    }

    fn blocked_by(&self, slot: &Slot, other: &Slot, device: &Device) -> Blocked {
        let (by, name, units, side) = (device.id.clone(), device.name.clone(), other.units(), other.side);
        if other.fixing == Fixing::Rail {
            return Blocked::RailTaken { by, name, units, side, channel: other.channel() };
        }
        if slot.side != other.side {
            return match (slot.depth_mm, other.depth_mm, self.depth) {
                (Some(a), Some(b), Some(have)) => Blocked::TooDeep { by, name, side, need: a + b, have },
                _ => Blocked::BackToBack { by, name, units, side },
            };
        }
        if slot.width == Width::Full && other.width != Width::Full {
            return Blocked::HalfTaken { by, name, units, side };
        }
        Blocked::Taken { by, name, units, side }
    }

    /// The lowest unit where `slot` fits, from its own `ru` up.
    pub fn lowest_free(&self, slot: &Slot) -> Option<i32> {
        let last = self.last_start(slot)?;
        (slot.ru.max(1)..=last).find(|&ru| self.fit(&Slot { ru, ..*slot }, None).is_ok())
    }

    /// The free unit nearest `aim` where `slot` fits. The lower one wins a tie.
    pub fn nearest_free(&self, slot: &Slot, aim: i32, moving: Option<&Id>) -> Option<i32> {
        let last = self.last_start(slot)?;
        let start = aim.clamp(1, last);
        (0..self.height)
            .flat_map(|d| [start - d, start + d])
            .filter(|ru| (1..=last).contains(ru))
            .find(|&ru| self.fit(&Slot { ru, ..*slot }, moving).is_ok())
    }

    /// The nearest free place on a rail. A slot of full width takes whichever
    /// channel is nearer, the right one on a tie.
    pub fn nearest_free_rail(&self, slot: &Slot, aim: i32, moving: Option<&Id>) -> Option<Slot> {
        let channels: &[Width] = match slot.width {
            Width::Full => &[Width::Right, Width::Left],
            Width::Left => &[Width::Left],
            Width::Right => &[Width::Right],
        };
        channels
            .iter()
            .filter_map(|&width| {
                let slot = Slot { width, fixing: Fixing::Rail, ..*slot };
                Some(Slot { ru: self.nearest_free(&slot, aim, moving)?, ..slot })
            })
            .min_by_key(|s| (i64::from(s.ru) - i64::from(aim)).abs())
    }

    fn last_start(&self, slot: &Slot) -> Option<i32> {
        (1..=self.height).contains(&slot.span).then(|| self.height - slot.span + 1)
    }

    /// Treats a slot as taken while more gear is planned around it.
    pub(crate) fn reserve(&mut self, slot: Slot, stand_in: &'a Device) {
        self.taken.push((slot, stand_in));
    }

    pub(crate) fn rail_is_empty(&self, side: Side, channel: Width) -> bool {
        !self.taken.iter().any(|(s, _)| s.fixing == Fixing::Rail && s.side == side && s.channel() == channel)
    }
}

/// A rack's height, held to what the format allows.
pub fn height_of(rack: &Rack) -> i32 {
    rack.ru_height.clamp(1, Rack::MAX_UNITS)
}

/// Whether a rail item runs the whole height of its rack, and so follows it.
pub fn runs_full_height(device: &Device, rack: &Rack) -> bool {
    let slot = Slot::of(device);
    has_slot(device)
        && device.rack_id.as_ref() == Some(&rack.id)
        && slot.fixing == Fixing::Rail
        && slot.ru == 1
        && slot.span == height_of(rack)
}

/// Something on its way into a rack: a new unit, or one that exists.
#[derive(Clone, Debug)]
pub struct Load {
    pub label: String,
    /// Its height, side and depth. The unit is chosen by [`Load::land`].
    pub slot: Slot,
    /// Takes the full height of whichever rack it lands in.
    pub full_height: bool,
    /// Set when it exists already, so it is not in its own way.
    pub device: Option<Id>,
}

impl Load {
    pub fn of_gear(gear: &Gear) -> Self {
        Self {
            label: gear.label.to_owned(),
            slot: gear.slot(1, gear.span),
            full_height: gear.full_height,
            device: None,
        }
    }

    pub fn of_device(document: &Document, device: &Device) -> Self {
        let rack = device.rack_id.as_ref().and_then(|r| document.racks.get(r.as_str()));
        Self {
            label: device.name.clone(),
            slot: Slot::of(device),
            full_height: rack.is_some_and(|r| runs_full_height(device, r)),
            device: Some(device.id.clone()),
        }
    }

    /// Where it would land when aimed at a unit: the nearest free slot. Change
    /// `self.slot.width` first to aim for one half.
    pub fn land(&self, space: &Space, side: Side, aim: i32) -> Landing {
        let span = if self.full_height { space.height() } else { self.slot.span };
        let slot = Slot { span, side, ..self.slot };
        let moving = self.device.as_ref();
        let aimed =
            Slot { ru: aim.clamp(1, space.height().saturating_sub(span).saturating_add(1).max(1)), ..slot };
        let found = match slot.fixing {
            // A strip being moved may change channel.
            Fixing::Rail => space.nearest_free_rail(&Slot { width: Width::Full, ..slot }, aimed.ru, moving),
            Fixing::Rack => space.nearest_free(&slot, aimed.ru, moving).map(|ru| Slot { ru, ..slot }),
        };
        Landing {
            rack: space.rack.id.clone(),
            slot: found.unwrap_or(aimed),
            fits: found.is_some(),
            in_the_way: space.fit(&aimed, moving).err(),
            label: match &found {
                Some(slot) => format!("{} → {}", self.label, slot.units()),
                None if bracket(space.rack).is_some() && slot.fixing == Fixing::Rail => {
                    format!("{} has no side rails", space.rack.name)
                }
                None if bracket(space.rack).is_some() && slot.side == Side::Rear => {
                    format!("{} holds gear by its front only", space.rack.name)
                }
                None => format!("No room in {}", space.rack.name),
            },
        }
    }
}

/// Where a [`Load`] would come to rest.
#[derive(Clone, Debug, PartialEq)]
pub struct Landing {
    pub rack: Id,
    /// The slot it takes, or the one aimed at when nothing fits.
    pub slot: Slot,
    pub fits: bool,
    /// What blocks the very slot that was aimed at, if anything does.
    pub in_the_way: Option<Blocked>,
    pub label: String,
}

/// Why nothing was mounted.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum PlaceError {
    #[error("That device is no longer in the project.")]
    NoDevice,
    #[error("That rack is no longer in the project.")]
    NoRack,
    #[error(transparent)]
    Blocked(#[from] Blocked),
}

fn put(device: &mut Device, rack: &Id, slot: &Slot) {
    device.rack_id = Some(rack.clone());
    device.ru = Some(slot.ru);
    device.ru_span = Some(slot.span);
    device.mount = Some(if slot.fixing == Fixing::Rail { Mount::Rail } else { Mount::Rack });
    device.side = Some(slot.side.into());
    device.bay = Some(slot.width.into());
}

/// Mounts or moves a device that exists, in any rack.
pub fn place(document: &mut Document, device: &str, rack: &str, slot: &Slot) -> Result<(), PlaceError> {
    let moving = document.devices.get(device).ok_or(PlaceError::NoDevice)?;
    let space = Space::in_document(document, rack).ok_or(PlaceError::NoRack)?;
    // Depth belongs to the device, whatever the caller believes it to be.
    let own = Slot::of(moving);
    let slot = Slot { full_depth: own.full_depth, depth_mm: own.depth_mm, ..*slot };
    space.fit(&slot, Some(&moving.id))?;
    let rack = space.rack.id.clone();
    document.devices.update(device, |d| put(d, &rack, &slot));
    Ok(())
}

/// From so many kilograms on, gear stands at the bottom of a rack.
const HEAVY: f64 = 10.;

/// Where gear goes in a rack when nobody says where: what is heavy as low as there is room, and
/// the rest as high.
pub fn free_place(document: &Document, rack: &str, shape: &Slot, weight_kg: Option<f64>) -> Option<Slot> {
    let space = Space::in_document(document, rack)?;
    let aim = if weight_kg.is_some_and(|kg| kg >= HEAVY) { 1 } else { space.height() };
    match shape.fixing {
        Fixing::Rail => space.nearest_free_rail(shape, aim, None),
        _ => Some(Slot { ru: space.nearest_free(shape, aim, None)?, ..*shape }),
    }
}

/// Adds a new unit from the catalogue and returns its id. A new strip takes the
/// feed the rack has fewer of.
pub fn mount_new(document: &mut Document, gear: &Gear, rack: &str, slot: &Slot) -> Result<Id, PlaceError> {
    let space = Space::in_document(document, rack).ok_or(PlaceError::NoRack)?;
    space.fit(slot, None)?;
    let (rack, taken) = (space.rack.id.clone(), space.taken.iter().map(|(_, d)| *d));
    let feed = next_strip_feed(taken);
    let name = Names::of(document).claim(gear.base_name());
    let mut device = gear.device(name, home_layer(document));
    put(&mut device, &rack, slot);
    if is_pdu(&device) {
        device.power_feed = Some(feed_for(&device, feed));
    }
    let id = device.id.clone();
    document.devices.insert(device);
    Ok(id)
}

/// What a new strip is on: the feed that is meant for it, and a transfer switch both.
pub fn feed_for(strip: &Device, meant: Feed) -> PowerFeed {
    if is_transfer_switch(strip) { PowerFeed::Both } else { meant.into() }
}

/// The feed a new strip should take: the one the rack has fewer strips on.
pub fn next_strip_feed<'a>(gear: impl IntoIterator<Item = &'a Device>) -> Feed {
    let strips = gear.into_iter().filter(|d| is_pdu(d) && !is_transfer_switch(d)).map(feed_of_source);
    let lead = strips.fold(0i64, |lead, feed| lead + if feed == Feed::A { 1 } else { -1 });
    if lead > 0 { Feed::B } else { Feed::A }
}

/// Takes devices out of their racks. They keep their height, and their cables.
pub fn unmount(document: &mut Document, devices: &[Id]) -> usize {
    let mut count = 0;
    for id in devices {
        let was_racked =
            document.devices.update(id.as_str(), |d| d.ru.take().is_some() | d.rack_id.take().is_some());
        count += usize::from(was_racked == Some(true));
    }
    count
}

/// Deletes a rack, its spot on a floor plan and the notes on its drawing. Its gear is unmounted, not lost.
pub fn remove_rack(document: &mut Document, rack: &str) -> bool {
    let Some(rack) = document.racks.remove(rack) else { return false };
    let gear: Vec<Id> = document
        .devices
        .iter()
        .filter(|d| d.rack_id.as_ref() == Some(&rack.id))
        .map(|d| d.id.clone())
        .collect();
    unmount(document, &gear);
    document.forget_spots(&nexmap_model::SpotKind::Rack, &[rack.id.clone()].into());
    document.objects.retain(|o| {
        !matches!(&o.content, nexmap_model::ObjectContent::Text { rack_scope: Some(scope), .. } if *scope == rack.id)
    });
    true
}

/// Changes a rack's height and returns the height it got: never lower than the
/// gear in it. Rail items that ran its full height still do.
pub fn resize_rack(document: &mut Document, rack: &str, height: i32) -> Option<i32> {
    let space = Space::in_document(document, rack)?;
    let old = height_of(space.rack);
    let (full, rest): (Vec<_>, Vec<_>) =
        space.taken.iter().partition(|(_, d)| runs_full_height(d, space.rack));
    // Gear that was already outside the rack does not hold it up.
    let needed = rest.iter().map(|(s, _)| s.top()).filter(|top| *top <= i64::from(old)).max().unwrap_or(1);
    // Brackets come no larger, but one from a file that is stays as it is.
    let most = if bracket(space.rack).is_some() { BRACKET_UNITS.max(old) } else { Rack::MAX_UNITS };
    let height = height.clamp(needed.clamp(1, i64::from(old)) as i32, most);
    let full: Vec<Id> = full.iter().map(|(_, d)| d.id.clone()).collect();
    document.racks.update(rack, |r| r.ru_height = height);
    for id in full {
        document.devices.update(id.as_str(), |d| d.ru_span = Some(height));
    }
    Some(height)
}

/// Why a group could not be moved. None of it was.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
#[error("{name} cannot move there. {reason}")]
pub struct ShiftError {
    pub device: Id,
    pub name: String,
    pub reason: Blocked,
}

/// Moves mounted devices up or down by `delta` units, each in its own rack. All
/// of them move, or none do. Returns how many moved.
pub fn shift(document: &mut Document, devices: &HashSet<Id>, delta: i32) -> Result<usize, ShiftError> {
    let fleet = Fleet::new(document);
    let mut moves = Vec::new();
    for rack in fleet.racks() {
        let gear = fleet.gear_in(rack.id.as_str());
        if !gear.iter().any(|d| devices.contains(&d.id)) {
            continue;
        }
        let staying = Space::new(rack, gear.iter().copied().filter(|d| !devices.contains(&d.id)));
        for device in gear.iter().filter(|d| devices.contains(&d.id)) {
            let old = Slot::of(device);
            let slot = Slot { ru: old.ru.saturating_add(delta), ..old };
            // A rail item is not held to the rack's height, but it must not be
            // pushed out of the rack either.
            let fit = staying
                .fit(&slot, None)
                .and_then(|()| staying.fit_height(&slot, slot.ru < old.ru, slot.ru > old.ru));
            fit.map_err(|reason| ShiftError {
                device: device.id.clone(),
                name: device.name.clone(),
                reason,
            })?;
            moves.push((device.id.clone(), slot.ru));
        }
    }
    let count = moves.len();
    for (id, ru) in moves {
        document.devices.update(id.as_str(), |d| d.ru = Some(ru));
    }
    Ok(count)
}

impl Space<'_> {
    fn fit_height(&self, slot: &Slot, down: bool, up: bool) -> Result<(), Blocked> {
        if (down && slot.ru < 1) || (up && slot.top() > i64::from(self.height)) {
            return Err(Blocked::OutsideRack {
                units: slot.units(),
                rack: self.rack.name.clone(),
                height: self.height,
            });
        }
        Ok(())
    }
}

/// Gear that belongs in a rack but is not in one: unmounted, left by a deleted
/// rack, or drawn on the network and never racked.
pub fn unplaced(document: &Document) -> Vec<&Device> {
    let fleet = Fleet::new(document);
    document.devices.iter().filter(|d| !fleet.is_mounted(d) && belongs_in_a_rack(d)).collect()
}

/// Whether gear is for a rack, or was in one. A phone or a camera is not, wherever its cable goes.
pub fn belongs_in_a_rack(device: &Device) -> bool {
    let was_racked = |d: &Device| {
        d.ru_span.is_some() || d.rack_id.is_some() || d.rack_accessory.is_some() || crate::gear::is_parked(d)
    };
    let rack_gear = |d: &Device| {
        // A look made for a desk, a wall or a cloud says it belongs in none.
        let for_a_rack = d.known_look().is_none_or(|look| look.units > 0);
        let usually = is_full_depth(&d.device_type)
            && !matches!(
                d.device_type,
                nexmap_model::DeviceType::AccessPoint
                    | nexmap_model::DeviceType::Modem
                    | nexmap_model::DeviceType::Vm
                    | nexmap_model::DeviceType::Container
                    | nexmap_model::DeviceType::SdwanEdge
                    | nexmap_model::DeviceType::CellularRouter
                    | nexmap_model::DeviceType::MediaConverter
                    | nexmap_model::DeviceType::PoeInjector
                    | nexmap_model::DeviceType::KvmSwitch
                    | nexmap_model::DeviceType::MediaPlayer
                    | nexmap_model::DeviceType::VideoRecorder
            )
            || d.device_type == nexmap_model::DeviceType::PatchPanel;
        for_a_rack && usually
    };
    !device.device_type.is_wall_outlet() && (rack_gear(device) || was_racked(device))
}

#[cfg(test)]
mod tests {
    use nexmap_model::{Bay, DeviceType::*, Face, Rack};

    use super::*;
    use crate::testing::*;

    fn rear(slot: Slot) -> Slot {
        Slot { side: Side::Rear, ..slot }
    }
    fn half(slot: Slot, width: Width) -> Slot {
        Slot { width, ..slot }
    }
    fn rail(ru: i32, span: i32, width: Width) -> Slot {
        Slot { fixing: Fixing::Rail, width, ..Slot::new(ru, span) }
    }
    fn deep(slot: Slot, mm: f64) -> Slot {
        Slot { depth_mm: Some(mm), ..slot }
    }

    #[test]
    fn gear_without_a_place_goes_where_there_is_room() {
        let mut doc = document([rack("r1", 9)], [racked("top", Switch, 9, 1)], []);
        let one = Slot::new(1, 1);
        assert_eq!(free_place(&doc, "r1", &one, Some(4.)).unwrap().ru, 8, "under what is there");
        assert_eq!(
            free_place(&doc, "r1", &Slot::new(1, 2), Some(28.)).unwrap().ru,
            1,
            "heavy gear at the bottom"
        );
        assert_eq!(free_place(&doc, "r1", &Slot::new(1, 9), None), None);
        doc.devices = Default::default();
        let strip = Slot { fixing: Fixing::Rail, side: Side::Rear, ..Slot::new(1, 9) };
        assert_eq!(free_place(&doc, "r1", &strip, None).unwrap().fixing, Fixing::Rail);
    }

    #[test]
    fn an_older_file_with_no_side_or_bay_means_front_and_full_width() {
        assert_eq!(Slot::of(&racked("d", Switch, 40, 2)), Slot::new(40, 2));
        let bare = Device { ru: None, ru_span: Some(0), ..racked("d", Switch, 1, 1) };
        assert_eq!(Slot::of(&bare), Slot::new(1, 1));
    }

    #[test]
    fn units_overlap_only_where_both_are() {
        assert!(!Slot::new(1, 1).shares_units(&Slot::new(2, 1)));
        assert!(Slot::new(40, 2).shares_units(&Slot::new(41, 1)));
    }

    #[test]
    fn full_depth_gear_blocks_the_other_face_and_thin_gear_does_not() {
        let front = Slot::new(5, 1);
        let thin = Slot { full_depth: false, ..front };
        assert!(front.collides(&rear(front), None));
        assert!(!front.collides(&rear(thin), None));
        assert!(!thin.collides(&rear(thin), None));
        assert!(!front.collides(&rear(Slot::new(9, 1)), None));
    }

    #[test]
    fn measured_units_share_a_unit_when_they_fit_the_rack_together() {
        let (a, b) = (deep(Slot::new(1, 1), 300.), rear(deep(Slot::new(1, 1), 400.)));
        assert!(!a.collides(&b, Some(900.)));
        assert!(a.collides(&b, Some(600.)));
        assert!(a.collides(&b, None), "without a rack depth the old rule stands");
        assert!(a.collides(&rear(Slot::new(1, 1)), Some(900.)));
    }

    #[test]
    fn two_halves_share_a_unit_and_two_of_the_same_half_do_not() {
        let slot = Slot::new(5, 1);
        assert!(!half(slot, Width::Left).collides(&half(slot, Width::Right), None));
        assert!(half(slot, Width::Left).collides(&half(slot, Width::Left), None));
        assert!(half(slot, Width::Left).collides(&slot, None));
    }

    #[test]
    fn each_face_has_two_rail_channels_that_stack_by_height() {
        let old = rail(1, 6, Width::Full);
        assert!(old.collides(&rail(1, 6, Width::Right), None), "an unnamed channel is the right one");
        assert!(!old.collides(&rail(1, 6, Width::Left), None));
        assert!(!old.collides(&rail(7, 6, Width::Right), None));
        assert!(old.collides(&rail(6, 6, Width::Right), None));
        assert!(!old.collides(&rear(old), None));
        assert!(!old.collides(&Slot::new(1, 6), None));
    }

    #[test]
    fn what_blocks_a_slot_is_said_in_words() {
        let rack = Rack { depth_mm: Some(600.), ..rack("r1", 42) };
        let mut half_unit = racked("tap", Switch, 10, 1);
        half_unit.bay = Some(Bay::Left);
        let mut measured = racked("deep", Switch, 20, 1);
        measured.depth_mm = Some(400.);
        let gear = [
            racked("esxi", Server, 30, 2),
            half_unit,
            measured,
            strip("pdu", nexmap_model::PowerFeed::A, 1, 42),
        ];
        let space = Space::new(&rack, &gear);
        let says = |slot: Slot| space.fit(&slot, None).unwrap_err().to_string();

        assert_eq!(says(Slot::new(31, 1)), "esxi is in U30–U31 on the front.");
        assert_eq!(says(Slot::new(42, 2)), "U42–U43 is outside r1, which has units U1 to U42.");
        assert_eq!(
            says(Slot::new(10, 1)),
            "tap has half of U10 on the front, so there is no room for full-width gear."
        );
        assert_eq!(
            says(rear(Slot::new(30, 1))),
            "esxi in U30–U31 on the front fills the rack from front to rear."
        );
        assert_eq!(
            says(rear(deep(Slot::new(20, 1), 300.))),
            "deep is behind it on the front. Together they need 700 mm and the rack has 600 mm."
        );
        assert_eq!(says(rear(rail(3, 1, Width::Right))), "pdu is on the right rail at the rear, U1–U42.");
        assert_eq!(says(Slot::new(3, 0)), "That is not a position in a rack. Pick a unit from U1 up.");
        assert!(space.fit(&half(Slot::new(10, 1), Width::Right), None).is_ok());
        assert!(space.fit(&Slot::new(30, 2), Some(&"esxi".into())).is_ok(), "gear is not in its own way");
    }

    #[test]
    fn the_nearest_free_unit_is_found_outward_and_the_lower_wins_a_tie() {
        let rack = rack("r1", 42);
        let full = |units: std::ops::RangeInclusive<i32>| -> Vec<Device> {
            units.map(|u| racked(&format!("d{u}"), Switch, u, 1)).collect()
        };
        let nearest =
            |gear: &[Device], span, aim| Space::new(&rack, gear).nearest_free(&Slot::new(1, span), aim, None);
        assert_eq!(nearest(&[], 1, 20), Some(20));
        assert_eq!(nearest(&full(20..=20), 1, 20), Some(19));
        assert_eq!(nearest(&full(19..=21), 1, 20), Some(18));
        assert_eq!(nearest(&[], 2, i32::MAX), Some(41));
        assert_eq!(nearest(&full(1..=42), 1, 20), None);
        assert_eq!(nearest(&[], 43, 1), None);
        assert_eq!(nearest(&full(1..=41), 1, 1), Some(42));
        assert_eq!(Space::new(&rack, &full(1..=2)).lowest_free(&Slot::new(1, 2)), Some(3));
    }

    #[test]
    fn the_nearest_rail_prefers_the_right_then_whichever_is_closer() {
        let rack = rack("r1", 24);
        let on = |id: &str, bay: Bay, span| Device {
            mount: Some(Mount::Rail),
            side: Some(Face::Rear),
            bay: Some(bay),
            ..racked(id, Ups, 1, span)
        };
        let nearest = |gear: &[Device], width| {
            Space::new(&rack, gear)
                .nearest_free_rail(&rear(rail(1, 6, width)), 1, None)
                .map(|s| (s.ru, s.width))
        };
        let right = on("a", Bay::Right, 6);
        assert_eq!(nearest(&[], Width::Full), Some((1, Width::Right)));
        assert_eq!(nearest(std::slice::from_ref(&right), Width::Full), Some((1, Width::Left)));
        assert_eq!(nearest(&[right], Width::Right), Some((7, Width::Right)));
        assert_eq!(nearest(&[on("a", Bay::Right, 24), on("b", Bay::Left, 24)], Width::Full), None);
    }

    #[test]
    fn a_full_height_strip_takes_the_height_of_the_rack_it_moves_to() {
        let mut doc =
            document([rack("r1", 42), rack("r2", 24)], [strip("pdu", nexmap_model::PowerFeed::A, 4, 42)], []);
        let load = Load::of_device(&doc, doc.devices.get("pdu").unwrap());
        let landing = load.land(&Space::in_document(&doc, "r2").unwrap(), Side::Rear, 9);
        assert!(landing.fits);
        assert_eq!((landing.slot.ru, landing.slot.span), (1, 24));
        place(&mut doc, "pdu", "r2", &landing.slot).unwrap();
        assert_eq!(resize_rack(&mut doc, "r2", 12), Some(12));
        assert_eq!(doc.devices.get("pdu").unwrap().ru_span, Some(12));
    }

    #[test]
    fn a_near_miss_lands_beside_what_is_in_the_way_and_says_what_that_is() {
        let doc = document([rack("r1", 4)], [racked("a", Switch, 2, 1), racked("b", Switch, 4, 1)], []);
        let load = Load::of_device(&doc, doc.devices.get("b").unwrap());
        let landing = load.land(&Space::in_document(&doc, "r1").unwrap(), Side::Front, 2);
        assert_eq!((landing.slot.ru, landing.label.as_str()), (1, "b → U1"));
        assert_eq!(landing.in_the_way.unwrap().device(), Some(&"a".into()));
    }

    #[test]
    fn a_device_is_judged_by_its_own_depth_when_it_is_placed() {
        let r = Rack { depth_mm: Some(900.), ..rack("r1", 42) };
        let mut front = racked("a", Switch, 20, 1);
        front.depth_mm = Some(450.);
        let mut behind = device("b", Switch);
        behind.depth_mm = Some(400.);
        let mut doc = document([r], [front, behind], []);
        assert_eq!(place(&mut doc, "b", "r1", &rear(Slot::new(20, 1))), Ok(()));
        doc.devices.update("b", |d| d.depth_mm = Some(500.));
        assert!(matches!(
            place(&mut doc, "b", "r1", &rear(Slot::new(20, 1))),
            Err(PlaceError::Blocked(Blocked::TooDeep { .. }))
        ));
        assert_eq!(place(&mut doc, "x", "r1", &Slot::new(1, 1)), Err(PlaceError::NoDevice));
        assert_eq!(place(&mut doc, "a", "x", &Slot::new(1, 1)), Err(PlaceError::NoRack));
    }

    #[test]
    fn a_group_moves_together_or_not_at_all() {
        let gear = [racked("a", Switch, 1, 1), racked("b", Switch, 2, 1), racked("c", Switch, 4, 1)];
        let mut doc = document([rack("r1", 5)], gear, []);
        let pair: HashSet<Id> = ["a".into(), "b".into()].into();
        assert_eq!(shift(&mut doc, &pair, 1), Ok(2));
        assert_eq!(doc.devices.get("b").unwrap().ru, Some(3));
        let before = doc.clone();
        let error = shift(&mut doc, &pair, 1).unwrap_err();
        assert_eq!(error.to_string(), "b cannot move there. c is in U4 on the front.");
        assert!(shift(&mut doc, &pair, i32::MIN).is_err());
        assert!(shift(&mut doc, &pair, i32::MAX).is_err());
        assert_eq!(doc, before);
    }

    #[test]
    fn deleting_a_rack_leaves_its_gear_waiting_to_be_placed() {
        let mut doc = document([rack("r1", 5)], [racked("a", Generic, 1, 2), device("pc", EndUser)], []);
        assert!(unplaced(&doc).is_empty());
        assert!(remove_rack(&mut doc, "r1"));
        assert_eq!(unplaced(&doc).iter().map(|d| d.id.as_str()).collect::<Vec<_>>(), ["a"]);
        assert_eq!(doc.devices.get("a").unwrap().ru_span, Some(2));
    }

    #[test]
    fn what_is_made_for_a_desk_or_a_rail_does_not_wait_for_a_rack() {
        let mut doc = document([], [device("sw", Switch), device("poe", PoeInjector)], []);
        let waiting =
            |doc: &Document| -> Vec<String> { unplaced(doc).iter().map(|d| d.id.to_string()).collect() };
        assert_eq!(waiting(&doc), ["sw"]);
        doc.devices.update("sw", |d| d.look = Some("rail".into()));
        assert!(waiting(&doc).is_empty());
        doc.devices.update("sw", |d| d.look = Some("rack-48".into()));
        assert_eq!(waiting(&doc), ["sw"]);
    }

    #[test]
    fn a_rack_cannot_be_made_shorter_than_its_gear() {
        let mut doc = document([rack("r1", 42)], [racked("a", Switch, 10, 2)], []);
        assert_eq!(resize_rack(&mut doc, "r1", 3), Some(11));
        assert_eq!(resize_rack(&mut doc, "r1", i32::MAX), Some(1000));
        assert_eq!(resize_rack(&mut doc, "r1", i32::MIN), Some(11));
    }

    #[test]
    fn a_new_strip_takes_the_feed_the_rack_has_fewer_of() {
        use nexmap_model::PowerFeed::{A, B};
        let (a, b) = (strip("a", A, 1, 1), strip("b", B, 1, 1));
        assert_eq!(next_strip_feed([]), Feed::A);
        assert_eq!(next_strip_feed([&a]), Feed::B);
        assert_eq!(next_strip_feed([&b]), Feed::A);
        assert_eq!(next_strip_feed([&a, &b]), Feed::A);
        // A transfer switch is on both, and takes nobody's turn.
        let ats = Device { look: Some("transfer".into()), ..a.clone() };
        assert_eq!((next_strip_feed([&ats]), feed_for(&ats, Feed::A)), (Feed::A, PowerFeed::Both));
    }

    #[test]
    fn absurd_positions_neither_overflow_nor_hang() {
        let extremes = [i32::MIN, -1, 0, 1, i32::MAX];
        let mut gear = Vec::new();
        for ru in extremes {
            for span in extremes {
                gear.push(racked(&format!("{ru}/{span}"), Server, ru, span));
            }
        }
        for height in extremes {
            let rack = rack("r1", height);
            let space = Space::new(&rack, &gear);
            for ru in extremes {
                for span in extremes {
                    for fixing in [Fixing::Rack, Fixing::Rail] {
                        let slot = Slot { fixing, ..Slot::new(ru, span) };
                        let _ = space.fit(&slot, None);
                        let _ =
                            (space.nearest_free(&slot, ru, None), space.nearest_free_rail(&slot, ru, None));
                        let _ = (slot.describe(), space.lowest_free(&slot));
                        let load = Load { label: "x".into(), slot, full_height: false, device: None };
                        load.land(&space, Side::Front, ru);
                    }
                }
            }
            let mut doc = document([rack.clone()], gear.clone(), []);
            let all: HashSet<Id> = doc.devices.ids().cloned().collect();
            let _ = shift(&mut doc, &all, height);
            resize_rack(&mut doc, "r1", height);
        }
    }
}
