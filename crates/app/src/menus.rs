//! The menu bar. macOS shows it at the top of the screen. The same actions are in
//! the palette, the editor's own menu and the shortcuts on every system.

use gpui_kit::{Action, App, Global, Menu, MenuItem, OsAction, SystemMenuType};

use crate::{
    editor as e, ground as g, home as h, keys as k, palette::commands::Scope, rack, running as p, transfer,
};

/// What is on screen, which decides what Undo in the menu undoes.
struct Shown(Scope, bool, Offered);

/// Which of the sides that can be turned off in the settings there are here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offered {
    /// What runs on the machines.
    pub services: bool,
    /// Where things stand on the floors.
    pub floors: bool,
}

impl Offered {
    pub const ALL: Self = Self { services: true, floors: true };
}

impl Global for Shown {}

/// Shows the menus that suit what is on screen.
pub fn show(scope: Scope, alone: bool, offered: Offered, cx: &mut App) {
    if cx.try_global::<Shown>().is_none_or(|shown| (shown.0, shown.1, shown.2) != (scope, alone, offered)) {
        cx.set_global(Shown(scope, alone, offered));
        refresh(cx);
    }
}

/// What was offered when the menus were last made.
pub(crate) fn offered(cx: &App) -> Option<Offered> {
    cx.try_global::<Shown>().map(|shown| shown.2)
}

/// Makes the menus again, for when shortcuts have changed.
pub fn refresh(cx: &mut App) {
    let Some(Shown(scope, alone, offered)) = cx.try_global::<Shown>() else { return };
    let menus = menus(*scope, *alone, *offered);
    cx.set_menus(menus);
}

/// The menus for one part of the app. What does not work there is left out, and so is what
/// joins the two sides while a design has only one: `alone`.
pub fn menus(scope: Scope, alone: bool, offered: Offered) -> Vec<Menu> {
    let item = |name: &'static str, action: Box<dyn Action>| MenuItem::Action {
        name: name.into(),
        action,
        os_action: None,
        checked: false,
        disabled: false,
    };
    // Which menu item the system takes for its own, such as in a text field.
    let known = |name: &'static str, action: Box<dyn Action>, as_: OsAction| MenuItem::Action {
        name: name.into(),
        action,
        os_action: Some(as_),
        checked: false,
        disabled: false,
    };
    let rule = MenuItem::separator;
    let (diagram, racks) = (scope == Scope::Diagram, scope == Scope::Racks);
    let plan = scope == Scope::Plan;
    let floors = scope == Scope::Floors;
    let design = diagram || racks || plan || floors;

    let app = vec![
        item("About NexMap", Box::new(k::ShowAbout)),
        item("Check for Updates\u{2026}", Box::new(k::CheckForUpdates)),
        rule(),
        item("Settings\u{2026}", Box::new(k::OpenSettings)),
        rule(),
        MenuItem::os_submenu("Services", SystemMenuType::Services),
        rule(),
        item("Hide NexMap", Box::new(k::HideApp)),
        item("Hide Others", Box::new(k::HideOthers)),
        item("Show All", Box::new(k::ShowAll)),
        rule(),
        item("Quit NexMap", Box::new(k::Quit)),
    ];
    let mut file = vec![
        item("New Project\u{2026}", Box::new(k::NewProject)),
        item("New Network Diagram\u{2026}", Box::new(k::NewDiagram)),
        item("New Rack Design\u{2026}", Box::new(k::NewRackDesign)),
        item("Open\u{2026}", Box::new(k::OpenFile)),
    ];
    if design {
        file.extend([
            rule(),
            item("Save", Box::new(k::Save)),
            item("Version History\u{2026}", Box::new(k::ShowHistory)),
            item("Compare with a File\u{2026}", Box::new(k::CompareFile)),
            rule(),
            item("Import\u{2026}", Box::new(e::Import)),
            item("Export\u{2026}", Box::new(e::Export)),
            item("Logo\u{2026}", Box::new(k::EditLogo)),
        ]);
    }
    if design {
        file.extend([
            rule(),
            item("Protect with a Password\u{2026}", Box::new(transfer::SetPassword)),
            item("Save a Safe Copy\u{2026}", Box::new(transfer::SafeCopy)),
        ]);
        file.extend([rule(), item("Project Library", Box::new(k::GoHome))]);
    }
    file.extend([rule(), item("Close Window", Box::new(k::CloseWindow))]);
    let mut edit = match scope {
        Scope::Diagram => vec![
            known("Undo", Box::new(e::Undo), OsAction::Undo),
            known("Redo", Box::new(e::Redo), OsAction::Redo),
            rule(),
            known("Cut", Box::new(e::Cut), OsAction::Cut),
            known("Copy", Box::new(e::Copy), OsAction::Copy),
            known("Paste", Box::new(e::Paste), OsAction::Paste),
            item("Duplicate", Box::new(e::Duplicate)),
            item("Delete", Box::new(e::Delete)),
            rule(),
            known("Select All", Box::new(e::SelectAll), OsAction::SelectAll),
            item("Find\u{2026}", Box::new(e::Find)),
        ],
        Scope::Racks => vec![
            known("Undo", Box::new(rack::Undo), OsAction::Undo),
            known("Redo", Box::new(rack::Redo), OsAction::Redo),
            rule(),
            known("Copy", Box::new(rack::Copy), OsAction::Copy),
            known("Paste", Box::new(rack::Paste), OsAction::Paste),
            item("Duplicate", Box::new(rack::Duplicate)),
            item("Delete", Box::new(rack::Delete)),
            known("Select All", Box::new(rack::SelectAll), OsAction::SelectAll),
            item("Find\u{2026}", Box::new(rack::Find)),
        ],
        Scope::Plan => vec![
            known("Undo", Box::new(p::Undo), OsAction::Undo),
            known("Redo", Box::new(p::Redo), OsAction::Redo),
            rule(),
            known("Copy", Box::new(p::Copy), OsAction::Copy),
            known("Paste", Box::new(p::Paste), OsAction::Paste),
            item("Duplicate", Box::new(p::Duplicate)),
            item("Rename", Box::new(p::Rename)),
            item("Delete", Box::new(p::Delete)),
            item("Find\u{2026}", Box::new(p::Find)),
        ],
        Scope::Floors => vec![
            known("Undo", Box::new(g::Undo), OsAction::Undo),
            known("Redo", Box::new(g::Redo), OsAction::Redo),
            rule(),
            item("Add a Floor Plan\u{2026}", Box::new(g::AddPlan)),
            item("Add a Device\u{2026}", Box::new(g::AddDevice)),
            rule(),
            item("Add an Empty Floor", Box::new(g::AddFloor)),
            item("Set the Scale", Box::new(g::SetScale)),
            rule(),
            item("Delete", Box::new(g::Delete)),
            known("Select All", Box::new(g::ChooseAll), OsAction::SelectAll),
            item("Find\u{2026}", Box::new(g::Find)),
        ],
        _ => vec![
            known("Undo", Box::new(h::Undo), OsAction::Undo),
            known("Redo", Box::new(h::Redo), OsAction::Redo),
            rule(),
            item("Rename", Box::new(h::Rename)),
            item("Duplicate", Box::new(h::Duplicate)),
            item("Move to the Trash", Box::new(h::Trash)),
            known("Select All", Box::new(h::SelectAll), OsAction::SelectAll),
        ],
    };
    edit.extend([rule(), item("Search and Commands\u{2026}", Box::new(k::OpenPalette))]);
    let mut view = match scope {
        Scope::Diagram => vec![
            item("Fit to Window", Box::new(e::Fit)),
            item("Zoom In", Box::new(e::ZoomIn)),
            item("Zoom Out", Box::new(e::ZoomOut)),
            item("Actual Size", Box::new(e::ActualSize)),
            rule(),
            item("Isometric", Box::new(e::ToggleIsometric)),
            item("Blueprint", Box::new(e::ToggleBlueprint)),
            rule(),
            item("Library", Box::new(e::ToggleLibrary)),
            item("Panels", Box::new(e::TogglePanel)),
            item("Inspector", Box::new(e::ToggleInspector)),
            rule(),
            item(if alone { "Add Racks" } else { "Racks" }, Box::new(k::OpenRacks)),
        ],
        Scope::Racks => vec![
            item("Fit to Window", Box::new(rack::Fit)),
            item("Zoom In", Box::new(rack::ZoomIn)),
            item("Zoom Out", Box::new(rack::ZoomOut)),
            rule(),
            item("Other Side", Box::new(rack::FlipSide)),
            item("In 3D", Box::new(rack::ShowIn3d)),
            item("Names", Box::new(rack::ToggleNames)),
            item("Cables", Box::new(rack::ToggleCables)),
            rule(),
            item(if alone { "Add a Network Diagram" } else { "Diagram" }, Box::new(k::OpenDiagram)),
        ],
        Scope::Plan => vec![
            item("Fit to Window", Box::new(p::Fit)),
            item("Zoom In", Box::new(p::ZoomIn)),
            item("Zoom Out", Box::new(p::ZoomOut)),
            rule(),
            item("By Machine or by Need", Box::new(p::Turn)),
            item("Library", Box::new(p::ToggleLibrary)),
            item("Details", Box::new(p::TogglePanel)),
            rule(),
            item("Diagram", Box::new(k::OpenDiagram)),
            item("Racks", Box::new(k::OpenRacks)),
        ],
        Scope::Floors => vec![
            item("Fit to Window", Box::new(g::Fit)),
            item("Zoom In", Box::new(g::ZoomIn)),
            item("Zoom Out", Box::new(g::ZoomOut)),
            rule(),
            item("Floors", Box::new(g::ToggleList)),
            item("Details", Box::new(g::TogglePanel)),
            rule(),
            item("Diagram", Box::new(k::OpenDiagram)),
            item("Racks", Box::new(k::OpenRacks)),
        ],
        _ => vec![
            item("Overview", Box::new(h::ShowOverview)),
            item("All Projects", Box::new(h::ShowProjects)),
            item("Tasks", Box::new(h::ShowTasks)),
            item("Trash", Box::new(h::ShowTrash)),
        ],
    };
    if (diagram || racks || floors) && offered.services {
        view.push(item(crate::running::name(), Box::new(k::OpenServices)));
    }
    if (diagram || racks || plan) && offered.floors {
        view.push(item(crate::ground::name(), Box::new(k::OpenFloors)));
        view.push(item("Show Where It Stands", Box::new(k::ShowOnFloor)));
    }
    if design {
        view.push(item("Back to Where You Came From", Box::new(k::GoBack)));
    }
    if design {
        view.extend([
            rule(),
            item("Present", Box::new(k::Present)),
            item("Topology Outline", Box::new(k::ShowOutline)),
        ]);
    }
    // macOS adds full screen to this menu by itself, and calls it what fits at the time.
    // One of ours stood there as a second.
    let mut all = vec![
        Menu::new("NexMap").items(app),
        Menu::new("File").items(file),
        Menu::new("Edit").items(edit),
        Menu::new("View").items(view),
    ];
    if diagram {
        all.push(Menu::new("Design").items([
            item("Add a Device\u{2026}", Box::new(e::AddDevice)),
            item("Tidy Up", Box::new(e::TidyUp)),
            item("Arrange in Rows", Box::new(e::ArrangeInRows)),
            item("Tidy by Site\u{2026}", Box::new(e::TidyBySite)),
            item("Route Links Round Devices", Box::new(e::RouteAround)),
            item("Assign Addresses", Box::new(e::AssignAddresses)),
            item("Address the Ports", Box::new(e::AddressPorts)),
            item("Connect to the Internet", Box::new(e::ConnectToInternet)),
            rule(),
            item("Show Problems", Box::new(e::ShowIssues)),
            item("Check a Path", Box::new(e::CheckPath)),
            item("Stress Test", Box::new(e::ToggleStressTest)),
            rule(),
            item("Edit as Text", Box::new(e::OpenNexText)),
            item("Compare Versions", Box::new(e::CompareVersions)),
        ]));
        if !alone && let Some(design) = all.last_mut() {
            design.items.extend([rule(), item("Add Rack Gear\u{2026}", Box::new(k::AddRackGear))]);
        }
    }
    if racks {
        let mut items = vec![
            item("Add a Rack\u{2026}", Box::new(rack::AddRack)),
            item("New Room\u{2026}", Box::new(rack::NewArea)),
            item("All Rooms\u{2026}", Box::new(rack::ShowRooms)),
            item("Move to Room\u{2026}", Box::new(rack::MoveToRoom)),
            item("Rename\u{2026}", Box::new(rack::Rename)),
            item("Clone This Rack", Box::new(rack::CloneRack)),
            item("Paste a Parts List\u{2026}", Box::new(rack::PasteParts)),
            rule(),
            item("Cable Tool", Box::new(rack::UseCableTool)),
            item("Connect Ports\u{2026}", Box::new(rack::ConnectPorts)),
            item("Continue the Run", Box::new(rack::ContinueRun)),
        ];
        if !alone {
            items.push(item("Patch from the Diagram\u{2026}", Box::new(rack::PatchFromDiagram)));
        }
        items.extend([
            rule(),
            item("Add a Note", Box::new(rack::AddNote)),
            item("Add a Title Block", Box::new(rack::AddTitleBlock)),
            item("Add a Legend", Box::new(rack::AddLegend)),
            rule(),
            item("Cable Schedule", Box::new(rack::ShowCables)),
            item("Power Cords", Box::new(rack::ShowCords)),
            item("Power Strips", Box::new(rack::ShowStrips)),
            item("Materials", Box::new(rack::ShowMaterials)),
            item("Rooms and What They Hold", Box::new(rack::ShowAreas)),
            item("Cables Between Rooms", Box::new(rack::ShowBetween)),
        ]);
        if !alone {
            items.extend([
                item("Drawn Against Patched", Box::new(rack::ShowCompare)),
                rule(),
                item("Add Gear to the Diagram\u{2026}", Box::new(k::AddRackGear)),
            ]);
        }
        all.push(Menu::new("Rack").items(items));
    }
    if plan {
        all.push(Menu::new("Services").items([
            item("Add a Service\u{2026}", Box::new(p::AddService)),
            item("Add People", Box::new(p::AddPeople)),
            item("Paste a Compose File\u{2026}", Box::new(p::ReadCompose)),
            item("Join\u{2026}", Box::new(p::JoinTool)),
            item("Move to\u{2026}", Box::new(p::MoveTo)),
            rule(),
            item("What Stops If\u{2026}?", Box::new(p::WhatStops)),
            item("What to Start First After a Power Cut", Box::new(p::StartOrder)),
        ]));
    }
    if floors {
        all.push(Menu::new("Floor").items([
            item("Add an Empty Floor", Box::new(g::AddFloor)),
            item("Next Floor", Box::new(g::NextFloor)),
            item("Previous Floor", Box::new(g::PreviousFloor)),
            item("Rename the Floor", Box::new(g::RenameFloor)),
            rule(),
            item("Draw a Room", Box::new(g::RoomTool)),
            item("Rename It, or Say Which Room It Is", Box::new(g::SayRoom)),
            item("Put All of This Room Here", Box::new(g::PutAllHere)),
            rule(),
            item("Measure", Box::new(g::MeasureTool)),
            item("Turn to the Right", Box::new(g::TurnRight)),
            item("Turn to the Left", Box::new(g::TurnLeft)),
        ]));
    }
    all.push(
        Menu::new("Window").items([item("Minimise", Box::new(k::Minimise)), item("Zoom", Box::new(k::Zoom))]),
    );
    all.push(Menu::new("Help").items([
        item("Read the Guide", Box::new(k::ReadGuide)),
        item("Take the Tour", Box::new(k::TakeTour)),
        rule(),
        item("Keyboard Shortcuts", Box::new(k::ShowShortcuts)),
        item("Glossary", Box::new(k::ShowGlossary)),
        rule(),
        item("What's New", Box::new(k::ShowNews)),
        item("Tour of What's New", Box::new(k::TourNews)),
        item("Report a Problem\u{2026}", Box::new(k::ReportProblem)),
    ]));
    all
}
