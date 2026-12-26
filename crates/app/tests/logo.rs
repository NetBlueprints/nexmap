//! The logo of a project, from the file a person drops to what is exported. Pictures are
//! read by the app's own second process, as they are in life.

#![allow(clippy::unwrap_used)]

use std::{cell::RefCell, fs, path::PathBuf, rc::Rc};

use gpui_kit::{
    AppContext as _, ClipboardItem, Entity, ExternalPaths, FileDropEvent, TestAppContext, VisualTestContext,
    component::Root, px, size, test::TestWindowExt as _,
};
use nexmap_app::{
    home::ShowGrid,
    keys::EditLogo,
    logo::LogoView,
    shell::Shell,
    store::Store,
    transfer::{Kind, Start},
};
use nexmap_images::worker;
use nexmap_library::{Library, NewProject, Places};
use nexmap_model::{Document, LogoSide, Logos, load};
use nexmap_plan::templates;

const LIGHT: &[u8] = include_bytes!("../../images/tests/pictures/kestrel-light.svg");
const DARK: &[u8] = include_bytes!("../../images/tests/pictures/kestrel-dark.svg");
const PASSWORD: &str = "an invented password";

struct Bench {
    shell: Entity<Shell>,
    folder: tempfile::TempDir,
}

fn start(cx: &mut TestAppContext, fill: impl FnOnce(&mut Library)) -> (Bench, &mut VisualTestContext) {
    worker::use_program(env!("CARGO_BIN_EXE_nexmap").into());
    let folder = tempfile::tempdir().unwrap();
    for (name, bytes) in [("light.svg", LIGHT), ("dark.svg", DARK), ("moves.gif", b"GIF89a\x01\0\x01\0")] {
        fs::write(folder.path().join(name), bytes).unwrap();
    }
    let places = Places { data: folder.path().join("data"), library: folder.path().join("designs") };
    let (mut library, _) = Library::open(places.clone()).unwrap();
    library.set_setting("profile", &serde_json::json!({ "look": "dark", "name": "Sam" })).unwrap();
    // This version has run before, so nothing is new.
    library.set_setting("updates", &serde_json::json!({ "ran": env!("CARGO_PKG_VERSION") })).unwrap();
    fill(&mut library);
    drop(library);
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::editor::init(cx);
        nexmap_app::home::init(cx);
        nexmap_app::rack::init(cx);
        nexmap_app::transfer::init(cx);
        nexmap_app::shell::init(cx);
        cx.set_reduce_motion(true);
        Store::init(places, cx).unwrap();
    });
    let slot = Rc::new(RefCell::new(None));
    let inside = slot.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let shell = cx.new(|cx| Shell::start(window, cx));
        *inside.borrow_mut() = Some(shell.clone());
        Root::new(shell, window, cx)
    });
    cx.simulate_resize(size(px(1440.), px(1500.)));
    settle(cx);
    let shell = slot.borrow().clone().unwrap();
    (Bench { shell, folder }, cx)
}

fn office() -> Document {
    templates::build("small-office").unwrap()
}

fn open(cx: &mut TestAppContext) -> (Bench, &mut VisualTestContext) {
    let (bench, cx) = start(cx, |_| {});
    let shell = bench.shell.clone();
    cx.update(|window, cx| shell.update(cx, |shell, cx| shell.create(office(), window, cx)));
    settle(cx);
    (bench, cx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
    }
    cx.run_until_parked();
}

fn button(cx: &mut VisualTestContext, id: &'static str) {
    cx.update(|window, cx| window.click(id, cx));
    settle(cx);
}

impl Bench {
    fn file(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn drop_on(&self, cx: &mut VisualTestContext, place: &'static str, name: &str) {
        let at = cx.debug_bounds(place).unwrap_or_else(|| panic!("{place} is not on screen")).center();
        let paths = ExternalPaths([self.file(name)].into_iter().collect());
        cx.simulate_event(FileDropEvent::Entered { position: at, paths });
        cx.simulate_event(FileDropEvent::Submit { position: at });
        settle(cx);
    }

    fn view(&self, cx: &mut VisualTestContext) -> Option<Entity<LogoView>> {
        self.shell.read_with(cx, |shell, _| shell.logo_view())
    }

    fn said(&self, cx: &mut VisualTestContext, side: LogoSide) -> String {
        let view = self.view(cx).unwrap();
        view.read_with(cx, |view, _| view.said(side).map(|s| s.to_string())).unwrap_or_default()
    }

    fn design(&self, cx: &mut VisualTestContext) -> Document {
        let project = self.shell.read_with(cx, |shell, _| shell.project().cloned()).unwrap();
        project.read_with(cx, |project, cx| project.session.read(cx).document().clone())
    }

    fn undo(&self, cx: &mut VisualTestContext) {
        let project = self.shell.read_with(cx, |shell, _| shell.project().cloned()).unwrap();
        let session = project.read_with(cx, |project, _| project.session.clone());
        session.update(cx, |session, cx| session.undo(cx));
        settle(cx);
    }

    fn saved(&self, name: &str) -> Document {
        load(&fs::read(self.file("designs").join(name)).unwrap()).unwrap().document
    }
}

#[gpui_kit::test]
fn a_dropped_logo_is_in_the_design_and_each_step_undoes_by_itself(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx);
    cx.dispatch_action(EditLogo);
    settle(cx);
    bench.drop_on(cx, "logo-light", "light.svg");
    bench.drop_on(cx, "logo-dark", "dark.svg");
    let logos = bench.design(cx).logos();
    let (light, dark) = (logos.light.unwrap(), logos.dark.unwrap());
    assert!(light.id != dark.id && light.href.starts_with("data:image/"));
    // The name is taken over when the dialog closes, however it does.
    let field = bench.view(cx).unwrap();
    cx.update(|window, cx| field.update(cx, |view, cx| view.write_organisation("Kestrel Works", window, cx)));
    drop(field);
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(bench.view(cx).is_none());
    assert_eq!(bench.design(cx).logos().organisation, "Kestrel Works");
    assert!(cx.debug_bounds("title-logo").is_some(), "beside the name");
    bench.undo(cx);
    assert_eq!(bench.design(cx).logos().organisation, "");
    bench.undo(cx);
    assert!(bench.design(cx).logos().dark.is_none() && bench.design(cx).logos().light.is_some());
    bench.undo(cx);
    assert!(!bench.design(cx).has_logo());
}

#[gpui_kit::test]
fn what_cannot_be_used_says_why_and_changes_nothing(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx);
    cx.dispatch_action(EditLogo);
    settle(cx);
    bench.drop_on(cx, "logo-light", "moves.gif");
    assert!(bench.said(cx, LogoSide::Light).contains("GIF"));
    bench.drop_on(cx, "logo-dark", "gone.png");
    assert!(bench.said(cx, LogoSide::Dark).contains("not there"));
    cx.write_to_clipboard(ClipboardItem::new_string("no picture".into()));
    cx.simulate_keystrokes("secondary-v");
    settle(cx);
    assert!(bench.said(cx, LogoSide::Light).contains("clipboard"));
    // Nothing on it is said as well, as some systems hand over nothing for a file.
    cx.write_to_clipboard(ClipboardItem { entries: Vec::new() });
    bench.drop_on(cx, "logo-light", "moves.gif");
    cx.simulate_keystrokes("secondary-v");
    settle(cx);
    assert!(bench.said(cx, LogoSide::Light).contains("Drop the file here"));
    assert!(!bench.design(cx).has_logo());
    // A drawing copied as text is a picture.
    cx.write_to_clipboard(ClipboardItem::new_string(String::from_utf8(DARK.to_vec()).unwrap()));
    cx.simulate_keystrokes("secondary-v");
    settle(cx);
    assert!(bench.design(cx).logos().light.is_some());
    assert_eq!(bench.said(cx, LogoSide::Light), "");
    button(cx, "logo-light-remove");
    assert!(!bench.design(cx).has_logo());
}

#[gpui_kit::test]
fn what_is_pasted_goes_to_the_empty_place_and_then_where_the_keyboard_is(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx);
    cx.dispatch_action(EditLogo);
    settle(cx);
    let paste = |cx: &mut VisualTestContext, words: String| {
        cx.write_to_clipboard(ClipboardItem::new_string(words));
        cx.simulate_keystrokes("secondary-v");
        settle(cx);
        let logos = bench.design(cx).logos();
        [logos.light, logos.dark].map(|picture| picture.map(|p| p.id))
    };
    // The names of files, as a file manager may give them.
    let named = |name: &str| bench.file(name).display().to_string();
    let link = |name: &str| url::Url::from_file_path(bench.file(name)).unwrap().to_string();
    assert!(cx.debug_bounds("logo-target-0").is_some());
    let [light, none] = paste(cx, named("light.svg"));
    assert!(light.is_some() && none.is_none() && cx.debug_bounds("logo-target-1").is_some());
    let [same, dark] = paste(cx, link("dark.svg"));
    assert!(same == light && dark.is_some() && dark != light);
    // Both are there, so it is the one with the keyboard: first the light one, as nothing has it.
    assert_eq!(paste(cx, named("dark.svg")), [dark.clone(), dark.clone()]);
    cx.simulate_keystrokes("tab tab tab tab tab");
    settle(cx);
    assert_eq!(paste(cx, named("light.svg")), [dark, light]);
    // Words that are no file are no picture.
    paste(cx, format!("{}\nand more", named("light.svg")));
    assert!(bench.said(cx, LogoSide::Dark).contains("clipboard"));
}

#[gpui_kit::test]
fn undo_works_in_the_dialog_and_only_on_what_was_done_there(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx);
    let session = bench.shell.read_with(cx, |shell, _| shell.project().cloned()).unwrap();
    let session = session.read_with(cx, |project, _| project.session.clone());
    session.update(cx, |session, cx| session.edit("Rename", cx, |d| d.project.name = "Harbour".into()));
    cx.dispatch_action(EditLogo);
    settle(cx);
    bench.drop_on(cx, "logo-light", "light.svg");
    bench.drop_on(cx, "logo-dark", "dark.svg");
    let both = bench.design(cx).logos();
    let press = |cx: &mut VisualTestContext, keys: &str| {
        cx.simulate_keystrokes(keys);
        settle(cx);
        let shown = bench.view(cx).unwrap().read_with(cx, |view, _| view.logos().clone());
        assert_eq!(shown, bench.design(cx).logos(), "the dialog shows what is in the design");
        shown
    };
    let one = press(cx, "secondary-z");
    assert!(one.dark.is_none() && one.light == both.light);
    assert_eq!(press(cx, "secondary-shift-z"), both);
    press(cx, "secondary-z");
    button(cx, "logo-undo");
    assert!(!bench.design(cx).has_logo());
    // The name of the project was changed before, and is no business of this dialog.
    press(cx, "secondary-z");
    assert_eq!(bench.design(cx).project.name, "Harbour");
    button(cx, "logo-redo");
    assert_eq!(press(cx, "secondary-shift-z"), both);
    cx.simulate_keystrokes("escape");
    settle(cx);
    // Closed, the same steps are in the design's own history, once each.
    bench.undo(cx);
    bench.undo(cx);
    assert!(!bench.design(cx).has_logo() && bench.design(cx).project.name == "Harbour");
}

#[gpui_kit::test]
fn the_logo_of_new_projects_is_shown_and_stopped_from_any_project(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx);
    cx.dispatch_action(EditLogo);
    settle(cx);
    assert!(cx.debug_bounds("logo-usual-stop").is_none());
    bench.drop_on(cx, "logo-light", "light.svg");
    button(cx, "logo-usual");
    button(cx, "logo-light-remove");
    assert!(cx.debug_bounds("logo-usual-stop").is_some(), "though this project has none");
    cx.simulate_keystrokes("escape");
    settle(cx);
    cx.dispatch_action(EditLogo);
    settle(cx);
    button(cx, "logo-usual-stop");
    cx.simulate_keystrokes("escape");
    settle(cx);
    cx.dispatch_action(EditLogo);
    settle(cx);
    assert!(cx.debug_bounds("logo-usual-stop").is_none());
}

#[gpui_kit::test]
fn a_name_without_end_leaves_the_rest_of_the_inspector_in_its_place(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx);
    let session = bench.shell.read_with(cx, |shell, _| shell.project().cloned()).unwrap();
    let session = session.read_with(cx, |project, _| project.session.clone());
    let mut top = |name: String| {
        let logos = Logos { organisation: name, ..Logos::default() };
        session.update(cx, |session, cx| session.edit("Logo", cx, |d| d.set_logos(&logos)));
        settle(cx);
        cx.debug_bounds("edit-logo").unwrap().top()
    };
    let short = top("Kestrel".into());
    assert!(top("W".repeat(5000)) < short + px(40.));
}

#[gpui_kit::test]
fn the_dialog_keeps_its_height_whatever_it_says(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx);
    cx.dispatch_action(EditLogo);
    settle(cx);
    let high = cx.debug_bounds("logo").unwrap().size.height;
    let steps: [&dyn Fn(&mut VisualTestContext); 5] = [
        &|cx| bench.drop_on(cx, "logo-light", "moves.gif"),
        &|cx| bench.drop_on(cx, "logo-light", "light.svg"),
        &|cx| button(cx, "logo-usual"),
        &|cx| bench.drop_on(cx, "logo-dark", "gone.png"),
        &|cx| button(cx, "logo-light-remove"),
    ];
    for (i, step) in steps.into_iter().enumerate() {
        step(cx);
        assert_eq!(cx.debug_bounds("logo").unwrap().size.height, high, "step {i}");
    }
}

#[gpui_kit::test]
fn an_export_has_the_logo_until_it_is_switched_off_and_that_is_remembered(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx);
    cx.dispatch_action(EditLogo);
    settle(cx);
    bench.drop_on(cx, "logo-light", "light.svg");
    cx.simulate_keystrokes("escape");
    settle(cx);
    let transfer = bench.shell.read_with(cx, |shell, _| shell.transfer().clone());
    let viewer = |cx: &mut VisualTestContext| {
        let start = Start { kind: Some(Kind::Viewer), ..Start::default() };
        cx.update(|window, cx| transfer.update(cx, |t, cx| t.export(start, window, cx)));
        settle(cx);
    };
    let has_logo = |cx: &mut VisualTestContext| {
        settle(cx);
        let window = transfer.read_with(cx, |t, _| t.export_window().cloned()).unwrap();
        let file = window.read_with(cx, |w, _| w.file().cloned()).expect("a file");
        String::from_utf8_lossy(&file.bytes).contains("class=\"logo\"")
    };
    viewer(cx);
    assert!(has_logo(cx));
    button(cx, "logo");
    assert!(!has_logo(cx));
    cx.simulate_keystrokes("escape");
    settle(cx);
    viewer(cx);
    assert!(!has_logo(cx), "it is remembered");
    // The design still has it.
    assert!(bench.design(cx).has_logo());
}

/// A library of one project, with its details open.
fn library_of_one<'a>(
    cx: &'a mut TestAppContext,
    password: Option<&'static str>,
) -> (Bench, &'a mut VisualTestContext) {
    let (bench, cx) = start(cx, |library| {
        let mut design = office();
        design.project.name = "Harbour".into();
        library.create_project(design, &NewProject { password, ..Default::default() }).unwrap();
    });
    cx.dispatch_action(ShowGrid);
    settle(cx);
    cx.simulate_keystrokes("right space");
    settle(cx);
    assert!(cx.debug_bounds("drawer").is_some());
    (bench, cx)
}

#[gpui_kit::test]
fn a_project_in_the_library_gets_a_logo_without_being_opened(cx: &mut TestAppContext) {
    let (bench, cx) = library_of_one(cx, None);
    button(cx, "drawer-logo");
    bench.drop_on(cx, "logo-light", "light.svg");
    assert!(bench.saved("Harbour.nexmap").logos().light.is_some());
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(bench.view(cx).is_none());
    cx.simulate_keystrokes("escape");
    settle(cx);
    cx.simulate_keystrokes("secondary-z");
    settle(cx);
    assert!(!bench.saved("Harbour.nexmap").has_logo());
}

#[gpui_kit::test]
fn undo_is_within_reach_when_a_logo_is_changed_in_the_library(cx: &mut TestAppContext) {
    let (bench, cx) = library_of_one(cx, None);
    let saved = || bench.saved("Harbour.nexmap").logos();
    let said = |cx: &mut VisualTestContext| {
        bench.shell.read_with(cx, |shell, cx| shell.home().and_then(|home| home.read(cx).said()))
    };
    button(cx, "drawer-logo");
    bench.drop_on(cx, "logo-light", "light.svg");
    bench.drop_on(cx, "logo-dark", "dark.svg");
    assert!(saved().dark.is_some());
    // Nothing is said behind the dialog, where its Undo could not be reached.
    assert_eq!(said(cx), None);
    cx.simulate_keystrokes("secondary-z");
    settle(cx);
    assert!(saved().light.is_some() && saved().dark.is_none());
    cx.simulate_keystrokes("secondary-shift-z");
    settle(cx);
    assert!(saved().dark.is_some());
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(said(cx).is_some_and(|said| said.starts_with("Logo for dark")), "it is said now");
    button(cx, "toast-undo");
    assert!(saved().light.is_some() && saved().dark.is_none());
    // The keys do the same while the details are open.
    cx.simulate_keystrokes("secondary-z");
    settle(cx);
    assert!(saved().is_empty());
}

#[gpui_kit::test]
fn a_project_with_a_password_keeps_its_logo_until_it_is_opened(cx: &mut TestAppContext) {
    let (bench, cx) = library_of_one(cx, Some(PASSWORD));
    assert!(bench.view(cx).is_none() && cx.debug_bounds("logo").is_none());
    // Its details say that it is locked, and offer nothing to change.
    assert!(cx.debug_bounds("drawer-logo").is_none());
}
