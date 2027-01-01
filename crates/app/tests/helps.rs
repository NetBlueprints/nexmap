//! "What helps most?": asked, looked at, done and undone, with the pointer and without it.

#![allow(clippy::unwrap_used)]

use std::{cell::RefCell, rc::Rc, time::Duration};

use gpui_kit::{
    AppContext as _, Entity, Focusable as _, Modifiers, TestAppContext, VisualTestContext, px, size,
};
use nexmap_app::{
    editor::{Session, Tab, Workbench, WorkbenchEvent},
    helps::sample,
    rack::RackDesigner,
};
use nexmap_model::{Document, Id};
use nexmap_plan::blast::{Target, stress_test};
use nexmap_rack::{Focus, analyse};

fn init(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::editor::init(cx);
        nexmap_app::rack::init(cx);
        cx.set_reduce_motion(true);
    });
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
    }
    cx.run_until_parked();
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

fn click(cx: &mut VisualTestContext, name: &'static str) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not on screen")).center();
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

fn shown(cx: &mut VisualTestContext, name: &'static str) -> bool {
    cx.debug_bounds(name).is_some()
}

fn bench(
    document: Document,
    cx: &mut TestAppContext,
) -> (Entity<Workbench>, Entity<Session>, &mut VisualTestContext) {
    init(cx);
    let session = cx.new(|_| Session::new(document));
    let (view, cx) = cx.add_window_view({
        let session = session.clone();
        |window, cx| Workbench::new(session, window, cx)
    });
    cx.simulate_resize(size(px(1440.), px(900.)));
    settle(cx);
    (view, session, cx)
}

fn named(document: &Document, name: &str) -> Id {
    document.devices.iter().find(|d| d.name == name).unwrap().id.clone()
}

#[gpui_kit::test]
fn a_line_is_done_in_one_step_and_the_next_best_comes_up(cx: &mut TestAppContext) {
    let (view, session, cx) = bench(sample(), cx);
    view.update(cx, |b, cx| b.open_tab(Tab::Health, cx));
    settle(cx);
    assert!(!shown(cx, "helps-list"));
    click(cx, "what-helps");
    assert!(shown(cx, "help-0") && shown(cx, "help-2") && !shown(cx, "help-3"));
    let before = session.read_with(cx, |s, _| s.document().clone());
    let lost = |document: &Document| {
        stress_test(document, [&named(document, "CORE-1")], &Target::AnyExit).isolated.len()
    };
    assert_eq!(lost(&before), 4);
    // The second line is the link that ACC-2 lacks.
    click(cx, "help-add-1");
    let after = session.read_with(cx, |s, _| s.document().clone());
    assert_eq!((after.links.len(), lost(&after)), (before.links.len() + 1, 0));
    // It is said to be done until it is taken back.
    let said = |cx: &mut VisualTestContext| view.read_with(cx, |b, _| b.notice_words());
    assert_eq!(said(cx).unwrap(), "Done: a second link from ACC-2 to CORE-2.");
    session.update(cx, |s, cx| assert!(s.undo(cx)));
    settle(cx);
    assert_eq!(said(cx).as_deref(), Some("Taken back: Add a second link."));
    session.update(cx, |s, cx| assert!(s.redo(cx)));
    settle(cx);
    assert!(shown(cx, "help-1") && !shown(cx, "help-2"), "it is not said again");
    // The keyboard is still on the list, and Enter does the first line.
    press(cx, "enter");
    assert_eq!(session.read_with(cx, |s, _| s.document().devices.len()), before.devices.len() + 1);
    session.update(cx, |s, cx| {
        assert!(s.undo(cx) && s.undo(cx));
        assert!(*s.document() == before, "each was one step");
    });
    settle(cx);
    assert!(shown(cx, "help-2"), "and undone, all of it is said again");
    press(cx, "escape");
    assert!(!shown(cx, "helps-list") && shown(cx, "what-helps"));
}

#[gpui_kit::test]
fn from_the_keyboard_alone_and_with_a_test_the_list_goes(cx: &mut TestAppContext) {
    let (view, session, cx) = bench(sample(), cx);
    cx.update(|window, cx| view.focus_handle(cx).focus(window, cx));
    cx.dispatch_action(nexmap_app::editor::WhatHelps);
    settle(cx);
    let before = session.read_with(cx, |s, _| s.document().links.len());
    press(cx, "down down down up enter");
    assert_eq!(session.read_with(cx, |s, _| s.document().links.len()), before + 1, "the second of three");
    view.update(cx, |b, cx| b.canvas().clone().update(cx, |c, cx| c.start_stress_test(cx)));
    settle(cx);
    assert!(!shown(cx, "helps-list"));
}

#[gpui_kit::test]
fn the_racks_have_the_same_for_their_power(cx: &mut TestAppContext) {
    init(cx);
    let session = cx.new(|_| Session::new(sample()));
    let (view, cx) = cx.add_window_view({
        let session = session.clone();
        |window, cx| RackDesigner::new(session, window, cx)
    });
    cx.simulate_resize(size(px(1440.), px(900.)));
    settle(cx);
    cx.update(|window, cx| view.update(cx, |racks, cx| racks.ask_what_helps(window, cx)));
    settle(cx);
    assert!(shown(cx, "help-0") && !shown(cx, "help-1"), "only what is about the racks");
    let dark = |cx: &mut VisualTestContext| {
        let document = session.read_with(cx, |s, _| s.document().clone());
        analyse(&document, Focus::default()).failures.iter().map(|f| f.dark.len()).sum::<usize>()
    };
    assert_eq!(dark(cx), 1);
    click(cx, "help-add-0");
    assert_eq!(dark(cx), 0);
    let said = |cx: &mut VisualTestContext| view.read_with(cx, |r, _| r.notice_words());
    assert!(said(cx).unwrap().starts_with("Done: "));
    session.update(cx, |s, cx| assert!(s.undo(cx)));
    settle(cx);
    assert_eq!((dark(cx), said(cx).as_deref()), (1, Some("Taken back: Plug in the second supplies.")));
    session.update(cx, |s, cx| assert!(s.redo(cx)));
    settle(cx);
    assert!(shown(cx, "helps-list") && !shown(cx, "help-0"), "and says that nothing is left to do");
    click(cx, "helps-close");
    assert!(shown(cx, "rack-what-helps"));
    click(cx, "rack-what-helps");
    press(cx, "escape");
    assert!(shown(cx, "rack-what-helps") && !shown(cx, "helps-list"));
}

#[gpui_kit::test]
fn edits_begin_it_anew_and_leaving_ends_it(cx: &mut TestAppContext) {
    let (view, session, cx) = bench(sample(), cx);
    cx.update(|window, cx| view.update(cx, |b, cx| b.ask_what_helps(window, cx)));
    settle(cx);
    let helps = |cx: &mut VisualTestContext| {
        view.read_with(cx, |b, cx| b.panel().read(cx).what_helps().read(cx).lines())
    };
    assert_eq!(helps(cx), Some(3));
    // Between an edit and its answer nothing can be done with the lines of before.
    session.update(cx, |s, cx| {
        let id = named(s.document(), "ACC-2");
        s.edit("Delete", cx, |d| d.remove_devices(&[id].into()));
    });
    cx.update(|_, cx| {
        let helps = view.read(cx).panel().read(cx).what_helps().clone();
        assert_eq!(helps.read(cx).lines(), None);
        assert!(!helps.update(cx, |h, cx| h.add(0, cx)));
    });
    settle(cx);
    assert_eq!(helps(cx), Some(2));
    view.update(cx, |b, cx| b.open_tab(Tab::Checks, cx));
    settle(cx);
    assert_eq!(helps(cx), None);
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
}

/// The diagram has no fault, and yet two machines in the rack run on nothing.
#[gpui_kit::test]
fn nothing_is_all_clear_while_gear_has_no_power(cx: &mut TestAppContext) {
    let whole = sample();
    let mut short = whole.clone();
    let strips: Vec<Id> =
        short.devices.iter().filter(|d| nexmap_rack::gear::is_pdu(d)).map(|d| d.id.clone()).collect();
    for strip in strips {
        short.devices.update(strip.as_str(), |d| d.interfaces.truncate(2));
    }
    assert!(nexmap_rack::without_power(&whole).is_empty());
    let dark = nexmap_rack::without_power(&short);
    assert_eq!(dark.len(), 2);
    let (view, session, cx) = bench(short, cx);
    let words = |cx: &mut VisualTestContext| cx.update(|_, cx| view.read(cx).verdict(cx));
    assert_eq!(words(cx), "2 devices in the racks have no power");
    assert!(shown(cx, "next-power"));
    let went = Rc::new(RefCell::new(Vec::new()));
    let heard = went.clone();
    let _listening = cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &WorkbenchEvent, _| heard.borrow_mut().push(event.clone()))
    });
    click(cx, "next-power");
    view.update(cx, |b, cx| b.open_tab(Tab::Checks, cx));
    settle(cx);
    click(cx, "show-no-power");
    assert_eq!(*went.borrow(), vec![WorkbenchEvent::WithoutPower(dark); 2]);
    // With power for all of it, it is clear.
    session.update(cx, |s, cx| s.edit("Power", cx, |d| *d = whole.clone()));
    settle(cx);
    assert_eq!(words(cx), "All clear");
    assert!(!shown(cx, "next-power") && !shown(cx, "show-no-power"));
}

/// What a suggestion is about gets selected, and the list stays, so the next one is a press away.
#[gpui_kit::test]
fn the_suggestions_stay_while_they_show_what_they_are_about(cx: &mut TestAppContext) {
    init(cx);
    let session = cx.new(|_| Session::new(sample()));
    let (view, cx) = cx.add_window_view({
        let session = session.clone();
        |window, cx| RackDesigner::new(session, window, cx)
    });
    cx.simulate_resize(size(px(1440.), px(900.)));
    settle(cx);
    let gear: Vec<Id> = session.read_with(cx, |s, _| {
        s.document().devices.iter().filter(|d| d.rack_id.is_some()).map(|d| d.id.clone()).take(2).collect()
    });
    assert!(!shown(cx, "rack-what-helps"));
    view.update(cx, |racks, cx| racks.show_suggested(&gear, cx));
    settle(cx);
    assert!(shown(cx, "rack-what-helps"));
    assert_eq!(session.read_with(cx, |s, _| s.selection().len()), 2);
}

/// Beside the details the list goes on, and neither shows on the racks nor turns them.
#[gpui_kit::test]
fn what_helps_shows_nothing_on_the_racks_beside_the_details(cx: &mut TestAppContext) {
    init(cx);
    let mut document = nexmap_rack::rooms::room("server-room").unwrap().document(Default::default());
    let strips = document
        .devices
        .iter()
        .filter(|d| nexmap_rack::gear::is_pdu(d) && d.power_feed == Some(nexmap_model::PowerFeed::B));
    for id in strips.map(|d| d.id.clone()).collect::<Vec<_>>() {
        document.devices.remove(id.as_str());
    }
    let session = cx.new(|_| Session::new(document));
    let (view, cx) = cx.add_window_view({
        let session = session.clone();
        |window, cx| RackDesigner::new(session, window, cx)
    });
    cx.simulate_resize(size(px(1440.), px(900.)));
    settle(cx);
    cx.update(|window, cx| view.update(cx, |racks, cx| racks.ask_what_helps(window, cx)));
    settle(cx);
    let proposing = |cx: &mut VisualTestContext| view.read_with(cx, |racks, _| racks.is_proposing());
    assert!(proposing(cx), "a strip helps");
    assert_eq!(view.read_with(cx, |racks, _| racks.side()), nexmap_rack::Side::Rear);
    // Something is selected, so the details are shown, and it is looked at from the front.
    let one = session.read_with(cx, |s, _| s.document().devices.iter().next().unwrap().id.clone());
    session.update(cx, |s, cx| s.select([one.clone()].into(), false, cx));
    view.update(cx, |racks, cx| racks.show_side(nexmap_rack::Side::Front, cx));
    settle(cx);
    assert!(!proposing(cx));
    session.update(cx, |s, cx| {
        s.edit("Name", cx, |d| {
            d.devices.update(one.as_str(), |d| d.name = "New".into());
        })
    });
    settle(cx);
    assert_eq!(view.read_with(cx, |racks, _| racks.side()), nexmap_rack::Side::Front);
}
