//! Pictures of the interface, drawn without a window. Each screen lists its own.

use gpui_kit::{AnyView, App, Window, component::ThemeMode};

/// Makes the screen to be pictured.
pub type Build = Box<dyn Fn(&mut Window, &mut App) -> AnyView>;

/// One picture. All data in it must be invented.
pub struct Shot {
    pub name: String,
    pub mode: ThemeMode,
    pub width: f32,
    pub height: f32,
    pub build: Build,
}

impl Shot {
    /// The same picture in dark and in light.
    pub fn both(
        name: &str,
        width: f32,
        height: f32,
        build: impl Fn(&mut Window, &mut App) -> AnyView + Clone + 'static,
    ) -> [Self; 2] {
        [("dark", ThemeMode::Dark), ("light", ThemeMode::Light)].map(|(suffix, mode)| Self {
            name: format!("{name}-{suffix}"),
            mode,
            width,
            height,
            build: Box::new(build.clone()),
        })
    }
}

pub fn all() -> Vec<Shot> {
    let mut shots = crate::intro::shots();
    shots.extend(crate::shell::shots());
    shots.extend(crate::start::shots());
    shots.extend(crate::home::shots());
    shots.extend(crate::editor::shots());
    shots.extend(crate::rack::shots());
    shots.extend(crate::palette::shots());
    shots.extend(crate::settings::shots());
    shots.extend(crate::present::shots());
    shots.extend(crate::help::shots());
    shots.extend(crate::transfer::shots());
    shots.extend(crate::updates::shots());
    shots.extend(crate::report::shots());
    shots.extend(crate::running::shots());
    shots.extend(crate::ground::shots());
    shots.extend(crate::logo::shots());
    shots.extend(crate::tour::shots());
    shots
}
