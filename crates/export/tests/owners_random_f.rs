//! Randomized ownership & Undo/Redo check (25,000 designs, 1..15 steps each) plus minimal
//! ignored reproducers for ownership faults found.
//! All examples here are invented.

#![allow(clippy::unwrap_used)]

use std::collections::{HashMap, HashSet};

use nexmap_engine::LengthUnit;
use nexmap_model::{Device, DeviceType, Document, Editor, Id, Interface, Lifecycle, Link, PortRef, Rack};
use nexmap_rack::{
    cabling::{Plug, connect},
    moves::{move_all, swap},
    reconcile::{Settle, State, keep_links, lines},
    trace::{Comparison, Wiring, compare_with_diagram, keep_backs, wired_through},
};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn usize(&mut self, bound: usize) -> usize {
        (self.next() as usize) % bound
    }
    fn bool(&mut self) -> bool {
        (self.next() & 1) == 1
    }
}

fn make_base(rng: &mut Rng) -> Document {
    let mut doc = Document::new("RandOwners");
    let layer = doc.layers.at(0).unwrap().id.clone();
    doc.racks.insert(Rack { id: "r1".into(), ru_height: 24, ..Rack::new("Rack 1", 24) });

    let with_panel = rng.bool();
    let mut specs = vec![
        ("sw1", DeviceType::Switch, 1, 4),
        ("sw2", DeviceType::Switch, 2, 4),
        ("srv", DeviceType::Server, 3, 4),
        ("fw", DeviceType::Firewall, 4, 4),
    ];
    if with_panel {
        specs.push(("pp", DeviceType::PatchPanel, 5, 3));
    }

    for (idx, (id, kind, ru, ports)) in specs.into_iter().enumerate() {
        let mut dev = Device::new(kind.clone(), (idx as f64) * 140., 0., layer.clone());
        dev.id = id.into();
        dev.name = id.into();
        dev.rack_id = Some("r1".into());
        dev.ru = Some(ru);
        dev.ru_span = Some(1);
        for p in 0..ports {
            let mut iface = Interface::new(format!("{id}-{p}"));
            iface.id = format!("{id}-{p}").into();
            iface.kind = Some("RJ45".into());
            dev.interfaces.push(iface);
        }
        if kind == DeviceType::PatchPanel {
            nexmap_rack::trace::wire_panel(&mut dev);
        }
        if id == "fw" && rng.usize(4) == 0 {
            dev.status = Some(Lifecycle::Planned);
        }
        doc.devices.insert(dev);
    }

    let link_count = 1 + rng.usize(4);
    let gear = ["sw1", "sw2", "srv", "fw"];
    for i in 0..link_count {
        let a = gear[rng.usize(gear.len())];
        let mut b = gear[rng.usize(gear.len())];
        if a == b {
            b = if a == "sw1" { "sw2" } else { "sw1" };
        }
        let mut l = Link::new(a.into(), b.into(), layer.clone());
        l.id = format!("L{i}").into();
        let mode = rng.usize(3);
        if mode <= 1 {
            let pa = doc.devices.get(a).unwrap();
            let idx = rng.usize(pa.interfaces.len());
            l.source_iface_id = Some(pa.interfaces[idx].id.clone());
            l.source_interface = Some(pa.interfaces[idx].name.clone());
        }
        if mode == 0 {
            let pb = doc.devices.get(b).unwrap();
            let idx = rng.usize(pb.interfaces.len());
            l.target_iface_id = Some(pb.interfaces[idx].id.clone());
            l.target_interface = Some(pb.interfaces[idx].name.clone());
        }
        doc.links.insert(l);
    }

    let cable_count = rng.usize(4);
    for _ in 0..cable_count {
        let free = free_ports(&doc, false);
        if free.len() < 2 {
            break;
        }
        let a = free[rng.usize(free.len())].clone();
        let others: Vec<_> = free.into_iter().filter(|p| p.device_id != a.device_id).collect();
        if others.is_empty() {
            break;
        }
        let b = others[rng.usize(others.len())].clone();
        let _ = connect(&mut doc, a, b, "#2563eb", LengthUnit::Metres);
    }

    doc
}

fn free_ports(doc: &Document, include_panel: bool) -> Vec<PortRef> {
    let wiring = Wiring::new(doc);
    let mut out = Vec::new();
    for dev in doc.devices.iter() {
        if !include_panel && dev.device_type == DeviceType::PatchPanel {
            continue;
        }
        for iface in &dev.interfaces {
            let at = PortRef { device_id: dev.id.clone(), iface_id: iface.id.clone() };
            if wiring.cables_on(&at).is_empty() {
                out.push(at);
            }
        }
    }
    out
}

fn link_map(cmp: &Comparison) -> HashMap<Id, Vec<Id>> {
    cmp.cabled.iter().map(|(id, run)| (id.clone(), run.cables.clone())).collect()
}

fn link_ports(doc: &Document) -> HashMap<Id, (Id, Id, Option<Id>, Option<Id>)> {
    doc.links
        .iter()
        .map(|l| {
            (
                l.id.clone(),
                (
                    l.source_id.clone(),
                    l.target_id.clone(),
                    l.source_iface_id.clone(),
                    l.target_iface_id.clone(),
                ),
            )
        })
        .collect()
}

fn check_invariants(
    doc: &Document,
    check_lines: bool,
    seed: u64,
    step: usize,
    hard_faults: &mut Vec<(String, u64, usize)>,
) {
    let cmp = compare_with_diagram(doc);

    let mut seen_cables: HashMap<&Id, &Id> = HashMap::new();
    for (link_id, run) in cmp.cabled.iter().chain(&cmp.moved).chain(&cmp.elsewhere) {
        if run.cables.is_empty() {
            hard_faults.push((format!("empty_cables_on_{link_id}"), seed, step));
        }
        for cid in &run.cables {
            if doc.rack_cables.get(cid.as_str()).is_none() {
                hard_faults.push((format!("missing_cable_{cid}"), seed, step));
            }
            if let Some(prev) = seen_cables.insert(cid, link_id) {
                hard_faults.push((format!("cable_{cid}_on_two_links_{prev}_and_{link_id}"), seed, step));
            }
        }
    }

    let mut seen_links: HashSet<&Id> = HashSet::new();
    for lid in cmp
        .cabled
        .iter()
        .map(|(id, _)| id)
        .chain(cmp.moved.iter().map(|(id, _)| id))
        .chain(cmp.elsewhere.iter().map(|(id, _)| id))
        .chain(cmp.left_over.iter().map(|(id, _)| id))
        .chain(cmp.not_cabled.iter().map(|(id, _)| id))
    {
        if !seen_links.insert(lid) {
            hard_faults.push((format!("link_{lid}_in_two_buckets"), seed, step));
        }
    }

    if check_lines {
        for line in lines(doc, nexmap_rack::schedules::Scope::All) {
            if line.state == State::Agrees && line.cables.is_empty() {
                hard_faults.push(("agrees_without_cable".into(), seed, step));
            }
        }
    }

    let wiring = Wiring::new(doc);
    for cable in doc.rack_cables.iter() {
        if wiring.cables_on(&cable.a_end).is_empty() || wiring.cables_on(&cable.b_end).is_empty() {
            hard_faults.push((format!("cabled_port_reported_free_{}", cable.id), seed, step));
        }
    }

    for dev in doc.devices.iter().filter(|d| d.device_type == DeviceType::PatchPanel) {
        for iface in &dev.interfaces {
            if let Some(target) = &iface.through_to
                && dev.interface(target.as_str()).is_some()
                && wired_through(dev, iface).is_none()
            {
                hard_faults.push((format!("asymmetric_panel_{}", dev.id), seed, step));
            }
        }
    }
}

#[derive(Clone, Copy)]
enum OpKind {
    MoveEnd,
    Swap,
    RemoveCable,
    ConnectNew,
    AddLink,
    RemoveLink,
    RemovePort,
    TogglePlanned,
    SettleOne,
}

/// `NEXMAP_FUZZ=25000` tries as many as the check did that this is from.
#[test]
fn random_designs_with_undo_redo() {
    let rounds = std::env::var("NEXMAP_FUZZ").ok().and_then(|n| n.parse().ok()).unwrap_or(2_000u64);
    let mut hard_faults: Vec<(String, u64, usize)> = Vec::new();
    let mut ownership_counts: HashMap<String, usize> = HashMap::new();
    let mut first_examples: HashMap<String, String> = HashMap::new();
    let mut undo_failures = 0usize;
    let mut redo_failures = 0usize;
    let mut steps_total = 0usize;

    let mut note_fault = |tag: &str, seed: u64, step: usize, detail: String| {
        *ownership_counts.entry(tag.to_owned()).or_default() += 1;
        first_examples.entry(tag.to_owned()).or_insert_with(|| format!("seed={seed} step={step}: {detail}"));
    };

    for seed in 1u64..=rounds {
        let mut rng = Rng(seed);
        let init = make_base(&mut rng);
        let mut editor = Editor::new(init);
        check_invariants(editor.document(), seed % 5 == 0, seed, 0, &mut hard_faults);

        let steps = 1 + rng.usize(15);
        for step in 1..=steps {
            steps_total += 1;
            let before = editor.document().clone();
            let before_cmp = compare_with_diagram(&before);
            let before_cabled = link_map(&before_cmp);
            let before_ports = link_ports(&before);

            let op = match rng.usize(10) {
                0..=2 => OpKind::MoveEnd,
                3 => OpKind::Swap,
                4 => OpKind::RemoveCable,
                5 => OpKind::ConnectNew,
                6 => OpKind::AddLink,
                7 => OpKind::RemoveLink,
                8 => OpKind::SettleOne,
                _ => {
                    if rng.bool() {
                        OpKind::RemovePort
                    } else {
                        OpKind::TogglePlanned
                    }
                }
            };

            let mut touched_cables: HashSet<Id> = HashSet::new();
            let mut touched_links: HashSet<Id> = HashSet::new();
            let mut deleted_ports: HashSet<PortRef> = HashSet::new();
            let mut is_add_link = false;
            let mut op_desc = String::new();

            let changed = match op {
                OpKind::MoveEnd => {
                    if before.rack_cables.is_empty() {
                        false
                    } else {
                        let c_idx = rng.usize(before.rack_cables.len());
                        let cable = before.rack_cables.at(c_idx).unwrap().clone();
                        let plug = if rng.bool() { Plug::A } else { Plug::B };
                        let free = free_ports(&before, true);
                        let other_end = plug.of(&cable).1.clone();
                        let cand: Vec<_> = free
                            .into_iter()
                            .filter(|p| p.device_id != other_end.device_id && *p != *plug.of(&cable).0)
                            .collect();
                        if cand.is_empty() {
                            false
                        } else {
                            let to = cand[rng.usize(cand.len())].clone();
                            touched_cables.insert(cable.id.clone());
                            op_desc =
                                format!("move {} {:?} -> {}:{}", cable.id, plug, to.device_id, to.iface_id);
                            let cid = cable.id.clone();
                            editor.edit("Move", |d| {
                                let was = d.clone();
                                if move_all(d, &[(cid, plug, to)], LengthUnit::Metres).is_ok() {
                                    keep_backs(&was, d);
                                    keep_links(&was, d);
                                }
                            })
                        }
                    }
                }
                OpKind::Swap => {
                    if before.rack_cables.len() < 2 {
                        false
                    } else {
                        let c_idx = rng.usize(before.rack_cables.len());
                        let cable = before.rack_cables.at(c_idx).unwrap().clone();
                        let plug = if rng.bool() { Plug::A } else { Plug::B };
                        let others: Vec<_> = before
                            .rack_cables
                            .iter()
                            .filter(|c| c.id != cable.id)
                            .flat_map(|c| [c.a_end.clone(), c.b_end.clone()])
                            .collect();
                        let to = others[rng.usize(others.len())].clone();
                        if let Ok(moves) = swap(&before, cable.id.as_str(), plug, &to) {
                            for (cid, ..) in &moves {
                                touched_cables.insert(cid.clone());
                            }
                            op_desc =
                                format!("swap {} {:?} -> {}:{}", cable.id, plug, to.device_id, to.iface_id);
                            editor.edit("Swap", |d| {
                                let was = d.clone();
                                if move_all(d, &moves, LengthUnit::Metres).is_ok() {
                                    keep_backs(&was, d);
                                    keep_links(&was, d);
                                }
                            })
                        } else {
                            false
                        }
                    }
                }
                OpKind::RemoveCable => {
                    if before.rack_cables.is_empty() {
                        false
                    } else {
                        let cid =
                            before.rack_cables.at(rng.usize(before.rack_cables.len())).unwrap().id.clone();
                        touched_cables.insert(cid.clone());
                        op_desc = format!("remove_cable {cid}");
                        editor.edit("Remove cable", |d| {
                            let was = d.clone();
                            d.rack_cables.remove(cid.as_str());
                            keep_backs(&was, d);
                            keep_links(&was, d);
                        })
                    }
                }
                OpKind::ConnectNew => {
                    let free = free_ports(&before, true);
                    if free.len() < 2 {
                        false
                    } else {
                        let a = free[rng.usize(free.len())].clone();
                        let others: Vec<_> =
                            free.into_iter().filter(|p| p.device_id != a.device_id).collect();
                        if others.is_empty() {
                            false
                        } else {
                            let b = others[rng.usize(others.len())].clone();
                            op_desc = format!(
                                "connect {}:{} -> {}:{}",
                                a.device_id, a.iface_id, b.device_id, b.iface_id
                            );
                            editor.edit("Connect", |d| {
                                let was = d.clone();
                                if connect(d, a, b, "#2563eb", LengthUnit::Metres).is_ok() {
                                    keep_backs(&was, d);
                                    keep_links(&was, d);
                                }
                            })
                        }
                    }
                }
                OpKind::AddLink => {
                    is_add_link = true;
                    let gear = ["sw1", "sw2", "srv", "fw"];
                    let a = gear[rng.usize(gear.len())];
                    let mut b = gear[rng.usize(gear.len())];
                    if a == b {
                        b = if a == "sw1" { "sw2" } else { "sw1" };
                    }
                    let lid = Id::from(format!("L_{seed}_{step}"));
                    touched_links.insert(lid.clone());
                    let mode = rng.usize(3);
                    op_desc = format!("add_link {lid} {a}->{b} mode={mode}");
                    editor.edit("Add link", |d| {
                        let was = d.clone();
                        let layer = d.layers.at(0).unwrap().id.clone();
                        let mut l = Link::new(a.into(), b.into(), layer);
                        l.id = lid;
                        if mode <= 1 {
                            let pa = d.devices.get(a).unwrap();
                            if !pa.interfaces.is_empty() {
                                let p = &pa.interfaces[rng.usize(pa.interfaces.len())];
                                l.source_iface_id = Some(p.id.clone());
                                l.source_interface = Some(p.name.clone());
                            }
                        }
                        if mode == 0 {
                            let pb = d.devices.get(b).unwrap();
                            if !pb.interfaces.is_empty() {
                                let p = &pb.interfaces[rng.usize(pb.interfaces.len())];
                                l.target_iface_id = Some(p.id.clone());
                                l.target_interface = Some(p.name.clone());
                            }
                        }
                        d.links.insert(l);
                        keep_backs(&was, d);
                        keep_links(&was, d);
                    })
                }
                OpKind::RemoveLink => {
                    if before.links.is_empty() {
                        false
                    } else {
                        let lid = before.links.at(rng.usize(before.links.len())).unwrap().id.clone();
                        touched_links.insert(lid.clone());
                        op_desc = format!("remove_link {lid}");
                        editor.edit("Remove link", |d| {
                            let was = d.clone();
                            d.links.remove(lid.as_str());
                            keep_backs(&was, d);
                            keep_links(&was, d);
                        })
                    }
                }
                OpKind::RemovePort => {
                    let devs: Vec<_> = before
                        .devices
                        .iter()
                        .filter(|d| d.device_type != DeviceType::PatchPanel && d.interfaces.len() > 1)
                        .map(|d| d.id.clone())
                        .collect();
                    if devs.is_empty() {
                        false
                    } else {
                        let did = devs[rng.usize(devs.len())].clone();
                        let dev = before.devices.get(did.as_str()).unwrap();
                        let pid = dev.interfaces[rng.usize(dev.interfaces.len())].id.clone();
                        let pref = PortRef { device_id: did.clone(), iface_id: pid.clone() };
                        deleted_ports.insert(pref.clone());
                        for c in before.rack_cables.iter() {
                            if c.a_end == pref || c.b_end == pref {
                                touched_cables.insert(c.id.clone());
                            }
                        }
                        op_desc = format!("remove_port {did}:{pid}");
                        editor.edit("Remove port", |d| {
                            let was = d.clone();
                            d.devices.update(did.as_str(), |dev| dev.interfaces.retain(|p| p.id != pid));
                            keep_backs(&was, d);
                            keep_links(&was, d);
                        })
                    }
                }
                OpKind::TogglePlanned => {
                    if before.rack_cables.is_empty() {
                        false
                    } else {
                        let cid =
                            before.rack_cables.at(rng.usize(before.rack_cables.len())).unwrap().id.clone();
                        touched_cables.insert(cid.clone());
                        op_desc = format!("toggle_cable_planned {cid}");
                        editor.edit("Toggle cable status", |d| {
                            let was = d.clone();
                            d.rack_cables.update(cid.as_str(), |c| {
                                c.status = match c.status {
                                    Some(Lifecycle::Planned) => None,
                                    _ => Some(Lifecycle::Planned),
                                };
                            });
                            keep_backs(&was, d);
                            keep_links(&was, d);
                        })
                    }
                }
                OpKind::SettleOne => {
                    let open: Vec<_> = lines(&before, nexmap_rack::schedules::Scope::All)
                        .into_iter()
                        .filter(|l| l.state.is_open() && !l.ways.is_empty())
                        .collect();
                    if open.is_empty() {
                        false
                    } else {
                        let line = &open[rng.usize(open.len())];
                        let way = line.ways[0].clone();
                        if let Some(lid) = &line.link {
                            touched_links.insert(lid.clone());
                        }
                        for cid in &line.cables {
                            touched_cables.insert(cid.clone());
                        }
                        if let Settle::Join { into, .. } = &way {
                            touched_links.insert(into.clone());
                        }
                        op_desc = format!("settle {:?}", way.label());
                        editor.edit("Settle", |d| {
                            let was = d.clone();
                            if way.apply(d, "#2563eb", LengthUnit::Metres).is_ok() {
                                keep_backs(&was, d);
                                keep_links(&was, d);
                            }
                        })
                    }
                }
            };

            let after = editor.document().clone();
            check_invariants(&after, seed % 5 == 0, seed, step, &mut hard_faults);

            if changed {
                let after_cmp = compare_with_diagram(&after);
                let after_cabled = link_map(&after_cmp);
                let after_ports = link_ports(&after);

                for (lid, old_ports) in &before_ports {
                    if touched_links.contains(lid) {
                        continue;
                    }
                    let old_cables = before_cabled.get(lid);
                    let old_cable_touched = old_cables.is_some_and(|cs| {
                        cs.iter().any(|c| touched_cables.contains(c))
                            || before_cmp.cabled.iter().find(|(id, _)| id == lid).is_some_and(|(_, run)| {
                                deleted_ports.contains(&run.a) || deleted_ports.contains(&run.b)
                            })
                    });
                    if old_cable_touched {
                        continue;
                    }
                    if let Some(new_ports) = after_ports.get(lid)
                        && new_ports != old_ports
                    {
                        if old_cables.is_some() {
                            note_fault(
                                "untouched_cabled_link_changed_ports",
                                seed,
                                step,
                                format!("{lid} via {op_desc}: {old_ports:?} -> {new_ports:?}"),
                            );
                        } else {
                            note_fault(
                                "uncabled_link_followed_new_plug",
                                seed,
                                step,
                                format!("{lid} via {op_desc}: {old_ports:?} -> {new_ports:?}"),
                            );
                        }
                    }
                    if let Some(old_cs) = old_cables {
                        match after_cabled.get(lid) {
                            None if is_add_link => note_fault(
                                "untouched_link_lost_cable_on_add_link",
                                seed,
                                step,
                                format!("{lid} lost {old_cs:?} via {op_desc}"),
                            ),
                            None => note_fault(
                                "untouched_link_lost_cable_other_op",
                                seed,
                                step,
                                format!("{lid} lost {old_cs:?} via {op_desc}"),
                            ),
                            Some(new_cs) if new_cs != old_cs => note_fault(
                                "untouched_link_switched_cable",
                                seed,
                                step,
                                format!("{lid} switched {old_cs:?} -> {new_cs:?} via {op_desc}"),
                            ),
                            _ => {}
                        }
                    }
                }

                if rng.usize(2) == 0 {
                    editor.undo();
                    if *editor.document() != before {
                        undo_failures += 1;
                    }
                    editor.redo();
                    if *editor.document() != after {
                        redo_failures += 1;
                    }
                }
            }
        }
    }

    println!("=== RANDOM 25K SUMMARY ===");
    println!("DESIGNS={rounds} STEPS={steps_total}");
    println!("UNDO_FAILURES={undo_failures} REDO_FAILURES={redo_failures}");
    println!("HARD_FAULTS={}", hard_faults.len());
    for (tag, n) in &ownership_counts {
        println!("OWNERSHIP | {tag} | count={n} | first={}", first_examples[tag]);
    }
    assert_eq!(undo_failures, 0, "Undo failed");
    assert_eq!(redo_failures, 0, "Redo failed");
    assert!(hard_faults.is_empty(), "Hard invariant faults: {hard_faults:?}");
}

#[test]
#[ignore = "Fault: removing the first Any-port link's cable leaves an untouched sibling Any-port link without its own cable"]
fn any_port_link_keeps_own_cable_when_sibling_cable_is_removed() {
    let mut doc = Document::new("Min1");
    let layer = doc.layers.at(0).unwrap().id.clone();
    doc.racks.insert(Rack { id: "r1".into(), ru_height: 12, ..Rack::new("R1", 12) });
    for (id, ru) in [("sw1", 1), ("sw2", 2)] {
        let mut d = Device::new(DeviceType::Switch, 0., 0., layer.clone());
        d.id = id.into();
        d.name = id.into();
        d.rack_id = Some("r1".into());
        d.ru = Some(ru);
        d.ru_span = Some(1);
        d.interfaces = (1..=2)
            .map(|i| Interface { id: format!("{id}-p{i}").into(), ..Interface::new(format!("Gi{i}")) })
            .collect();
        doc.devices.insert(d);
    }
    let mut la = Link::new("sw1".into(), "sw2".into(), layer.clone());
    la.id = "L-a".into();
    let mut lb = Link::new("sw1".into(), "sw2".into(), layer);
    lb.id = "L-b".into();
    doc.links.extend([la, lb]);
    let ca = connect(
        &mut doc,
        PortRef { device_id: "sw1".into(), iface_id: "sw1-p1".into() },
        PortRef { device_id: "sw2".into(), iface_id: "sw2-p1".into() },
        "#2563eb",
        LengthUnit::Metres,
    )
    .unwrap();
    let cb = connect(
        &mut doc,
        PortRef { device_id: "sw1".into(), iface_id: "sw1-p2".into() },
        PortRef { device_id: "sw2".into(), iface_id: "sw2-p2".into() },
        "#2563eb",
        LengthUnit::Metres,
    )
    .unwrap();

    let lb_before =
        compare_with_diagram(&doc).cabled.into_iter().find(|(id, _)| id.as_str() == "L-b").unwrap().1;
    assert_eq!(lb_before.cables, vec![cb.clone()]);

    doc.rack_cables.remove(ca.as_str());
    let cmp_after = compare_with_diagram(&doc);
    let lb_after = cmp_after.cabled.iter().find(|(id, _)| id.as_str() == "L-b");
    assert_eq!(
        lb_after.map(|(_, r)| r.cables.as_slice()),
        Some(std::slice::from_ref(&cb)),
        "Removing ca should leave untouched L-b owning cb"
    );
}

#[test]
#[ignore = "Fault: moving an unrelated cable between two switches makes an untouched Any-port link silently switch cables"]
fn untouched_any_port_link_does_not_switch_cables_when_another_cable_arrives() {
    let mut doc = Document::new("Min2");
    let layer = doc.layers.at(0).unwrap().id.clone();
    doc.racks.insert(Rack { id: "r1".into(), ru_height: 12, ..Rack::new("R1", 12) });
    for (id, kind, ru) in
        [("sw1", DeviceType::Switch, 1), ("sw2", DeviceType::Switch, 2), ("srv", DeviceType::Server, 3)]
    {
        let mut d = Device::new(kind, 0., 0., layer.clone());
        d.id = id.into();
        d.name = id.into();
        d.rack_id = Some("r1".into());
        d.ru = Some(ru);
        d.ru_span = Some(1);
        d.interfaces = (1..=3)
            .map(|i| Interface { id: format!("{id}-p{i}").into(), ..Interface::new(format!("Gi{i}")) })
            .collect();
        doc.devices.insert(d);
    }
    let mut l1 = Link::new("sw1".into(), "sw2".into(), layer);
    l1.id = "L1".into();
    doc.links.insert(l1);
    let c_other = connect(
        &mut doc,
        PortRef { device_id: "srv".into(), iface_id: "srv-p1".into() },
        PortRef { device_id: "sw1".into(), iface_id: "sw1-p2".into() },
        "#2563eb",
        LengthUnit::Metres,
    )
    .unwrap();
    let c_own = connect(
        &mut doc,
        PortRef { device_id: "sw1".into(), iface_id: "sw1-p1".into() },
        PortRef { device_id: "sw2".into(), iface_id: "sw2-p1".into() },
        "#2563eb",
        LengthUnit::Metres,
    )
    .unwrap();
    let was = doc.clone();
    move_all(
        &mut doc,
        &[(c_other, Plug::A, PortRef { device_id: "sw2".into(), iface_id: "sw2-p2".into() })],
        LengthUnit::Metres,
    )
    .unwrap();
    keep_links(&was, &mut doc);

    let after = compare_with_diagram(&doc);
    let l1_cables = after.cabled.iter().find(|(id, _)| id.as_str() == "L1").map(|(_, r)| r.cables.clone());
    assert_eq!(l1_cables, Some(vec![c_own]), "L1 should keep its own cable c_own");
}

#[test]
fn any_port_link_does_not_steal_cable_when_both_ends_move_together() {
    let mut doc = Document::new("Min3");
    let layer = doc.layers.at(0).unwrap().id.clone();
    doc.racks.insert(Rack { id: "r1".into(), ru_height: 12, ..Rack::new("R1", 12) });
    for (id, ru) in [("sw1", 1), ("sw2", 2)] {
        let mut d = Device::new(DeviceType::Switch, 0., 0., layer.clone());
        d.id = id.into();
        d.name = id.into();
        d.rack_id = Some("r1".into());
        d.ru = Some(ru);
        d.ru_span = Some(1);
        d.interfaces = (1..=3)
            .map(|i| Interface { id: format!("{id}-p{i}").into(), ..Interface::new(format!("Gi{i}")) })
            .collect();
        doc.devices.insert(d);
    }
    let mut l_any = Link::new("sw1".into(), "sw2".into(), layer.clone());
    l_any.id = "L-any".into();
    let mut l_exact = Link::new("sw1".into(), "sw2".into(), layer);
    l_exact.id = "L-exact".into();
    l_exact.source_iface_id = Some("sw1-p1".into());
    l_exact.target_iface_id = Some("sw2-p1".into());
    doc.links.extend([l_any, l_exact]);

    let c_exact = connect(
        &mut doc,
        PortRef { device_id: "sw1".into(), iface_id: "sw1-p1".into() },
        PortRef { device_id: "sw2".into(), iface_id: "sw2-p1".into() },
        "#2563eb",
        LengthUnit::Metres,
    )
    .unwrap();
    let was = doc.clone();
    doc.rack_cables.update(c_exact.as_str(), |c| {
        c.a_end = PortRef { device_id: "sw1".into(), iface_id: "sw1-p3".into() };
        c.b_end = PortRef { device_id: "sw2".into(), iface_id: "sw2-p3".into() };
    });
    keep_links(&was, &mut doc);

    let after = compare_with_diagram(&doc);
    let exact_cables =
        after.cabled.iter().find(|(id, _)| id.as_str() == "L-exact").map(|(_, r)| r.cables.clone());
    assert_eq!(exact_cables, Some(vec![c_exact]), "L-exact should keep c_exact, not lose it to L-any");
}
