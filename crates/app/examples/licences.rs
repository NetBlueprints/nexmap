//! Lists every package the app is built from, with its licence, for the About page.
//! Run it again when dependencies change:
//!
//! `cargo metadata --format-version 1 | cargo run -p nexmap-app --example licences`

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    error::Error,
    fs,
    io::Read as _,
    path::Path,
};

use serde_json::Value;

const OUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/licences.txt");

fn main() -> Result<(), Box<dyn Error>> {
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text)?;
    let data: Value = serde_json::from_str(&text)?;
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let word = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let packages: HashMap<String, Value> =
        list(&data["packages"]).into_iter().map(|p| (word(&p["id"]), p)).collect();
    let nodes: HashMap<String, Value> =
        list(&data["resolve"]["nodes"]).into_iter().map(|n| (word(&n["id"]), n)).collect();

    // What the app itself needs, not what builds or tests it.
    let app = packages.iter().find(|(_, p)| p["name"] == "nexmap-app").ok_or("no nexmap-app in the list")?.0;
    let (mut seen, mut next) = (BTreeSet::from([app.clone()]), vec![app.clone()]);
    while let Some(id) = next.pop() {
        for dependency in list(&nodes[&id]["deps"]) {
            let ships = list(&dependency["dep_kinds"]).iter().any(|k| k["kind"].is_null());
            let id = word(&dependency["pkg"]);
            if ships && seen.insert(id.clone()) {
                next.push(id);
            }
        }
    }

    let mut texts: Vec<String> = Vec::new();
    let mut known: HashMap<String, usize> = HashMap::new();
    let mut lines = BTreeMap::new();
    for package in seen.iter().filter_map(|id| packages.get(id)).filter(|p| !p["source"].is_null()) {
        let folder = word(&package["manifest_path"]);
        let folder = Path::new(&folder).parent().ok_or("a package without a folder")?;
        let licence = word(&package["license"]);
        let mut numbers = Vec::new();
        for file in licence_files(folder, licence.contains("MIT"))? {
            let text = String::from_utf8_lossy(&fs::read(file)?).replace('\r', "");
            let text = text.trim().replace("\n%%\n", "\n%\n");
            let same = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let number = *known.entry(same).or_insert_with(|| {
                texts.push(text);
                texts.len()
            });
            numbers.push(number.to_string());
        }
        let authors: Vec<String> = list(&package["authors"])
            .iter()
            .map(|a| word(a).split(" <").next().unwrap_or("").to_owned())
            .collect();
        let name = word(&package["name"]);
        let version = word(&package["version"]);
        let line = [name.clone(), version.clone(), licence, authors.join(", "), numbers.join(" ")].join("\t");
        lines.insert((name.to_lowercase(), version), line);
    }
    let mut out: Vec<String> = vec![lines.into_values().collect::<Vec<_>>().join("\n")];
    out.append(&mut texts);
    fs::write(OUT, out.join("\n%%\n"))?;
    println!("{OUT}");
    Ok(())
}

/// The licence files of a package. Where MIT is one of the choices it is the one we
/// take, so the others are left out.
fn licence_files(folder: &Path, mit: bool) -> std::io::Result<Vec<std::path::PathBuf>> {
    let mut files: Vec<_> = fs::read_dir(folder)?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.is_file())
        .filter(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy().to_uppercase();
            ["LICEN", "COPYING", "NOTICE", "UNLICENSE"].iter().any(|w| name.starts_with(w))
        })
        .collect();
    files.sort();
    let chosen: Vec<_> =
        files.iter().filter(|p| p.to_string_lossy().to_uppercase().ends_with("MIT")).cloned().collect();
    Ok(if mit && !chosen.is_empty() { chosen } else { files })
}
