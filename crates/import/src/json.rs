//! Lists of devices in JSON: NetBox exports and plain topology files.

use std::fmt;

use nexmap_model::{Device, DeviceType};
use serde::de::{Deserialize, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};

use crate::{
    ImportError,
    graph::Graph,
    kinds::{named_look, type_from_label},
    limits,
    names::{NameIndex, NameMatch, describe_ambiguous},
    preview::new_device,
    text::{count, long, short},
};

/// Keys kept from one object.
const MAX_KEYS: usize = 200;

/// The parts of a JSON value that a list of devices can use.
///
/// Arrays inside rows are read past without being stored, so a small file cannot
/// grow into a huge tree.
#[derive(Debug)]
enum Value {
    Text(String),
    Number(String),
    Object(Vec<(String, Value)>),
    Other,
}

impl Value {
    /// Follows a path of keys down to text.
    fn text(&self, path: &[&str]) -> Option<&str> {
        match (self, path) {
            (Self::Text(text), []) => Some(text),
            (Self::Object(_), [key, rest @ ..]) => self.get(key)?.text(rest),
            _ => None,
        }
    }

    fn get(&self, key: &str) -> Option<&Value> {
        let Self::Object(fields) = self else { return None };
        fields.iter().find(|(name, _)| name == key).map(|(_, value)| value)
    }

    fn field(&self, path: &[&str]) -> Option<String> {
        self.text(path).and_then(short)
    }

    /// A name, which may also be written as a number.
    fn name(&self, key: &str) -> Option<String> {
        match self.get(key)? {
            Self::Text(text) | Self::Number(text) => short(text),
            _ => None,
        }
    }
}

struct ValueVisitor;

impl<'de> Visitor<'de> for ValueVisitor {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("any value")
    }

    fn visit_bool<E>(self, _: bool) -> Result<Value, E> {
        Ok(Value::Other)
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Other)
    }

    fn visit_i64<E>(self, n: i64) -> Result<Value, E> {
        Ok(Value::Number(n.to_string()))
    }

    fn visit_u64<E>(self, n: u64) -> Result<Value, E> {
        Ok(Value::Number(n.to_string()))
    }

    fn visit_f64<E>(self, n: f64) -> Result<Value, E> {
        Ok(Value::Number(n.to_string()))
    }

    fn visit_str<E>(self, text: &str) -> Result<Value, E> {
        Ok(Value::Text(text.to_owned()))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        while seq.next_element::<IgnoredAny>()?.is_some() {}
        Ok(Value::Other)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let mut fields = Vec::new();
        while let Some(key) = map.next_key::<String>()? {
            if fields.len() < MAX_KEYS {
                fields.push((key, map.next_value()?));
            } else {
                map.next_value::<IgnoredAny>()?;
            }
        }
        Ok(Value::Object(fields))
    }
}

impl<'de> Deserialize<'de> for Value {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(ValueVisitor)
    }
}

/// A list as it appears at the top of a file: rows, or something else entirely.
#[derive(Debug, Default)]
enum List {
    #[default]
    Missing,
    WrongType,
    Rows {
        rows: Vec<Value>,
        /// Rows past the limit, which were not kept.
        cut: usize,
    },
}

struct ListVisitor;

impl<'de> Visitor<'de> for ListVisitor {
    type Value = List;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<List, A::Error> {
        let mut rows = Vec::new();
        while rows.len() < limits::MAX_LINKS {
            match seq.next_element()? {
                Some(row) => rows.push(row),
                None => return Ok(List::Rows { rows, cut: 0 }),
            }
        }
        let mut cut = 0;
        while seq.next_element::<IgnoredAny>()?.is_some() {
            cut += 1;
        }
        Ok(List::Rows { rows, cut })
    }

    fn visit_bool<E>(self, _: bool) -> Result<List, E> {
        Ok(List::WrongType)
    }

    fn visit_unit<E>(self) -> Result<List, E> {
        Ok(List::WrongType)
    }

    fn visit_i64<E>(self, _: i64) -> Result<List, E> {
        Ok(List::WrongType)
    }

    fn visit_u64<E>(self, _: u64) -> Result<List, E> {
        Ok(List::WrongType)
    }

    fn visit_f64<E>(self, _: f64) -> Result<List, E> {
        Ok(List::WrongType)
    }

    fn visit_str<E>(self, _: &str) -> Result<List, E> {
        Ok(List::WrongType)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<List, A::Error> {
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(List::WrongType)
    }
}

impl<'de> Deserialize<'de> for List {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(ListVisitor)
    }
}

/// The lists either kind of file can have.
#[derive(Debug, Default)]
struct Lists {
    devices: List,
    links: List,
    results: List,
    is_project: bool,
    is_from_web: bool,
}

struct ListsVisitor;

impl<'de> Visitor<'de> for ListsVisitor {
    type Value = Lists;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Lists, A::Error> {
        let mut lists = Lists::default();
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "devices" => lists.devices = map.next_value()?,
                "links" => lists.links = map.next_value()?,
                "results" => lists.results = map.next_value()?,
                // One with a password shows only its envelope.
                "format" => {
                    lists.is_project |= is_word(&map.next_value()?, "nexmap-protected");
                }
                "madeWith" => {
                    lists.is_from_web = is_word(&map.next_value()?, nexmap_model::MADE_WITH_WEB);
                }
                other => {
                    lists.is_project |= other == "schemaVersion";
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        Ok(lists)
    }
}

fn is_word(value: &Value, word: &str) -> bool {
    matches!(value, Value::Text(text) if text == word)
}

/// Which list of devices a file has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JsonKind {
    Netbox,
    Topology,
}

/// Reads either kind of file, telling them apart by the list they have.
pub(crate) fn read(text: &str) -> Result<(JsonKind, Graph), ImportError> {
    let mut reader = serde_json::Deserializer::from_str(text);
    let lists = match reader.deserialize_any(ListsVisitor) {
        Ok(lists) => lists,
        // The text is JSON but the outermost value is not an object.
        Err(error) if error.is_data() => return Err(ImportError::NoList { list: "devices" }),
        Err(_) => return Err(ImportError::BadJson),
    };
    reader.end().map_err(|_| ImportError::BadJson)?;
    if lists.is_project {
        return Err(if lists.is_from_web { ImportError::IsWebProject } else { ImportError::IsProject });
    }
    if let List::Rows { rows, cut } = lists.results {
        return Ok((JsonKind::Netbox, read_netbox(&rows, cut)));
    }
    let List::Rows { rows, cut } = lists.devices else {
        return Err(ImportError::NoList { list: "devices" });
    };
    Ok((JsonKind::Topology, read_topology(&rows, cut, &lists.links)))
}

fn note_cut(graph: &mut Graph, cut: usize, what: &str) {
    if cut > 0 {
        graph.skip_quietly(cut);
        graph.note(format!("Only the first {what} in the file were read."));
    }
}

fn read_netbox(rows: &[Value], cut: usize) -> Graph {
    let mut graph = Graph::default();
    for (i, row) in rows.iter().enumerate() {
        if !matches!(row, Value::Object(_)) {
            graph.skip(format!("Entry {} is not a device, so it was skipped.", i + 1));
            continue;
        }
        let name = row.field(&["name"]).or(row.field(&["display"])).unwrap_or_else(|| format!("device-{i}"));
        let role = row.field(&["device_role", "name"]).or(row.field(&["role", "name"]));
        let kind = type_from_label(role.as_deref().unwrap_or(&name));
        graph.add_device(Device {
            role,
            model: row.field(&["device_type", "model"]),
            vendor: row.field(&["device_type", "manufacturer", "name"]),
            location: row.field(&["site", "name"]),
            management_ip: row.field(&["primary_ip", "address"]).or(row.field(&["primary_ip4", "address"])),
            ..new_device(kind, name)
        });
    }
    note_cut(&mut graph, cut, &count(rows.len(), "device", "devices"));
    graph
}

fn read_topology(rows: &[Value], cut: usize, links: &List) -> Graph {
    let mut graph = Graph::default();
    for (i, row) in rows.iter().enumerate() {
        if !matches!(row, Value::Object(_)) {
            graph.skip(format!("Device {} is not a device, so it was skipped.", i + 1));
            continue;
        }
        let name = row.name("name").or(row.name("hostname")).unwrap_or_else(|| format!("node-{i}"));
        let kind = row.text(&["type"]).and_then(named_look);
        let (kind, look) = kind.unwrap_or((DeviceType::Generic, None));
        graph.add_device(Device {
            look: look.map(|look| look.key.to_owned()),
            management_ip: row.field(&["managementIp"]).or(row.field(&["ip"])),
            vendor: row.field(&["vendor"]),
            notes: row.text(&["notes"]).and_then(long),
            ..new_device(kind, name)
        });
    }
    note_cut(&mut graph, cut, &count(rows.len(), "device", "devices"));

    let rows = match links {
        List::Missing => return graph,
        List::WrongType => {
            graph.note("\"links\" is not a list, so no links were read.");
            return graph;
        }
        List::Rows { rows, cut } => {
            note_cut(&mut graph, *cut, &count(rows.len(), "link", "links"));
            rows
        }
    };
    let devices = graph.devices().to_vec();
    let names = NameIndex::new(devices.iter());
    let places: std::collections::HashMap<&str, usize> =
        devices.iter().enumerate().map(|(i, d)| (d.id.as_str(), i)).collect();
    let mut unknown = 0;
    for (i, row) in rows.iter().enumerate() {
        if !matches!(row, Value::Object(_)) {
            graph.skip(format!("Link {} is not a link, so it was skipped.", i + 1));
            continue;
        }
        let ends = [row.name("source"), row.name("target")];
        let found = ends.each_ref().map(|name| name.as_ref().map_or(NameMatch::Missing, |n| names.find(n)));
        if let [NameMatch::Found(from), NameMatch::Found(to)] = &found {
            if let (Some(&from), Some(&to)) = (places.get(from.id.as_str()), places.get(to.id.as_str())) {
                graph.link(from, to, None);
            }
            continue;
        }
        let ambiguous: Vec<String> = ends
            .iter()
            .zip(&found)
            .filter_map(|(name, found)| match (name, found) {
                (Some(name), NameMatch::Ambiguous(many)) => Some(describe_ambiguous(name, many)),
                _ => None,
            })
            .collect();
        if ambiguous.is_empty() {
            unknown += 1;
        } else {
            graph.skip(format!("Link {}: {}, so it was skipped.", i + 1, ambiguous.join(", and ")));
        }
    }
    if unknown > 0 {
        graph.skip_quietly(unknown);
        let links = count(unknown, "link names a device", "links name a device");
        graph.note(format!("{links} that is not in the file, so left out."));
    }
    graph
}
