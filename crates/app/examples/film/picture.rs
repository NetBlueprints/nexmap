//! Puts a frame together: the part of the window that is looked at, the mouse and its
//! rings, and below them a strip with what is said and the keys that are pressed.

use std::{collections::HashMap, sync::Arc};

use image::RgbaImage;
use resvg::{tiny_skia as sk, usvg};

use super::{
    player::{Moment, WINDOW},
    script::{EDGE, SANS, SIZE, WORDS, width},
};

/// As wide as the film, in the proportions of the window. The strip is below it.
const VIEW: usize = 972;
/// The parts of the colours in one row.
const ROW: usize = SIZE.0 * 3;

const KEYS: f32 = 32.;

/// The colours of the design language that a film needs.
#[derive(Clone, Copy)]
pub struct Colours {
    page: [u8; 3],
    text: &'static str,
    line: [u8; 3],
    cap: &'static str,
    cap_line: &'static str,
    cap_foot: &'static str,
    spark: [u8; 3],
    pointer: (&'static str, &'static str),
}

impl Colours {
    pub fn of(dark: bool) -> Self {
        if dark {
            Self {
                page: [0x0a, 0x0a, 0x0a],
                text: "#f4f4f4",
                line: [0x26, 0x26, 0x26],
                cap: "#1c1c1c",
                cap_line: "#454545",
                cap_foot: "#333333",
                spark: [0x4d, 0x8d, 0xff],
                pointer: ("#ffffff", "#0a0a0a"),
            }
        } else {
            Self {
                page: [0xff, 0xff, 0xff],
                text: "#141414",
                line: [0xe6, 0xe6, 0xe6],
                cap: "#ffffff",
                cap_line: "#c9c9c9",
                cap_foot: "#dcdcdc",
                spark: [0x25, 0x63, 0xeb],
                pointer: ("#141414", "#ffffff"),
            }
        }
    }
}

/// What the window looks like.
pub struct Shown {
    pub now: Arc<RgbaImage>,
    /// What it looked like before something sudden, and how much of that is over.
    pub going: Option<(Arc<RgbaImage>, f32)>,
}

/// Draws frames of one film. Each thread that draws has one of its own.
pub struct Painter {
    colours: Colours,
    options: Arc<usvg::Options<'static>>,
    pointer: Option<usvg::Tree>,
    file: Option<usvg::Tree>,
    trees: HashMap<String, Option<Arc<usvg::Tree>>>,
}

pub fn options() -> Arc<usvg::Options<'static>> {
    let mut options = usvg::Options { font_family: "Geist".into(), ..Default::default() };
    options.fontdb_mut().load_font_data(SANS.to_vec());
    Arc::new(options)
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;")
}

impl Painter {
    pub fn new(dark: bool, options: Arc<usvg::Options<'static>>) -> Self {
        let colours = Colours::of(dark);
        let (fill, edge) = colours.pointer;
        let arrow = "M2 1.5 L2 25.2 L7.9 19.6 L11.9 29 L16.4 27.1 L12.5 17.9 L20.5 17.6 Z";
        let pointer = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><g transform="scale(1.62)">
            <path d="{arrow}" transform="translate(0.6 1.6)" fill="black" stroke="black" stroke-width="3.4" stroke-linejoin="round" opacity="0.16"/>
            <path d="{arrow}" transform="translate(0.2 0.7)" fill="black" stroke="black" stroke-width="2.4" stroke-linejoin="round" opacity="0.16"/>
            <path d="{arrow}" fill="{fill}" stroke="{edge}" stroke-width="1.7" stroke-linejoin="round"/></g></svg>"#
        );
        let pointer = usvg::Tree::from_str(&pointer, &options).ok();
        // A sheet with a corner turned down, as a system shows a file that is carried.
        let file = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><path d="M9 3h28l16 16v42H9z" fill="{}" stroke="{}" stroke-width="2.4" stroke-linejoin="round"/><path d="M37 3v16h16M19 48V30h24v18zM31 30v18" fill="none" stroke="{}" stroke-width="2.4"/></svg>"#,
            edge, fill, fill
        );
        let file = usvg::Tree::from_str(&file, &options).ok();
        Self { colours, options, pointer, file, trees: HashMap::new() }
    }

    fn tree(&mut self, key: &str, make: impl FnOnce(&Colours) -> String) -> Option<Arc<usvg::Tree>> {
        if let Some(tree) = self.trees.get(key) {
            return tree.clone();
        }
        let tree = usvg::Tree::from_str(&make(&self.colours), &self.options).ok().map(Arc::new);
        self.trees.insert(key.to_owned(), tree.clone());
        tree
    }

    /// One frame, three bytes to a pixel.
    pub fn paint(&mut self, window: &Shown, moment: &Moment) -> Vec<u8> {
        let mut out = vec![0; SIZE.0 * SIZE.1 * 3];
        self.view(&window.now, moment, &mut out);
        if let Some((before, over)) = &window.going {
            let mut old = vec![0; SIZE.0 * VIEW * 3];
            self.view(before, moment, &mut old);
            for (to, old) in out.iter_mut().zip(old) {
                *to = (f32::from(*to) * over + f32::from(old) * (1. - over) + 0.5) as u8;
            }
        }
        let c = self.colours;
        for (i, pixel) in out[SIZE.0 * VIEW * 3..].as_chunks_mut::<3>().0.iter_mut().enumerate() {
            *pixel = if i < SIZE.0 * 2 { c.line } else { c.page };
        }
        self.pointer(moment, &mut out);
        self.words(moment, &mut out);
        self.keys(moment, &mut out);
        out
    }

    /// The window, or the part of it that is looked at, without steps from pixel to pixel.
    fn view(&self, window: &RgbaImage, moment: &Moment, out: &mut [u8]) {
        let (across, down) = (window.width() as usize, window.height() as usize);
        let (left, top, closer) = moment.camera;
        let scale = across as f64 / f64::from(WINDOW.0);
        let step = across as f64 / closer / SIZE.0 as f64;
        let columns = weights(left * scale, step, SIZE.0, across);
        let rows = weights(top * scale, step, VIEW, down);
        let source = window.as_raw();

        let first = rows.first().map_or(0, |r| r.0);
        let last = rows.last().map_or(0, |r| r.0 + r.1.len());
        let mut wide = vec![0_f32; (last - first) * SIZE.0 * 3];
        for (row, line) in (first..last).zip(wide.as_chunks_mut::<ROW>().0.iter_mut()) {
            let from = &source[row * across * 4..][..across * 4];
            for ((start, weights), to) in columns.iter().zip(line.as_chunks_mut::<3>().0) {
                let taps = from[start * 4..][..weights.len() * 4].as_chunks::<4>().0;
                let mut sum = [0_f32; 4];
                for (pixel, weight) in taps.iter().zip(weights) {
                    for (sum, part) in sum.iter_mut().zip(pixel) {
                        *sum += f32::from(*part) * weight;
                    }
                }
                *to = [sum[0], sum[1], sum[2]];
            }
        }
        let mut sums = vec![0_f32; SIZE.0 * 3];
        for ((start, weights), to) in rows.iter().zip(out.as_chunks_mut::<ROW>().0.iter_mut()) {
            sums.fill(0.);
            for (i, weight) in weights.iter().enumerate() {
                let line = &wide[(start - first + i) * SIZE.0 * 3..][..SIZE.0 * 3];
                for (sum, part) in sums.iter_mut().zip(line) {
                    *sum += part * weight;
                }
            }
            for (to, sum) in to.iter_mut().zip(&sums) {
                *to = (sum + 0.5).clamp(0., 255.) as u8;
            }
        }
    }

    fn pointer(&self, moment: &Moment, out: &mut [u8]) {
        let (left, top, closer) = moment.camera;
        let scale = SIZE.0 as f64 / f64::from(WINDOW.0) * closer;
        let place = |at: (f32, f32)| {
            (((f64::from(at.0) - left) * scale) as f32, ((f64::from(at.1) - top) * scale) as f32)
        };
        let [r, g, b] = self.colours.spark;
        let colour = |alpha: f32| sk::Color::from_rgba8(r, g, b, (alpha.clamp(0., 1.) * 255.) as u8);
        let disc = |map: &mut sk::Pixmap, at: (f32, f32), radius: f32, alpha: f32, width: Option<f32>| {
            let mut paint = sk::Paint { anti_alias: true, ..Default::default() };
            paint.set_color(colour(alpha));
            let Some(path) = sk::PathBuilder::from_circle(at.0, at.1, radius.max(0.1)) else { return };
            match width {
                Some(width) => {
                    let stroke = sk::Stroke { width, ..Default::default() };
                    map.stroke_path(&path, &paint, &stroke, sk::Transform::identity(), None);
                }
                None => {
                    map.fill_path(&path, &paint, sk::FillRule::Winding, sk::Transform::identity(), None);
                }
            }
        };
        const HALF: f32 = 90.;
        let mut tile = |at: (f32, f32), draw: &mut dyn FnMut(&mut sk::Pixmap, (f32, f32))| {
            let corner = ((at.0 - HALF).floor(), (at.1 - HALF).floor());
            if let Some(mut map) = sk::Pixmap::new(HALF as u32 * 2, HALF as u32 * 2) {
                draw(&mut map, (at.0 - corner.0, at.1 - corner.1));
                lay(&map, (corner.0 as i32, corner.1 as i32), 1., VIEW as i32, out);
            }
        };
        // A press opens like a drop in water, and is gone before the next thing.
        for (at, age) in &moment.presses {
            let t = (age / 0.62).clamp(0., 1.);
            let open = 1. - (1. - t).powi(3);
            let clear = (1. - t).powf(1.4);
            tile(place(*at), &mut |map, at| {
                disc(map, at, 14. + 42. * open, 0.85 * clear, Some(4.5 - 2.5 * t))
            });
        }
        let at = place(moment.pointer);
        let held = moment.held;
        if held > 0.01 {
            tile(at, &mut |map, at| {
                disc(map, at, 25. - 3. * held, 0.24 * held, None);
                disc(map, at, 25. - 3. * held, 0.6 * held, Some(2.));
            });
        }
        if let Some(file) = self.file.as_ref().filter(|_| moment.file) {
            tile(at, &mut |map, at| {
                let to = sk::Transform::from_translate(at.0 + 14., at.1 + 18.);
                resvg::render(file, to, &mut map.as_mut());
            });
        }
        if let Some(pointer) = &self.pointer {
            tile(at, &mut |map, at| {
                // It gives a little as it presses.
                let size = 1. - 0.07 * held;
                let tip = (2. * 1.62, 1.5 * 1.62);
                let to = sk::Transform::from_scale(size, size)
                    .post_translate(at.0 - tip.0 * size, at.1 - tip.1 * size);
                resvg::render(pointer, to, &mut map.as_mut());
            });
        }
    }

    fn words(&mut self, moment: &Moment, out: &mut [u8]) {
        let middle = VIEW as f32 + (SIZE.1 - VIEW) as f32 / 2. + 1.;
        for (words, clear, below) in &moment.captions {
            let tree = self.tree(&format!("say {words}"), |c| {
                format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="80"><text x="0" y="53" font-family="Geist" font-weight="500" font-size="{WORDS}" fill="{}">{}</text></svg>"#,
                    SIZE.0, c.text, escaped(words)
                )
            });
            if let Some(tree) = tree
                && let Some(mut map) = sk::Pixmap::new(SIZE.0 as u32, 100)
            {
                resvg::render(
                    &tree,
                    sk::Transform::from_translate(EDGE, 10. + below * 9.),
                    &mut map.as_mut(),
                );
                lay(&map, (0, (middle - 50.) as i32), *clear, SIZE.1 as i32, out);
            }
        }
    }

    fn keys(&mut self, moment: &Moment, out: &mut [u8]) {
        let middle = VIEW as f32 + (SIZE.1 - VIEW) as f32 / 2. + 1.;
        for (keys, clear, down) in &moment.keys {
            let mut right = SIZE.0 as f32 - EDGE;
            for key in keys.split('+').rev() {
                let wide = (width(key, KEYS) + 34.).max(60.).round();
                right -= wide;
                for (part, tall) in [("foot", 0.), ("cap", 1.)] {
                    let tree = self.tree(&format!("{part} {key}"), |c| cap(c, part, key, wide));
                    let Some(tree) = tree else { continue };
                    let Some(mut map) = sk::Pixmap::new(wide as u32 + 8, 84) else { continue };
                    let to = sk::Transform::from_translate(4., 6. + down * 5. * tall);
                    resvg::render(&tree, to, &mut map.as_mut());
                    lay(&map, (right as i32 - 4, (middle - 42.) as i32), *clear, SIZE.1 as i32, out);
                }
                right -= 12.;
            }
        }
    }
}

/// A key as two pieces: what stands still, and what goes down.
fn cap(c: &Colours, part: &str, key: &str, wide: f32) -> String {
    let inside = if part == "foot" {
        format!(
            r#"<rect x="1" y="9" width="{}" height="58" rx="11" fill="{}" stroke="{}" stroke-width="2"/>"#,
            wide - 2.,
            c.cap_foot,
            c.cap_line
        )
    } else {
        format!(
            r#"<rect x="1" y="3" width="{}" height="58" rx="11" fill="{}" stroke="{}" stroke-width="2"/>
            <text x="{}" y="43" text-anchor="middle" font-family="Geist" font-weight="500" font-size="{KEYS}" fill="{}">{}</text>"#,
            wide - 2.,
            c.cap,
            c.cap_line,
            wide / 2.,
            c.text,
            escaped(key)
        )
    };
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{wide}" height="72">{inside}</svg>"#)
}

/// A round sign to press, for a picture of a film.
pub fn sign() -> Option<sk::Pixmap> {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="120">
        <circle cx="60" cy="60" r="46" fill="#0a0a0a" stroke="#ffffff" stroke-opacity="0.35" stroke-width="1.5"/>
        <path d="M49 40 L49 80 L81 60 Z" fill="#ffffff" stroke="#ffffff" stroke-width="3" stroke-linejoin="round"/></svg>"##;
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).ok()?;
    let mut map = sk::Pixmap::new(120, 120)?;
    resvg::render(&tree, sk::Transform::identity(), &mut map.as_mut());
    Some(map)
}

/// Which pixels go into each new one, and how much of each (Catmull and Rom's curve, made
/// as wide as what has to be taken together).
fn weights(from: f64, step: f64, count: usize, all: usize) -> Vec<(usize, Vec<f32>)> {
    let wide = step.max(1.);
    let curve = |x: f64| {
        let x = x.abs();
        match x {
            x if x < 1. => 1.5 * x.powi(3) - 2.5 * x.powi(2) + 1.,
            x if x < 2. => -0.5 * x.powi(3) + 2.5 * x.powi(2) - 4. * x + 2.,
            _ => 0.,
        }
    };
    (0..count)
        .map(|i| {
            let at = from + (i as f64 + 0.5) * step - 0.5;
            let first = ((at - 2. * wide).ceil().max(0.) as usize).min(all - 1);
            let last = ((at + 2. * wide).floor().max(0.) as usize).clamp(first, all - 1);
            let mut taps: Vec<f32> = (first..=last).map(|p| curve((p as f64 - at) / wide) as f32).collect();
            let sum: f32 = taps.iter().sum();
            taps.iter_mut().for_each(|t| *t /= sum);
            (first, taps)
        })
        .collect()
}

/// Lays a small picture over the film, no lower than `bottom`.
fn lay(map: &sk::Pixmap, (left, top): (i32, i32), clear: f32, bottom: i32, out: &mut [u8]) {
    if clear <= 0. {
        return;
    }
    let (wide, tall) = (map.width() as i32, map.height() as i32);
    for y in top.max(0)..(top + tall).min(bottom) {
        for x in left.max(0)..(left + wide).min(SIZE.0 as i32) {
            let Some(over) = map.pixel((x - left) as u32, (y - top) as u32) else { continue };
            if over.alpha() == 0 {
                continue;
            }
            let at = (y as usize * SIZE.0 + x as usize) * 3;
            let under = 1. - f32::from(over.alpha()) / 255. * clear;
            for (to, part) in out[at..at + 3].iter_mut().zip([over.red(), over.green(), over.blue()]) {
                *to = (f32::from(*to) * under + f32::from(part) * clear + 0.5) as u8;
            }
        }
    }
}
