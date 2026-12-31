//! Names from somebody's table that nobody has explained yet: who needs them, what runs on them,
//! and what they turn out to be.
//!
//! A name and an answer are never both there. The name counts only while nothing answers it, as a
//! version that does not know of it may answer and keep it, and [`Document::settle_names`] takes
//! it away with the next change.

use crate::*;

/// A name that is still open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenName {
    /// As the table has it.
    pub name: String,
    /// The services and the people that need it.
    pub needed_by: Vec<Id>,
    /// The services that run on it.
    pub carries: Vec<Id>,
}

impl OpenName {
    /// Whatever waits for it, each once.
    pub fn waiting(&self) -> Vec<Id> {
        let more = self.carries.iter().filter(|id| !self.needed_by.contains(id));
        self.needed_by.iter().chain(more).cloned().collect()
    }
}

fn open(name: &Option<String>, is_answered: bool) -> Option<&str> {
    name.as_deref().map(str::trim).filter(|name| !is_answered && !name.is_empty())
}

fn is_one(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

impl Need {
    /// What a table calls it, while nobody has said what that is.
    pub fn open_name(&self) -> Option<&str> {
        open(&self.named, !self.any_of.is_empty())
    }

    pub fn is_called(&self, name: &str) -> bool {
        self.open_name().is_some_and(|own| is_one(own, name))
    }
}

impl Service {
    /// What a table says it runs on, while nobody has said what that is.
    pub fn open_place(&self) -> Option<&str> {
        open(&self.runs_on_named, !self.runs_on.is_empty())
    }
}

impl Document {
    /// The names that are still open, those that most wait for first.
    pub fn open_names(&self) -> Vec<OpenName> {
        let mut out: Vec<OpenName> = Vec::new();
        let mut at = std::collections::HashMap::new();
        let mut of = |name: &str| {
            *at.entry(name.to_lowercase()).or_insert_with(|| {
                out.push(OpenName { name: name.to_owned(), needed_by: Vec::new(), carries: Vec::new() });
                out.len() - 1
            })
        };
        let services = self.services.iter().map(|s| (&s.id, &s.needs));
        let people = self.people.iter().map(|p| (&p.id, &p.needs));
        let mut found: Vec<(usize, &Id, bool)> = Vec::new();
        for (id, needs) in services.chain(people) {
            found.extend(needs.iter().filter_map(Need::open_name).map(|name| (of(name), id, true)));
        }
        found.extend(self.services.iter().filter_map(|s| Some((of(s.open_place()?), &s.id, false))));
        for (at, id, is_needed) in found {
            let own = if is_needed { &mut out[at].needed_by } else { &mut out[at].carries };
            if own.last() != Some(id) {
                own.push(id.clone());
            }
        }
        out.sort_by_key(|own| std::cmp::Reverse(own.needed_by.len() + own.carries.len()));
        out
    }

    /// Says what a name is, wherever it is open. Of several, `each` is needed, or any one will do.
    /// Returns the services that cannot run on that, where it stays open.
    pub fn answer_name(&mut self, name: &str, all: &[Target], each: bool) -> Vec<Id> {
        let all: Vec<Target> = all.iter().filter(|t| self.has(t)).cloned().collect();
        if all.is_empty() {
            return Vec::new();
        }
        let answer = |own: Option<&Id>, needs: &mut Vec<Need>| {
            let was = std::mem::take(needs);
            for need in was {
                if !need.is_called(name) {
                    needs.push(need);
                    continue;
                }
                // Nothing needs itself, and nothing the same thing twice.
                let fits: Vec<Target> = all.iter().filter(|t| t.service_id() != own).cloned().collect();
                let groups = if each { fits.into_iter().map(|t| vec![t]).collect() } else { vec![fits] };
                let mut first = Some(need.id.clone());
                for any_of in groups {
                    let is_there = |n: &Need| {
                        n.any_of.len() == any_of.len() && any_of.iter().all(|t| n.any_of.contains(t))
                    };
                    if !any_of.is_empty() && !needs.iter().any(is_there) {
                        let id = first.take().unwrap_or_default();
                        needs.push(Need { id, any_of, named: None, ..need.clone() });
                    }
                }
            }
        };
        let mut stuck = Vec::new();
        for own in self.open_names().into_iter().filter(|o| is_one(&o.name, name)) {
            for id in &own.needed_by {
                self.services.update(id.as_str(), |s| answer(Some(id), &mut s.needs));
                self.people.update(id.as_str(), |p| answer(None, &mut p.needs));
            }
            for id in own.carries {
                let on: Vec<Target> = all.iter().filter(|t| self.can_run_on(&id, t)).cloned().collect();
                if on.is_empty() {
                    stuck.push(id);
                } else {
                    self.services.update(id.as_str(), |s| (s.runs_on, s.runs_on_named) = (on, None));
                }
            }
        }
        stuck
    }

    /// Leaves a name out wherever it is open.
    pub fn forget_name(&mut self, name: &str) {
        for own in self.open_names().into_iter().filter(|o| is_one(&o.name, name)) {
            for id in own.needed_by {
                self.services.update(id.as_str(), |s| s.needs.retain(|n| !n.is_called(name)));
                self.people.update(id.as_str(), |p| p.needs.retain(|n| !n.is_called(name)));
            }
            for id in own.carries {
                self.services.update(id.as_str(), |s| s.runs_on_named = None);
            }
        }
    }

    /// Takes the names away that have an answer by now, in whatever way it came.
    pub fn settle_names(&mut self) {
        let is_done = |n: &Need| n.named.is_some() && n.open_name().is_none();
        let settle = |needs: &mut Vec<Need>| {
            needs.iter_mut().filter(|n| is_done(n)).for_each(|n| n.named = None);
        };
        let has = |s: &&Service| {
            s.needs.iter().any(is_done) || s.runs_on_named.is_some() && s.open_place().is_none()
        };
        let services: Vec<Id> = self.services.iter().filter(has).map(|s| s.id.clone()).collect();
        for id in services {
            self.services.update(id.as_str(), |s| {
                settle(&mut s.needs);
                if s.open_place().is_none() {
                    s.runs_on_named = None;
                }
            });
        }
        let people = self.people.iter().filter(|p| p.needs.iter().any(is_done));
        for id in people.map(|p| p.id.clone()).collect::<Vec<_>>() {
            self.people.update(id.as_str(), |p| settle(&mut p.needs));
        }
    }

    /// How many devices have a price. NexMap for the web has a field for it.
    pub fn priced(&self) -> usize {
        self.devices.iter().filter(|d| d.price_usd.is_some_and(|p| p > 0.)).count()
    }

    /// How many lines of the list of what to buy have stock, spares or a note.
    pub fn stocked(&self) -> usize {
        let says = |p: &&Purchase| p.have.is_some() || p.spare.is_some() || p.note.is_some();
        self.purchases.iter().filter(says).count()
    }

    /// The design without what things cost, what lies in stock and the notes about buying: that is for
    /// whoever does the job. What somebody added stays, with how many. `None` where it says nothing.
    pub fn without_buying(&self) -> Option<Self> {
        let priced = self.devices.iter().filter(|d| d.price_usd.is_some());
        let priced: Vec<&Id> = priced.map(|d| &d.id).collect();
        if priced.is_empty() && self.purchases.is_empty() {
            return None;
        }
        let mut out = self.clone();
        for id in &priced {
            out.devices.update(id.as_str(), |d| d.price_usd = None);
        }
        out.purchases = Default::default();
        for p in self.purchases.iter().filter(|p| p.own == Some(true)) {
            let (id, name) = (p.id.clone(), p.name.clone());
            let bare = Purchase { id, own: Some(true), name, quantity: p.quantity, ..Purchase::new() };
            out.purchases.insert(bare);
        }
        (out != *self).then_some(out)
    }

    /// The design without the words of somebody's table, for whoever may not see any names. `None` where there are none.
    pub fn without_own_words(&self) -> Option<Self> {
        let mut out = self.clone();
        let is_named = |needs: &[Need]| needs.iter().any(|n| n.named.is_some());
        let has = |s: &&Service| s.priority.is_some() || s.runs_on_named.is_some() || is_named(&s.needs);
        let services: Vec<&Id> = self.services.iter().filter(has).map(|s| &s.id).collect();
        let people: Vec<&Id> = self.people.iter().filter(|p| is_named(&p.needs)).map(|p| &p.id).collect();
        for id in &services {
            out.services.update(id.as_str(), |s| {
                (s.priority, s.runs_on_named) = (None, None);
                s.needs.iter_mut().for_each(|n| n.named = None);
            });
        }
        for id in &people {
            out.people.update(id.as_str(), |p| p.needs.iter_mut().for_each(|n| n.named = None));
        }
        (services.len() + people.len() > 0).then_some(out)
    }

    /// "Nobody has said yet what “mail server” is, which 3 services need." Whatever is said of
    /// what stops is too low while there is one.
    pub fn open_words(&self) -> Option<String> {
        let all = self.open_names();
        let mut names: Vec<String> = all.iter().take(2).map(|own| format!("“{}”", own.name)).collect();
        let more = all.len().saturating_sub(names.len());
        if more > 0 {
            names.push(format!("{more} more"));
        }
        let last = names.pop()?;
        let is = if all.len() == 1 { "is" } else { "are" };
        let names = if names.is_empty() { last } else { format!("{} and {last}", names.join(", ")) };
        let needed: std::collections::HashSet<&Id> = all.iter().flat_map(|own| &own.needed_by).collect();
        let carried: std::collections::HashSet<&Id> = all.iter().flat_map(|own| &own.carries).collect();
        let who: std::collections::HashSet<&&Id> = needed.iter().chain(&carried).collect();
        let is_people = who.iter().any(|id| self.people.contains(id.as_str()));
        let s = if who.len() == 1 { "s" } else { "" };
        let does = match (needed.is_empty(), carried.is_empty()) {
            (false, true) => format!("need{s}"),
            (true, false) => format!("run{s} on"),
            _ => format!("need{s} or run{s} on"),
        };
        let who = match (who.len(), is_people) {
            (1, true) => "1 person or team".to_owned(),
            (1, false) => "1 service".into(),
            (n, false) => format!("{n} services"),
            (n, true) => format!("{n} services and people"),
        };
        Some(format!("Nobody has said yet what {names} {is}, which {who} {does}."))
    }
}
