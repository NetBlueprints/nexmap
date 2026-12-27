//! Pictures embedded in a design, made into pixels when first shown and then kept.

use std::{
    cell::RefCell,
    collections::HashMap,
    rc::{Rc, Weak},
    sync::Arc,
    time::{Duration, SystemTime},
};

use gpui_kit::{App, AppContext as _, AsyncWindowContext, RenderImage, Window};
use image::{Frame, RgbaImage};
use nexmap_model::{Document, Id, ObjectContent};
use nexmap_picture::{PictureError, Pixels, Room, Use, to_draw};

/// How often a picture whose reading was cut off is tried again while a design is open. One made
/// to never end would otherwise keep the computer busy each time someone comes back.
const TRIES: u8 = 3;
/// How often to look whether the computer has slept.
const GLANCE: Duration = Duration::from_secs(10);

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
    /// How often each has been tried again.
    tries: HashMap<Id, u8>,
    /// Someone looks whether the computer sleeps.
    watched: bool,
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
            let watch = all.may_try_again() && !std::mem::replace(&mut all.watched, true);
            drop(all);
            if watch {
                let pictures = Rc::downgrade(&pictures);
                cx.spawn(async move |cx| after_sleep(pictures, cx).await).detach();
            }
            let _ = cx.update(|window, _| window.refresh());
        })
        .detach();
    Shown::Coming
}

/// Tries pictures again that were cut off, once the computer has slept. A window need not get
/// the keyboard back then.
async fn after_sleep(pictures: Weak<RefCell<Pictures>>, cx: &mut AsyncWindowContext) {
    loop {
        let before = SystemTime::now();
        cx.background_executor().timer(GLANCE).await;
        let Some(pictures) = pictures.upgrade() else { return };
        let mut all = pictures.borrow_mut();
        if !all.may_try_again() {
            all.watched = false;
            return;
        }
        let again = has_slept(before, SystemTime::now()) && all.try_again();
        drop(all);
        if again {
            let _ = cx.update(|window, _| window.refresh());
        }
    }
}

/// The clock on the wall goes on while the computer sleeps, and the timer does not have to.
fn has_slept(before: SystemTime, now: SystemTime) -> bool {
    now.duration_since(before).is_ok_and(|passed| passed > GLANCE * 3)
}

impl Pictures {
    fn cut_off(&self) -> impl Iterator<Item = &Id> {
        let cut_off = |known: &Known| matches!(known.shown, Shown::Refused(PictureError::Unfinished));
        let left = |id: &Id| self.tries.get(id).is_none_or(|tries| *tries < TRIES);
        self.known.iter().filter(move |(id, known)| cut_off(known) && left(id)).map(|(id, _)| id)
    }

    fn may_try_again(&self) -> bool {
        self.cut_off().next().is_some()
    }

    /// Forgets which pictures were refused only because reading them was cut off, so that they
    /// are read again when next shown. Returns whether there were any.
    pub fn try_again(&mut self) -> bool {
        let cut_off: Vec<Id> = self.cut_off().cloned().collect();
        for id in &cut_off {
            self.known.remove(id);
            *self.tries.entry(id.clone()).or_default() += 1;
        }
        !cut_off.is_empty()
    }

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

#[cfg(test)]
mod tests {
    use super::{GLANCE, Id, Known, PictureError, Pictures, Shown, SystemTime, TRIES, has_slept};

    #[test]
    fn only_what_was_cut_off_is_tried_again_and_not_for_ever() {
        let mut all = Pictures::default();
        let refuse = |all: &mut Pictures, id: &str, why| {
            all.known.insert(Id::from(id), Known { length: 1, shown: Shown::Refused(why), pixels: 0 });
        };
        refuse(&mut all, "bad", PictureError::Damaged);
        refuse(&mut all, "slow", PictureError::TooSlow);
        assert!(!all.try_again());
        for _ in 0..TRIES {
            refuse(&mut all, "cut off", PictureError::Unfinished);
            assert!(all.may_try_again() && all.try_again());
            assert_eq!(all.refused(), 2, "the others stay refused");
        }
        refuse(&mut all, "cut off", PictureError::Unfinished);
        assert!(!all.may_try_again() && !all.try_again());
        assert_eq!(all.refused(), 3);
    }

    #[test]
    fn a_sleep_is_told_from_a_slow_moment() {
        let before = SystemTime::now();
        assert!(!has_slept(before, before + GLANCE * 2));
        assert!(has_slept(before, before + GLANCE * 4));
        assert!(!has_slept(before + GLANCE * 4, before), "the clock was put back");
    }
}
