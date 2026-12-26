//! The Signal design language as a gpui-kit theme, plus the few tokens it lacks.

use std::{borrow::Cow, rc::Rc};

use gpui_kit::{
    component::{ActiveTheme as _, Theme, ThemeMode, ThemeSet},
    *,
};

pub const SANS: &str = "Geist";
pub const MONO: &str = "Geist Mono";

const THEMES: &str = include_str!("../assets/signal.json");

/// Set once the fonts are there, as they need adding only once.
struct FontsAdded;
impl Global for FontsAdded {}

fn fonts() -> Vec<Cow<'static, [u8]>> {
    let ours: [&'static [u8]; 6] = [
        include_bytes!("../assets/fonts/Geist-Regular.ttf"),
        include_bytes!("../assets/fonts/Geist-Medium.ttf"),
        include_bytes!("../assets/fonts/Geist-SemiBold.ttf"),
        include_bytes!("../assets/fonts/GeistMono-Regular.ttf"),
        include_bytes!("../assets/fonts/GeistMono-Medium.ttf"),
        include_bytes!("../assets/fonts/GeistMono-SemiBold.ttf"),
    ];
    ours.map(Cow::Borrowed).to_vec()
}

/// Adds the fonts that come with the app. Call before anything else of the interface: on a
/// Linux without any fonts the interface has nothing to begin with, and would stop there.
pub fn add_fonts(cx: &mut App) {
    if cx.has_global::<FontsAdded>() {
        return;
    }
    cx.set_global(FontsAdded);
    let mut fonts = fonts();
    if cfg!(target_os = "linux") && !cx.text_system().all_font_names().iter().any(|name| name == LAST_RESORT)
    {
        let stand_in = fonts.first().and_then(|font| renamed(font, LAST_RESORT));
        fonts.extend(stand_in.map(Cow::Owned));
    }
    // Without its fonts the app is still usable in the system's.
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("nexmap: could not load the interface fonts: {error}");
    }
}

/// The last name gpui tries in place of a font there is not. All the names it tries are of
/// fonts that systems have, and with none of them there it stops the app.
const LAST_RESORT: &str = "Arial";

/// The same font under another family name, or nothing if it is not a font.
fn renamed(font: &[u8], family: &str) -> Option<Vec<u8>> {
    // The kinds of name: family, style, whole name, and name for printers.
    let names = [(1u16, family), (2, "Regular"), (4, family), (6, family)];
    let (mut records, mut text) = (Vec::new(), Vec::new());
    for (kind, name) in names {
        let name: Vec<u8> = name.encode_utf16().flat_map(u16::to_be_bytes).collect();
        // For Windows, in Unicode, in American English: what every reader looks for.
        for field in [3, 1, 0x409, kind, name.len().try_into().ok()?, text.len().try_into().ok()?] {
            records.extend(u16::to_be_bytes(field));
        }
        text.extend(name);
    }
    let count = names.len() as u16;
    let mut table: Vec<u8> = [0, count, 6 + 12 * count].into_iter().flat_map(u16::to_be_bytes).collect();
    table.extend(records);
    table.extend(text);

    // The new names go at the end, and the list of tables points there.
    let mut font = font.to_vec();
    font.resize(font.len().next_multiple_of(4), 0);
    let (at, length) = (u32::try_from(font.len()).ok()?, u32::try_from(table.len()).ok()?);
    let entry = font
        .get_mut(12..)?
        .as_chunks_mut::<16>()
        .0
        .iter_mut()
        .take(64)
        .find(|entry| entry.starts_with(b"name"))?;
    entry[8..12].copy_from_slice(&at.to_be_bytes());
    entry[12..16].copy_from_slice(&length.to_be_bytes());
    font.extend(table);
    Some(font)
}

/// Registers the fonts and both themes, and applies `mode`.
pub fn init(mode: ThemeMode, cx: &mut App) {
    add_fonts(cx);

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

#[cfg(test)]
mod tests {
    // Not everything, as gpui has a `test` of its own.
    use super::renamed;

    #[test]
    fn a_font_goes_by_another_name() {
        let font = renamed(include_bytes!("../assets/fonts/Geist-Regular.ttf"), "Other").unwrap();
        let face = ttf_parser::Face::parse(&font, 0).unwrap();
        let names: Vec<_> =
            face.names().into_iter().filter_map(|n| Some((n.name_id, n.to_string()?))).collect();
        assert_eq!(names[0], (1, "Other".into()));
        assert!(names.iter().all(|(_, name)| !name.contains("Geist")));
        assert!(face.glyph_index('m').is_some());
        for bad in [&b""[..], b"name", &[0; 40]] {
            assert_eq!(renamed(bad, "Other"), None);
        }
    }

    /// Everything the interface asks for while it starts, on a system that has no fonts.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_system_without_fonts_makes_do_with_ours() {
        use gpui_kit::{TestAppContext, TestDispatcher, component::ThemeMode, font};

        use super::{LAST_RESORT, MONO, SANS, add_fonts, init};
        let none = gpui_renderer_wgpu::CosmicTextSystem::new_without_system_fonts("IBM Plex Sans");
        let system = std::sync::Arc::new(none);
        let cx = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, system);
        cx.update(|cx| {
            add_fonts(cx);
            gpui_kit::init(cx);
            init(ThemeMode::Dark, cx);
        });
        cx.run_until_parked();
        cx.update(|cx| {
            let named = |family: &str| cx.text_system().resolve_font(&font(family.to_owned()));
            let last = named(LAST_RESORT);
            assert_eq!([".SystemUIFont", "Zed Mono", "No such font"].map(named), [last; 3]);
            assert!(named(SANS) != last && named(MONO) != last);
        });
    }

    /// A scrollbar lies over the last few pixels of what it scrolls, such as the shortcuts in
    /// a menu, and on some systems it is always there.
    #[gpui_kit::test]
    fn a_scrollbar_hides_nothing_behind_it(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::component::{ActiveTheme as _, ThemeMode};
        cx.update(|cx| {
            gpui_kit::init(cx);
            for mode in [ThemeMode::Light, ThemeMode::Dark] {
                super::init(mode, cx);
                assert_eq!(cx.theme().scrollbar.a, 0., "{mode:?}");
                assert!(cx.theme().scrollbar_thumb.a > 0.);
            }
        });
    }
}
