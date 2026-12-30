//! Pictures as they lie under something: turned, and as large as they are looked at.

use image::{RgbaImage, imageops};
use resvg::{tiny_skia, usvg};

use crate::{PictureError, Pixels, ROOM, SHARPEST, cost};

/// A window onto a picture that lies turned. The picture is drawn as wide as `wide`, turned about
/// its top left corner, and moved by `x` and `y`. What then lies from zero to `width` and `height`
/// is drawn, and the rest of that is clear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lying {
    /// Degrees clockwise.
    pub turn: f64,
    /// How many pixels all of the picture is wide. What a drawing says about its own size does
    /// not matter then.
    pub wide: f64,
    pub x: f64,
    pub y: f64,
    pub width: u32,
    pub height: u32,
}

impl Lying {
    pub(crate) fn is_sound(&self) -> bool {
        let side = |n: u32| (1. ..=SHARPEST).contains(&f64::from(n));
        let finite = [self.turn, self.wide, self.x, self.y].iter().all(|n| n.is_finite());
        finite && self.wide > 0. && side(self.width) && side(self.height)
    }

    /// The sine and cosine of the turn, exact where it is a quarter.
    fn way(&self) -> (f64, f64) {
        match self.turn.rem_euclid(360.) {
            0. => (0., 1.),
            90. => (1., 0.),
            180. => (0., -1.),
            270. => (-1., 0.),
            turn => turn.to_radians().sin_cos(),
        }
    }
}

pub(crate) fn shapes(tree: &usvg::Tree, lying: &Lying) -> Result<Pixels, PictureError> {
    let (width, height) = (f64::from(lying.width), f64::from(lying.height));
    let smaller = (ROOM / cost::layers(tree) / width / height).sqrt().min(1.);
    let [w, h] = [width, height].map(|n| (n * smaller).round().max(1.));
    let (sin, cos) = lying.way();
    let scale = lying.wide / f64::from(tree.size().width());
    // Rounding to whole pixels may be another factor for each side.
    let (fx, fy) = (w / width, h / height);
    let at = tiny_skia::Transform::from_row(
        (cos * scale * fx) as f32,
        (sin * scale * fy) as f32,
        (-sin * scale * fx) as f32,
        (cos * scale * fy) as f32,
        (lying.x * fx) as f32,
        (lying.y * fy) as f32,
    );
    let (w, h) = (w as u32, h as u32);
    let mut pixels = tiny_skia::Pixmap::new(w, h).ok_or(PictureError::Damaged)?;
    resvg::render(tree, at, &mut pixels.as_mut());
    Ok(Pixels { width: w, height: h, rgba: pixels.take_demultiplied() })
}

pub(crate) fn pixels(picture: &RgbaImage, lying: &Lying) -> Result<Pixels, PictureError> {
    let mut scale = lying.wide / f64::from(picture.width().max(1));
    let smaller;
    let mut from = picture;
    if scale < 1. {
        // All of its pixels count, not only those that are hit.
        let side = |n: u32| ((f64::from(n) * scale).round() as u32).max(1);
        let to = (side(picture.width()), side(picture.height()));
        smaller = imageops::resize(picture, to.0, to.1, imageops::FilterType::Triangle);
        (from, scale) = (&smaller, 1.);
    }
    let whole = (from.width(), from.height()) == (lying.width, lying.height);
    let (sin, cos) = lying.way();
    if whole && scale == 1. && cos == 1. && lying.x == 0. && lying.y == 0. {
        return Ok(Pixels { width: lying.width, height: lying.height, rgba: from.as_raw().clone() });
    }
    let quarter = scale == 1. && (sin == 0. || cos == 0.) && lying.x.fract() == 0. && lying.y.fract() == 0.;
    let mut out = RgbaImage::new(lying.width, lying.height);
    for (i, j, pixel) in out.enumerate_pixels_mut() {
        let (x, y) = (f64::from(i) + 0.5 - lying.x, f64::from(j) + 0.5 - lying.y);
        // Back to where that is on the picture.
        let (u, v) = ((x * cos + y * sin) / scale, (y * cos - x * sin) / scale);
        if quarter {
            if u >= 0. && v >= 0. && (u as u32) < from.width() && (v as u32) < from.height() {
                *pixel = *from.get_pixel(u as u32, v as u32);
            }
        } else {
            *pixel = between(from, u - 0.5, v - 0.5);
        }
    }
    Ok(Pixels { width: lying.width, height: lying.height, rgba: out.into_raw() })
}

/// What is between four pixels, each by how near it is. Outside there is nothing.
fn between(from: &RgbaImage, u: f64, v: f64) -> image::Rgba<u8> {
    let (left, top) = (u.floor(), v.floor());
    let (fu, fv) = ((u - left) as f32, (v - top) as f32);
    let mut sum = [0f32; 4];
    for (dx, dy, share) in [
        (0., 0., (1. - fu) * (1. - fv)),
        (1., 0., fu * (1. - fv)),
        (0., 1., (1. - fu) * fv),
        (1., 1., fu * fv),
    ] {
        let (x, y) = (left + dx, top + dy);
        if x < 0. || y < 0. || x >= f64::from(from.width()) || y >= f64::from(from.height()) {
            continue;
        }
        let [r, g, b, a] = from.get_pixel(x as u32, y as u32).0.map(f32::from);
        let solid = share * a;
        for (sum, n) in sum.iter_mut().zip([r * solid, g * solid, b * solid, solid]) {
            *sum += n;
        }
    }
    let [r, g, b, solid] = sum;
    if solid <= 0. {
        return image::Rgba([0; 4]);
    }
    image::Rgba([r / solid, g / solid, b / solid, solid].map(|n| n.round().clamp(0., 255.) as u8))
}

#[cfg(test)]
mod tests {
    use image::Rgba;

    use super::*;

    /// Three by two, each pixel another colour.
    fn small() -> RgbaImage {
        RgbaImage::from_fn(3, 2, |x, y| Rgba([x as u8 * 100, y as u8 * 200, 7, 255]))
    }

    fn lying(turn: f64, wide: f64, (x, y): (f64, f64), (width, height): (u32, u32)) -> Lying {
        Lying { turn, wide, x, y, width, height }
    }

    fn at(pixels: &Pixels, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * pixels.width + x) * 4) as usize;
        [0, 1, 2, 3].map(|n| pixels.rgba[i + n])
    }

    #[test]
    fn a_quarter_turn_moves_pixels_and_changes_none() {
        let own = small();
        let same = pixels(&own, &lying(0., 3., (0., 0.), (3, 2))).unwrap();
        assert_eq!(same.rgba, *own.as_raw());
        // Clockwise, the lower left corner comes to the upper left.
        let turned = pixels(&own, &lying(90., 3., (2., 0.), (2, 3))).unwrap();
        assert_eq!(at(&turned, 0, 0), own.get_pixel(0, 1).0);
        assert_eq!(at(&turned, 1, 2), own.get_pixel(2, 0).0);
        let over = pixels(&own, &lying(180., 3., (3., 2.), (3, 2))).unwrap();
        assert_eq!(at(&over, 0, 0), own.get_pixel(2, 1).0);
        let back = pixels(&own, &lying(270., 3., (0., 3.), (2, 3))).unwrap();
        assert_eq!(at(&back, 0, 0), own.get_pixel(2, 0).0);
    }

    #[test]
    fn beside_the_picture_it_is_clear_and_a_window_shows_a_part() {
        let part = pixels(&small(), &lying(0., 9., (-3., 0.), (9, 6))).unwrap();
        assert_eq!(at(&part, 1, 1)[..2], [100, 0], "the second pixel is on the left now");
        assert_eq!(at(&part, 8, 1)[3], 0);
        let tilted = pixels(&small(), &lying(45., 30., (20., 0.), (40, 40))).unwrap();
        assert_eq!(at(&tilted, 0, 0)[3], 0);
        assert_eq!(at(&tilted, 20, 10)[3], 255);
    }

    #[test]
    fn a_drawing_lies_as_a_picture_does() {
        let text = r##"<svg xmlns="http://www.w3.org/2000/svg" width="30" height="20"><rect width="10" height="10" fill="#ff0000"/></svg>"##;
        let tree = crate::open_svg(text.as_bytes()).unwrap();
        for (turn, by, size) in [(0., (0., 0.), (300, 200)), (90., (200., 0.), (200, 300))] {
            let drawn = shapes(&tree, &lying(turn, 300., by, size)).unwrap();
            assert_eq!((drawn.width, drawn.height), size);
            let red = if turn == 0. { (50, 50) } else { (150, 50) };
            assert_eq!(at(&drawn, red.0, red.1), [255, 0, 0, 255], "{turn}");
            assert_eq!(at(&drawn, size.0 / 2 - 1, size.1 - 20)[3], 0, "{turn}");
        }
        assert!(!lying(f64::NAN, 1., (0., 0.), (9, 9)).is_sound());
        assert!(!lying(0., 1., (0., 0.), (0, 9)).is_sound() && !lying(0., 0., (0., 0.), (9, 9)).is_sound());
    }
}
