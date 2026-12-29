//! Tasks that finish themselves, made and followed with real key and pointer events over a
//! library on disk.

#![allow(clippy::unwrap_used)]

use std::{cell::RefCell, rc::Rc, time::Duration};

use gpui_kit::{
    AppContext as _, Bounds, Entity, Modifiers, MouseButton, Pixels, TestAppContext, VisualTestContext,
    component::Root, px, size, test::TestWindowExt as _,
};
use nexmap_app::{
    editor::{self, Session, Tab},
    home, keys, rack,
    shell::{self, Shell, Side},
    store::Store,
    watch,
};
use nexmap_engine::rules::make_rule;
use nexmap_library::{ActivityKind, Library, Places, Task, TaskState};
use nexmap_model::{CustomRule, Device, DeviceType, Document, Id, Link, Rack, RuleKind};
use serde_json::json;

struct Bench {
    shell: Entity<Shell>,
    store: Entity<Store>,
    session: Entity<Session>,
    project: Id,
    _folder: tempfile::TempDir,
}

fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

/// Leaves everything alone for some seconds.
fn pass(cx: &mut VisualTestContext, seconds: u64) {
    settle(cx);
    for _ in 0..seconds * 4 {
        cx.executor().advance_clock(Duration::from_millis(250));
        cx.run_until_parked();
    }
    settle(cx);
}

fn button(cx: &mut VisualTestContext, id: &str) {
    let id: &'static str = Box::leak(id.to_owned().into_boxed_str());
    cx.update(|window, cx| window.click(id, cx));
    settle(cx);
}

fn bounds(cx: &mut VisualTestContext, name: &str) -> Option<Bounds<Pixels>> {
    cx.debug_bounds(Box::leak(name.to_owned().into_boxed_str()))
}

/// Opens the app on a design that has just become a project.
fn open(document: Document, cx: &mut TestAppContext) -> (Bench, &mut VisualTestContext) {
    let folder = tempfile::tempdir().unwrap();
    let places = Places { data: folder.path().join("data"), library: folder.path().join("designs") };
    let (mut library, _) = Library::open(places.clone()).unwrap();
    library.set_setting("profile", &json!({ "look": "dark", "name": "Robin", "place": "office" })).unwrap();
    drop(library);
    let store = cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::theme::init(gpui_kit::component::ThemeMode::Dark, cx);
        editor::init(cx);
        home::init(cx);
        rack::init(cx);
        shell::init(cx);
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
    settle(cx);
    cx.update(|window, cx| shell.update(cx, |shell, cx| shell.create(document, window, cx)));
    settle(cx);
    settle(cx);
    let project = shell.read_with(cx, |shell, _| shell.project().cloned()).expect("an open project");
    let (project, session) = project.read_with(cx, |p, _| (p.id().clone(), p.session.clone()));
    (Bench { shell, store, session, project, _folder: folder }, cx)
}

/// Two switches with one address, and nothing joined.
fn office() -> Document {
    let mut document = Document::new("Office");
    let layer = document.layers.at(0).unwrap().id.clone();
    for (n, name) in ["SW-1", "SW-2"].into_iter().enumerate() {
        let mut device = Device::new(DeviceType::Switch, 200. * n as f64, 0., layer.clone());
        (device.name, device.management_ip) = (name.into(), Some("192.0.2.1".into()));
        document.devices.insert(device);
    }
    document
}

impl Bench {
    fn tasks(&self, cx: &mut VisualTestContext) -> Vec<Task> {
        settle(cx);
        self.store.read_with(cx, |store, _| store.now(|l| l.tasks(&self.project))).unwrap()
    }

    fn task(&self, cx: &mut VisualTestContext) -> Task {
        let mut tasks = self.tasks(cx);
        assert_eq!(tasks.len(), 1, "{tasks:?}");
        tasks.remove(0)
    }

    fn edit(&self, cx: &mut VisualTestContext, edit: impl FnOnce(&mut Document)) {
        assert!(self.session.update(cx, |s, cx| s.edit("Change", cx, edit)));
        settle(cx);
    }

    fn give(&self, cx: &mut VisualTestContext, name: &str, address: &str) {
        self.edit(cx, |d| {
            let id = d.devices.iter().find(|d| d.name == name).unwrap().id.clone();
            d.devices.update(id.as_str(), |d| d.management_ip = Some(address.into()));
        });
    }

    fn checks(&self, cx: &mut VisualTestContext) {
        let diagram = self.shell.read_with(cx, |shell, _| shell.diagram()).unwrap();
        diagram.update(cx, |diagram, cx| diagram.open_tab(Tab::Checks, cx));
        settle(cx);
    }
}

#[gpui_kit::test]
fn a_task_is_made_at_one_press_and_ticked_when_the_design_has_put_it_right(cx: &mut TestAppContext) {
    let (bench, cx) = open(office(), cx);
    bench.checks(cx);
    button(cx, "task-0");
    let task = bench.task(cx);
    assert_eq!(
        (task.title.as_str(), task.state),
        ("Give SW-1 and SW-2 different addresses", TaskState::ToDo)
    );
    assert!(task.object.is_some() && task.watch.is_some());
    // The same button leads to it now, and makes no second one.
    button(cx, "task-0");
    assert_eq!(bench.tasks(cx).len(), 1);

    bench.give(cx, "SW-2", "192.0.2.2");
    pass(cx, 1);
    assert_eq!(bench.task(cx).state, TaskState::ToDo, "it has to hold for a moment");
    pass(cx, 3);
    assert!(bench.task(cx).is_done_by_design());

    // Undo brings the fault back, and the task with it.
    bench.session.update(cx, |s, cx| s.undo(cx));
    pass(cx, 3);
    assert_eq!(bench.task(cx).state, TaskState::ToDo);
    let said = bench.store.read_with(cx, |s, _| s.now(|l| l.activity(Some(&bench.project), 9))).unwrap();
    let kinds: Vec<_> = said.iter().map(|a| a.kind).take(3).collect();
    assert_eq!(kinds, [ActivityKind::TaskBack, ActivityKind::TaskDone, ActivityKind::TaskAdded]);
}

#[gpui_kit::test]
fn a_change_that_is_taken_back_at_once_ticks_nothing_and_a_save_does_not_wait(cx: &mut TestAppContext) {
    let (bench, cx) = open(office(), cx);
    bench.checks(cx);
    button(cx, "task-0");
    bench.give(cx, "SW-2", "192.0.2.2");
    pass(cx, 1);
    bench.session.update(cx, |s, cx| s.undo(cx));
    pass(cx, 5);
    assert_eq!(bench.task(cx).state, TaskState::ToDo);
    assert_eq!(bench.task(cx).done_at, None);

    bench.give(cx, "SW-2", "192.0.2.2");
    cx.simulate_keystrokes("secondary-s");
    pass(cx, 1);
    assert!(bench.task(cx).is_done_by_design(), "saved, so it is meant");
}

#[gpui_kit::test]
fn a_field_that_is_being_typed_in_waits_longer(cx: &mut TestAppContext) {
    let (bench, cx) = open(office(), cx);
    bench.checks(cx);
    button(cx, "task-0");
    let second = bench.session.read_with(cx, |s, _| s.document().devices.at(1).unwrap().id.clone());
    bench.session.update(cx, |s, cx| {
        s.type_in("address", "Address", cx, |d| {
            d.devices.update(second.as_str(), |d| d.management_ip = Some("192.0.2.".into()));
        })
    });
    pass(cx, 3);
    assert_eq!(bench.task(cx).state, TaskState::ToDo, "half an address is no answer");
    pass(cx, 5);
    assert!(bench.task(cx).is_done_by_design());
}

#[gpui_kit::test]
fn a_person_has_the_last_word(cx: &mut TestAppContext) {
    let (bench, cx) = open(office(), cx);
    bench.checks(cx);
    button(cx, "task-0");
    let first = bench.session.read_with(cx, |s, _| s.document().devices.at(0).unwrap().id.clone());
    bench.session.update(cx, |s, cx| s.select([first].into(), false, cx));
    settle(cx);
    // Ticked in the panel of the device, with the fault still there.
    let id = bench.task(cx).id;
    let tick = bounds(cx, &format!("panel-tick-{id}")).expect("its tasks are listed").center();
    cx.simulate_click(tick, Modifiers::default());
    assert_eq!(bench.task(cx).state, TaskState::Done);
    pass(cx, 4);
    let task = bench.task(cx);
    assert!(task.state == TaskState::Done && !task.is_done_by_design());
    bench.give(cx, "SW-2", "192.0.2.2");
    pass(cx, 4);
    bench.give(cx, "SW-2", "192.0.2.1");
    pass(cx, 4);
    assert_eq!(bench.task(cx).state, TaskState::Done, "it was closed by hand");
    // Made again, it is the same task and it is watched again.
    button(cx, "task-0");
    let task = bench.task(cx);
    assert_eq!((task.id, task.state), (id, TaskState::ToDo));
}

#[gpui_kit::test]
fn one_task_can_be_for_all_that_are_alike(cx: &mut TestAppContext) {
    let mut design = office();
    let layer = design.layers.at(0).unwrap().id.clone();
    for n in 3..5 {
        let mut device = Device::new(DeviceType::Switch, 200. * f64::from(n), 0., layer.clone());
        device.name = format!("SW-{n}");
        design.devices.insert(device);
    }
    let (bench, cx) = open(design, cx);
    bench.checks(cx);
    let row = bounds(cx, "finding-1").expect("a device without links").center();
    cx.simulate_mouse_down(row, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(row, MouseButton::Right, Modifiers::default());
    settle(cx);
    // The last of the menu.
    cx.simulate_keystrokes("up enter");
    let task = bench.task(cx);
    assert_eq!((task.title.as_str(), task.left()), ("Connect 4 devices", Some((4, 4))));
    // It is in the panel of each of them too.
    let one = bench.session.read_with(cx, |s, _| s.document().devices.at(3).unwrap().id.clone());
    bench.session.update(cx, |s, cx| s.select([one].into(), false, cx));
    settle(cx);
    assert!(bounds(cx, &format!("panel-tick-{}", task.id)).is_some());
    let link = |d: &mut Document, a: usize, b: usize| {
        let ends = [a, b].map(|n| d.devices.at(n).unwrap().id.clone());
        let [a, b] = ends;
        d.links.insert(Link::new(a, b, layer.clone()));
    };
    bench.edit(cx, |d| link(d, 0, 1));
    pass(cx, 3);
    assert_eq!(bench.task(cx).left(), Some((2, 4)));
    bench.edit(cx, |d| link(d, 2, 3));
    pass(cx, 3);
    assert!(bench.task(cx).is_done_by_design());
}

#[gpui_kit::test]
fn a_deleted_device_leaves_a_question_that_undo_takes_back(cx: &mut TestAppContext) {
    let (bench, cx) = open(office(), cx);
    bench.edit(cx, |d| {
        let layer = d.layers.at(0).unwrap().id.clone();
        let mut spare = Device::new(DeviceType::Switch, 400., 0., layer);
        spare.name = "SW-3".into();
        d.devices.insert(spare);
    });
    bench.checks(cx);
    // SW-1 has no links.
    button(cx, "task-1");
    let task = bench.task(cx);
    assert_eq!(task.title, "Connect SW-1");
    bench.edit(cx, |d| d.devices.retain(|d| d.name != "SW-1"));
    pass(cx, 3);
    let asked = bench.task(cx);
    assert_eq!(asked.state, TaskState::ToDo);
    assert_eq!(watch::question(&asked).as_deref(), Some("The device is gone. Is this still to do?"));
    bench.session.update(cx, |s, cx| s.undo(cx));
    pass(cx, 3);
    assert_eq!(watch::question(&bench.task(cx)), None);
    // Gone again, and it stays on the list because the person says so.
    bench.session.update(cx, |s, cx| s.redo(cx));
    pass(cx, 3);
    bench.session.update(cx, |s, cx| s.select(Default::default(), false, cx));
    settle(cx);
    button(cx, &format!("task-keep-{}", task.id));
    pass(cx, 3);
    let kept = bench.task(cx);
    assert_eq!((kept.state, watch::question(&kept)), (TaskState::ToDo, None));
}

#[gpui_kit::test]
fn undo_in_the_message_takes_the_task_away(cx: &mut TestAppContext) {
    let (bench, cx) = open(office(), cx);
    bench.checks(cx);
    button(cx, "task-0");
    assert_eq!(bench.tasks(cx).len(), 1);
    pass(cx, 1);
    button(cx, "task-undo");
    assert_eq!(bench.tasks(cx).len(), 0);
    pass(cx, 1);
    button(cx, "task-0");
    assert_eq!(bench.tasks(cx).len(), 1);
}

#[gpui_kit::test]
fn a_suggestion_in_the_racks_is_followed_too(cx: &mut TestAppContext) {
    let mut design = office();
    let rack = Rack { max_watts: Some(100.), ..Rack::new("Core", 24) };
    let at = rack.id.clone();
    design.racks.insert(rack);
    for (n, id) in design.devices.ids().cloned().collect::<Vec<_>>().into_iter().enumerate() {
        design.devices.update(id.as_str(), |d| {
            (d.rack_id, d.ru, d.watts) = (Some(at.clone()), Some(3 + n as i32), Some(600.));
        });
    }
    let (bench, cx) = open(design, cx);
    cx.update(|window, cx| bench.shell.update(cx, |shell, cx| shell.turn_to(Side::Racks, window, cx)));
    settle(cx);
    let tab = bounds(cx, "rack-inspector-tab-Suggestions").expect("the suggestions").center();
    cx.simulate_click(tab, Modifiers::default());
    pass(cx, 1);
    button(cx, "rack-task-0");
    let task = bench.task(cx);
    assert_eq!(task.title, "Bring Core under its power cap");
    bench.edit(cx, |d| {
        d.racks.update(at.as_str(), |r| r.max_watts = Some(3000.));
    });
    pass(cx, 4);
    assert!(bench.task(cx).is_done_by_design());
}

#[gpui_kit::test]
fn the_buttons_of_a_rule_do_not_squeeze_its_name(cx: &mut TestAppContext) {
    let mut design = office();
    let long = "switch that somebody described in a whole sentence and never made shorter";
    for (id, kind, role, target, least) in [
        ("short", RuleKind::Naming, "switch", "SWITCH-#", 0),
        ("count", RuleKind::Count, "firewall", "", 2),
        ("long", RuleKind::Count, long, "", 2),
    ] {
        design.custom_rules.insert(CustomRule { id: id.into(), ..make_rule(kind, role, target, least) });
    }
    let (bench, cx) = open(design, cx);
    let diagram = bench.shell.read_with(cx, |shell, _| shell.diagram()).unwrap();
    diagram.update(cx, |diagram, cx| diagram.open_tab(Tab::Rules, cx));
    let line = px(40.);
    for wide in [1920., 1440., 1280., 1100., 900.] {
        cx.simulate_resize(size(px(wide), px(900.)));
        settle(cx);
        settle(cx);
        let list = bounds(cx, "rule-list").unwrap();
        for id in ["short", "count", "long"] {
            let name = bounds(cx, &format!("rule-name-{id}")).unwrap();
            let controls = bounds(cx, &format!("rule-controls-{id}")).unwrap();
            let beside = name.right() <= controls.left();
            assert!(beside || name.bottom() <= controls.top(), "{wide}, {id}: one lies on the other");
            assert!(!beside || name.size.height < line, "{wide}, {id}: the name is squeezed");
            assert!(name.right().max(controls.right()) <= list.right(), "{wide}, {id}: cut off");
            if id != "long" && wide >= 1280. {
                assert!(name.size.height < line, "{wide}, {id}: more lines than it needs");
            }
        }
    }
}

#[gpui_kit::test]
fn typed_words_that_are_certainly_about_a_finding_can_be_watched(cx: &mut TestAppContext) {
    let (bench, cx) = open(office(), cx);
    let first = bench.session.read_with(cx, |s, _| s.document().devices.at(0).unwrap().id.clone());
    bench.session.update(cx, |s, cx| s.select([first].into(), false, cx));
    pass(cx, 1);
    cx.dispatch_action(editor::AddTask);
    settle(cx);
    cx.simulate_input("Give it another address");
    pass(cx, 1);
    button(cx, "task-watch");
    button(cx, "task-add");
    let task = bench.task(cx);
    assert!(task.title == "Give it another address" && task.watch.is_some());
    bench.give(cx, "SW-1", "192.0.2.7");
    pass(cx, 3);
    assert!(bench.task(cx).is_done_by_design());

    // Never without a press.
    cx.dispatch_action(editor::AddTask);
    settle(cx);
    cx.simulate_input("Connect it");
    pass(cx, 1);
    button(cx, "task-add");
    assert_eq!(bench.tasks(cx)[1].watch, None);
}

#[gpui_kit::test]
fn work_that_came_back_after_a_crash_ticks_nothing_until_it_is_meant(cx: &mut TestAppContext) {
    let (bench, cx) = open(office(), cx);
    bench.checks(cx);
    button(cx, "task-0");
    cx.simulate_keystrokes("secondary-s");
    pass(cx, 1);
    // Left before anything could be looked at, with work that was not saved.
    bench.give(cx, "SW-2", "192.0.2.2");
    let Bench { shell, store, project, session, _folder } = bench;
    drop(session);
    cx.dispatch_action(keys::GoHome);
    pass(cx, 1);
    let state = |cx: &mut VisualTestContext| {
        settle(cx);
        store.read_with(cx, |store, _| store.now(|l| l.tasks(&project))).unwrap().remove(0).state
    };
    assert_eq!(state(cx), TaskState::ToDo);
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_project(project.clone(), shell::Then::Show, window, cx))
    });
    pass(cx, 5);
    let open = shell.read_with(cx, |shell, _| shell.project().cloned()).expect("it is open");
    assert!(open.read_with(cx, |p, _| p.recovered));
    assert_eq!(state(cx), TaskState::ToDo, "nobody has said yet that this is what they want");
    cx.simulate_keystrokes("secondary-s");
    pass(cx, 1);
    assert_eq!(state(cx), TaskState::Done);
}

/// While something is held, nobody has left the design alone, however still it is.
#[gpui_kit::test]
fn a_held_button_and_an_open_menu_are_not_left_alone(cx: &mut TestAppContext) {
    let (bench, cx) = open(office(), cx);
    bench.checks(cx);
    button(cx, "task-0");
    let at = bounds(cx, "tour-stage").expect("the drawing").center();
    bench.give(cx, "SW-2", "192.0.2.2");
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    pass(cx, 12);
    assert_eq!(bench.task(cx).state, TaskState::ToDo, "the button is still down");
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    pass(cx, 1);
    assert_eq!(bench.task(cx).state, TaskState::ToDo, "the two seconds begin now");
    pass(cx, 4);
    assert_eq!(bench.task(cx).state, TaskState::Done);

    bench.session.update(cx, |s, cx| s.undo(cx));
    let row = bounds(cx, "finding-1").expect("a finding").center();
    cx.simulate_mouse_down(row, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(row, MouseButton::Right, Modifiers::default());
    pass(cx, 12);
    assert_eq!(bench.task(cx).state, TaskState::Done, "a menu is open");
    cx.simulate_keystrokes("escape");
    pass(cx, 5);
    assert_eq!(bench.task(cx).state, TaskState::ToDo);
}

#[gpui_kit::test]
fn several_made_in_a_moment_are_one_word_with_one_undo_and_it_hides_no_list(cx: &mut TestAppContext) {
    let (bench, cx) = open(office(), cx);
    bench.checks(cx);
    for row in ["task-0", "task-1", "task-2"] {
        button(cx, row);
    }
    assert_eq!(bench.tasks(cx).len(), 3);
    let note = bounds(cx, "task-note").expect("one word");
    let (first, stage) = (bounds(cx, "finding-0").unwrap(), bounds(cx, "tour-stage").unwrap());
    assert!(note.bottom() < first.top() && note.right() <= stage.right() && note.left() > stage.center().x);
    button(cx, "task-undo");
    assert_eq!(bench.tasks(cx).len(), 0);
    assert!(bounds(cx, "task-note").is_none());
    // After a while it is another word, and it goes by itself.
    button(cx, "task-0");
    pass(cx, 3);
    button(cx, "task-1");
    button(cx, "task-undo");
    assert_eq!(bench.tasks(cx).len(), 1);
    pass(cx, 9);
    assert!(bounds(cx, "task-note").is_none());
}

/// How long things take with ten thousand tasks and two thousand devices. For a person to
/// read: `cargo test --release -p nexmap-app --test tasks -- --ignored --nocapture`.
#[gpui_kit::test]
#[ignore = "a measurement"]
fn how_long_it_takes_with_ten_thousand_tasks(cx: &mut TestAppContext) {
    use std::time::Instant;
    let mut design = Document::new("Large");
    let layer = design.layers.at(0).unwrap().id.clone();
    for n in 0..2000 {
        let mut device = Device::new(
            DeviceType::Switch,
            f64::from(n % 50) * 120.,
            f64::from(n / 50) * 120.,
            layer.clone(),
        );
        (device.name, device.management_ip) =
            (format!("SW-{n}"), Some(format!("10.0.{}.{}", n / 250, n / 2 % 125)));
        design.devices.insert(device);
    }
    let (bench, cx) = open(design, cx);
    bench.checks(cx);
    let first = bench.session.read_with(cx, |s, _| s.document().devices.at(0).unwrap().id.clone());
    let mut n = 0;
    let mut measure = |what: &str, cx: &mut VisualTestContext| {
        pass(cx, 4);
        let typed = Instant::now();
        for _ in 0..50 {
            n += 1;
            bench.session.update(cx, |s, cx| {
                s.type_in("name", "Name", cx, |d| {
                    d.devices.update(first.as_str(), |d| d.name = format!("SW-A{n}"));
                })
            });
        }
        let typed = typed.elapsed() / 50;
        settle(cx);
        let drawn = Instant::now();
        for _ in 0..50 {
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
        }
        eprintln!("{what}: a letter {typed:.1?}, a frame {:.1?}", drawn.elapsed() / 50);
    };
    measure("no tasks", cx);
    let session = bench.session.clone();
    let issues = session.read_with(cx, |s, _| nexmap_engine::validate(s.document()));
    let wishes: Vec<_> = session.read_with(cx, |s, _| {
        (0..10_000).map(|n| watch::Wish::of(s.document(), &issues[n % issues.len()])).collect()
    });
    let project = bench.project.clone();
    // Straight into the table: adding each by itself takes minutes, and nobody does that.
    let place = bench._folder.path().join("data").join("catalogue.sqlite");
    let one = nexmap_library::NewTask {
        title: wishes[0].title.clone(),
        watch: Some(wishes[0].watch()),
        ..Default::default()
    };
    let notes = bench.store.read_with(cx, |s, _| s.now(|l| l.add_task(&project, &one))).map(|_| ());
    notes.unwrap();
    let mut db = rusqlite::Connection::open(place).unwrap();
    let tx = db.transaction().unwrap();
    for (n, wish) in wishes.iter().enumerate().skip(1) {
        let watch = wish.watch();
        tx.execute(
            "INSERT INTO tasks SELECT ?1, project_id, ?2, ?3, ?4, state, priority, due, position + ?5, created_at, done_at
             FROM tasks WHERE rowid = 1",
            rusqlite::params![
                format!("t{n}"),
                wish.title,
                watch.stored(),
                wish.object.as_ref().map(Id::as_str),
                n as i64
            ],
        )
        .unwrap();
    }
    tx.commit().unwrap();
    drop(bench.store.update(cx, |s, cx| s.write(cx, |_| Ok(()))));
    assert_eq!(bench.tasks(cx).len(), 10_000);
    measure("ten thousand tasks", cx);
    let read = Instant::now();
    bench.store.read_with(cx, |s, _| s.now(|l| l.tasks(&bench.project))).unwrap();
    eprintln!("reading them all, aside: {:.1?}", read.elapsed());
    // Every address becomes its own, so half of the tasks are done at once.
    bench.edit(cx, |d| {
        for (n, id) in d.devices.ids().cloned().collect::<Vec<_>>().into_iter().enumerate() {
            d.devices
                .update(id.as_str(), |d| d.management_ip = Some(format!("10.1.{}.{}", n / 250, n % 250 + 1)));
        }
    });
    let turned = Instant::now();
    pass(cx, 3);
    let done = bench.tasks(cx).iter().filter(|t| t.is_done_by_design()).count();
    eprintln!(
        "{done} ticked at once, all of it with the checks and four seconds of frames: {:.1?}",
        turned.elapsed()
    );
}

#[gpui_kit::test]
fn a_task_of_what_helps_most_is_done_by_any_way_to_the_same_end(cx: &mut TestAppContext) {
    let (bench, cx) = open(nexmap_app::helps::sample(), cx);
    let diagram = bench.shell.read_with(cx, |shell, _| shell.diagram()).unwrap();
    cx.update(|window, cx| diagram.update(cx, |diagram, cx| diagram.ask_what_helps(window, cx)));
    pass(cx, 1);
    button(cx, "help-task-1");
    let task = bench.task(cx);
    assert_eq!(task.title, "Add a second link from ACC-2 to CORE-2");
    let watch = task.watch.as_ref().unwrap();
    assert_eq!(watch.says, "ACC-2 and 3 others lose the internet if CORE-1 fails.");
    // The same line leads to it now, and makes no second one.
    button(cx, "help-task-1");
    assert_eq!(bench.tasks(cx).len(), 1);
    // Not the link that was proposed: a switch of its own, with a cable to the firewall.
    let id = |document: &Document, name: &str| {
        document.devices.iter().find(|d| d.name == name).unwrap().id.clone()
    };
    bench.edit(cx, |document| {
        let layer = document.layers.at(0).unwrap().id.clone();
        let (firewall, access) = (id(document, "FW-1"), id(document, "ACC-2"));
        let core =
            Device { name: "CORE-3".into(), ..Device::new(DeviceType::Switch, 900., 420., layer.clone()) };
        document.links.insert(Link::new(firewall, core.id.clone(), layer.clone()));
        document.links.insert(Link::new(core.id.clone(), access, layer));
        document.devices.insert(core);
    });
    pass(cx, 4);
    assert_eq!(bench.task(cx).state, TaskState::Done);
    // Taken back, it is to do again.
    bench.session.update(cx, |s, cx| assert!(s.undo(cx)));
    pass(cx, 4);
    assert_eq!(bench.task(cx).state, TaskState::ToDo);
    // And nobody is told that it is done because CORE-1 is gone.
    bench.edit(cx, |document| {
        let core = id(document, "CORE-1");
        document.remove_devices(&[core].into());
    });
    pass(cx, 4);
    let task = bench.task(cx);
    assert_eq!((task.state, task.question().is_some()), (TaskState::ToDo, true));
}
