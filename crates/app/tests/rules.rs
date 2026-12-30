//! Rules in the editor: seeing what a repair or a delete will do before it does it.

#![allow(clippy::unwrap_used)]

use std::{cell::RefCell, collections::HashSet, rc::Rc};

use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{
    AppContext as _, Entity, Focusable as _, Modifiers, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext, point, px, size,
};
use nexmap_app::editor::{
    AddressPorts, AllowRefused, AssignAddresses, ConnectToInternet, DistributeAcross, Event, FixRules,
    FixSafe, JoinTogether, LoadRules, RouteAround, SaveRules, SegmentSelection, Session, Tab, Ungroup,
    Workbench,
};
use nexmap_engine::rules::{BuiltIn, evaluate, make_rule};
use nexmap_model::{CustomRule, Device, DeviceType, Document, Id, Interface, Link, RuleKind, Subnet};

type Told = Rc<RefCell<Vec<(String, bool)>>>;

/// Devices in a row, by "type:id", linked by "a-b".
fn design(devices: &str, links: &str) -> Document {
    let mut document = Document::new("Test");
    let layer = document.layers.at(0).unwrap().id.clone();
    for (i, word) in devices.split_whitespace().enumerate() {
        let (kind, id) = word.split_once(':').unwrap();
        let device = Device::new(DeviceType::from(kind), 200. * i as f64, 0., layer.clone());
        document.devices.insert(Device { id: id.into(), name: id.into(), ..device });
    }
    for word in links.split_whitespace() {
        let (a, b) = word.split_once('-').unwrap();
        document.links.insert(Link { id: word.into(), ..Link::new(a.into(), b.into(), layer.clone()) });
    }
    document
}

fn rule(document: &mut Document, id: &str, kind: RuleKind, role: &str, target: &str, minimum: usize) {
    let rule = make_rule(kind, role, target, minimum);
    document.custom_rules.insert(CustomRule { id: id.into(), ..rule });
}

struct Bench {
    view: Entity<Workbench>,
    session: Entity<Session>,
    told: Told,
}

impl Bench {
    fn open(document: Document, cx: &mut TestAppContext) -> (Self, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            nexmap_app::editor::init(cx);
            cx.set_reduce_motion(true);
        });
        let session = cx.new(|_| Session::new(document));
        let (view, cx) = cx.add_window_view({
            let session = session.clone();
            |window, cx| Workbench::new(session, window, cx)
        });
        let told = Told::default();
        let heard = told.clone();
        cx.update(|_, cx| {
            cx.subscribe(&session, move |_, event, _| {
                if let Event::Notice(n) = event {
                    heard.borrow_mut().push((n.text.to_string(), n.refused));
                }
            })
            .detach();
        });
        cx.simulate_resize(size(px(1440.), px(900.)));
        cx.update(|window, cx| view.focus_handle(cx).focus(window, cx));
        settle(cx);
        (Self { view, session, told }, cx)
    }

    fn select(&self, ids: &str, cx: &mut VisualTestContext) {
        let ids: HashSet<Id> = ids.split_whitespace().map(Id::from).collect();
        self.session.update(cx, |s, cx| s.select(ids, false, cx));
        settle(cx);
    }

    fn read<T>(&self, cx: &mut VisualTestContext, read: impl FnOnce(&Document) -> T) -> T {
        self.session.read_with(cx, |s, _| read(s.document()))
    }

    fn shown(&self, cx: &mut VisualTestContext) -> Vec<(String, Vec<String>)> {
        self.view.read_with(cx, |b, _| b.reviewed())
    }

    fn last(&self) -> String {
        self.told.borrow().last().map(|(text, _)| text.clone()).unwrap_or_default()
    }

    fn press(&self, label: &str, cx: &mut VisualTestContext) {
        let at = cx.update(|window, cx| {
            window.render_frame(cx);
            window.find_by_label(label).bounds().center()
        });
        cx.simulate_click(at, Modifiers::default());
        settle(cx);
    }
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
    }
    cx.run_until_parked();
}

fn run(action: impl gpui_kit::Action, cx: &mut VisualTestContext) {
    cx.dispatch_action(action);
    settle(cx);
}

#[gpui_kit::test]
fn a_repair_is_shown_before_it_is_made_and_is_one_step(cx: &mut TestAppContext) {
    let mut document = design("switch:a switch:SW-1 firewall:f", "a-f SW-1-f");
    rule(&mut document, "named", RuleKind::Naming, "switch", "SW-#", 0);
    rule(&mut document, "two", RuleKind::Count, "firewall", "", 2);
    document.links.retain(|_| false);
    let (bench, cx) = Bench::open(document.clone(), cx);
    run(FixRules, cx);
    let shown = bench.shown(cx);
    assert_eq!(shown[0].1, ["Rename a to SW-2", "Add f 2 beside f"]);
    assert!(bench.read(cx, |d| *d == document), "nothing changes before it is accepted");

    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(bench.shown(cx).is_empty() && bench.read(cx, |d| *d == document));

    run(FixRules, cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(bench.read(cx, |d| evaluate(d).is_empty()));
    cx.simulate_keystrokes("secondary-z");
    assert!(bench.read(cx, |d| *d == document));
}

#[gpui_kit::test]
fn a_change_that_is_out_of_date_is_worked_out_again(cx: &mut TestAppContext) {
    let mut document = design("switch:a switch:b", "");
    rule(&mut document, "named", RuleKind::Naming, "switch", "SW-#", 0);
    let (bench, cx) = Bench::open(document, cx);
    run(FixRules, cx);
    bench.session.update(cx, |s, cx| {
        s.edit("Rename", cx, |d| {
            d.devices.update("a", |d| d.name = "SW-1".into());
        })
    });
    settle(cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(bench.shown(cx)[0].1, ["Rename b to SW-2"], "it is shown again, not made");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(bench.read(cx, |d| d.devices.get("a").unwrap().name.clone()), "SW-1");
}

#[gpui_kit::test]
fn a_delete_says_what_it_would_break_and_does_nothing_until_told(cx: &mut TestAppContext) {
    let mut document = design("firewall:f1 firewall:f2 server:s", "f1-s");
    rule(&mut document, "two", RuleKind::Count, "firewall", "", 2);
    let (bench, cx) = Bench::open(document, cx);
    // Nothing rests on the server, so it just goes.
    bench.select("s", cx);
    cx.simulate_keystrokes("delete");
    settle(cx);
    assert_eq!(bench.read(cx, |d| d.devices.len()), 2);

    bench.select("f1", cx);
    cx.simulate_keystrokes("delete");
    settle(cx);
    assert_eq!(bench.shown(cx), [("At least 2 “firewall”".to_owned(), vec!["1 short".to_owned()])]);
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(bench.read(cx, |d| d.devices.len()), 2, "Enter does not confirm a delete");
    bench.press("Delete anyway", cx);
    assert_eq!(bench.read(cx, |d| d.devices.len()), 1);
}

#[gpui_kit::test]
fn deleting_what_an_enforced_rule_needs_also_stops_enforcing_it(cx: &mut TestAppContext) {
    let mut document = design("firewall:f1 firewall:f2", "");
    rule(&mut document, "two", RuleKind::Count, "firewall", "", 2);
    document.enforced_rules = Some(vec!["two".into()]);
    let (bench, cx) = Bench::open(document.clone(), cx);
    bench.select("f1", cx);
    cx.simulate_keystrokes("delete");
    settle(cx);
    bench.press("Stop enforcing and delete", cx);
    assert_eq!(bench.read(cx, |d| (d.devices.len(), d.enforced_rules.clone())), (1, None));
    cx.simulate_keystrokes("secondary-z");
    assert!(bench.read(cx, |d| *d == document), "one undo brings both back");
}

#[gpui_kit::test]
fn an_edit_that_was_taken_back_can_be_made_anyway(cx: &mut TestAppContext) {
    let mut document = design("switch:SW-1", "");
    rule(&mut document, "named", RuleKind::Naming, "switch", "SW-#", 0);
    document.enforced_rules = Some(vec!["named".into()]);
    let (bench, cx) = Bench::open(document, cx);
    let rename = |bench: &Bench, cx: &mut VisualTestContext| {
        bench.session.update(cx, |s, cx| {
            s.type_in("name", "Name", cx, |d| {
                d.devices.update("SW-1", |d| d.name = "Core".into());
            });
            s.finish_typing(cx);
        });
        settle(cx);
    };
    let name = |d: &Document| d.devices.get("SW-1").unwrap().name.clone();
    rename(&bench, cx);
    assert_eq!(bench.read(cx, name), "SW-1");
    bench.press("Make it anyway", cx);
    assert_eq!(bench.read(cx, |d| (name(d), d.enforced_rules.clone())), ("Core".into(), None));
    bench.session.update(cx, |s, cx| s.undo(cx));
    assert_eq!(bench.read(cx, |d| d.enforced_rules.as_ref().map(Vec::len)), Some(1));

    // It is not brought back over work done since.
    rename(&bench, cx);
    bench.session.update(cx, |s, cx| {
        s.edit("Note", cx, |d| {
            d.devices.update("SW-1", |d| d.notes = Some("Newer".into()));
        })
    });
    run(AllowRefused, cx);
    assert_eq!(bench.read(cx, name), "SW-1");
    assert_eq!(bench.last(), "No change has been taken back.");
}

#[gpui_kit::test]
fn new_devices_follow_a_naming_rule_even_when_it_is_enforced(cx: &mut TestAppContext) {
    let mut document = design("switch:SW-1", "");
    rule(&mut document, "named", RuleKind::Naming, "switch", "SW-#", 0);
    document.enforced_rules = Some(vec!["named".into()]);
    let (bench, cx) = Bench::open(document, cx);
    let id = bench.session.update(cx, |s, cx| s.add_device(DeviceType::Switch, Default::default(), cx));
    let name = bench.read(cx, |d| d.devices.get(id.unwrap().as_str()).unwrap().name.clone());
    assert_eq!(name, "SW-2");
}

#[gpui_kit::test]
fn rules_go_out_to_a_file_and_come_back_into_another_design(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("standards.nexrules");
    let mut document = design("switch:a", "");
    document.invariants = vec![BuiltIn::EveryDeviceNamed.id().into()];
    rule(&mut document, "two", RuleKind::Count, "firewall", "", 2);
    document.enforced_rules = Some(vec!["two".into()]);
    {
        let (_, cx) = Bench::open(document, cx);
        run(SaveRules, cx);
        cx.simulate_new_path_selection(|_| Some(path.clone()));
        settle(cx);
    }
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("nexmap-rules"), "{text}");

    let (bench, cx) = Bench::open(design("switch:b", ""), cx);
    run(LoadRules, cx);
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    settle(cx);
    let shown = bench.shown(cx);
    assert_eq!(shown[0].0, "Rules from standards.nexrules");
    assert_eq!(shown[0].1, ["Add: Every device is named", "Add: At least 2 “firewall”, and enforce it"]);
    cx.simulate_keystrokes("enter");
    settle(cx);
    let counts =
        |d: &Document| (d.invariants.len(), d.custom_rules.len(), d.enforced_rules.iter().flatten().count());
    assert_eq!(bench.read(cx, counts), (1, 1, 1));
}

#[gpui_kit::test]
fn commands_with_nothing_to_do_say_so(cx: &mut TestAppContext) {
    let (bench, cx) = Bench::open(design("switch:a switch:b", ""), cx);
    bench.select("a b", cx);
    run(Ungroup, cx);
    assert_eq!(bench.last(), "Nothing that is selected is in a group.");
    run(DistributeAcross, cx);
    assert!(bench.last().starts_with("Select three or more"), "{}", bench.last());
    run(RouteAround, cx);
    assert_eq!(bench.last(), "Nothing that is selected has a link.");
    run(ConnectToInternet, cx);
    assert!(bench.last().starts_with("There is no router or firewall"), "{}", bench.last());
    run(AddressPorts, cx);
    assert!(bench.last().starts_with("No port needs an address"), "{}", bench.last());
}

#[gpui_kit::test]
fn assigning_addresses_tells_the_truth(cx: &mut TestAppContext) {
    let mut document = design("server:a server:b server:c isp:i", "");
    document.subnets.insert(Subnet::new("10.0.0.0/30"));
    let (bench, cx) = Bench::open(document, cx);
    run(AssignAddresses, cx);
    let full = "2 devices were given addresses. One device has no address. \
        The subnets they could be in are full. Add one in the IP plan.";
    assert_eq!(bench.last(), full);
    bench.select("i", cx);
    run(AssignAddresses, cx);
    assert_eq!(bench.last(), "Nothing that is selected can have an address.");
    bench.select("a", cx);
    run(AssignAddresses, cx);
    assert_eq!(bench.last(), "Every selected device that can have an address has one.");
    bench.session.update(cx, |s, cx| {
        s.select(HashSet::new(), false, cx);
        s.edit("Break", cx, |d| {
            let id = d.subnets.at(0).unwrap().id.clone();
            d.subnets.update(id.as_str(), |s| s.cidr = "ten dot".into());
        })
    });
    run(AssignAddresses, cx);
    assert!(bench.last().contains("No subnet in the IP plan can be read"), "{}", bench.last());
}

#[gpui_kit::test]
fn a_selection_becomes_a_subnet_and_its_ports_are_addressed(cx: &mut TestAppContext) {
    let mut document = design("router:r server:a server:b", "");
    document.devices.update("a", |d| d.interfaces = vec![Interface::new("eth0")]);
    let (bench, cx) = Bench::open(document, cx);
    bench.select("r a", cx);
    run(SegmentSelection, cx);
    let subnet =
        bench.read(cx, |d| d.subnets.at(0).map(|s| (s.name.clone(), s.cidr.clone(), s.gateway.clone())));
    let wanted = (Some("Segment".to_owned()), "10.0.0.0/24".to_owned(), Some("10.0.0.1".to_owned()));
    assert_eq!(subnet, Some(wanted));
    run(AddressPorts, cx);
    assert_eq!(bench.last(), "One port was given an address.");
    bench.read(cx, |d| {
        assert_eq!(d.devices.get("a").unwrap().interfaces[0].ip.as_deref(), Some("10.0.0.3"));
        assert_eq!(d.devices.get("b").unwrap().management_ip, None, "it was not selected");
    });
}

#[gpui_kit::test]
fn a_link_is_taken_round_the_device_it_ran_through(cx: &mut TestAppContext) {
    let (bench, cx) = Bench::open(design("switch:a switch:b switch:c", "a-c"), cx);
    run(RouteAround, cx);
    assert_eq!(bench.last(), "", "said by the window, not the design");
    let bends = bench.read(cx, |d| d.links.get("a-c").unwrap().waypoints.clone().unwrap());
    let middle = bench.read(cx, |d| d.devices.get("b").unwrap().bounds());
    assert!(bends.len() == 2 && bends.iter().all(|p| !middle.contains(*p)), "{bends:?}");
    cx.simulate_keystrokes("secondary-z");
    assert!(bench.read(cx, |d| d.links.get("a-c").unwrap().waypoints.is_none()));

    cx.simulate_keystrokes("secondary-a");
    run(JoinTogether, cx);
    // a and c are joined, so one more link takes in the third.
    assert_eq!(bench.read(cx, |d| d.links.len()), 2);
}

#[gpui_kit::test]
fn safe_fixes_are_offered_only_when_there_are_some(cx: &mut TestAppContext) {
    let mut document = design("switch:a switch:b", "a-b");
    for id in ["a", "b"] {
        document.devices.update(id, |d| d.management_ip = Some("10.0.0.5".into()));
    }
    let (bench, cx) = Bench::open(document, cx);
    bench.view.update(cx, |b, cx| b.open_tab(Tab::Checks, cx));
    settle(cx);
    let offered = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find_by_label("Fix what is safe").is_some()
        })
    };
    assert!(!offered(cx), "no subnet says where another address is free");
    bench.session.update(cx, |s, cx| {
        s.edit("Add subnet", cx, |d| {
            d.subnets.insert(Subnet { gateway: Some("10.0.0.1".into()), ..Subnet::new("10.0.0.0/24") });
        })
    });
    settle(cx);
    assert!(offered(cx));
    run(FixSafe, cx);
    let shown = bench.shown(cx);
    assert!(shown[0].1[0].contains("10.0.0.5 to 10.0.0.2"), "{shown:?}");
}

#[gpui_kit::test]
fn the_inspector_says_what_a_device_holds_up(cx: &mut TestAppContext) {
    let mut document = design("switch:acc switch:core", "acc-core");
    for id in ["acc", "core"] {
        document.devices.update(id, |d| d.role = Some(id.into()));
    }
    rule(&mut document, "wired", RuleKind::Connectivity, "acc", "core", 1);
    rule(&mut document, "named", RuleKind::Naming, "core", "CORE-#", 0);
    let (bench, cx) = Bench::open(document, cx);
    bench.select("core", cx);
    bench.press("Fix: Every “core” is named like “CORE-#”", cx);
    assert_eq!(bench.shown(cx)[0].1, ["Rename core to CORE-1"]);
}

#[gpui_kit::test]
fn a_rule_that_matches_no_device_does_not_say_it_is_kept(cx: &mut TestAppContext) {
    let mut document = design("server:nvr", "");
    document.subnets.insert(Subnet { name: Some("Doors".into()), ..Subnet::new("10.0.0.0/24") });
    rule(&mut document, "doors", RuleKind::Placement, "server", "Doors", 0);
    let (bench, cx) = Bench::open(document, cx);
    bench.view.update(cx, |b, cx| b.open_tab(Tab::Rules, cx));
    settle(cx);
    let sees = |name: &'static str, cx: &mut VisualTestContext| cx.debug_bounds(name).is_some();
    assert!(sees("rule-is-1 to fix", cx));
    bench.session.update(cx, |s, cx| {
        s.edit("Role", cx, |d| {
            d.devices.update("nvr", |d| d.role = Some("Recording".into()));
        })
    });
    settle(cx);
    assert!(sees("rule-is-No device matches", cx) && !sees("rule-is-Kept", cx));
    assert!(sees("rules-say-No rule is broken.", cx));
    run(FixRules, cx);
    assert_eq!(bench.view.read_with(cx, |b, _| b.notice_words()).unwrap(), "No rule is broken.");
    assert!(!sees("rule-why-doors", cx));
    // The row is below the ones that every design has.
    let list = cx.debug_bounds("rule-list").unwrap().center();
    cx.simulate_event(ScrollEvent {
        position: list,
        delta: ScrollDelta::Pixels(point(px(0.), px(-500.))),
        ..ScrollEvent::default()
    });
    settle(cx);
    bench.press("Why", cx);
    let (why, list) = (cx.debug_bounds("rule-why-doors").unwrap(), cx.debug_bounds("rule-list").unwrap());
    assert!(why.bottom() <= list.bottom() && why.top() >= list.top(), "{why:?} in {list:?}");

    // Given its type back, it is a server again, and at its place it keeps the rule.
    bench.session.update(cx, |s, cx| {
        s.edit("Role", cx, |d| {
            d.devices.update("nvr", |d| (d.role, d.management_ip) = (None, Some("10.0.0.5".into())));
        })
    });
    settle(cx);
    assert!(sees("rule-is-Kept", cx) && !sees("rule-why-doors", cx));
    assert!(sees("rules-say-Every rule is kept.", cx));
    run(FixRules, cx);
    assert_eq!(bench.view.read_with(cx, |b, _| b.notice_words()).unwrap(), "Every rule is kept.");
}

/// "This design has no desktop", said of a design with a PC in it.
#[gpui_kit::test]
fn every_name_the_app_has_for_a_type_finds_its_devices_in_a_rule(_: &mut TestAppContext) {
    use nexmap_engine::rules::{evaluate_rule, parse_rule, unmatched};
    let one = |kind: &DeviceType| {
        let mut document = Document::new("Test");
        let layer = document.layers.at(0).unwrap().id.clone();
        document.devices.insert(Device { name: "one".into(), ..Device::new(kind.clone(), 0., 0., layer) });
        document
    };
    let finds = |document: &Document, word: &str| {
        // As it is typed in a sentence, and as it may stand in a file.
        let read = parse_rule(document, &format!("every {word} is named X-#"));
        let read = read.unwrap_or_else(|| panic!("{word} is not read"));
        for rule in [read, make_rule(RuleKind::Naming, word, "X-#", 0)] {
            assert!(evaluate_rule(document, &rule).is_some(), "{word} finds nothing: {rule:?}");
            let mut with = document.clone();
            with.custom_rules.insert(rule);
            assert_eq!(unmatched(&with), [], "{word}");
        }
    };
    for kind in DeviceType::ALL {
        let document = one(kind);
        let shown = nexmap_art::Device::from_slug(kind.as_str()).unwrap().label();
        for name in [shown, kind.label(), kind.as_str()] {
            if !name.contains('/') {
                finds(&document, name);
                finds(&document, &format!("{}s", name.to_lowercase()));
            }
        }
    }
    for (kind, words) in [
        (DeviceType::EndUser, "pc,PCs,computer,computers,workstations,device,devices"),
        (DeviceType::IpPhone, "phone,phones,telephone"),
        (DeviceType::Mobile, "mobile,smartphone,smartphones,mobile phones"),
        (DeviceType::AccessPoint, "ap,APs,access points"),
        (DeviceType::Switch, "switches"),
        (DeviceType::Proxy, "proxies"),
    ] {
        words.split(',').for_each(|word| finds(&one(&kind), word));
    }
    // Neither is a phone: "every phone lives in Voice" would move the smartphone of a guest.
    let mut tablet = one(&DeviceType::Mobile);
    let rule = make_rule(RuleKind::Naming, "phone", "X-#", 0);
    assert_eq!(evaluate_rule(&tablet, &rule), None);
    let id = tablet.devices.at(0).unwrap().id.clone();
    tablet.devices.update(id.as_str(), |d| d.set_look("tablet"));
    finds(&tablet, "tablets");
    assert_eq!(evaluate_rule(&tablet, &rule), None);
}
