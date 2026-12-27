//! Turns a drawing into pixels, within limits every program can open.

use std::rc::Rc;

use nexmap_model::Rect;
use nexmap_picture::Room;
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg,
};

use crate::{
    ExportError,
    colour::WHITE,
    draw::{Affine, Drawing, Item},
    fonts::{self, Used},
    progress, svg, typefaces,
};

/// The longest side of a picture, in pixels.
pub const MAX_SIDE: u32 = 16_384;
/// The most pixels in a picture: 80 million take about 320 MB while it is made.
pub const MAX_PIXELS: u64 = 80_000_000;

/// The size a picture comes out at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    /// Smaller than was asked for.
    pub reduced: bool,
}

/// The largest scale, up to the one asked for, that keeps within the limits.
pub fn plan(width: f64, height: f64, scale: f64) -> Plan {
    let side = |n: f64| if n.is_finite() { n.max(1.) } else { 1. };
    let (width, height) = (side(width), side(height));
    let wanted = if scale.is_finite() && scale > 0. { scale } else { 1. };
    let most = f64::from(MAX_SIDE);
    let fit = (most / width).min(most / height).min((MAX_PIXELS as f64 / width / height).sqrt());
    let scale = wanted.min(fit);
    let pixels = |n: f64| ((n * scale).round() as u32).clamp(1, MAX_SIDE);
    let (mut w, mut h) = (pixels(width), pixels(height));
    // Rounding up can go a hair over.
    if u64::from(w) * u64::from(h) > MAX_PIXELS {
        if w >= h {
            w = (MAX_PIXELS / u64::from(h)) as u32;
        } else {
            h = (MAX_PIXELS / u64::from(w)) as u32;
        }
    }
    Plan { width: w, height: h, scale, reduced: wanted > fit }
}

impl Plan {
    /// Says why a picture is smaller than asked for.
    pub(crate) fn note(&self, asked: f64) -> Option<String> {
        self.reduced.then(|| {
            format!(
                "At {asked}× this picture would be too large for most programs to open. It was saved at {}×, \
                 {} by {} pixels. For a sharper copy, export SVG or PDF.",
                (self.scale * 100.).round() / 100.,
                self.width,
                self.height
            )
        })
    }
}

/// Options that keep a picture from reading files: a link inside it finds nothing.
pub(crate) fn options(plain: bool) -> usvg::Options<'static> {
    usvg::Options {
        font_family: "Geist".into(),
        fontdb: fonts::database(plain),
        image_href_resolver: nexmap_picture::own_resolver(),
        ..Default::default()
    }
}

/// Draws at `scale` pixels per unit. The pixels come out with their transparency
/// already multiplied in.
pub(crate) fn render(drawing: &Drawing, scale: f64) -> Result<(Pixmap, Plan), ExportError> {
    let Rect { width, height, .. } = drawing.view;
    let mut parts = progress::stage(3);
    parts.next();
    let plan = plan(width, height, scale);
    let mut used = Used::default();
    drawing.each_text(&mut |t| used.add(t.font, &t.text));
    // Units would be turned into pixels by the reader; here one unit is one pixel.
    let mut plain = drawing.clone();
    plain.unit = crate::draw::Unit::Pixel;
    let side = |pixels: u32, units: f64| f64::from(pixels) / units.max(1.);
    let scale = [side(plan.width, width), side(plan.height, height)];
    crate::pictures::plain(&mut plain.items, drawing.view, scale);
    let (across, down) = (f64::from(plan.width) / width.max(1e-9), f64::from(plan.height) / height.max(1e-9));
    let Rect { x, y, .. } = drawing.view;
    measure(&mut plain.items, Affine([across, 0., 0., down, -x * across, -y * down]));
    if !used.covered() {
        plain.items = typefaces::split_all(plain.items);
        for symbol in plain.symbols.values_mut() {
            *symbol = Rc::new(typefaces::split_all(symbol.to_vec()));
        }
    }
    let text = svg::write(&plain, svg::Fonts::Named);
    parts.next();
    let tree = usvg::Tree::from_str(&text, &options(used.covered())).map_err(|_| ExportError::Drawing)?;
    let mut pixels = Pixmap::new(plan.width, plan.height)
        .ok_or(ExportError::PictureTooLarge { width: plan.width, height: plan.height })?;
    let (x, y) = (
        f64::from(plan.width) / f64::from(tree.size().width()),
        f64::from(plan.height) / f64::from(tree.size().height()),
    );
    parts.next();
    resvg::render(&tree, Transform::from_scale(x as f32, y as f32), &mut pixels.as_mut());
    Ok((pixels, plan))
}

/// Makes the pictures in a drawing as large as they come out, and sets them on whole pixels.
/// What draws them here looks at a few pixels for each it makes, so a picture made much
/// smaller by it would come out ragged. `to` leads from the drawing to its pixels.
fn measure(items: &mut [Item], to: Affine) {
    for item in items {
        match item {
            Item::Group(group) => measure(&mut group.items, to.after(group.transform)),
            Item::Image { at, href, .. } => {
                let [a, b, c, d, e, f] = to.after(*at).0;
                // Turned or mirrored, it does not lie on the pixels anyway.
                if b.abs() > 1e-9 || c.abs() > 1e-9 || !(a > 0. && d > 0. && a.max(d) < 1e5) {
                    continue;
                }
                let (w, h) = (a.round().max(1.), d.round().max(1.));
                if let (Some(made), Some(back)) =
                    (nexmap_images::to_measure(href, w as u32, h as u32), to.back())
                {
                    *href = made.into();
                    *at = back.after(Affine([w, 0., 0., h, e.round(), f.round()]));
                }
            }
            _ => {}
        }
    }
}

pub(crate) fn png(drawing: &Drawing, scale: f64) -> Result<(Vec<u8>, Plan), ExportError> {
    let (pixels, plan) = render(drawing, scale)?;
    let bytes = pixels.encode_png().map_err(|_| ExportError::Drawing)?;
    Ok((bytes, plan))
}

/// `quality` is from 1 to 100. A JPG has no transparency, so a clear ground turns
/// white.
pub(crate) fn jpg(drawing: &Drawing, scale: f64, quality: u8) -> Result<(Vec<u8>, Plan), ExportError> {
    let mut opaque = drawing.clone();
    opaque.ground = opaque.ground.or(Some(WHITE));
    let (pixels, plan) = render(&opaque, scale)?;
    let rgb = rgb(&pixels);
    Ok((encode_jpg(&rgb, plan.width, plan.height, quality)?, plan))
}

fn rgb(pixels: &Pixmap) -> Vec<u8> {
    pixels.data().as_chunks::<4>().0.iter().flat_map(|[r, g, b, _]| [*r, *g, *b]).collect()
}

fn encode_jpg(rgb: &[u8], width: u32, height: u32, quality: u8) -> Result<Vec<u8>, ExportError> {
    let mut out = Vec::new();
    let encoder = jpeg_encoder::Encoder::new(&mut out, quality.clamp(1, 100));
    // Both sides are at most `MAX_SIDE`.
    encoder
        .encode(rgb, width as u16, height as u16, jpeg_encoder::ColorType::Rgb)
        .map_err(|_| ExportError::Drawing)?;
    Ok(out)
}

/// A picture for a PDF, which only takes plain pixels.
pub(crate) struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
    /// Absent when every pixel is solid.
    pub alpha: Option<Vec<u8>>,
}

/// Decodes an embedded picture at about the size it is shown.
pub(crate) fn decode(href: &str, width: f64, height: f64, room: &mut Room) -> Option<Pixels> {
    let shape = |n: f64| (n * 3.).clamp(16., 3000.).round();
    let made = crate::pictures::sized(href, shape(width), shape(height), room)?;
    let mut rgb = Vec::with_capacity(made.rgba.len() / 4 * 3);
    let mut alpha = Vec::with_capacity(made.rgba.len() / 4);
    for [r, g, b, a] in made.rgba.as_chunks::<4>().0 {
        rgb.extend([r, g, b]);
        alpha.push(*a);
    }
    let solid = alpha.iter().all(|a| *a == 255);
    Some(Pixels { width: made.width, height: made.height, rgb, alpha: (!solid).then_some(alpha) })
}

impl Pixels {
    pub fn of(pixels: &Pixmap) -> Self {
        let mut rgb = Vec::with_capacity(pixels.pixels().len() * 3);
        let mut alpha = Vec::with_capacity(pixels.pixels().len());
        for p in pixels.pixels() {
            let p = p.demultiply();
            rgb.extend([p.red(), p.green(), p.blue()]);
            alpha.push(p.alpha());
        }
        let solid = alpha.iter().all(|a| *a == 255);
        Self { width: pixels.width(), height: pixels.height(), rgb, alpha: (!solid).then_some(alpha) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ordinary_picture_keeps_its_scale() {
        assert_eq!(plan(800., 600., 2.), Plan { width: 1600, height: 1200, scale: 2., reduced: false });
        assert!(plan(800., 600., 2.).note(2.).is_none());
    }

    /// The logo as it comes out of a picture is what is left of all its pixels.
    #[test]
    fn a_picture_drawn_much_smaller_stays_smooth_and_in_its_place() {
        // Stripes of one pixel, clear between them, which come out as an even grey.
        let stripes = image(900, 90, |x| if x % 2 == 0 { [0, 0, 0, 255] } else { [0; 4] });
        let inner =
            Item::Image { at: Affine([300., 0., 0., 30., 0., 0.]), href: stripes.into(), opacity: 1. };
        let drawing = Drawing {
            view: Rect { x: -10., y: 5., width: 200., height: 100. },
            ground: Some(WHITE),
            items: vec![Item::placed(Affine::place(20.3, 40.7, 0.37), None, vec![inner])],
            ..Drawing::default()
        };
        for scale in [1., 2., 3.7] {
            let (pixels, plan) = render(&drawing, scale).unwrap();
            let k = plan.scale;
            let at = |x: f64, y: f64| {
                pixels.pixel(((x + 10.) * k) as u32, ((y - 5.) * k) as u32).map(|p| p.red()).unwrap()
            };
            for x in 24..125 {
                let grey = at(f64::from(x), 46.);
                assert!((90..170).contains(&grey), "{scale} {x} {grey}");
            }
            assert!(at(18., 46.) > 250 && at(134., 46.) > 250 && at(60., 54.) > 250, "{scale}");
        }
    }

    fn image(width: u32, height: u32, colour: impl Fn(u32) -> [u8; 4]) -> String {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        let mut pixels = Pixmap::new(width, height).unwrap();
        for (i, p) in pixels.pixels_mut().iter_mut().enumerate() {
            let [r, g, b, a] = colour(i as u32 % width);
            *p = resvg::tiny_skia::ColorU8::from_rgba(r, g, b, a).premultiply();
        }
        format!("data:image/png;base64,{}", STANDARD.encode(pixels.encode_png().unwrap()))
    }

    #[test]
    fn a_large_picture_shrinks_to_the_limits_and_says_so() {
        for (w, h) in [(100_000., 10.), (10., 1e7), (20_000., 20_000.), (9_137.3, 8_755.1), (1e300, f64::NAN)]
        {
            let plan = plan(w, h, 4.);
            assert!(plan.reduced, "{w} × {h}");
            assert!(plan.width <= MAX_SIDE && plan.height <= MAX_SIDE);
            assert!(u64::from(plan.width) * u64::from(plan.height) <= MAX_PIXELS);
            assert!(plan.width >= 1 && plan.height >= 1);
        }
        let note = plan(20_000., 20_000., 4.).note(4.).unwrap();
        assert!(note.contains("saved at 0.45×, 8944 by 8944 pixels"), "{note}");
    }
}
