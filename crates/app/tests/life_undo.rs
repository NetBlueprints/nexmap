//! Everything in Lifelines pressed at random, headless: each change can be undone and done again,
//! nothing points at what is gone, and a file gives back what went into it.

#![allow(clippy::unwrap_used, dead_code, unused_imports)]

use std::{cell::RefCell, collections::HashSet, rc::Rc, time::Duration};

use gpui_kit::{
    AppContext as _, Bounds, ClipboardItem, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext,
    VisualTestContext, component::Root, point, px, size, test::TestWindowExt as _,
};
use nexmap_app::{
    editor::{self, Session},
    home, rack,
    running::{Face, TypeIn, plan::Plan},
    shell::{self, Shell, Side, Then},
    store::Store,
    transfer,
};
use nexmap_library::{Library, NewProject, Places};
use nexmap_model::{Device, DeviceType, Document, Id, Service, Target};
use nexmap_running::{examples, plan::Key, sizes};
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

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

fn type_in(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_input(text);
    settle(cx);
}

fn bounds(cx: &mut VisualTestContext, name: &str) -> Option<Bounds<Pixels>> {
    cx.debug_bounds(Box::leak(name.to_owned().into_boxed_str()))
}

fn click(cx: &mut VisualTestContext, name: &str) {
    let at = bounds(cx, name).unwrap_or_else(|| panic!("{name} is not on screen")).center();
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

fn drag(cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    for t in [0.2, 0.6, 1.] {
        let at = from + (to - from) * t;
        cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
    }
    settle(cx);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    settle(cx);
}

impl Bench {
    fn session(&self, cx: &mut VisualTestContext) -> Entity<Session> {
        let project = self.shell.read_with(cx, |shell, _| shell.project().cloned()).expect("an open project");
        project.read_with(cx, |project, _| project.session.clone())
    }

    fn document(&self, cx: &mut VisualTestContext) -> Document {
        self.session(cx).read_with(cx, |session, _| session.document().clone())
    }

    fn plan(&self, cx: &mut VisualTestContext) -> Entity<Plan> {
        let running = self.shell.read_with(cx, |shell, _| shell.running()).expect("the plan");
        running.read_with(cx, |running, _| running.plan().clone())
    }

    /// Where a thing is on the screen.
    fn at(&self, cx: &mut VisualTestContext, name: &str) -> Point<Pixels> {
        let stage = bounds(cx, "plan-stage").expect("the drawing");
        self.plan(cx).read_with(cx, |plan, _| {
            let key = plan.key_of(name).unwrap_or_else(|| panic!("{name} is not in the plan"));
            let (x, y) = plan.place_of(&key).unwrap_or_else(|| panic!("{name} is not on the drawing"));
            stage.origin + point(px(x), px(y))
        })
    }

    fn picked(&self, cx: &mut VisualTestContext) -> Vec<String> {
        self.plan(cx).read_with(cx, |plan, _| {
            let named = |k: &Key| plan.design().at(k).map(|i| plan.design().things[i].name.to_string());
            plan.picked().iter().filter_map(named).collect()
        })
    }

    fn words(&self, cx: &mut VisualTestContext) -> String {
        self.plan(cx).read_with(cx, |plan, _| plan.words().map(|w| w.to_string()).unwrap_or_default())
    }
}

struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n.max(1)
    }
}

/// The design as a file, without the time of the last change.
fn plain(doc: &Document) -> serde_json::Value {
    let mut all: serde_json::Value = serde_json::from_str(&nexmap_model::to_json(doc).unwrap()).unwrap();
    all["project"]["updatedAt"] = json!(null);
    all
}

/// The first place at which two files differ.
fn first(
    a: &serde_json::Value,
    b: &serde_json::Value,
    at: std::string::String,
) -> Option<std::string::String> {
    use serde_json::Value::*;
    match (a, b) {
        (Object(x), Object(y)) => {
            let keys: std::collections::BTreeSet<&std::string::String> = x.keys().chain(y.keys()).collect();
            let none = Null;
            keys.into_iter().find_map(|k| {
                first(x.get(k).unwrap_or(&none), y.get(k).unwrap_or(&none), format!("{at}.{k}"))
            })
        }
        (Array(x), Array(y)) if x.len() == y.len() => {
            x.iter().zip(y).enumerate().find_map(|(i, (a, b))| first(a, b, format!("{at}[{i}]")))
        }
        _ if a == b => None,
        _ => Some(format!("{at}: {:.200} | {:.200}", a.to_string(), b.to_string())),
    }
}

fn dangling(doc: &Document) -> bool {
    let has = |t: &Target| {
        t.device_id().is_none_or(|d| doc.devices.contains(d.as_str()))
            && t.service_id().is_none_or(|s| doc.services.contains(s.as_str()))
    };
    doc.services.iter().any(|s| {
        !s.runs_on
            .iter()
            .chain(&s.data_on)
            .chain(&s.backup_to)
            .chain(s.needs.iter().flat_map(|n| &n.any_of))
            .all(has)
    }) || doc.people.iter().any(|p| !p.needs.iter().flat_map(|n| &n.any_of).all(has))
}

fn go(cx: &mut TestAppContext, design: Document, seed: u64, steps: usize) {
    let (bench, cx) = open(cx, design);
    bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Services, window, cx));
    settle(cx);
    let mut dice = Dice(seed);
    let mut was = plain(&bench.document(cx));
    let begun = was.clone();
    let (mut changes, mut labels, mut slowest) =
        (0, std::collections::BTreeMap::<String, usize>::new(), (0u128, String::new()));
    let mut last = String::new();
    const TEXT: [&str; 6] = ["Reading room", "192.0.2.7", "8080", "متجر", "x", "a: b, \"c\""];
    for step in 0..steps {
        let things = bench
            .plan(cx)
            .read_with(cx, |plan, _| plan.design().things.iter().map(|t| t.key.clone()).collect::<Vec<_>>());
        let spot = |cx: &mut VisualTestContext, dice: &mut Dice| {
            let stage = bounds(cx, "plan-stage")?;
            let key = things.get(dice.roll(things.len()))?.clone();
            let (x, y) = bench.plan(cx).read_with(cx, |plan, _| plan.place_of(&key))?;
            let at = stage.origin + point(px(x), px(y));
            stage.contains(&at).then_some(at)
        };
        let began = std::time::Instant::now();
        let what = match dice.roll(20) {
            0..=4 => {
                if let Some(at) = spot(cx, &mut dice) {
                    let shift = Modifiers { shift: dice.roll(6) == 0, ..Modifiers::default() };
                    cx.simulate_click(at, shift);
                    settle(cx);
                }
                "choose".to_owned()
            }
            5..=12 => {
                // Anywhere in the details.
                let at = point(px(1130. + dice.roll(300) as f32), px(90. + dice.roll(790) as f32));
                cx.simulate_click(at, Modifiers::default());
                settle(cx);
                if dice.roll(3) == 0 {
                    type_in(cx, TEXT[dice.roll(TEXT.len())]);
                    press(cx, ["enter", "tab", "escape"][dice.roll(3)]);
                }
                format!("panel at {at:?}")
            }
            13 => {
                let n = dice.roll(7);
                if bounds(cx, &format!("plan-pick-{n}")).is_some() {
                    click(cx, &format!("plan-pick-{n}"));
                }
                "take a choice".into()
            }
            14 => {
                press(cx, "j");
                if let (Some(a), Some(b)) = (spot(cx, &mut dice), spot(cx, &mut dice)) {
                    drag(cx, a, b);
                }
                press(cx, "escape");
                "join".into()
            }
            15 => {
                if let (Some(a), Some(b)) = (spot(cx, &mut dice), spot(cx, &mut dice)) {
                    drag(cx, a, b);
                }
                "drag".into()
            }
            16 => {
                cx.simulate_event(gpui_kit::ScrollEvent {
                    position: point(px(1280.), px(500.)),
                    delta: gpui_kit::ScrollDelta::Pixels(point(
                        px(0.),
                        px([-300., 200., -900.][dice.roll(3)]),
                    )),
                    ..Default::default()
                });
                settle(cx);
                "scroll".into()
            }
            17 => {
                press(cx, "escape");
                press(cx, "escape");
                "escape".into()
            }
            _ => {
                bench.plan(cx).update_in(cx, |plan, window, cx| {
                    gpui_kit::Focusable::focus_handle(plan, cx).focus(window, cx)
                });
                let key = [
                    "a",
                    "m",
                    "f2",
                    "delete",
                    "secondary-d",
                    "secondary-c",
                    "secondary-v",
                    "w",
                    "secondary-x",
                ][dice.roll(9)];
                press(cx, key);
                match key {
                    "a" => {
                        type_in(cx, ["nex", "post", "my own", "dns"][dice.roll(4)]);
                        press(cx, "enter");
                    }
                    "m" => press(cx, "enter"),
                    "f2" => {
                        type_in(cx, TEXT[dice.roll(TEXT.len())]);
                        press(cx, "enter");
                    }
                    "delete" if bounds(cx, "confirm-go").is_some() => click(cx, "confirm-go"),
                    _ => {}
                }
                format!("key {key}")
            }
        };
        let took = began.elapsed().as_millis();
        if took > slowest.0 {
            slowest = (took, what.clone());
        }
        // What stands in a field counts when somebody leaves it.
        let session = bench.session(cx);
        session.update(cx, |s, cx| s.finish_typing(cx));
        let now = bench.document(cx);
        assert!(!dangling(&now), "step {step} ({what}) leaves something that points nowhere");
        let next = plain(&now);
        if next != was {
            changes += 1;
            *labels.entry(what.split(" at ").next().unwrap().to_owned()).or_default() += 1;
            let back = nexmap_model::load(nexmap_model::to_json(&now).unwrap().as_bytes()).unwrap();
            assert_eq!(first(&plain(&back.document), &next, String::new()), None, "step {step}: {what}");
            assert!(back.repairs.is_empty(), "{:?}", back.repairs);
            // Undone and done again at once.
            session.update(cx, |s, cx| s.undo(cx));
            let undone = plain(&bench.document(cx));
            session.update(cx, |s, cx| s.redo(cx));
            let redone = plain(&bench.document(cx));
            assert_eq!(first(&redone, &next, String::new()), None, "step {step}: {what} done again");
            if undone != was {
                last = format!(
                    "step {step}: {what}: one undo is not all of it: {:?}",
                    first(&undone, &was, String::new())
                );
                *labels.entry("more than one step".into()).or_default() += 1;
            }
            was = next;
        }
    }
    let end = was.clone();
    let session = bench.session(cx);
    let mut undos = 0;
    while session.update(cx, |s, cx| s.undo(cx)) {
        undos += 1;
    }
    assert_eq!(first(&plain(&bench.document(cx)), &begun, String::new()), None, "all undone");
    while session.update(cx, |s, cx| s.redo(cx)) {}
    assert_eq!(first(&plain(&bench.document(cx)), &end, String::new()), None, "all done again");
    println!(
        "seed {seed}: {steps} steps, {changes} changes {labels:?}, {undos} undos; slowest {slowest:?}\n   {last}"
    );
}

fn steps() -> usize {
    std::env::var("ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(120)
}

#[gpui_kit::test]
fn everything_in_a_home_can_be_undone(cx: &mut TestAppContext) {
    go(cx, examples::home(), std::env::var("SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(7), steps());
}

#[gpui_kit::test]
fn everything_in_an_office_can_be_undone(cx: &mut TestAppContext) {
    go(cx, examples::office(), std::env::var("SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(8), steps());
}
