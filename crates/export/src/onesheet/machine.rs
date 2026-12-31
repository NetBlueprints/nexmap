//! A machine with what runs in it: by network, and within that by what it is for.

use std::collections::HashSet;

use nexmap_engine::ip::parse_host;
use nexmap_model::{Reach, Service};
use nexmap_running::plan::{Is, Key, kind_name, need_list, need_words};
use nexmap_services::{Group, find};

use super::{
    lay::Lay,
    marks::{BIG, BODY, Block, CODE, DIM, NAME, QUIET, SMALL, Shape, Style, Tone, What, broken, pt, rect},
};
use crate::names;

/// The least room a column of services has, and what is between two.
pub const COLUMN: f64 = 168.;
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
    /// Disks that the shares under it are on.
    pub pool: bool,
    pub entries: Vec<Entry>,
}

/// A service that gives folders to others.
fn is_share(slug: &str) -> bool {
    matches!(slug, "nfs-server" | "samba" | "iscsi-target")
}

/// How others reach a share.
fn share_word(slug: &str) -> &'static str {
    match slug {
        "nfs-server" => "NFS",
        "samba" => "SMB",
        _ => "iSCSI",
    }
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

const SIDE: f64 = 128.;
const OPEN: &str = "open";
const INSIDE: &str = "inside";

/// What is inside a machine, laid out.
#[derive(Default)]
struct Inside {
    /// It stands to the left of what runs there.
    beside: bool,
    cw: f64,
    high: f64,
    /// Where each stands, what it is, and which, in lines.
    all: Vec<(f64, f64, String, Vec<String>)>,
}

impl Inside {
    /// The room it takes from the width.
    fn taken(&self) -> f64 {
        if self.beside { SIDE + 20. } else { 0. }
    }

    /// How high it is with something so high beside it or above it.
    fn with(&self, tall: f64) -> f64 {
        match (self.all.is_empty(), self.beside) {
            (true, _) => tall,
            (_, true) => tall.max(self.high),
            _ if tall > 0. => tall + 12. + self.high,
            _ => self.high,
        }
    }
}

pub fn chip_width(text: &str) -> f64 {
    SMALL.width(text) + 10.
}

/// From where something is reached: on the colour of the app where anybody can, and in a
/// frame where only those inside can.
pub fn chip(b: &mut Block, x: f64, y: f64, open: bool) {
    let text = if open { OPEN } else { INSIDE };
    let shape = Shape::Rect {
        rect: rect(x, y - 9.5, chip_width(text), 12.5),
        radius: 3.,
        fill: open.then_some(Tone::Spark),
        edge: (!open).then_some((Tone::Edge, 1.)),
        dashed: false,
    };
    b.mark(shape, None);
    let tone = if open { Tone::Page } else { Tone::Muted };
    b.text(x + 5., y, text, 60., SMALL.tone(tone), None);
}

impl Lay<'_> {
    /// Every service on something, however deep.
    pub fn services_on(&self, thing: usize) -> Vec<usize> {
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

    /// All that is on a machine, one after the other: its services, and the machines in it that they
    /// run on. The system that all of it runs on says nothing here.
    pub fn listed_on(&self, machine: usize) -> Vec<usize> {
        let system = |t: &usize| {
            let kind = nexmap_services::find(self.f.design.things[*t].slug);
            kind.is_some_and(|k| {
                matches!(k.group, Group::Machines | Group::Containers) && k.slug != "virtual-machine"
            })
        };
        let of = |s: Section| {
            s.host.filter(|h| !system(h)).into_iter().chain(s.entries.into_iter().map(|e| e.thing))
        };
        self.sections(machine).into_iter().flat_map(of).collect()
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
                            pool: false,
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
                pool: false,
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
        // Shares stand under the disks that they are on.
        let gear = design.things[machine].key.device().and_then(|id| self.f.at(id));
        for (id, name, more) in gear.map(|g| self.f.gear[g].pools.as_slice()).unwrap_or_default() {
            let is_on = |e: &Entry| self.written(e.thing).is_some_and(|s| s.pool_id.as_ref() == Some(id));
            let (here, rest): (Vec<Entry>, Vec<Entry>) = direct.into_iter().partition(is_on);
            direct = rest;
            let title = if more.is_empty() { name.clone() } else { format!("{name} \u{b7} {more}") };
            let right = String::new();
            out.push(Section { title, right, host: None, net: None, pool: true, entries: here });
        }
        if !direct.is_empty() {
            let title = String::new();
            let right = String::new();
            out.push(Section { title, right, host: None, net: None, pool: false, entries: direct });
        }
        out.extend(hosts);
        out.extend(nets);
        out
    }

    /// A service as it is written down.
    fn written(&self, thing: usize) -> Option<&Service> {
        let design = &self.f.design;
        design.document.as_ref()?.services.get(design.things[thing].key.service()?.as_str())
    }

    /// Who may reach it: `true` for anybody outside, `false` for those inside alone.
    pub fn is_open(&self, thing: usize) -> Option<bool> {
        match self.written(thing)?.reach.as_ref()? {
            Reach::Open => Some(true),
            Reach::Inside => Some(false),
            Reach::Other(_) => None,
        }
    }

    /// Who uses a share, in words.
    fn used_by(&self, thing: usize) -> String {
        let design = &self.f.design;
        let mut names: Vec<String> = Vec::new();
        for user in design.users(thing) {
            let name = names::short(&design.things[*user].name, 40);
            if !names.contains(&name) {
                names.push(name);
            }
        }
        match names.is_empty() {
            true => "nobody has said who uses it".into(),
            false => format!("used by {}", names.join(", ")),
        }
    }

    /// What a service needs, in words: not what is only a suggestion of ours.
    pub fn needs(&self, thing: usize) -> String {
        let design = &self.f.design;
        let own = &design.things[thing];
        let mut all: Vec<(usize, String)> = Vec::new();
        // What it is reached through is told once for all, beside the marks.
        let told = |n: &usize| self.is_open(thing).is_some() && self.doors.contains(n);
        for need in own.needs.iter().filter(|n| !n.suggested && !n.optional && !n.any.is_empty()) {
            if need.any.iter().all(told) {
                continue;
            }
            let name = |i: &usize| match design.things[*i].key {
                Key::Internet => "the internet".to_owned(),
                _ => names::short(&design.things[*i].name, 40),
            };
            let words: Vec<String> = need.any.iter().map(name).collect();
            // What nearly everything needs says least, so it comes last.
            let shared = need.any.iter().map(|i| design.users(*i).len()).max().unwrap_or(0);
            all.push((shared, need_words(&words, need.least)));
        }
        all.sort_by_key(|n| n.0);
        need_list(&all.into_iter().map(|n| n.1).collect::<Vec<_>>())
    }

    /// What is known of a service besides its name.
    pub fn detail(&self, thing: usize) -> String {
        let design = &self.f.design;
        let own = &design.things[thing];
        let written = self.written(thing);
        if let Some(name) =
            written.and_then(|s| s.public_name.as_deref()).map(str::trim).filter(|n| !n.is_empty())
        {
            return names::short(name, 80);
        }
        if is_share(own.slug)
            && (!design.users(thing).is_empty() || written.is_some_and(|s| s.pool_id.is_some()))
        {
            return self.used_by(thing);
        }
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
    pub fn end_of(&self, thing: usize, end: &str) -> (String, f64) {
        let own = &self.f.design.things[thing];
        let size = || self.written(thing).and_then(|s| s.size.as_deref()).map(|s| names::short(s.trim(), 20));
        let end = match end {
            "" if own.port.is_empty() => size().unwrap_or_default(),
            "" => own.port.to_string(),
            end => end.to_owned(),
        };
        let taken = if end.is_empty() { 0. } else { DIM.width(&end) + 6. };
        (end, taken)
    }

    /// What stands beside a name: from where it is reached, or how a share is.
    fn mark_width(&self, thing: usize) -> f64 {
        let slug = self.f.design.things[thing].slug;
        match self.is_open(thing) {
            Some(open) => chip_width(if open { OPEN } else { INSIDE }) + 6.,
            None if is_share(slug) => QUIET.width(share_word(slug)) + 5.,
            None => 0.,
        }
    }

    fn mark_beside(&self, b: &mut Block, thing: usize, x: f64, y: f64) {
        let slug = self.f.design.things[thing].slug;
        match self.is_open(thing) {
            Some(open) => chip(b, x + 6., y, open),
            None if is_share(slug) => drop(b.text(x + 5., y, share_word(slug), 40., QUIET, Some(thing))),
            None => {}
        }
    }

    /// The line that the mark is at the end of, where the name leaves it no room: that of the
    /// detail, that of the needs, or one of its own.
    fn mark_line(&self, thing: usize, w: f64) -> usize {
        let room = w - 27. - self.mark_width(thing);
        let detail = self.detail(thing);
        let mono = detail.contains('.') && !detail.contains(' ');
        let fits = |text: &str, mono: bool| if mono { DIM } else { QUIET }.width(text) <= room;
        let needs = self.needs(thing);
        let told = usize::from(!detail.is_empty());
        if fits(&detail, mono) {
            0
        } else if !needs.is_empty() && !self.short && fits(&format!("\u{2192} needs {needs}"), false) {
            told
        } else {
            told + usize::from(!needs.is_empty() && !self.short)
        }
    }

    /// Whether the mark stands below, where the name leaves it no room.
    fn is_marked_below(&self, thing: usize, end: &str, w: f64) -> bool {
        let mark = self.mark_width(thing);
        let left = w - 27. - self.end_of(thing, end).1 - NAME.width(&self.name(thing));
        !self.tight && self.is_open(thing).is_some() && left >= 0. && left < mark
    }

    /// Whether a name takes a second line rather than being cut.
    fn is_long(&self, thing: usize, end: &str, w: f64) -> bool {
        !self.tight
            && NAME.width(&self.name(thing)) > w - 27. - self.end_of(thing, end).1 - self.mark_width(thing)
            && !self.is_marked_below(thing, end, w)
    }

    /// How high a service is in so much room.
    fn entry_height(&self, thing: usize, end: &str, w: f64) -> f64 {
        if self.tight {
            return 17.;
        }
        let long = if self.is_long(thing, end, w) { 13.5 } else { 0. };
        let more = usize::from(!self.detail(thing).is_empty()) + usize::from(!self.needs(thing).is_empty());
        let more = if self.short { more.min(1) } else { more };
        let more =
            if self.is_marked_below(thing, end, w) { more.max(self.mark_line(thing, w) + 1) } else { more };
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
            let marks = self.mark_width(thing);
            let used = b.text(20., 12., &name, w - 20. - taken - marks, BODY.tone(Tone::Ink), me);
            let last = b.marks.len() - 1;
            b.marks[last].part = super::marks::Part::Name;
            self.mark_beside(&mut b, thing, 20. + used, 12.);
            b.text_end(w, 11.5, end, taken, DIM, me);
        } else {
            self.symbol(&mut b, thing, 0., 2., 20.);
            let below = self.is_marked_below(thing, end, w);
            let mark = if below { 0. } else { self.mark_width(thing) };
            let room = w - 27. - taken - mark;
            b.lines((27., 13.), &name, room, 2, NAME, me);
            let first = NAME.width(broken(&name, room, 2, NAME).first().map_or("", |l| l.trim_end()));
            if !below {
                self.mark_beside(&mut b, thing, 27. + first, 13.);
            }
            b.text_end(w, 13., end, taken, DIM, me);
            let mut y = if long { 38.5 } else { 25. };
            let detail = self.detail(thing);
            let mono = detail.contains('.') && !detail.contains(' ');
            if below {
                let at = y + self.mark_line(thing, w) as f64 * 12.;
                self.mark_beside(&mut b, thing, w - self.mark_width(thing), at);
            }
            if b.text(27., y, &detail, w - 27., if mono { DIM } else { QUIET }, me) > 0. {
                y += 12.;
            }
            let needs = self.needs(thing);
            if !needs.is_empty() && !(self.short && y > 30. + if long { 13.5 } else { 0. }) {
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
                } else if own.pool {
                    22.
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

    /// What is inside a machine, beside what runs on it where that is wide, and below it where
    /// it is not. Each has its place, and the whole is so high.
    fn inside(&self, thing: usize, w: f64, sections: &[Section], lines: &[Line]) -> Inside {
        let below = self.inside_at(thing, w, false);
        if below.all.is_empty() || Self::columns_in(w) < 3 {
            return below;
        }
        // On whichever side it makes the card lower.
        let beside = self.inside_at(thing, w, true);
        let high = |i: &Inside| i.with(self.split(sections, lines, w - i.taken()).1);
        if high(&beside) <= high(&below) + 4. { beside } else { below }
    }

    fn inside_at(&self, thing: usize, w: f64, beside: bool) -> Inside {
        let gear = self.f.design.things[thing].key.device().and_then(|id| self.f.at(id));
        let all = gear.map(|g| self.f.gear[g].inside.as_slice()).unwrap_or_default();
        let across = if beside {
            1
        } else {
            ((w - 2. * PAD + GAP) / (100. + GAP)).floor().clamp(1., all.len().max(1) as f64) as usize
        };
        let cw = if beside { SIDE } else { (w - 2. * PAD + GAP) / across as f64 - GAP };
        let mut ends = vec![0f64; across];
        let mut out = Vec::new();
        for (what, which) in all {
            let at = (0..across).min_by(|a, b| ends[*a].total_cmp(&ends[*b])).unwrap_or(0);
            let lines = broken(which, cw, 3, BODY);
            let high = 18. + lines.len() as f64 * BODY.step();
            out.push((at as f64 * (cw + GAP), ends[at], what.clone(), lines));
            ends[at] += high;
        }
        let high = ends.into_iter().fold(0., f64::max);
        Inside { beside, cw, high, all: out }
    }

    /// How high the card of a machine is when it is so wide.
    pub fn machine_height(&self, thing: usize, w: f64) -> f64 {
        let sections = self.sections(thing);
        let lines = self.list(&sections);
        let inside = self.inside(thing, w, &sections, &lines);
        let tall = self.split(&sections, &lines, w - inside.taken()).1;
        HEAD + 14. + inside.with(tall) + 12.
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
        let inside = self.inside(thing, w, &sections, &lines);
        while !lines.is_empty() || out.is_empty() {
            // As much of it as a card holds.
            let mut take = lines.len();
            let room = if out.is_empty() { first } else { most } - HEAD - 26.;
            // What is inside it stands on its first card alone.
            let (sw, room) = match out.is_empty() {
                true if inside.beside => (w - inside.taken(), room),
                true => (w, room - inside.with(0.)),
                false => (w, room),
            };
            while take > 1 && self.split(&sections, &lines[..take], sw).1 > room {
                take = (take * 9 / 10).min(take - 1);
            }
            // A heading goes with what is under it.
            while take > 1 && take < lines.len() && !matches!(lines[take - 1], Line::Entry(..)) {
                take -= 1;
            }
            let rest = lines.split_off(take);
            let own = if out.is_empty() { Some(&inside) } else { None };
            out.push(self.machine_card(gear, thing, w, &sections, &lines, own));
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
        inside: Option<&Inside>,
    ) -> Block {
        let none = Inside::default();
        let (again, inside) = (inside.is_none(), inside.unwrap_or(&none));
        let from = inside.taken();
        let (columns, tall) = self.split(sections, lines, w - from);
        // As wide as they were measured, also when fewer of them are filled.
        let count = columns.len().max(Self::columns_in(w - from));
        let h = HEAD + 14. + inside.with(tall) + 12.;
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
        let top = HEAD + 14. + if inside.beside { 0. } else { tall + if tall > 0. { 12. } else { 0. } };
        for (x, y, what, lines) in &inside.all {
            let (x, y) = (PAD + x, top + y);
            b.rule(x, y, inside.cw);
            b.text(x, y + 10., what, inside.cw, SMALL, None);
            for (n, line) in lines.iter().enumerate() {
                b.text(x, y + 22. + n as f64 * BODY.step(), line, inside.cw, BODY, None);
            }
        }
        let cw = ((w - from - 2. * PAD + GAP) / count as f64 - GAP).min(300.);
        for (c, column) in columns.iter().enumerate() {
            let x = PAD + from + c as f64 * (cw + GAP);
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
                    Line::Head(s) if sections[*s].pool => {
                        b.eyebrow(x, y + 10., &sections[*s].title, cw);
                        b.rule(x, y + 16., cw);
                    }
                    Line::Head(s) if high > 0. => {
                        let own = &sections[*s];
                        let taken = CODE.width(&own.right) + 8.;
                        // A long name has the line to itself, and the address goes under it.
                        let long = own.host.is_some()
                            && own.net.is_some()
                            && NAME.width(&own.title) > cw - inset - taken;
                        let room = if long { cw - inset } else { cw - inset - taken };
                        b.text(x + inset, y + 11., &own.title, room, NAME, own.host);
                        b.text_end(x + cw, y + if long { 23. } else { 11. }, &own.right, taken, CODE, None);
                        if let (Some(host), Some(net)) = (own.host, own.net) {
                            b.text(
                                x + inset,
                                y + 23.,
                                &self.f.nets[net].name,
                                cw - inset - if long { taken } else { 0. },
                                QUIET,
                                None,
                            );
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
        let noted = own.notes.first().filter(is_host).filter(|_| own.host.is_empty());
        let host = Some(&own.host).filter(|h| !h.is_empty()).or(noted);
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
        let rest = gear.into_iter().flat_map(|g| self.notes(g));
        let rest = rest.filter(|n| noted.is_none_or(|h| h != n)).take(1).map(str::to_owned);
        let words: Vec<String> =
            std::iter::once(own.made.clone()).filter(|m| !m.is_empty()).chain(rest).collect();
        let used = b.text(x, y, &words.join(" \u{b7} "), room, QUIET, None);
        self.air(b, own, if used > 0. { x + used + 8. } else { x }, y, room - used - 8.);
    }

    /// What the Wi-Fi is called that a router gives.
    pub fn air(&self, b: &mut Block, own: &super::read::Gear, x: f64, y: f64, room: f64) {
        if let [first, rest @ ..] = own.wifi.as_slice() {
            let more = rest.iter().map(|w| format!(", {}", w.0)).collect::<String>();
            b.text(x, y, &format!("Wi-Fi: {}{more}", first.0), room, BODY, None);
        }
    }

    pub fn say_gear(&self, gear: Option<usize>, thing: usize) -> String {
        let Some(own) = gear.map(|g| &self.f.gear[g]) else { return self.say(thing) };
        let mut words = self.name(thing);
        for more in [&own.role, &own.address, &own.made] {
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
        if all.len() <= 4 && quiet.is_empty() {
            // A few are told in the line of the title.
            let mut x = used + 16.;
            for own in &all {
                self.symbol(&mut b, *own, x, 0., 14.);
                let style = Style { part: super::marks::Part::Name, ..BODY };
                let name = b.text(x + 19., 11., &self.name(*own), w - x - 20., style, Some(*own));
                let detail = b.text(x + 25. + name, 11., &self.detail(*own), w - x - name - 30., QUIET, None);
                b.spot(rect(x, -2., name + detail + 28., 17.), What::Thing(*own), self.say(*own));
                x += name + detail + 48.;
            }
            if x < w {
                b.h = 16.;
                return Some(b);
            }
            b = Block::sized(w, 0.);
            b.eyebrow(0., 9., title, w);
        }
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
