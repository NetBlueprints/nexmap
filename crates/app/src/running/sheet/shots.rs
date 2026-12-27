//! Pictures of the Sheet: every size of design, in light and dark.

use gpui_kit::{
    AnyView, App, AppContext as _, Context, Window,
    component::{ActiveTheme as _, Theme},
};
use nexmap_export::sheet::Paper;
use nexmap_model::Document;
use nexmap_running::{plan::Key, sizes};

use super::view::SheetView;
use crate::{
    frames::Shot,
    running::Face,
    settings::{self, TextSize},
    shell::{Shell, Side},
};

type Then = fn(&mut SheetView, &mut Context<SheetView>);
/// What a picture is called, its design, how large the window is, its paper, and what is done.
type Pictured = (&'static str, fn() -> Document, (f32, f32), Paper, Then);

fn shown(
    make: fn() -> Document,
    paper: Paper,
    then: Then,
) -> impl Fn(&mut Window, &mut App) -> AnyView + Clone {
    move |window, cx| {
        // The first change of the settings brings their own look with it.
        let mode = cx.theme().mode;
        settings::change(cx, |s| {
            s.tours.insert(super::view::HINT.to_owned());
        });
        Theme::change(mode, Some(window), cx);
        let shell = cx.new(|cx| Shell::over(make(), window, cx));
        shell.update(cx, |shell, cx| shell.turn_to(Side::Services, window, cx));
        if let Some(running) = shell.read(cx).running() {
            running.update(cx, |running, cx| running.go(Face::Sheet, None, window, cx));
            if let Some(sheet) = running.read(cx).sheet() {
                sheet.clone().update(cx, |sheet, cx| {
                    sheet.make_now(paper, cx);
                    then(sheet, cx);
                });
            }
        }
        shell.into()
    }
}

/// As somebody sees it who has never pressed anything on it.
fn new(cx: &mut Context<SheetView>) {
    settings::change(cx, |s| {
        s.tours.remove(super::view::HINT);
    });
}

fn key(sheet: &SheetView, name: &str) -> Option<Key> {
    let facts = sheet.facts()?;
    facts.design.things.iter().find(|t| *t.name == *name).map(|t| t.key.clone())
}

fn choose(sheet: &mut SheetView, name: &str, cx: &mut Context<SheetView>) {
    if let Some(key) = key(sheet, name) {
        sheet.reveal(&key, cx);
    }
}

fn without(sheet: &mut SheetView, name: &str, cx: &mut Context<SheetView>) {
    choose(sheet, name, cx);
    sheet.ask(cx);
}

pub fn shots() -> Vec<Shot> {
    let mut out = Vec::new();
    for (name, make) in sizes::ALL {
        out.extend(Shot::both(&format!("sheet-{name}"), 1440., 900., shown(make, Paper::A3, |_, _| {})));
    }
    let lab = sizes::lab as fn() -> Document;
    let more: [Pictured; 11] = [
        ("large", lab, (1920., 1200.), Paper::A3, |_, _| {}),
        ("chosen", lab, (1440., 900.), Paper::A3, |s, cx| choose(s, "Immich", cx)),
        ("stops", lab, (1440., 900.), Paper::A3, |s, cx| without(s, "cellar", cx)),
        ("stops-switch", sizes::small_office, (1440., 900.), Paper::A3, |s, cx| without(s, "SW-1", cx)),
        ("counted", sizes::office, (1440., 900.), Paper::A3, |s, cx| s.choose_first_group(cx)),
        ("small", lab, (1024., 640.), Paper::A4, |_, _| {}),
        ("small-stops", lab, (880., 600.), Paper::A4, |s, cx| without(s, "cellar", cx)),
        ("first-1", sizes::three_devices, (1280., 800.), Paper::A3, |_, cx| new(cx)),
        ("first-2", sizes::home, (1280., 800.), Paper::A3, |_, cx| new(cx)),
        ("first-3", sizes::small_office, (1280., 800.), Paper::A3, |_, cx| new(cx)),
        ("empty", || Document::new("New"), (1440., 900.), Paper::A3, |_, _| {}),
    ];
    for (name, make, (w, h), paper, then) in more {
        out.extend(Shot::both(&format!("sheet-{name}"), w, h, shown(make, paper, then)));
    }
    let made = shown(lab, Paper::A4, |_, _| {});
    out.extend(Shot::both("sheet-text-larger", 1024., 640., move |window: &mut Window, cx: &mut App| {
        settings::change(cx, |s| s.text = TextSize::Larger);
        made(window, cx)
    }));
    out
}
