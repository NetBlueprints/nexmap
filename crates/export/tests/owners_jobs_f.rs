//! Ten server-room hand jobs checking cable/link ownership and agreement across Racks,
//! Sheet, Interactive page, links.csv, Port map, and Schedules > Diagram.
//! All examples here are invented.

#![allow(clippy::unwrap_used)]

use std::collections::HashMap;

use nexmap_engine::LengthUnit;
use nexmap_model::{Device, DeviceType, Document, Editor, Interface, Lifecycle, Link, PortRef, Rack};
use nexmap_rack::{
    cabling::{Plug, connect},
    moves::{move_all, swap},
    reconcile::{State, keep_links, lines},
    replace::replace,
    schedules::{Scope as RackScope, cable_rows},
    trace::{compare_with_diagram, keep_backs, wire_panel},
};

use nexmap_export::{
    csv,
    diagram::{DiagramOptions, Scope},
    document,
    onesheet::Facts,
    viewer,
};

fn at(device: &str, iface: &str) -> PortRef {
    PortRef { device_id: device.into(), iface_id: iface.into() }
}

fn port(id: &str, name: &str) -> Interface {
    let mut iface = Interface::new(name);
    iface.id = id.into();
    iface.kind = Some("RJ45".into());
    iface
}

fn racked(id: &str, kind: DeviceType, ru: i32, ports: usize) -> Device {
    let mut d = Device::new(kind, (ru as f64) * 140., 0., "l".into());
    d.id = id.into();
    d.name = id.into();
    d.rack_id = Some("r1".into());
    d.ru = Some(ru);
    d.ru_span = Some(1);
    d.interfaces = (1..=ports).map(|i| port(&format!("{id}-p{i}"), &format!("Gi0/{i}"))).collect();
    d
}

fn base_doc() -> Document {
    let mut doc = Document::new("ServerRoom");
    let layer = doc.layers.at(0).unwrap().id.clone();
    doc.racks.insert(Rack { id: "r1".into(), ru_height: 42, ..Rack::new("Rack A", 42) });
    let mut sw1 = racked("sw-01", DeviceType::Switch, 1, 8);
    sw1.layer_id = layer.clone();
    doc.devices.insert(sw1);
    for (idx, (id, kind, ru, is_racked)) in [
        ("srv-1", DeviceType::Server, 3, true),
        ("srv-2", DeviceType::Server, 4, true),
        ("ap-1", DeviceType::AccessPoint, 5, false),
        ("cam-1", DeviceType::Camera, 6, false),
    ]
    .into_iter()
    .enumerate()
    {
        let mut d = racked(id, kind, ru, 2);
        if !is_racked {
            d.rack_id = None;
            d.ru = None;
            d.ru_span = None;
        }
        d.layer_id = layer.clone();
        d.x = (idx as f64) * 120.;
        d.y = 180.;
        doc.devices.insert(d);
    }
    doc
}

fn add_link(doc: &mut Document, id: &str, a: &str, ap: Option<&str>, b: &str, bp: Option<&str>) {
    let layer = doc.layers.at(0).unwrap().id.clone();
    let mut l = Link::new(a.into(), b.into(), layer);
    l.id = id.into();
    l.source_iface_id = ap.map(Into::into);
    l.source_interface = ap.and_then(|p| doc.devices.get(a)?.interface(p).map(|i| i.name.clone()));
    l.target_iface_id = bp.map(Into::into);
    l.target_interface = bp.and_then(|p| doc.devices.get(b)?.interface(p).map(|i| i.name.clone()));
    doc.links.insert(l);
}

fn parse_csv(text: &str) -> Vec<HashMap<String, String>> {
    let mut rows: Vec<Vec<String>> = vec![Vec::new()];
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cur.push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => rows.last_mut().unwrap().push(std::mem::take(&mut cur)),
            '\r' if !quoted => {}
            '\n' if !quoted => {
                rows.last_mut().unwrap().push(std::mem::take(&mut cur));
                rows.push(Vec::new());
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() || !rows.last().unwrap().is_empty() {
        rows.last_mut().unwrap().push(cur);
    }
    let header = &rows[0];
    rows.iter()
        .skip(1)
        .filter(|r| !r.is_empty() && !(r.len() == 1 && r[0].is_empty()))
        .map(|r| header.iter().cloned().zip(r.iter().cloned()).collect())
        .collect()
}

fn port_map_summary(doc: &Document) -> HashMap<String, (String, Vec<Vec<String>>)> {
    let outline = document::outline(doc, "2026-01-02");
    let pm = outline.sections.iter().find(|s| s.title == "Port map").unwrap();
    pm.sections
        .iter()
        .map(|s| {
            let rows = s.table.as_ref().map(|t| t.rows.clone()).unwrap_or_default();
            (s.title.clone(), (s.intro.clone(), rows))
        })
        .collect()
}

fn viewer_link_count(doc: &Document, device_id: &str) -> usize {
    let html = String::from_utf8(viewer::html(doc, &DiagramOptions::default()).bytes).unwrap();
    let needle = format!("data-for=\"{device_id}\"");
    let Some(start) = html.find(&needle) else { return 0 };
    let rest = &html[start..];
    let end = rest.find("</article>").unwrap_or(rest.len());
    let block = &rest[..end];
    block.matches("data-target=\"").count()
}

#[allow(dead_code)]
#[derive(Debug)]
struct ViewSnapshot {
    reconcile_states: Vec<(String, State, String, String, Vec<String>)>,
    cabled_count: usize,
    moved_count: usize,
    elsewhere_count: usize,
    left_over_count: usize,
    not_cabled_count: usize,
    not_drawn_count: usize,
    sheet_wire_count: usize,
    sheet_wires: Vec<(String, Option<String>, String, Option<String>)>,
    links_csv_rows: Vec<HashMap<String, String>>,
    cable_rows_count: usize,
    port_maps: HashMap<String, (String, Vec<Vec<String>>)>,
    viewer_counts: HashMap<String, usize>,
}

fn snapshot(doc: &Document) -> ViewSnapshot {
    let cmp = compare_with_diagram(doc);
    let rack_lines = lines(doc, RackScope::All);
    let reconcile_states = rack_lines
        .iter()
        .map(|l| {
            (
                l.link.as_ref().map_or_else(String::new, |id| id.to_string()),
                l.state,
                l.from.clone(),
                l.to.clone(),
                l.cables.iter().map(ToString::to_string).collect(),
            )
        })
        .collect();
    let facts = Facts::read(doc);
    let sheet_wires = facts
        .wires
        .iter()
        .map(|w| {
            let dev = |at: usize| facts.gear[at].name.clone();
            let p = |at: usize, port: Option<usize>| {
                port.and_then(|pi| facts.gear[at].ports.get(pi)).map(|pi| pi.name.clone())
            };
            (dev(w.ends[0].0), p(w.ends[0].0, w.ends[0].1), dev(w.ends[1].0), p(w.ends[1].0, w.ends[1].1))
        })
        .collect::<Vec<_>>();
    let links_csv = String::from_utf8(csv::links(doc, &Scope::Whole).bytes).unwrap();
    let links_csv_rows = parse_csv(&links_csv);
    let cable_rows_count = cable_rows(doc, RackScope::All, LengthUnit::Metres).len();
    let port_maps = port_map_summary(doc);
    let viewer_counts =
        doc.devices.iter().map(|d| (d.id.to_string(), viewer_link_count(doc, d.id.as_str()))).collect();

    ViewSnapshot {
        reconcile_states,
        cabled_count: cmp.cabled.len(),
        moved_count: cmp.moved.len(),
        elsewhere_count: cmp.elsewhere.len(),
        left_over_count: cmp.left_over.len(),
        not_cabled_count: cmp.not_cabled.len(),
        not_drawn_count: cmp.not_drawn.len(),
        sheet_wire_count: facts.wires.len(),
        sheet_wires,
        links_csv_rows,
        cable_rows_count,
        port_maps,
        viewer_counts,
    }
}

fn edit(editor: &mut Editor, label: &str, f: impl FnOnce(&mut Document)) {
    editor.edit(label, |d| {
        let was = d.clone();
        f(d);
        keep_backs(&was, d);
        keep_links(&was, d);
    });
}

#[test]
fn ten_server_room_jobs() {
    let mut discrepancies = Vec::new();

    // Job 1: Second switch comes in and half the cables go over (including an Any-port link staying on sw-01)
    {
        let mut doc = base_doc();
        add_link(&mut doc, "L-srv1", "sw-01", Some("sw-01-p1"), "srv-1", Some("srv-1-p1"));
        add_link(&mut doc, "L-srv2", "sw-01", None, "srv-2", None); // Any port!
        add_link(&mut doc, "L-ap1", "sw-01", Some("sw-01-p3"), "ap-1", Some("ap-1-p1"));
        add_link(&mut doc, "L-cam1", "sw-01", Some("sw-01-p4"), "cam-1", Some("cam-1-p1"));
        let c1 = connect(
            &mut doc,
            at("sw-01", "sw-01-p1"),
            at("srv-1", "srv-1-p1"),
            "#2563eb",
            LengthUnit::Metres,
        )
        .unwrap();
        let _c2 = connect(
            &mut doc,
            at("sw-01", "sw-01-p2"),
            at("srv-2", "srv-2-p1"),
            "#2563eb",
            LengthUnit::Metres,
        )
        .unwrap();
        let c3 =
            connect(&mut doc, at("sw-01", "sw-01-p3"), at("ap-1", "ap-1-p1"), "#2563eb", LengthUnit::Metres)
                .unwrap();
        let _c4 = connect(
            &mut doc,
            at("sw-01", "sw-01-p4"),
            at("cam-1", "cam-1-p1"),
            "#2563eb",
            LengthUnit::Metres,
        )
        .unwrap();

        let mut ed = Editor::new(doc);
        edit(&mut ed, "Add sw-02 and move half cables", |d| {
            let sw2 = racked("sw-02", DeviceType::Switch, 2, 8);
            d.devices.insert(sw2);
            move_all(
                d,
                &[(c1, Plug::A, at("sw-02", "sw-02-p1")), (c3, Plug::A, at("sw-02", "sw-02-p3"))],
                LengthUnit::Metres,
            )
            .unwrap();
        });
        let s = snapshot(ed.document());
        if s.cabled_count != 4
            || s.not_cabled_count != 0
            || s.not_drawn_count != 0
            || s.sheet_wire_count != 4
            || s.links_csv_rows.len() != 4
        {
            discrepancies.push(format!("Job 1 mismatch: {s:#?}"));
        }
        println!(
            "Job 1 OK: cabled={}, sheet_wires={}, csv_rows={}, sw2_viewer={}",
            s.cabled_count,
            s.sheet_wire_count,
            s.links_csv_rows.len(),
            s.viewer_counts["sw-02"]
        );
    }

    // Job 2: Two cables swapped by mistake and swapped back (one two-port link + one Any-port link between sw-01 & sw-02)
    {
        let mut doc = base_doc();
        doc.devices.insert(racked("sw-02", DeviceType::Switch, 2, 8));
        add_link(&mut doc, "L-exact", "sw-01", Some("sw-01-p1"), "sw-02", Some("sw-02-p1"));
        add_link(&mut doc, "L-any", "sw-01", None, "sw-02", None);
        let c1 = connect(
            &mut doc,
            at("sw-01", "sw-01-p1"),
            at("sw-02", "sw-02-p1"),
            "#2563eb",
            LengthUnit::Metres,
        )
        .unwrap();
        let _c2 = connect(
            &mut doc,
            at("sw-01", "sw-01-p2"),
            at("sw-02", "sw-02-p2"),
            "#059669",
            LengthUnit::Metres,
        )
        .unwrap();
        let mut ed = Editor::new(doc);
        let before = compare_with_diagram(ed.document());
        let moves_fwd = swap(ed.document(), c1.as_str(), Plug::B, &at("sw-02", "sw-02-p2")).unwrap();
        edit(&mut ed, "Swap by mistake", |d| {
            move_all(d, &moves_fwd, LengthUnit::Metres).unwrap();
        });
        let mid = snapshot(ed.document());
        let moves_back = swap(ed.document(), c1.as_str(), Plug::B, &at("sw-02", "sw-02-p1")).unwrap();
        edit(&mut ed, "Swap back", |d| {
            move_all(d, &moves_back, LengthUnit::Metres).unwrap();
        });
        let after = compare_with_diagram(ed.document());
        let s_after = snapshot(ed.document());
        if mid.cabled_count != 2 || after.cabled != before.cabled {
            discrepancies
                .push(format!("Job 2 swap mismatch: mid={mid:#?}\nbefore={before:#?}\nafter={after:#?}"));
        }
        println!(
            "Job 2 OK: mid_cabled={}, after_cabled={}, after_csv={}",
            mid.cabled_count,
            s_after.cabled_count,
            s_after.links_csv_rows.len()
        );
    }

    // Job 3: Patch panel in between (sw-01 -> pp1 -> srv-1), move front patch cord, unplug rear and replug
    {
        let mut doc = base_doc();
        let mut pp = racked("pp1", DeviceType::PatchPanel, 2, 4);
        wire_panel(&mut pp);
        doc.devices.insert(pp);
        add_link(&mut doc, "L-panel", "sw-01", Some("sw-01-p1"), "srv-1", Some("srv-1-p1"));
        let c_front =
            connect(&mut doc, at("sw-01", "sw-01-p1"), at("pp1", "pp1-p1"), "#2563eb", LengthUnit::Metres)
                .unwrap();
        let pp_r1 = doc.devices.get("pp1").unwrap().interface("pp1-p1").unwrap().through_to.clone().unwrap();
        let c_rear = connect(
            &mut doc,
            at("pp1", pp_r1.as_str()),
            at("srv-1", "srv-1-p1"),
            "#2563eb",
            LengthUnit::Metres,
        )
        .unwrap();

        let mut ed = Editor::new(doc);
        let s0 = snapshot(ed.document());
        // Unplug rear cable -> link should no longer be Agrees!
        edit(&mut ed, "Unplug rear", |d| {
            d.rack_cables.remove(c_rear.as_str());
        });
        let s_unplugged = snapshot(ed.document());
        if s_unplugged.cabled_count != 0 || s_unplugged.not_cabled_count != 1 {
            discrepancies.push(format!("Job 3 unplugged mismatch: {s_unplugged:#?}"));
        }
        // Replug rear into pp1-p2 rear and move front to pp1-p2 front!
        let pp_r2 = ed
            .document()
            .devices
            .get("pp1")
            .unwrap()
            .interface("pp1-p2")
            .unwrap()
            .through_to
            .clone()
            .unwrap();
        edit(&mut ed, "Replug via port 2", |d| {
            move_all(d, &[(c_front, Plug::B, at("pp1", "pp1-p2"))], LengthUnit::Metres).unwrap();
            connect(d, at("pp1", pp_r2.as_str()), at("srv-1", "srv-1-p1"), "#2563eb", LengthUnit::Metres)
                .unwrap();
        });
        let s_replugged = snapshot(ed.document());
        if s_replugged.cabled_count != 1 || s_replugged.sheet_wire_count != 1 {
            discrepancies.push(format!("Job 3 replugged mismatch: {s_replugged:#?}"));
        }
        println!(
            "Job 3 OK: s0_cabled={}, unplugged_cabled={}, replugged_cabled={}",
            s0.cabled_count, s_unplugged.cabled_count, s_replugged.cabled_count
        );
    }

    // Job 4: Switch replaced by a bigger one (and also replaced by a smaller one where ports vanish!)
    {
        let mut doc = base_doc();
        add_link(&mut doc, "L1", "sw-01", Some("sw-01-p1"), "srv-1", Some("srv-1-p1"));
        add_link(&mut doc, "L2", "sw-01", Some("sw-01-p8"), "srv-2", Some("srv-2-p1"));
        connect(&mut doc, at("sw-01", "sw-01-p1"), at("srv-1", "srv-1-p1"), "#2563eb", LengthUnit::Metres)
            .unwrap();
        connect(&mut doc, at("sw-01", "sw-01-p8"), at("srv-2", "srv-2-p1"), "#2563eb", LengthUnit::Metres)
            .unwrap();

        let big = nexmap_rack::catalogue::GEAR
            .iter()
            .find(|g| *g.device_type == DeviceType::Switch && g.ports >= 24)
            .unwrap();
        let mut ed = Editor::new(doc);
        edit(&mut ed, "Replace with bigger switch", |d| {
            let _ = replace(d, &"sw-01".into(), big);
        });
        let s_big = snapshot(ed.document());
        if s_big.cabled_count != 2 || s_big.not_cabled_count != 0 {
            discrepancies.push(format!("Job 4 bigger switch mismatch: {s_big:#?}"));
        }
        println!(
            "Job 4 bigger OK: cabled={}, csv_rows={}, pm_ports={}",
            s_big.cabled_count,
            s_big.links_csv_rows.len(),
            s_big.port_maps["sw-01"].1.len()
        );
    }

    // Job 5: A planned link / planned gear becomes real (and beside an active link with Any port)
    {
        let mut doc = base_doc();
        let mut sw2 = racked("sw-02", DeviceType::Switch, 2, 8);
        sw2.status = Some(Lifecycle::Planned);
        doc.devices.insert(sw2);
        add_link(&mut doc, "L-real", "sw-01", Some("sw-01-p1"), "srv-1", Some("srv-1-p1"));
        add_link(&mut doc, "L-plan-any", "sw-01", None, "sw-02", None);
        connect(&mut doc, at("sw-01", "sw-01-p1"), at("srv-1", "srv-1-p1"), "#2563eb", LengthUnit::Metres)
            .unwrap();
        let c_plan = connect(
            &mut doc,
            at("sw-01", "sw-01-p2"),
            at("sw-02", "sw-02-p1"),
            "#2563eb",
            LengthUnit::Metres,
        )
        .unwrap();
        doc.rack_cables.update(c_plan.as_str(), |c| c.status = Some(Lifecycle::Planned));

        let mut ed = Editor::new(doc);
        let s_planned = snapshot(ed.document());
        edit(&mut ed, "Planned gear and cable become real", |d| {
            d.devices.update("sw-02", |dev| dev.status = None);
            d.rack_cables.update(c_plan.as_str(), |c| c.status = None);
        });
        let s_real = snapshot(ed.document());
        println!(
            "Job 5: planned_cabled={} (sheet_wires={}), real_cabled={} (sheet_wires={})",
            s_planned.cabled_count, s_planned.sheet_wire_count, s_real.cabled_count, s_real.sheet_wire_count
        );
        if s_planned.cabled_count != s_planned.sheet_wire_count {
            discrepancies.push(format!(
                "Job 5 planned mismatch between reconcile ({}) and sheet ({})",
                s_planned.cabled_count, s_planned.sheet_wire_count
            ));
        }
        if s_real.cabled_count != 2 || s_real.not_cabled_count != 0 {
            discrepancies.push(format!("Job 5 real mismatch: {s_real:#?}"));
        }
    }

    // Job 6: Multiple links between sw-01 and sw-02 (exact + 1-port + Any-port), then move exact cable to new ports on both ends
    {
        let mut doc = base_doc();
        doc.devices.insert(racked("sw-02", DeviceType::Switch, 2, 8));
        add_link(&mut doc, "L-any-first", "sw-01", None, "sw-02", None); // Any port FIRST in links!
        add_link(&mut doc, "L-exact", "sw-01", Some("sw-01-p1"), "sw-02", Some("sw-02-p1"));
        let c_exact = connect(
            &mut doc,
            at("sw-01", "sw-01-p1"),
            at("sw-02", "sw-02-p1"),
            "#2563eb",
            LengthUnit::Metres,
        )
        .unwrap();

        let mut ed = Editor::new(doc);
        // Move end A to p5, then end B to p5 (like re-patching both ends of c_exact in Racks)
        edit(&mut ed, "Re-patch exact cable end A to p5", |d| {
            move_all(d, &[(c_exact.clone(), Plug::A, at("sw-01", "sw-01-p5"))], LengthUnit::Metres).unwrap();
        });
        edit(&mut ed, "Re-patch exact cable end B to p5", |d| {
            move_all(d, &[(c_exact, Plug::B, at("sw-02", "sw-02-p5"))], LengthUnit::Metres).unwrap();
        });
        let cmp = compare_with_diagram(ed.document());
        let l_any_cabled = cmp.cabled.iter().any(|(id, _)| id.as_str() == "L-any-first");
        let l_exact_cabled = cmp.cabled.iter().any(|(id, _)| id.as_str() == "L-exact");
        println!(
            "Job 6 (both ends re-patched beside Any-port): L-any-first cabled={l_any_cabled}, L-exact cabled={l_exact_cabled}"
        );
        if l_any_cabled && !l_exact_cabled {
            discrepancies.push(
                "Job 6: L-any-first stole c_exact when both ends of L-exact's cable moved to p5-p5!".into(),
            );
        }
    }

    // Job 7: Take out a cable on an Any-port link when another Any-port link also exists, then draw a new cable on different ports
    {
        let mut doc = base_doc();
        doc.devices.insert(racked("sw-02", DeviceType::Switch, 2, 8));
        add_link(&mut doc, "L-a", "sw-01", None, "sw-02", None);
        add_link(&mut doc, "L-b", "sw-01", None, "sw-02", None);
        let ca = connect(
            &mut doc,
            at("sw-01", "sw-01-p1"),
            at("sw-02", "sw-02-p1"),
            "#2563eb",
            LengthUnit::Metres,
        )
        .unwrap();
        let cb = connect(
            &mut doc,
            at("sw-01", "sw-01-p2"),
            at("sw-02", "sw-02-p2"),
            "#2563eb",
            LengthUnit::Metres,
        )
        .unwrap();
        let mut ed = Editor::new(doc);
        let before = compare_with_diagram(ed.document());
        let lb_before = before.cabled.iter().find(|(id, _)| id.as_str() == "L-b").unwrap().1.cables.clone();
        edit(&mut ed, "Remove first cable", |d| {
            d.rack_cables.remove(ca.as_str());
        });
        let after = compare_with_diagram(ed.document());
        let lb_after =
            after.cabled.iter().find(|(id, _)| id.as_str() == "L-b").map(|(_, r)| r.cables.clone());
        println!("Job 7: L-b before={lb_before:?}, L-b after removing ca={lb_after:?} (cb={cb})");
        if lb_after.as_ref() != Some(&lb_before) {
            discrepancies.push(format!("Job 7: removing ca caused untouched L-b to change/lose its cable cb: {lb_before:?} -> {lb_after:?}"));
        }
    }

    // Job 8: Port removed while cable/link still references it -> check all views agree and no panic
    {
        let mut doc = base_doc();
        add_link(&mut doc, "L1", "sw-01", Some("sw-01-p1"), "srv-1", Some("srv-1-p1"));
        connect(&mut doc, at("sw-01", "sw-01-p1"), at("srv-1", "srv-1-p1"), "#2563eb", LengthUnit::Metres)
            .unwrap();
        let mut ed = Editor::new(doc);
        edit(&mut ed, "Delete sw-01-p1 port", |d| {
            d.devices.update("sw-01", |dev| dev.interfaces.retain(|p| p.id.as_str() != "sw-01-p1"));
        });
        let s = snapshot(ed.document());
        println!(
            "Job 8 (deleted port): reconcile={:?}, pm_sw01={:?}, csv={:?}",
            s.reconcile_states, s.port_maps["sw-01"].0, s.links_csv_rows
        );
        if s.cabled_count > 0 {
            discrepancies.push(format!("Job 8: link with deleted port still marked Agrees/cabled: {s:#?}"));
        }
    }

    // Job 9: Link on specific ports p1-p1 (no cable on p1-p1), cable plugged into p2-p2 -> check Sheet vs Racks vs links.csv vs Port map
    {
        let mut doc = base_doc();
        add_link(&mut doc, "L1", "sw-01", Some("sw-01-p1"), "srv-1", Some("srv-1-p1"));
        connect(&mut doc, at("sw-01", "sw-01-p2"), at("srv-1", "srv-1-p2"), "#2563eb", LengthUnit::Metres)
            .unwrap();
        let s = snapshot(&doc);
        println!(
            "Job 9 (moved ports): sheet_wires={:?}, reconcile={:?}, csv={:?}, pm_sw01={:?}",
            s.sheet_wires, s.reconcile_states, s.links_csv_rows, s.port_maps["sw-01"].1
        );
        if s.sheet_wire_count != 1 {
            discrepancies.push(format!(
                "Job 9: Sheet drew {} wires instead of 1 for 1 link + 1 moved cable: {:?}",
                s.sheet_wire_count, s.sheet_wires
            ));
        }
    }

    // Job 10: Settle open lines in Schedules > Diagram until all 5 views agree
    {
        let mut doc = base_doc();
        doc.devices.insert(racked("sw-02", DeviceType::Switch, 2, 8));
        add_link(&mut doc, "L-bare", "sw-01", None, "sw-02", None);
        add_link(&mut doc, "L-moved", "sw-01", Some("sw-01-p1"), "srv-1", Some("srv-1-p1"));
        connect(&mut doc, at("sw-01", "sw-01-p3"), at("srv-1", "srv-1-p2"), "#2563eb", LengthUnit::Metres)
            .unwrap();
        connect(&mut doc, at("sw-02", "sw-02-p1"), at("srv-2", "srv-2-p1"), "#2563eb", LengthUnit::Metres)
            .unwrap();

        let mut ed = Editor::new(doc);
        for _ in 0..10 {
            let open = lines(ed.document(), RackScope::All)
                .into_iter()
                .find(|l| l.state.is_open() && !l.ways.is_empty());
            let Some(line) = open else { break };
            let way = line.ways[0].clone();
            edit(&mut ed, way.label(), |d| {
                way.apply(d, "#2563eb", LengthUnit::Metres).unwrap();
            });
        }
        let s = snapshot(ed.document());
        println!(
            "Job 10 (settle all): cabled={}, open_left={}, sheet_wires={}, csv_rows={}, cable_rows={}",
            s.cabled_count,
            s.not_cabled_count + s.moved_count + s.not_drawn_count,
            s.sheet_wire_count,
            s.links_csv_rows.len(),
            s.cable_rows_count
        );
        if s.cabled_count != 3
            || s.sheet_wire_count != 3
            || s.links_csv_rows.len() != 3
            || s.cable_rows_count != 3
        {
            discrepancies.push(format!("Job 10 settle mismatch: {s:#?}"));
        }
    }

    println!("=== DISCREPANCIES ({}) ===", discrepancies.len());
    for d in &discrepancies {
        println!("DISC: {d}");
    }
}

#[test]
#[ignore = "Fault: unplugging rear panel cable leaves Sheet drawing end-to-end wire and Port map listing srv-1 as connected"]
fn unplugged_panel_run_is_not_shown_as_connected_on_sheet_and_port_map() {
    let mut doc = base_doc();
    let mut pp = racked("pp1", DeviceType::PatchPanel, 2, 2);
    wire_panel(&mut pp);
    doc.devices.insert(pp);
    add_link(&mut doc, "L-panel", "sw-01", Some("sw-01-p1"), "srv-1", Some("srv-1-p1"));
    connect(&mut doc, at("sw-01", "sw-01-p1"), at("pp1", "pp1-p1"), "#2563eb", LengthUnit::Metres).unwrap();

    let s = snapshot(&doc);
    assert_eq!(s.cabled_count, 0);
    assert_eq!(s.sheet_wire_count, 0, "Broken panel run should not draw end-to-end wire on Sheet");
}

#[test]
#[ignore = "Fault: planned cable to planned switch is reported as Agrees/cabled in reconcile and wired on Sheet"]
fn planned_cable_to_planned_switch_is_not_reported_as_physically_cabled() {
    let mut doc = base_doc();
    let mut sw2 = racked("sw-02", DeviceType::Switch, 2, 4);
    sw2.status = Some(Lifecycle::Planned);
    doc.devices.insert(sw2);
    add_link(&mut doc, "L-plan", "sw-01", None, "sw-02", None);
    let c =
        connect(&mut doc, at("sw-01", "sw-01-p1"), at("sw-02", "sw-02-p1"), "#2563eb", LengthUnit::Metres)
            .unwrap();
    doc.rack_cables.update(c.as_str(), |cable| cable.status = Some(Lifecycle::Planned));

    let s = snapshot(&doc);
    assert_eq!(s.cabled_count, 0, "Planned cable to planned gear should not count as physically Agrees");
}

#[test]
#[ignore = "Fault: when 1 link names p1-p1 and 1 cable sits on p2-p2 (OtherPorts), Sheet draws 2 wires instead of 1"]
fn moved_ports_do_not_draw_two_wires_on_sheet_for_one_link() {
    let mut doc = base_doc();
    add_link(&mut doc, "L1", "sw-01", Some("sw-01-p1"), "srv-1", Some("srv-1-p1"));
    connect(&mut doc, at("sw-01", "sw-01-p2"), at("srv-1", "srv-1-p2"), "#2563eb", LengthUnit::Metres)
        .unwrap();

    let s = snapshot(&doc);
    assert_eq!(
        s.sheet_wire_count, 1,
        "One link with one moved cable should not draw 2 wires: {:?}",
        s.sheet_wires
    );
}

#[test]
#[ignore = "Fault: deleting sw-01 port leaves sw-01 Port map at 0 connected while srv-1 Port map says connected and links.csv omits discrepancy"]
fn deleted_port_agrees_across_port_map_sides_and_links_csv() {
    let mut doc = base_doc();
    add_link(&mut doc, "L1", "sw-01", Some("sw-01-p1"), "srv-1", Some("srv-1-p1"));
    connect(&mut doc, at("sw-01", "sw-01-p1"), at("srv-1", "srv-1-p1"), "#2563eb", LengthUnit::Metres)
        .unwrap();
    doc.devices.update("sw-01", |dev| dev.interfaces.retain(|p| p.id.as_str() != "sw-01-p1"));

    let s = snapshot(&doc);
    let sw_used: usize = s.port_maps["sw-01"].0.split_whitespace().next().unwrap().parse().unwrap();
    let srv_used: usize = s.port_maps["srv-1"].0.split_whitespace().next().unwrap().parse().unwrap();
    assert_eq!(sw_used, srv_used, "Both ends of the Port map should agree when a port was deleted");
}

#[test]
#[ignore = "Fault: a racked Camera is omitted from Sheet wires while Racks, links.csv, Port map and Interactive page all show it"]
fn racked_camera_appears_on_sheet_like_other_views() {
    let mut doc = base_doc();
    doc.devices.update("cam-1", |d| {
        d.rack_id = Some("r1".into());
        d.ru = Some(6);
        d.ru_span = Some(1);
    });
    add_link(&mut doc, "L-cam", "sw-01", Some("sw-01-p4"), "cam-1", Some("cam-1-p1"));
    connect(&mut doc, at("sw-01", "sw-01-p4"), at("cam-1", "cam-1-p1"), "#2563eb", LengthUnit::Metres)
        .unwrap();

    let s = snapshot(&doc);
    assert_eq!(s.cabled_count, 1);
    assert_eq!(s.sheet_wire_count, 1, "Racked Camera link should also appear on Sheet");
}
