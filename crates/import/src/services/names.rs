//! Which thing a name means, and which ones it could mean.

use std::collections::HashMap;

use nexmap_model::DeviceType;
use nexmap_services::{apart, fills};

use super::{
    Meant,
    words::{bare, kind_of},
};
use crate::kinds::named_kind;

/// Something that a name in the table could be.
#[derive(Clone, Debug)]
pub(super) struct Thing {
    pub meant: Meant,
    pub name: String,
    pub about: String,
    pub kind: Option<String>,
    pub device: Option<DeviceType>,
    /// What it is on, as it is looked for.
    pub on: Vec<String>,
}

/// A name as it is looked for. Capitals, spaces and what stands in their place do not matter.
pub(super) fn key(name: &str) -> String {
    // Without its dots an address would be another one.
    if name.trim().parse::<std::net::IpAddr>().is_ok() {
        return name.trim().to_lowercase();
    }
    name.chars()
        .filter(|c| !matches!(c, '-' | '_' | '.') && !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

#[derive(Default)]
pub(super) struct Index {
    pub things: Vec<Thing>,
    /// What each is told apart by, as looking for what is near goes through all of them.
    marks: Vec<Marks>,
    by_key: HashMap<String, Vec<usize>>,
}

impl Index {
    pub fn new(things: Vec<Thing>) -> Self {
        let mut index = Self::default();
        things.into_iter().for_each(|thing| index.add(thing));
        index
    }

    pub fn add(&mut self, thing: Thing) {
        // Elsewhere "Caddy (reverse proxy)" is only called Caddy.
        let own = Marks::of(&bare(&thing.name).0);
        let mut keys = vec![key(&thing.name), own.key.clone()];
        keys.dedup();
        for own in keys.into_iter().filter(|k| !k.is_empty()) {
            self.by_key.entry(own).or_default().push(self.things.len());
        }
        self.marks.push(own);
        self.things.push(thing);
    }

    /// The one of this name on that way down, as far as both are known. One Docker of several is
    /// told from the others by what it is on.
    pub fn on_way(&self, name: &str, way: &[String]) -> Option<&Thing> {
        let way: Vec<String> = way.iter().map(|w| key(w)).collect();
        let fits = |t: &&Thing| t.on.iter().zip(&way).all(|(a, b)| a == b);
        let all: Vec<&Thing> = self.named(name).iter().map(|i| &self.things[*i]).filter(fits).collect();
        let sure = all.iter().filter(|t| !t.on.is_empty()).collect::<Vec<_>>();
        match (sure.as_slice(), all.as_slice()) {
            ([one], _) => Some(one),
            ([], [one]) => Some(one),
            _ => None,
        }
    }

    /// "DNS on dc-1", as lists write it where there are several DNS.
    pub fn named_on(&self, name: &str) -> Vec<usize> {
        let apart = [" on ", " auf ", " @ "].iter().find_map(|word| name.rsplit_once(word));
        let Some((name, place)) = apart else { return Vec::new() };
        let place = key(place);
        self.named(name).iter().copied().filter(|i| self.things[*i].on.first() == Some(&place)).collect()
    }

    pub fn has(&self, name: &str) -> bool {
        self.by_key.contains_key(&key(name))
    }

    /// Those of this name.
    pub fn named(&self, name: &str) -> &[usize] {
        self.by_key.get(&key(name)).map_or(&[], Vec::as_slice)
    }
}

struct Marks {
    key: String,
    letters: usize,
    /// "dc01.example.net" without what follows the first dot.
    head: Option<String>,
    words: Vec<String>,
    signs: Vec<String>,
}

impl Marks {
    fn of(name: &str) -> Self {
        let own = key(name);
        let (words, signs) = parts(name);
        let head = name.split_once('.').map(|(head, _)| key(head)).filter(|h| h.len() > 1);
        Self { letters: own.chars().count(), key: own, head, words, signs }
    }
}

/// The words of a name, and the numbers and single letters that tell its like apart.
fn parts(name: &str) -> (Vec<String>, Vec<String>) {
    let mut all: Vec<String> = Vec::new();
    let mut last = None;
    for c in name.chars().take(80).flat_map(char::to_lowercase) {
        let is = if c.is_numeric() {
            'n'
        } else if c.is_alphabetic() {
            'a'
        } else {
            ' '
        };
        if is != ' ' {
            match all.last_mut().filter(|_| last == Some(is)) {
                Some(word) => word.push(c),
                None => all.push(c.to_string()),
            }
        }
        last = Some(is);
    }
    let is_sign = |w: &String| w.starts_with(char::is_numeric) || w.chars().count() == 1;
    let (signs, words): (Vec<String>, Vec<String>) = all.into_iter().partition(is_sign);
    let bare = |s: String| {
        let short = s.trim_start_matches('0').to_owned();
        if short.is_empty() { s } else { short }
    };
    (words, signs.into_iter().map(bare).collect())
}

/// The things that a name is near to, the nearest first. "DC03" is not near to "DC02", as a
/// number is what tells them apart.
pub(super) fn near(name: &str, index: &Index) -> Vec<usize> {
    let own = Marks::of(name);
    if own.letters < 2 {
        return Vec::new();
    }
    let kind = kind_of(name).map(|k| k.slug);
    let device = named_kind(name).map(|(kind, _)| kind);
    let rank = |(thing, there): (&Thing, &Marks)| {
        let is_same_head = match (&own.head, &there.head) {
            (Some(a), Some(b)) => a == b,
            (Some(a), None) => *a == there.key,
            (None, Some(b)) => *b == own.key,
            _ => false,
        };
        if is_same_head {
            return Some(0);
        }
        if kind.zip(thing.kind.as_deref()).is_some_and(|(asked, k)| fills(k, asked) || fills(asked, k)) {
            return Some(2);
        }
        // "The firewall", where there is one.
        if device.is_some() && thing.device == device {
            return Some(2);
        }
        let within =
            |few: &[String], many: &[String]| !few.is_empty() && few.iter().all(|w| many.contains(w));
        let is_part = within(&own.words, &there.words) || within(&there.words, &own.words);
        if own.signs != there.signs {
            // "Exchange" may well be "Exchange 2019".
            let says = own.words.iter().chain(&there.words).any(|w| w.chars().count() > 2);
            let is_less = own.signs.is_empty() && within(&own.words, &there.words)
                || there.signs.is_empty() && within(&there.words, &own.words);
            return (is_less && says).then_some(3);
        }
        let most = match own.letters.min(there.letters) {
            0..=3 => 0,
            4..=7 => 1,
            _ => 2,
        };
        // Too short for a wrong letter, but not for two that changed places.
        let turned = |a: &str, b: &str| {
            let letters = |t: &str| {
                let mut all: Vec<char> = t.chars().collect();
                all.sort_unstable();
                all
            };
            letters(a) == letters(b)
        };
        if own.letters == 3 && turned(&own.key, &there.key) {
            return Some(1);
        }
        let is_alike = own.letters.max(there.letters) < 60 && own.letters.abs_diff(there.letters) <= most;
        if is_alike && (1..=most).contains(&apart(&own.key, &there.key)) {
            return Some(1);
        }
        if is_part {
            return Some(2);
        }
        let holds = |a: &Marks, b: &Marks| a.letters > 4 && b.key.contains(&a.key);
        (holds(&own, there) || holds(there, &own)).then_some(4)
    };
    let all = index.things.iter().zip(&index.marks).enumerate();
    let mut all: Vec<(i32, usize)> = all.filter_map(|(i, both)| Some((rank(both)?, i))).collect();
    all.sort_unstable();
    all.into_iter().map(|(_, i)| i).take(8).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_near_is_not_only_one_letter_away() {
        let things =
            ["DC01", "DC02", "Exchange 2019", "SRV-FILE", "Print server", "mail"].map(|name| Thing {
                meant: Meant::LeaveOut,
                name: name.into(),
                about: String::new(),
                kind: None,
                device: None,
                on: Vec::new(),
            });
        let index = Index::new(things.into());
        let is = |name: &str| {
            near(name, &index).iter().map(|i| index.things[*i].name.as_str()).collect::<Vec<_>>()
        };
        assert_eq!(is("dc01.example.net"), ["DC01"]);
        assert_eq!(is("DC1"), ["DC01"]);
        assert_eq!(is("SRV-DC02"), ["DC02"]);
        assert_eq!(is("Exchange"), ["Exchange 2019"]);
        assert_eq!(is("SVR-FILE"), ["SRV-FILE"]);
        assert_eq!(is("Fileserver"), Vec::<&str>::new());
        assert_eq!(is("Exchange archive"), Vec::<&str>::new());
        assert_eq!(is("DC03"), Vec::<&str>::new());
        assert_eq!(is("mial"), ["mail"]);
        assert_eq!(is("printserver"), ["Print server"]);
        assert_eq!(key("Print-Server"), key("print server"));
        assert_ne!(key("10.0.1.11"), key("10.0.11.1"));
    }
}
