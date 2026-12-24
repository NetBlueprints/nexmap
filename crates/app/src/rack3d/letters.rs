//! Letters as shapes, so that a name can be written on a face that is turned
//! away from the eye.

use std::{cell::RefCell, collections::HashMap, sync::OnceLock};

use ttf_parser::{Face, OutlineBuilder};

/// The faces that names and numbers are written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pen {
    Sans,
    Mono,
}

impl Pen {
    fn face(self) -> Option<&'static Face<'static>> {
        static FACES: OnceLock<[Option<Face<'static>>; 2]> = OnceLock::new();
        let faces = FACES.get_or_init(|| {
            [
                Face::parse(include_bytes!("../../assets/fonts/Geist-Medium.ttf"), 0).ok(),
                Face::parse(include_bytes!("../../assets/fonts/GeistMono-Medium.ttf"), 0).ok(),
            ]
        });
        faces.get(self as usize)?.as_ref()
    }
}

/// One stroke of an outline, in heights of the letter. y goes down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stroke {
    Move(f32, f32),
    Line(f32, f32),
    Curve((f32, f32), (f32, f32)),
    Close,
}

#[derive(Clone, Default)]
struct Letter {
    strokes: Vec<Stroke>,
    wide: f32,
}

struct Tracer {
    out: Vec<Stroke>,
    scale: f32,
}

impl Tracer {
    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        (x * self.scale, -y * self.scale)
    }
}

impl OutlineBuilder for Tracer {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.out.push(Stroke::Move(x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.out.push(Stroke::Line(x, y));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.out.push(Stroke::Curve(self.at(x1, y1), self.at(x, y)));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        // Not used by these fonts. One curve through the middle is close enough.
        self.out.push(Stroke::Curve(self.at((x1 + x2) / 2., (y1 + y2) / 2.), self.at(x, y)));
    }
    fn close(&mut self) {
        self.out.push(Stroke::Close);
    }
}

thread_local! {
    static LETTERS: RefCell<HashMap<(Pen, char), Letter>> = RefCell::default();
}

fn letter(pen: Pen, c: char) -> Letter {
    let Some(face) = pen.face() else { return Letter::default() };
    let scale = 1. / f32::from(face.units_per_em().max(1));
    let Some(glyph) = face.glyph_index(c).or_else(|| face.glyph_index('?')) else {
        return Letter { wide: 0.5, ..Letter::default() };
    };
    let mut tracer = Tracer { out: Vec::new(), scale };
    face.outline_glyph(glyph, &mut tracer);
    let wide = face.glyph_hor_advance(glyph).map_or(0.5, |a| f32::from(a) * scale);
    Letter { strokes: tracer.out, wide }
}

/// Sets out a line of text in a height of one, at most `most` wide, and hands
/// over each stroke. Text that is too long is cut short. Returns its width.
pub fn write(text: &str, pen: Pen, most: f32, mut stroke: impl FnMut(Stroke)) -> f32 {
    LETTERS.with_borrow_mut(|letters| {
        let mut wide = |c: char| letters.entry((pen, c)).or_insert_with(|| letter(pen, c)).wide;
        let whole: f32 = text.chars().take(80).map(&mut wide).sum();
        let mut shown: Vec<char> = text.chars().take(80).collect();
        if whole > most {
            let mut left = most - wide('…');
            let fits = shown
                .iter()
                .take_while(|c| {
                    left -= wide(**c);
                    left >= 0.
                })
                .count();
            if fits < 2 {
                return 0.;
            }
            shown.truncate(fits);
            shown.push('…');
        }
        let mut x = 0.;
        for c in shown {
            let Some(letter) = letters.get(&(pen, c)) else { continue };
            for s in &letter.strokes {
                stroke(match *s {
                    Stroke::Move(a, b) => Stroke::Move(a + x, b),
                    Stroke::Line(a, b) => Stroke::Line(a + x, b),
                    Stroke::Curve((a, b), (c, d)) => Stroke::Curve((a + x, b), (c + x, d)),
                    Stroke::Close => Stroke::Close,
                });
            }
            x += letter.wide;
        }
        x
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_name_is_cut_short_and_a_short_one_is_not() {
        let mut count = 0;
        let whole = write("core-01", Pen::Sans, 100., |_| count += 1);
        assert!(count > 20 && whole > 2.);
        let cut = write("core-01.london.example", Pen::Sans, 3., |_| {});
        assert!(cut <= 3. && cut > 1.5);
        assert_eq!(write("core-01", Pen::Sans, 0.2, |_| {}), 0.);
        assert!(write("\u{10ffff}é漢", Pen::Mono, 100., |_| {}) > 0.);
    }
}
