//! Writes a design as the list that is read here, so that what somebody typed can be taken
//! out, changed and typed in again. Each piece is read back before it is written: what would
//! come back as something else is left out, and the list says so.

use std::collections::{HashMap, HashSet};

use nexmap_model::*;
use nexmap_services as known;

use super::{
    Said, device_word, host_like, is_host, is_internet, is_platform, is_program, key, nth_words,
    plain::{kind_in, loosen},
    read, service_word, understand,
};

struct Book<'a> {
    d: &'a Document,
    nets: HashMap<String, i64>,
    out: String,
    /// Devices that have a line.
    done: HashSet<&'a Id>,
    /// What hangs on each device, with the link to it.
    down: HashMap<&'a Id, Vec<(&'a Device, &'a Link)>>,
    /// Links that are said by where a line stands.
    drawn: HashSet<&'a Id>,
    /// How much could not be said.
    left: usize,
}

/// The design as a list, for [`super::enter`].
pub fn write(document: &Document) -> String {
    let nets = document.vlans.iter().map(|v| (v.name.trim().to_lowercase(), v.vlan_id)).collect();
    let mut book = Book {
        d: document,
        nets,
        out: String::new(),
        done: HashSet::new(),
        down: HashMap::new(),
        drawn: HashSet::new(),
        left: 0,
    };
    book.networks();
    let roots = book.tree();
    for root in &roots {
        book.device(root, None, 0);
    }
    book.elsewhere();
    book.batteries();
    let mut out = book.out;
    if book.left > 0 {
        let things = if book.left == 1 { "1 detail is" } else { &format!("{} details are", book.left) };
        out += &format!("\n# {things} not in this list, as it has no words for them.\n");
    }
    out.trim_start().to_owned()
}

/// A name as it is read again, between marks when something in it would be taken for more.
fn name(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ").replace('"', "'");
    let last = text.rsplit(' ').next().unwrap_or_default();
    let odd = text.is_empty()
        || text.contains([',', ':', ';', '>', '(', ')', '+', '|', '`', '/'])
        || text.starts_with(|c: char| !c.is_alphanumeric())
        || text.starts_with(|c: char| c.is_ascii_digit())
        || [" and ", " or ", " - ", " – ", " — ", "->", "**"].iter().any(|w| text.contains(w))
        || text.to_lowercase().split(' ').any(|w| w == "vlan")
        || read::has_a_meaning(&text)
        || read::count_of(&text).is_some()
        || is_loose(&text)
        || host_like(last)
        || super::address(last).is_some();
    if odd { format!("\"{text}\"") } else { text }
}

/// A number in the name of a network would be taken for that of its VLAN.
fn net_name(text: &str) -> String {
    let own = name(text);
    let numbered = text.split_whitespace().any(|w| w.parse::<i64>().is_ok());
    if numbered && !own.starts_with('"') { format!("\"{own}\"") } else { own }
}

/// Whether a name would be read as more than that, as "p3 nas" or "AP unifi".
fn is_loose(text: &str) -> bool {
    let own = loosen(text, true);
    own.port.is_some() || own.is_task || own.text != text
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "'"))
}

fn clean(text: Option<&String>) -> Option<&str> {
    text.map(|t| t.trim()).filter(|t| !t.is_empty())
}

impl<'a> Book<'a> {
    fn line(&mut self, depth: usize, head: &str, said: &[String]) {
        self.out += &"  ".repeat(depth);
        self.out += head;
        if !said.is_empty() {
            self.out += ": ";
            self.out += &said.join(", ");
        }
        self.out.push('\n');
    }

    /// The first way to say something that is read again as just that.
    fn piece(&mut self, out: &mut Vec<String>, want: &Said, ways: &[String]) -> bool {
        let good = |t: &&String| {
            let whole = read::lines(&format!("x: {t}")).lines;
            let one = whole.first().is_some_and(|l| l.said.len() == 1 && l.said[0] == **t);
            one && understand(t, &self.nets) == *want
        };
        match ways.iter().find(good) {
            Some(way) => out.push(way.clone()),
            None => self.left += 1,
        }
        ways.iter().any(|w| out.last() == Some(w))
    }

    fn text(&mut self, out: &mut Vec<String>, word: &str, text: &str, want: fn(String) -> Said) {
        let bare = format!("{word} {text}");
        self.piece(out, &want(text.to_owned()), &[text.to_owned(), bare, format!("{word} {}", quoted(text))]);
    }

    fn notes(&mut self, out: &mut Vec<String>, notes: Option<&String>) {
        for line in notes.map(String::as_str).unwrap_or_default().lines().map(str::trim) {
            if !line.is_empty() {
                let ways = [format!("note {line}"), format!("note {}", quoted(line))];
                self.piece(out, &Said::Note(line.to_owned()), &ways);
            }
        }
    }

    fn reach(&mut self, out: &mut Vec<String>, all: Option<&Vec<MayReach>>) {
        let Some(all) = all else { return };
        let mut words = Vec::new();
        for own in all {
            let id = own.to_id.as_ref().map(Id::as_str).unwrap_or_default();
            let net = match own.kind {
                ReachKind::Internet => Some("internet".to_owned()),
                ReachKind::Vlan => self.d.vlans.get(id).map(|v| v.name.clone()),
                ReachKind::Subnet => self.d.subnets.get(id).and_then(|s| s.name.clone()),
                _ => None,
            };
            match net.filter(|n| !n.trim().is_empty()) {
                Some(net) => {
                    let only = own.only.as_ref().filter(|o| !o.contains(['(', ')', ',', '+', ';', '"']));
                    self.left += usize::from(own.only.is_some() && only.is_none());
                    words.push(only.map_or(name(&net), |o| format!("{} ({o})", name(&net))));
                }
                None => self.left += 1,
            }
        }
        let words = if words.is_empty() { "nothing".to_owned() } else { words.join(" + ") };
        out.push(format!("reaches {words}"));
    }

    fn networks(&mut self) {
        let d = self.d;
        let mut said_of: HashSet<&Id> = HashSet::new();
        for vlan in d.vlans.iter() {
            let same = |s: &&Subnet| {
                s.vlan_id == Some(vlan.vlan_id)
                    && !s.cidr.trim().is_empty()
                    && s.name.as_deref().is_none_or(|n| n.trim() == vlan.name.trim())
            };
            let subnet = d.subnets.iter().find(same);
            let mut said = Vec::new();
            if let Some(subnet) = subnet {
                said_of.insert(&subnet.id);
                if let Some(gateway) = clean(subnet.gateway.as_ref()) {
                    said.push(format!("gateway {gateway}"));
                }
                self.left += usize::from(subnet.notes.is_some());
            }
            self.notes(&mut said, vlan.notes.as_ref());
            self.reach(&mut said, vlan.may_reach.as_ref());
            let own = if vlan.name.trim().is_empty() {
                String::new()
            } else {
                format!("{} ", net_name(&vlan.name))
            };
            let head = match subnet {
                Some(s) if !own.is_empty() => format!("{own}{} {}", vlan.vlan_id, s.cidr.trim()),
                Some(s) => format!("vlan {} {}", vlan.vlan_id, s.cidr.trim()),
                None => format!("{own}vlan {}", vlan.vlan_id),
            };
            self.line(0, &head, &said);
        }
        for subnet in d.subnets.iter().filter(|s| !said_of.contains(&s.id)) {
            let mut said = Vec::new();
            let range = subnet.cidr.trim();
            if range.is_empty() {
                said.push("network".to_owned());
            }
            if let Some(vlan) = subnet.vlan_id {
                said.push(format!("vlan {vlan}"));
            }
            if let Some(gateway) = clean(subnet.gateway.as_ref()) {
                said.push(format!("gateway {gateway}"));
            }
            self.notes(&mut said, subnet.notes.as_ref());
            self.reach(&mut said, subnet.may_reach.as_ref());
            let own = clean(subnet.name.as_ref()).map(net_name);
            let head = [own.as_deref().unwrap_or_default(), range].join(" ");
            self.line(0, head.trim(), &said);
        }
        self.gap();
    }

    fn gap(&mut self) {
        if !self.out.is_empty() && !self.out.ends_with("\n\n") {
            self.out.push('\n');
        }
    }

    /// Hangs each device on the one before it on the way from outside, and gives the first.
    fn tree(&mut self) -> Vec<&'a Device> {
        let d = self.d;
        let mut links: HashMap<&Id, Vec<(&'a Id, &'a Link)>> = HashMap::new();
        for link in d.links.iter().filter(|l| l.source_id != l.target_id) {
            if d.devices.contains(link.source_id.as_str()) && d.devices.contains(link.target_id.as_str()) {
                links.entry(&link.source_id).or_default().push((&link.target_id, link));
                links.entry(&link.target_id).or_default().push((&link.source_id, link));
            }
        }
        let rank = |own: &Device| match own.device_type {
            DeviceType::Isp => 0,
            DeviceType::Cloud => 1,
            DeviceType::Ont | DeviceType::Modem => 2,
            DeviceType::Firewall | DeviceType::Router => 3,
            DeviceType::Switch => 4,
            _ => 5,
        };
        let mut order: Vec<&Device> = d.devices.iter().collect();
        order.sort_by_key(|own| rank(own));
        let mut seen: HashSet<&Id> = HashSet::new();
        let mut roots = Vec::new();
        for root in order {
            if !seen.insert(&root.id) {
                continue;
            }
            roots.push(root);
            let mut next = std::collections::VecDeque::from([root]);
            while let Some(at) = next.pop_front() {
                // What stands under a UPS is plugged into it, and not joined to it.
                if at.device_type == DeviceType::Ups {
                    continue;
                }
                for (far, link) in links.get(&at.id).into_iter().flatten() {
                    if let Some(far) = d.devices.get(far.as_str()).filter(|f| !seen.contains(&f.id)) {
                        seen.insert(&far.id);
                        self.drawn.insert(&link.id);
                        self.down.entry(&at.id).or_default().push((far, link));
                        next.push_back(far);
                    }
                }
            }
        }
        roots
    }

    fn device(&mut self, own: &'a Device, up: Option<(&'a Device, &'a Link)>, depth: usize) {
        self.done.insert(&own.id);
        let mut said = Vec::new();
        let mut head = name(&own.name);
        self.left += usize::from(own.name.contains('"'));
        if let Some(address) = clean(own.management_ip.as_ref()) {
            if super::address(address).is_some() {
                head += &format!(" {address}");
            } else {
                self.text(&mut said, "address", address, Said::Address);
            }
        }
        let host = clean(own.hostname.as_ref());
        if let Some(host) = host {
            if host_like(host) {
                head += &format!(" {host}")
            } else {
                self.text(&mut said, "hostname", host, Said::Host)
            }
        }
        self.left += usize::from(own.workaround.is_some()) + own.steps.len();
        let kind = own.device_type.clone();
        let label = kind.label().to_owned();
        // "NAS" stays as it is, and "Access point" is no name.
        let small = if label.chars().any(char::is_lowercase) { label.to_lowercase() } else { label.clone() };
        let words = [small, label, kind.as_str().to_owned()];
        let is_tablet = kind == DeviceType::Mobile && own.look.as_deref() == Some("tablet");
        let words = if is_tablet { ["tablet".to_owned(), words[1].clone(), words[2].clone()] } else { words };
        let word = words.iter().find(|w| device_word(w).as_ref() == Some(&kind));
        // What runs on a machine is a service, and what is called "UPS" is one, unless this is said.
        let on_host = up.is_some_and(|(parent, _)| is_host(&parent.device_type));
        let doubt = on_host && is_program(&kind)
            || kind != DeviceType::Ups && kind_in(&own.name) == Some(DeviceType::Ups);
        if doubt && kind != DeviceType::Generic {
            said.push("device".into());
        }
        match (kind == DeviceType::Generic, word) {
            (true, _) => said.push("device".into()),
            (_, Some(word)) => said.push(word.clone()),
            _ => self.left += 1,
        }
        let before = self.d.devices.iter().take_while(|d| d.id != own.id);
        let before = before.filter(|d| key(&d.name) == key(&own.name)).count();
        if before > 0 {
            said.push(nth_words(before + 1));
        }
        if let Some((parent, link)) = up {
            self.wire(&mut said, own, parent, link);
        } else if let Some(link) = self.d.links.iter().find(|l| l.touches(&own.id)) {
            self.up_down(&mut said, link);
        }
        for (word, text, want) in [
            ("role", &own.role, Said::Role as fn(String) -> Said),
            ("maker", &own.vendor, Said::Maker),
            ("model", &own.model, Said::Model),
        ] {
            if let Some(text) = clean(text.as_ref()) {
                self.text(&mut said, word, text, want);
            }
        }
        // The system carries what runs there, when it is a line for itself nobody needs.
        let here = |s: &&Service| s.runs_on.first().and_then(Target::device_id) == Some(&own.id);
        let platforms: Vec<&Service> = self
            .d
            .services
            .iter()
            .filter(here)
            .filter(|s| s.kind.as_deref().and_then(known::find).is_some_and(is_platform))
            .collect();
        let folded = match platforms.as_slice() {
            [one] => Some(*one).filter(|s| {
                let kind = s.kind.as_deref().and_then(known::find);
                let plain = s.address.is_none()
                    && s.public_name.is_none()
                    && s.reach.is_none()
                    && s.needs.is_empty()
                    && s.notes.is_none()
                    && s.ports.is_empty();
                kind.is_some_and(|k| {
                    k.name == s.name
                        && own.system.as_deref() == Some(k.name)
                        && understand(k.name, &self.nets) == Said::Kind(k.slug)
                }) && plain
            }),
            _ => None,
        };
        if let Some(system) = clean(own.system.as_ref()) {
            if folded.is_some() {
                said.push(system.to_owned());
            } else {
                self.text(&mut said, "system", system, Said::System);
            }
        }
        self.inside(&mut said, own);
        self.ports(&mut said, own);
        self.notes(&mut said, own.notes.as_ref());
        for link in self.d.links.iter().filter(|l| l.touches(&own.id) && !self.drawn.contains(&l.id)) {
            // Said once, by the second of the two to have its line.
            let far = if link.source_id == own.id { &link.target_id } else { &link.source_id };
            if let Some(far) =
                self.d.devices.get(far.as_str()).filter(|f| self.done.contains(&f.id) && f.id != own.id)
            {
                let word = format!("also on {}", name(&far.name));
                self.left += usize::from(link.source_iface_id.is_some() || link.target_iface_id.is_some());
                if !said.contains(&word) && !up.is_some_and(|(u, _)| u.id == far.id) && self.is_first(far) {
                    said.push(word);
                } else {
                    self.left += 1;
                }
            }
        }
        self.line(depth, &head, &said);
        let here: Vec<&Service> = self
            .d
            .services
            .iter()
            .filter(|s| {
                let on = s.runs_on.first();
                let system = folded.is_some_and(|f| on.and_then(Target::service_id) == Some(&f.id));
                (on.and_then(Target::device_id) == Some(&own.id) && folded.is_none_or(|f| f.id != s.id))
                    || system
            })
            .collect();
        for service in here {
            self.service(service, depth + 1, 0);
        }
        for (far, link) in self.down.get(&own.id).cloned().unwrap_or_default() {
            self.device(far, Some((own, link)), depth + 1);
        }
    }

    /// Whether it is the one that is found by its name.
    fn is_first(&self, own: &Device) -> bool {
        let same = |d: &&Device| key(&d.name) == key(&own.name);
        self.d.devices.iter().find(same).is_some_and(|d| d.id == own.id)
    }

    fn up_down(&mut self, said: &mut Vec<String>, link: &Link) {
        if let (Some(down), Some(up)) = (clean(link.speed_down.as_ref()), clean(link.speed_up.as_ref())) {
            self.piece(said, &Said::UpDown(down.into(), up.into()), &[format!("{down}/{up}")]);
        }
    }

    fn wire(&mut self, said: &mut Vec<String>, own: &Device, parent: &Device, link: &Link) {
        let (near, far) = if link.source_id == parent.id {
            (&link.source_iface_id, &link.target_iface_id)
        } else {
            (&link.target_iface_id, &link.source_iface_id)
        };
        let port = |d: &Device, id: &Option<Id>| {
            id.as_ref().and_then(|p| d.interface(p.as_str())).map(|p| p.name.trim().to_owned())
        };
        if let Some(near) = port(parent, near).filter(|n| !n.is_empty()) {
            self.piece(
                said,
                &Said::AtPort(near.clone()),
                &[format!("port {near}"), format!("port {}", quoted(&near))],
            );
        } else if parent.interfaces.iter().any(|p| !p.name.trim().is_empty())
            && link.link_type.as_deref() != Some("Wi-Fi")
        {
            said.push("no port".into());
        }
        // The only port that it has needs no word.
        if let Some(far) =
            port(own, far).filter(|n| !n.is_empty() && own.interfaces.first().is_none_or(|p| p.name != *n))
        {
            let ways = [format!("own port {far}"), format!("own port {}", quoted(&far))];
            self.piece(said, &Said::OwnPort(far.clone()), &ways);
        }
        if let Some(speed) = clean(link.bandwidth.as_ref()) {
            self.piece(said, &Said::Speed(speed.into()), &[speed.into()]);
        }
        if let Some(vlans) = clean(link.vlan.as_ref()) {
            let ways = [format!("vlan {vlans}"), format!("vlan {}", quoted(vlans))];
            self.piece(said, &Said::Vlans(vlans.into()), &ways);
        }
        if link.poe == Some(true) {
            said.push("PoE".into());
        }
        if link.link_type.as_deref() == Some("Wi-Fi") {
            said.push("over Wi-Fi".into());
        }
    }

    fn inside(&mut self, said: &mut Vec<String>, own: &Device) {
        for part in &own.hardware {
            let count = part.count.filter(|n| *n > 1);
            let times = count.map(|n| format!("{n}x ")).unwrap_or_default();
            let size = part.size.as_deref().unwrap_or_default();
            let word = match part.kind {
                HardwareKind::Processor => "cpu",
                HardwareKind::Memory => "memory",
                HardwareKind::Disk => "disk",
                HardwareKind::Graphics => "graphics",
                HardwareKind::Network => "card",
                _ => "part",
            };
            let bare = format!("{times}{size} {}", part.name);
            let bare = bare.split_whitespace().collect::<Vec<_>>().join(" ");
            let want =
                Said::Hardware(part.kind.clone(), count.unwrap_or(1), part.name.clone(), part.size.clone());
            let ways = [bare.clone(), format!("{word} {bare}"), format!("{word} {}", quoted(&bare))];
            self.piece(said, &want, &ways);
        }
        for pool in &own.pools {
            let want = Said::NamedPool(pool.name.clone(), pool.layout.clone(), pool.size.clone());
            let (layout, size) =
                (pool.layout.as_deref().unwrap_or_default(), pool.size.as_deref().unwrap_or_default());
            let bare = format!("pool {} {layout} {size}", quoted(&pool.name));
            let ways = [
                bare.trim().replace("  ", " "),
                format!("pool {} {} {size}", quoted(&pool.name), quoted(layout)),
            ];
            self.piece(said, &want, &ways.map(|w| w.trim().to_owned()));
        }
        for wifi in &own.wifi {
            let net = wifi.vlan.map(|v| {
                let named = self.nets.iter().find(|(_, n)| **n == v).map(|_| ());
                let own = self.d.vlans.iter().find(|n| n.vlan_id == v).filter(|_| named.is_some());
                own.map(|n| n.name.trim().to_owned())
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| v.to_string())
            });
            let net = net.unwrap_or_default();
            let ways = [format!("Wi-Fi {} {net}", wifi.name), format!("Wi-Fi {} {net}", quoted(&wifi.name))];
            self.piece(said, &Said::Wifi(wifi.name.clone(), wifi.vlan), &ways.map(|w| w.trim().to_owned()));
        }
    }

    /// Ports that are named one after the other are said at once.
    fn ports(&mut self, said: &mut Vec<String>, own: &Device) {
        let front = |p: &Interface| {
            let head = p.name.trim_end_matches(|c: char| c.is_ascii_digit());
            (head.to_owned(), p.name[head.len()..].parse::<usize>().ok())
        };
        let mut at = 0;
        let all = &own.interfaces;
        while at < all.len() {
            let first = &all[at];
            let (head, number) = front(first);
            let mut count = 1;
            if number == Some(1) {
                while all.get(at + count).is_some_and(|p| {
                    p.kind == first.kind && p.speed == first.speed && p.name == format!("{head}{}", count + 1)
                }) {
                    count += 1;
                }
            }
            let kind = first.kind.clone();
            let shown = kind.clone().unwrap_or_default();
            let speed = first.speed.clone().unwrap_or_default();
            let several = number == Some(1) && (count > 1 || !head.is_empty() && head == shown);
            let mut ways = Vec::new();
            let mut wants = Vec::new();
            if several && count > 1 && (head.is_empty() && shown == "RJ45" || head == shown) {
                let bare = if shown == "RJ45" {
                    format!("{count}x {speed}")
                } else {
                    format!("{count}x {shown} {speed}")
                };
                ways.push(bare);
                ways.push(format!("{count} ports"));
                wants.push(Said::Ports(count, kind.clone(), speed.clone(), None));
            }
            let called = if count > 1 { &head } else { &first.name };
            if called.is_empty() {
                let text = format!("{count}x {shown} {speed} numbered");
                ways.push(text.split_whitespace().collect::<Vec<_>>().join(" "));
                wants.push(Said::Ports(count, kind.clone(), speed.clone(), Some(String::new())));
            }
            if !called.is_empty() {
                let word = if kind.is_none() { "port" } else { shown.as_str() };
                let text = format!("{count}x {word} {speed}");
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                ways.push(format!("{text} called {called}"));
                ways.push(format!("{text} called {}", quoted(called)));
                wants.push(Said::Ports(count, kind, speed, Some(called.clone())));
            }
            let ways: Vec<String> = ways.iter().map(|w| w.trim().to_owned()).collect();
            let found =
                wants.iter().find(|want| ways.iter().any(|w| understand(w, &self.nets) == **want)).cloned();
            match found {
                Some(want) => drop(self.piece(said, &want, &ways)),
                None => self.left += count,
            }
            self.left += all[at..at + count]
                .iter()
                .filter(|p| {
                    p.vlan.is_some() || p.ip.is_some() || p.notes.is_some() || !p.tagged_vlans.is_empty()
                })
                .count();
            at += count;
        }
    }

    /// The name of what a service hangs on, if that is how it is found again.
    fn target(&self, of: &Service, target: &Target) -> Option<String> {
        if target.kind == TargetKind::Internet {
            return Some("internet".into());
        }
        // A service comes before a device of that name, and none finds itself.
        let same = |text: &str| -> Vec<&Service> {
            self.d.services.iter().filter(|s| key(&s.name) == key(text) && s.id != of.id).collect()
        };
        // Without the marks it is the line to the outside.
        let named = |text: &str| if is_internet(text.trim()) { quoted(text.trim()) } else { name(text) };
        if let Some(id) = target.service_id() {
            let own = self.d.services.get(id.as_str())?;
            let all = same(&own.name);
            if all.len() < 2 {
                return all.first().map(|s| named(&s.name));
            }
            // Of several, the one that runs there.
            let on = own.runs_on.first()?;
            let alone = all.iter().filter(|s| s.runs_on.first() == Some(on)).count() == 1;
            return self.place(on).filter(|_| alone).map(|on| format!("{} on {on}", name(&own.name)));
        }
        let own = self.d.devices.get(target.device_id()?.as_str())?;
        (same(&own.name).is_empty() && self.is_first(own)).then(|| named(&own.name))
    }

    /// What something runs on, where its name says which one that is.
    fn place(&self, on: &Target) -> Option<String> {
        if on.kind == TargetKind::Internet {
            return Some("the internet".into());
        }
        let device = on.device_id().and_then(|id| self.d.devices.get(id.as_str())).map(|d| &d.name);
        let service = on.service_id().and_then(|id| self.d.services.get(id.as_str())).map(|s| &s.name);
        let own = device.or(service)?;
        let devices = self.d.devices.iter().filter(|d| key(&d.name) == key(own)).count();
        let services = self.d.services.iter().filter(|s| key(&s.name) == key(own)).count();
        let odd = own.contains('"') || own.contains(" on ") || is_internet(own);
        (devices + services == 1 && !odd).then(|| name(own))
    }

    fn service(&mut self, own: &'a Service, depth: usize, deep: usize) {
        if deep > 40 {
            return;
        }
        let mut said = Vec::new();
        let mut head = name(&own.name);
        // A name that is nearly that of the catalogue would come back as that one.
        let respelled =
            |k: &known::Kind| super::plain(k.name) == super::plain(&own.name) && k.name != own.name;
        if service_word(&own.name).is_some_and(respelled) && !head.starts_with('"') {
            head = quoted(&head);
        }
        self.left += usize::from(own.name.contains('"'));
        match clean(own.address.as_ref()) {
            Some(address) if super::address(address).is_some() => head += &format!(" {address}"),
            Some(address) => {
                self.piece(&mut said, &Said::Address(address.into()), &[format!("address {address}")]);
            }
            None => {}
        }
        if let Some(host) = clean(own.public_name.as_ref()) {
            if host_like(host) { head += &format!(" {host}") } else { self.left += 1 }
        }
        let guess = service_word(&own.name).map(|k| k.slug);
        let clash = self.d.devices.iter().any(|d| d.name.trim().eq_ignore_ascii_case(own.name.trim()))
            || device_word(&own.name).is_some();
        match own.kind.as_deref().and_then(known::find) {
            Some(kind) => {
                if guess != Some(kind.slug) {
                    let ways = [kind.name.to_owned(), format!("kind {}", kind.slug)];
                    self.piece(&mut said, &Said::Kind(kind.slug), &ways);
                }
                let on = own.runs_on.first().and_then(Target::device_id);
                let on = on.and_then(|id| self.d.devices.get(id.as_str()));
                if clash || depth == 0 || on.is_some_and(|d| d.device_type == DeviceType::Ups) {
                    said.push("service".into());
                }
            }
            None => {
                self.left += usize::from(own.kind.is_some());
                // Below something that passes the network on, it would be a device.
                said.push("service".into());
            }
        }
        if own.runs_on.first().is_some_and(|t| t.kind == TargetKind::Internet) {
            said.push("online".into());
        }
        let twins = |s: &&Service| key(&s.name) == key(&own.name);
        let several = self.d.services.iter().filter(twins).count() > 1;
        if several && self.nowhere(own) {
            said.push("runs nowhere yet".into());
        }
        let beside = |s: &&Service| {
            twins(s) && (self.nowhere(own) && self.nowhere(s) || s.runs_on.first() == own.runs_on.first())
        };
        let before = self.d.services.iter().take_while(|s| s.id != own.id).filter(beside).count();
        if before > 0 {
            said.push(nth_words(before + 1));
        }
        self.left += own.runs_on.len().saturating_sub(1);
        for port in &own.ports {
            let protocol = port.protocol.clone().unwrap_or(Protocol::Tcp);
            let Some(number) = port.port else { continue };
            self.piece(
                &mut said,
                &Said::ServicePort(number, protocol.clone()),
                &[format!("{number}/{protocol}")],
            );
            self.left += usize::from(port.to.is_some() || port.inside.is_some());
        }
        if let Some(size) = clean(own.size.as_ref()) {
            self.piece(
                &mut said,
                &Said::Size(size.into()),
                &[format!("size {size}"), format!("size {}", quoted(size))],
            );
        }
        if let Some(id) = &own.pool_id {
            let pool = self.d.devices.iter().flat_map(|d| &d.pools).find(|p| p.id == *id);
            match pool {
                Some(pool) => said.push(format!("on pool {}", quoted(&pool.name))),
                None => self.left += 1,
            }
        }
        let through = own.through_id.as_ref().and_then(|t| self.target(own, &Target::service(t.clone())));
        match (&own.reach, through) {
            (Some(Reach::Open), Some(through)) => said.push(format!("open through {through}")),
            (Some(Reach::Open), None) => said.push("open".into()),
            (Some(Reach::Inside), _) => said.push("inside".into()),
            _ => {}
        }
        self.notes(&mut said, own.notes.as_ref());
        self.left += [&own.data, &own.backup, &own.start, &own.version, &own.image, &own.network]
            .iter()
            .filter(|t| t.is_some())
            .count();
        self.left += usize::from(own.start_order.is_some())
            + usize::from(own.priority.is_some())
            + usize::from(own.open_place().is_some())
            + usize::from(own.workaround.is_some())
            + own.steps.len();
        self.left +=
            [&own.data_on, &own.backup_to].iter().map(|t| t.len()).sum::<usize>() + own.keepers.len();
        // These come last, as names after them belong to them.
        let (mut needs, mut better) = (Vec::new(), Vec::new());
        for need in own.needs.iter().filter(|n| n.suggested != Some(true)) {
            let all: Vec<Option<String>> = need.any_of.iter().map(|t| self.target(own, t)).collect();
            let least = need.at_least.filter(|n| *n > 1).unwrap_or(1) as usize;
            if all.is_empty() || all.iter().any(Option::is_none) || least > all.len() {
                self.left += 1;
                continue;
            }
            self.left += usize::from(need.notes.is_some());
            let words = all.into_iter().flatten().collect::<Vec<_>>().join(" or ");
            let words = if least > 1 { format!("{least} of {words}") } else { words };
            if need.is_optional() { better.push(words) } else { needs.push(words) }
        }
        if !better.is_empty() {
            said.push(format!("works better with {}", better.join(" + ")));
        }
        if !needs.is_empty() {
            said.push(format!("needs {}", needs.join(" + ")));
        }
        self.line(depth, &head, &said);
        let on = |s: &&'a Service| {
            s.runs_on.first().and_then(Target::service_id) == Some(&own.id) && s.id != own.id
        };
        let below: Vec<&Service> = self.d.services.iter().filter(on).collect();
        for service in below {
            self.service(service, depth + 1, deep + 1);
        }
    }

    /// Whether nobody has said where it runs.
    fn nowhere(&self, own: &Service) -> bool {
        !own.runs_on.first().is_some_and(|t| t.kind == TargetKind::Internet || self.d.has(t))
    }

    /// What runs on the internet, or nobody has said where.
    fn elsewhere(&mut self) {
        let online = |s: &Service| s.runs_on.first().is_some_and(|t| t.kind == TargetKind::Internet);
        let all: Vec<&Service> = self.d.services.iter().filter(|s| online(s) || self.nowhere(s)).collect();
        if !all.is_empty() {
            self.gap();
        }
        for service in all {
            self.service(service, 0, 0);
        }
    }

    fn batteries(&mut self) {
        for ups in self.d.devices.iter().filter(|d| d.device_type == DeviceType::Ups) {
            let plugs: Vec<&Plug> =
                self.d.plugs.iter().filter(|p| p.into_id.as_ref() == Some(&ups.id)).collect();
            if plugs.is_empty() || !self.is_first(ups) {
                self.left += plugs.len();
                continue;
            }
            self.gap();
            self.line(0, &name(&ups.name), &[]);
            for plug in plugs {
                let Some(own) = self.d.devices.get(plug.device_id.as_str()).filter(|d| self.is_first(d))
                else {
                    self.left += 1;
                    continue;
                };
                let outlet = plug.outlet_id.as_ref().and_then(|o| ups.interface(o.as_str()));
                let mut said = Vec::new();
                if let Some(outlet) = outlet {
                    // "Outlet 1" is found by its number.
                    let own = outlet.name.trim();
                    let own = own.strip_prefix("Outlet ").or(own.strip_prefix("outlet ")).unwrap_or(own);
                    let ways = [format!("outlet {own}"), format!("outlet {}", quoted(own))];
                    self.piece(&mut said, &Said::AtPort(own.to_owned()), &ways);
                }
                self.line(1, &name(&own.name), &said);
            }
        }
        self.left += self.d.plugs.iter().filter(|p| p.into_id.is_none()).count() + self.d.people.len();
    }
}
