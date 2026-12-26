use nexmap_model::DeviceType::*;

use super::*;

fn gear(kind: DeviceType) -> Device {
    Device { name: "Unit".into(), ..Device::new(kind, 0., 0., "l".into()) }
}
fn port(name: &str, kind: &str) -> Interface {
    Interface { kind: (!kind.is_empty()).then(|| kind.into()), ..Interface::new(name) }
}
fn ask(a: &str, b: &str) -> Answer {
    let (x, y) = (gear(Switch), gear(Switch));
    super::super::answer((&x, &port("One", a)), (&y, &port("Two", b)))
}
fn keys(a: &str, b: &str) -> Vec<&'static str> {
    match ask(a, b) {
        Answer::Between(between) => between.ways.iter().map(|w| w.key).collect(),
        other => panic!("{a} and {b}: {other:?}"),
    }
}
fn between(a: &str, b: &str) -> Between {
    match ask(a, b) {
        Answer::Between(between) => between,
        other => panic!("{a} and {b}: {other:?}"),
    }
}

#[test]
fn an_sfp_port_and_a_jack_are_told_apart_and_joined_with_a_module() {
    let found = between("SFP+", "RJ45");
    assert_eq!((found.case, found.case.is_needed()), (Case::CageJack, true));
    assert_eq!(
        found.why(),
        "One is an SFP+ port and Two is an RJ45 port. An SFP port is empty until a module is in it, \
         so an RJ45 plug has nothing to go in."
    );
    assert_eq!(keys("SFP+", "RJ45"), ["copper-10g", "copper-1g", "converter"]);
    // The module goes in the cage, on whichever side that is.
    let module = |way: &Way| match &way.what {
        What::Cable { modules, .. } => modules.map(|m| m.map(|m| m.key)),
        other => panic!("{other:?}"),
    };
    assert_eq!(module(&found.ways[0]), [Some("10gbase-t"), None]);
    assert_eq!(module(&between("RJ45", "SFP+").ways[0]), [None, Some("10gbase-t")]);
    // A slow cage gets no fast module.
    assert_eq!(keys("1G SFP", "RJ45"), ["copper-1g", "converter"]);
    assert!(found.ways[0].says.contains("30 m") && found.ways[0].reach_m == Some(30.));
    // A run of 60 m is too long for the first, so the others go before it.
    let long = found.for_length(Some(60.));
    assert_eq!(long.ways.iter().map(|w| w.key).collect::<Vec<_>>(), ["copper-1g", "converter", "copper-10g"]);
}

#[test]
fn ports_of_the_same_name_are_told_apart_by_their_devices() {
    let made = |name: &str, kind: &str| Device {
        name: name.into(),
        interfaces: vec![Interface { kind: Some(kind.into()), ..Interface::new("eth1") }],
        ..Device::new(DeviceType::Server, 0., 0., "l".into())
    };
    let (a, b) = (made("web-1", "SFP+"), made("web-2", "RJ45"));
    let Answer::Between(found) = super::super::answer((&a, &a.interfaces[0]), (&b, &b.interfaces[0])) else {
        panic!()
    };
    assert!(found.why().starts_with("eth1 of web-1 is an SFP+ port and eth1 of web-2 is"), "{}", found.why());
}

#[test]
fn a_module_in_the_port_settles_it() {
    let (x, y) = (gear(Switch), gear(Switch));
    let with = |module: &str| Interface { module: Some(module.into()), ..port("One", "SFP+") };
    let answer =
        |module: &str, other: &str| super::super::answer((&x, &with(module)), (&y, &port("Two", other)));
    for module in ["10gbase-t", "SFP-10G-T", "10GBASE-T SFP+"] {
        assert_eq!(answer(module, "RJ45"), Answer::Fits(None), "{module}");
    }
    assert_eq!(answer("10gbase-sr", "LC multimode"), Answer::Fits(None));
    assert_eq!(answer("SFP-10G-SR", "LC"), Answer::Fits(None));
    assert!(matches!(answer("SFP-10G-LR", "LC multimode"), Answer::Between(b) if b.case == Case::FibreModes));
    // Words that mean nothing change nothing.
    assert!(matches!(answer("the grey one", "RJ45"), Answer::Between(b) if b.case == Case::CageJack));
    // A module in a port that takes none is a slip.
    let slip = Interface { module: Some("10gbase-sr".into()), ..port("One", "RJ45") };
    assert_eq!(super::super::answer((&x, &slip), (&y, &port("Two", "RJ45"))), Answer::Fits(None));
}

#[test]
fn each_pair_has_its_answer() {
    assert_eq!(keys("RJ45", "LC"), ["converter"]);
    assert_eq!(keys("SFP28", "SFP+"), ["dac", "aoc", "optics-multi", "optics-single"]);
    assert_eq!(keys("QSFP28", "QSFP28"), ["dac", "aoc", "optics-multi", "optics-single"]);
    assert_eq!(keys("SFP+", "LC single-mode"), ["optics-single"]);
    assert_eq!(keys("SFP+", "LC"), ["optics-multi", "optics-single"]);
    assert_eq!(keys("SFP+", "MPO OM4"), ["optics-multi"]);
    assert_eq!(keys("QSFP28", "SFP28"), ["breakout", "adapter"]);
    assert_eq!(keys("OSFP", "SFP28"), ["breakout"]);
    assert_eq!(keys("LC single-mode", "LC multimode"), ["converter"]);
    assert_eq!(keys("MPO", "LC"), ["fan-out"]);
    assert_eq!(keys("BNC", "F-type"), ["lead"]);
    // Nothing but modules for storage networks.
    assert_eq!(keys("16GFC SFP+", "16GFC SFP+"), ["optics-multi", "optics-single"]);
    for (a, b) in [
        ("LC", "SC"),
        ("LC multimode", "SC OM4"),
        ("RJ45", "RJ45"),
        ("StackWise-480", "StackWise-480"),
        ("StackWise", "StackWise-480"),
        ("Stacking", "FlexStack"),
        ("RJ45 SFP", "RJ45"),
        ("", "SFP+"),
        ("RJ11", "RJ11"),
        ("IEC C14", ""),
    ] {
        assert!(matches!(ask(a, b), Answer::Fits(None)), "{a} {b}");
    }
    for (a, b) in [("F-type", "SMA"), ("StackWise-480", "SFP+"), ("RJ45", "QSFP28"), ("RJ11", "LC")] {
        assert!(matches!(ask(a, b), Answer::No(_)), "{a} {b}");
    }
}

/// A pair gets the same answer whichever port is named first, and every way that is offered
/// does join the two.
#[test]
fn every_way_joins_the_ports_it_is_offered_for() {
    let kinds = [
        "",
        "RJ45",
        "SFP",
        "1G SFP",
        "SFP+",
        "SFP28",
        "SFP56",
        "QSFP+",
        "QSFP28",
        "QSFP56",
        "QSFP-DD",
        "OSFP",
        "LC",
        "LC multimode",
        "SC single-mode",
        "ST multimode",
        "MPO OM4",
        "MPO single-mode",
        "BNC",
        "F-type",
        "SMA",
        "Console RJ45",
        "DB9",
        "USB-C",
        "StackWise-480",
        "RJ11",
        "16GFC SFP+",
        "C13",
        "C20",
        "RJ45 SFP",
    ];
    for a in kinds {
        for b in kinds {
            let (one, other) = (ask(a, b), ask(b, a));
            let ways = |answer: &Answer| match answer {
                Answer::Fits(caution) => (0, vec![], *caution),
                Answer::Between(b) => (1, b.ways.iter().map(|w| w.key).collect(), None),
                Answer::No(_) => (2, vec![], None),
            };
            assert_eq!(ways(&one), ways(&other), "{a:?} {b:?}");
            let Answer::Between(found) = one else { continue };
            assert!(!found.ways.is_empty(), "{a} {b}");
            assert!(found.why().ends_with('.'), "{a} {b}");
            for way in &found.ways {
                let (x, y) = (gear(Switch), gear(Switch));
                let put = |kind: &str, module: Option<&Module>| Interface {
                    module: module.map(|m| m.key.into()),
                    ..port("p", kind)
                };
                match &way.what {
                    What::Cable { modules, kind } => {
                        let (p, q) = (put(a, modules[0]), put(b, modules[1]));
                        if let Answer::Between(left) = super::super::answer((&x, &p), (&y, &q)) {
                            assert!(left.is_settled(kind.as_ref()), "{a} {b} {}: {left:?}", way.key);
                        }
                    }
                    What::Converter { ports, modules } => {
                        for (i, kind) in [a, b].into_iter().enumerate() {
                            let box_ = gear(MediaConverter);
                            let (p, q) = (put(kind, modules[i]), port(ports[i].name, ports[i].kind));
                            assert!(
                                matches!(super::super::answer((&x, &p), (&box_, &q)), Answer::Fits(None)),
                                "{a} {b} {}",
                                way.key
                            );
                        }
                    }
                    What::Port { .. } => panic!("only the racks know of other ports"),
                }
            }
        }
    }
}

#[test]
fn a_console_and_a_telephone_plug_fit_and_are_warned_of() {
    let (switch, panel, pbx) = (gear(Switch), gear(PatchPanel), gear(PhoneSystem));
    let answer = |a: (&Device, &str), b: (&Device, &str)| {
        super::super::answer((a.0, &port("One", a.1)), (b.0, &port("Two", b.1)))
    };
    let console = "Console RJ45";
    assert_eq!(answer((&switch, console), (&switch, "RJ45")), Answer::Fits(Some(Caution::Console)));
    assert_eq!(answer((&switch, console), (&switch, console)), Answer::Fits(None));
    assert_eq!(answer((&switch, console), (&panel, "RJ45")), Answer::Fits(None));
    assert_eq!(answer((&switch, "RJ11"), (&switch, "RJ45")), Answer::Fits(Some(Caution::Phone)));
    assert_eq!(answer((&pbx, "RJ11"), (&switch, "RJ45")), Answer::Fits(None));
}

#[test]
fn a_port_lists_the_modules_that_go_in_it() {
    let switch = gear(Switch);
    let names = |kind: &str| -> Vec<_> {
        Module::for_port(&switch, &port("p", kind)).iter().map(|m| m.key).collect()
    };
    let small = names("SFP+");
    assert!(
        small[0].starts_with("10gbase") && small.contains(&"1000base-t") && !small.contains(&"25gbase-sr")
    );
    assert!(names("QSFP28").contains(&"qsfp-sfp-adapter") && !names("QSFP28").contains(&"200gbase-sr4"));
    assert!(names("OSFP").iter().all(|k| k.ends_with("osfp")));
    assert!(names("RJ45").is_empty());
    for module in &MODULES {
        assert_eq!(Module::find(module.key), Some(module));
        assert_eq!(Module::find(module.name), Some(module));
    }
}

#[test]
fn a_storage_port_takes_no_copper_and_passive_poe_is_warned_of() {
    assert!(matches!(ask("16GFC SFP+", "RJ45"), Answer::No(_)));
    let warned = |a: &str, b: &str| match ask(a, b) {
        Answer::Fits(caution) => caution,
        other => panic!("{other:?}"),
    };
    assert_eq!(warned("RJ45 passive PoE", "RJ45"), Some(Caution::PassivePoe));
    assert_eq!(warned("RJ45", "RJ45 passive PoE 24 V"), Some(Caution::PassivePoe));
    // One that says PoE of any kind is made for it, or will say what is wrong by itself.
    assert_eq!(warned("RJ45 passive PoE", "RJ45 PoE"), None);
    assert_eq!(warned("RJ45", "RJ45"), None);
}
