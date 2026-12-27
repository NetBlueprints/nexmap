//! Pictures read back out of a design. It may come from anyone, so they are trusted no more
//! than a file is.

use std::{
    io::Cursor,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, OnceLock},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::RgbaImage;

use crate::{
    LONGEST, MOST_KEPT, Rgb, anew,
    check::{self, Kind},
    id_of, raster,
    tone::Edge,
};

/// The kind and size of bytes that this crate could have made.
pub(crate) fn checked(bytes: &[u8]) -> Result<(Kind, (u32, u32)), ()> {
    let kind = check::kind(bytes).filter(|kind| *kind != Kind::Jpeg).ok_or(())?;
    let size = check::size(bytes, kind).ok_or(())?;
    let sane = bytes.len() <= MOST_KEPT && size.0.max(size.1) <= LONGEST && size.0.min(size.1) > 0;
    if sane { Ok((kind, size)) } else { Err(()) }
}

/// A PNG in a `data:` address made to measure: exactly this many pixels, for a drawing that
/// is turned into pixels itself. `None` where it has no more than that already, or cannot be
/// read.
pub fn to_measure(href: &str, width: u32, height: u32) -> Option<String> {
    let bytes = STANDARD.decode(href.strip_prefix("data:image/png;base64,")?).ok()?;
    let (w, h) = check::size(&bytes, Kind::Png)?;
    if width.min(height) == 0 || w.max(h) > LONGEST || (width >= w && height >= h) {
        return None;
    }
    let made = catch_unwind(AssertUnwindSafe(|| {
        let picture = raster::decode(&bytes, Kind::Png).ok()?;
        address(&anew::squeeze(&picture, width.min(w), height.min(h)))
    }));
    made.ok().flatten()
}

fn address(picture: &RgbaImage) -> Option<String> {
    let mut out = Vec::new();
    picture.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png).ok()?;
    Some(format!("data:image/png;base64,{}", STANDARD.encode(out)))
}

/// A picture out of a design, opened to be drawn. Cheap to clone.
#[derive(Clone, Debug)]
pub struct OpenPicture {
    pixels: Arc<RgbaImage>,
    /// Worked out when it is first asked for.
    edge: Arc<OnceLock<Edge>>,
}

impl OpenPicture {
    /// Opens a picture by its id and its `data:image/` address. `None` unless it is what
    /// [`crate::take_in`] makes: a PNG or WebP of a sane size, whose hash is its id. It
    /// decodes, so call it on another thread.
    pub fn read(id: &str, href: &str) -> Option<Self> {
        let (kind, data) = href.strip_prefix("data:")?.split_once(";base64,")?;
        if !matches!(kind, "image/png" | "image/webp") || data.len() > MOST_KEPT / 3 * 4 + 4 {
            return None;
        }
        let bytes = STANDARD.decode(data).ok()?;
        let (_, size) = checked(&bytes).ok()?;
        if id_of(&bytes) != id {
            return None;
        }
        // Anyone can work out a hash, so it is unpacked where it can do no harm.
        let most = u64::from(LONGEST) * u64::from(LONGEST);
        let pixels = nexmap_picture::to_draw(&bytes, nexmap_picture::Use::Screen, most).ok()?;
        let pixels = RgbaImage::from_raw(pixels.width, pixels.height, pixels.rgba)?;
        if pixels.dimensions() != size {
            return None;
        }
        Some(Self { edge: Arc::default(), pixels: Arc::new(pixels) })
    }

    pub fn width(&self) -> u32 {
        self.pixels.width()
    }

    pub fn height(&self) -> u32 {
        self.pixels.height()
    }

    /// Its pixels, no larger than this box.
    pub fn small(&self, width: u32, height: u32) -> RgbaImage {
        anew::fit(&self.pixels, width.max(1), height.max(1))
    }

    /// The same for the graphics card, which takes blue before red.
    pub fn frame(&self, width: u32, height: u32) -> image::Frame {
        let mut small = self.small(width, height);
        small.pixels_mut().for_each(|p| p.0.swap(0, 2));
        image::Frame::new(small)
    }

    /// The same as a `data:image/png` address, for a document. Every program can show one.
    pub fn png_href(&self, width: u32, height: u32) -> Option<String> {
        address(&self.small(width, height))
    }

    /// The colour of the plate it needs behind it on this background. `None` when it is
    /// seen well enough without.
    pub fn plate(&self, ground: Rgb) -> Option<Rgb> {
        self.edge.get_or_init(|| Edge::of(&self.pixels)).plate(ground)
    }
}
