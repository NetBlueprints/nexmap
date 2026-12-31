//! What a drawing is made from. With names left out that is a copy that has none, so that no
//! page, title, legend or list can say one, whichever part of this crate draws it.

use std::{borrow::Cow, collections::HashMap, sync::Arc};

use nexmap_engine::{analyze_health, health::HealthReport, ip};
use nexmap_model::{Document, Id};
use nexmap_plan::{
    colour::{ColourBy, ColourView, Tag, colour_view},
    nameless::{Nameless, letters},
};

use crate::diagram::{self, DiagramOptions, Scene, Scope};

/// What is worked out once about the whole design, and marked on every drawing of it.
#[derive(Default)]
pub(crate) struct Found {
    pub view: Option<ColourView>,
    pub health: Option<HealthReport>,
}

pub(crate) struct Taken<'a> {
    pub document: Cow<'a, Document>,
    pub options: Cow<'a, DiagramOptions>,
    pub found: Found,
}

impl<'a> Taken<'a> {
    pub fn new(document: &'a Document, options: &'a DiagramOptions) -> Self {
        Self::for_page(document, options, options.labels)
    }

    /// As [`Self::new`], for a page that may say names where the drawing does not.
    pub fn for_page(document: &'a Document, options: &'a DiagramOptions, names: bool) -> Self {
        let mut found = Found {
            view: options.colour_by.map(|by| colour_view(document, by, None)),
            health: options.risks.then(|| analyze_health(document)),
        };
        if names {
            relabel(&mut found, options, None);
            return Self { document: Cow::Borrowed(document), options: Cow::Borrowed(options), found };
        }
        let bare = Nameless::of(document);
        relabel(&mut found, options, Some(&bare));
        let new = |ids: &[Id]| ids.iter().filter_map(|id| bare.id(id)).collect::<Vec<_>>();
        if let Some(view) = &mut found.view {
            for tags in [&mut view.devices, &mut view.links] {
                *tags = tags.drain().filter_map(|(id, tag)| Some((bare.id(&id)?, tag))).collect();
            }
        }
        if let Some(health) = &mut found.health {
            for ids in [&mut health.single_points, &mut health.critical_links, &mut health.conflicting_links]
            {
                *ids = new(ids);
            }
            health.issues.clear();
        }
        let scope = match &options.scope {
            Scope::Whole => Scope::Whole,
            Scope::Only(ids) => Scope::Only(ids.iter().filter_map(|id| bare.id(id)).collect()),
        };
        let options = DiagramOptions { scope, author: String::new(), ..options.clone() };
        Self { document: Cow::Owned(bare.document), options: Cow::Owned(options), found }
    }

    pub fn scene(&self) -> Scene<'_> {
        diagram::scene(&self.document, &self.options, &self.found)
    }

    /// What a list calls the VLANs that somebody typed on a link: without names by the letters that
    /// the legend has for them, and `None` where the numbers may be said.
    pub fn vlans(&self) -> Option<HashMap<Id, String>> {
        if self.options.labels {
            return None;
        }
        let is_shown = self.found.view.as_ref().is_some_and(|view| view.by == ColourBy::Vlan);
        let mut own = Found::default();
        if !is_shown {
            own.view = Some(colour_view(&self.document, ColourBy::Vlan, None));
            relabel(&mut own, &self.options, None);
        }
        let view = if is_shown { &self.found.view } else { &own.view };
        let said = view.iter().flat_map(|view| &view.links).map(|(id, tag)| {
            let all: Vec<&str> =
                tag.marks.iter().map(|m| m.text.strip_prefix("VLAN ").unwrap_or(&m.text)).collect();
            (id.clone(), format!("VLAN {}", all.join(", ")))
        });
        Some(said.collect())
    }
}

/// Says the groups of the legend without what is switched off: "VLAN A", as "VLAN 1" would look
/// like a real one.
fn relabel(found: &mut Found, options: &DiagramOptions, bare: Option<&Nameless>) {
    let Some(view) = &mut found.view else { return };
    let word = match view.by {
        ColourBy::Vlan => "VLAN",
        ColourBy::Subnet => "Subnet",
        ColourBy::Site | ColourBy::Location => "Place",
        ColourBy::Vendor => "Maker",
        ColourBy::Status | ColourBy::Cable => return,
    };
    if options.labels && (options.addresses || view.by != ColourBy::Subnet) {
        return;
    }
    let mut said: HashMap<String, String> = HashMap::new();
    for (i, group) in view.groups.iter_mut().enumerate() {
        let detail = group.detail.take();
        let own = if options.labels {
            detail.filter(|name| matches!(without_addresses(name), Cow::Borrowed(_)))
        } else {
            // A place is called the same on every page.
            bare.and_then(|bare| match group.key.split_once(':')? {
                ("loc", id) => {
                    let id = bare.id(&Id::from(id))?;
                    Some(bare.document.locations.get(id.as_str())?.name.clone())
                }
                ("text", text) => bare.written(text).map(str::to_owned),
                _ => None,
            })
        };
        group.label = own.unwrap_or_else(|| format!("{word} {}", letters(i)));
        said.insert(group.key.clone(), group.label.clone());
    }
    if !options.labels && matches!(view.by, ColourBy::Site | ColourBy::Location) {
        // The letters go by the list of places, and the legend was in the order of the names.
        view.groups.sort_by_cached_key(|g| {
            let word = g.label.split(' ').next().unwrap_or_default().to_owned();
            (g.label.matches(',').count(), word, g.label.len(), g.label.clone())
        });
    }
    let mut made: HashMap<*const Tag, Arc<Tag>> = HashMap::new();
    for tag in view.devices.values_mut().chain(view.links.values_mut()) {
        let new = made.entry(Arc::as_ptr(tag)).or_insert_with(|| {
            let mut new = Tag::clone(tag);
            for mark in &mut new.marks {
                mark.text = said.get(&mark.key).cloned().unwrap_or_default();
            }
            new.names = new.marks.iter().map(|m| m.text.as_str()).collect::<Vec<_>>().join(", ");
            if new.marks.len() > 1 {
                // Several stand side by side, and only the letter fits, as only the number did.
                for mark in &mut new.marks {
                    let own = mark.text.strip_prefix(word).map(|own| own.trim_start().to_owned());
                    mark.text = own.unwrap_or_else(|| std::mem::take(&mut mark.text));
                }
            }
            Arc::new(new)
        });
        *tag = Arc::clone(new);
    }
}

/// What stands where an address was.
pub(crate) const HIDDEN: &str = "[address]";

/// A text without the addresses that can be told as such: IPv4, IPv6 and hardware addresses, with
/// what follows them of a range. One in an unusual spelling stays.
pub(crate) fn without_addresses(text: &str) -> Cow<'_, str> {
    let part = |c: char| c.is_ascii_hexdigit() || matches!(c, '.' | ':' | '-');
    let mut out = String::new();
    let mut copied = 0;
    let mut at = 0;
    while let Some(from) = text[at..].find(part).map(|i| i + at) {
        let to = text[from..].find(|c| !part(c)).map_or(text.len(), |i| i + from);
        at = to;
        let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        let glued = (letter(text[..from].chars().next_back()), letter(text[to..].chars().next()));
        for (start, end) in found_in(&text[from..to], glued) {
            let (start, mut end) = (from + start, from + end);
            // The length of a prefix says how large the network is.
            let digits = text[end..]
                .strip_prefix('/')
                .map_or(0, |rest| rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len());
            if (1..=3).contains(&digits) {
                end += digits + 1;
            }
            out.push_str(&text[copied..start]);
            out.push_str(HIDDEN);
            (copied, at) = (end, at.max(end));
        }
    }
    if copied == 0 {
        return Cow::Borrowed(text);
    }
    out.push_str(&text[copied..]);
    Cow::Owned(out)
}

/// Where the addresses are in a run of the letters that they are written with. `glued` says whether
/// a word goes on before it and after it: "std::fmt" has no address in it, but "ip10.0.0.5" has.
fn found_in(run: &str, glued: (bool, bool)) -> Vec<(usize, usize)> {
    let bytes = run.as_bytes();
    let is_mac = |t: &str| {
        let all = |c: char, counts: &[usize], long: usize| {
            let parts: Vec<&str> = t.split(c).collect();
            counts.contains(&parts.len()) && parts.iter().all(|p| p.len() == long)
        };
        all(':', &[6, 8], 2) || all('-', &[6, 8], 2) || all('.', &[3], 4)
    };
    let between = |b: u8| matches!(b, b'.' | b':' | b'-');
    let is_one = |from: usize, to: usize| {
        let own = &run[from..to];
        if own.bytes().all(|b| b.is_ascii_digit() || b == b'.') && ip::parse_ip(own).is_some() {
            return (from == 0 || !bytes[from - 1].is_ascii_digit())
                && (to == run.len() || !bytes[to].is_ascii_digit());
        }
        let begins = if from == 0 { !glued.0 } else { between(bytes[from - 1]) };
        let ends = if to == run.len() { !glued.1 } else { between(bytes[to]) };
        begins && ends && (ip::parse_ip(own).is_some() || is_mac(own))
    };
    let mut out = Vec::new();
    let mut from = 0;
    while from < run.len() {
        // The longest that is one. None is longer than 45 letters, or shorter than "::1".
        let last = run.len().min(from + 45);
        match (from + 3..=last).rev().find(|&to| is_one(from, to)) {
            Some(to) => {
                out.push((from, to));
                from = to;
            }
            None => from += 1,
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use nexmap_plan::sites::Level;

    use super::*;
    use crate::pages::{Pages, PdfOptions, build};

    #[test]
    fn letters_stand_in_order_and_fit_beside_each_other() {
        let view = |document: &Document, by| {
            let options = DiagramOptions { labels: false, colour_by: Some(by), ..Default::default() };
            Taken::new(document, &options).found.view.unwrap()
        };
        let sites = view(&nexmap_plan::sites::example::enterprise(), ColourBy::Location);
        let said: Vec<&str> = sites.groups.iter().map(|g| g.label.as_str()).collect();
        assert!(said.len() > 5 && said.is_sorted(), "{said:?}");
        let vlans = view(&nexmap_plan::templates::build("redundant-office").unwrap(), ColourBy::Vlan);
        for tag in vlans.devices.values() {
            let want = if tag.marks.len() > 1 { 1 } else { "VLAN A".len() };
            assert!(
                tag.marks.iter().all(|m| m.text.len() == want) && tag.names.starts_with("VLAN "),
                "{tag:?}"
            );
        }
    }

    #[test]
    fn addresses_are_hidden_and_what_only_looks_like_one_stays() {
        for (text, want) in [
            ("at 10.0.0.5, port 80", "at [address], port 80"),
            ("10.0.0.0/24 and 10.0.1.0/24", "[address] and [address]"),
            ("10.0.0.5:8443", "[address]:8443"),
            ("10.0.0.10-10.0.0.20.", "[address]-[address]."),
            ("https://192.0.2.7/setup", "https://[address]/setup"),
            ("2001:db8::7 or fe80::1%eth0", "[address] or [address]%eth0"),
            ("2001:db8:0:1::/64", "[address]"),
            ("mac 00:1B:44:11:3a:b7", "mac [address]"),
            ("00-1b-44-11-3a-b7 / 001b.4411.3ab7", "[address] / [address]"),
            ("Größe ip10.0.0.5é", "Größe ip[address]é"),
        ] {
            assert_eq!(without_addresses(text), want);
        }
        for text in [
            "Cafe-1",
            "10:30:45",
            "1.2.3",
            "Gi1/0/24",
            "Cat 6a",
            "2026-12-30",
            "std::fmt",
            "300.1.2.3",
            "–",
            "",
        ] {
            assert!(matches!(without_addresses(text), Cow::Borrowed(_)), "{text}");
        }
    }

    #[test]
    fn a_place_is_called_the_same_on_its_page_and_in_the_legend() {
        let design = nexmap_plan::sites::example::enterprise();
        let bare = DiagramOptions { labels: false, colour_by: Some(ColourBy::Site), ..Default::default() };
        let view = Taken::new(&design, &bare).found.view.unwrap();
        let said: Vec<&str> = view.groups.iter().map(|g| g.label.as_str()).collect();
        assert!(said.len() > 5 && said.starts_with(&["Site A", "Site B"]), "{said:?}");
        let print = PdfOptions { pages: Pages::Sites(Level::Site), ..Default::default() };
        let pages = build(&design, &bare, &print).infos;
        assert!(said.iter().all(|name| pages.iter().any(|p| p.title == *name)), "{said:?}");
    }
}
