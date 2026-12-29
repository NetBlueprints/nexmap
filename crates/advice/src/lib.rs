//! "What helps most?": the few single changes that would make a design hold out better, best
//! first, each with what it saves.
//!
//! Nothing here has a view of its own about failures. What is cut off is what the stress test
//! says, and what goes dark is what "If a feed fails" says. Every change is made on a copy, and
//! what is promised is the difference between the two tests. See [`look`].

mod change;
mod network;
mod power;
mod promise;
mod sums;
mod words;

use std::collections::HashSet;

use nexmap_model::{Document, Id};
use nexmap_rack::Feed;

pub use change::Change;
pub use network::{at_home, takes_a_twin};
pub use promise::{Promise, Today, When};
pub use sums::{WEIGHTS, weight};

/// The most lines there are. After one is done the next comes up.
pub const MOST: usize = 5;

/// What the answer may be about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    /// The network, and the power in the racks.
    #[default]
    Everything,
    /// Only the power in the racks, for whoever is looking at them.
    Racks,
}

/// What a change takes, the cheapest first. Nothing here has a price: only a design that has
/// prices says any.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Cost {
    /// A cord that is there goes in an outlet that is there.
    Nothing,
    /// A cable between two ports that are known to be free.
    OnlyCable,
    /// A cable, and a look whether both ends have a port for it.
    Cable,
    Supply,
    Strip,
    Device,
}

impl Cost {
    pub const ALL: [Self; 6] =
        [Self::Nothing, Self::OnlyCable, Self::Cable, Self::Supply, Self::Strip, Self::Device];

    pub fn label(self) -> &'static str {
        match self {
            Self::Nothing => "Costs nothing",
            Self::OnlyCable => "Only a cable",
            Self::Cable => "A cable",
            Self::Supply => "A power supply",
            Self::Strip => "A power strip",
            Self::Device => "A device",
        }
    }
}

/// One thing that can fail.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Trouble {
    Device(Id),
    /// A link, or all of a port channel.
    Links(Vec<Id>),
    Feed(Feed),
}

/// One change, with what it does when the thing it is for fails.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub change: Change,
    /// "A second link from ACC-2 to CORE-2".
    pub title: String,
    /// What happens today, by itself: "ACC-2 loses the internet if CORE-1 fails."
    pub today: String,
    /// What happens today, and what happens with this.
    pub says: String,
    /// What to look at first, such as which ports are free.
    pub note: Option<String>,
    pub cost: Cost,
    pub trouble: Trouble,
    /// How many devices are lost when that fails, today and with this. For a feed that is
    /// alike when all that stays on by it still has no way out.
    pub before: usize,
    pub after: usize,
    /// The devices that are lost today and are not with this, as far as it is for them. When a
    /// feed fails, also those that stay on.
    pub saved: Vec<Id>,
    /// Those of them that go dark themselves today, when a feed fails, and stay on with this.
    pub dark: Vec<Id>,
    /// Those of [`Self::dark`] that stay on, and are still cut off by what else goes dark.
    pub still: Vec<Id>,
    /// Gear that has no power today, whatever fails, and has it with this, also when that feed
    /// fails. It is what the line is about where there is any, and is [`Self::saved`] then.
    pub wakes: Vec<Id>,
    /// How much less is lost over everything that can fail, by [`weight`].
    pub worth: usize,
}

/// The answer, or as much of it as there is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Advice {
    pub lines: Vec<Line>,
    /// Without lines, why there is nothing to add. With lines, what is worth knowing besides.
    pub notes: Vec<String>,
}

/// Works out what would help most. It hands over what it has as it goes on, and the whole of it
/// at the end. `None` when `stop` says so: the design has changed, or nobody waits any more.
///
/// The same design always gets the same answer.
pub fn look(
    document: &Document,
    scope: Scope,
    stop: &dyn Fn() -> bool,
    heard: &mut dyn FnMut(Advice),
) -> Option<Advice> {
    let sums = sums::Sums::new(document);
    let mut found = Vec::new();
    power::find(&sums, stop, &mut found)?;
    let first = settle(&sums, &found, stop)?;
    if scope == Scope::Racks {
        return Some(words::advice(&sums, scope, first));
    }
    if !first.is_empty() {
        heard(Advice { lines: first, notes: Vec::new() });
    }
    network::find(&sums, stop, &mut |more, stop| {
        found.extend(more);
        let lines = settle(&sums, &found, stop)?;
        if !lines.is_empty() {
            heard(Advice { lines, notes: Vec::new() });
        }
        Some(())
    })?;
    let mut lines = settle(&sums, &found, stop)?;
    if !lines.iter().any(|line| matches!(line.change, Change::Link { .. } | Change::Twin(_))) {
        // Better a small step than none, where something hangs on one device all the same.
        found.extend(network::small(&sums));
        lines = settle(&sums, &found, stop)?;
    }
    Some(words::advice(&sums, scope, lines))
}

/// A change that has been tried, before anything is said about it.
#[derive(Clone, Debug)]
pub(crate) struct Tried {
    pub change: Change,
    pub cost: Cost,
    /// What stands in the way of it, or goes in between.
    pub note: Option<String>,
    /// The failure it is mainly for.
    pub trouble: Trouble,
    pub worth: usize,
    /// What stays on when a feed fails, by weight and by number, whether or not it still has a
    /// way out. It decides only where nothing less is lost.
    pub stays_on: (usize, usize),
    /// Gear without any power today that has it with this. That goes before all that a failure
    /// could do.
    pub wakes: Vec<Id>,
    /// The devices it is for, where the test would count others in that gain nothing by it.
    pub only: Option<HashSet<Id>>,
    /// It keeps little, and is only told where nothing keeps more.
    pub small: bool,
    /// Things to do: fewer is better among equals.
    pub steps: usize,
    /// Changes alike have the same word, and only the best of them is told.
    pub kin: String,
    /// Breaks the last ties, so that the order is always the same.
    pub name: String,
}

/// Puts "ACC-2" before "ACC-10".
pub(crate) fn natural(name: &str) -> (usize, &str) {
    (name.len(), name)
}

/// Puts what was tried in order, and tells the best few. Each is made on a copy of the design
/// first and goes through the tests that people have in the app: what does not hold there, or
/// breaks a rule that is kept, is not told.
fn settle(sums: &sums::Sums, found: &[Tried], stop: &dyn Fn() -> bool) -> Option<Vec<Line>> {
    let mut order: Vec<&Tried> = found.iter().collect();
    let on = |t: &Tried| if t.worth == 0 { t.stays_on } else { Default::default() };
    order.sort_by(|a, b| {
        (b.wakes.len(), b.worth, on(b), a.cost, a.steps, natural(&a.name), &a.kin).cmp(&(
            a.wakes.len(),
            a.worth,
            on(a),
            b.cost,
            b.steps,
            natural(&b.name),
            &b.kin,
        ))
    });
    let mut lines: Vec<Line> = Vec::new();
    let mut kin: HashSet<&str> = HashSet::new();
    let mut gear = 0;
    for tried in order {
        if lines.len() == MOST {
            break;
        }
        // Nobody buys more than a device or two at a time.
        if kin.contains(tried.kin.as_str()) || (tried.cost == Cost::Device && gear == 2) {
            continue;
        }
        if stop() {
            return None;
        }
        if let Some(mut line) = sums.prove(tried) {
            let alike = found.iter().filter(|t| t.kin == tried.kin);
            let mut others: Vec<&str> =
                alike.filter(|t| t.name != tried.name).map(|t| t.name.as_str()).collect();
            others.sort_unstable_by_key(|name| natural(name));
            others.dedup();
            if !others.is_empty() {
                line.note = Some(words::and_alike(line.note.as_deref(), &others));
            }
            gear += usize::from(tried.cost == Cost::Device);
            kin.insert(&tried.kin);
            lines.push(line);
        }
    }
    Some(lines)
}

#[cfg(test)]
mod tests;
