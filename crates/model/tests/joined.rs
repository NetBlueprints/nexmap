//! Notes that nobody needs to hide, and lines that ran together.

#![allow(clippy::unwrap_used)]

use nexmap_model::{Care, secrets, without};

fn lines(text: &str) -> Vec<String> {
    text.replace('¦', "").lines().filter(|l| !l.trim().is_empty()).map(str::to_owned).collect()
}

fn notes() -> Vec<String> {
    lines(include_str!("secrets/notes.txt"))
}

fn left(text: &str) -> String {
    without(text, &secrets(text, Care::Strict))
}

fn holds(text: &str) -> bool {
    ["Zq7mark", "zebrafinch", "4711"].iter().any(|m| text.contains(m))
}

#[test]
#[ignore = "prints"]
fn print_held_back() {
    let all = notes();
    println!("{} notes", all.len());
    for care in [Care::Strict, Care::Plain] {
        for note in &all {
            if !secrets(note, care).is_empty() {
                println!("HELD {care:?}: {note:?} -> {:?}", without(note, &secrets(note, care)));
            }
        }
    }
    // Two of them that ran together.
    let (mut held, mut seen) = (0, 0);
    for (i, a) in all.iter().enumerate() {
        for (j, b) in all.iter().enumerate().filter(|(j, _)| (i + j) % 5 == 0) {
            seen += 1;
            let text = format!("{a}{b}");
            if !secrets(&text, Care::Strict).is_empty()
                && secrets(a, Care::Strict).is_empty()
                && secrets(b, Care::Strict).is_empty()
            {
                held += 1;
                if (i * 7 + j) % 60 == 0 {
                    println!("JOINED {text:?} -> {:?}", left(&text));
                }
            }
        }
    }
    println!("JOINED held {held} of {seen}");
}

#[test]
#[ignore = "prints"]
fn print_missed() {
    let all = notes();
    let known: Vec<String> = lines(include_str!("secrets/lines.txt"));
    let mut by: std::collections::BTreeMap<String, usize> = Default::default();
    let singles = known.iter().filter(|l| holds(l)).count();
    let (mut alone, mut n) = (0, 0);
    for line in known.iter().filter(|l| holds(l)) {
        if holds(&left(line)) {
            continue;
        }
        alone += 1;
        for k in 0..12 {
            let before = &all[(alone * 31 + k * 17) % all.len()];
            if holds(before) {
                continue;
            }
            for text in [
                format!("{before}{}", line.trim()),
                format!("{before}{}\n{before}", line.trim()),
                format!("{}{before}", line.trim()),
            ] {
                n += 1;
                let l = left(&text);
                if holds(&l) {
                    *by.entry(line.clone()).or_default() += 1;
                    if *by.get(line).unwrap() == 1 {
                        println!("MISSED {text:?} -> {l:?}");
                    }
                }
            }
        }
    }
    println!("Single missed {} of {singles}", singles - alone);
    println!("{alone} lines, {n} joined, missed {}", by.values().sum::<usize>());
    for (l, c) in by {
        println!("  {c:3} {l}");
    }
}

#[test]
#[ignore = "prints"]
fn print_by_side() {
    let befores = [
        "Attic",
        "Spare",
        "Rack 4",
        "Bay 12",
        "core-1",
        "Ring first.",
        "Ask Mia!",
        "(old)",
        "Büro",
        "Old",
        "The way there",
        "X",
        "v2",
        "192.0.2.1",
        "a/b",
        "HQ",
    ];
    let afters = ["Ring first", "Gateway: 10.0.12.1", "Attic", "4 spare", "VLAN 20", "- one", "Old: x"];
    let known = lines(include_str!("secrets/lines.txt"));
    let (mut b, mut a, mut n) = (
        std::collections::BTreeMap::<String, Vec<&str>>::new(),
        std::collections::BTreeMap::<String, Vec<&str>>::new(),
        0,
    );
    for line in known.iter().filter(|l| holds(l) && !holds(&left(l))) {
        n += 1;
        for w in befores {
            if holds(&left(&format!("{w}{}", line.trim()))) {
                b.entry(line.clone()).or_default().push(w);
            }
        }
        for w in afters {
            if holds(&left(&format!("{}{w}", line.trim()))) {
                a.entry(line.clone()).or_default().push(w);
            }
        }
    }
    println!(
        "{n} lines; before: {} of {}, after: {} of {}",
        b.values().map(Vec::len).sum::<usize>(),
        n * befores.len(),
        a.values().map(Vec::len).sum::<usize>(),
        n * afters.len()
    );
    for (l, w) in b {
        println!("BEFORE {l}  {w:?}");
    }
    let mut by = std::collections::BTreeMap::<&str, usize>::new();
    for w in a.values().flatten() {
        *by.entry(w).or_default() += 1;
    }
    println!("AFTER {by:?}");
}

/// One is held although it need not be: "clave" with a value.
#[test]
fn ordinary_notes_stay() {
    let held: Vec<_> = notes().into_iter().filter(|n| !secrets(n, Care::Strict).is_empty()).collect();
    assert_eq!(held, ["Clave: conserje"]);
    assert!(notes().iter().all(|n| secrets(n, Care::Plain).is_empty()));
}

/// Found by going through them, and repaired: a line before it or after it has run into each.
#[test]
fn a_password_that_ran_into_another_line_is_found() {
    for text in [
        "enable secret zebrafinch9Gateway: 10.0.12.1",
        "pw Zq7markGateway: 10.0.12.1",
        "Wi-Fi key Zq7markGateway: 10.0.12.1",
        "username admin password 7 Zq7markUplink: Gi1/0/48",
        "ghu_¦Zq7mark0123456789012345678901Uplink: Gi1/0/48",
        "password: zebrafinchUplink: Gi1/0/48",
        "Atticadmin/Zq7mark",
        "Attic--pass Zq7mark",
        "Atticsk-ant-¦Zq7mark0123456789012345678901",
        "Atticmot de passe : Zq7mark",
        "Atticrecovery codes: Zq7mark",
        "Atticseed phrase: Zq7mark",
        "Ask Mia! password: Zq7mark",
        "Ask Mia? password: Zq7mark",
    ] {
        let text = &text.replace('¦', "");
        assert!(!holds(&left(text)), "{text:?} -> {:?}", left(text));
    }
}

#[test]
fn both_of_two_that_ran_together_are_found() {
    for text in [
        "enable secret Zq7marksnmp-server community Zq7mark RO",
        "username robin password 7 Zq7markpassword 7 Zq7mark",
        "pw: Zq7markWi-Fi key: Zq7mark",
    ] {
        assert!(!holds(&left(text)), "{text:?} -> {:?}", left(text));
    }
}

#[test]
fn the_end_of_a_word_can_still_mean_a_filter_or_a_bus_pass() {
    for text in [
        "Atticlow-pass: fitted",
        "Atticby-pass: closed",
        "Atticbus pass: robin",
        "password: emptylow-pass: fitted",
    ] {
        assert_eq!(left(text), text);
    }
}
