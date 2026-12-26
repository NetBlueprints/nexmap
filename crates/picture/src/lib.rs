//! Pictures from anywhere, such as a floor plan to draw over. What goes into a design is
//! always made afresh from what was read: no script, link, or note of where a photograph
//! was taken comes along. What is already in a design may have been put there by another
//! program, so it is looked at again before it is drawn.

mod cost;

use std::{
    borrow::Cow,
    io::Cursor,
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, codecs::jpeg::JpegEncoder, imageops};
use resvg::{tiny_skia, usvg};

pub use cost::is_fair;

/// Pixels in a picture, which decide how much memory it takes to open.
pub const MAX_PIXELS: u64 = 100_000_000;
/// How deeply the parts of a drawing may be nested.
pub const MAX_DEPTH: usize = 512;

/// Why a picture cannot be used, in words for a person.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PictureError {
    #[error("This is not a picture NexMap can use. It takes PNG, JPG, WebP, GIF and SVG.")]
    Unknown,
    #[error("The picture is damaged, so it could not be read.")]
    Damaged,
    #[error(
        "This picture is {width} by {height} pixels, which is too large to open here. Make it smaller first."
    )]
    TooLarge { width: u32, height: u32 },
    #[error("The pictures inside this drawing are too large together to open here. Make them smaller first.")]
    TooMuch,
    #[error("The drawing is nested more than {limit} levels deep, which is too deep to read.", limit = MAX_DEPTH)]
    TooDeep,
    #[error("This drawing has more effects than can be drawn in good time. Save it as a PNG and use that.")]
    TooSlow,
}

/// The longest side a picture is kept at. A floor plan is still sharp at this size.
const LONGEST: u32 = 4096;
/// Pictures are written into the design, so one that comes out larger is made again
/// in a tighter format.
const LARGE: usize = 3 * 1024 * 1024;
const QUALITY: u8 = 88;
/// How large a picture is on the canvas: the longest side, in units of the drawing.
const ON_CANVAS: (f64, f64) = (160., 1200.);
/// A drawing may nest deeply, and reading it follows it down.
const STACK: usize = 64 * 1024 * 1024;

/// A picture ready to go into a design.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    /// A `data:image/` address holding the whole picture.
    pub href: String,
    /// In pixels, as it is kept.
    pub width: f64,
    pub height: f64,
    /// Things to tell the person, such as that it was made smaller.
    pub notes: Vec<String>,
}

impl Picture {
    /// Its size on the canvas, in its true proportions.
    pub fn on_canvas(&self) -> (f64, f64) {
        let longest = self.width.max(self.height).max(1.);
        let scale = longest.clamp(ON_CANVAS.0, ON_CANVAS.1) / longest;
        ((self.width * scale).max(1.), (self.height * scale).max(1.))
    }
}

/// Whether this is a picture rather than something to read devices from.
pub fn is_picture(bytes: &[u8]) -> bool {
    raster(bytes).is_some() || is_svg(bytes)
}

fn raster(bytes: &[u8]) -> Option<ImageFormat> {
    image::guess_format(bytes)
        .ok()
        .filter(|f| matches!(f, ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Gif))
}

/// Looks past the comments and declarations that may come before the drawing.
fn is_svg(bytes: &[u8]) -> bool {
    let start = decode(bytes.get(..bytes.len().min(64 * 1024)).unwrap_or_default());
    let mut rest = start.trim_start_matches('\u{feff}').trim_start();
    loop {
        let end = match rest {
            r if r.starts_with("<!--") => "-->",
            r if r.starts_with("<?") => "?>",
            r if r.starts_with("<!") => {
                // A document type may hold definitions of its own.
                match (r.find('['), r.find('>')) {
                    (Some(open), Some(close)) if open < close => "]>",
                    _ => ">",
                }
            }
            r => {
                let name = r.strip_prefix('<').unwrap_or_default();
                let name = name.split(|c: char| c.is_whitespace() || c == '>' || c == '/').next();
                return name.is_some_and(|n| n == "svg" || n.ends_with(":svg"));
            }
        };
        let Some(at) = rest.find(end) else { return false };
        rest = rest[at + end.len()..].trim_start();
    }
}

/// Reads a PNG, JPG, WebP, GIF or SVG picture.
pub fn read(bytes: &[u8]) -> Result<Picture, PictureError> {
    match raster(bytes) {
        Some(format) => read_pixels(bytes, format).map(Made::into_picture),
        None if is_svg(bytes) => read_svg(bytes).map(Made::into_picture),
        None => Err(PictureError::Unknown),
    }
}

/// A picture made afresh.
struct Made {
    kind: &'static str,
    bytes: Vec<u8>,
    width: f64,
    height: f64,
    notes: Vec<String>,
}

impl Made {
    fn into_picture(self) -> Picture {
        Picture {
            href: embed(self.kind, &self.bytes),
            width: self.width,
            height: self.height,
            notes: self.notes,
        }
    }
}

fn read_pixels(bytes: &[u8], format: ImageFormat) -> Result<Made, PictureError> {
    let damaged = |_| PictureError::Damaged;
    let mut decoder = ImageReader::with_format(Cursor::new(bytes), format).into_decoder().map_err(damaged)?;
    check_sides(decoder.dimensions())?;
    // Photographs often lie on their side, with a note saying which way is up.
    let turned = decoder.orientation().map_err(damaged)?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(damaged)?;
    picture.apply_orientation(turned);

    let mut notes = Vec::new();
    let (width, height) = (picture.width(), picture.height());
    if width.max(height) > LONGEST {
        picture = picture.resize(LONGEST, LONGEST, imageops::FilterType::Triangle);
        notes.push(format!(
            "It was {width} by {height} pixels. It is kept at {} by {}, so that the design stays quick to open.",
            picture.width(),
            picture.height()
        ));
    }
    if format == ImageFormat::Gif && moves(bytes) {
        notes.push("It moves. Only its first frame is used.".into());
    }
    let clear = picture.color().has_alpha() && picture.to_rgba8().pixels().any(|p| p.0[3] < 255);
    let jpg = |picture: &DynamicImage| {
        let mut out = Vec::new();
        let encoder = JpegEncoder::new_with_quality(&mut out, QUALITY);
        picture.to_rgb8().write_with_encoder(encoder).map(|()| ("image/jpeg", out)).map_err(damaged)
    };
    let (kind, bytes) = if format == ImageFormat::Jpeg {
        jpg(&picture)?
    } else {
        // Line drawings stay sharp as PNG. Deep colours are more than a screen shows.
        let mut out = Vec::new();
        let plain = if clear {
            DynamicImage::ImageRgba8(picture.to_rgba8())
        } else {
            DynamicImage::ImageRgb8(picture.to_rgb8())
        };
        plain.write_to(&mut Cursor::new(&mut out), ImageFormat::Png).map_err(damaged)?;
        if out.len() > LARGE && !clear { jpg(&picture)? } else { ("image/png", out) }
    };
    Ok(Made { kind, bytes, width: picture.width().into(), height: picture.height().into(), notes })
}

/// How many pixels a picture has, or why it has too many.
fn check_sides((width, height): (u32, u32)) -> Result<u64, PictureError> {
    let pixels = u64::from(width) * u64::from(height);
    match pixels {
        0 => Err(PictureError::Damaged),
        _ if pixels > MAX_PIXELS => Err(PictureError::TooLarge { width, height }),
        _ => Ok(pixels),
    }
}

/// The same, from the start of a file.
fn pixels_of(bytes: &[u8], format: ImageFormat) -> Result<u64, PictureError> {
    let reader = ImageReader::with_format(Cursor::new(bytes), format);
    check_sides(reader.into_dimensions().map_err(|_| PictureError::Damaged)?)
}

/// Whether a GIF has a second frame.
fn moves(bytes: &[u8]) -> bool {
    use image::AnimationDecoder as _;
    image::codecs::gif::GifDecoder::new(Cursor::new(bytes))
        .is_ok_and(|gif| gif.into_frames().take(2).filter(Result::is_ok).count() > 1)
}

fn embed(kind: &str, bytes: &[u8]) -> String {
    format!("data:{kind};base64,{}", STANDARD.encode(bytes))
}

static FONTS: LazyLock<Arc<usvg::fontdb::Database>> = LazyLock::new(|| {
    let mut fonts = usvg::fontdb::Database::new();
    fonts.load_system_fonts();
    Arc::new(fonts)
});

/// Draws an SVG out again from its shapes. Only shapes, colours and embedded pictures
/// survive that: scripts, links and anything that would be fetched have no place to go.
fn read_svg(bytes: &[u8]) -> Result<Made, PictureError> {
    let bytes = bytes.to_vec();
    thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || redraw(&bytes))
        .map_err(|_| PictureError::Damaged)?
        .join()
        .map_err(|_| PictureError::Damaged)?
}

/// Reads a drawing, with everything in it that would be unsafe or endless to draw
/// refused.
fn open_svg(bytes: &[u8]) -> Result<usvg::Tree, PictureError> {
    let text = decode(bytes);
    check_depth(&text)?;
    let refused = Arc::new(Mutex::new(None));
    let mut options =
        usvg::Options { image_href_resolver: resolver(true, refused.clone()), ..Default::default() };
    if text.contains("<text") {
        options.fontdb = FONTS.clone();
    }
    let tree = usvg::Tree::from_str(&text, &options).map_err(|_| PictureError::Damaged)?;
    if let Some(why) = refused.lock().ok().and_then(|mut why| why.take()) {
        return Err(why);
    }
    if cost::is_fair(&tree) { Ok(tree) } else { Err(PictureError::TooSlow) }
}

fn check_depth(text: &str) -> Result<(), PictureError> {
    if depth(text) > MAX_DEPTH { Err(PictureError::TooDeep) } else { Ok(()) }
}

/// Finds the pictures inside a drawing. Links lead nowhere, so nothing is fetched. Ones
/// that are too large are left out, and `refused` says why. With `afresh`, photographs
/// are made again, without what they say about themselves.
fn resolver(afresh: bool, refused: Arc<Mutex<Option<PictureError>>>) -> usvg::ImageHrefResolver<'static> {
    let seen = AtomicU64::new(0);
    let look = move |data: Arc<Vec<u8>>, options: &usvg::Options| -> Result<usvg::ImageKind, PictureError> {
        let Some(format) = raster(&data) else {
            if !is_svg(&data) {
                return Err(PictureError::Damaged);
            }
            check_depth(&decode(&data))?;
            let tree = usvg::Tree::from_data_nested(&data, options).map_err(|_| PictureError::Damaged)?;
            return if cost::is_fair(&tree) {
                Ok(usvg::ImageKind::SVG(tree))
            } else {
                Err(PictureError::TooSlow)
            };
        };
        let pixels = pixels_of(&data, format)?;
        // One picture may be shown many times over, and is read again for each.
        if afresh && seen.fetch_add(pixels, Ordering::Relaxed) + pixels > MAX_PIXELS {
            return Err(PictureError::TooMuch);
        }
        let (format, data) = if afresh {
            let made = read_pixels(&data, format)?;
            let format = if made.kind == "image/jpeg" { ImageFormat::Jpeg } else { ImageFormat::Png };
            (format, Arc::new(made.bytes))
        } else {
            (format, data)
        };
        Ok(match format {
            ImageFormat::Jpeg => usvg::ImageKind::JPEG(data),
            ImageFormat::Gif => usvg::ImageKind::GIF(data),
            ImageFormat::WebP => usvg::ImageKind::WEBP(data),
            _ => usvg::ImageKind::PNG(data),
        })
    };
    usvg::ImageHrefResolver {
        resolve_data: Box::new(move |_, data, options| {
            look(data, options)
                .inspect_err(|why| {
                    // A damaged picture leaves a gap, as it does everywhere else.
                    if *why != PictureError::Damaged
                        && let Ok(mut refused) = refused.lock()
                    {
                        *refused = Some(why.clone());
                    }
                })
                .ok()
        }),
        resolve_string: Box::new(|_, _| None),
    }
}

/// For drawing a design with `usvg`: its pictures, without any that would take too much
/// memory or time.
pub fn safe_resolver() -> usvg::ImageHrefResolver<'static> {
    resolver(false, Arc::default())
}

/// A picture of a design, ready to be drawn, with its kind. `None` when it is damaged, or
/// would take too much memory or time. Drawings are slow to look through, so call this for
/// them where waiting is fine.
pub fn to_draw(bytes: &[u8]) -> Option<(&'static str, Cow<'_, [u8]>)> {
    let Some(format) = raster(bytes) else {
        let made = is_svg(bytes).then(|| read_svg(bytes).ok()).flatten()?;
        return Some((made.kind, made.bytes.into()));
    };
    pixels_of(bytes, format).ok()?;
    Some((format.to_mime_type(), Cow::Borrowed(bytes)))
}

/// Reads bytes as text: UTF-16 with a byte order mark, UTF-8, and otherwise Latin-1.
fn decode(bytes: &[u8]) -> Cow<'_, str> {
    let utf16 = |unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes[2..].as_chunks::<2>().0.iter().map(|pair| unit(*pair)).collect();
        Cow::Owned(String::from_utf16_lossy(&units))
    };
    if bytes.starts_with(&[0xff, 0xfe]) {
        return utf16(u16::from_le_bytes);
    }
    if bytes.starts_with(&[0xfe, 0xff]) {
        return utf16(u16::from_be_bytes);
    }
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => Cow::Borrowed(text),
        Err(_) => Cow::Owned(bytes.iter().map(|&b| char::from(b)).collect()),
    }
}

fn redraw(bytes: &[u8]) -> Result<Made, PictureError> {
    let tree = open_svg(bytes)?;
    let size = tree.size();
    let (width, height) = (f64::from(size.width()), f64::from(size.height()));
    if !(width.is_finite() && height.is_finite() && width > 0. && height > 0.) {
        return Err(PictureError::Damaged);
    }
    let clean = tree.to_string(&usvg::WriteOptions::default());
    if clean.len() <= LARGE {
        return Ok(Made {
            kind: "image/svg+xml",
            bytes: clean.into_bytes(),
            width,
            height,
            notes: Vec::new(),
        });
    }
    // Too much detail to draw again each time, so it becomes a picture of itself.
    let scale = f64::from(LONGEST) / width.max(height);
    let side = |n: f64| (n * scale).round().clamp(1., f64::from(LONGEST)) as u32;
    let (w, h) = (side(width), side(height));
    let mut pixels = tiny_skia::Pixmap::new(w, h).ok_or(PictureError::Damaged)?;
    let fit = tiny_skia::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height());
    resvg::render(&tree, fit, &mut pixels.as_mut());
    let png = pixels.encode_png().map_err(|_| PictureError::Damaged)?;
    Ok(Made {
        kind: "image/png",
        bytes: png,
        width: w.into(),
        height: h.into(),
        notes: vec![format!("It is very detailed, so it is kept as a picture of {w} by {h} pixels.")],
    })
}

/// How deeply elements are nested, near enough to refuse what would run out of room.
fn depth(text: &str) -> usize {
    let (mut now, mut most) = (0usize, 0usize);
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        rest = &rest[at + 1..];
        if rest.starts_with('/') {
            now = now.saturating_sub(1);
        } else if !rest.starts_with(['!', '?']) {
            let end = rest.find('>').unwrap_or(rest.len());
            if !rest[..end].ends_with('/') {
                now += 1;
                most = most.max(now);
            }
        }
    }
    most
}

#[cfg(test)]
mod tests {
    use image::{Rgb, RgbImage, Rgba, RgbaImage};

    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        encoded(
            &DynamicImage::ImageRgb8(RgbImage::from_pixel(width, height, Rgb([9, 90, 200]))),
            ImageFormat::Png,
        )
    }

    fn encoded(picture: &DynamicImage, format: ImageFormat) -> Vec<u8> {
        let mut out = Vec::new();
        picture.write_to(&mut Cursor::new(&mut out), format).unwrap();
        out
    }

    fn inside(picture: &Picture) -> Vec<u8> {
        STANDARD.decode(picture.href.split_once(";base64,").unwrap().1).unwrap()
    }

    #[test]
    fn every_kind_is_known_by_what_is_in_it_and_keeps_its_proportions() {
        let picture = DynamicImage::ImageRgba8(RgbaImage::from_pixel(300, 100, Rgba([9, 90, 200, 255])));
        for format in [ImageFormat::Png, ImageFormat::Gif, ImageFormat::WebP] {
            let bytes = encoded(&picture, format);
            assert!(is_picture(&bytes), "{format:?}");
            let read = read(&bytes).unwrap();
            assert_eq!((read.width, read.height), (300., 100.), "{format:?}");
            assert_eq!(read.on_canvas(), (300., 100.));
            assert!(nexmap_model::is_embedded_image(&read.href));
        }
        let jpg = encoded(&DynamicImage::ImageRgb8(picture.to_rgb8()), ImageFormat::Jpeg);
        assert!(read(&jpg).unwrap().href.starts_with("data:image/jpeg"));
        assert!(!is_picture(b"name,type\ncore,switch\n") && !is_picture(b"<mxfile/>") && !is_picture(b""));
    }

    #[test]
    fn a_large_picture_is_reduced_and_says_so() {
        let read = read(&png(9000, 3000)).unwrap();
        assert_eq!((read.width, read.height), (4096., 1365.));
        assert!(read.notes[0].contains("9000 by 3000"), "{:?}", read.notes);
        let (width, height) = read.on_canvas();
        assert!(width == 1200. && (width / height - 3.).abs() < 0.01);
    }

    #[test]
    fn a_picture_that_would_fill_the_memory_is_refused_before_it_is_unpacked() {
        // Only the size in the header is large.
        let mut bytes = png(10, 10);
        bytes[16..24].copy_from_slice(&[0, 1, 0, 0, 0, 1, 0, 0]);
        assert!(read(&bytes).is_err());
        let error = PictureError::TooLarge { width: 65_536, height: 65_536 };
        assert!(error.to_string().contains("65536 by 65536"));
    }

    #[test]
    fn damaged_pictures_are_refused() {
        let bytes = png(100, 100);
        for end in [9, 20, 40, bytes.len() / 2] {
            assert!(read(&bytes[..end]).is_err(), "{end}");
        }
        assert!(read(b"<svg").is_err());
        assert_eq!(read(b"hello"), Err(PictureError::Unknown));
    }

    #[test]
    fn an_svg_keeps_its_shapes_and_nothing_that_acts() {
        let hostile = r##"<?xml version="1.0"?><!-- a plan --><svg xmlns="http://www.w3.org/2000/svg"
            xmlns:xlink="http://www.w3.org/1999/xlink" width="400" height="200" onload="alert(1)">
            <script>alert(2)</script><style>@import url(https://example.invalid/x.css); rect { fill: url(https://example.invalid/y) }</style>
            <a href="https://example.invalid/"><rect width="50" height="20" fill="#123456" onclick="alert(3)"/></a>
            <image href="https://example.invalid/z.png" width="9" height="9"/>
            <image xlink:href="file:///etc/hostname" width="9" height="9"/>
            <foreignObject width="9" height="9"><iframe src="https://example.invalid/"/></foreignObject>
            <use href="https://example.invalid/s.svg#a"/></svg>"##;
        assert!(is_picture(hostile.as_bytes()));
        let read = read(hostile.as_bytes()).unwrap();
        assert_eq!((read.width, read.height), (400., 200.));
        let text = String::from_utf8(inside(&read)).unwrap();
        assert!(text.contains("<path") || text.contains("<rect"), "{text}");
        for word in
            ["alert", "script", "example.invalid", "file:", "iframe", "onload", "foreignObject", "@import"]
        {
            assert!(!text.contains(word), "{word} in {text}");
        }
    }

    #[test]
    fn an_svg_made_to_exhaust_the_reader_is_refused_in_words() {
        let deep = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" height=\"9\">{}{}</svg>",
            "<g>".repeat(200_000),
            "</g>".repeat(200_000)
        );
        assert!(matches!(read(deep.as_bytes()), Err(PictureError::TooDeep)));
        let fine = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" height=\"9\">{}<rect width=\"4\" height=\"4\"/>{}</svg>",
            "<g opacity=\".9\">".repeat(400),
            "</g>".repeat(400)
        );
        let _ = read(fine.as_bytes());
        let laughs = r#"<!DOCTYPE svg [<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;"><!ENTITY c "&b;&b;&b;&b;&b;&b;&b;&b;"><!ENTITY d "&c;&c;&c;&c;&c;&c;&c;&c;"><!ENTITY e "&d;&d;&d;&d;&d;&d;&d;&d;"><!ENTITY f "&e;&e;&e;&e;&e;&e;&e;&e;"><!ENTITY g "&f;&f;&f;&f;&f;&f;&f;&f;">]><svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><title>&g;&g;&g;&g;</title></svg>"#;
        let _ = read(laughs.as_bytes());
    }
}
