//! What "What helps most" says is lost today and with a change, beside what Lifelines says.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;

use nexmap_advice::{Scope, Trouble, look};
use nexmap_model::*;
use nexmap_running::plan::{Ask, Design, Is, Key};

fn lost(doc: &Document, id: &Id) -> BTreeSet<Id> {
    let design = Design::new(doc);
    let Some(ask) = Ask::whole(&design, &[Key::Device(id.clone())]) else { return Default::default() };
    let gone = (0..design.things.len()).filter(|i| ask.end(*i).is_finite() || ask.cut.contains(i));
    let _ = Is::People(0);
    gone.filter_map(|i| design.things[i].key.device().cloned()).filter(|d| d != id).collect()
}

#[test]
#[ignore = "prints"]
fn helps_beside_lifelines() {
    let mut all: Vec<(String, Document)> =
        nexmap_running::sizes::ALL.iter().map(|(n, m)| (n.to_string(), m())).collect();
    all.push(("example office".into(), nexmap_running::examples::office()));
    all.push(("example home".into(), nexmap_running::examples::home()));
    for (name, doc) in all {
        let advice = look(&doc, Scope::Everything, &|| false, &mut |_| {}).unwrap();
        println!("== {name}: {:?}", advice.notes);
        for line in &advice.lines {
            println!("   {} | {}", line.title, line.says);
            if let Trouble::Device(id) = &line.trouble {
                let mut then = doc.clone();
                line.change.apply(&mut then, Default::default());
                println!(
                    "      helps: {} -> {}; lifelines: {} -> {}",
                    line.before,
                    line.after,
                    lost(&doc, id).len(),
                    lost(&then, id).len()
                );
            }
        }
    }
}
