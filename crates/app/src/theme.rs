//! The Signal design language as a gpui-kit theme, plus the few tokens it lacks.

use std::{borrow::Cow, rc::Rc};

use gpui_kit::{
    component::{ActiveTheme as _, Theme, ThemeMode, ThemeSet},
    *,
};

pub const SANS: &str = "Geist";
pub const MONO: &str = "Geist Mono";

const THEMES: &str = include_str!("../assets/signal.json");

/// Registers the fonts and both themes, and applies `mode`.
pub fn init(mode: ThemeMode, cx: &mut App) {
    let fonts: [&'static [u8]; 6] = [
        include_bytes!("../assets/fonts/Geist-Regular.ttf"),
        include_bytes!("../assets/fonts/Geist-Medium.ttf"),
        include_bytes!("../assets/fonts/Geist-SemiBold.ttf"),
        include_bytes!("../assets/fonts/GeistMono-Regular.ttf"),
        include_bytes!("../assets/fonts/GeistMono-Medium.ttf"),
        include_bytes!("../assets/fonts/GeistMono-SemiBold.ttf"),
    ];
    // Without its fonts the app is still usable in the system's.
    if let Err(error) = cx.text_system().add_fonts(fonts.map(Cow::Borrowed).to_vec()) {
        eprintln!("nexmap: could not load the interface fonts: {error}");
    }

    match serde_json::from_str::<ThemeSet>(THEMES) {
        Ok(set) => Theme::update(cx, |theme| {
            // Clear of the buttons along the top, and of the tabs along the bottom.
            theme.notification.placement = Anchor::BottomCenter;
            theme.notification.margins.bottom = px(76.);
            for config in set.themes.into_iter().map(Rc::new) {
                let slot = if config.mode.is_dark() { &mut theme.dark_theme } else { &mut theme.light_theme };
                *slot = config;
            }
        }),
        Err(error) => eprintln!("nexmap: could not load the interface theme: {error}"),
    }
    Theme::change(mode, None, cx);
}

/// Colours the design language names that the component theme does not.
#[derive(Clone, Copy)]
pub struct Signal {
    /// The one live colour. For sparks, never for fills or headings.
    pub spark: Hsla,
    pub good: Hsla,
    pub fair: Hsla,
    pub warning: Hsla,
    pub bad: Hsla,
    pub info: Hsla,
}

impl Signal {
    pub fn of(cx: &App) -> Self {
        let hex = |light: u32, dark: u32| Hsla::from(rgb(if cx.theme().is_dark() { dark } else { light }));
        let (light, dark) = crate::settings::with(cx, |s| s.spark.shades());
        Self {
            spark: hex(light, dark),
            good: hex(0x059669, 0x10b981),
            fair: hex(0x0d9488, 0x14b8a6),
            warning: hex(0xb45309, 0xfbbf24),
            bad: hex(0xe11d48, 0xfb7185),
            info: hex(0x0284c7, 0x38bdf8),
        }
    }
}
