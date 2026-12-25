//! Diagrams and scans in XML: GraphML, draw.io and Nmap.

use std::collections::{HashMap, HashSet};

use nexmap_model::{Device, DeviceType, Id, Link};

use crate::{
    ImportError,
    csv::too_many_devices,
    kinds::{fit_look, type_from_label, type_from_stencil},
    limits,
    preview::{Change, Plan, grid, new_device, next_grid_row},
    text::{Notes, count, pattern, short},
    xml::{self, Node, Visit},
};

/// Devices and links read from a diagram, a scan or a list.
#[derive(Clone, Debug, Default)]
pub struct Graph {
    devices: Vec<Device>,
    /// Links, with the places of their ends in `devices`.
    links: Vec<(usize, usize, Link)>,
    notes: Notes,
    skipped: usize,
    /// Devices and links left out because there were too many.
    cut_devices: usize,
    cut_links: usize,
    /// The next place in the grid new devices are laid out in.
    slot: usize,
}

impl Graph {
    pub fn devices(&self) -> &[Device] {
        &self.devices
    }

    /// Adds a device in the next free spot and returns its place in the list, or
    /// `None` once there are too many.
    pub(crate) fn add_device(&mut self, device: Device) -> Option<usize> {
        if self.devices.len() >= limits::MAX_DEVICES {
            self.cut_devices += 1;
            return None;
        }
        let (x, y) = grid(self.slot);
        self.slot += 1;
        self.devices.push(Device { x, y, ..device });
        Some(self.devices.len() - 1)
    }

    pub(crate) fn link(&mut self, from: usize, to: usize, name: Option<String>) {
        let (Some(a), Some(b)) = (self.devices.get(from), self.devices.get(to)) else { return };
        if self.links.len() >= limits::MAX_LINKS {
            self.cut_links += 1;
            return;
        }
        let link = Link { name, ..Link::new(a.id.clone(), b.id.clone(), Id::from("")) };
        self.links.push((from, to, link));
    }

    pub(crate) fn skip(&mut self, why: impl Into<String>) {
        self.skipped += 1;
        self.notes.add(why);
    }

    pub(crate) fn skip_quietly(&mut self, many: usize) {
        self.skipped += many;
    }

    pub(crate) fn note(&mut self, line: impl Into<String>) {
        self.notes.add(line);
    }

    pub(crate) fn plan(&self) -> Plan {
        let skipped = self.skipped + self.cut_devices + self.cut_links;
        let mut plan = Plan { notes: self.notes.clone(), skipped, ..Plan::default() };
        if self.cut_devices > 0 {
            plan.notes.add(too_many_devices());
        }
        if self.cut_links > 0 {
            let links = count(limits::MAX_LINKS, "link", "links");
            plan.notes.add(format!("Only the first {links} are brought in."));
        }
        let device_id = |i: usize| format!("device|{i}");
        for (i, device) in self.devices.iter().enumerate() {
            plan.changes.push(Change::device(device_id(i), device.clone()));
        }
        for (i, (from, to, link)) in self.links.iter().enumerate() {
            let (Some(a), Some(b)) = (self.devices.get(*from), self.devices.get(*to)) else { continue };
            plan.changes.push(Change {
                needs: vec![device_id(*from), device_id(*to)],
                ..Change::link(format!("link|{i}"), link.clone(), &a.name, &b.name)
            });
        }
        plan
    }
}

fn labelled_device(label: Option<String>, index: usize) -> Device {
    let kind = label.as_deref().map_or(DeviceType::Generic, type_from_label);
    new_device(kind, label.unwrap_or_else(|| format!("node-{index}")))
}

pattern! {
    LABEL_KEY = r"(?i)label|name|title|hostname";
    TAG = r"<[^<>]+>";
    ENTITY = r"&[^;&]+;";
}

/// GraphML: a node becomes a device and an edge a link.
pub(crate) fn read_graphml(text: &str) -> Result<Graph, ImportError> {
    let root = xml::parse(text, |_| Visit::Keep)?;
    if *root.name != *"graphml" {
        return Err(ImportError::WrongKind { expected: "a GraphML file" });
    }
    let keys: HashMap<&str, &str> = root
        .descendants_named("key")
        .filter_map(|k| Some((k.attr("id")?, k.attr("attr.name").or(k.attr("yfiles.type"))?)))
        .collect();
    let mut graph = Graph::default();
    let mut places: HashMap<&str, usize> = HashMap::new();
    for node in root.descendants_named("node") {
        let id = node.attr("id");
        let label = node_label(node, &keys).or(id.and_then(short));
        if let Some(place) = graph.add_device(labelled_device(label, graph.devices.len()))
            && let Some(id) = id
        {
            places.insert(id, place);
        }
    }
    for (i, edge) in root.descendants_named("edge").enumerate() {
        let end = |name: &str| places.get(edge.attr(name)?).copied();
        match (end("source"), end("target")) {
            (Some(from), Some(to)) => graph.link(from, to, None),
            _ => graph
                .skip(format!("Edge {} ends on a node that is not in the file, so it was skipped.", i + 1)),
        }
    }
    if graph.devices.is_empty() {
        graph.note("The file has no nodes in it.");
    }
    Ok(graph)
}

/// The value that reads like a name, or failing that the first one there is.
fn node_label(node: &Node, keys: &HashMap<&str, &str>) -> Option<String> {
    let mut first = None;
    for data in node.children_named("data") {
        let Some(text) = short(&data.full_text()) else { continue };
        let key = data.attr("key").unwrap_or_default();
        if LABEL_KEY.is_match(key) || keys.get(key).is_some_and(|name| LABEL_KEY.is_match(name)) {
            return Some(text);
        }
        first.get_or_insert(text);
    }
    first
}

const COMPRESSED: &str = "If the file is compressed, open it in draw.io, turn off File > Properties > Compressed, and save it again.";

/// draw.io: every page's shapes become devices and its connectors links.
///
/// Pages number their shapes separately, so a connector only ever finds shapes
/// on its own page.
pub(crate) fn read_drawio(text: &str) -> Result<Graph, ImportError> {
    let skip = ["mxGeometry", "Array", "mxPoint"];
    let root = xml::parse(text, |n| if skip.contains(&&*n.name) { Visit::Skip } else { Visit::Keep })?;
    if !matches!(&*root.name, "mxfile" | "mxGraphModel" | "diagram") {
        return Err(ImportError::WrongKind { expected: "a draw.io diagram" });
    }
    let mut pages: Vec<(String, Vec<Cell<'_>>)> = root
        .descendants_named("diagram")
        .enumerate()
        .map(|(i, page)| {
            let name = page.attr("name").and_then(short).unwrap_or_else(|| format!("Page-{}", i + 1));
            (name, cells(page))
        })
        .collect();
    if pages.is_empty() {
        pages.push((String::new(), cells(&root)));
    }

    let mut graph = Graph::default();
    let several = pages.len() > 1;
    let (readable, empty): (Vec<_>, Vec<_>) = pages.into_iter().partition(|(_, cells)| !cells.is_empty());
    if readable.is_empty() {
        graph.note(format!("There are no shapes in this file that NexMap can read. {COMPRESSED}"));
        return Ok(graph);
    }
    for (name, _) in &empty {
        graph.skip(format!(
            "Page \"{name}\" has no shapes that NexMap can read, so it was skipped. {COMPRESSED}"
        ));
    }
    if readable.len() > 1 {
        let names: Vec<&str> = readable.iter().take(20).map(|(name, _)| name.as_str()).collect();
        graph.note(format!("{} pages were joined into one diagram: {}.", readable.len(), names.join(", ")));
    }
    for (name, cells) in &readable {
        let loose = read_page(cells, &mut graph);
        if loose > 0 {
            let page = if several { format!("Page \"{name}\": ") } else { String::new() };
            let connectors = count(loose, "connector is", "connectors are");
            graph.note(format!("{page}{connectors} not attached to a shape at both ends, so left out."));
            graph.skip_quietly(loose);
        }
    }
    Ok(graph)
}

/// One `mxCell`, with the id and label of the wrapper draw.io puts round a cell
/// that has custom properties.
struct Cell<'a> {
    node: &'a Node,
    id: Option<&'a str>,
    label: Option<String>,
}

fn cells(page: &Node) -> Vec<Cell<'_>> {
    let mut found = Vec::new();
    let mut wrapper: Option<&Node> = None;
    for node in page.descendants() {
        match &*node.name {
            "object" | "UserObject" => wrapper = Some(node),
            "mxCell" => {
                let wrapper = wrapper.take().filter(|_| node.attr("id").is_none());
                let label =
                    node.attr("value").or(wrapper.and_then(|w| w.attr("label"))).and_then(plain_label);
                found.push(Cell { node, id: node.attr("id").or(wrapper.and_then(|w| w.attr("id"))), label });
            }
            _ => {}
        }
    }
    found
}

/// Labels are HTML; only the words are kept.
fn plain_label(html: &str) -> Option<String> {
    short(&ENTITY.replace_all(&TAG.replace_all(html, " "), " "))
}

/// The words in a network stencil's name: `shape=mxgraph.cisco.routers.atm_router;`
/// gives `atm router`.
fn stencil_name(style: &str) -> Option<String> {
    let shape = style.split(';').find_map(|part| part.trim().strip_prefix("shape="))?;
    let name = shape.strip_prefix("mxgraph.")?.rsplit('.').next()?;
    Some(name.replace(['_', '-'], " "))
}

/// Reads one page and returns how many connectors reach nothing.
fn read_page(cells: &[Cell<'_>], graph: &mut Graph) -> usize {
    let is = |cell: &Cell<'_>, what: &str| cell.node.attr(what) == Some("1");
    let edges: HashSet<&str> = cells.iter().filter(|c| is(c, "edge")).filter_map(|c| c.id).collect();
    // The text on a connector is a shape of its own that belongs to the connector.
    let mut edge_labels: HashMap<&str, &str> = HashMap::new();
    let mut places: HashMap<&str, usize> = HashMap::new();
    graph.slot = next_grid_row(graph.slot);
    for cell in cells.iter().filter(|c| is(c, "vertex")) {
        if let Some(edge) = cell.node.attr("parent").and_then(|p| edges.get(p)) {
            if let Some(label) = &cell.label {
                edge_labels.entry(edge).or_insert(label);
            }
            continue;
        }
        let mut device = labelled_device(cell.label.clone(), graph.devices.len());
        let stencil = cell.node.attr("style").and_then(stencil_name).unwrap_or_default();
        if device.device_type == DeviceType::Generic
            && let Some(kind) = type_from_stencil(&stencil)
        {
            device.device_type = kind;
        }
        fit_look(&mut device, &stencil);
        if let Some(place) = graph.add_device(device)
            && let Some(id) = cell.id
        {
            places.insert(id, place);
        }
    }
    let mut loose = 0;
    for cell in cells.iter().filter(|c| is(c, "edge")) {
        let end = |name: &str| places.get(cell.node.attr(name)?).copied();
        let name = || cell.label.clone().or_else(|| edge_labels.get(cell.id?).map(|l| (*l).to_owned()));
        match (end("source"), end("target")) {
            (Some(from), Some(to)) => graph.link(from, to, name()),
            _ => loose += 1,
        }
    }
    loose
}

/// An Nmap scan: every host that was up becomes a device.
pub(crate) fn read_nmap(text: &str) -> Result<Graph, ImportError> {
    let skip = ["ports", "trace", "hostscript", "scaninfo", "times", "tcpsequence", "ipidsequence"];
    let root = xml::parse(text, |n| if skip.contains(&&*n.name) { Visit::Skip } else { Visit::Keep })?;
    if *root.name != *"nmaprun" {
        return Err(ImportError::WrongKind { expected: "an Nmap scan" });
    }
    let mut graph = Graph::default();
    let mut down = 0;
    for host in root.descendants_named("host") {
        let state = host.child("status").and_then(|s| s.attr("state"));
        if state.is_some_and(|s| s != "up") {
            down += 1;
            continue;
        }
        let address = |kinds: &[Option<&str>]| {
            let found =
                kinds.iter().find_map(|k| host.children_named("address").find(|a| a.attr("addrtype") == *k));
            found.and_then(|a| a.attr("addr")).and_then(short)
        };
        // A hardware address is not somewhere to reach a device.
        let ip = address(&[Some("ipv4"), Some("ipv6"), None]);
        let named = host.descendants_named("hostname").find_map(|h| short(h.attr("name")?));
        let system = host.descendants_named("osmatch").find_map(|o| short(o.attr("name")?));
        let index = graph.devices.len();
        let name = named.or_else(|| ip.clone()).unwrap_or_else(|| format!("host-{index}"));
        // Without a telling name, the scan's own word for the kind of thing it is.
        let class = || host.descendants_named("osclass").find_map(|c| type_from_stencil(c.attr("type")?));
        let kind = match type_from_label(system.as_deref().unwrap_or(&name)) {
            DeviceType::Generic => class().unwrap_or(DeviceType::Generic),
            kind => kind,
        };
        graph.add_device(Device { management_ip: ip, notes: system, ..new_device(kind, name) });
    }
    if down > 0 {
        graph.skip_quietly(down);
        graph.note(format!("{} down when scanned, so left out.", count(down, "host was", "hosts were")));
    }
    if graph.devices.is_empty() {
        graph.note("No host in this scan was up.");
    }
    Ok(graph)
}
