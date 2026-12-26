use std::{borrow::Cow, sync::Arc};

use gpui_kit::{
    AssetSource, Result, SharedString, assets::Assets as ComponentAssets, component::Icon as KitIcon,
};
use nexmap_art::Icon;

const FOLDER: &str = "signal/";

/// Serves our own icons, and the component library's for its internals.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let ours = path.strip_prefix(FOLDER).and_then(|name| name.strip_suffix(".svg"));
        match ours.and_then(Icon::from_slug) {
            Some(icon) => Ok(Some(Cow::Owned(nexmap_art::svg(icon).into_bytes()))),
            None => ComponentAssets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        ComponentAssets.list(path)
    }
}

/// The app's icon, for a window on X11. Docks take it from there when nothing is installed
/// that says it, as with an AppImage. Other systems have ways of their own.
pub fn window_icon() -> Option<Arc<image::RgbaImage>> {
    const SIDE: u32 = 128;
    if !cfg!(target_os = "linux") || std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty())
    {
        return None;
    }
    let whole = image::load_from_memory(include_bytes!("../../../packaging/icon.png")).ok()?;
    Some(Arc::new(image::imageops::thumbnail(&whole.into_rgba8(), SIDE, SIDE)))
}

/// One of our icons, for use anywhere the component library takes one.
pub fn icon(icon: Icon) -> KitIcon {
    KitIcon::default().path(format!("{FOLDER}{}.svg", icon.slug()))
}
