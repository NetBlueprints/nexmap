//! The picture that lies under a floor.
//!
//! It is made for the screen aside, in the colours of the paper it lies on, and kept in several
//! sizes, so that thin walls neither flicker nor vanish from far away. A drawing gets a sharp
//! piece of its own for what one looks at from near. A frame only paints what is there already.

use std::{sync::Arc, time::Duration};

use gpui_kit::{component::ActiveTheme as _, *};
use image::{Frame, RgbaImage};
use nexmap_ground::plans;
use nexmap_model::{Id, Picture, PlanPicture, Point as Place, Rect};
use nexmap_picture::{Lying, PictureError, Pixels as Made, to_lie};

use super::view::Floors;

/// The longest side one is made at, in pixels. A plan of a whole sheet can be read then.
const LONGEST: f64 = 4096.;
/// Below this no smaller one is made.
const SMALLEST: u32 = 400;
/// How many are kept, so that going from floor to floor does not make them again.
const KEPT: usize = 3;
/// How long the view has to rest before a sharper piece is made.
const REST: Duration = Duration::from_millis(120);
/// How far a sharper piece reaches beyond the window, to each side.
const BEYOND: f64 = 0.35;

/// What a picture was made for. Another one is made when any of this changes.
#[derive(Clone, Debug, PartialEq)]
struct Key {
    id: Id,
    turn: f64,
    paper: [u8; 3],
    dark: bool,
}

/// A piece of the picture. Its place is as the picture lies, turned, in its own pixels, and
/// about its own corner.
#[derive(Clone)]
struct Piece {
    image: Arc<RenderImage>,
    at: Rect,
    /// Pixels to one of the picture's own.
    fine: f64,
}

enum State {
    Coming,
    /// The largest first, each of the others half as large as the one before.
    Ready(Vec<Piece>),
    Refused(PictureError),
}

struct Known {
    key: Key,
    bytes: Arc<Vec<u8>>,
    /// How wide it is in its own pixels.
    wide: f64,
    /// Whether it gets sharper from near.
    closer: bool,
    state: State,
    /// Whether the page itself is dark, with light lines on it.
    dark: bool,
    near: Option<Piece>,
}

/// What there is to say about the picture of the open floor.
#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    Coming,
    Shown,
    /// It is not in the project, or cannot be read.
    Missing(SharedString),
}

#[derive(Default)]
pub struct Below {
    /// The one used last is the last.
    known: Vec<Known>,
    /// One at a time: it takes a thread that the rest of the app needs too.
    looking: bool,
    /// Those to let go of on the graphics card.
    gone: Vec<Arc<RenderImage>>,
}

impl Below {
    fn of(&self, key: &Key) -> Option<&Known> {
        self.known.iter().find(|k| k.key == *key)
    }

    fn let_go(&mut self, known: Known) {
        if let State::Ready(pieces) = known.state {
            self.gone.extend(pieces.into_iter().map(|p| p.image));
        }
        self.gone.extend(known.near.map(|p| p.image));
    }

    pub fn clear(&mut self, cx: &mut App) {
        for known in std::mem::take(&mut self.known) {
            self.let_go(known);
        }
        self.gone.drain(..).for_each(|image| cx.drop_image(image, None));
    }
}

fn bytes_of(colour: Hsla) -> [u8; 3] {
    let c = Rgba::from(colour);
    [c.r, c.g, c.b].map(|n| (n * 255.).round() as u8)
}

/// Where a picture lies about its own corner once it is turned, in its own pixels.
fn turned(turn: f64, width: f64, height: f64) -> Rect {
    let lies = PlanPicture { turn: Some(turn), ..PlanPicture::new(Id::default()) };
    let corners = [(0., 0.), (width, 0.), (width, height), (0., height)];
    let dots = corners.map(|(x, y)| lies.onto_plan(Place { x, y }));
    let dots = dots.into_iter().map(|p| Rect { x: p.x, y: p.y, width: 0., height: 0. });
    dots.reduce(|a, b| a.union(&b)).unwrap_or(Rect { x: 0., y: 0., width: 1., height: 1. })
}

/// What to ask for to get a piece of a picture that is so wide, so many pixels to one.
fn window_onto(turn: f64, own: f64, at: Rect, fine: f64) -> Lying {
    let side = |n: f64| (n * fine).ceil().clamp(1., 8192.) as u32;
    Lying {
        turn,
        wide: own * fine,
        x: -at.x * fine,
        y: -at.y * fine,
        width: side(at.width),
        height: side(at.height),
    }
}

impl Floors {
    fn key(&self, lies: &PlanPicture, cx: &App) -> Key {
        let paper = bytes_of(cx.theme().popover);
        let turn = lies.turn.unwrap_or(0.);
        Key { id: lies.picture_id.clone(), turn, paper, dark: cx.theme().is_dark() }
    }

    /// How the picture of the open floor is, if it has one.
    pub fn below(&self, cx: &App) -> Option<Look> {
        let lies = self.open_plan()?.picture.as_ref()?;
        let known = self.below.borrow();
        Some(match known.of(&self.key(lies, cx)).map(|k| &k.state) {
            Some(State::Ready(_)) => Look::Shown,
            Some(State::Refused(why)) => Look::Missing(why.to_string().into()),
            _ if self.doc.picture_or_drawing(&lies.picture_id).is_none() => {
                Look::Missing("It is not in this project any more, or not one that NexMap can show.".into())
            }
            _ => Look::Coming,
        })
    }

    /// Reads one again that could not be read.
    pub(super) fn try_again(&mut self, cx: &mut Context<Self>) {
        self.below.borrow_mut().known.retain(|k| !matches!(k.state, State::Refused(_)));
        cx.notify();
    }

    /// Has the picture made, if it is not, and a sharper piece of it where that is needed.
    pub(super) fn look_below(&mut self, window: &Window, cx: &mut Context<Self>) {
        let gone = std::mem::take(&mut self.below.borrow_mut().gone);
        gone.into_iter().for_each(|image| cx.drop_image(image, None));
        let Some(lies) = self.open_plan().and_then(|p| p.picture.clone()) else { return };
        let key = self.key(&lies, cx);
        if self.below.borrow().looking {
            return;
        }
        let at = self.below.borrow().known.iter().position(|k| k.key == key);
        let Some(at) = at else {
            if let Some(picture) = self.doc.picture_or_drawing(&lies.picture_id) {
                self.make_below(key, picture, cx);
            }
            return;
        };
        let mut below = self.below.borrow_mut();
        let known = below.known.remove(at);
        let wants = self.wants(&lies, &known, window.scale_factor()).is_some();
        below.known.push(known);
        if wants {
            below.looking = true;
            drop(below);
            self.sharpen(key, window.scale_factor(), cx);
        }
    }

    fn make_below(&mut self, key: Key, picture: Picture, cx: &mut Context<Self>) {
        {
            let mut below = self.below.borrow_mut();
            below.looking = true;
            while below.known.len() >= KEPT {
                let oldest = below.known.remove(0);
                below.let_go(oldest);
            }
            below.known.push(Known {
                key: key.clone(),
                bytes: Arc::default(),
                wide: picture.width.into(),
                closer: picture.is_drawing(),
                state: State::Coming,
                dark: false,
                near: None,
            });
        }
        let own = key.clone();
        let work = cx.background_spawn(async move { whole(&own, &picture) });
        cx.spawn(async move |this, cx| {
            let made = work.await;
            let _ = this.update(cx, |this, cx| {
                let mut below = this.below.borrow_mut();
                below.looking = false;
                if let Some(known) = below.known.iter_mut().find(|k| k.key == key) {
                    match made {
                        Ok((bytes, pieces, dark)) => {
                            (known.bytes, known.dark) = (bytes, dark);
                            known.state = State::Ready(pieces);
                        }
                        Err(why) => known.state = State::Refused(why),
                    }
                }
                drop(below);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// The piece that would be sharper than what there is, for what is seen now.
    fn wants(&self, lies: &PlanPicture, known: &Known, screen: f32) -> Option<(Rect, f64)> {
        let State::Ready(pieces) = &known.state else { return None };
        let whole = pieces.first().filter(|_| known.closer)?;
        let need = self.eye.scale * lies.scale * f64::from(screen);
        if need <= whole.fine * 1.2 {
            return None;
        }
        let plan = self.open_plan()?;
        let (a, b) = (self.eye.back((0., 0.)), self.eye.back(self.size));
        let on = |x: f64, y: f64| ((x - lies.x) / lies.scale, (y - lies.y) / lies.scale);
        let (left, top) = on(a.x.max(0.), a.y.max(0.));
        let (right, bottom) = on(b.x.min(plan.width), b.y.min(plan.height));
        let within = |x: (f64, f64), y: (f64, f64)| {
            let at = whole.at;
            let (l, r) = (x.0.max(at.x), x.1.min(at.x + at.width));
            let (t, b) = (y.0.max(at.y), y.1.min(at.y + at.height));
            (r > l && b > t).then_some(Rect { x: l, y: t, width: r - l, height: b - t })
        };
        let seen = within((left, right), (top, bottom))?;
        let holds = |p: &Piece| {
            let slack = 1e-6 * p.at.width.max(p.at.height);
            p.at.x <= seen.x + slack
                && p.at.y <= seen.y + slack
                && p.at.x + p.at.width >= seen.x + seen.width - slack
                && p.at.y + p.at.height >= seen.y + seen.height - slack
        };
        let (dx, dy) = (seen.width * BEYOND, seen.height * BEYOND);
        let to = within((seen.x - dx, seen.x + seen.width + dx), (seen.y - dy, seen.y + seen.height + dy))?;
        let fine = need.min(LONGEST / to.width.max(to.height));
        let has =
            known.near.as_ref().is_some_and(|p| holds(p) && p.fine >= fine * 0.8 && p.fine <= fine * 2.5);
        (!has && fine > whole.fine * 1.1).then_some((to, fine))
    }

    /// Makes that piece once the view has come to rest.
    fn sharpen(&mut self, key: Key, screen: f32, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REST).await;
            let asked = this.update(cx, |this, _| {
                let lies = this.open_plan()?.picture.clone()?;
                let below = this.below.borrow();
                let known = below.of(&key)?;
                let (at, fine) = this.wants(&lies, known, screen)?;
                Some((at, fine, known.bytes.clone(), known.wide, known.dark))
            });
            let made = match asked.ok().flatten() {
                Some((at, fine, bytes, wide, dark)) => {
                    let own = key.clone();
                    let work =
                        cx.background_spawn(async move { piece(&own, (&bytes, wide), at, fine, dark) });
                    Some(work.await)
                }
                None => None,
            };
            let _ = this.update(cx, |this, cx| {
                let mut below = this.below.borrow_mut();
                below.looking = false;
                let mut old = None;
                let known = below.known.iter_mut().find(|k| k.key == key);
                match known.zip(made) {
                    Some((known, Ok(made))) => {
                        old = known.near.replace(made);
                        cx.notify();
                    }
                    // What there is has to do then. It would go wrong again each time.
                    Some((known, Err(_))) => known.closer = false,
                    None => {}
                }
                below.gone.extend(old.map(|p| p.image));
            });
        })
        .detach();
    }

    /// Paints it on the sheet, as strongly as is wanted. What is beside the sheet is not shown.
    pub(super) fn paint_below(
        &self,
        sheet: Bounds<Pixels>,
        zero: Point<Pixels>,
        window: &mut Window,
        cx: &App,
    ) -> bool {
        let Some(lies) = self.open_plan().and_then(|p| p.picture.as_ref()) else { return false };
        let below = self.below.borrow();
        let Some(known) = below.of(&self.key(lies, cx)) else { return false };
        let State::Ready(pieces) = &known.state else { return false };
        let need = self.eye.scale * lies.scale * f64::from(window.scale_factor());
        let fits = pieces.iter().rev().find(|p| p.fine >= need * 0.98).or(pieces.first());
        // The sharp one lies over the other, which is still there beside it.
        let near = known
            .near
            .as_ref()
            .filter(|p| need > pieces.first().map_or(0., |p| p.fine) * 1.05 && p.fine > 0.);
        window.with_content_mask(Some(ContentMask { bounds: sheet }), |window| {
            for piece in fits.into_iter().chain(near) {
                let side = |n: f64| px((n * self.eye.scale) as f32);
                let corner =
                    point(side(lies.x + piece.at.x * lies.scale), side(lies.y + piece.at.y * lies.scale));
                let long = size(side(piece.at.width * lies.scale), side(piece.at.height * lies.scale));
                let area = Bounds { origin: zero + corner, size: long };
                let _ = window.paint_image(area, area, Corners::default(), piece.image.clone(), 0, false);
            }
            // The paper over it leaves as much of it as is wanted.
            let strength = self.strong.unwrap_or_else(|| plans::strength(lies));
            window.paint_quad(fill(sheet, cx.theme().popover.opacity(1. - strength as f32)));
        });
        true
    }
}

/// All of a picture, in several sizes, with its bytes for looking closer later.
#[allow(clippy::type_complexity)]
fn whole(key: &Key, picture: &Picture) -> Result<(Arc<Vec<u8>>, Vec<Piece>, bool), PictureError> {
    if !nexmap_ground::picture::is_sound(picture) {
        return Err(PictureError::Damaged);
    }
    let bytes = Arc::new(nexmap_picture::embedded(&picture.href).ok_or(PictureError::Damaged)?);
    let at = turned(key.turn, picture.width.into(), picture.height.into());
    let most = LONGEST / at.width.max(at.height);
    // Pixels do not get sharper by making them larger.
    let fine = if picture.is_drawing() { most } else { most.min(1.) };
    let mut made = to_lie(&bytes, window_onto(key.turn, picture.width.into(), at, fine))?;
    let dark = is_dark(&made);
    lay_on_paper(&mut made, key, dark);
    let mut pieces = Vec::new();
    let fine = fine * f64::from(made.width) / (at.width * fine).ceil().max(1.);
    let mut next = Some((made, fine));
    while let Some((made, fine)) = next.take() {
        if made.width.max(made.height) / 2 >= SMALLEST {
            next = Some((half(&made, key.dark), fine / 2.));
        }
        pieces.push(Piece { image: image(made)?, at, fine });
    }
    Ok((bytes, pieces, dark))
}

fn piece(
    key: &Key,
    (bytes, wide): (&[u8], f64),
    at: Rect,
    fine: f64,
    dark: bool,
) -> Result<Piece, PictureError> {
    let asked = window_onto(key.turn, wide, at, fine);
    let mut made = to_lie(bytes, asked)?;
    lay_on_paper(&mut made, key, dark);
    // Whole pixels reach a little further than what was asked for.
    let at = Rect { width: f64::from(asked.width) / fine, height: f64::from(asked.height) / fine, ..at };
    Ok(Piece { image: image(made)?, at, fine })
}

fn image(Made { width, height, mut rgba }: Made) -> Result<Arc<RenderImage>, PictureError> {
    // The screen wants blue first.
    rgba.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
    let pixels = RgbaImage::from_raw(width, height, rgba).ok_or(PictureError::Damaged)?;
    Ok(Arc::new(RenderImage::new(vec![Frame::new(pixels)])))
}

/// Whether a page is dark for the most part, as one with light lines on black is.
fn is_dark(made: &Made) -> bool {
    let step = (made.rgba.len() / 4 / 40_000).max(1);
    let (mut sum, mut count) = (0u64, 0u64);
    for [r, g, b, a] in made.rgba.as_chunks::<4>().0.iter().step_by(step) {
        if *a > 127 {
            sum += u64::from(*r.max(g).max(b)) + u64::from(*r.min(g).min(b));
            count += 2;
        }
    }
    count > 0 && sum / count < 105
}

/// Gives a page the colours of the paper it lies on. White becomes the paper, and what is dark on
/// it stays so. In the dark, light and dark change places, and every colour keeps its hue. So does
/// a page that is dark itself on light paper.
fn lay_on_paper(made: &mut Made, key: &Key, dark: bool) {
    let flip = key.dark != dark;
    let paper = key.paper.map(i32::from);
    for p in made.rgba.as_chunks_mut::<4>().0 {
        let a = i32::from(p[3]);
        let base = if dark { 0 } else { 255 };
        // What is clear shows a page of the same kind.
        let mut c = [0, 1, 2]
            .map(|i| if a == 255 { i32::from(p[i]) } else { (i32::from(p[i]) * a + base * (255 - a)) / 255 });
        if flip {
            let by = 255 - c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]);
            c = c.map(|n| (n + by).clamp(0, 255));
        }
        for i in 0..3 {
            let n = if key.dark { paper[i] + c[i] * (255 - paper[i]) / 255 } else { c[i] * paper[i] / 255 };
            p[i] = n as u8;
        }
        p[3] = 255;
    }
}

/// Half as large. Between an even mix and the strongest of each four, so that a thin wall is
/// still there from far away.
fn half(made: &Made, dark: bool) -> Made {
    let (width, height) = ((made.width / 2).max(1), (made.height / 2).max(1));
    let from = made.rgba.as_chunks::<4>().0;
    let row = made.width as usize;
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height as usize {
        for x in 0..width as usize {
            let i = y * 2 * row + x * 2;
            let four =
                [i, i + 1, i + row, i + row + 1].map(|i| from.get(i).copied().unwrap_or([0, 0, 0, 255]));
            for c in 0..3 {
                let own = four.map(|p| u16::from(p[c]));
                let mean = own.iter().sum::<u16>() / 4;
                let strong =
                    own.into_iter().reduce(|a, b| if dark { a.max(b) } else { a.min(b) }).unwrap_or(mean);
                rgba.push(((mean + strong) / 2) as u8);
            }
            rgba.push(255);
        }
    }
    Made { width, height, rgba }
}

#[cfg(test)]
mod tests {
    use super::{Key, Made, half, is_dark, lay_on_paper, turned};

    fn key(dark: bool, paper: [u8; 3]) -> Key {
        Key { id: "p".into(), turn: 0., paper, dark }
    }

    fn page(colours: &[[u8; 4]]) -> Made {
        Made { width: colours.len() as u32, height: 1, rgba: colours.concat() }
    }

    #[test]
    fn a_page_takes_the_colour_of_the_paper_by_day_and_by_night() {
        let white_with = [[255, 255, 255, 255], [0, 0, 0, 255], [200, 0, 0, 255], [9, 9, 9, 0]];
        let mut day = page(&white_with);
        assert!(!is_dark(&day));
        lay_on_paper(&mut day, &key(false, [250, 248, 245]), false);
        let of = |made: &Made, i: usize| [0, 1, 2].map(|c| made.rgba[i * 4 + c]);
        assert_eq!((of(&day, 0), of(&day, 1), of(&day, 3)), ([250, 248, 245], [0; 3], [250, 248, 245]));
        let mut night = page(&white_with);
        lay_on_paper(&mut night, &key(true, [20, 22, 25]), false);
        assert_eq!((of(&night, 0), of(&night, 1), of(&night, 3)), ([20, 22, 25], [255; 3], [20, 22, 25]));
        let red = of(&night, 2);
        assert!(red[0] > red[1] + 100 && red[1] == red[2].min(red[1]), "red stays red: {red:?}");
    }

    #[test]
    fn a_dark_page_is_told_and_is_light_on_light_paper() {
        let blue = [[0, 0, 40, 255], [0, 0, 40, 255], [0, 0, 40, 255], [255, 255, 255, 255]];
        let mut made = page(&blue);
        assert!(is_dark(&made));
        lay_on_paper(&mut made, &key(false, [255; 3]), true);
        assert!(made.rgba[0] > 200 && made.rgba[12] < 10);
        let mut night = page(&blue);
        lay_on_paper(&mut night, &key(true, [20; 3]), true);
        assert!(night.rgba[0] < 40 && night.rgba[12] == 255, "it is as it was in the dark");
    }

    #[test]
    fn a_thin_line_is_still_there_from_far_away() {
        // One black line of a pixel in each sixteen.
        let line = |x: u32| if x.is_multiple_of(16) { [0, 0, 0, 255] } else { [255; 4] };
        let rgba = (0..64).flat_map(|_| (0..64).flat_map(line)).collect();
        let mut made = Made { width: 64, height: 64, rgba };
        for _ in 0..3 {
            made = half(&made, false);
        }
        assert_eq!((made.width, made.height), (8, 8));
        let least = made.rgba.as_chunks::<4>().0.iter().map(|p| p[0]).min();
        assert!(least < Some(150), "{least:?}");
    }

    #[test]
    fn a_turned_page_reaches_as_far_as_its_corners() {
        let quarter = turned(90., 300., 200.);
        assert!((quarter.x + 200.).abs() < 1e-9 && quarter.y.abs() < 1e-9);
        assert!((quarter.width - 200.).abs() < 1e-9 && (quarter.height - 300.).abs() < 1e-9);
    }
}
