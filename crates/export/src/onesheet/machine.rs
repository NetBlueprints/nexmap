//! A machine with what runs in it: by network, and within that by what it is for.

use std::collections::HashSet;

use nexmap_engine::ip::parse_host;
use nexmap_running::plan::{Is, Key, kind_name};
use nexmap_services::{Group, find};

use super::{
    lay::Lay,
    marks::{BIG, BODY, Block, CODE, DIM, NAME, QUIET, Shape, Tone, What, pt, rect},
};
use crate::names;

/// The least room a column of services has, and what is between two.
pub const COLUMN: f64 = 184.;
const GAP: f64 = 16.;
const PAD: f64 = 14.;
const HEAD: f64 = 70.;
/// Between two parts of a column.
const APART: f64 = 7.;

pub struct Entry {
    pub thing: usize,
    /// The end of its address, where the part before it is said once for all.
    pub end: String,
}

pub struct Section {
    pub title: String,
    pub right: String,
    /// The host it stands for.
    pub host: Option<usize>,
    pub net: Option<usize>,
    pub entries: Vec<Entry>,
}

/// One line of a column.
#[derive(Clone, Debug)]
enum Line {
    Head(usize),
    Group(usize, String),
    Entry(usize, usize),
}

/// Boxes round others that say little themselves: what is in them is shown, with their address.
fn is_wrapper(slug: &str) -> bool {
    matches!(slug, "container" | "docker" | "podman" | "kubernetes" | "k3s" | "portainer")
}

impl Lay<'_> {
    /// Every service on something, however deep.
    fn services_on(&self, thing: usize) -> Vec<usize> {
        let design = &self.f.design;
        let mut out = Vec::new();
        let mut seen = HashSet::from([thing]);
        let mut next: Vec<usize> = design.children(thing).iter().rev().copied().collect();
        while let Some(at) = next.pop() {
            if !seen.insert(at) {
                continue;
            }
            if design.things[at].is == Is::Service || design.children(at).is_empty() {
                out.push(at);
            }
            next.extend(design.children(at).iter().rev());
        }
        out
    }

    fn net_of_service(&self, thing: usize) -> Option<usize> {
        let design = &self.f.design;
        let own = &design.things[thing];
        let subnet = design.document.as_ref().and_then(|d| {
            let service = d.services.get(own.key.service()?.as_str())?;
            Some(d.subnets.get(service.subnet_id.as_ref()?.as_str())?.cidr.clone())
        });
        self.f.net_of(&own.address).or_else(|| self.f.net_of(subnet?.split('/').next()?))
    }

    /// The address of a service or of the nearest thing it runs on, when that is one and no name.
    pub fn number_of(&self, thing: usize) -> Option<String> {
        let design = &self.f.design;
        let own = std::iter::once(thing).chain(design.above(thing));
        own.map(|i| design.things[i].address.as_ref())
            .find(|a| parse_host(a).is_some())
            .map(|a| a.split('/').next().unwrap_or_default().to_owned())
    }

    pub fn sections(&self, machine: usize) -> Vec<Section> {
        let design = &self.f.design;
        let mut direct: Vec<Entry> = Vec::new();
        let mut hosts: Vec<Section> = Vec::new();
        let mut nets: Vec<Section> = Vec::new();
        for child in design.children(machine) {
            let own = &design.things[*child];
            let inside = self.services_on(*child);
            if own.is == Is::Service || inside.is_empty() {
                direct.push(Entry { thing: *child, end: String::new() });
                direct.extend(inside.into_iter().map(|thing| Entry { thing, end: String::new() }));
                continue;
            }
            let net = self.net_of_service(*child);
            if is_wrapper(own.slug) {
                let entry = |thing: usize| {
                    let number = self.number_of(thing).filter(|_| !design.things[*child].address.is_empty());
                    let end =
                        number.as_deref().and_then(|n| n.rsplit_once('.')).map(|(_, e)| format!(".{e}"));
                    Entry { thing, end: end.unwrap_or_default() }
                };
                let entries: Vec<Entry> = inside.into_iter().map(entry).collect();
                let Some(net) = net else {
                    direct.extend(entries);
                    continue;
                };
                match nets.iter_mut().find(|s| s.net == Some(net)) {
                    Some(section) => section.entries.extend(entries),
                    None => {
                        let begin = own.address.rsplit_once('.').map(|(b, _)| format!("{b}.x"));
                        nets.push(Section {
                            title: self.f.nets[net].name.clone(),
                            right: begin.unwrap_or_default(),
                            host: None,
                            net: Some(net),
                            entries,
                        });
                    }
                }
                continue;
            }
            hosts.push(Section {
                title: own.name.to_string(),
                right: own.address.to_string(),
                host: Some(*child),
                net,
                entries: inside.into_iter().map(|thing| Entry { thing, end: String::new() }).collect(),
            });
        }
        // Where a range is not of 256, the end of an address says nothing by itself.
        for section in &mut nets {
            let begin = section.right.strip_suffix('x').unwrap_or_default().to_owned();
            let alike = |e: &Entry| self.number_of(e.thing).is_none_or(|n| n.starts_with(&begin));
            if begin.is_empty() || !section.entries.iter().all(alike) {
                section.right.clear();
                for entry in &mut section.entries {
                    entry.end = self.number_of(entry.thing).unwrap_or_default();
                }
            }
        }
        let mut out = Vec::new();
        if !direct.is_empty() {
            let title = String::new();
            out.push(Section { title, right: String::new(), host: None, net: None, entries: direct });
        }
        out.extend(hosts);
        out.extend(nets);
        out
    }

    /// What a service needs, in words: not what is only a suggestion of ours.
    fn needs(&self, thing: usize) -> String {
        let design = &self.f.design;
        let own = &design.things[thing];
        let mut all: Vec<(usize, String)> = Vec::new();
        for need in own.needs.iter().filter(|n| !n.suggested && !n.optional && !n.any.is_empty()) {
            let name = |i: &usize| match design.things[*i].key {
                Key::Internet => "the internet".to_owned(),
                _ => names::short(&design.things[*i].name, 40),
            };
            let words: Vec<String> = need.any.iter().map(name).collect();
            // What nearly everything needs says least, so it comes last.
            let shared = need.any.iter().map(|i| design.users(*i).len()).max().unwrap_or(0);
            all.push((shared, words.join(" or ")));
        }
        all.sort_by_key(|n| n.0);
        all.into_iter().map(|n| n.1).collect::<Vec<_>>().join(", ")
    }

    /// What is known of a service besides its name.
    fn detail(&self, thing: usize) -> String {
        let design = &self.f.design;
        let own = &design.things[thing];
        if !own.address.is_empty() && parse_host(&own.address).is_none() {
            return names::short(&own.address, 80);
        }
        let notes = design.document.as_ref().and_then(|d| {
            let service = d.services.get(own.key.service()?.as_str())?;
            let line = service.notes.as_deref()?.lines().map(str::trim).find(|l| !l.is_empty())?;
            Some(names::short(line, 80))
        });
        // What it is, when its name does not say so.
        let kind = if own.slug.is_empty() { "" } else { kind_name(own.slug) };
        let told = kind.is_empty() || own.name.to_lowercase().contains(&kind.to_lowercase());
        notes.unwrap_or_else(|| if told { String::new() } else { kind.to_owned() })
    }

    /// What a screen reader says of a thing.
    pub fn say(&self, thing: usize) -> String {
        let design = &self.f.design;
        let own = &design.things[thing];
        let mut words = names::short(&own.name, 80);
        if let Some(on) = design.above(thing).last() {
            words += &format!(", on {}", names::short(&design.things[*on].name, 60));
        }
        if let Some(number) = self.number_of(thing) {
            words += &format!(", {number}");
        }
        let needs = self.needs(thing);
        if !needs.is_empty() {
            words += &format!(", needs {needs}");
        }
        words
    }

    /// What stands at the end of the first line of a service, and how much room that takes.
    fn end_of(&self, thing: usize, end: &str) -> (String, f64) {
        let own = &self.f.design.things[thing];
        let end = if end.is_empty() { own.port.to_string() } else { end.to_owned() };
        let taken = if end.is_empty() { 0. } else { DIM.width(&end) + 6. };
        (end, taken)
    }

    /// Whether a name takes a second line rather than being cut.
    fn is_long(&self, thing: usize, end: &str, w: f64) -> bool {
        !self.tight && NAME.width(&self.name(thing)) > w - 27. - self.end_of(thing, end).1
    }

    /// How high a service is in so much room.
    fn entry_height(&self, thing: usize, end: &str, w: f64) -> f64 {
        if self.tight {
            return 17.;
        }
        let long = if self.is_long(thing, end, w) { 13.5 } else { 0. };
        let more = usize::from(!self.detail(thing).is_empty()) + usize::from(!self.needs(thing).is_empty());
        23. + long + more as f64 * 12.
    }

    pub fn symbol(&self, b: &mut Block, thing: usize, x: f64, y: f64, side: f64) {
        let own = &self.f.design.things[thing];
        let picture = own.picture.clone();
        b.mark(Shape::Symbol { slug: own.slug, group: own.group, picture, at: pt(x, y), side }, Some(thing));
    }

    /// One service, with what is known of it.
    pub fn service(&self, thing: usize, end: &str, w: f64) -> Block {
        let name = self.name(thing);
        let (h, me) = (self.entry_height(thing, end, w), Some(thing));
        let mut b = Block::sized(w, h);
        let long = self.is_long(thing, end, w);
        let (end, taken) = self.end_of(thing, end);
        let end = end.as_str();
        if self.tight {
            self.symbol(&mut b, thing, 0., 1., 14.);
            b.text(20., 12., &name, w - 20. - taken, BODY.tone(Tone::Ink), me);
            let last = b.marks.len() - 1;
            b.marks[last].part = super::marks::Part::Name;
            b.text_end(w, 11.5, end, taken, DIM, me);
        } else {
            self.symbol(&mut b, thing, 0., 2., 20.);
            b.lines((27., 13.), &name, w - 27. - taken, 2, NAME, me);
            b.text_end(w, 13., end, taken, DIM, me);
            let mut y = if long { 38.5 } else { 25. };
            let detail = self.detail(thing);
            let mono = detail.contains('.') && !detail.contains(' ');
            if b.text(27., y, &detail, w - 27., if mono { DIM } else { QUIET }, me) > 0. {
                y += 12.;
            }
            let needs = self.needs(thing);
            if !needs.is_empty() {
                b.text(27., y, &format!("\u{2192} needs {needs}"), w - 27., QUIET, me);
            }
        }
        b.spot(rect(0., 0., w, h), What::Thing(thing), self.say(thing));
        b
    }

    fn height_of(&self, sections: &[Section], line: &Line, cw: f64) -> f64 {
        match line {
            Line::Head(i) => {
                let own = &sections[*i];
                if own.title.is_empty() {
                    0.
                } else if own.host.is_some() && own.net.is_some() {
                    32.
                } else {
                    20.
                }
            }
            Line::Group(..) => 18.,
            Line::Entry(s, e) => {
                let (section, entry) = (&sections[*s], &sections[*s].entries[*e]);
                let inset = if section.net.is_some() { 9. } else { 0. };
                self.entry_height(entry.thing, &entry.end, cw - inset)
            }
        }
    }

    fn list(&self, sections: &[Section]) -> Vec<Line> {
        let design = &self.f.design;
        let mut out = Vec::new();
        for (i, section) in sections.iter().enumerate() {
            out.push(Line::Head(i));
            if section.entries.len() < 9 {
                out.extend((0..section.entries.len()).map(|e| Line::Entry(i, e)));
                continue;
            }
            let group = |e: &Entry| {
                let own = &design.things[e.thing];
                find(own.slug).map(|k| k.group).or_else(|| Group::find(own.group)).unwrap_or(Group::Other)
            };
            let count = |g: Group| section.entries.iter().filter(|e| group(e) == g).count();
            // One of a kind has no heading of its own.
            let lone = |g: Group| g == Group::Other || count(g) < 2;
            for g in Group::ALL.iter().copied().filter(|g| !lone(*g)) {
                out.push(Line::Group(i, g.label().to_owned()));
                let own = section.entries.iter().enumerate().filter(|(_, e)| group(e) == g);
                out.extend(own.map(|(e, _)| Line::Entry(i, e)));
            }
            let rest: Vec<usize> =
                (0..section.entries.len()).filter(|e| lone(group(&section.entries[*e]))).collect();
            if !rest.is_empty() {
                if rest.len() < section.entries.len() {
                    out.push(Line::Group(i, "Other".into()));
                }
                out.extend(rest.into_iter().map(|e| Line::Entry(i, e)));
            }
        }
        out
    }

    /// Splits lines over the columns of a card as evenly as they go. A heading is never the last of one.
    fn split(&self, sections: &[Section], lines: &[Line], w: f64) -> (Vec<Vec<usize>>, f64) {
        let columns = Self::columns_in(w);
        let cw = ((w - 2. * PAD + GAP) / columns as f64 - GAP).min(300.);
        let heights: Vec<f64> = lines.iter().map(|l| self.height_of(sections, l, cw)).collect();
        let fill = |most: f64| -> Vec<Vec<usize>> {
            let mut out: Vec<Vec<usize>> = vec![Vec::new()];
            let mut used = 0.;
            let mut i = 0;
            while i < lines.len() {
                // With its heading goes at least the first under it.
                let mut j = i;
                while j + 1 < lines.len() && !matches!(lines[j], Line::Entry(..)) {
                    j += 1;
                }
                let mut need: f64 = heights[i..=j].iter().sum();
                if used > 0. && matches!(lines[i], Line::Head(_)) {
                    need += APART;
                }
                if used + need > most && used > 0. {
                    out.push(Vec::new());
                    used = 0.;
                }
                if let Some(last) = out.last_mut() {
                    last.extend(i..=j);
                }
                used += need;
                i = j + 1;
            }
            out
        };
        let heads =
            |all: &[usize]| all.iter().skip(1).filter(|i| matches!(lines[**i], Line::Head(_))).count();
        let total: f64 = heights.iter().sum::<f64>() + sections.len() as f64 * APART;
        let (mut low, mut high) = (total / columns as f64, total.max(1.));
        for _ in 0..14 {
            let mid = (low + high) / 2.;
            if fill(mid).len() <= columns { high = mid } else { low = mid }
        }
        let out = fill(high);
        let tall = out.iter().map(|c| c.iter().map(|i| heights[*i]).sum::<f64>() + heads(c) as f64 * APART);
        let tall = tall.fold(0., f64::max);
        (out, tall)
    }

    /// How many columns of services go beside each other in a card of this width.
    pub fn columns_in(w: f64) -> usize {
        (((w - 2. * PAD + GAP) / (COLUMN + GAP)).floor() as usize).max(1)
    }

    pub fn wide_enough(columns: usize) -> f64 {
        columns as f64 * (COLUMN + GAP) - GAP + 2. * PAD
    }

    /// How high the card of a machine is when it is so wide.
    pub fn machine_height(&self, thing: usize, w: f64) -> f64 {
        let sections = self.sections(thing);
        let lines = self.list(&sections);
        HEAD + 14. + self.split(&sections, &lines, w).1 + 12.
    }

    /// A machine with everything in it, over as many cards as it takes at `most` high,
    /// or the first of them at `first`.
    pub fn machine(
        &self,
        gear: Option<usize>,
        thing: usize,
        w: f64,
        (first, most): (f64, f64),
    ) -> Vec<Block> {
        let sections = self.sections(thing);
        let mut lines = self.list(&sections);
        let mut out = Vec::new();
        while !lines.is_empty() || out.is_empty() {
            // As much of it as a card holds.
            let mut take = lines.len();
            let room = if out.is_empty() { first } else { most } - HEAD - 26.;
            while take > 1 && self.split(&sections, &lines[..take], w).1 > room {
                take = (take * 9 / 10).min(take - 1);
            }
            // A heading goes with what is under it.
            while take > 1 && take < lines.len() && !matches!(lines[take - 1], Line::Entry(..)) {
                take -= 1;
            }
            let rest = lines.split_off(take);
            out.push(self.machine_card(gear, thing, w, &sections, &lines, !out.is_empty()));
            lines = rest;
        }
        out
    }

    fn machine_card(
        &self,
        gear: Option<usize>,
        thing: usize,
        w: f64,
        sections: &[Section],
        lines: &[Line],
        again: bool,
    ) -> Block {
        let (columns, tall) = self.split(sections, lines, w);
        // As wide as they were measured, also when fewer of them are filled.
        let count = columns.len().max(Self::columns_in(w));
        let h = HEAD + 14. + tall + 12.;
        let mut b = Block::sized(w, h);
        let me = Some(thing);
        b.card(rect(0., 0., w, h), me);
        let own = &self.f.design.things[thing];
        if let Is::Machine(look) = own.is {
            b.mark(Shape::Model { look, at: pt(PAD, 9.), side: 58. }, me);
        }
        let x = PAD + 68.;
        let room = w - x - PAD;
        let role = gear.map(|g| self.f.gear[g].role.as_str()).unwrap_or_default();
        let name = self.name(thing);
        let used = b.text(x, 30., &name, room, BIG, me);
        let role = if again { format!("{role}, continued") } else { role.to_owned() };
        b.text(x + used + 7., 30., role.trim_start_matches(", "), room - used - 7., QUIET, None);
        self.known(&mut b, gear, x, 45., room);
        b.spot(rect(0., 0., w, HEAD), What::Thing(thing), self.say_gear(gear, thing));
        let cw = ((w - 2. * PAD + GAP) / count as f64 - GAP).min(300.);
        for (c, column) in columns.iter().enumerate() {
            let x = PAD + c as f64 * (cw + GAP);
            let mut y = HEAD + 14.;
            // The bar of a network runs beside all that is in it.
            let mut bar: Option<(usize, f64)> = None;
            for i in column {
                let section = match &lines[*i] {
                    Line::Head(s) | Line::Entry(s, _) | Line::Group(s, _) => *s,
                };
                if bar.is_none_or(|b| b.0 != section) {
                    self.bar(&mut b, sections, bar, x, y - 4.);
                    y += if bar.is_some() { APART } else { 0. };
                    bar = Some((section, y));
                }
                let inset = if sections[section].net.is_some() { 9. } else { 0. };
                let high = self.height_of(sections, &lines[*i], cw);
                match &lines[*i] {
                    Line::Head(s) if high > 0. => {
                        let own = &sections[*s];
                        let taken = CODE.width(&own.right) + 8.;
                        b.text(x + inset, y + 11., &own.title, cw - inset - taken, NAME, own.host);
                        b.text_end(x + cw, y + 11., &own.right, taken, CODE, None);
                        if let (Some(host), Some(net)) = (own.host, own.net) {
                            b.text(x + inset, y + 23., &self.f.nets[net].name, cw - inset, QUIET, None);
                            b.spot(rect(x, y, cw, high), What::Thing(host), self.say(host));
                        } else if let Some(host) = own.host {
                            b.spot(rect(x, y, cw, high), What::Thing(host), self.say(host));
                        }
                    }
                    Line::Head(_) => {}
                    Line::Group(_, words) => drop(b.eyebrow(x + inset, y + 11., words, cw - inset)),
                    Line::Entry(s, e) => {
                        let entry = &sections[*s].entries[*e];
                        b.put(self.service(entry.thing, &entry.end, cw - inset), x + inset, y);
                    }
                }
                y += high;
            }
            self.bar(&mut b, sections, bar, x, y - 4.);
        }
        b
    }

    fn bar(&self, b: &mut Block, sections: &[Section], bar: Option<(usize, f64)>, x: f64, to: f64) {
        let Some((section, from)) = bar else { return };
        if let Some(net) = sections[section].net
            && to > from
        {
            b.fill(rect(x, from, 3., to - from), 0., Tone::Net(net), None);
        }
    }

    /// The address of a piece of gear, and what somebody wrote about it, in two lines.
    pub fn known(&self, b: &mut Block, gear: Option<usize>, x: f64, y: f64, room: f64) {
        let Some(own) = gear.map(|g| &self.f.gear[g]) else { return };
        let mut y = y;
        // A note that is a name in the network belongs to the address.
        let is_host = |n: &&String| n.contains('.') && !n.contains(' ');
        let host = own.notes.first().filter(is_host);
        let used = b.text(x, y, &own.address, room, CODE, None);
        if let Some(host) = host {
            let after = if used > 0. { used + 7. } else { 0. };
            if after > 0. && DIM.width(host) > room - after {
                // In a narrow card it has a line of its own.
                y += 12.;
                b.text(x, y, host, room, DIM, None);
            } else {
                b.text(x + after, y, host, room - after, DIM, None);
            }
        }
        if used > 0. || host.is_some() {
            y += 13.;
        }
        let rest = own.notes.iter().skip(usize::from(host.is_some())).take(1).cloned();
        let words: Vec<String> =
            std::iter::once(own.made.clone()).filter(|m| !m.is_empty()).chain(rest).collect();
        b.text(x, y, &words.join(" \u{b7} "), room, QUIET, None);
    }

    pub fn say_gear(&self, gear: Option<usize>, thing: usize) -> String {
        let Some(own) = gear.map(|g| &self.f.gear[g]) else { return self.say(thing) };
        let mut words = format!("{}, {}", self.name(thing), own.role);
        for more in [&own.address, &own.made] {
            if !more.is_empty() {
                words += &format!(", {more}");
            }
        }
        if let Some((up, _)) = &own.up {
            words += &format!(", on {}", self.f.gear[*up].name);
        }
        if own.services > 0 {
            words += &format!(", runs {}", names::plural(own.services, "service"));
        }
        words
    }

    pub fn name(&self, thing: usize) -> String {
        names::short(&self.f.design.things[thing].name, 80)
    }

    /// Everything that runs somewhere that is no machine of the design: on the internet, or
    /// nobody has said where.
    pub fn elsewhere(&self, key: &Key, w: f64, title: &str, quiet: &str) -> Option<Block> {
        let thing = self.f.design.at(key)?;
        let all = self.services_on(thing);
        if all.is_empty() {
            return None;
        }
        let mut b = Block::sized(w, 0.);
        let used = b.eyebrow(0., 9., title, w);
        b.text(used + 10., 9., quiet, w - used - 10., QUIET, None);
        let columns = (((w + GAP) / (COLUMN + GAP)).floor() as usize).max(1);
        let cw = (w + GAP) / columns as f64 - GAP;
        let mut y = 18.;
        for row in all.chunks(columns) {
            let mut high = 0f64;
            for (c, own) in row.iter().enumerate() {
                let made = self.service(*own, "", cw);
                high = high.max(made.h);
                b.put(made, c as f64 * (cw + GAP), y);
            }
            y += high;
        }
        b.h = y;
        Some(b)
    }
}
