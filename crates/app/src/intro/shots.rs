use gpui_kit::{AnyView, App, AppContext as _, Window, component::ThemeMode};

use super::{Intro, Moment};
use crate::frames::Shot;

pub fn shots() -> Vec<Shot> {
    let full = (1440., 900.);
    let moments = [
        ("intro-1-spark", Moment::Scene(-0.15), full),
        ("intro-2-wake", Moment::Scene(0.4), full),
        ("intro-3-wake", Moment::Scene(1.), full),
        ("intro-4-wake", Moment::Scene(1.5), full),
        ("intro-5-gather", Moment::Scene(2.), full),
        ("intro-6-mark", Moment::Scene(2.6), full),
        ("intro-7-name", Moment::Scene(3.4), full),
        ("intro-8-making", Moment::Question(0), full),
        ("intro-9-place", Moment::Question(1), full),
        ("intro-9-motion", Moment::Question(2), full),
        ("intro-10-place-small", Moment::Question(1), (880., 600.)),
    ];
    // It is dark whatever the look of the system is. Its buttons have to be as well.
    let others = [
        ("intro-8-making-1280-dark", ThemeMode::Dark, (1280., 800.)),
        ("intro-8-making-1280-light", ThemeMode::Light, (1280., 800.)),
        ("intro-8-making-small", ThemeMode::Dark, (880., 600.)),
    ]
    .map(|(name, mode, size)| (name, mode, Moment::Question(0), size));
    moments
        .into_iter()
        .map(|(name, moment, size)| (name, ThemeMode::Dark, moment, size))
        .chain(others)
        .map(|(name, mode, moment, (width, height))| Shot {
            name: name.into(),
            mode,
            width,
            height,
            build: Box::new(move |window: &mut Window, cx: &mut App| -> AnyView {
                cx.new(|cx| Intro::frozen(moment, window, cx)).into()
            }),
        })
        .collect()
}
