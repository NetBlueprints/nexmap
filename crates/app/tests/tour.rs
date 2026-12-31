//! The tours: that every step points at something and can be done, that they come once and
//! only to someone new, and that a sample leaves nothing behind. Over a library on disk.

#![allow(clippy::unwrap_used)]

use std::{cell::RefCell, rc::Rc, time::Duration};

use gpui_kit::{
    AppContext as _, Entity, Modifiers, Pixels, Size, TestAppContext, VisualTestContext, component::Root, px,
    size,
};
use nexmap_app::{
    editor, home, rack,
    running::TypedView,
    settings,
    shell::{self, Shell, Side, Then},
    store::Store,
    tour::{self, DIAGRAM, PORTS, RACKS, Tour, TourCard},
    transfer,
};
use nexmap_library::{Library, NewProject, Places};
use nexmap_model::{Document, Id};
use nexmap_plan::templates;
use nexmap_rack::rooms;
use serde_json::json;

struct Bench {
    shell: Entity<Shell>,
    store: Entity<Store>,
    folder: tempfile::TempDir,
}

fn open_as(
    cx: &mut TestAppContext,
    new_here: bool,
    fill: impl FnOnce(&mut Library),
) -> (Bench, &mut VisualTestContext) {
    let folder = tempfile::tempdir().unwrap();
    let places = Places { data: folder.path().join("data"), library: folder.path().join("designs") };
    let (mut library, _) = Library::open(places.clone()).unwrap();
    if !new_here {
        library.set_setting("profile", &json!({ "look": "dark", "name": "Robin" })).unwrap();
        library.set_setting("updates", &json!({ "ran": env!("CARGO_PKG_VERSION") })).unwrap();
    }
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
    cx.simulate_resize(size(px(1440.), px(900.)));
    let shell = slot.borrow().clone().unwrap();
    settle(cx);
    settle(cx);
    (Bench { shell, store, folder }, cx)
}

fn open(cx: &mut TestAppContext, fill: impl FnOnce(&mut Library)) -> (Bench, &mut VisualTestContext) {
    open_as(cx, false, fill)
}

/// Draws until nothing has moved: the card finds its place from the frame before.
fn settle(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        cx.update(|window, cx| window.simulate_next_frame(cx));
    }
    cx.run_until_parked();
}

fn wait(cx: &mut VisualTestContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    settle(cx);
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

fn shown(cx: &mut VisualTestContext, name: &'static str) -> bool {
    cx.debug_bounds(name).is_some()
}

fn click(cx: &mut VisualTestContext, name: &'static str) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not on screen")).center();
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

fn add(library: &mut Library, document: Document) -> Id {
    library.create_project(document, &NewProject::default()).unwrap().project.id().clone()
}

impl Bench {
    fn card(&self, cx: &mut VisualTestContext) -> Option<Entity<TourCard>> {
        self.shell.read_with(cx, |shell, _| shell.tour().cloned())
    }

    fn at(&self, cx: &mut VisualTestContext) -> Option<usize> {
        let card = self.card(cx)?;
        Some(card.read_with(cx, |card, _| card.at()))
    }

    fn take(&self, tour: &'static Tour, cx: &mut VisualTestContext) {
        cx.update(|window, cx| self.shell.update(cx, |s, cx| s.take_tour(Some(tour), window, cx)));
        settle(cx);
    }

    fn go(&self, id: &Id, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            self.shell.update(cx, |s, cx| s.open_project(id.clone(), Then::Show, window, cx))
        });
        settle(cx);
        settle(cx);
    }

    /// A new design with a rack, and five switches that have no place in it yet.
    fn racks_with_gear_waiting(&self, cx: &mut VisualTestContext) {
        let mut document = rooms::room("home-lab").unwrap().document(Default::default());
        let layer = document.layers.at(0).unwrap().id.clone();
        for i in 0..5 {
            let device = nexmap_model::Device::new(nexmap_model::DeviceType::Switch, 0., 0., layer.clone());
            document.devices.insert(nexmap_model::Device { name: format!("Switch {i}"), ..device });
        }
        cx.update(|window, cx| {
            self.shell.update(cx, |s, cx| {
                s.create_as(document, Some(nexmap_app::start::Making::Racks), window, cx);
            })
        });
        settle(cx);
    }

    fn projects(&self, cx: &mut VisualTestContext) -> usize {
        self.store.read_with(cx, |store, _| store.now(|l| l.projects(&Default::default()))).unwrap().len()
    }
}

/// What the step points at, if it can be seen.
fn pointed_at(bench: &Bench, cx: &mut VisualTestContext) -> Option<&'static str> {
    let card = bench.card(cx)?;
    card.read_with(cx, |card, cx| card.step()?.at.iter().copied().find(|id| tour::found(id, cx).is_some()))
}

fn walk(bench: &Bench, tour: &'static Tour, size: Size<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_resize(size);
    settle(cx);
    bench.take(tour, cx);
    for (i, step) in tour.steps.iter().enumerate() {
        assert_eq!(bench.at(cx), Some(i), "{}", tour.key);
        let found = pointed_at(bench, cx);
        assert!(found.is_some(), "{} step {}: none of {:?} is on the screen", tour.key, i + 1, step.at);
        assert!(shown(cx, found.unwrap()), "the tests know it by the same name");
        let card = cx.debug_bounds("tour-card").expect("the card");
        let inside = card.left() >= px(0.) && card.top() >= px(0.);
        assert!(inside && card.right() <= size.width && card.bottom() <= size.height, "{card:?}");
        if step.stands != tour::Stands::Away {
            let target = cx.update(|_, cx| tour::found(found.unwrap(), cx)).unwrap();
            assert!(!card.intersects(&target), "{} step {} hides what it is about", tour.key, i + 1);
        }
        click(cx, "tour-next");
    }
    assert!(bench.card(cx).is_none(), "the last one ends it");
}

#[gpui_kit::test]
fn every_step_points_at_something_that_is_there(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    for size in [size(px(1440.), px(900.)), size(px(880.), px(600.))] {
        for tour in tour::all() {
            walk(&bench, tour, size, cx);
        }
    }
}

/// Whoever has Lifelines off in the settings is not shown it by the tour of what is new. Its
/// own tour is there for whoever has a design with services.
#[gpui_kit::test]
fn a_tour_leaves_out_lifelines_where_it_is_off(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    cx.update(|_, cx| nexmap_app::settings::change(cx, |s| s.services = false));
    bench.take(&tour::MOTION, cx);
    let mut steps = 0;
    while let Some(card) = bench.card(cx) {
        let of_lifelines = card.read_with(cx, |card, _| card.step().unwrap().is_of_lifelines());
        assert!(!of_lifelines && pointed_at(&bench, cx).is_some(), "step {steps}");
        assert_eq!(bench.shell.read_with(cx, |s, _| s.showing()), Some(Side::Diagram), "step {steps}");
        click(cx, "tour-next");
        steps += 1;
    }
    assert_eq!(steps, tour::MOTION.steps.len() - 2);
    bench.take(&tour::SERVICES, cx);
    assert!(bench.card(cx).is_some());
}

#[gpui_kit::test]
fn every_step_can_be_done_and_goes_on_by_itself(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    for tour in tour::all() {
        bench.take(tour, cx);
        let last = tour.steps.len() - 1;
        for (i, step) in tour.steps.iter().enumerate() {
            assert_eq!(bench.at(cx), Some(i), "{}", tour.key);
            if step.try_it.is_none() {
                if i < last {
                    click(cx, "tour-next");
                }
                continue;
            }
            let card = bench.card(cx).unwrap();
            assert!(!card.read_with(cx, |card, _| card.is_done()), "{} step {}", tour.key, i + 1);
            click(cx, "tour-act");
            if step.at == ["sheet-more"] {
                // The window with the list is in front for as long as it is wanted. What one types
                // is for the list, the tour does not go on behind it, and Escape closes it.
                wait(cx, 9_000);
                assert!(shown(cx, "typing-example") && !shown(cx, "tour-card"));
                assert_eq!(bench.at(cx), Some(i));
                assert!(!card.read_with(cx, |card, _| card.is_done()));
                cx.simulate_input("v");
                settle(cx);
                let view = bench.shell.read_with(cx, |s, _| s.on_top::<TypedView>()).expect("the list");
                assert_eq!(view.read_with(cx, |v, cx| v.text(cx)), "v");
                view.update_in(cx, |v, window, cx| v.set_text("", window, cx));
                press(cx, "escape");
                assert!(!shown(cx, "typing-example"));
            }
            assert!(card.read_with(cx, |card, _| card.is_done()), "{} step {}", tour.key, i + 1);
            assert_eq!(bench.at(cx), Some(i), "there is time to see what came of it");
            wait(cx, 5_000);
            if step.at == ["issues"] {
                assert_eq!(bench.at(cx), Some(i), "the list is there to be read");
                click(cx, "tour-next");
            }
            if tour.key == "news-0.7.0" && i == last {
                // It opened the settings, which are in front for as long as they are wanted.
                assert!(shown(cx, "motion-example") && !shown(cx, "tour-card"));
                press(cx, "escape");
            }
            if i == last {
                assert_eq!(bench.at(cx), Some(i), "the last one waits for the person");
            }
        }
        click(cx, "tour-next");
        assert!(bench.card(cx).is_none());
    }
}

/// The bays of the sample wait for cards, so a card fills one in place of a blank.
#[gpui_kit::test]
fn any_part_of_the_list_does_for_the_step_that_asks_for_one(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    for part in ["parts-add-psu", "parts-add-nic-2-rj45", "parts-add-nic-2-sfpp"] {
        bench.take(&PORTS, cx);
        click(cx, "tour-next");
        let card = bench.card(cx).unwrap();
        assert!(!card.read_with(cx, |card, _| card.is_done()));
        click(cx, part);
        assert!(card.read_with(cx, |card, _| card.is_done()), "{part}");
        wait(cx, 5_000);
        assert_eq!(bench.at(cx), Some(2), "{part}");
        click(cx, "tour-skip");
    }
}

#[gpui_kit::test]
fn someone_new_is_shown_round_once(cx: &mut TestAppContext) {
    let (bench, cx) = open_as(cx, true, |_| {});
    // The third is how much may move, as motion is reduced here.
    press(cx, "enter enter enter");
    assert!(bench.card(cx).is_none(), "the design comes first");
    wait(cx, 1_000);
    assert_eq!(bench.card(cx).unwrap().read_with(cx, |c, _| c.tour().key), DIAGRAM.key);
    // Working on goes along, and Escape ends it.
    click(cx, "library-switch");
    press(cx, "escape");
    assert!(bench.card(cx).is_none());
    let seen = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| settings::get(cx).tours.iter().cloned().collect::<Vec<_>>())
    };
    assert_eq!(seen(cx), ["diagram"]);
    wait(cx, 5_000);
    assert!(bench.card(cx).is_none(), "once is enough");
    // The racks have one of their own, once there is something in them.
    click(cx, "add-side");
    wait(cx, 1_000);
    assert!(bench.card(cx).is_none(), "there is nothing in them yet");
    let row = rooms::room("home-lab").unwrap().document(Default::default());
    cx.update(|window, cx| {
        bench.shell.update(cx, |s, cx| s.create_as(row, Some(nexmap_app::start::Making::Racks), window, cx))
    });
    settle(cx);
    wait(cx, 1_000);
    assert_eq!(bench.card(cx).unwrap().read_with(cx, |c, _| c.tour().key), RACKS.key);
    press(cx, "escape");
    let stored = bench.store.read_with(cx, |store, _| store.now(|l| l.setting("settings"))).unwrap();
    assert_eq!(stored.unwrap()["tours"], json!(["diagram", "racks"]));
}

#[gpui_kit::test]
fn nobody_else_is_shown_round_without_asking(cx: &mut TestAppContext) {
    // Someone who was here before there were tours.
    let (bench, cx) = open(cx, |_| {});
    let design = templates::build("home").unwrap();
    cx.update(|window, cx| bench.shell.update(cx, |s, cx| s.create(design, window, cx)));
    settle(cx);
    wait(cx, 3_000);
    assert!(bench.card(cx).is_none());
}

#[gpui_kit::test]
fn a_file_from_elsewhere_opens_without_a_tour(cx: &mut TestAppContext) {
    let (bench, cx) = open_as(cx, true, |_| {});
    let path = bench.folder.path().join("Harbour office.nexmap");
    std::fs::write(&path, nexmap_model::to_json(&templates::build("small-office").unwrap()).unwrap())
        .unwrap();
    cx.update(|window, cx| bench.shell.update(cx, |s, cx| s.open_from_system(vec![path], window, cx)));
    // The third is how much may move, as motion is reduced here.
    press(cx, "enter enter enter");
    settle(cx);
    wait(cx, 3_000);
    assert!(bench.shell.read_with(cx, |s, _| s.is_open()) && bench.card(cx).is_none());
}

#[gpui_kit::test]
fn a_sample_leaves_nothing_behind_and_gives_back_what_was_there(cx: &mut TestAppContext) {
    let mut id = Id::default();
    let (bench, cx) = open(cx, |l| id = add(l, templates::build("small-office").unwrap()));
    // From the library, and back to it.
    bench.take(&PORTS, cx);
    assert!(!bench.shell.read_with(cx, |s, _| s.is_home()));
    press(cx, "secondary-s");
    press(cx, "escape");
    assert!(bench.shell.read_with(cx, |s, _| s.is_home()));
    assert_eq!(bench.projects(cx), 1);

    // From a design with work in it that is not saved.
    bench.go(&id, cx);
    let session = bench.shell.read_with(cx, |s, cx| s.project().unwrap().read(cx).session.clone());
    session.update(cx, |s, cx| s.edit("Rename", cx, |d| d.project.name = "Quarry lab".into()));
    settle(cx);
    let before = session.read_with(cx, |s, _| s.document().clone());
    bench.take(&RACKS, cx);
    assert!(bench.shell.read_with(cx, |s, _| s.project().is_none()));
    click(cx, "tour-act");
    click(cx, "tour-skip");
    let (now, side) =
        bench.shell.read_with(cx, |s, cx| (s.project().unwrap().read(cx).session.clone(), s.showing()));
    assert_eq!((now.entity_id(), side), (session.entity_id(), Some(Side::Diagram)));
    now.read_with(cx, |s, _| assert!(*s.document() == before && s.has_unsaved_changes()));

    // Leaving from inside it goes on from what is behind it.
    bench.take(&DIAGRAM, cx);
    press(cx, "secondary-shift-h");
    assert!(bench.shell.read_with(cx, |s, _| s.is_home()) && bench.card(cx).is_none());
    assert_eq!(bench.projects(cx), 1);
    bench.go(&id, cx);
    let kept = bench.shell.read_with(cx, |s, cx| s.project().unwrap().read(cx).session.clone());
    kept.read_with(cx, |s, _| assert_eq!(s.document().project.name, "Quarry lab"));
}

#[gpui_kit::test]
fn the_card_steps_aside_and_comes_back(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    bench.take(&DIAGRAM, cx);
    assert!(shown(cx, "tour-card"));
    press(cx, "secondary-k");
    assert!(shown(cx, "palette") && !shown(cx, "tour-card"));
    // This Escape is for the palette.
    press(cx, "escape");
    assert!(!shown(cx, "palette") && shown(cx, "tour-card"));
    // From the keyboard, forwards.
    press(cx, "alt-enter");
    assert_eq!(bench.at(cx), Some(1));
    click(cx, "tour-back");
    assert_eq!(bench.at(cx), Some(0));
    for _ in 0..5 {
        press(cx, "alt-enter");
    }
    // The last step has nothing to try, so Enter alone ends it.
    press(cx, "enter");
    assert!(bench.card(cx).is_none());
}

/// The card is about one designer. It is not in the way in another, and waits.
#[gpui_kit::test]
fn the_card_stays_with_the_designer_it_is_about(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    for tour in tour::all() {
        bench.take(tour, cx);
        assert!(shown(cx, "tour-card"), "{}", tour.key);
        for side in [Side::Diagram, Side::Racks, Side::Services, Side::Floors, tour.side] {
            bench.shell.update_in(cx, |shell, window, cx| shell.turn_to(side, window, cx));
            settle(cx);
            assert_eq!(shown(cx, "tour-card"), side == tour.side, "{} in {side:?}", tour.key);
        }
        press(cx, "escape");
        assert!(bench.card(cx).is_none(), "{}", tour.key);
    }
}

#[test]
fn the_sample_has_ports_that_do_not_go_together_and_several_kinds_of_cable() {
    let sample = tour::news_sample();
    assert!(tour::unlike_ports(&sample).is_some());
    let kinds: std::collections::HashSet<_> =
        nexmap_rack::joining::marks(&sample).into_values().map(|m| m.colour).collect();
    assert!(kinds.len() >= 3, "{kinds:?}");
    assert!(std::ptr::eq(tour::for_version("0.5.1").unwrap(), &PORTS));
    assert_eq!(tour::for_version("0.7.0").unwrap().key, "news-0.7.0");
    assert_eq!(tour::for_version("0.7.1").unwrap().key, "news-0.7.0");
    assert!(tour::for_version("0.7.2").is_none(), "it would show nothing of 0.7.2");
    assert!(tour::for_version("0.7.3").is_none(), "it would show nothing of 0.7.3");
    assert!(tour::for_version("0.7.4").is_none(), "it would show nothing of 0.7.4");
    assert_eq!(tour::for_version("0.8.0").unwrap().key, "news-0.8.0");
    assert_eq!(tour::for_version("0.9.0").unwrap().key, "news-0.9.0");
}

#[gpui_kit::test]
fn gear_that_waited_for_a_place_counts_and_a_full_rack_is_no_dead_end(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    bench.take(&RACKS, cx);
    press(cx, "alt-enter");
    let session = bench.shell.read_with(cx, |s, cx| s.diagram().unwrap().read(cx).session().clone());
    // A switch from the first tour, which has no rack yet.
    let id = session.update(cx, |s, cx| {
        let layer = s.document().layers.at(0).unwrap().id.clone();
        let device = nexmap_model::Device::new(nexmap_model::DeviceType::Switch, 0., 0., layer);
        let id = device.id.clone();
        s.edit("Add", cx, |d| drop(d.devices.insert(device)));
        id
    });
    settle(cx);
    let done = |cx: &mut VisualTestContext| bench.card(cx).unwrap().read_with(cx, |c, _| c.is_done());
    assert!(!done(cx), "it is not in the rack yet");
    session.update(cx, |s, cx| {
        let rack = s.document().racks.ids().next().cloned();
        s.edit("Place", cx, |d| {
            d.devices.update(id.as_str(), |d| (d.rack_id, d.ru) = (rack, Some(2)));
        });
    });
    settle(cx);
    assert!(done(cx));

    // The same step in a rack with no unit free.
    press(cx, "escape");
    bench.take(&RACKS, cx);
    press(cx, "alt-enter");
    let session = bench.shell.read_with(cx, |s, cx| s.diagram().unwrap().read(cx).session().clone());
    session.update(cx, |s, cx| {
        s.edit("Fill", cx, |d| {
            let rack = d.racks.at(0).unwrap().clone();
            let gear = nexmap_rack::catalogue::gear("sw-8").unwrap();
            for ru in 1..=rack.ru_height {
                let _ = nexmap_rack::placement::mount_new(d, gear, rack.id.as_str(), &gear.slot(ru, 1));
            }
        });
    });
    press(cx, "alt-enter");
    click(cx, "tour-back");
    assert!(!done(cx));
    click(cx, "tour-act");
    assert!(done(cx));
    session.read_with(cx, |s, _| assert_eq!(s.document().racks.len(), 2));
}

/// The office that one can begin with has a floor. Its tour comes the first time that is opened.
#[gpui_kit::test]
fn the_tour_of_the_floors_comes_with_the_first_floor(cx: &mut TestAppContext) {
    let (bench, cx) = open_as(cx, true, |_| {});
    press(cx, "enter enter enter");
    let office = shell::starter(nexmap_app::intro::Place::Office);
    cx.update(|window, cx| {
        bench.shell.update(cx, |s, cx| {
            s.create_as(office, Some(nexmap_app::start::Making::Floors), window, cx);
        })
    });
    settle(cx);
    wait(cx, 1_000);
    assert_eq!(bench.card(cx).unwrap().read_with(cx, |c, _| c.tour().key), tour::FLOORS.key);
    // All of it can be done there too, by whoever would rather watch.
    for step in 0..4 {
        assert_eq!(bench.at(cx), Some(step));
        assert!(pointed_at(&bench, cx).is_some(), "step {step}");
        click(cx, "tour-act");
        assert!(bench.card(cx).unwrap().read_with(cx, |c, _| c.is_done()), "step {step}");
        press(cx, "alt-enter");
    }
    press(cx, "escape");
    // What came with this version is the same, and so is not news to them.
    let seen = cx.update(|_, cx| settings::get(cx).tours.contains(tour::NEWS.key));
    assert!(bench.card(cx).is_none() && seen);
}

/// It comes as the racks open or not at all, and the list of what waits stays in sight.
#[gpui_kit::test]
fn the_tour_of_the_racks_comes_as_they_open_and_leaves_the_list_free(cx: &mut TestAppContext) {
    let (bench, cx) = open_as(cx, true, |_| {});
    press(cx, "enter enter enter");
    bench.racks_with_gear_waiting(cx);
    assert!(shown(cx, "rack-unplaced"), "gear waits");
    wait(cx, 1_000);
    let card = cx.debug_bounds("tour-card").expect("the tour");
    let list = cx.debug_bounds("rack-unplaced").unwrap();
    assert!(!card.intersects(&list), "{card:?} covers {list:?}");
}

#[gpui_kit::test]
fn no_tour_comes_after_the_first_thing_somebody_does(cx: &mut TestAppContext) {
    let (bench, cx) = open_as(cx, true, |_| {});
    press(cx, "enter enter enter");
    let none = |bench: &Bench, cx: &mut VisualTestContext, after: &str| {
        for _ in 0..8 {
            wait(cx, 3_000);
            assert!(bench.card(cx).is_none(), "in the middle of work, after {after}");
        }
    };
    let session = |bench: &Bench, cx: &mut VisualTestContext| {
        bench.shell.read_with(cx, |s, cx| s.diagram().unwrap().read(cx).session().clone())
    };
    // Something is put in the rack at once.
    bench.racks_with_gear_waiting(cx);
    session(&bench, cx).update(cx, |s, cx| {
        s.edit("Place", cx, |d| {
            let rack = d.racks.ids().next().cloned();
            let next = d.devices.iter().find(|d| d.rack_id.is_none()).map(|d| d.id.clone()).unwrap();
            d.devices.update(next.as_str(), |d| (d.rack_id, d.ru) = (rack, Some(1)));
        });
    });
    settle(cx);
    none(&bench, cx, "an edit");
    // Over to the diagram and back, which opens nothing new.
    for side in [Side::Diagram, Side::Racks] {
        bench.shell.update_in(cx, |s, window, cx| s.turn_to(side, window, cx));
        settle(cx);
        none(&bench, cx, "a look at the other side");
    }
    // Something is chosen, and nothing changed.
    bench.racks_with_gear_waiting(cx);
    session(&bench, cx).update(cx, |s, cx| {
        let first = s.document().devices.ids().next().cloned();
        s.select(first.into_iter().collect(), false, cx);
    });
    settle(cx);
    none(&bench, cx, "a click");
    // The first gear in racks that were empty.
    let empty = nexmap_model::Document::new("Lab");
    cx.update(|window, cx| {
        bench.shell.update(cx, |s, cx| {
            s.create_as(empty, Some(nexmap_app::start::Making::Racks), window, cx);
        })
    });
    settle(cx);
    session(&bench, cx).update(cx, |s, cx| {
        s.edit("First", cx, |d| *d = rooms::room("home-lab").unwrap().document(Default::default()));
    });
    settle(cx);
    none(&bench, cx, "the first device");
}

#[gpui_kit::test]
fn no_tour_begins_over_a_window_in_use(cx: &mut TestAppContext) {
    let (bench, cx) = open_as(cx, true, |_| {});
    press(cx, "enter enter enter");
    let row = rooms::room("home-lab").unwrap().document(Default::default());
    cx.update(|window, cx| {
        bench.shell.update(cx, |s, cx| s.create_as(row, Some(nexmap_app::start::Making::Racks), window, cx))
    });
    settle(cx);
    cx.update(|window, cx| window.dispatch_action(Box::new(nexmap_app::rack::AddRack), cx));
    settle(cx);
    wait(cx, 5_000);
    assert!(bench.card(cx).is_none(), "a rack is being chosen");
    press(cx, "escape");
    wait(cx, 5_000);
    assert!(bench.card(cx).is_none(), "and whoever did that is at work");
}

/// A screen of 1280 by 800 with a scale of 150%, less the bar of the desktop.
#[gpui_kit::test]
fn the_first_questions_fit_a_small_screen(cx: &mut TestAppContext) {
    let (_, cx) = open_as(cx, true, |_| {});
    cx.simulate_resize(size(px(853.), px(485.)));
    settle(cx);
    for question in 1..=2 {
        let button = cx.debug_bounds("intro-next").unwrap();
        assert!(button.bottom() < px(480.), "question {question}: {button:?}");
        press(cx, "enter");
    }
}

/// By hand, with the buttons of the racks themselves, and back again.
#[gpui_kit::test]
fn the_tour_of_moves_goes_on_with_what_somebody_does_in_the_racks(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    bench.take(&tour::MOVES, cx);
    let done = |cx: &mut VisualTestContext| bench.card(cx).unwrap().read_with(cx, |c, _| c.is_done());
    click(cx, "tour-next");
    // Escape is for the question. The tour stays.
    press(cx, "escape");
    assert!(!shown(cx, "rack-matter") && shown(cx, "tour-card") && !done(cx));
    click(cx, "tour-back");
    click(cx, "tour-next");
    click(cx, "rack-swap");
    assert!(done(cx) && shown(cx, "rack-take-along"));
    wait(cx, 5_000);
    click(cx, "rack-take-along");
    assert!(done(cx));
    // Whoever goes back is asked again.
    click(cx, "tour-back");
    assert!(shown(cx, "rack-swap"));
    click(cx, "tour-next");
    assert!(shown(cx, "rack-take-along"));
    click(cx, "tour-next");
    assert!(!shown(cx, "rack-matter"));
    click(cx, "rack-in-stock-0");
    cx.simulate_input("3");
    press(cx, "enter");
    assert!(done(cx));
    wait(cx, 6_000);
    assert_eq!(bench.shell.read_with(cx, |s, _| s.showing()), Some(Side::Services));
    click(cx, "tour-back");
    assert_eq!(bench.shell.read_with(cx, |s, _| s.showing()), Some(Side::Racks));
}

/// Somebody who has the floors off is not taken to them, and is told how they come back.
#[gpui_kit::test]
fn what_is_new_shows_no_floors_to_whoever_has_them_off(cx: &mut TestAppContext) {
    let (bench, cx) = open_as(cx, false, |l| {
        l.set_setting("settings", &json!({ "floors": false })).unwrap();
    });
    bench.take(&tour::NEWS, cx);
    assert!(bench.card(cx).is_none() && shown(cx, "floors-on"));
    assert!(!cx.update(|_, cx| settings::get(cx).floors), "nothing is switched on unasked");
    // The other tours are as they were.
    bench.take(&RACKS, cx);
    assert!(shown(cx, "tour-card"));
    press(cx, "escape");

    click(cx, "floors-on");
    assert!(cx.update(|_, cx| settings::get(cx).floors));
    assert_eq!(bench.card(cx).unwrap().read_with(cx, |c, _| c.tour().key), tour::NEWS.key);
    wait(cx, 1_000);
    assert!(!shown(cx, "floors-on"));
}
