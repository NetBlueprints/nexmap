//! What an import would do, held as a value the person can edit and then apply.

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
};

use nexmap_engine::fit::Plugged;
use nexmap_engine::fit::check_link_among;
use nexmap_engine::port_order;
use nexmap_model::{
    CanvasObject, Care, Device, DeviceType, Document, Face, Found, Id, Interface, Layer, Lifecycle, Link,
    LinkMode, MAX_COORD, Need, Person, PortRef, RackCable, Service, ServicePort, StartOrder, Subnet, Target,
    Vlan, clear, hidden, is_secret_name, secrets, secrets_in, without,
};
use nexmap_rack::cabling::{Anew, measure_anew};
use serde::{Deserialize, Serialize};

use crate::{
    Format,
    csv::{Table, TableKind},
    graph::Graph,
    kinds::fit_look,
    merge::Output,
    services::{self, Question},
    text::{Notes, thousands, tidy},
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
    Place(Id),
}

/// A new value for one field of a service.
#[derive(Clone, Debug, PartialEq)]
pub enum ServiceValue {
    Kind(String),
    RunsOn(Vec<Target>),
    /// What the table says it runs on, while nobody has said what that is.
    RunsOnNamed(String),
    /// Beside those it has, and in the place of names that have an answer now.
    AddNeeds {
        needs: Vec<Need>,
        settled: Vec<Id>,
    },
    /// In the place of those that somebody has filled.
    Needs(Vec<Need>),
    Keepers(Vec<Id>),
    Address(String),
    PublicName(String),
    Ports(Vec<ServicePort>),
    Status(Lifecycle),
    StartOrder(StartOrder),
    Priority(String),
    /// Its priority, and the step that this stands for.
    PriorityAndOrder(String, StartOrder),
    Notes(String),
}

/// New values for a port. Blank fields are left as they are.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PortValues {
    pub vlan: Option<u16>,
    /// The VLANs that go through it with their tags.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tagged: Option<Vec<u16>>,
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
    /// The ports on the front by the numbers in their names.
    OrderPorts {
        device: Id,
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
    AddService(Box<Service>),
    SetService {
        id: Id,
        value: ServiceValue,
    },
    AddPerson(Box<Person>),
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
    /// What to look at before it is added, such as a name that is there already.
    pub about: Option<String>,
    /// What the table asks for that is no number of devices, and what comes of it.
    pub amount: Option<String>,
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
            about: None,
            amount: None,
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

    /// Whether it brings something new, and does not only change what is there.
    fn adds(&self) -> bool {
        use Edit::*;
        let new = |edit: &Edit| {
            matches!(
                edit,
                AddDevice(_)
                    | AddLink(_)
                    | AddVlan(_)
                    | AddSubnet(_)
                    | AddCable(_)
                    | AddObject(_)
                    | AddService(_)
                    | AddPerson(_)
            )
        };
        self.edits.iter().any(new)
    }
}

/// A device in a few words: type, model, serial number, address, ports.
pub(crate) fn describe_device(device: &Device) -> String {
    let (_, ports) = device.count_ports(|_| false);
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

/// Something that looks like a password, and does not come in unless somebody says so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Withheld {
    /// The same after a refresh, so a choice survives.
    pub id: String,
    /// "Row 12, notes: password: …". Never the password.
    pub words: String,
    pub keep: bool,
}

/// The outcome of reading a source against a document.
#[derive(Debug, Default)]
pub(crate) struct Plan {
    pub changes: Vec<Change>,
    /// How many rows bring another number of devices than they ask for.
    pub amounts: usize,
    /// About what comes in, and the source as a whole.
    pub notes: Notes,
    /// What does not come in, and why.
    pub left_out: Notes,
    pub skipped: usize,
    /// Cables left out as a port they name is not in the design.
    pub missing_ports: usize,
    /// What only the person knows, about the names in a table of services.
    pub questions: Vec<Question>,
    /// Services of the table that are in the design just as it says.
    pub known: usize,
}

impl Plan {
    pub fn skip(&mut self, why: impl Into<String>) {
        self.skipped += 1;
        self.left_out.add(why);
    }
}

/// Everything an import would add or change, before anything happens.
#[derive(Clone, Debug)]
pub struct Preview {
    pub format: Format,
    /// What was read. After editing it, call [`refresh`](Self::refresh).
    pub source: Source,
    pub changes: Vec<Change>,
    /// What was left out and why, in the order of the source.
    pub left_out: Vec<String>,
    /// What is worth knowing about the rest, such as a row that is added with a remark.
    pub notes: Vec<String>,
    /// How many rows bring another number of devices than they ask for. What is said of those is
    /// to be seen before anything is brought in.
    pub amounts: usize,
    /// Rows, hosts or entries that were not used.
    pub skipped: usize,
    /// Cables of a list that are left out as a port they name is not in the design. See
    /// [`Table::make_ports`].
    pub missing_ports: usize,
    /// What only the person knows, those without an answer first. See
    /// [`Choices::answer`](crate::Choices::answer).
    pub questions: Vec<Question>,
    /// What looks like a password in it.
    pub withheld: Vec<Withheld>,
    /// Changes that are nothing but a password.
    rows_left_out: HashSet<String>,
    /// Changes with something in them that looks like a password. No other is searched again.
    suspects: HashSet<String>,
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
    /// The new services, to bring into view.
    pub services: Vec<Id>,
    /// Changes that were made, additions included.
    pub changes: usize,
    /// Those of them that only changed what was there.
    pub updates: usize,
    /// What became of the lengths of cables whose ports came into another order.
    pub lengths: Anew,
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
    pub services: usize,
    pub people: usize,
    /// Edits to things already in the design.
    pub updates: usize,
}

impl Preview {
    pub(crate) fn new(format: Format, source: Source, document: &Document) -> Self {
        let mut preview = Self {
            format,
            source,
            changes: Vec::new(),
            left_out: Vec::new(),
            notes: Vec::new(),
            amounts: 0,
            skipped: 0,
            missing_ports: 0,
            questions: Vec::new(),
            withheld: Vec::new(),
            rows_left_out: HashSet::new(),
            suspects: HashSet::new(),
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
        if let Source::Table(table) = &mut self.source
            && table.kind() == TableKind::Services
        {
            services::recognise(table, document);
        }
        let mut plan = match &self.source {
            Source::Table(table) => table.plan(document),
            Source::Graph(graph) => graph.plan(document),
            Source::Drawing(drawing) => drawing.plan(document),
            Source::Output(output) => output.plan(document),
        };
        // A drawing that is read has places of its own.
        let has_places = match &self.source {
            Source::Drawing(_) => true,
            Source::Graph(graph) => graph.has_places(),
            _ => false,
        };
        if !has_places {
            widen(&mut plan.changes);
        }
        place(&mut plan.changes, document);
        for change in &mut plan.changes {
            if let Some(&on) = self.choices.get(&change.id) {
                change.on = on;
            }
        }
        report_misfits(&mut plan, document);
        self.withhold(&mut plan);
        self.changes = plan.changes;
        // They may repeat a word of the file.
        self.notes = plan.notes.into_lines();
        self.left_out = plan.left_out.into_lines();
        for note in self.notes.iter_mut().chain(&mut self.left_out) {
            *note = hidden(note);
        }
        // Whatever stands in a name, nothing that is shown has it. The thing itself comes in.
        for change in &mut self.changes {
            for words in [&mut change.section, &mut change.label, &mut change.to]
                .into_iter()
                .chain(&mut change.from)
                .chain(&mut change.source)
                .chain(&mut change.amount)
            {
                *words = hidden(words);
            }
        }
        (self.amounts, self.skipped) = (plan.amounts, plan.skipped);
        self.missing_ports = plan.missing_ports;
        self.questions = plan.questions;
        for question in &mut self.questions {
            question.name = hidden(&question.name);
            question.offers.iter_mut().for_each(|o| o.name = hidden(&o.name));
        }
    }

    /// Finds what looks like a password, and shows none of it.
    fn withhold(&mut self, plan: &mut Plan) {
        let kept: HashSet<String> = self.withheld.drain(..).filter(|w| w.keep).map(|w| w.id).collect();
        let kept_row = kept.clone();
        let mut add = |id: String, words: String| {
            let keep = kept.contains(&id);
            self.withheld.push(Withheld { id, words, keep });
        };
        if let Source::Table(table) = &self.source {
            for title in table.secret_columns() {
                add(COLUMNS_OF_SECRETS.to_owned(), format!("The column \"{}\"", hidden(&tidy(title, 60))));
            }
        }
        self.rows_left_out.clear();
        self.suspects.clear();
        for change in &mut plan.changes {
            // "Wi-Fi password" in one column and the password in another is all about that.
            if let Some(name) = change.edits.iter().find_map(keeps_one) {
                let id = format!("{}|row", change.id);
                let at = change.id.strip_prefix("row|").map_or_else(String::new, |n| format!("Row {n}, "));
                if !kept_row.contains(&id) {
                    self.rows_left_out.insert(change.id.clone());
                }
                let name = hidden(&name);
                add(id, format!("{at}{name}: …"));
                change.source = None;
                (change.label, change.to, change.from) = (name, "Looks like a password".into(), None);
                continue;
            }
            let clean = |text: &str| hidden(text);
            // Most have none, so this is only asked for one that has.
            let at = || match change.id.strip_prefix("row|") {
                Some(row) => format!("Row {row}"),
                None => {
                    Some(clean(&change.label)).filter(|t| !t.is_empty()).unwrap_or(change.section.clone())
                }
            };
            let place = |edit: &Edit| match edit {
                Edit::AddPort { port, .. } => clean(&port.name),
                // "Row 12" says more than a name in a list, and a name more than "New device".
                Edit::AddDevice(own) if !at().starts_with("Row ") && !clean(&own.name).is_empty() => {
                    clean(&own.name)
                }
                _ => at(),
            };
            for (n, edit) in change.edits.iter().enumerate() {
                let all = found_in(edit);
                if all.is_empty() {
                    continue;
                }
                self.suspects.insert(change.id.clone());
                let at = place(edit);
                for found in all {
                    let line = if found.is_long {
                        format!(", line {}", found.secret.line + 1)
                    } else {
                        String::new()
                    };
                    add(
                        format!("{}|{n}|{}", change.id, key_of(&found)),
                        format!("{at}, {}{line}: {}", found.field, found.secret.begins),
                    );
                }
            }
        }
    }

    /// Lets one of [`Self::withheld`] in after all, or leaves it out again. Call
    /// [`refresh`](Self::refresh) afterwards.
    pub fn keep(&mut self, id: &str, keep: bool) {
        for own in self.withheld.iter_mut().filter(|w| w.id == id) {
            own.keep = keep;
        }
        if id == COLUMNS_OF_SECRETS
            && let Source::Table(table) = &mut self.source
        {
            table.keep_secrets = keep;
        }
    }

    /// The changes that would be applied: turned on, with all they need.
    pub fn chosen(&self) -> impl Iterator<Item = &Change> {
        let on: HashSet<&str> = self.changes.iter().filter(|c| c.on).map(|c| c.id.as_str()).collect();
        let chosen = self.changes.iter().filter(|c| !self.rows_left_out.contains(&c.id));
        chosen.filter(move |c| c.on && c.needs.iter().all(|n| on.contains(n.as_str())))
    }

    pub fn totals(&self) -> Totals {
        let mut totals = Totals::default();
        for change in self.chosen() {
            for edit in &change.edits {
                let counter = match edit {
                    Edit::AddDevice(_) => &mut totals.devices,
                    Edit::AddLink(_) => &mut totals.links,
                    Edit::AddVlan(_) => &mut totals.vlans,
                    Edit::AddSubnet(_) => &mut totals.subnets,
                    Edit::AddCable(_) => &mut totals.cables,
                    Edit::AddObject(_) => &mut totals.objects,
                    Edit::AddService(_) => &mut totals.services,
                    Edit::AddPerson(_) => &mut totals.people,
                    _ => continue,
                };
                *counter += 1;
            }
            totals.updates += usize::from(!change.adds());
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
        // What looks like a password stays out, unless somebody has ticked it.
        let kept: HashSet<&str> = self.withheld.iter().filter(|w| w.keep).map(|w| w.id.as_str()).collect();
        let edits: Vec<Vec<Cow<Edit>>> = chosen
            .iter()
            .map(|change| {
                let clear = |(n, edit): (usize, &'_ Edit)| {
                    let keep = |found: &Found| {
                        kept.contains(format!("{}|{n}|{}", change.id, key_of(found)).as_str())
                    };
                    cleared(edit, keep)
                };
                let own = change.edits.iter().enumerate();
                // A row that is kept is kept as it is.
                let suspect = self.suspects.contains(&change.id)
                    && !kept.contains(format!("{}|row", change.id).as_str());
                own.map(|(n, edit)| match suspect.then(|| clear((n, edit))).flatten() {
                    Some(clean) => Cow::Owned(clean),
                    None => Cow::Borrowed(edit),
                })
                .collect()
            })
            .collect();
        let mut made = vec![false; chosen.len()];
        let there = document.clone();
        // How many ports each device had. What a paste adds goes in beside those it comes after.
        let mut had: HashMap<&Id, usize> = HashMap::new();
        let is_pasted = matches!(self.source, Source::Output(_));
        let mut plugged = None;
        // Links last, once the devices at both ends are there.
        for links in [false, true] {
            for (own, made) in edits.iter().zip(&mut made) {
                for edit in own {
                    let edit = &**edit;
                    if let Edit::AddPort { device, .. } = edit
                        && is_pasted
                        && let Some(own) = document.devices.get(device.as_str())
                    {
                        had.entry(device).or_insert(own.interfaces.len());
                    }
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
        let mut sorted = HashSet::new();
        for edit in edits.iter().flatten() {
            if let Edit::OrderPorts { device } = &**edit {
                had.insert(device, 0);
                sorted.insert(device.clone());
            }
        }
        let before = (!sorted.is_empty()).then(|| document.clone());
        for (device, settled) in had {
            document.devices.update(device.as_str(), |own| order_ports(own, settled));
        }
        self.drop_left_out(document, &there, &chosen);
        if let Some(before) = before {
            applied.lengths = measure_anew(&before, document, &sorted);
        }
        applied.changes = made.iter().filter(|m| **m).count();
        applied.updates = chosen.iter().zip(&made).filter(|(c, made)| **made && !c.adds()).count();
        applied
    }

    /// What comes in may run on, need or belong to something that somebody left out.
    /// What was there in its place stays.
    fn drop_left_out(&self, document: &mut Document, there: &Document, chosen: &[&Change]) {
        let added = |edit: &Edit| match edit {
            Edit::AddDevice(own) => Some(own.id.clone()),
            Edit::AddService(own) => Some(own.id.clone()),
            Edit::AddPerson(own) => Some(own.id.clone()),
            _ => None,
        };
        let came: HashSet<Id> = chosen.iter().flat_map(|c| &c.edits).filter_map(added).collect();
        let all = self.changes.iter().flat_map(|c| &c.edits).filter_map(added);
        let gone: HashSet<Id> = all.filter(|id| !came.contains(id)).collect();
        if gone.is_empty() {
            return;
        }
        let touched = chosen.iter().flat_map(|c| &c.edits).filter_map(|edit| match edit {
            Edit::AddService(own) => Some(&own.id),
            Edit::SetService { id, .. } => Some(id),
            _ => None,
        });
        let is_here = |t: &Target| t.id.as_ref().is_none_or(|id| !gone.contains(id));
        for id in touched {
            let there = there.services.get(id.as_str());
            document.services.update(id.as_str(), |own| {
                let had = (!own.runs_on.is_empty(), !own.keepers.is_empty(), !own.needs.is_empty());
                let old = there.map_or(&[][..], |own| &own.runs_on);
                put_back(&mut own.runs_on, old, is_here, |a, b| a.id == b.id);
                let old = there.map_or(&[][..], |own| &own.keepers);
                put_back(&mut own.keepers, old, |id| !gone.contains(id), |a, b| a == b);
                let is_need = |need: &Need| need.any_of.is_empty() || need.any_of.iter().any(is_here);
                let old = there.map_or(&[][..], |own| &own.needs);
                put_back(&mut own.needs, old, is_need, |a, b| a.any_of == b.any_of);
                for need in &mut own.needs {
                    need.any_of.retain(is_here);
                }
                // "Auth or DB" without DB is Auth, which may be there already.
                let mut seen: Vec<Vec<Target>> = Vec::new();
                own.needs.retain(|need| {
                    let is_new = need.any_of.is_empty() || !seen.contains(&need.any_of);
                    seen.push(need.any_of.clone());
                    is_new
                });
                let Some(there) = there else { return };
                if had.0 && own.runs_on.is_empty() {
                    own.runs_on.clone_from(&there.runs_on);
                    own.runs_on_named.clone_from(&there.runs_on_named);
                }
                if had.1 && own.keepers.is_empty() {
                    own.keepers.clone_from(&there.keepers);
                }
                if had.2 && own.needs.is_empty() {
                    own.needs.clone_from(&there.needs);
                }
            });
        }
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

/// Takes out what was declined. What stood in its place before stays there, unless it has another by now.
fn put_back<T: Clone>(
    own: &mut Vec<T>,
    there: &[T],
    is_here: impl Fn(&T) -> bool,
    is_same: impl Fn(&T, &T) -> bool,
) {
    let old = |at: usize| there.get(at).filter(|old| !own.iter().any(|new| is_same(new, old)));
    let next = own
        .iter()
        .enumerate()
        .filter_map(|(at, new)| Some(new).filter(|new| is_here(new)).or_else(|| old(at)));
    *own = next.cloned().collect();
}

/// The name of something new that is a password by its name, with that in another field.
fn keeps_one(edit: &Edit) -> Option<String> {
    let own = match edit {
        Edit::AddDevice(own) => own,
        Edit::AddService(own) => {
            let name = tidy(&own.name, 60);
            let more = [&own.notes, &own.address, &own.public_name].into_iter().flatten();
            let row: Vec<String> =
                std::iter::once(name.clone()).chain(more.map(|t| t.replace(['\t', '\n'], " "))).collect();
            let is_one = is_secret_name(&name)
                && secrets(&own.name, Care::Strict).is_empty()
                && !secrets(&row.join("\t"), Care::Strict).is_empty();
            return is_one.then_some(name);
        }
        _ => return None,
    };
    let name = tidy(&own.name, 60);
    if !is_secret_name(&name) {
        return None;
    }
    let fields = [
        &own.notes,
        &own.model,
        &own.vendor,
        &own.role,
        &own.location,
        &own.serial,
        &own.asset_tag,
        &own.owner,
        &own.management_ip,
    ];
    // Together they are the row as somebody wrote it.
    let row = fields.into_iter().flatten().map(|t| t.replace(['\t', '\n'], " "));
    let row: Vec<String> = std::iter::once(name.clone()).chain(row).collect();
    // One with the password in the name itself is a thing all the same, and only loses that.
    let is_one =
        secrets(&own.name, Care::Strict).is_empty() && !secrets(&row.join("\t"), Care::Strict).is_empty();
    is_one.then_some(name)
}

const COLUMNS_OF_SECRETS: &str = "columns";

fn key_of(found: &Found) -> String {
    format!("{}|{}|{}", found.field, found.secret.line, found.secret.cuts.first().map_or(0, |c| c.start))
}

/// What looks like a password in what an edit would bring in.
fn found_in(edit: &Edit) -> Vec<Found> {
    let care = Care::Strict;
    let text = |field: &str, text: &str| -> Vec<Found> {
        let found = secrets(text, care).into_iter();
        found.map(|secret| Found { field: field.into(), is_long: false, is_note: false, secret }).collect()
    };
    match edit {
        Edit::AddDevice(own) => secrets_in(&**own, care),
        Edit::SetDevice { value, .. } => match value {
            DeviceValue::Name(t) => text("name", t),
            DeviceValue::Vendor(t) => text("vendor", t),
            DeviceValue::Model(t) => text("model", t),
            DeviceValue::Serial(t) => text("serial", t),
            DeviceValue::ManagementIp(t) => text("address", t),
            DeviceValue::Type(_) | DeviceValue::Place(_) => Vec::new(),
        },
        Edit::AddPort { port, .. } => secrets_in(&**port, care),
        Edit::SetPort { values, .. } => secrets_in(values, care),
        Edit::OrderPorts { .. } => Vec::new(),
        Edit::AddLink(own) => secrets_in(&**own, care),
        Edit::AddVlan(own) => secrets_in(own, care),
        Edit::RenameVlan { name, .. } => text("name", name),
        Edit::AddSubnet(own) => secrets_in(own, care),
        Edit::AddCable(own) => secrets_in(&**own, care),
        Edit::AddObject(own) => secrets_in(&**own, care),
        Edit::AddService(own) => secrets_in(&**own, care),
        Edit::AddPerson(own) => secrets_in(&**own, care),
        Edit::SetService { value, .. } => match value {
            ServiceValue::Address(t) => text("address", t),
            ServiceValue::PublicName(t) => text("name", t),
            ServiceValue::Notes(t) => text("notes", t),
            ServiceValue::RunsOnNamed(t) => text("runsOnNamed", t),
            ServiceValue::Priority(t) | ServiceValue::PriorityAndOrder(t, _) => text("priority", t),
            ServiceValue::AddNeeds { needs: all, .. } | ServiceValue::Needs(all) => secrets_in(all, care),
            _ => Vec::new(),
        },
        Edit::SetLink { .. } => Vec::new(),
    }
}

/// The edit without them, or `None` when it is fine as it is.
fn cleared(edit: &Edit, keep: impl Fn(&Found) -> bool) -> Option<Edit> {
    let care = Care::Strict;
    let text = |field: &str, text: &String| -> Option<String> {
        let mut found = secrets(text, care);
        found.retain(|own| {
            !keep(&Found { field: field.into(), is_long: false, is_note: false, secret: own.clone() })
        });
        (!found.is_empty()).then(|| without(text, &found))
    };
    Some(match edit {
        Edit::AddDevice(own) => Edit::AddDevice(Box::new(clear(&**own, care, keep)?)),
        Edit::SetDevice { id, value } => {
            let value = match value {
                DeviceValue::Name(t) => DeviceValue::Name(text("name", t)?),
                DeviceValue::Vendor(t) => DeviceValue::Vendor(text("vendor", t)?),
                DeviceValue::Model(t) => DeviceValue::Model(text("model", t)?),
                DeviceValue::Serial(t) => DeviceValue::Serial(text("serial", t)?),
                DeviceValue::ManagementIp(t) => DeviceValue::ManagementIp(text("address", t)?),
                DeviceValue::Type(_) | DeviceValue::Place(_) => return None,
            };
            Edit::SetDevice { id: id.clone(), value }
        }
        Edit::AddPort { device, port } => {
            Edit::AddPort { device: device.clone(), port: Box::new(clear(&**port, care, keep)?) }
        }
        Edit::OrderPorts { .. } => return None,
        Edit::SetPort { device, port, values } => {
            Edit::SetPort { device: device.clone(), port: port.clone(), values: clear(values, care, keep)? }
        }
        Edit::AddLink(own) => Edit::AddLink(Box::new(clear(&**own, care, keep)?)),
        Edit::AddVlan(own) => Edit::AddVlan(clear(own, care, keep)?),
        Edit::RenameVlan { id, name } => Edit::RenameVlan { id: id.clone(), name: text("name", name)? },
        Edit::AddSubnet(own) => Edit::AddSubnet(clear(own, care, keep)?),
        Edit::AddCable(own) => Edit::AddCable(Box::new(clear(&**own, care, keep)?)),
        Edit::AddObject(own) => Edit::AddObject(Box::new(clear(&**own, care, keep)?)),
        Edit::AddService(own) => Edit::AddService(Box::new(clear(&**own, care, keep)?)),
        Edit::AddPerson(own) => Edit::AddPerson(Box::new(clear(&**own, care, keep)?)),
        Edit::SetService { id, value } => {
            let value = match value {
                ServiceValue::Address(t) => ServiceValue::Address(text("address", t)?),
                ServiceValue::PublicName(t) => ServiceValue::PublicName(text("name", t)?),
                ServiceValue::Notes(t) => ServiceValue::Notes(text("notes", t)?),
                ServiceValue::RunsOnNamed(t) => ServiceValue::RunsOnNamed(text("runsOnNamed", t)?),
                ServiceValue::Priority(t) => ServiceValue::Priority(text("priority", t)?),
                ServiceValue::PriorityAndOrder(t, order) => {
                    ServiceValue::PriorityAndOrder(text("priority", t)?, order.clone())
                }
                ServiceValue::AddNeeds { needs, settled } => {
                    ServiceValue::AddNeeds { needs: clear(needs, care, keep)?, settled: settled.clone() }
                }
                ServiceValue::Needs(all) => ServiceValue::Needs(clear(all, care, keep)?),
                _ => return None,
            };
            Edit::SetService { id: id.clone(), value }
        }
        Edit::SetLink { .. } => return None,
    })
}

impl ServiceValue {
    fn set(self, own: &mut Service) {
        // What somebody's table says is no guess of ours any more.
        let mut said = |field: &str| own.suggested.retain(|f| f != field);
        match self {
            Self::Kind(kind) => {
                said("kind");
                own.kind = Some(kind);
            }
            Self::RunsOn(all) => (own.runs_on, own.runs_on_named) = (all, None),
            Self::RunsOnNamed(name) => own.runs_on_named = Some(name),
            Self::AddNeeds { needs, settled } => {
                own.needs.retain(|n| !settled.contains(&n.id));
                own.needs.extend(needs);
            }
            Self::Needs(all) => {
                let is_open = |n: &Need| n.any_of.is_empty() && n.named.is_none();
                own.needs.retain(|n| is_open(n) || n.suggested == Some(true));
                own.needs.extend(all);
            }
            Self::Keepers(all) => own.keepers = all,
            Self::Address(text) => own.address = Some(text),
            Self::PublicName(text) => own.public_name = Some(text),
            Self::Ports(all) => own.ports = all,
            Self::Status(status) => own.status = Some(status),
            Self::StartOrder(order) => own.start_order = Some(order),
            Self::PriorityAndOrder(text, order) => {
                (own.priority, own.start_order) = (Some(text), Some(order));
            }
            Self::Priority(text) => own.priority = Some(text),
            Self::Notes(text) => own.notes = Some(text),
        }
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

/// Puts the ports on the front in order, and leaves the first `settled` as they are among each other.
/// Those at the back come after them, as they were.
fn order_ports(device: &mut Device, settled: usize) {
    let all = std::mem::take(&mut device.interfaces);
    let is_front = |p: &Interface| p.side != Some(Face::Rear);
    let settled = all.iter().take(settled).filter(|p| is_front(p)).count();
    let (front, back): (Vec<Interface>, Vec<Interface>) = all.into_iter().partition(is_front);
    let names: Vec<&str> = front.iter().map(|p| p.name.as_str()).collect();
    let order = port_order::in_order(&names, settled);
    device.interfaces = order.into_iter().map(|i| front[i].clone()).chain(back).collect();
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
                DeviceValue::Place(id) => device.location_id = Some(id),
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
        // Once all of them are there.
        Edit::OrderPorts { device } => document.devices.contains(device.as_str()),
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
        Edit::AddService(own) => {
            applied.services.push(own.id.clone());
            document.services.insert((**own).clone()).is_none()
        }
        Edit::AddPerson(own) => document.people.insert((**own).clone()).is_none(),
        Edit::SetService { id, value } => {
            document.services.update(id.as_str(), |own| value.clone().set(own)).is_some()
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
            tagged: (!port.tagged_vlans.is_empty()).then(|| port.tagged_vlans.clone()),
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
            tagged: self.tagged.or(other.tagged),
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
        port.tagged_vlans = self.tagged.unwrap_or_else(|| std::mem::take(&mut port.tagged_vlans));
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

/// The first index of the grid that is clear below `bottom`.
pub(crate) fn grid_from(bottom: f64) -> usize {
    ((bottom + GAP - ORIGIN) / STEP).ceil().max(0.) as usize * COLUMNS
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
