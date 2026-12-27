//! Pictures embedded in a design, decoded when first shown and then kept.

use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
};

use gpui_kit::{App, AppContext as _, Image, ImageFormat, RenderImage, Window};
use nexmap_model::Id;

/// Empty while a picture is still being looked at.
type Slot = Arc<OnceLock<Option<Arc<Image>>>>;

#[derive(Default)]
pub struct Pictures(HashMap<Id, (usize, Slot)>);

impl Pictures {
    /// Lets go of what was decoded. It would be kept for good.
    pub fn forget(&mut self, cx: &mut App) {
        for (_, slot) in self.0.drain().map(|(_, known)| known) {
            if let Some(image) = slot.get().cloned().flatten() {
                image.remove_asset(cx);
            }
        }
    }

    /// The picture for an object, or `None` while it is decoded or if it cannot be.
    pub fn get(
        &mut self,
        id: &Id,
        href: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Arc<RenderImage>> {
        let known = self.0.get(id).filter(|(length, _)| *length == href.len());
        let slot = match known {
            Some((_, slot)) => slot.clone(),
            None => {
                let slot = Slot::default();
                self.0.insert(id.clone(), (href.len(), slot.clone()));
                look(href, slot.clone(), window, cx);
                slot
            }
        };
        slot.get()?.clone()?.use_render_image(window, cx)
    }
}

/// Fills the slot, at once for a photograph. A drawing can take a while to look through,
/// so that is done aside.
fn look(href: &str, slot: Slot, window: &mut Window, cx: &mut App) {
    // One that lies about its kind is only slower to show.
    if !href.starts_with("data:image/svg") {
        let _ = slot.set(decode(href).map(Arc::new));
        return;
    }
    let href = href.to_owned();
    let work = cx.background_spawn(async move { decode(&href).map(Arc::new) });
    window
        .spawn(cx, async move |cx| {
            let _ = slot.set(work.await);
            let _ = cx.update(|window, _| window.refresh());
        })
        .detach();
}

/// Reads `data:image/png;base64,…`. Another program may have put it there, so one that
/// would take too much memory or time to draw is left out. Slow for a drawing.
pub fn decode(href: &str) -> Option<Image> {
    let (kind, data) = href.strip_prefix("data:")?.split_once(";base64,")?;
    // The canvas shows what says it is a picture, whatever it is after that.
    let bytes = base64(data).filter(|_| kind.starts_with("image/"))?;
    let (kind, bytes) = nexmap_picture::to_draw(&bytes)?;
    image(kind, bytes.into_owned())
}

/// The same for a picture NexMap has just made, which needs no second look.
pub fn decode_own(href: &str) -> Option<Image> {
    let (kind, data) = href.strip_prefix("data:")?.split_once(";base64,")?;
    image(kind, base64(data)?)
}

fn image(kind: &str, bytes: Vec<u8>) -> Option<Image> {
    let format = match kind {
        "image/png" => ImageFormat::Png,
        "image/jpeg" => ImageFormat::Jpeg,
        "image/webp" => ImageFormat::Webp,
        "image/gif" => ImageFormat::Gif,
        "image/svg+xml" => ImageFormat::Svg,
        _ => return None,
    };
    Some(Image::from_bytes(format, bytes))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_bytes_are_read_and_links_are_not() {
        for (text, bytes) in
            [("", &b""[..]), ("YQ==", b"a"), ("YWI=", b"ab"), ("AP+ABwk=", &[0, 255, 128, 7, 9])]
        {
            assert_eq!(base64(text).as_deref(), Some(bytes));
        }
        assert_eq!(base64("not base64!"), None);
        assert!(decode("https://example.invalid/a.png").is_none());
    }
}
