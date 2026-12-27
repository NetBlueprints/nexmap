//! Pictures that people bring, on the screen. `nexmap-images` takes them in and opens them,
//! and nothing else in the app does. This keeps small copies of them, each made once, on
//! another thread, for the size it is shown at. A frame never waits for one.
//!
//! The copies share a limit. The one that was not shown for the longest goes first, and is
//! given back on the graphics card too.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

use gpui_kit::{prelude::FluentBuilder as _, *};
use nexmap_images::{Cancel, OpenPicture, Rgb, Source, take_in};
use nexmap_model::{Id, Picture};

use crate::transfer::guard;

/// The most that all small copies may take, in bytes.
const LIMIT: usize = 64 * 1024 * 1024;

/// Takes in a picture, with what there is to tell the person. Slow, so call it aside.
pub fn take(source: Source, cancel: &Cancel) -> Result<(Picture, Vec<String>), SharedString> {
    guard(|| {
        let made = take_in(source, cancel).map_err(|why| why.to_string())?;
        let picture =
            Picture { id: made.id.into(), href: made.href.into(), width: made.width, height: made.height };
        Ok((picture, made.notes))
    })
}

/// Where a picture is to be shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// The most room there is, in pixels of the interface.
    pub room: (f32, f32),
    /// The colour behind it, where it matters that the picture can be told from that.
    pub ground: Option<Rgb>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Key {
    id: Id,
    /// In pixels of the screen.
    room: (u32, u32),
    ground: Option<Rgb>,
}

/// A small copy, ready to draw. Cheap to clone.
#[derive(Clone)]
pub struct Small {
    image: Arc<RenderImage>,
    /// In pixels of the interface.
    size: (f32, f32),
    /// Behind it, where it would hardly be seen, and how far that reaches round it.
    plate: Option<(Rgb, f32)>,
    bytes: usize,
}

impl Small {
    fn of(picture: &Picture, place: Place, scale: f32) -> Option<Self> {
        let open = OpenPicture::read(picture.id.as_str(), &picture.href)?;
        let plate = place.ground.and_then(|ground| open.plate(ground));
        let plate = plate.map(|colour| (colour, (place.room.1 * 0.14).max(2.)));
        let edge = plate.map_or(0., |(_, edge)| edge);
        let (w, h) = (open.width() as f32, open.height() as f32);
        let fit = ((place.room.0 - 2. * edge) / w).min((place.room.1 - 2. * edge) / h);
        let size = ((w * fit).max(1.), (h * fit).max(1.));
        let frame = open.frame((size.0 * scale).ceil() as u32, (size.1 * scale).ceil() as u32);
        let bytes = frame.buffer().len();
        Some(Self { image: Arc::new(RenderImage::new(vec![frame])), size, plate, bytes })
    }

    pub fn has_plate(&self) -> bool {
        self.plate.is_some()
    }

    /// The size it takes, plate and all.
    pub fn size(&self) -> (f32, f32) {
        let edge = self.plate.map_or(0., |(_, edge)| 2. * edge);
        (self.size.0 + edge, self.size.1 + edge)
    }

    /// The copy itself, for what paints it by itself.
    pub fn image(&self) -> &Arc<RenderImage> {
        &self.image
    }

    /// Its width and height, without a plate.
    pub fn shape(&self) -> (f32, f32) {
        self.size
    }

    /// The colour of its plate, where it needs one.
    pub fn plate(&self) -> Option<Hsla> {
        let ([r, g, b], _) = self.plate?;
        Some(rgb(u32::from_be_bytes([0, r, g, b])).into())
    }

    pub fn draw(&self) -> Div {
        let (width, height) = self.size;
        div()
            .flex_none()
            .when_some(self.plate, |el, ([r, g, b], edge)| {
                let colour = u32::from_be_bytes([0, r, g, b]);
                el.p(px(edge)).rounded(px((edge * 0.8).max(2.))).bg(rgb(colour))
            })
            .child(img(ImageSource::Render(self.image.clone())).w(px(width)).h(px(height)))
    }
}

/// What there is of a picture now.
#[derive(Clone)]
pub enum Look {
    /// It is being made. The window is drawn again when it is there.
    Waiting,
    /// It is damaged, or not what it says. It stays in the design, and is not shown.
    Nothing,
    Ready(Small),
}

impl Look {
    pub fn ready(self) -> Option<Small> {
        match self {
            Self::Ready(small) => Some(small),
            _ => None,
        }
    }
}

type Inbox = Arc<Mutex<Vec<(Key, Option<Small>)>>>;

#[derive(Default)]
struct Shelf {
    small: HashMap<Key, (Look, u64)>,
    inbox: Inbox,
    /// Counts what is asked for, to know what was shown last.
    now: u64,
    bytes: usize,
}

impl Global for Shelf {}

impl Shelf {
    /// Puts away what has been made. Returns what had to go for it.
    fn sort(&mut self, limit: usize) -> Vec<Small> {
        let arrived = std::mem::take(&mut *self.inbox.lock().unwrap_or_else(PoisonError::into_inner));
        if arrived.is_empty() {
            return Vec::new();
        }
        for (key, small) in arrived {
            self.bytes += small.as_ref().map_or(0, |s| s.bytes);
            self.small.insert(key, (small.map_or(Look::Nothing, Look::Ready), self.now));
        }
        let mut gone = Vec::new();
        while self.bytes > limit {
            let ready = self.small.iter().filter(|(_, (look, _))| matches!(look, Look::Ready(_)));
            let Some(oldest) = ready.min_by_key(|(_, (_, used))| *used).map(|(key, _)| key.clone()) else {
                break;
            };
            if let Some((Look::Ready(small), _)) = self.small.remove(&oldest) {
                self.bytes -= small.bytes;
                gone.push(small);
            }
        }
        gone
    }
}

/// The picture for a place, or what there is of it yet.
pub fn look(picture: &Picture, place: Place, window: &mut Window, cx: &mut App) -> Look {
    let scale = window.scale_factor().max(1.);
    let room = ((place.room.0 * scale).ceil() as u32, (place.room.1 * scale).ceil() as u32);
    let key = Key { id: picture.id.clone(), room, ground: place.ground };
    let shelf = cx.default_global::<Shelf>();
    shelf.now += 1;
    let now = shelf.now;
    let gone = shelf.sort(LIMIT);
    let found = shelf.small.get_mut(&key).map(|(look, used)| {
        *used = now;
        look.clone()
    });
    let inbox = shelf.inbox.clone();
    if found.is_none() {
        shelf.small.insert(key.clone(), (Look::Waiting, now));
    }
    for small in gone {
        cx.drop_image(small.image, Some(window));
    }
    if let Some(found) = found {
        return found;
    }
    let picture = picture.clone();
    let made = cx.background_spawn(async move {
        let small = Small::of(&picture, place, scale);
        inbox.lock().unwrap_or_else(PoisonError::into_inner).push((key, small));
    });
    window
        .spawn(cx, async move |cx| {
            made.await;
            let _ = cx.update(|window, _| window.refresh());
        })
        .detach();
    Look::Waiting
}

/// The colour of a background as pictures are measured against it.
pub(crate) fn ground(colour: Hsla) -> Rgb {
    let colour = Rgba::from(colour);
    [colour.r, colour.g, colour.b].map(|c| (c.clamp(0., 1.) * 255.).round() as u8)
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Empty, TestAppContext};

    use super::{Cancel, Key, Look, Picture, Place, Shelf, Small, Source, look, take};

    const LIGHT: &[u8] = include_bytes!("../../images/tests/pictures/kestrel-light.svg");

    fn kestrel() -> Picture {
        take(Source::Bytes(LIGHT.to_vec()), &Cancel::default()).unwrap().0
    }

    #[test]
    fn a_small_copy_fits_its_room_plate_and_all() {
        let picture = kestrel();
        for (ground, plate) in [(None, false), (Some([255; 3]), false), (Some([15; 3]), true)] {
            let small = Small::of(&picture, Place { room: (80., 18.), ground }, 2.).unwrap();
            assert_eq!(small.has_plate(), plate);
            assert!(small.size().0 <= 80.1 && small.size().1 <= 18.1);
            assert!(small.bytes < 80 * 18 * 4 * 4 * 2);
        }
        let other = Picture { id: "sha256-00".into(), ..picture };
        assert!(Small::of(&other, Place { room: (80., 18.), ground: None }, 1.).is_none());
    }

    #[test]
    fn the_shelf_keeps_to_its_limit_and_lets_go_of_the_oldest() {
        let small = Small::of(&kestrel(), Place { room: (64., 16.), ground: None }, 1.).unwrap();
        let mut shelf = Shelf::default();
        let key = |n: usize| Key { id: n.to_string().into(), room: (64, 16), ground: None };
        let mut gone = 0;
        for n in 0..100 {
            shelf.now += 1;
            shelf.inbox.lock().unwrap().push((key(n), Some(small.clone())));
            gone += shelf.sort(small.bytes * 10).len();
        }
        assert_eq!((shelf.small.len(), gone, shelf.bytes), (10, 90, small.bytes * 10));
        assert!(shelf.small.contains_key(&key(99)) && !shelf.small.contains_key(&key(0)));
    }

    /// Ten thousand things that show the same picture need one copy, and a frame waits for
    /// none of them.
    #[gpui_kit::test]
    fn a_picture_shown_ten_thousand_times_is_made_once(cx: &mut TestAppContext) {
        let picture = kestrel();
        let place = Place { room: (24., 24.), ground: None };
        let window = cx.add_window(|_, _| Empty);
        let ask = |cx: &mut TestAppContext| {
            window
                .update(cx, |_, window, cx| {
                    let began = std::time::Instant::now();
                    let ready = (0..10_000)
                        .filter(|_| matches!(look(&picture, place, window, cx), Look::Ready(_)))
                        .count();
                    (ready, began.elapsed())
                })
                .unwrap()
        };
        let (ready, first) = ask(cx);
        assert_eq!(ready, 0);
        cx.run_until_parked();
        let (ready, then) = ask(cx);
        assert_eq!(ready, 10_000);
        println!("10,000 asked for in {first:?}, and in {then:?} once there");
        cx.update(|cx| assert_eq!(cx.global::<Shelf>().small.len(), 1));
    }
}
