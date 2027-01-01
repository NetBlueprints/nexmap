//! Through every field that the keyboard reaches, on every side, with words and numbers of another
//! kind: first with nothing typed, then with one letter typed into each, and then with each emptied.

use std::collections::{BTreeMap, BTreeSet};

use nexmap_app::{editor::Tab, running::Face};
use nexmap_running::plan::Key;

use super::*;

const LONG: usize = 9000;

fn nasty(text: &str, form: usize) -> String {
    match form % 14 {
        0 => format!("{text}\rnext"),
        1 => format!("{text}\r\nnext\r\n"),
        2 => format!("\u{a0}{text}\u{a0}"),
        3 => format!("{text}\u{2028}next\u{85}and\u{b}more"),
        4 => format!("{text} 👩‍💻🇩🇪 e\u{301}"),
        5 => format!("\u{202b}חדר {text} غرفة\u{202c}"),
        6 => format!("{text}{}", " 12345678".repeat(LONG / 9)),
        7 => format!("{text}\n\n\n"),
        8 => format!("\t{text}\t"),
        9 => format!("   {text}   "),
        10 => format!("{text}\nenable secret Zq7mark\nsnmp-server community Zq7mark RO"),
        11 => format!("007 {text} 1,5"),
        12 => format!("{text}\u{200b}\u{feff}"),
        _ => format!("a\tb\n{text}"),
    }
}

fn strange(value: &mut Value, key: &str, form: &mut usize) {
    match value {
        Value::Array(all) => all.iter_mut().for_each(|own| strange(own, key, form)),
        Value::Object(fields) => fields
            .iter_mut()
            .filter(|(key, _)| *key != "fromElsewhere")
            .for_each(|(k, v)| strange(v, k, form)),
        Value::String(text) if WRITTEN.contains(&key) => {
            *form += 5;
            *text = nasty(text, *form);
        }
        _ => {}
    }
}

fn crooked(value: &mut Value, key: &str, wanted: &str) {
    match value {
        Value::Array(all) => all.iter_mut().for_each(|own| crooked(own, key, wanted)),
        Value::Object(fields) => fields.iter_mut().for_each(|(k, v)| crooked(v, k, wanted)),
        Value::Number(n) if key == wanted => *value = json!(n.as_f64().unwrap() + 0.1 + 0.2),
        _ => {}
    }
}

fn keys_of(value: &Value, into: &mut BTreeSet<String>) {
    match value {
        Value::Array(all) => all.iter().for_each(|own| keys_of(own, into)),
        Value::Object(fields) => fields.iter().for_each(|(k, v)| {
            if v.is_number() {
                into.insert(k.clone());
            }
            keys_of(v, into);
        }),
        _ => {}
    }
}

fn load(value: &Value) -> Option<Document> {
    nexmap_model::load(value.to_string().as_bytes()).ok().map(|l| l.document)
}

fn design(from: usize) -> Document {
    let mut value: Value =
        serde_json::from_str(&to_json(&maximal::maximal("Harbour office")).unwrap()).unwrap();
    let mut keys = BTreeSet::new();
    keys_of(&value, &mut keys);
    let mut done = Vec::new();
    for key in keys {
        let mut other = value.clone();
        crooked(&mut other, "", &key);
        if load(&other).is_some_and(|d| to_json(&d).unwrap().contains("0000000")) {
            value = other;
            done.push(key);
        }
    }
    println!("odd numbers in {done:?}");
    let mut form = from;
    strange(&mut value, "", &mut form);
    let mut design = load(&value).unwrap();
    // The first real change takes names away that have an answer.
    design.settle_names();
    design
}

fn leaves(document: &Document) -> BTreeMap<String, String> {
    fn go(value: &Value, path: String, into: &mut BTreeMap<String, String>) {
        match value {
            Value::Array(all) => {
                all.iter().enumerate().for_each(|(i, own)| go(own, format!("{path}/{i}"), into));
            }
            Value::Object(all) => all.iter().for_each(|(k, own)| go(own, format!("{path}/{k}"), into)),
            Value::String(text) => drop(into.insert(path, text.clone())),
            other => drop(into.insert(path, other.to_string())),
        }
    }
    let mut into = BTreeMap::new();
    go(&serde_json::from_str(&to_json(document).unwrap()).unwrap(), String::new(), &mut into);
    into
}

type Change = (String, Option<String>, Option<String>);

fn changes(was: &BTreeMap<String, String>, now: &BTreeMap<String, String>) -> Vec<Change> {
    let paths: BTreeSet<&String> = was.keys().chain(now.keys()).collect();
    paths
        .into_iter()
        .filter(|p| was.get(*p) != now.get(*p) && !p.ends_with("/updatedAt"))
        .map(|p| (p.clone(), was.get(p).cloned(), now.get(p).cloned()))
        .collect()
}

fn short(change: &Change) -> String {
    let cut = |t: &Option<String>| {
        t.as_ref().map(|t| {
            let all: Vec<char> = t.chars().collect();
            let tail: String = all[all.len().saturating_sub(40)..].iter().collect();
            format!("{}…{tail}", all.iter().take(30).collect::<String>())
        })
    };
    format!("{} {:?} -> {:?}", change.0, cut(&change.1), cut(&change.2))
}

/// Tab and Shift+Tab, as a keyboard sends them.
fn real_tab(back: bool, cx: &mut VisualTestContext) {
    let keystroke = gpui_kit::Keystroke::parse(if back { "shift-tab" } else { "tab" }).unwrap();
    cx.simulate_event(gpui_kit::KeyDownEvent { keystroke, is_held: false, prefer_character_input: false });
    settle(cx);
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Do {
    Look,
    Type,
    Empty,
}

struct Walk<'a> {
    bench: &'a Bench,
    session: Entity<Session>,
    was: Document,
    before: BTreeMap<String, String>,
    what: Do,
    fields: usize,
    took: usize,
    bad: Vec<String>,
}

impl<'a> Walk<'a> {
    fn new(bench: &'a Bench, was: &Document, what: Do, cx: &mut VisualTestContext) -> Self {
        let session = bench.session(cx);
        let (before, was) = (leaves(was), was.clone());
        Self { bench, session, was, before, what, fields: 0, took: 0, bad: Vec::new() }
    }

    fn put_back(&self, cx: &mut VisualTestContext) {
        let was = self.was.clone();
        self.session.update(cx, |s, cx| {
            s.finish_typing(cx);
            s.edit("Back", cx, |d| *d = was);
        });
        settle(cx);
    }

    fn compare(&self, cx: &mut VisualTestContext) -> Vec<Change> {
        let now = self.session.read_with(cx, |s, _| s.document().clone());
        if now == self.was { Vec::new() } else { changes(&self.before, &leaves(&now)) }
    }

    /// Goes with the keyboard through everything on the screen.
    fn round(&mut self, at: &str, cx: &mut VisualTestContext) {
        let mut seen = Vec::new();
        let mut here = 0;
        for step in 0..900 {
            cx.update(|window, cx| window.focus_next(cx));
            settle(cx);
            let Some(handle) = cx.update(|window, cx| window.focused(cx)) else { continue };
            if seen.contains(&handle) {
                break;
            }
            seen.push(handle);
            let is_field = cx.update(|window, _| window.context_stack().iter().any(|c| c.contains("Input")));
            if !is_field {
                continue;
            }
            here += 1;
            self.fields += 1;
            let at = format!("{at}, stop {step}");
            match self.what {
                Do::Look => {
                    let was = self.compare(cx);
                    if !was.is_empty() {
                        self.bad.push(format!(
                            "{at}, coming to it: {:?}",
                            was.iter().map(short).collect::<Vec<_>>()
                        ));
                        self.put_back(cx);
                    }
                    real_enter(cx);
                    let now = self.compare(cx);
                    // A field of several lines takes it as a new line.
                    let is_line = matches!(&now[..], [(_, Some(a), Some(b))]
                        if b.len() > a.len() && b.matches('\n').count() == a.matches('\n').count() + 1);
                    if is_line || now.is_empty() {
                        // Racks stores what was typed a moment later, so it is taken out in the field.
                        press(cx, "secondary-z");
                        if !self.compare(cx).is_empty() {
                            self.put_back(cx);
                        }
                    } else {
                        // Typed into several lines, or a device added from the list of kinds.
                        let joined = now.iter().any(|(_, a, b)| {
                            let a = a.as_deref().unwrap_or_default();
                            a.trim().contains(['\n', '\r', '\t'])
                                && b.as_deref() == Some(&a.replace(['\n', '\r', '\t'], ""))
                        });
                        if !is_line && joined {
                            self.bad.push(format!(
                                "{at}, Enter: {:?}",
                                now.iter().map(short).collect::<Vec<_>>()
                            ));
                        }
                        self.put_back(cx);
                    }
                }
                Do::Type => {
                    press(cx, "secondary-end");
                    press(cx, "end");
                    cx.simulate_input("7");
                    settle(cx);
                    press(cx, "secondary-s");
                    self.judge(&at, cx, |a, b| {
                        let a = a.unwrap_or_default();
                        b.is_some_and(|b| b == format!("{a}7"))
                    });
                }
                Do::Empty => {
                    press(cx, "secondary-a");
                    press(cx, "backspace");
                    press(cx, "secondary-s");
                    self.judge(&at, cx, |_, b| b.is_none_or(|b| b.is_empty()));
                }
            }
            // Something may have opened over it.
            if self.bench.shell.read_with(cx, |s, _| s.project().is_none()) {
                self.bad.push(format!("{at}: left the project"));
                return;
            }
        }
        println!("{:?} {at}: {here} fields of {} stops", self.what, seen.len());
        let rest = self.compare(cx);
        if let Some(last) = self.bad.last() {
            println!("so far {}, last: {last}", self.bad.len());
        }
        if !rest.is_empty() {
            self.bad.push(format!("{at}, at the end: {:?}", rest.iter().map(short).collect::<Vec<_>>()));
            self.put_back(cx);
        }
    }

    fn judge(
        &mut self,
        at: &str,
        cx: &mut VisualTestContext,
        good: impl Fn(Option<&str>, Option<&str>) -> bool,
    ) {
        let now = self.compare(cx);
        if now.is_empty() {
            println!("  nothing stored: {at}");
            return;
        }
        self.took += 1;
        let saved = self.session.read_with(cx, |s, _| s.has_unsaved_changes());
        if saved {
            self.bad.push(format!("{at}: not saved by Ctrl+S"));
        }
        let is_good = matches!(&now[..], [(_, a, b)] if good(a.as_deref(), b.as_deref()));
        if !is_good {
            self.bad.push(format!("{at}: {:?}", now.iter().take(6).map(short).collect::<Vec<_>>()));
        }
        self.put_back(cx);
    }

    fn end(self) {
        println!("{:?}: {} fields, {} stored, {} remarks", self.what, self.fields, self.took, self.bad.len());
        for bad in &self.bad {
            println!("REMARK {bad}");
        }
        assert!(self.fields > 0);
        assert!(self.what != Do::Look || self.bad.is_empty());
    }
}

fn what() -> Do {
    match std::env::var("DO").as_deref() {
        Ok("type") => Do::Type,
        Ok("empty") => Do::Empty,
        _ => Do::Look,
    }
}

/// Each so-and-so-many of the devices and links.
fn step(all: usize) -> usize {
    std::env::var("STEP").map_or(all, |s| s.parse().unwrap())
}

fn from() -> usize {
    std::env::var("FORM").map_or(0, |s| s.parse().unwrap())
}

#[gpui_kit::test]
#[ignore = "takes minutes; with DO=type or DO=empty it writes into each field and prints what changed"]
fn every_field_of_the_tables(cx: &mut TestAppContext) {
    let (bench, was, cx) = with_design(cx, design(from()), Side::Diagram);
    let diagram = bench.shell.read_with(cx, |s, _| s.diagram()).unwrap();
    let panel = diagram.read_with(cx, |d, _| d.panel().clone());
    let mut walk = Walk::new(&bench, &was, what(), cx);
    walk.session.update(cx, |s, cx| s.choose_only(Default::default(), cx));
    for tab in [Tab::Inventory, Tab::Links, Tab::IpPlan, Tab::Vlans, Tab::Racks, Tab::Rules] {
        panel.update(cx, |p, cx| p.open(tab, cx));
        settle(cx);
        walk.round(&format!("{tab:?}"), cx);
    }
    for place in ids(was.locations.ids().cloned()) {
        panel.update(cx, |p, cx| p.open(Tab::Places, cx));
        settle(cx);
        let selector: &'static str = Box::leak(format!("place-{place}").into_boxed_str());
        let row = cx.debug_bounds(selector).expect("a row for the place");
        cx.simulate_click(row.center(), Modifiers::default());
        settle(cx);
        walk.round("a place", cx);
    }
    if walk.what == Do::Look {
        bench.is_untouched(&was, "the tables", cx);
    }
    walk.end();
}

#[gpui_kit::test]
#[ignore = "takes minutes; with DO=type or DO=empty it writes into each field and prints what changed"]
fn every_field_of_what_runs(cx: &mut TestAppContext) {
    let (bench, was, cx) = with_design(cx, design(from()), Side::Services);
    let running = bench.shell.read_with(cx, |s, _| s.running()).unwrap();
    let mut walk = Walk::new(&bench, &was, what(), cx);
    let services = was.services.ids().cloned().map(Key::Service);
    let people = was.people.ids().cloned().map(Key::Person);
    let devices = was.devices.ids().cloned().map(Key::Device).take(6);
    for key in services.chain(people).chain(devices) {
        let at = format!("{key:?}");
        cx.update(|window, cx| running.update(cx, |r, cx| r.go(Face::Plan, Some(key), window, cx)));
        settle(cx);
        settle(cx);
        walk.round(&at, cx);
    }
    for face in [Face::Sheet, Face::Rooms] {
        cx.update(|window, cx| running.update(cx, |r, cx| r.go(face, None, window, cx)));
        settle(cx);
        settle(cx);
        walk.round(if face == Face::Sheet { "the sheet" } else { "the rooms" }, cx);
    }
    if walk.what == Do::Look {
        bench.is_untouched(&was, "what runs", cx);
    }
    walk.end();
}

#[gpui_kit::test]
#[ignore = "takes minutes; with DO=type or DO=empty it writes into each field and prints what changed"]
fn every_field_of_the_diagram(cx: &mut TestAppContext) {
    let (bench, was, cx) = with_design(cx, design(from()), Side::Diagram);
    let mut walk = Walk::new(&bench, &was, what(), cx);
    let some =
        was.devices.ids().step_by(step(4)).chain(was.links.ids().step_by(step(3))).chain(was.objects.ids());
    let all: Vec<Vec<Id>> = std::iter::once(Vec::new())
        .chain(some.cloned().map(|id| vec![id]))
        .chain(std::iter::once(was.devices.ids().take(3).cloned().collect()))
        .collect();
    for chosen in all {
        let at = format!("{chosen:?}");
        walk.session.update(cx, |s, cx| s.choose_only(chosen.into_iter().collect(), cx));
        settle(cx);
        walk.round(&at, cx);
    }
    if walk.what == Do::Look {
        bench.is_untouched(&was, "the diagram", cx);
    }
    walk.end();
}

#[gpui_kit::test]
#[ignore = "takes minutes; with DO=type or DO=empty it writes into each field and prints what changed"]
fn every_field_of_the_racks(cx: &mut TestAppContext) {
    let (bench, was, cx) = with_design(cx, design(from()), Side::Racks);
    let racks = bench.shell.read_with(cx, |s, _| s.racks()).unwrap();
    let mut walk = Walk::new(&bench, &was, what(), cx);
    walk.round("as it opens", cx);
    for id in ids(was.devices.iter().filter(|d| d.rack_id.is_some()).step_by(step(2)).map(|d| d.id.clone())) {
        racks.update(cx, |r, cx| r.reveal(&id, cx));
        settle(cx);
        walk.session.update(cx, |s, cx| s.choose_only([id.clone()].into(), cx));
        settle(cx);
        walk.round(&format!("device {id}"), cx);
    }
    for id in ids(was.racks.ids().cloned()) {
        racks.update(cx, |r, cx| r.show_rack(id, cx));
        settle(cx);
        walk.round("a rack", cx);
    }
    for id in ids(was.locations.ids().cloned()) {
        racks.update(cx, |r, cx| r.choose_area(Some(id), cx));
        settle(cx);
        walk.round("a room", cx);
    }
    for id in ids(was.rack_cables.ids().take(3).cloned()) {
        racks.update(cx, |r, cx| r.show_cable(id, cx));
        settle(cx);
        walk.round("a cable", cx);
    }
    if walk.what == Do::Look {
        bench.is_untouched(&was, "the racks", cx);
    }
    walk.end();
}

#[gpui_kit::test]
fn every_field_of_the_floors(cx: &mut TestAppContext) {
    let (bench, was, cx) = with_design(cx, design(from()), Side::Floors);
    let floors = bench.shell.read_with(cx, |s, _| s.floors()).unwrap();
    let mut walk = Walk::new(&bench, &was, what(), cx);
    for plan in ids(was.floor_plans.ids().cloned()) {
        floors.update(cx, |f, cx| f.show_floor(&plan, cx));
        settle(cx);
        walk.round("a floor", cx);
    }
    for spot in ids(was.spots.ids().cloned()) {
        floors.update(cx, |f, cx| f.choose(vec![spot], cx));
        settle(cx);
        walk.round("a spot", cx);
    }
    if walk.what == Do::Look {
        bench.is_untouched(&was, "the floors", cx);
    }
    walk.end();
}

/// Nothing but a click into a name and Enter.
#[gpui_kit::test]
fn enter_in_a_name_with_a_line_break(cx: &mut TestAppContext) {
    let mut design = nexmap_plan::templates::build("small-office").unwrap();
    let id = design.devices.at(0).unwrap().id.clone();
    design.devices.update(id.as_str(), |d| d.name = "Core\nswitch".into());
    let (bench, was, cx) = with_design(cx, design, Side::Diagram);
    bench.session(cx).update(cx, |s, cx| s.choose_only([id.clone()].into(), cx));
    settle(cx);
    assert!(click_field(cx, "Name"));
    bench.is_same(&was, "a click", cx);
    press(cx, "secondary-s");
    bench.is_same(&was, "a save", cx);
    assert!(click_field(cx, "Role") && click_field(cx, "Name"));
    bench.is_same(&was, "leaving it", cx);
    real_enter(cx);
    bench.is_same(&was, "Enter", cx);
}

/// Nothing but a click and Enter, in fields of one line with spaces at the ends or something odd.
#[gpui_kit::test]
fn enter_in_a_field_with_spaces_at_its_ends(cx: &mut TestAppContext) {
    let mut design = nexmap_plan::templates::build("small-office").unwrap();
    let id = design.devices.at(0).unwrap().id.clone();
    let odd =
        ["  core  ", "\u{a0}core\u{a0}", "core\u{2028}two", "\u{200b}core", "\u{202b}חדר\u{202c}", "007 "];
    let (bench, _, cx) = with_design(cx, design.clone(), Side::Diagram);
    let session = bench.session(cx);
    let mut bad = Vec::new();
    for text in odd {
        design.devices.update(id.as_str(), |d| {
            d.name = text.into();
            for own in
                [&mut d.role, &mut d.vendor, &mut d.model, &mut d.serial, &mut d.owner, &mut d.hostname]
            {
                *own = Some(text.into());
            }
        });
        for field in ["Name", "Role", "Vendor", "Model", "Serial number", "Owner", "Name in the network"] {
            let next = design.clone();
            session.update(cx, |s, cx| {
                s.choose_only(Default::default(), cx);
                s.edit("Next", cx, |d| d.devices = next.devices);
            });
            settle(cx);
            let was = session.read_with(cx, |s, _| s.document().clone());
            session.update(cx, |s, cx| s.choose_only([id.clone()].into(), cx));
            settle(cx);
            if !click_field(cx, field) {
                println!("no {field}");
                continue;
            }
            real_enter(cx);
            let now = session.read_with(cx, |s, _| s.document().clone());
            if now != was {
                bad.push(format!("{field}: {:?}", changes(&leaves(&was), &leaves(&now))));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Typed, and the window closed at once with the field still in use: it is in the work that the
/// library offers back.
#[gpui_kit::test]
async fn what_is_being_typed_when_the_window_closes_is_kept(cx: &mut TestAppContext) {
    for (side, field) in
        [(Side::Diagram, "Role"), (Side::Diagram, "Notes"), (Side::Racks, "Notes"), (Side::Racks, "Serial")]
    {
        let cx = &mut cx.clone();
        let mut design = nexmap_rack::rooms::room("server-room").unwrap().document(Default::default());
        let device = design.devices.iter().find(|d| d.rack_id.is_some()).unwrap().id.clone();
        let note = "One\n\tTwo";
        design.devices.update(device.as_str(), |d| {
            for own in [&mut d.role, &mut d.notes, &mut d.serial] {
                *own = Some(note.into());
            }
        });
        let (bench, was, cx) = with_design(cx, design, side);
        if side == Side::Racks {
            let racks = bench.shell.read_with(cx, |s, _| s.racks()).unwrap();
            racks.update(cx, |r, cx| r.reveal(&device, cx));
        } else {
            bench.session(cx).update(cx, |s, cx| s.choose_only([device.clone()].into(), cx));
        }
        settle(cx);
        assert!(click_field(cx, field), "{field}");
        press(cx, "secondary-end");
        cx.simulate_input("Z");
        cx.update(|window, cx| bench.shell.update(cx, |s, cx| s.close(window, cx)));
        for _ in 0..3 {
            cx.run_until_parked();
            let wait = bench.store.read_with(cx, |store, cx| store.read(cx, |l| l.setting("none")));
            wait.await.unwrap();
        }
        let id = was.project.id.clone();
        let gone = cx.windows().is_empty();
        assert!(gone, "{side:?} {field}: the window is still there");
        // As the next start finds it.
        let (data, designs) = (bench.folder.path().join("data"), bench.folder.path().join("designs"));
        let copy = tempfile::tempdir().unwrap();
        let there = copy.path().join("data");
        std::fs::create_dir(&there).unwrap();
        for file in std::fs::read_dir(&data).unwrap().map(|f| f.unwrap()) {
            if file.path().is_file() {
                std::fs::copy(file.path(), there.join(file.file_name())).unwrap();
            }
        }
        let (mut library, _) = Library::open(Places { data: there, library: designs }).unwrap();
        let opened = library.open_project(&id, None, nexmap_library::Mode::Edit).unwrap();
        let kept = opened.draft.map_or(opened.document, |d| d.document);
        let now = changes(&leaves(&was), &leaves(&kept));
        assert!(
            matches!(&now[..], [(_, Some(a), Some(b))] if a == note && *b == format!("{note}Z")),
            "{side:?} {field}: {now:?}"
        );
    }
}

/// Tab goes on from a note and writes nothing into it, and what was typed before it is kept.
#[gpui_kit::test]
fn tab_leaves_a_note_as_it_is(cx: &mut TestAppContext) {
    for side in [Side::Diagram, Side::Racks] {
        let cx = &mut cx.clone();
        let mut design = nexmap_rack::rooms::room("server-room").unwrap().document(Default::default());
        let device = design.devices.iter().find(|d| d.rack_id.is_some()).unwrap().id.clone();
        let note = "One\n\tTwo\n";
        design.devices.update(device.as_str(), |d| {
            d.notes = Some(note.into());
            d.role = Some(note.into());
        });
        let (bench, was, cx) = with_design(cx, design, side);
        if side == Side::Racks {
            let racks = bench.shell.read_with(cx, |s, _| s.racks()).unwrap();
            racks.update(cx, |r, cx| r.reveal(&device, cx));
        } else {
            bench.session(cx).update(cx, |s, cx| s.choose_only([device.clone()].into(), cx));
        }
        settle(cx);
        for field in ["Notes", "Role"] {
            for back in [false, true] {
                assert!(click_field(cx, field), "{field}");
                let here = cx.update(|window, cx| window.focused(cx));
                real_tab(back, cx);
                let there = cx.update(|window, cx| window.focused(cx));
                assert!(here != there && there.is_some(), "{side:?} {field}: still in it");
                bench.is_untouched(&was, &format!("{side:?}, Tab in {field}"), cx);
            }
        }
        click_field(cx, "Notes");
        press(cx, "secondary-end");
        cx.simulate_input("Three");
        real_tab(false, cx);
        press(cx, "secondary-s");
        let session = bench.session(cx);
        let now =
            session.read_with(cx, |s, _| s.document().devices.get(device.as_str()).unwrap().notes.clone());
        assert_eq!(now.unwrap(), format!("{note}Three"), "{side:?}");
    }
}

/// A debug build stops at a line break in a text that is drawn on one line.
#[gpui_kit::test]
fn every_side_draws_names_with_line_breaks(cx: &mut TestAppContext) {
    fn broken(value: &mut Value, key: &str) {
        match value {
            Value::Array(all) => all.iter_mut().for_each(|own| broken(own, key)),
            Value::Object(fields) => fields.iter_mut().for_each(|(k, v)| broken(v, k)),
            Value::String(text) if WRITTEN.contains(&key) => *text = format!("{text}\nor so"),
            _ => {}
        }
    }
    let mut value: Value =
        serde_json::from_str(&to_json(&super::maximal::maximal("Harbour office")).unwrap()).unwrap();
    broken(&mut value, "");
    let design = load(&value).unwrap();
    for side in [Side::Diagram, Side::Racks, Side::Services, Side::Floors] {
        let cx = &mut cx.clone();
        let (bench, was, cx) = with_design(cx, design.clone(), side);
        if side == Side::Services {
            let running = bench.shell.read_with(cx, |s, _| s.running()).unwrap();
            for face in [Face::Plan, Face::Sheet, Face::Rooms] {
                cx.update(|window, cx| running.update(cx, |r, cx| r.go(face, None, window, cx)));
                settle(cx);
                settle(cx);
            }
        }
        if side == Side::Floors {
            let floors = bench.shell.read_with(cx, |s, _| s.floors()).unwrap();
            for plan in ids(was.floor_plans.ids().cloned()) {
                floors.update(cx, |f, cx| f.show_floor(&plan, cx));
                settle(cx);
            }
        }
        bench.is_untouched(&was, &format!("{side:?}"), cx);
    }
}

/// A name that has its answer goes with the next change, and is none by itself.
#[gpui_kit::test]
fn an_edit_that_changes_nothing_leaves_answered_names(cx: &mut TestAppContext) {
    let design = super::maximal::maximal("Harbour office");
    assert!(design.services.iter().any(|s| s.runs_on_named.is_some() && s.open_place().is_none()));
    let (bench, was, cx) = with_design(cx, design, Side::Diagram);
    bench.session(cx).update(cx, |s, cx| s.edit("Nothing", cx, |_| {}));
    bench.is_untouched(&was, "nothing", cx);
}
