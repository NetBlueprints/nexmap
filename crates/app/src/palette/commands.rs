//! Every action in the app, with its name and where it works. The palette, the
//! shortcut sheet, the settings and the menus all read this one list.

use std::fmt;

use gpui_kit::{Action, App};
use nexmap_art::Icon;

use crate::{
    editor as e, ground as g, home as h, keys as k, menus::Offered, rack, running as p, settings, transfer,
};

/// Where an action works.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
    Everywhere,
    /// The project library.
    Home,
    Diagram,
    Racks,
    /// What runs on the machines.
    Plan,
    /// Where things stand on the floors.
    Floors,
    /// Formatted text, while it has the keyboard.
    Writing,
}

impl Scope {
    pub const ALL: [Self; 7] =
        [Self::Everywhere, Self::Diagram, Self::Racks, Self::Plan, Self::Floors, Self::Home, Self::Writing];

    pub fn label(self) -> &'static str {
        match self {
            Self::Everywhere => "Everywhere",
            Self::Home => "Project library",
            Self::Diagram => "Diagram",
            Self::Racks => "Racks",
            Self::Plan => crate::running::name(),
            Self::Floors => crate::ground::name(),
            Self::Writing => "While writing",
        }
    }
}

/// What has to be so before an action is worth offering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Needs {
    Nothing,
    /// An open project.
    Project,
    /// Something selected.
    Selection,
    /// Several things selected.
    Several,
    /// One device selected.
    Device,
    /// Left out of the palette: it only makes sense from the keyboard.
    Keyboard,
}

pub struct Command {
    pub title: &'static str,
    pub scope: Scope,
    pub icon: Icon,
    pub needs: Needs,
    /// Other words people look for it by, in lower case.
    pub also: &'static str,
    pub action: fn() -> Box<dyn Action>,
    /// Where new keys are listened for.
    context: &'static str,
}

impl fmt::Debug for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl Command {
    pub fn all() -> impl Iterator<Item = &'static Self> {
        COMMANDS.iter()
    }

    /// The action's own name, such as "canvas::Undo". It is what is stored.
    pub fn name(&self) -> &'static str {
        (self.action)().name()
    }

    pub fn named(name: &str) -> Option<&'static Self> {
        COMMANDS.iter().find(|c| c.name() == name)
    }

    /// Whether it begins something of Lifelines. Whoever has that off is not offered it, also
    /// in a project that has services.
    pub fn begins_lifelines(&self) -> bool {
        self.name() == "app::NewServices"
    }

    /// The same for the floors.
    pub fn begins_floors(&self) -> bool {
        self.name() == "app::NewFloors"
    }

    /// The commands there are for somebody with these settings.
    pub fn offered(cx: &App) -> impl Iterator<Item = &'static Self> {
        let (services, floors) = settings::with(cx, |s| (s.services, s.floors));
        // A project that has some of it shows that side, also while it is off.
        let here = crate::menus::offered(cx).unwrap_or(Offered { services, floors });
        Self::all().filter(move |c| match (c.scope, c.name()) {
            _ if c.begins_lifelines() => services,
            _ if c.begins_floors() => floors,
            (Scope::Plan, _) | (_, "app::OpenServices") => services || here.services,
            (Scope::Floors, _) | (_, "app::OpenFloors" | "app::ShowOnFloor") => floors || here.floors,
            _ => true,
        })
    }

    /// The other words it is found by, without those for what is off.
    pub fn words(&self, lifelines: bool) -> String {
        const OF_LIFELINES: [&str; 2] = ["lifelines", "services"];
        // The way there is only offered where there is something of it, also while it is off.
        let way = self.name() == "app::OpenServices";
        let kept = |w: &&str| lifelines || way || !OF_LIFELINES.contains(w);
        self.also.split(' ').filter(kept).collect::<Vec<_>>().join(" ")
    }

    pub fn context(&self) -> &'static str {
        self.context
    }
}

macro_rules! commands {
    ($($scope:ident $context:literal { $($title:literal $icon:ident $needs:ident $also:literal => $action:expr;)* })*) => {
        static COMMANDS: &[Command] = &[$($(Command {
            title: $title,
            scope: Scope::$scope,
            icon: Icon::$icon,
            needs: Needs::$needs,
            also: $also,
            action: || Box::new($action),
            context: $context,
        }),*),*];
    };
}

commands! {
    Everywhere "Shell" {
        "Search and commands" Search Keyboard "palette command" => k::OpenPalette;
        "Save" Save Project "write file store" => k::Save;
        "New project" NewFile Nothing "create blank template start" => k::NewProject;
        "New network diagram" Topology Nothing "create project blank template start draw" => k::NewDiagram;
        "New project of what runs" Isometric Nothing "create services docker virtual machines containers lifelines start" => k::NewServices;
        "New project from a floor plan" Location Nothing "create whereabouts pdf building rooms start where things stand" => k::NewFloors;
        "New rack design" Rack Nothing "create project cabinet template start server room" => k::NewRackDesign;
        "Find the mistake: a guided example" Star Nothing "learn tutorial help first steps start practice lesson" => k::StartExample;
        "Open a file" FolderOpen Nothing "load import nexmap" => k::OpenFile;
        "Go to the project library" ArrowLeft Project "home all projects close back" => k::GoHome;
        "Go to the diagram" Topology Project "network designer switch" => k::OpenDiagram;
        "Go to what runs here" Isometric Project "lifelines services plan docker virtual machines what stops if dependencies switch" => k::OpenServices;
        "Go to the floors" Location Project "whereabouts floor plan plans rooms building where things stand switch" => k::OpenFloors;
        "Show where it stands" Location Project "whereabouts floor plan room place find locate" => k::ShowOnFloor;
        "Go back to where you came from" ArrowLeft Project "previous side return link" => k::GoBack;
        "Go to the racks" Rack Project "rack designer cabinet switch" => k::OpenRacks;
        "Present" Fullscreen Project "presentation full screen slideshow show read-only" => k::Present;
        "Topology outline" Docs Project "text list screen reader accessibility read summary" => k::ShowOutline;
        "Version history" History Project "earlier versions restore snapshot named backup" => k::ShowHistory;
        "Compare with a file" Compare Project "colleague diff changes other" => k::CompareFile;
        "Import" Import Project "csv excel xlsx spreadsheet table services drawio visio configuration picture floor plan" => e::Import;
        "Export" Export Project "pdf svg png print document drawing schedule packet handoff package zip" => e::Export;
        "Logo" Image Project "brand company organisation picture letterhead light dark" => k::EditLogo;
        "Protect with a password" Lock Project "encrypt secure change remove" => transfer::SetPassword;
        "Save a safe copy" Redact Project "redact share anonymous private" => transfer::SafeCopy;
        "Add rack gear to the diagram" Topology Project "racks devices missing draw network cabled" => k::AddRackGear;
        "Settings" Settings Nothing "preferences options theme grid" => k::OpenSettings;
        "Save settings to a file" Settings Nothing "export backup preferences" => k::SaveSettings;
        "Read settings from a file" Settings Nothing "import preferences" => k::ReadSettings;
        "Change between light and dark" ThemeDark Nothing "theme mode appearance" => k::ToggleTheme;
        "Turn sound on or off" Sound Nothing "mute volume audio" => k::ToggleSound;
        "Turn motion on or off" Play Nothing "animations animation effects moving fade reduce calm still accessibility" => k::ToggleMotion;
        "Full screen" Maximise Nothing "window" => k::ToggleFullScreen;
        "Take the tour" Star Nothing "learn tutorial help first steps welcome show me around onboarding" => k::TakeTour;
        "Tour of what's new" Star Nothing "learn tutorial help changes version move cables materials order table services" => k::TourNews;
        "Read the guide" External Nothing "manual documentation help how to browser website" => k::ReadGuide;
        "Keyboard shortcuts" Keyboard Nothing "keys help cheat sheet hotkeys" => k::ShowShortcuts;
        "Glossary" Docs Nothing "help words meaning terms dictionary" => k::ShowGlossary;
        "About NexMap" Info Nothing "version licences help credits" => k::ShowAbout;
        "What's new" Star Nothing "changelog release notes versions changes help" => k::ShowNews;
        "Check for updates" Refresh Nothing "new version upgrade install latest" => k::CheckForUpdates;
        "Report a problem" Warning Nothing "bug issue crash broken help feedback github" => k::ReportProblem;
        "Quit" Close Nothing "exit close" => k::Quit;
    }
    Diagram "Canvas" {
        "Undo" Undo Nothing "back" => e::Undo;
        "Redo" Redo Nothing "again" => e::Redo;
        "Select everything" Select Nothing "all" => e::SelectAll;
        "Copy" Copy Selection "" => e::Copy;
        "Cut" Cut Selection "" => e::Cut;
        "Paste" Paste Nothing "" => e::Paste;
        "Duplicate" Duplicate Selection "copy" => e::Duplicate;
        "Delete" Trash Selection "remove" => e::Delete;
        "Rename" Edit Selection "label text" => e::Rename;
        "Group" Group Several "together" => e::Group;
        "Ungroup" Ungroup Selection "apart" => e::Ungroup;
        "Lock or unlock" Lock Selection "fix pin" => e::ToggleLock;
        "Bring to front" BringForward Selection "above order" => e::BringToFront;
        "Send to back" SendBackward Selection "below order" => e::SendToBack;
        "Align left" AlignLeft Several "" => e::AlignLeft;
        "Align centre" AlignCentre Several "center" => e::AlignCentre;
        "Align right" AlignRight Several "" => e::AlignRight;
        "Align top" AlignTop Several "" => e::AlignTop;
        "Align middle" AlignMiddle Several "" => e::AlignMiddle;
        "Align bottom" AlignBottom Several "" => e::AlignBottom;
        "Space out across" DistributeHorizontal Several "distribute evenly horizontal" => e::DistributeAcross;
        "Space out down" DistributeVertical Several "distribute evenly vertical" => e::DistributeDown;
        "Tidy up" Tidy Nothing "straighten clean align layout" => e::TidyUp;
        "Arrange in rows" Topology Nothing "auto layout automatic hierarchy" => e::ArrangeInRows;
        "Show or hide rack-only gear" Rack Nothing "physical power panel passive filter layer hidden" => e::ToggleRackGear;
        "Show the whole design again" Fit Nothing "leave site building floor room back all focus" => e::LeaveSite;
        "Add a device" Plus Nothing "new insert" => e::AddDevice;
        "Add a backup beside it" Duplicate Device "redundant twin spare resilience" => e::AddTwin;
        "Add a task about this device" Tasks Device "to do reminder work job" => e::AddTask;
        "Assign addresses" Address Nothing "auto ip automatic every device" => e::AssignAddresses;
        "Segment into a subnet" Address Selection "new network range group" => e::SegmentSelection;
        "Address the ports" Port Nothing "interfaces ip automatic fill in" => e::AddressPorts;
        "Join into one network" Topology Several "fabric weave mesh connect links together" => e::JoinTogether;
        "Join to the hub" Connect Several "star switch connect links spokes" => e::JoinToHub;
        "Connect to the internet" Isp Nothing "uplink provider isp way out" => e::ConnectToInternet;
        "Route links round devices" Link Nothing "auto route avoid detour bends clean" => e::RouteAround;
        "Isometric view" Isometric Nothing "3d toggle 2d flat" => e::ToggleIsometric;
        "Blueprint" Blueprint Nothing "technical drawing paper" => e::ToggleBlueprint;
        "Stress test" StressTest Nothing "scan single points of failure what if break simulate outage" => e::ToggleStressTest;
        "Fit to window" Fit Nothing "zoom everything screen" => e::Fit;
        "Zoom in" ZoomIn Nothing "bigger closer" => e::ZoomIn;
        "Zoom out" ZoomOut Nothing "smaller further" => e::ZoomOut;
        "Actual size" ActualSize Nothing "zoom 100%" => e::ActualSize;
        "Zoom to the selection" Focus Selection "" => e::ZoomToSelection;
        "Show or hide the map" Minimap Nothing "minimap overview" => e::ToggleMinimap;
        "Snap to grid" Snap Nothing "align" => e::ToggleGridSnap;
        "Select tool" Select Nothing "pointer arrow" => e::SelectTool;
        "Lasso tool" Lasso Nothing "draw round" => e::LassoTool;
        "Pan tool" Pan Nothing "move the view hand" => e::PanTool;
        "Connect tool" Connect Nothing "add a link cable draw line" => e::ConnectTool;
        "Note tool" Note Nothing "add a write text callout comment" => e::NoteTool;
        "Zone tool" Zone Nothing "add a draw shape area rectangle box" => e::ZoneTool;
        "Move left" ArrowLeft Keyboard "nudge" => e::NudgeLeft;
        "Move right" ArrowRight Keyboard "nudge" => e::NudgeRight;
        "Move up" ChevronUp Keyboard "nudge" => e::NudgeUp;
        "Move down" ChevronDown Keyboard "nudge" => e::NudgeDown;
        "Move further left" ArrowLeft Keyboard "nudge" => e::ShoveLeft;
        "Move further right" ArrowRight Keyboard "nudge" => e::ShoveRight;
        "Move further up" ChevronUp Keyboard "nudge" => e::ShoveUp;
        "Move further down" ChevronDown Keyboard "nudge" => e::ShoveDown;
        "Next device" ArrowRight Keyboard "" => e::NextDevice;
        "Previous device" ArrowLeft Keyboard "" => e::PreviousDevice;
        "Select the device you are on" Check Keyboard "" => e::ToggleDevice;
        "Open the menu for what is selected" Menu Keyboard "context right click" => e::OpenMenu;
        "Step back or clear the selection" Close Keyboard "escape cancel deselect" => e::Cancel;
    }
    Diagram "Workbench" {
        "Find a device or link" Search Nothing "search jump" => e::Find;
        "Edit as text" Terminal Nothing "nextext type network code" => e::OpenNexText;
        "Compare versions" Compare Nothing "diff history changes" => e::CompareVersions;
        "Check a path" PathCheck Nothing "reach trace route ping" => e::CheckPath;
        "Show problems" Validate Nothing "checks validation issues errors warnings" => e::ShowIssues;
        "Show the inventory" Inventory Nothing "devices table list" => e::ShowInventory;
        "Show the links" Link Nothing "connections table list" => e::ShowLinks;
        "Show the IP plan" Address Nothing "subnets addresses gateway" => e::ShowIpPlan;
        "Show the VLANs" Vlan Nothing "" => e::ShowVlans;
        "Show the racks as a table" Rack Nothing "space power weight units list" => e::ShowRackTable;
        "Show the places" Location Nothing "sites buildings floors rooms rows locations tree" => e::ShowPlaces;
        "Overview of sites" Location Nothing "buildings floors rooms map wan cards go to jump find branch" => e::ShowSites;
        "Tidy by site" Tidy Nothing "building floor room group layout arrange separate containers" => e::TidyBySite;
        "Starter configuration" Terminal Nothing "config cli commands ios junos device" => e::ShowConfig;
        "Ports and parts of the device" Port Selection "edit compose power supply card module template layout" => e::EditPorts;
        "Make labels" QrLabel Nothing "print cable port device sticker tape" => e::MakeLabels;
        "Show health" Health Nothing "score resilience redundancy single points of failure" => e::ShowHealth;
        "What helps most?" Health Nothing "add improve next backup redundancy resilience advice recommend weak safer budget money spend buy cost invest" => e::WhatHelps;
        "Show the rules" Rule Nothing "promises invariants" => e::ShowRules;
        "Fix what is safe" Validate Nothing "problems checks repair automatic" => e::FixSafe;
        "Fix the rules" Rule Nothing "restore repair broken all" => e::FixRules;
        "Save the rules as a file" Export Nothing "standards share nexrules" => e::SaveRules;
        "Load rules from a file" Import Nothing "standards share nexrules" => e::LoadRules;
        "Make the change a rule took back" Undo Nothing "enforced anyway refused blocked allow" => e::AllowRefused;
        "Subnet calculator" Measure Nothing "cidr mask range" => e::OpenCalculator;
        "Keep this view" Show Nothing "save zoom position" => e::KeepView;
        "Colour by VLAN" ColourBy Nothing "color" => e::ColourByVlan;
        "Colour by subnet" ColourBy Nothing "color" => e::ColourBySubnet;
        "Colour by site" ColourBy Nothing "color" => e::ColourBySite;
        "Colour by location" ColourBy Nothing "color room building" => e::ColourByLocation;
        "Colour by status" ColourBy Nothing "color" => e::ColourByStatus;
        "Colour by vendor" ColourBy Nothing "color maker" => e::ColourByVendor;
        "Colour by cable" ColourBy Nothing "color kind fibre copper dac" => e::ColourByCable;
        "Colour by nothing" ColourBy Nothing "color off plain" => e::NoColours;
        "Show or hide the library" SidebarLeft Nothing "panel devices sidebar" => e::ToggleLibrary;
        "Show or hide the inspector" SidebarRight Nothing "panel details sidebar" => e::ToggleInspector;
        "Show or hide the panels" BottomPanel Nothing "bottom tables" => e::TogglePanel;
        "Next part of the window" ArrowRight Keyboard "region focus" => e::NextRegion;
        "Previous part of the window" ArrowLeft Keyboard "region focus" => e::PreviousRegion;
    }
    Writing "Writer" {
        "Bold" Bold Keyboard "strong format" => e::Bold;
        "Italic" Italic Keyboard "emphasis format" => e::Italic;
        "Underline" Underline Keyboard "format" => e::Underline;
        "Code in the line" InlineCode Keyboard "monospace format" => e::InlineCode;
    }
    Racks "RackDesigner" {
        "Undo" Undo Nothing "back" => rack::Undo;
        "Redo" Redo Nothing "again" => rack::Redo;
        "Find in the racks" Search Nothing "search gear" => rack::Find;
        "Add a rack" Plus Nothing "cabinet template new" => rack::AddRack;
        "New room" Location Nothing "area zone group racks place add" => rack::NewArea;
        "Look at one room, or all" Focus Nothing "area focus alone zoom" => rack::FocusArea;
        "Close or open a room" Location Nothing "collapse expand fold area" => rack::FoldArea;
        "All rooms" Table Nothing "areas list manage rename delete merge order" => rack::ShowRooms;
        "Move to room" Location Nothing "area racks put into" => rack::MoveToRoom;
        "Rename the device, cable, room or rack" Edit Nothing "area name title label" => rack::Rename;
        "Open the menu of what is chosen" More Keyboard "context right click" => rack::OpenMenu;
        "Overview of all racks" Fit Nothing "areas rooms everything whole row small" => rack::ShowOverview;
        "See the other side" Rotate Nothing "front rear flip back" => rack::FlipSide;
        "One rack or the whole row" Rack Nothing "single toggle" => rack::ToggleRow;
        "See the racks in 3D" Isometric Nothing "three dimensions room solid perspective flat" => rack::ShowIn3d;
        "3D from the corner" Isometric Nothing "three-quarter angle view" => rack::ViewCorner;
        "3D from the front" Isometric Nothing "view" => rack::ViewFront;
        "3D from the rear" Isometric Nothing "view back behind" => rack::ViewRear;
        "3D from the left" Isometric Nothing "view side" => rack::ViewLeft;
        "3D from the right" Isometric Nothing "view side" => rack::ViewRight;
        "Side panels on or off" Isometric Nothing "3d cabinet sides cover" => rack::ToggleSides;
        "Doors on or off" Isometric Nothing "3d cabinet door mesh open" => rack::ToggleDoors;
        "Show or hide names" Tag Nothing "labels" => rack::ToggleNames;
        "Show or hide cables" Cable Nothing "leads" => rack::ToggleCables;
        "Fail power feed A" Power Nothing "what if outage dark" => rack::FailA;
        "Fail power feed B" Power Nothing "what if outage dark" => rack::FailB;
        "What helps most?" Health Nothing "add improve next power feed redundancy resilience advice recommend safer suggestions budget money spend buy cost invest" => rack::WhatHelps;
        "Fit to window" Fit Nothing "zoom everything" => rack::Fit;
        "Zoom in" ZoomIn Nothing "bigger" => rack::ZoomIn;
        "Zoom out" ZoomOut Nothing "smaller" => rack::ZoomOut;
        "Select everything" Select Nothing "all" => rack::SelectAll;
        "Take out of the rack" Export Selection "unmount remove" => rack::Unmount;
        "Delete" Trash Selection "remove" => rack::Delete;
        "Copy gear or the rack" Copy Nothing "clipboard" => rack::Copy;
        "Paste into the rack" Paste Nothing "clipboard insert" => rack::Paste;
        "Duplicate gear or the rack" Duplicate Nothing "copy again" => rack::Duplicate;
        "Clone this rack" Rack Nothing "duplicate copy cabinet" => rack::CloneRack;
        "Cable tool" Connect Nothing "patch lead wire draw connect" => rack::UseCableTool;
        "Connect ports" Port Nothing "cable patch list choose join" => rack::ConnectPorts;
        "Ports and parts of a device" Port Selection "edit compose power supply card module template layout" => rack::EditPorts;
        "Key of the cables" ColourBy Nothing "legend kinds copper fibre power dac show hide" => rack::ShowKinds;
        "Continue the run of cables" Cable Nothing "next repeat more ports" => rack::ContinueRun;
        "Wire a patch panel front to back" PatchPanel Selection "pass through faces couple" => rack::WirePanel;
        "Patch from the diagram" Cable Nothing "links cables make add" => rack::PatchFromDiagram;
        "Paste a parts list" Paste Nothing "mount add gear bill of materials" => rack::PasteParts;
        "Estimate cable lengths" Measure Nothing "feet metres meters missing" => rack::EstimateLengths;
        "Estimate many cable lengths anew" Measure Nothing "again replace typed feet metres meters all" => rack::EstimateAnew;
        "Number the cables" Tag Nothing "label pattern scheme many all names" => rack::NumberCables;
        "Show the cable schedule" Table Nothing "list patch cables" => rack::ShowCables;
        "Show the power cords" Power Nothing "schedule list outlets" => rack::ShowCords;
        "Show the power strips" Ups Nothing "schedule list pdu load" => rack::ShowStrips;
        "Show the materials" Inventory Nothing "parts bill order bom schedule list" => rack::ShowMaterials;
        "Show the rooms" Location Nothing "areas schedule list space power weight" => rack::ShowAreas;
        "Show the cables between rooms" Cable Nothing "areas runs schedule list lengths" => rack::ShowBetween;
        "Show what is drawn against what is patched" Compare Nothing "cabling diagram differences reconcile settle" => rack::ShowCompare;
        "Add a note to the rack" Note Nothing "text callout label" => rack::AddNote;
        "Add a title block to the rack" Docs Nothing "note date project drawing" => rack::AddTitleBlock;
        "Add a legend to the rack" ColourBy Nothing "note cable colours key" => rack::AddLegend;
        "Move a note, rack or room left" ArrowLeft Keyboard "nudge area" => rack::NoteLeft;
        "Move a note, rack or room right" ArrowRight Keyboard "nudge area" => rack::NoteRight;
        "Select the gear above" ChevronUp Keyboard "" => rack::SelectUp;
        "Select the gear below" ChevronDown Keyboard "" => rack::SelectDown;
        "Add the gear above" ChevronUp Keyboard "extend" => rack::ExtendUp;
        "Add the gear below" ChevronDown Keyboard "extend" => rack::ExtendDown;
        "Rack to the left" ArrowLeft Keyboard "" => rack::RackLeft;
        "Rack to the right" ArrowRight Keyboard "" => rack::RackRight;
        "Move gear or a note up" ChevronUp Keyboard "" => rack::MoveUp;
        "Move gear or a note down" ChevronDown Keyboard "" => rack::MoveDown;
        "Turn the 3D view left" Rotate Keyboard "orbit" => rack::TurnLeft;
        "Turn the 3D view right" Rotate Keyboard "orbit" => rack::TurnRight;
        "Raise the 3D view" ChevronUp Keyboard "tilt orbit" => rack::TiltUp;
        "Lower the 3D view" ChevronDown Keyboard "tilt orbit" => rack::TiltDown;
        "Slide the 3D view left" ArrowLeft Keyboard "pan" => rack::SlideLeft;
        "Slide the 3D view right" ArrowRight Keyboard "pan" => rack::SlideRight;
        "Slide the 3D view up" ChevronUp Keyboard "pan" => rack::SlideUp;
        "Slide the 3D view down" ChevronDown Keyboard "pan" => rack::SlideDown;
        "Half width while placing" Measure Keyboard "" => rack::ToggleHalf;
        "Put down what is in the hand" Check Keyboard "place mount" => rack::Confirm;
        "Step back or clear the selection" Close Keyboard "escape cancel" => rack::Cancel;
    }
    Plan "Plan" {
        "Undo" Undo Nothing "back" => p::Undo;
        "Redo" Redo Nothing "again" => p::Redo;
        "Add a service" Plus Nothing "new insert docker container virtual machine program what runs" => p::AddService;
        "Add people" People Nothing "team person user who uses" => p::AddPeople;
        "Type in what there is" Keyboard Nothing "list quick write outline lab network text enter all" => p::TypeIn;
        "Paste a Compose file" Import Nothing "docker compose yaml yml import containers" => p::ReadCompose;
        "What stops if\u{2026}?" StressTest Nothing "impact failure outage simulate break depends" => p::WhatStops;
        "What to start first after a power cut" Power Nothing "start order bring back again boot restart outage blackout sequence up" => p::StartOrder;
        "What helps most?" Health Nothing "add improve next backup redundancy resilience advice recommend weak safer budget money spend buy cost invest" => p::WhatHelps;
        "Say that one thing needs another" Connect Nothing "join tool depends dependency connect" => p::JoinTool;
        "By machine or by need" Blueprint Nothing "arrange arrangement turn layout" => p::Turn;
        "See it as a sheet" Docs Nothing "one page whole overview handover poster print document view" => p::ToSheet;
        "The next page of the sheet" ArrowRight Keyboard "forward" => p::NextPage;
        "The page before, of the sheet" ArrowLeft Keyboard "back" => p::PreviousPage;
        "Take what is chosen on the sheet" Check Keyboard "open enter" => p::Enter;
        "See it as rooms" Isometric Nothing "playful place house office cat accident view" => p::ToRooms;
        "See it as a plan" Blueprint Nothing "professional document view back" => p::ToPlan;
        "Unplug, or plug in again" Power Keyboard "rooms pull cable cord" => p::Unplug;
        "Find anything here" Search Nothing "search service address port" => p::Find;
        "Rename" Edit Nothing "name title" => p::Rename;
        "Move to another machine" ArrowRight Nothing "run on host migrate" => p::MoveTo;
        "Copy" Copy Nothing "clipboard" => p::Copy;
        "Paste" Paste Nothing "clipboard insert" => p::Paste;
        "Make another like it" Duplicate Nothing "copy again" => p::Duplicate;
        "Delete" Trash Nothing "remove" => p::Delete;
        "Show where the machine is drawn" Topology Nothing "diagram rack device" => p::ShowDrawn;
        "Fit to window" Fit Nothing "zoom everything" => p::Fit;
        "Zoom in" ZoomIn Nothing "bigger" => p::ZoomIn;
        "Zoom out" ZoomOut Nothing "smaller" => p::ZoomOut;
        "Show or hide the library" SidebarLeft Nothing "panel services sidebar" => p::ToggleLibrary;
        "Show or hide the details" SidebarRight Nothing "panel inspector sidebar" => p::TogglePanel;
        "Go to the thing above" ChevronUp Keyboard "" => p::Up;
        "Go to the thing below" ChevronDown Keyboard "" => p::Down;
        "Go to the thing at the left" ArrowLeft Keyboard "" => p::Left;
        "Go to the thing at the right" ArrowRight Keyboard "" => p::Right;
        "Open the menu of what is chosen" More Keyboard "context right click" => p::OpenMenu;
        "Step back or clear the selection" Close Keyboard "escape cancel put back" => p::PutBack;
    }
    Floors "Floors" {
        "Undo" Undo Nothing "back" => g::Undo;
        "Redo" Redo Nothing "again" => g::Redo;
        "Add a device to the floor" Plus Nothing "new insert place access point camera printer phone computer" => g::AddDevice;
        "Add a floor plan" Image Nothing "new pdf picture drawing scan storey level import" => g::AddPlan;
        "Add another page of the same file" Docs Nothing "pdf floor plan next" => g::AddPage;
        "Add an empty floor" Plus Nothing "new floor plan storey level building" => g::AddFloor;
        "Set the scale of the floor" Measure Nothing "size length calibrate how large 1:100" => g::SetScale;
        "Show only a part of the page" Lasso Nothing "crop cut trim floor plan" => g::Crop;
        "Turn the floor" Rotate Nothing "rotate quarter plan" => g::TurnFloor;
        "Straighten the floor" AlignMiddle Nothing "crooked scan rotate level" => g::Straighten;
        "Line up the picture with the rooms" Snap Nothing "align floor plan move" => g::LineUp;
        "Draw a room" Shape Nothing "outline walls tool" => g::RoomTool;
        "Choose and move things" Select Nothing "select tool pointer" => g::SelectTool;
        "Measure between two points" Measure Nothing "length distance tool ruler" => g::MeasureTool;
        "Put all of this room here" Location Nothing "place devices racks" => g::PutAllHere;
        "Rename it, or say which room it is" Edit Nothing "name call device rack room" => g::SayRoom;
        "Connect it to a port" Cable Nothing "plug cable switch panel rack join" => g::Connect;
        "Turn to the right" Rotate Nothing "rotate clockwise front direction" => g::TurnRight;
        "Turn to the left" RotateLeft Nothing "rotate front direction" => g::TurnLeft;
        "Choose everything in the room or on the floor" Select Nothing "select all several" => g::ChooseAll;
        "Align left" AlignLeft Several "line up" => g::AlignLeft;
        "Align centre" AlignCentre Several "center line up" => g::AlignCentre;
        "Align right" AlignRight Several "line up" => g::AlignRight;
        "Align top" AlignTop Several "line up" => g::AlignTop;
        "Align middle" AlignMiddle Several "line up" => g::AlignMiddle;
        "Align bottom" AlignBottom Several "line up" => g::AlignBottom;
        "Space out across" DistributeHorizontal Several "distribute evenly horizontal" => g::SpaceAcross;
        "Space out down" DistributeVertical Several "distribute evenly vertical" => g::SpaceDown;
        "Take off the plan" Trash Nothing "delete remove walls room" => g::Delete;
        "Show where it is drawn" Topology Nothing "diagram rack device open" => g::ShowDrawn;
        "The next floor" ChevronDown Nothing "down page" => g::NextFloor;
        "The floor before" ChevronUp Nothing "up page previous" => g::PreviousFloor;
        "Rename the floor" Edit Nothing "name call storey level" => g::RenameFloor;
        "Move the floor up in the list" ChevronUp Nothing "order sort storey" => g::FloorUp;
        "Move the floor down in the list" ChevronDown Nothing "order sort storey" => g::FloorDown;
        "Delete the plan of the floor" Trash Nothing "remove storey" => g::DeleteFloor;
        "Search all floors" Search Nothing "find device rack room person address serial number where" => g::Find;
        "Fit to window" Fit Nothing "zoom everything" => g::Fit;
        "Zoom in" ZoomIn Nothing "bigger" => g::ZoomIn;
        "Zoom out" ZoomOut Nothing "smaller" => g::ZoomOut;
        "Show or hide the floors" SidebarLeft Nothing "panel list sidebar" => g::ToggleList;
        "Show or hide the details" SidebarRight Nothing "panel inspector sidebar" => g::TogglePanel;
        "Take the last corner back" Undo Keyboard "" => g::Back;
        "Step back or clear the selection" Close Keyboard "escape cancel put back" => g::PutBack;
    }
    Floors "Ground" {
        "Put down, close the room, or keep it chosen" Check Keyboard "enter place finish select several add" => g::Enter;
        "The next thing on the floor" ArrowRight Keyboard "" => g::NextThing;
        "The thing before, on the floor" ArrowLeft Keyboard "" => g::PreviousThing;
        "Move it up" ChevronUp Keyboard "" => g::Up;
        "Move it down" ChevronDown Keyboard "" => g::Down;
        "Move it to the left" ArrowLeft Keyboard "" => g::Left;
        "Move it to the right" ArrowRight Keyboard "" => g::Right;
        "Move it further up" ChevronUp Keyboard "" => g::FurtherUp;
        "Move it further down" ChevronDown Keyboard "" => g::FurtherDown;
        "Move it further left" ArrowLeft Keyboard "" => g::FurtherLeft;
        "Move it further right" ArrowRight Keyboard "" => g::FurtherRight;
        "Open the menu of what is chosen" More Keyboard "context right click" => g::OpenMenu;
    }
    Home "Home" {
        "Search the library" Search Keyboard "find palette" => h::Search;
        "Overview" Dashboard Nothing "start next attention" => h::ShowOverview;
        "All projects" Topology Nothing "list designs" => h::ShowProjects;
        "Tasks" Tasks Nothing "to do" => h::ShowTasks;
        "Trash" Trash Nothing "deleted bin" => h::ShowTrash;
        "Projects as cards" Dashboard Nothing "grid layout" => h::ShowGrid;
        "Projects as a table" Table Nothing "list layout" => h::ShowTable;
        "Projects by status" Layers Nothing "board columns kanban" => h::ShowBoard;
        "Undo the last change" Undo Nothing "back" => h::Undo;
        "Redo the last change" Redo Nothing "again" => h::Redo;
        "Look for files again" Refresh Nothing "reload rescan" => h::Refresh;
    }
    Home "HomeList" {
        "Open the project" FolderOpen Keyboard "" => h::Open;
        "Show its details" Info Keyboard "drawer" => h::Details;
        "Pin or unpin" Pin Keyboard "" => h::Pin;
        "Rename the project" Edit Keyboard "" => h::Rename;
        "Duplicate the project" Duplicate Keyboard "" => h::Duplicate;
        "Move to the trash" Trash Keyboard "" => h::Trash;
        "Select every project" Select Keyboard "" => h::SelectAll;
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_command_is_listed_once_and_can_be_found_by_name() {
        let mut names = HashSet::new();
        for command in Command::all() {
            assert!(names.insert(command.name()), "{} is listed twice", command.name());
            assert_eq!(Command::named(command.name()).map(|c| c.title), Some(command.title));
            assert_eq!(command.also, command.also.to_lowercase());
        }
    }
}
