//! Tables: comma, semicolon or tab separated text, and what its columns mean.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    sync::Arc,
};

use nexmap_engine::{
    LengthUnit,
    fit::{self, cable, said},
    iface,
    ip::Cidr,
};
use nexmap_model::{
    Care, Device, DeviceType, Document, Face, Id, Interface, Lifecycle, Link, LinkMode, PortRef,
    RackAccessory, RackCable, Subnet, Vlan, is_secret_name, read_cell, secrets,
};

use nexmap_plan::places::{Located, Names};
use nexmap_rack::parts_list::gear_named;

use crate::{
    ImportError,
    kinds::named_kind,
    limits,
    merge::{
        devices::{describe_values, port_changes},
        host_of,
    },
    names::{NameIndex, NameMatch, describe_ambiguous},
    preview::{Change, DeviceValue, Edit, Group, Plan, PortValues, grid, new_device},
    services,
    text::{count, long, same_text, short, thousands, tidy},
};

/// What the rows of a table describe.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TableKind {
    Devices,
    Links,
    Ports,
    Cables,
    Subnets,
    Vlans,
    Services,
}

/// Something NexMap can store from a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    Name,
    Type,
    Vendor,
    Model,
    Role,
    Location,
    Place,
    ManagementIp,
    Notes,
    Look,
    Status,
    Serial,
    AssetTag,
    Owner,
    Warranty,
    Source,
    SourcePort,
    Target,
    TargetPort,
    LinkType,
    Bandwidth,
    Vlan,
    NativeVlan,
    Mode,
    Lacp,
    CircuitId,
    Cidr,
    Gateway,
    Zone,
    Device,
    Port,
    Connector,
    Module,
    Speed,
    Address,
    Side,
    CableKind,
    Colour,
    Length,
    LengthUnit,
    Label,
    Quantity,
    RunsOn,
    MovesTo,
    Needs,
    Better,
    Priority,
    StartOrder,
    ServicePorts,
}

impl Field {
    /// The name to show beside the column chooser.
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Type => "Type",
            Self::Vendor => "Vendor",
            Self::Model => "Model",
            Self::Role => "Role",
            Self::Location => "Location",
            Self::Place => "Place",
            Self::ManagementIp => "Management IP",
            Self::Notes => "Notes",
            Self::Look => "Look",
            Self::Status => "Status",
            Self::Serial => "Serial number",
            Self::AssetTag => "Asset tag",
            Self::Owner => "Owner",
            Self::Warranty => "Warranty ends",
            Self::Source => "From device",
            Self::SourcePort => "From port",
            Self::Target => "To device",
            Self::TargetPort => "To port",
            Self::LinkType => "Link type",
            Self::Bandwidth => "Bandwidth",
            Self::Vlan => "VLAN",
            Self::NativeVlan => "Native VLAN",
            Self::Mode => "Mode",
            Self::Lacp => "Port-channel",
            Self::CircuitId => "Circuit ID",
            Self::Cidr => "Range",
            Self::Gateway => "Gateway",
            Self::Zone => "Zone",
            Self::Device => "Device",
            Self::Port => "Port",
            Self::Connector => "Connector",
            Self::Module => "Module",
            Self::Speed => "Speed",
            Self::Address => "Address",
            Self::Side => "Side",
            Self::CableKind => "Kind",
            Self::Colour => "Colour",
            Self::Length => "Length",
            Self::LengthUnit => "Unit of length",
            Self::Label => "Label",
            Self::Quantity => "Quantity",
            Self::RunsOn => "Runs on",
            Self::MovesTo => "Can move to",
            Self::Needs => "Needs",
            Self::Better => "Better with",
            Self::Priority => "Priority",
            Self::StartOrder => "Start again",
            Self::ServicePorts => "Ports",
        }
    }
}

pub(crate) type Headings = &'static [(Field, &'static [&'static str])];

/// Rows of a list of parts that ask for more are more likely a slip than so much gear.
const MOST_OF_ONE: usize = 100;
/// What a list of parts calls its gear, where no column holds a name. The last ones are notes
/// in any table that does not count things.
const ITEMS: [&str; 7] = ["item", "items", "item_name", "product", "article", "description", "details"];

/// The headings each field goes by. A heading is used once, by the first field
/// that wants it, so the order matters. They are the words people use, and those of the lists
/// that NetBox, Snipe-IT, GLPI, Lansweeper and PRTG export.
const DEVICES: Headings = &[
    (
        Field::Name,
        &[
            "name",
            "device",
            "hostname",
            "host",
            "device_name",
            "asset_name",
            "assetname",
            "host_name",
            "computer_name",
            "computername",
        ],
    ),
    (Field::Quantity, &["qty", "quantity", "count", "amount", "pcs", "pieces"]),
    (Field::Type, &["type", "device_type", "device_role", "role", "kind", "asset_type", "assettype"]),
    (Field::Vendor, &["vendor", "manufacturer", "make", "brand"]),
    (
        Field::Model,
        &[
            "model",
            "model_number",
            "model_no",
            "model_name",
            "asset_model",
            "device_type",
            "make_model",
            "make_and_model",
            "vendor_model",
            "manufacturer_model",
            "brand_model",
        ],
    ),
    (Field::Role, &["role", "device_role", "function"]),
    (Field::Location, &["location", "site", "building", "floor", "room", "rack"]),
    // As NexMap writes it: the path of a place of the project.
    (Field::Place, &["place"]),
    (
        Field::ManagementIp,
        &[
            "management_ip",
            "mgmt_ip",
            "management_address",
            "mgmt_address",
            "management_ip_address",
            "mgmt_ip_address",
            "ip",
            "ip_address",
            "ipaddress",
            "primary_ip",
            "primary_ip4",
            "ipv4",
            "ipv4_address",
            "ip_adresse",
            "adresse_ip",
            "ip_adres",
            "dirección_ip",
            "indirizzo_ip",
            "address",
            "host",
        ],
    ),
    (Field::Notes, &["notes", "note", "description", "comment", "comments", "remark", "remarks"]),
    (Field::Look, &["look", "form", "form_factor", "variant"]),
    (Field::Status, &["status", "state", "lifecycle"]),
    (
        Field::Serial,
        &["serial", "serial_number", "serialnumber", "serial_no", "serial_nr", "s_n", "service_tag"],
    ),
    (
        Field::AssetTag,
        &["asset_tag", "asset", "asset_number", "asset_no", "inventory_number", "inventory_no"],
    ),
    (Field::Owner, &["owner", "owned_by", "used_by", "user", "assigned_to", "checked_out_to", "person"]),
    (Field::Warranty, &["warranty_expiry", "warranty_ends", "warranty"]),
];
const LINKS: Headings = &[
    (Field::Name, &["name", "link", "link_name"]),
    (Field::Source, &["source", "from", "a", "src", "device_a", "from_device", "source_device"]),
    (
        Field::SourcePort,
        &[
            "source_interface",
            "src_interface",
            "a_interface",
            "src_iface",
            "source_port",
            "src_port",
            "a_port",
            "port_a",
            "from_port",
            "local_port",
            "local_interface",
            "from_interface",
            // A table from a document has "Port" beside each end.
            "port",
        ],
    ),
    (
        Field::Target,
        &[
            "target",
            "to",
            "b",
            "dst",
            "destination",
            "device_b",
            "to_device",
            "target_device",
            "connected_to",
            "uplink",
            "uplink_to",
        ],
    ),
    (
        Field::TargetPort,
        &[
            "target_interface",
            "dst_interface",
            "b_interface",
            "dst_iface",
            "target_port",
            "dst_port",
            "b_port",
            "port_b",
            "to_port",
            "destination_port",
            "remote_port",
            "remote_interface",
            "to_interface",
            "port",
        ],
    ),
    (Field::LinkType, &["type", "link_type", "media", "cable"]),
    (Field::Bandwidth, &["bandwidth", "speed", "rate"]),
    (Field::Vlan, &["vlan", "vlans", "vlan_id", "vlan_ids", "allowed_vlans", "tagged_vlans"]),
    (Field::NativeVlan, &["native_vlan", "native", "untagged_vlan"]),
    (Field::Mode, &["mode", "port_mode", "switchport_mode"]),
    (Field::Lacp, &["lacp", "lag", "port_channel", "channel_group", "bundle"]),
    (Field::CircuitId, &["circuit_id", "circuit"]),
];
/// The ports of devices, as spreadsheets and the interface list of NetBox have them.
const PORTS: Headings = &[
    (Field::Device, &["device", "device_name", "host", "hostname", "switch"]),
    (Field::Port, &["port", "interface", "port_name", "interface_name", "name"]),
    (Field::Connector, &["connector", "type", "port_type", "interface_type", "plug", "form_factor"]),
    (Field::Module, &["module", "transceiver", "optic", "sfp", "module_type"]),
    (Field::Speed, &["speed", "bandwidth", "rate", "speed_kbps"]),
    (Field::Vlan, &["vlan", "access_vlan", "untagged_vlan", "native_vlan", "vlan_id"]),
    (Field::Address, &["address", "ip", "ip_address", "ip_addresses"]),
    (Field::Side, &["side", "face"]),
    (Field::Notes, &["notes", "description", "comment", "comments", "label"]),
];
/// The patch cables of racks: both ends by device and port. NetBox calls an end a termination.
const CABLES: Headings = &[
    (
        Field::Source,
        &["from_device", "from", "device_a", "side_a_device", "a_device", "source", "source_device", "a"],
    ),
    (
        Field::SourcePort,
        &[
            "from_port",
            "termination_a",
            "side_a_name",
            "a_port",
            "port_a",
            "source_port",
            "source_interface",
            "port",
        ],
    ),
    (
        Field::Target,
        &["to_device", "to", "device_b", "side_b_device", "b_device", "target", "target_device", "b"],
    ),
    (
        Field::TargetPort,
        &[
            "to_port",
            "termination_b",
            "side_b_name",
            "b_port",
            "port_b",
            "target_port",
            "target_interface",
            "port",
        ],
    ),
    (Field::CableKind, &["kind", "cable_type", "type", "cable", "media"]),
    (Field::Label, &["label", "cable_label", "name"]),
    (Field::Length, &["length", "length_m", "length_ft", "cable_length", "metres", "meters", "feet"]),
    (Field::LengthUnit, &["length_unit", "unit_of_length", "unit"]),
    (Field::Colour, &["color", "colour", "cable_color", "cable_colour"]),
    (Field::Notes, &["notes", "note", "comment", "comments", "remark", "remarks"]),
];
const SUBNETS: Headings = &[
    (Field::Cidr, &["cidr", "subnet", "prefix", "network", "range", "ip_range"]),
    (Field::Name, &["name", "description"]),
    (Field::Gateway, &["gateway", "gw"]),
    (Field::Vlan, &["vlan_id", "vlan", "vlanid"]),
    (Field::Zone, &["zone", "site"]),
    (Field::Notes, &["notes", "comment"]),
];
const VLANS: Headings = &[
    (Field::Vlan, &["vlan_id", "vlan", "vlanid", "id"]),
    (Field::Name, &["name", "vlan_name", "description"]),
    (Field::Zone, &["zone", "site"]),
    (Field::Notes, &["notes", "comment"]),
];

impl TableKind {
    pub const ALL: [Self; 7] =
        [Self::Devices, Self::Links, Self::Ports, Self::Cables, Self::Subnets, Self::Vlans, Self::Services];

    fn headings(self) -> Headings {
        match self {
            Self::Devices => DEVICES,
            Self::Links => LINKS,
            Self::Ports => PORTS,
            Self::Cables => CABLES,
            Self::Subnets => SUBNETS,
            Self::Vlans => VLANS,
            Self::Services => services::HEADINGS,
        }
    }

    /// The fields a table of this kind can fill, in display order.
    pub fn fields(self) -> impl Iterator<Item = Field> {
        self.headings().iter().map(|(field, _)| *field)
    }

    /// Fields without which a row says nothing.
    fn required(self) -> &'static [Field] {
        match self {
            Self::Devices | Self::Services => &[Field::Name],
            Self::Links | Self::Cables => &[Field::Source, Field::Target],
            Self::Ports => &[Field::Device, Field::Port],
            Self::Subnets => &[Field::Cidr],
            Self::Vlans => &[Field::Vlan],
        }
    }

    fn detect(headings: &[String]) -> Self {
        let keys: Vec<String> = headings.iter().map(|h| heading_key(h)).collect();
        let of_services: Vec<String> = headings.iter().map(|h| services::heading(h)).collect();
        let has = |names: &[&str]| keys.iter().any(|k| names.contains(&k.as_str()));
        let links = guess_columns(Self::Links, headings);
        let cables = guess_columns(Self::Cables, headings);
        if services::are_these(&of_services) {
            Self::Services
        } else if has(&["cidr", "subnet", "prefix", "range", "ip_range"]) {
            Self::Subnets
        } else if [Field::Source, Field::Target].iter().all(|f| cables.contains_key(f))
            && !has(&[
                "mode",
                "port_mode",
                "bandwidth",
                "native_vlan",
                "circuit_id",
                "circuit",
                "lacp",
                "lag",
            ])
            && (cables.contains_key(&Field::Length)
                || cables.contains_key(&Field::Colour)
                || has(&["cable_type", "termination_a", "side_a_name"]))
        {
            // Links have no length and no colour of their own.
            Self::Cables
        } else if links.contains_key(&Field::Source) && links.contains_key(&Field::Target) {
            Self::Links
        } else if has(&["device", "device_name", "host", "hostname", "switch"])
            && (has(&["port", "interface", "port_name", "interface_name"])
                // What has a maker, a model or a number of its own is no port.
                || has(&["name"]) && !has(&["manufacturer", "vendor", "model", "serial", "serial_number"]))
        {
            Self::Ports
        } else if has(&["vlan_id", "vlan"])
            && !has(&["management_ip", "ip", "mgmt_ip", "management_address", "mgmt_address"])
        {
            Self::Vlans
        } else {
            Self::Devices
        }
    }
}

/// Columns that say together where a device is, from the large to the small.
const PLACES: [&str; 5] = ["site", "building", "floor", "room", "rack"];
/// Headings of columns that hold the maker and the model in one.
const MAKE_AND_MODEL: [&str; 5] =
    ["make_model", "make_and_model", "vendor_model", "manufacturer_model", "brand_model"];

/// Headings beside which a user is somebody who signs in, apart from those of a password.
const SIGN_IN: [&str; 6] = ["pass", "pin", "login", "key", "community", "snmp"];
/// Names that sign in to devices, and are nobody's.
const ACCOUNTS: [&str; 7] = ["admin", "administrator", "root", "user", "ubnt", "cisco", "pi"];

/// `Mgmt. IP ` and `mgmt_ip` are the same heading.
pub(crate) fn heading_key(heading: &str) -> String {
    let words = heading.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    words.map(str::to_lowercase).collect::<Vec<_>>().join("_")
}

fn guess_columns(kind: TableKind, headings: &[String]) -> HashMap<Field, usize> {
    let mut keys: Vec<String> = headings.iter().map(|h| heading_key(h)).collect();
    if kind == TableKind::Services {
        keys = headings.iter().map(|h| services::heading(h)).collect();
    }
    if kind == TableKind::Devices {
        let has = |name: &str| keys.iter().any(|k| k == name);
        // Beside a password, a user is a name to sign in with.
        let signs_in = headings.iter().any(|h| is_secret_name(h)) || SIGN_IN.iter().any(|name| has(name));
        // NetBox has the kind of a device under its role, and the model under its type.
        let netbox = has("role") && has("manufacturer") && !has("model");
        let model = ["device_type", "type"].into_iter().find(|name| has(name));
        let model = model.filter(|name| netbox && (*name == "device_type" || has("tenant")));
        for key in &mut keys {
            if signs_in && key == "user" {
                key.clear();
            } else if model == Some(key.as_str()) {
                *key = "model".to_owned();
            }
        }
    }
    let mut columns: HashMap<Field, usize> = HashMap::new();
    for (field, names) in kind.headings() {
        let fits = |(i, key): &(usize, &String)| {
            names.contains(&key.as_str()) && !columns.values().any(|used| used == i)
        };
        let mut found = keys.iter().enumerate().filter(fits);
        let found = match field {
            // Lists have several addresses, and that of a street or of a sensor is the last to take.
            Field::ManagementIp => found.min_by_key(|(_, key)| names.iter().position(|name| name == key)),
            _ => found.next(),
        };
        if let Some((column, _)) = found {
            columns.insert(*field, column);
        }
    }
    if kind == TableKind::Devices && !columns.contains_key(&Field::Name) {
        let known = if columns.contains_key(&Field::Quantity) { &ITEMS[..] } else { &ITEMS[..5] };
        let item = known.iter().find_map(|name| keys.iter().position(|key| key == name));
        if let Some(item) = item {
            columns.retain(|_, column| *column != item);
            columns.insert(Field::Name, item);
        }
    }
    columns
}

/// A table that has been read, and how its columns are understood.
///
/// Change the kind or the columns, then call
/// [`Preview::refresh`](crate::Preview::refresh).
#[derive(Clone, Debug)]
pub struct Table {
    kind: TableKind,
    delimiter: char,
    /// What stands above the headings, such as a title and a date.
    above: Vec<Vec<String>>,
    headings: Vec<String>,
    rows: Vec<Vec<String>>,
    columns: HashMap<Field, usize>,
    /// Which row of the sheet each row is, from the first above the headings on. Blank ones
    /// are not read, and count.
    numbers: Vec<usize>,
    /// By that number and the column, cells that are part of a larger one and hold what it says.
    filled: HashSet<(usize, usize)>,
    /// Another table on the same sheet, from its headings on, and what stands above those.
    below: Vec<Vec<String>>,
    /// Every sheet of a workbook that has several, and which one this is.
    sheets: Arc<Vec<Sheet>>,
    sheet: usize,
    cut: bool,
    /// Ports that a list of cables names and the design does not have are made.
    pub make_ports: bool,
    /// Columns under a title such as "Password" are read as well, once somebody has said so.
    pub keep_secrets: bool,
    /// What somebody has said about services, their needs and their machines.
    pub services: services::Choices,
}

/// The rows of one sheet, none of them blank.
#[derive(Clone, Debug, Default)]
pub(crate) struct Sheet {
    pub name: String,
    pub cells: Cells,
    pub filled: HashSet<(usize, usize)>,
}

impl Table {
    pub(crate) fn read(text: &str) -> Result<Self, ImportError> {
        let first = detect_delimiter(text);
        // A title has none of the signs that part the cells below it, or others.
        let has_headings = |d: &char| {
            let (_, head) = split_cells(text, *d, HEAD);
            head.get(heading_row(&head)).is_some_and(|row| names_enough(row))
        };
        let delimiter = [first, ',', ';', '\t'].into_iter().find(has_headings);
        let delimiter = delimiter.unwrap_or_else(|| {
            let parted = text.lines().take(HEAD).find(|l| l.contains([',', ';', '\t']));
            parted.map_or(first, detect_delimiter)
        });
        let cells = split_cells(text, delimiter, MOST_READ);
        Self::from_cells(Sheet { cells, ..Sheet::default() }, delimiter)
    }

    /// A table from its rows and their numbers in the sheet, with its headings somewhere among
    /// the first of them.
    pub(crate) fn from_cells(sheet: Sheet, delimiter: char) -> Result<Self, ImportError> {
        let Sheet { cells: (numbers, mut cells), filled, .. } = sheet;
        if cells.is_empty() {
            return Err(ImportError::NoHeadings);
        }
        let row = heading_row(&cells);
        let cut = cells.len() - row - 1 > limits::MAX_ROWS;
        cells.truncate(row + 1 + limits::MAX_ROWS);
        // Exports put a quote mark before what a spreadsheet would take for a formula.
        cells.iter_mut().flatten().filter(|c| c.contains('\'')).for_each(|c| *c = read_cell(c.trim_start()));
        let mut table = Self {
            kind: TableKind::Devices,
            delimiter,
            above: Vec::new(),
            headings: Vec::new(),
            rows: Vec::new(),
            columns: HashMap::new(),
            numbers,
            filled,
            below: Vec::new(),
            sheets: Arc::default(),
            sheet: 0,
            cut,
            make_ports: false,
            keep_secrets: false,
            services: services::Choices::default(),
        };
        table.begin_at(cells, row);
        Ok(table)
    }

    /// The first of some sheets that has headings as a table has them, or else the first.
    pub(crate) fn from_sheets(sheets: Vec<Sheet>) -> Result<Self, ImportError> {
        let is_table = |sheet: &Sheet| {
            let rows = &sheet.cells.1;
            rows.get(heading_row(rows)).is_some_and(|row| known_headings(row) > 1 && names_enough(row))
        };
        // A page of words is one column wide.
        let is_wide = |sheet: &Sheet| sheet.cells.1.iter().filter(|row| row.len() > 1).take(3).count() > 2;
        let at = sheets.iter().position(is_table).or_else(|| sheets.iter().position(is_wide)).unwrap_or(0);
        let mut table = Self::from_cells(sheets.get(at).cloned().ok_or(ImportError::Empty)?, ',')?;
        (table.sheets, table.sheet) = (Arc::new(sheets), at);
        Ok(table)
    }

    /// Whether some rows do not say where their service runs, while others do.
    pub fn has_blank_places(&self) -> bool {
        let is_blank = |row: &&Vec<String>| self.cell(row, Field::RunsOn).is_none();
        let is_named = |row: &&Vec<String>| self.cell(row, Field::Name).is_some();
        let mut named = self.rows.iter().filter(is_named);
        self.column(Field::RunsOn).is_some() && named.any(|row| is_blank(&row))
    }

    /// The names of the sheets, when there are several.
    pub fn sheets(&self) -> Vec<&str> {
        let all = self.sheets.iter().filter(|_| self.sheets.len() > 1);
        all.map(|s| s.name.as_str()).collect()
    }

    pub fn sheet(&self) -> usize {
        self.sheet
    }

    /// Reads another sheet, and matches all afresh.
    pub fn set_sheet(&mut self, at: usize) {
        let Some(sheet) = self.sheets.get(at).filter(|_| at != self.sheet) else { return };
        if let Ok(mut table) = Self::from_cells(sheet.clone(), self.delimiter) {
            (table.sheets, table.sheet) = (self.sheets.clone(), at);
            table.keep_secrets = self.keep_secrets;
            *self = table;
        }
    }

    /// Takes one of the rows for the headings. What is above it is no part of the table.
    fn begin_at(&mut self, mut cells: Vec<Vec<String>>, row: usize) {
        let rows = cells.split_off((row + 1).min(cells.len()));
        self.headings = cells.pop().unwrap_or_default();
        self.headings.iter_mut().for_each(|h| *h = tidy(h, limits::MAX_NAME));
        self.above = cells;
        self.rows = rows;
        self.below = self.next_table().map_or(Vec::new(), |at| self.rows.split_off(at));
        self.services.looked = false;
        self.kind = TableKind::detect(&self.headings);
        self.columns = guess_columns(self.kind, &self.headings);
        self.pass_by_numbers();
        self.look_at_cells();
    }

    /// Where another table begins below this one: after a gap, with headings of its own or
    /// with a title above them.
    fn next_table(&self) -> Option<usize> {
        let first = self.heading_row() + 1;
        let is_apart = |i: &usize| {
            let at = first + i;
            self.numbers
                .get(at)
                .zip(self.numbers.get(at - 1))
                .is_some_and(|(now, last)| *now > last.saturating_add(1))
        };
        // More gaps than this are how the table is written.
        (1..self.rows.len()).filter(is_apart).take(200).find(|i| {
            let filled = |row: &[String]| row.iter().filter(|c| !c.trim().is_empty()).count();
            let has_title = filled(&self.rows[*i]) == 1;
            let row = self.rows.get(i + usize::from(has_title));
            row.is_some_and(|row| {
                let is_same = heading_row_is(row, &self.headings);
                !is_same && filled(row) > 1 && known_headings(row) > 1 && names_enough(row)
            })
        })
    }

    /// The rows of the sheet that hold the headings of the tables below this one, as
    /// [`Self::set_heading_row`] takes them, with their cells.
    pub fn next_headings(&self) -> Option<(usize, &[String])> {
        let filled = |row: &[String]| row.iter().filter(|c| !c.trim().is_empty()).count();
        let has_title = filled(self.below.first()?) == 1;
        let at = usize::from(has_title);
        Some((self.heading_row() + 1 + self.rows.len() + at, self.below.get(at)?.as_slice()))
    }

    /// Two headings say too little, and the cells below them tell: a user may be the name to
    /// sign in with, and an address that of a street, or a host the machine that others run on.
    fn look_at_cells(&mut self) {
        let is = |field: Field, heads: &[&str]| {
            let column = self.column(field).filter(|_| self.kind == TableKind::Devices)?;
            heads.contains(&heading_key(&self.headings[column]).as_str()).then_some(column)
        };
        let cells = |column: usize| {
            let cells = self.rows.iter().filter_map(move |row| row.get(column)).map(|c| c.trim());
            cells.filter(|c| !c.is_empty())
        };
        let signs_in = |cell: &str| {
            let first = cell.split(|c: char| !c.is_alphanumeric()).next().unwrap_or_default();
            ACCOUNTS.iter().any(|name| name.eq_ignore_ascii_case(first))
        };
        // The password may stand under a heading that says nothing.
        let beside = || {
            let unused = |i: &usize| !self.columns.values().any(|used| used == i);
            let odd = |c: &str| is_like_password(c) && c.contains(ODD);
            self.rows.iter().any(|row| row.iter().enumerate().any(|(i, c)| unused(&i) && odd(c.trim())))
        };
        let user = is(Field::Owner, &["user"]).filter(|c| cells(*c).any(signs_in) || beside());
        let is_ip = |cell: &str| {
            let address = cell.split_once('/').map_or(cell, |(address, _)| address);
            address.trim().parse::<std::net::IpAddr>().is_ok()
        };
        let street = is(Field::ManagementIp, &["address", "host"])
            .filter(|c| cells(*c).next().is_some() && !cells(*c).any(is_ip));
        for (field, _) in
            [(Field::Owner, user), (Field::ManagementIp, street)].iter().filter(|(_, c)| c.is_some())
        {
            self.columns.remove(field);
        }
    }

    /// Below "Item" may stand only the number of the line. The gear is in another column then.
    fn pass_by_numbers(&mut self) {
        let Some(at) = self.column(Field::Name).filter(|_| self.kind == TableKind::Devices) else { return };
        let cells = || self.rows.iter().filter_map(|row| row.get(at)).filter(|c| !c.trim().is_empty());
        let is_number = |cell: &String| cell.trim().trim_end_matches('.').parse::<u32>().is_ok();
        let is_item = heading_key(&self.headings[at]).starts_with("item");
        if !is_item || cells().next().is_none() || !cells().all(is_number) {
            return;
        }
        let mut others = self.headings.clone();
        others[at] = String::new();
        let columns = guess_columns(self.kind, &others);
        if columns.contains_key(&Field::Name) {
            self.columns = columns;
        }
    }

    /// Which row holds the headings, counted from nought.
    pub fn heading_row(&self) -> usize {
        self.above.len()
    }

    /// Reads the headings from another of the first rows, and matches all afresh.
    pub fn set_heading_row(&mut self, row: usize) {
        let is_next = self.next_headings().is_some_and(|(at, _)| at == row);
        if row == self.heading_row() || row >= self.first_rows().len() && !is_next {
            return;
        }
        let mut cells = std::mem::take(&mut self.above);
        cells.push(std::mem::take(&mut self.headings));
        cells.append(&mut self.rows);
        cells.append(&mut self.below);
        self.begin_at(cells, row);
    }

    /// The row of the sheet that one of the rows is, as the sheet counts them.
    pub(crate) fn number(&self, row: usize) -> usize {
        let at = self.heading_row() + 1 + row;
        self.numbers.get(at).copied().unwrap_or(at + 1)
    }

    /// The first rows as they are in the file, among which are the headings.
    pub fn first_rows(&self) -> Vec<&[String]> {
        let above = self.above.iter().chain([&self.headings]).chain(&self.rows).chain(&self.below);
        above.take(HEAD).map(Vec::as_slice).collect()
    }

    /// A table made from the ports in a file of another kind.
    pub(crate) fn of_ports(rows: Vec<Vec<String>>, cut: bool) -> Self {
        let headings = ["Device", "Port", "Connector", "Speed", "VLAN", "Side", "Notes"].map(str::to_owned);
        let columns = guess_columns(TableKind::Ports, &headings);
        let headings = headings.into();
        let kind = TableKind::Ports;
        // The file has no headings, so its first row is the first.
        let numbers = (0..=rows.len()).collect();
        Self {
            kind,
            delimiter: ',',
            above: Vec::new(),
            headings,
            rows,
            columns,
            numbers,
            filled: HashSet::new(),
            below: Vec::new(),
            sheets: Arc::default(),
            sheet: 0,
            cut,
            make_ports: false,
            keep_secrets: false,
            services: services::Choices::default(),
        }
    }

    pub fn kind(&self) -> TableKind {
        self.kind
    }

    /// Reads the rows as something else, and matches the columns afresh.
    pub fn set_kind(&mut self, kind: TableKind) {
        self.kind = kind;
        self.columns = guess_columns(kind, &self.headings);
        self.services.looked = false;
        self.look_at_cells();
        // A list of devices with a column "Connected to": each row is a link from its device.
        if kind == TableKind::Links
            && self.column(Field::Source).is_none()
            && self.column(Field::Target).is_some()
            && let Some(name) = guess_columns(TableKind::Devices, &self.headings).get(&Field::Name)
        {
            self.columns.retain(|_, column| column != name);
            self.columns.insert(Field::Source, *name);
        }
    }

    pub fn delimiter(&self) -> char {
        self.delimiter
    }

    pub fn headings(&self) -> &[String] {
        &self.headings
    }

    /// The rows under the headings. A row may be shorter than the headings.
    pub fn rows(&self) -> &[Vec<String>] {
        &self.rows
    }

    /// The column a field is read from.
    pub fn column(&self, field: Field) -> Option<usize> {
        self.columns.get(&field).copied()
    }

    /// Reads a field from another column, or from none.
    pub fn set_column(&mut self, field: Field, column: Option<usize>) {
        match column.filter(|&c| c < self.headings.len()) {
            Some(column) => self.columns.insert(field, column),
            None => self.columns.remove(&field),
        };
    }

    /// A field every row needs but no column fills yet.
    pub fn missing_column(&self) -> Option<Field> {
        self.kind.required().iter().copied().find(|f| self.column(*f).is_none())
    }

    /// Headings of columns that hold something but fill no field.
    pub fn unused_columns(&self) -> Vec<&str> {
        let mut used: Vec<usize> = self.kind.fields().filter_map(|f| self.column(f)).collect();
        used.extend(self.place_columns());
        let holds = |i: usize| self.rows.iter().any(|r| r.get(i).is_some_and(|c| !c.trim().is_empty()));
        let columns = self.headings.iter().enumerate();
        columns.filter(|(i, _)| !used.contains(i) && holds(*i)).map(|(_, h)| h.as_str()).collect()
    }

    fn is_secret(&self, column: usize) -> bool {
        self.headings.get(column).is_some_and(|h| is_secret_name(h))
    }

    /// Titles such as "Password" of columns that somebody has matched to a field.
    pub(crate) fn secret_columns(&self) -> impl Iterator<Item = &str> {
        let used = self.kind.fields().filter_map(|f| self.column(f)).filter(|c| self.is_secret(*c));
        used.map(|c| self.headings[c].as_str())
    }

    /// The raw cell, trimmed; `None` when it is blank or not matched to a column.
    pub(crate) fn cell<'a>(&self, row: &'a [String], field: Field) -> Option<&'a str> {
        let column = self.column(field)?;
        if !self.keep_secrets && self.is_secret(column) {
            return None;
        }
        let cell = row.get(column)?.trim();
        (!cell.is_empty()).then_some(cell)
    }

    /// The columns that say where a device is, when several do: the building, the floor and
    /// the room. None once the person has chosen another one.
    fn place_columns(&self) -> Vec<usize> {
        let Some(first) = self.column(Field::Location).filter(|_| self.kind == TableKind::Devices) else {
            return Vec::new();
        };
        let keys: Vec<String> = self.headings.iter().map(|h| heading_key(h)).collect();
        let free = |i: &usize| *i == first || !self.columns.values().any(|used| used == i);
        let places: Vec<usize> =
            PLACES.iter().filter_map(|p| keys.iter().position(|k| k == p)).filter(free).collect();
        if places.iter().min() == Some(&first) { places } else { Vec::new() }
    }

    /// What the first rows hold for a field, to show beside the column chooser.
    pub fn samples(&self, field: Field) -> Vec<String> {
        // A row that is about a password shows none of it, whichever cell it is in.
        let fine = |row: &&Vec<String>| secrets(&row.join("\t"), Care::Strict).is_empty();
        let cells = self.rows.iter().filter(fine).filter_map(|row| match field {
            Field::Location => self.location(row),
            _ => self.cell(row, field).map(str::to_owned),
        });
        cells.take(2).map(|t| t.chars().take(40).collect()).collect()
    }

    fn location(&self, row: &[String]) -> Option<String> {
        let places = self.place_columns();
        if places.len() < 2 {
            return self.short(row, Field::Location);
        }
        let parts = places.into_iter().filter_map(|i| row.get(i)).map(|c| c.trim());
        short(&parts.filter(|c| !c.is_empty()).collect::<Vec<_>>().join(", "))
    }

    /// The maker and the model, which some lists have in one column: "Cisco C9300-48P".
    fn make_and_model(&self, row: &[String]) -> (Option<String>, Option<String>) {
        let (vendor, model) = (self.short(row, Field::Vendor), self.short(row, Field::Model));
        let heading = self.column(Field::Model).and_then(|i| self.headings.get(i)).map(|h| heading_key(h));
        let in_one = heading.is_some_and(|h| MAKE_AND_MODEL.contains(&h.as_str()));
        match model.as_deref().and_then(|m| m.split_once(' ')) {
            Some((make, rest)) if in_one && vendor.is_none() => (short(make), short(rest)),
            _ => (vendor, model),
        }
    }

    /// How many a row stands for: one if it says nothing, and what it says if that is no
    /// whole number.
    fn quantity(&self, row: &[String]) -> Result<usize, String> {
        let Some(cell) = self.cell(row, Field::Quantity) else { return Ok(1) };
        whole_number(cell).ok_or_else(|| tidy(cell, 30))
    }

    /// Whether a cell only repeats the larger one that it is part of.
    pub(crate) fn is_filled(&self, row: usize, field: Field) -> bool {
        self.column(field).is_some_and(|column| self.filled.contains(&(self.number(row), column)))
    }

    pub(crate) fn short(&self, row: &[String], field: Field) -> Option<String> {
        self.cell(row, field).and_then(short)
    }

    /// Who has the device, unless a password stands behind the name, as in "admin / Winter2026".
    fn owner(&self, row: &[String], n: usize, plan: &mut Plan) -> Option<String> {
        let owner = self.short(row, Field::Owner)?;
        let mut words = owner.split(|c: char| c.is_whitespace() || matches!(c, '/' | ':' | '|' | ';' | ','));
        words.next();
        if self.keep_secrets || !words.any(is_like_password) {
            return Some(owner);
        }
        plan.notes
            .add(format!("Row {n}: the owner is left out, as a password seems to stand beside the name."));
        None
    }

    pub(crate) fn plan(&self, document: &Document) -> Plan {
        let mut plan = Plan::default();
        if self.sheets.len() > 1 {
            let others = count(self.sheets.len() - 1, "other sheet is", "other sheets are");
            let name = tidy(&self.sheets[self.sheet].name, 60);
            plan.notes.add(format!("This is the sheet \"{name}\". The {others} not read."));
        }
        if let Some((at, _)) = self.next_headings() {
            let row = self.numbers.get(at).copied().unwrap_or(at + 1);
            plan.notes.add(format!(
                "Another table begins in row {row}, and is not read. To read it, choose that row for the names of the columns."
            ));
        }
        if self.cut {
            plan.notes.add(format!(
                "Only the first {} rows were read. Split the table to import the rest.",
                thousands(limits::MAX_ROWS)
            ));
        }
        if self.rows.is_empty() {
            plan.notes.add("The table has headings but no rows under them.");
        }
        if let Some(field) = self.missing_column() {
            plan.skipped = self.rows.len();
            plan.left_out
                .add(format!("Choose which column holds \"{}\" to import these rows.", field.label()));
            return plan;
        }
        match self.kind {
            TableKind::Devices => self.plan_devices(document, &mut plan),
            TableKind::Links => self.plan_links(document, &mut plan),
            TableKind::Ports => self.plan_ports(document, &mut plan),
            TableKind::Cables => self.plan_cables(document, &mut plan),
            TableKind::Subnets => self.plan_subnets(document, &mut plan),
            TableKind::Vlans => self.plan_vlans(document, &mut plan),
            TableKind::Services => services::plan(self, document, &mut plan),
        }
        let unused = self.unused_columns();
        if !unused.is_empty() {
            let named = unused.iter().take(20).map(|h| format!("\"{h}\"")).collect::<Vec<_>>().join(", ");
            let (these, are) = if unused.len() == 1 { ("column", "is") } else { ("columns", "are") };
            plan.notes.add(format!("The {these} {named} {are} not matched to a field, so {are} not used."));
        }
        plan
    }

    fn plan_devices(&self, document: &Document, plan: &mut Plan) {
        let places = Names::of(document);
        for (i, row) in self.rows.iter().enumerate() {
            let n = self.number(i);
            // The rows beside a name that spans several of them are about one device.
            let name = self.short(row, Field::Name).filter(|_| !self.is_filled(i, Field::Name));
            let Some(name) = name else {
                plan.skip(format!("Row {n} has no name, so it was skipped."));
                continue;
            };
            if plan.changes.len() >= limits::MAX_DEVICES {
                plan.skipped += self.rows.len() - i;
                plan.left_out.add(too_many_devices());
                break;
            }
            let kind = self.cell(row, Field::Type).and_then(|text| {
                let kind = named_kind(text);
                if kind.is_none() {
                    plan.notes.add(format!(
                        "Row {n}: \"{}\" is not a type NexMap knows, so {name} becomes a generic device.",
                        tidy(text, 60)
                    ));
                }
                kind
            });
            // A list of parts has no types, and its items are often called by theirs.
            let is_part = self.column(Field::Quantity).is_some() && self.column(Field::Type).is_none();
            let kind = kind.or_else(|| named_kind(&name).filter(|_| is_part));
            let (kind, look) = kind.unwrap_or((DeviceType::Generic, None));
            let look = match self.cell(row, Field::Look) {
                Some(text) => match kind.look_named(text) {
                    Some(look) => Some(look.key.to_owned()),
                    None => {
                        plan.notes.add(format!(
                            "Row {n}: \"{}\" is not a look NexMap knows for {name}, so it is drawn as usual.",
                            tidy(text, 60)
                        ));
                        None
                    }
                },
                None => look.map(str::to_owned),
            };
            let status = self.cell(row, Field::Status).and_then(|text| {
                let status = match text.to_lowercase().as_str() {
                    "under maintenance" => Some(&Lifecycle::Maintenance),
                    "taken out of use" | "retired" => Some(&Lifecycle::Decommissioned),
                    _ => Lifecycle::ALL.iter().find(|s| same_text(s.as_str(), text)),
                };
                if status.is_none() {
                    plan.notes.add(format!(
                        "Row {n}: \"{}\" is not a status NexMap knows, so {name} counts as active.",
                        tidy(text, 60)
                    ));
                }
                // Active goes without saying.
                status.filter(|s| **s != Lifecycle::Active).cloned()
            });
            let (vendor, model) = self.make_and_model(row);
            let owner = self.owner(row, n, plan);
            let mut device = Device {
                status,
                serial: self.short(row, Field::Serial),
                asset_tag: self.short(row, Field::AssetTag),
                owner,
                warranty_expiry: self.short(row, Field::Warranty),
                vendor,
                model,
                role: self.short(row, Field::Role),
                location: self.location(row),
                management_ip: self.short(row, Field::ManagementIp),
                notes: self.cell(row, Field::Notes).and_then(long),
                ..new_device(kind, name)
            };
            device.set_look(look.as_deref().unwrap_or_default());
            if let Some(said) = self.short(row, Field::Place) {
                device.location_id = places.find(&said).cloned();
                if device.location_id.is_none() {
                    device.location.get_or_insert(said);
                }
            }
            // One of these has no type of its own.
            let words = self.cell(row, Field::Type).or(is_part.then_some(device.name.as_str()));
            let is_manager = words.and_then(gear_named).is_some_and(|gear| gear.cable_manager);
            device.rack_accessory = is_manager.then_some(RackAccessory::CableManager);
            let mut amount = None;
            // Of three there are three, each with a name of its own.
            let asked = self.quantity(row).unwrap_or_else(|said| {
                plan.amounts += 1;
                plan.notes.add(format!(
                    "Row {n}: \"{said}\" is not a whole number, so one {} is added.",
                    device.name
                ));
                amount = Some(format!("{said} is not a whole number, one is added"));
                1
            });
            let many = asked.min(MOST_OF_ONE).min(limits::MAX_DEVICES.saturating_sub(plan.changes.len()));
            if asked == 0 {
                plan.amounts += 1;
                plan.skip(format!("Row {n} asks for 0 of {}, so it was skipped.", device.name));
            } else if many < asked {
                plan.amounts += 1;
                plan.notes.add(format!(
                    "Row {n} asks for {} of {}, and {many} are added.",
                    thousands(asked),
                    device.name
                ));
            }
            for i in 1..=many {
                // One id for all of them would leave a single device in the design.
                let mut one = Device { id: Id::new(), ..device.clone() };
                let mut key = format!("row|{n}");
                if many > 1 {
                    one.name = format!("{} {i}", device.name);
                    key = format!("row|{n}.{i}");
                }
                (one.x, one.y) = grid(plan.changes.len());
                plan.changes.push(Change { amount: amount.clone(), ..Change::device(key, one) });
            }
        }
        say_doubles(document, plan);
        self.plan_places(document, &places, plan);
    }

    /// Devices that are in the design, and that the table has in another place, and places that the
    /// design does not have.
    fn plan_places(&self, document: &Document, places: &Names, plan: &mut Plan) {
        if self.column(Field::Place).is_none() {
            return;
        }
        let mut own: HashMap<String, Vec<&Device>> = HashMap::new();
        for device in document.devices.iter() {
            own.entry(device.name.trim().to_lowercase()).or_default().push(device);
        }
        let mut rows: BTreeMap<String, Vec<(usize, String)>> = BTreeMap::new();
        for (i, row) in self.rows.iter().enumerate() {
            if let (Some(name), Some(said)) = (self.short(row, Field::Name), self.short(row, Field::Place)) {
                rows.entry(name.to_lowercase()).or_default().push((i, said));
            }
        }
        let located = Located::of(document);
        let (mut unknown, mut moves) = (BTreeSet::new(), Vec::new());
        for (name, rows) in rows {
            let own = own.get(&name).map_or(&[][..], Vec::as_slice);
            let is_there = |said: &String| own.iter().any(|d| located.put(&d.id) == Some(said));
            if rows.iter().all(|(_, said)| is_there(said)) {
                continue;
            }
            unknown.extend(rows.iter().filter(|(_, said)| places.find(said).is_none()).cloned());
            let (device, (row, said)) = match (own, &rows[..]) {
                ([], _) => continue,
                ([device], [row]) => (*device, row),
                _ => {
                    plan.notes.add(format!(
                        "{} is there more than once, so no place of it is changed.",
                        own[0].name
                    ));
                    continue;
                }
            };
            let Some(place) = places.find(said).filter(|id| device.location_id.as_ref() != Some(*id)) else {
                continue;
            };
            if let Some(rack) = device.rack_id.as_ref().and_then(|r| document.racks.get(r.as_str())) {
                plan.notes.add(format!(
                    "{} is in the rack {}, and stays with it. To move it, change the place of the rack.",
                    device.name, rack.name
                ));
                continue;
            }
            let from = located.put(&device.id).map(str::to_owned);
            let to = nexmap_plan::places::path(document, place);
            // Written in another way.
            if from.as_ref() == Some(&to) {
                continue;
            }
            let group = if from.is_some() { Group::Conflict } else { Group::New };
            let edit = Edit::SetDevice { id: device.id.clone(), value: DeviceValue::Place(place.clone()) };
            let change = Change::new(format!("place|{}", device.id), group, "Places", &device.name, to, edit);
            moves.push((*row, Change { from, ..change }, device.id.clone(), place.clone()));
        }
        moves.sort_by_key(|(row, ..)| *row);
        // What stands on a floor plan is where it stands, whatever is written down for it.
        let mut then = document.clone();
        for (.., id, place) in &moves {
            then.devices.update(id.as_str(), |d| d.location_id = Some(place.clone()));
        }
        let located = Located::of(&then);
        for (_, change, id, _) in &moves {
            if let Some(stands) = located.put(id).filter(|stands| *stands != change.to) {
                plan.notes.add(format!(
                    "On its floor plan, {} stands in {stands}. Move it there too, as this changes only what is written down.",
                    change.label
                ));
            }
        }
        plan.changes.extend(moves.into_iter().map(|(_, change, ..)| change));
        let names: Vec<String> = unknown.into_iter().map(|(_, said)| said).collect();
        let mut seen = HashSet::new();
        for said in names.iter().filter(|said| seen.insert(said.as_str())) {
            let said_here = tidy(said, 60);
            plan.notes.add(if places.knows(said) {
                format!("Several places are called \"{said_here}\", so no device is put there.")
            } else {
                format!(
                    "\"{said_here}\" is not one of your Places. Make it first if devices are to be in it."
                )
            });
        }
    }

    fn plan_links(&self, document: &Document, plan: &mut Plan) {
        let names = NameIndex::new(document.devices.iter());
        for (i, row) in self.rows.iter().enumerate() {
            let n = self.number(i);
            let ends = [(Field::Source, "source"), (Field::Target, "target")]
                .map(|(field, word)| (self.cell(row, field), word))
                .map(|(name, word)| match name {
                    Some(name) => (tidy(name, 100), names.find(name)),
                    None => (format!("(blank {word})"), NameMatch::Missing),
                });
            let [(_, NameMatch::Found(from)), (_, NameMatch::Found(to))] = &ends else {
                plan.skip(format!("Row {n}: {}", unresolved(&ends)));
                continue;
            };
            let mode = self.cell(row, Field::Mode).and_then(|text| {
                let mode =
                    [LinkMode::Access, LinkMode::Trunk].into_iter().find(|m| same_text(m.as_str(), text));
                if mode.is_none() {
                    plan.notes.add(format!(
                        "Row {n}: mode \"{}\" is not access or trunk, so it was left blank.",
                        tidy(text, 60)
                    ));
                }
                mode
            });
            // A port the device has is the port itself, and not only its name.
            let port = |device: &Device, field| {
                let key = iface::key(self.cell(row, field)?);
                let mut found = device.interfaces.iter().filter(|p| iface::key(&p.name) == key);
                found.next().filter(|_| !key.is_empty()).map(|p| p.id.clone())
            };
            let link = Link {
                source_iface_id: port(from, Field::SourcePort),
                target_iface_id: port(to, Field::TargetPort),
                name: self.short(row, Field::Name),
                source_interface: self.short(row, Field::SourcePort),
                target_interface: self.short(row, Field::TargetPort),
                link_type: self.short(row, Field::LinkType),
                bandwidth: self.short(row, Field::Bandwidth),
                vlan: self.short(row, Field::Vlan),
                native_vlan: self.short(row, Field::NativeVlan),
                mode,
                lacp: self.short(row, Field::Lacp),
                circuit_id: self.short(row, Field::CircuitId),
                ..Link::new(from.id.clone(), to.id.clone(), Id::from(""))
            };
            plan.changes.push(Change::link(format!("row|{n}"), link, &from.name, &to.name));
        }
    }

    /// The ports of devices that are in the design: new ones, and what is said of others.
    fn plan_ports(&self, document: &Document, plan: &mut Plan) {
        let names = NameIndex::new(document.devices.iter());
        let mut virtual_ports = 0;
        let mut seen: HashSet<(Id, String)> = HashSet::new();
        let mut added: HashMap<Id, usize> = HashMap::new();
        for (i, row) in self.rows.iter().enumerate() {
            let n = self.number(i);
            let (device, name) = (self.cell(row, Field::Device), self.short(row, Field::Port));
            let (Some(device), Some(name)) = (device, name) else {
                plan.skip(format!("Row {n} needs a device and a port, so it was skipped."));
                continue;
            };
            let device = match names.find(device) {
                NameMatch::Found(found) => found,
                NameMatch::Missing => {
                    let device = tidy(device, 100);
                    plan.skip(format!(
                        "Row {n}: there is no device called {device}, so the port was skipped."
                    ));
                    continue;
                }
                NameMatch::Ambiguous(matches) => {
                    let which = describe_ambiguous(device, matches);
                    plan.skip(format!(
                        "Row {n}: {which}, so the port was skipped. Give them different names."
                    ));
                    continue;
                }
            };
            let connector = self.short(row, Field::Connector);
            let is_virtual = |c: &String| VIRTUAL.iter().any(|w| same_text(w, c));
            if connector.as_ref().is_some_and(is_virtual) {
                virtual_ports += 1;
                plan.skipped += 1;
                continue;
            }
            let key =
                Some(iface::key(&name)).filter(|k| !k.is_empty()).unwrap_or_else(|| name.to_lowercase());
            let side = self.cell(row, Field::Side).and_then(|text| {
                let side = [("front", Face::Front), ("rear", Face::Rear), ("back", Face::Rear)];
                let found = side.into_iter().find(|(word, _)| same_text(word, text)).map(|(_, side)| side);
                if found.is_none() {
                    let text = tidy(text, 60);
                    plan.notes
                        .add(format!("Row {n}: \"{text}\" is not front or rear, so it was left blank."));
                }
                found
            });
            let word = if side == Some(Face::Rear) { "rear" } else { "" };
            if !seen.insert((device.id.clone(), format!("{key}|{word}"))) {
                plan.skip(format!("Row {n}: {name} on {} is in the table twice.", device.name));
                continue;
            }
            let said_here = connector.as_deref().and_then(said);
            let module = self.short(row, Field::Module).map(|text| {
                let found = fit::Module::find(&text).map(|m| m.key).or(said(&text).and_then(|s| s.module));
                (found.map_or(text, str::to_owned), found)
            });
            // A module that we know says what the port is, if nothing else does.
            let cage = || said(fit::Module::find(module.as_ref()?.1?)?.name)?.kind;
            let kind = said_here.as_ref().and_then(|s| s.kind.clone()).or(connector).or_else(cage);
            let values = PortValues {
                vlan: self
                    .vlan_or_blank(row, n, plan, "it was left blank")
                    .and_then(|v| u16::try_from(v).ok()),
                tagged: None,
                speed: self.short(row, Field::Speed).map(|s| speed_of(&s)),
                ip: self.short(row, Field::Address),
                notes: self.cell(row, Field::Notes).and_then(long),
                kind,
                module: module.map(|(text, _)| text).or(said_here.and_then(|s| s.module.map(str::to_owned))),
                side,
            };
            let own = |p: &&Interface| {
                iface::key(&p.name) == key || iface::key(&p.name).is_empty() && same_text(&p.name, &name)
            };
            let rear = |p: &&Interface| p.side == Some(Face::Rear);
            // A panel has two ports of one name, and the side tells which.
            let wants_rear = values.side == Some(Face::Rear);
            let mut same = device.interfaces.iter().filter(own);
            let old = same.clone().find(|p| rear(p) == wants_rear).or_else(|| same.next());
            let id = format!("port|{}|{key}|{word}", device.id);
            match old {
                Some(old) => {
                    for (group, change) in port_changes(&device.id, &id, old, &values, None) {
                        plan.changes.push(Change {
                            group,
                            on: group != Group::Conflict,
                            section: device.name.clone(),
                            from: change.from.clone().filter(|_| group != Group::New),
                            ..change
                        });
                    }
                }
                None => {
                    let added = added.entry(device.id.clone()).or_default();
                    if *added + device.interfaces.len() >= limits::MAX_PORTS {
                        plan.skip(format!(
                            "{} has as many ports as it can, so {name} was skipped.",
                            device.name
                        ));
                        continue;
                    }
                    *added += 1;
                    let about = describe_values(&values);
                    let mut port = Interface::new(name.clone());
                    values.replace(&mut port);
                    let to = if about.is_empty() { "New port".to_owned() } else { about };
                    let edit = Edit::AddPort { device: device.id.clone(), port: Box::new(port) };
                    plan.changes.push(Change::new(id, Group::New, &device.name, name, to, edit));
                }
            }
        }
        if virtual_ports > 0 {
            plan.left_out.add(format!(
                "{} left out, for no cable goes into one.",
                count(virtual_ports, "virtual port was", "virtual ports were")
            ));
        }
    }

    /// Patch cables between ports that are in the design.
    fn plan_cables(&self, document: &Document, plan: &mut Plan) {
        let with_ports;
        let mut made = HashMap::new();
        let document = if self.make_ports {
            (with_ports, made) = self.with_ports(document, plan);
            &with_ports
        } else {
            document
        };
        let names = NameIndex::new(document.devices.iter());
        let ends = |c: &RackCable| [c.a_end.clone(), c.b_end.clone()];
        let mut plugged = fit::Plugged::new(document);
        let mut there: HashSet<[PortRef; 2]> =
            document.rack_cables.iter().flat_map(|c| [ends(c), [c.b_end.clone(), c.a_end.clone()]]).collect();
        // The heading may say the unit, as our own list does.
        let heading = self.column(Field::Length).and_then(|i| self.headings.get(i)).map(|h| heading_key(h));
        let unit = heading.as_deref().and_then(|h| unit_of(h.rsplit('_').next().unwrap_or(h)));
        for (i, row) in self.rows.iter().enumerate() {
            let n = self.number(i);
            let found = [(Field::Source, Field::SourcePort), (Field::Target, Field::TargetPort)]
                .map(|(device, port)| self.cable_end(&names, row, device, port));
            let (a, b) = match found {
                [Ok(a), Ok(b)] => (a, b),
                [Err(Lack { why, port }), _] | [_, Err(Lack { why, port })] => {
                    plan.missing_ports += usize::from(port);
                    plan.skip(format!("Row {n}: {why}, so the cable was skipped."));
                    continue;
                }
            };
            let at = |(device, port): &(&Device, &Interface)| PortRef {
                device_id: device.id.clone(),
                iface_id: port.id.clone(),
            };
            let words = |(device, port): &(&Device, &Interface)| format!("{} {}", device.name, port.name);
            let pair = [at(&a), at(&b)];
            let why = if there.contains(&pair) {
                Some(format!("{} to {} is cabled already", words(&a), words(&b)))
            } else if pair[0] == pair[1] {
                Some(format!("both ends are {}", words(&a)))
            } else if let Some(taken) = [(&a, &pair[1]), (&b, &pair[0])]
                .into_iter()
                .find(|(end, far)| !plugged.has_room(document, &at(end), far))
                .map(|(end, _)| end)
            {
                Some(format!("{} has a cable already", words(taken)))
            } else {
                fit::check(a, b).err().map(|misfit| misfit.to_string().trim_end_matches('.').to_owned())
            };
            if let Some(why) = why {
                plan.skip(format!("Row {n}: {why}, so the cable was skipped."));
                continue;
            }
            there.extend([pair.clone(), [pair[1].clone(), pair[0].clone()]]);
            let length = self.cell(row, Field::Length).and_then(|text| {
                let own = self.cell(row, Field::LengthUnit).and_then(unit_of);
                let feet = length_ft(text, own.or(unit).unwrap_or_default());
                if feet.is_none() {
                    let text = tidy(text, 60);
                    plan.notes.add(format!("Row {n}: \"{text}\" is no length, so it was left blank."));
                }
                feet
            });
            let said = self.cell(row, Field::CableKind).and_then(|text| {
                let kind = cable::parse(text);
                if kind.is_none() {
                    let text = tidy(text, 60);
                    plan.notes.add(format!(
                        "Row {n}: \"{text}\" is not a kind of cable NexMap knows, so it goes by the ports."
                    ));
                }
                kind
            });
            let about = [
                Some(format!("to {}", words(&b))),
                said.as_ref().map(|k| cable::name(k).to_owned()),
                length.map(|feet| unit.unwrap_or_default().text(feet)),
                self.short(row, Field::Label),
            ];
            let about = about.into_iter().flatten().collect::<Vec<_>>().join(" · ");
            // It is what somebody has or buys, whatever length or ports it gets later.
            let kind = said;
            let [a_end, b_end] = pair;
            let new = RackCable {
                label: self.short(row, Field::Label),
                length_ft: length,
                given_ft: length,
                kind,
                notes: self.cell(row, Field::Notes).and_then(long),
                ..RackCable::new(
                    a_end,
                    b_end,
                    self.cell(row, Field::Colour).and_then(colour).unwrap_or_default(),
                )
            };
            plugged.add(document, &new);
            let needs = [&new.a_end, &new.b_end].into_iter().filter_map(|e| made.get(&e.iface_id)).cloned();
            let needs = needs.collect();
            let edit = Edit::AddCable(Box::new(new));
            let change = Change::new(format!("row|{n}"), Group::New, "Cables", words(&a), about, edit);
            plan.changes.push(Change { needs, ..change });
        }
    }

    /// The design with the ports that this list names and it does not have, and the changes
    /// that make them by the ids of the ports.
    fn with_ports(&self, before: &Document, plan: &mut Plan) -> (Document, HashMap<Id, String>) {
        let (mut document, mut made) = (before.clone(), HashMap::new());
        let mut full = HashSet::new();
        let names = NameIndex::new(before.devices.iter());
        for row in &self.rows {
            for (device, port) in [(Field::Source, Field::SourcePort), (Field::Target, Field::TargetPort)] {
                let (Some(text), Some(name)) = (self.cell(row, device), self.short(row, port)) else {
                    continue;
                };
                let NameMatch::Found(found) = names.find(text) else { continue };
                let id = found.id.clone();
                let Some(device) = document.devices.get(id.as_str()).filter(|d| !full.contains(&d.id)) else {
                    continue;
                };
                if port_of(device, &name).is_some() {
                    continue;
                }
                if device.interfaces.len() >= limits::MAX_PORTS {
                    plan.notes
                        .add(format!("{} has as many ports as it can, so not all were made.", device.name));
                    full.insert(id);
                    continue;
                }
                let port = Interface::new(name.clone());
                let change = format!("port|{id}|{}", name.to_lowercase());
                let edit = Edit::AddPort { device: id.clone(), port: Box::new(port.clone()) };
                plan.changes.push(Change::new(
                    change.clone(),
                    Group::New,
                    &device.name,
                    name,
                    "New port".to_owned(),
                    edit,
                ));
                made.insert(port.id.clone(), change);
                document.devices.update(id.as_str(), |d| d.interfaces.push(port));
            }
        }
        (document, made)
    }

    /// One end of a cable: a device and a port in two columns, or both in one, as in
    /// "sw-01:Gi1/0/1".
    fn cable_end<'a>(
        &self,
        names: &'a NameIndex<'a>,
        row: &[String],
        device: Field,
        port: Field,
    ) -> Result<(&'a Device, &'a Interface), Lack> {
        let text = self.cell(row, device).ok_or("an end has no device")?;
        let found = |name: &str| match names.find(name) {
            NameMatch::Found(device) => Ok(device),
            NameMatch::Missing => Err(format!("there is no device called {}", tidy(name, 100))),
            NameMatch::Ambiguous(many) => Err(describe_ambiguous(name, many)),
        };
        if let Some(port) = self.cell(row, port) {
            let device = found(text)?;
            return port_of(device, port).map(|p| (device, p)).ok_or_else(|| Lack {
                why: format!("{} has no port {}", device.name, tidy(port, 60)),
                port: true,
            });
        }
        // Either name may have a colon in it, so every one is tried.
        for (at, _) in text.match_indices(':') {
            if let Ok(device) = found(&text[..at])
                && let Some(port) = port_of(device, &text[at + 1..])
            {
                return Ok((device, port));
            }
        }
        Err(format!("no port of {} is named", found(text)?.name).into())
    }

    fn vlan_or_blank(&self, row: &[String], n: usize, plan: &mut Plan, otherwise: &str) -> Option<i64> {
        let number = self.vlan_number(row, n, plan);
        number.map_err(|why| plan.notes.add(format!("{why}, so {otherwise}."))).ok().flatten()
    }

    /// The number, if a row has one, or what stands there instead.
    fn vlan_number(&self, row: &[String], n: usize, plan: &mut Plan) -> Result<Option<i64>, String> {
        let Some(text) = self.cell(row, Field::Vlan) else { return Ok(None) };
        let not_one = || format!("Row {n}: VLAN \"{}\" is not a number", tidy(text, 60));
        let number = vlan_number(text).ok_or_else(not_one)?;
        if !(1..=4094).contains(&number) {
            plan.notes.add(format!(
                "Row {n}: VLAN {number} is outside 1 to 4094. It is kept, but will be flagged."
            ));
        }
        Ok(Some(number))
    }

    fn plan_subnets(&self, document: &Document, plan: &mut Plan) {
        let key =
            |cidr: &str| Cidr::parse(cidr).map_or_else(|| cidr.trim().to_lowercase(), |c| c.to_string());
        let have: HashMap<String, &Subnet> = document.subnets.iter().map(|s| (key(&s.cidr), s)).collect();
        for (i, row) in self.rows.iter().enumerate() {
            let n = self.number(i);
            let Some(cidr) = self.short(row, Field::Cidr) else {
                plan.skip(format!("Row {n} has no range, so it was skipped."));
                continue;
            };
            if have.contains_key(&key(&cidr)) {
                plan.skip(format!("Row {n}: {cidr} is already in your design, so it was skipped."));
                continue;
            }
            let subnet = Subnet {
                name: self.short(row, Field::Name),
                gateway: self.short(row, Field::Gateway),
                vlan_id: self.vlan_or_blank(row, n, plan, &format!("{cidr} is added without one")),
                zone: self.short(row, Field::Zone),
                notes: self.cell(row, Field::Notes).and_then(long),
                ..Subnet::new(cidr.clone())
            };
            let about = [
                subnet.name.clone(),
                subnet.gateway.as_ref().map(|g| format!("gateway {g}")),
                subnet.vlan_id.map(|v| format!("VLAN {v}")),
            ];
            plan.changes.push(Change::new(
                format!("row|{n}"),
                Group::New,
                "Subnets",
                cidr,
                about.into_iter().flatten().collect::<Vec<_>>().join(" · "),
                Edit::AddSubnet(subnet),
            ));
        }
    }

    fn plan_vlans(&self, document: &Document, plan: &mut Plan) {
        let have: HashMap<i64, &Vlan> = document.vlans.iter().map(|v| (v.vlan_id, v)).collect();
        for (i, row) in self.rows.iter().enumerate() {
            let n = self.number(i);
            let number = match self.vlan_number(row, n, plan) {
                Ok(Some(number)) => number,
                Ok(None) => {
                    plan.skip(format!("Row {n} has no VLAN number, so it was skipped."));
                    continue;
                }
                Err(why) => {
                    plan.skip(format!("{why}, so the row was skipped."));
                    continue;
                }
            };
            let name = self.short(row, Field::Name);
            let id = format!("row|{n}");
            if let Some(old) = have.get(&number) {
                match name.filter(|name| !same_text(name, &old.name)) {
                    Some(name) => plan.changes.push(Change {
                        from: Some(old.name.clone()),
                        ..Change::new(
                            id,
                            Group::Conflict,
                            "VLANs",
                            format!("VLAN {number} name"),
                            name.clone(),
                            Edit::RenameVlan { id: old.id.clone(), name },
                        )
                    }),
                    None => {
                        plan.skip(format!(
                            "Row {n}: VLAN {number} is already in your design, so it was skipped."
                        ));
                    }
                }
                continue;
            }
            let vlan = Vlan {
                zone: self.short(row, Field::Zone),
                notes: self.cell(row, Field::Notes).and_then(long),
                ..Vlan::new(number, name.unwrap_or_else(|| format!("VLAN {number}")))
            };
            plan.changes.push(Change::new(
                id,
                Group::New,
                "VLANs",
                format!("VLAN {number}"),
                vlan.name.clone(),
                Edit::AddVlan(vlan),
            ));
        }
    }
}

/// Signs that names seldom have, and passwords often.
const ODD: [char; 10] = ['!', '$', '%', '&', '*', '?', '#', '=', '^', '~'];

/// Whether a word is mixed as passwords are, such as "Winter2026" and "blue-7788!".
fn is_like_password(word: &str) -> bool {
    let has = |is: fn(char) -> bool| word.chars().any(is);
    word.chars().count() >= 8
        && !has(char::is_whitespace)
        && has(char::is_alphabetic)
        && has(|c| c.is_ascii_digit())
        && (has(char::is_uppercase) && has(char::is_lowercase) || word.contains(ODD))
}

/// The number in "3", "3 pcs", "1,000" or "2.0". None in "1.5", "-3" or "two", and it is not
/// guessed at.
fn whole_number(text: &str) -> Option<usize> {
    let number = |c: char| c.is_ascii_digit() || "+-−–.,/".contains(c);
    let run = text.split(|c| !number(c)).find(|run| run.contains(|c: char| c.is_ascii_digit()))?;
    let run = run.trim_start_matches('+').trim_end_matches(['.', ',', '-', '–', '/']);
    let mut groups = run.split(',');
    let whole = match run.split_once(['.', ',']) {
        _ if groups.next().is_some_and(|first| (1..=3).contains(&first.len()))
            && run.contains(',')
            && groups.all(|group| group.len() == 3) =>
        {
            run.replace(',', "")
        }
        Some((whole, "0" | "00")) => whole.to_owned(),
        _ => run.to_owned(),
    };
    let all_digits = !whole.is_empty() && whole.bytes().all(|b| b.is_ascii_digit());
    // One with too many digits to hold asks for more than there can be.
    all_digits.then(|| whole.parse().unwrap_or(usize::MAX))
}

/// Says at each new device whether its name or address is in the design already, or stands in
/// the table twice. One whose name is there is left for the person to tick. An address alone
/// is not enough for that, as many sites use the same ones.
fn say_doubles(document: &Document, plan: &mut Plan) {
    let name_of = |device: &Device| Some(device.name.trim().to_lowercase());
    let address_of = |device: &Device| host_of(device.management_ip.as_deref()?);
    let own_names: HashSet<_> = document.devices.iter().filter_map(name_of).collect();
    let own_addresses: HashSet<_> = document
        .devices
        .iter()
        .flat_map(|d| d.interfaces.iter().filter_map(|p| p.ip.as_deref()).chain(d.management_ip.as_deref()))
        .filter_map(host_of)
        .collect();
    let (mut names, mut addresses) = (HashMap::new(), HashMap::new());
    let keys: Vec<_> = (plan.changes.iter())
        .map(|change| match change.edits.first() {
            Some(Edit::AddDevice(device)) => (name_of(device), address_of(device)),
            _ => (None, None),
        })
        .collect();
    for (name, address) in &keys {
        *names.entry(name.as_ref()).or_insert(0) += 1;
        *addresses.entry(address.as_ref()).or_insert(0) += 1;
    }
    let mut known = 0;
    for (change, (name, address)) in plan.changes.iter_mut().zip(&keys) {
        let there =
            |key: &Option<String>, own: &HashSet<String>| key.as_ref().is_some_and(|k| own.contains(k));
        let twice = |key: &Option<String>, all: &HashMap<Option<&String>, i32>| {
            key.is_some() && all.get(&key.as_ref()).is_some_and(|n| *n > 1)
        };
        let words = match (there(name, &own_names), there(address, &own_addresses)) {
            (true, true) => "Already in your design",
            (true, false) => "Name is in your design",
            (false, true) => "Address is in your design",
            _ => match (twice(name, &names), twice(address, &addresses)) {
                (true, true) => "Twice in the table",
                (true, false) => "Name is twice in the table",
                (false, true) => "Address is twice in the table",
                _ => continue,
            },
        };
        change.about = Some(words.into());
        if there(name, &own_names) {
            (change.group, change.on) = (Group::Conflict, false);
            known += 1;
        }
    }
    if known > 0 {
        plan.notes.add(format!(
            "{} already in your design. Tick what is to be added as a second device.",
            count(known, "of these names is", "of these names are")
        ));
    }
    let repeated = names.iter().filter(|(name, n)| name.is_some() && **n > 1).count();
    if repeated > 0 {
        plan.notes.add(format!(
            "{} more than once in the table. Each row becomes a device of its own.",
            count(repeated, "name stands", "names stand")
        ));
    }
}

/// Why an end of a cable is not in the design.
struct Lack {
    why: String,
    /// The device is there, and only the port is not.
    port: bool,
}

impl From<String> for Lack {
    fn from(why: String) -> Self {
        Self { why, port: false }
    }
}

impl From<&str> for Lack {
    fn from(why: &str) -> Self {
        why.to_owned().into()
    }
}

/// A port of a device by its name, however it is shortened.
fn port_of<'a>(device: &'a Device, name: &str) -> Option<&'a Interface> {
    let key = iface::key(name);
    let own = device.interfaces.iter().find(|p| same_text(&p.name, name));
    own.or_else(|| device.interfaces.iter().find(|p| !key.is_empty() && iface::key(&p.name) == key))
}

pub(crate) fn too_many_devices() -> String {
    format!("Only the first {} are brought in.", count(limits::MAX_DEVICES, "device", "devices"))
}

/// Why a link's ends do not both name one device.
fn unresolved(ends: &[(String, NameMatch<'_>); 2]) -> String {
    let missing: Vec<&str> =
        ends.iter().filter(|(_, m)| matches!(m, NameMatch::Missing)).map(|(name, _)| name.as_str()).collect();
    let mut problems = Vec::new();
    if !missing.is_empty() {
        problems.push(format!("there is no device called {}", missing.join(" or ")));
    }
    let mut advice = "";
    for (name, found) in ends {
        if let NameMatch::Ambiguous(matches) = found {
            problems.push(describe_ambiguous(name, matches));
            advice = " Give those devices different names and try again.";
        }
    }
    format!("{}, so the link was skipped.{advice}", problems.join(", and "))
}

fn unit_of(text: &str) -> Option<LengthUnit> {
    match text.trim().to_lowercase().as_str() {
        "m" | "metre" | "metres" | "meter" | "meters" => Some(LengthUnit::Metres),
        "ft" | "foot" | "feet" | "\'" => Some(LengthUnit::Feet),
        _ => None,
    }
}

/// "3", "3 m", "2,5 m", "10ft" or "50 cm" in feet.
fn length_ft(text: &str, unit: LengthUnit) -> Option<f64> {
    let text = text.trim().replace(',', ".");
    let end = text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len());
    let number: f64 = text[..end].parse().ok()?;
    let (number, unit) = match text[end..].trim() {
        "" => (number, unit),
        "cm" => (number / 100., LengthUnit::Metres),
        "in" | "\"" => (number / 12., LengthUnit::Feet),
        other => (number, unit_of(other)?),
    };
    Some(unit.to_feet(number)).filter(|feet| *feet > 0. && *feet < 1e6)
}

/// "#2563eb", "2563eb" or a colour by its name.
fn colour(text: &str) -> Option<String> {
    let hex = text.trim().trim_start_matches('#').to_lowercase();
    if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Some(format!("#{hex}"));
    }
    let named = [
        ("blue", "#2563eb"),
        ("aqua", "#06b6d4"),
        ("green", "#059669"),
        ("yellow", "#eab308"),
        ("orange", "#ea580c"),
        ("red", "#dc2626"),
        ("purple", "#9333ea"),
        ("violet", "#9333ea"),
        ("grey", "#737373"),
        ("gray", "#737373"),
        ("white", "#e5e5e5"),
        ("black", "#262626"),
    ];
    named.iter().find(|(name, _)| *name == hex).map(|(_, value)| (*value).to_owned())
}

/// A port as another program lists it: name, connector, speed, VLAN, side and notes. `None`
/// for one that no cable goes into.
pub(crate) fn port_of_words([name, connector, speed, vlan, side, notes]: &[String; 6]) -> Option<Interface> {
    if VIRTUAL.iter().any(|word| same_text(word, connector)) {
        return None;
    }
    let found = said(connector);
    let mut port = Interface::new(short(name)?);
    port.kind = found.as_ref().and_then(|s| s.kind.clone()).or_else(|| short(connector));
    port.module = found.and_then(|s| s.module.map(str::to_owned));
    port.speed = short(speed).map(|s| speed_of(&s));
    port.vlan = vlan_number(vlan).and_then(|v| u16::try_from(v).ok()).filter(|v| (1..=4094).contains(v));
    port.side = (side == "rear").then_some(Face::Rear);
    port.notes = long(notes);
    Some(port)
}

/// Kinds of port that no cable goes into.
const VIRTUAL: [&str; 3] = ["virtual", "bridge", "lag"];

/// A speed in the words of a port. NetBox has it in kilobits, as a plain number.
fn speed_of(text: &str) -> String {
    match text.parse::<u64>() {
        Ok(kbps) if kbps >= 1_000_000 => format!("{}G", kbps as f64 / 1e6),
        _ => iface::normalize_speed(text).unwrap_or_else(|| text.to_owned()),
    }
}

/// Plain digits only: "1e1", "0x10" and "10.5" are not VLAN numbers.
fn vlan_number(text: &str) -> Option<i64> {
    (text.bytes().all(|b| b.is_ascii_digit()) && text.len() < 16).then(|| text.parse().ok()).flatten()
}

/// Whether the first line looks like headings of a table.
pub(crate) fn looks_like_table(text: &str) -> bool {
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or_default();
    let has_title = || {
        let mut lines = text.lines().filter(|l| !l.trim().is_empty()).skip(1).take(HEAD);
        lines.any(|l| l.contains([',', ';', '\t'])) && Table::read(text).is_ok_and(|t| t.heading_row() > 0)
    };
    !text.contains('\0') && (line.contains([',', ';', '\t']) || has_title())
}

/// So many rows at the top may hold the headings, below a title and a date.
const HEAD: usize = 20;
/// One more than the limit, to know whether anything was left out.
pub(crate) const MOST_READ: usize = limits::MAX_ROWS + 1 + HEAD;

fn is_blank(row: &[String]) -> bool {
    row.iter().all(|c| c.trim().is_empty())
}

/// How many cells of a row are the name of a column that some table has.
fn known_headings(row: &[String]) -> usize {
    let is_known = |cell: &&String| {
        let key = heading_key(cell);
        let of = |kind: &TableKind| kind.headings().iter().any(|(_, names)| names.contains(&key.as_str()));
        let known = PLACES.iter().chain(&ITEMS);
        !key.is_empty() && (known.into_iter().any(|k| *k == key) || TableKind::ALL.iter().any(of))
    };
    row.iter().take(limits::MAX_COLUMNS).filter(is_known).count()
}

/// Whether a row says the same as the headings, as where a page of paper begins.
pub(crate) fn heading_row_is(row: &[String], headings: &[String]) -> bool {
    let keys =
        |row: &[String]| row.iter().map(|c| heading_key(c)).filter(|k| !k.is_empty()).collect::<Vec<_>>();
    keys(row) == keys(headings)
}

/// Whether a row names all the columns that its kind of table cannot do without.
fn names_enough(row: &[String]) -> bool {
    let kind = TableKind::detect(row);
    let columns = guess_columns(kind, row);
    kind.required().iter().all(|f| columns.contains_key(f))
}

/// The row with the headings: the first, unless one below it is much more like them.
fn heading_row(rows: &[Vec<String>]) -> usize {
    let Some(top) = rows.first() else { return 0 };
    let least = if names_enough(top) { known_headings(top) + 2 } else { 2 };
    let better = rows.iter().enumerate().take(HEAD).skip(1);
    // Of several that are as good the first one wins, as the rest are rows of the table.
    let best = better
        .map(|(i, row)| (known_headings(row), i))
        .filter(|(count, i)| *count >= least && names_enough(&rows[*i]))
        .max_by_key(|(count, i)| (*count, usize::MAX - i));
    if let Some((_, row)) = best {
        return row;
    }
    // Lists often have their name above the headings, whatever those are called.
    let filled = |row: &Vec<String>| row.iter().filter(|c| !c.trim().is_empty()).count();
    let title = |row: &Vec<String>| filled(row) == 1 && known_headings(row) == 0;
    match rows.iter().take(HEAD).position(|row| !title(row)) {
        Some(at) if filled(&rows[at]) > 1 => at,
        _ => 0,
    }
}

fn detect_delimiter(text: &str) -> char {
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or_default();
    let mut counts = [(',', 0), (';', 0), ('\t', 0)];
    let mut quoted = false;
    for c in line.chars() {
        quoted ^= c == '"';
        if let Some((_, n)) = counts.iter_mut().find(|(d, _)| !quoted && *d == c) {
            *n += 1;
        }
    }
    // The first of equals wins, so a single column reads as comma separated.
    counts.into_iter().rev().max_by_key(|(_, n)| *n).map_or(',', |(d, _)| d)
}

/// Rows of cells, after the number that each has in its sheet.
pub(crate) type Cells = (Vec<usize>, Vec<Vec<String>>);

/// Splits text into rows of cells, leaving out blank rows. Follows RFC 4180, and
/// is forgiving about quotes in odd places.
fn split_cells(text: &str, delimiter: char, max_rows: usize) -> Cells {
    let mut rows = Vec::new();
    let (mut numbers, mut number) = (Vec::new(), 0);
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    // Longer than any field we store, so a stray quote cannot double the file in memory.
    let max_cell = limits::MAX_TEXT * 4;

    let end_cell = |row: &mut Vec<String>, cell: &mut String| {
        if row.len() < limits::MAX_COLUMNS {
            row.push(std::mem::take(cell));
        } else {
            cell.clear();
        }
    };
    let mut end_row = |rows: &mut Vec<Vec<String>>, row: &mut Vec<String>| {
        let row = std::mem::take(row);
        number += 1;
        if !is_blank(&row) {
            rows.push(row);
            numbers.push(number);
        }
    };
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' => quoted = !quoted,
            '\n' if !quoted => {
                end_cell(&mut row, &mut cell);
                end_row(&mut rows, &mut row);
                if rows.len() >= max_rows {
                    return (numbers, rows);
                }
            }
            '\r' if !quoted => {}
            c if c == delimiter && !quoted => end_cell(&mut row, &mut cell),
            c if cell.len() < max_cell => cell.push(c),
            _ => {}
        }
    }
    end_cell(&mut row, &mut cell);
    end_row(&mut rows, &mut row);
    (numbers, rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview::{Preview, Source};

    fn cells(text: &str) -> Vec<Vec<String>> {
        split_cells(text, detect_delimiter(text), 100).1
    }

    #[test]
    fn quotes_commas_and_line_breaks_inside_cells_survive() {
        assert_eq!(cells("a,b\r\nR1,\"core, primary\"\r\n"), [["a", "b"], ["R1", "core, primary"]]);
        assert_eq!(cells("a,b\nR1,\"say \"\"hi\"\"\"")[1][1], "say \"hi\"");
        assert_eq!(cells("a,b\nR1,\"line1\nline2\"")[1][1], "line1\nline2");
        assert_eq!(cells("a\n\nR1\n\n"), [["a"], ["R1"]]);
        assert!(cells("").is_empty());
    }

    #[test]
    fn what_our_own_lists_guard_is_read_as_it_was() {
        for notes in ["x;=1+1;", "to do:\n- label it\n=1", "-5", "'=1", "it's; 'fine'"] {
            let guarded = nexmap_model::guard_cell(notes).replace('"', "\"\"");
            let table = Table::read(&format!("name,notes\n'=core,\"{guarded}\"\n")).unwrap();
            assert_eq!(table.rows(), [["=core", notes]]);
        }
    }

    #[test]
    fn the_delimiter_is_the_one_used_most_outside_quotes() {
        assert_eq!(detect_delimiter("a;b;c\n1,2,3,4,5"), ';');
        assert_eq!(detect_delimiter("\n a\tb"), '\t');
        assert_eq!(detect_delimiter("\"a,b,c\";d"), ';');
        assert_eq!(detect_delimiter("a"), ',');
    }

    #[test]
    fn headings_decide_what_a_table_holds() {
        let kind = |h: &str| TableKind::detect(&h.split(',').map(str::to_owned).collect::<Vec<_>>());
        assert_eq!(kind("cidr,gateway,vlan_id"), TableKind::Subnets);
        assert_eq!(kind("VLAN ID,Name,Zone"), TableKind::Vlans);
        assert_eq!(kind("source,target,bandwidth"), TableKind::Links);
        assert_eq!(kind("name,type,ip"), TableKind::Devices);
        assert_eq!(kind("name,vlan,ip"), TableKind::Devices);
    }

    #[test]
    fn columns_are_matched_by_the_names_people_use() {
        let columns =
            |h: &str| guess_columns(TableKind::Devices, &h.split(',').map(str::to_owned).collect::<Vec<_>>());
        let c = columns("Name,Device Type,Management IP, Notes ");
        assert_eq!(
            (c[&Field::Name], c[&Field::Type], c[&Field::ManagementIp], c[&Field::Notes]),
            (0, 1, 2, 3)
        );
        assert!(!c.contains_key(&Field::Vendor));
        assert_eq!(columns("Hostname,Model #")[&Field::Model], 1);
    }

    #[test]
    fn only_plain_digits_are_vlan_numbers() {
        assert_eq!(vlan_number("10"), Some(10));
        for bad in ["VLAN-ten", "n/a", "10.5", "1e1", "0x10", "-5", "99999999999999999999"] {
            assert_eq!(vlan_number(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_list_of_parts_names_its_items_and_how_many() {
        let names = |text: &str| -> Vec<String> {
            let plan = Table::read(text).unwrap().plan(&Document::new("Test"));
            let edits = plan.changes.iter().flat_map(|c| &c.edits);
            edits
                .filter_map(|e| match e {
                    Edit::AddDevice(d) => Some(format!("{} {}", d.name, d.device_type.as_str())),
                    _ => None,
                })
                .collect()
        };
        let many = ["Server 1 server", "Server 2 server", "Edge box generic"];
        assert_eq!(names("Item\tQty\nServer\t2\nEdge box\t1\n"), many);
        // The words of a pasted parts list are known here too.
        assert_eq!(names("Item,Qty\nCore switch,1\n"), ["Core switch switch"]);
        assert_eq!(names("Name,Type\ncs-1,Core switch\n"), ["cs-1 switch"]);
        assert_eq!(names("Qty,Description\n2 pcs,Server\n,Edge box\nx,\n"), many);
        // The number of the line is no name.
        assert_eq!(names("Item;Description;Qty\n1;Server;2\n2.;Edge box;1\n"), many);
        // A name comes first, and none of an item is none.
        assert_eq!(names("Item,Name,Qty\n7,sw-1,1\n8,sw-2,0\n"), ["sw-1 generic"]);
        let table = Table::read("Item,Notes\nServer,by the door\n").unwrap();
        assert_eq!((table.missing_column(), table.unused_columns()), (None, Vec::new()));
    }

    #[test]
    fn whoever_uses_a_device_is_its_owner() {
        let owner = |head: &str| {
            let table = Table::read(&format!("Name,{head}\nsw-1,Kim,x\n")).unwrap();
            table.column(Field::Owner).map(|c| table.headings()[c].clone())
        };
        for head in ["Used by,Ext", "User,Ext", "Assigned to,Ext", "Person,Ext", "Owner,User"] {
            assert_eq!(owner(head).as_deref(), head.split(',').next(), "{head}");
        }
        assert_eq!(owner("User,Password"), None, "a name to sign in with");
        for head in ["User,Pass", "User,PIN", "User,Passwort", "User,Login"] {
            assert_eq!(owner(head), None, "{head}");
        }
        // The next best is taken instead.
        assert_eq!(owner("User,Password,Assigned to").as_deref(), Some("Assigned to"));
    }

    /// The headings of the lists that other programs export, by their public documentation.
    #[test]
    fn the_lists_of_other_programs_are_known() {
        let read = |text: &str| {
            let table = Table::read(text).unwrap();
            assert_eq!(table.kind(), TableKind::Devices, "{text}");
            let plan = table.plan(&Document::new("Test"));
            let device = plan.changes.iter().flat_map(|c| &c.edits).find_map(|e| match e {
                Edit::AddDevice(d) => Some((**d).clone()),
                _ => None,
            });
            device.unwrap()
        };
        let some = |text: &str| Some(text.to_owned());
        let d = read(
            "Name,Status,Tenant,Site,Location,Rack,Role,Manufacturer,Type,IP Address\n\
             sw-1,Active,,HQ,,R1,Switch,Northwind,N2400,10.20.0.2/24\n",
        );
        assert_eq!(
            (d.device_type, d.model, d.management_ip),
            (DeviceType::Switch, some("N2400"), some("10.20.0.2/24"))
        );
        let d = read("name,role,manufacturer,device_type,serial,site\nsw-1,Switch,Northwind,N2400,X1,HQ\n");
        assert_eq!((d.device_type, d.model, d.serial), (DeviceType::Switch, some("N2400"), some("X1")));
        // Snipe-IT has the address of the building too.
        let d = read(
            "Asset Name,Asset Tag,Model,Model No.,Serial,Address,Checked Out To,IP Address\n\
             pc-1,A-1,T1,T-1,X1,12 High Street,Kim,10.20.0.9\n",
        );
        assert_eq!((d.name.as_str(), d.owner, d.management_ip), ("pc-1", some("Kim"), some("10.20.0.9")));
        let d = read("Asset Name,Address\npc-1,12 High Street\n");
        assert_eq!(d.management_ip, None);
        let d = read(
            "Name,Status,Manufacturer,Serial number,Type,Model,Inventory number\npc-1,,Contoso,X1,Laptop,T1,I-1\n",
        );
        assert_eq!((d.device_type, d.serial, d.asset_tag), (DeviceType::Laptop, some("X1"), some("I-1")));
        let d = read(
            "AssetName,AssetType,IPAddress,Manufacturer,Model,Serialnumber\nsw-1,Switch,10.20.0.2,Northwind,N2400,X1\n",
        );
        assert_eq!((d.name.as_str(), d.management_ip, d.serial), ("sw-1", some("10.20.0.2"), some("X1")));
        let d = read("ID,Device,Host,Group,Probe\n2001,sw-1,10.20.0.2,Core,Local probe\n");
        assert_eq!((d.name.as_str(), d.management_ip), ("sw-1", some("10.20.0.2")));
        // The host of a virtual machine is no address.
        assert_eq!(read("Name,Host,Model\nvm-1,big-box,none\n").management_ip, None);
        assert_eq!(read("Name,Hostname,Model\nsw-1,sw-1.example,N2400\n").name, "sw-1");
    }

    #[test]
    fn an_address_goes_by_many_names() {
        for head in [
            "Mgmt address",
            "Mgmt IP",
            "Mgmt. IP",
            "Management address",
            "Management IP address",
            "IP-Adresse",
            "IP address",
            "IPv4",
            "IP",
            "Address",
            "Adresse IP",
        ] {
            let table = Table::read(&format!("Name,VLAN,{head}\nsw-1,10,10.20.0.2\n")).unwrap();
            let column =
                guess_columns(TableKind::Devices, table.headings()).get(&Field::ManagementIp).copied();
            assert_eq!(column, Some(2), "{head}");
        }
        // The one for management comes first, wherever it stands.
        let table = Table::read("Name,IP address,Mgmt address\nsw-1,10.1.0.2,10.20.0.2\n").unwrap();
        assert_eq!(table.column(Field::ManagementIp), Some(2));
    }

    /// No password and no name to sign in with comes in as somebody's name or as a note.
    #[test]
    fn a_password_and_who_signs_in_stay_out() {
        for text in [
            "Name,User,Password,Notes\nnas-1,backupsvc,Hunter-7788!,by the door\n",
            "Name;User;Pass;Notes\nnas-1;backupsvc;Hunter-7788!;by the door\n",
            "Name,User,Kennwort,Bemerkung\nnas-1,backupsvc,Hunter-7788!,x\n",
            "Access list,,,\nName,Person,User,PW\nnas-1,Kim,backupsvc,Hunter-7788!\n",
            "Name,User,Remarks\nnas-1,admin / Hunter-7788!,by the door\n",
            "Name,User,Remarks\nnas-1,root,password: Hunter-7788!\n",
            "Name,Used by,Notes\nnas-1,Kim,login backupsvc password Hunter-7788!\n",
            "Name,Used by\nnas-1,backupsvc / Hunter-7788!\n",
            "Name,Assigned to\nnas-1,backupsvc:Hunter-7788!\n",
            "Name,User,Code\nnas-1,backupsvc,Hunter-7788!\n",
            "Name,User,\nnas-1,backupsvc,Hunter-7788!\n",
        ] {
            let table = Table::read(text).unwrap();
            let document = Document::new("Test");
            let preview = Preview::new(crate::Format::Table, Source::Table(table), &document);
            let mut after = document.clone();
            preview.apply(&mut after);
            let d = after.devices.iter().next().unwrap();
            // Its ids are drawn at random.
            let said = [&d.id, &d.layer_id].iter().fold(format!("{d:?}"), |s, id| s.replace(id.as_str(), ""));
            assert!(!said.contains("7788"), "{text}");
            assert!(!d.owner.as_deref().unwrap_or_default().contains("svc"), "{text}");
            assert!(d.owner.as_deref().is_none_or(|owner| owner == "Kim"), "{text}");
        }
        for owner in ["Kim", "IT / Helpdesk", "Kim Berg, room 12", "NORTH/kim.berg01", "Team 2026"] {
            let table = Table::read(&format!("Name;User;OS\npc-1;{owner};Windows11Pro\n")).unwrap();
            let mut plan = Plan::default();
            assert_eq!(table.owner(&table.rows()[0], 2, &mut plan).as_deref(), Some(owner));
        }
    }

    #[test]
    fn a_quantity_is_a_whole_number_or_is_said_to_be_none() {
        for (text, number) in [
            ("3", 3),
            ("2 pcs", 2),
            ("x2", 2),
            ("2.", 2),
            ("2,00", 2),
            ("1,000", 1000),
            ("+4", 4),
            ("99999999999999999999999", usize::MAX),
        ] {
            assert_eq!(whole_number(text), Some(number), "{text}");
        }
        for text in ["1.5", "1,5", "-3", "−3", "two", "1/2", "3-4", "?", ".5", "1.000"] {
            assert_eq!(whole_number(text), None, "{text}");
        }
        let table = "Item,Qty\nServer,1.5\nSwitch,-3\nRouter,two\nCamera,0\nLaptop,250\nPrinter,2\nNAS,\n";
        let document = Document::new("Test");
        let preview =
            Preview::new(crate::Format::Table, Source::Table(Table::read(table).unwrap()), &document);
        let said = |label: &str| preview.changes.iter().find(|c| c.label == label).unwrap().amount.as_deref();
        assert_eq!(said("Server"), Some("1.5 is not a whole number, one is added"));
        assert_eq!(said("Switch"), Some("-3 is not a whole number, one is added"));
        assert_eq!(said("Router"), Some("two is not a whole number, one is added"));
        assert_eq!((said("Printer 2"), said("NAS")), (None, None));
        assert_eq!(
            (preview.amounts, preview.left_out.as_slice()),
            (5, ["Row 5 asks for 0 of Camera, so it was skipped.".to_owned()].as_slice())
        );
        assert_eq!(
            preview.notes,
            [
                "Row 2: \"1.5\" is not a whole number, so one Server is added.",
                "Row 3: \"-3\" is not a whole number, so one Switch is added.",
                "Row 4: \"two\" is not a whole number, so one Router is added.",
                "Row 6 asks for 250 of Laptop, and 100 are added.",
            ]
        );
        // As many in the design as the preview says, each with an id and a place of its own.
        let mut after = document.clone();
        let applied = preview.apply(&mut after);
        assert_eq!((preview.totals().devices, applied.devices.len(), after.devices.len()), (106, 106, 106));
        let places: HashSet<_> = after.devices.iter().map(|d| (d.x as i64, d.y as i64)).collect();
        assert_eq!(places.len(), 106);
    }

    /// Lists often have their name, a date and an empty line above the headings.
    #[test]
    fn the_headings_are_found_below_a_title() {
        let head = "Asset Tag;Hostname;Category;IP Address;Building\n";
        let rows = "A-1;core;Switch;10.0.0.2;Main\nA-2;edge;Firewall;10.0.0.1;Main\n";
        for (above, row) in [
            ("", 0),
            ("Asset export\n", 1),
            ("Asset export;;;;\nMade with a tool v4.2;12.11.2026;;;\n;;;;\n", 2),
            ("Asset export, all of it\nMade on 12.11.2026\n\n", 2),
            ("Name: HQ;;;;\nDate;12.11.2026;;;\n", 2),
        ] {
            let table = Table::read(&format!("{above}{head}{rows}")).unwrap();
            assert_eq!((table.heading_row(), table.delimiter()), (row, ';'), "{above:?}");
            assert_eq!((table.headings()[1].as_str(), table.rows().len()), ("Hostname", 2));
            assert_eq!((table.kind(), table.missing_column()), (TableKind::Devices, None));
            assert_eq!(table.first_rows().len(), row + 3);
        }
        // Headings that are there are not left for a row that has the names of columns in it.
        for text in ["name,type,notes\nswitch,port,model\n", "name\nport\nvlan\n", "Gerät;Typ\nsw;switch\n"]
        {
            assert_eq!(Table::read(text).unwrap().heading_row(), 0, "{text}");
        }
        // Unknown headings below a title are found by their number.
        assert_eq!(Table::read("Our list\nGerät;Typ;Ort\nsw;x;y\n").unwrap().heading_row(), 1);
        // Another row can be chosen, and the first choice again.
        let mut table = Table::read(&format!("Asset export\n{head}{rows}")).unwrap();
        let before = (table.headings().to_vec(), table.rows().to_vec());
        table.set_heading_row(0);
        assert_eq!((table.headings()[0].as_str(), table.rows().len()), ("Asset export", 3));
        table.set_heading_row(99);
        assert_eq!(table.heading_row(), 0);
        table.set_heading_row(1);
        assert_eq!((table.headings().to_vec(), table.rows().to_vec()), before);
    }
}
