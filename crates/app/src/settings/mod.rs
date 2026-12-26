//! What the person has chosen: read once, applied at once, and kept in the library.

pub mod keymap;
#[cfg(feature = "frames")]
mod shots;
mod values;
mod view;

use std::sync::{Arc, Mutex, PoisonError};

use gpui_kit::{
    App, BorrowAppContext as _, Global, Pixels, WindowAppearance,
    base::{ReduceMotionPreference, apply_system_reduce_motion, set_reduce_motion_preference},
    component::{Theme, ThemeMode},
    rgb,
};
use nexmap_library::{Error, Library};
use serde_json::{Value, json};
#[cfg(feature = "frames")]
pub use shots::shots;
pub use values::*;
#[cfg(test)]
pub(crate) use view::every_setting;
pub use view::{SettingsEvent, SettingsView};

use crate::{audio, intro::Look, store::Store};

/// Where the settings are kept in the library.
pub const SETTINGS: &str = "settings";
/// Where the answers given at first launch are kept, look and name among them.
pub const PROFILE: &str = "profile";

/// The interface's text at its normal size, as the theme file has it.
const TEXT: f32 = 14.;
const MONO_TEXT: f32 = 12.;

#[derive(Default)]
struct Held {
    now: Settings,
    /// Set once the settings have been read or changed, so that nothing is applied
    /// over a theme chosen before then.
    known: bool,
    /// Settings on their way to the library. While there are some, a newer change
    /// takes their place instead of queueing behind them.
    leaving: Arc<Mutex<Option<Settings>>>,
}

impl Global for Held {}

/// The settings as they stand.
pub fn get(cx: &App) -> Settings {
    with(cx, Settings::clone)
}

/// Reads part of the settings without copying them all, for use while drawing.
pub fn with<T>(cx: &App, read: impl FnOnce(&Settings) -> T) -> T {
    match cx.try_global::<Held>() {
        Some(held) => read(&held.now),
        None => read(&Settings::default()),
    }
}

/// What the lengths of cables are shown and typed in.
pub fn length_unit(cx: &App) -> nexmap_engine::LengthUnit {
    with(cx, |s| s.cable_lengths).unit()
}

/// Runs `then` whenever a setting changes, for as long as the view lives.
pub fn observe<T: 'static>(
    cx: &mut gpui_kit::Context<T>,
    then: impl Fn(&mut T, &mut gpui_kit::Context<T>) + 'static,
) {
    cx.default_global::<Held>();
    cx.observe_global::<Held>(move |this, cx| {
        then(this, cx);
        cx.notify();
    })
    .detach();
}

/// What the library holds about the person: their settings and their profile.
pub type Stored = (Option<Value>, Option<Value>);

pub fn read(library: &Library) -> Result<Stored, Error> {
    Ok((library.setting(SETTINGS)?, library.setting(PROFILE)?))
}

/// Whether the settings are from a newer version, so that changes here are not kept.
pub fn is_newer(stored: &Stored) -> bool {
    Settings::check(stored.0.as_ref()).is_err()
}

/// Takes over what was stored and applies it.
pub fn adopt(stored: &Stored, cx: &mut App) {
    let settings = Settings::read(stored.0.as_ref(), stored.1.as_ref());
    set(settings, cx);
}

/// The system changed between light and dark.
pub fn system_changed(cx: &mut App) {
    let follows = cx.try_global::<Held>().is_some_and(|h| h.known && h.now.look == Look::System);
    if follows {
        apply_look(cx);
    }
}

/// Asks the system again whether motion should be reduced. macOS and Windows do not say
/// when that changes, so this is for when the person comes back to the window.
pub fn system_revisited(cx: &mut App) {
    if with(cx, |s| s.motion) == Motion::System {
        apply_system_reduce_motion(cx);
    }
}

/// Takes over what another window changed meanwhile. Each window is a program of its own,
/// and would otherwise go on in the old colours, and write the old settings back.
pub fn revisited(cx: &mut App) {
    let Some(store) = Store::global(cx) else { return };
    let before = get(cx);
    let found = store.read(cx).read(cx, |library| read(library));
    cx.spawn(async move |cx| {
        let Ok(stored) = found.await else { return };
        cx.update(|cx| {
            let held = cx.default_global::<Held>();
            // What was changed here in the meantime is newer than what was read.
            let ours = held.leaving.lock().unwrap_or_else(PoisonError::into_inner).is_some();
            if stored.1.is_some() && held.known && !ours && held.now == before {
                let settings = Settings::read(stored.0.as_ref(), stored.1.as_ref());
                if settings != before {
                    set(settings, cx);
                }
            }
        });
    })
    .detach();
}

/// Takes over settings from elsewhere, such as a file, and keeps them.
pub fn replace(settings: Settings, cx: &mut App) {
    change(cx, |now| *now = settings);
}

/// Changes a setting, applies it and keeps it.
pub fn change(cx: &mut App, edit: impl FnOnce(&mut Settings)) {
    let before = get(cx);
    let mut settings = before.clone();
    edit(&mut settings);
    if settings != before || !cx.default_global::<Held>().known {
        set(settings, cx);
        keep(cx);
    }
}

fn set(settings: Settings, cx: &mut App) {
    let held = cx.default_global::<Held>();
    let first = !std::mem::replace(&mut held.known, true);
    let before = std::mem::replace(&mut held.now, settings.clone());
    let looks = |s: &Settings| (s.look, s.spark, s.text);
    if first || looks(&before) != looks(&settings) {
        apply_look(cx);
    }
    if first || before.keys != settings.keys {
        keymap::apply(&settings.keys, cx);
    }
    if first || before.motion != settings.motion {
        // The kit reads and follows the system. Setting its flag directly would let a
        // late answer, as Linux gives, take the place of what the person chose.
        let preference = match settings.motion {
            Motion::System => ReduceMotionPreference::System,
            Motion::Less => ReduceMotionPreference::Reduce,
            Motion::Full => ReduceMotionPreference::Allow,
        };
        set_reduce_motion_preference(preference, cx);
    }
    audio::with(cx, |player| {
        player.set_muted(!settings.sound);
        player.set_volume(settings.volume);
    });
    // Tells whoever is watching.
    cx.update_global::<Held, _>(|_, _| {});
    cx.refresh_windows();
}

/// Writes the settings to the library. Dragging a slider asks for this many times a
/// second, so only the newest is written.
fn keep(cx: &mut App) {
    let Some(store) = Store::global(cx) else { return };
    let (leaving, settings) = (cx.default_global::<Held>().leaving.clone(), get(cx));
    let queued = leaving.lock().unwrap_or_else(PoisonError::into_inner).replace(settings).is_some();
    if queued {
        return;
    }
    let kept = store.read(cx).read(cx, move |library| {
        let Some(settings) = leaving.lock().unwrap_or_else(PoisonError::into_inner).take() else {
            return Ok(());
        };
        // Those of a newer version stay as they are. The person was told at the start.
        if let Ok(written) = settings.write_over(library.setting(SETTINGS)?.as_ref()) {
            library.set_setting(SETTINGS, &written)?;
        }
        // Its presence means the opening has been seen, so it is only ever added to.
        if let Some(mut profile) = library.setting(PROFILE)?.filter(Value::is_object) {
            profile["look"] = settings.look.word().into();
            profile["name"] = json!(settings.name);
            library.set_setting(PROFILE, &profile)?;
        }
        Ok(())
    });
    cx.spawn(async move |_| {
        if let Err(error) = kept.await {
            eprintln!("nexmap: the settings could not be kept: {error}");
        }
    })
    .detach();
}

/// Dresses the interface in the chosen theme, accent and text size. Call again when
/// the system changes between light and dark.
pub fn apply_look(cx: &mut App) {
    let (look, spark, scale) = with(cx, |s| (s.look, s.spark, s.text.scale()));
    let mode = match look {
        Look::Light => ThemeMode::Light,
        Look::Dark => ThemeMode::Dark,
        Look::System => match cx.window_appearance() {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => ThemeMode::Dark,
            WindowAppearance::Light | WindowAppearance::VibrantLight => ThemeMode::Light,
        },
    };
    Theme::change(mode, None, cx);
    let (light, dark) = spark.shades();
    Theme::update(cx, |theme| {
        theme.font_size = gpui_kit::px(TEXT * scale);
        theme.mono_font_size = gpui_kit::px(MONO_TEXT * scale);
        let live = gpui_kit::Hsla::from(rgb(if mode.is_dark() { dark } else { light }));
        theme.ring = live;
        theme.caret = live;
        theme.drag_border = live;
        theme.list_active_border = live;
        theme.selection = live.opacity(if mode.is_dark() { 0.25 } else { 0.2 });
    });
}

/// The height of a row in a list, as tightly as the person likes them.
pub fn row(height: f32, cx: &App) -> Pixels {
    let tight = with(cx, |s| s.density) == Density::Compact;
    gpui_kit::px(if tight { (height * 0.82).round() } else { height })
}
