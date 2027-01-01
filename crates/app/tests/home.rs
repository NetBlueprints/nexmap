//! Drives the project library with real pointer and key events, over a real one on disk.

#![allow(clippy::unwrap_used)]

use std::{cell::RefCell, path::PathBuf, rc::Rc, time::Duration};

use gpui_kit::{
    AppContext as _, Bounds, ElementId, Entity, Focusable as _, Modifiers, MouseButton, Pixels, Point,
    TestAppContext, VisualTestContext, component::Root, point, px, size, test::TestWindowExt as _,
};
use nexmap_app::{
    home::{self, Home, HomeEvent, Layout, Page},
    store::Store,
};
use nexmap_library::{
    Error, Library, NewProject, NewTask, Places, Project, ProjectFilter, Status, TaskState, VersionReason,
};
use nexmap_model::{Device, DeviceType, Document, Id};

struct Bench {
    home: Entity<Home>,
    store: Entity<Store>,
    heard: Rc<RefCell<Vec<HomeEvent>>>,
    folder: tempfile::TempDir,
}

/// Opens the library screen over what `fill` puts in an empty library.
fn open(cx: &mut TestAppContext, fill: impl FnOnce(&mut Library)) -> (Bench, &mut VisualTestContext) {
    let folder = tempfile::tempdir().unwrap();
    let places = Places { data: folder.path().join("data"), library: folder.path().join("designs") };
    let (mut library, _) = Library::open(places.clone()).unwrap();
    // By name, so the order does not hang on what was made in which millisecond.
    library.set_setting("home", &serde_json::json!({ "sort": "name" })).unwrap();
    fill(&mut library);
    drop(library);
    let store = cx.update(|cx| {
        gpui_kit::init(cx);
        home::init(cx);
        cx.set_reduce_motion(true);
        Store::init(places, cx).unwrap()
    });
    let (home, heard, cx) = show(cx);
    (Bench { home, store, heard, folder }, cx)
}

#[allow(clippy::type_complexity)]
fn show(cx: &mut TestAppContext) -> (Entity<Home>, Rc<RefCell<Vec<HomeEvent>>>, &mut VisualTestContext) {
    let (slot, heard) = (Rc::new(RefCell::new(None)), Rc::new(RefCell::new(Vec::new())));
    let (inside, ears) = (slot.clone(), heard.clone());
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let home = cx.new(|cx| Home::new(window, cx));
        cx.subscribe(&home, move |_, _, event: &HomeEvent, _| ears.borrow_mut().push(event.clone())).detach();
        *inside.borrow_mut() = Some(home.clone());
        Root::new(home, window, cx)
    });
    cx.simulate_resize(size(px(1440.), px(900.)));
    let home = slot.borrow().clone().unwrap();
    cx.update(|window, cx| home.focus_handle(cx).focus(window, cx));
    settle(cx);
    (home, heard, cx)
}

fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn add(library: &mut Library, name: &str) -> Id {
    let opened = library.create_project(Document::new(name), &NewProject::default()).unwrap();
    opened.project.id().clone()
}

fn bounds(cx: &mut VisualTestContext, name: &str) -> Bounds<Pixels> {
    let known: &'static str = Box::leak(name.to_owned().into_boxed_str());
    cx.debug_bounds(known).unwrap_or_else(|| panic!("{name} is not on screen"))
}

fn on_screen(cx: &mut VisualTestContext, name: &str) -> bool {
    let known: &'static str = Box::leak(name.to_owned().into_boxed_str());
    cx.debug_bounds(known).is_some()
}

fn click(cx: &mut VisualTestContext, name: &str, modifiers: Modifiers) {
    let at = bounds(cx, name).center();
    cx.simulate_click(at, modifiers);
    settle(cx);
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

/// Presses one of gpui-kit's buttons, by its id.
fn button(cx: &mut VisualTestContext, id: impl Into<ElementId>) {
    let id = id.into();
    cx.update(|window, cx| window.click(id, cx));
    settle(cx);
}

fn drag(cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    for step in 1..=8 {
        let t = step as f32 / 8.;
        let at = point(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
        cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
        settle(cx);
    }
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    settle(cx);
}

impl Bench {
    fn show(&self, page: Page, cx: &mut VisualTestContext) {
        cx.update(|window, cx| self.home.update(cx, |home, cx| home.show(page, window, cx)));
        settle(cx);
    }

    fn lay_out(&self, layout: Layout, cx: &mut VisualTestContext) {
        cx.update(|window, cx| self.home.update(cx, |home, cx| home.set_layout(layout, window, cx)));
        settle(cx);
    }

    /// Asks the library itself, not the screen.
    fn ask<T: Send + 'static>(
        &self,
        cx: &mut VisualTestContext,
        work: impl FnOnce(&mut Library) -> Result<T, Error> + Send + 'static,
    ) -> T {
        let task = self.store.read_with(cx, |store, cx| store.read(cx, work));
        cx.run_until_parked();
        let out = Rc::new(RefCell::new(None));
        let slot = out.clone();
        cx.update(|_, cx| {
            cx.spawn(async move |_| *slot.borrow_mut() = Some(task.await)).detach();
        });
        cx.run_until_parked();
        out.borrow_mut().take().expect("an answer").unwrap()
    }

    fn project(&self, cx: &mut VisualTestContext, name: &str) -> Option<Project> {
        let name = name.to_owned();
        self.ask(cx, move |l| Ok(l.projects(&ProjectFilter::default())?.into_iter().find(|p| p.name == name)))
    }

    fn heard(&self) -> Vec<HomeEvent> {
        self.heard.borrow().clone()
    }

    fn design(&self, name: &str) -> PathBuf {
        self.folder.path().join("designs").join(format!("{name}.nexmap"))
    }
}

#[gpui_kit::test]
fn a_double_click_opens_a_project_and_one_click_only_chooses_it(cx: &mut TestAppContext) {
    let mut id = None;
    let (bench, cx) = open(cx, |l| id = Some(add(l, "Harbour")));
    bench.lay_out(Layout::Grid, cx);
    click(cx, "project-Harbour", Modifiers::default());
    assert_eq!(bench.heard(), []);
    assert!(on_screen(cx, "chosen"), "what can be done with it is offered");
    click(cx, "open-chosen", Modifiers::default());
    assert_eq!(bench.heard(), [HomeEvent::Open(id.clone().unwrap())], "right where it was clicked");
    let before = bench.heard().len();
    let at = bounds(cx, "project-Harbour").center();
    cx.simulate_event(gpui_kit::MouseDownEvent {
        position: at,
        button: MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    cx.simulate_event(gpui_kit::MouseUpEvent {
        position: at,
        button: MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    settle(cx);
    assert_eq!(bench.heard()[before..], [HomeEvent::Open(id.unwrap())]);
}

#[gpui_kit::test]
fn the_keyboard_alone_finds_opens_trashes_and_undoes(cx: &mut TestAppContext) {
    let mut ids = Vec::new();
    let (bench, cx) = open(cx, |l| ids = ["Alpha", "Beta", "Gamma"].map(|n| add(l, n)).to_vec());
    press(cx, "secondary-2 alt-2");
    press(cx, "down down enter");
    assert_eq!(bench.heard(), [HomeEvent::Open(ids[1].clone())]);
    press(cx, "delete");
    assert!(bench.project(cx, "Beta").is_none(), "it is in the trash");
    assert!(bench.design("Beta").exists(), "its file has not been touched");
    assert!(!on_screen(cx, "project-Beta"));
    press(cx, "secondary-z");
    assert!(bench.project(cx, "Beta").is_some());
    assert!(on_screen(cx, "project-Beta"));
}

#[gpui_kit::test]
fn several_projects_change_together_and_undo_together(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |l| {
        for name in ["Alpha", "Beta", "Gamma"] {
            add(l, name);
        }
    });
    bench.lay_out(Layout::Table, cx);
    click(cx, "project-Alpha", Modifiers::default());
    let secondary = cx.update(|_, cx| Modifiers::secondary_key(cx));
    click(cx, "project-Gamma", secondary);
    press(cx, "p");
    let pinned = |bench: &Bench, cx: &mut VisualTestContext| {
        ["Alpha", "Beta", "Gamma"].map(|n| bench.project(cx, n).unwrap().pinned)
    };
    assert_eq!(pinned(&bench, cx), [true, false, true]);
    button(cx, "toast-undo");
    assert_eq!(pinned(&bench, cx), [false; 3]);
    // A range, with Shift.
    click(cx, "project-Alpha", Modifiers::default());
    click(cx, "project-Gamma", Modifiers::shift());
    press(cx, "p");
    assert_eq!(pinned(&bench, cx), [true; 3]);
}

#[gpui_kit::test]
fn dropping_a_project_on_a_folder_files_it_there(cx: &mut TestAppContext) {
    let mut folder = None;
    let (bench, cx) = open(cx, |l| {
        add(l, "Harbour");
        folder = Some(l.create_folder("Sites", None).unwrap());
    });
    let folder = folder.unwrap();
    bench.lay_out(Layout::Grid, cx);
    let (from, to) =
        (bounds(cx, "project-Harbour").center(), bounds(cx, &format!("folder-{folder}")).center());
    drag(cx, from, to);
    assert_eq!(bench.project(cx, "Harbour").unwrap().folder, Some(folder));
    assert_eq!(bench.heard(), [], "a drag is not a click");
    press(cx, "secondary-z");
    assert_eq!(bench.project(cx, "Harbour").unwrap().folder, None);
}

#[gpui_kit::test]
fn dropping_a_card_in_another_column_changes_its_status(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |l| {
        add(l, "Harbour");
    });
    bench.lay_out(Layout::Board, cx);
    let (from, to) = (bounds(cx, "project-Harbour").center(), bounds(cx, "column-building").center());
    drag(cx, from, to);
    assert_eq!(bench.project(cx, "Harbour").unwrap().status, Status::Building);
}

#[gpui_kit::test]
fn searching_for_an_address_opens_the_device_that_has_it(cx: &mut TestAppContext) {
    let mut id = None;
    let (bench, cx) = open(cx, |l| {
        let mut document = Document::new("Harbour");
        let layer = document.layers.at(0).unwrap().id.clone();
        let device = Device::new(DeviceType::Switch, 0., 0., layer);
        document.devices.insert(Device {
            id: "core".into(),
            name: "Core".into(),
            management_ip: Some("192.0.2.44".into()),
            ..device
        });
        id = Some(l.create_project(document, &NewProject::default()).unwrap().project.id().clone());
    });
    press(cx, "secondary-k");
    assert!(on_screen(cx, "palette"));
    cx.simulate_input("192.0.2");
    cx.executor().advance_clock(Duration::from_millis(200));
    settle(cx);
    press(cx, "enter");
    assert_eq!(bench.heard(), [HomeEvent::OpenAt { project: id.unwrap(), object: "core".into() }]);
    assert!(!on_screen(cx, "palette"));
}

#[gpui_kit::test]
fn the_drawer_adds_ticks_and_reorders_tasks(cx: &mut TestAppContext) {
    let mut id = None;
    let (bench, cx) = open(cx, |l| id = Some(add(l, "Harbour")));
    let id = id.unwrap();
    bench.lay_out(Layout::Grid, cx);
    press(cx, "right space");
    assert!(on_screen(cx, "drawer"));
    click(cx, "tab-tasks", Modifiers::default());
    // The field is the first thing in the body.
    let tab = bounds(cx, "tab-about");
    cx.simulate_click(point(tab.left() + px(120.), tab.bottom() + px(40.)), Modifiers::default());
    for title in ["Order parts", "Label cables"] {
        cx.simulate_input(title);
        press(cx, "enter");
    }
    let tasks = |bench: &Bench, cx: &mut VisualTestContext| {
        let id = id.clone();
        bench.ask(cx, move |l| l.tasks(&id))
    };
    let names: Vec<String> = tasks(&bench, cx).into_iter().map(|t| t.title).collect();
    assert_eq!(names, ["Order parts", "Label cables"]);

    let first = tasks(&bench, cx)[0].id.clone();
    let from = bounds(cx, "task-Label cables");
    let to = bounds(cx, "task-Order parts");
    drag(cx, point(from.left() + px(200.), from.center().y), point(to.left() + px(200.), to.center().y));
    let names: Vec<String> = tasks(&bench, cx).into_iter().map(|t| t.title).collect();
    assert_eq!(names, ["Label cables", "Order parts"]);

    click(cx, &format!("tick-{first}"), Modifiers::default());
    let states: Vec<TaskState> = tasks(&bench, cx).into_iter().map(|t| t.state).collect();
    assert_eq!(states, [TaskState::ToDo, TaskState::Done]);

    // Escape leaves a name that is being changed as it was, and the panel open.
    let row = bounds(cx, "task-Order parts");
    cx.simulate_click(point(row.left() + px(120.), row.center().y), Modifiers::default());
    cx.run_until_parked();
    cx.simulate_input("Wrong");
    press(cx, "escape");
    assert!(on_screen(cx, "drawer") && on_screen(cx, "task-Order parts"));
    let names: Vec<String> = tasks(&bench, cx).into_iter().map(|t| t.title).collect();
    assert_eq!(names, ["Label cables", "Order parts"]);

    // Escape closes it and gives the keyboard back to the list.
    press(cx, "escape");
    assert!(!on_screen(cx, "drawer"));
    press(cx, "enter");
    assert_eq!(bench.heard(), [HomeEvent::Open(id.clone())]);
}

#[gpui_kit::test]
fn notes_are_kept_when_the_drawer_closes(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |l| {
        add(l, "Harbour");
    });
    cx.simulate_resize(size(px(1440.), px(1200.)));
    bench.lay_out(Layout::Grid, cx);
    press(cx, "right space");
    let drawer = bounds(cx, "drawer");
    // Status, client, logo, tags and then notes, under the picture.
    let notes = point(drawer.center().x, drawer.top() + px(800.));
    cx.simulate_click(notes, Modifiers::default());
    cx.simulate_input("Ring the porter first");
    press(cx, "escape");
    assert!(!on_screen(cx, "drawer"));
    assert_eq!(bench.project(cx, "Harbour").unwrap().notes.as_deref(), Some("Ring the porter first"));
}

#[gpui_kit::test]
fn deleting_for_good_asks_first(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |l| {
        let id = add(l, "Harbour");
        l.trash_project(&id).unwrap();
    });
    bench.show(Page::Trash, cx);
    button(cx, "empty-trash");
    assert!(bench.design("Harbour").exists(), "nothing goes before the answer");
    button(cx, "dialog-cancel");
    assert!(bench.design("Harbour").exists());
    button(cx, "empty-trash");
    button(cx, "dialog-submit");
    assert!(!bench.design("Harbour").exists());
    let left = bench.ask(cx, |l| l.projects(&ProjectFilter { trashed: true, ..Default::default() }));
    assert!(left.is_empty());
}

#[gpui_kit::test]
fn a_wrong_password_keeps_the_question_open(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |l| {
        let place = NewProject { password: Some("correct horse battery"), ..Default::default() };
        drop(l.create_project(Document::new("Vault"), &place).unwrap());
    });
    bench.lay_out(Layout::Grid, cx);
    press(cx, "right f2");
    press(cx, "secondary-a");
    cx.simulate_input("Vault two");
    press(cx, "tab");
    cx.simulate_input("wrong horse battery");
    press(cx, "enter");
    cx.update(|window, _| {
        let error = window.try_find("dialog-submit");
        assert!(error.is_some(), "the question is still there to answer again");
    });
    press(cx, "secondary-a");
    cx.simulate_input("correct horse battery");
    press(cx, "enter");
    cx.update(|window, _| assert!(window.try_find("dialog-submit").is_none()));
    // Its name stays its file's name while it is locked, so look at the history.
    let kinds = bench.ask(cx, |l| Ok(l.activity(None, 1)?[0].kind));
    assert_eq!(kinds, nexmap_library::ActivityKind::Renamed);
}

#[gpui_kit::test]
fn renaming_a_repaired_project_says_where_its_file_is_kept(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |l| {
        add(l, "Harbour");
        // A picture on another computer is taken out as the file opens.
        let path = l.library_folder().join("Harbour.nexmap");
        let text = std::fs::read_to_string(&path).unwrap();
        let picture = r#""objects": [{"id": "i", "kind": "image", "href": "https://example.net/a.png"}]"#;
        let damaged = text.replace(r#""objects": []"#, picture);
        assert_ne!(damaged, text);
        std::fs::write(&path, damaged).unwrap();
        l.rescan().unwrap();
    });
    bench.lay_out(Layout::Grid, cx);
    press(cx, "right f2");
    press(cx, "secondary-a");
    cx.simulate_input("Quay");
    press(cx, "enter");
    let said = |cx: &mut VisualTestContext| bench.home.read_with(cx, |home, _| home.said());
    assert!(
        said(cx).is_some_and(|s| s.contains("Harbour (before repair).nexmap-original")),
        "{:?}",
        said(cx)
    );
    cx.executor().advance_clock(Duration::from_secs(60));
    settle(cx);
    assert!(said(cx).is_some(), "it waits until it has been read");
}

#[gpui_kit::test]
fn a_project_whose_file_is_lost_can_be_pointed_at_it_again(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |l| {
        add(l, "Harbour");
        let elsewhere = l.library_folder().parent().unwrap().join("moved.nexmap");
        std::fs::rename(l.library_folder().join("Harbour.nexmap"), elsewhere).unwrap();
    });
    assert!(bench.project(cx, "Harbour").unwrap().missing, "the screen looks for files as it opens");
    bench.lay_out(Layout::Grid, cx);
    press(cx, "right enter");
    assert_eq!(bench.heard(), [], "there is nothing to open");
    let moved = bench.folder.path().join("moved.nexmap");
    cx.simulate_path_prompt_response(move |_| Some(vec![moved]));
    settle(cx);
    assert!(!bench.project(cx, "Harbour").unwrap().missing);
    press(cx, "enter");
    assert_eq!(bench.heard().len(), 1);
}

#[gpui_kit::test]
fn typing_in_the_filter_narrows_the_list_and_does_nothing_else(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |l| {
        add(l, "Pier and port");
        add(l, "Harbour");
    });
    bench.lay_out(Layout::Grid, cx);
    press(cx, "right");
    let search = bounds(cx, "nav-overview").right() + px(120.);
    cx.simulate_click(point(search, px(130.)), Modifiers::default());
    // Holds letters and a space that are shortcuts in the list.
    cx.simulate_input("pier p");
    settle(cx);
    assert!(on_screen(cx, "project-Pier and port"));
    assert!(!on_screen(cx, "project-Harbour"));
    assert!(!bench.project(cx, "Pier and port").unwrap().pinned);
    assert!(!on_screen(cx, "drawer"));
    press(cx, "backspace");
    assert!(bench.project(cx, "Pier and port").is_some(), "Backspace deletes a letter, not a project");
}

#[gpui_kit::test]
fn an_earlier_version_is_handed_over_to_be_restored(cx: &mut TestAppContext) {
    let mut kept = None;
    let (bench, cx) = open(cx, |l| {
        let opened = l.create_project(Document::new("Harbour"), &NewProject::default()).unwrap();
        let version =
            l.add_version(&opened.project, &opened.document, VersionReason::Named, Some("First")).unwrap();
        kept = Some((opened.project.id().clone(), version.unwrap()));
    });
    let (project, version) = kept.unwrap();
    bench.lay_out(Layout::Grid, cx);
    press(cx, "right space");
    click(cx, "tab-versions", Modifiers::default());
    let id = gpui_kit::SharedString::from(format!("bring-back-{version}"));
    cx.update(|window, cx| window.click(id, cx));
    settle(cx);
    assert_eq!(bench.heard(), [HomeEvent::Restore { project, version }]);
}

#[gpui_kit::test]
fn finishing_a_task_can_be_undone_from_the_task_list(cx: &mut TestAppContext) {
    let mut made = None;
    let (bench, cx) = open(cx, |l| {
        let id = add(l, "Harbour");
        let task = l.add_task(&id, &NewTask { title: "Order parts".into(), ..Default::default() }).unwrap();
        made = Some((id, task));
    });
    let (project, task) = made.unwrap();
    press(cx, "secondary-3");
    assert!(on_screen(cx, "task-Order parts"));
    click(cx, &format!("tick-{task}"), Modifiers::default());
    assert!(!on_screen(cx, "task-Order parts"), "what is done leaves the list");
    button(cx, "toast-undo");
    assert!(on_screen(cx, "task-Order parts"));
    let state = bench.ask(cx, move |l| Ok(l.tasks(&project)?[0].state));
    assert_eq!(state, TaskState::ToDo);
}

#[gpui_kit::test]
fn a_change_made_elsewhere_appears_here(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    bench.lay_out(Layout::Grid, cx);
    let made = bench.store.update(cx, |store, cx| {
        store.write(cx, |l| l.create_project(Document::new("Harbour"), &NewProject::default()).map(drop))
    });
    made.detach();
    settle(cx);
    assert!(on_screen(cx, "project-Harbour"));
}

#[gpui_kit::test]
fn a_thousand_projects_draw_only_what_is_in_view(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |l| {
        let folder = l.library_folder().to_owned();
        std::fs::create_dir_all(&folder).unwrap();
        for i in 0..1000 {
            let text = nexmap_model::to_json(&Document::new(format!("Site {i:04}"))).unwrap();
            std::fs::write(folder.join(format!("{i}.nexmap")), text).unwrap();
        }
        l.rescan().unwrap();
    });
    bench.lay_out(Layout::Table, cx);
    press(cx, "down");
    assert!(on_screen(cx, "project-Site 0000"));
    assert!(!on_screen(cx, "project-Site 0999"));
    press(cx, "end");
    assert!(on_screen(cx, "project-Site 0999"), "the keyboard brings the last one into view");
    assert!(!on_screen(cx, "project-Site 0000"));
}

#[gpui_kit::test]
fn without_a_library_the_screen_says_so_and_can_still_start_something(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        home::init(cx);
    });
    let (_, heard, cx) = show(cx);
    button(cx, "failed-open");
    press(cx, "secondary-n");
    assert_eq!(*heard.borrow(), [HomeEvent::OpenFile, HomeEvent::New]);
}

#[gpui_kit::test]
fn what_was_undone_can_be_done_again_until_something_else_changes(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |l| {
        for name in ["Alpha", "Beta"] {
            add(l, name);
        }
    });
    bench.lay_out(Layout::Table, cx);
    let pinned = |bench: &Bench, cx: &mut VisualTestContext| {
        ["Alpha", "Beta"].map(|n| bench.project(cx, n).unwrap().pinned)
    };
    click(cx, "project-Alpha", Modifiers::default());
    press(cx, "p");
    click(cx, "project-Beta", Modifiers::default());
    press(cx, "p");
    assert_eq!(pinned(&bench, cx), [true, true]);
    press(cx, "secondary-z");
    press(cx, "secondary-z");
    assert_eq!(pinned(&bench, cx), [false, false]);
    press(cx, "secondary-shift-z");
    assert_eq!(pinned(&bench, cx), [true, false]);
    button(cx, "toast-undo");
    button(cx, "toast-redo");
    assert_eq!(pinned(&bench, cx), [true, false]);
    press(cx, "secondary-y");
    assert_eq!(pinned(&bench, cx), [true, true]);

    // A new change goes its own way, and what was undone before it is gone.
    press(cx, "secondary-z");
    click(cx, "project-Alpha", Modifiers::default());
    press(cx, "p");
    assert_eq!(pinned(&bench, cx), [false, false]);
    press(cx, "secondary-shift-z");
    assert_eq!(pinned(&bench, cx), [false, false]);
}

/// Where a window draws its own frame, its size counts the shadow round it.
#[gpui_kit::test]
fn the_last_column_of_cards_is_whole_in_a_window_with_a_shadow(cx: &mut TestAppContext) {
    let names = ["Alpha", "Beta", "Delta", "Gamma", "Kappa", "Omega", "Sigma"];
    let (bench, cx) = open(cx, |l| names.iter().for_each(|name| drop(add(l, name))));
    bench.lay_out(Layout::Grid, cx);
    for inset in [0., 20.] {
        cx.update(|window, _| window.set_client_inset(px(inset)));
        for width in [1024., 1100., 1280., 1440., 1700.] {
            cx.simulate_resize(size(px(width), px(1600.)));
            settle(cx);
            let right = names.map(|name| bounds(cx, &format!("project-{name}")).right());
            let right = right.into_iter().fold(px(0.), |a, b| a.max(b));
            // The margin on the right is that on the left.
            assert!(right <= px(width - 2. * inset - 24.) + px(0.5), "{width} {inset} {right}");
        }
    }
}

/// A task that is due today, in a project of its own.
fn due_today(library: &mut Library, name: &str, title: &str) -> Id {
    let id = add(library, name);
    let today: jiff::civil::Date = jiff::ZonedDateTime::now().date();
    let due = time::Date::from_ordinal_date(today.year().into(), u16::try_from(today.day_of_year()).unwrap())
        .unwrap();
    library.add_task(&id, &NewTask { title: title.into(), due: Some(due), ..Default::default() }).unwrap();
    id
}

#[gpui_kit::test]
fn not_now_puts_a_line_away_for_today_and_undo_brings_it_back(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |library| {
        due_today(library, "Harbour office", "Order the firewall");
        due_today(library, "Quay house", "Walk the site");
    });
    let shown = |cx: &mut VisualTestContext| (0..5).filter(|i| on_screen(cx, &format!("next-{i}"))).count();
    assert_eq!(shown(cx), 2);
    let enter = |cx: &mut VisualTestContext| {
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui_kit::KeyUpEvent { keystroke: gpui_kit::Keystroke::parse("enter").unwrap() });
        settle(cx);
    };
    // By the keyboard alone, past the buttons at the top and the tick.
    press(cx, "tab tab tab tab");
    enter(cx);
    assert_eq!(shown(cx), 1);
    // The keyboard is on the same button of the line that has moved up.
    enter(cx);
    assert_eq!(shown(cx), 0);
    press(cx, "secondary-z");
    assert_eq!(shown(cx), 1);
    button(cx, "next-back");
    assert_eq!(shown(cx), 2);
    // Nothing of it is about the tasks themselves.
    let open = bench
        .ask(cx, |l| Ok(l.projects(&ProjectFilter::default())?.iter().map(|p| p.open_tasks).sum::<u32>()));
    assert_eq!(open, 2);
}

#[gpui_kit::test]
fn a_line_is_done_where_it_stands_or_goes_to_where_it_can_be(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |library| {
        due_today(library, "Harbour office", "Order the firewall");
    });
    click(cx, "next-tick-0", Modifiers::default());
    assert!(!on_screen(cx, "next-0"));
    let left = bench.ask(cx, |l| Ok(l.projects(&ProjectFilter::default())?[0].open_tasks));
    assert_eq!(left, 0);
    button(cx, "next-go-on");
    assert!(matches!(bench.heard.borrow().last(), Some(HomeEvent::Open(_))));
}
