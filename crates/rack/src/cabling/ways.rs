//! Which way a cable takes from one port to the other. The flat drawing, the one in the round
//! and the words about a cable all ask here, so that none says what another does not show.

use std::collections::HashMap;

use nexmap_model::{Device, Id, Point, PortRef};

use super::{MANAGER_REACH, Managers};
use crate::{
    Fleet,
    faceplate::{Detail, Port, face, port_side},
    gear::{Side, Width},
    layout::{UNIT_MM, cabinet_size, slot_rect},
    parts::own_side,
    placement::{Fixing, Slot},
    solid::Seat,
    trace::Wiring,
};

/// Ports are as good as straight above each other when they are less than this to one side.
/// The next port in a row is farther.
const NEAR_MM: f64 = 12.;
/// And exactly so when it is less than this.
const ABOVE_MM: f64 = 4.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    /// Out of the one port and into the other, as anybody would patch two that are straight
    /// above each other. By way of a manager it would run back over itself.
    Straight,
    /// Along one manager, or the gap under the gear.
    Level,
    /// Down a side channel, or to another rack.
    Round,
}

/// One end of a cable. Its places are in the cabinet, from the top left corner.
pub(crate) struct End<'a> {
    pub device: &'a Device,
    /// Its place among the racks.
    pub rack: usize,
    pub slot: Slot,
    pub port: Point,
    pub seat: Seat,
    pub side: Side,
    /// Where the cord leaves the front of the gear: in its manager, or just under the unit.
    pub exit: f64,
    /// The horizontal and the vertical manager that hold it.
    pub level: Option<&'a Device>,
    pub upright: Option<&'a Device>,
    /// Whether the port is nearer to the left channel.
    near_left: bool,
}

impl End<'_> {
    pub fn on_rail(&self) -> bool {
        self.slot.fixing == Fixing::Rail
    }

    /// The side channel its vertical manager is in.
    pub fn channel(&self) -> Option<Width> {
        self.upright.map(|m| Slot::of(m).channel())
    }

    /// Whether it goes to the left channel: where its manager is, or else the nearer one. `other`
    /// is the end it shares the channel with.
    pub fn goes_left(&self, other: Option<&Self>) -> bool {
        let channel = self.channel().or_else(|| other?.channel());
        channel.map_or(self.near_left, |c| c == Width::Left)
    }

    /// The height it leaves at. Rail gear is in the channel already.
    pub fn leaves(&self) -> f64 {
        if self.on_rail() { self.port.y } else { self.exit }
    }
}

/// Where the ports of a face are, and what is there for a plug.
type Sockets = HashMap<Id, (Point, Seat)>;

pub(crate) struct Ways<'a, 'f> {
    fleet: &'f Fleet<'a>,
    wiring: Wiring<'a>,
    pub managers: Managers<'a>,
    faces: HashMap<(&'a Id, Side), Sockets>,
}

impl<'a, 'f> Ways<'a, 'f> {
    pub fn new(fleet: &'f Fleet<'a>) -> Self {
        let (wiring, managers) = (Wiring::new(fleet.document), Managers::new(fleet));
        Self { fleet, wiring, managers, faces: HashMap::new() }
    }

    /// Nothing for a port that is gone, or on gear that is in no rack.
    pub fn end(&mut self, at: &PortRef) -> Option<End<'a>> {
        let (device, port) = self.wiring.port(at)?;
        let rack = self.fleet.place_of(device.rack_id.as_ref()?.as_str())?;
        device.ru?;
        let cabinet = self.fleet.racks()[rack];
        let slot = Slot::of(device);
        let rect = slot_rect(cabinet, &slot);
        let side = port_side(device, port);
        // Walking round the rack swaps left and right. Side rails are drawn where they are.
        let width = cabinet_size(cabinet).0;
        let left = match slot.fixing {
            Fixing::Rack if side != slot.side => width - rect.x - rect.width,
            _ => rect.x,
        };
        let own_side = own_side(device, port);
        let ports = self.faces.entry((&device.id, own_side)).or_insert_with(|| {
            let ports = face(device, own_side, Detail::Full).ports;
            ports.into_iter().map(|p: Port| (p.id.clone(), (p.centre(), Seat::of(&p)))).collect()
        });
        let (centre, seat) = *ports.get(&port.id)?;
        // The managers on the other side of the rack hold nothing from here.
        let [level, upright] = if side == slot.side { self.managers.beside(device) } else { [None, None] };
        let exit = match level {
            Some(m) => {
                let m = slot_rect(cabinet, &Slot::of(m));
                m.y + m.height / 2.
            }
            None => rect.y + rect.height,
        };
        let port = Point { x: left + centre.x, y: rect.y + centre.y };
        let near_left = port.x < width / 2.;
        Some(End { device, rack, slot, port, seat, side, exit, level, upright, near_left })
    }
}

impl Way {
    /// The managers a cable goes through, from its first end. One may be there twice.
    pub fn managers<'a>(self, a: &End<'a>, b: &End<'a>) -> [Option<&'a Device>; 4] {
        let (down, up) = match self {
            Self::Straight => return [None; 4],
            Self::Level => (None, None),
            Self::Round if a.rack != b.rack => (a.upright, b.upright),
            // Both ends share one channel.
            Self::Round if a.side == b.side => (a.upright.or(b.upright), None),
            // On the other side of the rack that is on the other hand.
            Self::Round => {
                (a.upright, b.upright.filter(|m| (Slot::of(m).channel() == Width::Left) != a.goes_left(None)))
            }
        };
        [a.level, down, up, b.level]
    }

    pub fn between(a: &End, b: &End) -> Self {
        // From front to back a cable goes round the gear, and never straight through it.
        if a.rack != b.rack || a.side != b.side {
            return Self::Round;
        }
        let same =
            |a: Option<&Device>, b: Option<&Device>| a.is_some_and(|a| b.is_some_and(|b| a.id == b.id));
        let own = a.device.id == b.device.id && !a.on_rail();
        // Two that leave at the same height, as halves of a unit do, meet there. To a side
        // channel and back the cable would run over itself.
        let beside = (a.leaves() - b.leaves()).abs() < UNIT_MM / 2.;
        let level = same(a.level, b.level) || own || beside;
        let (across, up) = ((a.port.x - b.port.x).abs(), (a.port.y - b.port.y).abs());
        // Whether what holds the cables is between the two.
        let holds = |end: &End| (end.leaves() - a.port.y) * (end.leaves() - b.port.y) < 0.;
        let free = |end: &End| end.level.is_none() && end.upright.is_none();
        let reach = (MANAGER_REACH + 1) as f64 * UNIT_MM;
        // Two units next to each other are patched straight, whatever holds their other cables.
        let next = |a: &Slot, b: &Slot| a.top() + 1 == i64::from(b.ru);
        let near = next(&a.slot, &b.slot) || next(&b.slot, &a.slot) || free(a) && free(b) && up < reach;
        let above = across < ABOVE_MM && near && !a.on_rail() && !b.on_rail();
        match level || above {
            true if across < NEAR_MM && across <= up && !(holds(a) && holds(b)) => Self::Straight,
            _ if level => Self::Level,
            _ => Self::Round,
        }
    }
}
