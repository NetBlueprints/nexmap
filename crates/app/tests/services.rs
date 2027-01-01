//! What runs on the machines, with real key and pointer events, over a library on disk.

#![allow(clippy::unwrap_used)]

use std::{cell::RefCell, collections::HashSet, rc::Rc, time::Duration};

use gpui_kit::{
    AppContext as _, Bounds, ClipboardItem, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext,
    VisualTestContext, component::Root, point, px, size, test::TestWindowExt as _,
};
use nexmap_app::{
    editor::{self, Session},
    home, rack,
    running::{Face, TypeIn, plan::Plan},
    shell::{self, Shell, Side, Then},
    store::Store,
    transfer,
};
use nexmap_library::{Library, NewProject, Places};
use nexmap_model::{Device, DeviceType, Document, Id, Service, Target};
use nexmap_running::{examples, plan::Key, sizes};
use serde_json::json;

struct Bench {
    shell: Entity<Shell>,
    _folder: tempfile::TempDir,
}

/// Opens a design as somebody finds it in their library.
fn open(cx: &mut TestAppContext, design: Document) -> (Bench, &mut VisualTestContext) {
    let folder = tempfile::tempdir().unwrap();
    let places = Places { data: folder.path().join("data"), library: folder.path().join("designs") };
    let (mut library, _) = Library::open(places.clone()).unwrap();
    library.set_setting("profile", &json!({ "look": "dark", "name": "Robin", "place": "office" })).unwrap();
    library.set_setting("updates", &json!({ "ran": env!("CARGO_PKG_VERSION") })).unwrap();
    let id = library.create_project(design, &NewProject::default()).unwrap().project.id().clone();
    drop(library);
    cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::theme::init(gpui_kit::component::ThemeMode::Dark, cx);
        cx.set_reduce_motion(true);
        editor::init(cx);
        home::init(cx);
        rack::init(cx);
        shell::init(cx);
        transfer::init(cx);
        Store::init(places, cx).unwrap()
    });
    let slot = Rc::new(RefCell::new(None));
    let inside = slot.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let shell = cx.new(|cx| Shell::start(window, cx));
        *inside.borrow_mut() = Some(shell.clone());
        Root::new(shell, window, cx)
    });
    cx.simulate_resize(size(px(1440.), px(900.)));
    let shell = slot.borrow().clone().unwrap();
    settle(cx);
    shell.update_in(cx, |shell, window, cx| shell.open_project(id, Then::Show, window, cx));
    settle(cx);
    settle(cx);
    (Bench { shell, _folder: folder }, cx)
}

fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

fn type_in(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_input(text);
    settle(cx);
}

fn bounds(cx: &mut VisualTestContext, name: &str) -> Option<Bounds<Pixels>> {
    cx.debug_bounds(Box::leak(name.to_owned().into_boxed_str()))
}

fn click(cx: &mut VisualTestContext, name: &str) {
    let at = bounds(cx, name).unwrap_or_else(|| panic!("{name} is not on screen")).center();
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

fn drag(cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    for t in [0.2, 0.6, 1.] {
        let at = from + (to - from) * t;
        cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
    }
    settle(cx);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    settle(cx);
}

impl Bench {
    fn session(&self, cx: &mut VisualTestContext) -> Entity<Session> {
        let project = self.shell.read_with(cx, |shell, _| shell.project().cloned()).expect("an open project");
        project.read_with(cx, |project, _| project.session.clone())
    }

    fn document(&self, cx: &mut VisualTestContext) -> Document {
        self.session(cx).read_with(cx, |session, _| session.document().clone())
    }

    fn plan(&self, cx: &mut VisualTestContext) -> Entity<Plan> {
        let running = self.shell.read_with(cx, |shell, _| shell.running()).expect("the plan");
        running.read_with(cx, |running, _| running.plan().clone())
    }

    /// Where a thing is on the screen.
    fn at(&self, cx: &mut VisualTestContext, name: &str) -> Point<Pixels> {
        let stage = bounds(cx, "plan-stage").expect("the drawing");
        self.plan(cx).read_with(cx, |plan, _| {
            let key = plan.key_of(name).unwrap_or_else(|| panic!("{name} is not in the plan"));
            let (x, y) = plan.place_of(&key).unwrap_or_else(|| panic!("{name} is not on the drawing"));
            stage.origin + point(px(x), px(y))
        })
    }

    fn picked(&self, cx: &mut VisualTestContext) -> Vec<String> {
        self.plan(cx).read_with(cx, |plan, _| {
            let named = |k: &Key| plan.design().at(k).map(|i| plan.design().things[i].name.to_string());
            plan.picked().iter().filter_map(named).collect()
        })
    }

    fn words(&self, cx: &mut VisualTestContext) -> String {
        self.plan(cx).read_with(cx, |plan, _| plan.words().map(|w| w.to_string()).unwrap_or_default())
    }
}

fn find<'a>(document: &'a Document, name: &str) -> &'a Service {
    document.services.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("{name}"))
}

/// Two servers, drawn and nothing more.
fn two_servers() -> Document {
    let mut d = Document::new("Harbour office");
    let layer = d.layers.at(0).unwrap().id.clone();
    for (n, name) in ["North", "South"].into_iter().enumerate() {
        let device = Device::new(DeviceType::Server, n as f64 * 200., 0., layer.clone());
        d.devices.insert(Device { name: name.into(), ..device });
    }
    d
}

#[gpui_kit::test]
fn a_service_is_there_after_two_letters_and_saved_with_the_design(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, two_servers());
    // Nobody who draws a network is spoken to of it but by one quiet button.
    assert_eq!(bench.shell.read_with(cx, |s, _| s.showing()), Some(Side::Diagram));
    click(cx, "add-services");
    assert_eq!(bench.shell.read_with(cx, |s, _| s.showing()), Some(Side::Services));
    let north = bench.at(cx, "North");
    cx.simulate_click(north, Modifiers::default());
    settle(cx);
    assert_eq!(bench.picked(cx), ["North"]);
    press(cx, "a");
    type_in(cx, "nextcl");
    press(cx, "enter");
    let document = bench.document(cx);
    let cloud = find(&document, "Nextcloud");
    assert_eq!(cloud.runs_on.len(), 1);
    assert!(cloud.ports.iter().all(|p| p.suggested == Some(true)));
    assert_eq!(bench.picked(cx), ["Nextcloud"]);
    // What it needs is not here, and one press adds it beside.
    let before = document.services.len();
    let missing = (0..6).find(|i| {
        let key = format!("plan-keep-{i}");
        bounds(cx, &key).is_some() && {
            let need = cloud.needs.iter().position(|n| n.any_of.is_empty());
            need.is_some_and(|n| *i == cloud.ports.len() + n)
        }
    });
    click(cx, &format!("plan-keep-{}", missing.expect("something is missing")));
    let document = bench.document(cx);
    assert_eq!(document.services.len(), before + 1);
    let cloud = find(&document, "Nextcloud").id.clone();
    bench.plan(cx).update(cx, |plan, cx| plan.reveal(&Key::Service(cloud.clone()), cx));
    settle(cx);
    click(cx, "plan-accept");
    let document = bench.document(cx);
    assert!(nexmap_running::plan::offers(find(&document, "Nextcloud")).is_empty());
    // Each was one step, and the first takes it all away again.
    for _ in 0..3 {
        press(cx, "secondary-z");
    }
    assert!(bench.document(cx).services.is_empty());
    for _ in 0..3 {
        press(cx, "secondary-shift-z");
    }
    press(cx, "secondary-s");
    let folder = bench._folder.path().join("designs");
    let file = std::fs::read_dir(folder).unwrap().filter_map(|f| Some(f.ok()?.path()));
    let file = file.into_iter().find(|p| p.extension().is_some_and(|e| e == "nexmap")).unwrap();
    let saved = nexmap_model::load(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!((saved.document.services.len(), saved.repairs), (before + 1, vec![]));
}

#[gpui_kit::test]
fn a_service_is_dragged_to_another_machine_and_undo_brings_it_back(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, examples::home());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    let before = find(&bench.document(cx), "Films").runs_on.clone();
    let (from, to) = (bench.at(cx, "Films"), bench.at(cx, "NAS"));
    drag(cx, from, to);
    let document = bench.document(cx);
    let films = find(&document, "Films");
    assert_ne!(films.runs_on, before);
    // The storage has a system that carries the rest, so it is on that.
    let machine = nexmap_model::Running::new(&document).machine(&films.id).map(|d| d.name.clone());
    assert_eq!(machine.as_deref(), Some("NAS"));
    assert!(bench.words(cx).starts_with("Films now runs on NAS"), "{}", bench.words(cx));
    click(cx, "plan-said-undo");
    assert_eq!(find(&bench.document(cx), "Films").runs_on, before);
    // Something it carries is no place for it.
    let (from, to) = (bench.at(cx, "Docker"), bench.at(cx, "Films"));
    drag(cx, from, to);
    assert_eq!(bench.document(cx).services, bench.document(cx).services);
    assert_eq!(find(&bench.document(cx), "Films").runs_on, before);
}

#[gpui_kit::test]
fn a_line_from_one_to_another_says_that_it_needs_it(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, examples::home());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    let count = |d: &Document, name: &str| find(d, name).needs.len();
    let before = count(&bench.document(cx), "Recipes");
    press(cx, "j");
    let (from, to) = (bench.at(cx, "Recipes"), bench.at(cx, "PostgreSQL"));
    drag(cx, from, to);
    assert_eq!(count(&bench.document(cx), "Recipes"), before + 1);
    // People use what they are joined to, whichever way the line went.
    let (from, to) = (bench.at(cx, "Recipes"), bench.at(cx, "Sam"));
    drag(cx, from, to);
    let document = bench.document(cx);
    assert_eq!(document.people.iter().find(|p| p.name == "Sam").unwrap().needs.len(), 2);
    drag(cx, from, to);
    assert!(bench.words(cx).contains("already"), "{}", bench.words(cx));
}

#[gpui_kit::test]
fn asked_what_stops_it_answers_and_puts_everything_back(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, examples::office());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    let at = bench.at(cx, "Host 2");
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    press(cx, "w");
    let asked = |bench: &Bench, cx: &mut VisualTestContext, name: &str| {
        bench.plan(cx).read_with(cx, |plan, _| {
            let at = plan.design().at(&plan.key_of(name)?)?;
            Some(plan.asked()?.end(at))
        })
    };
    assert_eq!(asked(&bench, cx, "Nextcloud"), Some(0.));
    assert_eq!(asked(&bench, cx, "Prometheus"), Some(f32::INFINITY));
    // Another is asked about by pressing it, and with Shift it joins the first.
    let at = bench.at(cx, "Host 1");
    cx.simulate_click(at, Modifiers::shift());
    settle(cx);
    assert_eq!(asked(&bench, cx, "Prometheus"), Some(0.));
    // Nothing in the design changed, and it is as it was.
    assert!(!bench.session(cx).read_with(cx, |s, _| s.has_unsaved_changes()));
    press(cx, "escape");
    assert_eq!(asked(&bench, cx, "Nextcloud"), None);
}

#[gpui_kit::test]
fn deleting_a_host_says_what_goes_with_it_first(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, examples::home());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    let before = bench.document(cx);
    let at = bench.at(cx, "Docker");
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    press(cx, "delete");
    assert_eq!(bench.document(cx), before, "it asks first");
    click(cx, "confirm-go");
    let after = bench.document(cx);
    assert!(after.services.iter().all(|s| s.name != "Films"));
    press(cx, "secondary-z");
    assert_eq!(bench.document(cx).services, before.services);
    // One that carries nothing and is needed by nobody goes at once.
    let at = bench.at(cx, "Recipes");
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    press(cx, "delete");
    assert_eq!(bench.document(cx).services.len(), before.services.len() - 1);
}

#[gpui_kit::test]
fn a_device_never_takes_its_services_along_without_a_word(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, examples::home());
    let session = bench.session(cx);
    let server: Id = bench.document(cx).devices.iter().find(|d| d.name == "Home server").unwrap().id.clone();
    let before = bench.document(cx);
    // On the diagram.
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Diagram, window, cx));
    session.update(cx, |s, cx| s.select(HashSet::from([server.clone()]), false, cx));
    settle(cx);
    press(cx, "delete");
    assert_eq!(bench.document(cx), before, "the diagram asks first");
    click(cx, "confirm-cancel");
    press(cx, "delete");
    click(cx, "confirm-go");
    let after = bench.document(cx);
    assert!(!after.devices.contains(server.as_str()) && after.services.iter().all(|s| s.name != "Films"));
    press(cx, "secondary-z");
    assert_eq!(bench.document(cx).services, before.services);
    // In the racks.
    let nas = before.devices.iter().find(|d| d.name == "NAS").unwrap().id.clone();
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Racks, window, cx));
    session.update(cx, |s, cx| s.select(HashSet::from([nas.clone()]), false, cx));
    settle(cx);
    press(cx, "delete");
    assert!(bench.document(cx).devices.contains(nas.as_str()), "the racks ask first");
    click(cx, "confirm-go");
    let after = bench.document(cx);
    assert!(
        !after.devices.contains(nas.as_str()) && after.services.iter().all(|s| s.name != "Shared folders")
    );
}

const COMPOSE: &str = "services:\n  photos:\n    image: ghcr.io/immich-app/immich-server:v1\n    ports: ['2283:2283']\n    depends_on: [db]\n    environment:\n      DB_PASSWORD: do-not-keep-me\n  db:\n    image: postgres:17\n";

#[gpui_kit::test]
fn a_compose_file_is_looked_at_before_it_is_taken(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, two_servers());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    cx.write_to_clipboard(ClipboardItem::new_string(COMPOSE.into()));
    let at = bench.at(cx, "South");
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    press(cx, "secondary-v");
    cx.executor().advance_clock(Duration::from_millis(400));
    settle(cx);
    assert!(bench.document(cx).services.is_empty(), "nothing is taken yet");
    click(cx, "compose-add");
    let document = bench.document(cx);
    assert_eq!(document.services.len(), 2);
    let south = document.devices.iter().find(|d| d.name == "South").unwrap().id.clone();
    assert!(document.services.iter().all(|s| s.runs_on == [Target::device(south.clone())]));
    assert!(!nexmap_model::to_json(&document).unwrap().contains("do-not-keep-me"));
    assert_eq!(bench.picked(cx), ["photos", "db"]);
    press(cx, "secondary-z");
    assert!(bench.document(cx).services.is_empty());
}

#[gpui_kit::test]
fn a_service_is_copied_with_what_runs_on_it(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, examples::home());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    let count = bench.document(cx).services.len();
    let at = bench.at(cx, "Docker");
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    press(cx, "secondary-c");
    let at = bench.at(cx, "Study PC");
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    press(cx, "secondary-v");
    let document = bench.document(cx);
    assert_eq!(document.services.len(), count + 13);
    let machine = |name: &str| {
        let running = nexmap_model::Running::new(&document);
        running.machine(&find(&document, name).id).map(|d| d.name.clone())
    };
    assert_eq!(machine("Films 2").as_deref(), Some("Study PC"));
    assert_eq!(bench.picked(cx), ["Docker 2"]);
}

#[gpui_kit::test]
fn the_sheet_draws_itself_follows_the_design_and_says_what_stops(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, sizes::lab());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    press(cx, "secondary-shift-2");
    settle(cx);
    let sheet = cx.update(|_, cx| {
        let shell = bench.shell.read(cx);
        shell.running().and_then(|r| r.read(cx).sheet().cloned()).expect("the sheet is shown")
    });
    let ready = |cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_secs(1));
        settle(cx);
        cx.update(|_, cx| sheet.read(cx).is_ready(cx))
    };
    assert!(ready(cx));
    assert!(cx.update(|_, cx| !sheet.read(cx).sheet().pages.is_empty()));
    let before = bench.document(cx);
    // Without anything chosen W asks about what takes the most with it, and Escape puts it back.
    press(cx, "w");
    let stopped = cx.update(|_, cx| {
        let sheet = sheet.read(cx);
        let (stops, facts) = (sheet.asked().expect("a question"), sheet.facts().unwrap());
        stops.words(facts)
    });
    assert_eq!(stopped.0, "Without ups");
    assert!(stopped.1.contains("25 services and 2 devices stop"), "{stopped:?}");
    press(cx, "escape");
    assert!(cx.update(|_, cx| sheet.read(cx).asked().is_none()));
    // The keyboard goes from one thing to the next, and finds one by its name.
    press(cx, "down");
    press(cx, "right");
    assert!(cx.update(|_, cx| sheet.read(cx).picked().is_some()));
    press(cx, "secondary-f");
    type_in(cx, "Immich");
    press(cx, "enter");
    let key = cx.update(|_, cx| sheet.read(cx).picked().cloned()).expect("it was found");
    assert_eq!(key.service(), Some(&find(&before, "Immich").id));
    assert_eq!(bench.document(cx), before, "looking changes nothing");
    // What is changed elsewhere comes in by itself.
    let id = find(&before, "Immich").id.clone();
    bench.session(cx).update(cx, |session, cx| {
        session.edit("Rename", cx, |d| {
            d.services.update(id.as_str(), |s| s.name = "Our photos".into());
        });
    });
    assert!(ready(cx));
    let named = cx.update(|_, cx| {
        let design = &sheet.read(cx).facts().unwrap().design;
        design.things.iter().any(|t| &*t.name == "Our photos")
    });
    assert!(named);
    // What is chosen here is chosen in the plan.
    press(cx, "escape");
    bench.shell.update_in(cx, |shell, window, cx| {
        let running = shell.running().unwrap();
        running.update(cx, |r, cx| r.go(Face::Plan, Some(Key::Service(id.clone())), window, cx));
    });
    settle(cx);
    assert_eq!(bench.picked(cx), ["Our photos"]);
}

/// The panel shows the first of a long order, and the rest where one asks for it.
#[gpui_kit::test]
fn the_whole_order_to_bring_things_back_opens_in_its_place(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, sizes::lab());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    press(cx, "w");
    // What carries the most is worked out aside.
    cx.executor().advance_clock(std::time::Duration::from_secs(2));
    settle(cx);
    let plan = bench.plan(cx);
    let (all, _) = cx.update(|_, cx| plan.read(cx).to_bring_back());
    assert!(all > 6, "{all}");
    let shown = |cx: &mut VisualTestContext| cx.update(|_, cx| plan.read(cx).to_bring_back().1);
    assert_eq!(shown(cx), 6);
    plan.update(cx, |p, cx| p.show_whole("back", cx));
    settle(cx);
    assert_eq!(shown(cx), all);
    assert!(bounds(cx, "plan-rest-back").is_none(), "nothing is left to open");
    // Another question begins with the first few again.
    press(cx, "escape");
    press(cx, "w");
    settle(cx);
    assert_eq!(shown(cx), 6);
}

/// A whole small lab, by the keyboard alone, with the step in and out of a list.
#[gpui_kit::test]
fn a_lab_is_typed_as_a_list(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, Document::new("Typed"));
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    bench.shell.update_in(cx, |s, window, cx| s.type_in(&TypeIn, window, cx));
    settle(cx);
    for (line, then) in [
        ("Internet > gate > core", "enter"),
        ("gate 10.0.10.1: firewall", "enter"),
        ("core: switch, 8x 2.5G", "enter tab"),
        ("ridge 10.0.10.20: server, Proxmox", "enter tab"),
        // As far in as the line before, without a key for it.
        ("Caddy: open, 443/tcp", "enter"),
        ("Immich: needs pictures, open through Caddy", "enter shift-tab"),
        ("cellar: NAS", "enter tab"),
        ("pictures: NFS", "secondary-enter"),
    ] {
        type_in(cx, line);
        press(cx, then);
    }
    let made = bench.document(cx);
    let names: Vec<&str> = made.devices.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["Internet", "gate", "core", "ridge", "cellar"]);
    assert_eq!(made.links.len(), 4);
    let core = made.devices.iter().find(|d| d.name == "core").unwrap();
    let cellar = made.devices.iter().find(|d| d.name == "cellar").unwrap();
    assert!(made.links.iter().any(|l| l.touches(&core.id) && l.touches(&cellar.id)));
    let photos = find(&made, "Immich");
    assert_eq!((photos.needs.len(), photos.through_id.clone()), (1, Some(find(&made, "Caddy").id.clone())));
    // It is shown at once as a sheet, and is one step to take back.
    let face = cx.update(|_, cx| bench.shell.read(cx).running().unwrap().read(cx).face());
    assert_eq!(face, Face::Sheet);
    press(cx, "secondary-z");
    assert!(bench.document(cx).devices.is_empty());
}

/// It stayed empty until something else happened, as it learns how large it is only while it is
/// drawn. So nothing is done here, and no frame is asked for.
#[gpui_kit::test]
fn the_sheet_is_there_without_anything_else_happening(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, sizes::home());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    bench.shell.update_in(cx, |shell, window, cx| {
        let running = shell.running().unwrap();
        running.update(cx, |r, cx| r.go(Face::Sheet, None, window, cx));
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    let pages = cx.update(|_, cx| {
        let shell = bench.shell.read(cx);
        let sheet = shell.running().and_then(|r| r.read(cx).sheet().cloned()).expect("the sheet is shown");
        sheet.read(cx).sheet().pages.len()
    });
    assert_eq!(pages, 1);
}

#[gpui_kit::test]
fn the_rooms_show_the_same_design(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, examples::home());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    click(cx, "running-face-Rooms");
    let rooms = cx.update(|_, cx| {
        let shell = bench.shell.read(cx);
        shell.running().and_then(|r| r.read(cx).rooms().cloned()).expect("the rooms are shown")
    });
    let calm = |cx: &mut VisualTestContext| cx.update(|_, cx| rooms.read(cx).is_calm());
    assert!(calm(cx));
    assert_eq!(cx.update(|_, cx| rooms.read(cx).looks()), 1);
    // The cat comes first in a home. Escape puts everything back.
    click(cx, "running-choice-0");
    assert!(!calm(cx));
    press(cx, "escape");
    assert!(calm(cx));
    // With the keyboard: the next thing, and its plug.
    press(cx, "right");
    press(cx, "u");
    assert!(!calm(cx));
    press(cx, "escape");
    // What helps can be tried, and then written down as one step.
    click(cx, "running-choice-0");
    cx.executor().advance_clock(Duration::from_secs(20));
    settle(cx);
    let before = bench.document(cx);
    click(cx, "running-try");
    assert_eq!(bench.document(cx), before, "trying changes nothing");
    click(cx, "rooms-keep");
    let after = bench.document(cx);
    let id = |d: &Document, name: &str| d.devices.iter().find(|x| x.name == name).unwrap().id.clone();
    let (server, ups) = (id(&after, "Home server"), id(&after, "UPS"));
    let plug = after.plugs.iter().find(|p| p.device_id == server).unwrap();
    assert_eq!(plug.into_id.as_ref(), Some(&ups));
    assert!(calm(cx));
    press(cx, "secondary-z");
    assert_eq!(bench.document(cx), before);
    // What only the plan can do goes there.
    press(cx, "secondary-shift-1");
    assert!(cx.update(|_, cx| bench.shell.read(cx).running().unwrap().read(cx).rooms().is_none()));
}

/// On a small laptop too, what would help is seen without scrolling.
#[gpui_kit::test]
fn what_would_help_is_not_cut_off_beside_the_rooms(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, examples::home());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    click(cx, "running-face-Rooms");
    click(cx, "running-choice-0");
    cx.executor().advance_clock(Duration::from_secs(20));
    settle(cx);
    for (width, height) in [(1440., 900.), (1280., 800.), (1280., 720.)] {
        cx.simulate_resize(size(px(width), px(height)));
        settle(cx);
        let (offer, below) = (bounds(cx, "running-try").unwrap(), bounds(cx, "rooms-life").unwrap());
        assert!(offer.bottom() <= below.top(), "{width} by {height}: {offer:?} under {below:?}");
    }
}

#[gpui_kit::test]
fn everything_is_there_for_the_keyboard(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, examples::home());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    press(cx, "down");
    let first = bench.picked(cx);
    assert_eq!(first.len(), 1);
    // Every thing on the drawing can be come to with the arrows.
    let mut seen: HashSet<String> = first.into_iter().collect();
    for key in ["down", "right", "down", "left", "down", "down", "right", "right", "up", "down", "down"] {
        press(cx, key);
        seen.extend(bench.picked(cx));
    }
    assert!(seen.len() >= 6, "{seen:?}");
    press(cx, "secondary-f");
    type_in(cx, "8096");
    press(cx, "enter");
    assert_eq!(bench.picked(cx), ["Films"]);
    press(cx, "escape");
    // Renamed where it is, as one step.
    bench
        .plan(cx)
        .update_in(cx, |plan, window, cx| gpui_kit::Focusable::focus_handle(plan, cx).focus(window, cx));
    press(cx, "f2");
    settle(cx);
    type_in(cx, "Cinema");
    press(cx, "enter");
    assert!(bench.document(cx).services.iter().any(|s| s.name == "Cinema"), "{:?}", bench.picked(cx));
}

#[gpui_kit::test]
fn an_empty_design_begins_with_a_machine_or_an_example(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, Document::new("My services"));
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    click(cx, "plan-way-machine");
    let document = bench.document(cx);
    assert_eq!(document.devices.len(), 1);
    assert!(document.is_drawn(), "it is on the diagram as well");
    press(cx, "secondary-z");
    click(cx, "plan-way-home");
    let document = bench.document(cx);
    assert_eq!((document.project.name.as_str(), document.services.len() > 15), ("My services", true));
}

#[gpui_kit::test]
fn a_picture_of_ones_own_is_kept_with_the_design(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, examples::home());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    let at = bench.at(cx, "Films");
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    let drawing = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"><circle cx="4" cy="4" r="4" fill="#f80"/></svg>"##;
    let wait = |bench: &Bench, cx: &mut VisualTestContext| {
        for _ in 0..200 {
            std::thread::sleep(Duration::from_millis(20));
            settle(cx);
            if find(&bench.document(cx), "Films").picture_id.is_some() {
                return true;
            }
        }
        false
    };
    bench.plan(cx).update(cx, |plan, cx| {
        plan.read_picture(nexmap_images::Source::Bytes(drawing.to_vec()), cx);
    });
    assert!(wait(&bench, cx));
    assert_eq!(bench.document(cx).pictures_of_services().len(), 1);
    // What is no picture changes nothing.
    let before = bench.document(cx);
    bench.plan(cx).update(cx, |plan, cx| plan.read_picture(nexmap_images::Source::Bytes(vec![1, 2, 3]), cx));
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(10));
        settle(cx);
    }
    assert_eq!(bench.document(cx), before);
    press(cx, "secondary-z");
    assert!(find(&bench.document(cx), "Films").picture_id.is_none());
}

#[gpui_kit::test]
fn whoever_does_not_want_it_does_not_see_it(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, two_servers());
    assert!(bounds(cx, "add-services").is_some());
    cx.update(|_, cx| nexmap_app::settings::change(cx, |s| s.services = false));
    settle(cx);
    assert!(bounds(cx, "add-services").is_none() && bounds(cx, "side-services").is_none());
    // A design that has some shows them all the same.
    bench.session(cx).update(cx, |s, cx| {
        s.edit("Add", cx, |d| drop(d.services.insert(Service::new("Films"))));
    });
    settle(cx);
    assert!(bounds(cx, "side-services").is_some());
}

/// Who has never used it presses the example into the field. What is there already comes out
/// as a list, and typed in again it changes nothing.
#[gpui_kit::test]
fn the_list_can_begin_with_an_example_or_with_what_is_there(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, Document::new("Typed"));
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    bench.shell.update_in(cx, |s, window, cx| s.type_in(&TypeIn, window, cx));
    settle(cx);
    assert!(cx.debug_bounds("typing-there").is_none(), "there is nothing yet");
    click(cx, "typing-example");
    press(cx, "secondary-enter");
    let made = bench.document(cx);
    assert_eq!((made.devices.len(), made.services.len()), (6, 4));
    let list = nexmap_running::typed::write(&made);
    bench.shell.update_in(cx, |s, window, cx| s.type_in(&TypeIn, window, cx));
    settle(cx);
    click(cx, "typing-there");
    press(cx, "secondary-enter");
    settle(cx);
    let again = bench.document(cx);
    assert!(again.devices == made.devices && again.services == made.services && again.links == made.links);
    assert_eq!(nexmap_running::typed::write(&again), list);
}

/// A need that is typed again takes the place of the old one, or stands beside it, as one likes.
#[gpui_kit::test]
fn a_changed_need_can_be_added_instead(cx: &mut TestAppContext) {
    let mut design = Document::new("Lab");
    drop(nexmap_running::typed::enter(&mut design, "dc: server\n  DNS\n  Mail\n  Shop: needs DNS"));
    let (bench, cx) = open(cx, design);
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    for (beside, needs) in [(false, 1), (true, 2)] {
        bench.shell.update_in(cx, |s, window, cx| s.type_in(&TypeIn, window, cx));
        settle(cx);
        cx.simulate_input("Shop: needs DNS or Mail");
        cx.executor().advance_clock(Duration::from_secs(2));
        settle(cx);
        if beside {
            click(cx, "typing-beside-0");
            cx.executor().advance_clock(Duration::from_secs(1));
            settle(cx);
        }
        press(cx, "secondary-enter");
        settle(cx);
        assert_eq!(find(&bench.document(cx), "Shop").needs.len(), needs, "beside: {beside}");
        press(cx, "secondary-z");
        settle(cx);
        assert_eq!(find(&bench.document(cx), "Shop").needs[0].any_of.len(), 1);
    }
}

const STACK: &str = include_str!("../../import/tests/first/stack.yml");

fn lab(names: &[(DeviceType, &str, &str)]) -> Document {
    let mut document = Document::new("Lab");
    let layer = document.layers.at(0).unwrap().id.clone();
    for (n, (kind, name, address)) in names.iter().enumerate() {
        document.devices.insert(Device {
            name: (*name).into(),
            management_ip: Some((*address).into()),
            ..Device::new(kind.clone(), 200. * n as f64, 0., layer.clone())
        });
    }
    document
}

/// Opens the window for a Compose file with this copied before.
fn compose(
    cx: &mut TestAppContext,
    design: Document,
) -> (Bench, Entity<nexmap_app::running::plan::ComposeView>, &mut VisualTestContext) {
    let (bench, cx) = open(cx, design);
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    let view = again(&bench, cx);
    (bench, view, cx)
}

fn again(bench: &Bench, cx: &mut VisualTestContext) -> Entity<nexmap_app::running::plan::ComposeView> {
    cx.write_to_clipboard(ClipboardItem::new_string(STACK.into()));
    bench.shell.update_in(cx, |s, window, cx| s.open_compose(None, None, window, cx));
    settle(cx);
    settle(cx);
    bench
        .shell
        .read_with(cx, |s, _| s.on_top::<nexmap_app::running::plan::ComposeView>())
        .expect("the window")
}

#[gpui_kit::test]
fn containers_go_to_a_server_and_never_to_a_firewall(cx: &mut TestAppContext) {
    use DeviceType::{Firewall, Server, Switch};
    let named = |view: &Entity<nexmap_app::running::plan::ComposeView>,
                 bench: &Bench,
                 cx: &mut VisualTestContext| {
        let on = view.read_with(cx, |v, _| v.place().map(|p| p.cloned()));
        on.map(|t| {
            t.map(|t| bench.document(cx).devices.get(t.device_id().unwrap().as_str()).unwrap().name.clone())
        })
    };
    let gate = [(Firewall, "fw", "192.0.2.1"), (Switch, "core", "192.0.2.2")];
    // The file names the machine in its first line.
    let several = [&gate[..], &[(Server, "attic", "192.0.2.9"), (Server, "dock", "192.0.2.10")]].concat();
    let (bench, view, cx) = compose(cx, lab(&several));
    assert_eq!(named(&view, &bench, cx), Some(Some("dock".into())));
    click(cx, "compose-add");
    let made = bench.document(cx);
    let dock = made.devices.iter().find(|d| d.name == "dock").unwrap();
    assert_eq!(made.services.len(), 16);
    assert!(made.services.iter().all(|s| s.runs_on[0].device_id() == Some(&dock.id)));
    // It is done with, though it is still on the clipboard.
    let view = again(&bench, cx);
    assert!(view.read_with(cx, |v, _| v.seen()).is_none(), "the window opens empty");
    // The same file again, and nothing is doubled.
    press(cx, "secondary-v");
    settle(cx);
    assert_eq!(view.read_with(cx, |v, _| v.new_ones()), 0);
    click(cx, "compose-add");
    assert!(bench.document(cx) == made);
}

#[gpui_kit::test]
fn the_only_server_is_taken(cx: &mut TestAppContext) {
    use DeviceType::{Firewall, Server};
    let one = [(Firewall, "fw", "192.0.2.1"), (Server, "attic", "192.0.2.9")];
    let (_, view, cx) = compose(cx, lab(&one));
    assert!(matches!(view.read_with(cx, |v, _| v.place().map(|p| p.is_some())), Some(true)));
}

#[gpui_kit::test]
fn between_two_servers_somebody_is_asked(cx: &mut TestAppContext) {
    use DeviceType::{Firewall, Server};
    let two =
        [(Firewall, "fw", "192.0.2.1"), (Server, "attic", "192.0.2.9"), (Server, "cellar", "192.0.2.10")];
    let (bench, view, cx) = compose(cx, lab(&two));
    assert!(view.read_with(cx, |v, _| v.place().is_none()), "it is asked");
    click(cx, "compose-add");
    assert!(bench.document(cx).services.is_empty(), "and nothing is added before");
}

#[gpui_kit::test]
fn a_firewall_alone_is_no_place_for_them(cx: &mut TestAppContext) {
    let (_, view, cx) = compose(cx, lab(&[(DeviceType::Firewall, "fw", "192.0.2.1")]));
    assert!(view.read_with(cx, |v, _| v.place().is_none()));
}

#[gpui_kit::test]
fn what_stops_says_at_least_while_the_file_server_is_missing(cx: &mut TestAppContext) {
    let (bench, _, cx) = compose(cx, lab(&[(DeviceType::Server, "dock", "192.0.2.10")]));
    click(cx, "compose-add");
    let document = bench.document(cx);
    let issues = nexmap_engine::validate(&document);
    let said = issues.iter().find(|i| i.code == nexmap_engine::Code::FoldersElsewhere).expect("a finding");
    assert!(
        said.message.starts_with("6 services use folders on 192.168.30.20, which is not in this design."),
        "{}",
        said.message
    );
    let facts = nexmap_running::plan::Design::new(&document);
    assert!(facts.missing().unwrap().contains("192.168.30.20"));
    // With the server there, all six hang on it.
    let layer = document.layers.at(0).unwrap().id.clone();
    let vault = Device {
        name: "vault".into(),
        management_ip: Some("192.168.30.20".into()),
        ..Device::new(DeviceType::Nas, 0., 200., layer)
    };
    let id = vault.id.clone();
    bench.session(cx).update(cx, |s, cx| s.edit("Add", cx, |d| drop(d.devices.insert(vault))));
    let document = bench.document(cx);
    let design = nexmap_running::plan::Design::new(&document);
    assert_eq!(design.missing(), None);
    let ask = nexmap_running::plan::Ask::new(&design, &[Key::Device(id)]).unwrap();
    let needs: Vec<_> = document.services.iter().map(|s| (&s.name, &s.needs)).collect();
    assert_eq!(ask.count(&design).0, 6, "{:?} {needs:?}", ask.ends);
}

/// Closing the window loses nothing, and leaving the project asks.
#[gpui_kit::test]
fn a_list_that_was_not_added_is_there_the_next_time(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, Document::new("Typed"));
    let list = |bench: &Bench, cx: &mut VisualTestContext| {
        bench.shell.update_in(cx, |s, window, cx| s.type_in(&TypeIn, window, cx));
        settle(cx);
        bench.shell.read_with(cx, |s, _| s.on_top::<nexmap_app::running::TypedView>()).expect("the window")
    };
    let text = |view: &Entity<nexmap_app::running::TypedView>, cx: &mut VisualTestContext| {
        view.read_with(cx, |v, cx| v.text(cx))
    };
    let _view = list(&bench, cx);
    type_in(cx, "core: switch");
    press(cx, "enter tab");
    type_in(cx, "den: computer");
    // In the middle of a line Tab moves it in as well.
    press(cx, "tab");
    press(cx, "escape");
    assert!(bounds(cx, "typing-add").is_some(), "the first time Escape lets go of Tab");
    press(cx, "escape");
    assert!(bounds(cx, "typing-add").is_none());
    let view = list(&bench, cx);
    assert_eq!(text(&view, cx), "core: switch\n    den: computer");
    press(cx, "escape escape");
    bench.shell.update_in(cx, |s, window, cx| s.go_home(window, cx));
    settle(cx);
    assert!(bench.shell.read_with(cx, |s, _| s.project().is_some()), "it asks before it goes");
    cx.update(|window, cx| window.click("close-anyway", cx));
    settle(cx);
    assert!(bench.shell.read_with(cx, |s, _| s.project().is_none()));
}

/// A table pasted into the list goes to where tables are read, and what came of it is seen in
/// Lifelines. What was typed above it is not lost.
#[gpui_kit::test]
fn a_table_pasted_into_the_list_is_read_as_one(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, Document::new("Typed"));
    bench.shell.update_in(cx, |s, window, cx| s.type_in(&TypeIn, window, cx));
    settle(cx);
    type_in(cx, "core: switch");
    press(cx, "enter");
    let table = "Service\tRuns on\tNeeds\nDNS\tdc1\t\nMail\tdc1\tDNS\n";
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(table.into())));
    press(cx, "secondary-v");
    settle(cx);
    assert!(bounds(cx, "typing-add").is_none() && bounds(cx, "import-list").is_some());
    cx.update(|window, cx| window.click("import-apply", cx));
    settle(cx);
    let document = bench.document(cx);
    assert_eq!((document.services.len(), document.devices.len()), (2, 1));
    assert_eq!(bench.shell.read_with(cx, |s, _| s.showing()), Some(Side::Services));
    bench.shell.update_in(cx, |s, window, cx| s.type_in(&TypeIn, window, cx));
    settle(cx);
    let view = bench.shell.read_with(cx, |s, _| s.on_top::<nexmap_app::running::TypedView>()).unwrap();
    assert_eq!(view.read_with(cx, |v, cx| v.text(cx)).trim(), "core: switch");
}

/// What stayed open in the import is listed in the plan. One answer counts wherever the name
/// stands, and undo brings the name back with its question.
#[gpui_kit::test]
fn names_that_stayed_open_are_answered_later(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, Document::new("Table"));
    bench.shell.update_in(cx, |s, window, cx| s.type_in(&TypeIn, window, cx));
    settle(cx);
    let table =
        "Service\tRuns on\tNeeds\nPostfix\tbox1\t\nShop\tbox1\tmail server\nDesk\tbox1\tMail server; Quux\n";
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(table.into())));
    press(cx, "secondary-v");
    settle(cx);
    cx.update(|window, cx| window.click("import-apply", cx));
    settle(cx);
    let names = |cx: &mut VisualTestContext| -> Vec<(String, usize)> {
        let document = bench.document(cx);
        document.open_names().into_iter().map(|n| (n.name.clone(), n.waiting().len())).collect()
    };
    assert_eq!(names(cx), [("mail server".to_owned(), 2), ("Quux".to_owned(), 1)]);
    let said = bench.shell.read_with(cx, |s, cx| s.transfer().read(cx).news().join("\n"));
    assert!(said.contains("3 services") && said.contains("2 names are still open."), "{said}");

    // The list is in the panel at once, with everything that it could be.
    click(cx, "plan-name-0");
    type_in(cx, "postf");
    press(cx, "enter");
    assert_eq!(names(cx), [("Quux".to_owned(), 1)]);
    let document = bench.document(cx);
    let postfix = document.services.iter().find(|s| s.name == "Postfix").unwrap().id.clone();
    let filled = document.services.iter().flat_map(|s| &s.needs).filter(|n| !n.any_of.is_empty());
    let filled: Vec<_> = filled.map(|n| (n.any_of.clone(), n.named.clone())).collect();
    assert_eq!(filled, vec![(vec![Target::service(postfix)], None); 2]);
    press(cx, "secondary-z");
    assert_eq!(names(cx).len(), 2, "undo brings the question back");
    press(cx, "secondary-shift-z");
    assert_eq!(names(cx).len(), 1, "and redo the answer");

    // Answered by hand in any other way, the name goes as well.
    let session = bench.session(cx);
    session.update(cx, |session, cx| {
        session.edit("By hand", cx, |document| {
            let desk = document.services.iter().find(|s| s.name == "Desk").unwrap().id.clone();
            let device = document.devices.iter().next().unwrap().id.clone();
            document.services.update(desk.as_str(), |s| {
                let open = s.needs.iter_mut().find(|n| n.named.is_some()).unwrap();
                open.any_of.push(Target::device(device));
            });
        });
    });
    settle(cx);
    assert!(names(cx).is_empty());
    assert!(bench.document(cx).services.iter().flat_map(|s| &s.needs).all(|n| n.named.is_none()));
}

/// Nobody is held in the field: Shift and Tab goes back, Ctrl and Tab goes on, and so does
/// Tab after Escape.
#[gpui_kit::test]
fn the_keyboard_can_leave_the_list(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, Document::new("Typed"));
    for keys in ["shift-tab", "ctrl-tab", "escape tab"] {
        bench.shell.update_in(cx, |s, window, cx| s.type_in(&TypeIn, window, cx));
        settle(cx);
        press(cx, "secondary-a backspace");
        type_in(cx, "core: switch");
        press(cx, keys);
        type_in(cx, "zzz");
        let view = bench.shell.read_with(cx, |s, _| s.on_top::<nexmap_app::running::TypedView>()).unwrap();
        assert_eq!(view.read_with(cx, |v, cx| v.text(cx)), "core: switch", "{keys} leaves the field");
        // Whatever has the keyboard now, Escape closes it.
        press(cx, "escape");
        if bounds(cx, "typing-add").is_some() {
            press(cx, "escape");
        }
        settle(cx);
    }
}

/// A network without a line outside is shown from its core, and the line is one press away.
#[gpui_kit::test]
fn the_sheet_says_that_no_internet_is_drawn(cx: &mut TestAppContext) {
    use DeviceType::{EndUser, Printer, Switch};
    let mut design = lab(&[(Switch, "core", ""), (EndUser, "desk", ""), (Printer, "printer", "")]);
    let ids: Vec<Id> = design.devices.ids().cloned().collect();
    let layer = design.layers.at(0).unwrap().id.clone();
    for far in &ids[1..] {
        design.links.insert(nexmap_model::Link::new(ids[0].clone(), far.clone(), layer.clone()));
    }
    let (bench, cx) = open(cx, design);
    cx.update(|_, cx| {
        nexmap_app::settings::change(cx, |s| {
            s.tours.insert(nexmap_app::running::HINT.into());
        });
    });
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    bench.shell.update_in(cx, |shell, window, cx| {
        let running = shell.running().unwrap();
        running.update(cx, |r, cx| r.go(Face::Sheet, None, window, cx));
    });
    settle(cx);
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    click(cx, "sheet-slip-do");
    let made = bench.document(cx);
    let line = made.devices.iter().find(|d| d.device_type == DeviceType::Isp).expect("the line");
    assert!(made.links.iter().any(|l| l.touches(&line.id) && l.touches(&ids[0])), "on the core");
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    assert!(bounds(cx, "sheet-slip-do").is_none());
}

/// On a small laptop a step back is as near as on a large screen.
#[gpui_kit::test]
fn undo_is_there_in_a_window_of_1024(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, sizes::home());
    cx.simulate_resize(size(px(1024.), px(700.)));
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    for face in [Face::Plan, Face::Sheet] {
        bench.shell.update_in(cx, |shell, window, cx| {
            let running = shell.running().unwrap();
            running.update(cx, |r, cx| r.go(face, None, window, cx));
        });
        settle(cx);
        let (undo, save) =
            if face == Face::Plan { ("plan-undo", "plan-save") } else { ("sheet-undo", "sheet-save") };
        cx.update(|window, _| {
            assert!(window.find(undo).bounds().right() < px(1024.), "{face:?}");
            assert!(window.find(save).bounds().right() <= px(1024.), "{face:?}: nothing is pushed out");
        });
    }
}

/// One press on the empty lines, and one types. The page is drawn again meanwhile.
#[gpui_kit::test]
fn what_to_do_when_something_goes_wrong_is_written_on_the_sheet(cx: &mut TestAppContext) {
    use DeviceType::{EndUser, Isp, Router};
    let mut design = lab(&[(Isp, "Internet", ""), (Router, "Box", ""), (EndUser, "Till", "")]);
    let ids: Vec<Id> = design.devices.ids().cloned().collect();
    let layer = design.layers.at(0).unwrap().id.clone();
    for pair in ids.windows(2) {
        design.links.insert(nexmap_model::Link::new(pair[0].clone(), pair[1].clone(), layer.clone()));
    }
    let (bench, cx) = open(cx, design);
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    press(cx, "secondary-shift-2");
    let wait = |cx: &mut VisualTestContext| {
        settle(cx);
        cx.executor().advance_clock(Duration::from_secs(1));
        settle(cx);
    };
    wait(cx);
    let sheet = cx.update(|_, cx| {
        let shell = bench.shell.read(cx);
        shell.running().and_then(|r| r.read(cx).sheet().cloned()).unwrap()
    });
    sheet.update(cx, |sheet, cx| sheet.write_help(cx));
    wait(cx);
    for part in ["Restart the box, ", "then call Marie, ", "0800 000 111"] {
        type_in(cx, part);
        wait(cx);
    }
    let document = bench.document(cx);
    let first = document.devices.at(0).unwrap();
    assert_eq!(first.notes.as_deref(), Some("Restart the box, then call Marie, 0800 000 111"));
}

#[gpui_kit::test]
fn containers_go_to_the_only_docker_there_is(cx: &mut TestAppContext) {
    let (bench, view, cx) = compose(cx, examples::home());
    let on = view.read_with(cx, |v, _| v.place().map(|p| p.cloned())).flatten().expect("it is chosen");
    assert_eq!(on.id.as_ref(), Some(&find(&bench.document(cx), "Docker").id));
}

/// The words say "or drop the file", so it may land on the field under them.
/// Each stack has a database of its own, and each server a proxy. What cannot be known is asked.
#[gpui_kit::test]
fn the_same_name_in_another_file_or_on_another_server_is_free_to_tick(cx: &mut TestAppContext) {
    let two = [(DeviceType::Server, "dock", "192.0.2.10"), (DeviceType::Server, "spare", "192.0.2.11")];
    let mut design = lab(&two);
    let on = |d: &Document, name: &str| {
        Target::device(d.devices.iter().find(|d| d.name == name).unwrap().id.clone())
    };
    let (dock, spare) = (on(&design, "dock"), on(&design, "spare"));
    let read = |text: &str| nexmap_import::read_compose(text.as_bytes()).unwrap();
    read("services:\n  shop: { image: nginx, depends_on: [db] }\n  db: { image: postgres }\n").apply(
        &mut design,
        &[0, 1].into(),
        Some(&dock),
    );
    let (bench, cx) = open(cx, design);
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    let wiki = "services:\n  wiki: { image: requarks/wiki, depends_on: [db] }\n  db: { image: postgres }\n";
    for (on, tick, services) in [(&dock, false, 4), (&dock, true, 3), (&spare, false, 4)] {
        bench.shell.update_in(cx, |s, window, cx| s.open_compose(Some(on.clone()), None, window, cx));
        settle(cx);
        let view = bench.shell.read_with(cx, |s, _| s.on_top::<nexmap_app::running::plan::ComposeView>());
        let view = view.expect("the window");
        view.update_in(cx, |v, window, cx| v.set_text(wiki.into(), window, cx));
        settle(cx);
        if tick {
            click(cx, "compose-take-1");
        }
        click(cx, "compose-add");
        let now = bench.document(cx);
        assert_eq!(now.services.len(), services);
        let (needs, db) =
            (&find(&now, "wiki").needs[0].any_of[0], now.services.iter().rev().find(|s| s.name == "db"));
        assert_eq!(needs.service_id(), db.map(|s| &s.id), "its own, or the one that was left as it");
        press(cx, "secondary-z");
        settle(cx);
        assert_eq!(bench.document(cx).services.len(), 2);
    }
}

#[gpui_kit::test]
fn a_compose_file_brought_to_import_goes_to_its_own_window(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, two_servers());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("docker-compose.yml");
    std::fs::write(&file, COMPOSE).unwrap();
    let transfer = bench.shell.read_with(cx, |s, _| s.transfer().clone());
    transfer.update_in(cx, |t, window, cx| {
        t.import(Some(nexmap_app::transfer::Input::File(file.clone())), window, cx);
    });
    settle(cx);
    assert!(!transfer.read_with(cx, |t, _| t.is_open()), "the import window makes room");
    assert!(cx.debug_bounds("compose-add").is_some(), "and the right one shows what is in it");
    press(cx, "escape");
    // With another file waiting its turn nothing is lost: it says what it is.
    let table = folder.path().join("gear.csv");
    std::fs::write(&table, "name,type\nEast,switch\n").unwrap();
    transfer.update_in(cx, |t, window, cx| {
        let files = [file, table].map(nexmap_app::transfer::Input::File);
        t.import_all(files.into(), window, cx);
    });
    settle(cx);
    let view = transfer.read_with(cx, |t, _| t.import_window().cloned()).unwrap();
    let why = view.read_with(cx, |v, _| v.trouble()).unwrap();
    assert!(why.contains("Docker Compose file"), "{why}");
}

/// What came in is said once, and not over the answer to what is asked next.
#[gpui_kit::test]
fn an_import_is_said_once_and_gives_way_to_what_is_asked(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, two_servers());
    let transfer = bench.shell.read_with(cx, |s, _| s.transfer().clone());
    let news = |cx: &mut VisualTestContext| transfer.read_with(cx, |t, _| t.news().join("\n"));
    let bring = |list: &str, cx: &mut VisualTestContext| {
        let list = transfer::Input::Text(list.into());
        transfer.update_in(cx, |t, window, cx| t.import(Some(list), window, cx));
        settle(cx);
        let view = transfer.read_with(cx, |t, _| t.import_window().cloned()).expect("the import window");
        view.update(cx, |view, cx| view.apply(cx));
        settle(cx);
        assert!(!transfer.read_with(cx, |t, _| t.is_open()), "it is in");
    };
    bring("Service\tRuns on\tNeeds\nDNS\tNorth\t\nMail\tNorth\tDNS\nTill\tSouth\tHeadquarters\n", cx);
    assert_eq!(bench.shell.read_with(cx, |s, _| s.showing()), Some(Side::Services));
    assert_eq!(bench.picked(cx), Vec::<String>::new(), "the panel has the name that is open");
    let said = news(cx);
    assert!(said.contains("3 services") && said.contains("1 name is still open"), "{said}");
    assert_eq!(bench.words(cx), "", "once is enough");
    press(cx, "w");
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    assert!(bench.plan(cx).read_with(cx, |p, _| p.asked().is_some()));
    assert_eq!((news(cx).as_str(), bench.words(cx).as_str()), ("", ""));

    // The same on the diagram.
    bring("Name,Type\nEast,switch\n", cx);
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Diagram, window, cx));
    settle(cx);
    assert!(news(cx).starts_with("Imported"), "{}", news(cx));
    cx.dispatch_action(editor::ToggleStressTest);
    settle(cx);
    assert_eq!(news(cx), "");

    // And on the sheet, and in the racks.
    cx.dispatch_action(editor::ToggleStressTest);
    bring("Name,Type\nWest,switch\n", cx);
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    press(cx, "secondary-shift-2");
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    assert!(news(cx).starts_with("Imported"), "{}", news(cx));
    press(cx, "w");
    assert_eq!(news(cx), "");
    bring("Name,Type\nYard,switch\n", cx);
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Racks, window, cx));
    settle(cx);
    assert!(news(cx).starts_with("Imported"), "{}", news(cx));
    cx.dispatch_action(rack::FailA);
    settle(cx);
    assert_eq!(news(cx), "");
}

#[gpui_kit::test]
fn the_wheel_does_the_same_over_the_plan_as_over_the_diagram(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, examples::home());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    let close = |cx: &mut VisualTestContext| {
        let close = bench.plan(cx).read_with(cx, |p, _| p.closeness());
        // What stands in the corner is always true.
        assert!(bounds(cx, format!("plan-closeness-{close}").leak()).is_some(), "{close}");
        close
    };
    let turn = |held: bool, cx: &mut VisualTestContext| {
        let position = bounds(cx, "plan-stage").unwrap().center();
        let delta = gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-60.)));
        let modifiers = Modifiers { control: held, ..Modifiers::default() };
        cx.simulate_event(gpui_kit::ScrollEvent { position, delta, modifiers, ..Default::default() });
        settle(cx);
    };
    let name = bench.plan(cx).read_with(cx, |p, _| p.design().things[0].name.to_string());
    let (all, before) = (close(cx), bench.at(cx, &name));
    turn(false, cx);
    assert_eq!(close(cx), all, "it moves");
    assert_eq!(bench.at(cx, &name).y, before.y - px(60.));
    turn(true, cx);
    assert_ne!(close(cx), all, "with the key it zooms");
    cx.update(|window, cx| window.click("plan-fit", cx));
    settle(cx);
    assert_eq!(close(cx), all);
    cx.update(|_, cx| nexmap_app::settings::change(cx, |s| s.wheel = nexmap_app::settings::Wheel::Zooms));
    turn(false, cx);
    assert_ne!(close(cx), all, "as it was chosen");
}

/// Nobody has to click into the field first.
#[gpui_kit::test]
fn a_compose_file_is_pasted_as_the_window_opens(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, lab(&[(DeviceType::Server, "dock", "192.0.2.10")]));
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    cx.write_to_clipboard(ClipboardItem::new_string("nothing of the kind".into()));
    bench.shell.update_in(cx, |s, window, cx| s.open_compose(None, None, window, cx));
    settle(cx);
    let view = bench.shell.read_with(cx, |s, _| s.on_top::<nexmap_app::running::plan::ComposeView>());
    let view = view.expect("the window");
    cx.write_to_clipboard(ClipboardItem::new_string(COMPOSE.into()));
    press(cx, "secondary-v");
    settle(cx);
    assert_eq!(view.read_with(cx, |v, _| v.new_ones()), 2);
    // Tab leaves the field as it is, and Escape closes the window.
    press(cx, "tab");
    settle(cx);
    assert_eq!(view.read_with(cx, |v, _| v.new_ones()), 2);
    press(cx, "escape");
    settle(cx);
    assert!(cx.debug_bounds("compose-add").is_none());
    // With a file there is no field, and the keyboard is still in the window.
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("stack.yml");
    std::fs::write(&file, STACK).unwrap();
    bench.shell.update_in(cx, |s, window, cx| s.open_compose(None, Some(file), window, cx));
    settle(cx);
    settle(cx);
    assert!(cx.debug_bounds("compose-add").is_some() && cx.debug_bounds("compose-text").is_none());
    press(cx, "escape");
    settle(cx);
    assert!(cx.debug_bounds("compose-add").is_none());
}

/// However long the list is.
#[gpui_kit::test]
fn what_a_compose_file_leaves_open_is_seen_before_it_is_added(cx: &mut TestAppContext) {
    let design = lab(&[(DeviceType::Server, "dock", "192.0.2.10"), (DeviceType::Nas, "vault", "192.0.2.20")]);
    let (bench, cx) = open(cx, design);
    let mut text = "services:\n".to_owned();
    for i in 0..40 {
        text +=
            &format!("  films-{i}:\n    image: jellyfin/jellyfin\n    volumes: ['/mnt/nas/films:/films']\n");
    }
    cx.write_to_clipboard(ClipboardItem::new_string(text));
    bench.shell.update_in(cx, |s, window, cx| s.open_compose(None, None, window, cx));
    settle(cx);
    settle(cx);
    let question = cx.debug_bounds("compose-elsewhere-0").unwrap();
    assert!(question.bottom() < cx.debug_bounds("compose-add").unwrap().top(), "{question:?}");
}

#[gpui_kit::test]
fn a_folder_under_a_mount_is_only_on_the_nas_when_somebody_says_so(cx: &mut TestAppContext) {
    let text =
        "services:\n  jellyfin:\n    image: jellyfin/jellyfin\n    volumes: ['/mnt/nas/films:/films']\n";
    let design = lab(&[(DeviceType::Server, "dock", "192.0.2.10"), (DeviceType::Nas, "vault", "192.0.2.20")]);
    let (bench, cx) = open(cx, design);
    let id = |bench: &Bench, cx: &mut VisualTestContext, name: &str| {
        bench.document(cx).devices.iter().find(|d| d.name == name).unwrap().id.clone()
    };
    let (dock, vault) = (id(&bench, cx, "dock"), id(&bench, cx, "vault"));
    for told in [false, true] {
        cx.write_to_clipboard(ClipboardItem::new_string(text.into()));
        let on = Some(Target::device(dock.clone()));
        bench.shell.update_in(cx, |s, window, cx| s.open_compose(on, None, window, cx));
        settle(cx);
        settle(cx);
        if told {
            // The same one a second time is not there by itself.
            assert!(cx.debug_bounds("compose-elsewhere-0").is_none());
            press(cx, "secondary-v");
            settle(cx);
        }
        assert!(cx.debug_bounds("compose-elsewhere-0").is_some(), "it is asked");
        if told {
            // Of what is there already, too.
            click(cx, "compose-elsewhere-0");
        }
        click(cx, "compose-add");
        settle(cx);
        let document = bench.document(cx);
        assert_eq!(document.services.len(), 1);
        let needs: Vec<_> =
            document.services.at(0).unwrap().needs.iter().flat_map(|n| n.any_of.clone()).collect();
        assert_eq!(needs, if told { vec![Target::device(vault.clone())] } else { vec![] });
    }
}

#[gpui_kit::test]
fn a_compose_file_can_be_dropped_on_the_field(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, lab(&[(DeviceType::Server, "dock", "192.0.2.10")]));
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    bench.shell.update_in(cx, |s, window, cx| s.open_compose(None, None, window, cx));
    settle(cx);
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("stack.yml");
    std::fs::write(&file, STACK).unwrap();
    let at = bounds(cx, "compose-text").expect("the field").center();
    let paths = gpui_kit::ExternalPaths([file].into_iter().collect());
    cx.simulate_event(gpui_kit::FileDropEvent::Entered { position: at, paths });
    settle(cx);
    cx.simulate_event(gpui_kit::FileDropEvent::Submit { position: at });
    settle(cx);
    settle(cx);
    let view = bench.shell.read_with(cx, |s, _| s.on_top::<nexmap_app::running::plan::ComposeView>());
    assert_eq!(view.expect("the window").read_with(cx, |v, _| v.new_ones()), 16);
}

#[gpui_kit::test]
fn what_to_do_can_be_written_where_the_sheet_is_exported(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, examples::home());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    bench.session(cx).update(cx, |s, cx| {
        s.edit("Forget", cx, |d| {
            for id in d.devices.ids().cloned().collect::<Vec<_>>() {
                d.devices.update(id.as_str(), |d| d.notes = None);
            }
        })
    });
    press(cx, "secondary-shift-2");
    settle(cx);
    cx.update(|window, cx| window.dispatch_action(Box::new(nexmap_app::editor::Export), cx));
    settle(cx);
    settle(cx);
    click(cx, "export-help");
    cx.simulate_input("Call Marie, 555 0100");
    press(cx, "enter");
    assert!(bounds(cx, "export-help-done").is_some());
    let notes: Vec<String> = bench.document(cx).devices.iter().filter_map(|d| d.notes.clone()).collect();
    assert_eq!(notes, ["If something goes wrong: Call Marie, 555 0100"]);
}

#[gpui_kit::test]
fn a_list_to_choose_from_says_when_it_is_cut_short(cx: &mut TestAppContext) {
    let mut document = two_servers();
    let layer = document.layers.at(0).unwrap().id.clone();
    for i in 0..20 {
        let device = Device::new(DeviceType::Server, 0., 0., layer.clone());
        document.devices.insert(Device { name: format!("Box {i:02}"), ..device });
    }
    let service = nexmap_model::Service::new("Charts");
    let id = service.id.clone();
    document.services.insert(service);
    let (bench, cx) = open(cx, document);
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    bench.plan(cx).update(cx, |p, cx| p.reveal(&Key::Service(id), cx));
    settle(cx);
    press(cx, "m");
    assert!(bounds(cx, "plan-pick-0").is_some(), "the list of machines");
    assert!(bounds(cx, "plan-pick-more").is_some());
    cx.simulate_input("Box 07");
    settle(cx);
    assert!(bounds(cx, "plan-pick-0").is_some() && bounds(cx, "plan-pick-more").is_none());
}

/// What is printed is not to look real when it is only the example.
#[gpui_kit::test]
fn the_addresses_of_an_example_are_offered_to_go_before_it_is_printed(cx: &mut TestAppContext) {
    let design = nexmap_plan::templates::build("small-office").unwrap();
    let count = |d: &Document| d.devices.iter().filter(|d| d.management_ip.is_some()).count();
    assert!(count(&design) > 3);
    let (bench, cx) = open(cx, design);
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    press(cx, "secondary-shift-2");
    settle(cx);
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    assert!(bounds(cx, "sheet-slip-do").is_some(), "said first, also to who has never seen a sheet");
    cx.update(|window, cx| window.dispatch_action(Box::new(nexmap_app::editor::Export), cx));
    settle(cx);
    settle(cx);
    click(cx, "export-take-out");
    assert_eq!(count(&bench.document(cx)), 0);
    assert!(bounds(cx, "export-example").is_none());
    press(cx, "escape");
    press(cx, "secondary-z");
    assert!(count(&bench.document(cx)) > 3, "one step to take back");
}

/// The foot of the plan, what is said after deleting, and what a safe copy leaves out say the
/// same number. The engine that everything runs in is a host, and none of the services.
#[gpui_kit::test]
fn every_place_says_the_same_number_of_services(cx: &mut TestAppContext) {
    let mut design = Document::new("Flat");
    drop(nexmap_running::typed::enter(
        &mut design,
        "Router\n mini: server, Proxmox VE\n  Films\n  Photos\n  Recipes\n pi: server, docker\n  Names\n  Door\n",
    ));
    let tally = design.tally();
    assert_eq!((tally.services, tally.hosts), (5, 2), "{:?}", design.services);
    let safe = nexmap_plan::redact::redact(&design, Default::default()).dropped;
    assert_eq!((safe.services, safe.hosts), (5, 2));
    let (bench, cx) = open(cx, design);
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    let plan = bench.plan(cx);
    assert_eq!(cx.update(|_, cx| plan.read(cx).counted(cx)), "5 services \u{b7} 2 hosts \u{b7} 3 devices");
    let at = bench.at(cx, "mini");
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    press(cx, "delete");
    click(cx, "confirm-go");
    let told = cx.update(|_, cx| plan.read(cx).told()).unwrap();
    assert_eq!(told, "Deleted mini, and 3 services that ran there.");
    assert_eq!(cx.update(|_, cx| plan.read(cx).counted(cx)), "2 services \u{b7} 1 host \u{b7} 2 devices");
}

/// Escape closes the menu of the right button and leaves what is chosen alone. The next one
/// is for the drawing.
#[gpui_kit::test]
fn escape_closes_the_menu_of_the_plan_first(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, examples::home());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    let at = bench.at(cx, "Home server");
    let ask = |cx: &mut VisualTestContext| {
        cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
        cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
        settle(cx);
        assert!(bounds(cx, "plan-menu").is_some());
        assert_eq!(bench.picked(cx), ["Home server"]);
    };
    ask(cx);
    // The arrows go through the menu, and not through the drawing.
    press(cx, "down");
    assert_eq!(bench.picked(cx), ["Home server"]);
    press(cx, "escape");
    assert!(bounds(cx, "plan-menu").is_none());
    assert_eq!(bench.picked(cx), ["Home server"]);
    press(cx, "escape");
    assert!(bench.picked(cx).is_empty());
    // And so it is with the keyboard back on the drawing while the menu is there.
    ask(cx);
    bench
        .plan(cx)
        .update_in(cx, |plan, window, cx| gpui_kit::Focusable::focus_handle(plan, cx).focus(window, cx));
    press(cx, "escape");
    assert!(bounds(cx, "plan-menu").is_none());
    assert_eq!(bench.picked(cx), ["Home server"]);
}

/// A key that stands in the menu does what it says, and the menu goes, as after a click in it.
#[gpui_kit::test]
fn the_menu_goes_when_a_key_does_what_stands_in_it(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, examples::home());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    let menu = |cx: &mut VisualTestContext| {
        let at = bench.at(cx, "Films");
        cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
        cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
        settle(cx);
        assert!(bounds(cx, "plan-menu").is_some());
    };
    for key in ["w", "escape", "m", "f2", "delete"] {
        menu(cx);
        // Up and down go through it.
        press(cx, "down");
        assert!(bounds(cx, "plan-menu").is_some());
        press(cx, key);
        assert!(bounds(cx, "plan-menu").is_none(), "{key} leaves the menu open");
        match key {
            "w" => assert!(bench.plan(cx).read_with(cx, |p, _| p.asked().is_some())),
            "delete" => click(cx, "confirm-cancel"),
            _ => {}
        }
        press(cx, "escape");
        press(cx, "escape");
    }
    // The name has the keyboard after F2, and not the drawing.
    let at = bench.at(cx, "Films");
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    menu(cx);
    press(cx, "f2");
    press(cx, "secondary-a");
    type_in(cx, "Cinema");
    press(cx, "enter");
    assert!(bench.document(cx).services.iter().any(|s| s.name == "Cinema"));
}

#[gpui_kit::test]
fn the_wheel_slides_the_plan_wherever_it_is_pressed_and_from_afar_names_are_said(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, examples::home());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    let from = bench.at(cx, "Films");
    cx.simulate_click(from, Modifiers::default());
    settle(cx);
    let before = bench.document(cx);
    cx.simulate_mouse_down(from, MouseButton::Middle, Modifiers::default());
    cx.simulate_mouse_up(from, MouseButton::Middle, Modifiers::default());
    settle(cx);
    assert_eq!(bench.plan(cx).read_with(cx, |p, _| p.picked().len()), 1, "a press alone chooses nothing");
    cx.simulate_mouse_down(from, MouseButton::Middle, Modifiers::default());
    for step in [10., 40., 80.] {
        cx.simulate_mouse_move(from + point(px(step), px(30.)), MouseButton::Middle, Modifiers::default());
    }
    cx.simulate_mouse_up(from + point(px(80.), px(30.)), MouseButton::Middle, Modifiers::default());
    settle(cx);
    let to = bench.at(cx, "Films");
    assert!(f32::from((to - from).x - px(80.)).abs() < 1., "{from:?} {to:?}");
    assert_eq!(bench.document(cx), before);
    assert!(bounds(cx, "plan-hint").is_none(), "its name can be read");
    for _ in 0..5 {
        press(cx, "-");
    }
    let to = bench.at(cx, "Films");
    cx.simulate_mouse_move(to, None, Modifiers::default());
    settle(cx);
    assert!(bounds(cx, "plan-hint").is_some());
    let said = bench.plan(cx).read_with(cx, |p, _| p.hint());
    assert!(said.as_deref().is_some_and(|said| said.contains(" on ")), "{said:?}");
    let away = gpui_kit::ScrollDelta::Pixels(point(px(0.), px(900.)));
    cx.simulate_event(gpui_kit::ScrollEvent { position: to, delta: away, ..Default::default() });
    settle(cx);
    assert!(bounds(cx, "plan-hint").is_none(), "nothing is under the pointer any more");
}

/// The order to start things again is one press away, all of it, and before the rest of the answer.
#[gpui_kit::test]
fn what_to_start_first_after_a_power_cut_is_one_press_away(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, sizes::lab());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    click(cx, "plan-start-order");
    let plan = bench.plan(cx);
    let (all, shown) = cx.update(|_, cx| plan.read(cx).to_bring_back());
    assert!(all > 6 && shown == all, "{shown} of {all}");
    let top =
        |cx: &mut VisualTestContext, name: &str| bounds(cx, name).unwrap_or_else(|| panic!("{name}")).top();
    assert!(top(cx, "plan-section-back") < top(cx, "plan-section-when"));
    // From the sheet too, and an ordinary question is answered as ever.
    press(cx, "escape");
    press(cx, "secondary-shift-2");
    settle(cx);
    cx.dispatch_action(nexmap_app::running::StartOrder);
    cx.update(|window, cx| window.simulate_next_frame(cx));
    settle(cx);
    assert_eq!(cx.update(|_, cx| plan.read(cx).to_bring_back()), (all, all));
    press(cx, "escape");
    press(cx, "w");
    cx.executor().advance_clock(Duration::from_secs(2));
    settle(cx);
    assert!(top(cx, "plan-section-when") < top(cx, "plan-section-back"));
}
