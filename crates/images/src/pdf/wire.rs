//! Answers on their way out of the process. They are believed no more than the file was: `None` for
//! one that makes no sense.

use image::RgbaImage;

use super::{Drawing, MAX_PAGES, Page, Pages, PdfError, Plan, SMALL, Scale};
use crate::check::{self, Kind};

/// The errors that come from the process, by their place.
const REASONS: [PdfError; 7] = [
    PdfError::Damaged,
    PdfError::Locked,
    PdfError::NoPages,
    PdfError::Empty,
    PdfError::TooManyObjects,
    PdfError::TooHeavy,
    PdfError::TooSlow,
];
const SHEETS: [&str; 5] = ["A0", "A1", "A2", "A3", "A4"];

fn failed(out: &mut Vec<u8>, why: &PdfError) {
    let (code, a, b) = match why {
        PdfError::PageSize { width, height } => (100, *width, *height),
        PdfError::NoSuchPage(number) => (101, *number, 0),
        why => (1 + REASONS.iter().position(|reason| reason == why).unwrap_or(0) as u8, 0, 0),
    };
    out.push(code);
    out.extend(a.to_le_bytes());
    out.extend(b.to_le_bytes());
}

fn lay(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend((bytes.len() as u32).to_le_bytes());
    out.extend(bytes);
}

pub(super) fn written_pages(made: &Result<Pages, PdfError>) -> Vec<u8> {
    let mut out = Vec::new();
    match made {
        Err(why) => failed(&mut out, why),
        Ok(pages) => {
            out.push(0);
            out.extend(pages.count.to_le_bytes());
            out.extend((pages.pages.len() as u32).to_le_bytes());
            for page in &pages.pages {
                out.extend(page.number.to_le_bytes());
                out.extend(page.width_mm.to_le_bytes());
                out.extend(page.height_mm.to_le_bytes());
                let (w, h) = page.small.as_ref().map_or((0, 0), RgbaImage::dimensions);
                out.extend(w.to_le_bytes());
                out.extend(h.to_le_bytes());
                out.extend(page.small.iter().flat_map(|small| small.as_raw()));
            }
        }
    }
    out
}

pub(super) fn written_plan(made: &Result<Plan, PdfError>) -> Vec<u8> {
    let mut out = Vec::new();
    match made {
        Err(why) => failed(&mut out, why),
        Ok(plan) => {
            out.push(0);
            out.extend(plan.number.to_le_bytes());
            out.extend(plan.width_mm.to_le_bytes());
            out.extend(plan.height_mm.to_le_bytes());
            lay(&mut out, plan.notes.join("\n").as_bytes());
            out.push(plan.scales.len() as u8);
            for scale in &plan.scales {
                out.extend(scale.ratio.to_le_bytes());
                lay(&mut out, scale.written.as_bytes());
                let sheet = scale.meant_for.and_then(|name| SHEETS.iter().position(|sheet| *sheet == name));
                out.push(sheet.map_or(0, |at| at as u8 + 1));
            }
            match &plan.drawing {
                Drawing::Shapes(svg) => {
                    out.push(0);
                    lay(&mut out, svg.as_bytes());
                }
                Drawing::Pixels { kind, bytes, .. } => {
                    out.push(if *kind == "image/png" { 1 } else { 2 });
                    lay(&mut out, bytes);
                }
            }
        }
    }
    out
}

struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (now, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(now)
    }

    fn byte(&mut self) -> Option<u8> {
        self.take(1)?.first().copied()
    }

    fn count(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    /// A size or a ratio, which is more than nothing.
    fn size(&mut self) -> Option<f64> {
        Some(f64::from_le_bytes(self.take(8)?.try_into().ok()?)).filter(|n| n.is_finite() && *n > 0.)
    }

    fn piece(&mut self) -> Option<&'a [u8]> {
        let count = self.count()? as usize;
        self.take(count)
    }

    fn text(&mut self) -> Option<String> {
        String::from_utf8(self.piece()?.to_vec()).ok()
    }

    /// `Err` with the reason, if that is what this is.
    fn begin(&mut self) -> Option<Result<(), PdfError>> {
        let code = self.byte()?;
        if code == 0 {
            return Some(Ok(()));
        }
        let (a, b) = (self.count()?, self.count()?);
        Some(Err(match code {
            100 => PdfError::PageSize { width: a, height: b },
            101 => PdfError::NoSuchPage(a),
            code => REASONS.get(usize::from(code) - 1).cloned()?,
        }))
    }
}

pub(super) fn pages(answer: &[u8]) -> Option<Result<Pages, PdfError>> {
    let mut bytes = Bytes(answer);
    if let Err(why) = bytes.begin()? {
        return Some(Err(why));
    }
    let (count, listed) = (bytes.count()?, bytes.count()?);
    if listed as usize > MAX_PAGES || listed > count {
        return None;
    }
    let mut pages = Vec::new();
    for _ in 0..listed {
        let (number, width_mm, height_mm) = (bytes.count()?, bytes.size()?, bytes.size()?);
        let (w, h) = (bytes.count()?, bytes.count()?);
        if w.max(h) > SMALL {
            return None;
        }
        let small = match w * h {
            0 => None,
            pixels => Some(RgbaImage::from_raw(w, h, bytes.take(pixels as usize * 4)?.to_vec())?),
        };
        pages.push(Page { number, width_mm, height_mm, small });
    }
    Some(Ok(Pages { pages, count }))
}

pub(super) fn plan(answer: &[u8]) -> Option<Result<Plan, PdfError>> {
    let mut bytes = Bytes(answer);
    if let Err(why) = bytes.begin()? {
        return Some(Err(why));
    }
    let (number, width_mm, height_mm) = (bytes.count()?, bytes.size()?, bytes.size()?);
    let notes = bytes.text()?.lines().map(str::to_owned).collect();
    let mut scales = Vec::new();
    for _ in 0..bytes.byte()? {
        let (ratio, written) = (bytes.size()?, bytes.text()?);
        let sheet = usize::from(bytes.byte()?);
        let meant_for = if sheet == 0 { None } else { Some(*SHEETS.get(sheet - 1)?) };
        scales.push(Scale { ratio, written, meant_for });
    }
    let drawing = match bytes.byte()? {
        0 => Drawing::Shapes(bytes.text().filter(|svg| svg.starts_with("<svg "))?),
        code => {
            let (kind, name) = match code {
                1 => (Kind::Png, "image/png"),
                2 => (Kind::Jpeg, "image/jpeg"),
                _ => return None,
            };
            let picture = bytes.piece()?;
            let (width, height) = check::kind(picture)
                .filter(|found| *found == kind)
                .and_then(|kind| check::size(picture, kind))?;
            Drawing::Pixels { kind: name, bytes: picture.to_vec(), width, height }
        }
    };
    Some(Ok(Plan { number, width_mm, height_mm, scales, drawing, notes }))
}

#[cfg(test)]
mod tests {
    use super::{super::scale, *};

    #[test]
    fn answers_come_back_as_they_were_and_never_as_nonsense() {
        assert!(SHEETS.iter().all(|name| {
            [(1189., 841.), (841., 594.), (594., 420.), (420., 297.), (297., 210.)]
                .iter()
                .any(|(w, h)| scale::paper(*w, *h) == Some(*name))
        }));
        let plan_ = Plan {
            number: 3,
            width_mm: 420.,
            height_mm: 297.,
            scales: vec![Scale { ratio: 50., written: "1:50 @ A1".into(), meant_for: Some("A1") }],
            drawing: Drawing::Shapes("<svg />".into()),
            notes: vec!["a".into(), "b".into()],
        };
        let answer = written_plan(&Ok(plan_.clone()));
        assert_eq!(plan(&answer), Some(Ok(plan_)));
        assert!((0..answer.len()).all(|end| plan(&answer[..end]).is_none()));
        let small = Some(RgbaImage::new(4, 3));
        let page = Page { number: 1, width_mm: 420., height_mm: 297., small };
        let listed = Pages { pages: vec![page.clone(), Page { number: 2, small: None, ..page }], count: 9 };
        let answer = written_pages(&Ok(listed.clone()));
        assert_eq!(pages(&answer), Some(Ok(listed)));
        assert!((0..answer.len()).all(|end| pages(&answer[..end]).is_none()));
        for why in
            REASONS.into_iter().chain([PdfError::NoSuchPage(7), PdfError::PageSize { width: 8, height: 9 }])
        {
            assert_eq!(pages(&written_pages(&Err(why.clone()))), Some(Err(why.clone())));
            assert_eq!(plan(&written_plan(&Err(why.clone()))), Some(Err(why)));
        }
        // Any other bytes at any place do no harm.
        for at in 0..answer.len().min(60) {
            for byte in [0, 1, 0x7f, 0xff] {
                let mut lies = answer.clone();
                lies[at] = byte;
                let _ = (pages(&lies), plan(&lies));
            }
        }
    }
}
