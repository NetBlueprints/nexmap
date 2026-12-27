//! Pictures of the logo dialog, and of the places a logo is shown. The logos are drawn by
//! us, and nobody's.

use gpui_kit::*;
use nexmap_images::Source;
use nexmap_model::{Document, LogoSide, Logos, Picture, Projection};

use super::{LogoView, Whose};
use crate::{frames::Shot, pictures, present::Presentation, shell::Shell};

const LIGHT: &[u8] = include_bytes!("../../../images/tests/pictures/kestrel-light.svg");
const DARK: &[u8] = include_bytes!("../../../images/tests/pictures/kestrel-dark.svg");

fn picture(bytes: &[u8]) -> Option<Picture> {
    Some(pictures::take(Source::Bytes(bytes.to_vec()), &Default::default()).ok()?.0)
}

/// An invented organisation's logo, for light and for dark.
pub(crate) fn kestrel(light: bool, dark: bool) -> Logos {
    Logos {
        light: light.then(|| picture(LIGHT)).flatten(),
        dark: dark.then(|| picture(DARK)).flatten(),
        organisation: if light || dark { "Kestrel Harbour Works".into() } else { String::new() },
    }
}

pub(crate) fn with_logo(mut document: Document) -> Document {
    document.set_logos(&kestrel(true, true));
    document
}

type Give = fn() -> Logos;
type Set = fn(&mut LogoView, &mut Context<LogoView>);

fn dialog(logos: fn() -> Logos, set: Set) -> impl Fn(&mut Window, &mut App) -> AnyView + Clone {
    move |window, cx| {
        cx.set_reduce_motion(true);
        let mut document = nexmap_plan::practice::design();
        document.set_logos(&logos());
        let whose = Whose { project: None, name: document.project.name.clone().into(), protected: false };
        let view = cx.new(|cx| LogoView::new(whose, logos(), window, cx));
        view.update(cx, set);
        let shell = cx.new(|cx| {
            let mut shell = Shell::over(document, window, cx);
            shell.put_over(view, window, cx);
            shell
        });
        shell.into()
    }
}

pub fn shots() -> Vec<Shot> {
    let wide = (1180., 800.);
    let small = (720., 480.);
    let list: [(&str, (f32, f32), Give, Set); 8] = [
        ("logo-empty", wide, || kestrel(false, false), |_, _| {}),
        ("logo-both", wide, || kestrel(true, true), |_, _| {}),
        ("logo-one", wide, || kestrel(true, false), |_, _| {}),
        ("logo-one-dark", wide, || kestrel(false, true), |_, _| {}),
        ("logo-small-window", small, || kestrel(true, true), |_, _| {}),
        (
            "logo-refused",
            wide,
            || kestrel(true, false),
            |view, cx| {
                view.pretend(
                    LogoSide::Dark,
                    "This file is larger than 10 MB. Save the logo smaller and choose it again.",
                    cx,
                );
            },
        ),
        (
            "logo-out-of-reach",
            wide,
            || kestrel(false, false),
            |view, cx| {
                let words = super::view::out_of_reach();
                view.pretend(LogoSide::Light, words.clone(), cx);
                view.pretend(LogoSide::Dark, words, cx);
            },
        ),
        (
            "logo-others",
            wide,
            || kestrel(false, false),
            |view, cx| {
                let mut other = kestrel(false, true);
                other.organisation = "Kestrel Night Desk".into();
                view.offer(
                    vec![
                        ("Harbour Street and 2 more".into(), kestrel(true, true)),
                        ("Quay stores".into(), other),
                    ],
                    cx,
                );
            },
        ),
    ];
    let mut shots: Vec<Shot> = list
        .into_iter()
        .flat_map(|(name, (w, h), logos, set)| Shot::both(name, w, h, dialog(logos, set)))
        .collect();
    let editor = |window: &mut Window, cx: &mut App| -> AnyView {
        cx.set_reduce_motion(true);
        cx.new(|cx| Shell::over(with_logo(nexmap_plan::practice::design()), window, cx)).into()
    };
    shots.extend(Shot::both("logo-editor", wide.0, wide.1, editor));
    let present = |window: &mut Window, cx: &mut App| -> AnyView {
        cx.set_reduce_motion(true);
        let design = with_logo(nexmap_plan::practice::design());
        cx.new(|cx| {
            Presentation::new(
                &design,
                Projection::Flat,
                Some((1000., 700.)),
                &crate::present::Begin::Diagram,
                window,
                cx,
            )
        })
        .into()
    };
    shots.extend(Shot::both("logo-present", wide.0, wide.1, present));
    shots
}
