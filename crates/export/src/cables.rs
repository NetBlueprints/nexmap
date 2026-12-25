//! Cables as each kind looks, and the key that says which is which. The form tells the
//! kinds apart, so that a print in black and white says the same as one in colour.

use nexmap_art::Rgb;
use nexmap_engine::fit::cable::Family;
use nexmap_model::{Point, Rect};
use nexmap_rack::{
    Feed,
    cable_look::{Plug, beside, form},
    joining::Mark,
};

use crate::{
    colour::{self, BLACK, BODY, WHITE, mix},
    draw::{Anchor, Item, Paint, Text},
    fonts::Font,
};

/// The width of a patch cable, in millimetres of the rack.
const WIDE: f64 = 4.2;

fn is_light([r, g, b]: Rgb) -> bool {
    f64::from(r) * 0.299 + f64::from(g) * 0.587 + f64::from(b) * 0.114 > 140.
}

/// A cable along its way, with a plug at both ends.
pub fn cable(points: &[Point], mark: &Mark, hue: Rgb) -> Vec<Item> {
    let shade = mix(hue, BLACK, 0.45);
    let form = form(mark.family);
    let body = WIDE * form.width;
    let mut items =
        vec![Item::line(points, Paint::line(shade, body + 2.2)), Item::line(points, Paint::line(hue, body))];
    for stripe in form.stripes {
        // Dark cables have light lines in place of dark ones, which nobody could see.
        let light = stripe.light || !is_light(hue);
        let ink = if light { mix(hue, WHITE, 0.62) } else { mix(hue, BLACK, 0.55) };
        let paint = Paint::line(ink, body * stripe.share);
        let paint = match stripe.dash {
            Some((long, gap)) => paint.dashed(&[long * WIDE, gap * WIDE]),
            None => paint,
        };
        items.push(Item::line(&beside(points, stripe.aside * body / 2.), paint));
    }
    if let [first, second, ..] = points {
        items.extend(plug(*first, *second, mark, hue));
    }
    if let [.., second, last] = points {
        items.extend(plug(*last, *second, mark, hue));
    }
    items
}

/// The plug at one end, along the way the cable leaves it.
fn plug(at: Point, towards: Point, mark: &Mark, hue: Rgb) -> Vec<Item> {
    let (dx, dy) = (towards.x - at.x, towards.y - at.y);
    let upright = dy.abs() >= dx.abs();
    let way = if (if upright { dy } else { dx }) >= 0. { 1. } else { -1. };
    let w = WIDE;
    // A box that starts so far along the cable and is so long, so far across and so wide.
    let area = |start: f64, long: f64, across: f64, wide: f64| {
        let near = if way > 0. { start } else { -(start + long) };
        if upright {
            Rect { x: at.x + across - wide / 2., y: at.y + near, width: wide, height: long }
        } else {
            Rect { x: at.x + near, y: at.y + across - wide / 2., width: long, height: wide }
        }
    };
    let shade = mix(hue, BLACK, 0.55);
    let metal = [0xc9; 3];
    let part = |rect: Rect, colour: Rgb, radius: f64| Item::Rect { rect, radius, paint: Paint::fill(colour) };
    let edged = |rect: Rect, colour: Rgb, radius: f64| Item::Rect {
        rect,
        radius,
        paint: Paint::fill(colour).edge(shade, 0.8),
    };
    let clear = mix(hue, WHITE, 0.4);
    match form(mark.family).plug {
        Plug::Plain => vec![Item::dot(at, 4.6, Paint::fill(hue).edge(shade, 1.2))],
        Plug::Latch => vec![
            edged(area(-1.3 * w, 3. * w, 0., 2.4 * w), clear, 1.),
            part(area(-0.4 * w, 1.6 * w, 0., 0.6 * w), shade, 0.),
        ],
        Plug::Twin => {
            [-0.75, 0.75].map(|side| edged(area(-1.2 * w, 3. * w, side * w, 1.2 * w), clear, 0.8)).into()
        }
        Plug::Metal => vec![
            edged(area(-1.2 * w, 4.6 * w, 0., 2.7 * w), metal, 1.),
            part(area(2. * w, w, 0., 2.7 * w - 0.8), hue, 0.),
        ],
        Plug::Flat => vec![
            edged(area(-1.2 * w, 4. * w, 0., 5. * w), metal, 1.2),
            part(area(1.4 * w, 0.8 * w, 0., 5. * w - 0.8), hue, 0.),
        ],
        Plug::Block => {
            let block = area(-1.6 * w, 4. * w, 0., 3.6 * w);
            let letter = mark.feed.map(|feed| {
                let ink = if is_light(hue) { BLACK } else { WHITE };
                let middle = block.center();
                let text = if feed == Feed::A { "A" } else { "B" };
                Item::Text(
                    Text::new(middle.x, middle.y + 3.9, 11., text)
                        .font(Font::MonoSemi)
                        .colour(ink)
                        .anchor(Anchor::Middle),
                )
            });
            std::iter::once(edged(block, hue, 1.8)).chain(letter).collect()
        }
        Plug::Round => vec![
            Item::dot(at, 1.4 * w, Paint::fill(metal).edge(shade, 0.8)),
            Item::dot(at, 0.4 * w, Paint::fill(hue)),
        ],
    }
}

/// How high the key is on one line.
const LINE: f64 = 30.;

/// The key: each kind with a short piece of it and its name, set out over so much width.
/// Gives what to draw from the top left, and how high it is. Empty without kinds.
pub fn key(kinds: &[(Mark, Rgb)], width: f64) -> (Vec<Item>, f64) {
    if kinds.is_empty() {
        return (Vec::new(), 0.);
    }
    let mut items = vec![Item::Text(Text::eyebrow(0., 19., 12., "Cables"))];
    let head = 76.;
    let (mut x, mut y) = (head, 0.);
    for (mark, hue) in kinds {
        let name = mark.family.label();
        let long = 74. + 8.4 * name.chars().count() as f64 + 22.;
        if x + long > width && x > head {
            (x, y) = (head, y + LINE);
        }
        let middle = y + 15.;
        let run = [Point { x: x + 6., y: middle }, Point { x: x + 56., y: middle }];
        items.extend(cable(&run, mark, *hue));
        items.push(Item::Text(Text::new(x + 74., middle + 5., 14., name).colour(BODY)));
        x += long;
    }
    (items, y + LINE)
}

/// The colour of a cable in a drawing: its own, or that of its kind.
pub fn hue(own: &str, mark: &Mark, by_kind: Option<&nexmap_rack::joining::Colours>) -> Rgb {
    let text = by_kind.and_then(|c| c.get(mark.colour)).map_or(own, String::as_str);
    colour::or(Some(text), [0x6b, 0x72, 0x80])
}

/// The kinds of these marks, each once and in their usual order, with the first colour each
/// is drawn in.
pub fn kinds(drawn: impl IntoIterator<Item = (Mark, Rgb)>) -> Vec<(Mark, Rgb)> {
    let mut out: Vec<(Mark, Rgb)> = Vec::new();
    for (mark, hue) in drawn {
        if out.iter().all(|(m, _)| m.family != mark.family) {
            out.push((mark, hue));
        }
    }
    let place = |family| Family::ALL.iter().position(|f| *f == family);
    out.sort_by_key(|(m, _)| place(m.family));
    out
}
