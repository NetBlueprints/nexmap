//! Every line of the network diagram against every run of cable, with a way to
//! settle each one that does not agree.

use std::collections::{HashMap, HashSet};

use nexmap_engine::{LengthUnit, fit};
use nexmap_model::{Document, Id, Link, PortRef};

use crate::{
    Fleet,
    cabling::{ConnectError, connect},
    gear::{belongs_on_diagram, home_layer, is_parked},
    patching::plan_patches,
    schedules::Scope,
    trace::{Carries, Circuit, Comparison, Missing, Wiring, compare_with_diagram},
};

/// How the drawing and the cabling stand to each other on one line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    /// Drawn, with no cable behind it.
    NotPatched,
    /// Drawn on other ports than the ones the cable is in.
    OtherPorts,
    /// Cabled, and missing from the diagram.
    NotDrawn,
    /// A cable that does not reach a device at both ends.
    Loose,
    Agrees,
    /// A run to a wall outlet that nothing is plugged into.
    Unplugged,
    /// Drawn, with an end that is not in a rack. There is no cabling to compare.
    NotRacked,
    /// A power run. A network diagram never shows those.
    Power,
    /// A console or USB cable, which it never shows either.
    Console,
}

impl State {
    pub fn label(self) -> &'static str {
        match self {
            Self::NotPatched => "Not patched",
            Self::OtherPorts => "Other ports",
            Self::NotDrawn => "Not drawn",
            Self::Loose => "Goes nowhere",
            Self::Agrees => "Agrees",
            Self::Unplugged => "Nothing plugged in",
            Self::NotRacked => "Not in a rack",
            Self::Power => "Power",
            Self::Console => "Console or USB",
        }
    }

    /// Whether somebody has something to decide.
    pub fn is_open(self) -> bool {
        matches!(self, Self::NotPatched | Self::OtherPorts | Self::NotDrawn | Self::Loose)
    }
}

/// A change that settles a line.
#[derive(Clone, Debug, PartialEq)]
pub enum Settle {
    /// Add a cable between two ports.
    Patch {
        a: PortRef,
        b: PortRef,
        label: String,
    },
    /// Draw the run on the diagram.
    Draw(Box<Link>),
    /// Move the link's ends to the ports its cable is in.
    UsePorts {
        link: Id,
        source: PortRef,
        target: PortRef,
    },
    RemoveLink(Id),
    RemoveCable(Id),
}

impl Settle {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Patch { .. } => "Patch",
            Self::Draw(_) => "Draw",
            Self::UsePorts { .. } => "Use these ports",
            Self::RemoveLink(_) => "Remove link",
            Self::RemoveCable(_) => "Remove cable",
        }
    }

    /// Makes the change. An error says why it could not be made.
    pub fn apply(&self, document: &mut Document, colour: &str, unit: LengthUnit) -> Result<(), SettleError> {
        match self {
            Self::Patch { a, b, label } => {
                let id = connect(document, a.clone(), b.clone(), colour, unit)?;
                document.rack_cables.update(id.as_str(), |c| c.label = Some(label.clone()));
                Ok(())
            }
            Self::Draw(link) => {
                let there = [&link.source_id, &link.target_id];
                if !there.iter().all(|id| document.devices.contains(id.as_str())) {
                    return Err(SettleError::Gone);
                }
                let layer = home_layer(document);
                let known = document.layers.contains(link.layer_id.as_str());
                let layer_id = if known { link.layer_id.clone() } else { layer };
                let mut link = Link { id: Id::new(), layer_id, ..(**link).clone() };
                fit::loosen(document, &mut link);
                document.links.insert(link);
                Ok(())
            }
            Self::UsePorts { link, source, target } => {
                fit::check_ports(document, source, target).map_err(ConnectError::from)?;
                let name = |at: &PortRef| {
                    let device = document.devices.get(at.device_id.as_str())?;
                    Some(device.interface(at.iface_id.as_str())?.name.clone())
                };
                let (from, to) = (name(source), name(target));
                document
                    .links
                    .update(link.as_str(), |l| {
                        l.source_iface_id = Some(source.iface_id.clone());
                        l.target_iface_id = Some(target.iface_id.clone());
                        (l.source_interface, l.target_interface) = (from, to);
                    })
                    .ok_or(SettleError::Gone)
            }
            Self::RemoveLink(id) => document.links.remove(id.as_str()).map(|_| ()).ok_or(SettleError::Gone),
            Self::RemoveCable(id) => {
                document.rack_cables.remove(id.as_str()).map(|_| ()).ok_or(SettleError::Gone)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum SettleError {
    #[error("That is no longer in the design. The list has been brought up to date.")]
    Gone,
    #[error(transparent)]
    Ports(#[from] ConnectError),
}

/// One link, one run, or both.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub state: State,
    /// "sw-01 Gi1/0/1", or just the device when the link names no port.
    pub from: String,
    pub to: String,
    /// What is behind it, or why it cannot be settled at a press.
    pub detail: String,
    pub link: Option<Id>,
    pub cables: Vec<Id>,
    /// The best way to settle it first.
    pub ways: Vec<Settle>,
}

/// Lists every link and every run, what needs a decision first.
pub fn lines(document: &Document, scope: Scope) -> Vec<Line> {
    let fleet = Fleet::new(document);
    let found = compare_with_diagram(document);
    let plan = plan_patches(document, LengthUnit::default());
    let patches: HashMap<&Id, &crate::patching::Patch> = plan.patches.iter().map(|p| (&p.link, p)).collect();
    let conflicts: HashMap<&Id, String> = plan.conflicts.iter().map(|c| (&c.link, c.to_string())).collect();
    let misfits: HashMap<&Id, String> =
        plan.misfits.iter().map(|(link, why)| (link, why.to_string())).collect();
    let short: HashSet<&Id> = plan.out_of_ports.iter().map(|(id, _)| id).collect();
    let in_scope = |ids: &[&Id]| match scope {
        Scope::All => true,
        _ => ids.iter().any(|id| {
            fleet.device(id).is_some_and(|d| d.rack_id.as_ref().is_some_and(|r| scope.covers(document, r)))
        }),
    };
    let name = |id: &Id| document.devices.get(id.as_str()).map_or("A missing device", |d| d.name.as_str());
    let port = |at: &PortRef| {
        let port =
            document.devices.get(at.device_id.as_str()).and_then(|d| d.interface(at.iface_id.as_str()));
        port.map_or_else(|| name(&at.device_id).to_owned(), |p| format!("{} {}", name(&at.device_id), p.name))
    };
    let end = |device: &Id, iface: &Option<Id>, label: &Option<String>| {
        let at = iface.as_ref().map(|i| PortRef { device_id: device.clone(), iface_id: i.clone() });
        let known = at.filter(|at| {
            document.devices.get(device.as_str()).is_some_and(|d| d.interface(at.iface_id.as_str()).is_some())
        });
        match (known, label.as_deref().map(str::trim).filter(|l| !l.is_empty())) {
            (Some(at), _) => port(&at),
            (None, Some(label)) => format!("{} {label}", name(device)),
            (None, None) => name(device).to_owned(),
        }
    };
    let ends = |link: &Link| {
        (
            end(&link.source_id, &link.source_iface_id, &link.source_interface),
            end(&link.target_id, &link.target_iface_id, &link.target_interface),
        )
    };
    let through = |run: &Circuit| match run.cables.len() {
        1 => "1 cable".to_owned(),
        n => {
            let ends = run.cables.iter().filter_map(|id| document.rack_cables.get(id.as_str()));
            let is_outlet = |at: &&PortRef| {
                document.devices.get(at.device_id.as_str()).is_some_and(|d| d.device_type.is_wall_outlet())
            };
            // A run comes to each of them by one cable and leaves it by another.
            let outlets = ends.flat_map(|c| [&c.a_end, &c.b_end]).filter(is_outlet).count() / 2;
            let panels = (run.hops.saturating_sub(2) / 2).saturating_sub(outlets);
            let passed = [(panels, "panel"), (outlets, "outlet")].into_iter().filter(|(n, _)| *n > 0);
            let passed: Vec<_> = passed.map(|(n, what)| crate::gear::plural(n, what)).collect();
            format!("{n} cables, through {}", passed.join(" and "))
        }
    };

    let mut out = Vec::new();
    let Comparison { cabled, not_cabled, not_drawn, power, unplugged, .. } = &found;
    let pair = |a: &'_ Id, b: &'_ Id| if a <= b { (a.clone(), b.clone()) } else { (b.clone(), a.clone()) };
    let mut by_pair: HashMap<(Id, Id), Vec<usize>> = HashMap::new();
    for (i, run) in not_drawn.iter().enumerate().rev() {
        by_pair.entry(pair(&run.a.device_id, &run.b.device_id)).or_default().push(i);
    }
    let mut spoken_for = vec![false; not_drawn.len()];

    for (id, why) in not_cabled {
        let Some(link) = document.links.get(id.as_str()) else { continue };
        let (from, to) = ends(link);
        let run = by_pair.get_mut(&pair(&link.source_id, &link.target_id)).and_then(Vec::pop);
        let mut line = Line {
            state: State::NotPatched,
            from,
            to,
            detail: String::new(),
            link: Some(id.clone()),
            cables: Vec::new(),
            ways: Vec::new(),
        };
        if let Some(i) = run {
            spoken_for[i] = true;
            let run = &not_drawn[i];
            let (source, target) =
                if run.a.device_id == link.source_id { (&run.a, &run.b) } else { (&run.b, &run.a) };
            line.state = State::OtherPorts;
            line.detail = format!("The cable is in {} and {}.", port(source), port(target));
            line.cables.clone_from(&run.cables);
            line.ways.push(Settle::UsePorts {
                link: id.clone(),
                source: source.clone(),
                target: target.clone(),
            });
        } else if let Some(patch) = patches.get(id) {
            line.detail = match why {
                Missing::NoCable => "Neither end has a cable.".into(),
                Missing::Incomplete => "There are cables here, but none joins these two.".into(),
            };
            let (a, b, label) = (patch.a.clone(), patch.b.clone(), patch.label.clone());
            line.ways.push(Settle::Patch { a, b, label });
        } else {
            line.detail = conflicts.get(id).or(misfits.get(id)).cloned().unwrap_or_else(|| {
                let full = [&link.source_id, &link.target_id].into_iter().find(|d| short.contains(*d));
                full.map_or("No cable joins these two.".into(), |d| format!("{} has no free port.", name(d)))
            });
        }
        line.ways.push(Settle::RemoveLink(id.clone()));
        if in_scope(&[&link.source_id, &link.target_id]) {
            out.push(line);
        }
    }

    for (run, _) in not_drawn.iter().zip(&spoken_for).filter(|(_, spoken)| !**spoken) {
        if !in_scope(&[&run.a.device_id, &run.b.device_id]) {
            continue;
        }
        let device = |at: &PortRef| document.devices.get(at.device_id.as_str());
        let hidden = [&run.a, &run.b].into_iter().find(|at| device(at).is_none_or(is_parked));
        let (mut ways, mut detail) = (Vec::new(), through(run));
        match (hidden, device(&run.a), device(&run.b)) {
            (None, Some(a), Some(b)) => {
                let own = |d: &nexmap_model::Device, at: &PortRef| d.interface(at.iface_id.as_str()).cloned();
                let (from, to) = (own(a, &run.a), own(b, &run.b));
                let speed = |p: &Option<nexmap_model::Interface>| p.as_ref().and_then(|p| p.speed.clone());
                ways.push(Settle::Draw(Box::new(Link {
                    source_iface_id: Some(run.a.iface_id.clone()),
                    target_iface_id: Some(run.b.iface_id.clone()),
                    bandwidth: speed(&from).filter(|s| Some(s) == speed(&to).as_ref()),
                    source_interface: from.map(|p| p.name),
                    target_interface: to.map(|p| p.name),
                    ..Link::new(a.id.clone(), b.id.clone(), a.layer_id.clone())
                })));
            }
            (Some(at), ..) => {
                let kept = device(at).is_some_and(|d| !belongs_on_diagram(d));
                let name = name(&at.device_id);
                detail = if kept {
                    format!("{name} stays in the rack, so it is not drawn.")
                } else {
                    format!("{name} is not on the diagram yet. Add the rack gear to it first.")
                };
            }
            _ => {}
        }
        if let [only] = run.cables.as_slice() {
            ways.push(Settle::RemoveCable(only.clone()));
        }
        out.push(Line {
            state: State::NotDrawn,
            from: port(&run.a),
            to: port(&run.b),
            detail,
            link: None,
            cables: run.cables.clone(),
            ways,
        });
    }

    let runs = cabled.iter().map(|(_, run)| run).chain(not_drawn).chain(power).chain(unplugged);
    let in_a_run: HashSet<&Id> = runs.flat_map(|run| &run.cables).collect();
    let wiring = Wiring::new(document);
    for cable in document.rack_cables.iter().filter(|c| !in_a_run.contains(&c.id)) {
        if in_scope(&[&cable.a_end.device_id, &cable.b_end.device_id]) {
            out.push(Line {
                state: State::Loose,
                from: port(&cable.a_end),
                to: port(&cable.b_end),
                detail: "The run stops before it reaches a device at both ends.".into(),
                link: None,
                cables: vec![cable.id.clone()],
                // What goes to an outlet is in the wall, and nobody means to take it out.
                ways: match wiring.has_outlet(cable) {
                    true => Vec::new(),
                    false => vec![Settle::RemoveCable(cable.id.clone())],
                },
            });
        }
    }
    for run in unplugged.iter().filter(|r| in_scope(&[&r.a.device_id, &r.b.device_id])) {
        out.push(Line {
            state: State::Unplugged,
            from: port(&run.a),
            to: port(&run.b),
            detail: format!("Ends at outlet {}, nothing plugged in.", name(&run.b.device_id)),
            link: None,
            cables: run.cables.clone(),
            ways: Vec::new(),
        });
    }

    for (id, run) in cabled {
        let Some(link) = document.links.get(id.as_str()) else { continue };
        if in_scope(&[&link.source_id, &link.target_id]) {
            out.push(Line {
                state: State::Agrees,
                from: port(&run.a),
                to: port(&run.b),
                detail: through(run),
                link: Some(id.clone()),
                cables: run.cables.clone(),
                ways: Vec::new(),
            });
        }
    }
    let racked = |id: &Id| fleet.device(id).is_some_and(|d| fleet.is_mounted(d));
    let told: HashSet<&Id> =
        cabled.iter().map(|(id, _)| id).chain(not_cabled.iter().map(|(id, _)| id)).collect();
    let away = |l: &&Link| !(racked(&l.source_id) && racked(&l.target_id)) && !told.contains(&l.id);
    for link in document.links.iter().filter(away) {
        // One rack's list holds only what touches it.
        if in_scope(&[&link.source_id, &link.target_id]) {
            let (from, to) = ends(link);
            let away = if racked(&link.source_id) { &link.target_id } else { &link.source_id };
            out.push(Line {
                state: State::NotRacked,
                from,
                to,
                detail: format!("{} is not in a rack.", name(away)),
                link: Some(link.id.clone()),
                cables: Vec::new(),
                ways: Vec::new(),
            });
        }
    }
    for run in power.iter().filter(|r| in_scope(&[&r.a.device_id, &r.b.device_id])) {
        out.push(Line {
            state: if run.carries == Carries::Power { State::Power } else { State::Console },
            from: port(&run.a),
            to: port(&run.b),
            detail: match run.carries {
                Carries::Power => "A network diagram does not show power.",
                _ => "A network diagram does not show these.",
            }
            .into(),
            link: None,
            cables: run.cables.clone(),
            ways: Vec::new(),
        });
    }
    out.sort_by_key(|l| l.state);
    out
}

#[cfg(test)]
mod tests {
    use nexmap_model::{Device, DeviceType::*, RackCable};

    use super::*;
    use crate::testing::*;

    fn site(links: Vec<Link>, cables: Vec<RackCable>) -> Document {
        let gear: Vec<Device> = [("a", Switch), ("b", Switch), ("c", Server)]
            .into_iter()
            .enumerate()
            .map(|(i, (id, kind))| with_ports(racked(id, kind, i as i32 + 1, 1), 3))
            .chain([with_ports(device("away", Server), 1), with_ports(racked("ups", Ups, 9, 1), 2)])
            .collect();
        let mut doc = document([rack("r1", 12)], gear, cables);
        doc.links.extend(links);
        doc
    }
    fn named(link: Link, a: &str, b: &str) -> Link {
        Link { source_iface_id: Some(a.into()), target_iface_id: Some(b.into()), ..link }
    }
    fn states(doc: &Document) -> Vec<State> {
        lines(doc, Scope::All).iter().map(|l| l.state).collect()
    }
    /// Settles the first open line in its best way, until none is left.
    fn settle_all(doc: &mut Document) -> usize {
        let mut count = 0;
        while let Some(line) = lines(doc, Scope::All).into_iter().find(|l| l.state.is_open()) {
            line.ways[0].apply(doc, "#dc2626", LengthUnit::Feet).unwrap();
            count += 1;
            assert!(count < 50, "each one settles something");
        }
        count
    }

    #[test]
    fn every_kind_of_line_is_listed_with_what_is_open_first() {
        let doc = site(
            vec![
                link("agrees", "a", "b"),
                link("bare", "b", "c"),
                link("off", "a", "away"),
                named(link("moved", "a", "c"), "a-0", "c-0"),
            ],
            vec![
                cable("1", ("a", "a-1"), ("b", "b-1")),
                cable("2", ("a", "a-2"), ("c", "c-2")),
                cable("3", ("ups", "ups-0"), ("c", "c-1")),
                cable("4", ("ghost", "x"), ("b", "b-2")),
            ],
        );
        use State::*;
        assert_eq!(states(&doc), [NotPatched, OtherPorts, Loose, Agrees, NotRacked, Power]);
        let all = lines(&doc, Scope::All);
        assert_eq!(
            (all[1].from.as_str(), all[1].detail.as_str()),
            ("a a-0", "The cable is in a a-2 and c c-2.")
        );
        assert!(lines(&doc, Scope::Rack("elsewhere")).is_empty());
    }

    #[test]
    fn what_is_cabled_outside_the_racks_is_listed_once() {
        let mut doc = site(vec![link("l", "a", "away")], vec![cable("1", ("a", "a-0"), ("away", "away-0"))]);
        assert_eq!(states(&doc), [State::Agrees]);
        assert!(crate::onto_diagram::plan(&doc).is_empty(), "and is not drawn again");
        doc.links.update("l", |l| *l = named(l.clone(), "a-1", "away-0"));
        assert_eq!(states(&doc), [State::OtherPorts]);
        assert_eq!((settle_all(&mut doc), doc.links.len()), (1, 1));
    }

    #[test]
    fn every_open_line_can_be_settled_until_the_two_agree() {
        let mut doc = site(
            vec![link("bare", "a", "b"), named(link("moved", "a", "c"), "a-0", "c-0")],
            vec![cable("2", ("a", "a-2"), ("c", "c-2")), cable("5", ("b", "b-1"), ("c", "c-1"))],
        );
        assert_eq!(settle_all(&mut doc), 3);
        assert!(states(&doc).iter().all(|s| !s.is_open()));
        assert_eq!((doc.links.len(), doc.rack_cables.len()), (3, 3));
        let moved = doc.links.get("moved").unwrap();
        assert_eq!(
            (moved.source_iface_id.as_ref(), moved.target_interface.as_deref()),
            (Some(&"a-2".into()), Some("c-2"))
        );
        let new = doc.rack_cables.at(2).unwrap();
        assert_eq!((new.color.as_str(), new.label.as_deref()), ("#dc2626", Some("P-001")));
    }

    #[test]
    fn what_cannot_be_settled_at_a_press_says_why() {
        let mut doc = site(vec![], vec![cable("1", ("a", "a-0"), ("b", "b-0"))]);
        doc.devices.update("b", |d| (d.x, d.y) = (crate::gear::PARKED, crate::gear::PARKED));
        let line = &lines(&doc, Scope::All)[0];
        assert_eq!(line.detail, "b is not on the diagram yet. Add the rack gear to it first.");
        assert_eq!(line.ways, [Settle::RemoveCable("1".into())]);

        let taken = named(link("l", "a", "c"), "a-0", "c-0");
        doc.links.insert(taken);
        let line = &lines(&doc, Scope::All)[0];
        assert_eq!(line.detail, "a port a-0 is already used by another cable.");
        assert_eq!(line.ways, [Settle::RemoveLink("l".into())]);
        assert_eq!(
            Settle::RemoveLink("gone".into()).apply(&mut doc, "", LengthUnit::Feet),
            Err(SettleError::Gone)
        );
    }
}
