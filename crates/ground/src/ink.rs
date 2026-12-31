//! What is printed on the picture under a floor, so that names keep off its words and lines.

use nexmap_model::{Id, PlanPicture, Point, Rect};

/// So much of the grey between black and white makes something differ from the page.
const DIFFERS: u8 = 64;
/// More of a place than this, and what is written there is hard to read.
const LITTLE: f64 = 0.005;

/// Where a picture lies about its own corner once it is turned, in its own pixels.
pub fn turned(turn: f64, width: f64, height: f64) -> Rect {
    let lies = PlanPicture { turn: Some(turn), ..PlanPicture::new(Id::default()) };
    let corners = [(0., 0.), (width, 0.), (width, height), (0., height)];
    let dots = corners.map(|(x, y)| lies.onto_plan(Point { x, y }));
    let dots = dots.into_iter().map(|p| Rect { x: p.x, y: p.y, width: 0., height: 0. });
    dots.reduce(|a, b| a.union(&b)).unwrap_or(Rect { x: 0., y: 0., width: 1., height: 1. })
}

/// How much is printed in each part of a picture.
#[derive(Clone, Debug)]
pub struct Ink {
    at: Rect,
    /// Pixels looked at to one of the picture's own.
    fine: f64,
    wide: usize,
    high: usize,
    /// How many inked pixels there are above and to the left of each corner between them.
    sums: Vec<u32>,
}

impl Ink {
    /// Of a picture as it lies turned, from its pixels of four bytes. `at` is as [`turned`] says.
    pub fn of(rgba: &[u8], wide: u32, at: Rect, fine: f64) -> Option<Self> {
        let wide = wide as usize;
        let high = (rgba.len() / 4).checked_div(wide)?;
        // Which of the first three is red matters little here.
        let grey = |p: &[u8; 4]| {
            (p[3] > 127).then(|| ((u16::from(p[0]) + 2 * u16::from(p[1]) + u16::from(p[2])) / 4) as u8)
        };
        let pixels = &rgba.as_chunks::<4>().0[..wide * high];
        let mut often = [0u32; 256];
        pixels.iter().filter_map(grey).for_each(|n| often[usize::from(n)] += 1);
        let page = (0..=255u8).max_by_key(|n| often[usize::from(*n)])?;
        let mut sums = vec![0u32; (wide + 1) * (high + 1)];
        for (y, row) in pixels.chunks_exact(wide).enumerate() {
            let mut own = 0;
            for (x, p) in row.iter().enumerate() {
                own += u32::from(grey(p).is_some_and(|n| n.abs_diff(page) > DIFFERS));
                sums[(y + 1) * (wide + 1) + x + 1] = sums[y * (wide + 1) + x + 1] + own;
            }
        }
        Some(Self { at, fine, wide, high, sums })
    }

    /// Whether words would stand on something printed, in a part of the floor.
    pub fn is_on(&self, lies: &PlanPicture, area: Rect) -> bool {
        let on = |n: f64, from: f64, own: f64, most: usize| {
            (((n - from) / lies.scale - own) * self.fine).round().clamp(0., most as f64) as usize
        };
        let across = |n: f64| on(n, lies.x, self.at.x, self.wide);
        let down = |n: f64| on(n, lies.y, self.at.y, self.high);
        let (left, right) = (across(area.x), across(area.x + area.width));
        let (top, foot) = (down(area.y), down(area.y + area.height));
        let sum = |x: usize, y: usize| self.sums[y * (self.wide + 1) + x];
        let inked = sum(right, foot) + sum(left, top) - sum(left, foot) - sum(right, top);
        let all = ((right - left) * (foot - top)) as f64;
        f64::from(inked) > all * LITTLE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_on_a_page_are_seen_where_they_are() {
        // White, with something black in the middle of the right half.
        let black = |x: u32, y: u32| (70..80).contains(&x) && (20..30).contains(&y);
        let rgba: Vec<u8> = (0..50)
            .flat_map(|y| (0..100).map(move |x| (x, y)))
            .flat_map(|(x, y)| if black(x, y) { [0, 0, 0, 255] } else { [255; 4] })
            .collect();
        let ink = Ink::of(&rgba, 100, turned(0., 200., 100.), 0.5).unwrap();
        let lies = PlanPicture { x: 1000., y: 0., scale: 2., ..PlanPicture::new("p".into()) };
        let at = |x, y, width, height| Rect { x, y, width, height };
        assert!(ink.is_on(&lies, at(1270., 70., 60., 60.)));
        assert!(!ink.is_on(&lies, at(1000., 0., 200., 200.)));
        assert!(!ink.is_on(&lies, at(0., 0., 500., 200.)), "beside the picture there is nothing");
        assert!(Ink::of(&[], 0, at(0., 0., 1., 1.), 1.).is_none());
    }
}
