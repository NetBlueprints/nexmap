//! What an import would do, held as a value the person can edit and then apply.

use std::collections::{HashMap, HashSet};

use nexmap_engine::fit::Plugged;
use nexmap_engine::fit::check_link_among;
use nexmap_model::{
    CanvasObject, Device, DeviceType, Document, Face, Id, Interface, Layer, Link, LinkMode, MAX_COORD,
    PortRef, RackCable, Subnet, Vlan,
};

use crate::{
    Format,
    csv::Table,
    graph::Graph,
    kinds::fit_look,
    merge::Output,
    text::{Notes, thousands},
    visio::Drawing,
};

/// What a change does to something the person may have typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    /// Fills a blank or adds an object. Nothing is lost.
    New,
    /// Says the same thing with more detail, such as an address gaining its prefix.
    Changed,
    /// The design says something else. Off until the person turns it on.
    Conflict,
}

/// A new value for one field of a device.
#[derive(Clone, Debug, PartialEq)]
pub enum DeviceValue {
    Name(String),
    Type(DeviceType),
    Vendor(String),
    Model(String),
    Serial(String),
    ManagementIp(String),
}

/// New values for a port. Blank fields are left as they are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PortValues {
    pub vlan: Option<u16>,
    pub speed: Option<String>,
    pub ip: Option<String>,
    pub notes: Option<String>,
    /// The connector, in the words that are recorded with a port.
    pub kind: Option<String>,
    /// The module in it.
    pub module: Option<String>,
    pub side: Option<Face>,
}

/// New values for a link. Blank fields are left as they are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinkValues {
    /// Port id and name at the source end.
    pub source: Option<(Id, String)>,
    /// Port id and name at the target end.
    pub target: Option<(Id, String)>,
    pub trunk: bool,
    /// No longer a guess: the devices report each other.
    pub confirmed: bool,
}

/// One edit to a document.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    AddDevice(Box<Device>),
    SetDevice {
        id: Id,
        value: DeviceValue,
    },
    AddPort {
        device: Id,
        port: Box<Interface>,
    },
    SetPort {
        device: Id,
        port: Id,
        values: PortValues,
    },
    AddLink(Box<Link>),
    SetLink {
        id: Id,
        values: LinkValues,
    },
    AddVlan(Vlan),
    RenameVlan {
        id: Id,
        name: String,
    },
    AddSubnet(Subnet),
    /// A patch cable between two ports. One without a colour gets that of its kind later.
    AddCable(Box<RackCable>),
    AddObject(Box<CanvasObject>),
}

/// One line of a preview. It is applied when `on` is set and everything it
/// `needs` is on too.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// The same after a refresh, so choices survive.
    pub id: String,
    pub group: Group,
    pub on: bool,
    /// The heading to list it under, such as a device name or "Links".
    pub section: String,
    pub label: String,
    /// The value in the design, for changes that replace one.
    pub from: Option<String>,
    pub to: String,
    /// The command it was read from.
    pub source: Option<String>,
    /// Changes that must be on as well: a link needs its new devices.
    pub needs: Vec<String>,
    pub edits: Vec<Edit>,
}

impl Change {
    pub(crate) fn new(
        id: String,
        group: Group,
        section: impl Into<String>,
        label: impl Into<String>,
        to: String,
        edit: Edit,
    ) -> Self {
        Self {
            id,
            group,
            on: group != Group::Conflict,
            section: section.into(),
            label: label.into(),
            from: None,
            to,
            source: None,
            needs: Vec::new(),
            edits: vec![edit],
        }
    }

    pub(crate) fn device(id: String, mut device: Device) -> Self {
        fit_look(&mut device, "");
        let label = device.name.clone();
        let to = describe_device(&device);
        Self::new(id, Group::New, "Devices", label, to, Edit::AddDevice(Box::new(device)))
    }

    pub(crate) fn link(id: String, link: Link, from: &str, to: &str) -> Self {
        let end = |name: &str, port: &Option<String>| match port {
            Some(port) => format!("{name} {port}"),
            None => name.to_owned(),
        };
        let label = format!("{} ↔ {}", end(from, &link.source_interface), end(to, &link.target_interface));
        let about = [
            link.name.clone(),
            link.bandwidth.clone(),
            link.vlan.as_ref().map(|v| format!("VLAN {v}")),
            link.mode.as_ref().map(ToString::to_string),
        ];
        let about = about.into_iter().flatten().collect::<Vec<_>>().join(" · ");
        Self::new(id, Group::New, "Links", label, about, Edit::AddLink(Box::new(link)))
    }
}

/// A device in a few words: type, model, serial number, address, ports.
pub(crate) fn describe_device(device: &Device) -> String {
    let ports = device.interfaces.len();
    [
        (device.device_type != DeviceType::Generic).then(|| device.device_type.label().to_owned()),
        device.model.clone(),
        device.serial.as_ref().map(|s| format!("serial {s}")),
        device.management_ip.clone(),
        (ports > 0).then(|| crate::text::count(ports, "port", "ports")),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
}

/// What was read, with the choices that belong to its format.
#[derive(Clone, Debug)]
pub enum Source {
    /// A table: choose what its rows are and which column is which.
    Table(Table),
    /// A diagram, scan or list of devices. There is nothing to choose.
    Graph(Graph),
    /// A Visio drawing: choose pages and what each stencil becomes.
    Drawing(Drawing),
    /// Command output: choose which device in the design each one is.
    Output(Output),
}

/// The outcome of reading a source against a document.
#[derive(Debug, Default)]
pub(crate) struct Plan {
    pub changes: Vec<Change>,
    pub notes: Notes,
    pub skipped: usize,
    /// Cables left out as a port they name is not in the design.
    pub missing_ports: usize,
}

impl Plan {
    pub fn skip(&mut self, why: impl Into<String>) {
        self.skipped += 1;
        self.notes.add(why);
    }
}

/// Everything an import would add or change, before anything happens.
#[derive(Clone, Debug)]
pub struct Preview {
    pub format: Format,
    /// What was read. After editing it, call [`refresh`](Self::refresh).
    pub source: Source,
    pub changes: Vec<Change>,
    /// What was left out and why, and anything else worth knowing.
    pub notes: Vec<String>,
    /// Rows, hosts or entries that were not used.
    pub skipped: usize,
    /// Cables of a list that are left out as a port they name is not in the design. See
    /// [`Table::make_ports`].
    pub missing_ports: usize,
    /// The layer new objects go on. `None`, or a layer that is gone, means the
    /// first layer.
    pub layer: Option<Id>,
    /// Choices that differ from the default, kept while their change is away.
    choices: HashMap<String, bool>,
}

/// What [`Preview::apply`] did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Applied {
    /// The new devices, to select or bring into view.
    pub devices: Vec<Id>,
    pub links: usize,
    pub vlans: usize,
    pub subnets: usize,
    /// The new patch cables that have no colour yet.
    pub plain_cables: Vec<Id>,
    pub objects: usize,
    /// Changes that were made, additions included.
    pub changes: usize,
}

/// How many objects the chosen changes would add.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub devices: usize,
    pub links: usize,
    pub vlans: usize,
    pub subnets: usize,
    pub cables: usize,
    pub objects: usize,
    /// Edits to things already in the design.
    pub updates: usize,
}

impl Preview {
    pub(crate) fn new(format: Format, source: Source, document: &Document) -> Self {
        let mut preview = Self {
            format,
            source,
            changes: Vec::new(),
            notes: Vec::new(),
            skipped: 0,
            missing_ports: 0,
            layer: None,
            choices: HashMap::new(),
        };
        preview.refresh(document);
        preview
    }

    /// Works the changes out again, after the source was edited or the document
    /// moved on. What the person turned on or off stays that way.
    pub fn refresh(&mut self, document: &Document) {
        for change in &self.changes {
            if change.on == (change.group != Group::Conflict) {
                self.choices.remove(&change.id);
            } else {
                self.choices.insert(change.id.clone(), change.on);
            }
        }
        let mut plan = match &self.source {
            Source::Table(table) => table.plan(document),
            Source::Graph(graph) => graph.plan(),
            Source::Drawing(drawing) => drawing.plan(document),
            Source::Output(output) => output.plan(document),
        };
        // A drawing that is read has places of its own.
        if !matches!(self.source, Source::Drawing(_)) {
            widen(&mut plan.changes);
        }
        place(&mut plan.changes, document);
        for change in &mut plan.changes {
            if let Some(&on) = self.choices.get(&change.id) {
                change.on = on;
            }
        }
        report_misfits(&mut plan, document);
        self.changes = plan.changes;
        self.notes = plan.notes.into_lines();
        self.skipped = plan.skipped;
        self.missing_ports = plan.missing_ports;
    }

    /// The changes that would be applied: turned on, with all they need.
    pub fn chosen(&self) -> impl Iterator<Item = &Change> {
        let on: HashSet<&str> = self.changes.iter().filter(|c| c.on).map(|c| c.id.as_str()).collect();
        self.changes.iter().filter(move |c| c.on && c.needs.iter().all(|n| on.contains(n.as_str())))
    }

    pub fn totals(&self) -> Totals {
        let mut totals = Totals::default();
        for change in self.chosen() {
            let mut adds = false;
            for edit in &change.edits {
                let counter = match edit {
                    Edit::AddDevice(_) => &mut totals.devices,
                    Edit::AddLink(_) => &mut totals.links,
                    Edit::AddVlan(_) => &mut totals.vlans,
                    Edit::AddSubnet(_) => &mut totals.subnets,
                    Edit::AddCable(_) => &mut totals.cables,
                    Edit::AddObject(_) => &mut totals.objects,
                    _ => continue,
                };
                *counter += 1;
                adds = true;
            }
            totals.updates += usize::from(!adds);
        }
        totals
    }

    /// Makes the chosen changes. Run it inside one
    /// [`Editor::edit`](nexmap_model::Editor::edit) for one undo step. Anything
    /// that refers to an object that has gone since is left out.
    pub fn apply(&self, document: &mut Document) -> Applied {
        let mut applied = Applied::default();
        let chosen: Vec<&Change> = self.chosen().collect();
        if chosen.is_empty() {
            return applied;
        }
        let layer = self.target_layer(document);
        let mut made = vec![false; chosen.len()];
        let mut plugged = None;
        // Links last, once the devices at both ends are there.
        for links in [false, true] {
            for (change, made) in chosen.iter().zip(&mut made) {
                for edit in &change.edits {
                    if let Edit::AddCable(cable) = edit
                        && links
                    {
                        let plugged = plugged.get_or_insert_with(|| Plugged::new(document));
                        *made |= add_cable(document, cable, plugged, &mut applied);
                    } else if links == matches!(edit, Edit::AddLink(_) | Edit::SetLink { .. }) {
                        *made |= apply_edit(document, edit, &layer, &mut applied);
                    }
                }
            }
        }
        applied.changes = made.iter().filter(|m| **m).count();
        applied
    }

    fn target_layer(&self, document: &mut Document) -> Id {
        if let Some(layer) = self.layer.as_ref().filter(|id| document.layers.contains(id.as_str())) {
            return layer.clone();
        }
        if let Some(first) = document.layers.iter().find(|l| !l.locked && l.visible).or(document.layers.at(0))
        {
            return first.id.clone();
        }
        let layer = Layer::new("Default", 0.);
        let id = layer.id.clone();
        document.layers.insert(layer);
        id
    }
}

impl LinkValues {
    fn set(&self, link: &mut Link) {
        if let Some((port, name)) = self.source.clone() {
            link.source_iface_id = Some(port);
            link.source_interface = Some(name);
        }
        if let Some((port, name)) = self.target.clone() {
            link.target_iface_id = Some(port);
            link.target_interface = Some(name);
        }
        if self.trunk {
            link.mode = Some(LinkMode::Trunk);
        }
        if self.confirmed {
            link.inferred = None;
        }
    }
}

/// Says which links join ports no cable fits. They come in as they are: what was read says
/// so, and the checks show them afterwards.
fn report_misfits(plan: &mut Plan, document: &Document) {
    let edits = || plan.changes.iter().flat_map(|change| &change.edits);
    let new: HashMap<&str, &Device> = edits()
        .filter_map(|edit| match edit {
            Edit::AddDevice(device) => Some((device.id.as_str(), &**device)),
            _ => None,
        })
        .collect();
    let find = |id: &Id| new.get(id.as_str()).copied().or_else(|| document.devices.get(id.as_str()));
    let (mut first, mut count) = (None, 0);
    for edit in edits() {
        let link = match edit {
            Edit::AddLink(link) => (**link).clone(),
            Edit::SetLink { id, values } => {
                let Some(mut link) = document.links.get(id.as_str()).cloned() else { continue };
                values.set(&mut link);
                link
            }
            _ => continue,
        };
        if let Err(misfit) = check_link_among(find, &link) {
            count += 1;
            first.get_or_insert(misfit);
        }
    }
    if let Some(misfit) = first {
        let links = if count == 1 {
            "1 link joins ports that do not fit. It is brought in as it is".to_owned()
        } else {
            format!("{} links join ports that do not fit. They are brought in as they are", thousands(count))
        };
        plan.notes.add(format!("{links}, and Checks shows how to put it right. {misfit}"));
    }
}

fn add_cable(
    document: &mut Document,
    cable: &RackCable,
    plugged: &mut Plugged,
    applied: &mut Applied,
) -> bool {
    let (a, b) = (&cable.a_end, &cable.b_end);
    let there = |end: &PortRef| {
        let device = document.devices.get(end.device_id.as_str());
        device.is_some_and(|d| d.interface(end.iface_id.as_str()).is_some())
    };
    if !there(a) || !there(b) || !plugged.has_room(document, a, b) || !plugged.has_room(document, b, a) {
        return false;
    }
    let mut cable = cable.clone();
    if cable.color.is_empty() {
        applied.plain_cables.push(cable.id.clone());
        cable.color = USUAL_CABLE.to_owned();
    }
    plugged.add(document, &cable);
    document.rack_cables.insert(cable);
    true
}

fn apply_edit(document: &mut Document, edit: &Edit, layer: &Id, applied: &mut Applied) -> bool {
    match edit {
        Edit::AddDevice(device) => {
            if document.devices.contains(device.id.as_str()) {
                return false;
            }
            applied.devices.push(device.id.clone());
            document.devices.insert(Device { layer_id: layer.clone(), ..(**device).clone() });
            true
        }
        Edit::SetDevice { id, value } => document
            .devices
            .update(id.as_str(), |device| match value.clone() {
                DeviceValue::Name(name) => device.name = name,
                DeviceValue::Type(kind) => {
                    device.set_type(kind);
                    fit_look(device, "");
                }
                DeviceValue::Vendor(vendor) => device.vendor = Some(vendor),
                DeviceValue::Model(model) => device.model = Some(model),
                DeviceValue::Serial(serial) => device.serial = Some(serial),
                DeviceValue::ManagementIp(ip) => device.management_ip = Some(ip),
            })
            .is_some(),
        Edit::AddPort { device, port } => document
            .devices
            .update(device.as_str(), |device| {
                // A link may bring a bare copy of a port that a fuller change adds too.
                match device.interfaces.iter_mut().find(|p| p.id == port.id) {
                    Some(have) => PortValues::of(have).or(PortValues::of(port)).replace(have),
                    None => device.interfaces.push((**port).clone()),
                }
            })
            .is_some(),
        Edit::SetPort { device, port, values } => document
            .devices
            .update(device.as_str(), |device| {
                let port = device.interfaces.iter_mut().find(|p| p.id == *port);
                port.map(|port| values.clone().replace(port)).is_some()
            })
            .unwrap_or(false),
        Edit::AddLink(link) => {
            let ends = [&link.source_id, &link.target_id];
            if document.links.contains(link.id.as_str())
                || !ends.iter().all(|id| document.devices.contains(id.as_str()))
            {
                return false;
            }
            applied.links += 1;
            document.links.insert(Link { layer_id: layer.clone(), ..(**link).clone() });
            true
        }
        Edit::SetLink { id, values } => document.links.update(id.as_str(), |link| values.set(link)).is_some(),
        Edit::AddVlan(vlan) => {
            applied.vlans += 1;
            document.vlans.insert(vlan.clone()).is_none()
        }
        Edit::RenameVlan { id, name } => {
            document.vlans.update(id.as_str(), |vlan| vlan.name.clone_from(name)).is_some()
        }
        Edit::AddSubnet(subnet) => {
            applied.subnets += 1;
            document.subnets.insert(subnet.clone()).is_none()
        }
        // Those go in once every port is there.
        Edit::AddCable(_) => false,
        Edit::AddObject(object) => {
            applied.objects += 1;
            document.objects.insert(CanvasObject { layer_id: layer.clone(), ..(**object).clone() }).is_none()
        }
    }
}

impl PortValues {
    fn of(port: &Interface) -> Self {
        Self {
            vlan: port.vlan,
            speed: port.speed.clone(),
            ip: port.ip.clone(),
            notes: port.notes.clone(),
            kind: port.kind.clone(),
            module: port.module.clone(),
            side: port.side.clone(),
        }
    }

    /// These values, with blanks filled from `other`.
    pub(crate) fn or(self, other: Self) -> Self {
        Self {
            vlan: self.vlan.or(other.vlan),
            speed: self.speed.or(other.speed),
            ip: self.ip.or(other.ip),
            notes: self.notes.or(other.notes),
            kind: self.kind.or(other.kind),
            module: self.module.or(other.module),
            side: self.side.or(other.side),
        }
    }

    /// Overwrites the port with every value given.
    pub(crate) fn replace(self, port: &mut Interface) {
        port.vlan = self.vlan.or(port.vlan);
        port.speed = self.speed.or_else(|| port.speed.take());
        port.ip = self.ip.or_else(|| port.ip.take());
        port.notes = self.notes.or_else(|| port.notes.take());
        port.kind = self.kind.or_else(|| port.kind.take());
        port.module = self.module.or_else(|| port.module.take());
        port.side = self.side.or_else(|| port.side.take());
    }
}

/// What a patch cable looks like that says nothing of its colour.
const USUAL_CABLE: &str = "#2563eb";
const COLUMNS: usize = 8;
const STEP: f64 = 130.;
/// The corner plans are drawn from before they are moved clear of the design.
pub(crate) const ORIGIN: f64 = 80.;
const GAP: f64 = 90.;

/// The place of the `index`th new device in a simple grid.
pub(crate) fn grid(index: usize) -> (f64, f64) {
    grid_in_row(0, index)
}

/// The same, starting at a given row.
pub(crate) fn grid_in_row(row: usize, index: usize) -> (f64, f64) {
    (ORIGIN + (index % COLUMNS) as f64 * STEP, ORIGIN + (row + index / COLUMNS) as f64 * STEP)
}

/// How many grid rows `count` devices take.
pub(crate) fn grid_rows(count: usize) -> usize {
    count.div_ceil(COLUMNS)
}

/// The first index of the next empty grid row.
pub(crate) fn next_grid_row(index: usize) -> usize {
    index.next_multiple_of(COLUMNS)
}

/// A device that is yet to be given a layer, which happens when it is applied.
pub(crate) fn new_device(kind: DeviceType, name: String) -> Device {
    Device { name, ..Device::new(kind, ORIGIN, ORIGIN, Id::from("")) }
}

/// Lays out many new devices about as wide as high. The simple grid has a few in a row, and
/// with thousands it would be a ribbon that nobody can read.
fn widen(changes: &mut [Change]) {
    let added = changes.iter_mut().flat_map(|c| &mut c.edits).filter_map(|edit| match edit {
        Edit::AddDevice(device) => Some(&mut **device),
        _ => None,
    });
    let slot = |d: &Device| {
        let step = |v: f64| ((v - ORIGIN) / STEP).round().max(0.) as usize;
        step(d.y) * COLUMNS + step(d.x)
    };
    let mut added: Vec<(usize, &mut Device)> = added.map(|d| (slot(d), d)).collect();
    if added.len() <= COLUMNS * COLUMNS {
        return;
    }
    let columns = added.len().isqrt() + 1;
    added.sort_by_key(|(slot, _)| *slot);
    let (mut before, mut place) = (None, 0);
    for (slot, device) in added {
        // A group that began on a row of its own still does.
        if before.is_some_and(|before| slot > before + 1) {
            place = usize::next_multiple_of(place, columns);
        }
        device.x = ORIGIN + (place % columns) as f64 * STEP;
        device.y = ORIGIN + (place / columns) as f64 * STEP;
        (before, place) = (Some(slot), place + 1);
    }
}

/// Moves what is being added below what is already there. Gear that is only in a rack waits
/// far off the drawing, and a note on a rack has no place on it at all.
fn place(changes: &mut [Change], document: &Document) {
    let devices = document.devices.iter().filter(|d| !d.is_parked()).map(Device::bounds);
    let objects = document.objects.iter().filter(|o| o.is_on_diagram()).map(|o| o.bounds());
    let boxes = devices.chain(objects);
    let (left, bottom) = boxes
        .filter(|b| (b.x + b.y + b.width + b.height).is_finite())
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(x, y), b| (x.min(b.x), y.max(b.y + b.height)));
    if !left.is_finite() {
        return;
    }
    let move_by = |value: &mut f64, by: f64| *value = (*value + by).round().clamp(-MAX_COORD, MAX_COORD);
    let (dx, dy) = (left - ORIGIN, bottom + GAP - ORIGIN);
    for edit in changes.iter_mut().flat_map(|c| &mut c.edits) {
        let (x, y) = match edit {
            Edit::AddDevice(device) => (&mut device.x, &mut device.y),
            Edit::AddObject(object) => (&mut object.x, &mut object.y),
            _ => continue,
        };
        move_by(x, dx);
        move_by(y, dy);
    }
}
