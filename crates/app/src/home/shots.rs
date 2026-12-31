//! Pictures of every state of the library, over invented projects.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, OnceLock},
};

use gpui_kit::*;
use nexmap_library::{
    Activity, ActivityKind, Counts, Error, Fault, Faults, Library, Lost, MatchKind, Mode, NewProject,
    NewTask, Places, Priority, ProjectDetails, SearchHit, Sight, Status, Subject, TaskState, Version,
    VersionReason, Warranty, Watch,
};
use nexmap_model::{Device, DeviceType, Document, Id, Link};
use time::{Date, Duration};

use super::{
    clock::Clock,
    data::{Need, Snapshot},
    dialog::{Ask, Toast},
    drawer::Tab,
    pieces::series_word,
    sketch,
    view::{Cover, Home, Layout, Load, Page},
};
use crate::{frames::Shot, store::Store, ui::Tone};

const DAY: i64 = 24 * 3_600_000;

type Set = fn(&mut Home, &mut Window, &mut Context<Home>);

pub fn shots() -> Vec<Shot> {
    let wide = (1440., 900.);
    let small = (880., 600.);
    let list: [(&str, (f32, f32), Set); 41] = [
        ("home-overview", wide, |_, _, _| {}),
        ("home-overview-tall", (1440., 1240.), |_, _, _| {}),
        ("home-overview-protected", (1180., 800.), |home, _, _| {
            edit(home, |data| {
                for p in data.projects.iter_mut().take(2) {
                    let p = Arc::make_mut(p);
                    (p.protected, p.open_issues) = (true, None);
                }
            });
        }),
        ("home-overview-clear", wide, |home, _, _| {
            edit(home, |data| {
                data.tasks.clear();
                data.drafts.clear();
                data.copies.clear();
                data.milestones.clear();
                for p in &mut data.projects {
                    let p = Arc::make_mut(p);
                    (p.missing, p.has_draft, p.due) = (false, false, None);
                    (p.open_tasks, p.tasks) = (0, 0);
                    p.open_issues = p.open_issues.map(|_| 0);
                }
            });
        }),
        ("home-overview-next", (1240., 720.), |home, _, _| next(home)),
        ("home-overview-first", wide, |home, _, _| edit(home, |data| *data = Snapshot::default())),
        ("home-grid", wide, |home, window, cx| home.set_layout(Layout::Grid, window, cx)),
        ("home-logos", wide, |home, window, cx| {
            logos(home);
            home.set_layout(Layout::Grid, window, cx);
        }),
        ("home-logos-overview", wide, |home, _, _| logos(home)),
        ("home-logos-drawer", (1440., 1100.), |home, window, cx| {
            logos(home);
            drawer(home, "Harbour office", Tab::About, window, cx);
            if let Some(drawer) = &home.drawer {
                drawer.update(cx, |drawer, _| drawer.pretend_logo(crate::logo::kestrel(true, true)));
            }
        }),
        ("home-logos-small", small, |home, window, cx| {
            logos(home);
            home.set_layout(Layout::Grid, window, cx);
        }),
        ("home-grid-chosen", wide, |home, window, cx| {
            home.set_layout(Layout::Grid, window, cx);
            home.selected = home.shown.iter().skip(1).take(3).map(|p| p.id.clone()).collect();
        }),
        ("home-grid-one", wide, |home, window, cx| {
            home.set_layout(Layout::Grid, window, cx);
            home.select_only(find(home, "Harbour office"));
        }),
        ("home-grid-folder", wide, |home, window, cx| {
            let folder = home.data.folders.iter().find(|f| f.name == "Schools").map(|f| f.id.clone());
            home.layout = Layout::Grid;
            home.narrow(|f| f.folder = folder, window, cx);
            home.select_only(find(home, "Riverside school"));
        }),
        ("home-grid-first", wide, |home, window, cx| {
            edit(home, |data| *data = Snapshot::default());
            home.set_layout(Layout::Grid, window, cx);
        }),
        ("home-grid-no-match", wide, |home, window, cx| {
            home.layout = Layout::Grid;
            home.narrow(|f| f.words = "lighthouse vault".into(), window, cx);
        }),
        ("home-table", wide, |home, window, cx| {
            home.set_layout(Layout::Table, window, cx);
            home.select_only(find(home, "Harbour office"));
        }),
        ("home-table-needs", wide, |home, window, cx| {
            home.layout = Layout::Table;
            home.show_need(Need::Issues, window, cx);
        }),
        ("home-board", wide, |home, window, cx| home.set_layout(Layout::Board, window, cx)),
        ("home-drawer", wide, |home, window, cx| drawer(home, "Harbour office", Tab::About, window, cx)),
        ("home-drawer-tall", (1440., 1240.), |home, window, cx| {
            drawer(home, "Harbour office", Tab::About, window, cx);
        }),
        ("home-drawer-tasks", wide, |home, window, cx| {
            drawer(home, "Harbour office", Tab::Tasks, window, cx);
        }),
        ("home-drawer-versions", wide, |home, window, cx| {
            drawer(home, "Harbour office", Tab::Versions, window, cx);
        }),
        ("home-drawer-activity", wide, |home, window, cx| {
            drawer(home, "Harbour office", Tab::Activity, window, cx);
        }),
        ("home-drawer-locked", wide, |home, window, cx| {
            drawer(home, "Vault room", Tab::About, window, cx);
        }),
        ("home-drawer-missing", wide, |home, window, cx| {
            drawer(home, "Quarry warehouse", Tab::About, window, cx);
        }),
        ("home-tasks", wide, |home, window, cx| home.show(Page::Tasks, window, cx)),
        ("home-tasks-none", wide, |home, window, cx| {
            edit(home, |data| data.tasks.clear());
            home.show(Page::Tasks, window, cx);
        }),
        ("home-trash", wide, |home, window, cx| home.show(Page::Trash, window, cx)),
        ("home-trash-empty", wide, |home, window, cx| {
            edit(home, |data| data.trashed.clear());
            home.show(Page::Trash, window, cx);
        }),
        ("home-search", wide, |home, window, cx| home.search(window, cx)),
        ("home-search-found", wide, |home, window, cx| found(home, "10.20", hits(home), window, cx)),
        ("home-search-nothing", wide, |home, window, cx| found(home, "mainframe", Vec::new(), window, cx)),
        ("home-loading", wide, |home, _, _| {
            edit(home, |data| *data = Snapshot::default());
            home.load = Load::Waiting;
        }),
        ("home-failed", wide, |home, _, _| {
            edit(home, |data| *data = Snapshot::default());
            home.load = Load::Failed(Error::CatalogueBusy.to_string().into());
        }),
        ("home-rename", wide, |home, window, cx| {
            home.set_layout(Layout::Grid, window, cx);
            let ask = Ask {
                title: "Rename the project".into(),
                hint: "Its file keeps the name it has.".into(),
                label: "Name",
                value: "Vault room".into(),
                verb: "Rename",
                password: true,
            };
            home.ask(ask, window, cx, |_, _, _| {});
            if let Some(dialog) = &mut home.dialog {
                dialog.error = Some(Error::WrongPassword.to_string().into());
            }
        }),
        ("home-delete", wide, |home, window, cx| {
            home.show(Page::Trash, window, cx);
            home.confirm_empty_trash(window, cx);
        }),
        ("home-date", wide, |home, window, cx| {
            home.show(Page::Tasks, window, cx);
            let due = home.clock.today + Duration::days(9);
            home.ask_date("When is it due?", Some(due), window, cx, |_, _, _| {});
        }),
        ("home-undo", wide, |home, window, cx| {
            home.set_layout(Layout::Table, window, cx);
            let detail = "Festival site. Its file has not been touched.";
            let mut toast = Toast::new(Tone::Good, "Moved to the trash", detail);
            toast.undo = true;
            home.say(toast, cx);
        }),
        ("home-1000-grid", wide, |home, window, cx| {
            many(home);
            home.set_layout(Layout::Grid, window, cx);
        }),
        ("home-1000-table", wide, |home, window, cx| {
            many(home);
            home.set_layout(Layout::Table, window, cx);
        }),
    ];
    let smalls: [(&str, (f32, f32), Set); 7] = [
        ("home-small-overview", small, |_, _, _| {}),
        ("home-small-grid", small, |home, window, cx| {
            home.set_layout(Layout::Grid, window, cx);
            home.select_only(find(home, "Harbour office"));
        }),
        ("home-small-table", small, |home, window, cx| home.set_layout(Layout::Table, window, cx)),
        ("home-small-board", small, |home, window, cx| home.set_layout(Layout::Board, window, cx)),
        ("home-small-drawer", small, |home, window, cx| {
            drawer(home, "Harbour office", Tab::About, window, cx);
        }),
        ("home-small-tasks", small, |home, window, cx| home.show(Page::Tasks, window, cx)),
        ("home-small-search", small, |home, window, cx| found(home, "10.20", hits(home), window, cx)),
    ];
    list.into_iter()
        .chain(smalls)
        .flat_map(|(name, (width, height), set)| {
            Shot::both(name, width, height, move |window, cx| {
                let home = sample(window, cx);
                home.update(cx, |home, cx| set(home, window, cx));
                home.into()
            })
        })
        .collect()
}

/// The library with the sample projects in it.
pub(crate) fn sample(window: &mut Window, cx: &mut App) -> Entity<Home> {
    cx.set_reduce_motion(true);
    let (places, data) = library();
    // Without the store the pictures still show what the screen does then.
    let _ = Store::init(places, cx);
    cx.new(|cx| {
        let mut home = Home::bare(window, cx);
        home.still = true;
        home.load = Load::Ready;
        edit(&mut home, |now| *now = data);
        draw_covers(&mut home);
        home
    })
}

/// Draws the covers first, then gives every file a place someone might keep it.
fn draw_covers(home: &mut Home) {
    let folder = Path::new("/files/Documents/NexMap");
    let projects = home.data.projects.clone();
    for project in projects.iter().filter(|p| !p.missing && !p.locked) {
        let (drawn, logo) = sketch::read(&project.path);
        let cover = drawn.map_or(Cover::Blank, Cover::from);
        home.keep_logo(project.id.clone(), logo);
        home.covers.insert(project.id.clone(), (project.modified_at, cover));
    }
    edit(home, |data| {
        for project in data.projects.iter_mut().chain(&mut data.trashed) {
            let project = Arc::make_mut(project);
            project.path = folder.join(project.path.file_name().unwrap_or_default());
        }
    });
}

fn edit(home: &mut Home, change: impl FnOnce(&mut Snapshot)) {
    let data = Rc::make_mut(&mut home.data);
    change(data);
    data.reindex();
    data.plan(&home.clock);
    home.arrange();
}

fn find(home: &Home, name: &str) -> Id {
    home.data.projects.iter().find(|p| p.name == name).map(|p| p.id.clone()).unwrap_or_default()
}

/// A morning with a little of everything under Next up.
fn next(home: &mut Home) {
    let today = home.clock.today;
    let ids = ["Harbour office", "Data hall 2", "Branch template"].map(|name| find(home, name));
    edit(home, |data| {
        data.tasks.retain(|t| t.due.is_none_or(|due| due == today) && t.watch.is_none());
        data.milestones.clear();
        for p in &mut data.projects {
            let p = Arc::make_mut(p);
            p.missing = false;
            p.due = p.due.filter(|_| p.id == ids[0]);
            if p.id == ids[0] {
                let subject = Subject { kind: Subject::FINDING.into(), ..Subject::default() };
                let to_do = "Give ACC-1 and ACC-2 different addresses".into();
                p.ahead.faults = Faults {
                    wrong: 1,
                    first: vec![Fault { to_do, object: Some("d1".into()), subject }],
                    parts: None,
                };
            } else if p.id == ids[1] {
                p.ahead.warranties = vec![Warranty {
                    ends: today + Duration::days(19),
                    devices: 2,
                    names: vec!["FW-1".into(), "UPS-A".into()],
                    device: "d1".into(),
                }];
            } else if p.id == ids[2] {
                p.name = "Depot".into();
                (p.status, p.tasks, p.open_tasks) = (Status::Building, 7, 1);
            }
        }
    });
}

/// Gives some projects a logo, one of them only for light. The last has a password, and
/// shows none.
fn logos(home: &mut Home) {
    for (name, dark) in [("Harbour office", true), ("Data hall 2", false), ("Vault room", true)] {
        let id = find(home, name);
        home.keep_logo(id, crate::logo::kestrel(true, dark));
    }
}

fn drawer(home: &mut Home, name: &str, tab: Tab, window: &mut Window, cx: &mut Context<Home>) {
    home.set_layout(Layout::Grid, window, cx);
    let id = find(home, name);
    home.show_details(id, tab, window, cx);
    let now = home.clock.now;
    if name == "Harbour office"
        && let Some(drawer) = &home.drawer
    {
        drawer.update(cx, |drawer, _| drawer.pretend(versions(now), activity(now)));
    }
}

fn found(home: &mut Home, words: &str, hits: Vec<SearchHit>, window: &mut Window, cx: &mut Context<Home>) {
    home.search(window, cx);
    if let Some((palette, ..)) = &home.palette {
        palette.update(cx, |palette, cx| palette.pretend(words, hits, window, cx));
    }
}

fn hits(home: &Home) -> Vec<SearchHit> {
    let hit = |kind, project: &str, title: &str, detail: Option<&str>| SearchHit {
        project: find(home, project),
        project_name: project.into(),
        kind,
        object: Some(Id::new()),
        title: title.into(),
        detail: detail.map(Into::into),
    };
    vec![
        hit(MatchKind::Device, "Harbour office", "SW-CORE-1", Some("10.20.0.2")),
        hit(MatchKind::Device, "Harbour office", "FW-EDGE", Some("10.20.0.1")),
        hit(MatchKind::Device, "Data hall 2", "leaf-04", Some("10.20.4.14")),
        hit(MatchKind::Subnet, "Harbour office", "10.20.0.0/22", None),
        hit(MatchKind::Subnet, "Data hall 2", "10.20.4.0/24", Some("Storage, VLAN 204, 10.20.4.0/24")),
        hit(MatchKind::Task, "Harbour office", "Readdress the printers into 10.20.3.0", None),
    ]
}

fn versions(now: i64) -> Vec<Version> {
    let made = |hours: i64, reason, name: Option<&str>, devices, links| Version {
        id: Id::new(),
        created_at: now - hours * 3_600_000,
        reason,
        name: name.map(Into::into),
        counts: Some(Counts { devices, links, racks: 1 }),
        size: 9_400,
        locked: false,
    };
    vec![
        made(2, VersionReason::Auto, None, 14, 16),
        made(27, VersionReason::BeforeFixes, None, 14, 15),
        made(30, VersionReason::Named, Some("Signed off by the client"), 13, 14),
        made(76, VersionReason::Opened, None, 12, 12),
        made(170, VersionReason::BeforeImport, Some("Before the site survey"), 7, 6),
        made(410, VersionReason::Auto, None, 5, 4),
    ]
}

fn activity(now: i64) -> Vec<Activity> {
    let entry = |hours: i64, kind, detail: &str| Activity {
        project: Id::new(),
        at: now - hours * 3_600_000,
        kind,
        detail: detail.into(),
    };
    vec![
        entry(0, ActivityKind::Saved, ""),
        entry(3, ActivityKind::TaskDone, "Label both ends of the fibre"),
        entry(5, ActivityKind::TaskAdded, "Order the second firewall"),
        entry(28, ActivityKind::Status, "Building"),
        entry(30, ActivityKind::Version, "Signed off by the client"),
        entry(74, ActivityKind::Status, "In review"),
        entry(76, ActivityKind::Opened, ""),
        entry(420, ActivityKind::Created, ""),
    ]
}

/// The sample projects over and over, under new names, to a thousand.
fn many(home: &mut Home) {
    let covers = home.covers.clone();
    let mut drawn = HashMap::new();
    edit(home, |data| {
        let first: Vec<_> = data.projects.iter().filter(|p| !p.missing && !p.locked).cloned().collect();
        data.projects = (0..1000)
            .map(|i| {
                let mut project = (*first[i % first.len()]).clone();
                if let Some(cover) = covers.get(&project.id) {
                    drawn.insert(Id::from(format!("p{i}")), cover.clone());
                }
                project.id = format!("p{i}").into();
                project.name = format!("{} {}", project.name, i / first.len() + 1);
                project.pinned = i < 2;
                Arc::new(project)
            })
            .collect();
    });
    home.covers = drawn;
}

/// The sample library, made once and shared by every picture.
fn library() -> (Places, Snapshot) {
    static MADE: OnceLock<PathBuf> = OnceLock::new();
    let root = MADE.get_or_init(|| {
        let root = std::env::temp_dir().join(format!("nexmap-frames-{}", std::process::id()));
        if let Err(error) = fill(&root) {
            eprintln!("home: the sample library is not whole: {error}");
        }
        root
    });
    let places = Places { data: root.join("data"), library: root.join("designs") };
    let data = Library::open(places.clone())
        .and_then(|(mut library, _)| Snapshot::read(&mut library, &Clock::read()));
    let mut data = data.unwrap_or_default();
    age(&mut data);
    (places, data)
}

/// Everything was made a moment ago. Spreads it over the weeks.
fn age(data: &mut Snapshot) {
    let now = Clock::read().now;
    let hours = [2, 5, 26, 29, 51, 76, 100, 170, 260, 400, 520, 700, 900, 1200, 1500, 2000];
    let order: HashMap<Id, i64> = SAMPLES
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let id = data.projects.iter().find(|p| p.name == s.name)?.id.clone();
            Some((id, hours[i % hours.len()]))
        })
        .collect();
    for project in &mut data.projects {
        let project = Arc::make_mut(project);
        let hours = order.get(&project.id).copied().unwrap_or(40);
        project.opened_at = Some(now - hours * 3_600_000);
        project.modified_at = now - hours * 3_600_000 - 50 * 60_000;
        project.added_at = now - hours * 3_600_000 * 4 - DAY;
    }
    for (i, project) in data.trashed.iter_mut().enumerate() {
        let project = Arc::make_mut(project);
        project.trashed_at = Some(now - (i as i64 * 3 + 1) * DAY);
    }
    for draft in &mut data.drafts {
        draft.saved_at = now - 40 * 60_000;
    }
    let names: Vec<Id> = SAMPLES
        .iter()
        .filter_map(|s| data.projects.iter().find(|p| p.name == s.name).map(|p| p.id.clone()))
        .collect();
    let lately = [
        (0, 1, ActivityKind::TaskDone, "Label both ends of the fibre"),
        (1, 4, ActivityKind::Status, "In review"),
        (3, 25, ActivityKind::Version, "Agreed layout"),
        (2, 27, ActivityKind::Saved, ""),
        (5, 49, ActivityKind::TaskAdded, "Ask for a second power feed"),
        (4, 75, ActivityKind::Renamed, "Riverside school"),
    ];
    data.activity = lately
        .into_iter()
        .filter_map(|(project, hours, kind, detail)| {
            Some(Activity {
                project: names.get(project)?.clone(),
                at: now - hours * 3_600_000,
                kind,
                detail: detail.into(),
            })
        })
        .collect();
}

struct Sample {
    name: &'static str,
    folder: &'static str,
    client: &'static str,
    status: Status,
    /// Days from today.
    due: Option<i64>,
    tags: &'static [&'static str],
    issues: Option<u32>,
    shape: fn() -> Document,
    /// Name, days from today, how pressing, and whether it is done.
    tasks: &'static [(&'static str, Option<i64>, Priority, TaskState)],
}

use Priority::{High, Normal, Urgent};
use TaskState::{Doing, Done, ToDo};

const SAMPLES: [Sample; 15] = [
    Sample {
        name: "Harbour office",
        folder: "Offices",
        client: "Tidewater Partners",
        status: Status::Building,
        due: Some(6),
        tags: &["Fibre", "Client site"],
        issues: Some(2),
        shape: || star("Harbour office", 8),
        tasks: &[
            ("Order the second firewall", Some(-3), Urgent, ToDo),
            ("Readdress the printers", Some(0), Normal, Doing),
            ("Check the patch panel labels", Some(1), High, ToDo),
            ("Book the lift for the cabinet", Some(4), Normal, ToDo),
            ("Agree the VLAN plan", None, Normal, Done),
            ("Label both ends of the fibre", None, Normal, Done),
        ],
    },
    Sample {
        name: "Alder Street clinic",
        folder: "Offices",
        client: "Alder Street",
        status: Status::InReview,
        due: Some(-4),
        tags: &["Client site"],
        issues: Some(0),
        shape: || tree("Alder Street clinic", 3, 3),
        tasks: &[
            ("Send the design for sign-off", Some(-1), High, ToDo),
            ("Confirm the wall port count", None, Normal, ToDo),
        ],
    },
    Sample {
        name: "Northgate campus",
        folder: "Sites",
        client: "Northgate College",
        status: Status::Designing,
        due: Some(24),
        tags: &["Fibre", "Wireless"],
        issues: Some(5),
        shape: || ring("Northgate campus", 9),
        tasks: &[
            ("Walk the east building", Some(2), Normal, ToDo),
            ("Count access points per floor", Some(12), Normal, ToDo),
            ("Ask about the duct under the road", Some(30), Normal, ToDo),
        ],
    },
    Sample {
        name: "Data hall 2",
        folder: "Sites",
        client: "Fenwick Hosting",
        status: Status::Live,
        due: None,
        tags: &["Racks", "Fibre"],
        issues: Some(0),
        shape: || racked("Data hall 2", "data-centre-row", false),
        tasks: &[("Swap the failed fan tray", None, High, Done)],
    },
    Sample {
        name: "Riverside school",
        folder: "Schools",
        client: "Riverside Trust",
        status: Status::Designing,
        due: Some(15),
        tags: &["Wireless"],
        issues: Some(1),
        shape: || tree("Riverside school", 4, 4),
        tasks: &[("Draw the science block", Some(5), Normal, ToDo)],
    },
    Sample {
        name: "Cedar House hotel",
        folder: "Sites",
        client: "Cedar House",
        status: Status::Building,
        due: Some(1),
        tags: &["Wireless", "Client site"],
        issues: None,
        shape: || tree("Cedar House hotel", 5, 3),
        tasks: &[("Ask for a second power feed", Some(3), Normal, ToDo)],
    },
    Sample {
        name: "Vault room",
        folder: "Offices",
        client: "",
        status: Status::Live,
        due: None,
        tags: &["Racks"],
        issues: None,
        shape: || star("Vault room", 5),
        tasks: &[],
    },
    Sample {
        name: "Mill Lane home lab",
        folder: "",
        client: "",
        status: Status::Live,
        due: None,
        tags: &["Lab"],
        issues: Some(0),
        shape: || racked("Mill Lane home lab", "home-lab", false),
        tasks: &[("Move the old server to the loft", None, Normal, ToDo)],
    },
    Sample {
        name: "Festival site",
        folder: "Sites",
        client: "Greenfield Events",
        status: Status::Idea,
        due: Some(80),
        tags: &["Wireless"],
        issues: None,
        shape: || ring("Festival site", 6),
        tasks: &[],
    },
    Sample {
        name: "Quarry warehouse",
        folder: "Sites",
        client: "Slate & Sons",
        status: Status::Designing,
        due: Some(40),
        tags: &["Client site"],
        issues: Some(0),
        shape: || star("Quarry warehouse", 6),
        tasks: &[],
    },
    Sample {
        name: "Old Town library",
        folder: "Schools",
        client: "Town council",
        status: Status::Live,
        due: None,
        tags: &[],
        issues: Some(0),
        shape: || tree("Old Town library", 2, 4),
        tasks: &[],
    },
    Sample {
        name: "Branch template",
        folder: "",
        client: "",
        status: Status::Idea,
        due: None,
        tags: &["Lab"],
        issues: Some(0),
        shape: || star("Branch template", 4),
        tasks: &[],
    },
    Sample {
        name: "Pier kiosks",
        folder: "Sites",
        client: "Harbour board",
        status: Status::InReview,
        due: Some(9),
        tags: &["Wireless"],
        issues: Some(0),
        shape: || ring("Pier kiosks", 5),
        tasks: &[],
    },
    Sample {
        name: "Storage refresh",
        folder: "Sites",
        client: "Fenwick Hosting",
        status: Status::Archived,
        due: None,
        tags: &["Racks"],
        issues: Some(0),
        shape: || racked("Storage refresh", "server-room", true),
        tasks: &[],
    },
    Sample {
        name: "Blank sheet",
        folder: "",
        client: "",
        status: Status::Idea,
        due: None,
        tags: &[],
        issues: None,
        shape: || Document::new("Blank sheet"),
        tasks: &[],
    },
];

fn fill(root: &Path) -> Result<(), Error> {
    let places = Places { data: root.join("data"), library: root.join("designs") };
    let (mut library, _) = Library::open(places)?;
    let today: Date = Clock::read().today;
    let on = |days: Option<i64>| days.map(|d| today + Duration::days(d));

    let mut folders = HashMap::new();
    for (name, parent) in [("Sites", None), ("Schools", Some("Sites")), ("Offices", None)] {
        let parent = parent.and_then(|p| folders.get(p)).cloned();
        folders.insert(name, library.create_folder(name, parent.as_ref())?);
    }
    library.create_folder("Someday", None)?;
    let mut tags = HashMap::new();
    for (i, name) in ["Client site", "Fibre", "Lab", "Racks", "Wireless"].into_iter().enumerate() {
        tags.insert(name, library.create_tag(name, &series_word(i))?);
    }

    // So that the numbers below stay as they are.
    library.begin_counting(env!("CARGO_PKG_VERSION"))?;
    for sample in &SAMPLES {
        let password = (sample.name == "Vault room").then_some("an invented password");
        let folder = folders.get(sample.folder);
        let opened =
            library.create_project((sample.shape)(), &NewProject { folder, path: None, password })?;
        let id = opened.project.id().clone();
        let worded = |text: &str| Some(text.to_owned()).filter(|t| !t.is_empty());
        library.set_details(
            &id,
            &ProjectDetails {
                status: sample.status,
                client: worded(sample.client),
                notes: worded(if sample.name == "Harbour office" {
                    "Two floors above the ferry terminal. The riser is shared, so book it a week ahead.\nThe client wants guests kept apart from the tills."
                } else {
                    ""
                }),
                due: on(sample.due),
            },
        )?;
        let given: Vec<Id> = sample.tags.iter().filter_map(|t| tags.get(t).cloned()).collect();
        library.set_project_tags(&id, &given)?;
        library.set_open_issues(&id, sample.issues)?;
        for (title, due, priority, state) in sample.tasks {
            let new = NewTask {
                title: (*title).into(),
                due: on(*due),
                priority: *priority,
                state: *state,
                object: (*title == "Order the second firewall").then(|| "d1".into()),
                ..Default::default()
            };
            library.add_task(&id, &new)?;
        }
        if sample.name == "Harbour office" {
            watch_some(&mut library, &id)?;
            for (title, due) in [("Survey done", -20), ("Cabinet in place", 2), ("Handover", 6)] {
                library.add_milestone(&id, title, on(Some(due)))?;
            }
            if let Some(first) = library.milestones(&id)?.into_iter().next() {
                library.update_milestone(&nexmap_library::Milestone { done_at: Some(1), ..first })?;
            }
            library.set_pinned(&id, true)?;
        }
        if sample.name == "Data hall 2" {
            library.set_pinned(&id, true)?;
        }
        drop(opened);
        if sample.name == "Northgate campus" {
            let opened = library.open_project(&id, None, Mode::Edit)?;
            let mut changed = opened.document.clone();
            changed.project.name.push_str(" (unsaved)");
            library.save_draft(&opened.project, &changed)?;
        }
    }
    for name in ["Tram depot trial", "Garden office", "Test bench"] {
        let opened = library.create_project(star(name, 4), &NewProject::default())?;
        let id = opened.project.id().clone();
        drop(opened);
        library.trash_project(&id)?;
    }
    let gone = root.join("designs").join("Quarry warehouse.nexmap");
    // If it cannot be removed the picture shows a project that is not missing.
    let _ = std::fs::remove_file(gone);
    library.rescan()?;
    Ok(())
}

/// Tasks that were made of findings: one that counts down, one that the design has put right,
/// and one about a device that is gone.
fn watch_some(library: &mut Library, project: &Id) -> Result<(), Error> {
    let alike = Subject { kind: Subject::ALIKE.into(), code: "orphaned-device".into(), ..Subject::default() };
    let address = Subject {
        kind: Subject::FINDING.into(),
        code: "duplicate-ip".into(),
        address: Some("10.10.0.11".into()),
        ..Subject::default()
    };
    let gone = Subject {
        code: "orphaned-device".into(),
        objects: vec!["none".into()],
        address: None,
        ..address.clone()
    };
    let mut seen = Vec::new();
    for (title, says, subject, of, sight) in [
        ("Connect 6 devices", "Devices have no links.", alike, 6, Sight::Left(4)),
        ("Connect AP-3", "AP-3 has no links.", gone, 1, Sight::Lost(Lost::Gone)),
        (
            "Give ACC-1 and ACC-2 different addresses",
            "10.10.0.11 is used in 2 places.",
            address,
            1,
            Sight::Left(0),
        ),
    ] {
        let watch = Some(Watch::new(subject, says, of));
        let new = NewTask { title: title.into(), watch, ..Default::default() };
        seen.push((library.add_task(project, &new)?, sight));
    }
    library.see_tasks(project, &seen).map(drop)
}

/// A ready-made rack design under another name, on the diagram as well or not.
fn racked(name: &str, room: &str, both: bool) -> Document {
    let Some(room) = nexmap_rack::rooms::room(room) else { return Document::new(name) };
    let unit = Default::default();
    let drawn = nexmap_rack::rooms::Ready::Room(room).on_both_sides(unit).filter(|_| both);
    let mut document = drawn.unwrap_or_else(|| room.document(unit));
    document.project.name = name.into();
    document
}

/// Builds a drawing from rows of devices, and links between their places in it.
struct Drawing {
    document: Document,
    layer: Id,
    n: usize,
}

impl Drawing {
    fn new(name: &str) -> Self {
        let document = Document::new(name);
        let layer = document.layers.at(0).map(|l| l.id.clone()).unwrap_or_default();
        Self { document, layer, n: 0 }
    }

    fn device(&mut self, kind: DeviceType, x: f64, y: f64) -> Id {
        let id = Id::from(format!("d{}", self.n));
        self.n += 1;
        let device = Device::new(kind, x, y, self.layer.clone());
        self.document.devices.insert(Device { id: id.clone(), ..device });
        id
    }

    fn link(&mut self, from: &Id, to: &Id) {
        self.document.links.insert(Link::new(from.clone(), to.clone(), self.layer.clone()));
    }
}

fn star(name: &str, leaves: usize) -> Document {
    use DeviceType as T;
    let mut d = Drawing::new(name);
    let middle = (leaves as f64 - 1.) * 75.;
    let cloud = d.device(T::Isp, middle, 0.);
    let wall = d.device(T::Firewall, middle, 130.);
    let core = d.device(T::Switch, middle, 260.);
    d.link(&cloud, &wall);
    d.link(&wall, &core);
    let kinds = [T::AccessPoint, T::EndUser, T::Printer, T::IpPhone, T::Server, T::Camera, T::Nas, T::Laptop];
    for i in 0..leaves {
        let leaf = d.device(kinds[i % kinds.len()].clone(), i as f64 * 150., 400.);
        d.link(&core, &leaf);
    }
    d.document
}

fn tree(name: &str, branches: usize, leaves: usize) -> Document {
    use DeviceType as T;
    let mut d = Drawing::new(name);
    let width = (branches * leaves) as f64 * 110.;
    let root = d.device(T::Router, width / 2., 0.);
    for b in 0..branches {
        let x = (b as f64 + 0.5) * width / branches as f64;
        let switch = d.device(T::Switch, x, 190.);
        d.link(&root, &switch);
        for l in 0..leaves {
            let x = (b * leaves + l) as f64 * 110. + 55.;
            let kind = if l % 3 == 0 { T::AccessPoint } else { T::EndUser };
            let leaf = d.device(kind, x, 380.);
            d.link(&switch, &leaf);
        }
    }
    d.document
}

fn ring(name: &str, sites: usize) -> Document {
    use DeviceType as T;
    let mut d = Drawing::new(name);
    let around = |i: usize, r: f64| {
        let turn = i as f64 / sites as f64 * std::f64::consts::TAU;
        (turn.cos() * r * 1.7, turn.sin() * r)
    };
    let core = d.device(T::Router, 0., 0.);
    let ring: Vec<Id> = (0..sites)
        .map(|i| {
            let (x, y) = around(i, 260.);
            d.device(T::Switch, x, y)
        })
        .collect();
    for (i, site) in ring.iter().enumerate() {
        d.link(site, &ring[(i + 1) % sites]);
        if i % 2 == 0 {
            d.link(&core, site);
        }
        let (x, y) = around(i, 420.);
        let edge = d.device(if i % 2 == 0 { T::AccessPoint } else { T::Camera }, x, y);
        d.link(site, &edge);
    }
    d.document
}
