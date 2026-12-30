//! Floor plans out of PDF files.
//!
//! A file is opened with [`PdfFile::open`], which only counts and looks at its first bytes.
//! [`PdfFile::pages`] lists the pages with a small picture of each, and [`PdfFile::page`] reads one
//! of them: as shapes where it is made of shapes, and as pixels where it is a scan, or has something
//! in it that shapes cannot say.
//!
//! All of the reading is done in the process of [`crate::worker`], one for each question, with its
//! limits on time and memory. There is no thread in its place where that cannot be started: a PDF
//! can ask for more memory than there is, and nothing in front of it could tell. No script in the
//! file is run, no link followed, and nothing looked for outside it, fonts included.

mod draw;
mod read;
mod scale;
mod shapes;
mod wire;

use std::{path::Path, sync::Arc};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::RgbaImage;

use crate::{Cancel, ImageError, PATIENCE, Source, worker};

pub(crate) use read::answer;
pub use scale::Scale;

/// The largest file, in bytes.
pub const MAX_BYTES: usize = 100 * 1024 * 1024;
/// How many pages are listed. A file may have more.
pub const MAX_PAGES: usize = 1000;
/// The things a file may be made of.
pub const MAX_OBJECTS: usize = 2_000_000;
/// The sides a page may have, in millimetres.
pub const SIDES: std::ops::RangeInclusive<f64> = 10. ..=20_000.;
/// The most a page takes in a design, in bytes before they are written as text.
pub const MOST_KEPT: usize = 6 * 1024 * 1024;
/// How many pages at most get a small picture for one question.
pub const SMALL_AT_ONCE: usize = 24;
/// The longest side of a small picture, in pixels.
pub const SMALL: u32 = 320;

/// Why a PDF cannot be used, in words for a person.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PdfError {
    #[error("This is not a PDF file.")]
    NotAPdf,
    #[error(
        "This file is larger than {} MB, which is too much to read here. Save the page you need as a PDF of its own and choose that.",
        MAX_BYTES >> 20
    )]
    TooManyBytes,
    #[error(
        "This PDF is locked with a password. Open it in the program you read PDFs with, save a copy without the password and choose that."
    )]
    Locked,
    #[error("The file is damaged, so it could not be read. Export the plan again, or choose another file.")]
    Damaged,
    #[error("There are no pages in this PDF.")]
    NoPages,
    #[error("This PDF has no page {0}.")]
    NoSuchPage(u32),
    #[error(
        "This page is {width} by {height} mm. NexMap reads pages from {from} mm to {to} m on a side.",
        from = SIDES.start(),
        to = SIDES.end() / 1000.
    )]
    PageSize { width: u32, height: u32 },
    #[error(
        "There is nothing on this page that could be read. Choose another page, or export the plan again."
    )]
    Empty,
    #[error(
        "This PDF is made of more than {} million things, which is too much to read here. Save the page you need as a PDF of its own and choose that.",
        MAX_OBJECTS / 1_000_000
    )]
    TooManyObjects,
    #[error(
        "This page needs more than 1.5 GB of memory, so it was stopped. Save it as a PNG and choose that."
    )]
    TooHeavy,
    #[error(
        "This page took longer than {} seconds to read, so it was stopped. Save it as a PNG and choose that.",
        PATIENCE.as_secs()
    )]
    TooSlow,
    #[error("It was stopped.")]
    Stopped,
    /// PDFs are read in a process of its own or not at all.
    #[error(
        "NexMap could not start the part of it that reads PDF files. Save the page as a PNG and choose that."
    )]
    NoProcess,
    /// The file itself could not be read.
    #[error("{0}")]
    File(String),
}

impl From<ImageError> for PdfError {
    fn from(why: ImageError) -> Self {
        match why {
            ImageError::TooManyBytes => Self::TooManyBytes,
            ImageError::TooSlow => Self::TooSlow,
            ImageError::TooComplicated => Self::TooHeavy,
            ImageError::Stopped => Self::Stopped,
            ImageError::File(why) => Self::File(why),
            _ => Self::Damaged,
        }
    }
}

/// Whether this is a PDF, from its first bytes. Some have a few others in front.
pub fn is_pdf(bytes: &[u8]) -> bool {
    bytes[..bytes.len().min(1024)].windows(5).any(|five| five == b"%PDF-")
}

/// A PDF nobody has looked into yet. Cheap to clone.
#[derive(Clone, Debug)]
pub struct PdfFile(Arc<Vec<u8>>);

/// The pages of a file.
#[derive(Clone, Debug, PartialEq)]
pub struct Pages {
    /// The first [`MAX_PAGES`].
    pub pages: Vec<Page>,
    /// How many there are.
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    /// From one, as people count.
    pub number: u32,
    /// The paper, in millimetres, as it is turned to be read.
    pub width_mm: f64,
    pub height_mm: f64,
    /// `None` for a page that was not asked for or could not be drawn in time. It may still be
    /// read.
    pub small: Option<RgbaImage>,
}

impl Page {
    /// The name of its paper, such as `A3`, when it is one that people know.
    pub fn paper(&self) -> Option<&'static str> {
        scale::paper(self.width_mm, self.height_mm)
    }
}

/// One page, ready to go into a design.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub number: u32,
    /// The paper, in millimetres.
    pub width_mm: f64,
    pub height_mm: f64,
    /// What the page says about its scale, the likeliest first. To be offered, and never taken
    /// without asking.
    pub scales: Vec<Scale>,
    pub drawing: Drawing,
    /// Things to tell the person, such as that it is a scan.
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Drawing {
    /// An SVG of lines, areas and small pictures on white paper. Its `viewBox` counts in
    /// hundredths of a millimetre from the upper left corner of the paper. Words are outlines.
    Shapes(String),
    /// The whole paper in pixels.
    Pixels { kind: &'static str, bytes: Vec<u8>, width: u32, height: u32 },
}

impl Drawing {
    /// All of it as a `data:image/` address, as a design keeps it. `nexmap_picture::to_draw` opens it.
    pub fn href(&self) -> String {
        let (kind, bytes) = match self {
            Self::Shapes(svg) => ("image/svg+xml", svg.as_bytes()),
            Self::Pixels { kind, bytes, .. } => (*kind, &bytes[..]),
        };
        format!("data:{kind};base64,{}", STANDARD.encode(bytes))
    }
}

impl PdfFile {
    /// Takes a file as it is, if it is a PDF of a size that can be read.
    pub fn open(source: Source) -> Result<Self, PdfError> {
        let bytes = match source {
            Source::File(path) => crate::read(Path::new(&path), MAX_BYTES)?,
            Source::Bytes(bytes) => bytes,
        };
        if bytes.len() > MAX_BYTES {
            return Err(PdfError::TooManyBytes);
        }
        if is_pdf(&bytes) { Ok(Self(Arc::new(bytes))) } else { Err(PdfError::NotAPdf) }
    }

    /// Lists the pages, with small pictures from page `from` on, for [`SMALL_AT_ONCE`] pages or as
    /// many as there is time for. It waits for that, so call it on another thread.
    pub fn pages(&self, from: u32, cancel: &Cancel) -> Result<Pages, PdfError> {
        let ask = |small: &str, patience| {
            let words = ["pages", &from.to_string(), small];
            let answer = worker::ask(&words, self.0.clone(), cancel, patience)?;
            wire::pages(&answer).unwrap_or(Err(PdfError::Damaged))
        };
        match ask("small", PATIENCE / 2) {
            // One page may be too much, and the others are still wanted.
            Err(PdfError::TooSlow | PdfError::TooHeavy | PdfError::Damaged) => ask("none", PATIENCE),
            answer => answer,
        }
    }

    /// Reads one page, counted from one. It waits for that, so call it on another thread.
    pub fn page(&self, number: u32, cancel: &Cancel) -> Result<Plan, PdfError> {
        let answer = worker::ask(&["page", &number.to_string()], self.0.clone(), cancel, PATIENCE)?;
        wire::plan(&answer).unwrap_or(Err(PdfError::Damaged))
    }
}
