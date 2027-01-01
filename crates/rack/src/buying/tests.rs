use nexmap_model::{DeviceType::*, PowerFeed, RackCable};

use super::*;
use crate::{schedules::bill_of_materials, testing::*};

const M: LengthUnit = LengthUnit::Metres;

/// A switch, a panel, two outlets on the wall and a server, with patch cables and runs in the wall.
fn office() -> Document {
    let outlet = |id| with_ports(device(id, DeviceType::from("wall-outlet")), 2);
    let rear = |mut d: Device| {
        d.interfaces.iter_mut().skip(4).for_each(|p| p.side = Some(nexmap_model::Face::Rear));
        d
    };
    let gear = [
        Device { model: Some("C9200".into()), ..with_ports(racked("sw", Switch, 10, 1), 8) },
        rear(with_ports(racked("pp", PatchPanel, 9, 1), 8)),
        with_ports(racked("srv", Server, 5, 1), 2),
        outlet("o1"),
        outlet("o2"),
    ];
    let long = |id, a, b, metres: f64, colour: &str| RackCable {
        length_ft: Some(M.to_feet(metres)),
        color: colour.into(),
        kind: Some(nexmap_model::CableKind::Cat6a),
        ..cable(id, a, b)
    };
    let cables = [
        long("c1", ("sw", "sw-0"), ("pp", "pp-0"), 1., "#2563eb"),
        long("c2", ("sw", "sw-1"), ("pp", "pp-1"), 1., "#2563eb"),
        long("c3", ("sw", "sw-2"), ("srv", "srv-0"), 1., "#eab308"),
        long("w1", ("pp", "pp-4"), ("o1", "o1-0"), 20., "#2563eb"),
        long("w2", ("pp", "pp-5"), ("o2", "o2-0"), 15.5, "#2563eb"),
    ];
    document([rack("r1", 12)], gear, cables)
}

fn told(list: &Buying) -> Vec<(String, String, String)> {
    let one = |l: &Line| (l.name(M), l.amount(l.needed, M), l.amount(l.to_order(), M));
    list.lines.iter().map(one).collect()
}

fn line<'a>(list: &'a Buying, name: &str) -> &'a Line {
    list.lines.iter().find(|l| l.name(M).contains(name)).unwrap_or_else(|| panic!("{name}: {:?}", told(list)))
}

fn before(design: Document) -> There {
    There::Version { id: "v".into(), name: "As found".into(), design: design.into() }
}

#[test]
fn cables_are_told_apart_by_colour_and_those_in_the_wall_by_the_metre() {
    let list = buying(&office(), Scope::All, &There::Nothing, M);
    let cables: Vec<_> = told(&list).into_iter().filter(|l| l.0.contains("Cat 6A")).collect();
    let want = [("Cat 6A, 1 m, blue", "2"), ("Cat 6A, 1 m, yellow", "1"), ("Cat 6A", "35.5 m")];
    assert_eq!(cables, want.map(|(name, n)| (name.to_owned(), n.to_owned(), n.to_owned())));
    let wall = list.lines.iter().find(|l| l.is_by_length()).unwrap();
    assert_eq!((wall.remark().as_str(), wall.pieces), ("2 runs", 2));
    assert_eq!(list.there, None);

    let mut doc = office();
    doc.rack_cables.update("w2", |c| c.length_ft = None);
    let list = buying(&doc, Scope::All, &There::Nothing, M);
    let wall = list.lines.iter().find(|l| l.is_by_length()).unwrap();
    assert_eq!(
        (wall.amount(wall.needed, M).as_str(), wall.remark().as_str()),
        ("20 m", "2 runs, 1 without a length")
    );
}

#[test]
fn what_a_version_had_is_there_and_the_list_says_so() {
    let then = office();
    let mut now = then.clone();
    // The server gets a model, the switch becomes another one, and a second server comes.
    now.devices.update("srv", |d| d.model = Some("R650".into()));
    now.devices.update("sw", |d| d.model = Some("C9300".into()));
    now.devices.insert(Device { model: Some("R650".into()), ..with_ports(racked("srv2", Server, 4, 1), 2) });
    let list = buying(&now, Scope::All, &before(then), M);
    assert_eq!((line(&list, "R650").needed, line(&list, "R650").to_order()), (2., 1.));
    assert_eq!(line(&list, "C9300").to_order(), 1.);
    assert_eq!(line(&list, "1 m, blue").to_order(), 0.);
    let wall = list.lines.iter().find(|l| l.is_by_length()).unwrap();
    assert_eq!((wall.needed, wall.to_order()), (wall.there, 0.));
    // Nothing goes from the list. It is there with nothing to order.
    assert_eq!(list.lines.len(), buying(&now, Scope::All, &There::Nothing, M).lines.len());
    let said = list.there.unwrap();
    assert_eq!(said, "10 pieces on 7 lines count as there already, as in the version “As found”.");
}

#[test]
fn a_cable_that_goes_elsewhere_is_the_old_one_and_a_longer_one_is_new() {
    let then = office();
    let mut now = then.clone();
    now.rack_cables.update("c1", |c| c.a_end = at("sw", "sw-5"));
    now.rack_cables.update("c2", |c| c.length_ft = Some(M.to_feet(3.)));
    // Taken out and drawn again, as a new list of cables does it.
    let mut again = now.rack_cables.get("c3").unwrap().clone();
    now.rack_cables.remove("c3");
    again.id = "new".into();
    now.rack_cables.insert(again);
    let list = buying(&now, Scope::All, &before(then), M);
    assert_eq!(line(&list, "1 m, blue").to_order(), 0.);
    assert_eq!(line(&list, "1 m, yellow").to_order(), 0.);
    assert_eq!(line(&list, "3 m, blue").to_order(), 1.);
    let why = " 1 of them is one of the same sort that the design no longer has where it was.";
    assert!(list.there.as_ref().unwrap().ends_with(why), "{:?}", list.there);
}

/// One old thing cannot stand for two new ones.
#[test]
fn what_was_there_once_counts_once() {
    let then = office();
    let mut now = then.clone();
    let more = now.rack_cables.get("c3").unwrap().clone();
    now.rack_cables.insert(RackCable {
        id: "c4".into(),
        a_end: at("sw", "sw-6"),
        b_end: at("srv", "srv-1"),
        ..more
    });
    let list = buying(&now, Scope::All, &before(then), M);
    assert_eq!((line(&list, "yellow").needed, line(&list, "yellow").to_order()), (2., 1.));
}

#[test]
fn what_was_still_to_come_in_a_version_was_not_there() {
    let mut then = office();
    then.devices.update("srv", |d| d.status = Some(Lifecycle::Planned));
    let list = buying(&office(), Scope::All, &before(then.clone()), M);
    assert_eq!(line(&list, "Server").to_order(), 1.);
    assert_eq!(line(&list, "yellow").to_order(), 1., "its cable was to come with it");
    then.rack_cables.update("c3", |c| c.status = Some(Lifecycle::Active));
    assert_eq!(line(&buying(&office(), Scope::All, &before(then), M), "yellow").to_order(), 0.);
}

#[test]
fn what_is_not_planned_is_there_also_without_a_status() {
    let mut doc = office();
    for id in ["srv", "o1", "o2"] {
        doc.devices.update(id, |d| d.status = Some(Lifecycle::Planned));
    }
    let list = buying(&doc, Scope::All, &There::Marked, M);
    assert_eq!(line(&list, "C9200").to_order(), 0.);
    assert_eq!(line(&list, "1 m, blue").to_order(), 0., "both of its ends are there");
    assert_eq!(line(&list, "yellow").to_order(), 1.);
    assert_eq!(
        list.there.unwrap(),
        "2 things without a status count as there. 5 pieces on 4 lines count as there already, as they are not planned."
    );
    // The way out of that is one press.
    let mut after = doc.clone();
    assert_eq!(mark_as_planned(&mut after, &list.unsaid), 2);
    let list = buying(&after, Scope::All, &There::Marked, M);
    assert!(list.unsaid.is_empty() && line(&list, "C9200").to_order() == 1., "{:?}", list.there);
    assert_eq!(after.devices.iter().filter(|d| d.status == Some(Lifecycle::Planned)).count(), 5);
    // Counted another way, a status says nothing.
    assert!(buying(&doc, Scope::All, &There::Nothing, M).unsaid.is_empty());
    doc.rack_cables.update("c1", |c| c.status = Some(Lifecycle::Planned));
    assert_eq!(line(&buying(&doc, Scope::All, &There::Marked, M), "1 m, blue").to_order(), 1.);
}

#[test]
fn what_is_typed_counts_and_is_never_less_than_nothing() {
    let mut doc = office();
    let set = |doc: &mut Document, name: &str, what, text: &str| {
        let list = buying(doc, Scope::All, &There::Nothing, M);
        assert!(write(doc, line(&list, name), what, text, M));
    };
    let order = |doc: &Document, name: &str| {
        let list = buying(doc, Scope::All, &There::Nothing, M);
        line(&list, name).amount(line(&list, name).to_order(), M)
    };
    set(&mut doc, "1 m, blue", Typed::Spare, "3");
    assert_eq!(order(&doc, "1 m, blue"), "5");
    set(&mut doc, "1 m, blue", Typed::Have, "4");
    assert_eq!(order(&doc, "1 m, blue"), "1");
    set(&mut doc, "1 m, blue", Typed::Have, "40");
    assert_eq!(order(&doc, "1 m, blue"), "0");
    assert_eq!(doc.purchases.len(), 1);
    // A line that says nothing any more is forgotten.
    set(&mut doc, "1 m, blue", Typed::Have, "");
    set(&mut doc, "1 m, blue", Typed::Spare, " ");
    assert!(doc.purchases.is_empty());

    let list = buying(&doc, Scope::All, &There::Nothing, M);
    let wall = list.lines.iter().find(|l| l.is_by_length()).unwrap();
    assert!(write(&mut doc, wall, Typed::Have, "10,5 m", M));
    let list = buying(&doc, Scope::All, &There::Nothing, M);
    let wall = list.lines.iter().find(|l| l.is_by_length()).unwrap();
    assert_eq!(wall.amount(wall.to_order(), M), "25 m");
    let switch = line(&list, "C9200");
    for bad in ["x", "-1", "1.5", "1e99", "inf", "NaN"] {
        assert!(!write(&mut doc, switch, Typed::Spare, bad, M) && doc.purchases.len() == 1, "{bad}");
    }
}

#[test]
fn a_line_that_has_left_the_design_stays_and_says_so() {
    let mut doc = office();
    let list = buying(&doc, Scope::All, &There::Nothing, M);
    write(&mut doc, line(&list, "yellow"), Typed::Spare, "2", M);
    doc.rack_cables.remove("c3");
    let list = buying(&doc, Scope::All, &There::Nothing, M);
    let gone = line(&list, "yellow");
    assert_eq!((gone.needed, gone.to_order(), gone.remark().as_str()), (0., 0., "no longer in the design"));
    // Back again, it is the line that it was.
    doc.rack_cables.insert(office().rack_cables.get("c3").unwrap().clone());
    let list = buying(&doc, Scope::All, &There::Nothing, M);
    assert_eq!((line(&list, "yellow").to_order(), line(&list, "yellow").remark().as_str()), (3., ""));
}

#[test]
fn lines_of_ones_own_are_for_the_project_as_a_whole() {
    let mut doc = office();
    let id = add_line(&mut doc, " Cage nuts, M6 ");
    let list = buying(&doc, Scope::All, &There::Nothing, M);
    write(&mut doc, list.lines.last().unwrap(), Typed::Needed, "40", M);
    let list = buying(&doc, Scope::All, &There::Nothing, M);
    let own = list.lines.last().unwrap();
    assert_eq!(
        (own.name(M).as_str(), own.to_order(), own.purchase.as_ref()),
        ("Cage nuts, M6", 40., Some(&id))
    );
    write(&mut doc, own, Typed::Have, "15", M);
    write(&mut doc, own, Typed::Needed, "50", M);
    assert!(!write(&mut doc, own, Typed::Name, " ", M), "a line has a name");
    write(&mut doc, own, Typed::Note, "Shelf 4", M);
    let list = buying(&doc, Scope::All, &There::Nothing, M);
    assert_eq!(
        (list.lines.last().unwrap().to_order(), list.lines.last().unwrap().note.as_str()),
        (35., "Shelf 4")
    );
    let list = buying(&doc, Scope::Rack("r1"), &There::Nothing, M);
    assert!(list.lines.iter().all(|l| l.key.sort != Sort::Own && l.purchase.is_none()));
    // The file keeps it.
    let read = nexmap_model::load(nexmap_model::to_json(&doc).unwrap().as_bytes()).unwrap();
    assert_eq!(read.document.purchases, doc.purchases);
}

#[test]
fn a_planned_cord_is_on_the_line_that_it_has_once_it_is_drawn() {
    let server = |id: &str, ru| Device { watts: Some(100.), ..racked(id, Server, ru, 1) };
    let mut doc =
        document([rack("r1", 12)], [server("a", 5), server("b", 6), strip("pa", PowerFeed::A, 8, 12)], []);
    let list = buying(&doc, Scope::All, &There::Nothing, M);
    let cords: Vec<_> = list.lines.iter().filter(|l| l.planned > 0).collect();
    assert_eq!(cords.iter().map(|l| l.planned).sum::<usize>(), 2, "{:?}", told(&list));
    assert!(cords.iter().all(|l| l.remark() == "not drawn yet" && l.key.colour == "Black"));
    assert_eq!(list.left_out, [crate::schedules::strip_cords_words(1).unwrap()]);
    // Gear that was there had its cords, whether or not somebody drew them.
    let then = doc.clone();
    doc.devices.insert(server("c", 7));
    let list = buying(&doc, Scope::All, &before(then), M);
    let to_order: f64 = list.lines.iter().filter(|l| l.key.sort == Sort::Cable).map(Line::to_order).sum();
    assert_eq!(to_order, 1.);
}

/// Every piece of the design is on a line, whatever the design is, and no number makes sense below
/// nothing.
#[test]
fn nothing_is_left_out_whatever_the_design() {
    for seed in 0..40 {
        let mut dice = Dice(seed);
        let mut now = office();
        let mut then = office();
        for doc in [&mut now, &mut then] {
            if dice.one_in(2) {
                // One of these has no outlet left for the last of the gear.
                doc.devices.insert(strip("pa", PowerFeed::A, 1 + dice.below(3), 12));
            }
            for id in ["sw", "pp", "srv", "o1", "o2"] {
                if dice.one_in(4) {
                    doc.devices.remove(id);
                } else if dice.one_in(3) {
                    let all = [Lifecycle::Planned, Lifecycle::Decommissioned, Lifecycle::Maintenance];
                    doc.devices.update(id, |d| d.status = Some(all[dice.below(3)].clone()));
                }
            }
            for id in ["c1", "c2", "c3", "w1", "w2"] {
                if dice.one_in(3) {
                    doc.rack_cables.update(id, |c| c.length_ft = None);
                }
            }
        }
        for id in ["c1", "sw"] {
            let list = buying(&now, Scope::All, &There::Nothing, M);
            if let Some(line) = list.lines.get(dice.below(list.lines.len())).filter(|_| id != "sw") {
                write(&mut now, line, Typed::Have, &dice.below(5).to_string(), M);
            }
        }
        for scope in [Scope::All, Scope::Rack("r1")] {
            let bill = bill_of_materials(&now, scope, M);
            let small: usize = bill.modules.iter().map(|m| m.1).sum::<usize>()
                + bill.cables.iter().map(|c| c.count).sum::<usize>();
            // The install packet has the one list and the file the other, and both call a cable the same.
            let mut cables = BTreeMap::new();
            for own in &bill.cables {
                *cables.entry((own.name.as_str(), own.planned)).or_insert(0) += own.count;
            }
            for there in [There::Nothing, There::Marked, before(then.clone())] {
                let list = buying(&now, scope, &there, M);
                let racks: usize = bill.racks.iter().map(|r| r.1).sum();
                assert_eq!(list.pieces(), bill.quantity + small + racks, "{seed} {scope:?}");
                assert_eq!((list.quantity, list.elsewhere), (bill.quantity, bill.elsewhere));
                assert_eq!(list.left_out, bill.not_counted());
                let mut found = BTreeMap::new();
                for line in list.lines.iter().filter(|l| matches!(l.key.sort, Sort::Cable | Sort::Wall)) {
                    let name = line.key.model.as_str();
                    *found.entry((name, true)).or_insert(0) += line.planned;
                    *found.entry((name, false)).or_insert(0) += line.pieces - line.planned;
                }
                found.retain(|_, count| *count > 0);
                assert_eq!(found, cables, "{seed} {scope:?}");
                for line in &list.lines {
                    assert!(line.to_order() >= 0. && line.there <= line.needed, "{line:?}");
                    assert!(line.pieces_there <= line.pieces);
                }
            }
        }
    }
}

/// Two cells typed one after the other, before the list has been made anew.
#[test]
fn what_is_typed_from_an_old_list_is_not_lost() {
    let mut d = Document::new("x");
    let layer = d.layers.at(0).unwrap().id.clone();
    d.devices.insert(Device {
        vendor: Some("Harbour".into()),
        model: Some("H-1".into()),
        ..Device::new(DeviceType::Switch, 0., 0., layer)
    });
    let old = buying(&d, Scope::All, &There::Nothing, LengthUnit::Metres).lines[0].clone();
    assert!(write(&mut d, &old, Typed::Have, "2", LengthUnit::Metres));
    assert!(write(&mut d, &old, Typed::Spare, "3", LengthUnit::Metres));
    assert_eq!(d.purchases.len(), 1);
    let now = buying(&d, Scope::All, &There::Nothing, LengthUnit::Metres).lines[0].clone();
    assert_eq!((now.have, now.spare, now.to_order()), (Some(2.), Some(3.), 2.));
    // Emptied, and typed again in the list as it was.
    write(&mut d, &now, Typed::Have, "", LengthUnit::Metres);
    write(&mut d, &now, Typed::Spare, "", LengthUnit::Metres);
    assert!(d.purchases.is_empty());
    write(&mut d, &now, Typed::Have, "1", LengthUnit::Metres);
    assert_eq!(d.purchases.len(), 1);
}

#[test]
fn a_thousand_is_read_as_people_write_it() {
    for (text, whole, wanted) in [
        ("12", true, Some(12.)),
        ("1000", true, Some(1000.)),
        ("1,000", true, Some(1000.)),
        ("1.000", true, Some(1000.)),
        ("1 000", true, Some(1000.)),
        ("1\u{a0}000", false, Some(1000.)),
        ("1'000'000", false, Some(1_000_000.)),
        ("1,000,000", false, Some(1_000_000.)),
        ("1,000.5", false, Some(1000.5)),
        ("1.000,5", false, Some(1000.5)),
        ("1,5", false, Some(1.5)),
        ("1.5", false, Some(1.5)),
        ("0,125", false, Some(0.125)),
        (".5", false, Some(0.5)),
        ("10.25", false, Some(10.25)),
        // A thousand and a half, or one and a half.
        ("1,500", false, None),
        ("1.500", false, None),
        ("1,500", true, Some(1500.)),
        ("1,00,000", false, None),
        ("1,0000,000", false, None),
        ("10 00", true, None),
        ("-5", true, None),
        ("x", true, None),
        ("1e3", true, None),
        (",", false, None),
    ] {
        assert_eq!(super::read_number(text, whole), wanted, "{text} {whole}");
    }
    assert!(super::is_unclear("1,500 m") && !super::is_unclear("x") && !super::is_unclear("1,5"));
}

/// A rack is bought too. It has no status of its own, so it is there when something in it is.
#[test]
fn a_cabinet_is_on_the_list_and_there_when_something_in_it_is() {
    let mut doc = office();
    let rack = |doc: &Document, there: There| {
        let list = buying(doc, Scope::All, &there, M);
        let line = list.lines.into_iter().find(|l| l.key.sort == Sort::Rack).unwrap();
        (line.name(M), line.to_order())
    };
    assert_eq!(rack(&doc, There::Nothing), ("12U floor cabinet".to_owned(), 1.));
    assert_eq!(rack(&doc, There::Marked).1, 0.);
    let all: Vec<Id> = doc.devices.ids().cloned().collect();
    for id in &all {
        doc.devices.update(id.as_str(), |d| d.status = Some(Lifecycle::Planned));
    }
    assert_eq!(rack(&doc, There::Marked).1, 1.);
    let then = office();
    doc.racks.insert(nexmap_model::Rack::new("Second", 12));
    assert_eq!(rack(&doc, before(then)).1, 1.);
}
