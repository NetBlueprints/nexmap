//! A design by site, gear that belongs in the rack, pages for each site and the guided
//! example, all with real pointer and key events over a real library on disk.

#![allow(clippy::unwrap_used)]

use std::fs;

use gpui_kit::{
    AppContext as _, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point,
    TestAppContext, VisualTestContext, component::Root, px, size, test::TestWindowExt as _,
};
use nexmap_app::{
    editor::{LessonStep, Session, Workbench},
    shell::Shell,
    store::Store,
    transfer::{Kind, View},
};
use nexmap_engine::topology::Belongs;
use nexmap_library::{Library, Places};
use nexmap_model::{Document, Id, LocationKind, TopologyRole, load};
use nexmap_plan::{
    practice,
    sites::{self, Level, example},
};

struct Bench {
    shell: Entity<Shell>,
    folder: tempfile::TempDir,
}

fn start(cx: &mut TestAppContext, wide: f32, high: f32) -> (Bench, &mut VisualTestContext) {
    let folder = tempfile::tempdir().unwrap();
    let places = Places { data: folder.path().join("data"), library: folder.path().join("designs") };
    let (mut library, _) = Library::open(places.clone()).unwrap();
    library.set_setting("profile", &serde_json::json!({ "look": "dark", "name": "Sam" })).unwrap();
    let out = folder.path().join("out");
    fs::create_dir(&out).unwrap();
    library.set_setting("export-folder", &out.to_str().unwrap().into()).unwrap();
    drop(library);
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::editor::init(cx);
        nexmap_app::home::init(cx);
        nexmap_app::rack::init(cx);
        nexmap_app::start::init(cx);
        nexmap_app::transfer::init(cx);
        nexmap_app::shell::init(cx);
        cx.set_reduce_motion(true);
        Store::init(places, cx).unwrap();
    });
    let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
    let inside = slot.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let shell = cx.new(|cx| Shell::start(window, cx));
        *inside.borrow_mut() = Some(shell.clone());
        Root::new(shell, window, cx)
    });
    cx.simulate_resize(size(px(wide), px(high)));
    settle(cx);
    let shell = slot.borrow().clone().unwrap();
    (Bench { shell, folder }, cx)
}

fn open(cx: &mut TestAppContext, design: Document) -> (Bench, &mut VisualTestContext) {
    let (bench, cx) = start(cx, 1440., 900.);
    cx.update(|window, cx| bench.shell.update(cx, |shell, cx| shell.create(design, window, cx)));
    settle(cx);
    (bench, cx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
    }
    cx.run_until_parked();
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

fn write(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_input(text);
    settle(cx);
}

fn button(cx: &mut VisualTestContext, id: &'static str) {
    cx.update(|window, cx| window.click(id, cx));
    settle(cx);
}

fn click(cx: &mut VisualTestContext, name: &'static str) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not on screen")).center();
    click_at(cx, at);
}

fn click_at(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

fn double_click(cx: &mut VisualTestContext, at: Point<Pixels>) {
    for click_count in 1..=2 {
        let button = MouseButton::Left;
        cx.simulate_event(MouseDownEvent { position: at, button, click_count, ..Default::default() });
        cx.simulate_event(MouseUpEvent { position: at, button, click_count, ..Default::default() });
    }
    settle(cx);
}

impl Bench {
    fn diagram(&self, cx: &mut VisualTestContext) -> Entity<Workbench> {
        self.shell.read_with(cx, |shell, _| shell.diagram()).expect("the diagram is open")
    }

    fn session(&self, cx: &mut VisualTestContext) -> Entity<Session> {
        self.diagram(cx).read_with(cx, |d, _| d.session().clone())
    }

    fn design(&self, cx: &mut VisualTestContext) -> Document {
        self.session(cx).read_with(cx, |s, _| s.document().clone())
    }

    /// The names on the overview, with how many devices and the worst finding.
    fn cards(&self, cx: &mut VisualTestContext) -> Option<Vec<(String, usize, String)>> {
        let overview = self.diagram(cx).read_with(cx, |d, _| d.overview().cloned())?;
        Some(overview.update(cx, |overview, cx| overview.cards(cx)))
    }

    fn card(&self, name: &str, cx: &mut VisualTestContext) -> Point<Pixels> {
        let overview = self.diagram(cx).read_with(cx, |d, _| d.overview().cloned()).unwrap();
        overview.update(cx, |overview, cx| overview.place_of(name, cx)).unwrap()
    }

    fn shown_alone(&self, cx: &mut VisualTestContext) -> Option<String> {
        self.session(cx).read_with(cx, |s, _| s.focus().map(|f| f.name.to_string()))
    }

    fn drawn(&self, cx: &mut VisualTestContext) -> usize {
        let session = self.session(cx);
        session.read_with(cx, |s, _| s.document().devices.iter().filter(|d| s.is_drawn(d)).count())
    }

    /// What is in the project's file.
    fn on_disk(&self) -> Document {
        let files = fs::read_dir(self.folder.path().join("designs")).unwrap();
        let mut files =
            files.map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "nexmap"));
        load(&fs::read(files.next().unwrap()).unwrap()).unwrap().document
    }

    fn save(&self, cx: &mut VisualTestContext) {
        press(cx, "secondary-s");
        // Files are written on real threads.
        for _ in 0..50 {
            let saved = self.shell.read_with(cx, |shell, cx| {
                shell.project().is_some_and(|p| *p.read(cx).state() == nexmap_app::project::SaveState::Saved)
            });
            if saved {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
            settle(cx);
        }
        panic!("it was not saved");
    }
}

#[gpui_kit::test]
fn tidying_by_site_is_asked_for_made_undone_and_kept(cx: &mut TestAppContext) {
    let before = example::enterprise();
    let (bench, cx) = open(cx, before.clone());
    bench.session(cx).update(cx, |s, cx| {
        s.edit("Lock", cx, |d| {
            d.devices.update("b3-sw1", |d| d.locked = Some(true));
        });
    });
    settle(cx);
    let locked = bench.design(cx);

    press(cx, "secondary-k");
    write(cx, "tidy by site");
    press(cx, "enter");
    assert!(cx.debug_bounds("by-site").is_some(), "it asks how first");
    assert_eq!(bench.design(cx), locked, "nothing moves for the asking");
    press(cx, "escape");
    assert!(cx.debug_bounds("by-site").is_none());

    press(cx, "secondary-k");
    write(cx, "tidy by site");
    press(cx, "enter");
    press(cx, "enter");
    let after = bench.design(cx);
    let at = |d: &Document, id: &str| d.devices.get(id).map(|d| (d.x, d.y)).unwrap();
    assert_ne!(at(&after, "ho-core1"), at(&locked, "ho-core1"));
    assert_eq!(at(&after, "b3-sw1"), at(&locked, "b3-sw1"), "what is locked stays");
    assert_eq!(after.objects.len(), 10, "a zone for each site");

    bench.save(cx);
    assert_eq!(bench.on_disk().devices, after.devices);
    assert_eq!(bench.on_disk().objects, after.objects);
    press(cx, "secondary-z");
    assert_eq!(bench.design(cx), locked, "one undo takes all of it back");
    press(cx, "secondary-shift-z");
    assert_eq!(bench.design(cx).devices, after.devices);
}

#[gpui_kit::test]
fn the_overview_finds_a_site_shows_it_by_itself_and_goes_back(cx: &mut TestAppContext) {
    let mut design = example::enterprise();
    design.devices.update("b4-cam", |d| d.management_ip = Some("10.60.0.8".into()));
    let (bench, cx) = open(cx, design.clone());
    let view = |bench: &Bench, cx: &mut VisualTestContext| {
        bench.diagram(cx).read_with(cx, |d, cx| d.canvas().read(cx).viewport())
    };
    let whole = view(&bench, cx);

    press(cx, "o");
    let cards = bench.cards(cx).expect("the overview is open");
    assert_eq!(cards.len(), 11);
    assert_eq!(cards[0], ("Head office".into(), 16, "Nothing found".into()));
    assert!(cards.contains(&("Dunmoor".into(), 8, "1 warning".into())), "{cards:?}");
    assert_eq!(cards[10].0, sites::NO_PLACE);

    // Typing looks for one, and Enter opens it.
    write(cx, "dun");
    assert_eq!(bench.cards(cx).unwrap().len(), 1);
    press(cx, "enter");
    assert_eq!(bench.cards(cx), None);
    assert_eq!(bench.shown_alone(cx).as_deref(), Some("Dunmoor"));
    assert_eq!(bench.drawn(cx), 8);
    assert_eq!(bench.design(cx), design, "looking changes nothing");
    assert_ne!(view(&bench, cx), whole, "it is fitted to the window");

    // Selecting everything takes only what is shown.
    press(cx, "secondary-a");
    let selected = bench.session(cx).read_with(cx, |s, _| s.selection().len());
    assert_eq!(selected, 8);
    press(cx, "escape");
    press(cx, "escape");
    assert_eq!(bench.shown_alone(cx), None);
    assert_eq!((bench.drawn(cx), view(&bench, cx)), (90, whole), "the drawing is as it was");

    // With the pointer: a card is chosen with one click and opened with two.
    press(cx, "o");
    let fenwater = bench.card("Fenwater", cx);
    click_at(cx, fenwater);
    assert!(bench.cards(cx).is_some());
    double_click(cx, fenwater);
    assert_eq!(bench.shown_alone(cx).as_deref(), Some("Fenwater"));
    click(cx, "site-leave");
    assert_eq!(bench.shown_alone(cx), None);

    // Escape clears what was typed, and then goes back.
    press(cx, "o");
    write(cx, "nowhere at all");
    assert_eq!(bench.cards(cx).unwrap().len(), 0);
    press(cx, "enter");
    assert!(bench.cards(cx).is_some(), "there is nothing to open");
    press(cx, "escape");
    assert_eq!(bench.cards(cx).unwrap().len(), 11);
    press(cx, "down down down");
    press(cx, "enter");
    assert_eq!(bench.shown_alone(cx).as_deref(), Some("Brantmere"));
}

#[gpui_kit::test]
fn what_is_added_to_a_site_shown_by_itself_is_in_that_site(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, example::enterprise());
    press(cx, "o");
    write(cx, "eastlow");
    press(cx, "enter");
    press(cx, "a");
    write(cx, "router");
    press(cx, "enter");
    let design = bench.design(cx);
    let added = design.devices.iter().next_back().unwrap();
    assert_eq!(added.location_id, Some(Id::from("site-6")));
    assert_eq!(bench.drawn(cx), 9, "and it is in sight");
    // Tidying here leaves alone what cannot be seen.
    press(cx, "secondary-shift-l");
    let after = bench.design(cx);
    for d in design.devices.iter().filter(|d| d.location_id != added.location_id) {
        assert_eq!(after.devices.get(d.id.as_str()).unwrap(), d);
    }
    // A finding elsewhere shows everything again, so that it can be looked at.
    bench.session(cx).update(cx, |s, cx| s.reveal(vec!["ho-core1".into()], cx));
    settle(cx);
    assert_eq!(bench.shown_alone(cx), None);
}

#[gpui_kit::test]
fn a_design_without_places_says_what_to_do(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, nexmap_plan::templates::build("small-office").unwrap());
    press(cx, "o");
    assert!(cx.debug_bounds("overview-places").is_some());
    click(cx, "overview-places");
    let open = bench.diagram(cx).read_with(cx, |d, _| d.overview().is_some());
    assert!(!open);
    let before = bench.design(cx);
    press(cx, "secondary-k");
    write(cx, "tidy by site");
    press(cx, "enter");
    assert!(cx.debug_bounds("by-site").is_none(), "there is nothing to ask");
    assert_eq!(bench.design(cx), before);
}

fn choose(cx: &mut VisualTestContext, id: &'static str, down: usize) {
    button(cx, id);
    for _ in 0..down {
        press(cx, "down");
    }
    press(cx, "enter");
}

#[gpui_kit::test]
fn where_a_device_belongs_is_said_for_one_or_many_and_findings_follow(cx: &mut TestAppContext) {
    let mut design = example::enterprise();
    // A switch nobody joined to anything.
    design.links.retain(|l| !l.touches(&"b1-cam".into()));
    let (bench, cx) = open(cx, design.clone());
    // High enough for all of the inspector.
    cx.simulate_resize(size(px(1440.), px(2000.)));
    let unlinked =
        |d: &Document| nexmap_engine::validate(d).iter().any(|i| i.objects.contains(&"b1-cam".into()));
    assert!(unlinked(&bench.design(cx)));
    bench.session(cx).update(cx, |s, cx| s.select(["b1-cam".into()].into(), false, cx));
    settle(cx);
    // Automatic, on the network, only in the rack, both.
    choose(cx, "belongs", 3);
    let role = |d: &Document, id: &str| d.devices.get(id).unwrap().topology_role.clone();
    let after = bench.design(cx);
    assert_eq!(role(&after, "b1-cam"), Some(TopologyRole::PhysicalOnly));
    assert!(!unlinked(&after), "it needs no links now");
    press(cx, "escape");
    bench.save(cx);
    assert_eq!(role(&bench.on_disk(), "b1-cam"), Some(TopologyRole::PhysicalOnly));

    // Hiding rack-only gear hides it and deletes nothing.
    press(cx, "secondary-k");
    write(cx, "rack-only gear");
    press(cx, "enter");
    assert_eq!(bench.drawn(cx), 89);
    assert_eq!(bench.design(cx), after);
    click(cx, "left-out-show");
    assert_eq!(bench.drawn(cx), 90);

    // Several at once, and back to automatic, which leaves no word in the file.
    let two = ["b1-cam", "b2-cam"];
    bench.session(cx).update(cx, |s, cx| s.select(two.map(Id::from).into(), false, cx));
    settle(cx);
    choose(cx, "belongs", 4);
    assert!(two.iter().all(|id| role(&bench.design(cx), id) == Some(TopologyRole::Both)));
    choose(cx, "belongs", 1);
    assert!(two.iter().all(|id| role(&bench.design(cx), id).is_none()));
}

#[gpui_kit::test]
fn rack_gear_is_put_on_the_diagram_as_the_same_device(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, example::enterprise());
    cx.simulate_resize(size(px(1440.), px(2000.)));
    let count = bench.design(cx).devices.len();
    bench.session(cx).update(cx, |s, cx| s.select(["rack-0-UPS".into()].into(), false, cx));
    press(cx, "secondary-k");
    write(cx, "go to the racks");
    press(cx, "enter");
    bench.session(cx).update(cx, |s, cx| s.select(["rack-0-UPS".into()].into(), false, cx));
    settle(cx);
    button(cx, "rack-put-diagram");
    let after = bench.design(cx);
    let ups = after.devices.get("rack-0-UPS").unwrap();
    assert!(!ups.is_parked() && ups.ru == Some(1), "it is in both");
    assert_eq!((Belongs::of(ups), after.devices.len()), (Belongs::Both, count));
    press(cx, "secondary-z");
    assert!(bench.design(cx).devices.get("rack-0-UPS").unwrap().is_parked());
}

#[gpui_kit::test]
fn a_pdf_by_site_shows_its_pages_and_covers_what_the_view_hides(cx: &mut TestAppContext) {
    let mut design = example::enterprise();
    design.devices.update("b1-cam", |d| d.topology_role = Some(TopologyRole::PhysicalOnly));
    let (bench, cx) = open(cx, design);
    bench.session(cx).update(cx, |s, cx| s.hide_rack_gear(true, cx));
    let window = |cx: &mut VisualTestContext| {
        let transfer = bench.shell.read_with(cx, |shell, _| shell.transfer().clone());
        transfer.read_with(cx, |t, _| t.export_window().cloned()).expect("the export window")
    };
    press(cx, "secondary-e");
    window(cx).update(cx, |w, cx| w.choose(Kind::Pdf, cx));
    settle(cx);
    choose(cx, "spread", 5);
    let pages = |cx: &mut VisualTestContext| {
        window(cx).read_with(cx, |w, _| match w.view() {
            Some(View::Pages { pages, at, .. }) => (pages.clone(), *at),
            _ => panic!("no pages are shown"),
        })
    };
    let (all, at) = pages(cx);
    assert_eq!((all[0].title.as_str(), all[1].title.as_str(), at), ("Overview", "Head office", 0));
    button(cx, "pdf-after");
    assert_eq!(pages(cx).1, 1);
    let made = |cx: &mut VisualTestContext| window(cx).read_with(cx, |w, _| w.file().cloned()).unwrap();
    assert!(made(cx).bytes.starts_with(b"%PDF"), "turning a page keeps the file");
    // The view hides one device. The file has it, until someone says otherwise here.
    assert!(window(cx).read_with(cx, |w, _| w.choices().rack_gear));
    let with = made(cx).bytes.len();
    window(cx).update(cx, |w, cx| w.set(cx, |c| c.rack_gear = false));
    settle(cx);
    assert!(made(cx).bytes.len() < with);
}

#[gpui_kit::test]
fn the_guided_example_is_done_with_the_keyboard_in_a_small_window(cx: &mut TestAppContext) {
    let (bench, cx) = start(cx, 880., 600.);
    press(cx, "secondary-n");
    // The other ways to begin come first.
    assert!(cx.debug_bounds("make-network").is_some());
    press(cx, "end");
    cx.simulate_keystrokes("enter");
    // A button is pressed once the key comes up again.
    cx.simulate_event(gpui_kit::KeyUpEvent { keystroke: gpui_kit::Keystroke::parse("enter").unwrap() });
    settle(cx);
    let step = |cx: &mut VisualTestContext| bench.diagram(cx).read_with(cx, |d, cx| d.lesson_step(cx));
    assert_eq!(step(cx), Some(LessonStep::Look));
    press(cx, "enter");
    assert_eq!(step(cx), Some(LessonStep::Go));
    press(cx, "enter");
    assert_eq!(step(cx), Some(LessonStep::Fix));
    // The field has the keyboard now.
    press(cx, "secondary-a");
    write(cx, "10.10.10.400");
    press(cx, "enter");
    assert_eq!(step(cx), Some(LessonStep::Fix), "another mistake is still one");
    press(cx, "secondary-a");
    write(cx, practice::RIGHT);
    press(cx, "enter");
    assert_eq!(step(cx), Some(LessonStep::Done));
    assert!(bench.design(cx).devices.iter().any(|d| d.management_ip.as_deref() == Some(practice::RIGHT)));
    click(cx, "lesson-next");
    assert_eq!(step(cx), None);
    assert!(cx.debug_bounds("lesson").is_none());
}

#[gpui_kit::test]
fn the_guided_example_is_done_with_the_pointer(cx: &mut TestAppContext) {
    let (bench, cx) = start(cx, 1000., 700.);
    press(cx, "secondary-n");
    click(cx, "start-guided");
    let step = |cx: &mut VisualTestContext| bench.diagram(cx).read_with(cx, |d, cx| d.lesson_step(cx));
    click(cx, "lesson-next");
    click(cx, "lesson-next");
    assert_eq!(step(cx), Some(LessonStep::Fix));
    // Undoing the cure brings the mistake back, and the example with it.
    let id = practice::device(&bench.design(cx)).unwrap();
    bench.session(cx).update(cx, |s, cx| {
        s.edit("Address", cx, |d| {
            d.devices.update(id.as_str(), |d| d.management_ip = Some(practice::RIGHT.into()));
        })
    });
    settle(cx);
    assert_eq!(step(cx), Some(LessonStep::Done));
    bench.session(cx).update(cx, |s, cx| s.undo(cx));
    settle(cx);
    assert_eq!(step(cx), Some(LessonStep::Fix));
}

#[gpui_kit::test]
fn an_overview_by_floor_when_there_are_floors(cx: &mut TestAppContext) {
    let mut design = example::enterprise();
    let floor = nexmap_model::Location {
        id: "f1".into(),
        parent_id: Some("site-0".into()),
        ..nexmap_model::Location::new("Floor 1", LocationKind::Floor)
    };
    design.locations.insert(floor);
    design.devices.update("ho-app1", |d| d.location_id = Some("f1".into()));
    let (bench, cx) = open(cx, design);
    press(cx, "o");
    assert_eq!(bench.cards(cx).unwrap().len(), 11);
    let overview = bench.diagram(cx).read_with(cx, |d, _| d.overview().cloned()).unwrap();
    choose(cx, "overview-level", 2);
    assert_eq!(overview.read_with(cx, |o, _| o.level), Level::Floor);
    let cards = bench.cards(cx).unwrap();
    assert!(cards.iter().any(|c| c.0 == "Head office/Floor 1" && c.1 == 1), "{cards:?}");
}
