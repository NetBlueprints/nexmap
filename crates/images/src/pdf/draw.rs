//! Draws a page as pixels.

use std::{
    io::Cursor,
    panic::{AssertUnwindSafe, catch_unwind},
};

use hayro::{
    RenderCache, RenderSettings,
    hayro_interpret::{InterpreterSettings, util::TransformExt as _},
    hayro_syntax::page::Page,
    kurbo::Affine,
    render_into,
    vello_cpu::{
        Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit, color::palette::css::WHITE,
    },
};
use image::{ImageFormat, RgbImage, codecs::jpeg::JpegEncoder, imageops};

use super::MOST_KEPT;

/// Rows that are drawn at once where the whole page is too much for the drawing library.
const ROWS: u32 = 512;
/// Above this a page is packed as a photograph if that is smaller.
const PLAIN: usize = 3 * 1024 * 1024;
const QUALITY: u8 = 85;

/// A page on white paper, exactly so many pixels.
pub(super) fn page<'a>(
    page: &'a Page<'a>,
    cache: &RenderCache<'a>,
    (width, height): (u32, u32),
    crowded: bool,
) -> Option<RgbImage> {
    let whole = || rows(page, cache, (width, height), height);
    let parts = || rows(page, cache, (width, height), ROWS);
    if crowded {
        return parts();
    }
    // The library gives up on more edges than it can count. In parts there are fewer of them.
    catch_unwind(AssertUnwindSafe(whole)).unwrap_or_else(|_| parts())
}

fn rows<'a>(
    page: &'a Page<'a>,
    cache: &RenderCache<'a>,
    (width, height): (u32, u32),
    at_once: u32,
) -> Option<RgbImage> {
    let (w, h) = page.render_dimensions();
    let scale = Affine::scale_non_uniform(f64::from(width) / f64::from(w), f64::from(height) / f64::from(h));
    let at = scale * page.initial_transform(true).to_kurbo();
    let mut out = Vec::with_capacity(width as usize * height as usize * 3);
    let settings = InterpreterSettings::default();
    let looks = RenderSettings { hinting: false, ..Default::default() };
    for top in (0..height).step_by(at_once.max(1) as usize) {
        let tall = at_once.min(height - top);
        let (wide, tall) = (u16::try_from(width).ok()?, u16::try_from(tall).ok()?);
        let mut context = RenderContext::new(wide, tall);
        let at = Affine::translate((0., -f64::from(top))) * at;
        render_into(page, cache, &settings, &looks, &mut context, at);
        context.flush();
        let mut pixels = Pixmap::new(wide, tall);
        context.render_with(
            &mut pixels,
            &mut Resources::default(),
            RasterizerSettings { target_init: TargetInit::Clear(WHITE), ..Default::default() },
        );
        out.extend(pixels.data().iter().flat_map(|p| [p.r, p.g, p.b]));
    }
    RgbImage::from_raw(width, height, out)
}

/// Packs a page, smaller if it has to be. `None` when it is all of one colour.
pub(super) fn pack(mut picture: RgbImage) -> Option<(&'static str, Vec<u8>, (u32, u32))> {
    let first = *picture.pixels().next()?;
    if picture.pixels().all(|p| *p == first) {
        return None;
    }
    let grey = picture.pixels().all(|p| p.0[0] == p.0[1] && p.0[1] == p.0[2]);
    let png = |picture: &RgbImage| {
        let mut out = Cursor::new(Vec::new());
        if grey {
            let grey: Vec<u8> = picture.pixels().map(|p| p.0[0]).collect();
            image::GrayImage::from_raw(picture.width(), picture.height(), grey)?
                .write_to(&mut out, ImageFormat::Png)
                .ok()?;
        } else {
            picture.write_to(&mut out, ImageFormat::Png).ok()?;
        }
        Some(out.into_inner())
    };
    let plain = png(&picture)?;
    if plain.len() <= PLAIN {
        return Some(("image/png", plain, picture.dimensions()));
    }
    drop(plain);
    loop {
        let (width, height) = picture.dimensions();
        let mut jpeg = Vec::new();
        picture.write_with_encoder(JpegEncoder::new_with_quality(&mut jpeg, QUALITY)).ok()?;
        if jpeg.len() <= MOST_KEPT {
            return Some(("image/jpeg", jpeg, (width, height)));
        }
        // A little less than the bytes ask for, as small pictures pack worse.
        let less = (MOST_KEPT as f64 / jpeg.len() as f64).sqrt() * 0.9;
        let side = |n: u32| ((f64::from(n) * less) as u32).max(1);
        picture = imageops::resize(&picture, side(width), side(height), imageops::FilterType::Triangle);
    }
}
