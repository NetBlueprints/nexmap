//! What the process does with a PDF. Everything that looks further into one than its first bytes
//! is called from here.

use std::{
    ffi::OsString,
    panic::{AssertUnwindSafe, catch_unwind},
    time::{Duration, Instant},
};

use hayro::{
    RenderCache,
    hayro_interpret::{Context, InterpreterCache, InterpreterSettings, interpret_page},
    hayro_syntax::{
        DecryptionError, LoadPdfError, Pdf,
        object::{Array, Dict, String as PdfString},
        page::Page as PdfPage,
    },
    kurbo::Rect,
};
use image::{DynamicImage, RgbaImage};

use super::{
    Drawing, MAX_OBJECTS, MAX_PAGES, Page, Pages, PdfError, Plan, SIDES, SMALL, SMALL_AT_ONCE, Scale, draw,
    scale,
    shapes::{self, Shapes, Why},
    wire,
};

/// How long small pictures are made for.
const SMALL_TIME: Duration = Duration::from_secs(if cfg!(debug_assertions) { 20 } else { 3 });
/// A page in pixels, along its longest side.
const PIXELS: std::ops::RangeInclusive<f64> = 4096. ..=8192.;
/// Pixels to a millimetre, which is 250 to an inch.
const FINE: f64 = 250. / 25.4;
/// Corners from which on a page is drawn in parts.
const CROWDED: usize = 300_000;

/// Answers a question of [`super::PdfFile`]. `None` for one that is not known.
pub(crate) fn answer(asked: &[OsString], bytes: Vec<u8>) -> Option<Vec<u8>> {
    let asked: Vec<&str> = asked.iter().map(|word| word.to_str()).collect::<Option<_>>()?;
    Some(match asked[..] {
        ["pages", from, small] => {
            let from = from.parse().ok()?;
            let made = catch_unwind(AssertUnwindSafe(|| pages(bytes, from, small == "small")));
            wire::written_pages(&made.unwrap_or(Err(PdfError::Damaged)))
        }
        ["page", number] => {
            let number = number.parse().ok()?;
            let made = catch_unwind(AssertUnwindSafe(|| page(bytes, number)));
            wire::written_plan(&made.unwrap_or(Err(PdfError::Damaged)))
        }
        _ => return None,
    })
}

fn open(bytes: Vec<u8>) -> Result<Pdf, PdfError> {
    let pdf = Pdf::new(bytes).map_err(|why| match why {
        LoadPdfError::Decryption(DecryptionError::PasswordProtected) => PdfError::Locked,
        _ => PdfError::Damaged,
    })?;
    if pdf.len() > MAX_OBJECTS {
        return Err(PdfError::TooManyObjects);
    }
    if pdf.pages().is_empty() { Err(PdfError::NoPages) } else { Ok(pdf) }
}

fn sane((width, height): (f64, f64)) -> bool {
    SIDES.contains(&width) && SIDES.contains(&height)
}

/// So many pixels along the longest side.
fn fit((width, height): (f64, f64), longest: f64) -> (u32, u32) {
    let scale = longest / width.max(height);
    let side = |n: f64| (n * scale).round().max(1.) as u32;
    (side(width), side(height))
}

fn pages(bytes: Vec<u8>, from: u32, small: bool) -> Result<Pages, PdfError> {
    let began = Instant::now();
    let pdf = open(bytes)?;
    let cache = RenderCache::new();
    let wanted = from.max(1)..from.max(1).saturating_add(SMALL_AT_ONCE as u32);
    let pages = pdf.pages().iter().take(MAX_PAGES).zip(1u32..).map(|(page, number)| {
        let (_, size) = shapes::paper(page);
        let small = if small && wanted.contains(&number) && sane(size) && began.elapsed() < SMALL_TIME {
            let draw = || draw::page(page, &cache, fit(size, SMALL.into()), false);
            catch_unwind(AssertUnwindSafe(draw)).ok().flatten()
        } else {
            None
        };
        let small: Option<RgbaImage> = small.map(|small| DynamicImage::from(small).into_rgba8());
        Page { number, width_mm: size.0, height_mm: size.1, small }
    });
    Ok(Pages { pages: pages.collect(), count: u32::try_from(pdf.pages().len()).unwrap_or(u32::MAX) })
}

fn page(bytes: Vec<u8>, number: u32) -> Result<Plan, PdfError> {
    let pdf = open(bytes)?;
    let at = (number as usize).checked_sub(1);
    let page = at.and_then(|at| pdf.pages().get(at)).ok_or(PdfError::NoSuchPage(number))?;
    let (_, size) = shapes::paper(page);
    if !sane(size) {
        let whole = |n: f64| n.round().clamp(0., u32::MAX.into()) as u32;
        return Err(PdfError::PageSize { width: whole(size.0), height: whole(size.1) });
    }
    let found = {
        let whole = Rect::new(0., 0., size.0 * shapes::UNITS, size.1 * shapes::UNITS);
        let cache = InterpreterCache::new();
        let settings = InterpreterSettings::default();
        let mut context = Context::new(shapes::placed(page), whole, &cache, page.xref(), settings);
        let mut shapes = Shapes::new(size);
        interpret_page(page, &mut context, &mut shapes);
        shapes.finish()
    };
    let scales = scale::find(&found.lines, size, measured(page));
    let plan = |drawing, notes| {
        Ok(Plan { number, width_mm: size.0, height_mm: size.1, scales: scales.clone(), drawing, notes })
    };
    let why = match found.shapes {
        Ok(None) => return Err(PdfError::Empty),
        // It has to open again wherever the design goes.
        Ok(Some(svg)) if nexmap_picture::opens(svg.as_bytes()) => {
            return plan(Drawing::Shapes(svg), Vec::new());
        }
        Ok(Some(_)) => Why::Detailed,
        Err(why) => why,
    };
    let long = size.0.max(size.1);
    let mut longest = (long * FINE).clamp(*PIXELS.start(), *PIXELS.end());
    if let (Why::Picture, Some(finest)) = (why, found.finest) {
        // More than was scanned shows nothing more.
        longest = longest.min((finest * long).max(1024.));
    }
    let drawn = draw::page(page, &RenderCache::new(), fit(size, longest), found.points > CROWDED);
    let (kind, bytes, (width, height)) =
        draw::pack(drawn.ok_or(PdfError::Damaged)?).ok_or(PdfError::Empty)?;
    let about = match why {
        Why::Picture => "This page is a scan, or has a large picture on it",
        Why::Detailed => "This page is very detailed",
        Why::Effects => "This page has effects that lines and areas cannot show",
    };
    let note = format!("{about}, so it is kept as a picture of {width} by {height} pixels.");
    plan(Drawing::Pixels { kind, bytes, width, height }, vec![note])
}

/// The scales that a drawing program wrote into the file for others to measure by, those of the
/// largest parts of the page first.
fn measured(page: &PdfPage<'_>) -> Vec<Scale> {
    let Some(parts) = page.raw().get::<Array<'_>>(b"VP") else { return Vec::new() };
    let (mm, _) = shapes::paper(page);
    let mut found: Vec<(f64, Scale)> = Vec::new();
    for part in parts.iter::<Dict<'_>>().take(100) {
        let Some(measure) = part.get::<Dict<'_>>(b"Measure") else { continue };
        let along = measure.get::<Array<'_>>(b"X").and_then(|x| x.iter::<Dict<'_>>().next());
        let Some(along) = along else { continue };
        let text = |dict: &Dict<'_>, key: &[u8]| {
            let text = dict.get::<PdfString<'_>>(key)?;
            Some(text.as_bytes().iter().take(80).map(|b| char::from(*b)).collect::<String>())
        };
        let unit = text(&along, b"U").and_then(|unit| scale::unit(&unit));
        let Some((unit, count)) = unit.zip(along.get::<f64>(b"C")) else { continue };
        let ratio = unit * count / mm;
        // One to one is what programs write when nobody has set a scale.
        if !(1.5..=100_000.).contains(&ratio) {
            continue;
        }
        let area = part.get::<hayro::hayro_syntax::object::Rect>(b"BBox");
        let area = area.map_or(0., |area| (area.width() * area.height()).abs());
        let written = text(&measure, b"R").filter(|text| text.chars().all(|c| !c.is_control()));
        let written = written.unwrap_or_else(|| format!("1:{ratio:.0}"));
        found.push((area, Scale { ratio, written, meant_for: None }));
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out: Vec<Scale> = Vec::new();
    for (_, scale) in found {
        if !out.iter().any(|other| (other.ratio / scale.ratio - 1.).abs() < 0.01) {
            out.push(scale);
        }
    }
    out
}
