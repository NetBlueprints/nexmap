//! One shared player for the whole app.

use gpui_kit::{App, Global};
use nexmap_sound::Player;
pub use nexmap_sound::Sound;

struct Audio(Player);

impl Global for Audio {}

/// Without this call, for example in tests, every sound is silent.
pub fn init(cx: &mut App) {
    cx.set_global(Audio(Player::new()));
}

pub fn play(sound: Sound, cx: &App) {
    with(cx, |player| player.play(sound));
}

/// Runs `f` with the player, if there is one.
pub fn with(cx: &App, f: impl FnOnce(&Player)) {
    if let Some(audio) = cx.try_global::<Audio>() {
        f(&audio.0);
    }
}
