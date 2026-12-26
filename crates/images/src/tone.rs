//! Whether a picture can be told from what is behind it.

use std::sync::LazyLock;

use image::RgbaImage;

use crate::anew::fit;

/// A colour as red, green and blue.
pub type Rgb = [u8; 3];

/// Behind a picture made for paper, and behind one made for dark, where they would be lost.
const PALE: Rgb = [0xfa, 0xfa, 0xfa];
const DEEP: Rgb = [0x1f, 0x1f, 0x1f];
/// The share of its outline that may be lost before it is hardly seen.
const LOST: f64 = 0.3;

/// Colours along the outline of a picture, with how solid each is.
#[derive(Debug)]
pub(crate) struct Edge {
    colours: Vec<[u8; 4]>,
    /// The picture is solid to its edges, and these are the colours of all of it.
    whole: bool,
}

impl Edge {
    pub fn of(picture: &RgbaImage) -> Self {
        let small = fit(picture, 256, 256);
        match outline(&small) {
            Some(colours) => Self { colours, whole: false },
            None => Self { colours: small.pixels().map(|p| p.0).collect(), whole: true },
        }
    }

    /// The share that cannot be told from a background, from 0 to 1.
    fn lost_on(&self, ground: Rgb) -> f64 {
        let (mut lost, mut all) = (0., 0.);
        for [r, g, b, a] in &self.colours {
            let solid = f64::from(*a) / 255.;
            let over = |c: u8, under: u8| (f64::from(c) * solid + f64::from(under) * (1. - solid)) as u8;
            let shown = [over(*r, ground[0]), over(*g, ground[1]), over(*b, ground[2])];
            all += solid;
            if !is_seen(shown, ground) {
                lost += solid;
            }
        }
        let share = if all > 0. { lost / all } else { 0. };
        // One that brings its own background has something else on it, or it is lost.
        if self.whole { f64::from(share > 0.98) } else { share }
    }

    pub fn plate(&self, ground: Rgb) -> Option<Rgb> {
        let lost = self.lost_on(ground);
        if lost <= LOST {
            return None;
        }
        let best = [PALE, DEEP].into_iter().min_by(|a, b| self.lost_on(*a).total_cmp(&self.lost_on(*b)))?;
        (self.lost_on(best) < lost).then_some(best)
    }
}

/// The colours where a picture meets what is behind it. What is enclosed, such as white
/// letters on a red square, does not matter. A picture that is solid to its edges brings
/// its own background, so it is `None`.
fn outline(picture: &RgbaImage) -> Option<Vec<[u8; 4]>> {
    let (w, h) = picture.dimensions();
    const CLEAR: u8 = 64;
    let is_clear = |x: u32, y: u32| picture.get_pixel(x, y).0[3] < CLEAR;
    let mut outside = vec![false; w as usize * h as usize];
    let at = |x: u32, y: u32| y as usize * w as usize + x as usize;
    let mut next: Vec<(u32, u32)> = Vec::new();
    let border = (0..w).flat_map(|x| [(x, 0), (x, h - 1)]).chain((0..h).flat_map(|y| [(0, y), (w - 1, y)]));
    let mut solid = 0usize;
    let mut around = 0usize;
    for (x, y) in border {
        around += 1;
        if is_clear(x, y) {
            if !std::mem::replace(&mut outside[at(x, y)], true) {
                next.push((x, y));
            }
        } else {
            solid += 1;
        }
    }
    if solid * 10 > around * 9 {
        return None;
    }
    while let Some((x, y)) = next.pop() {
        for (nx, ny) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
            if nx < w && ny < h && is_clear(nx, ny) && !std::mem::replace(&mut outside[at(nx, ny)], true) {
                next.push((nx, ny));
            }
        }
    }
    let touches = |x: u32, y: u32| {
        // Two steps, past the soft edge that every shape has.
        (y.saturating_sub(2)..(y + 3).min(h))
            .any(|ny| (x.saturating_sub(2)..(x + 3).min(w)).any(|nx| outside[at(nx, ny)]))
            || x == 0
            || y == 0
            || x + 1 == w
            || y + 1 == h
    };
    let shown = picture.enumerate_pixels().filter(|(.., p)| p.0[3] >= CLEAR);
    Some(shown.filter(|(x, y, _)| touches(*x, *y)).map(|(.., p)| p.0).collect())
}

/// Whether one colour can be told from another at a glance: by how light it is, or by a
/// strong hue on a light ground, such as yellow on white.
fn is_seen(colour: Rgb, ground: Rgb) -> bool {
    static LINEAR: LazyLock<[f64; 256]> = LazyLock::new(|| {
        std::array::from_fn(|i| {
            let c = i as f64 / 255.;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        })
    });
    let light = |[r, g, b]: Rgb| {
        0.2126 * LINEAR[usize::from(r)] + 0.7152 * LINEAR[usize::from(g)] + 0.0722 * LINEAR[usize::from(b)]
    };
    let (a, b) = (light(colour), light(ground));
    let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
    let hue =
        |c: Rgb| i32::from(c.into_iter().max().unwrap_or(0)) - i32::from(c.into_iter().min().unwrap_or(0));
    ratio >= 2.1 || (ratio >= 1.25 && a.min(b) > 0.3 && (hue(colour) - hue(ground)).abs() > 110)
}
