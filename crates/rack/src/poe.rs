//! What lives on the power of its network cable, such as a phone or an access point, and hangs on a
//! switch that gives none, or of which nobody has said whether it does.

use std::collections::{BTreeMap, HashSet};

use nexmap_engine::fit::{Connector, connector};
use nexmap_model::{Device, DeviceType, Document, Id, Interface, Lifecycle, Plug, PortRef};

use crate::{
    moves::{gives_power, lives_on_the_cable},
    trace::Wiring,
};

/// Why something may stay without power.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    /// The port gives none.
    None,
    /// It draws more than its port is made for.
    TooLittle,
    /// Nothing says whether the port gives any.
    NotKnown,
}

/// One thing that may stay without power.
#[derive(Clone, Debug, PartialEq)]
pub struct Unfed {
    pub device: Id,
    /// What it hangs on.
    pub on: Id,
    pub cables: Vec<Id>,
    pub why: Why,
}

/// What arrives of a port with PoE of this kind, in watts, where its words say which kind it is.
/// Watts that are written count over the class; of several standards, the highest counts.
fn watts_of(kind: &str) -> Option<f64> {
    let lower = kind.to_lowercase();
    if let Some(written) = written_watts(&lower) {
        return Some(written);
    }
    let has = |all: &[&str]| all.iter().any(|w| lower.contains(w));
    let parts: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let has_pair = |a: &str, b: &str| parts.windows(2).any(|w| w[0] == a && w[1] == b);
    let mut std_watts = ieee_802_3_watts(&lower);
    let mut take = |w: f64| std_watts = Some(std_watts.map_or(w, |cur| cur.max(w)));
    if has(&["type 4", "type-4", "type4", "upoe+", "class 8", "class-8", "class8"])
        || (has(&["type 3/4", "type-3/4"]) || has_pair("type", "3") && parts.contains(&"4"))
    {
        take(71.3);
    } else if has(&["class 7", "class-7", "class7"]) {
        take(62.);
    } else if parts.iter().any(|w| *w == "bt" || *w == "3bt")
        || has(&["poe++", "upoe", "type 3", "type-3", "type3", "class 6", "class-6", "class6"])
    {
        take(51.);
    } else if has(&["class 5", "class-5", "class5"]) {
        take(40.);
    } else if has(&["poe+", "802.3at", "type 2", "type-2", "type2", "class 4", "class-4", "class4"]) {
        take(25.5);
    } else if has(&["802.3af", "type 1", "type-1", "type1"])
        || (0..=3).any(|n| has_pair("class", &n.to_string()))
    {
        take(12.95);
    }
    std_watts
}

fn written_watts(lower: &str) -> Option<f64> {
    let tokens: Vec<&str> =
        lower.split(|c: char| !c.is_alphanumeric() && c != '.').filter(|w| !w.is_empty()).collect();
    let mut best: Option<f64> = None;
    for (i, tok) in tokens.iter().enumerate() {
        let num = if let Some(n) =
            tok.strip_suffix("watts").or_else(|| tok.strip_suffix("watt")).or_else(|| tok.strip_suffix('w'))
        {
            Some(n)
        } else if tokens.get(i + 1).is_some_and(|next| matches!(*next, "w" | "watt" | "watts")) {
            Some(*tok)
        } else {
            None
        };
        if let Some(w) = num.and_then(|n| n.parse::<f64>().ok()).filter(|w| *w > 0.) {
            best = Some(best.map_or(w, |cur| cur.max(w)));
        }
    }
    best
}

fn ieee_802_3_watts(lower: &str) -> Option<f64> {
    let chunks: Vec<&str> = lower
        .split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | ',' | ';'))
        .filter(|w| !w.is_empty())
        .collect();
    let mut best: Option<f64> = None;
    let mut check = |tail: &str| {
        for sub in tail.split(['/', '-']) {
            let w = match sub {
                "bt" | "3bt" => Some(51.),
                "at" | "3at" => Some(25.5),
                "af" | "3af" => Some(12.95),
                _ => None,
            };
            if let Some(w) = w {
                best = Some(best.map_or(w, |cur| cur.max(w)));
            }
        }
    };
    for (i, chunk) in chunks.iter().enumerate() {
        if let Some(tail) = chunk.strip_prefix("802.3") {
            if tail.is_empty() {
                if let Some(next) = chunks.get(i + 1) {
                    check(next);
                }
            } else {
                check(tail);
            }
        }
    }
    best
}

/// Each line from something that lives on the power of its cable to what could give it, and what
/// speaks against that.
fn lines(document: &Document) -> Vec<(Option<Why>, Unfed)> {
    let mut out = Vec::new();
    let has_cord =
        |device: &Device| device.rack_id.is_some() || document.plugs.iter().any(|p| p.device_id == device.id);
    let is_fed_by_link =
        |device: &Id| document.links.iter().any(|l| l.poe == Some(true) && l.touches(device));
    if !document.devices.iter().any(|d| lives_on_the_cable(document, Some(d), None)) {
        return Vec::new();
    }
    for run in Wiring::new(document).circuits() {
        if !run.carries.is_network() {
            continue;
        }
        for (own, far) in [(&run.a, &run.b), (&run.b, &run.a)] {
            let (Some(device), Some((giver, port))) =
                (document.devices.get(own.device_id.as_str()), port_at(document, far))
            else {
                continue;
            };
            let is_out = |d: &Device| d.status == Some(Lifecycle::Decommissioned);
            if !lives_on_the_cable(document, Some(device), None)
                || has_cord(device)
                || is_out(device)
                || is_fed_by_link(&device.id)
            {
                continue;
            }
            use DeviceType::*;
            let gives = match giver.device_type {
                PoeInjector => Some(true),
                Switch | Router | Firewall | SdwanEdge | CellularRouter | Modem => gives_power(giver, port),
                _ => continue,
            };
            let kind = port.kind.as_deref().unwrap_or_default();
            let too_little = || watts_of(kind).zip(device.watts).is_some_and(|(gives, draws)| draws > gives);
            let why = match gives {
                Some(true) if too_little() => Some(Why::TooLittle),
                Some(true) => None,
                Some(false) => Some(Why::None),
                None => Some(Why::NotKnown),
            };
            let found = Unfed {
                device: device.id.clone(),
                on: giver.id.clone(),
                cables: run.cables.clone(),
                why: why.unwrap_or(Why::None),
            };
            out.push((why, found));
        }
    }
    out
}

/// What is cabled to something that gives it no power, each with that.
pub fn refused(document: &Document) -> HashSet<(Id, Id)> {
    let lines = lines(document);
    let pair = |own: &Unfed| (own.device.clone(), own.on.clone());
    let of = |is: fn(Option<Why>) -> bool| -> HashSet<(Id, Id)> {
        lines.iter().filter(|(why, _)| is(*why)).map(|(_, own)| pair(own)).collect()
    };
    let may = of(|why| why != Some(Why::None));
    of(|why| why == Some(Why::None)).difference(&may).cloned().collect()
}

/// Everything that is cabled to a switch and may get no power from it. A thing with a cord of its own,
/// or with one line that feeds it, is fine.
pub fn unfed(document: &Document) -> Vec<Unfed> {
    let mut best: BTreeMap<usize, (bool, Unfed)> = BTreeMap::new();
    let index = |id: &Id| document.devices.iter().position(|d| d.id == *id);
    for (why, found) in lines(document) {
        let Some(at) = index(&found.device) else { continue };
        let entry = best.entry(at).or_insert_with(|| (why.is_none(), found.clone()));
        // One line that feeds it is enough, and what is not known may be one.
        if why.is_none() {
            entry.0 = true;
        } else if !entry.0 && found.why > entry.1.why {
            entry.1 = found;
        }
    }
    best.into_values().filter(|(is_fed, _)| !is_fed).map(|(_, own)| own).collect()
}

fn port_at<'a>(document: &'a Document, at: &PortRef) -> Option<(&'a Device, &'a Interface)> {
    let device = document.devices.get(at.device_id.as_str())?;
    Some((device, device.interface(at.iface_id.as_str())?))
}

/// "6 phones and 2 access points", or the name of the only one.
pub fn who(document: &Document, all: &[&Unfed]) -> String {
    let device = |own: &Unfed| document.devices.get(own.device.as_str());
    if let [one] = all {
        return device(one).map_or("1 device".into(), |d| d.name.clone());
    }
    let mut kinds: Vec<(&str, &str, usize)> = Vec::new();
    for own in all.iter().filter_map(|own| device(own)) {
        let (one, many) = match own.device_type {
            DeviceType::IpPhone => ("phone", "phones"),
            DeviceType::AccessPoint => ("access point", "access points"),
            DeviceType::Camera => ("camera", "cameras"),
            DeviceType::DoorController => ("door controller", "door controllers"),
            DeviceType::Intercom => ("intercom", "intercoms"),
            DeviceType::Doorbell => ("doorbell", "doorbells"),
            _ => ("device", "devices"),
        };
        match kinds.iter_mut().find(|k| k.0 == one) {
            Some(kind) => kind.2 += 1,
            None => kinds.push((one, many, 1)),
        }
    }
    let words: Vec<String> =
        kinds.into_iter().map(|(one, many, n)| format!("{n} {}", if n == 1 { one } else { many })).collect();
    match words.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => words.concat(),
    }
}

/// What is said of those that hang on one switch for one reason.
pub fn words(document: &Document, all: &[&Unfed]) -> String {
    let Some(first) = all.first() else { return String::new() };
    let who = who(document, all);
    let on = document.devices.get(first.on.as_str()).map_or("the switch", |d| d.name.as_str());
    let (get, it, need) =
        if all.len() == 1 { ("gets", "it", "It needs") } else { ("get", "them", "They need") };
    let rest = format!(
        "{need} a port with PoE, an injector, or a power supply of {}.",
        if all.len() == 1 { "its own" } else { "their own" }
    );
    match first.why {
        Why::None => format!("{who} {get} no power from {on}: the port gives none (PoE). {rest}")
            .replace("the port gives", if all.len() == 1 { "the port gives" } else { "the ports give" }),
        Why::TooLittle => format!(
            "{who} may get too little power from {on}: more is drawn than that kind of PoE gives. {need} a port with more, or a power supply of {}.",
            if all.len() == 1 { "its own" } else { "their own" }
        ),
        Why::NotKnown => format!(
            "Not known: whether {who} {get} power from {on}, as nothing says that it gives {it} any (PoE). If it gives none, take a switch with PoE, or give {it} a power supply of {}.",
            if all.len() == 1 { "its own" } else { "their own" }
        ),
    }
}

/// Ports that somebody may say of that they give power: those for a plain plug that say nothing.
fn open_ports(device: &Device) -> Vec<usize> {
    let can = |port: &Interface| {
        matches!(
            connector(device, port),
            Connector::Rj45 | Connector::Network { fast: false } | Connector::Unknown
        ) && gives_power(device, port).is_none()
    };
    device.interfaces.iter().enumerate().filter(|(_, p)| can(p)).map(|(i, _)| i).collect()
}

/// Whether nothing says of this switch if it gives power.
pub fn is_open(document: &Document, switch: &Id) -> bool {
    document.devices.get(switch.as_str()).is_some_and(|d| !open_ports(d).is_empty())
}

/// Writes down that a switch gives power on its copper ports. Ports that say something already keep
/// that. Returns how many it was said of.
pub fn say_it_gives(document: &mut Document, switch: &Id) -> usize {
    let Some(ports) = document.devices.get(switch.as_str()).map(open_ports) else { return 0 };
    document.devices.update(switch.as_str(), |d| {
        for at in &ports {
            let kind = &mut d.interfaces[*at].kind;
            let before = kind.as_deref().map(str::trim).filter(|k| !k.is_empty()).unwrap_or("RJ45");
            *kind = Some(format!("{before} PoE"));
        }
    });
    ports.len()
}

/// Writes down that these have a power supply of their own, in a socket of the wall.
pub fn say_own_supply(document: &mut Document, devices: &[Id]) -> usize {
    let new: Vec<&Id> = devices
        .iter()
        .filter(|id| document.devices.contains(id.as_str()))
        .filter(|id| !document.plugs.iter().any(|p| p.device_id == **id))
        .collect();
    for id in &new {
        document.plugs.insert(Plug::new((*id).clone(), None));
    }
    new.len()
}

/// Those that belong together: on the same switch, and for the same reason.
pub fn groups(all: &[Unfed]) -> Vec<Vec<&Unfed>> {
    let mut out: Vec<Vec<&Unfed>> = Vec::new();
    for own in all {
        match out.iter_mut().find(|g| g[0].on == own.on && g[0].why == own.why) {
            Some(group) => group.push(own),
            None => out.push(vec![own]),
        }
    }
    out.sort_by_key(|g| g[0].why);
    out
}

/// A sentence for each group, what is certain first, of those with a cable that counts here.
pub fn sentences(document: &Document, counts: impl Fn(&Id) -> bool) -> Vec<String> {
    let mut all = unfed(document);
    all.retain(|own| own.cables.iter().any(&counts));
    groups(&all).iter().map(|group| words(document, group)).collect()
}

/// The cables that were not there before.
pub fn new_cables<'a>(before: &Document, after: &'a Document) -> HashSet<&'a Id> {
    if before.rack_cables == after.rack_cables {
        return HashSet::new();
    }
    let all = after.rack_cables.iter().map(|c| &c.id);
    all.filter(|id| before.rack_cables.get(id.as_str()).is_none()).collect()
}

#[cfg(test)]
mod tests {
    use DeviceType::*;
    use nexmap_model::RackCable;

    use super::*;
    use crate::{Focus, analyse, testing::*};

    fn sentences(document: &Document) -> Vec<String> {
        super::sentences(document, |_| true)
    }

    #[test]
    fn the_watts_go_by_the_standard_and_not_by_the_speed() {
        for (kind, watts) in [
            ("RJ45 802.3af", Some(12.95)),
            ("RJ45 PoE+", Some(25.5)),
            ("RJ45 802.3bt", Some(51.)),
            ("RJ45 PoE++", Some(51.)),
            ("RJ45 802.3bt Type 4", Some(71.3)),
            ("10GBT PoE", None),
            ("RJ45 PoE", None),
        ] {
            assert_eq!(watts_of(kind), watts, "{kind}");
        }
    }

    /// Two phones and an access point on one switch, whose ports are of this kind.
    fn office(kinds: &[&str]) -> Document {
        let mut switch = with_ports(racked("sw", Switch, 5, 1), 4);
        for (i, port) in switch.interfaces.iter_mut().enumerate() {
            port.kind = kinds.get(i).or(kinds.last()).filter(|k| !k.is_empty()).map(|k| (*k).to_owned());
        }
        let others = [("p1", IpPhone), ("p2", IpPhone), ("ap", AccessPoint)];
        let gear: Vec<Device> =
            others.iter().map(|(id, kind)| with_ports(device(id, kind.clone()), 1)).collect();
        let cables: Vec<RackCable> = others
            .iter()
            .enumerate()
            .map(|(i, (id, _))| cable(&format!("c{i}"), ("sw", &format!("sw-{i}")), (id, &format!("{id}-0"))))
            .collect();
        let gear = std::iter::once(switch).chain(gear).collect::<Vec<Device>>();
        document([rack("r1", 12)], gear, cables)
    }

    #[test]
    fn a_switch_that_says_nothing_leaves_it_open_and_one_that_says_no_does_not() {
        let d = office(&[""]);
        assert_eq!(
            sentences(&d),
            [
                "Not known: whether 2 phones and 1 access point get power from sw, as nothing says that it gives them any (PoE). If it gives none, take a switch with PoE, or give them a power supply of their own."
            ]
        );
        assert!(sentences(&office(&["RJ45 PoE"])).is_empty());
        // Where one port says that it gives power, the others that are only called RJ45 give none.
        let d = office(&["RJ45 PoE", "RJ45"]);
        assert_eq!(
            sentences(&d),
            [
                "1 phone and 1 access point get no power from sw: the ports give none (PoE). They need a port with PoE, an injector, or a power supply of their own."
            ]
        );
    }

    /// Every way out that is offered settles it, and says nothing that it should not.
    #[test]
    fn the_note_has_ways_out_that_settle_it() {
        let mut d = office(&[""]);
        d.devices.update("sw", |s| {
            s.interfaces.push(Interface {
                id: "up".into(),
                kind: Some("SFP+".into()),
                ..Interface::new("Te1")
            });
        });
        let found = |d: &Document| {
            let all = analyse(d, Focus::default()).suggestions;
            all.into_iter().find(|s| s.id == "cable-power-sw")
        };
        let about = found(&d).expect("it is said");
        assert_eq!(about.objects.last(), Some(&"sw".into()));
        let labels: Vec<String> =
            about.fix.iter().chain(&about.ways).map(crate::suggestions::Fix::label).collect();
        assert_eq!(labels, ["This switch gives PoE", "They have their own power supply"]);
        for way in about.fix.iter().chain(&about.ways) {
            assert!(!way.is_safe());
            let mut after = d.clone();
            assert!(way.apply(&mut after, Default::default()) > 0);
            assert!(unfed(&after).is_empty() && found(&after).is_none(), "{way:?}");
            let up = after.devices.get("sw").unwrap().interface("up").unwrap();
            assert_eq!(up.kind.as_deref(), Some("SFP+"));
        }
        // Where the ports say that they give none, nobody is asked to say that they do.
        let about = found(&office(&["RJ45 PoE", "RJ45"])).expect("it is said");
        let labels: Vec<String> =
            about.fix.iter().chain(&about.ways).map(crate::suggestions::Fix::label).collect();
        assert_eq!(labels, ["They have their own power supply"]);
    }

    /// A switch with PoE in its name and only some ports that give it: the plain ones give none.
    #[test]
    fn the_plain_ports_of_a_poe_model_give_none() {
        let mut d = office(&["RJ45 PoE", "RJ45"]);
        d.devices.update("sw", |s| s.model = Some("CX 24G PoE".into()));
        assert_eq!(unfed(&d).len(), 2);
        assert_eq!(refused(&d).len(), 2);
        // With nothing but the name to go by, it is the name that counts.
        let mut d = office(&["RJ45"]);
        d.devices.update("sw", |s| s.model = Some("CX 24G PoE".into()));
        assert!(unfed(&d).is_empty() && refused(&d).is_empty());
        assert!(refused(&office(&[""])).is_empty(), "what is not known is not refused");
    }

    #[test]
    fn a_supply_of_its_own_an_injector_or_a_second_line_is_enough() {
        let mut d = office(&[""]);
        d.plugs.insert(Plug::new("p1".into(), None));
        d.devices.update("p2", |p| p.status = Some(Lifecycle::Decommissioned));
        assert_eq!(unfed(&d).iter().map(|u| u.device.as_str()).collect::<Vec<_>>(), ["ap"]);
        d.devices.update("ap", |p| {
            p.interfaces.push(Interface { id: "ap-9".into(), ..Interface::new("2") });
        });
        d.devices.insert(with_ports(device("inj", PoeInjector), 2));
        d.rack_cables.insert(cable("x", ("inj", "inj-0"), ("ap", "ap-9")));
        assert!(unfed(&d).is_empty());
    }

    #[test]
    fn more_than_the_port_gives_is_said() {
        let mut d = office(&["RJ45 802.3af PoE"]);
        d.devices.update("ap", |p| p.watts = Some(20.));
        d.devices.update("p1", |p| p.watts = Some(5.));
        let all = sentences(&d);
        assert!(all.len() == 1 && all[0].starts_with("ap may get too little power from sw"), "{all:?}");
    }

    #[test]
    fn what_is_known_to_stay_dark_costs_the_cabling_its_score_and_what_is_not_known_does_not() {
        let about = |d: &Document| {
            let found = analyse(d, Focus::default());
            let cabling =
                found.racks[0].health.parts.iter().find(|p| p.part == crate::health::Part::Cabling).unwrap();
            let words = found.suggestions.iter().map(|s| format!("{}: {}", s.title, s.detail));
            (cabling.score, words.filter(|w| w.contains("PoE")).collect::<Vec<_>>())
        };
        let (score, said) = about(&office(&["RJ45 PoE", "RJ45"]));
        assert!(score < 1. && said.len() == 1, "{score} {said:?}");
        let (score, said) = about(&office(&[""]));
        assert!(
            score == 1. && said.len() == 1 && said[0].starts_with("3 devices may get no power"),
            "{score} {said:?}"
        );
        let (score, said) = about(&office(&["RJ45 PoE"]));
        assert!(score == 1. && said.is_empty(), "{score} {said:?}");
    }
}
