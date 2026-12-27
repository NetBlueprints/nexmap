//! What a file is, and whether it may be decoded, told from its first bytes and its header.
//! Its name, and what it says it is, count for nothing.

use nexmap_picture::bitmap::{self, Bitmap, NoBitmap};

use crate::{ImageError, MAX_PIXELS, MAX_SIDE};

/// Taken from the clipboard, where there may be nothing else, and not as a file.
pub(crate) const BMP: &str = "BMP";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Png,
    Jpeg,
    WebP,
}

impl Kind {
    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::WebP => "image/webp",
        }
    }

    pub fn format(self) -> image::ImageFormat {
        match self {
            Self::Png => image::ImageFormat::Png,
            Self::Jpeg => image::ImageFormat::Jpeg,
            Self::WebP => image::ImageFormat::WebP,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Glance {
    Raster(Kind),
    /// Copied from a program or the screen, on Windows.
    Bitmap,
    Drawing,
}

/// Other files people try, by how they begin.
const OTHERS: [(usize, &[u8], &str); 15] = [
    (0, b"GIF8", "GIF"),
    (0, b"II*\0", "TIFF"),
    (0, b"MM\0*", "TIFF"),
    (0, b"\0\0\x01\0", "Windows icon"),
    (0, b"8BPS", "Photoshop"),
    (0, b"%PDF", "PDF"),
    (0, b"%!PS", "PostScript"),
    (4, b"ftypavif", "AVIF"),
    (4, b"ftypheic", "HEIC"),
    (4, b"ftypheix", "HEIC"),
    (4, b"ftypmif1", "HEIC"),
    (0, b"\xff\x0a", "JPEG XL"),
    (0, b"\0\0\0\x0cJXL ", "JPEG XL"),
    (0, b"\x1f\x8b", "compressed"),
    (0, b"PK\x03\x04", "ZIP"),
];

/// Tells the kind, and refuses a size that is not sane, without decoding anything.
pub(crate) fn glance(bytes: &[u8]) -> Result<Glance, ImageError> {
    if let Some(kind) = kind(bytes) {
        sides(size(bytes, kind).ok_or(ImageError::Damaged)?)?;
        return Ok(Glance::Raster(kind));
    }
    if bitmap::is_bitmap(bytes) {
        return match Bitmap::read(bytes) {
            Ok(bitmap) => sides((bitmap.width, bitmap.height)).map(|_| Glance::Bitmap),
            Err(NoBitmap::OtherKind) => Err(ImageError::OtherKind(BMP)),
            Err(NoBitmap::Damaged) => Err(ImageError::Damaged),
        };
    }
    let other = OTHERS.iter().find(|(at, start, _)| bytes.get(*at..).is_some_and(|b| b.starts_with(start)));
    if let Some((.., name)) = other {
        return Err(ImageError::OtherKind(name));
    }
    if crate::svg::is_svg(bytes) { Ok(Glance::Drawing) } else { Err(ImageError::NotAPicture) }
}

pub(crate) fn kind(bytes: &[u8]) -> Option<Kind> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(Kind::Png)
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some(Kind::Jpeg)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some(Kind::WebP)
    } else {
        None
    }
}

/// How many pixels there are, or why that is too many.
pub(crate) fn sides((width, height): (u32, u32)) -> Result<u64, ImageError> {
    let pixels = u64::from(width) * u64::from(height);
    match pixels {
        0 => Err(ImageError::Damaged),
        _ if pixels > MAX_PIXELS || width.max(height) > MAX_SIDE => {
            Err(ImageError::TooManyPixels { width, height })
        }
        _ => Ok(pixels),
    }
}

/// The width and height a header gives.
pub(crate) fn size(bytes: &[u8], kind: Kind) -> Option<(u32, u32)> {
    let at = |from: usize, len: usize| bytes.get(from..from.checked_add(len)?);
    let big = |from| Some(u32::from_be_bytes(at(from, 4)?.try_into().ok()?));
    let little = |from: usize, len: usize| {
        Some(at(from, len)?.iter().rev().fold(0u32, |n, byte| (n << 8) | u32::from(*byte)))
    };
    match kind {
        Kind::Png => (at(12, 4)? == b"IHDR").then(|| Some((big(16)?, big(20)?)))?,
        Kind::WebP => match at(12, 4)? {
            b"VP8X" => Some((little(24, 3)? + 1, little(27, 3)? + 1)),
            b"VP8L" => {
                let bits = little(21, 4)?;
                (at(20, 1)? == [0x2f]).then_some(((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1))
            }
            b"VP8 " => (at(23, 3)? == [0x9d, 0x01, 0x2a])
                .then(|| Some((little(26, 2)? & 0x3fff, little(28, 2)? & 0x3fff)))?,
            _ => None,
        },
        Kind::Jpeg => {
            let mut from = 2;
            loop {
                let marker = at(from, 2)?;
                if marker[0] != 0xff {
                    return None;
                }
                match marker[1] {
                    // Fill bytes, and marks without anything after them.
                    0xff => from += 1,
                    0x01 | 0xd0..=0xd7 => from += 2,
                    0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
                        let two = |from| Some(u32::from(u16::from_be_bytes(at(from, 2)?.try_into().ok()?)));
                        return Some((two(from + 7)?, two(from + 5)?));
                    }
                    // The picture itself, or its end, before any size.
                    0xd8..=0xda => return None,
                    _ => {
                        let length = u16::from_be_bytes(at(from + 2, 2)?.try_into().ok()?);
                        from += 2 + usize::from(length.max(2));
                    }
                }
            }
        }
    }
}
