//! Photographs and other pictures made of pixels.

use std::io::Cursor;

use image::{
    ColorType, DynamicImage, ImageDecoder, ImageReader, RgbaImage,
    codecs::{png::PngDecoder, webp::WebPDecoder},
};
use moxcms::{ColorProfile, DataColorSpace, Layout, TransformOptions};
use nexmap_picture::bitmap::Bitmap;

use crate::{ImageError, anew, check, check::Kind, limits};

/// Below this it looks coarse in print.
const COARSE: u32 = 240;
/// Real colour profiles are a few kilobytes, and those of printers a few hundred.
const MAX_PROFILE: usize = 2 * 1024 * 1024;

/// Decodes a picture: upright, in sRGB and without empty margins.
pub(crate) fn read(bytes: &[u8], kind: Kind) -> Result<(RgbaImage, Vec<String>), ImageError> {
    let picture = decode(bytes, kind)?;
    let mut notes = Vec::new();
    if moves(bytes, kind) {
        notes.push("It moves. Only its first picture is used.".to_owned());
    }
    trimmed(picture, notes)
}

/// The same for a bitmap, which [`check::glance`] has let through.
pub(crate) fn read_bitmap(bytes: &[u8]) -> Result<(RgbaImage, Vec<String>), ImageError> {
    let bitmap = Bitmap::read(bytes).map_err(|_| ImageError::Damaged)?;
    let picture = RgbaImage::from_raw(bitmap.width, bitmap.height, bitmap.rgba());
    trimmed(picture.ok_or(ImageError::Damaged)?, Vec::new())
}

fn trimmed(picture: RgbaImage, mut notes: Vec<String>) -> Result<(RgbaImage, Vec<String>), ImageError> {
    let picture = anew::trim(picture).ok_or(ImageError::Empty)?;
    let (width, height) = picture.dimensions();
    if width.max(height) < COARSE {
        notes.push(format!(
            "It is only {width} by {height} pixels, so it may look coarse in print. Use a larger one if you have it."
        ));
    }
    Ok((picture, notes))
}

pub(crate) fn decode(bytes: &[u8], kind: Kind) -> Result<RgbaImage, ImageError> {
    let damaged = |_| ImageError::Damaged;
    let mut reader = ImageReader::with_format(Cursor::new(bytes), kind.format());
    reader.limits(limits());
    let mut decoder = reader.into_decoder().map_err(damaged)?;
    // The decoder may find another size than the header gave.
    check::sides(decoder.dimensions())?;
    let turned = decoder.orientation().map_err(damaged)?;
    let profile = decoder.icc_profile().ok().flatten().filter(|p| p.len() <= MAX_PROFILE);
    let grey =
        matches!(decoder.color_type(), ColorType::L8 | ColorType::La8 | ColorType::L16 | ColorType::La16);
    let mut picture = DynamicImage::from_decoder(decoder).map_err(damaged)?;
    picture.apply_orientation(turned);
    let mut picture = picture.into_rgba8();
    if let Some(profile) = profile.filter(|_| !grey) {
        to_srgb(&mut picture, &profile);
    }
    Ok(picture)
}

/// Turns colours into those of a screen. A profile that makes no sense is as if there were
/// none.
fn to_srgb(picture: &mut RgbaImage, profile: &[u8]) {
    let Ok(profile) = ColorProfile::new_from_slice(profile) else { return };
    if profile.color_space != DataColorSpace::Rgb {
        return;
    }
    let screen = ColorProfile::new_srgb();
    let Ok(turn) =
        profile.create_transform_8bit(Layout::Rgba, &screen, Layout::Rgba, TransformOptions::default())
    else {
        return;
    };
    let row = picture.width() as usize * 4;
    let mut out = vec![0; row];
    for line in picture.chunks_exact_mut(row) {
        if turn.transform(line, &mut out).is_err() {
            return;
        }
        line.copy_from_slice(&out);
    }
}

fn moves(bytes: &[u8], kind: Kind) -> bool {
    match kind {
        Kind::Png => PngDecoder::with_limits(Cursor::new(bytes), limits())
            .is_ok_and(|png| png.is_apng().unwrap_or(false)),
        Kind::WebP => WebPDecoder::new(Cursor::new(bytes)).is_ok_and(|webp| webp.has_animation()),
        Kind::Jpeg => false,
    }
}
