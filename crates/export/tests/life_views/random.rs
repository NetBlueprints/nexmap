//! The views beside each other for random designs and the ready-made ones.

use super::{
    views::{options, views},
    *,
};

/// Designs with everything recorded, with loose ends, and with power in a rack.
fn any(dice: &mut Dice) -> Plan {
    let has = [PLAIN, Has { placed: false, ..PLAIN }, Has { placed: false, racks: true, ..PLAIN }];
    let has = dice.pick(&has);
    random(dice, has)
}

#[test]
#[ignore = "prints"]
fn all_views() {
    let mut out = Default::default();
    let mut dice = Dice(0x5151_5151_0bad_cafe);
    let mut asked = 0;
    for _ in 0..rounds(1000) {
        let p = any(&mut dice);
        asked += views(&document(&p), None, &mut out, None);
    }
    println!("random: {asked} asked");
    for (what, (n, words)) in &out {
        println!("  {what}: {n}\n      {words}");
    }
    let mut out = Default::default();
    let mut asked = 0;
    for _ in 0..rounds(1000) / 40 {
        let doc = document(&any(&mut dice));
        let page = String::from_utf8(nexmap_export::viewer::html(&doc, &options()).bytes).unwrap();
        asked += views(&doc, None, &mut out, Some(&page));
    }
    println!("random with the page: {asked}");
    for (what, (n, words)) in out.iter().filter(|(w, _)| w.contains("page")) {
        println!("  {what}: {n}\n      {words}");
    }
    let mut made: Vec<(&str, Document)> = nexmap_running::sizes::ALL.iter().map(|(n, m)| (*n, m())).collect();
    made.push(("example office", nexmap_running::examples::office()));
    made.push(("example home", nexmap_running::examples::home()));
    made.push(("sample office", nexmap_running::samples::office()));
    made.push(("sample home", nexmap_running::samples::home()));
    for (name, doc) in made {
        let mut out = Default::default();
        let began = std::time::Instant::now();
        let page = String::from_utf8(nexmap_export::viewer::html(&doc, &options()).bytes).unwrap();
        let html = began.elapsed();
        let asked = views(&doc, None, &mut out, Some(&page));
        println!(
            "== {name}: {} devices, {} services, {asked} asked; page {html:?}",
            doc.devices.len(),
            doc.services.len()
        );
        for (what, (n, words)) in &out {
            println!("  {what}: {n}\n      {}", words.chars().take(400).collect::<String>());
        }
    }
}

/// The smallest random design that still shows each difference between the views.
#[test]
#[ignore = "prints"]
fn smallest_views() {
    let mut dice = Dice(0x5151_5151_0bad_cafe);
    let mut done: std::collections::BTreeMap<&'static str, String> = Default::default();
    for _ in 0..rounds(400) {
        let p = any(&mut dice);
        let kinds = |p: &Plan| {
            let mut out = Default::default();
            if !p.devs.is_empty() {
                views(&document(p), None, &mut out, None);
            }
            out
        };
        for what in kinds(&p).into_keys().collect::<Vec<_>>() {
            if done.contains_key(what) {
                continue;
            }
            let mut p = p.clone();
            while let Some(q) = smaller(&p).into_iter().find(|q| kinds(q).contains_key(what)) {
                p = q;
            }
            done.insert(what, format!("{}\n     {}", kinds(&p)[what].1, tell(&p)));
        }
    }
    for (what, words) in done {
        println!("* {what}\n     {words}");
    }
}
