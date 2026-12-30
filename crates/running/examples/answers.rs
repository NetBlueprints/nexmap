//! What Lifelines answers for everything that can fail in every design made for it, as text,
//! so that two versions can be held against each other.
//! `cargo run -p nexmap-running --example answers > before.txt`

use nexmap_model::Document;
use nexmap_running::{
    examples,
    plan::{Ask, Design, Is},
    samples, sizes,
};

fn main() {
    let mut all: Vec<(&str, Document)> = sizes::ALL.iter().map(|(name, make)| (*name, make())).collect();
    all.push(("example office", examples::office()));
    all.push(("example home", examples::home()));
    all.push(("sample office", samples::office()));
    all.push(("sample home", samples::home()));
    for (name, document) in all {
        let design = Design::new(&document);
        println!("== {name}");
        for (at, thing) in design.things.iter().enumerate() {
            if matches!(thing.is, Is::People(_)) || thing.folded.is_some() || design.is_off(at) {
                continue;
            }
            let Some(ask) = Ask::whole(&design, std::slice::from_ref(&thing.key)) else { continue };
            let who = |i: &usize| if let Is::People(n) = design.things[*i].is { n } else { 0 };
            let notice: u32 = (0..design.things.len())
                .filter(|i| ask.notices(*i))
                .map(|i| who(&i))
                .fold(0, u32::saturating_add);
            println!("{} | {} | {notice} notice", thing.name, ask.sentence(&design));
        }
    }
}
