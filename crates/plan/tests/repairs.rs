//! What a repair does, against what it says it does.
#![allow(clippy::unwrap_used)]
use nexmap_engine::rules::{BuiltIn, evaluate, make_rule};
use nexmap_model::*;
use nexmap_plan::repair::repair_all;
use std::collections::{BTreeMap, HashSet};

struct R(u64);
impl R {
    fn n(&mut self, m: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % m as u64) as usize
    }
}

fn random(r: &mut R) -> Document {
    let mut doc = Document::new("t");
    let layer = doc.layers.at(0).unwrap().id.clone();
    let roles = ["core", "guest", "server", "edge"];
    let n = 3 + r.n(8);
    for i in 0..n {
        let mut d = Device::new(
            [DeviceType::Switch, DeviceType::Router, DeviceType::Server, DeviceType::Isp][r.n(4)].clone(),
            200. * i as f64,
            0.,
            layer.clone(),
        );
        d.id = format!("d{i}").into();
        d.name = if r.n(4) == 0 { String::new() } else { format!("x{}", r.n(6)) };
        d.role = (r.n(3) > 0).then(|| roles[r.n(4)].into());
        if r.n(2) == 0 {
            d.management_ip = Some(format!("10.0.{}.{}", r.n(3), 1 + r.n(5)));
        }
        if r.n(2) == 0 {
            let mut p = Interface::new("Gi1");
            p.id = format!("p{i}").into();
            p.vlan = (r.n(2) == 0).then(|| [10, 20][r.n(2)]);
            d.interfaces.push(p);
        }
        doc.devices.insert(d);
    }
    for i in 0..r.n(2 * n) {
        let (a, b) = (r.n(n), r.n(n));
        if a == b {
            continue;
        }
        let mut l = Link::new(format!("d{a}").into(), format!("d{b}").into(), layer.clone());
        l.id = format!("l{i}").into();
        l.vlan = (r.n(3) == 0).then(|| ["10", "10,20", "20"][r.n(3)].into());
        if r.n(2) == 0 && doc.devices.get(&format!("d{a}")).unwrap().interfaces.len() == 1 {
            l.source_iface_id = Some(format!("p{a}").into());
        }
        doc.links.insert(l);
    }
    for (i, c) in ["10.0.0.0/24", "10.0.1.0/29"].iter().enumerate() {
        if r.n(3) > 0 {
            let mut s = Subnet::new(*c);
            s.id = format!("s{i}").into();
            s.vlan_id = [None, Some(10), Some(20)][r.n(3)];
            if r.n(2) == 0 {
                s.name = Some("Staff".into());
            }
            doc.subnets.insert(s);
        }
    }
    for b in [
        BuiltIn::NoSinglePointOfFailure,
        BuiltIn::EveryDeviceNamed,
        BuiltIn::EveryDeviceAddressed,
        BuiltIn::EverySubnetHasGateway,
    ] {
        if r.n(2) == 0 {
            doc.invariants.push(b.id().into());
        }
    }
    for i in 0..r.n(5) {
        let (kind, target) = [
            (RuleKind::Connectivity, "core"),
            (RuleKind::Isolation, "server"),
            (RuleKind::Naming, "N-#"),
            (RuleKind::Count, ""),
            (RuleKind::Placement, "VLAN 10"),
            (RuleKind::Placement, "Staff"),
        ][r.n(6)]
        .clone();
        let rule = make_rule(kind, roles[r.n(4)], target, 1 + r.n(3));
        doc.custom_rules.insert(CustomRule { id: format!("r{i}").into(), ..rule });
    }
    doc
}
fn things(d: &Document) -> BTreeMap<String, serde_json::Value> {
    let v = serde_json::to_value(d).unwrap();
    let mut m = BTreeMap::new();
    for k in ["devices", "links", "subnets", "vlans", "racks", "objects", "layers", "customRules"] {
        for x in v[k].as_array().into_iter().flatten() {
            m.insert(format!("{k}/{}", x["id"].as_str().unwrap()), x.clone());
        }
    }
    m
}
#[test]
fn everything_a_repair_changes_is_in_its_list() {
    let mut r = R(0x9e3779b97f4a7c15);
    let mut seen = BTreeMap::new();
    for run in 0..1500 {
        let doc = random(&mut r);
        let pattern = Link::new("".into(), "".into(), doc.layers.at(0).unwrap().id.clone());
        let fix = repair_all(&doc, &pattern);
        let told: HashSet<&str> = fix.changes.iter().flat_map(|c| &c.objects).map(|i| i.as_str()).collect();
        let (a, b) = (things(&doc), things(&fix.document));
        for key in a.keys().chain(b.keys()).collect::<HashSet<_>>() {
            let (x, y) = (a.get(key), b.get(key));
            if x == y {
                continue;
            }
            let (kind, id) = key.split_once('/').unwrap();
            let ends = |v: Option<&serde_json::Value>| {
                v.is_some_and(|v| {
                    ["sourceId", "targetId"].iter().any(|e| v[*e].as_str().is_some_and(|e| told.contains(e)))
                })
            };
            let subnet_added = kind == "subnets"
                && x.is_none()
                && fix.changes.iter().any(|c| c.text.starts_with("Add the subnet"));
            if told.contains(id)
                || (kind == "links" && (x.is_none() || y.is_none()) && ends(x.or(y)))
                || subnet_added
            {
                continue;
            }
            seen.entry(format!(
                "{kind} {}",
                if x.is_none() {
                    "added"
                } else if y.is_none() {
                    "removed"
                } else {
                    "changed"
                }
            ))
            .or_insert_with(|| {
                format!(
                    "run {run}: {x:?} -> {y:?}; told {:?}",
                    fix.changes.iter().map(|c| &c.text).collect::<Vec<_>>()
                )
            });
        }
        // Applying it must not break an enforced or kept rule unsaid.
        let before: HashSet<String> = evaluate(&doc).into_iter().map(|v| v.rule).collect();
        let broke: Vec<_> =
            evaluate(&fix.document).into_iter().filter(|v| !before.contains(&v.rule)).collect();
        if !broke.is_empty() && fix.left.is_empty() {
            seen.entry("breaks unsaid".into()).or_insert_with(|| format!("run {run} {:?}", broke[0].label));
        }
    }
    assert!(seen.is_empty(), "{seen:#?}");
}
