//! Diagrams and scans in XML: GraphML, draw.io and Nmap.

use std::collections::{HashMap, HashSet};

use nexmap_model::{CanvasObject, Device, DeviceType, Document, Id, Link, ObjectContent, Rect, ShapeKind};

use crate::{
    ImportError,
    csv::too_many_devices,
    kinds::{fit_look, type_from_label, type_from_stencil},
    limits,
    names::{NameIndex, NameMatch},
    preview::{Change, DeviceValue, Edit, Group, ORIGIN, Plan, grid, grid_from, new_device, next_grid_row},
    text::{Notes, count, pattern, short},
    visio::{ROOM, object_change, pixels, text_note, tightest},
    xml::{self, Node, Visit},
};

/// What is on a drawing besides devices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Frame {
    Zone,
    Words,
}

/// Devices and links read from a diagram, a scan or a list.
#[derive(Clone, Debug, Default)]
pub struct Graph {
    devices: Vec<Device>,
    /// Links, with the places of their ends in `devices`.
    links: Vec<(usize, usize, Link)>,
    notes: Notes,
    left_out: Notes,
    skipped: usize,
    /// Devices and links left out because there were too many.
    cut_devices: usize,
    cut_links: usize,
    /// The next place in the grid new devices are laid out in.
    slot: usize,
    /// Frames drawn round devices, and words that stand by themselves.
    zones: Vec<(Frame, String, Rect)>,
    /// The file says where things stand.
    placed: bool,
    /// What has the name of a device in the design is that device.
    joins: bool,
}

impl Graph {
    /// Whether the devices stand where the file has them.
    pub(crate) fn has_places(&self) -> bool {
        self.placed
    }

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
        self.skip_many(1, why);
    }

    pub(crate) fn skip_many(&mut self, many: usize, why: impl Into<String>) {
        self.skipped += many;
        self.left_out.add(why);
    }

    pub(crate) fn note(&mut self, line: impl Into<String>) {
        self.notes.add(line);
    }

    pub(crate) fn plan(&self, document: &Document) -> Plan {
        let skipped = self.skipped + self.cut_devices + self.cut_links;
        let (notes, left_out) = (self.notes.clone(), self.left_out.clone());
        let mut plan = Plan { notes, left_out, skipped, ..Plan::default() };
        if self.cut_devices > 0 {
            plan.left_out.add(too_many_devices());
        }
        if self.cut_links > 0 {
            let links = count(limits::MAX_LINKS, "link", "links");
            plan.left_out.add(format!("Only the first {links} are brought in."));
        }
        let device_id = |i: usize| format!("device|{i}");
        let names = NameIndex::new(document.devices.iter().filter(|_| self.joins));
        let known: Vec<Option<&Device>> = self
            .devices
            .iter()
            .map(|d| if let NameMatch::Found(own) = names.find(&d.name) { Some(own) } else { None })
            .collect();
        for (i, device) in self.devices.iter().enumerate() {
            match known[i] {
                Some(own) => plan.changes.extend(address_change(device_id(i), own, device)),
                None => plan.changes.push(Change::device(device_id(i), device.clone())),
            }
        }
        match known.iter().flatten().count() {
            0 => {}
            1 => plan.notes.add("1 device is in your design already, and gets the links."),
            n => plan.notes.add(format!("{n} devices are in your design already, and get the links.")),
        }
        let end = |i: usize, own: &Id| known[i].map_or_else(|| own.clone(), |d| d.id.clone());
        let mut linked: HashSet<(Id, Id)> = HashSet::new();
        if self.joins {
            let both = |l: &Link| {
                [(l.source_id.clone(), l.target_id.clone()), (l.target_id.clone(), l.source_id.clone())]
            };
            linked.extend(document.links.iter().flat_map(both));
        }
        for (i, (kind, name, bounds)) in self.zones.iter().enumerate() {
            if *kind == Frame::Words {
                let note = text_note(bounds.x, bounds.y, bounds.width.max(120.), name);
                plan.changes.push(object_change(format!("note|{i}"), format!("Note: {name}"), note));
                continue;
            }
            let mut zone = CanvasObject::shape(*bounds, ShapeKind::Rect, Id::from(""));
            zone.z = Some(-10.);
            if let ObjectContent::Shape { label, .. } = &mut zone.content {
                *label = short(name);
            }
            plan.changes.push(object_change(format!("zone|{i}"), format!("Zone: {name}"), zone));
        }
        for (i, (from, to, link)) in self.links.iter().enumerate() {
            let (Some(a), Some(b)) = (self.devices.get(*from), self.devices.get(*to)) else { continue };
            let mut link = link.clone();
            (link.source_id, link.target_id) = (end(*from, &a.id), end(*to, &b.id));
            // The two are joined in the design as they are here.
            if linked.contains(&(link.source_id.clone(), link.target_id.clone())) {
                continue;
            }
            let name = |i: usize, new: &Device| known[i].map_or(new.name.clone(), |d| d.name.clone());
            plan.changes.push(Change {
                needs: [*from, *to].into_iter().filter(|i| known[*i].is_none()).map(device_id).collect(),
                ..Change::link(format!("link|{i}"), link, &name(*from, a), &name(*to, b))
            });
        }
        plan
    }
}

/// The address that a drawing has for a device of the design.
fn address_change(id: String, own: &Device, drawn: &Device) -> Option<Change> {
    let new = drawn.management_ip.clone()?;
    let old = own.management_ip.as_deref().map(str::trim).filter(|t| !t.is_empty());
    if old.is_some_and(|old| old.split('/').next() == new.split('/').next()) {
        return None;
    }
    let group = if old.is_some() { Group::Conflict } else { Group::New };
    let edit = Edit::SetDevice { id: own.id.clone(), value: DeviceValue::ManagementIp(new.clone()) };
    let change = Change::new(id, group, own.name.clone(), "Management IP", new, edit);
    Some(Change { from: old.map(str::to_owned), ..change })
}

/// A label is a name with an address below it, or only one of them.
fn with_address(mut device: Device) -> Device {
    if let Some((name, last)) = device.name.trim().rsplit_once(' ') {
        let bare = last.trim_matches(['(', ')', '[', ']', ',']);
        let host = bare.split('/').next().unwrap_or_default();
        let name = name.trim_end_matches([' ', ',', '-', ':', '|']);
        if host.parse::<std::net::IpAddr>().is_ok() && !name.is_empty() {
            (device.management_ip, device.name) = (Some(host.to_owned()), name.to_owned());
        }
    }
    device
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
    let skip = ["Array", "mxPoint"];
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

    let mut graph = Graph { joins: true, ..Graph::default() };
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
            let why = format!("{page}{connectors} not attached to a shape at both ends, so left out.");
            graph.skip_many(loose, why);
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

/// Where the shapes of a page stand. What is in a group is measured from the group.
struct Places<'a>(HashMap<&'a str, (Option<&'a str>, Rect)>);

impl<'a> Places<'a> {
    fn new(cells: &[Cell<'a>]) -> Self {
        let place = |cell: &Cell<'a>| {
            let geometry = cell.node.child("mxGeometry")?;
            // Left out means nought. Anything that is no number means the shape has no place.
            let number = |name: &str| match geometry.attr(name) {
                None => Some(0.),
                Some(text) => text.parse::<f64>().ok().filter(|v| v.abs() <= FARTHEST),
            };
            let bounds =
                Rect { x: number("x")?, y: number("y")?, width: number("width")?, height: number("height")? };
            Some((cell.id?, (cell.node.attr("parent"), bounds)))
        };
        Self(cells.iter().filter(|c| c.node.attr("vertex") == Some("1")).filter_map(place).collect())
    }

    fn of(&self, id: &str) -> Option<Rect> {
        let (mut parent, mut bounds) = *self.0.get(id)?;
        // Nobody nests this deep; a file whose groups hold each other would never end.
        for _ in 0..DEEPEST {
            let Some((next, around)) = parent.and_then(|p| self.0.get(p)) else { break };
            (bounds.x, bounds.y) = (bounds.x + around.x, bounds.y + around.y);
            parent = *next;
        }
        Some(bounds)
    }
}

const DEEPEST: usize = 30;
const FARTHEST: f64 = 1e6;

/// Puts what a page brought in where the page has it, and says how far down it reaches.
/// Without a place for each there is no knowing, and the grid stays.
fn keep_places(
    devices: &mut [Device],
    at: &[Option<Rect>],
    zones: &mut Vec<(Frame, String, Rect)>,
    top: f64,
) -> Option<f64> {
    let at: Vec<Rect> = at.iter().copied().collect::<Option<_>>()?;
    let middles: Vec<(f64, f64)> = at.iter().map(|b| (b.x + b.width / 2., b.y + b.height / 2.)).collect();
    // All on one spot is a file without places too.
    let first = middles.first()?;
    if at.len() > 1 && middles.iter().all(|m| m == first) {
        return None;
    }
    let scale =
        tightest(middles.get(..1_500).unwrap_or(&middles)).map_or(1., |gap| (ROOM / gap).clamp(0.5, 3.));
    let corners = middles.iter().copied().chain(zones.iter().map(|(_, _, z)| (z.x, z.y)));
    let (left, above) = corners.fold((f64::INFINITY, f64::INFINITY), |(x, y), at| (x.min(at.0), y.min(at.1)));
    let across = |x: f64| ORIGIN + (x - left) * scale;
    let down = |y: f64| top + (y - above) * scale;
    let mut bottom = top;
    for (device, (x, y)) in devices.iter_mut().zip(middles) {
        device.x = pixels(across(x) - device.width / 2.);
        device.y = pixels(down(y) - device.height / 2.);
        bottom = bottom.max(device.y + device.height);
    }
    for (_, _, zone) in zones {
        *zone = Rect {
            x: pixels(across(zone.x) - ROOM / 4.),
            y: pixels(down(zone.y) - ROOM / 4.),
            width: pixels((zone.width * scale + ROOM / 2.).max(24.)),
            height: pixels((zone.height * scale + ROOM / 2.).max(20.)),
        };
        bottom = bottom.max(zone.y + zone.height);
    }
    Some(bottom)
}

/// Reads one page and returns how many connectors reach nothing.
fn read_page(cells: &[Cell<'_>], graph: &mut Graph) -> usize {
    let is = |cell: &Cell<'_>, what: &str| cell.node.attr(what) == Some("1");
    let edges: HashSet<&str> = cells.iter().filter(|c| is(c, "edge")).filter_map(|c| c.id).collect();
    // The text on a connector is a shape of its own that belongs to the connector.
    let mut edge_labels: HashMap<&str, &str> = HashMap::new();
    let mut places: HashMap<&str, usize> = HashMap::new();
    let standing = Places::new(cells);
    let joined: HashSet<&str> = cells
        .iter()
        .filter(|c| is(c, "edge"))
        .flat_map(|c| [c.node.attr("source"), c.node.attr("target")])
        .flatten()
        .collect();
    let holding: HashSet<&str> =
        cells.iter().filter(|c| is(c, "vertex")).filter_map(|c| c.node.attr("parent")).collect();
    let mut zones: Vec<(Frame, String, Rect)> = Vec::new();
    let mut at: Vec<Option<Rect>> = Vec::new();
    graph.slot = next_grid_row(graph.slot);
    let (began, top) = (graph.devices.len(), grid(graph.slot).1);
    for cell in cells.iter().filter(|c| is(c, "vertex")) {
        // What only holds other shapes is a frame round them.
        if let Some(id) = cell.id.filter(|id| holding.contains(id) && !joined.contains(id)) {
            if let (Some(label), Some(bounds)) = (&cell.label, standing.of(id))
                && graph.zones.len() + zones.len() < limits::MAX_DRAWING_NOTES
            {
                zones.push((Frame::Zone, label.clone(), bounds));
            }
            continue;
        }
        if let Some(edge) = cell.node.attr("parent").and_then(|p| edges.get(p)) {
            if let Some(label) = &cell.label {
                edge_labels.entry(edge).or_insert(label);
            }
            continue;
        }
        // Words by themselves, as a title over the drawing, are a note.
        let style = cell.node.attr("style").unwrap_or_default();
        if (style == "text" || style.starts_with("text;"))
            && let Some(label) = &cell.label
            && let Some(bounds) = cell.id.filter(|id| !joined.contains(id)).and_then(|id| standing.of(id))
            && graph.zones.len() + zones.len() < limits::MAX_DRAWING_NOTES
        {
            zones.push((Frame::Words, label.clone(), bounds));
            continue;
        }
        let mut device = with_address(labelled_device(cell.label.clone(), graph.devices.len()));
        let stencil = cell.node.attr("style").and_then(stencil_name).unwrap_or_default();
        if device.device_type == DeviceType::Generic
            && let Some(kind) = type_from_stencil(&stencil)
        {
            device.device_type = kind;
        }
        fit_look(&mut device, &stencil);
        let Some(place) = graph.add_device(device) else { continue };
        at.push(cell.id.and_then(|id| standing.of(id)));
        if let Some(id) = cell.id {
            places.insert(id, place);
        }
    }
    let page = graph.devices.get_mut(began..).unwrap_or_default();
    if let Some(bottom) = keep_places(page, &at, &mut zones, top) {
        graph.placed = true;
        graph.slot = grid_from(bottom);
        graph.zones.append(&mut zones);
    } else {
        // Nothing says where things stand, and words are kept all the same: above one another.
        let words = zones.into_iter().filter(|z| z.0 == Frame::Words).enumerate();
        let below = grid(next_grid_row(graph.slot)).1;
        graph.zones.extend(
            words.map(|(n, (kind, text, at))| {
                (kind, text, Rect { x: ORIGIN, y: below + 40. * n as f64, ..at })
            }),
        );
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
        let hosts = count(down, "host was", "hosts were");
        graph.skip_many(down, format!("{hosts} down when scanned, so left out."));
    }
    if graph.devices.is_empty() {
        graph.note("No host in this scan was up.");
    }
    Ok(graph)
}
