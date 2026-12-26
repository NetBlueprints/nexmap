//! How large the screens are on Wayland, asked of the system itself.
//!
//! Until a window is on a screen, the kit knows only the scale that programs without
//! fractions get. A screen of 1280x800 at 125% then passes for one of 640x400.

use std::collections::HashMap;

use gpui_kit::{Pixels, Size, px, size};
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_output::WlOutput, wl_registry::WlRegistry},
};
use wayland_protocols::xdg::xdg_output::zv1::client::{
    zxdg_output_manager_v1::ZxdgOutputManagerV1,
    zxdg_output_v1::{Event, ZxdgOutputV1},
};

#[derive(Default)]
struct Said(HashMap<usize, (Option<String>, (i32, i32))>);

impl Dispatch<ZxdgOutputV1, usize> for Said {
    fn event(
        said: &mut Self,
        _: &ZxdgOutputV1,
        event: Event,
        at: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let output = said.0.entry(*at).or_default();
        match event {
            Event::LogicalSize { width, height } => output.1 = (width, height),
            Event::Name { name } => output.0 = Some(name),
            _ => {}
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Said {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as wayland_client::Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Said: ignore WlOutput);
delegate_noop!(Said: ZxdgOutputManagerV1);

/// The size of each screen as windows are measured, by the name the kit gives it. Empty
/// without Wayland, or if it does not say.
pub fn sizes() -> HashMap<String, Size<Pixels>> {
    ask().unwrap_or_default()
}

fn ask() -> Option<HashMap<String, Size<Pixels>>> {
    std::env::var_os("WAYLAND_DISPLAY").filter(|name| !name.is_empty())?;
    // This one is a connection already made for the app, and can be used once.
    if std::env::var_os("WAYLAND_SOCKET").is_some() {
        return None;
    }
    let connection = Connection::connect_to_env().ok()?;
    let (globals, mut queue) = registry_queue_init::<Said>(&connection).ok()?;
    let handle = queue.handle();
    // Screens have names since version 2.
    let manager: ZxdgOutputManagerV1 = globals.bind(&handle, 2..=3, ()).ok()?;
    let listed = globals.contents().clone_list();
    for (at, global) in listed.iter().filter(|g| g.interface == "wl_output").enumerate() {
        let output: WlOutput = globals.registry().bind(global.name, global.version.min(3), &handle, ());
        manager.get_xdg_output(&output, &handle, at);
    }
    let mut said = Said::default();
    queue.roundtrip(&mut said).ok()?;
    let sizes = said.0.into_values().filter_map(|(name, (width, height))| {
        // As the kit makes it, in `PlatformDisplay::uuid`.
        let name = uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_DNS, name?.as_bytes()).to_string();
        (width > 0 && height > 0).then(|| (name, size(px(width as f32), px(height as f32))))
    });
    Some(sizes.collect())
}
