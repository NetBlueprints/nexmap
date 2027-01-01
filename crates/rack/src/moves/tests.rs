use nexmap_model::{DeviceType::*, Interface, RackCable, Vlan};

use super::*;
use crate::{analyse, testing::*};

const METRES: LengthUnit = LengthUnit::Metres;

/// The switch of a small shop, with a panel in front of it: what hangs on the panel is known by
/// the notes of the switch ports alone. Free ports are in VLAN 1.
const FOUND: [(&str, &str, usize, u16); 9] = [
    ("P-12", "Desk 1", 6, 10),
    ("P-06", "Till 1", 3, 10),
    ("P-03", "Phone 3", 35, 20),
    ("P-01", "Printer", 5, 10),
    ("P-11", "Desk 4", 10, 10),
    ("P-15", "AP hall", 21, 40),
    ("P-16", "AP office", 24, 40),
    ("P-17", "CAM yard", 28, 30),
    ("P-20", "Phone 1", 33, 20),
];
/// In an order that can be done.
const PLAN: [(&str, usize); 9] = [
    ("P-12", 12),
    ("P-06", 6),
    ("P-03", 3),
    ("P-01", 1),
    ("P-11", 11),
    ("P-15", 15),
    ("P-16", 16),
    ("P-17", 17),
    ("P-20", 20),
];

fn sw(n: usize) -> PortRef {
    at("sw", &format!("p{n}"))
}

fn shop() -> Document {
    let mut switch = Device { name: "SW-FRONT".into(), ..racked("sw", Switch, 21, 1) };
    switch.interfaces = (1..=48)
        .map(|n| Interface { name: format!("Gi1/0/{n}"), vlan: Some(1), ..port(&format!("p{n}")) })
        .collect();
    let mut cables = Vec::new();
    for (i, (label, thing, n, vlan)) in FOUND.iter().enumerate() {
        let own = &mut switch.interfaces[n - 1];
        (own.vlan, own.notes, own.speed) = (Some(*vlan), Some((*thing).into()), Some("1G".into()));
        let (front, port) = (format!("ppf{}", i + 1), format!("p{n}"));
        cables
            .push(RackCable { label: Some((*label).into()), ..cable(label, ("pp", &front), ("sw", &port)) });
    }
    let panel = Device { name: "PP-01".into(), ru: Some(18), rack_id: Some("r1".into()), ..panel("pp", 12) };
    let mut doc = document([rack("r1", 24)], [switch, panel], cables);
    let names = [(10, "Staff"), (20, "Voice"), (30, "Cameras"), (40, "Wireless")];
    doc.vlans.extend(names.map(|(number, name)| Vlan::new(number, name)));
    doc
}

fn go(doc: &mut Document, cable: &str, to: usize) -> Went {
    let went = move_all(doc, &[(cable.into(), Plug::B, sw(to))], METRES);
    went.unwrap_or_else(|why| panic!("{cable} to {to}: {why}")).remove(0)
}

fn port_at<'a>(doc: &'a Document, at: &PortRef) -> &'a Interface {
    doc.devices.get(at.device_id.as_str()).unwrap().interface(at.iface_id.as_str()).unwrap()
}

fn set(doc: &mut Document, at: &PortRef, change: impl Fn(&mut Interface)) {
    doc.devices.update(at.device_id.as_str(), |d| {
        d.interfaces.iter_mut().filter(|p| p.id == at.iface_id).for_each(&change);
    });
}

fn odd_cables(doc: &Document) -> Vec<Id> {
    odds(doc).into_iter().map(|o| o.cable).collect()
}

#[test]
fn a_clean_up_with_nine_moves_loses_no_vlan_unnoticed() {
    let mut doc = shop();
    assert!(odd_cables(&doc).is_empty(), "as found, all is well");
    let mut asked = Vec::new();
    for (cable, to) in PLAN {
        let went = go(&mut doc, cable, to);
        if went.is_question() {
            asked.push(cable);
        }
        let (_, thing, _, vlan) = FOUND.iter().find(|f| f.0 == cable).unwrap();
        assert_eq!((went.thing.as_str(), went.needs.untagged), (*thing, Some(*vlan)));
        // The note is of what hangs there, so it goes with it, and Find finds the till.
        assert_eq!(went.note, NoteWent::Along((*thing).into()), "{cable}");
        assert_eq!(port_at(&doc, &sw(to)).notes.as_deref(), Some(*thing));
        assert_eq!(port_at(&doc, &went.from).notes, None);
    }
    assert_eq!(asked, ["P-12", "P-03", "P-01", "P-11", "P-15", "P-16", "P-17", "P-20"], "all but the till");

    // Nobody answered. Each is still there, after the file was closed and opened too.
    let text = nexmap_model::to_json(&doc).unwrap();
    let mut doc = nexmap_model::load(text.as_bytes()).unwrap().document;
    let eight = odd_cables(&doc);
    assert_eq!(eight.len(), 8);
    assert!(!eight.contains(&"P-06".into()));

    // The suggestion speaks for all, and one press brings all the VLANs.
    let list = analyse(&doc, crate::Focus::default()).suggestions;
    let one = list.iter().find(|s| s.id == crate::suggestions::OTHER_VLAN).expect("a suggestion");
    assert_eq!((one.title.as_str(), one.count), ("8 cables end in another VLAN", 8));
    let fix = one.fix.clone().unwrap();
    assert_eq!(fix.label(), "Take all 8 along");
    assert!(!fix.is_safe(), "it writes on the switch, so a person says so");
    assert_eq!(fix.apply(&mut doc, METRES), 8);
    assert!(odd_cables(&doc).is_empty());
    for (cable, to) in PLAN {
        let vlan = FOUND.iter().find(|f| f.0 == cable).unwrap().3;
        assert_eq!(port_at(&doc, &sw(to)).vlan, Some(vlan), "{cable}");
    }
}

#[test]
fn the_question_names_the_thing_and_both_vlans() {
    let mut doc = shop();
    go(&mut doc, "P-12", 12);
    go(&mut doc, "P-06", 6);
    let went = go(&mut doc, "P-03", 3);
    assert_eq!(went.words(&doc), "Phone 3 is in VLAN 20 Voice. SW-FRONT port Gi1/0/3 is in VLAN 10 Staff.");
    assert!(take_along(&mut doc, &went.cable, went.plug));
    assert_eq!(port_at(&doc, &sw(3)).vlan, Some(20));
    // The old port keeps what it was set to: nobody asked for that.
    assert_eq!(port_at(&doc, &sw(35)).vlan, Some(20));

    // Meant to change: it is in the new one from now on, and asks no more.
    let went = go(&mut doc, "P-01", 1);
    assert!(went.is_question());
    accept(&mut doc, &went.cable, went.plug);
    assert_eq!(odd_cables(&doc), ["P-12".into()] as [Id; 1], "nobody has answered that one");
    assert_eq!(port_at(&doc, &sw(1)).vlan, Some(1));
}

/// It is said when the cable is moved, and the message goes.
#[test]
fn a_vlan_that_the_new_port_does_not_name_stays_in_suggestions() {
    let mut doc = shop();
    set(&mut doc, &sw(43), |p| p.vlan = None);
    let went = go(&mut doc, "P-15", 43);
    assert!(went.not_known().contains("its VLAN") && !went.is_question());
    let list = analyse(&doc, crate::Focus::default()).suggestions;
    let one = list.iter().find(|s| s.id == crate::suggestions::NO_VLAN).expect("a suggestion");
    assert_eq!((one.title.as_str(), one.count), ("1 cable is in a port that names no VLAN", 1));
    assert!(one.detail.contains("AP hall") && one.detail.contains("VLAN 40 Wireless"), "{}", one.detail);
    assert_eq!(one.fix.clone().unwrap().apply(&mut doc, METRES), 1);
    assert_eq!(port_at(&doc, &sw(43)).vlan, Some(40));
    assert!(open(&doc).is_empty());

    // Where the switch names no VLAN at all, nobody is asked for all of them.
    (1..=48).for_each(|n| set(&mut doc, &sw(n), |p| p.vlan = None));
    assert!(open(&doc).is_empty());
}

#[test]
fn two_cables_change_places_with_their_notes() {
    let mut doc = shop();
    let moves = swap(&doc, "P-06", Plug::B, &sw(35)).unwrap();
    let both = move_all(&mut doc, &moves, METRES).unwrap();
    let ends = |doc: &Document, id: &str| doc.rack_cables.get(id).unwrap().b_end.clone();
    assert_eq!((ends(&doc, "P-06"), ends(&doc, "P-03")), (sw(35), sw(3)));
    assert_eq!(port_at(&doc, &sw(35)).notes.as_deref(), Some("Till 1"));
    assert_eq!(port_at(&doc, &sw(3)).notes.as_deref(), Some("Phone 3"));
    assert!(both.iter().all(Went::is_question), "each is in the VLAN of the other now");
    for went in &both {
        assert!(take_along(&mut doc, &went.cable, went.plug));
    }
    assert_eq!((port_at(&doc, &sw(35)).vlan, port_at(&doc, &sw(3)).vlan), (Some(10), Some(20)));
    assert!(odd_cables(&doc).is_empty());
}

#[test]
fn three_that_wait_for_each_other_get_there_by_changing_places() {
    // Desk 1 to 35, the till to 6 and phone 3 to 3: each port is used by the next.
    let mut doc = shop();
    for (cable, to) in [("P-12", 35), ("P-06", 6)] {
        let taken = move_all(&mut doc, &[(cable.into(), Plug::B, sw(to))], METRES);
        assert!(matches!(taken, Err(ConnectError::Taken { .. })), "{taken:?}");
        let moves = swap(&doc, cable, Plug::B, &sw(to)).unwrap();
        move_all(&mut doc, &moves, METRES).unwrap();
    }
    let ends = |id: &str| doc.rack_cables.get(id).unwrap().b_end.clone();
    assert_eq!((ends("P-12"), ends("P-06"), ends("P-03")), (sw(35), sw(6), sw(3)));
    let notes = [35, 6, 3].map(|n| port_at(&doc, &sw(n)).notes.clone().unwrap());
    assert_eq!(notes, ["Desk 1", "Till 1", "Phone 3"]);
    assert_eq!(odd_cables(&doc), ["P-12".into(), "P-03".into()] as [Id; 2], "the till is in its VLAN again");

    // All three at once is one step as well.
    let mut doc = shop();
    let ring = [("P-12", 35), ("P-06", 6), ("P-03", 3)].map(|(c, n)| (Id::from(c), Plug::B, sw(n)));
    assert_eq!(move_all(&mut doc, &ring, METRES).unwrap().len(), 3);
    assert_eq!(odd_cables(&doc).len(), 2);
}

#[test]
fn the_other_one_moves_out_of_the_way_and_its_vlan_comes_first() {
    let mut doc = shop();
    set(&mut doc, &sw(40), |p| p.vlan = Some(10));
    set(&mut doc, &sw(41), |p| p.vlan = None);
    let places = places(&doc, "P-12", Plug::B);
    assert_eq!(places[0].port, sw(40), "in its VLAN, however far");
    assert_eq!(places[0].fits, Some(true));
    assert_eq!((&places[1].port, places[1].fits), (&sw(41), None), "then one that says nothing");
    assert_eq!((&places[2].port, places[2].fits), (&sw(7), Some(false)), "then the nearest of the others");
    assert_eq!(places.len(), 48 - 9, "all that are free");

    let went =
        move_all(&mut doc, &[("P-12".into(), Plug::B, sw(40)), ("P-06".into(), Plug::B, sw(6))], METRES);
    assert!(went.unwrap().iter().all(|w| !w.is_question()));
    assert_eq!(port_at(&doc, &sw(40)).notes.as_deref(), Some("Desk 1"));
    assert_eq!(port_at(&doc, &sw(6)).notes.as_deref(), Some("Till 1"));
}

#[test]
fn a_move_that_cannot_be_leaves_everything_as_it_was() {
    let mut doc = shop();
    let before = doc.clone();
    let bad = [("P-12".into(), Plug::B, sw(40)), ("P-06".into(), Plug::B, sw(5))];
    assert!(move_all(&mut doc, &bad, METRES).is_err());
    let twice = [("P-12".into(), Plug::B, sw(40)), ("P-06".into(), Plug::B, sw(40))];
    assert!(move_all(&mut doc, &twice, METRES).is_err());
    assert_eq!(doc, before);
}

#[test]
fn a_phone_with_a_computer_behind_it_needs_both_vlans() {
    let mut doc = shop();
    set(&mut doc, &sw(6), |p| p.tagged_vlans = vec![20]);
    set(&mut doc, &sw(12), |p| p.vlan = Some(10));
    let went = go(&mut doc, "P-12", 12);
    assert!(went.is_question(), "the computer works, and the phone does not");
    assert_eq!(
        went.words(&doc),
        "Desk 1 is in VLAN 10 Staff, with VLAN 20 Voice tagged. \
         SW-FRONT port Gi1/0/12 is in VLAN 10 Staff, with none tagged."
    );
    assert!(take_along(&mut doc, &went.cable, went.plug));
    let now = port_at(&doc, &sw(12));
    assert_eq!((now.vlan, &now.tagged_vlans), (Some(10), &vec![20]));
}

#[test]
fn an_access_point_takes_its_whole_trunk_along() {
    let mut doc = shop();
    set(&mut doc, &sw(21), |p| p.tagged_vlans = vec![10, 30, 20]);
    set(&mut doc, &sw(15), |p| (p.vlan, p.tagged_vlans) = (Some(40), vec![10, 20]));
    set(&mut doc, &sw(16), |p| (p.vlan, p.tagged_vlans) = (Some(40), vec![10, 20, 30, 50]));
    let went = go(&mut doc, "P-15", 15);
    assert!(went.is_question(), "one of its networks is missing");
    // More than it needs is no harm to it.
    assert!(!go(&mut doc, "P-15", 16).is_question());
    assert!(odd_cables(&doc).is_empty());
    let went = go(&mut doc, "P-15", 17);
    assert!(take_along(&mut doc, &went.cable, went.plug));
    let now = port_at(&doc, &sw(17));
    assert_eq!((now.vlan, now.tagged_vlans.len()), (Some(40), 3));
}

#[test]
fn a_port_that_says_nothing_is_not_known_and_no_warning() {
    let mut doc = shop();
    set(&mut doc, &sw(12), |p| p.vlan = None);
    let went = go(&mut doc, "P-12", 12);
    assert!(!went.is_question());
    assert!(went.not_known().contains("VLAN"), "{}", went.not_known());
    assert!(odd_cables(&doc).is_empty());
    // Once the port says what it is set to, it counts.
    set(&mut doc, &sw(12), |p| p.vlan = Some(1));
    assert_eq!(odd_cables(&doc), ["P-12".into()] as [Id; 1]);
    // A port that said nothing gives nothing to compare with.
    set(&mut doc, &sw(5), |p| p.vlan = None);
    assert!(!go(&mut doc, "P-01", 1).is_question());
}

#[test]
fn what_is_moved_at_the_panel_leaves_the_switch_as_it_is() {
    let mut doc = shop();
    set(&mut doc, &at("pp", "ppf12"), |p| p.notes = Some("Outlet 2.14".into()));
    let went = move_all(&mut doc, &[("P-12".into(), Plug::A, at("pp", "ppf11"))], METRES).unwrap();
    assert!(!went[0].is_question());
    assert_eq!(went[0].note, NoteWent::None);
    assert_eq!(port_at(&doc, &sw(6)).notes.as_deref(), Some("Desk 1"));
}

#[test]
fn a_note_that_is_there_already_is_kept_until_somebody_says() {
    let mut doc = shop();
    set(&mut doc, &sw(12), |p| p.notes = Some("Loose latch".into()));
    let went = go(&mut doc, "P-12", 12);
    let stayed = NoteWent::Stayed { own: "Desk 1".into(), there: "Loose latch".into() };
    assert_eq!(went.note, stayed);
    assert_eq!(port_at(&doc, &sw(6)).notes.as_deref(), Some("Desk 1"), "nothing is lost");
    assert_eq!(went.replaces(&doc), "VLAN 1 and the note \"Loose latch\"");
    went.bring(&mut doc);
    assert_eq!(port_at(&doc, &sw(12)).notes.as_deref(), Some("Desk 1"));
    assert_eq!((port_at(&doc, &sw(12)).vlan, &port_at(&doc, &sw(6)).notes), (Some(10), &None));
}

#[test]
fn a_port_without_power_or_a_slower_one_is_said() {
    let mut doc = shop();
    let kind = |doc: &mut Document, n, kind: &str| set(doc, &sw(n), |p| p.kind = Some(kind.into()));
    // Nothing says so: not known, and no warning.
    let went = go(&mut doc.clone(), "P-15", 15);
    assert_eq!((went.power, went.slower.is_some()), (Power::NotKnown, false));
    assert_eq!(went.not_known(), "its speed, and whether it gives power (PoE)");

    kind(&mut doc, 21, "RJ45 PoE+");
    kind(&mut doc, 15, "RJ45");
    kind(&mut doc, 16, "RJ45 PoE");
    set(&mut doc, &sw(15), |p| p.speed = Some("100M".into()));
    let went = go(&mut doc.clone(), "P-15", 15);
    assert_eq!((went.power, went.slower.clone()), (Power::Lost, Some(("1G".into(), "100 Mb/s".into()))));
    assert_eq!(went.warnings().len(), 2);
    assert_eq!(go(&mut doc, "P-15", 16).power, Power::Same);

    // A camera that has a cord of its own needs none, and neither does a computer.
    let mut camera = with_ports(Device { name: "CAM-1".into(), ..device("cam", Camera) }, 2);
    camera.interfaces[1].name = "DC in".into();
    camera.interfaces[1].kind = Some("C14".into());
    let strip = strip("pdu", nexmap_model::PowerFeed::A, 4, 20);
    doc.devices.extend([camera, with_ports(device("pc", EndUser), 1), strip]);
    doc.rack_cables
        .extend([cable("c", ("cam", "cam-0"), ("sw", "p40")), cable("d", ("pc", "pc-0"), ("sw", "p42"))]);
    for n in [40, 42] {
        kind(&mut doc, n, "RJ45 PoE");
    }
    for n in [41, 43] {
        kind(&mut doc, n, "RJ45");
    }
    assert_eq!(go(&mut doc.clone(), "c", 41).power, Power::Lost);
    assert_eq!(go(&mut doc.clone(), "d", 43).power, Power::Same);
    doc.rack_cables.extend([cable("cord", ("cam", "cam-1"), ("pdu", "pdu-o1"))]);
    assert_eq!(go(&mut doc, "c", 41).power, Power::Same);
}

#[test]
fn a_thing_that_is_in_the_design_goes_by_its_name() {
    let mut doc = shop();
    doc.devices.extend([Device { name: "Front phone".into(), ..with_ports(device("phone", IpPhone), 1) }]);
    doc.rack_cables.extend([cable("in-wall", ("phone", "phone-0"), ("pp", "ppr3"))]);
    assert_eq!(go(&mut doc, "P-03", 3 + 40).thing, "Front phone");
}

/// Gear of the library that is sold as giving power says so at each port, so nobody is asked.
#[test]
fn a_poe_switch_of_the_library_is_known_to_give_power() {
    for (key, gives) in [("sw-48-up", 48), ("sw-24-up", 24), ("sw-48", 0)] {
        let made = crate::catalogue::gear(key).unwrap().device("sw", "l".into());
        let sure = made.interfaces.iter().filter(|p| gives_power(&made, p) == Some(true)).count();
        assert_eq!(sure, gives, "{key}");
    }
}

/// People write it in many ways, and a "no" may be about something else.
#[test]
fn what_a_port_says_of_its_power_is_read_as_people_write_it() {
    for (kind, gives) in [
        ("RJ45 PoE+", Some(true)),
        ("RJ45 PoE+ / no LLDP", Some(true)),
        ("RJ45, 802.3af", Some(true)),
        ("RJ45 802.3bt Type 4", Some(true)),
        ("RJ45 PoE: no", Some(false)),
        ("RJ45 PoE off", Some(false)),
        ("RJ45, no 802.3at", Some(false)),
        ("RJ45 PoE no longer", Some(false)),
        ("RJ45 without PoE", Some(false)),
        ("RJ45 802.3z", None),
        ("RJ45", None),
    ] {
        let port = Interface { kind: Some(kind.into()), ..Interface::new("Gi1") };
        let switch = Device::new(Switch, 0., 0., "l".into());
        let switch = Device { interfaces: vec![port.clone()], ..switch };
        assert_eq!(gives_power(&switch, &port), gives, "{kind}");
    }
}
