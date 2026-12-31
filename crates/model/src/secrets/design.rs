//! The same over a whole design, or over one thing of it, whatever its fields are.

use std::fmt;

use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

use super::{Care, Secret, is_secret_name, names, quiet::is_quiet, secrets, without};
use crate::{Document, Entities, Entity, load::is_reference};

/// Something in a field that looks like a password.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// What people call the field, such as "notes".
    pub field: String,
    /// The text has several lines.
    pub is_long: bool,
    /// It is in what somebody noted about a thing, and not in a name or in what is drawn.
    pub is_note: bool,
    pub secret: Secret,
}

/// Where in a design something looks like a password.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The name of the thing, such as "NAS".
    pub of: String,
    pub found: Found,
}

impl fmt::Display for Place {
    /// "NAS, notes, line 2: password: …"
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Found { field, is_long, secret, .. } = &self.found;
        write!(f, "{}, {field}", self.of)?;
        if *is_long {
            write!(f, ", line {}", secret.line + 1)?;
        }
        write!(f, ": {}", secret.begins)
    }
}

/// Fields that a person writes anything in.
pub(super) fn is_free(name: &str) -> bool {
    matches!(
        name,
        "notes"
            | "note"
            | "description"
            | "role"
            | "model"
            | "vendor"
            | "serial"
            | "assetTag"
            | "asset_tag"
            | "owner"
            | "location"
            | "hostname"
            | "system"
            | "address"
            | "data"
            | "backup"
            | "named"
            | "runsOnNamed"
            | "priority"
    )
}

/// What a field is called on screen.
fn called(name: &str) -> String {
    match name {
        "descriptionHtml" | "blocks" => "notes".into(),
        "managementIp" => "address".into(),
        _ => {
            let mut out = String::new();
            for c in name.chars() {
                match c {
                    c if c.is_uppercase() => {
                        out.push(' ');
                        out.extend(c.to_lowercase());
                    }
                    '_' | '-' => out.push(' '),
                    c => out.push(c),
                }
            }
            out
        }
    }
}

/// Gives each text to `each` with the name of its field. Texts of one note that stand in parts
/// of a line, as bold words do, are given as one.
/// `of` is the part that it belongs to, such as a port of a device.
fn visit(
    value: &mut Value,
    (of, name): (&str, &str),
    each: &mut impl FnMut((&str, &str), &mut [&mut String], &str),
) {
    match value {
        Value::String(text) => {
            // A picture is long, and is no text.
            if !is_reference(name)
                && !(text.starts_with("data:image/") && !text.contains(char::is_whitespace))
            {
                let whole = text.clone();
                each((of, name), &mut [text], &whole);
            }
        }
        Value::Array(all) if name == "blocks" => {
            let (mut parts, mut whole) = (Vec::new(), String::new());
            for block in all {
                pieces(block, &mut parts, &mut whole);
                whole.push('\n');
            }
            each((of, name), &mut parts, &whole);
        }
        Value::Array(all) => {
            for own in all {
                let part = own.get("name").and_then(Value::as_str).unwrap_or_default();
                let part = Some(part).filter(|p| secrets(p, Care::Strict).is_empty()).unwrap_or_default();
                let part: String = part.chars().take(40).collect();
                visit(own, (&part, name), each);
            }
        }
        Value::Object(all) => all.iter_mut().for_each(|(name, v)| visit(v, (of, name), each)),
        _ => {}
    }
}

/// The texts of a block, in their order, and all of them as one with a line for each item.
fn pieces<'a>(value: &'a mut Value, parts: &mut Vec<&'a mut String>, whole: &mut String) {
    let Value::Object(own) = value else { return };
    for (name, value) in own.iter_mut() {
        match (name.as_str(), value) {
            ("text", Value::String(text)) => {
                whole.push_str(text);
                parts.push(text);
            }
            ("spans", Value::Array(spans)) => spans.iter_mut().for_each(|s| pieces(s, parts, whole)),
            ("items", Value::Array(items)) => {
                for item in items {
                    if let Value::Array(spans) = item {
                        spans.iter_mut().for_each(|s| pieces(s, parts, whole));
                    }
                    whole.push('\n');
                }
            }
            _ => {}
        }
    }
}

/// Looks through one thing. `keep` is asked about each that is found, in order, and says
/// whether it stays.
fn look(value: &mut Value, care: Care, mut keep: impl FnMut(Found) -> bool) {
    // "Wi-Fi password" with "x" in its notes.
    let own_name = value.get("name").and_then(Value::as_str).unwrap_or_default();
    let is_kept_here = is_secret_name(own_name);
    let own_name: String = own_name.chars().take(60).collect();
    visit(value, ("", ""), &mut |(of, name), parts, whole| {
        let field = if of.is_empty() { called(name) } else { format!("{of}, {}", called(name)) };
        let is_long = whole.trim_end().contains('\n');
        let is_note = matches!(name, "notes" | "descriptionHtml" | "description");
        let mut found = secrets(whole, care);
        // Something newer may keep it under a name of its own.
        if found.is_empty() && is_kept_here && of.is_empty() && is_free(name) && names::is_odd(whole) {
            let all = 0..whole.len();
            found = vec![Secret { line: 0, cuts: Vec::from([all]), begins: format!("{own_name}: …") }];
        }
        if found.is_empty() && is_secret_name(name) && names::is_odd(whole) {
            let begins = format!("{}: …", called(name));
            let all = 0..whole.len();
            found = vec![Secret { line: 0, cuts: Vec::from([all]), begins }];
        }
        if found.is_empty() {
            return;
        }
        found.retain(|own| !keep(Found { field: field.clone(), is_long, is_note, secret: own.clone() }));
        if found.is_empty() {
            return;
        }
        if let [only] = parts {
            // Whether tags or not, what is left is text as it was.
            let left = without(whole, &found);
            // A thing has a name, whatever else it loses.
            **only = if name == "name" && !names::has_words(&left) { "Unnamed".into() } else { left };
            return;
        }
        // Each part of the line loses what falls into it.
        let cuts: Vec<_> = found.iter().flat_map(|s| s.cuts.iter().cloned()).collect();
        let mut from = 0;
        for part in parts {
            // Between two parts there may be the end of a line.
            while !whole[from..].starts_with(part.as_str()) {
                from += 1;
            }
            let end = from + part.len();
            let mut left = String::with_capacity(part.len());
            let mut at = from;
            for cut in &cuts {
                let (a, b) = (cut.start.clamp(at, end), cut.end.clamp(at, end));
                left.push_str(&whole[at..a]);
                at = b.max(at);
            }
            left.push_str(&whole[at..end]);
            **part = left;
            from = end;
        }
    });
}

/// What looks like a password in any text of a thing.
pub fn secrets_in<T: Serialize>(own: &T, care: Care) -> Vec<Found> {
    if is_quiet(own) { Vec::new() } else { search_in(own, care) }
}

pub(super) fn search_in<T: Serialize>(own: &T, care: Care) -> Vec<Found> {
    let mut found = Vec::new();
    if let Ok(mut value) = serde_json::to_value(own) {
        look(&mut value, care, |own| {
            found.push(own);
            true
        });
    }
    found
}

/// The thing without what looks like a password, or `None` where there is nothing to take out.
/// `keep` is asked about each.
pub fn clear<T: Serialize + DeserializeOwned>(
    own: &T,
    care: Care,
    mut keep: impl FnMut(&Found) -> bool,
) -> Option<T> {
    if is_quiet(own) {
        return None;
    }
    let mut value = serde_json::to_value(own).ok()?;
    let mut any = false;
    look(&mut value, care, |own| {
        let keeps = keep(&own);
        any |= !keeps;
        keeps
    });
    any.then(|| serde_json::from_value(value).ok()).flatten()
}

fn name_in(value: &impl Serialize) -> String {
    let Ok(value) = serde_json::to_value(value) else { return String::new() };
    let of = |key: &str| value.get(key).and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty());
    let name = ["name", "label", "title", "cidr", "hostname"].into_iter().find_map(of);
    // A name may be the one that holds it.
    let name = name.filter(|n| secrets(n, Care::Plain).is_empty());
    name.unwrap_or_default().chars().take(60).collect()
}

fn sweep<T: Entity + Serialize>(all: &Entities<T>, kind: &str, care: Care, out: &mut Vec<Place>) {
    for own in all.iter() {
        let found = secrets_in(own, care);
        if !found.is_empty() {
            let name = name_in(own);
            let of = if name.is_empty() { kind.to_owned() } else { name };
            out.extend(found.into_iter().map(|found| Place { of: of.clone(), found }));
        }
    }
}

fn scrub<T: Entity + Serialize + DeserializeOwned>(all: &mut Entities<T>, care: Care) {
    let made: Vec<T> = all.iter().filter_map(|own| clear(own, care, |_| false)).collect();
    for own in made {
        all.insert(own);
    }
}

macro_rules! each {
    ($do:ident $kinds:tt) => {
        each!(@ $do $kinds
            devices "A device", links "A link", objects "A note", vlans "A VLAN", subnets "A subnet",
            racks "A rack", rack_cables "A cable", locations "A place", services "A service",
            people "People", plugs "A plug", layers "A layer", views "A view", custom_rules "A rule",
            port_layouts "A layout of ports", floor_plans "A floor plan",
            room_outlines "The outline of a room", spots "A place on a floor plan",
            purchases "A line to buy")
    };
    (@ $do:ident ($own:expr, $care:expr, $out:expr) $($field:ident $kind:literal),*) => {
        $($do(&$own.$field, $kind, $care, $out);)*
    };
    (@ $do:ident ($own:expr, $care:expr) $($field:ident $kind:literal),*) => {
        $($do(&mut $own.$field, $care);)*
    };
}

impl Document {
    /// Where something in this design looks like a password.
    pub fn secrets(&self, care: Care) -> Vec<Place> {
        let mut out: Vec<Place> = secrets_in(&self.project, care)
            .into_iter()
            .map(|found| Place { of: "The project".into(), found })
            .collect();
        each!(sweep(self, care, &mut out));
        // What a newer NexMap or somebody else has put into the file.
        let rest = (&self.invariants, &self.interfaces, &*self.assets, &self.custom_fields, &self.other);
        let rest = secrets_in(&rest, care).into_iter();
        out.extend(rest.map(|found| Place { of: "Something else in the file".into(), found }));
        out
    }

    /// A copy of the design without them.
    pub fn without_secrets(&self, care: Care) -> Self {
        let mut own = self.clone();
        if let Some(project) = clear(&own.project, care, |_| false) {
            own.project = project;
        }
        each!(scrub(own, care));
        if let Some(clean) = clear(&own.invariants, care, |_| false) {
            own.invariants = clean;
        }
        if let Some(clean) = clear(&own.interfaces, care, |_| false) {
            own.interfaces = clean;
        }
        if let Some(clean) = clear(&*own.assets, care, |_| false) {
            own.assets = std::sync::Arc::new(clean);
        }
        if let Some(clean) = clear(&own.custom_fields, care, |_| false) {
            own.custom_fields = clean;
        }
        if let Some(clean) = clear(&own.other, care, |_| false) {
            own.other = clean;
        }
        own
    }
}
