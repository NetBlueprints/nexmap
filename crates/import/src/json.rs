//! Lists of devices in JSON: NetBox exports and plain topology files.

use std::fmt;

use nexmap_model::{Device, DeviceType, Interface};
use serde::de::{Deserialize, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};

use crate::{
    ImportError, Source, Table, csv,
    graph::Graph,
    kinds::{named_look, type_from_label},
    limits,
    names::{NameIndex, NameMatch, describe_ambiguous},
    preview::new_device,
    text::{count, long, short},
};

/// The lists of ports a device can have, by the names NetBox gives them. "ports" is what
/// other programs say.
const PORT_LISTS: [&str; 9] = [
    "interfaces",
    "ports",
    "console_ports",
    "console_server_ports",
    "power_ports",
    "power_outlets",
    "front_ports",
    "rear_ports",
    "frontports",
];
/// Keys kept from one object.
const MAX_KEYS: usize = 200;

/// The parts of a JSON value that a list of devices can use.
///
/// Arrays inside rows are read past without being stored, all but those of ports, so a
/// small file cannot grow into a huge tree.
#[derive(Debug)]
enum Value {
    Text(String),
    Number(String),
    Object(Vec<(String, Value)>),
    /// Only for the lists of ports.
    List {
        rows: Vec<Value>,
        cut: usize,
    },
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
            if fields.len() < MAX_KEYS && PORT_LISTS.contains(&key.as_str()) {
                if let List::Rows { mut rows, mut cut } = map.next_value()? {
                    let kept = rows.len().min(limits::MAX_PORTS);
                    cut += rows.len() - kept;
                    rows.truncate(kept);
                    rows.shrink_to_fit();
                    fields.push((key, Value::List { rows, cut }));
                }
            } else if fields.len() < MAX_KEYS {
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
pub(crate) fn read(text: &str) -> Result<(JsonKind, Source), ImportError> {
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
        // A port of any kind says which device it is on.
        let is_port = |row: &Value| matches!(row.get("device"), Some(Value::Object(_)));
        if rows.first().is_some_and(is_port) {
            return Ok((JsonKind::Netbox, Source::Table(read_ports(&rows, cut))));
        }
        return Ok((JsonKind::Netbox, Source::Graph(read_netbox(&rows, cut))));
    }
    let List::Rows { rows, cut } = lists.devices else {
        return Err(ImportError::NoList { list: "devices" });
    };
    Ok((JsonKind::Topology, Source::Graph(read_topology(&rows, cut, &lists.links))))
}

/// What a row of a list of ports says, in the words of a spreadsheet: port, connector,
/// speed, VLAN, side and notes. `list` is the list it is in, where that is known.
fn port_words(row: &Value, list: &str) -> Option<[String; 6]> {
    let name = row.name("name").or(row.field(&["display"]))?;
    // The address of a row says which list it comes from: ".../dcim/console-ports/12/".
    let url = row.text(&["url"]).unwrap_or_default().replace('-', "_");
    let list = PORT_LISTS.into_iter().find(|l| url.contains(&format!("/{l}/"))).unwrap_or(list);
    // The value is made for programs and never changes. A plain word is what others have.
    let told = |key| row.text(&[key, "value"]).or(row.text(&[key, "label"])).or(row.text(&[key]));
    let own = told("type").or(told("kind")).unwrap_or_default();
    let connector = match list {
        "console_ports" | "console_server_ports" => {
            let lower = own.to_lowercase();
            let shape = [("rj", " RJ45"), ("usb", " USB"), ("de-9", " DB9"), ("db-9", " DB9")];
            let shape = shape.into_iter().find(|(word, _)| lower.contains(word)).map_or("", |(_, name)| name);
            format!("Console{shape}")
        }
        "power_ports" if own.is_empty() => "C14 inlet".into(),
        "power_outlets" if own.is_empty() => "C13 outlet".into(),
        _ => own.to_owned(),
    };
    let speed = match row.get("speed") {
        // In kilobits a second.
        Some(Value::Number(text)) => match text.parse::<f64>() {
            Ok(kbps) if kbps >= 1e6 => format!("{}G", kbps / 1e6),
            Ok(kbps) if kbps >= 1e3 => format!("{}M", kbps / 1e3),
            _ => String::new(),
        },
        Some(Value::Text(text)) => text.clone(),
        _ => String::new(),
    };
    let vlan = match (row.get("untagged_vlan").and_then(|v| v.get("vid")), row.get("vlan")) {
        (Some(Value::Number(vid) | Value::Text(vid)), _)
        | (_, Some(Value::Number(vid) | Value::Text(vid))) => vid.clone(),
        _ => String::new(),
    };
    // What a front port leads to is on the back.
    let rear = list == "rear_ports" || row.get("positions").is_some() && row.get("rear_port").is_none();
    let side = if rear { "rear" } else { "" };
    let notes = row.text(&["description"]).and_then(long).unwrap_or_default();
    Some([name, connector, speed, vlan, side.to_owned(), notes])
}

/// A list of ports of devices that are in the design.
fn read_ports(rows: &[Value], cut: usize) -> Table {
    let line = |row: &Value| {
        let device = row.field(&["device", "name"]).or(row.field(&["device", "display"])).unwrap_or_default();
        let words = port_words(row, "").unwrap_or_default();
        std::iter::once(device).chain(words).collect()
    };
    Table::of_ports(rows.iter().map(line).collect(), cut > 0)
}

/// The ports a device in a list brings along.
fn ports_of(row: &Value, name: &str, graph: &mut Graph) -> Vec<Interface> {
    let Value::Object(fields) = row else { return Vec::new() };
    let mut ports: Vec<Interface> = Vec::new();
    let mut left = 0;
    for (list, value) in fields {
        let Value::List { rows, cut } = value else { continue };
        left += cut;
        for words in rows.iter().filter_map(|row| port_words(row, list)) {
            if ports.len() == limits::MAX_PORTS {
                left += 1;
                continue;
            }
            if let Some(port) = csv::port_of_words(&words)
                && !ports.iter().any(|p| p.name == port.name && p.side == port.side)
            {
                ports.push(port);
            }
        }
    }
    if left > 0 {
        graph.note(format!("{name} has more ports than fit, so {} left out.", count(left, "was", "were")));
    }
    ports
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
        let interfaces = ports_of(row, &name, &mut graph);
        graph.add_device(Device {
            role,
            interfaces,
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
        let interfaces = ports_of(row, &name, &mut graph);
        graph.add_device(Device {
            interfaces,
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
