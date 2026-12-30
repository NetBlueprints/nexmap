//! Visio drawings: a ZIP of XML parts.
//!
//! What becomes what:
//! - a shape from a stencil NexMap knows ("Router") is a device;
//! - so is anything a connector is attached to, since the drawing links it;
//! - a frame drawn round devices is a zone, and other text a note;
//! - a line that touches a device without being attached is still a link.
//!
//! Macros and embedded objects are never opened, and no reference is followed
//! out of the archive.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use nexmap_engine::ip::is_valid_address;
use nexmap_model::{
    Block, CanvasObject, Device, DeviceType, Document, Id, Link, MAX_COORD, ObjectContent, Rect, ShapeKind,
    Span,
};

use crate::{
    ImportError,
    archive::Archive,
    kinds::{fit_look, guess_type, type_from_stencil},
    limits,
    preview::{Change, Edit, Group, ORIGIN, Plan, new_device},
    text::{Notes, clip, count, decode, long, pattern, short, thousands, tidy},
    xml::{self, Node, Visit},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeRole {
    Device,
    Zone,
    Note,
}

/// Something on a page that can be brought in.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    id: u32,
    pub role: ShapeRole,
    /// The stencil it came from; blank for a plain drawn shape.
    pub stencil: String,
    /// What the stencil, or failing that the text, says it is.
    pub kind: DeviceType,
    /// Whether the type came from the stencil.
    pub known: bool,
    pub name: String,
    /// The text after the name.
    more: String,
    /// Centre and size in inches, measured down from the top of the page.
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    data: ShapeData,
}

/// The shape data NexMap has a field for.
#[derive(Clone, Debug, Default, PartialEq)]
struct ShapeData {
    management_ip: Option<String>,
    vendor: Option<String>,
    model: Option<String>,
    serial: Option<String>,
    asset_tag: Option<String>,
    location: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct Wire {
    from: u32,
    to: u32,
    text: Option<String>,
    /// At least one end only touches its device.
    loose: bool,
}

/// One page of a drawing.
#[derive(Clone, Debug)]
pub struct Page {
    pub name: String,
    /// A title or border repeated behind other pages.
    pub background: bool,
    pub shapes: Vec<Shape>,
    wires: Vec<Wire>,
    /// Connectors with an end that reaches nothing.
    dangling: usize,
}

impl Page {
    pub fn link_count(&self) -> usize {
        self.wires.len()
    }
}

/// What to do with every shape of one stencil.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StencilChoice {
    As(DeviceType),
    LeaveOut,
}

/// A drawing that has been read. Change the choices, then call
/// [`Preview::refresh`](crate::Preview::refresh).
#[derive(Clone, Debug)]
pub struct Drawing {
    pages: Vec<Page>,
    notes: Notes,
    /// The pages to bring in, by position.
    pub chosen_pages: BTreeSet<usize>,
    /// Choices by stencil name. Others keep the type that was worked out.
    pub stencils: HashMap<String, StencilChoice>,
    /// Bring in frames and loose text as zones and notes.
    pub with_notes: bool,
}

/// One row of the "what the shapes are" list.
#[derive(Clone, Debug, PartialEq)]
pub struct StencilUse {
    /// Blank for plain drawn shapes.
    pub stencil: String,
    pub count: usize,
    /// The types its shapes were taken for.
    pub kinds: Vec<DeviceType>,
    pub known: bool,
    /// The name of one such shape.
    pub example: String,
}

impl Drawing {
    pub fn pages(&self) -> &[Page] {
        &self.pages
    }

    /// The stencils on the chosen pages: unknown ones first, then the most used.
    pub fn stencil_uses(&self) -> Vec<StencilUse> {
        let mut uses: BTreeMap<&str, StencilUse> = BTreeMap::new();
        let shapes = self.chosen_pages.iter().filter_map(|&i| self.pages.get(i)).flat_map(|p| &p.shapes);
        for shape in shapes.filter(|s| s.role == ShapeRole::Device) {
            let entry = uses.entry(&shape.stencil).or_insert_with(|| StencilUse {
                stencil: shape.stencil.clone(),
                count: 0,
                kinds: Vec::new(),
                known: shape.known,
                example: shape.name.clone(),
            });
            entry.count += 1;
            if !entry.kinds.contains(&shape.kind) {
                entry.kinds.push(shape.kind.clone());
            }
        }
        let mut uses: Vec<_> = uses.into_values().collect();
        uses.sort_by_key(|u| (u.known, std::cmp::Reverse(u.count)));
        uses
    }

    /// The type a shape is brought in as, or `None` to leave it out.
    fn kind_of(&self, shape: &Shape) -> Option<DeviceType> {
        match self.stencils.get(&shape.stencil) {
            Some(StencilChoice::LeaveOut) => None,
            Some(StencilChoice::As(kind)) => Some(kind.clone()),
            None => Some(shape.kind.clone()),
        }
    }
}

// Reading.

/// Whether a ZIP file is a drawing.
pub(crate) fn is_drawing(archive: &Archive<'_>) -> bool {
    archive.has("visio/document.xml") || archive.has("visio/pages/pages.xml")
}

pub(crate) fn read(archive: Archive<'_>) -> Result<Drawing, ImportError> {
    let mut parts = Parts { archive, visit };
    let index = parts.xml("visio/pages/pages.xml")?.ok_or(ImportError::NoVisioPages)?;
    let masters = read_masters(&mut parts)?;

    let mut notes = Notes::default();
    let targets = parts.relations("visio/pages/", "pages.xml")?;
    let mut pages = Vec::new();
    let mut shapes_left = limits::MAX_SHAPES;
    let mut dropped = 0;
    for (i, entry) in index.children_named("Page").enumerate() {
        if i >= limits::MAX_PAGES {
            notes.add(format!("Only the first {} pages were read.", limits::MAX_PAGES));
            break;
        }
        let name =
            entry.attr("Name").or(entry.attr("NameU")).and_then(short).unwrap_or(format!("Page {}", i + 1));
        let body = match targets.get(relation(entry)) {
            Some(target) => parts.xml(target)?,
            None => None,
        };
        let Some(body) = body else {
            notes.add(format!("Page \"{name}\" is missing from the file."));
            continue;
        };
        let height = entry.child("PageSheet").and_then(|sheet| number(sheet, "PageHeight")).unwrap_or(0.);
        let mut page = PageReader::new(&masters, height, shapes_left.min(limits::MAX_PAGE_SHAPES));
        page.collect(&body);
        shapes_left -= page.found.len();
        dropped += page.dropped;
        pages.push(page.finish(name, entry.attr("Background") == Some("1"), &body));
    }
    if pages.is_empty() {
        return Err(ImportError::NoVisioPages);
    }
    if dropped > 0 {
        notes.add(format!(
            "{} left out, because the drawing is too large or grouped too deeply.",
            count(dropped, "shape was", "shapes were")
        ));
    }
    let wanted = |page: &Page| !page.background && !page.shapes.is_empty();
    let mut chosen: BTreeSet<usize> = (0..pages.len()).filter(|&i| wanted(&pages[i])).collect();
    if chosen.is_empty() {
        chosen = (0..pages.len()).collect();
    }
    Ok(Drawing { pages, notes, chosen_pages: chosen, stencils: HashMap::new(), with_notes: true })
}

/// The XML in a file from an Office program.
pub(crate) struct Parts<'a> {
    pub archive: Archive<'a>,
    /// What to do with each element.
    pub visit: fn(&Node) -> Visit,
}

impl Parts<'_> {
    pub fn xml(&mut self, name: &str) -> Result<Option<Node>, ImportError> {
        let Some(bytes) = self.archive.read(name)? else { return Ok(None) };
        xml::parse(&decode(&bytes), self.visit).map(Some)
    }

    /// Relation ids and the parts they name, for the part `folder` + `file`.
    pub fn relations(&mut self, folder: &str, file: &str) -> Result<HashMap<String, String>, ImportError> {
        let Some(root) = self.xml(&format!("{folder}_rels/{file}.rels"))? else { return Ok(HashMap::new()) };
        Ok(root
            .children_named("Relationship")
            .filter(|r| r.attr("TargetMode") != Some("External"))
            .filter_map(|r| Some((r.attr("Id")?.to_owned(), resolve(folder, r.attr("Target")?))))
            .collect())
    }
}

/// Geometry, formatting and pictures are most of a drawing's bytes and are never
/// needed. Formatting marks and fields sit in the middle of text, so their tags go
/// but the words stay.
fn visit(node: &Node) -> Visit {
    match &*node.name {
        "Section" if node.attr("N") != Some("Property") => Visit::Skip,
        "ForeignData" | "Icon" | "Trigger" | "RefBy" => Visit::Skip,
        "cp" | "pp" | "tp" | "fld" => Visit::Inline,
        _ => Visit::Keep,
    }
}

/// `../masters/master1.xml` seen from `visio/pages/`, kept inside the archive.
fn resolve(folder: &str, target: &str) -> String {
    let mut path: Vec<&str> = if target.starts_with('/') { Vec::new() } else { folder.split('/').collect() };
    path.retain(|part| !part.is_empty());
    for part in target.split('/') {
        match part {
            ".." => {
                path.pop();
            }
            "" | "." => {}
            part => path.push(part),
        }
    }
    path.join("/")
}

fn relation(node: &Node) -> &str {
    node.child("Rel").and_then(|r| r.attr("r:id")).unwrap_or_default()
}

fn cell<'a>(node: &'a Node, name: &str) -> Option<&'a str> {
    node.children_named("Cell").find(|c| c.attr("N") == Some(name))?.attr("V")
}

fn number(node: &Node, name: &str) -> Option<f64> {
    cell(node, name)?.trim().parse().ok().filter(|n: &f64| n.is_finite() && n.abs() < MAX_COORD)
}

struct Master {
    name: String,
    width: Option<f64>,
    height: Option<f64>,
    is_line: bool,
}

fn read_masters(parts: &mut Parts<'_>) -> Result<HashMap<String, Master>, ImportError> {
    let mut masters = HashMap::new();
    let Some(index) = parts.xml("visio/masters/masters.xml")? else { return Ok(masters) };
    let targets = parts.relations("visio/masters/", "masters.xml")?;
    for entry in index.children_named("Master").take(5_000) {
        // Shapes that do not give their own size inherit the stencil's.
        let body = match targets.get(relation(entry)) {
            Some(target) => parts.xml(target)?,
            None => None,
        };
        let shape = body.as_ref().and_then(|b| b.child("Shapes")).and_then(|s| s.child("Shape"));
        let name = entry.attr("NameU").filter(|n| !n.is_empty()).or(entry.attr("Name")).unwrap_or_default();
        let master = Master {
            name: tidy(name, limits::MAX_NAME),
            width: shape.and_then(|s| number(s, "Width")),
            height: shape.and_then(|s| number(s, "Height")),
            is_line: shape.is_some_and(|s| cell(s, "BeginX").is_some()),
        };
        masters.insert(entry.attr("ID").unwrap_or_default().to_owned(), master);
    }
    Ok(masters)
}

type Point = (f64, f64);

/// A shape as drawn, before deciding what it is.
struct Drawn {
    stencil: String,
    text: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    data: HashMap<String, String>,
    is_line: bool,
    begin: Option<Point>,
    end: Option<Point>,
    is_picture: bool,
}

impl Drawn {
    fn contains(&self, (x, y): Point, slack: f64) -> bool {
        (x - self.x).abs() <= self.width / 2. + slack && (y - self.y).abs() <= self.height / 2. + slack
    }

    fn area(&self) -> f64 {
        self.width * self.height
    }
}

pattern! {
    /* Drawing furniture is never a device, whatever its text says. */
    FURNITURE = r"(?i)title|legend|border|background|container|swimlane|call-?out|text box|\bnote\b|annotation";
    CONNECTOR = r"(?i)connector|comm-?link|^line\b|\bcable\b|\bwire\b";
}

/// Groups may nest this deep before their contents are left out.
const MAX_GROUP_DEPTH: usize = 12;

struct PageReader<'a> {
    masters: &'a HashMap<String, Master>,
    height: f64,
    room: usize,
    found: Vec<Drawn>,
    /// Any shape id, including parts of a stencil shape, to its place in `found`.
    owner: HashMap<String, usize>,
    dropped: usize,
}

impl<'a> PageReader<'a> {
    fn new(masters: &'a HashMap<String, Master>, height: f64, room: usize) -> Self {
        Self { masters, height, room, found: Vec::new(), owner: HashMap::new(), dropped: 0 }
    }

    /// Lists the shapes. A group without a stencil is only things selected
    /// together, so it is opened up and its contents placed on the page. The parts
    /// of a stencil shape stay one shape.
    fn collect(&mut self, body: &Node) {
        let mut todo: Vec<(&Node, Point, usize)> = shapes_in(body).rev().map(|s| (s, (0., 0.), 0)).collect();
        while let Some((node, (ox, oy), depth)) = todo.pop() {
            if self.found.len() >= self.room || depth > MAX_GROUP_DEPTH {
                self.dropped += 1;
                continue;
            }
            // Deleted from the group its stencil came with.
            if node.attr("Del") == Some("1") {
                continue;
            }
            let master = node.attr("Master").and_then(|id| self.masters.get(id));
            let width = number(node, "Width").or(master.and_then(|m| m.width)).unwrap_or(1.).abs();
            let height = number(node, "Height").or(master.and_then(|m| m.height)).unwrap_or(1.).abs();
            let left =
                ox + number(node, "PinX").unwrap_or(0.) - number(node, "LocPinX").unwrap_or(width / 2.);
            let bottom =
                oy + number(node, "PinY").unwrap_or(0.) - number(node, "LocPinY").unwrap_or(height / 2.);
            let point =
                |x: &str, y: &str| Some((ox + number(node, x)?, self.height - (oy + number(node, y)?)));
            let begin = point("BeginX", "BeginY");
            let is_line = number(node, "BeginX").is_some() || master.is_some_and(|m| m.is_line);
            let whole = master.is_some() || is_line;
            let mut text = text_of(node);

            if !whole && node.child("Shapes").is_some() {
                todo.extend(shapes_in(node).rev().map(|s| (s, (left, bottom), depth + 1)));
                if text.is_empty() {
                    continue;
                }
            }
            let place = self.found.len();
            if whole {
                for part in node.descendants_named("Shape") {
                    if let Some(id) = part.attr("ID") {
                        self.owner.insert(id.to_owned(), place);
                    }
                    if text.is_empty() {
                        text = text_of(part);
                    }
                }
            }
            if let Some(id) = node.attr("ID") {
                self.owner.insert(id.to_owned(), place);
            }
            self.found.push(Drawn {
                stencil: master.map(|m| m.name.clone()).unwrap_or_default(),
                text,
                x: left + width / 2.,
                y: self.height - (bottom + height / 2.),
                width,
                height,
                data: data_of(node),
                is_line,
                begin,
                end: point("EndX", "EndY"),
                is_picture: node.attr("Type") == Some("Foreign"),
            });
        }
    }

    /// Decides what each shape is and joins the connectors up.
    fn finish(self, name: String, background: bool, body: &Node) -> Page {
        let Self { found, owner, .. } = self;
        let mut glue: HashMap<usize, [Option<usize>; 2]> = HashMap::new();
        // The "Ethernet" and "Ring network" shapes reach out to devices themselves.
        let mut reaches: Vec<(usize, usize)> = Vec::new();
        let connects = body.child("Connects").into_iter().flat_map(|c| c.children_named("Connect"));
        for connect in connects.take(limits::MAX_PAGE_SHAPES * 4) {
            let shape = |end: &str| owner.get(connect.attr(end)?).copied();
            let (Some(from), Some(to)) = (shape("FromSheet"), shape("ToSheet")) else { continue };
            if from == to {
                continue;
            }
            match connect.attr("FromCell").unwrap_or_default() {
                at if at.starts_with("Begin") => glue.entry(from).or_default()[0] = Some(to),
                at if at.starts_with("End") => glue.entry(from).or_default()[1] = Some(to),
                _ => reaches.push((from, to)),
            }
        }
        let hubs: HashSet<usize> = reaches.iter().map(|(hub, _)| *hub).collect();
        let is_line =
            |i: usize| !hubs.contains(&i) && (found[i].is_line || CONNECTOR.is_match(&found[i].stencil));
        let mut linked: HashSet<usize> = reaches.iter().flat_map(|(a, b)| [*a, *b]).collect();
        linked.extend(glue.iter().filter(|(line, _)| is_line(**line)).flat_map(|(_, ends)| ends).flatten());

        let known_kind = |d: &Drawn| {
            if d.stencil.is_empty() || FURNITURE.is_match(&d.stencil) {
                None
            } else {
                type_from_stencil(&d.stencil)
            }
        };
        let mut shapes = Vec::new();
        let mut devices = Vec::new();
        let mut others = Vec::new();
        for (i, drawn) in found.iter().enumerate().filter(|(i, _)| !is_line(*i)) {
            let known = known_kind(drawn);
            if known.is_none() && !linked.contains(&i) {
                others.push(i);
                continue;
            }
            devices.push(i);
            let is_known = known.is_some();
            let kind = known.unwrap_or_else(|| {
                let line = drawn.text.lines().next().unwrap_or_default();
                match guess_type(line, "") {
                    DeviceType::Generic => type_from_stencil(line).unwrap_or(DeviceType::Generic),
                    kind => kind,
                }
            });
            shapes.push(shape(i, drawn, ShapeRole::Device, kind, is_known));
        }
        // Notes before zones, so that text ends up in front of the frame around it.
        let mut zones = Vec::new();
        for i in others {
            let drawn = &found[i];
            let frames =
                drawn.area() > 1. && devices.iter().any(|&d| drawn.contains((found[d].x, found[d].y), 0.));
            if frames && !drawn.is_picture {
                zones.push(shape(i, drawn, ShapeRole::Zone, DeviceType::Generic, false));
            } else if !drawn.text.is_empty() {
                shapes.push(shape(i, drawn, ShapeRole::Note, DeviceType::Generic, false));
            }
        }
        shapes.append(&mut zones);

        // An end that is not attached but lies on a device was clearly meant for it.
        let is_device: HashSet<usize> = devices.iter().copied().collect();
        let under = |point: Option<Point>| {
            let on = devices.iter().copied().filter(|&d| point.is_some_and(|p| found[d].contains(p, 0.06)));
            on.min_by(|&a, &b| found[a].area().total_cmp(&found[b].area()))
        };
        let mut wires: Vec<Wire> = reaches
            .iter()
            .map(|&(a, b)| Wire { from: a as u32, to: b as u32, text: None, loose: false })
            .collect();
        let mut dangling = 0;
        for (i, drawn) in found.iter().enumerate().filter(|(i, _)| is_line(*i)) {
            let ends = glue.get(&i).copied().unwrap_or_default().map(|e| e.filter(|d| is_device.contains(d)));
            let from = ends[0].or_else(|| under(drawn.begin));
            let to = ends[1].or_else(|| under(drawn.end));
            match (from, to) {
                (Some(from), Some(to)) if from != to => wires.push(Wire {
                    from: from as u32,
                    to: to as u32,
                    text: short(&drawn.text),
                    loose: ends.contains(&None),
                }),
                // A plain line that reaches nothing is only decoration.
                (from, to) => dangling += usize::from(from != to || !drawn.stencil.is_empty()),
            }
        }
        Page { name, background, shapes, wires, dangling }
    }
}

fn shapes_in(node: &Node) -> impl DoubleEndedIterator<Item = &Node> {
    node.child("Shapes").into_iter().flat_map(|s| s.children_named("Shape"))
}

/// The text of a shape. A line broken by hand is stored with a separator character.
fn text_of(shape: &Node) -> String {
    let Some(text) = shape.child("Text") else { return String::new() };
    let lines =
        text.text.split(['\n', '\r', '\u{2028}', '\u{2029}']).map(|line| tidy(line, limits::MAX_NAME));
    let lines: Vec<String> = lines.filter(|line| !line.is_empty()).take(50).collect();
    clip(&lines.join("\n"), 2_000).to_owned()
}

/// Shape data by name and by label, in lower case without punctuation.
fn data_of(shape: &Node) -> HashMap<String, String> {
    let mut data = HashMap::new();
    let rows = shape.children_named("Section").flat_map(|s| s.children_named("Row"));
    for row in rows.take(200) {
        let Some(value) = cell(row, "Value").and_then(short) else { continue };
        for key in [row.attr("N"), cell(row, "Label")].into_iter().flatten() {
            let key: String =
                key.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect();
            if !key.is_empty() {
                data.entry(key).or_insert_with(|| value.clone());
            }
        }
    }
    data
}

fn shape(place: usize, drawn: &Drawn, role: ShapeRole, kind: DeviceType, known: bool) -> Shape {
    let pick = |keys: &[&str]| keys.iter().find_map(|k| drawn.data.get(*k)).cloned();
    let lines: Vec<&str> = drawn.text.lines().collect();
    let stated = pick(&["ipaddress", "managementip", "ip"]).filter(|ip| is_valid_address(ip));
    let data = ShapeData {
        management_ip: stated.or_else(|| lines.iter().find(|l| is_valid_address(l)).map(|l| (*l).to_owned())),
        vendor: pick(&["manufacturer", "vendor"]),
        model: pick(&["productnumber", "model", "modelnumber", "partnumber"]),
        serial: pick(&["serialnumber", "serial"]),
        asset_tag: pick(&["assetnumber", "assettag"]),
        location: pick(&["location", "room", "building"]),
    };
    let name = lines
        .iter()
        .find(|l| !is_valid_address(l))
        .map(|l| (*l).to_owned())
        .or_else(|| pick(&["networkname", "hostname", "devicename"]))
        .or_else(|| lines.first().map(|l| (*l).to_owned()))
        .unwrap_or_default();
    let more: Vec<&str> =
        lines.into_iter().filter(|l| *l != name && data.management_ip.as_deref() != Some(*l)).collect();
    Shape {
        id: place as u32,
        role,
        stencil: drawn.stencil.clone(),
        kind,
        known,
        more: more.join("\n"),
        name,
        x: drawn.x,
        y: drawn.y,
        width: drawn.width,
        height: drawn.height,
        data,
    }
}

// Placing on the canvas.

/// Icons are a fixed size on our canvas, so the space between them decides the
/// scale, not the drawing's own.
pub(crate) const ROOM: f64 = 120.;
const PAGE_GAP: f64 = 160.;

/// Pixels per inch that gives neighbouring devices room without scattering them.
fn scale_for(shapes: &[&Shape]) -> f64 {
    let points: Vec<Point> =
        shapes.iter().filter(|s| s.role == ShapeRole::Device).take(1_500).map(|s| (s.x, s.y)).collect();
    tightest(&points).map_or(100., |gap| (ROOM / gap).clamp(40., 320.))
}

/// How close neighbours stand to each other.
pub(crate) fn tightest(points: &[Point]) -> Option<f64> {
    let mut nearest: Vec<f64> = points
        .iter()
        .filter_map(|a| {
            let gaps = points.iter().map(|b| (a.0 - b.0).abs().max((a.1 - b.1).abs()));
            gaps.filter(|gap| *gap > 0.05).min_by(f64::total_cmp)
        })
        .collect();
    nearest.sort_by(f64::total_cmp);
    // The tightest tenth may overlap a little rather than blow up the whole drawing.
    nearest.get(nearest.len() / 10).copied()
}

pub(crate) fn pixels(value: f64) -> f64 {
    value.round().clamp(-MAX_COORD, MAX_COORD)
}

pub(crate) fn text_note(x: f64, y: f64, width: f64, text: &str) -> CanvasObject {
    let mut note = CanvasObject::text(pixels(x), pixels(y), "", Id::from(""));
    note.width = pixels(width);
    if let ObjectContent::Text { blocks, .. } = &mut note.content {
        *blocks = text
            .lines()
            .map(|line| Block::Paragraph {
                spans: vec![Span { text: line.to_owned(), marks: Vec::new() }],
                align: None,
            })
            .collect();
        note.height = pixels(28. * blocks.len().max(1) as f64);
    }
    note
}

impl Drawing {
    pub(crate) fn plan(&self, document: &Document) -> Plan {
        let mut plan = Plan { notes: self.notes.clone(), ..Plan::default() };
        let names: HashSet<String> = document.devices.iter().map(|d| d.name.trim().to_lowercase()).collect();
        let (mut loose, mut dangling, mut cut, mut repeated) = (0, 0, 0, 0);
        let (mut devices, mut objects) = (0, 0);
        let mut links = Vec::new();
        let mut left = ORIGIN;
        let several = self.chosen_pages.len() > 1;

        for (number, page) in self.chosen_pages.iter().filter_map(|&i| Some((i, self.pages.get(i)?))) {
            let keep = |s: &&Shape| match s.role {
                ShapeRole::Device => self.kind_of(s).is_some(),
                ShapeRole::Zone | ShapeRole::Note => self.with_notes,
            };
            let shapes: Vec<&Shape> = page.shapes.iter().filter(keep).collect();
            if shapes.is_empty() {
                continue;
            }
            let scale = scale_for(&shapes);
            let min = |edge: fn(&Shape) -> f64| shapes.iter().map(|s| edge(s)).fold(f64::INFINITY, f64::min);
            let (min_x, min_y) = (min(|s| s.x - s.width / 2.), min(|s| s.y - s.height / 2.));
            let top = ORIGIN + if several { 40. } else { 0. };
            let mut right = left;
            if several {
                plan.changes.push(object_change(
                    format!("page|{number}"),
                    format!("Page title: {}", page.name),
                    text_note(left, ORIGIN, 240., &page.name),
                ));
            }
            let mut placed: HashMap<u32, (Id, String, String)> = HashMap::new();
            for shape in shapes {
                let id = format!("shape|{number}|{}", shape.id);
                let (x, y) = (left + (shape.x - min_x) * scale, top + (shape.y - min_y) * scale);
                let (width, height) = ((shape.width * scale).max(24.), (shape.height * scale).max(20.));
                right = right.max(x + width / 2.);
                let room = match shape.role {
                    ShapeRole::Device => &mut devices,
                    ShapeRole::Zone | ShapeRole::Note => &mut objects,
                };
                let most = match shape.role {
                    ShapeRole::Device => limits::MAX_DRAWING_DEVICES,
                    ShapeRole::Zone | ShapeRole::Note => limits::MAX_DRAWING_NOTES,
                };
                if *room >= most {
                    cut += 1;
                    continue;
                }
                *room += 1;
                match shape.role {
                    ShapeRole::Device => {
                        let device = self.device(shape, x, y);
                        repeated += usize::from(names.contains(&device.name.trim().to_lowercase()));
                        placed.insert(shape.id, (device.id.clone(), device.name.clone(), id.clone()));
                        plan.changes.push(Change::device(id, device));
                    }
                    ShapeRole::Zone => {
                        let bounds = Rect {
                            x: pixels(x - width / 2.),
                            y: pixels(y - height / 2.),
                            width: pixels(width),
                            height: pixels(height),
                        };
                        let mut zone = CanvasObject::shape(bounds, ShapeKind::Rect, Id::from(""));
                        zone.z = Some(-10.);
                        if let ObjectContent::Shape { label, .. } = &mut zone.content {
                            *label = short(&shape.name);
                        }
                        plan.changes.push(object_change(id, format!("Zone: {}", shape.name), zone));
                    }
                    ShapeRole::Note => {
                        let text = format!("{}\n{}", shape.name, shape.more);
                        let note = text_note(x - width / 2., y - height / 2., width.max(120.), text.trim());
                        plan.changes.push(object_change(id, format!("Note: {}", shape.name), note));
                    }
                }
            }
            for (i, wire) in page.wires.iter().enumerate() {
                let (Some((a, a_name, a_id)), Some((b, b_name, b_id))) =
                    (placed.get(&wire.from), placed.get(&wire.to))
                else {
                    continue;
                };
                loose += usize::from(wire.loose);
                let link = Link { name: wire.text.clone(), ..Link::new(a.clone(), b.clone(), Id::from("")) };
                links.push(Change {
                    needs: vec![a_id.clone(), b_id.clone()],
                    ..Change::link(format!("wire|{number}|{i}"), link, a_name, b_name)
                });
            }
            dangling += page.dangling;
            left = right + PAGE_GAP;
        }
        plan.changes.append(&mut links);
        plan.skipped = dangling + cut;
        if loose > 0 {
            plan.notes.add(format!(
                "{} attached in the drawing, so joined to the shapes at the ends.",
                count(loose, "line is not", "lines are not")
            ));
        }
        if dangling > 0 {
            plan.left_out.add(format!(
                "{} a loose end, so left out.",
                count(dangling, "connector has", "connectors have")
            ));
        }
        if cut > 0 {
            plan.left_out.add(format!(
                "{} shapes are over the limit and left out. Import fewer pages at a time.",
                thousands(cut)
            ));
        }
        if repeated > 0 {
            plan.notes.add(format!(
                "{} already in your design. They are added as separate devices.",
                count(repeated, "of these names is", "of these names are")
            ));
        }
        plan
    }

    fn device(&self, shape: &Shape, x: f64, y: f64) -> Device {
        let kind = self.kind_of(shape).unwrap_or(DeviceType::Generic);
        let name = if !shape.name.is_empty() {
            shape.name.clone()
        } else if kind == DeviceType::Generic && !shape.stencil.is_empty() {
            shape.stencil.clone()
        } else {
            kind.label().to_owned()
        };
        let data = shape.data.clone();
        let mut device = new_device(kind, name);
        fit_look(&mut device, &shape.stencil);
        Device {
            x: pixels(x - device.width / 2.),
            y: pixels(y - device.height / 2.),
            management_ip: data.management_ip,
            vendor: data.vendor,
            model: data.model,
            serial: data.serial,
            asset_tag: data.asset_tag,
            location: data.location,
            notes: long(&shape.more),
            ..device
        }
    }
}

pub(crate) fn object_change(id: String, label: String, object: CanvasObject) -> Change {
    Change::new(id, Group::New, "Zones and notes", label, String::new(), Edit::AddObject(Box::new(object)))
}
