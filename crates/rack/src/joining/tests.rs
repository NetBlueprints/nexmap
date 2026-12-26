use nexmap_engine::LengthUnit::Metres;
use nexmap_model::DeviceType::*;

use super::*;
use crate::{checks::cabling_findings, testing::*};

/// Two switches in one rack, each with these ports, named by their place.
fn pair(a: &[&str], b: &[&str]) -> Document {
    let unit = |id: &str, ru: i32, kinds: &[&str]| {
        let mut device = with_ports(racked(id, Switch, ru, 1), kinds.len());
        for (port, kind) in device.interfaces.iter_mut().zip(kinds) {
            port.kind = Some((*kind).into());
        }
        device
    };
    document([rack("r1", 20)], [unit("a", 3, a), unit("b", 5, b)], [])
}
fn between(doc: &Document, a: &PortRef, b: &PortRef) -> Between {
    match ask(doc, a, b, Metres) {
        Answer::Between(between) => between,
        other => panic!("{other:?}"),
    }
}
fn codes(doc: &Document) -> Vec<&'static str> {
    cabling_findings(doc).iter().map(|f| f.code).filter(|c| crate::checks::NOTES.contains(c)).collect()
}

#[test]
fn a_module_goes_in_the_port_and_into_the_lists() {
    let mut doc = pair(&["SFP+", "RJ45"], &["RJ45"]);
    let (a, b) = (at("a", "a-0"), at("b", "b-0"));
    let found = between(&doc, &a, &b);
    let keys: Vec<&str> = found.ways.iter().map(|w| w.key).collect();
    assert_eq!(keys, ["copper-10g", "copper-1g", "other-port", "converter"]);
    assert_eq!(found.ways[2].title, "Use a-1 on a instead");

    let done = join(&mut doc, &a, &b, Some(&found.ways[0]), "#2563eb", Metres).unwrap();
    assert_eq!((done.cables.len(), done.converter), (1, None));
    assert_eq!(doc.devices.get("a").unwrap().interfaces[0].module.as_deref(), Some("10gbase-t"));
    let cable = doc.rack_cables.get(done.cables[0].as_str()).unwrap();
    assert_eq!((&cable.kind, cable.as_is), (&None, None), "what the ends tell is not written down");
    assert_eq!(facts(&doc, cable).unwrap().words(), "Cat 6A");
    assert_eq!(codes(&doc), Vec::<&str>::new());
    let parts = small_parts(&doc, |_| true);
    assert_eq!(
        parts.modules.into_iter().collect::<Vec<_>>(),
        [("SFP+ copper module, 10G (10GBASE-T)".into(), 1)]
    );
    assert_eq!((parts.cables[0].name.as_str(), parts.cables[0].count), ("Cat 6A", 1));
}

#[test]
fn a_converter_is_a_small_device_with_power_of_its_own() {
    let mut doc = pair(&["RJ45"], &["LC multimode"]);
    let (a, b) = (at("a", "a-0"), at("b", "b-0"));
    let way = between(&doc, &a, &b).ways[0].clone();
    let done = join(&mut doc, &a, &b, Some(&way), "#2563eb", Metres).unwrap();
    assert_eq!((done.cables.len(), done.homeless), (2, false));
    let converter = doc.devices.get(done.converter.unwrap().as_str()).unwrap();
    assert_eq!((converter.device_type.clone(), converter.interfaces.len()), (MediaConverter, 3));
    assert_eq!(converter.rack_id.as_deref_id(), "r1");
    assert_eq!(parts::supplies_of(converter).len(), 1);
    assert!(!crate::gear::belongs_on_diagram(converter));
    assert_eq!(codes(&doc), Vec::<&str>::new());
    // Its ports are where they can be cabled.
    let drawn = crate::faceplate::face(converter, Side::Front, crate::faceplate::Detail::Full);
    assert_eq!(drawn.ports.len(), 3);
    // A second one stands beside the first, and does not lie on it.
    let mut doc2 = doc.clone();
    doc2.rack_cables = Default::default();
    let done = join(&mut doc2, &a, &b, Some(&way), "#2563eb", Metres).unwrap();
    assert!(!done.homeless);
    let issues = nexmap_engine::validate(&doc2);
    assert!(issues.iter().all(|i| i.code != nexmap_engine::Code::RackCollision), "{issues:?}");
}

#[test]
fn connected_as_it_is_is_kept_and_pointed_out() {
    let mut doc = pair(&["SFP+"], &["RJ45"]);
    let (a, b) = (at("a", "a-0"), at("b", "b-0"));
    let done = join(&mut doc, &a, &b, None, "#2563eb", Metres).unwrap();
    assert_eq!(doc.rack_cables.at(0).unwrap().as_is, Some(true));
    assert_eq!(codes(&doc), [crate::checks::AS_IS]);
    // It can be put right later, and the mark goes.
    let way = between(&doc, &a, &b).ways[0].clone();
    settle(&mut doc, &done.cables[0], &way, Metres).unwrap();
    assert_eq!(doc.rack_cables.at(0).unwrap().as_is, None);
    assert_eq!(codes(&doc), Vec::<&str>::new());
}

#[test]
fn old_cables_are_noted_and_put_right_at_a_press() {
    let mut doc = pair(&["SFP+", "SFP+", "RJ45", "QSFP28"], &["RJ45", "RJ45", "LC", "SFP28"]);
    for i in 0..4 {
        let old = cable(&i.to_string(), ("a", &format!("a-{i}")), ("b", &format!("b-{i}")));
        doc.rack_cables.insert(old);
    }
    let before = doc.clone();
    assert_eq!(codes(&doc), [crate::checks::BETWEEN; 4]);
    assert!(doc == before, "looking changes nothing");
    let analysis = crate::analyse(&doc, Default::default());
    let fixes: Vec<_> = analysis.suggestions.iter().filter(|s| s.id.starts_with("cable-between")).collect();
    assert_eq!(fixes.len(), 3);
    let titles: Vec<&str> = fixes.iter().map(|s| s.title.as_str()).collect();
    assert!(titles.contains(&"2 cables need a copper module"), "{titles:?}");
    for suggestion in fixes {
        let fix = suggestion.fix.as_ref().unwrap();
        assert!(!fix.is_safe());
        assert!(fix.apply(&mut doc, Metres) > 0, "{}", fix.label());
    }
    assert_eq!(codes(&doc), Vec::<&str>::new());
    assert_eq!(
        analysis.racks[0].health.score,
        crate::analyse(&doc, Default::default()).racks[0].health.score
    );
}

#[test]
fn a_breakout_cable_has_four_legs_on_one_port() {
    let mut doc = pair(&["QSFP28"], &["SFP28", "SFP28", "SFP28", "SFP28", "SFP28"]);
    let wide = at("a", "a-0");
    for i in 0..4 {
        let small = at("b", &format!("b-{i}"));
        let way = between(&doc, &wide, &small).way("breakout").cloned().unwrap();
        join(&mut doc, &wide, &small, Some(&way), "#0f766e", Metres).unwrap();
    }
    let fifth = at("b", "b-4");
    let way = between(&doc, &wide, &fifth).ways[0].clone();
    assert!(matches!(
        join(&mut doc, &wide, &fifth, Some(&way), "#000", Metres),
        Err(ConnectError::Taken { .. })
    ));
    let shared: Vec<_> =
        cabling_findings(&doc).into_iter().filter(|f| f.code == "rack-port-shared").collect();
    assert_eq!(shared, vec![]);
    let stock = small_parts(&doc, |_| true).cables;
    assert_eq!((stock.len(), stock[0].count), (1, 1), "one cable to buy: {stock:?}");
}

#[test]
fn one_answer_does_for_many() {
    let mut doc = pair(&["SFP+"; 6], &["RJ45"; 6]);
    let pairs: Vec<_> = (0..6).map(|i| (at("a", &format!("a-{i}")), at("b", &format!("b-{i}")))).collect();
    let asked = questions(&doc, &pairs, Metres);
    assert_eq!(asked.iter().map(|(b, n)| (b.case, *n)).collect::<Vec<_>>(), [(Case::CageJack, 6)]);
    let done = join_all(&mut doc, &pairs, Some("copper-1g"), "#2563eb", Metres).unwrap();
    assert_eq!(done.cables.len(), 6);
    let modules = small_parts(&doc, |_| true).modules;
    assert_eq!(modules.values().copied().collect::<Vec<_>>(), [6]);
    let again = doc.clone();
    assert!(join_all(&mut doc, &pairs[..2], Some(AS_IS), "#2563eb", Metres).is_err());
    assert!(doc == again, "all of them, or none");
    doc.join_choices.insert(Case::CageJack.key().into(), AS_IS.into());
    assert_eq!(remembered(&doc, Case::CageJack), Some(AS_IS));
}

#[test]
fn a_link_on_the_diagram_is_put_right_the_same_way() {
    let mut doc = pair(&["SFP+", "RJ45"], &["RJ45", "LC"]);
    let named = |id: &str, a: &str, b: &str| Link {
        source_iface_id: Some(a.into()),
        target_iface_id: Some(b.into()),
        ..link(id, "a", "b")
    };
    doc.links.extend([named("one", "a-0", "b-0"), named("two", "a-1", "b-1")]);
    let ways = |doc: &Document, id: &str| match ask_link(doc, doc.links.get(id).unwrap()) {
        Some(Answer::Between(b)) => b.ways,
        other => panic!("{other:?}"),
    };
    let module = ways(&doc, "one")[0].clone();
    settle_link(&mut doc, &"one".into(), Some(&module)).unwrap();
    assert!(matches!(ask_link(&doc, doc.links.get("one").unwrap()), Some(Answer::Fits(None))));
    let converter = ways(&doc, "two").into_iter().find(|w| w.key == "converter").unwrap();
    let done = settle_link(&mut doc, &"two".into(), Some(&converter)).unwrap();
    let middle = done.converter.unwrap();
    assert_eq!(doc.links.iter().filter(|l| l.touches(&middle)).count(), 2);
    let issues = nexmap_engine::validate(&doc);
    assert!(issues.iter().all(|i| i.code != nexmap_engine::Code::PortBetween), "{issues:?}");
}

trait IdText {
    fn as_deref_id(&self) -> &str;
}
impl IdText for Option<Id> {
    fn as_deref_id(&self) -> &str {
        self.as_ref().map_or("", Id::as_str)
    }
}

#[test]
fn ready_made_gear_asks_what_goes_in_between() {
    let mut d = Document::new("Ready-made");
    let ends = ["sw-core", "server-1u"].map(|key| {
        let device = crate::catalogue::gear(key).unwrap().device(key, "l".into());
        let end = PortRef { device_id: device.id.clone(), iface_id: device.interfaces[0].id.clone() };
        d.devices.insert(device);
        end
    });
    let Answer::Between(found) = ask(&d, &ends[0], &ends[1], LengthUnit::Metres) else {
        panic!("no question")
    };
    assert_eq!(found.case, Case::CageJack);
}
