//! Pixels made ready to keep: cut to what is in them, made smaller and packed.

use std::io::Cursor;

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage, imageops};

use crate::{LONGEST, MOST_KEPT, check::Kind};

/// Fainter than this is not there.
const FAINT: u8 = 8;
/// A photograph's plain ground is never quite plain, least of all beside letters.
const UNEVEN: u8 = 24;
/// From here on a ground is paper. A darker or coloured one belongs to the picture.
const WHITE: u8 = 236;
/// Up to this a picture is kept without any loss. Drawings and letters are far below it.
const SMALL: usize = 160 * 1024;

/// The box round everything that differs from an empty background: a clear one, or a white
/// one in all four corners. Any other colour is part of the picture, such as the red square
/// round a white letter, and stays whole. `None` when there is nothing to see at all.
pub(crate) fn content(picture: &RgbaImage) -> Option<[u32; 4]> {
    let (w, h) = picture.dimensions();
    let (right, bottom) = (w.checked_sub(1)?, h.checked_sub(1)?);
    let corner = *picture.get_pixel(0, 0);
    let near = |a: Rgba<u8>, b: Rgba<u8>| a.0.iter().zip(b.0).all(|(a, b)| a.abs_diff(b) <= UNEVEN);
    let solid = corner.0[3] > 255 - FAINT
        && [(right, 0), (0, bottom), (right, bottom)]
            .iter()
            .all(|(x, y)| near(*picture.get_pixel(*x, *y), corner));
    let is_ground = |p: &Rgba<u8>| p.0[3] <= FAINT || (solid && near(*p, corner));
    let mut found: Option<[u32; 4]> = None;
    for (y, row) in picture.rows().enumerate() {
        let y = y as u32;
        let Some(first) = row.clone().position(|p| !is_ground(p)) else { continue };
        let last = row.len() - 1 - row.rev().position(|p| !is_ground(p)).unwrap_or(0);
        let (first, last) = (first as u32, last as u32);
        found = Some(match found {
            None => [first, y, last, y],
            Some([l, t, r, _]) => [l.min(first), t, r.max(last), y],
        });
    }
    let [l, t, r, b] = found?;
    if !solid {
        return Some([l, t, r - l + 1, b - t + 1]);
    }
    if corner.0[..3].iter().any(|c| *c < WHITE) {
        return Some([0, 0, w, h]);
    }
    // A little of the paper stays, or on another colour the letters would touch the edge.
    let room = ((r - l + 1).min(b - t + 1) / 8).max(1);
    let (l, t) = (l.saturating_sub(room), t.saturating_sub(room));
    let (r, b) = ((r + room).min(right), (b + room).min(bottom));
    Some([l, t, r - l + 1, b - t + 1])
}

/// Cuts empty margins off. `None` when there is nothing else.
pub(crate) fn trim(picture: RgbaImage) -> Option<RgbaImage> {
    let [x, y, w, h] = content(&picture)?;
    let mut cut = if (w, h) == picture.dimensions() {
        picture
    } else {
        imageops::crop_imm(&picture, x, y, w, h).to_image()
    };
    // Colour that nobody sees is not kept: it may be what was cut out of the picture.
    cut.pixels_mut().filter(|p| p.0[3] == 0).for_each(|p| p.0 = [0; 4]);
    Some(cut)
}

/// Makes a picture smaller to fit a box, and never larger. Clear pixels do not tint their
/// neighbours.
pub(crate) fn fit(picture: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    let (w, h) = picture.dimensions();
    let scale = (f64::from(width) / f64::from(w)).min(f64::from(height) / f64::from(h));
    if scale >= 1. {
        return picture.clone();
    }
    let side = |n: u32| ((f64::from(n) * scale).round() as u32).max(1);
    squeeze(picture, side(w), side(h))
}

/// The same to exactly this size. Every pixel of the picture counts for what comes out, so
/// thin lines and small letters stay smooth.
pub(crate) fn squeeze(picture: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    let (w, h) = picture.dimensions();
    let scale = (f64::from(width) / f64::from(w)).max(f64::from(height) / f64::from(h));
    // Whole steps first, which cost little, and leave twice as much as is wanted.
    let step = (0.5 / scale).floor() as u32;
    let coarse = (step > 1).then(|| shrink(picture, step));
    let picture = coarse.as_ref().unwrap_or(picture);
    let deep =
        image::ImageBuffer::<Rgba<u16>, Vec<u16>>::from_fn(picture.width(), picture.height(), |x, y| {
            let [r, g, b, a] = picture.get_pixel(x, y).0;
            let part = |c: u8| u16::from(c) * u16::from(a);
            Rgba([part(r), part(g), part(b), u16::from(a) * 255])
        });
    let small = imageops::resize(&deep, width, height, imageops::FilterType::CatmullRom);
    RgbaImage::from_fn(small.width(), small.height(), |x, y| plain(small.get_pixel(x, y).0.map(f32::from)))
}

/// Colour with its clearness multiplied in, each up to 255 times 255, made plain again.
fn plain([r, g, b, a]: [f32; 4]) -> Rgba<u8> {
    let alpha = (a / 255.).round().clamp(0., 255.);
    if alpha < 1. {
        return Rgba([0; 4]);
    }
    let part = |c: f32| (c / a * 255.).round().clamp(0., 255.) as u8;
    Rgba([part(r), part(g), part(b), alpha as u8])
}

/// The mean of each square of `step` pixels.
fn shrink(picture: &RgbaImage, step: u32) -> RgbaImage {
    let (w, h) = (picture.width().div_ceil(step), picture.height().div_ceil(step));
    let mut out = RgbaImage::new(w, h);
    let across = picture.width() as usize * 4;
    let mut sums: Vec<([u32; 4], u32)> = vec![([0; 4], 0); w as usize];
    for (rows, line) in picture.chunks(across * step as usize).zip(out.chunks_mut(w as usize * 4)) {
        sums.fill(([0; 4], 0));
        for row in rows.chunks(across) {
            for (pixels, (sum, count)) in row.chunks(step as usize * 4).zip(&mut sums) {
                for [r, g, b, a] in pixels.as_chunks::<4>().0 {
                    let clear = u32::from(*a);
                    sum[0] += u32::from(*r) * clear;
                    sum[1] += u32::from(*g) * clear;
                    sum[2] += u32::from(*b) * clear;
                    sum[3] += clear * 255;
                    *count += 1;
                }
            }
        }
        for ((sum, count), pixel) in sums.iter().zip(line.as_chunks_mut::<4>().0) {
            *pixel = plain(sum.map(|n| n as f32 / (*count).max(1) as f32)).0;
        }
    }
    out
}

/// Packs a picture into at most [`MOST_KEPT`] bytes, smaller if need be. Without loss where
/// that is small, and otherwise with as little as cannot be seen.
pub(crate) fn pack(picture: &RgbaImage) -> Option<(Kind, Vec<u8>, (u32, u32))> {
    let mut picture = fit(picture, LONGEST, LONGEST);
    loop {
        let size = picture.dimensions();
        let exact = without_loss(&picture)?;
        if exact.1.len() <= SMALL {
            return Some((exact.0, exact.1, size));
        }
        for quality in [90, 80] {
            if let Some(photo) = with_loss(&picture, quality).filter(|p| p.len() <= MOST_KEPT)
                && photo.len() * 3 < exact.1.len() * 2
            {
                return Some((Kind::WebP, photo, size));
            }
        }
        if exact.1.len() <= MOST_KEPT {
            return Some((exact.0, exact.1, size));
        }
        let longest = size.0.max(size.1) * 3 / 4;
        if longest < 16 {
            return None;
        }
        picture = fit(&picture, longest, longest);
    }
}

fn is_clear(picture: &RgbaImage) -> bool {
    picture.pixels().any(|p| p.0[3] < 255)
}

fn without_loss(picture: &RgbaImage) -> Option<(Kind, Vec<u8>)> {
    let picture = DynamicImage::ImageRgba8(picture.clone());
    let clear = picture.as_rgba8().is_some_and(is_clear);
    let picture = if clear { picture } else { DynamicImage::ImageRgb8(picture.into_rgb8()) };
    let packed = |format| {
        let mut out = Vec::new();
        picture.write_to(&mut Cursor::new(&mut out), format).ok().map(|()| out)
    };
    match (packed(ImageFormat::Png), packed(ImageFormat::WebP)) {
        (Some(png), Some(webp)) if webp.len() < png.len() => Some((Kind::WebP, webp)),
        (Some(png), _) => Some((Kind::Png, png)),
        (None, webp) => webp.map(|webp| (Kind::WebP, webp)),
    }
}

fn with_loss(picture: &RgbaImage, quality: u8) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = image_webp::WebPEncoder::new(&mut out);
    let mut how = image_webp::EncoderParams::default();
    (how.use_lossy, how.lossy_quality) = (true, quality);
    encoder.set_params(how);
    let (w, h) = picture.dimensions();
    if is_clear(picture) {
        encoder.encode(picture, w, h, image_webp::ColorType::Rgba8).ok()?;
    } else {
        let plain: Vec<u8> = picture.pixels().flat_map(|p| [p.0[0], p.0[1], p.0[2]]).collect();
        encoder.encode(&plain, w, h, image_webp::ColorType::Rgb8).ok()?;
    }
    Some(out)
}
