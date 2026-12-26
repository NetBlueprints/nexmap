use gpui_kit::{AnyView, App, AppContext as _, Window};
use nexmap_model::Document;
use nexmap_plan::templates;

use super::{Density, Motion, Section, SettingsView, Spark, TextSize};
use crate::{frames::Shot, intro::Look, shell::Shell};

pub fn shots() -> Vec<Shot> {
    let mut shots = Vec::new();
    let (full, small) = ((1440., 900.), (880., 600.));
    let open = |section: Section, search: &'static str, unusual: bool| {
        move |window: &mut Window, cx: &mut App| -> AnyView {
            use gpui_kit::component::ActiveTheme as _;
            let look = if cx.theme().is_dark() { Look::Dark } else { Look::Light };
            super::change(cx, |s| {
                s.look = look;
                s.name = "Robin".into();
                s.motion = Motion::Subtle;
                if unusual {
                    (s.spark, s.density, s.text) = (Spark::Orange, Density::Compact, TextSize::Large);
                    s.keys.insert("canvas::TidyUp".into(), "ctrl-shift-t".into());
                }
            });
            let document = templates::build("redundant-office").unwrap_or_else(|| Document::new(""));
            let shell = cx.new(|cx| Shell::over(document, window, cx));
            let view = cx.new(|cx| {
                let mut view = SettingsView::new(window, cx);
                view.show(section, cx);
                view.pretend("/files/Documents/NexMap", search, window, cx);
                if search == "zoom in" {
                    view.pretend_clash("canvas::ZoomIn", "ctrl-d", cx);
                }
                view
            });
            shell.update(cx, |shell, cx| shell.put_over(view, window, cx));
            shell.into()
        }
    };
    for (name, (width, height), section, search, unusual) in [
        ("settings-appearance", full, Section::Appearance, "", false),
        ("settings-canvas", full, Section::Canvas, "", false),
        ("settings-pointer", full, Section::Pointer, "", false),
        ("settings-sound", full, Section::Sound, "", false),
        ("settings-library", full, Section::Library, "", false),
        ("settings-updates", full, Section::Updates, "", false),
        ("settings-small-updates", small, Section::Updates, "", false),
        ("settings-shortcuts", full, Section::Shortcuts, "", true),
        ("settings-search", full, Section::Appearance, "zoom", false),
        ("settings-clash", full, Section::Shortcuts, "zoom in", false),
        ("settings-none", full, Section::Appearance, "zzz", false),
        ("settings-unusual", full, Section::Appearance, "", true),
        ("settings-small-library", small, Section::Library, "", false),
        ("settings-small", small, Section::Appearance, "", false),
        ("settings-small-canvas", small, Section::Canvas, "", false),
        ("settings-small-shortcuts", small, Section::Shortcuts, "", false),
    ] {
        shots.extend(Shot::both(name, width, height, open(section, search, unusual)));
    }
    shots
}
