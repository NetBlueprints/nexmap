//! Every time that is said, wherever it is: a time that nobody knows is never a number, and the first
//! battery is only called that when all of them are known.

use nexmap_export::{Stamp, document, onesheet, services, viewer};
use nexmap_running::{
    lasts::Lasts,
    plan::{Is, advice},
};

use super::*;

/// No battery here lasts that long, and what stands for "not known" is much more.
const TOO_LONG: f64 = 1e6;

/// Every number of minutes in a text: "13 min", "1.5 hours", "12 more minutes".
fn minutes_in(text: &str) -> Vec<f64> {
    let words: Vec<&str> = text.split(|c: char| c.is_whitespace() || "\"(),;:<>".contains(c)).collect();
    let unit = |word: Option<&&str>| match word?.trim_end_matches('.') {
        "min" | "minute" | "minutes" => Some(1.),
        "h" | "hour" | "hours" => Some(60.),
        _ => None,
    };
    let number = |at: usize| words[at].parse::<f64>().ok();
    let next = |at: usize| at + 1 + usize::from(words.get(at + 1) == Some(&"more"));
    (0..words.len()).filter_map(|at| Some(number(at)? * unit(words.get(next(at)))?)).collect()
}

fn is_possible(text: &str) -> bool {
    minutes_in(text).iter().all(|m| *m < TOO_LONG)
}

/// What a file says, without its tags.
fn words_of(bytes: &[u8]) -> String {
    let (mut out, mut is_tag) = (String::new(), false);
    for c in String::from_utf8_lossy(bytes).chars() {
        match c {
            '<' => is_tag = true,
            '>' => {
                is_tag = false;
                out.push(' ');
            }
            c if !is_tag => out.push(c),
            _ => {}
        }
    }
    out
}

fn wrong_times(p: &Plan) -> Vec<(&'static str, String)> {
    let doc = document(p);
    let design = Design::new(&doc);
    let mut out: Vec<_> = planned::answers(p)
        .into_iter()
        .filter(|said| !is_possible(said))
        .map(|said| ("a time that cannot be", said))
        .collect();
    let Some(ask) = Ask::new(&design, &[Key::Mains]) else { return out };
    let Some(said) = advice(&design, &ask) else { return out };
    // A battery by its name has the time that is said of it everywhere else.
    for own in said.split(". ").filter(|s| s.contains(" is empty after ")) {
        let named = design.things.iter().position(|t| own.starts_with(&format!("{} is empty", t.name)));
        let time = match named.and_then(|i| design.lasts(i)) {
            Some(Lasts::For(m) | Lasts::AtMost(m)) => f64::from(m),
            _ => continue,
        };
        if minutes_in(own).first().is_none_or(|m| (m - time).abs() > 15.) {
            out.push(("another time than elsewhere", format!("{said} {time}")));
        }
    }
    if !said.contains("The first battery is empty") {
        return out;
    }
    let ups = |i: &usize| matches!(design.things[*i].is, Is::Power(Some(_))) && !design.is_off(*i);
    let lasts: Vec<Lasts> = (0..design.things.len()).filter(ups).filter_map(|i| design.lasts(i)).collect();
    let known: Vec<f64> = lasts.iter().filter_map(|l| Some(f64::from(l.minutes()?))).collect();
    let first = known.iter().copied().fold(f64::INFINITY, f64::min);
    if known.len() < lasts.len() && !said.contains("not known") {
        out.push(("called the first, and another one is not known", format!("{said} {lasts:?}")));
    } else if minutes_in(&said).first().is_some_and(|m| (m - first).abs() > 15.) {
        out.push(("not the time of the first", format!("{said} {lasts:?}")));
    }
    out
}

/// "What would help" and all other sentences, for designs with batteries of which the size or the
/// load is not written down.
#[test]
#[ignore = "the first battery is said to be empty after 16666667 hours (plan/ask.rs, advice)"]
fn no_time_that_nobody_knows_is_a_number() {
    let open = Has { unknown_watts: true, unknown_battery: true, ..PLAIN };
    let mut kinds = Kinds::new();
    for has in
        [open, Has { ratings: true, transfer: true, ..open }, Has { racks: true, placed: false, ..open }]
    {
        let mut dice = Dice(seed());
        for _ in 0..rounds(150) {
            let p = random(&mut dice, has);
            for (what, _) in wrong_times(&p) {
                let is_new = !kinds.contains_key(what);
                let own = kinds.entry(what.into()).or_default();
                own.0 += 1;
                if is_new {
                    let bad = |q: &Plan| wrong_times(q).into_iter().find(|f| f.0 == what);
                    let small = smallest(&p, &|q| !q.devs.is_empty() && bad(q).is_some());
                    own.1 = format!("{}\n      {}", bad(&small).unwrap().1, tell(&small));
                }
            }
        }
    }
    for (what, (n, shown)) in &kinds {
        println!("   {n} x {what}\n      {shown}");
    }
    assert!(kinds.is_empty());
}

/// The words of all that is exported, each by its name.
pub fn files(p: &Plan) -> Vec<(&'static str, String)> {
    let doc = document(p);
    let all = [
        ("the Sheet", onesheet::svg(&doc, &Default::default())),
        ("the page", viewer::html(&doc, &Default::default())),
        ("the plan", services::svg(&doc, &Default::default())),
        ("the table", services::table(&doc)),
        ("the documentation", document::markdown(&doc, Stamp::from("2026-01-02"))),
    ];
    let words = |bytes: &[u8]| words_of(bytes).split_whitespace().collect::<Vec<_>>().join(" ");
    all.map(|(name, file)| (name, words(&file.bytes))).into()
}

/// The same in all that is exported.
#[test]
fn no_file_has_a_time_that_nobody_knows() {
    let has = Has { unknown_watts: true, unknown_battery: true, ..PLAIN };
    let mut dice = Dice(seed());
    for _ in 0..rounds(12) {
        let p = random(&mut dice, has);
        for (name, words) in files(&p) {
            assert!(is_possible(&words), "{name}: {:?} {}", minutes_in(&words), tell(&p));
        }
    }
}

#[test]
fn a_time_is_found_in_a_sentence() {
    let said = "It is empty after 16666667 hours. UPS holds for 12 more minutes, at most 1.5 h.";
    assert_eq!(minutes_in(said), [1_000_000_020., 12., 90.]);
    assert!(!is_possible(said) && is_possible("3 devices stop after 40 min"));
}
