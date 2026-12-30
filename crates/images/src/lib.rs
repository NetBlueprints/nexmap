//! The one way in for pictures that a person brings: the logo of a project, a picture of a
//! service. It takes a file nobody has looked at, and gives back pixels drawn anew, small
//! enough to keep in a design. It also reads them back out of a design, which may have come
//! from anyone.
//!
//! 1. The bytes are counted before they are read, and the kind is told by the first of them.
//! 2. The size is read from the header, and a drawing is looked through, before anything is
//!    decoded.
//! 3. Decoding is done in a process of its own (see [`worker`]), which is stopped when it
//!    takes too long, takes too much memory or is not wanted any more.
//! 4. Only pixels go on: turned upright, in sRGB, without empty margins, at most
//!    [`LONGEST`] on a side, packed into at most [`MOST_KEPT`] bytes.
//! 5. A picture is named by the hash of its bytes, so the same one is kept once.
//!
//! Nothing here knows what a picture is for. Nothing is sent anywhere.

mod anew;
mod check;
mod open;
pub mod pdf;
mod raster;
mod svg;
mod tone;
pub mod worker;

use std::{
    fs,
    io::Read as _,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use nexmap_picture::bitmap;
use sha2::{Digest as _, Sha256};

pub use image::{Frame, RgbaImage};
pub use open::{OpenPicture, to_measure};
pub use tone::Rgb;

/// The largest file, in bytes.
pub const MAX_BYTES: usize = 10 * 1024 * 1024;
/// Pixels in a picture before it is made smaller.
pub const MAX_PIXELS: u64 = 50_000_000;
/// The largest bitmap from the clipboard, in bytes. It is not packed, so its pixels say more.
pub(crate) const MAX_BITMAP: usize = MAX_PIXELS as usize * 4 + 4096;
/// The longest side before that.
pub const MAX_SIDE: u32 = 16_384;
/// The longest side a picture is kept at.
pub const LONGEST: u32 = 2048;
/// The most one picture takes in a design, in bytes before they are written as text.
pub const MOST_KEPT: usize = 512 * 1024;
/// A picture that takes longer than this is given up on. A build that is not optimised is many
/// times slower.
pub const PATIENCE: Duration = Duration::from_secs(if cfg!(debug_assertions) { 60 } else { 10 });

/// Why a file cannot be used, in words for a person.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ImageError {
    #[error("This is not a picture NexMap can use. Choose a PNG, JPG, WebP or SVG file.")]
    NotAPicture,
    /// Something else, by its name.
    #[error("This is a {0} file. Save the picture as PNG, JPG, WebP or SVG and choose that.")]
    OtherKind(&'static str),
    #[error(
        "The file is damaged, so it could not be read. Export the picture again, or choose another file."
    )]
    Damaged,
    #[error("This file is larger than {} MB. Save the picture smaller and choose it again.", MAX_BYTES >> 20)]
    TooManyBytes,
    #[error(
        "This picture is {width} by {height} pixels, which is more than is needed. Save it smaller and choose it again."
    )]
    TooManyPixels { width: u32, height: u32 },
    #[error("There is nothing to see in this picture. Choose another file.")]
    Empty,
    #[error("This drawing is too complicated. Save it as a PNG and choose that.")]
    TooComplicated,
    #[error(
        "This drawing defines its own shorthand (entities), which is not safe to read. Save it as a PNG and choose that."
    )]
    Entities,
    #[error("This picture took too long to read, so it was stopped. Save it as a PNG and choose that.")]
    TooSlow,
    #[error("It was stopped.")]
    Stopped,
    /// The file itself could not be read.
    #[error("{0}")]
    File(String),
}

/// A picture made ready to go into a design.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    /// Made from its content: the same picture always has the same.
    pub id: String,
    /// A `data:image/png` or `data:image/webp` address holding all of it.
    pub href: String,
    pub width: u32,
    pub height: u32,
    /// Things to tell the person, such as that it is too small to look good.
    pub notes: Vec<String>,
}

/// Where a picture comes from.
#[derive(Clone, Debug)]
pub enum Source {
    File(PathBuf),
    /// Pasted, say.
    Bytes(Vec<u8>),
}

/// Stops a picture being read, from another thread. Every copy is the same switch.
#[derive(Clone, Debug, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn stop(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// What a decoder may take of the computer.
fn limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(600 * 1024 * 1024);
    limits
}

/// Reads no more of a file than a picture may have.
fn read(path: &Path, most: usize) -> Result<Vec<u8>, ImageError> {
    let failed = |error: std::io::Error| {
        ImageError::File(match error.kind() {
            std::io::ErrorKind::NotFound => "That file is not there any more.".to_owned(),
            std::io::ErrorKind::PermissionDenied => {
                "You do not have permission to read that file.".to_owned()
            }
            _ => format!("The file could not be read. {error}"),
        })
    };
    let about = fs::metadata(path).map_err(failed)?;
    if about.is_dir() {
        return Err(ImageError::File("That is a folder. Choose one file in it.".into()));
    }
    // Reading a pipe or a device could wait for ever.
    if !about.is_file() {
        return Err(ImageError::File("That is not an ordinary file, so it was not read.".into()));
    }
    if about.len() > most as u64 {
        return Err(ImageError::TooManyBytes);
    }
    let mut bytes = Vec::with_capacity(about.len() as usize);
    // It may have grown since it was measured.
    fs::File::open(path)
        .and_then(|file| file.take(most as u64 + 1).read_to_end(&mut bytes))
        .map_err(failed)?;
    Ok(bytes)
}

/// Takes in a picture. It waits for that, up to [`PATIENCE`], so call it on another thread.
pub fn take_in(source: Source, cancel: &Cancel) -> Result<Picture, ImageError> {
    let bytes = match source {
        Source::File(path) => {
            let bytes = read(&path, MAX_BYTES)?;
            if bytes.len() <= MAX_BYTES && bitmap::is_bitmap(&bytes) {
                return Err(ImageError::OtherKind(check::BMP));
            }
            bytes
        }
        Source::Bytes(bytes) => bytes,
    };
    let bitmap = bitmap::is_bitmap(&bytes);
    if !bitmap && bytes.len() > MAX_BYTES {
        return Err(ImageError::TooManyBytes);
    }
    // What is refused at a glance needs no process.
    check::glance(&bytes)?;
    if bitmap && bytes.len() > MAX_BITMAP {
        return Err(ImageError::TooManyBytes);
    }
    let made = worker::make(bytes, cancel)?;
    // Whatever made it, only what would be read back out of a design goes into one.
    let id = id_of(&made.bytes);
    let href = format!("data:{};base64,{}", made.kind.mime(), STANDARD.encode(&made.bytes));
    match open::checked(&made.bytes) {
        Ok((kind, size)) if kind == made.kind && size == (made.width, made.height) => {
            Ok(Picture { id, href, width: made.width, height: made.height, notes: made.notes })
        }
        _ => Err(ImageError::Damaged),
    }
}

/// The name of a picture, made from the hash of its bytes.
pub(crate) fn id_of(bytes: &[u8]) -> String {
    let hash = Sha256::digest(bytes);
    hash.iter().fold("sha256-".to_owned(), |id, byte| id + &format!("{byte:02x}"))
}

/// A picture drawn anew and packed.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Made {
    pub kind: check::Kind,
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub notes: Vec<String>,
}

/// Steps 2 to 4, wherever they run. A decoder that fails or panics is a damaged file.
pub(crate) fn make(bytes: &[u8]) -> Result<Made, ImageError> {
    let made = catch_unwind(AssertUnwindSafe(|| {
        let (picture, notes) = match check::glance(bytes)? {
            check::Glance::Raster(kind) => raster::read(bytes, kind)?,
            check::Glance::Bitmap => raster::read_bitmap(bytes)?,
            check::Glance::Drawing => svg::draw(bytes)?,
        };
        let (kind, bytes, (width, height)) = anew::pack(&picture).ok_or(ImageError::Damaged)?;
        Ok(Made { kind, bytes, width, height, notes })
    }));
    made.unwrap_or(Err(ImageError::Damaged))
}
