//! What can be exported, the choices each kind has, and making it. Nothing here
//! touches the interface, so all of it runs on another thread.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    sync::Arc,
};

use gpui_kit::{Image, ImageFormat, SharedString};
use jiff::{Timestamp, tz::TimeZone};
use nexmap_art::Icon;
use nexmap_engine::{
    LengthUnit,
    topology::{Belongs, display_name},
};
use nexmap_export::{
    Export, Stamp,
    config::{self, Configs, Fit, Syntax},
    csv::{self, Group},
    diagram::{self, DiagramOptions, Scope},
    document::{self, Outline},
    file_name,
    floors::{self, FloorOptions},
    labels::{self, CustomSheet, Fields, Job, JobOptions, LabelScope, Sheet, Stock, Style},
    layers,
    logo::Mark,
    onesheet::{self, SheetOptions},
    package::{self, PackageOptions},
    pages::{self, PageInfo, Pages, PdfOptions},
    racks::{self, ElevationOptions},
    services::{self, PlanOptions},
    sheet::{Page, Paper},
    viewer,
};
use nexmap_model::{Care, Document, Id, Logos, Projection, Service, Spot, SpotKind, to_json};
use nexmap_plan::{
    colour::ColourBy,
    redact::{Dropped, RedactOptions, Redacted, Unknown, redact},
};
use nexmap_rack::{
    Fleet,
    buying::There,
    joining::Colours,
    kinds::{self, Kinds},
    schedules::Scope as RackScope,
};
use nexmap_running::plan::Arranged;

use super::{rooms::Rooms, save::count};

/// Something a person can take away.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Diagram,
    RackDrawing,
    Pdf,
    Viewer,
    Documentation,
    InstallPacket,
    Inventory,
    Links,
    Ports,
    Rules,
    Cables,
    PowerCords,
    PowerStrips,
    PartsList,
    Configs,
    Labels,
    Package,
    SafeCopy,
    /// The plan of what runs, as a picture or a PDF.
    Plan,
    /// Where things stand, floor by floor.
    Floor,
    Services,
    /// The whole design as one page, or a few.
    Sheet,
    /// The list that can be typed in again.
    TypedList,
}

/// Kinds by what a person is after.
pub const GROUPS: [(&str, &[Kind]); 5] = [
    ("Picture", &[Kind::Diagram, Kind::RackDrawing, Kind::Plan, Kind::Floor]),
    ("Document", &[Kind::Sheet, Kind::Pdf, Kind::Viewer, Kind::Documentation, Kind::InstallPacket]),
    (
        "Data",
        &[
            Kind::Inventory,
            Kind::Links,
            Kind::Ports,
            Kind::Rules,
            Kind::Cables,
            Kind::PowerCords,
            Kind::PowerStrips,
            Kind::PartsList,
            Kind::Services,
            Kind::TypedList,
        ],
    ),
    ("For the gear", &[Kind::Configs, Kind::Labels]),
    ("Whole project", &[Kind::Package, Kind::SafeCopy]),
];

impl Kind {
    pub fn all() -> impl Iterator<Item = Self> {
        GROUPS.iter().flat_map(|(_, kinds)| kinds.iter().copied())
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Diagram => "Diagram",
            Self::RackDrawing => "Rack drawing",
            Self::Pdf => "PDF",
            Self::Viewer => "Interactive page",
            Self::Documentation => "Documentation",
            Self::InstallPacket => "Install packet",
            Self::Inventory => "Devices",
            Self::Links => "Links",
            Self::Ports => "Ports",
            Self::Rules => "Rules",
            Self::Cables => "Cables",
            Self::PowerCords => "Power cords",
            Self::PowerStrips => "Power strips",
            Self::PartsList => "Parts list",
            Self::Configs => "Device configs",
            Self::Labels => "Labels",
            Self::Package => "Handoff package",
            Self::SafeCopy => "Safe copy",
            Self::Plan => crate::running::name(),
            Self::Floor => "Floor plan",
            Self::Services => "Services",
            Self::Sheet => "Sheet",
            Self::TypedList => "Typed list",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::Diagram => "A picture for a document, chat or slide.",
            Self::RackDrawing => "Every rack from the front and the back.",
            Self::Pdf => "For printing or sending. A large design spreads over readable sheets.",
            Self::Viewer => "One web page anyone can open, pan and zoom. It works offline.",
            Self::Documentation => "The design in writing: inventory, addresses, ports, racks and findings.",
            Self::InstallPacket => "The rack drawing with every cable, power cord and outlet.",
            Self::Inventory => "Every device, for a spreadsheet.",
            Self::Links => "Every connection, for a spreadsheet.",
            Self::Ports => "Every port with its connector and module, for a spreadsheet.",
            Self::Rules => "Your declared rules, whether each holds, and what breaks it.",
            Self::Cables => "Every patch cable with both ends, colour, label and length.",
            Self::PowerCords => "Which device plugs into which outlet.",
            Self::PowerStrips => "The load on every power strip and UPS.",
            Self::PartsList => "What to order, one row for each make and model.",
            Self::Configs => "A starting point for each device. Review every line before you use it.",
            Self::Labels => "For cables, devices and patch panels, on sheets or tape.",
            Self::Package => "Everything about the project in one ZIP.",
            Self::SafeCopy => "The same design without its identity, to share with a vendor or a forum.",
            Self::Plan => "What runs where, and what it needs, as a picture or for printing.",
            Self::Floor => "Where things stand, with a scale bar and a legend. A PDF can hold every floor.",
            Self::Sheet => {
                "The whole design on one page, for somebody who has never seen it. A large one has more pages."
            }
            Self::Services => "Every service with all that is written down about it, for a spreadsheet.",
            Self::TypedList => "The whole network as a list to read, to change and to type in again.",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Diagram => Icon::Image,
            Self::RackDrawing => Icon::Rack,
            Self::Pdf => Icon::File,
            Self::Viewer => Icon::ZoomIn,
            Self::Documentation => Icon::Docs,
            Self::InstallPacket => Icon::Tasks,
            Self::Inventory => Icon::Inventory,
            Self::Links => Icon::Link,
            Self::Ports => Icon::Port,
            Self::Rules => Icon::Rule,
            Self::Cables => Icon::Cable,
            Self::PowerCords => Icon::Power,
            Self::PowerStrips => Icon::Ups,
            Self::PartsList => Icon::Table,
            Self::Configs => Icon::Terminal,
            Self::Labels => Icon::QrLabel,
            Self::Package => Icon::Archive,
            Self::SafeCopy => Icon::Redact,
            Self::Plan => Icon::Isometric,
            Self::Floor => Icon::Location,
            Self::Services => Icon::Server,
            Self::Sheet => Icon::Docs,
            Self::TypedList => Icon::Keyboard,
        }
    }

    /// Which parts of a design it can be cut down to.
    pub fn reach(self) -> Cut {
        match self {
            Self::Diagram
            | Self::Pdf
            | Self::Viewer
            | Self::Inventory
            | Self::Links
            | Self::Ports
            | Self::Labels => Cut::Anything,
            Self::RackDrawing
            | Self::InstallPacket
            | Self::Cables
            | Self::PowerCords
            | Self::PowerStrips
            | Self::PartsList => Cut::Racks,
            Self::Documentation
            | Self::Rules
            | Self::Configs
            | Self::Package
            | Self::SafeCopy
            | Self::Plan
            | Self::Floor
            | Self::Sheet
            | Self::TypedList
            | Self::Services => Cut::Whole,
        }
    }

    /// Whether it is offered for this design. What runs on the machines is a thing of its
    /// own, and stays out of the way of those who have written none of it down.
    pub fn is_for(self, design: &Document) -> bool {
        match self {
            Self::Plan | Self::Services => !design.services.is_empty(),
            Self::Floor => !design.floor_plans.is_empty(),
            Self::Sheet | Self::TypedList => !onesheet::is_empty(design),
            _ => true,
        }
    }

    /// The columns of a list that can be left out, by what they say in this one.
    pub fn columns(self) -> &'static [(Group, &'static str)] {
        match self {
            Self::Inventory => &[
                (Group::People, "Owners"),
                (Group::Purchase, "Serial numbers, asset tags, warranty"),
                (Group::Notes, "Notes"),
            ],
            Self::Ports | Self::Cables => &[(Group::Notes, "Notes")],
            Self::Links => &[(Group::Purchase, "Circuit numbers")],
            Self::Services => &[(Group::People, "Who looks after it"), (Group::Notes, "Notes")],
            Self::PartsList => &[(Group::Purchase, "Prices")],
            _ => &[],
        }
    }

    /// Whether what somebody noted about a thing can be in it. A picture, a list of links or
    /// cords and one of what to buy have names and types and no notes.
    pub fn holds_notes(self) -> bool {
        !matches!(
            self,
            Self::Diagram
                | Self::RackDrawing
                | Self::Floor
                | Self::Links
                | Self::PartsList
                | Self::PowerCords
                | Self::PowerStrips
                | Self::Labels
        )
    }

    /// Whether the diagram is in it, by itself or beside other things.
    pub fn draws_diagram(self) -> bool {
        matches!(self, Self::Diagram | Self::Pdf | Self::Viewer | Self::Documentation | Self::Package)
    }

    pub fn needs_racks(self) -> bool {
        self.reach() == Cut::Racks || self == Self::Labels
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    Whole,
    Racks,
    Anything,
}

/// How much of the design to take.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Reach {
    #[default]
    All,
    Selection,
    Rack(Id),
    /// One place with all that is in it, or the racks that have none.
    Area(Option<Id>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picture {
    Png,
    Jpg,
    Svg,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RackPicture {
    Png,
    Svg,
    Pdf,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Drawn {
    #[default]
    Flat,
    Iso,
    Blueprint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    White,
    Dark,
    Clear,
}

/// The project file that goes into a package.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Sealed {
    #[default]
    Plain,
    /// The protected file as it is on disk.
    Protected(Arc<Vec<u8>>),
    /// It is protected, or may be, and could not be read. Never made plain instead.
    Unread(String),
}

/// What to print on, by its place in the engine's lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StockPick {
    Sheet(usize),
    Tape(usize),
    Own,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LabelChoices {
    pub kind: labels::Kind,
    pub stock: StockPick,
    pub own: CustomSheet,
    pub style: Style,
    pub cable: f64,
    pub copies: usize,
    /// The first free label on a part-used sheet, from 1.
    pub start: usize,
    pub nudge: (f64, f64),
    /// Labels are small, so they have the logo only when it is asked for.
    pub logo: bool,
    pub fields: Fields,
    /// The page shown.
    pub page: usize,
}

impl LabelChoices {
    pub fn stock(&self) -> Stock {
        let own = Stock::Sheet(self.own.sheet());
        match self.stock {
            StockPick::Sheet(i) => labels::sheets().get(i).copied().map_or(own, Stock::Sheet),
            StockPick::Tape(i) => labels::tapes().get(i).copied().map_or(own, Stock::Tape),
            StockPick::Own => own,
        }
    }

    pub fn sheet(&self) -> Option<Sheet> {
        match self.stock() {
            Stock::Sheet(sheet) => Some(sheet),
            Stock::Tape(_) => None,
        }
    }
}

/// Everything chosen, for every kind at once, so going back finds it as it was.
#[derive(Clone, Debug, PartialEq)]
pub struct Choices {
    pub kind: Kind,
    /// Whether lines that look like passwords stay in this one.
    pub keep_secrets: bool,
    pub reach: Reach,
    /// It is what was open when the window was, and nobody has chosen it.
    pub reach_as_open: bool,
    pub selection: HashSet<Id>,
    pub picture: Picture,
    pub rack_picture: RackPicture,
    /// The install packet as pictures instead of a PDF.
    pub packet_png: bool,
    pub markdown: bool,
    pub scale: u8,
    pub ground: Ground,
    pub projection: Drawn,
    pub colour_by: Option<ColourBy>,
    pub labels: bool,
    /// Without names on the drawing, the interactive page still says them when something is clicked.
    /// Like `bare_addresses` it is chosen for one file.
    pub names_on_click: bool,
    /// The address of each device, while names are on.
    pub addresses: bool,
    /// The same without names, for a page that tells them on a click. It begins off each time that
    /// names are switched off, and is not remembered.
    pub bare_addresses: bool,
    pub risks: bool,
    pub paper: Paper,
    pub landscape: bool,
    pub pages: Pages,
    /// Which page of a PDF the preview shows, from 0.
    pub page: usize,
    /// Devices on the diagram that belong only in a rack. They are left out only when a
    /// person says so here, whatever the view shows.
    pub rack_gear: bool,
    /// Things on hidden layers. The diagram does not show them, so a person has to ask for them.
    pub hidden: bool,
    pub rear: bool,
    pub cables: bool,
    pub names: bool,
    pub configs: bool,
    pub syntaxes: HashMap<Id, Syntax>,
    pub label: LabelChoices,
    /// Prices, stock and buying notes, in a package. Only where somebody asks for them.
    pub buying: bool,
    /// What does not have to be ordered, for the parts list.
    pub there: There,
    /// Columns that a list goes without.
    pub no_columns: Vec<Group>,
    pub keep_hardware: bool,
    /// Words about gear that NexMap does not know and that go into a safe copy all the same, in
    /// small letters.
    pub keep_words: BTreeSet<String>,
    /// Kinds of things that are left out, for the exports that ask.
    pub leave_out: Kinds,
    /// The same for a floor. Few things on that is no reason for as few in a safe copy.
    pub floor_leave_out: Kinds,
    /// The racks on a floor, which are no kind of device.
    pub floor_racks: bool,
    /// Floor plans in a safe copy, and the pictures under them. Neither unless it is asked for.
    pub keep_floors: bool,
    pub keep_floor_pictures: bool,
    pub sealed: Sealed,
    /// `YYYY-MM-DD`, where the person is.
    pub date: String,
    /// The person's name, for the drawings and documents that have a place for it.
    pub author: String,
    /// What the lengths of cables are in.
    pub unit: LengthUnit,
    /// The colours of the kinds of cable, where racks show their cables by kind.
    pub by_kind: Option<Colours>,
    /// The project's logo, where there is one.
    pub logo: bool,
    /// Which way round the plan of what runs is.
    pub arranged: Arranged,
    /// The Sheet is laid out for its paper, and reads best on a large one.
    pub sheet_paper: Paper,
    /// Which floor. `None` is all of them in a PDF, and the first as a picture.
    pub floor: Option<Id>,
    /// The scale on paper, such as 100 for 1:100. `None` is as large as it fits.
    pub floor_ratio: Option<u32>,
    /// The page or the drawing that lies under a floor.
    pub floor_picture: bool,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            kind: Kind::Diagram,
            keep_secrets: false,
            reach: Reach::All,
            reach_as_open: false,
            selection: HashSet::new(),
            picture: Picture::Png,
            rack_picture: RackPicture::Pdf,
            packet_png: false,
            markdown: false,
            scale: 2,
            ground: Ground::White,
            projection: Drawn::Flat,
            colour_by: None,
            labels: true,
            names_on_click: false,
            addresses: false,
            bare_addresses: false,
            risks: false,
            paper: Paper::A4,
            landscape: true,
            pages: Pages::Auto,
            page: 0,
            rack_gear: true,
            hidden: false,
            rear: true,
            cables: true,
            names: true,
            configs: true,
            syntaxes: HashMap::new(),
            label: LabelChoices {
                kind: labels::Kind::Cables,
                stock: StockPick::Sheet(0),
                own: CustomSheet::default(),
                style: Style::Flat,
                cable: 6.,
                copies: 1,
                start: 1,
                nudge: (0., 0.),
                logo: false,
                fields: Fields::default(),
                page: 0,
            },
            buying: false,
            there: There::default(),
            no_columns: Vec::new(),
            keep_hardware: true,
            keep_words: BTreeSet::new(),
            leave_out: Kinds::new(),
            floor_leave_out: Kinds::new(),
            floor_racks: true,
            keep_floors: false,
            keep_floor_pictures: false,
            sealed: Sealed::Plain,
            date: Timestamp::now().to_zoned_datetime(TimeZone::system()).strftime("%Y-%m-%d").to_string(),
            author: String::new(),
            unit: LengthUnit::default(),
            by_kind: None,
            logo: true,
            arranged: Arranged::ByMachine,
            sheet_paper: Paper::A3,
            floor: None,
            floor_ratio: None,
            floor_picture: true,
        }
    }
}

/// Devices that are on the diagram and belong only in a rack.
pub fn rack_only(design: &Document) -> impl Iterator<Item = &Id> {
    let devices = design.devices.iter().filter(|d| !d.is_parked());
    devices.filter(|d| Belongs::of(d) == Belongs::Rack).map(|d| &d.id)
}

const DARK: [u8; 3] = [0x0f, 0x0f, 0x0f];
/// Dots to the inch of an install packet's pages at a size of 1.
const PACKET_DOTS: f64 = 100.;
/// The longest side of a preview, in pixels.
const PREVIEW: f64 = 1600.;
/// Rows of a list that are shown before the file is saved.
const ROWS: usize = 500;

impl Choices {
    /// Lines that look like passwords are in no file, unless somebody says otherwise. The project
    /// itself stays as it is.
    pub fn leaves_secrets(&self) -> bool {
        !self.keep_secrets
    }

    /// The reach that this kind honours. One it does not have means all.
    pub fn covers(&self) -> Reach {
        match (self.kind.reach(), &self.reach) {
            (Cut::Whole, _) | (Cut::Racks, Reach::Selection) => Reach::All,
            // Stock and what is left to order are kept for the whole design, so a list of one rack
            // is only for who asks for it.
            _ if self.kind == Kind::PartsList && self.reach_as_open => Reach::All,
            (_, reach) => reach.clone(),
        }
    }

    fn scope(&self, design: &Document) -> Scope {
        match self.covers() {
            Reach::All => Scope::Whole,
            Reach::Selection => Scope::Only(self.selection.clone()),
            Reach::Area(Some(place)) => Scope::Only(Rooms::of(design).devices(&place).cloned().collect()),
            reach => {
                let racks: Vec<&Id> =
                    racked(&reach).racks(&Fleet::new(design)).into_iter().map(|r| &r.id).collect();
                let inside =
                    |d: &&nexmap_model::Device| d.rack_id.as_ref().is_some_and(|r| racks.contains(&r));
                Scope::Only(design.devices.iter().filter(inside).map(|d| d.id.clone()).collect())
            }
        }
    }

    /// The scope, without rack-only gear where that is not wanted.
    fn drawn_scope(&self, design: &Document) -> Scope {
        let scope = self.scope(design);
        if self.rack_gear {
            return scope;
        }
        let gone: HashSet<&Id> = rack_only(design).collect();
        if gone.is_empty() {
            return scope;
        }
        let devices = design.devices.ids().filter(|id| !gone.contains(id));
        let all = devices.chain(design.objects.ids());
        Scope::Only(match scope {
            Scope::Whole => all.cloned().collect(),
            Scope::Only(ids) => all.filter(|id| ids.contains(*id)).cloned().collect(),
        })
    }

    fn diagram(&self, design: &Document) -> DiagramOptions {
        DiagramOptions {
            scope: self.drawn_scope(design),
            labels: self.labels,
            names_on_click: self.kind == Kind::Viewer && self.names_on_click,
            addresses: self.has_addresses(),
            colour_by: self.colour_by,
            risks: self.risks,
            ground: match self.ground {
                Ground::White => Some([255; 3]),
                Ground::Dark => Some(DARK),
                Ground::Clear => None,
            },
            projection: match self.projection {
                Drawn::Flat => Projection::Flat,
                Drawn::Iso => Projection::Iso,
                Drawn::Blueprint => Projection::Blueprint,
            },
            date: self.date.clone(),
            author: self.author.clone(),
        }
    }

    fn plan(&self) -> PlanOptions {
        PlanOptions {
            arranged: self.arranged,
            names: self.labels,
            addresses: true,
            ground: match self.ground {
                Ground::White => Some([255; 3]),
                Ground::Dark => Some(DARK),
                Ground::Clear => None,
            },
            paper: self.paper,
            date: self.date.clone(),
            author: self.author.clone(),
        }
    }

    pub fn floors(&self) -> FloorOptions {
        FloorOptions {
            floor: self.floor.clone(),
            names: self.labels,
            picture: self.floor_picture,
            paper: self.paper,
            ratio: self.floor_ratio,
            unit: self.unit,
            date: self.date.clone(),
            author: self.author.clone(),
            ..FloorOptions::default()
        }
    }

    /// The same, for a design from which nothing was taken yet: floors on which nothing stands that
    /// is wanted go without a page.
    pub fn floors_of(&self, whole: &Document) -> FloorOptions {
        FloorOptions { skip: self.floors_without(whole), photos: photos(whole), ..self.floors() }
    }

    fn floors_without(&self, whole: &Document) -> Vec<Id> {
        if self.floor_racks && self.floor_leave_out.is_empty() {
            return Vec::new();
        }
        let mut wanted: HashSet<&Id> = HashSet::new();
        let mut had: HashSet<&Id> = HashSet::new();
        let (mut on, mut off) = (0, 0);
        for spot in whole.spots.iter() {
            let is_wanted = match spot.what.kind {
                SpotKind::Rack => self.floor_racks,
                _ => whole
                    .devices
                    .get(spot.what.id.as_str())
                    .is_none_or(|d| !self.floor_leave_out.contains(kinds::kind_of(d))),
            };
            had.insert(&spot.floor_plan_id);
            if is_wanted {
                on += 1;
                wanted.insert(&spot.floor_plan_id);
            } else {
                off += 1;
            }
        }
        // One with nothing on it at all is worth its page where most of the design is.
        let empty = |id: &Id| !wanted.contains(id) && (had.contains(id) || on < off);
        whole.floor_plans.iter().map(|p| &p.id).filter(|id| off > 0 && empty(id)).cloned().collect()
    }

    fn sheet(&self) -> SheetOptions {
        SheetOptions {
            paper: self.sheet_paper,
            ground: if self.ground == Ground::Dark { DARK } else { [255; 3] },
            date: self.date.clone(),
            author: self.author.clone(),
            ..SheetOptions::default()
        }
    }

    fn stamp(&self) -> Stamp {
        Stamp { date: self.date.clone(), author: self.author.clone() }
    }

    fn elevation(&self) -> ElevationOptions {
        ElevationOptions {
            rear: self.rear,
            cables: self.cables,
            names: self.names,
            ground: (self.ground != Ground::Clear).then_some([255; 3]),
            unit: self.unit,
            by_kind: self.by_kind.clone(),
            author: self.author.clone(),
        }
    }

    fn label_scope(&self) -> LabelScope {
        match self.covers() {
            Reach::All => LabelScope::All,
            Reach::Selection => LabelScope::Devices(self.selection.clone()),
            Reach::Rack(rack) => LabelScope::Rack(rack),
            Reach::Area(place) => LabelScope::Area(place),
        }
    }

    pub fn job(&self, design: &Document) -> Job {
        let chosen = &self.label;
        let fields = Fields { unit: self.unit, ..chosen.fields };
        let what = labels::labels(design, chosen.kind, &self.label_scope(), fields, false);
        let mut options = JobOptions::new(chosen.stock());
        options.style = chosen.style;
        options.cable = chosen.cable;
        options.copies = chosen.copies;
        options.start = chosen.start;
        options.nudge = chosen.nudge;
        options.logo = if chosen.logo { Mark::of(design, None) } else { None };
        Job::new(&what, options)
    }

    /// Whether this kind has a place for the logo, or for the name that goes with it.
    pub fn takes_logo(&self, design: &Document) -> bool {
        match self.kind {
            Kind::Documentation if self.markdown => {
                design.project.logo.as_ref().is_some_and(|logo| logo.organisation.is_some())
            }
            Kind::Diagram
            | Kind::RackDrawing
            | Kind::Pdf
            | Kind::Viewer
            | Kind::Documentation
            | Kind::InstallPacket
            | Kind::Package
            | Kind::Plan
            | Kind::Floor
            | Kind::Sheet => design.has_logo(),
            _ => false,
        }
    }

    /// Switches names on or off, and all that would tell them or an address goes with them.
    pub fn show_names(&mut self, on: bool) {
        (self.labels, self.names_on_click, self.bare_addresses) = (on, false, false);
    }

    /// Whether addresses are in it. Only a page has a place for them without names.
    pub fn has_addresses(&self) -> bool {
        if self.labels { self.addresses } else { self.kind == Kind::Viewer && self.bare_addresses }
    }

    /// Whether names are left out of the drawing. Whose it is goes with them.
    pub fn hides_names(&self) -> bool {
        match self.kind {
            Kind::Diagram | Kind::Pdf | Kind::Plan | Kind::Floor => !self.labels,
            Kind::Viewer => !self.labels && !self.names_on_click,
            Kind::RackDrawing => !self.names,
            _ => false,
        }
    }

    /// The design without the names that a Compose file gave its services and the words that came with
    /// a table, where names are left out: also in the lists beside the drawings, as nothing there says that they have them.
    fn without_containers(&self, design: &Document) -> Option<Document> {
        let lists = matches!(self.kind, Kind::Documentation | Kind::Package) && !self.labels;
        if !lists && !self.hides_names() {
            return None;
        }
        let bare = design.without_own_words();
        let design = bare.as_ref().unwrap_or(design);
        let has = |s: &&Service| s.project.is_some() || s.container.is_some();
        let ids: Vec<Id> = design.services.iter().filter(has).map(|s| s.id.clone()).collect();
        (!ids.is_empty() || bare.is_some()).then(|| {
            let mut out = design.clone();
            for id in ids {
                out.services.update(id.as_str(), |s| (s.project, s.container) = (None, None));
            }
            out
        })
    }

    /// The design without its logo, where it is to be left out.
    fn bare(&self, design: &Document) -> Option<Document> {
        let labels = self.kind == Kind::Labels;
        let out = design.has_logo() && !labels && (!self.logo || self.hides_names());
        out.then(|| design.without_logo())
    }

    /// The kinds that are left out of what is exported now.
    pub fn left_out(&self) -> &Kinds {
        if self.kind == Kind::Floor { &self.floor_leave_out } else { &self.leave_out }
    }

    pub(super) fn left_out_mut(&mut self) -> &mut Kinds {
        if self.kind == Kind::Floor { &mut self.floor_leave_out } else { &mut self.leave_out }
    }

    /// The design without the kinds of things that are to be left out, where there are some.
    fn without_kinds(&self, design: &Document) -> Option<Document> {
        let fewer = self.kind.leaves_kinds().then(|| kinds::without(design, self.left_out())).flatten();
        let is_rack = |spot: &Spot| spot.what.kind == SpotKind::Rack;
        if self.kind != Kind::Floor || self.floor_racks || !design.spots.iter().any(is_rack) {
            return fewer;
        }
        let mut out = fewer.unwrap_or_else(|| design.clone());
        let racks: Vec<Id> = out.spots.iter().filter(|s| is_rack(s)).map(|s| s.id.clone()).collect();
        for id in &racks {
            out.spots.remove(id.as_str());
        }
        Some(out)
    }

    /// The design with its hidden layers in view, where they are asked for and there are some.
    fn with_hidden(&self, design: &Document) -> Option<Document> {
        (self.hidden && self.kind.draws_diagram()).then(|| layers::all_shown(design)).flatten()
    }

    /// How many things the diagram leaves out for being on hidden layers. Each saved view has its own,
    /// so for those there is nothing to say.
    pub fn on_hidden_layers(&self, design: &Document) -> usize {
        let by_view = self.kind == Kind::Pdf && self.pages == Pages::Views && !design.views.is_empty();
        let none = design.layers.iter().all(|l| l.visible);
        if none || by_view || !self.kind.draws_diagram() {
            return 0;
        }
        layers::left_out(design, &self.drawn_scope(design))
    }

    /// How many devices on hidden layers this kind shows all the same. Those that draw the diagram leave
    /// them out, and say so: see [`Self::on_hidden_layers`].
    pub fn hidden_gear(kind: Kind, design: &Document) -> usize {
        let hidden = layers::devices(design);
        match kind {
            Kind::Sheet => hidden.len(),
            Kind::Plan if !hidden.is_empty() => {
                let on = nexmap_running::plan::Design::new(design);
                let shown = on.things.iter().filter_map(|t| t.key.target());
                shown.filter(|t| t.id.as_ref().is_some_and(|id| hidden.contains(id))).count()
            }
            _ => 0,
        }
    }

    /// How many devices and zones on hidden layers a safe copy has: it is of the project, and not of what
    /// one sees of it.
    pub fn hidden_in_copy(&self, design: &Document) -> usize {
        let hidden = layers::devices(design);
        let devices = design.devices.iter().filter(|d| hidden.contains(&d.id));
        let zones = design.objects.iter().filter(|o| {
            let is_seen = design.layers.get(o.layer_id.as_str()).is_none_or(|l| l.visible);
            !is_seen && matches!(o.content, nexmap_model::ObjectContent::Shape { .. })
        });
        devices.filter(|d| !self.leave_out.contains(kinds::kind_of(d))).count() + zones.count()
    }

    /// How many devices of the project a list of one rack or room leaves out.
    pub fn outside(&self, design: &Document) -> usize {
        let is_list = matches!(
            self.kind,
            Kind::InstallPacket | Kind::PartsList | Kind::Inventory | Kind::Ports | Kind::Documentation
        );
        if !is_list || matches!(self.covers(), Reach::All | Reach::Selection) {
            return 0;
        }
        match self.scope(design) {
            Scope::Whole => 0,
            Scope::Only(ids) => design
                .devices
                .iter()
                .filter(|d| !ids.contains(&d.id) && nexmap_rack::ordering::is_a_part(d))
                .count(),
        }
    }

    /// Whether something of the diagram is in what is chosen, and not on a layer that is left out.
    pub fn draws(&self, design: &Document, id: &Id, layer: &Id) -> bool {
        let is_chosen = match self.covers() {
            Reach::All => true,
            Reach::Selection => self.selection.contains(id),
            // Only devices are in a place or a rack.
            _ => {
                design.devices.contains(id.as_str())
                    && matches!(self.scope(design), Scope::Only(ids) if ids.contains(id))
            }
        };
        is_chosen && (self.hidden || design.layers.get(layer.as_str()).is_none_or(|l| l.visible))
    }

    /// Whether it takes long enough that it should wait to be asked for.
    pub fn is_heavy(&self, design: &Document) -> bool {
        let large = design.devices.len() + design.links.len() > 1500;
        match self.kind {
            Kind::Package => true,
            Kind::Diagram if self.picture != Picture::Svg => large || self.scale > 2,
            Kind::Diagram | Kind::Pdf | Kind::Viewer | Kind::Documentation | Kind::Configs => large,
            Kind::InstallPacket if self.packet_png => true,
            Kind::RackDrawing | Kind::InstallPacket => design.racks.len() > 12,
            Kind::Plan => design.services.len() > 300,
            Kind::Floor => design.floor_plans.len() > 3 || design.spots.len() > 1000,
            Kind::Sheet => design.devices.len() + design.services.len() > 2000,
            Kind::Labels => design.rack_cables.len() > 1500,
            _ => false,
        }
    }

    /// Why there would be nothing in the file, and what to do about it.
    pub fn nothing(&self, design: &Document) -> Option<(&'static str, &'static str)> {
        if self.covers() == Reach::Selection && self.selection.is_empty() {
            return Some(("Nothing is selected", "Select devices first, or include the whole design."));
        }
        // What is to be bought is known without a rack too.
        let needs_racks = self.kind.needs_racks()
            && !(self.kind == Kind::PartsList && !design.devices.is_empty())
            && !(self.kind == Kind::Cables && !design.rack_cables.is_empty());
        if needs_racks && design.racks.is_empty() && self.covers() != Reach::Selection {
            return Some(("There are no racks yet", "Add a rack in the rack designer. It will show here."));
        }
        let covers = self.covers();
        if self.kind.needs_racks()
            && matches!(covers, Reach::Area(_))
            && racked(&covers).racks(&Fleet::new(design)).is_empty()
        {
            return Some(("There are no racks here", "Include another room, or all racks."));
        }
        match self.kind {
            Kind::Plan | Kind::Services if design.services.is_empty() => {
                Some(("Nothing runs here yet", "Add a service to a machine. It will show here."))
            }
            Kind::Floor if design.floor_plans.is_empty() => {
                Some(("There are no floors yet", "Add a floor to the project. It will show here."))
            }
            Kind::Diagram | Kind::Pdf | Kind::Viewer if !design.services.is_empty() && !design.is_drawn() => {
                Some(("Nothing is on the diagram yet", "What runs on the machines has a picture of its own."))
            }
            Kind::Diagram | Kind::Pdf | Kind::Viewer if !design.racks.is_empty() && !design.is_drawn() => {
                Some((
                    "This design is only racks",
                    "Rack drawing and Install packet have them, ready to hand over.",
                ))
            }
            Kind::Diagram | Kind::Pdf | Kind::Viewer | Kind::Inventory | Kind::SafeCopy
                if design.devices.is_empty()
                    && design.objects.is_empty()
                    && (self.kind != Kind::SafeCopy || design.floor_plans.is_empty()) =>
            {
                Some(("The design is empty", "Draw something first, or import a file."))
            }
            Kind::Links if design.links.is_empty() => Some((
                "There are no links yet",
                "Connect two devices on the diagram. They will be listed here.",
            )),
            Kind::Rules if design.invariants.is_empty() && design.custom_rules.is_empty() => {
                Some(("There are no rules yet", "Declare one under Rules, and see here whether it holds."))
            }
            Kind::Configs if !design.devices.iter().any(config::is_configurable) => Some((
                "Nothing here takes a config",
                "Switches, routers, firewalls and servers do. Add one to the diagram.",
            )),
            _ => None,
        }
    }
}

/// A list of one rack or room says so in its name, as nobody can tell it from the rows.
fn named(mut made: Export, design: &Document, scope: RackScope, what: &str) -> Export {
    let name = format!("{} {}", design.project.name, csv::suffix(design, scope, what));
    made.file_name = file_name(&name, "csv");
    made
}

/// The rack part of a reach, as the engine wants it.
pub(super) fn racked(reach: &Reach) -> RackScope<'_> {
    match reach {
        Reach::Rack(rack) => RackScope::Rack(rack.as_str()),
        Reach::Area(place) => RackScope::Area(place.as_ref().map(Id::as_str)),
        _ => RackScope::All,
    }
}

/// The design without its identity. Of a page under a floor only pixels of what is shown go along.
fn safe(design: &Document, choices: &Choices) -> Redacted {
    let pictures = choices.keep_floors && choices.keep_floor_pictures;
    let options = RedactOptions {
        keep_hardware: choices.keep_hardware,
        known: super::known::makers_and_models(),
        chosen: choices.keep_words.clone(),
        keep_floor_plans: choices.keep_floors,
        keep_floor_pictures: pictures,
    };
    if pictures { redact(&crate::ground::afresh(design), options) } else { redact(design, options) }
}

/// An office whose plan has come as a photo.
#[cfg(any(test, feature = "frames"))]
pub(super) fn photographed() -> Document {
    let mut design = nexmap_ground::samples::drawn();
    let page = crate::ground::pictures(&design).next();
    let photo = page.and_then(|page| {
        let bytes = nexmap_picture::embedded(&page.href)?;
        let photo = nexmap_picture::to_draw(&bytes, nexmap_picture::Use::Screen, 4_000_000).ok()?;
        let href = nexmap_picture::read(&photo.to_png()?).ok()?.href;
        // What is in it is told by its first bytes, and only the name says how it came.
        let href = format!("data:image/jpeg;{}", href.split_once(';')?.1);
        nexmap_ground::picture::keep(&href, page.width.into(), page.height.into())
    });
    if let Some(photo) = photo {
        design.add_picture(&photo);
        design.floor_plans.update("plan", |p| {
            p.picture.iter_mut().for_each(|lies| lies.picture_id = photo.id.clone());
        });
    }
    design
}

/// The floors whose picture may be a photo.
fn photos(design: &Document) -> Vec<Id> {
    let plans = design.floor_plans.iter().filter(|p| nexmap_ground::plans::may_be_photo(design, p));
    plans.map(|p| p.id.clone()).collect()
}

/// Whether some floor shows only a part of its page.
fn crops(design: &Document) -> bool {
    design.floor_plans.iter().any(|p| nexmap_ground::plans::is_cropped(design, p))
}

/// The design with only what is shown of the pages under these floors. The other floors have none
/// at all, as nobody would see it. Also says of which floors the picture could not be cut.
fn floors_cut(design: &Document, choices: &Choices, floors: &[Id]) -> (Document, Vec<String>) {
    let mut out = design.clone();
    for plan in design.floor_plans.iter() {
        if !choices.floor_picture || !floors.contains(&plan.id) {
            out.floor_plans.update(plan.id.as_str(), |p| p.picture = None);
        }
    }
    flat_floors(&out, choices)
}

/// The design with each floor on a picture of what one sees of its page, and a sentence for each whose
/// page could not be drawn.
fn flat_floors(design: &Document, choices: &Choices) -> (Document, Vec<String>) {
    // A drawing in a file would still have what is covered on it, and a picture the colours that it has
    // under its clear parts.
    let out = crate::ground::flat(design);
    let had = design.floor_plans.iter().filter(|p| p.picture.is_some());
    let lost = had.filter(|p| out.floor_plans.get(p.id.as_str()).is_none_or(|p| p.picture.is_none()));
    let lost = lost.map(|p| match choices.labels {
        true => nexmap_ground::plans::told_apart(design, p),
        false => floors::title(design, p, &choices.floors()),
    });
    let lost = lost.map(|name| {
        format!("The picture under {name} could not be cut to what is shown, so it is left out.")
    });
    let lost = lost.collect();
    (out, lost)
}

/// Makes the finished file.
pub fn make(whole: &Document, choices: &Choices) -> Result<Export, String> {
    let on_floors = choices.floors_of(whole);
    let fewer = choices.without_kinds(whole);
    let whole = fewer.as_ref().unwrap_or(whole);
    let clean = choices.leaves_secrets().then(|| whole.without_secrets(Care::Strict));
    let whole = clean.as_ref().unwrap_or(whole);
    let unnamed = choices.without_containers(whole);
    let whole = unnamed.as_ref().unwrap_or(whole);
    let hides_buying = choices.kind == Kind::Package && !choices.buying;
    let unbought = hides_buying.then(|| whole.without_buying()).flatten();
    let whole = unbought.as_ref().unwrap_or(whole);
    let bare = choices.bare(whole);
    let design = bare.as_ref().unwrap_or(whole);
    let seen = choices.with_hidden(design);
    let design = seen.as_ref().unwrap_or(design);
    let reach = choices.covers();
    let scope = racked(&reach);
    let diagram = choices.diagram(design);
    let scale = f64::from(choices.scale);
    let page = Page { paper: choices.paper, landscape: choices.landscape };
    let words = |error: nexmap_export::ExportError| error.to_string();
    let made = match choices.kind {
        Kind::Diagram => match choices.picture {
            Picture::Png => diagram::png(design, &diagram, scale).map_err(words)?,
            Picture::Jpg => diagram::jpg(design, &diagram, scale, 90).map_err(words)?,
            Picture::Svg => diagram::svg(design, &diagram),
        },
        Kind::RackDrawing => {
            let options = choices.elevation();
            match choices.rack_picture {
                RackPicture::Png => racks::elevation_png(design, scope, &options, scale).map_err(words)?,
                RackPicture::Svg => racks::elevation_svg(design, scope, &options),
                RackPicture::Pdf => racks::elevation_pdf(design, scope, &options, choices.paper),
            }
        }
        Kind::Pdf => pages::pdf(design, &diagram, &PdfOptions { page, pages: choices.pages }),
        Kind::Viewer => viewer::html(design, &diagram),
        Kind::Documentation if choices.markdown => document::markdown(design, choices.stamp()),
        Kind::Documentation => document::html(design, &diagram),
        Kind::InstallPacket if choices.packet_png => {
            let dots = scale * PACKET_DOTS;
            racks::install_packet_png(
                design,
                scope,
                choices.paper,
                choices.stamp(),
                &choices.there,
                choices.unit,
                dots,
            )
            .map_err(words)?
        }
        Kind::InstallPacket => {
            racks::install_packet(design, scope, choices.paper, choices.stamp(), &choices.there, choices.unit)
        }
        Kind::Inventory => named(csv::inventory(design, &choices.scope(design)), design, scope, "inventory"),
        Kind::Ports => named(csv::ports(design, &choices.scope(design)), design, scope, "ports"),
        Kind::Links => named(csv::links(design, &choices.scope(design)), design, scope, "links"),
        Kind::Rules => csv::rules(design),
        Kind::Cables => csv::cable_schedule(design, scope, choices.unit),
        Kind::PowerCords => csv::power_cords(design, scope),
        Kind::PowerStrips => csv::power_sources(design, scope),
        Kind::PartsList => csv::what_to_order(design, scope, &choices.there, choices.unit),
        Kind::Services => services::table(design),
        Kind::TypedList => Export {
            file_name: file_name(&format!("{} list", design.project.name), "txt"),
            media_type: "text/plain",
            bytes: nexmap_running::typed::write(design).into_bytes(),
            notes: Vec::new(),
        },
        Kind::Plan => {
            let options = choices.plan();
            match choices.rack_picture {
                RackPicture::Png => services::png(design, &options, scale).map_err(words)?,
                RackPicture::Svg => services::svg(design, &options),
                RackPicture::Pdf => services::pdf(design, &options),
            }
        }
        Kind::Floor => {
            let (options, paper) = (on_floors, choices.rack_picture == RackPicture::Pdf);
            let (own, lost) = floors_cut(design, choices, &floors::inside(design, &options, paper));
            let mut made = match choices.rack_picture {
                RackPicture::Png => floors::png(&own, &options, scale).map_err(words)?,
                RackPicture::Svg => floors::svg(&own, &options).map_err(words)?,
                RackPicture::Pdf => floors::pdf(&own, &options),
            };
            made.notes.extend(lost);
            made
        }
        Kind::Sheet => match choices.rack_picture {
            RackPicture::Png => onesheet::png(design, &choices.sheet(), scale).map_err(words)?,
            RackPicture::Svg => onesheet::svg(design, &choices.sheet()),
            RackPicture::Pdf => onesheet::pdf(design, &choices.sheet()),
        },
        Kind::Configs => config::all_configs(design, &choices.syntaxes).map_err(words)?,
        Kind::Labels => labels::pdf(design, &choices.job(design))
            .ok_or("There is nothing to label here. Pick another kind of label or another rack.")?,
        Kind::Package => {
            let has_pages = whole.floor_plans.iter().any(|p| p.picture.is_some());
            let project = match &choices.sealed {
                // The project itself is always all of it, but for what a floor does not show of its
                // page: that is for nobody else.
                Sealed::Plain if bare.is_some() || seen.is_some() || has_pages => {
                    let shown = crops(whole).then(|| crate::ground::only_shown(whole));
                    let whole = shown.as_ref().unwrap_or(whole);
                    Some(to_json(whole).map_err(|e| e.to_string())?.into_bytes())
                }
                Sealed::Plain => None,
                Sealed::Protected(bytes) => Some(bytes.to_vec()),
                Sealed::Unread(why) => return Err(why.clone()),
            };
            let options = PackageOptions {
                diagram,
                scale,
                paper: choices.paper,
                configs: choices.configs,
                unit: choices.unit,
                buying: choices.buying,
                there: choices.there.clone(),
                photos: photos(design),
                project,
            };
            // The PDF of the floors is as when it is saved by itself. The project keeps its pages.
            let (shown, lost) = flat_floors(design, choices);
            let mut made = package::handoff(&shown, &options).map_err(words)?;
            made.notes.extend(lost);
            made
        }
        Kind::SafeCopy => {
            let copy = safe(design, choices).document;
            Export {
                file_name: file_name(&copy.project.name, "nexmap"),
                media_type: "application/json",
                bytes: to_json(&copy).map_err(|e| e.to_string())?.into_bytes(),
                notes: Vec::new(),
            }
        }
    };
    let fewer = !choices.no_columns.is_empty() && !choices.kind.columns().is_empty();
    Ok(if fewer { csv::without(made, &choices.no_columns) } else { made })
}

/// A picture ready to show.
#[derive(Clone)]
pub struct Shown {
    pub image: Arc<Image>,
    pub width: f32,
    pub height: f32,
}

impl Shown {
    /// A picture of a design, small enough for a glance.
    fn small(picture: &nexmap_model::Picture) -> Option<Self> {
        let bytes = nexmap_picture::embedded(&picture.href)?;
        Self::png(nexmap_picture::to_draw(&bytes, nexmap_picture::Use::Screen, 1_000_000).ok()?.to_png()?)
    }

    fn png(bytes: Vec<u8>) -> Option<Self> {
        // A PNG says its size at a fixed place in its first block.
        let side = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as f32);
        let (width, height) = (side(16)?, side(20)?);
        Some(Self { image: Arc::new(Image::from_bytes(ImageFormat::Png, bytes)), width, height })
    }
}

#[derive(Clone)]
pub struct ConfigRow {
    pub id: Id,
    pub name: SharedString,
    pub icon: Icon,
    pub syntax: Syntax,
    /// Why the syntax is a guess or only an example.
    pub caution: Option<SharedString>,
    /// Left out of "save all" unless a syntax is chosen.
    pub unsupported: bool,
    pub file_name: String,
    pub text: Arc<String>,
    pub todos: Vec<(SharedString, SharedString)>,
}

/// What the Sheet can be laid out for.
pub const SHEET_PAPERS: [(Paper, &str); 3] =
    [(Paper::A3, "A3"), (Paper::A4, "A4"), (Paper::Letter, "Letter")];

/// What the middle of the window shows.
#[derive(Clone)]
pub enum View {
    Picture {
        shown: Shown,
        /// Drawn on a page of paper, with this share of width to height.
        paper: Option<f32>,
        caption: Option<SharedString>,
        /// How many pages there are on each of [`SHEET_PAPERS`], for the Sheet.
        papers: Vec<usize>,
    },
    /// One page of a PDF, and what is on the others.
    Pages {
        shown: Shown,
        paper: Option<f32>,
        pages: Arc<Vec<PageInfo>>,
        at: usize,
        /// What is worth knowing about them before the file is made.
        notes: Vec<String>,
    },
    Document {
        outline: Arc<Outline>,
        logos: Logos,
        picture: Option<Shown>,
    },
    Text(Arc<Vec<SharedString>>),
    Table {
        headings: Vec<SharedString>,
        rows: Arc<Vec<Vec<SharedString>>>,
        total: usize,
    },
    Files(Vec<(SharedString, SharedString)>),
    Configs(Arc<Vec<ConfigRow>>),
    Labels {
        shown: Shown,
        pages: usize,
        total: usize,
        per_page: usize,
        next_free: Option<usize>,
    },
    SafeCopy {
        became: Vec<(SharedString, SharedString)>,
        dropped: Dropped,
        unknown: Vec<Unknown>,
        devices: usize,
        /// The pictures of floors as they go out.
        pictures: Vec<Shown>,
    },
    Nothing(SharedString, SharedString),
}

fn sketch(design: &Document, choices: &Choices) -> Result<Shown, String> {
    let options = choices.diagram(design);
    let view = diagram::draw(design, &options).view;
    let scale = (PREVIEW / view.width.max(view.height).max(1.)).clamp(0.01, 2.);
    let export = diagram::png(design, &options, scale).map_err(|e| e.to_string())?;
    Shown::png(export.bytes).ok_or_else(|| "The preview could not be drawn.".into())
}

/// A small picture of a whole design: its diagram, or its racks if that is all it has.
pub fn preview(design: &Document) -> Result<Option<Shown>, String> {
    let choices = Choices::default();
    let design = &design.without_logo();
    if design.is_drawn() {
        sketch(design, &choices).map(Some)
    } else if design.racks.is_empty() {
        Ok(None)
    } else {
        sketch_racks(design, &Choices { kind: Kind::RackDrawing, rack_picture: RackPicture::Png, ..choices })
            .map(Some)
    }
}

fn sketch_plan(design: &Document, choices: &Choices) -> Result<Shown, String> {
    let options = choices.plan();
    let view = services::draw(design, &options).view;
    let scale = (PREVIEW / view.width.max(view.height).max(1.)).clamp(0.01, 2.);
    let export = services::png(design, &options, scale).map_err(|e| e.to_string())?;
    Shown::png(export.bytes).ok_or_else(|| "The preview could not be drawn.".into())
}

fn sketch_racks(design: &Document, choices: &Choices) -> Result<Shown, String> {
    let (reach, options) = (choices.covers(), choices.elevation());
    let view = racks::elevation(design, racked(&reach), &options).view;
    let scale = (PREVIEW / view.width.max(view.height).max(1.)).clamp(0.01, 2.);
    let export = racks::elevation_png(design, racked(&reach), &options, scale).map_err(|e| e.to_string())?;
    Shown::png(export.bytes).ok_or_else(|| "The preview could not be drawn.".into())
}

/// The page of the first rack as it is in the file, and its share of width to height.
fn rack_page(design: &Document, choices: &Choices) -> Result<(Shown, Option<f32>), String> {
    let options = match choices.kind {
        Kind::InstallPacket => ElevationOptions::default(),
        _ => choices.elevation(),
    };
    let reach = choices.covers();
    let made = racks::elevation_preview(design, racked(&reach), &options, choices.paper, PREVIEW)
        .map_err(|e| e.to_string())?;
    let shown = made.and_then(|(png, turned)| Some((Shown::png(png)?, turned)));
    let (shown, landscape) = shown.ok_or("The preview could not be drawn.")?;
    let (width, height) = Page { paper: choices.paper, landscape }.size();
    Ok((shown, Some((width / height) as f32)))
}

/// Makes what is shown before the file is saved.
pub fn view(whole: &Document, choices: &Choices) -> Result<View, String> {
    let on_floors = choices.floors_of(whole);
    let fewer = choices.without_kinds(whole);
    let whole = fewer.as_ref().unwrap_or(whole);
    let clean = choices.leaves_secrets().then(|| whole.without_secrets(Care::Strict));
    let whole = clean.as_ref().unwrap_or(whole);
    let unnamed = choices.without_containers(whole);
    let whole = unnamed.as_ref().unwrap_or(whole);
    let bare = choices.bare(whole);
    let design = bare.as_ref().unwrap_or(whole);
    let seen = choices.with_hidden(design);
    let design = seen.as_ref().unwrap_or(design);
    if let Some((title, hint)) = choices.nothing(design) {
        return Ok(View::Nothing(title.into(), hint.into()));
    }
    let shape = |landscape: bool| {
        let (width, height) = Page { paper: choices.paper, landscape }.size();
        Some((width / height) as f32)
    };
    Ok(match choices.kind {
        Kind::Diagram => {
            View::Picture { shown: sketch(design, choices)?, paper: None, caption: None, papers: Vec::new() }
        }
        Kind::Viewer => {
            let made = viewer::preview(design, &choices.diagram(design), PREVIEW);
            let (png, notes) = made.map_err(|e| e.to_string())?;
            let words = "In the page, the drawing pans and zooms, and a click on a device shows its details.";
            // The page has the logo over the drawing, beside the name.
            let logo = design.has_logo().then(|| "The logo is at the top.".to_owned());
            let said: Vec<String> = [words.to_owned()].into_iter().chain(logo).chain(notes).collect();
            View::Picture {
                shown: Shown::png(png).ok_or("The preview could not be drawn.")?,
                paper: None,
                papers: Vec::new(),
                caption: Some(said.join(" ").into()),
            }
        }
        Kind::Pdf => {
            let page = Page { paper: choices.paper, landscape: choices.landscape };
            let print = PdfOptions { page, pages: choices.pages };
            let (width, height) = page.size();
            let scale = PREVIEW / width.max(height);
            let made = pages::preview(design, &choices.diagram(design), &print, choices.page, scale)
                .map_err(|e| e.to_string())?;
            View::Pages {
                shown: Shown::png(made.png).ok_or("The preview could not be drawn.")?,
                paper: shape(choices.landscape),
                pages: Arc::new(made.pages),
                at: made.at,
                notes: made.notes,
            }
        }
        Kind::RackDrawing => {
            let paged = choices.rack_picture == RackPicture::Pdf;
            let (shown, paper) =
                if paged { rack_page(design, choices)? } else { (sketch_racks(design, choices)?, None) };
            // With one rack there is no more to say.
            let more = !matches!(choices.covers(), Reach::Rack(_)) && design.racks.len() > 1;
            View::Picture {
                papers: Vec::new(),
                shown,
                paper,
                caption: (paged && more).then(|| "The first rack. Each has a page of its own.".into()),
            }
        }
        Kind::Plan if choices.rack_picture == RackPicture::Pdf => {
            let (png, ratio, pages) =
                services::preview(design, &choices.plan(), PREVIEW).map_err(|e| e.to_string())?;
            View::Picture {
                papers: Vec::new(),
                shown: Shown::png(png).ok_or("The preview could not be drawn.")?,
                paper: Some(ratio as f32),
                caption: (pages > 1).then(|| {
                    if choices.labels {
                        "The first page. What is too small to read here has pages of its own, then a list."
                    } else {
                        "The first page. What is too small to read here has pages of its own."
                    }
                    .into()
                }),
            }
        }
        Kind::Floor if choices.rack_picture == RackPicture::Pdf => {
            let options = on_floors;
            let all = floors::inside(design, &options, true);
            let at = choices.page.min(all.len().saturating_sub(1));
            let (own, lost) = floors_cut(design, choices, all.get(at..=at).unwrap_or_default());
            let made = floors::preview(&own, &options, at, PREVIEW).map_err(|e| e.to_string())?;
            let mut notes = made.notes;
            notes.extend(lost);
            View::Pages {
                shown: Shown::png(made.png).ok_or("The preview could not be drawn.")?,
                paper: Some(made.ratio as f32),
                pages: Arc::new(made.pages),
                at: made.at,
                notes,
            }
        }
        Kind::Floor => {
            let options = on_floors;
            let (own, _) = floors_cut(design, choices, &floors::inside(design, &options, false));
            let view = floors::draw(&own, &options).view;
            let scale = (PREVIEW / view.width.max(view.height).max(1.)).clamp(0.01, 2.);
            let made = floors::png(&own, &options, scale).map_err(|e| e.to_string())?;
            let shown = Shown::png(made.bytes).ok_or("The preview could not be drawn.")?;
            // Which floors are not in it is said where one is chosen.
            let lost: Vec<String> = made.notes.into_iter().filter(|n| n.starts_with("On ")).collect();
            let caption = (!lost.is_empty()).then(|| lost.join(" ").into());
            View::Picture { shown, paper: None, caption, papers: Vec::new() }
        }
        Kind::Sheet => {
            let paged = choices.rack_picture == RackPicture::Pdf;
            let options = choices.sheet();
            // Paper is white, whatever was chosen for a picture.
            let options = if paged { SheetOptions { ground: [255; 3], ..options } } else { options };
            let papers = SHEET_PAPERS.map(|p| p.0);
            let made = onesheet::preview(design, &options, PREVIEW, &papers).map_err(|e| e.to_string())?;
            let own = papers.iter().position(|p| *p == options.paper);
            let pages = own.and_then(|i| made.pages.get(i)).copied().unwrap_or(1);
            View::Picture {
                shown: Shown::png(made.png).ok_or("The preview could not be drawn.")?,
                paper: paged.then_some(made.ratio as f32),
                papers: made.pages,
                caption: (pages > 1).then(|| SharedString::from(match (paged, made.is_only_help) {
                    (true, false) => "The first page: the whole of it. The parts have pages of their own.",
                    (false, false) => "The first page: the whole of it. A PDF has the others too.",
                    (true, true) => {
                        "The first page: what to do if something goes wrong. The drawing is on the pages after it."
                    }
                    (false, true) => {
                        "The first page: what to do if something goes wrong. The drawing is not on it. A PDF has all pages."
                    }
                })),
            }
        }
        Kind::Plan => View::Picture {
            shown: sketch_plan(design, choices)?,
            paper: None,
            caption: None,
            papers: Vec::new(),
        },
        Kind::InstallPacket => {
            let (shown, paper) = rack_page(design, choices)?;
            let caption = Some("The first rack. Cables, power cords and outlets follow as tables.".into());
            View::Picture { shown, paper, caption, papers: Vec::new() }
        }
        Kind::Documentation if choices.markdown => {
            let text = document::markdown(design, choices.stamp());
            let text = String::from_utf8_lossy(&text.bytes).into_owned();
            View::Text(Arc::new(text.lines().map(|l| SharedString::from(l.to_owned())).collect()))
        }
        Kind::TypedList => {
            let text = nexmap_running::typed::write(design);
            if text.is_empty() {
                return Ok(View::Nothing(
                    "Nothing to list".into(),
                    "There is nothing in this design yet.".into(),
                ));
            }
            View::Text(Arc::new(text.lines().map(|l| SharedString::from(l.to_owned())).collect()))
        }
        Kind::Documentation => View::Document {
            outline: Arc::new(document::outline(design, choices.stamp())),
            picture: if design.is_drawn() {
                Some(sketch(&design.without_logo(), choices)?)
            } else {
                preview(design)?
            },
            logos: design.logos(),
        },
        Kind::Inventory
        | Kind::Links
        | Kind::Ports
        | Kind::Rules
        | Kind::Cables
        | Kind::PowerCords
        | Kind::PowerStrips
        | Kind::PartsList
        | Kind::Services => {
            let export = make(design, choices)?;
            let (mut rows, total) = cells(&String::from_utf8_lossy(&export.bytes), ROWS + 1);
            if total <= 1 {
                return Ok(View::Nothing(
                    "Nothing to list".into(),
                    "There is nothing of this kind in what you chose. Try the whole design.".into(),
                ));
            }
            View::Table { headings: rows.remove(0), rows: Arc::new(rows), total: total - 1 }
        }
        Kind::Configs => View::Configs(Arc::new(configs(design, choices))),
        Kind::Labels => {
            let job = choices.job(design);
            if job.pages == 0 {
                return Ok(View::Nothing(
                    "Nothing to label".into(),
                    match choices.label.kind {
                        labels::Kind::Cables => {
                            "There are no patch cables here yet. Connect two ports in the rack designer."
                        }
                        labels::Kind::Devices => "There are no devices here to label.",
                        labels::Kind::Ports => "There are no patch panels here yet.",
                    }
                    .into(),
                ));
            }
            let page = choices.label.page.min(job.pages - 1);
            let view = job.page(page).view;
            let dots = (PREVIEW / view.width.max(view.height).max(1.) * 25.4).min(600.);
            let png = labels::page_png(&job, page, dots).map_err(|e| e.to_string())?;
            View::Labels {
                shown: Shown::png(png).ok_or("The preview could not be drawn.")?,
                pages: job.pages,
                total: job.total,
                per_page: job.per_page,
                next_free: job.next_free,
            }
        }
        Kind::Package => View::Files(contents(design, choices)),
        Kind::SafeCopy => {
            let copy = safe(design, choices);
            let became = design.devices.iter().take(200).filter_map(|d| {
                let name = copy.names.get(&d.id)?;
                Some((SharedString::from(display_name(d).to_owned()), name.clone().into()))
            });
            View::SafeCopy {
                became: became.collect(),
                dropped: copy.dropped,
                unknown: copy.unknown,
                devices: design.devices.len(),
                pictures: crate::ground::pictures(&copy.document).filter_map(|p| Shown::small(&p)).collect(),
            }
        }
    })
}

fn configs(design: &Document, choices: &Choices) -> Vec<ConfigRow> {
    let all = Configs::new(design);
    let mut rows: Vec<ConfigRow> = design
        .devices
        .iter()
        .filter(|d| config::is_configurable(d))
        .map(|device| {
            let chosen = choices.syntaxes.get(&device.id).copied();
            let made = all.build(device, chosen);
            let fit = config::default_syntax(device).1;
            let (caution, unsupported) = match (chosen, fit) {
                (Some(_), _) | (None, Fit::Match) => (None, false),
                (None, Fit::Guess(why)) => (Some(sentence(&why)), false),
                (None, Fit::Unsupported(why)) => (Some(sentence(&why)), true),
            };
            ConfigRow {
                id: device.id.clone(),
                name: display_name(device).to_owned().into(),
                icon: Icon::from_slug(device.device_type.as_str()).unwrap_or(Icon::Generic),
                syntax: made.syntax,
                caution,
                unsupported,
                file_name: made.file_name,
                text: Arc::new(made.text),
                todos: made
                    .todos
                    .into_iter()
                    .map(|todo| (sentence(&todo.text), todo.ports.join(", ").into()))
                    .collect(),
            }
        })
        .collect();
    rows.sort_by_cached_key(|row| row.name.to_lowercase());
    rows
}

/// "no vendor is set" as a sentence of its own.
fn sentence(text: &str) -> SharedString {
    let mut letters = text.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    format!("{first}{}{}", letters.as_str(), if text.ends_with('.') { "" } else { "." }).into()
}

/// What a package holds, from the list of the files that are packed.
fn contents(design: &Document, choices: &Choices) -> Vec<(SharedString, SharedString)> {
    let packed = package::files(design, choices.labels);
    // Those of one name, or of one folder, are on one line.
    let group = |name: &'static str| match name.split_once('/') {
        Some((folder, _)) => folder,
        None => name.split('.').next().unwrap_or(name),
    };
    let mut files: Vec<(SharedString, SharedString)> = Vec::new();
    let mut said: Vec<&str> = Vec::new();
    for name in packed.iter().map(|name| group(name)) {
        if said.contains(&name) {
            continue;
        }
        said.push(name);
        let own = packed.iter().copied().filter(|n| group(n) == name);
        let shown = if own.clone().any(|n| n.contains('/')) {
            format!("{name}/")
        } else {
            let ends = own.filter_map(|n| n.split_once('.')).map(|(_, end)| format!(".{end}"));
            format!("{name}{}", ends.collect::<Vec<_>>().join(", "))
        };
        files.push((shown.into(), says(name, design, choices).into()));
    }
    if choices.configs {
        let known = |d: &&nexmap_model::Device| {
            config::is_configurable(d) && !matches!(config::default_syntax(d).1, Fit::Unsupported(_))
        };
        let configs = design.devices.iter().filter(known).count();
        if configs > 0 {
            files.push(("configs/".into(), count(configs, "starter config", "starter configs").into()));
        }
    }
    files
}

/// What a file of a package is, by its name without its ending, or a folder in it.
fn says(name: &str, design: &Document, choices: &Choices) -> String {
    match name {
        "project" if matches!(choices.sealed, Sealed::Plain) => "The editable project".into(),
        "project" => "The editable project, still protected by its password".into(),
        "diagram" => "The diagram, as you set it here".into(),
        "documentation" => "The design in writing".into(),
        "inventory" => count(design.devices.len(), "device", "devices"),
        "ports" => {
            let ports = design.devices.iter().map(|d| d.interfaces.len()).sum();
            format!("{}, and where each goes", count(ports, "port", "ports"))
        }
        "links" => count(design.links.len(), "link", "links"),
        "sheet" => "The Sheet: all of it at a glance, to print".into(),
        "services" => {
            let runs = design.tally();
            let services = (runs.services > 0).then(|| count(runs.services, "service", "services"));
            let hosts = (runs.hosts > 0).then(|| count(runs.hosts, "host", "hosts"));
            let what = services.into_iter().chain(hosts).collect::<Vec<_>>().join(" and ");
            format!("{what}: a list and the plan")
        }
        "floor-plans" => {
            format!("{}, with what stands there", count(design.floor_plans.len(), "floor", "floors"))
        }
        "rules" => "Your rules, and whether each holds".into(),
        "racks" => format!(
            "{}: drawing, install packet, cables, power and parts",
            count(design.racks.len(), "rack", "racks")
        ),
        "validation-report" => "What the checks of the diagram found".into(),
        _ => String::new(),
    }
}

/// The first rows of a CSV file, and how many it has.
fn cells(text: &str, most: usize) -> (Vec<Vec<SharedString>>, usize) {
    let (mut rows, mut row, mut cell) = (Vec::new(), Vec::new(), String::new());
    let (mut quoted, mut total) = (false, 0);
    let mut letters = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '"' if quoted && letters.peek() == Some(&'"') => {
                letters.next();
                cell.push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => row.push(SharedString::from(std::mem::take(&mut cell))),
            '\n' if !quoted => {
                row.push(SharedString::from(std::mem::take(&mut cell)));
                let done = std::mem::take(&mut row);
                total += 1;
                if rows.len() < most {
                    rows.push(done);
                }
            }
            '\r' => {}
            // A row shows on one line.
            '\n' => cell.push(' '),
            letter => cell.push(letter),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell.into());
        total += 1;
        if rows.len() < most {
            rows.push(row);
        }
    }
    (rows, total)
}

/// How many pages a PDF of ours has.
pub fn page_count(export: &Export) -> Option<usize> {
    if export.media_type != "application/pdf" {
        return None;
    }
    let mark = b"/Type /Page";
    let pages = export.bytes.windows(mark.len() + 1).filter(|w| w.starts_with(mark) && w[mark.len()] != b's');
    Some(pages.count()).filter(|n| *n > 0)
}

#[cfg(test)]
mod tests {
    use nexmap_plan::templates;

    use super::*;

    /// The screen says so when somebody measures, and paper is measured on too.
    #[test]
    fn a_floor_from_a_photo_says_beside_its_bar_that_lengths_may_be_off() {
        let said = |design: &Document, kind, rack_picture, labels, floor_ratio| {
            let choices = Choices {
                kind,
                rack_picture,
                labels,
                floor_ratio,
                scale: 1,
                configs: false,
                ..Default::default()
            };
            let text = super::super::truth::words(&make(design, &choices).unwrap().bytes);
            let own = text.split("=== floor-plans.pdf").nth(1).unwrap_or(&text);
            (own.contains("photo taken at a slant"), own.contains("Measure with this bar"))
        };
        let (photo, page) = (photographed(), nexmap_ground::samples::drawn());
        for (kind, rack_picture, labels) in [
            (Kind::Floor, RackPicture::Svg, true),
            (Kind::Floor, RackPicture::Pdf, true),
            (Kind::Floor, RackPicture::Pdf, false),
            (Kind::Package, RackPicture::Pdf, false),
        ] {
            let at = |design| said(design, kind, rack_picture, labels, None);
            assert_eq!(at(&photo), (true, false), "{kind:?} {rack_picture:?} {labels}");
            assert_eq!(at(&page), (false, true), "{kind:?} {rack_picture:?} {labels}");
        }
        assert_eq!(said(&photo, Kind::Floor, RackPicture::Pdf, true, Some(200)), (true, false));
        // A PNG has no words to look for, so it is held against one that says the other thing.
        let choices =
            Choices { kind: Kind::Floor, rack_picture: RackPicture::Png, scale: 1, ..Default::default() };
        let (own, options) = (floors_cut(&photo, &choices, &["plan".into()]).0, choices.floors());
        let png = |options: &FloorOptions| floors::png(&own, options, 1.).unwrap().bytes;
        let made = make(&photo, &choices).unwrap().bytes;
        assert!(made == png(&FloorOptions { photos: vec!["plan".into()], ..options.clone() }));
        assert!(made != png(&options));
    }

    #[test]
    fn a_floor_goes_out_with_only_what_it_shows_of_its_page() {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        let secret = ["Fictitious", "Holdings"].join("-");
        let mut design = nexmap_ground::samples::drawn();
        let page = nexmap_ground::samples::page(&nexmap_ground::samples::office(), "plan", &secret);
        let href = format!("data:image/svg+xml;base64,{}", STANDARD.encode(page));
        let page = nexmap_ground::picture::keep(&href, 42000., 29700.).unwrap();
        design.add_picture(&page);
        design.floor_plans.update("plan", |p| p.picture.as_mut().unwrap().picture_id = page.id.clone());
        // Without the foot of the page, where the title is.
        let part = nexmap_model::Rect { x: 0., y: 0., width: 2100., height: 1330. };
        nexmap_ground::plans::crop(&mut design, &"plan".into(), part).unwrap();
        assert!(crops(&design));
        let holds = |bytes: &[u8]| {
            let text = String::from_utf8_lossy(bytes).into_owned();
            let inside = text.split("base64,").skip(1).any(|part| {
                let own: String =
                    part.chars().take_while(|c| c.is_ascii_alphanumeric() || "+/=".contains(*c)).collect();
                nexmap_picture::embedded(&format!("data:image/svg+xml;base64,{own}"))
                    .is_some_and(|b| String::from_utf8_lossy(&b).contains(&secret))
            });
            inside || text.contains(&secret)
        };
        assert!(holds(to_json(&design).unwrap().as_bytes()), "the project keeps the whole page");
        for (kind, rack_picture) in [
            (Kind::Floor, RackPicture::Svg),
            (Kind::Floor, RackPicture::Pdf),
            (Kind::Package, RackPicture::Pdf),
        ] {
            let choices = Choices { kind, rack_picture, scale: 1, configs: false, ..Default::default() };
            let made = make(&design, &choices).unwrap();
            assert!(!holds(&made.bytes), "{kind:?}");
            if kind == Kind::Package {
                let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&made.bytes)).unwrap();
                let mut project = Vec::new();
                std::io::Read::read_to_end(&mut zip.by_name("project.nexmap").unwrap(), &mut project)
                    .unwrap();
                assert!(!holds(&project), "the file in the package");
                assert!(String::from_utf8_lossy(&project).contains("floorPlans"));
            }
        }
    }

    fn office() -> Document {
        templates::build("small-office").unwrap()
    }

    #[test]
    fn every_kind_makes_a_file_and_a_view_or_says_why_not() {
        for design in [office(), nexmap_running::examples::office(), Document::new("Empty")] {
            for kind in Kind::all() {
                let choices = Choices { kind, ..Default::default() };
                let view = view(&design, &choices).unwrap_or_else(|e| panic!("{kind:?}: {e}"));
                if !matches!(view, View::Nothing(..)) {
                    let made = make(&design, &choices).unwrap_or_else(|e| panic!("{kind:?}: {e}"));
                    assert!(!made.bytes.is_empty() && made.file_name.contains('.'), "{kind:?}");
                }
            }
        }
    }

    /// Where a long note has the first page to itself, the drawing is not said to be on it.
    #[test]
    fn the_first_page_of_a_sheet_is_called_what_it_is() {
        let caption = |letters: usize, rack_picture| {
            let mut design = nexmap_running::sizes::office();
            let (id, _) = nexmap_export::onesheet::help(&design).unwrap();
            nexmap_export::onesheet::write_help(&mut design, &id, &"call Ines ".repeat(letters / 10));
            let choices =
                Choices { kind: Kind::Sheet, sheet_paper: Paper::A4, rack_picture, ..Default::default() };
            match view(&design, &choices) {
                Ok(View::Picture { caption, .. }) => caption.unwrap_or_default(),
                _ => panic!("no picture"),
            }
        };
        for picture in [RackPicture::Pdf, RackPicture::Png] {
            assert!(caption(60, picture).contains("the whole of it"));
            let long = caption(6000, picture);
            assert!(long.contains("what to do if something goes wrong") && !long.contains("the whole"));
        }
    }

    #[test]
    fn the_name_and_the_day_go_where_there_is_a_place_for_them() {
        let mut design = office();
        design.racks.insert(nexmap_model::Rack::new("CR1", 12));
        let choices = |kind| Choices {
            kind,
            author: "Robin Example".into(),
            date: "2026-03-14".into(),
            ..Default::default()
        };
        let text =
            |choices: &Choices| String::from_utf8_lossy(&make(&design, choices).unwrap().bytes).into_owned();
        let blueprint =
            Choices { projection: Drawn::Blueprint, picture: Picture::Svg, ..choices(Kind::Diagram) };
        for choices in [
            blueprint,
            choices(Kind::Documentation),
            Choices { markdown: true, ..choices(Kind::Documentation) },
        ] {
            let text = text(&choices);
            assert!(text.contains("Robin Example") && text.contains("2026-03-14"), "{:?}", choices.kind);
            assert!(!super::make(&design, &Choices { author: String::new(), ..choices }).is_err());
        }
        // Nothing that is a list, or goes to a stranger, names anyone.
        for kind in [Kind::Inventory, Kind::Links, Kind::Viewer, Kind::SafeCopy] {
            assert!(!text(&choices(kind)).contains("Robin Example"), "{kind:?}");
        }
    }

    #[test]
    fn an_install_packet_comes_as_pictures_too() {
        let mut design = office();
        design.racks.insert(nexmap_model::Rack::new("CR1", 12));
        let made = make(
            &design,
            &Choices { kind: Kind::InstallPacket, packet_png: true, scale: 1, ..Default::default() },
        )
        .unwrap();
        assert!(made.file_name.ends_with(".zip"), "{}", made.file_name);
        assert!(String::from_utf8_lossy(&made.bytes).contains("page-01.png"));
        assert!(made.notes[0].contains("pages"));
    }

    #[test]
    fn a_protected_project_never_goes_out_plain() {
        let mut choices = Choices { kind: Kind::Package, ..Default::default() };
        choices.sealed = Sealed::Unread("The protected file could not be read.".into());
        assert!(make(&office(), &choices).is_err());
    }

    #[test]
    fn the_safe_copy_does_not_carry_the_project_name_in_its_own() {
        let mut design = office();
        design.project.name = "Harbour House".into();
        let made = make(&design, &Choices { kind: Kind::SafeCopy, ..Default::default() }).unwrap();
        assert!(!made.file_name.contains("Harbour"));
        assert!(!String::from_utf8(made.bytes).unwrap().contains("Harbour"));
    }

    #[test]
    fn a_package_says_as_many_services_as_the_plan() {
        let design = nexmap_running::examples::office();
        let tally = design.tally();
        assert!(tally.services > 1 && tally.hosts > 1);
        let listed = contents(&design, &Choices { kind: Kind::Package, ..Default::default() });
        let words = format!("{} services and {} hosts: a list and the plan", tally.services, tally.hosts);
        assert!(listed.iter().any(|(_, what)| what.as_ref() == words), "{listed:?}");
    }

    #[test]
    fn the_package_listing_matches_what_the_engine_packs() {
        let undrawn = {
            let mut design = nexmap_running::examples::home();
            let ids: Vec<Id> = design.devices.ids().cloned().collect();
            ids.iter().for_each(|id| {
                design.devices.update(id.as_str(), |d| (d.x, d.y) = (-9000., -9000.));
            });
            design
        };
        let mut floors = office();
        floors.floor_plans.insert(nexmap_model::FloorPlan::new(None, 100., 100.));
        for design in [office(), nexmap_running::examples::office(), undrawn, floors] {
            for labels in [true, false] {
                let choices = Choices { kind: Kind::Package, scale: 1, labels, ..Default::default() };
                let made = make(&design, &choices).unwrap();
                let zip = zip::ZipArchive::new(std::io::Cursor::new(&made.bytes[..])).unwrap();
                let listed = contents(&design, &choices);
                assert!(listed.iter().all(|(_, says)| !says.is_empty()), "{listed:?}");
                let is_in = |line: &str, file: &str| match line.strip_suffix('/') {
                    Some(folder) => file.starts_with(&format!("{folder}/")),
                    None => {
                        let (name, end) = file.split_once('.').unwrap();
                        let (own, ends) = line.split_once('.').unwrap();
                        own == name && ends.split(", .").any(|e| e == end)
                    }
                };
                let packed: Vec<String> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
                for file in &packed {
                    let lines = listed.iter().filter(|(line, _)| is_in(line, file)).count();
                    assert_eq!(lines, 1, "{file} in {listed:?}");
                }
                for (line, _) in &listed {
                    let ends = line.matches('.').count().max(1);
                    let files = packed.iter().filter(|file| is_in(line, file)).count();
                    assert!(files == ends || line.ends_with('/') && files > 0, "{line}");
                }
            }
        }
    }

    /// Each switch for columns is about some that are there, and no list has such columns without one.
    #[test]
    fn every_column_that_can_go_has_a_switch() {
        let mut design = nexmap_running::examples::office();
        let id = design.devices.iter().find(|d| nexmap_rack::ordering::is_a_part(d)).unwrap().id.clone();
        design.racks.insert(nexmap_model::Rack::new("Rack 1", 12));
        let rack = design.racks.at(0).unwrap().id.clone();
        design.devices.update(id.as_str(), |d| {
            (d.rack_id, d.ru, d.price_usd) = (Some(rack), Some(1), Some(100.));
        });
        for kind in Kind::all() {
            let Ok(View::Table { headings, .. }) = view(&design, &Choices { kind, ..Default::default() })
            else {
                assert!(kind.columns().is_empty(), "{kind:?}");
                continue;
            };
            let mut had: Vec<Group> = headings.iter().filter_map(|h| Group::of(h)).collect();
            had.dedup();
            let own: Vec<Group> = kind.columns().iter().map(|c| c.0).collect();
            assert!(Group::ALL.iter().all(|g| had.contains(g) == own.contains(g)), "{kind:?} {had:?}");
        }
    }

    #[test]
    fn a_table_is_read_back_as_it_was_written() {
        let (rows, total) = cells("a,\"b, \"\"c\"\"\"\r\n1,\"two\nlines\"\r\n3,4\r\n", 2);
        assert_eq!((rows.len(), total), (2, 3));
        assert_eq!(rows[0], ["a", "b, \"c\""]);
        assert_eq!(rows[1], ["1", "two lines"]);
    }

    #[test]
    fn whose_design_it_is_stays_out_where_names_do() {
        let mut design = office();
        design.set_logos(&Logos { organisation: "Kestrel Works".into(), ..Logos::default() });
        let holds = |choices: &Choices| {
            let made = make(&design, choices).unwrap();
            made.bytes.windows(13).any(|w| w == b"Kestrel Works")
        };
        let blueprint = Choices { picture: Picture::Svg, projection: Drawn::Blueprint, ..Default::default() };
        assert!(blueprint.takes_logo(&design) && holds(&blueprint));
        assert!(!holds(&Choices { labels: false, ..blueprint.clone() }), "without names");
        assert!(!holds(&Choices { logo: false, ..blueprint.clone() }), "switched off");
        assert!(!holds(&Choices { kind: Kind::SafeCopy, ..Default::default() }));
        let words = Choices { kind: Kind::Documentation, markdown: true, ..Default::default() };
        assert!(holds(&words) && !holds(&Choices { logo: false, ..words }));
        assert!(!Choices::default().label.logo, "labels are small");
        assert!(!blueprint.takes_logo(&office()));
    }

    #[test]
    fn pages_of_a_pdf_are_counted() {
        let choices = Choices { kind: Kind::Pdf, ..Default::default() };
        let made = make(&office(), &choices).unwrap();
        assert!(page_count(&made).is_some_and(|n| n >= 1));
    }
}
