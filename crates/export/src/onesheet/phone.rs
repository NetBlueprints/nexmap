//! The Sheet in one column, for the page that opens in any browser. It says what the paper
//! says, from the same facts, but for the notes: the page is made to be passed around.

use std::{
    collections::{BTreeMap, HashSet},
    fmt::Write,
};

use base64::Engine as _;
use nexmap_art::{Look, Theme};
use nexmap_model::{Document, Id, Rect};
use nexmap_running::{
    net::Planned,
    plan::{Is, Key},
};

use super::{
    draw::Colours,
    lay::Lay,
    marks::Tone,
    read::{Facts, Gear, megabits},
    stops::{self, State, Stops, cut_words},
};
use crate::{
    colour::WHITE,
    draw::{Drawing, Item},
    names::{line, plural, plural_as},
    services::{glyph, model_items},
    svg::{self, Fonts, escape},
};

const DARK: nexmap_art::Rgb = [0x0a; 3];
/// Things of which the page says what stops without them, those first that anything leans on. In
/// a hall it says of the rest that it was not worked out.
const ASKED: usize = 600;

pub(super) fn e(text: &str) -> String {
    escape(&line(text, 400))
}

/// Without what somebody wrote for themselves.
fn unnoted(document: &Document) -> Document {
    let mut out = document.clone();
    fn all<T: nexmap_model::Entity>(list: &nexmap_model::Entities<T>) -> Vec<Id> {
        list.ids().cloned().collect()
    }
    for id in all(&out.devices) {
        out.devices.update(id.as_str(), |d| d.notes = None);
    }
    for id in all(&out.services) {
        out.services.update(id.as_str(), |s| s.notes = None);
    }
    for id in all(&out.vlans) {
        out.vlans.update(id.as_str(), |v| v.notes = None);
    }
    for id in all(&out.subnets) {
        out.subnets.update(id.as_str(), |s| s.notes = None);
    }
    out
}

/// The pictures on a page, each once, as classes.
#[derive(Default)]
struct Pictures {
    looks: BTreeMap<&'static str, Look>,
    symbols: BTreeMap<&'static str, &'static str>,
}

impl Pictures {
    fn model(&mut self, look: Look, side: u32) -> String {
        self.looks.insert(look.name(), look);
        format!("<i class=\"pic m-{}\" style=\"width:{side}px;height:{side}px\"></i>", class_of(look.name()))
    }

    fn symbol(&mut self, slug: &'static str, group: &'static str) -> String {
        let name = if slug.is_empty() { group } else { slug };
        self.symbols.insert(name, group);
        format!("<i class=\"pic s-{}\"></i>", class_of(name))
    }

    /// Both for the light and for the dark.
    fn css(&self) -> String {
        let mut out = String::new();
        let mut dark = String::new();
        let picture = |items: Vec<Item>, side: f64| {
            let view = Rect { x: 0., y: 0., width: side, height: side };
            let text = svg::write(&Drawing { view, items, ..Drawing::default() }, Fonts::Named);
            base64::engine::general_purpose::STANDARD.encode(text)
        };
        let mut add = |class: String, light: String, other: String| {
            let _ = write!(out, ".{class}{{background-image:url(data:image/svg+xml;base64,{light})}}");
            let _ = write!(dark, ".{class}{{background-image:url(data:image/svg+xml;base64,{other})}}");
        };
        for (name, look) in &self.looks {
            let side = f64::from(nexmap_art::VIEW);
            let [light, other] = [Theme::Light, Theme::Dark].map(|t| picture(model_items(*look, t), side));
            add(format!("m-{}", class_of(name)), light, other);
        }
        for (name, group) in &self.symbols {
            let [light, other] =
                [(crate::colour::INK, WHITE, crate::colour::SPARK), ([0xf4; 3], DARK, [0x4d, 0x8d, 0xff])]
                    .map(|(ink, page, spark)| {
                        picture(vec![glyph(name, group, (0., 0., 24.), ink, page, spark)], 24.)
                    });
            add(format!("s-{}", class_of(name)), light, other);
        }
        let _ = write!(out, "@media (prefers-color-scheme:dark){{{dark}}}");
        out
    }
}

fn class_of(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

struct Page<'a> {
    lay: Lay<'a>,
    f: &'a Facts,
    pictures: Pictures,
    out: String,
}

/// The column, and the styles that it needs of its own.
pub(crate) struct Column {
    pub html: String,
    pub css: String,
}

pub(crate) fn column(document: &Document) -> Column {
    let plain = unnoted(document);
    let facts = Facts::read(&plain);
    let tolls = stops::weigh(&facts);
    let mut page =
        Page { lay: Lay::new(&facts), f: &facts, pictures: Pictures::default(), out: String::new() };
    page.head(&plain);
    page.ways();
    // In a large design what matters most comes before what is long.
    let large = facts.bands.len() > 5;
    if !large {
        page.hosts();
    }
    page.tolls(&tolls);
    page.outside();
    page.nets();
    if large {
        page.title("What passes it on");
        page.hosts();
    }
    page.machines();
    page.power();
    page.elsewhere();
    page.answers();
    let mut css = page.pictures.css();
    for (ground, dark) in [(WHITE, false), (DARK, true)] {
        let colours = Colours::on(&facts, ground);
        let mut vars = String::new();
        for n in 0..facts.nets.len() {
            let [r, g, b] = colours.of(Tone::Net(n));
            let _ = write!(vars, "--n{n}:#{r:02x}{g:02x}{b:02x};");
        }
        let _ = match dark {
            false => write!(css, "#sheet{{{vars}}}"),
            true => write!(css, "@media (prefers-color-scheme:dark){{#sheet{{{vars}}}}}"),
        };
    }
    Column { html: page.out, css }
}

impl Page<'_> {
    fn title(&mut self, text: &str) {
        let _ = write!(self.out, "<h3 class=\"eyebrow\">{}</h3>", e(text));
    }

    fn colour(&self, nets: &[usize]) -> String {
        match nets {
            [] => "var(--cable)".into(),
            [one] => format!("var(--n{one})"),
            some => {
                let some = &some[..some.len().min(8)];
                let step = 100. / some.len() as f64;
                let one = |(i, n): (usize, &usize)| {
                    format!("var(--n{n}) {:.1}% {:.1}%", i as f64 * step, (i + 1) as f64 * step)
                };
                let all: Vec<String> = some.iter().enumerate().map(one).collect();
                format!("linear-gradient({})", all.join(","))
            }
        }
    }

    /// What makes a line something that can be chosen and found.
    fn thing(&self, thing: Option<usize>, more: &str) -> String {
        let Some(thing) = thing else { return " class=\"thing\"".into() };
        let number = self.lay.number_of(thing).unwrap_or_default();
        let own = &self.f.design.things[thing];
        format!(
            " class=\"thing\" role=\"button\" tabindex=\"0\" data-t=\"{thing}\" data-name=\"{}\" data-find=\"{} {} {}\"",
            e(&own.name),
            e(&number),
            e(&own.port),
            e(more),
        )
    }

    fn head(&mut self, document: &Document) {
        let counts: Vec<String> = self.lay.counts().iter().map(|(n, t)| format!("{n} {t}")).collect();
        let _ = write!(
            self.out,
            "<div class=\"top\"><p class=\"big\">{}</p><p class=\"quiet\">{}</p></div>",
            e(&document.project.name),
            e(&counts.join(", "))
        );
    }

    fn known(&self, g: &Gear) -> String {
        let mut out = String::new();
        if !g.address.is_empty() || !g.host.is_empty() {
            let _ = write!(
                out,
                "<div class=\"mono\"><b>{}</b> <span class=\"quiet\">{}</span></div>",
                e(&g.address),
                e(&g.host)
            );
        }
        let words: Vec<&str> = [g.made.as_str()]
            .into_iter()
            .chain(g.notes.iter().map(String::as_str))
            .filter(|t| !t.is_empty())
            .collect();
        if !words.is_empty() {
            let _ = write!(out, "<div class=\"quiet\">{}</div>", e(&words.join(" · ")));
        }
        out
    }

    fn gear_head(&mut self, at: usize, side: u32) {
        self.gear_head_with(at, side, "");
    }

    fn gear_head_with(&mut self, at: usize, side: u32, more: &str) {
        let g = &self.f.gear[at];
        let picture = self.pictures.model(g.look, side);
        let own = self.thing(g.thing, &format!("{} {}", g.host, g.role));
        let mut known = self.known(g);
        if !more.is_empty() {
            let _ = write!(known, "<div class=\"quiet\">{}</div>", e(more));
        }
        let _ = write!(
            self.out,
            "<div{own}>{picture}<div class=\"words\"><div><span class=\"name large\">{}</span> \
             <span class=\"quiet\">{}</span></div>{known}</div></div>",
            e(&g.name),
            e(&g.role),
        );
    }

    fn ways(&mut self) {
        let f = self.f;
        if f.ways.is_empty() {
            return;
        }
        self.title("The way in");
        self.out.push_str("<div class=\"way\">");
        for way in &f.ways {
            for (n, g) in way.chain.iter().enumerate() {
                self.gear_head_with(*g, 46, if n == 0 { &way.speed } else { "" });
            }
        }
        self.out.push_str("</div>");
    }

    /// What passes the network on, each with its ports as a list.
    fn hosts(&mut self) {
        let f = self.f;
        for host in &f.bands {
            self.out.push_str("<section class=\"card\">");
            self.gear_head(*host, 52);
            self.inside(*host);
            let thing = f.gear[*host].thing;
            if let Some(thing) = thing.filter(|_| f.gear[*host].services > 0) {
                self.sections(thing);
            }
            self.ports(*host);
            self.out.push_str("</section>");
        }
    }

    fn ports(&mut self, host: usize) {
        let f = self.f;
        let own = &f.gear[host];
        let mut rows: Vec<(usize, String)> = Vec::new();
        let mut free: Option<(usize, usize)> = None;
        let at = |port: usize| own.wires.iter().copied().find(|w| f.wires[*w].near(host) == Some(port));
        let name = |p: usize| own.ports[p].name.as_str();
        let end = |p: usize| own.ports[p].open.as_ref();
        let empty = |(from, to): (usize, usize)| {
            let names =
                if from == to { name(from).to_owned() } else { format!("{} to {}", name(from), name(to)) };
            (
                from,
                format!(
                    "<li class=\"free\"><span class=\"port mono\">{}</span><span class=\"quiet\">{}</span></li>",
                    e(&names),
                    end(from).map_or("free".into(), |end| e(&format!("to {end}")))
                ),
            )
        };
        for port in 0..own.ports.len() {
            match at(port) {
                None => {
                    let other = free.take_if(|(from, _)| end(*from) != end(port));
                    rows.extend(other.map(empty));
                    free = Some(free.map_or((port, port), |(from, _)| (from, port)));
                }
                Some(wire) => {
                    rows.extend(free.take().map(empty));
                    rows.push((port, self.wire_row(host, wire, name(port))));
                }
            }
        }
        rows.extend(free.take().map(empty));
        for wire in own.wires.iter().filter(|w| f.wires[**w].near(host).is_none()) {
            rows.push((own.ports.len(), self.wire_row(host, *wire, "")));
        }
        if rows.is_empty() {
            return;
        }
        let open = (0..own.ports.len()).filter(|port| at(*port).is_none() && end(*port).is_some()).count();
        let used = own.wires.len() + open;
        let open = if rows.len() <= 26 && f.bands.len() <= 5 { " open" } else { "" };
        let _ = write!(
            self.out,
            "<details{open}><summary>Ports <span class=\"quiet\">{used} in use</span></summary><ul class=\"ports\">"
        );
        rows.into_iter().for_each(|(_, row)| self.out.push_str(&row));
        self.out.push_str("</ul></details>");
    }

    fn wire_row(&self, host: usize, wire: usize, port: &str) -> String {
        let f = self.f;
        let wire = &f.wires[wire];
        let far = wire.far(host).0;
        let own = &f.gear[far];
        let mut words: Vec<String> = Vec::new();
        words.extend(wire.speed.clone());
        words.extend(match wire.nets.as_slice() {
            [] => None,
            [one] => Some(f.nets[*one].name.clone()),
            some => Some(format!("{} networks", some.len())),
        });
        if wire.power {
            words.push("power".into());
        }
        if wire.air {
            words.push("Wi-Fi".into());
        }
        let high = wire.speed.as_deref().map_or(3., |s| match megabits(s) {
            m if m < 1000. => 2.,
            m if m < 2500. => 4.,
            m if m < 10_000. => 7.,
            m if m < 25_000. => 12.,
            _ => 16.,
        });
        format!(
            "<li{}><span class=\"port mono\">{}</span><span class=\"cable\" style=\"height:{high}px;background:{}\"></span>\
             <span class=\"words\"><span class=\"name\">{}</span><span class=\"quiet\">{}</span></span>\
             <span class=\"mono end\">{}</span></li>",
            self.thing(own.thing, &own.role),
            e(port),
            self.colour(&wire.nets),
            e(&own.name),
            e(&words.join(" · ")),
            e(&own.address),
        )
    }

    fn tolls(&mut self, tolls: &stops::Tolls) {
        if let Some(off) = &tolls.off {
            self.title("Without power");
            let _ = write!(self.out, "<p>{}</p>", e(off));
        }
        let beside: String = [&tolls.planned, &tolls.granted]
            .into_iter()
            .flatten()
            .map(|words| format!("<p class=\"quiet\">{}</p>", e(words)))
            .collect();
        if tolls.all.is_empty() && tolls.wide.is_empty() {
            if !beside.is_empty() {
                self.title("If it stops");
                self.out.push_str(&beside);
            }
            return;
        }
        self.out.push_str("<div class=\"keep\">");
        self.title("If it stops");
        self.out.push_str(&beside);
        if let Some(why) = &tolls.missing {
            let _ = write!(self.out, "<p class=\"quiet\">At least that. {}</p>", e(why));
        } else if let Some(words) = tolls
            .alone_words()
            .or_else(|| tolls.hides_open(8).then(|| "That is as far as is known.".to_owned()))
        {
            let _ = write!(self.out, "<p class=\"quiet\">{}</p>", e(&words));
        }
        self.out.push_str("<ul class=\"tolls\">");
        let bar = |share: f64| {
            format!(
                "<span class=\"bar\"><i style=\"width:{:.0}%\"></i></span>",
                if share > 0. { (share * 100.).max(1.) } else { 0. }
            )
        };
        for toll in tolls.all.iter().take(8) {
            let _ = write!(
                self.out,
                "<li{} data-asks=\"1\"><span class=\"name\">{}</span><span class=\"mono end\">{}</span>{}</li>",
                self.thing(Some(toll.thing), ""),
                e(&self.lay.name(toll.thing)),
                e(&toll.count_words()),
                bar(toll.share(tolls)),
            );
        }
        if tolls.all.len() > 8 {
            let more = plural_as(tolls.all.len() - 8, "more takes", "more take");
            let _ = write!(self.out, "<li class=\"quiet\">{more} something with them.</li>");
        }
        for wide in tolls.wide.iter().filter(|_| tolls.all.len() < 5) {
            let _ = write!(
                self.out,
                "<li><span class=\"name\">{}</span><span class=\"mono end\">{}</span>{}<span class=\"quiet\">{}</span></li>",
                e(&wide.name),
                e(&wide.count_words()),
                bar(tolls.share_of(wide)),
                e(&wide.words),
            );
        }
        self.out.push_str("</ul></div>");
    }

    fn chip(open: bool) -> &'static str {
        if open { "<em class=\"open\">open</em>" } else { "<em>inside</em>" }
    }

    fn outside(&mut self) {
        let things = &self.f.design.things;
        let all: Vec<usize> = (0..things.len())
            .filter(|t| things[*t].is == Is::Service && things[*t].folded.is_none())
            .collect();
        let open: Vec<usize> = all.iter().copied().filter(|t| self.lay.is_open(*t) == Some(true)).collect();
        if open.is_empty() {
            return;
        }
        self.out.push_str("<div class=\"keep\">");
        self.title("What outsiders can reach");
        let mut doors: Vec<(usize, usize)> = Vec::new();
        let mut alone: Vec<usize> = Vec::new();
        for t in &open {
            match self.lay.door_of(*t) {
                Some(door) => match doors.iter_mut().find(|d| d.0 == door) {
                    Some(d) => d.1 += 1,
                    None => doors.push((door, 1)),
                },
                None => alone.push(*t),
            }
        }
        alone.retain(|t| doors.iter().all(|d| d.0 != *t));
        self.out.push_str("<ul class=\"plain\">");
        for (t, behind) in doors.into_iter().chain(alone.into_iter().map(|t| (t, 0))) {
            let ports = self.lay.ports_of(t);
            let more = if behind > 0 {
                format!(
                    "<span class=\"quiet\">and from there {} marked {}</span>",
                    plural(behind, "service"),
                    Self::chip(true)
                )
            } else {
                String::new()
            };
            let _ = write!(
                self.out,
                "<li{}><span class=\"words\"><span class=\"name\">{}{}</span>{more}</span></li>",
                self.thing(Some(t), ""),
                if ports.is_empty() { String::new() } else { format!("{} to ", e(&ports)) },
                e(&self.lay.name(t)),
            );
        }
        self.out.push_str("</ul></div>");
    }

    fn nets(&mut self) {
        if self.f.nets.is_empty() {
            return;
        }
        self.title("Networks");
        let rules = self.f.nets.iter().any(|n| n.may.is_some());
        for (n, net) in self.f.nets.iter().enumerate() {
            let number = if net.number == net.name { "" } else { &net.number };
            let range = if net.range == net.name { "" } else { &net.range };
            let _ = write!(
                self.out,
                "<div class=\"net thing\" style=\"border-top-color:var(--n{n})\" data-find=\"{}\"><div class=\"row\"><b class=\"name\">{}</b>\
                 <span class=\"mono quiet end\">{}</span></div><div class=\"mono\">{}</div>",
                e(&net.range),
                e(&net.name),
                e(number),
                e(range),
            );
            for (title, names, none) in
                [("may reach", &net.may, "nothing"), ("let in", &net.let_in, "nobody")]
                    .into_iter()
                    .filter(|_| rules)
            {
                let words = match names {
                    None => "<span class=\"quiet\">not written down</span>".to_owned(),
                    Some(all) if all.is_empty() => none.to_owned(),
                    Some(all) => all.iter().map(|n| format!("<span class=\"go\">{}</span>", e(n))).collect(),
                };
                let _ = write!(
                    self.out,
                    "<div class=\"rule\"><span class=\"quiet\">{title}</span><span>{words}</span></div>"
                );
            }
            self.out.push_str("</div>");
        }
    }

    fn inside(&mut self, gear: usize) {
        let g = &self.f.gear[gear];
        if !g.wifi.is_empty() {
            self.out.push_str("<ul class=\"plain\">");
            for (name, net) in &g.wifi {
                let _ = write!(
                    self.out,
                    "<li><span class=\"dot\" style=\"background:{}\"></span>Wi-Fi {} <span class=\"quiet end\">{}</span></li>",
                    net.map_or("var(--cable)".to_owned(), |n| format!("var(--n{n})")),
                    e(name),
                    e(net.map_or("", |n| &self.f.nets[n].name)),
                );
            }
            self.out.push_str("</ul>");
        }
        if g.inside.is_empty() {
            return;
        }
        let _ = write!(
            self.out,
            "<details><summary>Hardware <span class=\"quiet\">{}</span></summary><dl>",
            plural(g.inside.len(), "part")
        );
        for (what, which) in &g.inside {
            let _ = write!(self.out, "<div><dt>{}</dt><dd>{}</dd></div>", e(what), e(which));
        }
        self.out.push_str("</dl></details>");
    }

    /// Everything that is no host: the large ones with what runs in them, and the small ones.
    fn machines(&mut self) {
        let f = self.f;
        let outside: HashSet<usize> = f.ways.iter().flat_map(|w| w.chain.iter().copied()).collect();
        let power =
            |g: &Gear| matches!(g.thing.map(|t| f.design.things[t].is), Some(Is::Power(_) | Is::Strip(_)));
        let rest = (0..f.gear.len())
            .filter(|g| !outside.contains(g) && !self.lay.is_band(*g) && !power(&f.gear[*g]))
            .collect::<Vec<_>>();
        // One place after the other, the large ones first.
        let mut order: Vec<usize> = Vec::new();
        rest.iter().for_each(|g| {
            if !order.contains(&f.gear[*g].place) {
                order.push(f.gear[*g].place);
            }
        });
        let full =
            |g: &Gear| g.services > 0 || !g.inside.is_empty() || !g.pools.is_empty() || !g.wifi.is_empty();
        order.sort_by_key(|p| !rest.iter().any(|g| f.gear[*g].place == *p && f.gear[*g].is_big()));
        for place in order {
            let here: Vec<usize> = rest.iter().copied().filter(|g| f.gear[*g].place == place).collect();
            let name = f.places.get(place).filter(|n| !n.is_empty()).map_or("Machines", String::as_str);
            // A place at a time where there are many machines.
            let folded = rest.len() > 80;
            if folded {
                let _ = write!(
                    self.out,
                    "<details class=\"card\"><summary>{} <span class=\"quiet\">{}</span></summary>",
                    e(name),
                    e(&f.kinds(here.iter().copied()))
                );
            } else {
                self.title(name);
            }
            let (large, small): (Vec<usize>, Vec<usize>) = here.into_iter().partition(|g| full(&f.gear[*g]));
            for g in large {
                self.out.push_str("<section class=\"card\">");
                self.gear_head(g, 56);
                self.inside(g);
                if let Some(thing) =
                    f.gear[g].thing.filter(|_| f.gear[g].services > 0 || !f.gear[g].pools.is_empty())
                {
                    self.sections(thing);
                }
                self.out.push_str("</section>");
            }
            if small.is_empty() {
                self.out.push_str(if folded { "</details>" } else { "" });
                continue;
            }
            let open = if small.len() <= 30 { " open" } else { "" };
            let _ = write!(
                self.out,
                "<details class=\"card\"{open}><summary>{}</summary>",
                e(&f.kinds(small.iter().copied()))
            );
            small.iter().for_each(|g| self.gear_head(*g, 34));
            self.out.push_str(if folded { "</details></details>" } else { "</details>" });
        }
    }

    fn sections(&mut self, machine: usize) {
        for section in self.lay.sections(machine) {
            let colour = section.net.map_or("transparent".to_owned(), |n| format!("var(--n{n})"));
            let _ = write!(self.out, "<div class=\"part\" style=\"border-color:{colour}\">");
            if section.pool {
                let _ = write!(self.out, "<p class=\"eyebrow\">{}</p>", e(&section.title));
            } else if !section.title.is_empty() {
                let own = section.host.map_or(" class=\"row\"".to_owned(), |h| {
                    self.thing(Some(h), "").replace("class=\"thing\"", "class=\"thing row\"")
                });
                let _ = write!(
                    self.out,
                    "<div{own}><b class=\"name\">{}</b><span class=\"mono end\">{}</span></div>",
                    e(&section.title),
                    e(&section.right)
                );
            }
            for entry in &section.entries {
                self.service(entry.thing, &entry.end);
            }
            self.out.push_str("</div>");
        }
    }

    fn service(&mut self, thing: usize, end: &str) {
        let own = &self.f.design.things[thing];
        let picture = self.pictures.symbol(own.slug, own.group);
        let detail = self.lay.detail(thing);
        let needs = self.lay.needs(thing);
        let chip = self.lay.is_open(thing).map_or("", Self::chip);
        let (end, _) = self.lay.end_of(thing, end);
        let mono = if detail.contains('.') && !detail.contains(' ') { "mono quiet" } else { "quiet" };
        let quiet = |class: &str, text: &str| match text.is_empty() {
            true => String::new(),
            false => format!("<div class=\"{class}\">{}</div>", e(text)),
        };
        let needs = if needs.is_empty() { String::new() } else { format!("→ needs {needs}") };
        let _ = write!(
            self.out,
            "<div{}>{picture}<div class=\"words\"><div><span class=\"name\">{}</span> {chip}</div>{}{}</div>\
             <span class=\"mono quiet end\">{}</span></div>",
            self.thing(Some(thing), &detail),
            e(&self.lay.name(thing)),
            quiet(mono, &detail),
            quiet("quiet", &needs),
            e(&end),
        );
    }

    fn power(&mut self) {
        let f = self.f;
        if f.batteries.is_empty() {
            return;
        }
        self.title("Power");
        for (n, battery) in f.batteries.iter().enumerate() {
            self.out.push_str("<section class=\"card\">");
            self.gear_head(battery.gear, 46);
            let feeds: Vec<String> = battery
                .feeds
                .iter()
                .map(|(g, outlet)| match outlet.is_empty() {
                    true => f.gear[*g].name.clone(),
                    false => format!("{outlet} {}", f.gear[*g].name),
                })
                .collect();
            let feeds = if feeds.is_empty() {
                "nothing is written down as being on it".into()
            } else {
                feeds.join(", ")
            };
            let _ = write!(
                self.out,
                "<p>{}</p><p class=\"quiet\">{}</p></section>",
                e(&feeds),
                e(&cut_words(f, n))
            );
        }
    }

    fn elsewhere(&mut self) {
        for (key, title) in [(Key::Internet, "Runs on the internet"), (Key::Nowhere, "On no machine yet")] {
            let all = self.f.design.at(&key).map(|t| self.lay.services_on(t)).unwrap_or_default();
            if all.is_empty() {
                continue;
            }
            self.title(title);
            self.out.push_str("<section class=\"card\">");
            all.into_iter().for_each(|t| self.service(t, ""));
            self.out.push_str("</section>");
        }
    }

    /// For everything that takes something else with it, what that is. The page looks it up,
    /// as it has nothing to work it out with.
    fn answers(&mut self) {
        let f = self.f;
        let design = &f.design;
        self.out.push_str("<div id=\"answers\" hidden>");
        let list = |all: Vec<usize>| all.iter().map(usize::to_string).collect::<Vec<_>>().join(" ");
        // What is named in some order to bring things back.
        let mut named = std::collections::BTreeSet::new();
        let is_asked = |thing: &usize| {
            let own = &design.things[*thing];
            own.folded.is_none() && !matches!(own.is, Is::People(_))
        };
        let leans = |thing: &usize| {
            let gear = design.things[*thing].key.device().and_then(|id| f.at(id));
            let holds = |g: usize| !f.gear[g].down.is_empty() || f.batteries.iter().any(|b| b.gear == g);
            !design.users(*thing).is_empty()
                || !design.children(*thing).is_empty()
                || matches!(design.things[*thing].key, Key::Mains | Key::Internet)
                || gear.is_some_and(holds)
        };
        let mut all: Vec<usize> = (0..design.things.len()).filter(is_asked).collect();
        all.sort_by_key(|t| !leans(t));
        let unasked = all.split_off(all.len().min(ASKED));
        all.sort_unstable();
        for thing in all {
            crate::progress::check();
            let own = &design.things[thing];
            let Some(stops) = Stops::new(f, std::slice::from_ref(&own.key)) else { continue };
            // Of what is not here the page says that nothing else stops, so that has to be true.
            if stops.ask.is_nothing(design) && !design.is_off(thing) {
                continue;
            }
            let (mut off, mut cut) = (Vec::new(), Vec::new());
            for other in (0..design.things.len()).filter(|t| *t != thing) {
                match stops.state(other) {
                    State::Off | State::Later(_) => off.push(other),
                    State::Cut | State::Unknown => cut.push(other),
                    _ => {}
                }
            }
            let (first, rest) = stops.words(f);
            let back = stops.ask.back(design);
            named.extend(back.iter().copied());
            let _ = write!(
                self.out,
                "<p data-of=\"{thing}\" data-off=\"{}\" data-cut=\"{}\" data-back=\"{}\"><b>{}</b>: {}</p>",
                list(off),
                list(cut),
                list(back),
                e(&first),
                e(&rest)
            );
        }
        if !unasked.is_empty() {
            let _ = write!(self.out, "<i data-unasked=\"{}\"></i>", list(unasked));
        }
        // Nothing may seem to hang on something only because what does is not there yet.
        if let (Some(words), Planned::Some(_)) = (design.planned_words(), design.net.planned) {
            let _ = write!(self.out, "<i data-planned=\"{}\"></i>", e(&words));
        }
        for thing in named {
            let _ = write!(self.out, "<i data-n=\"{thing}\">{}</i>", e(&design.things[thing].name));
        }
        self.out.push_str("</div>");
    }
}
