//! What stops the most, which is worked out aside while the design may change: what is told is always
//! of the design as it is.

#![allow(clippy::unwrap_used)]

use std::{cell::RefCell, rc::Rc, time::Duration};

use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext, component::Root, px, size};
use nexmap_app::{
    editor::{self, Session},
    home, rack,
    running::plan::Plan,
    shell::{self, Shell, Side, Then},
    store::Store,
    transfer,
};
use nexmap_library::{Library, NewProject, Places};
use nexmap_model::{Device, DeviceType, Document, Link, Need, Service, Target};
use nexmap_running::{
    plan::{Design, Key, Weights},
    sizes,
};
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

impl Bench {
    fn session(&self, cx: &mut VisualTestContext) -> Entity<Session> {
        let project = self.shell.read_with(cx, |shell, _| shell.project().cloned()).unwrap();
        project.read_with(cx, |project, _| project.session.clone())
    }

    fn document(&self, cx: &mut VisualTestContext) -> Document {
        self.session(cx).read_with(cx, |session, _| session.document().clone())
    }

    fn plan(&self, cx: &mut VisualTestContext) -> Entity<Plan> {
        let running = self.shell.read_with(cx, |shell, _| shell.running()).unwrap();
        running.read_with(cx, |running, _| running.plan().clone())
    }

    fn edit(&self, cx: &mut VisualTestContext, change: impl FnOnce(&mut Document) + 'static) {
        self.session(cx).update(cx, |session, cx| session.edit("Change", cx, change));
    }

    /// What is asked about now.
    fn asked(&self, cx: &mut VisualTestContext) -> Option<Key> {
        self.plan(cx).read_with(cx, |plan, _| plan.asked().and_then(|ask| ask.broken.first().cloned()))
    }

    /// What carries the most, worked out here for the design as it is.
    fn first(&self, cx: &mut VisualTestContext) -> Option<Key> {
        let design = Design::new(&self.document(cx));
        let weights = Weights::new(&design, &std::sync::Arc::default()).unwrap();
        weights.all.first().map(|own| design.things[own.thing].key.clone())
    }

    /// Nothing asked and nothing chosen.
    fn calm(&self, cx: &mut VisualTestContext) {
        for _ in 0..3 {
            cx.simulate_keystrokes("escape");
        }
        settle(cx);
        assert_eq!(self.asked(cx), None);
        assert!(self.plan(cx).read_with(cx, |plan, _| plan.picked().is_empty()));
    }
}

fn wait(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_secs(2));
    settle(cx);
}

/// Services that all need the one of them, without a machine: what carries the most is that one, and
/// not the mains.
fn around(centre: usize, count: usize) -> Document {
    let mut d = Document::new("Around one");
    let own: Vec<Service> = (0..count).map(|i| Service::new(format!("s{i}"))).collect();
    let id = own[centre].id.clone();
    for (i, mut service) in own.into_iter().enumerate() {
        if i != centre {
            service.needs = vec![Need::new(vec![Target::service(id.clone())])];
        }
        d.services.insert(service);
    }
    d
}

/// Changed after each single step of the work, the answer is that of the new design.
#[gpui_kit::test(iterations = 4)]
fn a_change_while_it_is_worked_out_leaves_no_old_list(cx: &mut TestAppContext) {
    let mut d = around(3, 6);
    // They stay where the services go, so that every place in an old list is one of something.
    let layer = d.layers.at(0).unwrap().id.clone();
    for _ in 0..12 {
        d.devices.insert(Device::new(DeviceType::Nas, 0., 0., layer.clone()));
    }
    let (bench, cx) = open(cx, d);
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    wait(cx);
    let fill = |from: Document| {
        move |d: &mut Document| (d.services, d.people) = (from.services.clone(), from.people.clone())
    };
    let (mut in_between, mut after) = (0, 0);
    for is_empty in [false, true] {
        for steps in 0..14 {
            bench.edit(cx, fill(Document::new("")));
            wait(cx);
            bench.edit(cx, fill(around(3, 6)));
            cx.simulate_keystrokes("w");
            assert_eq!(bench.asked(cx), None, "it is not known yet");
            let before = bench.first(cx);
            // The change comes so many steps after the work begins, in between if it can.
            let change = fill(if is_empty { Document::new("") } else { around(1, 9) });
            let (session, plan, work) = (bench.session(cx), bench.plan(cx), cx.executor());
            let was_told = Rc::new(RefCell::new(None));
            let told = was_told.clone();
            cx.update(|_, cx| {
                cx.spawn(async move |cx| {
                    work.timer(Duration::from_millis(180)).await;
                    for _ in 0..steps {
                        work.simulate_random_delay().await;
                    }
                    cx.update(|cx| {
                        *told.borrow_mut() = Some(plan.read(cx).asked().is_some());
                        session.update(cx, |session, cx| session.edit("Change", cx, change));
                    });
                })
                .detach();
            });
            cx.executor().advance_clock(Duration::from_millis(181));
            settle(cx);
            let was_told = was_told.take().expect("the change is made");
            (in_between, after) = (in_between + usize::from(!was_told), after + usize::from(was_told));
            let now = bench.first(cx);
            assert_ne!(now, before);
            // The new list is not there yet, and the old one may just have been ready.
            let asked = bench.asked(cx);
            let is_none = asked.is_none() || is_empty && asked == now;
            assert!(was_told || is_none, "{steps} steps: {asked:?} from an old list");
            wait(cx);
            bench.calm(cx);
            cx.simulate_keystrokes("w");
            settle(cx);
            let asked = bench.asked(cx);
            let is_silent = is_empty && asked.is_none();
            assert!(asked == now || is_silent, "{steps} steps: {asked:?}, right is {now:?}");
            bench.calm(cx);
        }
    }
    println!("{in_between} changes before the answer, {after} after it");
    assert!(in_between > 0);
}

/// Without a service, what cuts the most devices off is still an answer.
#[gpui_kit::test]
#[ignore = "nothing is worked out where there is no service and nobody, and W says that nothing hangs on anything (weigh in plan/view.rs)"]
fn devices_alone_are_asked_about_too(cx: &mut TestAppContext) {
    let mut d = Document::new("Devices");
    let layer = d.layers.at(0).unwrap().id.clone();
    let kinds = [DeviceType::Isp, DeviceType::Switch, DeviceType::Nas, DeviceType::Server];
    let own: Vec<Device> = kinds.map(|kind| Device::new(kind, 0., 0., layer.clone())).to_vec();
    for i in [0, 2, 3] {
        d.links.insert(Link::new(own[1].id.clone(), own[i].id.clone(), layer.clone()));
    }
    own.into_iter().for_each(|device| _ = d.devices.insert(device));
    let (bench, cx) = open(cx, d);
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    wait(cx);
    cx.simulate_keystrokes("w");
    wait(cx);
    assert!(bench.first(cx).is_some());
    assert_eq!(bench.asked(cx), bench.first(cx));
}

/// Whoever goes on to something else is not shown it any more.
#[gpui_kit::test]
#[ignore = "the answer comes up all the same (waits in plan/view.rs)"]
fn escape_takes_the_question_back(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, sizes::lab());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    cx.simulate_keystrokes("w");
    assert_eq!(bench.asked(cx), None);
    cx.simulate_keystrokes("escape");
    wait(cx);
    assert_eq!(bench.asked(cx), None);
}
