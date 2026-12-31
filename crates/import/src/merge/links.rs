//! Links that devices report, against the links already drawn.

use std::collections::{HashMap, HashSet};

use nexmap_engine::iface;
use nexmap_model::{Document, Id, Interface, Link, LinkMode};

use super::devices::{Landing, NEIGHBOUR_OUTPUT};
use crate::{
    cli::facts::DeviceFacts,
    preview::{Change, Edit, Group, LinkValues, Plan},
};

/// A link of the design with the ports at its ends, by key.
struct Drawn<'a> {
    link: &'a Link,
    source_port: String,
    target_port: String,
}

impl Drawn<'_> {
    /// The ports at the ends on `a` and on the other device.
    fn ports_from(&self, a: &Id) -> (&str, &str) {
        // An ARP link's "Vlan10" is where the host was seen, not a port to contradict.
        let port = |key: &'_ String| -> bool { self.link.inferred == Some(true) && iface::is_virtual(key) };
        let source = if port(&self.source_port) { "" } else { &self.source_port };
        let target = if port(&self.target_port) { "" } else { &self.target_port };
        if self.link.source_id == *a { (source, target) } else { (target, source) }
    }
}

pub(super) fn plan_links(
    links: &[Link],
    landings: &mut HashMap<&Id, Landing>,
    document: &Document,
    changes: &mut Vec<Change>,
) {
    let port_key = |device: &Id, port: &Option<Id>, label: &Option<String>| {
        let named = port.as_ref().and_then(|p| document.devices.get(device.as_str())?.interface(p.as_str()));
        iface::key(named.map(|p| p.name.as_str()).or(label.as_deref()).unwrap_or_default())
    };
    let pair = |a: &Id, b: &Id| if a < b { (a.clone(), b.clone()) } else { (b.clone(), a.clone()) };
    let drawn: Vec<Drawn<'_>> = document
        .links
        .iter()
        .map(|link| Drawn {
            link,
            source_port: port_key(&link.source_id, &link.source_iface_id, &link.source_interface),
            target_port: port_key(&link.target_id, &link.target_iface_id, &link.target_interface),
        })
        .collect();
    let mut by_pair: HashMap<(Id, Id), Vec<usize>> = HashMap::new();
    let mut by_port: HashMap<(&Id, &str), &Link> = HashMap::new();
    for (i, d) in drawn.iter().enumerate() {
        by_pair.entry(pair(&d.link.source_id, &d.link.target_id)).or_default().push(i);
        for (device, port) in [(&d.link.source_id, &d.source_port), (&d.link.target_id, &d.target_port)] {
            if !port.is_empty() {
                by_port.insert((device, port), d.link);
            }
        }
    }
    let name_of = |id: &Id| document.devices.get(id.as_str()).map_or("another device", |d| &d.name);
    let mut seen = HashSet::new();
    let mut claimed: HashSet<usize> = HashSet::new();

    for link in links {
        let key = |port: &Option<String>| port.as_deref().map(iface::key).unwrap_or_default();
        let (port_a, port_b) = (key(&link.source_interface), key(&link.target_interface));
        let (Some(a), Some(b)) = (landings.get(&link.source_id), landings.get(&link.target_id)) else {
            continue;
        };
        if a.id == b.id {
            continue;
        }
        let mut ends = [format!("{}:{port_a}", a.name), format!("{}:{port_b}", b.name)];
        ends.sort();
        let id = format!("link|{}", ends.join("|").to_lowercase());
        // Names are not unique, so the devices themselves decide what is a repeat.
        let mut same = [(a.id.clone(), port_a.clone()), (b.id.clone(), port_b.clone())];
        same.sort();
        if !seen.insert(same) {
            continue;
        }
        let between = by_pair.get(&pair(&a.id, &b.id));
        // Being reachable says nothing new about devices that are already linked.
        if link.inferred == Some(true) && between.is_some() {
            continue;
        }
        let (id_a, id_b) = (a.id.clone(), b.id.clone());
        let is_trunk =
            |end: &Landing, port: &str| end.trunks.contains(port) || is_drawn_trunk(document, &end.id, port);
        let trunk = is_trunk(a, &port_a) || is_trunk(b, &port_b);
        let needs: Vec<String> = [&a.needs, &b.needs].into_iter().flatten().cloned().collect();
        let (name_a, name_b) = (a.name.clone(), b.name.clone());

        let mut edits = Vec::new();
        let mut end = |landing: &Id, key: &str, name: &Option<String>| {
            let landing = landings.get_mut(landing)?;
            let name = name.as_ref().filter(|_| !key.is_empty())?;
            let port =
                landing.ports.entry(key.to_owned()).or_insert_with(|| (Id::new(), name.clone())).clone();
            if !landing.known.contains(key) {
                let new = Interface { id: port.0.clone(), ..Interface::new(port.1.clone()) };
                edits.push(Edit::AddPort { device: landing.id.clone(), port: Box::new(new) });
            }
            Some(port)
        };
        let end_a = end(&link.source_id, &port_a, &link.source_interface);
        let end_b = end(&link.target_id, &port_b, &link.target_interface);
        let source = if link.inferred == Some(true) { "ARP table" } else { NEIGHBOUR_OUTPUT };

        // A link already drawn between the two whose known ends do not contradict this one.
        let free = |i: &&usize| !claimed.contains(*i);
        let fits: Vec<usize> = between
            .into_iter()
            .flatten()
            .filter(free)
            .copied()
            .filter(|&i| {
                let (x, y) = drawn[i].ports_from(&id_a);
                let agrees = |have: &str, new: &str| have.is_empty() || new.is_empty() || have == new;
                agrees(x, &port_a) && agrees(y, &port_b)
            })
            .collect();
        let exact = fits.iter().find(|&&i| drawn[i].ports_from(&id_a) == (port_a.as_str(), port_b.as_str()));
        let partly = || fits.iter().find(|&&i| drawn[i].ports_from(&id_a) != ("", ""));
        if let Some(&same) = exact.or_else(partly).or(fits.first()) {
            claimed.insert(same);
            let have = &drawn[same];
            let (x, y) = have.ports_from(&id_a);
            let ends = (end_a.clone().filter(|_| x.is_empty()), end_b.clone().filter(|_| y.is_empty()));
            let (from, to) = if have.link.source_id == id_a { ends } else { (ends.1, ends.0) };
            let values = LinkValues {
                trunk: trunk && have.link.mode.is_none(),
                confirmed: have.link.inferred == Some(true) && link.inferred != Some(true),
                source: from,
                target: to,
            };
            if values == LinkValues::default() {
                continue;
            }
            let what = [
                (values.source.is_some() || values.target.is_some(), "ports filled in"),
                (values.trunk, "trunk"),
                (values.confirmed, "confirmed by neighbour output"),
            ];
            let what: Vec<&str> = what.into_iter().filter(|(on, _)| *on).map(|(_, what)| what).collect();
            let edit = Edit::SetLink { id: have.link.id.clone(), values };
            let mut change = Change::new(
                id,
                Group::New,
                "Links",
                link_label(&name_a, &end_a, &name_b, &end_b),
                what.join(", "),
                edit,
            );
            change.edits.splice(0..0, edits);
            change.source = Some(source.into());
            changes.push(change);
            continue;
        }

        // The port is drawn as going somewhere else, which is the person's to settle.
        let taken = if link.inferred == Some(true) {
            None
        } else {
            by_port.get(&(&id_a, port_a.as_str())).or_else(|| by_port.get(&(&id_b, port_b.as_str())))
        };
        let label = link_label(&name_a, &end_a, &name_b, &end_b);
        let mut new = Link::new(id_a.clone(), id_b.clone(), Id::from(""));
        (new.source_iface_id, new.source_interface) = end_a.unzip();
        (new.target_iface_id, new.target_interface) = end_b.unzip();
        new.mode = trunk.then_some(LinkMode::Trunk);
        new.inferred = link.inferred;
        let to = match (taken, &new) {
            (Some(_), _) => "Add this link as well",
            (_, Link { inferred: Some(true), .. }) => "Inferred link",
            (_, Link { mode: Some(_), .. }) => "Trunk link",
            _ => "New link",
        };
        let group = if taken.is_some() { Group::Conflict } else { Group::New };
        edits.push(Edit::AddLink(Box::new(new)));
        changes.push(Change {
            id,
            group,
            on: group != Group::Conflict,
            section: "Links".into(),
            label,
            from: taken.map(|l| format!("{} ↔ {}", name_of(&l.source_id), name_of(&l.target_id))),
            to: to.into(),
            source: Some(source.into()),
            about: None,
            amount: None,
            needs,
            edits,
        });
    }
}

/// Whether the design has several VLANs with tags on a port, as a trunk has. A phone has one.
fn is_drawn_trunk(document: &Document, device: &Id, port: &str) -> bool {
    let ports = document.devices.get(device.as_str()).into_iter().flat_map(|d| &d.interfaces);
    ports.filter(|p| p.tagged_vlans.len() > 1).any(|p| iface::key(&p.name) == port)
}

/// That a port is a trunk is kept with its link. So links that are drawn already are told, and
/// where there is none yet, that is said.
pub(super) fn plan_trunks(said: &[(Id, String, &DeviceFacts)], document: &Document, plan: &mut Plan) {
    let edits = || plan.changes.iter().flat_map(|c| &c.edits);
    let mut told: HashSet<Id> = edits()
        .filter_map(|edit| match edit {
            Edit::SetLink { id, values } if values.trunk => Some(id.clone()),
            _ => None,
        })
        .collect();
    let new: Vec<Link> = edits()
        .filter_map(|edit| match edit {
            Edit::AddLink(link) => Some(link.as_ref().clone()),
            _ => None,
        })
        .collect();
    for (device, name, facts) in said {
        let mut without: Vec<&str> = Vec::new();
        for port in facts.ports.iter().filter(|p| p.trunk && !iface::is_virtual(&p.name)) {
            let is_at = |link: &&Link| {
                let ends = [
                    (&link.source_id, &link.source_iface_id, &link.source_interface),
                    (&link.target_id, &link.target_iface_id, &link.target_interface),
                ];
                ends.into_iter().any(|(on, id, label)| {
                    let drawn =
                        id.as_ref().and_then(|id| document.devices.get(on.as_str())?.interface(id.as_str()));
                    let text = drawn.map(|p| p.name.as_str()).or(label.as_deref());
                    on == device && text.is_some_and(|text| iface::key(text) == port.key)
                })
            };
            let have: Vec<&Link> = document.links.iter().filter(is_at).collect();
            if have.is_empty() && !port.member && !new.iter().any(|link| is_at(&link)) {
                without.push(&port.name);
            }
            for link in have.into_iter().filter(|l| l.mode.is_none()) {
                if !told.insert(link.id.clone()) {
                    continue;
                }
                let other = if link.source_id == *device { &link.target_id } else { &link.source_id };
                let other = document.devices.get(other.as_str()).map_or("another device", |d| &d.name);
                plan.changes.push(Change::new(
                    format!("trunk|{}", link.id),
                    Group::New,
                    "Links",
                    format!("{name} {} ↔ {other}", port.name),
                    "trunk".into(),
                    Edit::SetLink {
                        id: link.id.clone(),
                        values: LinkValues { trunk: true, ..LinkValues::default() },
                    },
                ));
            }
        }
        let shown = without.iter().take(6).copied().collect::<Vec<_>>().join(", ");
        let more = match without.len().saturating_sub(6) {
            0 => String::new(),
            n => format!(" and {n} more"),
        };
        match without.len() {
            0 => {}
            1 => plan.left_out.add(format!(
                "{name}: {shown} is a trunk. NexMap keeps that with a link, and there is none at this port yet. Paste this again once there is."
            )),
            _ => plan.left_out.add(format!(
                "{name}: {shown}{more} are trunks. NexMap keeps that with the links, and there are none at these ports yet. Paste this again once there are."
            )),
        }
    }
}

fn link_label(a: &str, port_a: &Option<(Id, String)>, b: &str, port_b: &Option<(Id, String)>) -> String {
    let end = |name: &str, port: &Option<(Id, String)>| match port {
        Some((_, port)) => format!("{name} {port}"),
        None => name.to_owned(),
    };
    format!("{} ↔ {}", end(a, port_a), end(b, port_b))
}
