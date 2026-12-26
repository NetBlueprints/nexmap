use std::{borrow::Cow, sync::Arc};

use gpui_kit::{
    AssetSource, Result, SharedString, assets::Assets as ComponentAssets, component::Icon as KitIcon,
};
use nexmap_art::Icon;

const FOLDER: &str = "signal/";

/// Symbols of what runs on machines: whole, without the node, and only the node.
const SERVICES: &str = "service/";

fn service(name: &str) -> Option<String> {
    let (part, slug) = name.strip_suffix(".svg")?.split_once('/')?;
    let symbol = nexmap_art::service::symbol(slug, slug);
    match part {
        "whole" => Some(symbol.svg()),
        "body" => Some(symbol.body_svg()),
        "node" => Some(symbol.node_svg()),
        _ => None,
    }
}

/// Where the picture of a service is, or that of its group: the drawing, and its light.
pub(crate) fn service_paths(slug: &str, group: &str) -> [SharedString; 2] {
    let slug = nexmap_art::service::symbol(slug, group).slug;
    ["body", "node"].map(|part| format!("{SERVICES}{part}/{slug}.svg").into())
}

/// Serves our own icons, and the component library's for its internals.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(drawing) = path.strip_prefix(SERVICES).and_then(service) {
            return Ok(Some(Cow::Owned(drawing.into_bytes())));
        }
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
