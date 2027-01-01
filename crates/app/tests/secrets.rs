//! What comes in bulk is looked through first, and what looks like a password stays out unless
//! somebody ticks it. What a person types stays letter for letter. Exports say what they hold.

#![allow(clippy::unwrap_used)]

use std::{cell::RefCell, path::Path, rc::Rc, time::Duration};

use gpui_kit::{
    AppContext as _, ClipboardItem, Entity, TestAppContext, VisualTestContext, component::Root, px, size,
    test::TestWindowExt as _,
};
use nexmap_app::{
    editor::{self, Session},
    home, rack,
    running::{TypeIn, TypedView},
    shell::{self, Shell, Side, Then},
    store::Store,
    transfer::{self, Choices, Kind},
};
use nexmap_library::{Library, NewProject, NewTask, Places, ProjectDetails, Task, TaskState};
use nexmap_model::{Device, DeviceType, Document, Id, Service};
use serde_json::json;

/// What must be nowhere afterwards.
const MARK: &str = "hunter2";

struct Bench {
    shell: Entity<Shell>,
    session: Entity<Session>,
    store: Entity<Store>,
    project: Id,
    places: Places,
    _folder: tempfile::TempDir,
}

fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn wait(cx: &mut VisualTestContext, seconds: u64) {
    for _ in 0..seconds * 4 {
        cx.executor().advance_clock(Duration::from_millis(250));
        cx.run_until_parked();
    }
    settle(cx);
}

fn open(cx: &mut TestAppContext, design: Document) -> (Bench, &mut VisualTestContext) {
    let folder = tempfile::tempdir().unwrap();
    let places = Places { data: folder.path().join("data"), library: folder.path().join("designs") };
    let (mut library, _) = Library::open(places.clone()).unwrap();
    library.set_setting("profile", &json!({ "look": "dark", "name": "Robin", "place": "office" })).unwrap();
    library.set_setting("updates", &json!({ "ran": env!("CARGO_PKG_VERSION") })).unwrap();
    let project = library.create_project(design, &NewProject::default()).unwrap().project.id().clone();
    drop(library);
    let at = places.clone();
    let store = cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::theme::init(gpui_kit::component::ThemeMode::Dark, cx);
        cx.set_reduce_motion(true);
        editor::init(cx);
        home::init(cx);
        rack::init(cx);
        shell::init(cx);
        transfer::init(cx);
        Store::init(at, cx).unwrap()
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
    let id = project.clone();
    shell.update_in(cx, |shell, window, cx| shell.open_project(id, Then::Show, window, cx));
    settle(cx);
    settle(cx);
    let session = shell.read_with(cx, |shell, _| shell.project().cloned()).unwrap();
    let session = session.read_with(cx, |p, _| p.session.clone());
    (Bench { shell, session, store, project, places, _folder: folder }, cx)
}

fn design() -> Document {
    let mut document = Document::new("Lab");
    let layer = document.layers.at(0).unwrap().id.clone();
    let own = Device { name: "dock".into(), ..Device::new(DeviceType::Server, 0., 0., layer) };
    document.devices.insert(own);
    document.services.insert(Service::new("Films"));
    document
}

fn files(at: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(at).into_iter().flatten().flatten() {
        if entry.path().is_dir() { files(&entry.path(), out) } else { out.push(entry.path()) }
    }
}

impl Bench {
    fn edit(&self, cx: &mut VisualTestContext, edit: impl FnOnce(&mut Document)) {
        self.session.update(cx, |s, cx| s.edit("Change", cx, edit));
        settle(cx);
    }

    /// Saves, and looks through all that is on disk, every version, and every export.
    fn is_clean(&self, cx: &mut VisualTestContext, way: &str) {
        wait(cx, 8);
        let document = self.session.read_with(cx, |s, _| s.document().clone());
        let text = nexmap_model::to_json(&document).unwrap();
        assert!(!text.contains(MARK), "{way}: in the design\n{text}");
        for kind in transfer::Kind::all() {
            if let Ok(made) = transfer::make(&document, kind) {
                let bytes = String::from_utf8_lossy(&made.bytes);
                assert!(!bytes.contains(MARK), "{way}: in the export {kind:?}");
            }
        }
        let versions = self.store.read_with(cx, |store, _| {
            store.now(|l| {
                l.versions(&self.project)?
                    .iter()
                    .map(|v| l.load_version(&self.project, &v.id))
                    .collect::<Result<Vec<_>, _>>()
            })
        });
        for version in versions.unwrap() {
            assert!(!nexmap_model::to_json(&version).unwrap().contains(MARK), "{way}: in a version");
        }
        let mut all = Vec::new();
        files(&self.places.data, &mut all);
        files(&self.places.library, &mut all);
        assert!(all.len() > 1);
        for file in all {
            let bytes = std::fs::read(&file).unwrap_or_default();
            assert!(!bytes.windows(MARK.len()).any(|w| w == MARK.as_bytes()), "{way}: in {}", file.display());
        }
    }
}

const COMPOSE: &str = "version: \"3.8\"\nservices:\n  names:\n    image: pihole/pihole\n    environment:\n      WEBPASSWORD: hunter2\n  db:\n    image: postgres:16\n    environment:\n      POSTGRES_PASSWORD: hunter2\n";

#[gpui_kit::test]
fn a_compose_file_pasted_into_the_list_goes_to_what_reads_it(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, design());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    bench.shell.update_in(cx, |s, window, cx| s.type_in(&TypeIn, window, cx));
    settle(cx);
    cx.write_to_clipboard(ClipboardItem::new_string(format!("my stack\n{COMPOSE}")));
    cx.simulate_keystrokes("secondary-v");
    wait(cx, 1);
    assert!(cx.debug_bounds("compose-add").is_some(), "it has a window of its own");
    let at = cx.debug_bounds("compose-add").unwrap().center();
    cx.simulate_click(at, Default::default());
    settle(cx);
    let names: Vec<String> =
        bench.session.read_with(cx, |s, _| s.document().services.iter().map(|s| s.name.clone()).collect());
    assert_eq!(names, ["Films", "names", "db"], "the services, and nothing else");
    assert_eq!(bench.session.read_with(cx, |s, _| s.document().devices.len()), 1);
    bench.is_clean(cx, "Compose");
    // Neither is it there the next time.
    bench.shell.update_in(cx, |s, window, cx| s.type_in(&TypeIn, window, cx));
    settle(cx);
    assert!(cx.debug_bounds("typing-example").is_some(), "the field is empty");
}

#[gpui_kit::test]
fn a_list_with_a_password_in_it_leaves_that_out(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, design());
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    bench.shell.update_in(cx, |s, window, cx| s.type_in(&TypeIn, window, cx));
    settle(cx);
    let list = "router 192.0.2.1: router, password: hunter2\nWi-Fi key: hunter2\nWEBPASSWORD: hunter2\nbox: server, upstairs\n  token=hunter2\ncam: camera, rtsp://admin:hunter2@192.0.2.8/";
    cx.write_to_clipboard(ClipboardItem::new_string(list.into()));
    cx.simulate_keystrokes("secondary-v");
    wait(cx, 1);
    cx.simulate_keystrokes("secondary-enter");
    settle(cx);
    let names: Vec<String> =
        bench.session.read_with(cx, |s, _| s.document().devices.iter().map(|d| d.name.clone()).collect());
    assert_eq!(names, ["dock", "router", "box", "cam"]);
    bench.is_clean(cx, "the list");
}

/// Opens the list with this pasted into it.
fn typing(bench: &Bench, cx: &mut VisualTestContext, list: &str) -> Entity<TypedView> {
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    bench.shell.update_in(cx, |s, window, cx| s.type_in(&TypeIn, window, cx));
    settle(cx);
    cx.write_to_clipboard(ClipboardItem::new_string(list.into()));
    cx.simulate_keystrokes("secondary-v");
    wait(cx, 1);
    bench.shell.read_with(cx, |s, _| s.on_top::<TypedView>()).expect("the window")
}

fn click(cx: &mut VisualTestContext, name: &'static str) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("no {name}")).center();
    cx.simulate_click(at, Default::default());
    settle(cx);
}

/// A column of passwords, a line of a command, and one that somebody wants to keep.
#[gpui_kit::test]
fn each_line_left_out_of_a_list_is_named_and_can_be_kept(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, design());
    let list = "Name\tIP\tType\tPassword\nnas\t192.0.2.5\tNAS\thunter2\ncam\t192.0.2.6\tcamera\thunter2b";
    let view = typing(&bench, cx, list);
    let words: Vec<String> =
        view.read_with(cx, |v, _| v.withheld().iter().map(|r| r.words.to_string()).collect());
    assert_eq!(words, ["Line 2, Password: …", "Line 3, Password: …"]);
    click(cx, "secret-row-1");
    wait(cx, 1);
    assert_eq!(
        view.read_with(cx, |v, _| v.withheld().iter().map(|r| r.keep).collect::<Vec<_>>()),
        [false, true]
    );
    click(cx, "typing-add");
    let text = bench.session.read_with(cx, |s, _| nexmap_model::to_json(s.document()).unwrap());
    assert!(text.contains("nas") && text.contains("cam") && text.contains("192.0.2.6"));
    assert!(text.contains("hunter2b") && !text.contains("hunter2\""), "only the one that was ticked");
}

const ORDINARY: &str = include_str!("../../model/tests/secrets/ordinary.txt");

/// Tasks, details of projects and notes are the person's own, whatever they say.
#[gpui_kit::test]
fn what_somebody_types_stays_letter_for_letter(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, design());
    let id = bench.project.clone();
    let mut lines: Vec<String> = ORDINARY.lines().map(|l| l.replace('¦', "").trim().to_owned()).collect();
    lines.extend(["Renew it, password: hunter2".into(), "DB_PASSWORD=hunter2".into()]);
    let own = lines.clone();
    let done = bench.store.read_with(cx, |store, _| {
        store.now(|l| {
            for line in &own {
                let new = NewTask { title: line.clone(), notes: line.clone(), ..NewTask::default() };
                let made = l.add_task(&id, &new)?;
                let task = l.tasks(&id)?.into_iter().find(|t| t.id == made).unwrap();
                assert_eq!((&task.title, &task.notes), (line, line));
                // Ticked, and called something else and back.
                let done = Task { state: TaskState::Done, ..task.clone() };
                l.change_task(&task, &done)?;
                let of = ProjectDetails {
                    notes: Some(line.clone()),
                    client: Some(line.clone()),
                    ..ProjectDetails::default()
                };
                l.set_details(&id, &of)?;
                let now = l.project(&id)?;
                assert_eq!((now.notes.as_ref(), now.client.as_ref()), (Some(line), Some(line)));
            }
            let kept: Vec<String> = l.tasks(&id)?.into_iter().map(|t| t.title).collect();
            assert!(kept == own && kept.len() > 380);
            Ok(())
        })
    });
    done.unwrap();
    settle(cx);
    for line in &lines {
        bench.edit(cx, |d| {
            let id = d.devices.at(0).unwrap().id.clone();
            d.devices.update(id.as_str(), |own| own.notes = Some(line.clone()));
        });
        let now = bench.session.read_with(cx, |s, _| s.document().devices.at(0).unwrap().notes.clone());
        assert_eq!(now.as_ref(), Some(line));
    }
    // What is copied is what is there.
    bench.edit(cx, |d| {
        let id = d.devices.at(0).unwrap().id.clone();
        d.devices.update(id.as_str(), |own| own.notes = Some(lines.join("\n")));
    });
    bench.session.update(cx, |s, cx| {
        let id = s.document().devices.at(0).unwrap().id.clone();
        s.select([id].into(), false, cx);
        assert!(s.copy(cx) && s.paste(None, None, cx));
    });
    let copied = bench.session.read_with(cx, |s, _| s.document().devices.at(1).unwrap().notes.clone());
    assert_eq!(copied, Some(lines.join("\n")));
    // And so is what is on disk.
    cx.simulate_keystrokes("secondary-s");
    wait(cx, 8);
    let path = bench.store.read_with(cx, |store, _| store.now(|l| l.project(&bench.project))).unwrap().path;
    let saved = nexmap_model::load(&std::fs::read(path).unwrap()).unwrap().document;
    assert_eq!(saved.devices.at(0).unwrap().notes, Some(lines.join("\n")));
}

/// A quiet line, once the field is left, and one press to take it out.
#[gpui_kit::test]
fn a_note_that_holds_one_says_so_when_it_is_left(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, design());
    let note = |cx: &mut VisualTestContext| {
        bench.session.read_with(cx, |s, _| s.document().project.description.clone())
    };
    // A window in the background has no field that is left.
    cx.update(|window, _| window.activate_window());
    settle(cx);
    click(cx, "field-Description");
    cx.simulate_input("Upstairs\npassword: hunter2");
    settle(cx);
    assert!(cx.debug_bounds("secret-hint").is_none(), "not while somebody types");
    cx.simulate_click(gpui_kit::point(px(700.), px(300.)), Default::default());
    settle(cx);
    assert_eq!(note(cx), "Upstairs\npassword: hunter2", "nothing is cut");
    assert!(cx.debug_bounds("secret-hint").is_some());
    click(cx, "secret-take-out");
    assert_eq!(note(cx), "Upstairs");
    assert!(cx.debug_bounds("secret-hint").is_none());
    cx.simulate_keystrokes("secondary-z");
    settle(cx);
    assert_eq!(note(cx), "Upstairs\npassword: hunter2");
}

/// What somebody pastes into a note of theirs goes in, all of it, and is only remarked on.
/// A note on the drawing has the button beside the drawing, and says so as soon as it is left.
#[gpui_kit::test]
fn a_note_on_the_drawing_says_so_too(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, design());
    let said = Rc::new(RefCell::new(Vec::new()));
    let _heard = cx.update(|_, cx| {
        let said = said.clone();
        cx.subscribe(&bench.session, move |_, event: &editor::Event, _| {
            if let editor::Event::Notice(notice) = event {
                said.borrow_mut().push(notice.text.to_string());
            }
        })
    });
    type Way = (&'static str, fn(&mut VisualTestContext));
    let ways: [Way; 3] = [
        ("typed, and Escape", |cx| {
            cx.simulate_input("password: hunter2");
            cx.simulate_keystrokes("escape");
        }),
        ("typed, and a click beside it", |cx| {
            cx.simulate_input("nas password: hunter2");
            cx.simulate_click(gpui_kit::point(px(420.), px(700.)), Default::default());
        }),
        ("pasted", |cx| {
            cx.write_to_clipboard(ClipboardItem::new_string("Upstairs\nrouter pw hunter2\n".into()));
            cx.simulate_keystrokes("secondary-v");
            cx.simulate_keystrokes("escape");
        }),
    ];
    for (way, write) in ways {
        said.borrow_mut().clear();
        let before: Vec<Id> =
            bench.session.read_with(cx, |s, _| s.document().objects.ids().cloned().collect());
        let at = gpui_kit::point(px(650.), px(300.));
        cx.simulate_mouse_move(at, None, Default::default());
        cx.simulate_keystrokes("t");
        cx.simulate_click(at, Default::default());
        settle(cx);
        write(cx);
        settle(cx);
        assert!(said.borrow().iter().any(|t| t.contains("looks like a password")), "{way}: {said:?}");
        let made = bench.session.read_with(cx, |s, _| {
            s.document().objects.ids().find(|id| !before.contains(id)).cloned().expect("a note")
        });
        // Chosen again it still says so, beside the drawing.
        bench.session.update(cx, |s, cx| s.select([made.clone()].into(), false, cx));
        settle(cx);
        assert!(cx.debug_bounds("secret-hint").is_some(), "{way}: nothing beside the note");
        bench.session.update(cx, |s, cx| s.select(Default::default(), false, cx));
        bench.edit(cx, |d| {
            d.objects.remove(made.as_str());
        });
    }
}

/// Whichever way a note is left, it is said, and once it was seen and gone back to it is not.
#[gpui_kit::test]
fn every_way_out_of_a_note_says_so(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, design());
    let other = bench.store.update(cx, |store, _| {
        store.now(|l| {
            Ok(l.create_project(Document::new("Other"), &NewProject::default())?.project.id().clone())
        })
    });
    let other = other.unwrap();
    cx.update(|window, _| window.activate_window());
    settle(cx);
    let choose = |cx: &mut VisualTestContext, id: Option<&Id>| {
        let session = bench.shell.read_with(cx, |s, cx| s.project().unwrap().read(cx).session.clone());
        session.update(cx, |s, cx| s.select(id.into_iter().cloned().collect(), false, cx));
        settle(cx);
    };
    for way in ["panel", "Tab", "Ctrl+S", "library", "another project", "Escape", "closing"] {
        let session = bench.shell.read_with(cx, |s, cx| s.project().unwrap().read(cx).session.clone());
        let said = Rc::new(RefCell::new(0));
        let _heard = cx.update(|_, cx| {
            let said = said.clone();
            cx.subscribe(&session, move |_, event: &editor::Event, _| {
                if let editor::Event::Notice(notice) = event {
                    *said.borrow_mut() += usize::from(notice.text.contains("looks like a password"));
                }
            })
        });
        let at = gpui_kit::point(px(650.), px(300.));
        cx.simulate_mouse_move(at, None, Default::default());
        cx.simulate_keystrokes("t");
        cx.simulate_click(at, Default::default());
        settle(cx);
        cx.simulate_input(&format!("{} password: hunter2", way.replace(' ', "")));
        settle(cx);
        let ids: Vec<Id> = session.read_with(cx, |s, _| s.document().objects.ids().cloned().collect());
        let note = ids.last().unwrap().clone();
        match way {
            "panel" => cx.simulate_click(gpui_kit::point(px(1330.), px(250.)), Default::default()),
            "Tab" => cx.simulate_keystrokes("tab"),
            "Ctrl+S" => cx.simulate_keystrokes("secondary-s"),
            "library" => cx.simulate_keystrokes("secondary-shift-h"),
            "another project" => {
                let id = other.clone();
                bench.shell.update_in(cx, |s, window, cx| s.open_project(id, Then::Show, window, cx));
            }
            "closing" => {
                // Its window goes, and with it what this could look at.
                cx.simulate_close();
                assert_eq!(*said.borrow(), 1, "{way}: said once");
                return;
            }
            _ => cx.simulate_keystrokes("escape"),
        }
        settle(cx);
        settle(cx);
        assert_eq!(*said.borrow(), 1, "{way}: said once");
        if ["library", "another project"].contains(&way) {
            let id = bench.project.clone();
            bench.shell.update_in(cx, |s, window, cx| s.open_project(id, Then::Show, window, cx));
            settle(cx);
            settle(cx);
        }
        choose(cx, None);
        choose(cx, Some(&note));
        assert!(cx.debug_bounds("secret-hint").is_some(), "{way}: nothing beside the note");
        // Gone back to and left again: it was seen.
        click(cx, "writer-Text");
        cx.simulate_keystrokes("escape");
        settle(cx);
        assert!(cx.debug_bounds("secret-hint").is_none(), "{way}: once is enough");
        let session = bench.shell.read_with(cx, |s, cx| s.project().unwrap().read(cx).session.clone());
        session.update(cx, |s, cx| {
            s.edit("Clean", cx, |d| {
                d.objects.remove(note.as_str());
            })
        });
        settle(cx);
    }
}

/// A note takes all of a paste or none of it, and says so.
#[gpui_kit::test]
fn a_paste_too_long_for_a_note_is_refused_whole(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, design());
    cx.update(|window, _| window.activate_window());
    let said = Rc::new(RefCell::new(String::new()));
    let _heard = cx.update(|_, cx| {
        let said = said.clone();
        cx.subscribe(&bench.session, move |_, event: &editor::Event, _| {
            if let editor::Event::Notice(notice) = event {
                *said.borrow_mut() = notice.text.to_string();
            }
        })
    });
    let at = gpui_kit::point(px(650.), px(300.));
    for (lines, all) in [(2_000, true), (20_000, false)] {
        cx.simulate_mouse_move(at, None, Default::default());
        cx.simulate_keystrokes("t");
        cx.simulate_click(at, Default::default());
        settle(cx);
        cx.simulate_input("Before ");
        let long = "a line of words\n".repeat(lines);
        cx.write_to_clipboard(ClipboardItem::new_string(long.clone()));
        cx.simulate_keystrokes("secondary-v");
        cx.simulate_input("after");
        cx.simulate_keystrokes("escape");
        settle(cx);
        let text = bench.session.read_with(cx, |s, _| {
            nexmap_model::to_json(s.document()).unwrap().matches("a line of words").count()
        });
        assert_eq!(text, if all { lines } else { 0 });
        assert_eq!(said.borrow().contains("nothing was pasted"), !all);
        assert!(
            bench
                .session
                .read_with(cx, |s, _| nexmap_model::to_json(s.document()).unwrap().contains("Before"))
        );
        bench.edit(cx, |d| d.objects.retain(|_| false));
    }
}

#[gpui_kit::test]
fn a_paste_into_a_note_is_never_cut(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, design());
    let note = |cx: &mut VisualTestContext| {
        bench.session.read_with(cx, |s, _| s.document().project.description.clone())
    };
    let text = "The stack\nDB_PASSWORD=hunter2\nredis-server --requirepass hunter3x\nruns on dock";
    cx.write_to_clipboard(ClipboardItem::new_string(text.into()));
    cx.update(|window, _| window.activate_window());
    settle(cx);
    click(cx, "field-Description");
    cx.simulate_keystrokes("secondary-v");
    settle(cx);
    assert_eq!(note(cx), text);
    assert!(cx.debug_bounds("secret-hint").is_none());
    cx.simulate_input(", since May");
    let text = format!("{text}, since May");
    cx.simulate_click(gpui_kit::point(px(700.), px(300.)), Default::default());
    settle(cx);
    assert_eq!(note(cx), text);
    click(cx, "secret-take-out");
    assert_eq!(note(cx), "The stack\nredis-server\nruns on dock, since May");
    cx.simulate_keystrokes("secondary-z");
    settle(cx);
    assert_eq!(note(cx), text, "one step, and nothing that was typed is lost");
}

/// Everything that a file holds, unpacked where it is packed.
fn unpacked(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    if bytes.starts_with(b"PK") {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        for i in 0..zip.len() {
            let mut one = Vec::new();
            std::io::Read::read_to_end(&mut zip.by_index(i).unwrap(), &mut one).unwrap();
            out.extend(unpacked(&one));
        }
    }
    out
}

/// A marked password in every text that a design can hold, by the lists that the model itself
/// reads files with. No export has any of them, and one that is new is in it by itself.
#[test]
fn no_text_of_a_design_is_missed_by_an_export() {
    let mut whole = serde_json::to_value(nexmap_running::sizes::lab()).unwrap();
    let mut marks = 0;
    let own = |list: &str| -> serde_json::Value {
        let start =
            json!({ "id": format!("new-{list}"), "name": "x", "x": 0, "y": 0, "width": 9, "height": 9 });
        match list {
            "objects" => {
                json!({ "id": "o", "kind": "text", "x": 0, "y": 0, "width": 9, "height": 9, "blocks": [
                { "kind": "paragraph", "spans": [{ "text": "Wi-Fi password: " }, { "text": "Zq7markB" }] },
                { "kind": "code", "text": "DB_PASSWORD=Zq7markC" }] })
            }
            "rackCables" => json!({ "id": "c", "aEnd": { "deviceId": "a", "ifaceId": "1" },
                "bEnd": { "deviceId": "b", "ifaceId": "2" }, "color": "#112233" }),
            "customRules" => {
                json!({ "id": "r", "kind": "min-links", "fromRole": "access", "toRole": "core" })
            }
            _ => start,
        }
    };
    let mut fields: Vec<(&str, &str)> = nexmap_model::text_fields();
    // What only names something else holds no words.
    fields.retain(|(table, _)| *table != "rackCables/end");
    let names: Vec<(&str, &str)> = fields.clone();
    for (table, field) in fields {
        marks += 1;
        let value = json!(format!("password: Zq7mark{marks}x"));
        let (list, inner) = table.split_once('/').unwrap_or((table, ""));
        let list = match list {
            "mayReach" => "vlans",
            other => other,
        };
        if list == "project" || list == "logo" {
            let project = whole["project"].as_object_mut().unwrap();
            if list == "logo" {
                project.insert("logo".into(), json!({ field: value }));
            } else {
                project.insert(field.into(), value);
            }
            continue;
        }
        let all = whole.as_object_mut().unwrap().entry(list).or_insert_with(|| json!([]));
        if all.as_array().unwrap().is_empty() || list == "objects" {
            all.as_array_mut().unwrap().push(own(list));
        }
        let at = if list == "objects" { all.as_array().unwrap().len() - 1 } else { 0 };
        let entity = all.as_array_mut().unwrap()[at].as_object_mut().unwrap();
        let inner = if table == "mayReach" { "mayReach" } else { inner };
        match inner {
            "" => drop(entity.insert(field.into(), value)),
            "text" => drop(entity.insert(field.into(), value)),
            "shape" => {
                entity.insert("kind".into(), json!("shape"));
                entity.insert("shape".into(), json!("rect"));
                entity.insert(field.into(), value);
            }
            "image" => {}
            inner => {
                let parts = entity.entry(inner).or_insert_with(|| json!([])).as_array_mut().unwrap();
                if parts.is_empty() {
                    parts.push(json!({ "id": format!("p-{inner}"), "kind": "vlan", "name": "x", "port": 1 }));
                }
                parts[0].as_object_mut().unwrap().insert(field.into(), value);
            }
        }
    }
    // What a newer NexMap or somebody else has put there.
    whole["assets"] = json!([{ "id": "x", "kind": "file", "name": "password: Zq7markD" }]);
    whole["customFields"] = json!([{ "name": "x", "value": "password: Zq7markE" }]);
    whole["someday"] = json!({ "notes": "password: Zq7markF" });
    let loaded = nexmap_model::load(whole.to_string().as_bytes()).unwrap();
    let text = nexmap_model::to_json(&loaded.document).unwrap();
    let taken = |n: &usize| text.contains(&format!("Zq7mark{n}x"));
    let missing: Vec<_> = (1..=marks).filter(|n| !taken(n)).map(|n| names[n - 1]).collect();
    // Those are words of the program: it takes no others for them.
    assert!(marks > 90 && missing == [("devices", "type")], "the model did not take {missing:?} of {marks}");
    assert!(text.contains("Zq7markB") && text.contains("Zq7markC"));
    let mut seen = 0;
    for kind in Kind::all() {
        for leaves in [true, false] {
            let choices = Choices { kind, keep_secrets: !leaves, ..Choices::default() };
            let Ok(made) = transfer::make_as(&loaded.document, &choices) else { continue };
            let bytes = String::from_utf8_lossy(&unpacked(&made.bytes)).into_owned();
            let at = bytes.find("Zq7mark").map(|i| {
                let from = (0..=i).rev().find(|j| i - j >= 90 && bytes.is_char_boundary(*j)).unwrap_or(0);
                bytes[from..i + 9].to_owned()
            });
            if leaves {
                assert_eq!(at, None, "{kind:?}");
            }
            seen += usize::from(at.is_some());
        }
    }
    assert!(seen >= 5, "and they are there when they are not left out");
}

/// Every kind of file, the ones for one's own use too. Whether one can hold a note at all is what
/// the notice in the window goes by.
#[test]
fn no_kind_of_file_has_a_password_in_it_unless_somebody_keeps_it() {
    for line in ["password: {}", "Old onepw: {}", "Sparesnmp-server community {} RO"] {
        is_in_no_file(&line.replace("{}", MARK));
    }
}

fn is_in_no_file(text: &str) {
    let mut whole = nexmap_running::examples::office();
    let mark = Some(text.to_owned());
    for id in whole.devices.ids().cloned().collect::<Vec<_>>() {
        whole.devices.update(id.as_str(), |d| {
            d.notes = mark.clone();
            d.interfaces.iter_mut().for_each(|p| p.notes = mark.clone());
        });
    }
    for id in whole.services.ids().cloned().collect::<Vec<_>>() {
        whole.services.update(id.as_str(), |s| s.notes = mark.clone());
    }
    for id in whole.people.ids().cloned().collect::<Vec<_>>() {
        whole.people.update(id.as_str(), |p| p.notes = mark.clone());
    }
    for id in whole.racks.ids().cloned().collect::<Vec<_>>() {
        whole.racks.update(id.as_str(), |r| r.notes = mark.clone());
    }
    whole.project.description = text.into();
    let holds = |kind, keep_secrets| {
        let choices = Choices {
            kind,
            keep_secrets,
            picture: transfer::Picture::Svg,
            rack_picture: transfer::RackPicture::Svg,
            ..Choices::default()
        };
        let made = transfer::make_as(&whole, &choices).ok()?;
        Some(String::from_utf8_lossy(&unpacked(&made.bytes)).contains(MARK))
    };
    let mut kept = Vec::new();
    for kind in Kind::all() {
        assert!(Choices { kind, ..Choices::default() }.leaves_secrets(), "{kind:?}");
        assert_ne!(holds(kind, false), Some(true), "{kind:?}");
        if holds(kind, true) == Some(true) {
            kept.push(kind);
            assert!(kind.holds_notes(), "{kind:?}: the window has to say so");
        }
    }
    assert!(!Kind::Links.holds_notes() && !Kind::PowerCords.holds_notes(), "nothing to warn of");
    for kind in [Kind::Inventory, Kind::Documentation, Kind::TypedList, Kind::Package] {
        assert!(kept.contains(&kind), "{kind:?} of {kept:?}");
    }
}

/// What goes to others leaves them out, and says so. The project stays as it is.
#[gpui_kit::test]
fn an_export_says_what_it_holds(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, design());
    bench.edit(cx, |d| {
        let id = d.devices.at(0).unwrap().id.clone();
        d.devices.update(id.as_str(), |own| own.notes = Some("Upstairs\npassword: hunter2".into()));
        d.project.description = "Password: ask Robin".into();
    });
    let document = bench.session.read_with(cx, |s, _| s.document().clone());
    let holds = |choices: &Choices| {
        let made = transfer::make_as(&document, choices).unwrap();
        String::from_utf8_lossy(&made.bytes).contains(MARK)
    };
    for kind in [Kind::Viewer, Kind::Documentation] {
        assert!(!holds(&Choices { kind, ..Choices::default() }), "{kind:?}");
    }
    let whole = Choices { kind: Kind::Documentation, keep_secrets: true, ..Choices::default() };
    assert!(holds(&whole), "it is up to the person");
    let list = Choices { kind: Kind::Inventory, ..Choices::default() };
    assert!(!holds(&list) && holds(&Choices { keep_secrets: true, ..list }));
    // Every file of a package, the lists and the project in it too.
    let package = Choices { kind: Kind::Package, scale: 1, ..Choices::default() };
    let with = |choices: &Choices| {
        let made = transfer::make_as(&document, choices).unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(made.bytes)).unwrap();
        let mut out = Vec::new();
        for i in 0..zip.len() {
            let (mut file, mut bytes) = (zip.by_index(i).unwrap(), Vec::new());
            std::io::Read::read_to_end(&mut file, &mut bytes).unwrap();
            if String::from_utf8_lossy(&bytes).contains(MARK) {
                out.push(file.name().unwrap().to_string());
            }
        }
        out
    };
    assert_eq!(with(&package), Vec::<String>::new());
    let kept = with(&Choices { keep_secrets: true, ..package });
    for name in ["project.nexmap", "inventory.csv", "documentation.html"] {
        assert!(kept.iter().any(|n| n == name), "{name} of {kept:?}");
    }
    cx.update(|window, cx| window.dispatch_action(Box::new(nexmap_app::editor::Export), cx));
    settle(cx);
    settle(cx);
    // A picture has no notes in it, so there is nothing to say.
    assert!(cx.debug_bounds("export-secrets").is_none());
    let transfer = bench.shell.read_with(cx, |s, _| s.transfer().clone());
    let view = transfer.read_with(cx, |t, _| t.export_window().cloned()).unwrap();
    for kind in [Kind::Sheet, Kind::InstallPacket, Kind::TypedList, Kind::Documentation] {
        view.update(cx, |view, cx| view.choose(kind, cx));
        settle(cx);
        assert!(cx.debug_bounds("export-secrets").is_some(), "{kind:?}");
        assert!(view.read_with(cx, |v, _| v.choices().leaves_secrets()), "{kind:?}");
    }
    assert_eq!(bench.session.read_with(cx, |s, _| s.document().clone()), document);
}

/// The Sheet and Lifelines show what there is, whichever layers are in view.
#[gpui_kit::test]
fn what_is_on_a_hidden_layer_and_in_the_file_is_said(cx: &mut TestAppContext) {
    let mut home = nexmap_running::examples::home();
    let host = home.services.iter().find_map(|s| s.runs_on.first()?.id.clone()).unwrap();
    let mut layer = nexmap_model::Layer::new("Not for others", 9.);
    layer.visible = false;
    home.devices.update(host.as_str(), |d| d.layer_id = layer.id.clone());
    home.layers.insert(layer);
    let (bench, cx) = open(cx, home);
    cx.update(|window, cx| window.dispatch_action(Box::new(nexmap_app::editor::Export), cx));
    wait(cx, 1);
    let transfer = bench.shell.read_with(cx, |s, _| s.transfer().clone());
    let view = transfer.read_with(cx, |t, _| t.export_window().cloned()).unwrap();
    for (kind, says) in [(Kind::Sheet, true), (Kind::Plan, true), (Kind::Inventory, false)] {
        view.update(cx, |view, cx| view.choose(kind, cx));
        settle(cx);
        assert_eq!(cx.debug_bounds("export-hidden-gear").is_some(), says, "{kind:?}");
    }
    // Shown again, there is nothing to say.
    bench.edit(cx, |d| {
        let ids: Vec<_> = d.layers.ids().cloned().collect();
        for id in &ids {
            d.layers.update(id.as_str(), |l| l.visible = true);
        }
    });
    bench.session.read_with(cx, |s, _| {
        assert_eq!(Choices::hidden_gear(Kind::Sheet, s.document()), 0);
    });
}

/// What is typed in the export window itself is looked at as well: while it is typed, once it is
/// written, and again before there is a file.
#[gpui_kit::test]
fn what_is_typed_while_exporting_is_looked_through_before_the_file_is_written(cx: &mut TestAppContext) {
    let field = format!("{}88", "Tulpenfeld");
    for (words, secret) in
        [(format!("admin / {field}"), field.as_str()), (format!("Router password: {MARK}"), MARK)]
    {
        let mut home = nexmap_running::examples::home();
        for id in home.devices.ids().cloned().collect::<Vec<_>>() {
            home.devices.update(id.as_str(), |d| d.notes = None);
        }
        let (bench, cx) = open(cx, home);
        bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
        settle(cx);
        cx.simulate_keystrokes("secondary-shift-2");
        settle(cx);
        cx.update(|window, cx| window.dispatch_action(Box::new(nexmap_app::editor::Export), cx));
        wait(cx, 1);
        assert!(cx.debug_bounds("export-secrets").is_none());
        click(cx, "export-help");
        cx.simulate_input("Call Marie, 555 0100");
        settle(cx);
        assert!(cx.debug_bounds("export-help-secret").is_none(), "a telephone number is none");
        cx.simulate_keystrokes("secondary-a");
        cx.simulate_input(&words);
        settle(cx);
        assert!(cx.debug_bounds("export-help-secret").is_some(), "said while it is typed");
        // Written and exported in one go.
        let transfer = bench.shell.read_with(cx, |s, _| s.transfer().clone());
        let view = transfer.read_with(cx, |t, _| t.export_window().cloned()).unwrap();
        cx.update(|window, cx| {
            window.dispatch_keystroke(gpui_kit::Keystroke::parse("enter").unwrap(), cx);
        });
        view.update(cx, |view, cx| view.save(cx));
        wait(cx, 1);
        assert!(!cx.did_prompt_for_new_path(), "nobody has seen the warning yet");
        assert!(cx.debug_bounds("export-held").is_some(), "it says that nothing is saved yet");
        assert!(cx.debug_bounds("export-secrets").is_some());
        assert!(cx.debug_bounds("export-help-secret").is_some());
        let holds = |cx: &mut VisualTestContext| {
            let choices = view.read_with(cx, |v, _| v.choices().clone());
            let document = bench.session.read_with(cx, |s, _| s.document().clone());
            let page = Choices { kind: Kind::Documentation, ..choices };
            let made = transfer::make_as(&document, &page).unwrap();
            String::from_utf8_lossy(&made.bytes).contains(secret)
        };
        assert!(!holds(cx), "left out until somebody says otherwise");
        let row = cx.debug_bounds("keep-secrets").unwrap();
        cx.simulate_click(gpui_kit::point(row.right() - px(8.), row.center().y), Default::default());
        settle(cx);
        assert!(holds(cx), "it can be kept");
        let row = cx.debug_bounds("keep-secrets").unwrap();
        cx.simulate_click(gpui_kit::point(row.right() - px(8.), row.center().y), Default::default());
        settle(cx);
        assert!(!holds(cx), "and left out again");
        view.update(cx, |view, cx| view.save(cx));
        wait(cx, 1);
        assert!(cx.did_prompt_for_new_path(), "asked again, with the warning on screen");
        assert!(cx.debug_bounds("export-held").is_none());
        cx.simulate_new_path_selection(|_| None);
        settle(cx);
    }
}

/// The example at home with nothing in its notes, and the window that exports its sheet.
fn exporting_a_sheet(cx: &mut TestAppContext) -> (Bench, &mut VisualTestContext) {
    let mut home = nexmap_running::examples::home();
    for id in home.devices.ids().cloned().collect::<Vec<_>>() {
        home.devices.update(id.as_str(), |d| d.notes = None);
    }
    let (bench, cx) = open(cx, home);
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    cx.simulate_keystrokes("secondary-shift-2");
    settle(cx);
    export_again(cx);
    (bench, cx)
}

fn export_again(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.dispatch_action(Box::new(nexmap_app::editor::Export), cx));
    wait(cx, 1);
}

fn notes(bench: &Bench, cx: &mut VisualTestContext) -> Vec<String> {
    let all = |s: &Session| s.document().devices.iter().filter_map(|d| d.notes.clone()).collect();
    bench.session.read_with(cx, |s, _| all(s))
}

/// Nobody presses Enter in a field that stands beside a button for saving.
#[gpui_kit::test]
fn what_stands_in_the_field_is_in_the_file(cx: &mut TestAppContext) {
    let (bench, cx) = exporting_a_sheet(cx);
    click(cx, "export-help");
    cx.simulate_input("Call Marie, 555 0100");
    settle(cx);
    assert!(notes(&bench, cx).is_empty());
    let save = cx.update(|window, _| window.find("export-save").bounds()).center();
    cx.simulate_click(save, Default::default());
    wait(cx, 1);
    assert_eq!(notes(&bench, cx), ["If something goes wrong: Call Marie, 555 0100"]);
    assert!(cx.debug_bounds("export-help-done").is_some());
    let transfer = bench.shell.read_with(cx, |s, _| s.transfer().clone());
    let view = transfer.read_with(cx, |t, _| t.export_window().cloned()).unwrap();
    let choices = view.read_with(cx, |v, _| v.choices().clone());
    let document = bench.session.read_with(cx, |s, _| s.document().clone());
    let wanted = transfer::make_as(&document, &choices).unwrap();
    assert!(cx.did_prompt_for_new_path(), "one press is enough");
    let path = bench.places.data.join("Sheet.pdf");
    let to = path.clone();
    cx.simulate_new_path_selection(|_| Some(to));
    wait(cx, 1);
    assert!(std::fs::read(&path).unwrap() == wanted.bytes, "the file is that of the design with it");
    bench.session.update(cx, |s, cx| s.undo(cx));
    settle(cx);
    assert!(notes(&bench, cx).is_empty(), "one step to take back");
}

/// Neither is it lost when the window closes, whichever way, and what looks like a password in it
/// is still held up before there is a file.
#[gpui_kit::test]
fn what_stands_in_the_field_is_not_lost_with_the_window(cx: &mut TestAppContext) {
    for way in ["escape", "export-close", "export-password", "save", "library"] {
        let (bench, cx) = exporting_a_sheet(cx);
        click(cx, "export-help");
        cx.simulate_input(&format!("Router password: {MARK}"));
        settle(cx);
        match way {
            "escape" => cx.simulate_keystrokes("escape"),
            "save" => {
                cx.simulate_keystrokes("secondary-enter");
                wait(cx, 1);
                assert!(!cx.did_prompt_for_new_path(), "the warning comes first");
                assert!(cx.debug_bounds("export-secrets").is_some());
                cx.simulate_keystrokes("escape");
            }
            "export-password" => click(cx, "export-password"),
            // The design is left with the window still open over it.
            "library" => bench.shell.update_in(cx, |s, window, cx| s.go_home(window, cx)),
            name => {
                let at = cx.update(|window, _| window.find(name).bounds()).center();
                cx.simulate_click(at, Default::default());
            }
        }
        settle(cx);
        let wanted = format!("If something goes wrong: Router password: {MARK}");
        assert_eq!(notes(&bench, cx), [wanted], "{way}");
        if way == "library" {
            continue;
        }
        if way == "export-password" {
            cx.simulate_keystrokes("escape");
            settle(cx);
        }
        export_again(cx);
        assert!(cx.debug_bounds("export-help-done").is_some(), "{way}");
        assert!(cx.debug_bounds("export-secrets").is_some(), "{way}");
    }
}
