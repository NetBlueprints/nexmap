//! Drives what works everywhere in the app: settings, the palette, presenting, help
//! and shortcuts, with real key and pointer events over a library on disk.

#![allow(clippy::unwrap_used)]

use std::{cell::RefCell, collections::HashSet, rc::Rc, time::Duration};

use gpui_kit::{
    AppContext as _, Bounds, Entity, Modifiers, Pixels, TestAppContext, VisualTestContext,
    component::{ActiveTheme as _, Root},
    point, px, size,
    test::TestWindowExt as _,
};
use nexmap_app::{
    editor::{self, Session, Viewport},
    home,
    intro::Look,
    keys,
    palette::commands::{Command, Scope},
    present::Step,
    rack,
    settings::{self, Section, SettingsView, Wheel, keymap},
    shell::{self, Shell, Side, Then},
    store::Store,
};
use nexmap_library::{Library, Places};
use nexmap_model::{Camera, Device, DeviceType, Document, Id, Point, Rack, View};
use nexmap_plan::templates;
use serde_json::{Value, json};

struct Bench {
    shell: Entity<Shell>,
    store: Entity<Store>,
    folder: tempfile::TempDir,
}

/// Opens the app over a library that `fill` prepares, as someone who has been here.
fn open(cx: &mut TestAppContext, fill: impl FnOnce(&mut Library)) -> (Bench, &mut VisualTestContext) {
    let folder = tempfile::tempdir().unwrap();
    let places = Places { data: folder.path().join("data"), library: folder.path().join("designs") };
    let (mut library, _) = Library::open(places.clone()).unwrap();
    library.set_setting("profile", &json!({ "look": "dark", "name": "Robin", "place": "office" })).unwrap();
    fill(&mut library);
    drop(library);
    let store = cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::theme::init(gpui_kit::component::ThemeMode::Dark, cx);
        editor::init(cx);
        home::init(cx);
        rack::init(cx);
        shell::init(cx);
        nexmap_app::transfer::init(cx);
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
    (Bench { shell, store, folder }, cx)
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
    cx.executor().advance_clock(Duration::from_millis(200));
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

fn button(cx: &mut VisualTestContext, id: &'static str) {
    cx.update(|window, cx| window.click(id, cx));
    settle(cx);
}

impl Bench {
    fn draw(&self, document: Document, cx: &mut VisualTestContext) -> Entity<Session> {
        cx.update(|window, cx| self.shell.update(cx, |shell, cx| shell.create(document, window, cx)));
        settle(cx);
        settle(cx);
        let project = self.shell.read_with(cx, |shell, _| shell.project().cloned()).expect("an open project");
        project.read_with(cx, |project, _| project.session.clone())
    }

    fn stored(&self, key: &'static str, cx: &mut VisualTestContext) -> Option<Value> {
        settle(cx);
        self.store.read_with(cx, |store, _| store.now(|library| library.setting(key))).unwrap()
    }

    fn step(&self, cx: &mut VisualTestContext) -> Option<Step> {
        let showing = self.shell.read_with(cx, |shell, _| shell.presentation())?;
        showing.read_with(cx, |showing, _| showing.step().cloned())
    }
}

fn office() -> Document {
    templates::build("small-office").unwrap()
}

fn names(session: &Entity<Session>, cx: &mut VisualTestContext) -> Vec<String> {
    session.read_with(cx, |s, _| s.document().devices.iter().map(|d| d.name.clone()).collect())
}

// ---------- settings ----------

#[gpui_kit::test]
fn settings_apply_at_once_and_are_kept(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    press(cx, "secondary-,");
    assert!(bounds(cx, "settings").is_some());
    assert!(cx.update(|_, cx| cx.theme().is_dark()));
    click(cx, "theme-light");
    click(cx, "spark-teal");
    assert!(!cx.update(|_, cx| cx.theme().is_dark()));
    click(cx, "section-Canvas");
    click(cx, "snap");
    let now = cx.update(|_, cx| settings::get(cx));
    assert!(now.snap && now.look == Look::Light);

    let stored = bench.stored("settings", cx).unwrap();
    assert_eq!((&stored["snap"], &stored["spark"]), (&json!(true), &json!("teal")));
    // The profile keeps what other parts of the app put there.
    let profile = bench.stored("profile", cx).unwrap();
    assert_eq!(profile, json!({ "look": "light", "name": "Robin", "place": "office" }));

    button(cx, "reset");
    assert!(!cx.update(|_, cx| settings::get(cx).snap));
    assert_eq!(bench.stored("settings", cx).unwrap()["spark"], "teal", "only one section is reset");
    press(cx, "escape");
    assert!(bounds(cx, "settings").is_none());
}

#[gpui_kit::test]
fn damaged_settings_do_not_stop_the_app(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |library| {
        library
            .set_setting("settings", &json!({ "text": 99, "volume": "loud", "wheel": "zoom", "keys": [] }))
            .unwrap();
    });
    assert!(bench.shell.read_with(cx, |shell, _| shell.is_home()));
    let now = cx.update(|_, cx| settings::get(cx));
    assert_eq!((now.wheel, now.volume, now.name.as_str()), (Wheel::Zooms, 1., "Robin"));
}

#[gpui_kit::test]
fn a_search_finds_a_setting_in_any_section(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, |_| {});
    press(cx, "secondary-,");
    assert!(bounds(cx, "minimap").is_none());
    type_in(cx, "minimap");
    click(cx, "minimap");
    assert!(!cx.update(|_, cx| settings::get(cx).minimap));
}

#[gpui_kit::test]
fn lifelines_is_found_in_the_settings_before_its_shortcuts(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, |_| {});
    press(cx, "secondary-,");
    type_in(cx, "lifelines");
    let first = bounds(cx, "services").expect("the switch");
    // The first of what is found stands where the one thing found does otherwise.
    for _ in 0.."lifelines".len() {
        press(cx, "backspace");
    }
    type_in(cx, "minimap");
    assert!((first.top() - bounds(cx, "minimap").unwrap().top()).abs() < px(30.));
    for _ in 0.."minimap".len() {
        press(cx, "backspace");
    }
    type_in(cx, "lifelines");
    click(cx, "services");
    assert!(!cx.update(|_, cx| settings::get(cx).services));
}

#[gpui_kit::test]
fn another_library_folder_moves_no_files(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    bench.draw(Document::new("Harbour"), cx);
    let elsewhere = bench.folder.path().join("elsewhere");
    let view = cx.update(|window, cx| cx.new(|cx| SettingsView::new(window, cx)));
    view.update(cx, |view, cx| view.move_to(elsewhere.clone(), cx));
    settle(cx);
    let folder = bench.store.read_with(cx, |s, _| s.now(|l| Ok(l.library_folder().to_owned()))).unwrap();
    assert_eq!(folder, dunce::canonicalize(&elsewhere).unwrap());
    assert_eq!(std::fs::read_dir(bench.folder.path().join("designs")).unwrap().count(), 1);
}

#[gpui_kit::test]
fn the_opening_can_be_seen_again_and_makes_nothing(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    press(cx, "secondary-,");
    click(cx, "section-You and your library");
    button(cx, "replay");
    assert!(!bench.shell.read_with(cx, |shell, _| shell.is_home() || shell.is_covered()));
    press(cx, "escape");
    assert!(bench.shell.read_with(cx, |shell, _| shell.is_home()));
    let now = cx.update(|_, cx| settings::get(cx));
    assert_eq!((now.name.as_str(), now.look), ("Robin", Look::Dark), "skipping changes no answers");
    let projects = bench.store.read_with(cx, |s, _| s.now(|l| l.projects(&Default::default()))).unwrap();
    assert!(projects.is_empty());
}

#[gpui_kit::test]
fn the_wheel_does_what_was_chosen(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    bench.draw(office(), cx);
    let turn = |cx: &mut VisualTestContext| {
        let before = scale(&bench, cx);
        cx.simulate_event(gpui_kit::ScrollEvent {
            position: point(px(700.), px(400.)),
            delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(60.))),
            ..Default::default()
        });
        settle(cx);
        scale(&bench, cx) / before
    };
    assert_eq!(turn(cx), 1.);
    cx.update(|_, cx| settings::change(cx, |s| s.wheel = Wheel::Zooms));
    assert!(turn(cx) > 1.1);
    cx.update(|_, cx| settings::change(cx, |s| s.zoom_reversed = true));
    assert!(turn(cx) < 0.9);
}

fn scale(bench: &Bench, cx: &mut VisualTestContext) -> f64 {
    let diagram = bench.shell.read_with(cx, |shell, _| shell.diagram()).unwrap();
    diagram.read_with(cx, |diagram, cx| diagram.canvas().read(cx).scale())
}

#[gpui_kit::test]
fn new_links_are_drawn_the_way_that_was_chosen(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    let session = bench.draw(office(), cx);
    let join = |cx: &mut VisualTestContext| {
        session.update(cx, |session, cx| {
            let ids: Vec<Id> = session.document().devices.ids().cloned().collect();
            session.connect(&ids[0], &ids[4], cx);
            session.document().links.iter().last().cloned().unwrap()
        })
    };
    let usual = join(cx);
    assert_eq!((usual.routing, usual.arrow), (None, None), "what is usual is not written down");
    cx.update(|_, cx| {
        settings::change(cx, |s| {
            s.link_shape = settings::LinkShape::Curved;
            s.link_arrow = settings::LinkArrow::Both;
        });
    });
    let chosen = join(cx);
    assert_eq!(chosen.routing, Some(nexmap_model::Routing::Curved));
    assert_eq!(chosen.arrow, Some(nexmap_model::Arrow::Both));
}

// ---------- shortcuts ----------

#[gpui_kit::test]
fn a_shortcut_can_be_changed_and_put_back(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    let session = bench.draw(office(), cx);
    let selected = |cx: &mut VisualTestContext| session.read_with(cx, |s, _| s.selection().len());
    cx.update(|_, cx| {
        settings::change(cx, |s| drop(s.keys.insert("canvas::SelectAll".into(), "ctrl-shift-u".into())));
    });
    settle(cx);
    press(cx, "ctrl-a");
    assert_eq!(selected(cx), 0, "the old keys do nothing");
    press(cx, "ctrl-shift-u");
    assert!(selected(cx) > 5);
    press(cx, "escape");
    cx.update(|_, cx| settings::change(cx, |s| s.reset(Section::Shortcuts)));
    settle(cx);
    press(cx, "ctrl-shift-u");
    assert_eq!(selected(cx), 0);
    press(cx, "secondary-a");
    assert!(selected(cx) > 5);
}

#[gpui_kit::test]
fn keys_that_are_taken_are_given_over_only_when_asked(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, |_| {});
    press(cx, "secondary-,");
    // Duplicate has these keys, and works in the same place.
    type_in(cx, "tidy up");
    button(cx, "change-canvas::TidyUp");
    press(cx, "secondary-d");
    assert!(cx.update(|_, cx| settings::get(cx).keys.is_empty()));
    button(cx, "take-canvas::TidyUp");
    let keys = |name: &str, cx: &mut VisualTestContext| {
        let command = Command::named(name).unwrap();
        cx.update(|_, cx| keymap::keys_for(&*(command.action)(), cx)).len()
    };
    assert_eq!((keys("canvas::TidyUp", cx), keys("canvas::Duplicate", cx)), (1, 0));
    button(cx, "usual-canvas::TidyUp");
    assert!(keys("canvas::TidyUp", cx) >= 1);
    // Nothing the person pressed while choosing reached the settings behind.
    assert!(bounds(cx, "settings").is_some());
}

#[gpui_kit::test]
fn no_two_usual_shortcuts_clash(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, |_| {});
    let clashes: Vec<String> = cx.update(|_, cx| {
        let clash = |command: &'static Command| {
            let keys = keymap::keys_for(&*(command.action)(), cx);
            let other = keys.iter().find_map(|k| keymap::clash(command, k, cx))?;
            // The library answers these itself, which comes to the same thing.
            let same = command.scope == Scope::Home || other.scope == Scope::Home;
            (!same).then(|| format!("{} and {}", command.name(), other.name()))
        };
        Command::all().filter_map(clash).collect()
    });
    assert_eq!(clashes, Vec::<String>::new());
}

/// Whichever way one comes back to a drawing, the next key is for it.
#[gpui_kit::test]
fn a_drawing_has_the_keyboard_after_every_way_back(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    cx.update(|window, _| window.activate_window());
    let mut plain = office();
    nexmap_rack::templates::template("office-idf-12u").unwrap().add_to(&mut plain).unwrap();
    let mut placed = plain.clone();
    let place = nexmap_model::Location::new("Head office", nexmap_model::LocationKind::Site);
    let first = placed.devices.ids().next().cloned().unwrap();
    placed.devices.update(first.as_str(), |d| d.location_id = Some(place.id.clone()));
    placed.locations.insert(place);
    // One without a place shows another overview, with nothing to look for in it.
    for design in [plain, placed] {
        let session = bench.draw(design, cx);
        let id = bench.shell.read_with(cx, |s, cx| s.project().unwrap().read(cx).id().clone());
        let act = |cx: &mut VisualTestContext, action: Box<dyn gpui_kit::Action>| {
            cx.update(|window, cx| window.dispatch_action(action, cx));
            settle(cx);
        };
        type Way = (&'static str, fn(&mut VisualTestContext));
        let ways: [Way; 3] = [
            ("overview, its button", |cx| click(cx, "overview-close")),
            ("overview, Escape", |cx| press(cx, "escape")),
            ("overview, a click in it and Escape", |cx| {
                cx.simulate_click(point(px(700.), px(700.)), Modifiers::default());
                press(cx, "escape");
            }),
        ];
        let check = |way: &str, cx: &mut VisualTestContext| {
            settle(cx);
            let has = cx.update(|window, cx| bench.shell.read(cx).drawing_has_keys(window, cx));
            assert!(has, "{way}: the drawing has no keyboard");
            press(cx, "t");
            let tool = session.read_with(cx, |s, _| s.tool);
            assert_eq!(tool, nexmap_app::editor::Tool::Note, "{way}: the key did nothing");
            press(cx, "escape");
        };
        for (way, back) in &ways {
            act(cx, Box::new(nexmap_app::editor::ShowSites));
            assert!(bounds(cx, "overview-close").is_some(), "{way}");
            back(cx);
            assert!(bounds(cx, "overview-close").is_none(), "{way}: it is still open");
            check(way, cx);
        }
        for side in [Side::Racks, Side::Services, Side::Floors] {
            bench.shell.update_in(cx, |s, window, cx| s.turn_to(side, window, cx));
            settle(cx);
            // There too, once something in front has closed.
            let has = cx.update(|window, cx| bench.shell.read(cx).drawing_has_keys(window, cx));
            let stack = cx.update(|window, _| format!("{:?}", window.context_stack()));
            assert!(has, "{side:?} by itself: {stack}");
            for keys in ["secondary-e", "secondary-,", "secondary-k", "f1", "f5"] {
                press(cx, keys);
                press(cx, "escape");
                cx.executor().advance_clock(Duration::from_secs(1));
                settle(cx);
                let has = cx.update(|window, cx| bench.shell.read(cx).drawing_has_keys(window, cx));
                let open =
                    bench.shell.read_with(cx, |s, cx| (s.transfer().read(cx).is_open(), s.is_covered()));
                let stack = cx.update(|window, _| format!("{:?}", window.context_stack()));
                assert!(has, "{side:?} after {keys}, still open: {open:?}, {stack}");
            }
            press(cx, "secondary-shift-d");
            check("from the other side", cx);
        }
        for keys in ["secondary-e", "secondary-i", "secondary-,", "secondary-k", "secondary-n", "f1", "f5"] {
            press(cx, keys);
            press(cx, "escape");
            cx.executor().advance_clock(Duration::from_secs(1));
            check(keys, cx);
        }
        for action in [
            Box::new(nexmap_app::running::TypeIn) as Box<dyn gpui_kit::Action>,
            Box::new(nexmap_app::running::ReadCompose),
            Box::new(nexmap_app::keys::ShowHistory),
        ] {
            let way = action.name();
            act(cx, action);
            press(cx, "escape");
            bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Diagram, window, cx));
            check(way, cx);
        }
        press(cx, "secondary-shift-h");
        let again = id.clone();
        bench.shell.update_in(cx, |s, window, cx| s.open_project(again, Then::Show, window, cx));
        settle(cx);
        settle(cx);
        let has = cx.update(|window, cx| bench.shell.read(cx).drawing_has_keys(window, cx));
        assert!(has, "from the library");
    }
}

#[gpui_kit::test]
fn a_question_mark_shows_the_shortcuts_but_not_while_typing(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    bench.draw(office(), cx);
    press(cx, "?");
    assert!(bounds(cx, "help").is_some());
    press(cx, "?");
    assert!(bounds(cx, "help").is_some());
    press(cx, "escape");
    assert!(bounds(cx, "help").is_none());
    press(cx, "secondary-k");
    press(cx, "?");
    assert!(bounds(cx, "palette").is_some() && bounds(cx, "help").is_none());
}

// ---------- the palette ----------

#[gpui_kit::test]
fn the_palette_runs_an_action_on_the_canvas(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    let session = bench.draw(office(), cx);
    press(cx, "secondary-k");
    type_in(cx, "select every");
    press(cx, "enter");
    assert!(bounds(cx, "palette").is_none());
    assert!(session.read_with(cx, |s, _| s.selection().len()) > 5);
    // The keyboard is back on the canvas.
    press(cx, "escape");
    assert_eq!(session.read_with(cx, |s, _| s.selection().len()), 0);
}

#[gpui_kit::test]
fn a_device_added_from_the_palette_joins_the_selected_one(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    let session = bench.draw(office(), cx);
    let hub = session.read_with(cx, |s, _| s.document().devices.at(2).unwrap().id.clone());
    session.update(cx, |s, cx| s.select([hub.clone()].into(), false, cx));
    let links = session.read_with(cx, |s, _| s.document().links.len());
    press(cx, "secondary-k");
    type_in(cx, "add router");
    press(cx, "enter");
    session.read_with(cx, |s, _| {
        assert_eq!(s.document().links.len(), links + 1);
        let link = s.document().links.iter().last().unwrap();
        assert_eq!(link.source_id, hub);
        assert_eq!(
            s.document().devices.get(link.target_id.as_str()).unwrap().device_type,
            DeviceType::Router
        );
    });
    press(cx, "secondary-z");
    assert_eq!(session.read_with(cx, |s, _| s.document().links.len()), links, "one step back undoes both");
}

#[gpui_kit::test]
fn a_template_goes_in_beside_the_design(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    let session = bench.draw(office(), cx);
    let (before, count) = session.read_with(cx, |s, _| (s.bounds().unwrap(), s.document().devices.len()));
    press(cx, "secondary-k");
    type_in(cx, "insert home network");
    press(cx, "enter");
    session.read_with(cx, |s, _| {
        assert!(s.document().devices.len() > count);
        let chosen: Vec<&Device> = s.selected_devices().collect();
        assert_eq!(chosen.len(), s.document().devices.len() - count);
        assert!(chosen.iter().all(|d| d.x > before.x + before.width));
    });
}

#[gpui_kit::test]
fn a_rule_typed_in_plain_words_is_kept_once(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    let session = bench.draw(office(), cx);
    for _ in 0..2 {
        press(cx, "secondary-k");
        type_in(cx, "at least 2 firewalls");
        press(cx, "enter");
        assert_eq!(session.read_with(cx, |s, _| s.document().custom_rules.len()), 1);
    }
    press(cx, "secondary-k");
    type_in(cx, "at least 3 firewalls");
    press(cx, "enter");
    let rules =
        session.read_with(cx, |s, _| s.document().custom_rules.iter().map(|r| r.min).collect::<Vec<_>>());
    assert_eq!(rules, [3.]);
}

#[gpui_kit::test]
fn a_rule_that_is_there_under_another_name_is_told_by_that_name(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    let session = bench.draw(office(), cx);
    let heard = Rc::new(RefCell::new(Vec::new()));
    let said = heard.clone();
    cx.update(|_, cx| {
        cx.subscribe(&session, move |_, event, _| {
            if let editor::Event::Notice(notice) = event {
                said.borrow_mut().push(notice.text.to_string());
            }
        })
        .detach();
    });
    let workbench = bench.shell.read_with(cx, |s, _| s.diagram()).unwrap();
    let words = |cx: &mut VisualTestContext| {
        workbench.read_with(cx, |w, _| w.notice_words()).unwrap_or_default().to_string()
    };
    for (typed, told) in [
        ("at least 2 desktops", "Added: At least 2 “desktop”"),
        ("at least 2 PCs", "That rule is already here as: At least 2 “desktop”"),
        ("at least 2 desktops", "That rule is already here."),
        ("at least 3 computers", "Changed to: At least 3 “desktop”"),
    ] {
        press(cx, "secondary-k");
        type_in(cx, typed);
        press(cx, "enter");
        assert_eq!(words(cx), told);
    }
    // The same in the field of the panel, where a new one is seen in the list.
    let field = bounds(cx, "rule-typed").unwrap().center();
    cx.simulate_click(field, Modifiers::default());
    for typed in ["at least 1 firewall", "at least 3 PCs"] {
        type_in(cx, typed);
        press(cx, "enter");
    }
    assert_eq!(*heard.borrow(), ["That rule is already here as: At least 3 “desktop”"]);
    assert_eq!(session.read_with(cx, |s, _| s.document().custom_rules.len()), 2);
}

#[gpui_kit::test]
fn the_palette_goes_to_devices_and_to_other_projects(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |library| {
        library.create_project(Document::new("Mill Lane"), &Default::default()).unwrap();
    });
    let session = bench.draw(office(), cx);
    press(cx, "secondary-k");
    type_in(cx, "10.10.99.2");
    press(cx, "enter");
    let chosen =
        session.read_with(cx, |s, _| s.selected_devices().map(|d| d.name.clone()).collect::<Vec<_>>());
    assert_eq!(chosen, ["SW-1"]);
    press(cx, "secondary-k");
    type_in(cx, "mill lane");
    press(cx, "enter");
    settle(cx);
    let project = bench.shell.read_with(cx, |shell, _| shell.project().cloned()).unwrap();
    let name = project.read_with(cx, |p, cx| p.session.read(cx).document().project.name.clone());
    assert_eq!(name, "Mill Lane");
}

#[gpui_kit::test]
fn the_same_keys_open_the_same_palette_in_the_library(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, |_| {});
    press(cx, "secondary-k");
    type_in(cx, "settings");
    press(cx, "enter");
    assert!(bounds(cx, "palette").is_none() && bounds(cx, "settings").is_some());
}

#[gpui_kit::test]
fn the_size_of_the_window_is_remembered(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    cx.update(|window, cx| bench.shell.update(cx, |_, cx| nexmap_app::place::watch(window, cx)));
    for width in [1300., 1200., 1100.] {
        cx.simulate_resize(size(px(width), px(700.)));
    }
    cx.executor().advance_clock(Duration::from_secs(1));
    let kept = bench.stored("window", cx).expect("a place");
    assert_eq!((&kept["width"], &kept["height"]), (&json!(1100.), &json!(700.)));
}

// ---------- presenting, the outline and help ----------

fn talk() -> Document {
    let mut document = office();
    let mut view = View::new("Core");
    view.camera = Some(Camera { tx: 0., ty: 0., scale: 1. });
    document.views.insert(view);
    document.racks.insert(Rack::new("R1", 42));
    document
}

#[gpui_kit::test]
fn presenting_steps_through_views_and_racks_and_changes_nothing(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    let session = bench.draw(talk(), cx);
    let before = session.read_with(cx, |s, _| s.document().clone());
    press(cx, "f5");
    assert_eq!(bench.step(cx), Some(Step::Diagram));
    press(cx, "right");
    assert!(matches!(bench.step(cx), Some(Step::View(_))));
    press(cx, "right");
    assert_eq!(bench.step(cx), Some(Step::Rack(0)));
    press(cx, "right");
    assert_eq!(bench.step(cx), Some(Step::Rack(0)), "it stops at the end");
    press(cx, "left left");
    // Keys and presses that would edit the diagram reach nothing.
    press(cx, "secondary-a delete a n");
    for at in [(500., 300.), (720., 420.)] {
        cx.simulate_click(point(px(at.0), px(at.1)), Modifiers::default());
    }
    settle(cx);
    assert!(session.read_with(cx, |s, _| *s.document() == before && s.selection().is_empty()));
    let copy = bench.shell.read_with(cx, |shell, _| shell.presentation()).unwrap();
    assert_eq!(copy.read_with(cx, |p, cx| p.document(cx).devices.len()), before.devices.len());
    press(cx, "escape");
    assert_eq!(bench.step(cx), None);
    press(cx, "secondary-a");
    assert!(session.read_with(cx, |s, _| s.selection().len()) > 5, "the canvas has the keyboard again");
}

#[gpui_kit::test]
fn presenting_from_a_rack_begins_with_it(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    bench.draw(talk(), cx);
    press(cx, "secondary-shift-r");
    assert_eq!(bench.shell.read_with(cx, |shell, _| shell.showing()), Some(Side::Racks));
    press(cx, "f5");
    assert_eq!(bench.step(cx), Some(Step::Rack(0)));
    press(cx, "escape");
    assert_eq!(bench.shell.read_with(cx, |shell, _| shell.showing()), Some(Side::Racks));
}

#[gpui_kit::test]
fn what_runs_has_slides_of_its_own(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    let session = bench.draw(nexmap_running::examples::home(), cx);
    let before = session.read_with(cx, |s, _| s.document().clone());
    press(cx, "f5");
    assert_eq!(bench.step(cx), Some(Step::Diagram));
    press(cx, "end");
    assert_eq!(bench.step(cx), Some(Step::Rooms(0)));
    // A click goes on, and pulls no plug.
    cx.simulate_click(point(px(600.), px(400.)), Modifiers::default());
    press(cx, "left");
    assert!(matches!(bench.step(cx), Some(Step::Plan(_))));
    press(cx, "escape secondary-shift-m f5");
    assert!(matches!(bench.step(cx), Some(Step::Plan(_))), "it begins with what is on the screen");
    press(cx, "escape");
    assert!(session.read_with(cx, |s, _| *s.document() == before));
}

#[gpui_kit::test]
fn a_device_in_the_outline_leads_to_the_diagram(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    let session = bench.draw(office(), cx);
    press(cx, "secondary-shift-o");
    type_in(cx, "printer");
    // The heading, the device it is joined to, that link, then the printer itself.
    let line = (0..60).rfind(|i| bounds(cx, &format!("outline-{i}")).is_some()).unwrap();
    click(cx, &format!("outline-{line}"));
    assert!(bounds(cx, "outline").is_none());
    let chosen =
        session.read_with(cx, |s, _| s.selected_devices().map(|d| d.name.clone()).collect::<Vec<_>>());
    assert_eq!(chosen, ["Printer"]);
}

#[gpui_kit::test]
fn help_is_found_from_the_menu_actions(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, |_| {});
    cx.dispatch_action(keys::ShowAbout);
    settle(cx);
    assert!(bounds(cx, "help").is_some());
    type_in(cx, "gateway");
    press(cx, "escape");
    assert!(bounds(cx, "help").is_none());
}

#[gpui_kit::test]
fn every_menu_item_is_an_action_the_app_knows(_: &mut TestAppContext) {
    use gpui_kit::MenuItem;
    let known =
        ["app::HideApp", "app::HideOthers", "app::ShowAll", "app::Minimise", "app::Zoom", "app::CloseWindow"];
    for scope in Scope::ALL {
        for menu in nexmap_app::menus::menus(scope, false, nexmap_app::menus::Offered::ALL) {
            for item in menu.items {
                let MenuItem::Action { action, name, .. } = item else { continue };
                let action = action.name();
                assert_ne!(action, "app::ToggleFullScreen", "macOS adds this, and would show it twice");
                assert!(Command::named(action).is_some() || known.contains(&action), "{name}: {action}");
            }
        }
    }
}

#[gpui_kit::test]
fn five_thousand_devices_can_be_searched_from_the_palette(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    let mut document = Document::new("Large");
    let layer = document.layers.at(0).unwrap().id.clone();
    for i in 0..5000 {
        let (x, y) = (f64::from(i % 100) * 130., f64::from(i / 100) * 110.);
        let device = Device::new(DeviceType::Switch, x, y, layer.clone());
        document.devices.insert(Device { name: format!("SW-{i:04}"), ..device });
    }
    let session = bench.draw(document, cx);
    assert_eq!(names(&session, cx).len(), 5000);
    press(cx, "secondary-k");
    type_in(cx, "sw-4321");
    press(cx, "enter");
    let chosen =
        session.read_with(cx, |s, _| s.selected_devices().map(|d| d.name.clone()).collect::<Vec<_>>());
    assert_eq!(chosen, ["SW-4321"]);
}

#[gpui_kit::test]
fn settings_go_to_a_file_and_come_back_from_one(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("mine.json");
    cx.update(|_, cx| settings::change(cx, |s| (s.snap, s.name) = (true, "Robin".into())));
    cx.dispatch_action(keys::SaveSettings);
    settle(cx);
    let chosen = file.clone();
    cx.simulate_new_path_selection(|_| Some(chosen));
    settle(cx);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("nexmapSettings") && !text.contains("Robin"));

    cx.update(|_, cx| settings::change(cx, |s| (s.snap, s.name) = (false, "Sam".into())));
    press(cx, "escape");
    cx.dispatch_action(keys::ReadSettings);
    settle(cx);
    cx.simulate_path_prompt_response(move |_| Some(vec![file]));
    settle(cx);
    let now = cx.update(|_, cx| settings::get(cx));
    assert!(now.snap && now.name == "Sam");
    assert_eq!(bench.stored("settings", cx).unwrap()["snap"], true);
    button(cx, "settings-back");
    assert!(!cx.update(|_, cx| settings::get(cx).snap));
}

#[gpui_kit::test]
fn motion_is_reduced_when_the_person_says_so_whatever_the_system_says(cx: &mut TestAppContext) {
    let (_bench, cx) = open(cx, |_| {});
    for (motion, reduced) in
        [(settings::Motion::Subtle, true), (settings::Motion::Off, true), (settings::Motion::Full, false)]
    {
        cx.update(|_, cx| {
            settings::change(cx, |s| s.motion = motion);
            // As the kit does when the system answers, or is asked again.
            gpui_kit::base::apply_system_reduce_motion(cx);
            settings::system_revisited(cx);
            assert_eq!(cx.reduce_motion(), reduced);
        });
    }
}

// ---------- rack gear on the diagram ----------

#[gpui_kit::test]
fn rack_gear_is_offered_on_both_sides_and_added_in_one_step(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    let mut document = Document::new("Racks");
    nexmap_rack::templates::template("home-lab-6u").unwrap().add_to(&mut document).unwrap();
    // A design that is only racks is left alone. This one has a diagram too.
    let layer = document.layers.at(0).unwrap().id.clone();
    document.devices.insert(Device::new(DeviceType::Isp, 0., 0., layer));
    let parked =
        |s: &Session| s.document().devices.iter().filter(|d| nexmap_engine::topology::is_parked(d)).count();
    let session = bench.draw(document, cx);
    let before = session.read_with(cx, |s, _| parked(s));
    assert!(bounds(cx, "rack-offer").is_some(), "offered beside the diagram");

    // From the racks, called off: nothing changes.
    press(cx, "secondary-shift-r");
    assert!(bounds(cx, "rack-offer").is_some(), "offered beside the racks");
    button(cx, "rack-offer-show");
    settle(cx);
    assert!(bounds(cx, "onto-diagram").is_some());
    press(cx, "escape");
    assert!(bounds(cx, "onto-diagram").is_none());
    assert_eq!(session.read_with(cx, |s, _| parked(s)), before);

    button(cx, "rack-offer-show");
    settle(cx);
    button(cx, "onto-add");
    settle(cx);
    assert_eq!(bench.shell.read_with(cx, |s, _| s.showing()), Some(Side::Diagram));
    let after = session.read_with(cx, |s, _| parked(s));
    assert!(after < before, "power and patch panels stay in the rack");
    assert!(bounds(cx, "rack-offer").is_none(), "nothing is left to offer");
    press(cx, "secondary-z");
    assert_eq!(session.read_with(cx, |s, _| parked(s)), before);
}

/// It said "39 things selected" still, over an empty part of the diagram.
#[gpui_kit::test]
fn an_undo_of_added_rack_gear_goes_back_to_what_was_seen(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    let mut document = Document::new("Racks");
    cx.update(|_, cx| cx.set_reduce_motion(true));
    nexmap_rack::templates::template("ent-core-42u").unwrap().add_to(&mut document).unwrap();
    let layer = document.layers.at(0).unwrap().id.clone();
    document.devices.insert(Device::new(DeviceType::Isp, 0., 0., layer));
    let session = bench.draw(document, cx);
    let diagram = bench.shell.read_with(cx, |shell, _| shell.diagram()).unwrap();
    let canvas = diagram.read_with(cx, |diagram, _| diagram.canvas().clone());
    for by_hand in [false, true] {
        canvas.update(cx, |canvas, cx| match by_hand {
            true => canvas.set_viewport(Viewport { offset: Point { x: 700., y: 420. }, scale: 1.6 }, cx),
            false => canvas.fit(cx),
        });
        settle(cx);
        let before = canvas.read_with(cx, |c, _| c.viewport());
        button(cx, "rack-offer-show");
        settle(cx);
        button(cx, "onto-add");
        settle(cx);
        assert!(session.read_with(cx, |s, _| s.selection().len()) > 1);
        assert_ne!(canvas.read_with(cx, |c, _| c.viewport()), before);
        press(cx, "secondary-z");
        settle(cx);
        assert_eq!(session.read_with(cx, |s, _| s.selection().len()), 0);
        assert_eq!(canvas.read_with(cx, |c, _| c.viewport()), before, "by hand {by_hand}");
    }
}

#[test]
fn both_designers_have_the_same_ways_in_and_out() {
    use gpui_kit::MenuItem;
    for scope in [Scope::Diagram, Scope::Racks] {
        let menus = nexmap_app::menus::menus(scope, false, nexmap_app::menus::Offered::ALL);
        let names: Vec<String> = menus
            .iter()
            .flat_map(|m| &m.items)
            .filter_map(|i| if let MenuItem::Action { name, .. } = i { Some(name.to_string()) } else { None })
            .collect();
        for want in ["Import", "Export", "Protect with a Password", "Save a Safe Copy", "Add"] {
            assert!(names.iter().any(|n| n.starts_with(want)), "{want} in {scope:?}");
        }
    }
}

#[gpui_kit::test]
fn a_task_about_a_device_leads_back_to_it_and_outlives_it(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    let session = bench.draw(office(), cx);
    let device = session
        .read_with(cx, |s, _| s.document().devices.iter().find(|d| d.name == "FW-1").unwrap().id.clone());
    let choose = |session: &Entity<Session>, cx: &mut VisualTestContext| {
        session.update(cx, |s, cx| s.select([device.clone()].into(), false, cx));
        settle(cx);
    };
    choose(&session, cx);
    cx.dispatch_action(editor::AddTask);
    settle(cx);
    type_in(cx, "Renew the licence");
    button(cx, "task-add");
    let project = bench.shell.read_with(cx, |shell, cx| shell.project().unwrap().read(cx).id().clone());
    let tasks = |cx: &mut VisualTestContext| {
        settle(cx);
        bench.store.read_with(cx, |store, _| store.now(|l| l.tasks(&project))).unwrap()
    };
    let task = tasks(cx).remove(0);
    assert_eq!((task.title.as_str(), task.object.as_ref()), ("Renew the licence", Some(&device)));

    let lead_back = |cx: &mut VisualTestContext| -> HashSet<Id> {
        cx.dispatch_action(keys::GoHome);
        settle(cx);
        cx.dispatch_action(home::ShowTasks);
        settle(cx);
        button(cx, Box::leak(format!("at-{}", task.id).into_boxed_str()));
        settle(cx);
        let project =
            bench.shell.read_with(cx, |shell, _| shell.project().cloned()).expect("an open project");
        project.read_with(cx, |project, cx| project.session.read(cx).selection().clone())
    };
    assert_eq!(lead_back(cx), HashSet::from([device.clone()]));

    // The device goes. The task stays, and so does everything else.
    let project = bench.shell.read_with(cx, |shell, _| shell.project().cloned()).unwrap();
    let session = project.read_with(cx, |project, _| project.session.clone());
    // While something holds on to it, it cannot be opened again.
    drop(project);
    session.update(cx, |s, cx| s.edit("Delete", cx, |d| d.devices.retain(|d| d.name != "FW-1")));
    press(cx, "secondary-s");
    assert_eq!(lead_back(cx), HashSet::new());
    assert_eq!(tasks(cx).len(), 1);
}

// ---------- motion ----------

/// How many frames are asked for without any time going by. What only needs one more frame
/// stops by itself. A movement does not, as it is where it was.
fn asked(cx: &mut VisualTestContext) -> usize {
    for n in 0..12 {
        cx.run_until_parked();
        if cx.update(|window, cx| window.simulate_next_frame(cx)) == 0 {
            return n;
        }
    }
    12
}

/// Every command that can be run here, one after another, on a design with something chosen.
fn after_every_command(motion: settings::Motion, wait: Duration, cx: &mut TestAppContext) {
    /// These leave the window, or ask the system for a file or a website.
    const ELSEWHERE: [&str; 9] = [
        "Quit",
        "Open a file",
        "Save settings to a file",
        "Read settings from a file",
        "Read the guide",
        "Compare with a file",
        "Turn motion on or off",
        "Turn sound on or off",
        "Full screen",
    ];
    let (bench, cx) = open(cx, |_| {});
    cx.update(|_, cx| settings::change(cx, |s| s.motion = motion));
    let mut session = bench.draw(office(), cx);
    let mut moving = Vec::new();
    for racks in [false, true] {
        for command in Command::all().filter(|c| !ELSEWHERE.contains(&c.title)) {
            cx.dispatch_action(keys::OpenDiagram);
            if racks {
                cx.dispatch_action(keys::OpenRacks);
            }
            session.update(cx, |s, cx| {
                let some = s.document().devices.ids().take(3).cloned().collect();
                s.select(some, false, cx);
            });
            settle(cx);
            if bench.shell.read_with(cx, |shell, _| !shell.is_open()) {
                break;
            }
            cx.update(|window, cx| window.dispatch_action((command.action)(), cx));
            settle(cx);
            cx.executor().advance_clock(wait);
            cx.run_until_parked();
            if asked(cx) > 6 {
                moving.push(command.title);
            }
            press(cx, "escape");
            press(cx, "escape");
            // Some begin another design.
            if bench
                .shell
                .read_with(cx, |shell, cx| shell.project().is_none_or(|p| p.read(cx).session != session))
            {
                session = bench.draw(office(), cx);
            }
        }
    }
    assert!(moving.is_empty(), "{moving:?} still ask for frames after {wait:?}");
}

#[gpui_kit::test]
fn with_motion_off_no_command_starts_a_movement(cx: &mut TestAppContext) {
    after_every_command(settings::Motion::Off, Duration::ZERO, cx);
}

#[gpui_kit::test]
fn at_rest_no_frame_is_asked_for_after_any_command(cx: &mut TestAppContext) {
    after_every_command(settings::Motion::Full, Duration::from_secs(12), cx);
}

#[gpui_kit::test]
fn motion_is_turned_off_and_on_by_a_command_and_the_example_plays(cx: &mut TestAppContext) {
    use settings::Motion;
    let (_bench, cx) = open(cx, |_| {});
    let now = |cx: &mut VisualTestContext| cx.update(|_, cx| settings::get(cx).motion);
    cx.dispatch_action(keys::ToggleMotion);
    assert_eq!(now(cx), Motion::Off);
    cx.dispatch_action(keys::ToggleMotion);
    assert_eq!(now(cx), Motion::System);
    press(cx, "secondary-,");
    click(cx, "section-Sound and motion");
    click(cx, "motion-off");
    cx.executor().advance_clock(Duration::from_secs(12));
    settle(cx);
    assert_eq!(now(cx), Motion::Off);
    assert!(asked(cx) < 3);
    click(cx, "motion-example");
    assert!(asked(cx) < 3, "with Off it is simply there");
    click(cx, "motion-less");
    assert_eq!(now(cx), Motion::Subtle);
    assert!(asked(cx) > 6, "it plays when the choice changes");
    cx.executor().advance_clock(Duration::from_secs(1));
    assert!(asked(cx) < 3);
    click(cx, "motion-example");
    assert!(asked(cx) > 6);
}

#[gpui_kit::test]
fn what_is_closed_takes_no_press_while_it_still_fades(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    cx.update(|_, cx| settings::change(cx, |s| s.motion = settings::Motion::Full));
    let session = bench.draw(office(), cx);
    cx.executor().advance_clock(Duration::from_secs(2));
    settle(cx);
    let id = session.read_with(cx, |s, _| s.document().devices.at(2).unwrap().id.clone());
    let at = bench.shell.read_with(cx, |shell, cx| {
        shell.diagram().unwrap().read(cx).canvas().read(cx).position_of(&id).unwrap()
    });
    press(cx, "secondary-,");
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    assert!(bounds(cx, "settings").unwrap().contains(&at), "the device is behind the window");
    press(cx, "escape");
    assert!(asked(cx) > 6, "its card is still fading");
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    assert_eq!(session.read_with(cx, |s, _| s.selection().clone()), HashSet::from([id]));
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    assert!(asked(cx) < 3);
}

/// A healthy file of another program is not damaged. What can be imported is offered to be.
#[gpui_kit::test]
fn a_file_that_is_no_project_says_what_it_is(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    let folder = tempfile::tempdir().unwrap();
    let drawing = r#"<mxfile><diagram name="p"><mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/><mxCell id="2" value="core" vertex="1" parent="1"/><mxCell id="3" value="desk" vertex="1" parent="1"/><mxCell id="4" edge="1" source="2" target="3" parent="1"/></root></mxGraphModel></diagram></mxfile>"#;
    let file = |name: &str, bytes: &[u8]| {
        let path = folder.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    };
    use nexmap_import::{FileKind, file_kind};
    assert_eq!(file_kind(drawing.as_bytes(), "a.drawio"), FileKind::Importable("a draw.io diagram"));
    assert_eq!(file_kind(b"%PDF-1.7 x", "a.pdf"), FileKind::Other(Some("a PDF")));
    assert_eq!(file_kind(b"Dear Robin, call me.", "a.txt"), FileKind::Other(Some("a text")));
    assert_eq!(file_kind(b"{\"schemaVersion\": 13, \"dev", "a.nexmap"), FileKind::Other(None));

    let path = file("office.drawio", drawing.as_bytes());
    bench.shell.update_in(cx, |s, window, cx| s.open_path(path, window, cx));
    for _ in 0..4 {
        settle(cx);
    }
    // The notice slides in.
    for _ in 0..8 {
        cx.executor().advance_clock(Duration::from_millis(200));
        settle(cx);
    }
    click(cx, "import-instead");
    for _ in 0..4 {
        settle(cx);
    }
    assert!(cx.debug_bounds("import-list").is_some(), "what it would add is shown first");
}

#[gpui_kit::test]
fn a_rack_moved_beside_the_diagram_says_which_lengths_went(cx: &mut TestAppContext) {
    let mut design = office();
    let place = |id: &str| nexmap_model::Location {
        id: id.into(),
        ..nexmap_model::Location::new(id, nexmap_model::LocationKind::Room)
    };
    design.locations.extend([place("hall"), place("store")]);
    let mut ends = Vec::new();
    for rack in ["one", "two"] {
        let made = nexmap_model::Rack { id: rack.into(), ..nexmap_model::Rack::new(rack, 12) };
        design.racks.insert(nexmap_model::Rack { location_id: Some("hall".into()), ..made });
        let slot = nexmap_rack::placement::Slot::new(3, 1);
        let gear = nexmap_rack::catalogue::gear("sw-24").unwrap();
        let id = nexmap_rack::placement::mount_new(&mut design, gear, rack, &slot).unwrap();
        let iface_id = design.devices.get(id.as_str()).unwrap().interfaces[0].id.clone();
        ends.push(nexmap_model::PortRef { device_id: id, iface_id });
    }
    let (b, a) = (ends.pop().unwrap(), ends.pop().unwrap());
    nexmap_rack::cabling::connect(&mut design, a, b, "#2563eb", nexmap_engine::LengthUnit::Metres).unwrap();

    let (bench, cx) = open(cx, |_| {});
    let session = bench.draw(design, cx);
    let workbench = bench.shell.read_with(cx, |s, _| s.diagram()).unwrap();
    session.update(cx, |s, cx| {
        s.edit("Move rack", cx, |d| nexmap_rack::areas::set_place(d, "two", Some(&"store".into())));
    });
    settle(cx);
    assert_eq!(
        workbench.read_with(cx, |w, _| w.notice_words()).unwrap(),
        "1 cable now runs between rooms, so its length is not known."
    );
    session.update(cx, |s, cx| s.undo(cx));
    settle(cx);
    let said = workbench.read_with(cx, |w, _| w.notice_words());
    assert_eq!(said.as_deref(), Some("Taken back: Move rack."));
}
