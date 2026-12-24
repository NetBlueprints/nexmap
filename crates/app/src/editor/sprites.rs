use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::{App, DevicePixels, RenderImage, SvgSize, Window, size};
use nexmap_art::{Detail, Device, Theme, model, model_svg};

/// Widths, in physical pixels, that models are drawn at. A model is shown from
/// the next size up, so it is only ever scaled down, and slightly.
const SIZES: [u32; 11] = [16, 24, 32, 48, 64, 96, 128, 192, 256, 384, 512];
/// Drawing time allowed per frame. The rest waits, shown from another size.
const BUDGET: Duration = Duration::from_millis(3);

/// Device models as images, drawn when first needed and then reused.
#[derive(Default)]
pub struct Sprites {
    images: HashMap<(Device, u32), Arc<RenderImage>>,
    dark: bool,
    spent: Duration,
}

impl Sprites {
    /// Call at the start of each frame.
    pub fn begin(&mut self, dark: bool, window: &mut Window, cx: &mut App) {
        self.spent = Duration::ZERO;
        if self.dark != dark {
            self.dark = dark;
            for (_, image) in self.images.drain() {
                cx.drop_image(image, Some(window));
            }
        }
    }

    /// The image for a device shown `width` logical pixels wide.
    pub fn get(&mut self, device: Device, width: f32, window: &Window, cx: &App) -> Option<Arc<RenderImage>> {
        let scale = window.scale_factor();
        let needed = (width * scale).ceil() as u32;
        let side = SIZES.into_iter().find(|side| *side >= needed).unwrap_or(SIZES[SIZES.len() - 1]);
        if let Some(image) = self.images.get(&(device, side)) {
            return Some(image.clone());
        }
        if self.spent < BUDGET {
            let start = Instant::now();
            let image = self.draw(device, side, scale, cx);
            self.spent += start.elapsed();
            if let Some(image) = image {
                self.images.insert((device, side), image.clone());
                return Some(image);
            }
        } else {
            window.request_animation_frame();
        }
        // Whatever is ready, preferring the closest size.
        SIZES
            .into_iter()
            .filter_map(|other| Some((other.abs_diff(side), self.images.get(&(device, other))?)))
            .min_by_key(|(distance, _)| *distance)
            .map(|(_, image)| image.clone())
    }

    fn draw(&self, device: Device, side: u32, scale: f32, cx: &App) -> Option<Arc<RenderImage>> {
        let theme = if self.dark { Theme::Dark } else { Theme::Light };
        let detail = Detail::for_size(side as f32 / scale);
        // Hairlines are one logical pixel, so they match the rest of the interface.
        let svg = model_svg(model(device, detail), theme, side as f32 / scale);
        let renderer = cx.svg_renderer();
        let parsed = renderer.parse_svg(svg.as_bytes()).ok()?;
        let pixels = DevicePixels(side as i32);
        renderer.render_parsed(&parsed, SvgSize::ExactSize(size(pixels, pixels))).ok()
    }
}
