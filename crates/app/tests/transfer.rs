//! Drives the export and import windows with real pointer and key events, over a
//! real library on disk. Every file is written to a temporary folder.

#![allow(clippy::unwrap_used)]

use std::{
    fs,
    path::{Path, PathBuf},
};

use gpui_kit::{
    AppContext as _, ClipboardItem, Entity, ExternalPaths, FileDropEvent, Image, ImageFormat, Modifiers,
    Pixels, Point, TestAppContext, VisualTestContext, component::Root, point, px, size,
    test::TestWindowExt as _,
};
use nexmap_app::{
    project::{Project, SaveState},
    shell::{Shell, Side},
    store::Store,
    transfer::{
        Drawn, ExportWindow, ImportWindow, Input, Kind, Picture, RackPicture, Reach, StockPick, Transfer,
        View,
    },
};
use nexmap_import::{Field, Group, TableKind, Target};
use nexmap_library::{Library, Mode, Places};
use nexmap_model::Document;
use nexmap_plan::templates;

const CSV: &str = include_str!("../src/transfer/samples/devices.csv");
const OUTPUT: &str = include_str!("../src/transfer/samples/switches.txt");
const DRAWING: &[u8] = include_bytes!("../src/transfer/samples/office.vsdx");
const PASSWORD: &str = "an invented password";

struct Bench {
    shell: Entity<Shell>,
    folder: tempfile::TempDir,
}

/// Opens a window on `design` as a project of its own.
fn open(cx: &mut TestAppContext, design: Document) -> (Bench, &mut VisualTestContext) {
    open_with(cx, design, serde_json::json!({}))
}

/// The same with what an earlier version remembered of its exports.
fn open_with(
    cx: &mut TestAppContext,
    design: Document,
    exports: serde_json::Value,
) -> (Bench, &mut VisualTestContext) {
    let folder = tempfile::tempdir().unwrap();
    let places = Places { data: folder.path().join("data"), library: folder.path().join("designs") };
    let (mut library, _) = Library::open(places.clone()).unwrap();
    library.set_setting("profile", &serde_json::json!({ "look": "dark", "name": "Sam" })).unwrap();
    // Never the person's own folders.
    let out = folder.path().join("out");
    fs::create_dir(&out).unwrap();
    library.set_setting("export-folder", &out.to_str().unwrap().into()).unwrap();
    library.set_setting("export", &exports).unwrap();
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
    let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
    let inside = slot.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let shell = cx.new(|cx| Shell::start(window, cx));
        *inside.borrow_mut() = Some(shell.clone());
        Root::new(shell, window, cx)
    });
    cx.simulate_resize(size(px(1440.), px(900.)));
    settle(cx);
    let shell = slot.borrow().clone().unwrap();
    cx.update(|window, cx| shell.update(cx, |shell, cx| shell.create(design, window, cx)));
    settle(cx);
    (Bench { shell, folder }, cx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
    }
    cx.run_until_parked();
}

fn office() -> Document {
    templates::build("small-office").unwrap()
}

/// An office with a rack in it.
fn racked() -> Document {
    let mut design = office();
    nexmap_rack::templates::template("office-idf-12u").unwrap().add_to(&mut design).unwrap();
    design
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

fn button(cx: &mut VisualTestContext, id: &'static str) {
    cx.update(|window, cx| window.click(id, cx));
    settle(cx);
}

fn centre(cx: &mut VisualTestContext, name: &'static str) -> Point<Pixels> {
    cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not on screen")).center()
}

fn click(cx: &mut VisualTestContext, name: &'static str) {
    let at = centre(cx, name);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

fn copy(cx: &mut VisualTestContext, text: &str) {
    cx.write_to_clipboard(ClipboardItem::new_string(text.into()));
}

impl Bench {
    fn out(&self, name: &str) -> PathBuf {
        self.folder.path().join("out").join(name)
    }

    fn transfer(&self, cx: &mut VisualTestContext) -> Entity<Transfer> {
        self.shell.read_with(cx, |shell, _| shell.transfer().clone())
    }

    fn project(&self, cx: &mut VisualTestContext) -> Entity<Project> {
        self.shell.read_with(cx, |shell, _| shell.project().cloned()).expect("an open project")
    }

    fn design(&self, cx: &mut VisualTestContext) -> Document {
        let project = self.project(cx);
        project.read_with(cx, |project, cx| project.session.read(cx).document().clone())
    }

    fn edit(&self, cx: &mut VisualTestContext, change: impl FnOnce(&mut Document)) {
        let session = self.project(cx).read_with(cx, |project, _| project.session.clone());
        session.update(cx, |session, cx| session.edit("Change", cx, change));
        settle(cx);
    }

    fn undo(&self, cx: &mut VisualTestContext) {
        let session = self.project(cx).read_with(cx, |project, _| project.session.clone());
        session.update(cx, |session, cx| session.undo(cx));
        settle(cx);
    }

    fn exporting(&self, cx: &mut VisualTestContext) -> Entity<ExportWindow> {
        let transfer = self.transfer(cx);
        transfer.read_with(cx, |t, _| t.export_window().cloned()).expect("the export window")
    }

    fn importing(&self, cx: &mut VisualTestContext) -> Entity<ImportWindow> {
        let transfer = self.transfer(cx);
        transfer.read_with(cx, |t, _| t.import_window().cloned()).expect("the import window")
    }

    /// Opens the import window on something.
    fn import(&self, cx: &mut VisualTestContext, input: Input) -> Entity<ImportWindow> {
        let transfer = self.transfer(cx);
        cx.update(|window, cx| transfer.update(cx, |t, cx| t.import(Some(input), window, cx)));
        settle(cx);
        self.importing(cx)
    }

    fn is_open(&self, cx: &mut VisualTestContext) -> bool {
        self.transfer(cx).read_with(cx, |t, _| t.is_open())
    }

    fn news(&self, cx: &mut VisualTestContext) -> String {
        self.transfer(cx).read_with(cx, |t, _| t.news().join("\n"))
    }

    fn choose(&self, cx: &mut VisualTestContext, kind: Kind) -> Entity<ExportWindow> {
        let view = self.exporting(cx);
        view.update(cx, |view, cx| view.choose(kind, cx));
        settle(cx);
        view
    }

    /// Answers the save dialog with a name in the folder for files.
    fn answer(&self, cx: &mut VisualTestContext, name: &str) {
        assert!(cx.did_prompt_for_new_path(), "the system was asked where to");
        let path = self.out(name);
        cx.simulate_new_path_selection(|_| Some(path));
        settle(cx);
    }
}

fn devices(design: &Document) -> usize {
    design.devices.len()
}

#[gpui_kit::test]
fn a_picture_is_previewed_saved_whole_and_said(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    // With the pointer: the layer that waits for dropped files must let it through.
    button(cx, "export");
    let view = bench.exporting(cx);
    view.read_with(cx, |view, _| {
        assert_eq!(view.choices().kind, Kind::Diagram);
        assert!(matches!(view.view(), Some(View::Picture { .. })));
        assert!(view.file().is_some_and(|f| f.bytes.starts_with(b"\x89PNG")));
    });
    button(cx, "export-save");
    bench.answer(cx, "Plan.png");
    assert!(fs::read(bench.out("Plan.png")).unwrap().starts_with(b"\x89PNG"));
    assert!(!bench.is_open(cx), "the window closes once the file is there");
    assert!(bench.news(cx).starts_with("Saved") && bench.news(cx).contains("Plan.png"));
    assert_eq!(fs::read_dir(bench.out("")).unwrap().count(), 1, "nothing half-written is left");
}

#[gpui_kit::test]
fn configs_and_labels_open_on_what_is_selected(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    let session = bench.project(cx).read_with(cx, |project, _| project.session.clone());
    let id = |kind| office().devices.iter().position(|d| d.device_type == kind).unwrap();
    let pick = |at: usize, cx: &mut VisualTestContext| {
        session.update(cx, |s, cx| {
            let id = s.document().devices.at(at).unwrap().id.clone();
            s.select([id].into(), false, cx);
        });
        settle(cx);
    };
    pick(id(nexmap_model::DeviceType::Printer), cx);
    cx.update(|window, cx| window.dispatch_action(Box::new(nexmap_app::editor::ShowConfig), cx));
    settle(cx);
    assert!(!bench.is_open(cx), "a printer has no config, and is not swapped for something that has");
    pick(id(nexmap_model::DeviceType::Switch), cx);
    cx.update(|window, cx| window.dispatch_action(Box::new(nexmap_app::editor::ShowConfig), cx));
    settle(cx);
    assert_eq!(bench.exporting(cx).read_with(cx, |v, _| v.choices().kind), Kind::Configs);
    press(cx, "escape");
    cx.update(|window, cx| window.dispatch_action(Box::new(nexmap_app::editor::MakeLabels), cx));
    settle(cx);
    let choices =
        bench.exporting(cx).read_with(cx, |v, _| format!("{:?}", (v.choices().kind, &v.choices().reach)));
    assert_eq!(choices, "(Labels, Selection)");
}

#[gpui_kit::test]
fn the_keyboard_alone_picks_a_kind_and_saves_it(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    press(cx, "secondary-e");
    press(cx, "end");
    assert_eq!(bench.exporting(cx).read_with(cx, |v, _| v.choices().kind), Kind::SafeCopy);
    press(cx, "home down down down down down down down");
    assert_eq!(bench.exporting(cx).read_with(cx, |v, _| v.choices().kind), Kind::Inventory);
    press(cx, "secondary-enter");
    bench.answer(cx, "Gear.csv");
    let text = fs::read_to_string(bench.out("Gear.csv")).unwrap();
    assert!(text.contains("SW-1") && text.lines().count() > devices(&office()));
}

#[gpui_kit::test]
fn escape_closes_and_gives_the_keyboard_back_to_the_canvas(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    let before = devices(&bench.design(cx));
    press(cx, "secondary-e");
    // The canvas must not hear this through the window.
    press(cx, "secondary-a delete");
    press(cx, "escape");
    assert!(!bench.is_open(cx));
    assert_eq!(devices(&bench.design(cx)), before);
    press(cx, "secondary-a delete");
    assert_eq!(devices(&bench.design(cx)), 0);
}

#[gpui_kit::test]
fn escape_closes_the_import_window_whatever_it_shows(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    // Rows to tick, columns nobody has matched yet, and a table that holds nothing new.
    let unmatched = CSV.replace("Hostname", "Label on the box");
    for (table, rows) in [(CSV, true), (&unmatched, false), ("vlan_id,name\n", false)] {
        copy(cx, table);
        press(cx, "secondary-i");
        press(cx, "secondary-v");
        let view = bench.importing(cx);
        let shown = view.read_with(cx, |v, _| v.review().map(|r| !r.rows.is_empty()));
        assert_eq!(shown, Some(rows), "{table}");
        press(cx, "escape");
        assert!(!bench.is_open(cx), "{table}");
    }
}

#[gpui_kit::test]
fn an_export_from_the_racks_says_that_it_is_only_them(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, racked());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Racks, window, cx));
    settle(cx);
    press(cx, "secondary-e");
    assert_eq!(bench.exporting(cx).read_with(cx, |v, _| v.choices().kind), Kind::RackDrawing);
    click(cx, "export-whole");
    assert_eq!(bench.exporting(cx).read_with(cx, |v, _| v.choices().kind), Kind::Sheet);
    assert!(cx.debug_bounds("export-racks-only").is_none());
}

/// It opened on a page that was not in the list, and no line of the list was marked.
#[gpui_kit::test]
fn an_export_from_empty_lifelines_opens_on_something_listed(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    bench.edit(cx, |d| d.services = Default::default());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    press(cx, "secondary-e");
    assert_eq!(bench.exporting(cx).read_with(cx, |v, _| v.choices().kind), Kind::Diagram);
}

#[gpui_kit::test]
fn a_name_without_its_ending_never_replaces_a_file_nobody_was_asked_about(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    fs::write(bench.out("Plan.svg"), "someone's own").unwrap();
    press(cx, "secondary-e");
    let view = bench.exporting(cx);
    view.update(cx, |view, cx| view.set(cx, |c| c.picture = Picture::Svg));
    settle(cx);
    button(cx, "export-save");
    bench.answer(cx, "Plan");
    assert_eq!(fs::read_to_string(bench.out("Plan.svg")).unwrap(), "someone's own");
    assert!(bench.news(cx).contains("already a file called Plan.svg"));
    // With the whole name the system asks, and its answer counts.
    button(cx, "export-save");
    bench.answer(cx, "Plan.svg");
    assert!(fs::read_to_string(bench.out("Plan.svg")).unwrap().starts_with("<svg"));
}

#[gpui_kit::test]
fn calling_off_the_save_dialog_writes_nothing_and_loses_nothing(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    press(cx, "secondary-e");
    button(cx, "export-save");
    cx.simulate_new_path_selection(|_| None);
    settle(cx);
    assert!(bench.is_open(cx) && bench.news(cx).is_empty());
    assert_eq!(fs::read_dir(bench.out("")).unwrap().count(), 0);
}

/// The reason was that of the last try. The file still waits.
#[gpui_kit::test]
fn a_reason_goes_when_the_next_try_is_called_off(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    press(cx, "secondary-e");
    button(cx, "export-save");
    bench.answer(cx, "gone/Plan.png");
    assert!(bench.news(cx).contains("was not saved"));
    button(cx, "export-save");
    cx.simulate_new_path_selection(|_| None);
    settle(cx);
    assert_eq!(bench.news(cx), "");
    press(cx, "escape");
    assert!(!bench.is_open(cx) && bench.news(cx).starts_with("Ready"));
}

#[gpui_kit::test]
fn a_folder_that_has_gone_is_said_and_can_be_tried_again(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    press(cx, "secondary-e");
    button(cx, "export-save");
    bench.answer(cx, "gone/Plan.png");
    assert!(bench.is_open(cx));
    assert!(bench.news(cx).contains("not there any more"), "{}", bench.news(cx));
}

#[gpui_kit::test]
fn only_what_was_selected_is_exported(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    press(cx, "tab enter");
    press(cx, "secondary-e");
    let view = bench.choose(cx, Kind::Inventory);
    let rows = |cx: &mut VisualTestContext| {
        view.read_with(cx, |v, _| match v.view() {
            Some(View::Table { total, .. }) => *total,
            _ => 0,
        })
    };
    assert_eq!(rows(cx), devices(&office()));
    view.update(cx, |view, cx| view.set(cx, |c| c.reach = Reach::Selection));
    settle(cx);
    assert_eq!(rows(cx), 1);
}

/// The preview has said it before, so one press makes the file and asks where to put it.
#[gpui_kit::test]
fn a_warning_that_was_on_screen_does_not_ask_for_a_second_press(cx: &mut TestAppContext) {
    let mut design = Document::new("Large");
    let layer = design.layers.at(0).unwrap().id.clone();
    for i in 0..1600 {
        let (x, y) = (f64::from(i % 40) * 130., f64::from(i / 40) * 130.);
        let device = nexmap_model::Device::new(nexmap_model::DeviceType::Switch, x, y, layer.clone());
        design.devices.insert(nexmap_model::Device { name: format!("sw-{i}"), ..device });
    }
    let (bench, cx) = open(cx, design);
    press(cx, "secondary-e");
    let view = bench.choose(cx, Kind::Pdf);
    // All of it on one page.
    view.update(cx, |view, cx| view.set(cx, |c| c.pages = nexmap_export::pages::Pages::One));
    settle(cx);
    let told = |view: &ExportWindow| match view.view() {
        Some(View::Pages { notes, .. }) => notes.clone(),
        _ => Vec::new(),
    };
    assert!(view.read_with(cx, |v, _| v.file().is_none() && told(v)[0].contains("hard to read")));
    assert!(cx.debug_bounds("export-facts").is_some(), "the warning is there before the file is");
    view.update(cx, |view, cx| view.save(cx));
    settle(cx);
    bench.answer(cx, "Large.pdf");
    assert!(fs::read(bench.out("Large.pdf")).unwrap().starts_with(b"%PDF"));
}

/// A preview is several megabytes, and each time the window opens there are new ones.
#[gpui_kit::test]
fn the_previews_are_let_go_of_with_the_window(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    press(cx, "secondary-e");
    let mut seen = Vec::new();
    for kind in [Kind::Diagram, Kind::Pdf] {
        let view = bench.choose(cx, kind);
        settle(cx);
        seen.push(view.read_with(cx, |v, _| std::sync::Arc::downgrade(v.painted_now().expect("a preview"))));
    }
    assert!(seen[0].upgrade().is_none(), "the one before is gone");
    press(cx, "escape");
    settle(cx);
    assert!(!bench.is_open(cx) && seen[1].upgrade().is_none(), "the last one stays in memory");
}

#[gpui_kit::test]
fn a_package_waits_to_be_asked_for_and_can_be_left_to_run(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    press(cx, "secondary-e");
    let view = bench.choose(cx, Kind::Package);
    assert!(view.read_with(cx, |v, _| v.file().is_none()), "nothing is made unasked");
    // Closed in the same turn as it was asked for, so it is still being made.
    cx.update(|window, cx| {
        view.update(cx, |view, cx| view.save(cx));
        window.click("export-leave", cx);
    });
    assert!(!bench.is_open(cx));
    settle(cx);
    let news = bench.news(cx);
    assert!(news.starts_with("Ready") && news.contains(".zip"), "{news}");
    assert!(!cx.did_prompt_for_new_path(), "no dialog comes up over other work");
    let transfer = bench.transfer(cx);
    let at = cx.debug_bounds("transfer-card").unwrap();
    // The save button is left of the one that closes the card.
    cx.simulate_click(point(at.right() - px(80.), at.center().y), Modifiers::default());
    settle(cx);
    bench.answer(cx, "All.zip");
    assert!(fs::read(bench.out("All.zip")).unwrap().starts_with(b"PK"));
    assert!(transfer.read_with(cx, |t, _| t.news().iter().all(|n| n.starts_with("Saved"))));
    press(cx, "secondary-e");
    settle(cx);
    assert_eq!(bench.news(cx), "", "it would cover what is said of the next file");
}

/// The window that exports, on the picture of a sheet that has several pages.
fn sheet_picture(bench: &Bench, cx: &mut VisualTestContext, picture: RackPicture) -> Entity<ExportWindow> {
    press(cx, "secondary-e");
    let view = bench.choose(cx, Kind::Sheet);
    view.update(cx, |view, cx| view.set(cx, |c| c.rack_picture = picture));
    view
}

/// What there is to know about a file is no reason to press twice, and it can be read afterwards.
#[gpui_kit::test]
fn one_press_saves_a_picture_that_is_not_ready_yet(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, nexmap_running::sizes::office());
    for (picture, name) in [(RackPicture::Png, "Sheet.png"), (RackPicture::Svg, "Sheet.svg")] {
        // Pressed in the same turn, so the picture is still being made.
        press(cx, "secondary-e");
        let view = bench.choose(cx, Kind::Sheet);
        cx.update(|window, cx| {
            view.update(cx, |view, cx| view.set(cx, |c| c.rack_picture = picture));
            assert!(view.read(cx).file().is_none());
            window.click("export-save", cx);
        });
        settle(cx);
        assert!(cx.debug_bounds("export-facts").is_some(), "it is said while the system asks");
        bench.answer(cx, name);
        assert!(bench.out(name).exists() && !bench.is_open(cx));
        cx.executor().advance_clock(std::time::Duration::from_secs(60));
        settle(cx);
        let news = bench.news(cx);
        assert!(news.starts_with("Saved") && news.contains("is the first of"), "{news}");
    }
    press(cx, "secondary-e");
    assert_eq!(bench.news(cx), "", "it does not lie over the next one");
}

/// The button to leave a job comes up under the pointer that has just pressed the one to save.
#[gpui_kit::test]
fn a_double_click_on_save_does_not_close_the_window(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, nexmap_running::sizes::office());
    let view = sheet_picture(&bench, cx, RackPicture::Png);
    for (count, stays) in [(2, true), (1, false)] {
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.set(cx, |c| c.scale = 4 - count as u8);
                view.save(cx);
            });
            window.draw(cx).clear(cx);
            let position = window.find("export-leave").bounds().center();
            let (button, modifiers) = (gpui_kit::MouseButton::Left, Modifiers::default());
            let down = gpui_kit::MouseDownEvent {
                button,
                position,
                modifiers,
                click_count: count,
                first_mouse: false,
            };
            window.dispatch_event(gpui_kit::PlatformInput::MouseDown(down), cx);
            let up = gpui_kit::MouseUpEvent { button, position, modifiers, click_count: count };
            window.dispatch_event(gpui_kit::PlatformInput::MouseUp(up), cx);
        });
        assert_eq!(bench.is_open(cx), stays, "{count}");
        settle(cx);
        if stays {
            assert!(cx.did_prompt_for_new_path());
            cx.simulate_new_path_selection(|_| None);
            settle(cx);
        }
    }
    assert!(bench.news(cx).starts_with("Ready"), "{}", bench.news(cx));
}

/// A file that waits gives way to the next window. It is back afterwards, unless it was saved there.
#[gpui_kit::test]
fn a_file_that_waits_is_neither_in_the_way_nor_lost(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, nexmap_running::sizes::office());
    let view = sheet_picture(&bench, cx, RackPicture::Png);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| view.save(cx));
        window.click("export-leave", cx);
    });
    settle(cx);
    assert!(bench.news(cx).starts_with("Ready"));
    // Something else is saved meanwhile.
    press(cx, "secondary-e");
    bench.choose(cx, Kind::Inventory);
    assert_eq!(bench.news(cx), "");
    assert!(cx.debug_bounds("transfer-card").is_none());
    button(cx, "export-save");
    bench.answer(cx, "Inventory.csv");
    assert!(bench.news(cx).contains("Ready"), "nobody has saved the picture: {}", bench.news(cx));
    // And now the picture itself.
    sheet_picture(&bench, cx, RackPicture::Png);
    settle(cx);
    assert_eq!(bench.news(cx), "");
    button(cx, "export-save");
    bench.answer(cx, "Sheet.png");
    let news = bench.news(cx);
    assert!(news.starts_with("Saved") && !news.contains("Ready"), "{news}");
}

#[gpui_kit::test]
fn a_job_that_was_stopped_never_asks_where_to_save(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    press(cx, "secondary-e");
    let view = bench.choose(cx, Kind::Package);
    view.update(cx, |view, cx| {
        view.save(cx);
        view.cancel(cx);
    });
    settle(cx);
    assert!(!cx.did_prompt_for_new_path());
    assert!(view.read_with(cx, |v, _| v.file().is_none()));
}

#[gpui_kit::test]
fn a_click_on_the_sheet_starts_at_that_label_and_arrows_move_it(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, racked());
    press(cx, "secondary-e");
    let view = bench.choose(cx, Kind::Labels);
    view.update(cx, |view, cx| {
        view.set(cx, |c| {
            c.label.kind = nexmap_export::labels::Kind::Devices;
            // Three across and seven down, so the middle is label 11.
            c.label.stock = StockPick::Sheet(1);
        })
    });
    settle(cx);
    let start = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.choices().label.start);
    assert_eq!(start(cx), 1);
    click(cx, "label-sheet");
    assert_eq!(start(cx), 11);
    press(cx, "down right");
    assert_eq!(start(cx), 15);
    press(cx, "down down down");
    assert_eq!(start(cx), 21, "it stops at the last row");
    assert!(view.read_with(cx, |v, _| v.file().is_some_and(|f| f.media_type == "application/pdf")));
}

#[gpui_kit::test]
fn a_config_can_be_given_another_syntax_copied_and_saved_alone(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    press(cx, "secondary-e");
    let view = bench.choose(cx, Kind::Configs);
    let first = |cx: &mut VisualTestContext| {
        view.read_with(cx, |v, _| match v.view() {
            Some(View::Configs(rows)) => rows[0].clone(),
            _ => panic!("no configs"),
        })
    };
    let row = first(cx);
    let id = row.id.clone();
    view.update(cx, |view, cx| {
        view.set(cx, |c| {
            c.syntaxes.insert(id, nexmap_export::config::Syntax::Junos);
        });
    });
    settle(cx);
    let changed = first(cx);
    assert_ne!(changed.text, row.text);
    button(cx, "config-copy");
    assert_eq!(cx.read_from_clipboard().and_then(|c| c.text()).as_deref(), Some(changed.text.as_str()));
    button(cx, "config-save");
    bench.answer(cx, &changed.file_name);
    assert_eq!(fs::read_to_string(bench.out(&changed.file_name)).unwrap(), *changed.text);
    assert!(bench.is_open(cx), "there may be more to save");
}

#[gpui_kit::test]
fn an_empty_design_says_so_and_offers_nothing_to_save(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, Document::new("Empty"));
    press(cx, "secondary-e");
    for kind in [Kind::Diagram, Kind::RackDrawing, Kind::Links, Kind::Configs, Kind::Labels] {
        let view = bench.choose(cx, kind);
        assert!(view.read_with(cx, |v, _| matches!(v.view(), Some(View::Nothing(..)))), "{kind:?}");
        press(cx, "secondary-enter");
        assert!(!cx.did_prompt_for_new_path(), "{kind:?}");
    }
}

#[gpui_kit::test]
fn a_safe_copy_holds_no_name_or_address_of_the_original(cx: &mut TestAppContext) {
    let mut design = office();
    design.project.name = "Harbour House".into();
    let addresses: Vec<String> = design.devices.iter().filter_map(|d| d.management_ip.clone()).collect();
    let names: Vec<String> = design.devices.iter().map(|d| d.name.clone()).collect();
    let (bench, cx) = open(cx, design);
    press(cx, "secondary-e");
    bench.choose(cx, Kind::SafeCopy);
    button(cx, "export-save");
    bench.answer(cx, "Copy.nexmap");
    let text = fs::read_to_string(bench.out("Copy.nexmap")).unwrap();
    // Whole values, as "SW-1" can also be a part of an id that was drawn at random.
    let has = |own: &str| text.contains(&format!("\"{own}\""));
    assert!(!text.contains("Harbour") && names.iter().chain(&addresses).all(|own| !has(own)));
    assert!(nexmap_model::load(text.as_bytes()).is_ok());
}

/// Anything can be written there, so a person looks at it first.
#[gpui_kit::test]
fn a_safe_copy_lists_words_about_gear_that_nobody_knows(cx: &mut TestAppContext) {
    let mut design = office();
    let ids: Vec<_> = design.devices.ids().take(3).cloned().collect();
    // No id that is drawn at random can have such a letter.
    for (id, (vendor, model)) in ids.iter().zip([
        ("Dell", "PowerEdge R750"),
        ("Synology", "DS920+ (Zoë)"),
        ("Quarry IT", "Box 10.1.2.3"),
    ]) {
        design
            .devices
            .update(id.as_str(), |d| (d.vendor, d.model) = (Some(vendor.into()), Some(model.into())));
    }
    let layer = nexmap_model::Layer { visible: false, ..nexmap_model::Layer::new("Doors", 9.) };
    design.devices.update(ids[2].as_str(), |d| d.layer_id = layer.id.clone());
    design.layers.insert(layer);
    let (bench, cx) = open(cx, design);
    let save = |bench: &Bench, cx: &mut VisualTestContext, name: &str| {
        button(cx, "export-save");
        bench.answer(cx, name);
        let made = fs::read_to_string(bench.out(name)).unwrap();
        press(cx, "secondary-e");
        made
    };
    press(cx, "secondary-e");
    bench.choose(cx, Kind::SafeCopy);
    assert!(cx.debug_bounds("unknown-gear").is_some() && cx.debug_bounds("export-hidden-gear").is_some());
    let first = save(&bench, cx, "First.nexmap");
    assert!(first.contains("PowerEdge R750") && first.contains("Synology") && first.contains("a model"));
    assert!(!first.contains("Zoë") && !first.contains("Quarry") && !first.contains("10.1.2.3"));

    // In the order of the letters: the box, the one with a name, the maker.
    bench.choose(cx, Kind::SafeCopy);
    button(cx, "keep-word-1");
    let one = save(&bench, cx, "One.nexmap");
    assert!(one.contains("DS920+ (Zoë)") && !one.contains("Quarry") && !one.contains("10.1.2.3"));
    let view = bench.choose(cx, Kind::SafeCopy);
    button(cx, "keep-words");
    view.read_with(cx, |v, _| assert_eq!(v.choices().keep_words.len(), 3));
    button(cx, "keep-words");
    view.read_with(cx, |v, _| assert!(v.choices().keep_words.is_empty()));
}

#[gpui_kit::test]
fn a_safe_copy_has_floors_only_when_asked_for_and_of_a_page_only_what_is_shown(cx: &mut TestAppContext) {
    let mut design = nexmap_ground::samples::drawn();
    // The page has its title in a corner that the floor does not show.
    let page = nexmap_model::Rect { x: 60., y: 60., width: 1300., height: 1100. };
    nexmap_ground::plans::crop(&mut design, &"plan".into(), page).unwrap();
    let title = |doc: &Document| {
        let plan = doc.floor_plans.at(0).unwrap();
        let page = doc.picture_or_drawing(&plan.picture.as_ref().unwrap().picture_id).unwrap();
        String::from_utf8_lossy(&nexmap_picture::embedded(&page.href).unwrap()).contains("Ground floor")
    };
    assert!(title(&design));
    let (bench, cx) = open(cx, design);
    nexmap_images::worker::use_program(env!("CARGO_BIN_EXE_nexmap").into());
    cx.executor().allow_parking();
    press(cx, "secondary-e");
    let save = |bench: &Bench, cx: &mut VisualTestContext, name: &str| {
        button(cx, "export-save");
        bench.answer(cx, name);
        nexmap_model::load(fs::read_to_string(bench.out(name)).unwrap().as_bytes()).unwrap().document
    };
    let last_had = |view: &Entity<ExportWindow>, cx: &mut VisualTestContext| {
        view.read_with(cx, |v, _| v.floors_show()).contains("The last copy had them.")
    };
    let view = bench.choose(cx, Kind::SafeCopy);
    assert!(!last_had(&view, cx));
    let none = save(&bench, cx, "None.nexmap");
    assert!(none.floor_plans.is_empty() && none.spots.is_empty() && none.assets.is_empty());
    press(cx, "secondary-e");
    let view = bench.choose(cx, Kind::SafeCopy);
    view.update(cx, |v, cx| v.set(cx, |c| c.keep_floors = true));
    settle(cx);
    let plans = save(&bench, cx, "Plans.nexmap");
    assert!(plans.floor_plans.len() == 1 && !plans.spots.is_empty() && plans.assets.is_empty());
    // They are off again, and that is said until they are on.
    press(cx, "secondary-e");
    let view = bench.choose(cx, Kind::SafeCopy);
    assert!(!view.read_with(cx, |v, _| v.choices().keep_floors) && last_had(&view, cx));
    view.update(cx, |v, cx| v.set(cx, |c| (c.keep_floors, c.keep_floor_pictures) = (true, true)));
    settle(cx);
    assert!(!last_had(&view, cx));
    let all = save(&bench, cx, "All.nexmap");
    assert_eq!(all.assets.len(), 1);
    assert!(!title(&all));
}

/// Cameras are one click, and gone from the whole file, not only from the drawing.
#[gpui_kit::test]
fn a_safe_copy_leaves_out_the_kinds_that_were_chosen(cx: &mut TestAppContext) {
    use nexmap_model::{Device, DeviceType, Link, Point, Spot, SpotThing};

    let mut design = nexmap_ground::samples::drawn();
    let layer = design.layers.at(0).unwrap().id.clone();
    let plan = design.floor_plans.at(0).unwrap().id.clone();
    let kinds = ["Camera".to_owned(), "Printer".to_owned()].into();
    design = nexmap_rack::kinds::without(&design, &kinds).unwrap_or(design);
    let first = design.devices.at(0).unwrap().id.clone();
    for (id, kind) in [("eye", DeviceType::Camera), ("ink", DeviceType::Printer)] {
        design.devices.insert(Device { id: id.into(), ..Device::new(kind, 0., 0., layer.clone()) });
        design.links.insert(Link::new(id.into(), first.clone(), layer.clone()));
        let what = SpotThing::device(id.into());
        let at = Point { x: 90., y: 90. };
        design.spots.insert(Spot::new(plan.clone(), what, at));
    }
    let (bench, cx) = open(cx, design.clone());
    press(cx, "secondary-e");
    let view = bench.choose(cx, Kind::SafeCopy);
    view.update(cx, |v, cx| v.set(cx, |c| c.keep_floors = true));
    settle(cx);
    assert!(cx.debug_bounds("show-Printer").is_none() && cx.debug_bounds("kinds-left-out").is_none());
    // They are not left out by themselves, and that is said under their switch.
    let (own, said) = (cx.debug_bounds("show-Cameras").unwrap(), cx.debug_bounds("cameras-stay").unwrap());
    assert!(own.top() < said.top() && said.top() < cx.debug_bounds("export-more-kinds").unwrap().top());
    button(cx, "show-Cameras");
    assert!(cx.debug_bounds("cameras-stay").is_none());
    assert!(cx.debug_bounds("kinds-left-out").is_some());
    button(cx, "export-more-kinds");
    button(cx, "show-Printer");
    button(cx, "export-save");
    bench.answer(cx, "Copy.nexmap");
    let copy = fs::read_to_string(bench.out("Copy.nexmap")).unwrap();
    assert!(!copy.contains("camera") && !copy.contains("Camera") && !copy.contains("rinter"));
    let copy = nexmap_model::load(copy.as_bytes()).unwrap().document;
    assert_eq!(copy.devices.len(), design.devices.len() - 2);
    assert_eq!((copy.links.len(), copy.spots.len()), (design.links.len() - 2, design.spots.len() - 2));
}

/// The second copy would give away what the first did not have, and nobody would look again.
#[gpui_kit::test]
fn a_safe_copy_goes_without_what_the_one_before_went_without(cx: &mut TestAppContext) {
    let design = nexmap_ground::samples::drawn();
    let (bench, cx) = open(cx, design.clone());
    let without = |view: &Entity<ExportWindow>, cx: &mut VisualTestContext| -> (Vec<String>, bool) {
        view.read_with(cx, |v, _| {
            (v.choices().leave_out.iter().cloned().collect(), !v.choices().keep_hardware)
        })
    };
    press(cx, "secondary-e");
    let view = bench.choose(cx, Kind::SafeCopy);
    assert_eq!(without(&view, cx), (vec![], false));
    button(cx, "show-Cameras");
    button(cx, "keep-hardware");
    assert!(cx.debug_bounds("copy-as-before").is_none(), "it was chosen just now");
    button(cx, "export-save");
    bench.answer(cx, "One.nexmap");

    // Also when one comes over from the package.
    press(cx, "secondary-e");
    bench.choose(cx, Kind::Package);
    assert!(cx.debug_bounds("goes-along").is_some());
    click(cx, "package-safe-copy");
    let view = bench.exporting(cx);
    assert_eq!(view.read_with(cx, |v, _| v.choices().kind), Kind::SafeCopy);
    assert_eq!(without(&view, cx), (vec!["Camera".to_owned()], true));
    assert!(cx.debug_bounds("copy-as-before").is_some());

    // What this one has all the same is in this one only.
    button(cx, "show-Cameras");
    button(cx, "keep-hardware");
    assert!(cx.debug_bounds("copy-as-before").is_none());
    button(cx, "export-save");
    bench.answer(cx, "Two.nexmap");
    let read = |name| fs::read_to_string(bench.out(name)).unwrap();
    assert!(!read("One.nexmap").contains("camera") && read("Two.nexmap").contains("camera"));
    press(cx, "secondary-e");
    let view = bench.choose(cx, Kind::SafeCopy);
    assert_eq!(without(&view, cx), (vec!["Camera".to_owned()], true));

    // It is kept on this computer, by project, and not in the project.
    let places =
        Places { data: bench.folder.path().join("data"), library: bench.folder.path().join("designs") };
    let kept = Library::open(places).unwrap().0.setting("export").unwrap().unwrap();
    let all = kept["safeCopyWithout"].as_object().unwrap();
    assert_eq!(all.len(), 1, "{kept}");
    assert_eq!(all.values().next().unwrap(), &serde_json::json!({ "kinds": ["Camera"], "makers": true }));
    assert!(bench.design(cx) == design);
}

/// The second file for the same people had the names in it again.
#[gpui_kit::test]
fn names_that_were_off_stay_off_while_the_app_is_open(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, nexmap_ground::samples::office());
    press(cx, "secondary-e");
    let view = bench.choose(cx, Kind::Diagram);
    assert!(view.read_with(cx, |v, _| v.choices().labels));
    button(cx, "names");
    assert!(cx.debug_bounds("names-as-last").is_none(), "it was chosen just now");
    press(cx, "escape");
    press(cx, "secondary-e");
    for kind in [Kind::Diagram, Kind::Floor] {
        let view = bench.choose(cx, kind);
        assert!(view.read_with(cx, |v, _| !v.choices().labels && v.choices().names), "{kind:?}");
        assert!(cx.debug_bounds("names-as-last").is_some(), "{kind:?}");
    }
    button(cx, "names");
    assert!(cx.debug_bounds("names-as-last").is_none());
    press(cx, "escape");
    press(cx, "secondary-e");
    let view = bench.choose(cx, Kind::Diagram);
    assert!(view.read_with(cx, |v, _| v.choices().labels));
}

/// Whoever has sent a floor to the electrician sends the next one to somebody who needs all of it.
#[gpui_kit::test]
fn a_floor_says_what_is_as_the_last_time(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, nexmap_ground::samples::office());
    press(cx, "secondary-e");
    let view = bench.choose(cx, Kind::Floor);
    let point = nexmap_model::DeviceType::AccessPoint.label();
    let chosen = |view: &Entity<ExportWindow>, cx: &mut VisualTestContext| {
        view.read_with(cx, |v, _| {
            let c = v.choices();
            (c.floor_leave_out.len(), c.floor_racks, c.floor_ratio)
        })
    };
    button(cx, "floor-only");
    for key in ["down", "down", "down", "enter"] {
        press(cx, key);
    }
    view.update(cx, |v, cx| v.set(cx, |c| c.floor_ratio = Some(200)));
    settle(cx);
    let (kinds, racks, ratio) = chosen(&view, cx);
    assert!(kinds > 3 && !racks && ratio == Some(200));
    assert!(!view.read_with(cx, |v, _| v.choices().floor_leave_out.contains(point)));
    assert!(cx.debug_bounds("floor-as-last").is_none(), "it was chosen just now");

    press(cx, "escape");
    press(cx, "secondary-e");
    let view = bench.choose(cx, Kind::Floor);
    assert_eq!(chosen(&view, cx), (kinds, false, Some(200)));
    assert!(cx.debug_bounds("floor-as-last").is_some());
    // One click for all of it. The scale stays.
    click(cx, "floor-everything");
    settle(cx);
    assert_eq!(chosen(&view, cx), (0, true, Some(200)));
    assert!(cx.debug_bounds("floor-as-last").is_none());
    press(cx, "escape");
    press(cx, "secondary-e");
    let view = bench.choose(cx, Kind::Floor);
    assert_eq!(chosen(&view, cx), (0, true, Some(200)));
    assert!(cx.debug_bounds("floor-as-last").is_none(), "nothing is left out");
}

#[gpui_kit::test]
fn a_floor_goes_out_with_only_the_cameras_and_access_points(cx: &mut TestAppContext) {
    let design = nexmap_ground::samples::office();
    let racks = design.spots.iter().filter(|s| s.what.kind == nexmap_model::SpotKind::Rack).count();
    assert!(racks > 0);
    let (bench, cx) = open(cx, design.clone());
    press(cx, "secondary-e");
    let view = bench.choose(cx, Kind::Floor);
    view.update(cx, |v, cx| v.set(cx, |c| c.rack_picture = RackPicture::Svg));
    settle(cx);
    let left = |cx: &mut VisualTestContext| {
        view.read_with(cx, |v, _| (v.choices().floor_leave_out.len(), v.choices().floor_racks))
    };
    assert_eq!(left(cx), (0, true));
    // Without cameras is one click.
    button(cx, "floor-only");
    for key in ["down", "down", "enter"] {
        press(cx, key);
    }
    let kinds: Vec<String> = view.read_with(cx, |v, _| v.choices().floor_leave_out.iter().cloned().collect());
    assert_eq!((kinds, left(cx)), (vec!["Camera".to_owned()], (1, true)));
    button(cx, "show-Cameras");
    assert_eq!(left(cx), (0, true), "on is in the file");
    // One thing is taken out by itself, and the menu says that it is a choice of one's own.
    button(cx, "show-Cameras");
    button(cx, "floor-racks");
    assert_eq!(left(cx), (1, false));
    // One click for the opposite.
    button(cx, "floor-only");
    for key in ["down", "down", "down", "enter"] {
        press(cx, key);
    }
    let kinds: Vec<String> = view.read_with(cx, |v, _| v.choices().floor_leave_out.iter().cloned().collect());
    assert!(kinds.len() > 3 && !kinds.iter().any(|k| k == "Camera" || k == "Access point"), "{kinds:?}");
    assert!(cx.debug_bounds("kinds-left-out").is_some() && cx.debug_bounds("show-Printer").is_some());
    button(cx, "export-save");
    bench.answer(cx, "Floor.svg");
    let text = fs::read_to_string(bench.out("Floor.svg")).unwrap();
    assert!(text.contains("Camera 1") && text.contains("AP 1"));
    for gone in ["Desk 1", "Front desk phone", "Main door", "Fridge sensor", "Rack", ">Printer"] {
        assert!(!text.contains(gone), "{gone}");
    }
    assert_eq!(bench.design(cx), design, "the project keeps everything");

    // A safe copy has its own choice. And back to all of it.
    press(cx, "secondary-e");
    let view = bench.choose(cx, Kind::SafeCopy);
    view.read_with(cx, |v, _| assert!(v.choices().leave_out.is_empty()));
    let view = bench.choose(cx, Kind::Floor);
    button(cx, "floor-only");
    press(cx, "down");
    press(cx, "enter");
    view.read_with(cx, |v, _| assert!(v.choices().floor_leave_out.is_empty() && v.choices().floor_racks));
}

#[gpui_kit::test]
fn floors_with_none_of_it_are_passed_over_and_the_choice_is_kept_for_the_next_time(cx: &mut TestAppContext) {
    let mut design = nexmap_ground::samples::office();
    let plan = design.floor_plans.at(0).unwrap().clone();
    let above = nexmap_ground::plans::new_floor(&mut design, Some("Above"));
    design.floor_plans.insert(nexmap_model::FloorPlan {
        id: "above".into(),
        location_id: Some(above),
        ..plan
    });
    let printer = design.devices.iter().find(|d| d.device_type == nexmap_model::DeviceType::Printer).unwrap();
    let spot = design.spots.iter().find(|s| s.what.id == printer.id).unwrap().id.clone();
    design.spots.update(spot.as_str(), |s| s.floor_plan_id = "above".into());
    let (bench, cx) = open(cx, design);
    press(cx, "secondary-e");
    let view = bench.choose(cx, Kind::Floor);
    view.update(cx, |v, cx| v.set(cx, |c| c.floor = None));
    settle(cx);
    assert!(cx.debug_bounds("floors-empty").is_none(), "there is something on both");
    button(cx, "export-more-kinds");
    button(cx, "show-Printer");
    assert!(cx.debug_bounds("floors-empty").is_some(), "the window says what is left out");
    button(cx, "show-Printer");
    assert!(cx.debug_bounds("floors-empty").is_none());
    button(cx, "show-Printer");
    // The next export begins with the same.
    press(cx, "escape");
    press(cx, "secondary-e");
    let view = bench.choose(cx, Kind::Floor);
    let kinds: Vec<String> = view.read_with(cx, |v, _| v.choices().floor_leave_out.iter().cloned().collect());
    assert_eq!(kinds, ["Printer"]);
}

/// The smallest picture there is, with these words beside it.
fn picture_and(words: &str) -> ClipboardItem {
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(1, 1).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let picture = ClipboardItem::new_image(&Image::from_bytes(ImageFormat::Png, png.into_inner()));
    let words = ClipboardItem::new_string(words.into());
    ClipboardItem { entries: picture.into_entries().chain(words.into_entries()).collect() }
}

#[gpui_kit::test]
fn rows_with_a_picture_of_themselves_are_rows(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    let pictures = |bench: &Bench, cx: &mut VisualTestContext| bench.design(cx).objects.len();
    let before = pictures(&bench, cx);
    cx.write_to_clipboard(picture_and("A plan of the ground floor"));
    cx.simulate_keystrokes("secondary-v");
    settle(cx);
    assert_eq!(pictures(&bench, cx), before + 1, "a picture with a name to it is a picture");
    cx.write_to_clipboard(picture_and(CSV));
    cx.simulate_keystrokes("secondary-v");
    settle(cx);
    assert_eq!(pictures(&bench, cx), before + 1);
    assert!(bench.is_open(cx), "the rows are read");
}

#[gpui_kit::test]
fn rows_pasted_on_the_canvas_are_shown_first_and_undone_in_one_step(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    let before = bench.design(cx);
    copy(cx, CSV);
    press(cx, "secondary-v");
    let view = bench.importing(cx);
    assert_eq!(bench.design(cx), before, "nothing has changed yet");
    view.read_with(cx, |view, _| {
        let review = view.review().unwrap();
        assert_eq!((review.totals.devices, review.skipped), (10, 1));
        assert!(review.left_out.iter().any(|n| n.contains("Row 8 has no name")));
    });
    press(cx, "secondary-enter");
    assert!(!bench.is_open(cx));
    assert_eq!(devices(&bench.design(cx)), devices(&before) + 10);
    assert!(bench.news(cx).contains("Added 10 devices."));
    bench.undo(cx);
    assert_eq!(bench.design(cx).devices, before.devices);
}

/// The second paste did nothing and said nothing.
#[gpui_kit::test]
fn a_second_paste_says_why_it_waits(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    copy(cx, CSV);
    press(cx, "secondary-v");
    let view = bench.importing(cx);
    let problem = |cx: &mut VisualTestContext| view.read_with(cx, |view, _| view.trouble());
    assert_eq!(problem(cx), None);
    copy(cx, PARTS);
    press(cx, "secondary-v");
    assert!(problem(cx).unwrap().contains("press Choose another, and then paste"));
    view.read_with(cx, |view, _| {
        assert_eq!(view.review().unwrap().totals.devices, 10, "what was there stays")
    });
    press(cx, "secondary-enter");
    assert!(!bench.is_open(cx));
}

const PARTS: &str = "Item\tQty\nAccess point\t3\nSwitch\t2\nServer\t1.5\nLaptop\t0\n";

/// Goes through the window that shows them, and counts what stands in the design afterwards.
fn parts_are_all_there(bench: &Bench, cx: &mut VisualTestContext, before: &Document) {
    let view = bench.importing(cx);
    view.read_with(cx, |view, _| {
        let review = view.review().unwrap();
        assert_eq!((review.totals.devices, review.skipped, review.amounts), (6, 1, 2));
        let last = review.rows.last().unwrap();
        assert_eq!(last.amount.as_deref(), Some("1.5 is not a whole number, one is added"));
        assert_eq!(review.doubles(), None);
    });
    // Without the second access point.
    click(cx, "import-row-Access point 2");
    button(cx, "import-apply");
    assert!(!bench.is_open(cx));
    let after = bench.design(cx);
    let new: Vec<_> = after.devices.iter().filter(|d| !before.devices.contains(d.id.as_str())).collect();
    let names: Vec<_> = new.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["Access point 1", "Access point 3", "Switch 1", "Switch 2", "Server"]);
    let places: std::collections::HashSet<_> = new.iter().map(|d| (d.x as i64, d.y as i64)).collect();
    assert_eq!(places.len(), new.len(), "each has a place of its own");
    let news = bench.news(cx);
    assert!(news.contains("Added 5 devices."), "{news}");
    bench.undo(cx);
    assert_eq!(bench.design(cx).devices, before.devices, "one step");
}

#[gpui_kit::test]
fn a_pasted_list_with_quantities_brings_as_many_as_it_says(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    let before = bench.design(cx);
    copy(cx, PARTS);
    press(cx, "secondary-v");
    parts_are_all_there(&bench, cx, &before);
}

#[gpui_kit::test]
fn a_file_with_quantities_brings_as_many_as_it_says(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    let before = bench.design(cx);
    let file = bench.out("parts.csv");
    fs::write(&file, PARTS.replace('\t', ",")).unwrap();
    bench.import(cx, Input::File(file));
    parts_are_all_there(&bench, cx, &before);
}

#[gpui_kit::test]
fn prose_pasted_on_the_canvas_opens_nothing(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    let before = bench.design(cx);
    copy(cx, "Dear all, please find the plan attached.");
    let said = std::rc::Rc::new(std::cell::RefCell::new(None));
    let session = bench.project(cx).read_with(cx, |project, _| project.session.clone());
    let _heard = cx.update(|_, cx| {
        let said = said.clone();
        cx.subscribe(&session, move |_, event: &nexmap_app::editor::Event, _| {
            if let nexmap_app::editor::Event::Notice(notice) = event {
                *said.borrow_mut() = Some(notice.clone());
            }
        })
    });
    press(cx, "secondary-v");
    assert!(!bench.is_open(cx));
    let said = said.borrow().clone().expect("it says why nothing came of it");
    assert!(said.remark && said.text.contains("nothing to add"), "no success: {}", said.text);
    assert_eq!(bench.design(cx), before);
}

#[gpui_kit::test]
fn a_device_copied_on_the_canvas_still_pastes_as_a_device(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    let before = devices(&bench.design(cx));
    press(cx, "tab enter");
    press(cx, "secondary-c secondary-v");
    assert!(!bench.is_open(cx));
    assert_eq!(devices(&bench.design(cx)), before + 1);
}

#[gpui_kit::test]
fn devices_from_another_window_paste_as_devices(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    press(cx, "secondary-a secondary-c");
    let text = cx.read_from_clipboard().and_then(|item| item.text()).unwrap();
    let before = bench.design(cx);
    // Another window knows nothing of what was copied but its text, here from another office.
    copy(cx, &text.replace("SW-1", "SW-77").replace('\n', "\r\n"));
    press(cx, "secondary-v");
    assert!(!bench.is_open(cx));
    let after = bench.design(cx);
    assert_eq!((devices(&after), after.links.len()), (devices(&before) * 2, before.links.len() * 2));
    assert!(after.devices.iter().any(|d| d.name == "SW-77"));
    bench.undo(cx);
    assert_eq!(bench.design(cx), before, "one step");
}

#[gpui_kit::test]
fn conflicts_are_off_until_ticked_and_tick_all_leaves_them_alone(cx: &mut TestAppContext) {
    let mut design = office();
    let switch = design.devices.iter().find(|d| d.name == "SW-1").unwrap().id.clone();
    design.devices.update(switch.as_str(), |d| {
        d.name = "CORE-1".into();
        d.model = Some("Another model".into());
    });
    let (bench, cx) = open(cx, design);
    let view = bench.import(cx, Input::Text(OUTPUT.into()));
    let conflicts = |cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| {
            let rows = &view.review().unwrap().rows;
            let all: Vec<bool> = rows.iter().filter(|r| r.group == Group::Conflict).map(|r| r.on).collect();
            (all.len(), all.iter().filter(|on| **on).count())
        })
    };
    let (many, on) = conflicts(cx);
    assert!(many > 0 && on == 0);
    // Everything else off, then on again.
    button(cx, "import-all");
    button(cx, "import-all");
    assert_eq!(conflicts(cx), (many, 0));
    click(cx, "import-show-Conflicts");
    button(cx, "import-all");
    assert_eq!(conflicts(cx), (many, many));
    button(cx, "import-apply");
    let model = bench.design(cx).devices.get(switch.as_str()).unwrap().model.clone();
    assert_eq!(model.as_deref(), Some("C9300-48P"));
}

#[gpui_kit::test]
fn the_list_is_ticked_from_the_keyboard(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    let view = bench.import(cx, Input::Text(CSV.into()));
    let adds = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.review().unwrap().totals.devices);
    press(cx, "space");
    assert_eq!(adds(cx), 9);
    press(cx, "down space end space");
    assert_eq!(adds(cx), 7);
    press(cx, "home space");
    assert_eq!(adds(cx), 8);
}

#[gpui_kit::test]
fn columns_nobody_recognised_are_matched_by_hand(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, Document::new("Empty"));
    let view = bench.import(cx, Input::Text(CSV.replace("Hostname", "Label on the box")));
    assert_eq!(view.read_with(cx, |v, _| v.review().unwrap().rows.len()), 0);
    // Two changes at once: the second waits for the first.
    view.update(cx, |view, cx| {
        view.set_column(Field::Name, Some(0), cx);
        view.set_column(Field::ManagementIp, Some(5), cx);
    });
    settle(cx);
    button(cx, "import-apply");
    let design = bench.design(cx);
    let switch = design.devices.iter().find(|d| d.name == "quay-sw1").unwrap();
    assert_eq!(switch.management_ip.as_deref(), Some("10.20.0.2"));
}

#[gpui_kit::test]
fn a_table_can_be_read_as_something_else(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, Document::new("Empty"));
    let view = bench.import(cx, Input::Text("vlan,name\n10,Staff\n20,Guests\n".into()));
    assert_eq!(view.read_with(cx, |v, _| v.review().unwrap().totals.vlans), 2);
    view.update(cx, |view, cx| view.read_as(TableKind::Devices, cx));
    settle(cx);
    view.read_with(cx, |v, _| {
        let totals = v.review().unwrap().totals;
        assert_eq!((totals.vlans, totals.devices), (0, 2));
    });
}

/// A title above the headings is passed over, and which line was taken can be changed.
#[gpui_kit::test]
fn the_line_with_the_headings_can_be_chosen(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, Document::new("Empty"));
    let list = "Asset export;;\nMade on;12.11.2026;\nHostname;Category;IP Address\ncore;Switch;10.0.0.2\nedge;Firewall;10.0.0.1\n";
    let view = bench.import(cx, Input::Text(list.into()));
    let devices = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.review().unwrap().totals.devices);
    assert_eq!(devices(cx), 2);
    view.update(cx, |view, cx| view.set_heading_row(3, cx));
    settle(cx);
    assert_eq!(devices(cx), 0, "nothing says which column has the names");
    view.update(cx, |view, cx| view.set_heading_row(2, cx));
    settle(cx);
    button(cx, "import-apply");
    let names: Vec<String> = bench.design(cx).devices.iter().map(|d| d.name.clone()).collect();
    assert_eq!(names, ["core", "edge"]);
}

/// Names in a table of services that are not clear are asked, and nothing waits for the answers.
#[gpui_kit::test]
fn a_table_of_services_asks_what_a_name_means(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, Document::new("Empty"));
    let list =
        "Service\tRuns on\tNeeds\nDNS\tdc1\t\nMail\tdc1\tDSN\nWiki\t\tMail/DNS\nTill\tnas\tHeadquarters\n";
    let view = bench.import(cx, Input::Text(list.into()));
    let open = |cx: &mut VisualTestContext| {
        view.read_with(cx, |v, _| v.questions().iter().filter(|q| q.answer.is_none()).count())
    };
    let services = |cx: &mut VisualTestContext| {
        let design = bench.design(cx);
        let mut all: Vec<_> = design
            .services
            .iter()
            .map(|s| {
                (s.name.clone(), s.runs_on.len(), s.needs.iter().map(|n| n.any_of.len()).collect::<Vec<_>>())
            })
            .collect();
        all.sort();
        all
    };
    assert_eq!(open(cx), 3);
    click(cx, "likely-together One is enough");
    click(cx, "likely-name|dsn DNS");
    assert_eq!(open(cx), 1);
    // None of the machines, and then all of them.
    click(cx, "import-section-0");
    assert_eq!(view.read_with(cx, |v, _| v.review().unwrap().totals.devices), 0);
    click(cx, "import-section-0");
    view.update(cx, |view, cx| view.repeat_blanks(true, cx));
    settle(cx);
    button(cx, "import-apply");
    let all = services(cx);
    let said = |name: &str| all.iter().find(|s| s.0 == name).map(|s| (s.1, s.2.clone())).unwrap();
    assert_eq!(said("Mail"), (1, vec![1]));
    assert_eq!(said("Wiki"), (1, vec![2]));
    assert_eq!(said("Till"), (1, vec![0]), "it needs something that nobody has explained");
    assert_eq!(bench.design(cx).devices.len(), 2);
    // One step takes all of it back.
    bench.undo(cx);
    assert!(bench.design(cx).services.is_empty() && bench.design(cx).devices.is_empty());
}

#[gpui_kit::test]
fn a_page_of_a_drawing_can_be_left_out(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, Document::new("Empty"));
    let file = bench.out("Old map.vsdx");
    fs::write(&file, DRAWING).unwrap();
    let view = bench.import(cx, Input::File(file));
    assert_eq!(view.read_with(cx, |v, _| v.review().unwrap().totals.devices), 18);
    click(cx, "import-page-0");
    assert_eq!(view.read_with(cx, |v, _| v.review().unwrap().totals.devices), 8);
    button(cx, "import-apply");
    let design = bench.design(cx);
    assert!(design.devices.iter().any(|d| d.name == "till-1"));
    assert!(!design.devices.iter().any(|d| d.name == "core-01"));
}

#[gpui_kit::test]
fn output_goes_to_the_device_the_person_names(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    let before = devices(&bench.design(cx));
    let switch = bench.design(cx).devices.iter().find(|d| d.name == "SW-1").unwrap().id.clone();
    let view = bench.import(cx, Input::Text("CORE-1#show version\nCisco IOS XE Software, Version 17.09.04a\nCORE-1 uptime is 2 days\nModel Number                       : C9300-48P\nSystem Serial Number               : FCW0000A001\n".into()));
    let target = switch.clone();
    view.update(cx, |view, cx| {
        let key = match &view.review().unwrap().controls {
            nexmap_app::transfer::Controls::Output { speakers, .. } => speakers[0].key.clone(),
            _ => panic!("not output"),
        };
        view.match_to(key, Target::Existing(target), cx);
    });
    settle(cx);
    button(cx, "import-apply");
    let design = bench.design(cx);
    assert_eq!(devices(&design), before, "no second copy of the switch");
    assert_eq!(design.devices.get(switch.as_str()).unwrap().serial.as_deref(), Some("FCW0000A001"));
}

#[gpui_kit::test]
fn a_dropped_file_opens_its_preview(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    let file = bench.out("devices.csv");
    fs::write(&file, CSV).unwrap();
    let position = point(px(700.), px(450.));
    let paths = ExternalPaths(vec![file].into());
    cx.simulate_event(FileDropEvent::Entered { position, paths });
    cx.simulate_event(FileDropEvent::Submit { position });
    settle(cx);
    let view = bench.importing(cx);
    assert_eq!(view.read_with(cx, |v, _| v.review().unwrap().totals.devices), 10);
}

/// The words at each row, the count under Conflicts and what the foot says, before anything is
/// imported, and what comes in then.
#[track_caller]
fn doubles_are_said_first(bench: &Bench, cx: &mut VisualTestContext, before: &Document) {
    let view = bench.importing(cx);
    let rows = view.read_with(cx, |view, _| {
        let review = view.review().unwrap();
        assert_eq!(review.count(Group::Conflict), 1);
        assert_eq!(
            review.doubles().unwrap(),
            "Leaves out 1 that is in your design already. 2 rows share a name or an address."
        );
        let rows = review.rows.iter();
        rows.map(|r| (r.label.to_string(), r.on, r.about.clone().unwrap_or_default().to_string()))
            .collect::<Vec<_>>()
    });
    let row = |name: &str, on, about: &str| (name.to_owned(), on, about.to_owned());
    assert_eq!(
        rows,
        [
            row("sw-1", false, "Already in your design"),
            row("Tablet", true, "Name is twice in the table"),
            row("Tablet", true, "Name is twice in the table"),
        ]
    );
    button(cx, "import-apply");
    assert_eq!(devices(&bench.design(cx)), devices(before) + 2);
}

const DOUBLES: &str = "Name,Type,IP\nsw-1,switch,192.168.1.11\nTablet,phone,192.168.1.40\n\
                       Tablet,phone,192.168.1.41\n";

fn office_with_an_address() -> Document {
    let mut design = office();
    let switch = design.devices.iter().find(|d| d.name == "SW-1").unwrap().id.clone();
    design.devices.update(switch.as_str(), |d| d.management_ip = Some("192.168.1.11/24".into()));
    design
}

#[gpui_kit::test]
fn pasted_rows_say_what_is_there_already_or_twice(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office_with_an_address());
    let before = bench.design(cx);
    copy(cx, &DOUBLES.replace(',', "\t"));
    press(cx, "secondary-v");
    doubles_are_said_first(&bench, cx, &before);
}

#[gpui_kit::test]
fn a_file_says_what_is_there_already_or_twice(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office_with_an_address());
    let before = bench.design(cx);
    let file = bench.out("devices.csv");
    fs::write(&file, DOUBLES).unwrap();
    let position = point(px(700.), px(450.));
    cx.simulate_event(FileDropEvent::Entered { position, paths: ExternalPaths(vec![file].into()) });
    cx.simulate_event(FileDropEvent::Submit { position });
    settle(cx);
    doubles_are_said_first(&bench, cx, &before);
}

#[gpui_kit::test]
fn a_file_that_is_a_project_is_opened_instead(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    let file = bench.out("really a project.json");
    fs::write(&file, nexmap_model::to_json(&Document::new("From a friend")).unwrap()).unwrap();
    bench.import(cx, Input::File(file));
    button(cx, "import-open-project");
    settle(cx);
    assert!(!bench.is_open(cx));
}

#[gpui_kit::test]
fn hostile_and_hopeless_files_end_in_words(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    let before = bench.design(cx);
    let big = bench.out("huge.csv");
    fs::File::create(&big).unwrap().set_len(4 << 30).unwrap();
    let deep = bench.out("deep.json");
    fs::write(&deep, format!("{{\"devices\":{}", "[".repeat(200_000))).unwrap();
    let bomb = bench.out("bomb.drawio");
    let entity =
        "<!DOCTYPE x [<!ENTITY a \"aaaaaaaa\"><!ENTITY b \"&a;&a;&a;&a;&a;&a;\">]><mxfile>&b;</mxfile>";
    fs::write(&bomb, entity).unwrap();
    let zip = bench.out("not really.vsdx");
    fs::write(&zip, [&b"PK\x03\x04"[..], &[0xff; 4000]].concat()).unwrap();
    let missing = bench.out("missing.csv");
    #[cfg(unix)]
    let endless = PathBuf::from("/dev/zero");
    #[cfg(not(unix))]
    let endless = missing.clone();
    for path in [big, deep, bomb, zip, missing, endless, bench.out("")] {
        let shown = path.display().to_string();
        let view = bench.import(cx, Input::File(path));
        let why = view.read_with(cx, |v, _| v.trouble()).unwrap_or_else(|| panic!("{shown} was read"));
        assert!(why.ends_with('.'), "{shown}: {why}");
        press(cx, "escape");
    }
    assert_eq!(bench.design(cx), before);
}

#[gpui_kit::test]
fn an_enforced_rule_keeps_the_window_open_and_says_why(cx: &mut TestAppContext) {
    let mut design = office();
    let rule = nexmap_engine::rules::BuiltIn::EveryDeviceAddressed.id();
    design.invariants = vec![rule.to_owned()];
    design.enforced_rules = Some(vec![rule.to_owned()]);
    let (bench, cx) = open(cx, design);
    let before = bench.design(cx);
    let view = bench.import(cx, Input::Text("name,ip\nnowhere,\n".into()));
    button(cx, "import-apply");
    assert_eq!(devices(&bench.design(cx)), devices(&before));
    assert!(bench.is_open(cx));
    assert!(view.read_with(cx, |v, _| v.trouble()).is_some());
}

/// Opens the file as someone else would.
fn opens(path: &Path, password: Option<&str>) -> bool {
    let folder = tempfile::tempdir().unwrap();
    let places = Places { data: folder.path().join("data"), library: folder.path().join("designs") };
    let (mut library, _) = Library::open(places).unwrap();
    let copy = folder.path().join("copy.nexmap");
    fs::copy(path, &copy).unwrap();
    let Ok(id) = library.add_file(&copy) else { return false };
    library.open_project(&id, password, Mode::View).is_ok()
}

fn set_password(bench: &Bench, cx: &mut VisualTestContext) {
    cx.dispatch_action(nexmap_app::transfer::SetPassword);
    settle(cx);
    cx.simulate_input(PASSWORD);
    press(cx, "enter");
    assert!(bench.is_open(cx), "one typing is not enough");
    press(cx, "tab");
    cx.simulate_input(PASSWORD);
    press(cx, "enter");
    assert!(bench.is_open(cx), "the warning has to be read");
    button(cx, "password-understood");
    button(cx, "password-submit");
    settle(cx);
}

fn file_of(bench: &Bench) -> PathBuf {
    let folder = bench.folder.path().join("designs");
    let mut files = fs::read_dir(folder).unwrap().map(|f| f.unwrap().path());
    files.find(|p| p.extension().is_some_and(|e| e == "nexmap")).unwrap()
}

#[gpui_kit::test]
fn a_password_is_set_with_care_and_can_be_removed(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    bench.edit(cx, |d| d.project.name = "Changed first".into());
    assert!(opens(&file_of(&bench), None));
    set_password(&bench, cx);
    assert!(!bench.is_open(cx), "{}", bench.news(cx));
    let file = file_of(&bench);
    assert!(!opens(&file, None) && opens(&file, Some(PASSWORD)));
    let project = bench.project(cx);
    project.read_with(cx, |p, _| assert_eq!(*p.state(), SaveState::Saved));

    // Saving again keeps it.
    bench.edit(cx, |d| d.project.name = "Changed again".into());
    press(cx, "secondary-s");
    assert!(!opens(&file_of(&bench), None));

    cx.dispatch_action(nexmap_app::transfer::SetPassword);
    settle(cx);
    click(cx, "password-remove");
    button(cx, "password-submit");
    assert!(opens(&file_of(&bench), None));
}

#[gpui_kit::test]
fn the_project_in_a_package_keeps_its_password(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    set_password(&bench, cx);
    press(cx, "secondary-e");
    bench.choose(cx, Kind::Package);
    press(cx, "secondary-enter");
    // The notes are read before the dialog; the second press goes on.
    if !cx.did_prompt_for_new_path() {
        press(cx, "secondary-enter");
    }
    bench.answer(cx, "All.zip");
    let package = fs::read(bench.out("All.zip")).unwrap();
    let sealed = fs::read(file_of(&bench)).unwrap();
    let unpacked = unpack(&package, "project.nexmap");
    assert_eq!(unpacked, sealed);
}

/// The page under a floor goes along whole with the password, which is said before anything is
/// saved, with the way out beside it.
#[gpui_kit::test]
fn a_package_with_a_password_says_first_that_whole_pages_go_along(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, nexmap_ground::samples::drawn());
    press(cx, "secondary-e");
    bench.choose(cx, Kind::Package);
    settle(cx);
    assert!(cx.debug_bounds("package-whole-pages").is_none(), "without one, only what is shown is in it");
    press(cx, "escape");
    set_password(&bench, cx);
    press(cx, "secondary-e");
    bench.choose(cx, Kind::Package);
    settle(cx);
    // Also in a small window it is there without scrolling.
    cx.simulate_resize(size(px(880.), px(600.)));
    settle(cx);
    let said = cx.debug_bounds("package-whole-pages").unwrap();
    let save = cx.update(|window, _| window.find("export-save").bounds());
    assert!(said.bottom() < save.top(), "{said:?} and {save:?}");
    click(cx, "package-safe-copy");
    assert_eq!(bench.exporting(cx).read_with(cx, |v, _| v.choices().kind), Kind::SafeCopy);
    // The list at the left goes there too, and shows it.
    settle(cx);
    let foot = cx.debug_bounds("export-password").unwrap();
    let row = cx.debug_bounds("export-row-Safe copy").unwrap();
    assert!(row.bottom() <= foot.top(), "{row:?} and {foot:?}");
}

/// Takes one file out of a ZIP.
fn unpack(zip: &[u8], name: &str) -> Vec<u8> {
    use std::io::Read as _;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap();
    let mut bytes = Vec::new();
    archive.by_name(name).unwrap().read_to_end(&mut bytes).unwrap();
    bytes
}

#[gpui_kit::test]
fn everything_still_fits_and_works_in_the_smallest_window(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, racked());
    cx.simulate_resize(size(px(880.), px(600.)));
    press(cx, "secondary-e");
    for kind in Kind::all() {
        bench.choose(cx, kind);
        let window = cx.debug_bounds("export-window").unwrap();
        assert!(window.left() >= px(0.) && window.right() <= px(880.) && window.bottom() <= px(600.));
        let save = cx.update(|window, _| window.find("export-save").bounds());
        assert!(save.right() <= px(880.) && save.bottom() <= px(600.), "{kind:?}");
    }
}

#[gpui_kit::test]
fn the_rack_designer_exports_its_racks(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, racked());
    let shell = bench.shell.clone();
    cx.update(|window, cx| shell.update(cx, |s, cx| s.turn_to(Side::Racks, window, cx)));
    settle(cx);
    button(cx, "rack-export");
    let kind = bench.exporting(cx).read_with(cx, |v, _| v.choices().kind);
    assert_eq!(kind, Kind::RackDrawing);
    button(cx, "export-save");
    bench.answer(cx, "Racks.pdf");
    assert!(fs::read(bench.out("Racks.pdf")).unwrap().starts_with(b"%PDF"));
}

/// A list of one rack says how much of the project is not in it, and one press takes all of it.
#[gpui_kit::test]
fn a_list_of_one_rack_says_what_stands_outside_it(cx: &mut TestAppContext) {
    let design = racked();
    let rack = design.racks.at(0).unwrap().clone();
    let (bench, cx) = open(cx, design.clone());
    press(cx, "secondary-e");
    for (kind, list) in [(Kind::PartsList, "bill of materials"), (Kind::Inventory, "inventory")] {
        let view = bench.choose(cx, kind);
        assert!(cx.debug_bounds("export-outside").is_none(), "{kind:?}: all of it is in");
        view.update(cx, |v, cx| {
            v.set(cx, |c| (c.reach, c.reach_as_open) = (Reach::Rack(rack.id.clone()), false))
        });
        settle(cx);
        assert!(view.read_with(cx, |v, _| v.choices().outside(&design)) > 0);
        let name = view.read_with(cx, |v, _| v.file().map(|f| f.file_name.clone()));
        assert!(name.as_ref().is_some_and(|n| n.contains(&format!("{} {list}", rack.name))), "{name:?}");
        click(cx, "export-everything");
        assert_eq!(view.read_with(cx, |v, _| v.choices().reach.clone()), Reach::All);
        assert!(cx.debug_bounds("export-outside").is_none());
    }
}

/// What has to be bought is known before there is a rack.
#[gpui_kit::test]
fn a_project_without_racks_has_a_parts_list(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    press(cx, "secondary-e");
    let view = bench.choose(cx, Kind::PartsList);
    let (rows, notes) = view.read_with(cx, |v, _| {
        let rows = match v.view() {
            Some(View::Table { total, .. }) => *total,
            _ => 0,
        };
        (rows, v.file().map(|f| f.notes.join(" ")).unwrap_or_default())
    });
    assert!(rows > 1);
    assert!(notes.contains("on the diagram"), "{notes}");
}

#[gpui_kit::test]
fn an_export_from_a_rack_list_opens_on_that_list(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, racked());
    let shell = bench.shell.clone();
    cx.update(|window, cx| shell.update(cx, |s, cx| s.turn_to(Side::Racks, window, cx)));
    settle(cx);
    for (key, kind) in [
        ("rack::ShowCables", Kind::Cables),
        ("rack::ShowCords", Kind::PowerCords),
        ("rack::ShowStrips", Kind::PowerStrips),
        ("rack::ShowMaterials", Kind::PartsList),
    ] {
        let command = nexmap_app::palette::commands::Command::named(key).unwrap();
        cx.update(|window, cx| window.dispatch_action((command.action)(), cx));
        settle(cx);
        button(cx, "rack-schedule-export");
        assert_eq!(bench.exporting(cx).read_with(cx, |v, _| v.choices().kind), kind);
        press(cx, "escape");
    }
    // The same windows open from the keyboard here as in the diagram.
    press(cx, "secondary-i");
    assert!(bench.shell.read_with(cx, |s, cx| s.transfer().read(cx).import_window().is_some()));
    press(cx, "escape");
    cx.dispatch_action(nexmap_app::transfer::SafeCopy);
    settle(cx);
    assert_eq!(bench.exporting(cx).read_with(cx, |v, _| v.choices().kind), Kind::SafeCopy);
}

#[gpui_kit::test]
fn the_export_starts_as_the_canvas_looks(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    cx.dispatch_action(nexmap_app::editor::ToggleIsometric);
    settle(cx);
    press(cx, "secondary-e");
    let drawn = bench.exporting(cx).read_with(cx, |v, _| v.choices().projection);
    assert_eq!(drawn, Drawn::Iso);
}

#[gpui_kit::test]
fn the_export_starts_with_the_colours_of_the_canvas(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    cx.dispatch_action(nexmap_app::editor::ColourByVlan);
    settle(cx);
    press(cx, "secondary-e");
    let view = bench.exporting(cx);
    let (colour, author) = view.read_with(cx, |v, _| (v.choices().colour_by, v.choices().author.clone()));
    assert_eq!(colour, Some(nexmap_plan::colour::ColourBy::Vlan));
    assert_eq!(author, "Sam");
}

#[gpui_kit::test]
fn the_undo_of_an_import_takes_back_that_import_and_nothing_else(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    let before = bench.design(cx);
    let import = |cx: &mut VisualTestContext| {
        copy(cx, CSV);
        press(cx, "secondary-v");
        press(cx, "secondary-enter");
    };
    import(cx);
    let imported = bench.design(cx);
    assert!(cx.debug_bounds("transfer-card").is_some());
    // With another edit on top, Undo would take that back instead, so it is not offered.
    bench.edit(cx, |design| design.project.name = "Renamed since".into());
    assert!(cx.update(|window, _| window.try_find(("card-undo", 1usize)).is_none()), "nothing to press");
    assert_eq!(bench.design(cx).project.name, "Renamed since");
    // Once that is undone, the import is the last thing done again.
    bench.undo(cx);
    assert_eq!(bench.design(cx), imported);
    cx.update(|window, cx| window.click(("card-undo", 1usize), cx));
    settle(cx);
    assert_eq!(bench.design(cx).devices, before.devices);

    // Taken back with the keys, also after another edit was, it says no longer that it is there.
    import(cx);
    assert!(cx.debug_bounds("transfer-card").is_some());
    bench.edit(cx, |design| design.project.name = "Renamed since".into());
    bench.undo(cx);
    assert!(cx.debug_bounds("transfer-card").is_some());
    bench.undo(cx);
    assert_eq!(bench.design(cx).devices, before.devices);
    assert!(cx.debug_bounds("transfer-card").is_none());
}

#[gpui_kit::test]
fn a_version_is_kept_before_an_import(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    copy(cx, CSV);
    press(cx, "secondary-v");
    press(cx, "secondary-enter");
    let project = bench.project(cx);
    let versions = project.read_with(cx, |project, cx| project.versions(cx));
    let found = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let slot = found.clone();
    cx.update(|_, cx| {
        cx.spawn(async move |_| *slot.borrow_mut() = versions.await.unwrap()).detach();
    });
    settle(cx);
    let kept = found.borrow();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].reason, nexmap_library::VersionReason::BeforeImport);
    assert_eq!(kept[0].counts.unwrap().devices as usize, devices(&office()));
}

const PLAN: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="600" height="300">
    <script>alert(1)</script><rect width="600" height="300" fill="#eeeeee"/></svg>"##;

#[gpui_kit::test]
fn a_floor_plan_goes_under_the_drawing_in_its_true_shape(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    let before = bench.design(cx);
    let file = bench.out("Ground floor.svg");
    fs::write(&file, PLAN).unwrap();
    bench.import(cx, Input::File(file));
    let view = bench.importing(cx);
    assert!(view.read_with(cx, |v, _| v.picture().is_some()));
    assert!(cx.debug_bounds("picture-preview").is_some());
    click(cx, "picture-strength-Half");
    press(cx, "secondary-enter");
    assert!(!bench.is_open(cx));
    let design = bench.design(cx);
    let added = design.objects.iter().find(|o| !before.objects.contains(o.id.as_str())).unwrap();
    assert_eq!(added.width / added.height, 2.);
    assert_eq!(added.locked, Some(true));
    let nexmap_model::ObjectContent::Image { href, opacity } = &added.content else {
        panic!("not a picture")
    };
    assert!(href.starts_with("data:image/svg+xml") && *opacity == Some(0.5));
    cx.update(|window, cx| window.click(("card-undo", 1usize), cx));
    settle(cx);
    assert_eq!(bench.design(cx).objects, before.objects);
}

#[gpui_kit::test]
fn files_dropped_together_are_imported_one_after_another(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    let write = |name: &str, text: &str| {
        let path = bench.out(name);
        fs::write(&path, text).unwrap();
        path
    };
    let friend = nexmap_model::to_json(&Document::new("From a friend")).unwrap();
    let files = vec![
        write("one.csv", CSV),
        write("friend.nexmap", &friend),
        write("odd.txt", "nothing of use"),
        write("plan.svg", PLAN),
    ];
    let position = point(px(700.), px(450.));
    cx.simulate_event(FileDropEvent::Entered { position, paths: ExternalPaths(files.into()) });
    cx.simulate_event(FileDropEvent::Submit { position });
    settle(cx);
    let name = bench.design(cx).project.name;
    press(cx, "secondary-enter");
    // The second cannot be read. It says so, and can be passed over.
    let view = bench.importing(cx);
    assert!(view.read_with(cx, |v, _| v.trouble().is_some()));
    button(cx, "import-skip");
    assert!(bench.importing(cx).read_with(cx, |v, _| v.picture().is_some()));
    press(cx, "secondary-enter");
    assert!(!bench.is_open(cx));
    let design = bench.design(cx);
    assert_eq!(devices(&design), devices(&office()) + 10);
    assert_eq!(design.project.name, name, "the design did not change under the import");
}

#[gpui_kit::test]
fn a_job_called_off_from_its_card_stops(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, office());
    press(cx, "secondary-e");
    let view = bench.choose(cx, Kind::Package);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| view.save(cx));
        let job = view.update(cx, |view, _| view.leave()).expect("a job").1;
        assert!(!job.progress.is_stopped() && job.progress.share() < 1.);
        job.progress.stop();
        window.click("export-close", cx);
        cx.spawn(async move |_| {
            let why = job.made.await.expect_err("it was stopped");
            assert!(why.contains("stopped"));
        })
        .detach();
    });
    settle(cx);
}

#[gpui_kit::test]
fn an_import_asks_once_what_goes_in_between_for_all_its_links(cx: &mut TestAppContext) {
    use nexmap_model::{Device, DeviceType, Interface};
    let mut design = Document::new("Two switches");
    let layer = design.layers.at(0).unwrap().id.clone();
    for (i, (name, kind)) in [("A", "SFP+"), ("B", "RJ45")].into_iter().enumerate() {
        let port = |n: usize| Interface { kind: Some(kind.into()), ..Interface::new(format!("p{n}")) };
        design.devices.insert(Device {
            name: name.into(),
            interfaces: (1..=4).map(port).collect(),
            ..Device::new(DeviceType::Switch, 300. * i as f64, 0., layer.clone())
        });
    }
    let (bench, cx) = open(cx, design);
    let table = "from,from port,to,to port\nA,p1,B,p1\nA,p2,B,p2\nA,p3,B,p3\n";
    let modules = |design: &Document| {
        design.devices.iter().flat_map(|d| &d.interfaces).filter(|p| p.module.is_some()).count()
    };

    let view = bench.import(cx, Input::Text(table.into()));
    button(cx, "import-apply");
    assert_eq!(view.read_with(cx, |v, _| v.asks_for()), Some(3), "one question for all three");
    assert_eq!(bench.design(cx).links.len(), 0, "nothing is added before the answer");
    // Back to the list, and again.
    press(cx, "escape");
    assert_eq!(view.read_with(cx, |v, _| v.asks_for()), None);
    button(cx, "import-apply");
    press(cx, "down");
    press(cx, "up");
    press(cx, "enter");
    let done = bench.design(cx);
    assert_eq!((done.links.len(), modules(&done)), (3, 3));
    press(cx, "secondary-z");
    assert_eq!((bench.design(cx).links.len(), modules(&bench.design(cx))), (0, 0), "one step to undo");

    // Left as they are, they are marked.
    bench.import(cx, Input::Text(table.into()));
    button(cx, "import-apply");
    click(cx, "import-way-as-is");
    button(cx, "import-question-go");
    let done = bench.design(cx);
    assert_eq!((done.links.iter().filter(|l| l.as_is == Some(true)).count(), modules(&done)), (3, 0));
}

#[gpui_kit::test]
fn rack_cables_from_a_spreadsheet_ask_once_and_come_back_from_our_own_list(cx: &mut TestAppContext) {
    use nexmap_model::{Device, DeviceType, Interface, Rack};
    let mut design = Document::new("One rack");
    let layer = design.layers.at(0).unwrap().id.clone();
    let rack = Rack::new("R1", 42);
    for (i, (name, kind)) in [("A", "SFP+"), ("B", "RJ45")].into_iter().enumerate() {
        let port = |n: usize| Interface { kind: Some(kind.into()), ..Interface::new(format!("p{n}")) };
        design.devices.insert(Device {
            name: name.into(),
            interfaces: (1..=4).map(port).collect(),
            rack_id: Some(rack.id.clone()),
            ru: Some(3 + 2 * i as i32),
            ..Device::new(DeviceType::Switch, 300. * i as f64, 0., layer.clone())
        });
    }
    design.racks.insert(rack);
    let (bench, cx) = open(cx, design.clone());
    let table = "from device,from port,to device,to port,length,label,colour\n\
        A,p1,B,p1,2 m,one,\nA,p2,B,p2,2 m,two,red\nA,p3,B,p3,2 m,three,\n";
    let modules =
        |d: &Document| d.devices.iter().flat_map(|d| &d.interfaces).filter(|p| p.module.is_some()).count();

    let view = bench.import(cx, Input::Text(table.into()));
    button(cx, "import-apply");
    assert_eq!(view.read_with(cx, |v, _| v.asks_for()), Some(3), "one question for all three");
    press(cx, "enter");
    let done = bench.design(cx);
    assert_eq!((done.rack_cables.len(), modules(&done)), (3, 3));
    let cable = |label: &str| done.rack_cables.iter().find(|c| c.label.as_deref() == Some(label)).unwrap();
    assert_eq!(cable("two").color, "#dc2626");
    assert_eq!(cable("one").color, "#2563eb", "the colour of copper");
    press(cx, "secondary-z");
    let undone = bench.design(cx);
    assert_eq!((undone.rack_cables.len(), modules(&undone)), (0, 0), "one step to undo");

    // Our own list of cables brings the same ones back.
    use nexmap_engine::LengthUnit;
    let list =
        nexmap_export::csv::cable_schedule(&done, nexmap_rack::schedules::Scope::All, LengthUnit::Metres);
    let list = String::from_utf8(list.bytes).unwrap();
    bench.import(cx, Input::Text(list));
    button(cx, "import-apply");
    press(cx, "enter");
    let back = bench.design(cx);
    let what = |d: &Document| {
        let mut out: Vec<_> = d
            .rack_cables
            .iter()
            .map(|c| (c.label.clone(), c.color.clone(), c.a_end.clone(), c.b_end.clone()))
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    };
    assert_eq!(what(&back), what(&done));
}

#[gpui_kit::test]
fn the_diagram_puts_a_module_in_and_opens_the_ports_of_a_device(cx: &mut TestAppContext) {
    use nexmap_model::{Device, DeviceType, Interface, Link};
    let mut design = Document::new("Two switches");
    let layer = design.layers.at(0).unwrap().id.clone();
    for (i, (name, kind)) in [("a", "SFP+"), ("b", "RJ45")].into_iter().enumerate() {
        design.devices.insert(Device {
            id: name.into(),
            name: name.into(),
            interfaces: vec![Interface { id: "p".into(), kind: Some(kind.into()), ..Interface::new("p1") }],
            ..Device::new(DeviceType::Switch, 300. * i as f64, 0., layer.clone())
        });
    }
    design.links.insert(Link {
        id: "ab".into(),
        source_iface_id: Some("p".into()),
        target_iface_id: Some("p".into()),
        ..Link::new("a".into(), "b".into(), layer)
    });
    let (bench, cx) = open(cx, design);
    let session = {
        let project = bench.shell.read_with(cx, |s, _| s.project().cloned()).unwrap();
        project.read_with(cx, |p, _| p.session.clone())
    };
    let module = |design: &Document| design.devices.get("a").unwrap().interfaces[0].module.clone();
    // The checks name it, and the panel beside the link puts it right.
    let finding = |design: &Document| {
        nexmap_engine::validate(design).iter().filter(|i| i.code == nexmap_engine::Code::PortBetween).count()
    };
    assert_eq!(finding(&bench.design(cx)), 1);
    session.update(cx, |s, cx| s.select(["ab".into()].into(), false, cx));
    settle(cx);
    click(cx, "link-way-copper-10g");
    let done = bench.design(cx);
    assert_eq!((module(&done).as_deref(), finding(&done)), (Some("10gbase-t"), 0));
    press(cx, "secondary-z");
    assert_eq!(module(&bench.design(cx)), None);

    session.update(cx, |s, cx| s.select(["a".into()].into(), false, cx));
    settle(cx);
    click(cx, "edit-ports");
    assert!(cx.debug_bounds("parts-done").is_some());
    press(cx, "escape");
    assert!(cx.debug_bounds("parts-done").is_none(), "escape closes it");
}

#[gpui_kit::test]
fn addresses_are_exported_as_the_screen_shows_them_until_it_is_said_otherwise(cx: &mut TestAppContext) {
    let address = office().devices.iter().find_map(|d| d.management_ip.clone()).unwrap();
    let (bench, cx) = open(cx, office());
    let view = |cx: &mut VisualTestContext| {
        press(cx, "secondary-e");
        let view = bench.exporting(cx);
        view.update(cx, |view, cx| view.set(cx, |c| c.picture = Picture::Svg));
        settle(cx);
        view
    };
    let drawn = |cx: &mut VisualTestContext, view: &Entity<ExportWindow>| {
        settle(cx);
        let file = view.read_with(cx, |v, _| v.file().cloned()).expect("a file");
        String::from_utf8(file.bytes.clone()).unwrap().contains(&format!(">{address}<"))
    };
    let one = view(cx);
    assert!(drawn(cx, &one), "the screen shows them");
    // Without names there is no place for them, and no switch to press.
    button(cx, "names");
    assert!(!drawn(cx, &one));
    click(cx, "addresses");
    assert!(!drawn(cx, &one));
    button(cx, "names");
    assert!(drawn(cx, &one), "it was not touched");
    button(cx, "addresses");
    assert!(!drawn(cx, &one));
    press(cx, "escape");
    // Now it is remembered, whatever the screen shows.
    let two = view(cx);
    assert!(!drawn(cx, &two));
    press(cx, "escape");
    let list = rusqlite::Connection::open(bench.folder.path().join("data/catalogue.sqlite")).unwrap();
    let kept: String =
        list.query_row("SELECT value FROM settings WHERE key = 'export'", [], |row| row.get(0)).unwrap();
    assert_eq!(kept, r#"{"addresses":false}"#);
}

/// An address is as good as a name, so it goes with them, whatever was chosen before.
#[gpui_kit::test]
fn a_page_without_names_has_addresses_only_if_they_are_switched_on_again(cx: &mut TestAppContext) {
    let address = office().devices.iter().find_map(|d| d.management_ip.clone()).unwrap();
    let (bench, cx) = open(cx, office());
    let page = |cx: &mut VisualTestContext| {
        press(cx, "secondary-e");
        let view = bench.choose(cx, Kind::Viewer);
        settle(cx);
        view
    };
    let tells = |cx: &mut VisualTestContext, view: &Entity<ExportWindow>| {
        settle(cx);
        let file = view.read_with(cx, |v, _| v.file().cloned()).expect("a file");
        String::from_utf8(file.bytes.clone()).unwrap().contains(&address)
    };
    let kept = || -> String {
        let list = rusqlite::Connection::open(bench.folder.path().join("data/catalogue.sqlite")).unwrap();
        list.query_row("SELECT value FROM settings WHERE key = 'export'", [], |row| row.get(0)).unwrap()
    };
    // As 0.7.4 leaves it: on, and remembered.
    let one = page(cx);
    button(cx, "addresses");
    button(cx, "addresses");
    assert!(tells(cx, &one));
    assert_eq!(kept(), r#"{"addresses":true}"#);
    button(cx, "names");
    assert!(!tells(cx, &one));
    button(cx, "addresses");
    assert!(tells(cx, &one), "somebody asked for them");
    button(cx, "names");
    assert!(tells(cx, &one));
    button(cx, "names");
    assert!(!tells(cx, &one), "off with the names each time");
    button(cx, "addresses");
    press(cx, "escape");
    // The names stay off the next time, and the addresses go with them again.
    let two = page(cx);
    assert!(!tells(cx, &two));
    button(cx, "names");
    assert!(tells(cx, &two));
    button(cx, "names");
    assert!(!tells(cx, &two));
    // With names it is as it was before, also if it was off.
    button(cx, "names");
    button(cx, "addresses");
    button(cx, "names");
    button(cx, "addresses");
    assert!(tells(cx, &two));
    button(cx, "names");
    assert!(!tells(cx, &two));
    settle(cx);
    assert_eq!(kept(), r#"{"addresses":false}"#);
}

/// What puts all names into a file is chosen for that file. A test version remembered it.
#[gpui_kit::test]
fn names_when_clicked_are_only_in_the_file_that_they_are_switched_on_for(cx: &mut TestAppContext) {
    let stored = serde_json::json!({ "addresses": true, "namesOnClick": true });
    let (bench, cx) = open_with(cx, office(), stored);
    let page = |cx: &mut VisualTestContext| {
        press(cx, "secondary-e");
        let view = bench.choose(cx, Kind::Viewer);
        settle(cx);
        view
    };
    let tells = |cx: &mut VisualTestContext, view: &Entity<ExportWindow>| {
        settle(cx);
        let file = view.read_with(cx, |v, _| v.file().cloned()).expect("a file");
        String::from_utf8(file.bytes.clone()).unwrap().contains("SW-1")
    };
    let one = page(cx);
    assert!(tells(cx, &one));
    button(cx, "names");
    assert!(!tells(cx, &one), "what was stored does not count");
    button(cx, "names-on-click");
    assert!(tells(cx, &one), "somebody asked for them");
    button(cx, "names");
    button(cx, "names");
    assert!(!tells(cx, &one), "off with the names each time");
    button(cx, "names-on-click");
    assert!(tells(cx, &one));
    press(cx, "escape");
    let two = page(cx);
    assert!(!tells(cx, &two), "off in a new window");
}

#[gpui_kit::test]
fn a_design_without_addresses_is_not_asked_about_them(cx: &mut TestAppContext) {
    let mut design = office();
    let ids: Vec<_> = design.devices.ids().cloned().collect();
    for id in ids {
        design.devices.update(id.as_str(), |d| d.management_ip = None);
    }
    let (_, cx) = open(cx, design);
    press(cx, "secondary-e");
    assert!(cx.debug_bounds("names").is_some() && cx.debug_bounds("addresses").is_none());
}

/// The list of a company with 250 devices in two buildings, and that of its cables.
fn company(bench: &Bench, cx: &mut VisualTestContext, file: &str, bytes: &[u8]) -> Entity<ImportWindow> {
    let path = bench.out(file);
    fs::write(&path, bytes).unwrap();
    bench.import(cx, Input::File(path))
}

const WORKBOOK: &[u8] = include_bytes!("../../import/tests/first/devices.xlsx");
const PATCHING: &[u8] = include_bytes!("../../import/tests/first/cables.csv");

#[gpui_kit::test]
fn a_workbook_and_its_cables_become_a_drawing_by_site(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, Document::new("Empty"));
    button(cx, "welcome-import");
    settle(cx);
    press(cx, "escape");
    let sites = |design: &Document| {
        let zones: Vec<_> = design.objects.iter().map(|o| o.bounds()).collect();
        assert_eq!(zones.len(), 2, "one for each building");
        for d in design.devices.iter() {
            let c = d.bounds().center();
            let inside = zones
                .iter()
                .filter(|z| (z.x..z.x + z.width).contains(&c.x) && (z.y..z.y + z.height).contains(&c.y));
            assert_eq!(inside.count(), 1, "{}", d.name);
        }
    };
    company(&bench, cx, "devices.xlsx", WORKBOOK);
    button(cx, "import-apply");
    let design = bench.design(cx);
    assert_eq!(design.devices.len(), 250);
    sites(&design);

    // Its cables name ports that are nowhere yet. One press takes them as links.
    let view = company(&bench, cx, "cables.csv", PATCHING);
    view.read_with(cx, |v, _| assert_eq!(v.review().unwrap().missing_ports, Some(248)));
    button(cx, "import-as-links");
    view.read_with(cx, |v, _| assert_eq!(v.review().unwrap().totals.links, 248));
    button(cx, "import-apply");
    let linked = bench.design(cx);
    assert_eq!(linked.links.len(), 248);
    sites(&linked);
    let y = |name: &str| linked.devices.iter().find(|d| d.name == name).unwrap().y;
    assert!(y("SW-HO-CORE") < y("PC-080"), "a switch stands over what hangs on it");
}

#[gpui_kit::test]
fn what_somebody_has_moved_stays_when_the_links_come(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, Document::new("Empty"));
    company(&bench, cx, "devices.xlsx", WORKBOOK);
    button(cx, "import-apply");
    bench.edit(cx, |design| {
        let id = design.devices.at(3).unwrap().id.clone();
        design.devices.update(id.as_str(), |d| d.x += 37.);
    });
    let before = bench.design(cx);
    company(&bench, cx, "cables.csv", PATCHING);
    button(cx, "import-as-links");
    button(cx, "import-apply");
    let after = bench.design(cx);
    assert_eq!((after.links.len(), &after.devices), (248, &before.devices));
}

#[gpui_kit::test]
fn the_ports_of_a_list_of_cables_are_made_in_one_press(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, Document::new("Empty"));
    company(&bench, cx, "devices.xlsx", WORKBOOK);
    button(cx, "import-apply");
    company(&bench, cx, "cables.csv", PATCHING);
    button(cx, "import-make-ports");
    button(cx, "import-apply");
    let design = bench.design(cx);
    assert_eq!(design.rack_cables.len(), 248);
    assert!(design.devices.iter().find(|d| d.name == "SW-HO-CORE").unwrap().interfaces.len() > 3);
}

/// What a version with a name had does not have to be ordered: in the racks, and in the file.
#[gpui_kit::test]
fn what_a_version_had_is_there_already(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, racked());
    let project = bench.project(cx);
    project.update(cx, |project, cx| project.keep_version("As found".into(), cx)).detach();
    settle(cx);
    bench.edit(cx, |d| {
        let mut more = d.devices.iter().find(|x| x.rack_id.is_some()).unwrap().clone();
        (more.id, more.name) = ("more".into(), "MORE".into());
        (more.vendor, more.model) = (Some("Harbour".into()), Some("H-1".into()));
        (more.rack_id, more.ru) = (None, None);
        d.devices.insert(more);
    });
    let shell = bench.shell.clone();
    cx.update(|window, cx| shell.update(cx, |s, cx| s.turn_to(Side::Racks, window, cx)));
    settle(cx);
    let command = nexmap_app::palette::commands::Command::named("rack::ShowMaterials").unwrap();
    cx.update(|window, cx| window.dispatch_action((command.action)(), cx));
    settle(cx);
    let racks = shell.read_with(cx, |s, _| s.racks()).unwrap();
    racks.update(cx, |v, cx| v.list_all_racks(cx));
    settle(cx);
    let to_order = |cx: &mut VisualTestContext| {
        let lines = racks.read_with(cx, |v, _| v.schedule_words());
        lines.into_iter().filter(|l| l.contains("H-1")).collect::<Vec<_>>()
    };
    assert_eq!(to_order(cx).len(), 1);
    // The newest version is offered, and nothing counts before somebody says so.
    assert_eq!(
        racks.read_with(cx, |v, _| v.list_says()).iter().filter(|w| w.contains("As found")).count(),
        0
    );
    button(cx, "rack-there-newest");
    let said = racks.read_with(cx, |v, _| v.list_says()).join(" ");
    assert!(said.contains("“As found”"), "{said}");
    assert!(to_order(cx)[0].contains(", 1, 1, 0, , "), "{:?}", to_order(cx));

    // The export goes on from the same choice.
    button(cx, "rack-schedule-export");
    let view = bench.exporting(cx);
    let file = |cx: &mut VisualTestContext| {
        view.read_with(cx, |v, _| String::from_utf8(v.file().unwrap().bytes.clone()).unwrap())
    };
    let text = file(cx);
    assert!(text.lines().next().unwrap().contains("there"), "{text}");
    assert!(cx.debug_bounds("there-already").is_some());
    view.update(cx, |v, cx| v.set(cx, |c| c.there = Default::default()));
    settle(cx);
    assert!(!file(cx).lines().next().unwrap().contains("there"));
}

/// An office where one thing has a price and one line of the parts list has stock and a note.
fn priced() -> Document {
    let mut design = racked();
    let id = design.devices.at(0).unwrap().id.clone();
    design.devices.update(id.as_str(), |d| d.price_usd = Some(4321.));
    let own = nexmap_rack::buying::add_line(&mut design, "Cage nuts");
    design.purchases.update(own.as_str(), |p| (p.have, p.note) = (Some(7.), Some("In the van".into())));
    design
}

/// A package is for others, so what things cost and what lies in stock stay out until somebody ticks it.
#[gpui_kit::test]
fn a_package_says_that_prices_and_stock_are_left_out(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, priced());
    for (ticked, name) in [(false, "Without.zip"), (true, "With.zip")] {
        press(cx, "secondary-e");
        let view = bench.choose(cx, Kind::Package);
        assert!(cx.debug_bounds("export-buying").is_some());
        assert!(cx.debug_bounds("buying-goes-along").is_none(), "no password, no warning");
        assert!(!view.read_with(cx, |v, _| v.choices().buying), "each package asks again");
        if ticked {
            button(cx, "keep-buying");
            assert!(view.read_with(cx, |v, _| v.choices().buying));
        }
        press(cx, "secondary-enter");
        if !cx.did_prompt_for_new_path() {
            press(cx, "secondary-enter");
        }
        bench.answer(cx, name);
        let project = unpack(&fs::read(bench.out(name)).unwrap(), "project.nexmap");
        let project = String::from_utf8(project).unwrap();
        assert!(project.contains("Cage nuts"));
        assert_eq!(["4321", "In the van"].map(|w| project.contains(w)), [ticked; 2]);
    }
    let design = bench.design(cx);
    assert_eq!((design.priced(), design.stocked()), (1, 1), "the project keeps them");
}

/// Nothing can be taken out of a project with a password, so that is said where it is switched off.
#[gpui_kit::test]
fn a_package_with_a_password_says_that_prices_go_along(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, priced());
    set_password(&bench, cx);
    press(cx, "secondary-e");
    bench.choose(cx, Kind::Package);
    settle(cx);
    assert!(cx.debug_bounds("buying-goes-along").is_some());
    press(cx, "secondary-enter");
    if !cx.did_prompt_for_new_path() {
        press(cx, "secondary-enter");
    }
    bench.answer(cx, "Sealed.zip");
    let package = fs::read(bench.out("Sealed.zip")).unwrap();
    let list = String::from_utf8(unpack(&package, "racks/bill-of-materials.csv")).unwrap();
    assert!(list.contains("Cage nuts"));
    assert!(!list.contains("4321") && !list.contains("In the van"), "{list}");
}
