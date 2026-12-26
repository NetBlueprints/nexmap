//! Pictures embedded in a design, made into pixels when first shown and then kept.

use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};

use gpui_kit::{App, AppContext as _, RenderImage, Window};
use image::{Frame, RgbaImage};
use nexmap_model::{Document, Id, ObjectContent};
use nexmap_picture::{PictureError, Pixels, Room, Use, to_draw};

/// What there is to show for a picture.
#[derive(Clone)]
pub enum Shown {
    Picture(Arc<RenderImage>),
    /// It is being looked at, or waits for that.
    Coming,
    /// It cannot be shown. It stays in the design.
    Refused(PictureError),
}

struct Known {
    /// Tells one that was changed. Comparing the whole address would take long.
    length: usize,
    shown: Shown,
    pixels: u64,
}

#[derive(Default)]
pub struct Pictures {
    known: HashMap<Id, Known>,
    /// One at a time: it takes a thread that the rest of the app needs too, and one made to
    /// take long must not take them all.
    looking: bool,
}

/// What to show for an object now. If it has to be looked at first, the window is drawn again
/// after that.
pub fn show(
    pictures: &Rc<RefCell<Pictures>>,
    document: &Document,
    id: &Id,
    href: &str,
    window: &mut Window,
    cx: &mut App,
) -> Shown {
    let mut all = pictures.borrow_mut();
    let length = href.len();
    if let Some(known) = all.known.get(id).filter(|known| known.length == length) {
        return known.shown.clone();
    }
    if all.looking {
        return Shown::Coming;
    }
    all.forget(document, cx);
    all.looking = true;
    all.known.insert(id.clone(), Known { length, shown: Shown::Coming, pixels: 0 });
    let (id, href, share) = (id.clone(), href.to_owned(), all.room().share());
    let work = cx.background_spawn(async move { decode(&href, share) });
    let pictures = Rc::downgrade(pictures);
    window
        .spawn(cx, async move |cx| {
            let found = work.await;
            let Some(pictures) = pictures.upgrade() else { return };
            let mut all = pictures.borrow_mut();
            all.looking = false;
            if let Some(known) = all.known.get_mut(&id).filter(|known| known.length == length) {
                match found {
                    Ok((pixels, image)) => (known.pixels, known.shown) = (pixels, Shown::Picture(image)),
                    Err(why) => known.shown = Shown::Refused(why),
                }
            }
            drop(all);
            let _ = cx.update(|window, _| window.refresh());
        })
        .detach();
    Shown::Coming
}

impl Pictures {
    fn room(&self) -> Room {
        let mut room = Room::default();
        room.take(self.known.values().map(|known| known.pixels).sum());
        room
    }

    /// Lets go of pictures that are not in the design any more, or are not the same.
    fn forget(&mut self, document: &Document, cx: &mut App) {
        let mut made_room = false;
        self.known.retain(|id, known| {
            let content = document.objects.get(id.as_str()).map(|o| &o.content);
            let stays =
                matches!(content, Some(ObjectContent::Image { href, .. }) if href.len() == known.length);
            if !stays && let Shown::Picture(image) = &known.shown {
                cx.drop_image(image.clone(), None);
                made_room = true;
            }
            stays
        });
        if made_room {
            self.known.retain(|_, known| !matches!(known.shown, Shown::Refused(PictureError::NoRoom)));
        }
    }

    pub fn refused(&self) -> usize {
        self.known.values().filter(|known| matches!(known.shown, Shown::Refused(_))).count()
    }

    /// Lets go of all of them.
    pub fn clear(&mut self, cx: &mut App) {
        for known in self.known.drain().map(|(_, known)| known) {
            if let Shown::Picture(image) = known.shown {
                cx.drop_image(image, None);
            }
        }
    }
}

/// Reads `data:image/png;base64,…`. Another program may have put it there, so one that
/// would take too much memory or time to draw is left out. It may take a while.
fn decode(href: &str, most: u64) -> Result<(u64, Arc<RenderImage>), PictureError> {
    let bytes = nexmap_picture::embedded(href).ok_or(PictureError::Damaged)?;
    let pixels = to_draw(&bytes, Use::Screen, most)?;
    let count = pixels.count();
    Ok((count, Arc::new(image(pixels).ok_or(PictureError::Damaged)?)))
}

fn image(Pixels { width, height, mut rgba }: Pixels) -> Option<RenderImage> {
    // The screen wants blue first.
    rgba.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
    Some(RenderImage::new(vec![Frame::new(RgbaImage::from_raw(width, height, rgba)?)]))
}

/// A picture that was just read, for a look before it is taken. It may take a while.
pub fn preview(href: &str) -> Option<Arc<RenderImage>> {
    decode(href, nexmap_picture::MAX_PIXELS).ok().map(|(_, image)| image)
}
