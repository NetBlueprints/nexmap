//! Nothing that looks like a password is kept, whichever way it comes in. Each way is given one
//! with a mark on it, over a library on disk, and the mark is looked for in all that is written.

#![allow(clippy::unwrap_used)]

use std::{cell::RefCell, path::Path, rc::Rc, time::Duration};

use gpui_kit::{
    AppContext as _, ClipboardItem, Entity, TestAppContext, VisualTestContext, component::Root, px, size,
};
use nexmap_app::{
    editor::{self, Session},
    home, rack,
    running::TypeIn,
    shell::{self, Shell, Side, Then},
    store::Store,
    transfer,
};
use nexmap_import::read_text;
use nexmap_library::{Library, NewProject, NewTask, Places, ProjectDetails};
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

#[gpui_kit::test]
fn no_field_and_no_import_keeps_one(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, design());
    type Way = (&'static str, fn(&mut Document));
    fn device(d: &mut Document, edit: impl FnOnce(&mut Device)) {
        let id = d.devices.at(0).unwrap().id.clone();
        d.devices.update(id.as_str(), edit);
    }
    fn service(d: &mut Document, edit: impl FnOnce(&mut Service)) {
        let id = d.services.at(0).unwrap().id.clone();
        d.services.update(id.as_str(), edit);
    }
    fn import(d: &mut Document, text: &str) {
        let mut preview = read_text(text, d).unwrap();
        preview.refresh(d);
        drop(preview.apply(d));
    }
    let ways: [Way; 12] = [
        ("notes", |d| device(d, |own| own.notes = Some("Upstairs\nroot password: hunter2".into()))),
        ("rich notes", |d| {
            device(d, |own| own.description_html = Some("<p>Admin</p><p>Password: <b>hunter2</b></p>".into()))
        }),
        ("a serial", |d| device(d, |own| own.serial = Some("pwd=hunter2".into()))),
        ("started with", |d| {
            service(d, |s| s.start = Some("docker run -e DB_PASS=hunter2 --name films films".into()))
        }),
        ("an address", |d| {
            service(d, |s| s.address = Some("https://robin:hunter2@films.example.net/".into()))
        }),
        ("backed up to", |d| service(d, |s| s.backup = Some("restic, RESTIC_PASSWORD=hunter2".into()))),
        ("the description", |d| d.project.description = "Wi-Fi password is hunter2".into()),
        ("a spreadsheet", |d| {
            import(
                d,
                "Name,Type,Password,Notes\nsw-1,switch,hunter2,upstairs\nsw-2,switch,hunter2,admin pw: hunter2",
            )
        }),
        ("a spreadsheet's remarks", |d| {
            import(
                d,
                "Name;Type;Notes\nsw-3;switch;login admin / password hunter2\nsw-4;switch;secret=hunter2",
            )
        }),
        ("a switch", |d| {
            import(
                d,
                "sw-5#show running-config\nhostname sw-5\nenable secret 9 $9$hunter2\nusername admin password 0 hunter2\nsnmp-server community hunter2 RO\ninterface GigabitEthernet1/0/1\n description uplink password hunter2\n switchport access vlan 20\n",
            )
        }),
        ("the list", |d| {
            drop(nexmap_running::typed::enter(
                d,
                "nas: NAS, note \"password: hunter2\"\nap: access point, Wi-Fi Home, wifi key hunter2x",
            ))
        }),
        // It is the whole design, so what it does not name goes.
        ("NexText", |d| {
            let parsed = nexmap_plan::nextext::parse("router r1 ip=192.0.2.1 notes=\"password: hunter2\"");
            drop(nexmap_plan::nextext::apply(d, &parsed));
        }),
    ];
    for (way, edit) in ways {
        if way == "NexText" {
            let notes = bench.session.read_with(cx, |s, _| s.document().devices.at(0).unwrap().notes.clone());
            assert_eq!(notes.as_deref(), Some("Upstairs"), "the rest stays");
            let start =
                bench.session.read_with(cx, |s, _| s.document().services.at(0).unwrap().start.clone());
            assert_eq!(start.as_deref(), Some("docker run -e --name films films"));
        }
        bench.edit(cx, edit);
        bench.is_clean(cx, way);
    }
}

#[gpui_kit::test]
fn neither_does_the_library(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, design());
    let id = bench.project.clone();
    let done = bench.store.update(cx, |store, cx| {
        store.write(cx, move |l| {
            l.set_details(
                &id,
                &ProjectDetails { notes: Some("VPN\npassword: hunter2".into()), ..ProjectDetails::default() },
            )?;
            l.add_task(
                &id,
                &NewTask {
                    notes: "token=hunter2".into(),
                    title: "Renew it, password: hunter2".into(),
                    ..NewTask::default()
                },
            )?;
            Ok(())
        })
    });
    settle(cx);
    drop(done);
    bench.is_clean(cx, "the library");
}

/// A design that is made from something else is as clean as one that is changed.
#[gpui_kit::test]
fn a_new_project_is_looked_through_too(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, design());
    let mut other = design();
    other.project.description = "password: hunter2".into();
    bench.shell.update_in(cx, |s, window, cx| s.create(other, window, cx));
    settle(cx);
    bench.is_clean(cx, "a new project");
}
