//! A design's rules as a small file of their own, so that a team's standards can go
//! from one design to the next. The web version reads and writes the same file.
//!
//! A whole design can be read too, and then only its rules are taken.

use std::collections::HashSet;

use nexmap_engine::rules::{find_restated, has_minimum, make_rule, minimum, rule_label};
use nexmap_model::{CustomRule, Document, Id, RuleKind};
use serde_json::{Map, Value, json};

const FORMAT: &str = "nexmap-rules";
const VERSION: u64 = 1;
pub const EXTENSION: &str = "nexrules";
/// Far more than anyone keeps, and few enough to check after every edit.
const MOST_RULES: usize = 500;

/// Why a file gave no rules. Each reads on from "The rules could not be loaded".
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RulesFileError {
    #[error("This is not a rules file or a NexMap design.")]
    NotRules,
    #[error("This design is protected with a password. Open it, and save its rules from there.")]
    Protected,
    #[error(
        "This design was made with the NexMap web app. Projects from the web app and from NexMap for the desktop do not work with each other. Save its rules to a file there, and load that."
    )]
    Web,
    #[error("A newer NexMap wrote this file. Update NexMap to read it.")]
    Newer,
    #[error("There are no rules in this file.")]
    Empty,
    #[error("This file has {0} rules. The most NexMap loads at once is {MOST_RULES}.")]
    TooMany(usize),
}

/// The rules a file holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RulesFile {
    /// Built-in rules by id, and whether each is enforced.
    pub built_in: Vec<(String, bool)>,
    /// Rules in words, and whether each is enforced. Their ids mean nothing.
    pub custom: Vec<(CustomRule, bool)>,
}

/// "Boston site" gives "Boston site rules.nexrules".
pub fn file_name(project: &str) -> String {
    let base: String = project
        .trim()
        .chars()
        .map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '_' } else { c })
        .take(70)
        .collect();
    format!("{} rules.{EXTENSION}", if base.is_empty() { "NexMap" } else { &base })
}

/// The design's rules as a file.
pub fn write(doc: &Document) -> String {
    let enforced: HashSet<&str> = doc.enforced_rules.iter().flatten().map(String::as_str).collect();
    let mut built_in: Vec<&str> = doc.invariants.iter().map(String::as_str).collect();
    built_in.sort_unstable();
    built_in.dedup();
    let held: Vec<&str> = built_in.iter().copied().filter(|id| enforced.contains(id)).collect();
    let custom: Vec<Value> = doc
        .custom_rules
        .iter()
        .filter_map(|rule| {
            let Value::Object(mut fields) = serde_json::to_value(rule).ok()? else { return None };
            fields.shift_remove("id");
            if rule.min.fract() == 0. && rule.min.abs() < 1e9 {
                fields.insert("min".into(), (rule.min as i64).into());
            }
            if enforced.contains(rule.id.as_str()) {
                fields.insert("enforced".into(), true.into());
            }
            Some(Value::Object(fields))
        })
        .collect();
    let mut file = json!({
        "format": FORMAT,
        "version": VERSION,
        "from": doc.project.name,
        "invariants": built_in,
    });
    if let Value::Object(fields) = &mut file {
        if !held.is_empty() {
            fields.insert("enforcedInvariants".into(), held.into());
        }
        fields.insert("customRules".into(), custom.into());
    }
    format!("{file:#}\n")
}

/// Reads a rules file, or the rules of a design.
pub fn read(text: &str) -> Result<RulesFile, RulesFileError> {
    let text = text.trim_start_matches('\u{feff}');
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(text) else {
        return Err(RulesFileError::NotRules);
    };
    let is_rules = root.get("format").and_then(Value::as_str) == Some(FORMAT);
    let is_design = root.contains_key("schemaVersion") && root.get("devices").is_some_and(Value::is_array);
    if !is_rules && !is_design {
        let sealed = root.get("format").and_then(Value::as_str) == Some("nexmap-protected");
        return Err(if sealed { RulesFileError::Protected } else { RulesFileError::NotRules });
    }
    if !is_rules && root.get("madeWith").and_then(Value::as_str) == Some(nexmap_model::MADE_WITH_WEB) {
        return Err(RulesFileError::Web);
    }
    if is_rules && root.get("version").and_then(Value::as_f64).is_some_and(|v| v > VERSION as f64) {
        return Err(RulesFileError::Newer);
    }
    // A rules file marks each rule. A design lists the ids of the ones it enforces.
    let held: HashSet<&str> =
        words(&root, if is_rules { "enforcedInvariants" } else { "enforcedRules" }).collect();
    let mut seen = HashSet::new();
    let built_in: Vec<(String, bool)> = words(&root, "invariants")
        .filter(|id| seen.insert(*id))
        .map(|id| (id.to_owned(), held.contains(id)))
        .collect();
    let custom: Vec<(CustomRule, bool)> = root
        .get("customRules")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|value| {
            let enforced = if is_rules {
                value.get("enforced") == Some(&Value::Bool(true))
            } else {
                value.get("id").and_then(Value::as_str).is_some_and(|id| held.contains(id))
            };
            Some((read_rule(value)?, enforced))
        })
        .collect();
    match built_in.len() + custom.len() {
        0 => Err(RulesFileError::Empty),
        n if n > MOST_RULES => Err(RulesFileError::TooMany(n)),
        _ => Ok(RulesFile { built_in, custom }),
    }
}

fn words<'a>(root: &'a Map<String, Value>, name: &str) -> impl Iterator<Item = &'a str> + use<'a> {
    root.get(name).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str)
}

/// One rule, or `None` when it is not one. A kind from a newer version is kept.
fn read_rule(value: &Value) -> Option<CustomRule> {
    let fields = value.as_object()?;
    let text = |name: &str| fields.get(name).and_then(Value::as_str);
    let kind = RuleKind::from(text("kind")?);
    let number = fields.get("min").and_then(Value::as_f64).filter(|n| n.is_finite()).unwrap_or(0.);
    let mut rule = CustomRule::new(kind, text("fromRole")?, text("toRole").unwrap_or_default(), number);
    rule.subnet = text("subnet").map(str::to_owned);
    rule.pattern = text("pattern").map(str::to_owned);
    if has_minimum(&rule.kind) {
        rule.min = number.round().clamp(1., nexmap_engine::rules::MAX_MINIMUM as f64);
    }
    if let (RuleKind::Placement, Some(subnet)) = (&rule.kind, &rule.subnet) {
        // One spelling of a VLAN, so the same rule is not added twice.
        rule.subnet = make_rule(RuleKind::Placement, "", subnet, 0).subnet;
    }
    const KNOWN: [&str; 8] = ["id", "kind", "fromRole", "toRole", "min", "subnet", "pattern", "enforced"];
    rule.other = fields
        .iter()
        .filter(|(name, _)| !KNOWN.contains(&name.as_str()))
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    Some(rule)
}

/// What loading a file did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Merged {
    /// In words: the rules added, and those that took the file's minimum.
    pub changes: Vec<String>,
    /// Rules that were declared already, just as the file has them.
    pub same: usize,
    /// The rules that stand here under other words, in a sentence each.
    pub other_words: Vec<String>,
}

/// Adds a file's rules to a design's. The file is a standard to adopt: the same rule
/// with another minimum takes the file's, and what it enforces is enforced here too.
/// Nothing that is declared or enforced is dropped.
pub fn merge(doc: &mut Document, file: &RulesFile) -> Merged {
    let mut merged = Merged::default();
    let mut enforced = doc.enforced_rules.clone().unwrap_or_default();
    let mut hold = |id: &str, on: bool| {
        let new = on && !enforced.iter().any(|e| e == id);
        if new {
            enforced.push(id.to_owned());
        }
        new
    };
    for (id, on) in &file.built_in {
        let label = nexmap_engine::rules::BuiltIn::from_id(id)
            .map_or_else(|| format!("A rule this version does not know ({id})"), |r| r.label().to_owned());
        let new = !doc.invariants.contains(id);
        if new {
            doc.invariants.push(id.clone());
        }
        let held = hold(id, *on);
        merged.note(new.then(|| format!("Add: {label}")), held, &label);
    }
    for (rule, on) in &file.custom {
        let label = rule_label(rule);
        let same = find_restated(doc, rule).cloned();
        // The rule here keeps its words, and is told by them.
        let own = same.as_ref().map(|s| rule_label(&CustomRule { min: rule.min, ..s.clone() }));
        let label = own.filter(|own| *own != label).map_or(label.clone(), |own| {
            merged.other_words.push(format!("{label} is here already as: {own}"));
            own
        });
        let (id, change) = match same {
            None => {
                let id = Id::new();
                doc.custom_rules.insert(CustomRule { id: id.clone(), ..rule.clone() });
                (id, Some(format!("Add: {label}")))
            }
            Some(same) if has_minimum(&rule.kind) && minimum(&same) != minimum(rule) => {
                doc.custom_rules.update(same.id.as_str(), |r| r.min = rule.min);
                let was = minimum(&same).unwrap_or(0);
                (same.id, Some(format!("Change to: {label} (it was {was})")))
            }
            Some(same) => (same.id, None),
        };
        let held = hold(id.as_str(), *on);
        merged.note(change, held, &label);
    }
    if !enforced.is_empty() {
        doc.enforced_rules = Some(enforced);
    }
    merged
}

impl Merged {
    fn note(&mut self, change: Option<String>, held: bool, label: &str) {
        match (change, held) {
            (Some(change), true) => self.changes.push(format!("{change}, and enforce it")),
            (Some(change), false) => self.changes.push(change),
            (None, true) => self.changes.push(format!("Enforce: {label}")),
            (None, false) => self.same += 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use nexmap_engine::rules::BuiltIn;

    use super::*;

    fn ruled() -> Document {
        let mut doc = Document::new("Boston / site");
        doc.invariants = vec![BuiltIn::EveryDeviceNamed.id().into(), "from-the-future".into()];
        for rule in [
            make_rule(RuleKind::Count, "firewall", "", 2),
            make_rule(RuleKind::Placement, "camera", "VLAN 20", 0),
            make_rule(RuleKind::Naming, "switch", "SW-#", 0),
        ] {
            doc.custom_rules.insert(rule);
        }
        let first = doc.custom_rules.at(0).unwrap().id.to_string();
        doc.enforced_rules = Some(vec![BuiltIn::EveryDeviceNamed.id().into(), first]);
        doc
    }

    #[test]
    fn rules_go_out_and_come_back_the_same() {
        let doc = ruled();
        assert_eq!(file_name(&doc.project.name), "Boston _ site rules.nexrules");
        let file = read(&write(&doc)).unwrap();
        let mut other = Document::new("Other");
        let merged = merge(&mut other, &file);
        assert_eq!(merged.changes.len(), 5);
        assert_eq!(write(&other).replace("Other", "Boston / site"), write(&doc));
        // A second time there is nothing left to do.
        let before = other.clone();
        assert_eq!(merge(&mut other, &file), Merged { same: 5, ..Merged::default() });
        assert_eq!(other, before);
    }

    #[test]
    fn a_rule_that_is_here_under_other_words_is_told_by_them() {
        let mut doc = Document::new("Site");
        doc.custom_rules.insert(make_rule(RuleKind::Placement, "desktop", "Staff", 0));
        doc.custom_rules.insert(make_rule(RuleKind::Count, "access point", "", 2));
        let mut other = Document::new("Other");
        other.custom_rules.insert(make_rule(RuleKind::Placement, "PC", "Staff", 0));
        other.custom_rules.insert(make_rule(RuleKind::Count, "AP", "", 3));
        let merged = merge(&mut doc, &read(&write(&other)).unwrap());
        assert_eq!(merged.changes, ["Change to: At least 3 “access point” (it was 2)"]);
        assert_eq!((merged.same, doc.custom_rules.len()), (1, 2));
        assert_eq!(
            merged.other_words,
            [
                "Every “PC” lives in “Staff” is here already as: Every “desktop” lives in “Staff”",
                "At least 3 “AP” is here already as: At least 3 “access point”",
            ]
        );
    }

    #[test]
    fn a_file_from_the_web_version_is_read() {
        let text = r#"{
          "format": "nexmap-rules", "version": 1, "from": "Web",
          "invariants": ["every-device-named", "every-device-addressed"],
          "enforcedInvariants": ["every-device-addressed"],
          "customRules": [
            { "kind": "count", "fromRole": "firewall", "toRole": "", "min": 3, "enforced": true },
            { "kind": "placement", "fromRole": "camera", "toRole": "", "min": 0, "subnet": "vlan20" },
            { "kind": "latency", "fromRole": "core", "toRole": "", "min": 7.5, "unit": "ms" },
            { "kind": 4 }, "nonsense"
          ]
        }"#;
        let mut doc = ruled();
        let merged = merge(&mut doc, &read(text).unwrap());
        assert_eq!(
            merged.changes,
            [
                "Add: Every device is addressed, and enforce it",
                "Change to: At least 3 “firewall” (it was 2)",
                "Add: A rule this version does not know (latency)",
            ]
        );
        assert_eq!(merged.same, 2);
        let latency = doc.custom_rules.at(3).unwrap();
        assert_eq!((latency.min, latency.other.get("unit")), (7.5, Some(&json!("ms"))));
        assert_eq!(doc.enforced_rules.as_ref().map(Vec::len), Some(3));
    }

    /// See docs/FORMAT.md.
    #[test]
    fn the_rules_of_every_released_version_are_read() {
        let corpus = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../library/tests/corpus");
        let folders = std::fs::read_dir(corpus).unwrap();
        let files: Vec<String> = folders
            .filter_map(|folder| std::fs::read_to_string(folder.unwrap().path().join("rules.nexrules")).ok())
            .collect();
        assert!(!files.is_empty());
        for text in files {
            let file = read(&text).unwrap();
            assert_eq!((file.built_in.len(), file.custom.len()), (2, RuleKind::ALL.len()));
            assert!(file.custom.iter().all(|(rule, _)| rule.other.contains_key("fromElsewhere")));
            let kinds: Vec<_> = file.custom.iter().map(|(rule, _)| rule.kind.clone()).collect();
            assert_eq!(kinds, RuleKind::ALL);
        }
    }

    #[test]
    fn a_design_gives_only_its_rules() {
        let mut doc = ruled();
        doc.app_version = "1".into();
        let text = serde_json::to_string(&doc).unwrap();
        let file = read(&text).unwrap();
        assert_eq!((file.built_in.len(), file.custom.len()), (2, 3));
        assert_eq!(file.custom.iter().map(|(_, on)| *on).collect::<Vec<_>>(), [true, false, false]);
    }

    #[test]
    fn a_file_without_rules_says_why() {
        for (text, why) in [
            ("not json", RulesFileError::NotRules),
            ("[1]", RulesFileError::NotRules),
            (r#"{"format":"nexmap-protected","version":1}"#, RulesFileError::Protected),
            (r#"{"schemaVersion":8,"devices":[],"madeWith":"nexmap-web"}"#, RulesFileError::Web),
            (r#"{"format":"nexmap-rules","version":2}"#, RulesFileError::Newer),
            (r#"{"format":"nexmap-rules","version":1,"customRules":{}}"#, RulesFileError::Empty),
        ] {
            assert_eq!(read(text), Err(why), "{text}");
        }
        let many = vec![r#"{"kind":"count","fromRole":"a","min":1}"#; 501].join(",");
        let text = format!(r#"{{"format":"nexmap-rules","version":1,"customRules":[{many}]}}"#);
        assert_eq!(read(&text), Err(RulesFileError::TooMany(501)));
    }
}
