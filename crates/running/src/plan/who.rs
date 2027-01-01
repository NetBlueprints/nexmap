//! Who notices, as far as it is known, and who looks after what stops. Somebody of whom nothing says
//! what they use is not told as unharmed.

use super::{Ask, Design, Is, Key};

const NOT_SAID: &str = "Not said who uses this.";

impl Design {
    /// Whether it is said what somebody uses, or what they sit at.
    pub fn says_use(&self, person: usize) -> bool {
        let Some(Key::Person(id)) = self.things.get(person).map(|t| &t.key) else { return false };
        let own = self.document.as_ref().and_then(|d| d.people.get(id.as_str()));
        own.is_some_and(|p| !p.needs.is_empty() || !p.devices.is_empty())
    }

    /// Whether one of the teams that somebody is in says it for them.
    fn team_says(&self, person: usize) -> bool {
        let Some(Key::Person(id)) = self.things.get(person).map(|t| &t.key) else { return false };
        let own = self.document.as_ref().and_then(|d| d.people.get(id.as_str()));
        let teams = own.into_iter().flat_map(|p| &p.teams);
        teams.filter_map(|t| self.at(&Key::Person(t.clone()))).any(|team| self.says_use(team))
    }

    /// Whether nothing says what somebody uses, so that nobody knows if they notice.
    fn is_use_unsaid(&self, person: usize) -> bool {
        !self.says_use(person) && !self.team_says(person)
    }

    /// People whose use is known, and those of whom nothing says it.
    pub fn users_said(&self) -> (u32, u32) {
        let mut out = (0u32, 0u32);
        for (i, thing) in self.things.iter().enumerate() {
            let Is::People(n) = thing.is else { continue };
            let own = if self.is_use_unsaid(i) { &mut out.1 } else { &mut out.0 };
            *own = own.saturating_add(n);
        }
        out
    }

    /// "Not said who uses this.", or of how many it is not said.
    pub fn unsaid_users(&self) -> Option<String> {
        match self.users_said() {
            (_, 0) => None,
            (0, _) => Some(NOT_SAID.into()),
            (_, open) => Some(unsaid_words(open)),
        }
    }

    /// "15 services for 4 people", and of whom it is not said.
    pub fn use_words(&self) -> String {
        let services = match self.count(|i| *i == Is::Service) {
            1 => "1 service".to_owned(),
            n => format!("{n} services"),
        };
        let people = |n: u32| if n == 1 { "1 person".to_owned() } else { format!("{n} people") };
        match self.users_said() {
            (0, 0) => format!("{services}, and nobody who uses them yet"),
            (0, _) => format!("{services}. Not said who uses them."),
            (known, 0) => format!("{services} for {}", people(known)),
            (known, open) => format!("{services} for {}. {}", people(known), unsaid_words(open)),
        }
    }
}

/// "Not said what 2 others use."
fn unsaid_words(n: u32) -> String {
    if n == 1 { "Not said what one other uses.".into() } else { format!("Not said what {n} others use.") }
}

impl Ask {
    /// The people there is something to say about: who notices, and who is known to go on.
    pub fn known_people(&self, design: &Design) -> Vec<usize> {
        let all = 0..design.things.len();
        all.filter(|i| matches!(design.things[*i].is, Is::People(_)) && !self.is_broken(*i))
            .filter(|i| self.notices(*i) || design.is_off(*i) || design.says_use(*i))
            .collect()
    }

    /// "Nobody notices.", as far as that is known.
    pub fn notice_words(&self, design: &Design) -> String {
        let heads = |i: &usize| if let Is::People(n) = design.things[*i].is { n } else { 0 };
        let known = self.known_people(design);
        let noticing: u32 =
            known.iter().filter(|i| self.notices(**i)).map(heads).fold(0, u32::saturating_add);
        let all = 0..design.things.len();
        let open = all.filter(|i| matches!(design.things[*i].is, Is::People(_)) && !self.is_broken(*i));
        let open = open.filter(|i| !known.contains(i) && design.is_use_unsaid(*i));
        let open: u32 = open.map(|i| heads(&i)).fold(0, u32::saturating_add);
        let more = |said: String| if open == 0 { said } else { format!("{said} {}", unsaid_words(open)) };
        let everybody = open == 0 && known.iter().all(|i| self.notices(*i) || design.is_off(*i));
        match noticing {
            _ if known.is_empty() && open > 0 => NOT_SAID.into(),
            _ if known.is_empty() => "Nobody in this design uses anything yet.".into(),
            0 if open > 0 => more("Nobody notices, as far as is written down.".into()),
            0 => "Nobody notices.".into(),
            _ if everybody => "Everybody notices.".into(),
            1 => more("One person notices.".into()),
            n => more(format!("{n} people notice.")),
        }
    }

    /// Who looks after what stops, and what of it. The ones with the most of it come first.
    pub fn keepers(&self, design: &Design) -> Vec<(usize, Vec<usize>)> {
        let Some(document) = &design.document else { return Vec::new() };
        let mut out: Vec<(usize, Vec<usize>)> = Vec::new();
        for (i, thing) in design.things.iter().enumerate() {
            let stops = self.end_in_use(design, i).is_finite() && !design.is_off(i) && thing.folded.is_none();
            let Some(own) = thing.key.service().filter(|_| stops) else { continue };
            let keepers = document.services.get(own.as_str()).into_iter().flat_map(|s| &s.keepers);
            for who in keepers.filter_map(|k| design.at(&Key::Person(k.clone()))) {
                match out.iter_mut().find(|o| o.0 == who) {
                    Some(own) if own.1.contains(&i) => {}
                    Some(own) => own.1.push(i),
                    None => out.push((who, vec![i])),
                }
            }
        }
        out.sort_by_key(|o| (std::cmp::Reverse(o.1.len()), o.0));
        out
    }
}
