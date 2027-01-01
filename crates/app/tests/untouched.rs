//! What somebody only looks at stays as it is: a stored text goes into a field and out of it again,
//! with nothing typed, on every side of the app. A field of one line shows no line breaks and no tabs,
//! so what it shows is not always what is stored.

#![allow(clippy::unwrap_used)]

use std::{cell::RefCell, collections::HashSet, rc::Rc};

use gpui_kit::{
    AppContext as _, Entity, Focusable as _, Modifiers, Pixels, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext, component::Root, px, size,
};
use nexmap_app::{
    editor::{self, Session},
    home,
    rack::{self, PartsEditor},
    shell::{self, Shell, Side, Then},
    store::Store,
    transfer,
};
use nexmap_library::{Library, NewProject, NewTask, Places, ProjectDetails};
use nexmap_model::{Document, Id, ObjectContent, to_json};
use serde_json::{Value, json};

#[allow(dead_code)]
#[path = "../../model/tests/support/maximal.rs"]
mod maximal;

/// The fields in which people write. All others hold ids, numbers, addresses or one of a few words.
const WRITTEN: [&str; 36] = [
    "name",
    "role",
    "vendor",
    "model",
    "serial",
    "assetTag",
    "owner",
    "location",
    "notes",
    "hostname",
    "system",
    "label",
    "description",
    "circuitId",
    "lacp",
    "code",
    "site",
    "contact",
    "image",
    "version",
    "container",
    "project",
    "data",
    "backup",
    "start",
    "publicName",
    "size",
    "layout",
    "pattern",
    "bandwidth",
    "network",
    "zone",
    "note",
    "labelScheme",
    "runsOnNamed",
    "priority",
];

struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % n
    }

    /// The same words as no field of one line shows them.
    fn mess(&mut self, text: &str) -> String {
        let middle = text.char_indices().nth(text.chars().count() / 2).map_or(0, |(at, _)| at);
        let (a, b) = text.split_at(middle);
        match self.roll(9) {
            0 => format!("{a}\n{b}"),
            1 => format!("{a}\t{b}"),
            2 => format!("  {text}"),
            3 => format!("{text}  "),
            4 => format!("{text}\n"),
            5 => format!("\n{a}\r\n\r\n{b}\t"),
            6 => format!("{a}{}{b}", " long".repeat(60)),
            7 => format!("{text}\n- one\n- two\n"),
            _ => text.to_owned(),
        }
    }
}

fn mess_up(value: &mut Value, key: &str, dice: &mut Dice) {
    match value {
        Value::Array(all) => all.iter_mut().for_each(|own| mess_up(own, key, dice)),
        Value::Object(fields) => fields
            .iter_mut()
            .filter(|(key, _)| *key != "fromElsewhere")
            .for_each(|(k, v)| mess_up(v, k, dice)),
        Value::String(text) if WRITTEN.contains(&key) => *text = dice.mess(text),
        _ => {}
    }
}

fn messy(design: &Document, seed: u64) -> Document {
    let mut json: Value = serde_json::from_str(&to_json(design).unwrap()).unwrap();
    mess_up(&mut json, "", &mut Dice(seed));
    nexmap_model::load(json.to_string().as_bytes()).unwrap().document
}

struct Bench {
    shell: Entity<Shell>,
    store: Entity<Store>,
    folder: tempfile::TempDir,
}

fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

/// The window is so high that no field has to be scrolled to.
fn open(cx: &mut TestAppContext, fill: impl FnOnce(&mut Library)) -> (Bench, &mut VisualTestContext) {
    let folder = tempfile::tempdir().unwrap();
    let places = Places { data: folder.path().join("data"), library: folder.path().join("designs") };
    let (mut library, _) = Library::open(places.clone()).unwrap();
    library.set_setting("profile", &json!({ "look": "dark", "name": "Robin", "place": "office" })).unwrap();
    library.set_setting("updates", &json!({ "ran": env!("CARGO_PKG_VERSION") })).unwrap();
    fill(&mut library);
    drop(library);
    let store = cx.update(|cx| {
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
    cx.simulate_resize(size(px(1600.), px(4000.)));
    let shell = slot.borrow().clone().unwrap();
    settle(cx);
    settle(cx);
    (Bench { shell, store, folder }, cx)
}

fn add(library: &mut Library, document: Document) -> Id {
    library.create_project(document, &NewProject::default()).unwrap().project.id().clone()
}

/// As a keyboard sends it. `simulate_keystrokes` also types a line break after it, which no field of
/// one line shows but which counts as typing.
fn real_enter(cx: &mut VisualTestContext) {
    let keystroke = gpui_kit::Keystroke::parse("enter").unwrap();
    assert!(keystroke.key_char.is_none());
    cx.simulate_event(gpui_kit::KeyDownEvent { keystroke, is_held: false, prefer_character_input: false });
    settle(cx);
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    if keys == "enter" {
        return real_enter(cx);
    }
    cx.simulate_keystrokes(keys);
    settle(cx);
}

/// The field under this name, at its lower edge where the text is and not the name.
fn click_field(cx: &mut VisualTestContext, name: &str) -> bool {
    let selector: &'static str = Box::leak(format!("field-{name}").into_boxed_str());
    let Some(at) = cx.debug_bounds(selector).filter(|b| b.size.height > Pixels::ZERO) else { return false };
    let at = gpui_kit::point(at.center().x, at.bottom() - px(14.));
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    true
}

/// All names that a field has in any of the inspectors.
const FIELDS: [&str; 71] = [
    "Name",
    "Label",
    "Description",
    "Vendor",
    "Model",
    "Role",
    "Management address",
    "Serial number",
    "Asset tag",
    "Owner",
    "Warranty ends",
    "Location in words",
    "Short code",
    "Notes",
    "Media",
    "Lowest unit",
    "Speed",
    "VLAN",
    "Address",
    "Type",
    "VLANs",
    "Native VLAN",
    "Port channel",
    "Circuit",
    "Speed down",
    "Speed up",
    "Name in the network",
    "System",
    "Inside it",
    "Storage",
    "Wi-Fi networks",
    "Tagged VLANs",
    "May reach",
    "Name for people",
    "Size",
    "Range",
    "Gateway",
    "Number",
    "Battery, in watt-hours",
    "Watts it draws",
    "Network",
    "Port",
    "What it is for",
    "Version",
    "Container image",
    "Compose project",
    "Container name",
    "Its data",
    "How it is backed up",
    "To start it again",
    "How many",
    "What they do",
    "How to reach them",
    "Note: key, hours, the way there",
    "Asset tags, counting from",
    "Depth, mm",
    "Draw, W",
    "Height, U",
    "Length, mm",
    "Make",
    "Output, W",
    "Power cap, W",
    "Rating, A",
    "Serial",
    "Volts",
    "Warranty until",
    "Weight cap, kg",
    "Weight, kg",
    "Above the floor, mm",
    "Note",
    "Priority, as your table says it",
];

/// Goes into each field there is, and with Enter out of those of one line. Returns which there were.
fn visit(cx: &mut VisualTestContext) -> HashSet<&'static str> {
    FIELDS.into_iter().filter(|name| click_field(cx, name)).collect()
}

impl Bench {
    fn session(&self, cx: &mut VisualTestContext) -> Entity<Session> {
        settle(cx);
        let project = self.shell.read_with(cx, |shell, _| shell.project().cloned()).expect("an open project");
        project.read_with(cx, |project, _| project.session.clone())
    }

    fn go(&self, id: &Id, side: Side, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            self.shell.update(cx, |s, cx| s.open_project(id.clone(), Then::Show, window, cx))
        });
        settle(cx);
        settle(cx);
        cx.update(|window, cx| self.shell.update(cx, |s, cx| s.turn_to(side, window, cx)));
        settle(cx);
    }

    /// The design on the screen is as it was, and does not count as changed.
    fn is_same(&self, was: &Document, what: &str, cx: &mut VisualTestContext) {
        self.session(cx).read_with(cx, |s, _| {
            if s.document() != was {
                let (now, was) = (to_json(s.document()).unwrap(), to_json(was).unwrap());
                let first = now.lines().zip(was.lines()).find(|(a, b)| a != b);
                panic!("{what}: {first:?}, {} and {} bytes", now.len(), was.len());
            }
            assert!(!s.has_unsaved_changes(), "{what} counts as a change");
        });
    }

    /// The same, and the file is as it was after a Save.
    fn is_untouched(&self, was: &Document, what: &str, cx: &mut VisualTestContext) {
        let session = self.session(cx);
        let look = |cx: &mut VisualTestContext| {
            session.read_with(cx, |s, _| (s.document().clone(), s.has_unsaved_changes()))
        };
        let same = |now: &Document, what: &str| {
            if now == was {
                return;
            }
            let (now, was) = (to_json(now).unwrap(), to_json(was).unwrap());
            let mut lines = now.lines().zip(was.lines()).filter(|(a, b)| a != b);
            assert_eq!(lines.next(), None, "{what}");
            assert_eq!(now.len(), was.len(), "{what}");
        };
        self.is_same(was, what, cx);
        press(cx, "secondary-s");
        let (now, changed) = look(cx);
        same(&now, what);
        assert!(!changed, "{what} counts as a change");
        let designs = std::fs::read_dir(self.folder.path().join("designs")).unwrap();
        let mut files = designs.map(|entry| entry.unwrap().path());
        let file = files.find(|p| p.extension().is_some_and(|e| e == "nexmap")).unwrap();
        same(&nexmap_library::read_file(&file, None).unwrap(), what);
    }
}

/// How many designs of random words each test goes through.
fn seeds() -> std::ops::Range<u64> {
    let from = std::env::var("SEED").map_or(1, |s| s.parse().unwrap());
    let count = std::env::var("ROUNDS").map_or(1, |s| s.parse().unwrap());
    from..from + count
}

/// Opens the design, which is then in the library as its file says.
fn with_design(
    cx: &mut TestAppContext,
    design: Document,
    side: Side,
) -> (Bench, Document, &mut VisualTestContext) {
    let mut id = Id::default();
    let (bench, cx) = open(cx, |l| id = add(l, design));
    bench.go(&id, side, cx);
    let was = bench.session(cx).read_with(cx, |s, _| {
        assert!(!s.has_unsaved_changes());
        s.document().clone()
    });
    (bench, was, cx)
}

fn ids(all: impl IntoIterator<Item = Id>) -> Vec<Id> {
    all.into_iter().collect()
}

/// A part of them, or all with ROUNDS, which takes minutes.
fn some<T>(all: Vec<T>, seed: u64) -> impl Iterator<Item = T> {
    let step = if std::env::var_os("ROUNDS").is_some() { 1 } else { 3 };
    all.into_iter().skip(seed as usize % step).step_by(step)
}

// ---------- racks ----------

/// Nothing is clicked: the first rack is chosen by itself, as is the first device or room.
#[gpui_kit::test]
fn a_look_at_the_racks_and_a_save_leave_the_file_as_it_is(cx: &mut TestAppContext) {
    let note = "Key at the desk.\nenable secret Zq7mark\n\n- Ring first\n\t- twice\n";
    let design = maximal::maximal("Harbour office");
    let mut json: Value = serde_json::from_str(&to_json(&design).unwrap()).unwrap();
    for all in ["devices", "racks", "locations"] {
        let all = json[all].as_array_mut().unwrap();
        assert!(!all.is_empty());
        all.iter_mut().for_each(|own| own["notes"] = note.into());
    }
    let design = nexmap_model::load(json.to_string().as_bytes()).unwrap().document;
    let (bench, was, cx) = with_design(cx, design, Side::Racks);
    let text = to_json(&was).unwrap();
    assert!(text.matches("Key at the desk.\\nenable").count() > 3, "{text}");
    bench.is_untouched(&was, "a look at the racks", cx);
    for side in [Side::Diagram, Side::Racks, Side::Floors, Side::Racks] {
        cx.update(|window, cx| bench.shell.update(cx, |s, cx| s.turn_to(side, window, cx)));
        settle(cx);
    }
    bench.is_untouched(&was, "a look at every side", cx);
}

/// The one that was found: a note of several lines, a click on its device, and Save.
#[gpui_kit::test]
fn a_note_of_several_lines_survives_a_look_at_its_device_in_the_racks(cx: &mut TestAppContext) {
    let note = "Key at the desk.\n\n- Ring first\n\t- twice\n";
    let mut design = nexmap_rack::rooms::room("server-room").unwrap().document(Default::default());
    let device = design.devices.iter().find(|d| d.rack_id.is_some()).unwrap().id.clone();
    design.devices.update(device.as_str(), |d| d.notes = Some(note.into()));
    let rack = design.racks.at(0).unwrap().id.clone();
    design.racks.update(rack.as_str(), |r| r.notes = Some(note.into()));
    let (bench, was, cx) = with_design(cx, design, Side::Racks);
    let racks = bench.shell.read_with(cx, |s, _| s.racks()).unwrap();
    racks.update(cx, |r, cx| r.reveal(&device, cx));
    settle(cx);
    bench.is_untouched(&was, "a click on the device", cx);
    assert!(click_field(cx, "Notes") && click_field(cx, "Name"));
    bench.is_untouched(&was, "a click into its note", cx);
    // What is typed there is kept, and the lines round it are too.
    click_field(cx, "Notes");
    press(cx, if cfg!(target_os = "macos") { "cmd-up" } else { "ctrl-home" });
    cx.simulate_input("Mind the step.");
    press(cx, "enter");
    press(cx, "secondary-s");
    let session = bench.session(cx);
    let now = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| s.document().devices.get(device.as_str()).unwrap().notes.clone())
    };
    assert_eq!(now(cx).unwrap(), format!("Mind the step.\n{note}"));
    racks.update(cx, |r, cx| r.show_rack(rack.clone(), cx));
    settle(cx);
    let racks_now = |cx: &mut VisualTestContext| session.read_with(cx, |s, _| s.document().racks.clone());
    assert!(click_field(cx, "Notes") && click_field(cx, "Name"));
    assert_eq!(racks_now(cx), was.racks);
}

#[gpui_kit::test]
fn whatever_is_looked_at_in_the_racks_stays_as_it_is(cx: &mut TestAppContext) {
    for seed in seeds() {
        let cx = &mut cx.clone();
        let (bench, was, cx) = with_design(cx, messy(&maximal::maximal("Harbour office"), seed), Side::Racks);
        let racks = bench.shell.read_with(cx, |s, _| s.racks()).unwrap();
        let session = bench.session(cx);
        let mut seen = HashSet::new();
        for id in some(ids(was.devices.ids().cloned()), seed) {
            racks.update(cx, |r, cx| r.reveal(&id, cx));
            settle(cx);
            // Without the others of its group.
            session.update(cx, |s, cx| s.choose_only([id].into(), cx));
            settle(cx);
            seen.extend(visit(cx));
        }
        assert!(seen.contains("Notes") && seen.contains("Make") && seen.contains("Draw, W"), "{seen:?}");
        bench.is_untouched(&was, &format!("a device, {seed}"), cx);
        for id in ids(was.racks.ids().cloned()) {
            racks.update(cx, |r, cx| r.show_rack(id, cx));
            settle(cx);
            assert!(visit(cx).contains("Notes"));
            cx.update(|window, cx| racks.update(cx, |r, cx| r.rename(window, cx)));
            settle(cx);
            press(cx, "enter");
        }
        bench.is_untouched(&was, &format!("a rack, {seed}"), cx);
        let mut noted = false;
        for id in ids(was.locations.ids().cloned()) {
            racks.update(cx, |r, cx| r.choose_area(Some(id), cx));
            settle(cx);
            noted |= visit(cx).contains("Note: key, hours, the way there");
            cx.update(|window, cx| racks.update(cx, |r, cx| r.rename(window, cx)));
            settle(cx);
            press(cx, "enter");
        }
        assert!(noted);
        bench.is_untouched(&was, &format!("a room, {seed}"), cx);
        for id in ids(was.rack_cables.ids().cloned()) {
            racks.update(cx, |r, cx| r.show_cable(id, cx));
            settle(cx);
            assert!(visit(cx).contains("Note"));
            cx.update(|window, cx| racks.update(cx, |r, cx| r.rename(window, cx)));
            settle(cx);
            press(cx, "enter");
        }
        bench.is_untouched(&was, &format!("a cable, {seed}"), cx);
        session.update(cx, |s, cx| s.choose_only(was.devices.ids().cloned().collect(), cx));
        settle(cx);
        visit(cx);
        bench.is_untouched(&was, &format!("several devices, {seed}"), cx);
    }
}

/// Stock, spares and notes are typed in their cell of the list, and the pattern for labels is kept with
/// the project.
#[gpui_kit::test]
fn whatever_is_looked_at_in_the_materials_stays_as_it_is(cx: &mut TestAppContext) {
    for seed in seeds() {
        let cx = &mut cx.clone();
        let mut design = messy(&maximal::maximal("Harbour office"), seed);
        let scheme = "  N-{number:001}\n";
        design.project.label_scheme = Some(scheme.into());
        let own = design.purchases.ids().next().unwrap().clone();
        design.purchases.update(own.as_str(), |p| p.note = Some("Shelf 4\nor\t5 ".into()));
        let (bench, was, cx) = with_design(cx, design, Side::Racks);
        let racks = bench.shell.read_with(cx, |s, _| s.racks()).unwrap();
        racks.update(cx, |r, cx| {
            r.list_all_racks(cx);
            r.show_schedule(Some(rack::Schedule::Materials), cx);
        });
        settle(cx);
        let (mut seen, mut last) = (HashSet::new(), None);
        for line in 0..racks.read_with(cx, |r, _| r.schedule_words().len()) {
            for cell in ["item", "needed", "in-stock", "spare", "note"] {
                let name: &'static str = Box::leak(format!("rack-{cell}-{line}").into_boxed_str());
                if let (None, Some(position)) = (cx.debug_bounds(name), last) {
                    let delta = ScrollDelta::Pixels(gpui_kit::point(px(0.), px(-60.)));
                    cx.simulate_event(ScrollEvent { position, delta, ..Default::default() });
                    settle(cx);
                }
                let Some(at) = cx.debug_bounds(name) else { continue };
                last = Some(at.center());
                cx.simulate_click(at.center(), Modifiers::default());
                settle(cx);
                if racks.read_with(cx, |r, _| r.is_typing_stock()) {
                    seen.insert(cell);
                }
                cx.update(|window, cx| racks.update(cx, |r, cx| r.keep_typed(window, cx)));
                settle(cx);
                bench.is_same(&was, &format!("{cell} of line {line}, {seed}"), cx);
            }
        }
        assert_eq!(seen.len(), 5, "{seen:?}");
        bench.is_untouched(&was, &format!("the materials, {seed}"), cx);
        // Its pattern is used as it is, and not written anew.
        cx.update(|window, cx| {
            racks.update(cx, |r, cx| {
                r.open_numbers(window, cx);
                r.tick_held(true, cx);
                r.write_many(window, cx);
            });
        });
        let now = bench.session(cx).read_with(cx, |s, _| s.document().clone());
        assert!(now.rack_cables != was.rack_cables, "labels were written");
        assert_eq!(now.project.label_scheme.as_deref(), Some(scheme));
    }
}

#[gpui_kit::test]
fn whatever_is_looked_at_in_the_parts_of_a_device_stays_as_it_is(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::rack::init(cx);
        cx.set_reduce_motion(true);
    });
    let mut seen = HashSet::new();
    for seed in seeds() {
        let design = messy(&maximal::maximal("Harbour office"), seed);
        for device in design.devices.iter().filter(|d| !d.parts.is_empty() || !d.interfaces.is_empty()) {
            let cx = &mut cx.clone();
            let session = cx.new(|_| Session::new(design.clone()));
            let (shared, id) = (session.clone(), device.id.clone());
            let (view, cx) = cx.add_window_view(|window, cx| PartsEditor::new(shared, id, window, cx));
            cx.simulate_resize(size(px(1440.), px(2000.)));
            cx.update(|window, cx| view.focus_handle(cx).focus(window, cx));
            settle(cx);
            let parts = device.parts.iter().filter_map(|p| p.name.clone());
            for name in parts.chain(device.interfaces.iter().map(|p| p.name.clone())) {
                view.update(cx, |v, cx| v.choose_named(&name, cx));
                settle(cx);
                for field in ["Name", "How many", "Port names", "From", "Speed", "Connector", "Watts"] {
                    if click_field(cx, field) {
                        press(cx, "enter");
                        seen.insert(field);
                    }
                }
                let now = session.read_with(cx, |s, _| to_json(s.document()).unwrap());
                assert!(now == to_json(&design).unwrap(), "{name:?} of {}, {seed}", device.id);
            }
        }
    }
    assert!(seen.len() > 3, "{seen:?}");
}

// ---------- the diagram ----------

#[gpui_kit::test]
fn whatever_is_looked_at_on_the_diagram_stays_as_it_is(cx: &mut TestAppContext) {
    for seed in seeds() {
        let cx = &mut cx.clone();
        let (bench, was, cx) =
            with_design(cx, messy(&maximal::maximal("Harbour office"), seed), Side::Diagram);
        let session = bench.session(cx);
        let diagram = bench.shell.read_with(cx, |s, _| s.diagram()).unwrap();
        let canvas = diagram.read_with(cx, |d, _| d.canvas().clone());
        let mut seen = HashSet::new();
        // Nothing chosen shows the project itself.
        let all = some(ids(was.devices.ids().chain(was.links.ids()).chain(was.objects.ids()).cloned()), seed);
        for id in std::iter::once(None).chain(all.map(Some)) {
            session.update(cx, |s, cx| s.choose_only(id.iter().cloned().collect(), cx));
            settle(cx);
            seen.extend(visit(cx));
            let prose = |id: &Id| {
                was.objects.get(id.as_str()).is_some_and(|o| matches!(o.content, ObjectContent::Text { .. }))
            };
            // Over the drawing, and out again with Enter. In a note that is a new line.
            if let Some(id) = id.filter(|id| !prose(id)) {
                cx.update(|window, cx| canvas.update(cx, |c, cx| c.edit_text(&id, window, cx)));
                settle(cx);
                cx.update(|window, cx| canvas.update(cx, |c, cx| c.keep_typed(window, cx)));
            }
            bench.is_same(&was, &format!("one thing, {seed}"), cx);
        }
        bench.is_untouched(&was, &format!("each thing, {seed}"), cx);
        session.update(cx, |s, cx| s.choose_only(was.devices.ids().cloned().collect(), cx));
        settle(cx);
        visit(cx);
        bench.is_untouched(&was, &format!("several things, {seed}"), cx);
        assert!(["Name", "Notes", "Role", "Speed"].iter().all(|f| seen.contains(f)), "{seen:?}");
    }
}

/// A field of one line that has several is one of several lines, so that the next letter typed takes
/// nothing away.
#[gpui_kit::test]
fn a_letter_typed_takes_no_line_break_away(cx: &mut TestAppContext) {
    let mut design = nexmap_plan::templates::build("small-office").unwrap();
    let id = design.devices.at(0).unwrap().id.clone();
    design.devices.update(id.as_str(), |d| d.role = Some("Net team\nExtension 12".into()));
    let (bench, _, cx) = with_design(cx, design, Side::Diagram);
    let session = bench.session(cx);
    session.update(cx, |s, cx| s.choose_only([id.clone()].into(), cx));
    settle(cx);
    assert!(click_field(cx, "Role"));
    press(cx, if cfg!(target_os = "macos") { "cmd-down" } else { "ctrl-end" });
    cx.simulate_input("3");
    settle(cx);
    let role = session.read_with(cx, |s, _| s.document().devices.get(id.as_str()).unwrap().role.clone());
    assert_eq!(role.as_deref(), Some("Net team\nExtension 123"));
}

/// Tab goes from a note to the next field, and Shift+Tab to the one before. Neither writes into it.
fn tab_leaves_the_note(name: &str, cx: &mut VisualTestContext) {
    let focused = |cx: &mut VisualTestContext| cx.update(|window, cx| window.focused(cx));
    assert!(click_field(cx, name), "{name}");
    let note = focused(cx);
    assert!(note.is_some());
    press(cx, "tab");
    assert!(focused(cx).is_some() && focused(cx) != note, "Tab stays in {name}");
    press(cx, "shift-tab");
    assert!(focused(cx) == note, "Shift+Tab does not come back to {name}");
    press(cx, "shift-tab");
    assert!(focused(cx).is_some() && focused(cx) != note, "Shift+Tab stays in {name}");
}

#[gpui_kit::test]
fn tab_leaves_every_note_and_writes_nothing_into_it(cx: &mut TestAppContext) {
    let note = "Key at the desk.\n\n\t- Ring first\n    twice\n";
    let mut design = maximal::maximal("Harbour office");
    let device = design.devices.iter().find(|d| d.rack_id.is_some()).unwrap().id.clone();
    let (rack, room) = (design.racks.at(0).unwrap().id.clone(), design.locations.at(0).unwrap().id.clone());
    design.devices.update(device.as_str(), |d| d.notes = Some(note.into()));
    design.racks.update(rack.as_str(), |r| r.notes = Some(note.into()));
    design.locations.update(room.as_str(), |l| l.notes = Some(note.into()));
    let (bench, was, cx) = with_design(cx, design, Side::Racks);
    let racks = bench.shell.read_with(cx, |s, _| s.racks()).unwrap();
    let session = bench.session(cx);
    racks.update(cx, |r, cx| r.reveal(&device, cx));
    session.update(cx, |s, cx| s.choose_only([device.clone()].into(), cx));
    settle(cx);
    tab_leaves_the_note("Notes", cx);
    racks.update(cx, |r, cx| r.show_rack(rack, cx));
    settle(cx);
    tab_leaves_the_note("Notes", cx);
    racks.update(cx, |r, cx| r.choose_area(Some(room), cx));
    settle(cx);
    tab_leaves_the_note("Note: key, hours, the way there", cx);
    bench.is_untouched(&was, "Tab in the racks", cx);
    cx.update(|window, cx| bench.shell.update(cx, |s, cx| s.turn_to(Side::Diagram, window, cx)));
    settle(cx);
    session.update(cx, |s, cx| s.choose_only([device].into(), cx));
    settle(cx);
    tab_leaves_the_note("Notes", cx);
    bench.is_untouched(&was, "Tab on the diagram", cx);
}

// ---------- the floors and the library ----------

#[gpui_kit::test]
fn whatever_is_looked_at_on_a_floor_stays_as_it_is(cx: &mut TestAppContext) {
    for seed in seeds() {
        let cx = &mut cx.clone();
        let (bench, was, cx) =
            with_design(cx, messy(&maximal::maximal("Harbour office"), seed), Side::Floors);
        let floors = bench.shell.read_with(cx, |s, _| s.floors()).unwrap();
        for plan in ids(was.floor_plans.ids().cloned()) {
            floors.update(cx, |f, cx| f.show_floor(&plan, cx));
            settle(cx);
            visit(cx);
            cx.update(|window, cx| floors.update(cx, |f, cx| f.rename_floor(Some(plan.clone()), window, cx)));
            settle(cx);
            press(cx, "enter");
            bench.is_untouched(&was, &format!("a floor, {seed}"), cx);
        }
        for spot in ids(was.spots.ids().cloned()) {
            floors.update(cx, |f, cx| f.choose(vec![spot], cx));
            settle(cx);
            visit(cx);
            cx.update(|window, cx| floors.update(cx, |f, cx| f.rename_picked(window, cx)));
            settle(cx);
            press(cx, "enter");
            bench.is_untouched(&was, &format!("a thing on a floor, {seed}"), cx);
        }
    }
}

#[gpui_kit::test]
fn the_details_of_a_project_stay_as_they_are(cx: &mut TestAppContext) {
    let mut id = Id::default();
    let notes = "  Ring first.\n\n\tTwice.\n";
    let title = "Order\tparts\nand cables ";
    let (bench, cx) = open(cx, |l| {
        id = add(l, nexmap_plan::templates::build("small-office").unwrap());
        let details = ProjectDetails {
            client: Some("Harbour".into()),
            notes: Some(notes.into()),
            ..Default::default()
        };
        l.set_details(&id, &details).unwrap();
        l.add_task(&id, &NewTask { title: title.into(), ..Default::default() }).unwrap();
    });
    let read = |cx: &mut VisualTestContext| {
        settle(cx);
        let own = id.clone();
        bench.store.read_with(cx, |store, _| {
            let (project, tasks) = store.now(|l| Ok((l.project(&own)?, l.tasks(&own)?))).unwrap();
            let titles: Vec<String> = tasks.into_iter().map(|t| t.title).collect();
            (project.name, project.client, project.notes, titles)
        })
    };
    let was = read(cx);
    assert_eq!(was.2.as_deref(), Some(notes));
    let home = bench.shell.read_with(cx, |shell, _| shell.home()).unwrap();
    let show = |tab: home::Tab, cx: &mut VisualTestContext| {
        cx.update(|window, cx| home.update(cx, |h, cx| h.show_details(id.clone(), tab, window, cx)));
        settle(cx);
    };
    show(home::Tab::About, cx);
    for field in ["Client or site", "Notes", "Client or site"] {
        assert!(click_field(cx, field), "{field}");
    }
    press(cx, "enter");
    tab_leaves_the_note("Notes", cx);
    assert_eq!(read(cx), was);
    show(home::Tab::Tasks, cx);
    let selector: &'static str = Box::leak(format!("task-{}", was.3[0]).into_boxed_str());
    let row = cx.debug_bounds(selector).expect("the task");
    cx.simulate_click(gpui_kit::point(row.left() + px(80.), row.center().y), Modifiers::default());
    settle(cx);
    press(cx, "enter");
    assert_eq!(read(cx), was);
    cx.update(|window, cx| home.update(cx, |h, cx| h.keep_typed(window, cx)));
    assert_eq!(read(cx), was);
}

#[path = "untouched/walk.rs"]
mod walk;
