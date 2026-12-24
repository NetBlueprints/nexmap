use gpui_kit::{AnyView, App, AppContext as _, Window};
use nexmap_model::Document;
use nexmap_plan::templates;

use super::{Help, HelpPage, OutlineView};
use crate::{frames::Shot, shell::Shell};

pub fn shots() -> Vec<Shot> {
    let mut shots = Vec::new();
    let (full, small) = ((1440., 900.), (880., 600.));
    let open = |page: HelpPage, licence: &'static str| {
        move |window: &mut Window, cx: &mut App| -> AnyView {
            cx.set_reduce_motion(true);
            let document = templates::build("campus").unwrap_or_else(|| Document::new(""));
            let shell = cx.new(|cx| Shell::over(document, window, cx));
            let help = cx.new(|cx| {
                let mut help = Help::new(page, window, cx);
                if !licence.is_empty() {
                    help.open_licence(licence, cx);
                }
                help
            });
            shell.update(cx, |shell, cx| shell.put_over(help, window, cx));
            shell.into()
        }
    };
    for (name, (width, height), page, licence) in [
        ("help-shortcuts", full, HelpPage::Shortcuts, ""),
        ("help-glossary", full, HelpPage::Glossary, ""),
        ("help-news", full, HelpPage::News, ""),
        ("help-small-news", small, HelpPage::News, ""),
        ("help-about", full, HelpPage::About, ""),
        ("help-licences", full, HelpPage::Licences, ""),
        ("help-licence", full, HelpPage::Licences, "gpui-kit"),
        ("help-small-shortcuts", small, HelpPage::Shortcuts, ""),
        ("help-small-about", small, HelpPage::About, ""),
    ] {
        shots.extend(Shot::both(name, width, height, open(page, licence)));
    }
    for (name, (width, height)) in [("outline", full), ("outline-small", small)] {
        shots.extend(Shot::both(name, width, height, |window: &mut Window, cx: &mut App| -> AnyView {
            cx.set_reduce_motion(true);
            let mut document = templates::build("small-office").unwrap_or_else(|| Document::new(""));
            document.project.name = "Harbour office".into();
            let shell = cx.new(|cx| Shell::over(document.clone(), window, cx));
            let outline = cx.new(|cx| OutlineView::new(&document, window, cx));
            shell.update(cx, |shell, cx| shell.put_over(outline, window, cx));
            shell.into()
        }));
    }
    shots
}
