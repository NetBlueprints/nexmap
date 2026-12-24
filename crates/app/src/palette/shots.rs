use gpui_kit::{AnyView, App, AppContext as _, Context, Window};
use nexmap_model::{Document, Id, View};
use nexmap_plan::templates;

use super::{Around, Palette, Recent, commands::Scope};
use crate::{frames::Shot, shell::Shell};

/// A made-up office with things to go to.
fn office() -> Document {
    let mut document = templates::build("redundant-office").unwrap_or_else(|| Document::new("Office"));
    document.project.name = "Harbour office".into();
    document.views.insert(View::new("Core and edge"));
    document.views.insert(View::new("Staff floor"));
    document
}

fn recent() -> Vec<Recent> {
    use nexmap_library::Status;
    [
        ("Data hall 2", Status::Building),
        ("Mill Lane branch", Status::Live),
        ("Festival Wi-Fi", Status::InReview),
    ]
    .map(|(name, status)| Recent { id: Id::new(), name: name.into(), status })
    .into()
}

pub fn shots() -> Vec<Shot> {
    let open = |typed: &'static str, scope: Scope, selected: usize| {
        move |window: &mut Window, cx: &mut App| -> AnyView {
            cx.set_reduce_motion(true);
            let document = office();
            let shell = cx.new(|cx| Shell::over(document.clone(), window, cx));
            let selection = document.devices.ids().skip(4).take(selected).cloned().collect();
            let around =
                Around { document: Some(document), projects: recent(), selection, ..Around::new(scope) };
            let palette = cx.new(|cx| Palette::new(around, window, cx));
            palette.update(cx, |palette: &mut Palette, cx: &mut Context<Palette>| {
                palette.pretend(typed, Vec::new(), window, cx);
            });
            shell.update(cx, |shell, cx| shell.put_over(palette, window, cx));
            shell.into()
        }
    };
    let mut shots = Vec::new();
    let full = (1440., 900.);
    let small = (880., 600.);
    for (name, (width, height), typed, scope, selected) in [
        ("palette-start", full, "", Scope::Diagram, 0),
        ("palette-device", full, "", Scope::Diagram, 1),
        ("palette-add", full, "add sw", Scope::Diagram, 1),
        ("palette-colour", full, "colour", Scope::Diagram, 0),
        ("palette-address", full, "10.20.10", Scope::Diagram, 0),
        ("palette-rule", full, "every camera lives in CCTV", Scope::Diagram, 0),
        ("palette-none", full, "zzz", Scope::Diagram, 0),
        ("palette-small", small, "", Scope::Diagram, 0),
        ("palette-small-find", small, "sw", Scope::Diagram, 0),
    ] {
        shots.extend(Shot::both(name, width, height, open(typed, scope, selected)));
    }
    shots
}
