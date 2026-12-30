//! Turns a page of the Sheet into a drawing, in the light or in the dark, with what stops
//! marked on it.

use std::{collections::BTreeMap, rc::Rc};

use nexmap_art::{Look, Rgb, Theme};
use nexmap_model::{Id, Rect};
use nexmap_plan::colour::{DARK_COLOURS, LIGHT_COLOURS};

use super::{
    PageOf, Sheet,
    marks::{Mark, Part, Shape, Tone},
    read::Facts,
    stops::{State, Stops},
    words,
};
use crate::{
    colour::{self, WHITE, mix, parse, seen},
    draw::{Affine, Drawing, Item, Paint, Text},
    fonts::Font,
    services::{Own, glyph, model_items},
};

/// The colours of a page. The screen takes them from here as well, so that it shows what is
/// printed.
#[derive(Clone, Debug, PartialEq)]
pub struct Colours {
    pub dark: bool,
    pub page: Rgb,
    pub card: Rgb,
    pub wash: Rgb,
    pub ink: Rgb,
    pub muted: Rgb,
    pub edge: Rgb,
    pub cable: Rgb,
    pub bad: Rgb,
    pub warning: Rgb,
    pub spark: Rgb,
    nets: Vec<Rgb>,
}

impl Colours {
    pub fn on(f: &Facts, page: Rgb) -> Self {
        let dark = colour::lightness(page) < 0.5;
        let hues = if dark { DARK_COLOURS } else { LIGHT_COLOURS };
        let net = |n: &super::read::Net| {
            let hue = parse(hues[n.hue % hues.len()]).unwrap_or(colour::SPARK);
            // The seventh network has the hue of the first, a little apart from it.
            let turn = (n.hue / hues.len()).min(3) as f64;
            let hue = if turn > 0. { mix(hue, if dark { WHITE } else { [0; 3] }, 0.22 * turn) } else { hue };
            seen(n.own.unwrap_or(hue), page)
        };
        let nets = f.nets.iter().map(net).collect();
        if dark {
            Self {
                dark,
                page,
                card: mix(page, WHITE, 0.035),
                wash: mix(page, WHITE, 0.1),
                ink: [0xf4; 3],
                muted: [0xa6; 3],
                edge: mix(page, WHITE, 0.2),
                cable: [0x8c; 3],
                bad: [0xfb, 0x71, 0x85],
                warning: [0xfb, 0xbf, 0x24],
                spark: [0x4d, 0x8d, 0xff],
                nets,
            }
        } else {
            Self {
                dark,
                page,
                card: page,
                wash: mix(page, [0; 3], 0.045),
                ink: colour::INK,
                muted: [0x5f; 3],
                edge: mix(page, [0; 3], 0.17),
                cable: [0x8a; 3],
                bad: colour::BAD,
                warning: colour::WARNING,
                spark: colour::SPARK,
                nets,
            }
        }
    }

    pub fn of(&self, tone: Tone) -> Rgb {
        match tone {
            Tone::Page => self.page,
            Tone::Card => self.card,
            Tone::Wash => self.wash,
            Tone::Ink => self.ink,
            Tone::Muted => self.muted,
            Tone::Edge => self.edge,
            Tone::Cable => self.cable,
            Tone::Bad => self.bad,
            Tone::Spark => self.spark,
            Tone::Net(i) => self.nets.get(i).copied().unwrap_or(self.cable),
        }
    }

    /// How a mark is drawn while something is asked about: its colour, whether it is struck
    /// through, and how clear it is.
    pub fn shown(&self, mark: &Mark, tone: Tone, stops: Option<&Stops>) -> (Rgb, bool, f64) {
        let plain = (self.of(tone), false, 1.);
        let (Some(stops), Some(owner)) = (stops, mark.owner) else { return plain };
        let words = matches!(mark.shape, Shape::Text { .. } | Shape::Symbol { .. });
        match (stops.state(owner), mark.part) {
            (State::On, _) => plain,
            (State::Broken, Part::Plain) if !words => plain,
            (State::Broken, _) => (self.bad, false, 1.),
            (State::Off, Part::Name) => (self.bad, true, 1.),
            (State::Off, Part::Frame) => (mix(self.page, self.bad, 0.6), false, 1.),
            (State::Off, Part::Plain) if words => (self.bad, false, 1.),
            (State::Later(_), Part::Name) => (self.warning, false, 1.),
            (State::Before, Part::Name) => (mix(self.page, self.ink, 0.45), false, 1.),
            (State::Cut, Part::Name) => (mix(self.bad, self.ink, 0.25), false, 1.),
            (State::Unknown, Part::Name) => (mix(self.warning, self.ink, 0.25), false, 1.),
            _ => plain,
        }
    }
}

pub(crate) fn drawing(
    f: &Facts,
    sheet: &Sheet,
    page: &PageOf,
    colours: &Colours,
    stops: Option<&Stops>,
    pictures: &BTreeMap<Id, Option<Own>>,
) -> Drawing {
    let _ = f;
    let mut items: Vec<Item> = Vec::new();
    let mut models: BTreeMap<&'static str, Look> = BTreeMap::new();
    for mark in &page.marks {
        let of = |tone: Tone| colours.shown(mark, tone, stops);
        match &mark.shape {
            Shape::Rect { rect, radius, fill, edge, dashed } => {
                let mut paint = Paint::default();
                if let Some(fill) = fill {
                    paint = Paint::fill(colours.of(*fill));
                }
                if let Some((tone, width)) = edge {
                    paint = paint.edge(of(*tone).0, *width);
                    if *dashed {
                        paint = paint.dashed(&[5., 4.]);
                    }
                }
                items.push(Item::Rect { rect: *rect, radius: *radius, paint });
            }
            Shape::Line { from, to, width, tone, dashed } => {
                let paint = Paint::line(of(*tone).0, *width);
                items.push(Item::line(&[*from, *to], if *dashed { paint.dashed(&[4., 3.]) } else { paint }));
            }
            Shape::Dot { at, r, tone } => items.push(Item::dot(*at, *r, Paint::fill(of(*tone).0))),
            Shape::Text { at, size, font, anchor, tone, tracking, text } => {
                let (ink, struck, _) = of(*tone);
                let mut line =
                    Text::new(at.x, at.y, *size, text.clone()).font(*font).colour(ink).anchor(*anchor);
                line.tracking = *tracking;
                if struck {
                    // Only plain names are, which begin where they are.
                    let y = at.y - size * 0.32;
                    let to = nexmap_model::Point { x: at.x + words::width(*font, text, *size), y };
                    items.push(Item::line(&[nexmap_model::Point { x: at.x, y }, to], Paint::line(ink, 1.1)));
                }
                items.push(Item::Text(line));
            }
            Shape::Model { look, at, side } => {
                models.insert(look.name(), *look);
                let scale = side / f64::from(nexmap_art::VIEW);
                items.push(Item::Use { symbol: look.name(), x: at.x, y: at.y, scale });
            }
            Shape::Symbol { slug, group, picture, at, side } => {
                let own = picture.as_ref().and_then(|id| pictures.get(id)?.as_ref());
                match own {
                    Some(own) => items.extend(own.items(at.x, at.y, *side, colours.page, colours.edge)),
                    None => {
                        let (ink, _, _) = of(Tone::Ink);
                        // Its light is out when it has stopped.
                        let node = if ink == colours.ink { colours.spark } else { ink };
                        items.push(glyph(slug, group, (at.x, at.y, *side), ink, colours.page, node));
                    }
                }
            }
        }
    }
    if let Some(stops) = stops {
        banner(f, sheet, page, colours, stops, &mut items);
    }
    let theme = if colours.dark { Theme::Dark } else { Theme::Light };
    let symbols = models.iter().map(|(name, look)| (*name, Rc::new(model_items(*look, theme)))).collect();
    let (w, h) = sheet.size;
    let scaled = Item::placed(Affine::place(0., 0., page.scale), None, items);
    Drawing {
        title: f.design.document.as_ref().map(|d| d.project.name.clone()).unwrap_or_default(),
        view: Rect { x: 0., y: 0., width: w, height: h },
        ground: Some(colours.page),
        symbols,
        items: vec![scaled],
        ..Drawing::default()
    }
}

/// Says at the top what has stopped, over the figures that stand there otherwise.
fn banner(f: &Facts, sheet: &Sheet, page: &PageOf, colours: &Colours, stops: &Stops, out: &mut Vec<Item>) {
    let (first, rest) = stops.words(f);
    let width = sheet.size.0 / page.scale - 2. * super::lay::MARGIN;
    let room = width * 0.62;
    let line = |font: Font, text: &str, room: f64| {
        let text = words::in_order(words::fit(font, text, 11.5, room));
        (words::width(font, &text, 11.5), Text::new(0., 0., 11.5, text).font(font))
    };
    let (own, head) = line(Font::SansSemi, &first, room * 0.4);
    let (other, body) = line(Font::Sans, &rest, room - own - 34.);
    let (head, body) = (head.colour(colours.bad), body.colour(colours.ink));
    let wide = own + other + 34.;
    let x = super::lay::MARGIN + width - wide;
    let y = super::lay::MARGIN - 8.;
    out.push(Item::rect(x, y, wide, 28., 5., Paint::fill(colours.page).edge(colours.bad, 1.)));
    let step = own + 10.;
    let put = |t: Text, x: f64| Item::Text(Text { at: nexmap_model::Point { x, y: y + 18. }, ..t });
    out.push(put(head, x + 12.));
    out.push(put(body, x + 12. + step));
}
