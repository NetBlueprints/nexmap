//! Designs as versions 0.7.0 to 0.7.3 write them. `write_designs` runs in a copy of an old version
//! (`git archive v0.7.0`), `designs_of_old_versions` reads here what it wrote. `DIR` is the folder.

use nexmap_export::document;
use nexmap_model::{Document, load, to_json};
use nexmap_running::{
    examples,
    plan::{Ask, Design, Key},
    samples, sizes,
};

fn all() -> Vec<(String, Document)> {
    let mut out: Vec<(String, Document)> = sizes::ALL.iter().map(|(n, m)| (n.to_string(), m())).collect();
    out.push(("example office".into(), examples::office()));
    out.push(("example home".into(), examples::home()));
    out.push(("sample office".into(), samples::office()));
    out.push(("sample home".into(), samples::home()));
    out
}

/// Every single failure, and what is said of it.
fn answers(doc: &Document) -> Vec<String> {
    let design = Design::new(doc);
    let mut keys: Vec<Key> = design.things.iter().map(|t| t.key.clone()).collect();
    keys.push(Key::Mains);
    let one = |k: Key| {
        let ask = Ask::whole(&design, std::slice::from_ref(&k))?;
        Some(format!("{k:?}: {}", ask.sentence(&design)))
    };
    keys.into_iter().filter_map(one).collect()
}

#[test]
#[ignore = "writes files, to be run in an old version"]
fn write_designs() {
    let dir = std::env::var("DIR").unwrap();
    for (name, doc) in all() {
        std::fs::write(format!("{dir}/{name}.nexmap"), to_json(&doc).unwrap()).unwrap();
        let words = String::from_utf8(document::markdown(&doc, "2026-01-02").bytes).unwrap();
        std::fs::write(format!("{dir}/{name}.md"), words).unwrap();
        std::fs::write(format!("{dir}/{name}.txt"), answers(&doc).join("\n")).unwrap();
    }
}

#[test]
#[ignore = "needs files from an old version"]
fn designs_of_old_versions() {
    let dir = std::env::var("DIR").unwrap();
    let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|f| f.unwrap().path()).collect();
    files.retain(|f| f.extension().is_some_and(|e| e == "nexmap"));
    files.sort();
    assert!(!files.is_empty());
    for file in files {
        let bytes = std::fs::read(&file).unwrap();
        let back = load(&bytes).unwrap();
        assert!(back.repairs.is_empty(), "{file:?}: {:?}", back.repairs);
        let value = |b: &[u8]| -> serde_json::Value { serde_json::from_slice(b).unwrap() };
        let (was, now) = (value(&bytes), value(to_json(&back.document).unwrap().as_bytes()));
        let parts = was.as_object().unwrap().keys().filter(|k| was[*k] != now[*k]);
        let parts: Vec<&String> = parts.collect();
        let lines = |ext: &str| std::fs::read_to_string(file.with_extension(ext)).unwrap();
        let (then, said) = (lines("txt"), answers(&back.document));
        let other: Vec<_> = then.lines().zip(&said).filter(|(a, b)| a != b).collect();
        let words = String::from_utf8(document::markdown(&back.document, "2026-01-02").bytes).unwrap();
        let paper = lines("md").lines().zip(words.lines()).filter(|(a, b)| a != b).count();
        println!(
            "{:?}: changed {parts:?}; {} answers, {} other than then {:.300}; {paper} lines of the documentation differ",
            file.file_stem().unwrap(),
            said.len(),
            other.len(),
            format!("{:?}", other.first())
        );
    }
}
