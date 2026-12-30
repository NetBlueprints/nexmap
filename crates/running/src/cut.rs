//! What still runs when something fails, and has lost its way out or everybody it could talk to.
//! The Sheet, the Plan, Rooms and the page to send all ask here, so they all say the same.

use std::collections::HashSet;

use nexmap_model::{Document, Person};

use crate::net::Net;

/// Who sits where in a design. Keep one for as long as the design stays the same.
pub struct Ways {
    /// People who say nothing of what they need, with the devices they are at: they notice when
    /// all of these are cut off.
    seats: Vec<(usize, Vec<usize>)>,
}

/// The nodes that are cut off. None of them has failed itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cut {
    pub devices: HashSet<usize>,
    pub people: HashSet<usize>,
}

impl Ways {
    /// For a design that is read into `net`.
    pub fn new(document: &Document, net: &Net) -> Self {
        let has_needs = |p: &Person| p.needs.iter().any(|n| n.suggested != Some(true));
        let says_nothing = |id| document.people.get(id).is_some_and(|p| !has_needs(p));
        let quiet = net.people.iter().filter(|p| says_nothing(p.id.as_str()));
        let seats = quiet.map(|p| (p.node, net.seats_of(p.node).to_vec()));
        Self { seats: seats.filter(|(_, at)| !at.is_empty()).collect() }
    }

    /// What is newly cut off while these nodes are down and these leads are out.
    pub fn without(&self, net: &Net, down: &dyn Fn(usize) -> bool, pulled: &HashSet<usize>) -> Cut {
        let devices = net.cut_off(down, pulled);
        let is_cut = |at: &[usize]| {
            at.iter().any(|d| devices.contains(d)) && at.iter().all(|d| devices.contains(d) || down(*d))
        };
        let people = self.seats.iter().filter(|(_, at)| is_cut(at)).map(|(node, _)| *node).collect();
        Cut { devices, people }
    }
}
