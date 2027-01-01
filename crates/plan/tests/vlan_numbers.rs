//! A VLAN that gets another number: lists of numbers say what they said, with the one changed.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;

use nexmap_model::*;
use nexmap_plan::{
    colour::parse_vlan_list,
    vlan_moves::{StillOn, still_on, take_along},
};

#[test]
fn a_list_says_the_same_with_the_one_changed() {
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut roll = |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as usize % n
    };
    let all = |text: &str| parse_vlan_list(text, &BTreeSet::new());
    let mut wrong = Vec::new();
    for _ in 0..20_000 {
        let mut text = String::new();
        for _ in 0..1 + roll(4) {
            let (a, b) = (17 + roll(15), roll(5));
            let dash = ["-", " - ", "–", " – ", "- ", " to ", "..", " — "][roll(8)];
            text += &match roll(5) {
                0 => format!("{a}{dash}{}", a + b),
                1 => format!("VLAN {a}"),
                2 => format!("vlan{a}"),
                _ => a.to_string(),
            };
            text += [", ", ",", ";", " ", "/", " / ", "\n"][roll(7)];
        }
        let (from, to) = (20_u16, [22_u16, 30, 300, 2][roll(4)]);
        let mut d = Document::new("x");
        let layer = d.layers.at(0).unwrap().id.clone();
        d.links.insert(Link { vlan: Some(text.clone()), ..Link::new("a".into(), "b".into(), layer) });
        let before = d.clone();
        take_along(&mut d, from, to);
        let now = d.links.iter().next().unwrap().vlan.clone().unwrap();
        let wanted: BTreeSet<u16> = all(&text).into_iter().map(|v| if v == from { to } else { v }).collect();
        let now_says: BTreeSet<u16> = all(&now).into_iter().collect();
        if now_says != wanted {
            wrong.push(format!("{text:?} {from} to {to}: {now:?}"));
        }
        if !all(&text).contains(&from) {
            assert_eq!(d, before, "{text:?}");
        }
        assert_eq!(still_on(&d, from), StillOn::default(), "{text:?} -> {now:?}");
    }
    wrong.sort_by_key(String::len);
    wrong.dedup();
    assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong[..wrong.len().min(20)].join("\n"));
}
