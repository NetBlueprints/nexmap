//! What still runs when something fails, and has lost its way out or to the rest. The Sheet,
//! the Plan, Rooms and the page to send all ask here, so they all say the same.

use std::collections::HashSet;

use nexmap_model::{Document, Id};
use nexmap_plan::blast::{StressTest, Target};

use crate::net::Net;

/// The ways through a design. Keep one for as long as the design stays the same.
pub struct Ways {
    test: StressTest,
    /// People who say nothing of what they need, with the devices they are at: they notice when
    /// all of these are cut off.
    seats: Vec<(Id, Vec<Id>)>,
}

/// What is cut off. None of it has failed itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cut {
    pub devices: HashSet<Id>,
    pub people: HashSet<Id>,
}

impl Ways {
    pub fn new(document: &Document) -> Self {
        let seats = document.people.iter().filter(|p| p.needs.is_empty() && !p.devices.is_empty());
        Self {
            test: StressTest::new(document),
            seats: seats.map(|p| (p.id.clone(), p.devices.clone())).collect(),
        }
    }

    /// What is cut off before anything happens, because its way leads through gear without power.
    pub fn dark(&self, net: &Net) -> Cut {
        let off = net.nodes.iter().zip(&net.rest.up).filter(|(_, up)| !**up);
        self.without(off.filter_map(|(n, _)| n.device.as_ref()), &HashSet::new())
    }

    /// What is cut off while these devices are down and these links are out.
    pub fn without<'a>(&self, down: impl IntoIterator<Item = &'a Id>, links: &HashSet<Id>) -> Cut {
        let down: HashSet<&Id> = down.into_iter().collect();
        if down.is_empty() && links.is_empty() {
            return Cut::default();
        }
        let devices = self.test.without(down.iter().copied(), links, &Target::default()).isolated;
        let is_cut = |at: &Vec<Id>| {
            at.iter().any(|d| devices.contains(d))
                && at.iter().all(|d| devices.contains(d) || down.contains(d))
        };
        let people = self.seats.iter().filter(|(_, at)| is_cut(at)).map(|(id, _)| id.clone()).collect();
        Cut { devices, people }
    }
}
