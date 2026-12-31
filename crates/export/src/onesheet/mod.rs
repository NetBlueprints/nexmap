//! The Sheet: a whole design as one page that somebody understands who has never seen it.
//! Everything hangs under the port it is plugged into, with the networks on top and what
//! stops at the foot. It draws itself from what is written down, and the same design always
//! gives the same sheet.
//!
//! [`read`] says what there is, [`lay`] puts it on pages as marks without colours, and
//! [`draw`] and the app give them theirs.

mod band;
pub mod draw;
mod lay;
mod machine;
pub mod marks;
pub(crate) mod phone;
pub mod read;
pub mod stops;
mod words;

use nexmap_art::Rgb;
use nexmap_engine::ip::parse_host;
use nexmap_model::{Document, Id, Rect, Service};

pub use self::{
    draw::Colours,
    marks::{Mark, Part, Shape, Spot, Tone, What},
    read::Facts,
    stops::{State, Stops, Tolls},
};
use crate::{
    Export, ExportError,
    colour::WHITE,
    draw::{Affine, Anchor, Drawing, Item, Unit},
    logo::Mark as Logo,
    names, pdf, raster,
    services::own_pictures,
    sheet::{Page, Paper},
    svg::{self, Fonts},
};

#[derive(Clone, Debug, PartialEq)]
pub struct SheetOptions {
    pub paper: Paper,
    /// Behind it. Paper is always white.
    pub ground: Rgb,
    /// `YYYY-MM-DD`.
    pub date: String,
    /// Empty when nobody is to be named.
    pub author: String,
    /// With the logo of the project, where it has one.
    pub logo: bool,
    /// With the addresses of everything.
    pub addresses: bool,
}

impl Default for SheetOptions {
    fn default() -> Self {
        Self {
            paper: Paper::A3,
            ground: WHITE,
            date: names::today(),
            author: String::new(),
            logo: true,
            addresses: true,
        }
    }
}

/// One page: its marks, what can be pointed at, and how much larger they are to be drawn.
#[derive(Clone, Debug)]
pub struct PageOf {
    pub marks: Vec<Mark>,
    pub spots: Vec<Spot>,
    pub scale: f64,
    /// How far down anything is on it, but for the line at its foot.
    pub used: f64,
}

/// The pages, all of one size.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub pages: Vec<PageOf>,
    /// How many of them only say what to do when something goes wrong, before the drawing begins.
    pub before: usize,
    /// What is counted together, for [`What::Group`].
    pub groups: Vec<Vec<usize>>,
    pub size: (f64, f64),
}

/// Points to a unit of the Sheet: its least type is six points high.
const POINTS: f64 = 0.707;

impl Sheet {
    pub fn new(f: &Facts, options: &SheetOptions, tolls: &Tolls) -> Self {
        let (w, h) = Page { paper: options.paper, landscape: true }.size();
        let document = f.design.document.as_ref();
        let logo = options.logo && document.is_some_and(Document::has_logo);
        lay::lay(f, (w / POINTS, h / POINTS), options, tolls, if logo { LOGO.0 + 16. } else { 0. })
    }
}

/// The most of the head that a logo takes.
const LOGO: (f64, f64) = (110., 26.);

/// "27 December 2026"
fn day(date: &str) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let mut parts = date.split('-');
    let (year, month, day) = (parts.next(), parts.next(), parts.next());
    let made = || {
        let month = MONTHS.get(month?.parse::<usize>().ok()?.checked_sub(1)?)?;
        Some(format!("{} {month} {}", day?.parse::<u8>().ok()?, year?))
    };
    made().unwrap_or_else(|| names::short(date, 20))
}

/// The paper that a design is asked for on at first: A4 for one that fits on a page of it, as
/// most people have, and otherwise A3.
pub fn best_paper(document: &Document) -> Paper {
    let fits = document.devices.len() <= 40
        && document.services.len() <= 40
        && made(document, &SheetOptions { paper: Paper::A4, ..SheetOptions::default() }).sheet.pages.len()
            == 1;
    if fits { Paper::A4 } else { Paper::A3 }
}

/// Whether there is anything to show.
/// The device in whose notes stands what to do when something goes wrong, and whether anybody has
/// written it yet.
pub fn help(document: &Document) -> Option<(Id, bool)> {
    let facts = Facts::read(document);
    let (first, said) = lay::what_to_do(&facts);
    let at = said.first().map(|(g, _)| *g).or(first)?;
    Some((facts.gear[at].id.clone(), !said.is_empty()))
}

/// Writes it there, before what the notes say already.
pub fn write_help(document: &mut Document, id: &Id, words: &str) {
    let words: Vec<&str> = words.split_whitespace().collect();
    if words.is_empty() {
        return;
    }
    let line = format!("{} {}", lay::IF_WRONG, words.join(" "));
    document.devices.update(id.as_str(), |d| {
        d.notes = Some(match d.notes.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
            Some(notes) => format!("{line}\n{notes}"),
            None => line,
        });
    });
}

/// Whether that, once written, looks like a password.
pub fn help_looks_secret(words: &str) -> bool {
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    !nexmap_model::secrets(&format!("{} {words}", lay::IF_WRONG), nexmap_model::Care::Strict).is_empty()
}

pub fn is_empty(document: &Document) -> bool {
    document.devices.is_empty() && document.services.is_empty()
}

struct Made {
    facts: Facts,
    tolls: Tolls,
    sheet: Sheet,
    options: SheetOptions,
}

/// The design without the address of anything. Names in the network stay, as they are names.
pub(crate) fn unaddressed(document: &Document) -> Document {
    let mut out = document.clone();
    let devices: Vec<Id> = out.devices.ids().cloned().collect();
    for id in devices {
        out.devices.update(id.as_str(), |d| {
            d.management_ip = None;
            d.interfaces.iter_mut().for_each(|p| p.ip = None);
        });
    }
    let numbered = |s: &Service| s.address.as_deref().is_some_and(|a| parse_host(a).is_some());
    let services: Vec<Id> = out.services.iter().filter(|s| numbered(s)).map(|s| s.id.clone()).collect();
    for id in services {
        out.services.update(id.as_str(), |s| s.address = None);
    }
    out.subnets.retain(|_| false);
    out
}

fn made(document: &Document, options: &SheetOptions) -> Made {
    let bare = (!options.addresses).then(|| unaddressed(document));
    let facts = Facts::read(bare.as_ref().unwrap_or(document));
    let tolls = stops::weigh(&facts);
    let sheet = Sheet::new(&facts, options, &tolls);
    Made { facts, tolls, sheet, options: options.clone() }
}

impl Made {
    fn pages(&self, document: &Document, ground: Rgb, stops: Option<&Stops>, most: usize) -> Vec<Drawing> {
        let colours = Colours::on(&self.facts, ground);
        let pictures = own_pictures(document, ground);
        let logo = if self.options.logo { Logo::of(document, Some(ground)) } else { None };
        let draw = |(n, page): (usize, &PageOf)| {
            let mut made = draw::drawing(&self.facts, &self.sheet, page, &colours, stops, &pictures);
            if let Some(logo) = logo.as_ref().filter(|_| n == 0) {
                let k = page.scale;
                let w = self.sheet.size.0;
                let room = Rect {
                    x: w - (lay::MARGIN + LOGO.0) * k,
                    y: (lay::MARGIN - 7.) * k,
                    width: LOGO.0 * k,
                    height: LOGO.1 * k,
                };
                made.items.extend(logo.draw(room, Anchor::End));
            }
            if !self.options.addresses {
                made.hide_addresses();
            }
            made
        };
        self.sheet.pages.iter().enumerate().take(most).map(draw).collect()
    }

    /// The same in points, for paper.
    fn on_paper(&self, document: &Document, most: usize) -> Vec<Drawing> {
        let (width, height) = Page { paper: self.options.paper, landscape: true }.size();
        let turn = |page: Drawing| Drawing {
            unit: Unit::Point,
            view: Rect { x: 0., y: 0., width, height },
            items: vec![Item::placed(Affine::place(0., 0., POINTS), None, page.items)],
            ..page
        };
        self.pages(document, WHITE, None, most).into_iter().map(turn).collect()
    }

    fn notes(&self) -> Vec<String> {
        match self.sheet.pages.len() {
            0 | 1 => Vec::new(),
            n => vec![format!("This picture is the first of {n} pages. Save a PDF to have them all.")],
        }
    }
}

fn stem(document: &Document) -> String {
    format!("{} sheet", document.project.name)
}

/// The first page as a drawing no higher than what is on it, for what puts it into something
/// else.
pub fn first(document: &Document, options: &SheetOptions) -> Drawing {
    let made = made(document, options);
    let mut page = made.pages(document, options.ground, None, 1).pop().unwrap_or_default();
    if let Some(own) = made.sheet.pages.first() {
        page.view.height = page.view.height.min(own.used + lay::MARGIN * own.scale);
    }
    page
}

pub fn svg(document: &Document, options: &SheetOptions) -> Export {
    let made = made(document, options);
    let page = made.pages(document, options.ground, None, 1).pop().unwrap_or_default();
    Export {
        file_name: names::file_name(&stem(document), "svg"),
        media_type: "image/svg+xml",
        bytes: svg::write(&page, Fonts::Embedded).into_bytes(),
        notes: made.notes(),
    }
}

/// The first page as a PNG, `scale` pixels to a unit.
pub fn png(document: &Document, options: &SheetOptions, scale: f64) -> Result<Export, ExportError> {
    let made = made(document, options);
    let page = made.pages(document, options.ground, None, 1).pop().unwrap_or_default();
    let (bytes, plan) = raster::png(&page, scale)?;
    Ok(Export {
        file_name: names::file_name(&stem(document), "png"),
        media_type: "image/png",
        bytes,
        notes: made.notes().into_iter().chain(plan.note(scale)).collect(),
    })
}

pub(crate) use phone::column;

/// All pages, in type of at least six points.
pub fn pdf(document: &Document, options: &SheetOptions) -> Export {
    let title = stem(document);
    let pages = made(document, options).on_paper(document, usize::MAX);
    Export {
        file_name: names::file_name(&title, "pdf"),
        media_type: "application/pdf",
        bytes: pdf::write(&pages, &pdf::Meta { title: &title, true_size: true }),
        notes: Vec::new(),
    }
}

/// The first page, to show it before the file is made.
pub struct Preview {
    pub png: Vec<u8>,
    /// Its share of width to height.
    pub ratio: f64,
    /// How many pages there are on each of the papers asked about.
    pub pages: Vec<usize>,
    /// It holds what to do when something goes wrong and nothing else: the drawing comes later.
    pub is_only_help: bool,
}

/// The first page as a picture of `pixels` along its longer side, and how many pages there are
/// on each of `papers`.
pub fn preview(
    document: &Document,
    options: &SheetOptions,
    pixels: f64,
    papers: &[Paper],
) -> Result<Preview, ExportError> {
    let made = made(document, options);
    let count = |paper: &Paper| match *paper == options.paper {
        true => made.sheet.pages.len(),
        false => Sheet::new(&made.facts, &SheetOptions { paper: *paper, ..options.clone() }, &made.tolls)
            .pages
            .len(),
    };
    let counts = papers.iter().map(count).collect();
    let shown = made.pages(document, options.ground, None, 1).pop().ok_or(ExportError::Drawing)?;
    let (width, height) = (shown.view.width, shown.view.height);
    let (png, _) = raster::png(&shown, pixels / width.max(height).max(1.))?;
    Ok(Preview { png, ratio: width / height, pages: counts, is_only_help: made.sheet.before > 0 })
}

#[cfg(test)]
mod tests;
