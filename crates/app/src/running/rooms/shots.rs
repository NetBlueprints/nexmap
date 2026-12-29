//! Pictures of the moments of a mishap, in a home, an office and a large design.

use gpui_kit::{AnyView, App, AppContext as _, Context, Entity, Window};
use nexmap_model::Document;
use nexmap_running::{examples, tale::Mishap};

use super::Rooms;
use crate::{editor::Session, frames::Shot, settings::TextSize};

type Then = fn(&mut Rooms, &mut Context<Rooms>);

fn made(document: Document, cx: &mut App) -> Entity<Rooms> {
    let session = cx.new(|_| Session::new(document));
    cx.new(|cx| Rooms::new(session, cx))
}

fn shown(design: fn() -> Document, then: Then) -> impl Fn(&mut Window, &mut App) -> AnyView + Clone {
    move |_, cx| {
        let view = made(design(), cx);
        view.update(cx, |view, cx| {
            (view.frozen, view.pulse) = (Some(0.), Some(3.1));
            then(view, cx);
        });
        view.into()
    }
}

/// The view, for timing it.
pub fn turning(cx: &mut App, design: fn() -> Document, mishap: usize) -> Entity<Rooms> {
    let view = made(design(), cx);
    view.update(cx, |view, cx| match mishap {
        1 => chance(view, cx, |m| matches!(m, Mishap::Cat(_) | Mishap::Cleaner(_)), None),
        2 => chance(view, cx, |m| *m == Mishap::Digger, None),
        3 => chance(view, cx, |m| *m == Mishap::Outage, None),
        _ => {}
    });
    view
}

fn chance(view: &mut Rooms, cx: &mut Context<Rooms>, which: fn(&Mishap) -> bool, at: Option<f32>) {
    if let Some((mishap, _)) = view.chances().into_iter().find(|(m, _)| which(m)) {
        view.happen(mishap, cx);
    }
    if at.is_some() {
        view.frozen = at;
    }
}

fn guest(view: &mut Rooms, cx: &mut Context<Rooms>, at: f32) {
    chance(view, cx, |m| matches!(m, Mishap::Cat(_) | Mishap::Cleaner(_)), Some(at));
}

/// Goes close to something, by the middle of its box on the page.
fn near(view: &mut Rooms, name: &str, scale: f32) {
    let session = view.scene.clone();
    let node = view.node(name);
    if let Some((_, b)) = session.spots.iter().find(|(n, _)| Some(*n) == node) {
        view.near = Some(([(b[0] + b[2]) / 2., (b[1] + b[3]) / 2.], scale));
    }
}

fn campus() -> Document {
    examples::large(60, 540)
}

/// Machines, and nobody said where they stand or who uses them.
fn plain() -> Document {
    let mut document = examples::home();
    document.locations.retain(|_| false);
    for id in document.devices.ids().cloned().collect::<Vec<_>>() {
        document.devices.update(id.as_str(), |d| d.location_id = None);
    }
    for id in document.racks.ids().cloned().collect::<Vec<_>>() {
        document.racks.update(id.as_str(), |r| r.location_id = None);
    }
    document
}

/// What a picture is called, its design, how large the window is, and what is done first.
type Pictured = (&'static str, fn() -> Document, (f32, f32), Then);

pub fn shots() -> Vec<Shot> {
    const WIDE: (f32, f32) = (1440., 900.);
    let (home, office) = (examples::home as fn() -> Document, examples::office as fn() -> Document);
    let moments: Vec<Pictured> = vec![
        ("home", home, WIDE, |_, _| {}),
        ("home-cat", home, WIDE, |v, cx| guest(v, cx, 8.)),
        ("home-digger", home, WIDE, |v, cx| chance(v, cx, |m| *m == Mishap::Digger, Some(8.))),
        ("home-outage", home, WIDE, |v, cx| chance(v, cx, |m| *m == Mishap::Outage, Some(9.))),
        ("home-storm", home, WIDE, |v, cx| chance(v, cx, |m| *m == Mishap::Storm, Some(8.))),
        ("home-coffee", home, WIDE, |v, cx| chance(v, cx, |m| matches!(m, Mishap::Coffee(_)), Some(8.))),
        ("home-pulled", home, WIDE, |v, cx| chance(v, cx, |m| matches!(m, Mishap::Pulled(_)), Some(8.))),
        ("home-near-rack", home, WIDE, |v, _| near(v, "Switch", 6.)),
        ("home-near-server", home, WIDE, |v, _| near(v, "Home server", 3.6)),
        ("home-near-cat", home, WIDE, |v, cx| {
            guest(v, cx, 8.);
            near(v, "Power strip", 5.);
        }),
        ("home-small", home, (880., 600.), |v, cx| guest(v, cx, 8.)),
        ("home-cat-laptop", home, (1280., 740.), |v, cx| guest(v, cx, 8.)),
        ("office", office, WIDE, |_, _| {}),
        ("office-pointed", office, WIDE, |v, _| v.point("Host 1")),
        ("office-cleaner", office, WIDE, |v, cx| guest(v, cx, 8.)),
        ("office-outage", office, WIDE, |v, cx| chance(v, cx, |m| *m == Mishap::Outage, Some(6.))),
        ("office-pulled", office, WIDE, |v, cx| {
            chance(v, cx, |m| matches!(m, Mishap::Pulled(_)), Some(8.));
        }),
        ("office-near-rack", office, WIDE, |v, _| near(v, "Host 1", 3.4)),
        ("bare", examples::bare, WIDE, |_, _| {}),
        ("plain", plain, WIDE, |_, _| {}),
        ("large", campus, WIDE, |_, _| {}),
        ("empty", || Document::new("My services"), WIDE, |_, _| {}),
    ];
    let all = moments.into_iter().flat_map(|(name, design, (w, h), then)| {
        Shot::both(&format!("rooms-{name}"), w, h, shown(design, then))
    });
    let mut all: Vec<Shot> = all.collect();
    // Larger words, and the smallest window there is.
    for (name, text) in [("large", TextSize::Large), ("larger", TextSize::Larger)] {
        for (size, w, h) in [("", 1440., 900.), ("-least", 880., 480.)] {
            for (which, design, then) in
                [("cat", home, (|v, cx| guest(v, cx, 8.)) as Then), ("office", office, |_, _| {})]
            {
                let made = shown(design, then);
                let build = move |window: &mut Window, cx: &mut App| {
                    crate::settings::change(cx, |s| s.text = text);
                    made(window, cx)
                };
                all.extend(Shot::both(&format!("rooms-text-{name}-{which}{size}"), w, h, build));
            }
        }
    }
    all
}
