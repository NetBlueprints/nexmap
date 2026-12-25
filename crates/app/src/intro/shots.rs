use gpui_kit::{AnyView, App, AppContext as _, Window, component::ThemeMode};

use super::{Intro, Moment};
use crate::frames::Shot;

pub fn shots() -> Vec<Shot> {
    let moments = [
        ("intro-1-waiting", Moment::Waiting { clock: 4., charge: 0. }),
        ("intro-2-charging", Moment::Waiting { clock: 5., charge: 0.7 }),
        ("intro-3-wake", Moment::Woken(0.5)),
        ("intro-4-wake", Moment::Woken(1.6)),
        ("intro-5-wake", Moment::Woken(3.4)),
        ("intro-6-gather", Moment::Woken(4.8)),
        ("intro-7-mark", Moment::Woken(7.2)),
        ("intro-8-name", Moment::Question(0)),
        ("intro-9-making", Moment::Question(1)),
        ("intro-10-place", Moment::Question(2)),
        ("intro-11-look", Moment::Question(3)),
    ];
    moments
        .into_iter()
        .map(|(name, moment)| Shot {
            name: name.into(),
            mode: ThemeMode::Dark,
            width: 1440.,
            height: 900.,
            build: Box::new(move |window: &mut Window, cx: &mut App| -> AnyView {
                cx.new(|cx| Intro::frozen(moment, window, cx)).into()
            }),
        })
        .collect()
}
