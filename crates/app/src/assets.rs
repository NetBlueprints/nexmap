use std::borrow::Cow;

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

/// One of our icons, for use anywhere the component library takes one.
pub fn icon(icon: Icon) -> KitIcon {
    KitIcon::default().path(format!("{FOLDER}{}.svg", icon.slug()))
}
