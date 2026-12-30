use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, PoisonError},
};

use gpui_kit::{App, DevicePixels, RenderImage, SvgRenderer, SvgSize, Window, size};
use nexmap_art::{Detail, Line, Look, Material, Seen, Theme, VIEW, model_svg};

use crate::motion;

/// Widths, in physical pixels, that models are drawn at. A model is shown from
/// the next size up, so it is only ever scaled down, and slightly.
const SIZES: [u32; 11] = [16, 24, 32, 48, 64, 96, 128, 192, 256, 384, 512];

/// How the models are coloured.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Finish {
    #[default]
    Light,
    Dark,
    /// White lines on blue paper.
    Blueprint,
}

type Key = (Look, Seen, u32);
/// Finished drawings, on their way back from other threads.
type Inbox = Arc<Mutex<Vec<(Finish, Key, Option<Arc<RenderImage>>)>>>;

/// Device models as images, drawn on other threads when first needed and then reused.
#[derive(Default)]
pub struct Sprites {
    images: HashMap<Key, Arc<RenderImage>>,
    asked: HashSet<Key>,
    inbox: Inbox,
    finish: Finish,
}

impl Sprites {
    /// Call at the start of each frame.
    pub fn begin(&mut self, finish: Finish, window: &mut Window, cx: &mut App) {
        if self.finish != finish {
            self.finish = finish;
            self.asked.clear();
            for (_, image) in self.images.drain() {
                cx.drop_image(image, Some(window));
            }
        }
        let arrived = std::mem::take(&mut *self.inbox.lock().unwrap_or_else(PoisonError::into_inner));
        for (finish, key, image) in arrived {
            if finish == self.finish
                && self.asked.remove(&key)
                && let Some(image) = image
            {
                self.images.insert(key, image);
            }
        }
    }

    /// The image for a device shown `width` logical pixels wide. While it is being
    /// drawn, that is the nearest size there is.
    pub fn get(
        &mut self,
        look: impl Into<Look>,
        width: f32,
        window: &Window,
        cx: &App,
    ) -> Option<Arc<RenderImage>> {
        self.seen(look.into(), Seen::default(), width, window, cx)
    }

    /// The same for a device that looks another way than it is drawn.
    pub fn seen(
        &mut self,
        look: Look,
        from: Seen,
        width: f32,
        window: &Window,
        cx: &App,
    ) -> Option<Arc<RenderImage>> {
        let scale = window.scale_factor();
        let needed = (width * scale).ceil() as u32;
        let side = SIZES.into_iter().find(|side| *side >= needed).unwrap_or(SIZES[SIZES.len() - 1]);
        let key = (look, from, side);
        if let Some(image) = self.images.get(&key) {
            return Some(image.clone());
        }
        // A frame is wanted until the drawing is back.
        motion::once_more(window);
        if self.asked.insert(key) {
            let (inbox, finish, renderer) = (self.inbox.clone(), self.finish, cx.svg_renderer());
            cx.background_executor()
                .spawn(async move {
                    let image = draw(&renderer, (look, from), side, scale, finish);
                    inbox.lock().unwrap_or_else(PoisonError::into_inner).push((finish, key, image));
                })
                .detach();
        }
        SIZES
            .into_iter()
            .filter_map(|other| Some((other.abs_diff(side), self.images.get(&(look, from, other))?)))
            .min_by_key(|(distance, _)| *distance)
            .map(|(_, image)| image.clone())
    }
}

fn draw(
    renderer: &SvgRenderer,
    (look, from): (Look, Seen),
    side: u32,
    scale: f32,
    finish: Finish,
) -> Option<Arc<RenderImage>> {
    let wide = side as f32 / scale;
    let model = &nexmap_art::seen(look, from, Detail::for_size(wide));
    // Hairlines are one logical pixel, so they match the rest of the interface.
    let svg = match finish {
        Finish::Light => model_svg(model, Theme::Light, wide),
        Finish::Dark => model_svg(model, Theme::Dark, wide),
        Finish::Blueprint => line_drawing(model, wide),
    };
    let parsed = renderer.parse_svg(svg.as_bytes()).ok()?;
    let pixels = DevicePixels(side as i32);
    renderer.render_parsed(&parsed, SvgSize::ExactSize(size(pixels, pixels))).ok()
}

/// A model as white lines, its faces filled with the paper so nothing shows through.
fn line_drawing(model: &nexmap_art::Model, wide: f32) -> String {
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {VIEW} {VIEW}"><g stroke-width="{}" stroke-linejoin="round">"#,
        VIEW / wide.max(1.)
    );
    for poly in &model.polys {
        let path: String = poly
            .points
            .iter()
            .enumerate()
            .map(|(i, p)| format!("{}{:.2} {:.2}", if i == 0 { 'M' } else { 'L' }, p[0], p[1]))
            .collect();
        let solid = matches!(poly.material, Material::Led | Material::Accent | Material::Print);
        let fill = match (poly.fill, solid) {
            (false, _) => "none",
            (true, true) => "#e6f0ff",
            (true, false) => match poly.material {
                Material::BodyTop => "#1b4f91",
                Material::BodySide => "#123b71",
                _ => "#164481",
            },
        };
        let stroke = match poly.line {
            Line::None => "none",
            Line::Fine => "#7fa6d8",
            Line::Hair => "#dbe8fb",
        };
        out += &format!(
            r#"<path fill="{fill}" stroke="{stroke}" fill-opacity="{}" d="{path}Z"/>"#,
            poly.opacity
        );
    }
    out + "</g></svg>"
}
