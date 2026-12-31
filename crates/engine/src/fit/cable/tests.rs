use nexmap_model::DeviceType::{self, *};

use super::*;

fn gear(kind: DeviceType) -> Device {
    Device::new(kind, 0., 0., "l".into())
}
fn port(name: &str, kind: &str) -> Interface {
    Interface { kind: (!kind.is_empty()).then(|| kind.into()), ..Interface::new(name) }
}
fn facts(a: &str, b: &str, feet: Option<f64>) -> Facts {
    let (x, y) = (gear(Switch), gear(Switch));
    Facts::new((&x, &port("a", a)), (&y, &port("b", b)), None, feet)
}

#[test]
fn a_cable_is_told_by_its_ends() {
    for (a, b, words) in [
        ("RJ45", "RJ45", "Cat 6"),
        ("10GBASE-T", "10GBASE-T", "Cat 6A"),
        ("LC", "SC", "OM4 fibre, LC to SC"),
        ("LC single-mode", "LC", "OS2 fibre"),
        ("SFP+", "SFP+", "DAC, SFP+"),
        ("SFP28", "SFP+", "DAC, SFP28 to SFP+"),
        ("QSFP28", "SFP28", "Breakout cable, QSFP28 to SFP28"),
        ("StackWise-480", "", "Stacking cable"),
        ("C13 outlet", "C14 inlet", "Power cord, C14 to C13"),
        ("C19 outlet", "C14 inlet", "Power cord, C20 to C13"),
        ("C19 outlet", "Power inlet", "Power cord, C20 to C19"),
        ("Console", "USB-C", "USB cable"),
        ("Console RJ45", "RJ45", "Console cable"),
        ("BNC", "BNC", "Coax"),
        ("RJ11", "RJ45", "Telephone lead"),
        ("", "", "Cable"),
    ] {
        assert_eq!(facts(a, b, None).words(), words, "{a} {b}");
    }
    // Too long for copper, so it is light.
    assert_eq!(facts("SFP+", "SFP+", Some(50.)).kind, Some(CableKind::Aoc));
    assert_eq!(facts("SFP+", "SFP+", Some(5. / FOOT)).kind, Some(CableKind::Dac));
}

/// The length alone makes an optical cable of one that could be a DAC, and the lists say so. They
/// can be read again.
#[test]
fn a_cable_says_that_its_length_has_changed_what_it_is() {
    let (x, y) = (gear(Switch), gear(Switch));
    let (p, q) = (port("a", "SFP+"), port("b", "SFP+"));
    let at = |m: f64, said| Facts::new((&x, &p), (&y, &q), said, Some(m / FOOT));
    let long = at(7.5, None);
    assert_eq!(
        (long.words(), long.words_in_list()),
        ("AOC, SFP+".into(), "AOC, SFP+, too long for a DAC".into())
    );
    assert_eq!(long.why_optical().unwrap(), "It is too long for a DAC, which usually reaches 7 m at 10G.");
    assert_eq!(parse(&long.words_in_list()), Some(CableKind::Aoc));
    for own in [at(5., None), at(7.5, Some(&CableKind::Aoc)), at(7.5, Some(&CableKind::Dac))] {
        assert_eq!((own.words_in_list(), own.why_optical()), (own.words(), None));
    }
    // One that somebody bought as a DAC stays one, and is said to be too long.
    let bought = at(7.5, Some(&CableKind::Dac));
    assert!(bought.kind == Some(CableKind::Dac) && bought.too_long(Some(7.5 / FOOT)).is_some());
}

#[test]
fn what_somebody_said_goes_before_what_the_ends_tell() {
    let (x, y) = (gear(Switch), gear(Switch));
    let (p, q) = (port("a", "SFP+"), port("b", "SFP+"));
    let said = Facts::new((&x, &p), (&y, &q), Some(&CableKind::Aoc), None);
    assert!(said.said && said.kind == Some(CableKind::Aoc) && said.family() == Family::Aoc);
}

#[test]
fn a_run_longer_than_its_kind_reaches_is_pointed_out() {
    let feet = |m: f64| Some(m / FOOT);
    let long = |kind: CableKind, gbps: Option<f64>, m: f64| {
        Facts { kind: Some(kind), said: true, plugs: None, gbps, modules_m: None, past_dac_m: None }
            .too_long(feet(m))
            .map(|t| t.to_string())
    };
    assert_eq!(
        long(CableKind::Cat6, Some(10.), 60.).as_deref(),
        Some("Cat 6 at 10G reaches 55 m, and this run is 60.0 m. Use Cat 6A, or fibre for a longer run.")
    );
    assert_eq!(long(CableKind::Cat6, Some(10.), 55.), None);
    assert_eq!(long(CableKind::Cat5e, Some(10.), 2.).as_deref(), Some("Cat 5e is not made for 10G."));
    assert_eq!(long(CableKind::Dac, Some(25.), 5.), None);
    assert!(long(CableKind::Dac, Some(25.), 7.).is_some_and(|t| t.contains("active optical")));
    assert!(long(CableKind::Om3, Some(10.), 350.).is_some());
    assert_eq!(long(CableKind::Om4, Some(10.), 350.), None);
    assert_eq!(long(CableKind::Power, None, 350.), None);
    let odd = Facts {
        kind: Some(CableKind::Cat6),
        said: true,
        plugs: None,
        gbps: None,
        modules_m: None,
        past_dac_m: None,
    };
    for length in [None, Some(f64::NAN), Some(-1.), Some(f64::INFINITY)] {
        assert_eq!(odd.too_long(length), None);
    }
}

#[test]
fn kinds_are_read_from_the_words_of_other_programs() {
    for (text, kind) in [
        ("cat6a", CableKind::Cat6a),
        ("Cat 5e", CableKind::Cat5e),
        ("mmf-om4", CableKind::Om4),
        ("smf-os2", CableKind::Os2),
        ("dac-passive", CableKind::Dac),
        ("OM4 fibre", CableKind::Om4),
        ("power", CableKind::Power),
        ("Stacking cable", CableKind::Stacking),
        ("coaxial", CableKind::Coax),
    ] {
        assert_eq!(parse(text), Some(kind), "{text}");
    }
    assert_eq!(parse("blue"), None);
    assert_eq!(parse(""), None);
    for kind in CableKind::ALL {
        assert_eq!(parse(name(kind)).as_ref(), Some(kind));
        assert_ne!(Family::of(Some(kind)), Family::Unknown);
    }
}

#[test]
fn a_module_can_be_the_shorter_limit() {
    let with = |kind: &str, module: &str| Interface { module: Some(module.into()), ..port("p", kind) };
    let sw = gear(DeviceType::Switch);
    let said = |a: Interface, b: Interface, metres: f64| {
        let feet = Some(metres / FOOT);
        Facts::new((&sw, &a), (&sw, &b), None, feet).too_long(feet).map(|t| t.to_string())
    };
    let copper = || with("SFP+", "10gbase-t");
    assert_eq!(
        said(copper(), port("q", "RJ45 10G"), 40.).as_deref(),
        Some("Cat 6A with these modules reaches 30 m, and this run is 40.0 m.")
    );
    assert_eq!(said(copper(), port("q", "RJ45 10G"), 30.), None);
    let long = || with("SFP", "1000base-lx");
    assert!(said(long(), long(), 6000.).is_some_and(|t| t.contains("5 km")));
    assert_eq!(said(long(), long(), 4000.), None);
}
