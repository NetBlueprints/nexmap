//! "What stops if…?", soberly: what stops, when, what it missed, what goes on, and who
//! notices. The tale of the playful view is made of the same steps.

use std::collections::HashSet;

use crate::net::{Kind, Net, State, Upset};

/// What becomes of one thing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fate {
    GoesOn,
    /// It is off before anything happens, because nothing in its rack gives it power.
    Off,
    /// It goes on without something that it does better with, or with none to spare.
    Less,
    Stops {
        /// Minutes until then, for what a battery carries for a while. 0 is at once.
        after: f32,
        /// Its place in the order in which things stop at that moment, from 1.
        step: usize,
        /// The nearest thing that it had to have.
        because: Option<usize>,
    },
}

/// How it all ends.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// By node.
    pub fates: Vec<Fate>,
    /// Batteries that were used, and how many minutes each one lasts.
    pub batteries: Vec<(usize, f32)>,
    /// What was asked about.
    pub asked: HashSet<usize>,
}

/// Lets trouble run its course, also after the batteries are empty.
pub fn what_if(net: &Net, upset: &Upset) -> Outcome {
    let count = net.nodes.len();
    let mut upset = upset.clone();
    let mut fates: Vec<Fate> =
        net.rest.up.iter().map(|up| if *up { Fate::GoesOn } else { Fate::Off }).collect();
    let mut held: Vec<f32> = net
        .nodes
        .iter()
        .map(|n| if let Kind::Ups { watt_hours } = n.kind { watt_hours } else { 0. })
        .collect();
    let mut batteries: Vec<(usize, f32)> = Vec::new();
    let mut now = 0.;
    // Each round empties a battery, so there are at most as many as those.
    for _ in 0..=count {
        let state = net.solve(&upset);
        note(&mut fates, &state, now);
        let loads = net.loads(&upset, &state);
        let used: Vec<(usize, f32)> = net
            .on_battery(&upset, &state)
            .into_iter()
            .filter_map(|ups| Some((ups, *loads.get(ups)?)))
            .filter(|(_, load)| *load > 0.)
            .collect();
        let left = |(ups, load): &(usize, f32)| held[*ups] / load * 60.;
        let Some(next) = used.iter().map(left).reduce(f32::min) else {
            for node in net.reduced(&upset, &state) {
                fates[node] = Fate::Less;
            }
            break;
        };
        now += next;
        for (ups, load) in used {
            let rest = held[ups] - load * next / 60.;
            // Those that run out within a few seconds of each other do so together.
            if rest / load * 60. < 0.1 {
                held[ups] = 0.;
                upset.empty.insert(ups);
                batteries.push((ups, now));
            } else {
                held[ups] = rest;
            }
        }
    }
    Outcome { fates, batteries, asked: upset.broken }
}

fn note(fates: &mut [Fate], state: &State, now: f32) {
    for (i, fate) in fates.iter_mut().enumerate() {
        if !state.up[i] && !matches!(fate, Fate::Stops { .. } | Fate::Off) {
            *fate = Fate::Stops { after: now, step: state.step[i], because: state.because[i] };
        }
    }
}

impl Outcome {
    pub fn stops(&self, node: usize) -> bool {
        matches!(self.fates.get(node), Some(Fate::Stops { .. }))
    }

    /// What stops, in its order, without what was asked about.
    pub fn stopped(&self) -> Vec<usize> {
        let when = |node: usize| match self.fates[node] {
            Fate::Stops { after, step, .. } => (after, step),
            _ => (f32::MAX, 0),
        };
        let mut all: Vec<usize> =
            (0..self.fates.len()).filter(|n| self.stops(*n) && !self.asked.contains(n)).collect();
        all.sort_by(|a, b| {
            let (a, b) = (when(*a), when(*b));
            a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))
        });
        all
    }

    /// How many people cannot go on.
    pub fn people(&self, net: &Net) -> u64 {
        net.people.iter().filter(|p| self.stops(p.node)).map(|p| u64::from(p.size)).sum()
    }

    /// The way from something that stopped back to where it began, the nearest first.
    pub fn why(&self, node: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut at = node;
        while let Some(Fate::Stops { because: Some(cause), .. }) = self.fates.get(at)
            && !out.contains(cause)
            && *cause != node
        {
            out.push(*cause);
            at = *cause;
        }
        out
    }

    /// "2 devices and 5 services stop at once, and 1 device after 44 minutes. 3 people cannot
    /// go on."
    pub fn words(&self, net: &Net) -> String {
        let plural = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
        let mut moments: Vec<(f32, usize, usize)> = Vec::new();
        for node in self.stopped() {
            let Fate::Stops { after, .. } = self.fates[node] else { continue };
            if !matches!(moments.last(), Some((at, ..)) if *at == after) {
                moments.push((after, 0, 0));
            }
            if let Some((_, gear, services)) = moments.last_mut() {
                match net.nodes[node].kind {
                    Kind::Service(_) => *services += usize::from(net.counts_as_service(node)),
                    Kind::Person(_) => {}
                    _ => *gear += 1,
                }
            }
        }
        moments.retain(|(_, gear, services)| gear + services > 0);
        let mut parts = Vec::new();
        for (i, (after, gear, services)) in moments.iter().enumerate() {
            let mut what = Vec::new();
            if *gear > 0 {
                what.push(plural(*gear, "device"));
            }
            if *services > 0 {
                what.push(plural(*services, "service"));
            }
            let verb = match i {
                0 if gear + services == 1 => " stops",
                0 => " stop",
                _ => "",
            };
            let when = if *after == 0. {
                "at once".to_owned()
            } else if *after < 1.5 {
                "after a minute".to_owned()
            } else {
                format!("after {} minutes", crate::lasts::whole(*after))
            };
            parts.push(format!("{}{verb} {when}", what.join(" and ")));
        }
        const SHOWN: usize = 3;
        let more = parts.len().saturating_sub(SHOWN);
        parts.truncate(SHOWN);
        if more > 0 {
            parts.push("more later".into());
        }
        let last = parts.pop();
        let mut text = match (parts.is_empty(), last) {
            (_, None) => "Nothing else stops.".to_owned(),
            (true, Some(last)) => format!("{last}."),
            (false, Some(last)) => format!("{}, and {last}.", parts.join(", ")),
        };
        match self.people(net) {
            0 => {}
            1 => text += " 1 person cannot go on.",
            n => text += &format!(" {n} people cannot go on."),
        }
        text
    }
}
