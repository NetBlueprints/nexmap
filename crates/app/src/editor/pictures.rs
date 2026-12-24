//! Pictures embedded in a design, decoded when first shown and then kept.

use std::{collections::HashMap, sync::Arc};

use gpui_kit::{App, Image, ImageFormat, RenderImage, Window};
use nexmap_model::Id;

#[derive(Default)]
pub struct Pictures(HashMap<Id, (usize, Option<Arc<Image>>)>);

impl Pictures {
    /// The picture for an object, or `None` while it is decoded or if it cannot be.
    pub fn get(
        &mut self,
        id: &Id,
        href: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Arc<RenderImage>> {
        let known = self.0.get(id).filter(|(length, _)| *length == href.len());
        let image = match known {
            Some((_, image)) => image.clone(),
            None => {
                let image = decode(href).map(Arc::new);
                self.0.insert(id.clone(), (href.len(), image.clone()));
                image
            }
        };
        image?.use_render_image(window, cx)
    }
}

/// Reads `data:image/png;base64,…`.
fn decode(href: &str) -> Option<Image> {
    let (kind, data) = href.strip_prefix("data:")?.split_once(";base64,")?;
    let format = match kind {
        "image/png" => ImageFormat::Png,
        "image/jpeg" | "image/jpg" => ImageFormat::Jpeg,
        "image/webp" => ImageFormat::Webp,
        "image/gif" => ImageFormat::Gif,
        "image/svg+xml" => ImageFormat::Svg,
        "image/bmp" => ImageFormat::Bmp,
        _ => return None,
    };
    Some(Image::from_bytes(format, base64(data)?))
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut held, mut bits) = (0u32, 0);
    for c in text.bytes().filter(|c| !c.is_ascii_whitespace()) {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            _ => return None,
        };
        held = (held << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
            held &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// Writes bytes so that they can be embedded in a design.
pub fn to_base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let byte = |i: usize| u32::from(chunk.get(i).copied().unwrap_or(0));
        let held = (byte(0) << 16) | (byte(1) << 8) | byte(2);
        for i in 0..4 {
            let letter = LETTERS[(held >> (18 - 6 * i)) as usize & 63];
            out.push(if i <= chunk.len() { char::from(letter) } else { '=' });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_survive_being_embedded() {
        for bytes in [&b""[..], b"a", b"ab", b"abc", &[0, 255, 128, 7, 9]] {
            assert_eq!(base64(&to_base64(bytes)).as_deref(), Some(bytes));
        }
        assert_eq!(to_base64(b"ab"), "YWI=");
        assert_eq!(base64("not base64!"), None);
        assert!(decode("https://example.invalid/a.png").is_none());
    }
}
