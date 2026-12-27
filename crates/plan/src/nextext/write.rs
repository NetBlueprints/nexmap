//! Writing a design as text.

use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
};

use nexmap_model::{Arrow, Device, DeviceType, Document, Id, Link, LinkMode};

use super::{is_keyword, is_operator, type_words};

/// One word that reads back as exactly `text`: bare when that is clear, else quoted.
pub fn quote(text: &str) -> String {
    let plain = !text.is_empty()
        && !text.contains(|c: char| c.is_whitespace() || matches!(c, '"' | '#' | '\\'))
        && !is_operator(text)
        && !is_keyword(text);
    if plain {
        return text.to_owned();
    }
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The first word that stands for each device: its name, or `name~2`, `name~3` for
/// later devices called the same. Skips anything that is a real device's name.
pub fn handles(doc: &Document) -> HashMap<Id, String> {
    let names: HashSet<&str> = doc.devices.iter().map(|d| d.name.as_str()).collect();
    let mut used: HashSet<&str> = HashSet::new();
    let mut count: HashMap<&str, usize> = HashMap::new();
    doc.devices
        .iter()
        .map(|d| {
            let name = d.name.as_str();
            if used.insert(name) {
                return (d.id.clone(), name.to_owned());
            }
            let n = count.entry(name).or_insert(1);
            loop {
                *n += 1;
                let handle = format!("{name}~{n}");
                if !names.contains(handle.as_str()) {
                    return (d.id.clone(), handle);
                }
            }
        })
        .collect()
}

fn attribute(line: &mut String, key: &str, value: Option<&str>) {
    if let Some(value) = value.filter(|v| !v.is_empty()) {
        line.push(' ');
        line.push_str(key);
        line.push('=');
        line.push_str(&quote(value));
    }
}

fn type_word(device_type: &DeviceType) -> &'static str {
    type_words(device_type).split(' ').next().unwrap_or("node")
}

/// The fields of a device that the text carries, under their key.
pub(super) fn device_fields(d: &Device) -> [(&'static str, Option<&str>); 7] {
    [
        ("look", d.look_word()),
        ("vendor", d.vendor.as_deref()),
        ("model", d.model.as_deref()),
        ("role", d.role.as_deref()),
        ("ip", d.management_ip.as_deref()),
        ("location", d.location.as_deref()),
        ("notes", d.notes.as_deref()),
    ]
}

/// The same for a link. A mode the text has no word for is left out.
pub(super) fn link_fields(l: &Link) -> [(&'static str, Option<&str>); 7] {
    [
        ("vlan", l.vlan.as_deref()),
        ("bandwidth", l.bandwidth.as_deref()),
        ("mode", l.mode.as_ref().filter(|m| !matches!(m, LinkMode::Other(_))).map(LinkMode::as_str)),
        ("type", l.link_type.as_deref()),
        ("native", l.native_vlan.as_deref()),
        ("lacp", l.lacp.as_deref()),
        ("circuit", l.circuit_id.as_deref()),
    ]
}

/// Writes a design as text. Parsing it and planning against the same design finds
/// nothing to change.
pub fn serialise(doc: &Document) -> String {
    let handles = handles(doc);
    let mut sections: Vec<String> = Vec::new();
    let mut section = |title: &str, lines: Vec<String>| {
        if !lines.is_empty() {
            sections.push(format!("# {title}\n{}", lines.join("\n")));
        }
    };

    let devices = doc.devices.iter().filter_map(|d| {
        let handle = handles.get(&d.id)?;
        let mut line = format!("{} {}", type_word(&d.device_type), quote(handle));
        if *handle != d.name {
            let _ = write!(line, " name={}", quote(&d.name));
        }
        device_fields(d).into_iter().for_each(|(key, value)| attribute(&mut line, key, value));
        Some(line)
    });
    section("Devices", devices.collect());

    // A link with a missing end has no words; planning knows to leave it be.
    let links = doc.links.iter().filter_map(|l| {
        let operator = match l.arrow {
            Some(Arrow::End) => "->",
            Some(Arrow::Both) => "<->",
            _ => "-",
        };
        let [source, target] = [handles.get(&l.source_id)?, handles.get(&l.target_id)?].map(|h| quote(h));
        let mut line = format!("{source} {operator} {target}");
        link_fields(l).into_iter().for_each(|(key, value)| attribute(&mut line, key, value));
        Some(line)
    });
    section("Links", links.collect());

    // One without a range is known by its name alone, which NexText has no word for.
    let subnets = doc.subnets.iter().filter(|s| !s.cidr.trim().is_empty()).map(|s| {
        let mut line = format!("subnet {}", quote(&s.cidr));
        attribute(&mut line, "name", s.name.as_deref());
        attribute(&mut line, "gateway", s.gateway.as_deref());
        attribute(&mut line, "vlan", s.vlan_id.map(|v| v.to_string()).as_deref());
        attribute(&mut line, "zone", s.zone.as_deref());
        line
    });
    section("Subnets", subnets.collect());

    let vlans = doc.vlans.iter().map(|v| {
        let mut line = format!("vlan {}", v.vlan_id);
        attribute(&mut line, "name", Some(&v.name));
        attribute(&mut line, "zone", v.zone.as_deref());
        line
    });
    section("VLANs", vlans.collect());
    sections.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        nextext::{lexer::scan, parse},
        testing::*,
    };

    #[test]
    fn any_text_survives_as_a_word() {
        for text in [
            "WAN#1",
            "#12",
            "HQ \"Primary\"",
            "O'Brien",
            "C:\\racks",
            "end\\",
            "not \\n a newline",
            "a b",
            "  pad  ",
            "a\tb",
            "one\ntwo",
            "a\r\nb\rc",
            "Zürich-核心 🛰",
            "->",
            "a->b <-> c",
            "-",
            "--",
            "subnet",
            "VLAN",
            "router",
            "a=b=c",
            "",
            "=",
            "a\u{a0}b",
            "a\u{2028}b",
        ] {
            let line = format!("x {} k={}", quote(text), quote(text));
            assert_eq!(line.lines().count(), 1, "{text:?}");
            let words = scan(&line).unwrap();
            assert_eq!((words.len(), words[1].text.as_str()), (3, text));
            assert_eq!(words[2].pair(), Some(("k".into(), text.into())));
        }
    }

    #[test]
    fn devices_with_one_name_get_their_own_first_words() {
        let mut doc = design("router:a router:b router:c router:d", "");
        for (id, name) in [("a", "web"), ("b", "web"), ("c", "web~2"), ("d", "web")] {
            doc.devices.update(id, |d| d.name = name.into());
        }
        let handles = handles(&doc);
        assert_eq!(["a", "b", "c", "d"].map(|id| handles[id].as_str()), ["web", "web~3", "web~2", "web~4"]);
        assert!(serialise(&doc).contains("router web~3 name=web\n"));
    }

    #[test]
    fn reads_as_a_person_would_write_it() {
        let mut doc = design("isp:ISP firewall:FW", "");
        doc.devices.update("FW", |d| d.notes = Some("line one\nline two".into()));
        join_with(&mut doc, "ISP", "FW", |l| {
            l.arrow = Some(Arrow::End);
            l.bandwidth = Some("1 Gbps".into());
        });
        join(&mut doc, "FW", "gone");
        doc.vlans.insert(nexmap_model::Vlan::new(10, "Users"));
        let text = "# Devices\nisp ISP\nfirewall FW notes=\"line one\\nline two\"\n\n\
                    # Links\nISP -> FW bandwidth=\"1 Gbps\"\n\n# VLANs\nvlan 10 name=Users";
        assert_eq!(serialise(&doc), text);
        assert_eq!(parse(text).problems, []);
        assert_eq!(serialise(&Document::new("Empty")), "");
    }
}
