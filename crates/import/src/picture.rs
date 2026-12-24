//! Pictures to draw over, such as a floor plan. What goes into the design is always
//! made afresh from what was read: no script, link, or note of where a photograph was
//! taken comes along.

use std::{
    io::Cursor,
    sync::{Arc, LazyLock},
    thread,
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, codecs::jpeg::JpegEncoder, imageops};
use resvg::{tiny_skia, usvg};

use crate::{ImportError, limits};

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
    let start = crate::text::decode(bytes.get(..bytes.len().min(64 * 1024)).unwrap_or_default());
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
pub fn read_picture(bytes: &[u8]) -> Result<Picture, ImportError> {
    crate::check_size(bytes.len())?;
    match raster(bytes) {
        Some(format) => read_pixels(bytes, format),
        None if is_svg(bytes) => read_svg(bytes),
        None => Err(ImportError::NotAPicture),
    }
}

fn read_pixels(bytes: &[u8], format: ImageFormat) -> Result<Picture, ImportError> {
    let damaged = |_| ImportError::BadPicture;
    let mut decoder = ImageReader::with_format(Cursor::new(bytes), format).into_decoder().map_err(damaged)?;
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 {
        return Err(ImportError::BadPicture);
    }
    if u64::from(width) * u64::from(height) > limits::MAX_PICTURE_PIXELS {
        return Err(ImportError::PictureTooLarge { width, height });
    }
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
    Ok(Picture {
        href: embed(kind, &bytes),
        width: picture.width().into(),
        height: picture.height().into(),
        notes,
    })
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
fn read_svg(bytes: &[u8]) -> Result<Picture, ImportError> {
    let bytes = bytes.to_vec();
    thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || redraw(&bytes))
        .map_err(|_| ImportError::BadPicture)?
        .join()
        .map_err(|_| ImportError::BadPicture)?
}

fn redraw(bytes: &[u8]) -> Result<Picture, ImportError> {
    let text = crate::text::decode(bytes);
    if depth(&text) > limits::MAX_XML_DEPTH * 8 {
        return Err(ImportError::TooDeep { limit: limits::MAX_XML_DEPTH * 8 });
    }
    let mut options = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
            // Anything outside the file is left out.
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    if text.contains("<text") {
        options.fontdb = FONTS.clone();
    }
    let tree = usvg::Tree::from_str(&text, &options).map_err(|_| ImportError::BadPicture)?;
    let size = tree.size();
    let (width, height) = (f64::from(size.width()), f64::from(size.height()));
    if !(width.is_finite() && height.is_finite() && width > 0. && height > 0.) {
        return Err(ImportError::BadPicture);
    }
    let clean = tree.to_string(&usvg::WriteOptions::default());
    if clean.len() <= LARGE {
        return Ok(Picture {
            href: embed("image/svg+xml", clean.as_bytes()),
            width,
            height,
            notes: Vec::new(),
        });
    }
    // Too much detail to draw again each time, so it becomes a picture of itself.
    let scale = f64::from(LONGEST) / width.max(height);
    let side = |n: f64| (n * scale).round().clamp(1., f64::from(LONGEST)) as u32;
    let (w, h) = (side(width), side(height));
    let mut pixels = tiny_skia::Pixmap::new(w, h).ok_or(ImportError::BadPicture)?;
    let fit = tiny_skia::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height());
    resvg::render(&tree, fit, &mut pixels.as_mut());
    let png = pixels.encode_png().map_err(|_| ImportError::BadPicture)?;
    Ok(Picture {
        href: embed("image/png", &png),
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
            let read = read_picture(&bytes).unwrap();
            assert_eq!((read.width, read.height), (300., 100.), "{format:?}");
            assert_eq!(read.on_canvas(), (300., 100.));
            assert!(nexmap_model::is_embedded_image(&read.href));
        }
        let jpg = encoded(&DynamicImage::ImageRgb8(picture.to_rgb8()), ImageFormat::Jpeg);
        assert!(read_picture(&jpg).unwrap().href.starts_with("data:image/jpeg"));
        assert!(!is_picture(b"name,type\ncore,switch\n") && !is_picture(b"<mxfile/>") && !is_picture(b""));
    }

    #[test]
    fn a_large_picture_is_reduced_and_says_so() {
        let read = read_picture(&png(9000, 3000)).unwrap();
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
        assert!(read_picture(&bytes).is_err());
        let error = ImportError::PictureTooLarge { width: 65_536, height: 65_536 };
        assert!(error.to_string().contains("65536 by 65536"));
    }

    #[test]
    fn damaged_pictures_are_refused() {
        let bytes = png(100, 100);
        for end in [9, 20, 40, bytes.len() / 2] {
            assert!(read_picture(&bytes[..end]).is_err(), "{end}");
        }
        assert!(read_picture(b"<svg").is_err());
        assert_eq!(read_picture(b"hello"), Err(ImportError::NotAPicture));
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
        let read = read_picture(hostile.as_bytes()).unwrap();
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
        assert!(matches!(read_picture(deep.as_bytes()), Err(ImportError::TooDeep { .. })));
        let fine = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" height=\"9\">{}<rect width=\"4\" height=\"4\"/>{}</svg>",
            "<g opacity=\".9\">".repeat(400),
            "</g>".repeat(400)
        );
        let _ = read_picture(fine.as_bytes());
        let laughs = r#"<!DOCTYPE svg [<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;"><!ENTITY c "&b;&b;&b;&b;&b;&b;&b;&b;"><!ENTITY d "&c;&c;&c;&c;&c;&c;&c;&c;"><!ENTITY e "&d;&d;&d;&d;&d;&d;&d;&d;"><!ENTITY f "&e;&e;&e;&e;&e;&e;&e;&e;"><!ENTITY g "&f;&f;&f;&f;&f;&f;&f;&f;">]><svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><title>&g;&g;&g;&g;</title></svg>"#;
        let _ = read_picture(laughs.as_bytes());
    }
}
