//! Builds a configuration line by line, and keeps its TODOs for the interface.

use std::collections::{BTreeMap, HashSet};

use super::{
    facts::{Facts, Port, PortKind, Switching},
    sanitise,
    vlans::{self, Range},
};

/// Something the design leaves open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigTodo {
    pub text: String,
    /// The ports it applies to.
    pub ports: Vec<String>,
}

pub(super) struct Writer {
    lines: Vec<String>,
    pub todos: Vec<ConfigTodo>,
    mark: char,
    /// While set, commands are written as comments: to be read, not run.
    muted: bool,
}

pub(super) struct Header<'a> {
    pub syntax: &'static str,
    /// Set when this syntax is a stand-in, with the reason.
    pub caution: Option<&'a str>,
}

impl Writer {
    pub fn new(mark: char) -> Self {
        Self { lines: Vec::new(), todos: Vec::new(), mark, muted: false }
    }

    /// A command.
    pub fn line(&mut self, text: impl AsRef<str>) {
        let text = text.as_ref();
        let line = if self.muted { format!("{}   {text}", self.mark) } else { text.to_owned() };
        self.lines.push(sanitise::one_line(&line));
    }

    pub fn comment(&mut self, text: &str, indent: &str) {
        self.lines.push(sanitise::one_line(&format!("{indent}{} {text}", self.mark)).trim_end().to_owned());
    }

    pub fn gap(&mut self) {
        let blank = if self.mark == '!' { "!" } else { "" };
        if self.lines.last().is_some_and(|l| !l.is_empty() && l != "!" && l != "#") {
            self.lines.push(blank.into());
        }
    }

    /// `port` names the port in the list of things to do; in the text the comment
    /// stands beside it already.
    pub fn todo(&mut self, text: &str, port: Option<&str>, indent: &str) {
        self.comment(&format!("TODO: {text}"), indent);
        // As it reads in the text, so that one can be found from the other.
        let text = sanitise::one_line(text).trim_end().to_owned();
        let at = match self.todos.iter().position(|t| t.text == text) {
            Some(at) => at,
            None => {
                self.todos.push(ConfigTodo { text, ports: Vec::new() });
                self.todos.len() - 1
            }
        };
        if let Some(port) = port.filter(|p| !self.todos[at].ports.iter().any(|q| q == p)) {
            self.todos[at].ports.push(port.to_owned());
        }
    }

    /// Writes a block, as comments unless `live`.
    pub fn block(&mut self, live: bool, body: impl FnOnce(&mut Self)) {
        let before = self.muted;
        self.muted = before || !live;
        body(self);
        self.muted = before;
    }

    pub fn header(&mut self, facts: &Facts, header: &Header) {
        let device = facts.device;
        let or = |text: String, fallback: &str| if text.is_empty() { fallback.to_owned() } else { text };
        let name = or(sanitise::text(&device.name, 80), "Unnamed device");
        let project = sanitise::text(facts.project, 80);
        let make = [&device.vendor, &device.model].map(|t| t.as_deref().unwrap_or_default()).join(" ");
        let make = sanitise::text(&make, 80);
        self.comment(&if project.is_empty() { name } else { format!("{name} ({project})") }, "");
        self.comment(
            &if make.is_empty() { header.syntax.to_owned() } else { format!("{} for {make}", header.syntax) },
            "",
        );
        self.comment("", "");
        self.comment("Starting point made by NexMap from the network diagram. Review it before use.", "");
        self.comment("It holds only what the diagram records. TODO marks what is missing.", "");
        self.comment("Not included: logins, SNMP, access rules, spanning tree, routing protocols.", "");
        if let Some(caution) = header.caution {
            self.todo(caution, None, "");
        }
        self.gap();
    }

    /// The things to do about a port, those about switching only where it matters.
    pub fn port_todos(&mut self, port: &Port, switching: bool, indent: &str) {
        for todo in port.todos.iter().filter(|t| switching || !t.switching) {
            self.todo(&todo.text, Some(&label(port)), indent);
        }
    }

    /// What is missing for the device as a whole, and the ports left out.
    pub fn rest(&mut self, facts: &Facts) {
        if let Some((address, why)) = &facts.unplaced {
            let prefix = address.prefix.map_or(String::new(), |p| format!("/{p}"));
            self.todo(&format!("management IP {}{prefix} is not assigned: {why}", address.ip), None, "");
        }
        facts.todos.iter().for_each(|t| self.todo(t, None, ""));
        let count = facts.unused.len();
        if count > 0 {
            let shown = facts.unused.iter().take(6).map(String::as_str).collect::<Vec<_>>().join(", ");
            let more = if count > 6 { ", ..." } else { "" };
            self.gap();
            self.comment(
                &format!(
                    "Left out: {} with no link, VLAN or address in the diagram ({shown}{more})",
                    crate::names::plural(count, "port")
                ),
                "",
            );
        }
    }

    pub fn unlisted(&mut self, facts: &Facts) {
        if let Some(list) = &facts.unlisted {
            self.todo(
                &format!("trunks carry VLANs that are not in the design's VLAN list, so they are not created: {list}"),
                None,
                "",
            );
        }
    }

    pub fn finish(self) -> (String, Vec<ConfigTodo>) {
        let mut text = self.lines.join("\n");
        text.truncate(text.trim_end_matches('\n').len());
        text.push('\n');
        (text, self.todos)
    }
}

/// Names a port in the list of things to do.
pub(super) fn label(port: &Port) -> String {
    let name = sanitise::text(&port.name, 40);
    if !name.is_empty() {
        name
    } else if let Some(vlan) = port.vlan() {
        format!("VLAN {vlan}")
    } else {
        "an unnamed port".into()
    }
}

/// Turns port names into the platform's own, each used once. A name the platform
/// would refuse, or one already used, is not live: its block is written as
/// comments, because after a refused "interface" line the lines that follow would
/// land on whatever port was open before.
pub(super) struct PortNames {
    used: HashSet<String>,
    accepts: fn(&str) -> bool,
    platform: &'static str,
}

impl PortNames {
    pub fn new(accepts: fn(&str) -> bool, platform: &'static str) -> Self {
        Self { used: HashSet::new(), accepts, platform }
    }

    pub fn claim(&mut self, w: &mut Writer, port: &Port) -> (String, bool) {
        let name = sanitise::port_name(&port.name);
        let at = label(port);
        if !(self.accepts)(&name) {
            let text =
                format!("the port name is not a {} port, so its lines are commented out", self.platform);
            w.todo(&text, Some(&at), "");
            return (if name.is_empty() { "PORT-NAME".into() } else { name }, false);
        }
        if !self.used.insert(name.to_lowercase()) {
            w.todo("another port has the same name, so its lines are commented out", Some(&at), "");
            return (name, false);
        }
        (name, true)
    }
}

/// Ports that sub-interfaces hang off, in lower case. They route, whatever their
/// link says.
pub(super) fn parents(facts: &Facts) -> HashSet<String> {
    let parent = |p: &Port| match &p.kind {
        PortKind::Sub { parent, .. } => Some(sanitise::port_name(parent).to_lowercase()),
        _ => None,
    };
    facts.ports.iter().filter_map(parent).collect()
}

/// A safe name for each VLAN, unique on the device and never one that the platform
/// keeps for itself.
pub(super) fn vlan_names(
    facts: &Facts,
    reserved: &[&str],
    fallback: fn(u16) -> String,
) -> BTreeMap<u16, String> {
    let mut used: HashSet<String> = reserved.iter().map(|r| (*r).to_owned()).collect();
    let mut out = BTreeMap::new();
    for (id, name) in &facts.vlans {
        let mut name = sanitise::vlan_name(name, 32);
        if name.is_empty() {
            name = fallback(*id);
        }
        if name.is_empty() {
            continue;
        }
        if name.starts_with(|c: char| c.is_ascii_digit()) {
            name.insert(0, 'v');
            name.truncate(32);
        }
        if used.contains(&name.to_lowercase()) {
            name.truncate(27);
            name = format!("{name}-{id}");
        }
        used.insert(name.to_lowercase());
        out.insert(*id, name);
    }
    out
}

/// The TODO for a port that should carry an address and does not.
pub(super) fn no_address(port: &Port) -> String {
    if !port.is_physical() {
        return "the interface has no address in the design".into();
    }
    let list: Vec<Range> = match &port.switching {
        Some(Switching::Access(id)) => vec![(*id, *id)],
        Some(Switching::Trunk { allowed: Some(list), .. }) => list.iter().take(16).copied().collect(),
        _ => Vec::new(),
    };
    if list.is_empty() {
        "the port has no address in the design".into()
    } else {
        format!(
            "the port carries VLAN {} but has no address; add a sub-interface or address for each",
            vlans::format(&list)
        )
    }
}

pub(super) const NO_VLAN: &str =
    "the sub-interface has no VLAN in the design, so its lines are commented out";
pub(super) const BAD_VLAN: &str = "the VLAN interface has no valid VLAN number, so it is left out";
pub(super) const BOTH: &str = "the port has both an address and VLANs; it is set up as a routed port";
pub(super) const NO_LIST: &str = "the trunk lists no VLANs in the design; limit it to the ones it needs";
pub(super) const NO_MODE: &str = "access VLAN or trunk is not set in the design";
