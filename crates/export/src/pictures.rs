//! Pictures that a design holds, on their way into something that is made from it. They may be
//! from anywhere, so each is looked at before it is drawn, and drawn as plain pixels.

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
    sync::{LazyLock, Mutex},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use nexmap_model::Rect;
use nexmap_picture::{PictureError, Pixels, Room, Use, embedded, look, to_draw, to_fit};

use crate::{
    draw::{Affine, Item},
    progress,
};

/// How many pictures it remembers having looked at.
const REMEMBERED: usize = 256;

#[derive(Clone, Copy, PartialEq)]
enum Verdict {
    Fine,
    /// Only its first frame is used, as on the canvas.
    Moves,
    No,
}

/// What a picture is drawn from. `None` when it cannot be drawn at all.
pub(crate) fn checked(href: &str) -> Option<Rc<str>> {
    // An export and its preview ask about the same ones many times.
    static KNOWN: LazyLock<Mutex<HashMap<(usize, u64), Verdict>>> = LazyLock::new(Mutex::default);
    let mut hash = DefaultHasher::new();
    href.hash(&mut hash);
    let key = (href.len(), hash.finish());
    let known = KNOWN.lock().ok().and_then(|known| known.get(&key).copied());
    let verdict = known.unwrap_or_else(|| {
        progress::check();
        let verdict = match embedded(href).ok_or(PictureError::Damaged).and_then(|bytes| look(&bytes)) {
            Ok(false) => Verdict::Fine,
            Ok(true) => Verdict::Moves,
            // Another time there may be more time for it.
            Err(PictureError::TooSlow | PictureError::Unfinished) => return Verdict::No,
            Err(_) => Verdict::No,
        };
        if let Ok(mut known) = KNOWN.lock() {
            if known.len() >= REMEMBERED {
                known.clear();
            }
            known.insert(key, verdict);
        }
        verdict
    });
    match verdict {
        Verdict::Fine => Some(href.into()),
        Verdict::Moves => {
            let still = to_draw(&embedded(href)?, Use::Screen, Room::default().share()).ok()?;
            address(&still)
        }
        Verdict::No => None,
    }
}

fn address(pixels: &Pixels) -> Option<Rc<str>> {
    Some(format!("data:image/png;base64,{}", STANDARD.encode(pixels.to_png()?)).into())
}

/// Makes a picture into so many pixels, or about as many if it is a photograph.
pub(crate) fn sized(href: &str, width: f64, height: f64, room: &mut Room) -> Option<Pixels> {
    progress::check();
    let drawn = to_fit(&embedded(href)?, [0., 0., width, height], room.share());
    let Some(drawn) = drawn else { return pixels(href, width / 2., height / 2., room) };
    room.take(drawn.count());
    Some(drawn)
}

/// Makes a picture into pixels for the size it is drawn at.
fn pixels(href: &str, width: f64, height: f64, room: &mut Room) -> Option<Pixels> {
    progress::check();
    let side = |n: f64| if n.is_finite() { n.abs().clamp(16., 8192.) } else { 16. };
    let wanted = Use::Print { width: side(width), height: side(height) };
    let pixels = to_draw(&embedded(href)?, wanted, room.share()).ok()?;
    room.take(pixels.count());
    Some(pixels)
}

/// Makes every picture into plain pixels, for a drawing of which `view` becomes a picture at so
/// many pixels to a unit.
pub(crate) fn plain(items: &mut Vec<Item>, view: Rect, scale: [f64; 2]) {
    let grid = Some([scale[0], scale[1], -view.x * scale[0], -view.y * scale[1]]);
    let mut work = Work { room: Room::default(), made: HashMap::new() };
    work.within(items, grid, scale[0].max(scale[1]));
}

/// By the picture it was made from, and the size.
type Made = HashMap<(Rc<str>, [u64; 2]), Option<Rc<str>>>;

struct Work {
    room: Room,
    made: Made,
}

impl Work {
    /// `grid` leads from here to the pixels: how large a unit is and where nothing is. `None`
    /// when things are turned.
    fn within(&mut self, items: &mut Vec<Item>, grid: Option<[f64; 4]>, scale: f64) {
        items.retain_mut(|item| match item {
            Item::Image { at, href, .. } => {
                let drawn = grid.is_some_and(|grid| self.in_place(at, href, grid));
                drawn || self.resized(*at, href, scale)
            }
            Item::Group(group) => {
                let Affine([a, b, c, d, x, y]) = group.transform;
                let straight = b == 0. && c == 0. && a > 0. && d > 0.;
                let grid = grid
                    .filter(|_| straight)
                    .map(|[w, h, left, top]| [w * a, h * d, left + x * w, top + y * h]);
                self.within(&mut group.items, grid, scale * a.hypot(b).max(c.hypot(d)));
                true
            }
            _ => true,
        });
    }

    /// Draws an SVG pixel for pixel where it will be, which keeps thin lines as sharp as the
    /// rest. False if it has to be done the other way.
    fn in_place(&mut self, at: &mut Affine, href: &mut Rc<str>, [w, h, left, top]: [f64; 4]) -> bool {
        let Affine([a, b, c, d, x, y]) = *at;
        if b != 0. || c != 0. || !(a > 0. && d > 0.) {
            return false;
        }
        progress::check();
        let (x, y) = (x * w + left, y * h + top);
        let place = [x - x.floor(), y - y.floor(), a * w, d * h];
        let Some(made) = embedded(href).and_then(|bytes| to_fit(&bytes, place, self.room.share())) else {
            return false;
        };
        let Some(own) = address(&made) else { return false };
        self.room.take(made.count());
        *href = own;
        let (wide, high) = (f64::from(made.width), f64::from(made.height));
        *at = Affine([wide / w, 0., 0., high / h, (x.floor() - left) / w, (y.floor() - top) / h]);
        true
    }

    fn resized(&mut self, Affine([a, b, c, d, ..]): Affine, href: &mut Rc<str>, scale: f64) -> bool {
        let (width, height) = (a.hypot(b) * scale, c.hypot(d) * scale);
        let key = (href.clone(), [width.to_bits(), height.to_bits()]);
        let room = &mut self.room;
        let own = self
            .made
            .entry(key)
            .or_insert_with(|| pixels(href, width, height, room).and_then(|p| address(&p)));
        own.as_ref().map(|own| *href = own.clone()).is_some()
    }
}
