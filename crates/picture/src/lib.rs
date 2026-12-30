//! Pictures from anywhere, such as a floor plan to draw over. What goes into a design is
//! always made afresh from what was read: no script, link, or note of where a photograph
//! was taken comes along. What is already in a design may have been put there by another
//! program, so it is looked at again before it is drawn.

mod aside;
pub mod bitmap;
mod cost;
mod cut;
mod gif;
pub mod limit;
mod look;
mod lying;
pub mod process;

use std::{
    borrow::Cow,
    io::Cursor,
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

use base64::{
    Engine as _, alphabet,
    engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
};
use image::{
    DynamicImage, ImageDecoder, ImageEncoder as _, ImageFormat, ImageReader, RgbaImage,
    codecs::{jpeg::JpegEncoder, png, webp::WebPDecoder},
    imageops,
};
use resvg::{tiny_skia, usvg};

use bitmap::{Bitmap, NoBitmap};

pub use cost::is_fair;
pub use cut::{Part, Place};
pub use lying::Lying;

/// Pixels in a picture, which decide how much memory it takes to open.
pub const MAX_PIXELS: u64 = 100_000_000;
/// Pixels that all pictures of a design take together while they are shown.
pub const MAX_SHOWN: u64 = 200_000_000;
/// How deeply the parts of a drawing may be nested.
pub const MAX_DEPTH: usize = 512;

/// Why a picture cannot be used, in words for a person.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PictureError {
    #[error("This is not a picture NexMap can use. It takes PNG, JPG, WebP, GIF and SVG.")]
    Unknown,
    #[error("The picture is damaged, so it could not be read.")]
    Damaged,
    #[error(
        "This picture is {width} by {height} pixels, which is too large to open here. Make it smaller first."
    )]
    TooLarge { width: u32, height: u32 },
    #[error("The pictures inside this drawing are too large together to open here. Make them smaller first.")]
    TooMuch,
    #[error("The drawing is nested more than {limit} levels deep, which is too deep to read.", limit = MAX_DEPTH)]
    TooDeep,
    #[error("This drawing has more effects than can be drawn in good time. Save it as a PNG and use that.")]
    TooSlow,
    #[error("Parts of this drawing are too far apart to be drawn. Save it as a PNG and use that.")]
    TooFar,
    #[error("There are too many large pictures in this design to show this one too.")]
    NoRoom,
    #[error(
        "This picture asks for more memory than there is for it. Save it smaller, or as a PNG, and use that."
    )]
    TooHeavy,
    /// The process that read it ended or gave no answer, twice. That need not be the picture's
    /// fault, as when the computer has no memory left or has slept.
    #[error("The picture could not be read to its end. Try it again, or save it as a PNG and use that.")]
    Unfinished,
}

/// The longest side a picture is kept at. A floor plan is still sharp at this size.
const LONGEST: u32 = 4096;
/// Pictures are written into the design, so one that comes out larger is made again
/// in a tighter format.
const LARGE: usize = 3 * 1024 * 1024;
const QUALITY: u8 = 88;
/// How large a picture is on the canvas: the longest side, in units of the drawing.
const ON_CANVAS: (f64, f64) = (160., 1200.);
/// The longest side a drawing is made into pixels at.
const SHARPEST: f64 = 8192.;
/// The most memory one picture may ask for while it is unpacked, in bytes. The largest there
/// may be, with the deepest colours, needs less.
const UNPACKED: u64 = 1024 * 1024 * 1024;
/// Pixels that may be in memory while a drawing is made into some.
const ROOM: f64 = 200e6;

const LENIENT: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new()
        .with_encode_padding(false)
        .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true),
);

/// A picture ready to go into a design.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    /// A `data:image/` address holding the whole picture.
    pub href: String,
    /// In pixels, as it is kept.
    pub width: f64,
    pub height: f64,
    /// Things to tell the person, such as that it was made smaller.
    pub notes: Vec<String>,
}

impl Picture {
    /// Its size on the canvas, in its true proportions.
    pub fn on_canvas(&self) -> (f64, f64) {
        let longest = self.width.max(self.height).max(1.);
        let scale = longest.clamp(ON_CANVAS.0, ON_CANVAS.1) / longest;
        ((self.width * scale).max(1.), (self.height * scale).max(1.))
    }
}

/// Whether this is a picture rather than something to read devices from.
pub fn is_picture(bytes: &[u8]) -> bool {
    raster(bytes).is_some() || is_svg(bytes)
}

fn raster(bytes: &[u8]) -> Option<ImageFormat> {
    image::guess_format(bytes)
        .ok()
        .filter(|f| matches!(f, ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Gif))
}

/// Looks past the comments and declarations that may come before the drawing.
fn is_svg(bytes: &[u8]) -> bool {
    let start = decode(bytes.get(..bytes.len().min(64 * 1024)).unwrap_or_default());
    let mut rest = start.trim_start_matches('\u{feff}').trim_start();
    loop {
        let end = match rest {
            r if r.starts_with("<!--") => "-->",
            r if r.starts_with("<?") => "?>",
            r if r.starts_with("<!") => {
                // A document type may hold definitions of its own.
                match (r.find('['), r.find('>')) {
                    (Some(open), Some(close)) if open < close => "]>",
                    _ => ">",
                }
            }
            r => {
                let name = r.strip_prefix('<').unwrap_or_default();
                let name = name.split(|c: char| c.is_whitespace() || c == '>' || c == '/').next();
                return name.is_some_and(|n| n == "svg" || n.ends_with(":svg"));
            }
        };
        let Some(at) = rest.find(end) else { return false };
        rest = rest[at + end.len()..].trim_start();
    }
}

/// What is wanted of a picture.
#[derive(Clone, Debug, PartialEq)]
enum Ask {
    /// Made afresh, to go into a design.
    Read,
    /// Whether it can be shown.
    Look,
    /// Drawn for a place in a larger picture.
    Fit {
        place: [f64; 4],
        most: u64,
    },
    Draw {
        wanted: Use,
        most: u64,
    },
    /// As it lies somewhere, or a part of that.
    Lie(Lying),
    /// Only a part of it, made afresh.
    Cut(Part),
}

/// What came of it.
#[derive(Debug, PartialEq)]
enum Done {
    Made(Made),
    /// And where it is, or that there is nothing.
    Cut(Option<(Made, Place)>),
    /// Whether it is one that moves.
    Moves(bool),
    Pixels(Pixels),
}

/// Has a picture read, by the process there is for that, or on a thread where there is none.
fn ask(ask: Ask, bytes: &[u8]) -> Result<Done, PictureError> {
    if let Some(done) = process::run(&ask, bytes) {
        return done;
    }
    let bytes = bytes.to_vec();
    aside::run(raster(&bytes).is_none(), move || work(ask, &bytes))
}

/// Does all the reading there is. Everything that looks further into a picture than its first
/// bytes is in here.
fn work(ask: Ask, bytes: &[u8]) -> Result<Done, PictureError> {
    let format = raster(bytes);
    if ask == Ask::Read && bitmap::is_bitmap(bytes) {
        return read_bitmap(bytes).map(Done::Made);
    }
    if format.is_none() && !is_svg(bytes) {
        return Err(PictureError::Unknown);
    }
    Ok(match ask {
        Ask::Read => Done::Made(match format {
            Some(format) => read_pixels(bytes, format)?,
            None => redraw(bytes)?,
        }),
        Ask::Cut(part) => Done::Cut(cut::cut(bytes, format, &part)?),
        Ask::Look => Done::Moves(match format {
            Some(format) => looked(bytes, format)?,
            None => {
                // Nothing but drawing it tells.
                let tree = open_svg(bytes)?;
                let longest = f64::from(tree.size().width().max(tree.size().height()));
                draw(&tree, 1024. / longest, MAX_PIXELS)?;
                false
            }
        }),
        Ask::Fit { place, .. } => Done::Pixels(placed(bytes, place)?),
        Ask::Draw { wanted, most } => Done::Pixels(match format {
            Some(format) => {
                pixels_of(bytes, format)?;
                fitted(unpack(bytes, format)?, wanted, most)
            }
            None => drawn(bytes, wanted, most)?,
        }),
        Ask::Lie(lying) => Done::Pixels(match format {
            Some(format) => {
                pixels_of(bytes, format)?;
                lying::pixels(&unpack(bytes, format)?.into_rgba8(), &lying)?
            }
            None => lying::shapes(&open_svg(bytes)?, &lying)?,
        }),
    })
}

/// Reads a PNG, JPG, WebP, GIF or SVG picture, or a [`bitmap`] that was copied. It may take a while.
pub fn read(bytes: &[u8]) -> Result<Picture, PictureError> {
    if bitmap::is_bitmap(bytes) {
        // They can be hundreds of megabytes, so what is refused is not even handed over.
        header(bytes)?;
    }
    match ask(Ask::Read, bytes)? {
        Done::Made(made) => Ok(made.into_picture()),
        _ => Err(PictureError::Damaged),
    }
}

/// Cuts a picture of a design to a part of it, made afresh: nothing that is outside is still in it.
/// Also says where it is in the part. `None` when there is nothing of the picture there. It may take a
/// while.
pub fn cut(bytes: &[u8], part: Part) -> Result<Option<(Picture, Place)>, PictureError> {
    match ask(Ask::Cut(part), bytes)? {
        Done::Cut(cut) => Ok(cut.map(|(made, place)| (made.into_picture(), place))),
        _ => Err(PictureError::Damaged),
    }
}

/// A picture made afresh.
#[derive(Debug, PartialEq)]
struct Made {
    kind: &'static str,
    bytes: Vec<u8>,
    width: f64,
    height: f64,
    notes: Vec<String>,
}

impl Made {
    fn into_picture(self) -> Picture {
        Picture {
            href: embed(self.kind, &self.bytes),
            width: self.width,
            height: self.height,
            notes: self.notes,
        }
    }
}

/// Unpacks a picture, or the first frame of one that moves.
fn unpack(bytes: &[u8], format: ImageFormat) -> Result<DynamicImage, PictureError> {
    let damaged = |_| PictureError::Damaged;
    if format == ImageFormat::Gif && gif::contents(bytes).is_some_and(|gif| !gif.fits) {
        return Err(PictureError::Damaged);
    }
    let mut decoder = ImageReader::with_format(Cursor::new(bytes), format).into_decoder().map_err(damaged)?;
    check_sides(decoder.dimensions())?;
    let mut limits = image::Limits::no_limits();
    limits.max_alloc = Some(UNPACKED);
    decoder.set_limits(limits).map_err(damaged)?;
    // Photographs often lie on their side, with a note saying which way is up.
    let turned = decoder.orientation().map_err(damaged)?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(damaged)?;
    picture.apply_orientation(turned);
    Ok(picture)
}

/// The start of a bitmap, if it has no more pixels than there may be.
fn header(bytes: &[u8]) -> Result<Bitmap<'_>, PictureError> {
    let bitmap = Bitmap::read(bytes).map_err(|why| match why {
        NoBitmap::OtherKind => PictureError::Unknown,
        NoBitmap::Damaged => PictureError::Damaged,
    })?;
    check_sides((bitmap.width, bitmap.height))?;
    Ok(bitmap)
}

fn read_bitmap(bytes: &[u8]) -> Result<Made, PictureError> {
    let bitmap = header(bytes)?;
    let picture = RgbaImage::from_raw(bitmap.width, bitmap.height, bitmap.rgba());
    keep(DynamicImage::ImageRgba8(picture.ok_or(PictureError::Damaged)?), false, false)
}

fn read_pixels(bytes: &[u8], format: ImageFormat) -> Result<Made, PictureError> {
    keep(unpack(bytes, format)?, format == ImageFormat::Jpeg, moves(bytes, format))
}

/// Packs a picture to go into a design.
fn keep(mut picture: DynamicImage, photograph: bool, moves: bool) -> Result<Made, PictureError> {
    let damaged = |_| PictureError::Damaged;
    let mut notes = Vec::new();
    let (width, height) = (picture.width(), picture.height());
    if width.max(height) > LONGEST {
        picture = picture.resize(LONGEST, LONGEST, imageops::FilterType::Triangle);
        notes.push(format!(
            "It was {width} by {height} pixels. It is kept at {} by {}, so that the design stays quick to open.",
            picture.width(),
            picture.height()
        ));
    }
    if moves {
        notes.push("It moves. Only its first frame is used.".into());
    }
    let clear = picture.color().has_alpha() && picture.to_rgba8().pixels().any(|p| p.0[3] < 255);
    let jpg = |picture: &DynamicImage| {
        let mut out = Vec::new();
        let encoder = JpegEncoder::new_with_quality(&mut out, QUALITY);
        picture.to_rgb8().write_with_encoder(encoder).map(|()| ("image/jpeg", out)).map_err(damaged)
    };
    let (kind, bytes) = if photograph {
        jpg(&picture)?
    } else {
        // Line drawings stay sharp as PNG. Deep colours are more than a screen shows.
        let mut out = Vec::new();
        let plain = if clear {
            DynamicImage::ImageRgba8(picture.to_rgba8())
        } else {
            DynamicImage::ImageRgb8(picture.to_rgb8())
        };
        plain.write_to(&mut Cursor::new(&mut out), ImageFormat::Png).map_err(damaged)?;
        if out.len() > LARGE && !clear { jpg(&picture)? } else { ("image/png", out) }
    };
    Ok(Made { kind, bytes, width: picture.width().into(), height: picture.height().into(), notes })
}

/// How many pixels a picture has, or why it has too many.
fn check_sides((width, height): (u32, u32)) -> Result<u64, PictureError> {
    let pixels = u64::from(width) * u64::from(height);
    match pixels {
        0 => Err(PictureError::Damaged),
        _ if pixels > MAX_PIXELS => Err(PictureError::TooLarge { width, height }),
        _ => Ok(pixels),
    }
}

/// The same, from the start of a file.
fn pixels_of(bytes: &[u8], format: ImageFormat) -> Result<u64, PictureError> {
    let reader = ImageReader::with_format(Cursor::new(bytes), format);
    check_sides(reader.into_dimensions().map_err(|_| PictureError::Damaged)?)
}

/// Whether it has a second frame.
fn moves(bytes: &[u8], format: ImageFormat) -> bool {
    match format {
        ImageFormat::Gif => gif::contents(bytes).is_some_and(|gif| gif.moves),
        ImageFormat::WebP => WebPDecoder::new(Cursor::new(bytes)).is_ok_and(|webp| webp.has_animation()),
        _ => false,
    }
}

fn embed(kind: &str, bytes: &[u8]) -> String {
    format!("data:{kind};base64,{}", STANDARD.encode(bytes))
}

static FONTS: LazyLock<Arc<usvg::fontdb::Database>> = LazyLock::new(|| {
    let mut fonts = usvg::fontdb::Database::new();
    fonts.load_system_fonts();
    // For words that ask for a font that is not here. Left to itself, the reader may take one
    // that only has signs.
    let here = |names: &[&'static str]| {
        let has = |name: &&&str| fonts.faces().any(|f| f.families.iter().any(|(family, _)| family == **name));
        names.iter().find(has).copied()
    };
    let sans = ["Arial", "Helvetica", "Liberation Sans", "DejaVu Sans", "Noto Sans", "Segoe UI"];
    let serif = ["Times New Roman", "Times", "Liberation Serif", "DejaVu Serif", "Noto Serif"];
    let mono = ["Courier New", "Courier", "Liberation Mono", "DejaVu Sans Mono", "Noto Sans Mono"];
    let (sans, serif, mono) = (here(&sans), here(&serif), here(&mono));
    if let Some(name) = sans {
        fonts.set_sans_serif_family(name);
    }
    if let Some(name) = serif.or(sans) {
        fonts.set_serif_family(name);
    }
    if let Some(name) = mono.or(sans) {
        fonts.set_monospace_family(name);
    }
    Arc::new(fonts)
});

/// Reads a drawing, with everything in it that would be unsafe or endless to draw
/// refused. Only shapes, colours and embedded pictures survive that: scripts, links and
/// anything that would be fetched have no place to go.
fn open_svg(bytes: &[u8]) -> Result<usvg::Tree, PictureError> {
    let text = decode(bytes);
    check_depth(&text)?;
    look::check(&text)?;
    let refused = Arc::new(Mutex::new(None));
    let mut options = usvg::Options { image_href_resolver: resolver(refused.clone()), ..Default::default() };
    if text.contains("<text") {
        options.fontdb = FONTS.clone();
    }
    let tree = usvg::Tree::from_str(&text, &options).map_err(|_| PictureError::Damaged)?;
    if let Some(why) = refused.lock().ok().and_then(|mut why| why.take()) {
        return Err(why);
    }
    cost::check(&tree)?;
    Ok(tree)
}

/// Whether a drawing may go into a design: it opens, and can be drawn in good time. This reads it
/// where it is called, so call it only from a process that is there for that.
pub fn opens(svg: &[u8]) -> bool {
    open_svg(svg).is_ok()
}

fn check_depth(text: &str) -> Result<(), PictureError> {
    if depth(text) > MAX_DEPTH { Err(PictureError::TooDeep) } else { Ok(()) }
}

/// Finds the pictures inside a drawing. Links lead nowhere, so nothing is fetched. Ones
/// that are too large are left out, and `refused` says why. Photographs are made again,
/// without what they say about themselves.
fn resolver(refused: Arc<Mutex<Option<PictureError>>>) -> usvg::ImageHrefResolver<'static> {
    let seen = AtomicU64::new(0);
    let look = move |data: Arc<Vec<u8>>, options: &usvg::Options| -> Result<usvg::ImageKind, PictureError> {
        let Some(format) = raster(&data) else {
            if !is_svg(&data) {
                return Err(PictureError::Damaged);
            }
            let text = decode(&data);
            check_depth(&text)?;
            look::check(&text)?;
            let tree = usvg::Tree::from_data_nested(&data, options).map_err(|_| PictureError::Damaged)?;
            cost::check(&tree)?;
            return Ok(usvg::ImageKind::SVG(tree));
        };
        let pixels = pixels_of(&data, format)?;
        // One picture may be shown many times over, and is read again for each.
        if seen.fetch_add(pixels, Ordering::Relaxed) + pixels > MAX_PIXELS {
            return Err(PictureError::TooMuch);
        }
        let made = read_pixels(&data, format)?;
        let data = Arc::new(made.bytes);
        Ok(if made.kind == "image/jpeg" { usvg::ImageKind::JPEG(data) } else { usvg::ImageKind::PNG(data) })
    };
    usvg::ImageHrefResolver {
        resolve_data: Box::new(move |_, data, options| {
            look(data, options)
                .inspect_err(|why| {
                    // A damaged picture leaves a gap, as it does everywhere else.
                    if *why != PictureError::Damaged
                        && let Ok(mut refused) = refused.lock()
                    {
                        *refused = Some(why.clone());
                    }
                })
                .ok()
        }),
        resolve_string: Box::new(|_, _| None),
    }
}

/// For drawing a design with `usvg`: only pictures that [`to_draw`] has made into a PNG.
pub fn own_resolver() -> usvg::ImageHrefResolver<'static> {
    usvg::ImageHrefResolver {
        resolve_data: Box::new(|_, data, _| {
            (raster(&data) == Some(ImageFormat::Png)).then_some(usvg::ImageKind::PNG(data))
        }),
        resolve_string: Box::new(|_, _| None),
    }
}

/// The bytes in an address such as `data:image/png;base64,…`. `None` for anything else.
pub fn embedded(href: &str) -> Option<Vec<u8>> {
    let (kind, data) = href.trim_start().split_once(',')?;
    let kind = kind.to_ascii_lowercase();
    if !kind.starts_with("data:image/") {
        return None;
    }
    if !kind.trim_end().ends_with(";base64") {
        return Some(unescape(data));
    }
    let plain = |c: u8| match c {
        // The form for addresses is read too.
        b'-' => b'+',
        b'_' => b'/',
        c => c,
    };
    let data: Vec<u8> = data.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=').map(plain).collect();
    LENIENT.decode(data).ok()
}

/// Text as addresses carry it, with `%3C` for `<`.
fn unescape(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&c) = bytes.get(at) {
        let code =
            text.get(at + 1..at + 3).filter(|_| c == b'%').and_then(|n| u8::from_str_radix(n, 16).ok());
        out.push(code.unwrap_or(c));
        at += if code.is_some() { 3 } else { 1 };
    }
    out
}

/// Plain pixels: red, green, blue and how solid, for each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Pixels {
    pub fn count(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    /// As a PNG, made quickly rather than small. `None` if there is something wrong with it.
    pub fn to_png(&self) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        png::PngEncoder::new_with_quality(&mut out, png::CompressionType::Fast, png::FilterType::Sub)
            .write_image(&self.rgba, self.width, self.height, image::ExtendedColorType::Rgba8)
            .ok()?;
        Some(out)
    }
}

/// What a picture is wanted for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Use {
    /// To be looked at from near and far.
    Screen,
    /// To fill so many pixels, and no more.
    Print { width: f64, height: f64 },
}

/// Draws an SVG for a place in a larger picture, so many pixels wide and high, that begins
/// within the first pixel at `x` and `y`. Put there as it is, it looks as if it had been drawn
/// with the rest. `None` if it is no drawing, or takes more than `most` pixels.
pub fn to_fit(bytes: &[u8], [x, y, width, height]: [f64; 4], most: u64) -> Option<Pixels> {
    let sides = [(x + width).ceil(), (y + height).ceil()];
    let fits = sides.iter().all(|n| (1. ..=2. * SHARPEST).contains(n)) && width > 0. && height > 0.;
    if raster(bytes).is_some() || !is_svg(bytes) || !fits || sides[0] * sides[1] > most as f64 {
        return None;
    }
    match ask(Ask::Fit { place: [x, y, width, height], most }, bytes) {
        Ok(Done::Pixels(pixels)) => Some(pixels),
        _ => None,
    }
}

fn placed(bytes: &[u8], [x, y, width, height]: [f64; 4]) -> Result<Pixels, PictureError> {
    let sides = [(x + width).ceil(), (y + height).ceil()];
    let tree = open_svg(bytes)?;
    if sides[0] * sides[1] > ROOM / cost::layers(&tree) {
        return Err(PictureError::TooSlow);
    }
    let size = tree.size();
    let at = tiny_skia::Transform::from_row(
        width as f32 / size.width(),
        0.,
        0.,
        height as f32 / size.height(),
        x as f32,
        y as f32,
    );
    let [w, h] = sides.map(|n| n as u32);
    let mut pixels = tiny_skia::Pixmap::new(w, h).ok_or(PictureError::Damaged)?;
    resvg::render(&tree, at, &mut pixels.as_mut());
    Ok(Pixels { width: w, height: h, rgba: pixels.take_demultiplied() })
}

/// A picture of a design as plain pixels, at most `most` of them. An SVG is drawn, and one that
/// moves stands still. It may take a while, so call this for something that can wait.
pub fn to_draw(bytes: &[u8], wanted: Use, most: u64) -> Result<Pixels, PictureError> {
    if most == 0 {
        return Err(PictureError::NoRoom);
    }
    match ask(Ask::Draw { wanted, most }, bytes)? {
        Done::Pixels(pixels) => Ok(pixels),
        _ => Err(PictureError::Damaged),
    }
}

fn drawn(bytes: &[u8], wanted: Use, most: u64) -> Result<Pixels, PictureError> {
    let tree = open_svg(bytes)?;
    let (width, height) = (f64::from(tree.size().width()), f64::from(tree.size().height()));
    let scale = match wanted {
        // Twice as large as it says, or as a screen shows it.
        Use::Screen => 2f64.max(2048. / width.max(height)),
        // Finer than the paper, so that what is thin stays sharp.
        Use::Print { width: w, height: h } => 2. * (w / width).max(h / height),
    };
    let pixels = draw(&tree, scale, most)?;
    let (width, height) = (pixels.width(), pixels.height());
    Ok(Pixels { width, height, rgba: pixels.take_demultiplied() })
}

/// A picture as it lies under something, turned and at a scale, or only a window onto that. An SVG
/// is drawn as sharp as it is asked for. Where that takes too much, what comes back is smaller, and
/// still all of the window. It may take a while.
pub fn to_lie(bytes: &[u8], lying: Lying) -> Result<Pixels, PictureError> {
    if !lying.is_sound() {
        return Err(PictureError::Damaged);
    }
    match ask(Ask::Lie(lying), bytes)? {
        Done::Pixels(pixels) => Ok(pixels),
        _ => Err(PictureError::Damaged),
    }
}

/// Whether a picture of a design can be shown, and whether it is one that moves.
pub fn look(bytes: &[u8]) -> Result<bool, PictureError> {
    match ask(Ask::Look, bytes)? {
        Done::Moves(moves) => Ok(moves),
        _ => Err(PictureError::Damaged),
    }
}

fn looked(bytes: &[u8], format: ImageFormat) -> Result<bool, PictureError> {
    pixels_of(bytes, format)?;
    if format == ImageFormat::Gif && gif::contents(bytes).is_some_and(|gif| !gif.fits) {
        return Err(PictureError::Damaged);
    }
    Ok(moves(bytes, format))
}

fn fitted(picture: DynamicImage, wanted: Use, most: u64) -> Pixels {
    let (width, height) = (f64::from(picture.width()), f64::from(picture.height()));
    let room = (most as f64 / (width * height)).sqrt();
    let scale = match wanted {
        Use::Screen => room,
        Use::Print { width: w, height: h } => room.min(2. * (w / width).max(h / height)),
    };
    let picture = if scale < 1. {
        let side = |n: f64| ((n * scale) as u32).max(1);
        picture.resize_exact(side(width), side(height), imageops::FilterType::Triangle)
    } else {
        picture
    };
    let picture: RgbaImage = picture.into_rgba8();
    Pixels { width: picture.width(), height: picture.height(), rgba: picture.into_raw() }
}

/// Draws at a scale, or as near to it as there is room for.
fn draw(tree: &usvg::Tree, scale: f64, most: u64) -> Result<tiny_skia::Pixmap, PictureError> {
    let (width, height) = (f64::from(tree.size().width()), f64::from(tree.size().height()));
    if !(width.is_finite() && height.is_finite() && width > 0. && height > 0.) {
        return Err(PictureError::Damaged);
    }
    let room = (ROOM / cost::layers(tree)).min(most as f64);
    // Too small to tell anything.
    if room < 1024. {
        return Err(if most < 1024 { PictureError::NoRoom } else { PictureError::TooSlow });
    }
    let scale = scale.min(SHARPEST / width.max(height)).min((room / width / height).sqrt());
    let side = |n: f64| (n * scale).round().clamp(1., SHARPEST) as u32;
    let (w, h) = (side(width), side(height));
    let mut pixels = tiny_skia::Pixmap::new(w, h).ok_or(PictureError::Damaged)?;
    let fit =
        tiny_skia::Transform::from_scale(w as f32 / tree.size().width(), h as f32 / tree.size().height());
    resvg::render(tree, fit, &mut pixels.as_mut());
    Ok(pixels)
}

/// Room for the pixels of all pictures of a design.
#[derive(Clone, Copy, Debug)]
pub struct Room(u64);

impl Default for Room {
    fn default() -> Self {
        Self(MAX_SHOWN)
    }
}

impl Room {
    /// The most that the next picture may take. The fuller it is, the less, so that many
    /// pictures all find a place, if not at their sharpest.
    pub fn share(self) -> u64 {
        let share = self.0 / 8;
        // Below this it would only be a smudge.
        if share < 16 * 1024 { 0 } else { share }
    }

    pub fn take(&mut self, pixels: u64) {
        self.0 = self.0.saturating_sub(pixels);
    }
}

/// Reads bytes as text: UTF-16 with a byte order mark, UTF-8, and otherwise Latin-1.
fn decode(bytes: &[u8]) -> Cow<'_, str> {
    let utf16 = |unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes[2..].as_chunks::<2>().0.iter().map(|pair| unit(*pair)).collect();
        Cow::Owned(String::from_utf16_lossy(&units))
    };
    if bytes.starts_with(&[0xff, 0xfe]) {
        return utf16(u16::from_le_bytes);
    }
    if bytes.starts_with(&[0xfe, 0xff]) {
        return utf16(u16::from_be_bytes);
    }
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => Cow::Borrowed(text),
        Err(_) => Cow::Owned(bytes.iter().map(|&b| char::from(b)).collect()),
    }
}

/// Draws an SVG out again from its shapes.
fn redraw(bytes: &[u8]) -> Result<Made, PictureError> {
    let tree = open_svg(bytes)?;
    let (width, height) = (f64::from(tree.size().width()), f64::from(tree.size().height()));
    let clean = tree.to_string(&usvg::WriteOptions::default());
    // It has to open again, and to be drawn, wherever the design goes.
    let opens =
        || open_svg(clean.as_bytes()).and_then(|again| draw(&again, 512. / width.max(height), MAX_PIXELS));
    if clean.len() <= LARGE && opens().is_ok() {
        return Ok(Made {
            kind: "image/svg+xml",
            bytes: clean.into_bytes(),
            width,
            height,
            notes: Vec::new(),
        });
    }
    // Too much detail to draw again each time, so it becomes a picture of itself.
    let pixels = draw(&tree, f64::from(LONGEST) / width.max(height), MAX_PIXELS)?;
    let (w, h) = (pixels.width(), pixels.height());
    let png = pixels.encode_png().map_err(|_| PictureError::Damaged)?;
    Ok(Made {
        kind: "image/png",
        bytes: png,
        width: w.into(),
        height: h.into(),
        notes: vec![format!("It is very detailed, so it is kept as a picture of {w} by {h} pixels.")],
    })
}

/// How deeply elements are nested, near enough to refuse what would run out of room.
fn depth(text: &str) -> usize {
    let (mut now, mut most) = (0usize, 0usize);
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        rest = &rest[at + 1..];
        if rest.starts_with('/') {
            now = now.saturating_sub(1);
        } else if !rest.starts_with(['!', '?']) {
            let end = rest.find('>').unwrap_or(rest.len());
            if !rest[..end].ends_with('/') {
                now += 1;
                most = most.max(now);
            }
        }
    }
    most
}

#[cfg(test)]
mod tests {
    use image::{Rgb, RgbImage, Rgba, RgbaImage};

    use super::*;

    /// A copied screen of 32 bits, bottom line first, with alpha left at zero.
    fn copied(width: u32, height: u32, pixels: u32) -> Vec<u8> {
        let mut out = b"BM".to_vec();
        out.extend([0; 12]);
        [40, width, height, 1 | 32 << 16].iter().for_each(|n: &u32| out.extend(n.to_le_bytes()));
        out.resize(14 + 40, 0);
        (0..pixels).for_each(|n| out.extend([200, 90, if n < width { 1 } else { 9 }, 0]));
        out
    }

    #[test]
    fn a_copied_screen_is_kept_as_a_png_and_only_read_when_pasted() {
        let bytes = copied(300, 200, 60_000);
        let made = read(&bytes).unwrap();
        assert!(made.href.starts_with("data:image/png;base64,"), "{}", &made.href[..30]);
        assert_eq!((made.width, made.height), (300., 200.));
        let kept = image::load_from_memory(&embedded(&made.href).unwrap()).unwrap().to_rgba8();
        assert_eq!(
            (kept.get_pixel(0, 0).0, kept.get_pixel(299, 199).0),
            ([9, 90, 200, 255], [1, 90, 200, 255])
        );
        // Not as a file, and not out of a design.
        assert!(!is_picture(&bytes));
        assert_eq!(look(&bytes), Err(PictureError::Unknown));
        // Refused from the header, before anything is made of it.
        let large = read(&copied(40_000, 40_000, 9)).unwrap_err();
        assert_eq!(large, PictureError::Damaged, "it is not even all there");
        assert_eq!(read(&bytes[..bytes.len() - 1]), Err(PictureError::Damaged));
        assert_eq!(read(b"BM"), Err(PictureError::Damaged));
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        encoded(
            &DynamicImage::ImageRgb8(RgbImage::from_pixel(width, height, Rgb([9, 90, 200]))),
            ImageFormat::Png,
        )
    }

    fn encoded(picture: &DynamicImage, format: ImageFormat) -> Vec<u8> {
        let mut out = Vec::new();
        picture.write_to(&mut Cursor::new(&mut out), format).unwrap();
        out
    }

    fn inside(picture: &Picture) -> Vec<u8> {
        STANDARD.decode(picture.href.split_once(";base64,").unwrap().1).unwrap()
    }

    #[test]
    fn every_kind_is_known_by_what_is_in_it_and_keeps_its_proportions() {
        let picture = DynamicImage::ImageRgba8(RgbaImage::from_pixel(300, 100, Rgba([9, 90, 200, 255])));
        for format in [ImageFormat::Png, ImageFormat::Gif, ImageFormat::WebP] {
            let bytes = encoded(&picture, format);
            assert!(is_picture(&bytes), "{format:?}");
            let read = read(&bytes).unwrap();
            assert_eq!((read.width, read.height), (300., 100.), "{format:?}");
            assert_eq!(read.on_canvas(), (300., 100.));
            assert!(nexmap_model::is_embedded_image(&read.href));
        }
        let jpg = encoded(&DynamicImage::ImageRgb8(picture.to_rgb8()), ImageFormat::Jpeg);
        assert!(read(&jpg).unwrap().href.starts_with("data:image/jpeg"));
        assert!(!is_picture(b"name,type\ncore,switch\n") && !is_picture(b"<mxfile/>") && !is_picture(b""));
    }

    #[test]
    fn embedded_bytes_are_read_and_links_are_not() {
        for (text, bytes) in [
            ("", &b""[..]),
            ("YQ==", b"a"),
            ("Y Q", b"a"),
            ("YWI=", b"ab"),
            ("AP+ABwk=", &[0, 255, 128, 7, 9]),
        ] {
            assert_eq!(embedded(&format!("data:image/png;base64,{text}")).as_deref(), Some(bytes));
        }
        let written = "data:image/svg+xml;charset=utf-8,%3Csvg%20a='%'/>";
        assert_eq!(embedded(written).as_deref(), Some(&b"<svg a='%'/>"[..]));
        for other in
            ["data:image/png;base64,not!", "data:text/html;base64,YQ==", "https://example.invalid/a.png"]
        {
            assert_eq!(embedded(other), None, "{other}");
        }
    }

    #[test]
    fn a_large_picture_is_reduced_and_says_so() {
        let read = read(&png(9000, 3000)).unwrap();
        assert_eq!((read.width, read.height), (4096., 1365.));
        assert!(read.notes[0].contains("9000 by 3000"), "{:?}", read.notes);
        let (width, height) = read.on_canvas();
        assert!(width == 1200. && (width / height - 3.).abs() < 0.01);
    }

    #[test]
    fn a_picture_that_would_fill_the_memory_is_refused_before_it_is_unpacked() {
        // Only the size in the header is large.
        let mut bytes = png(10, 10);
        bytes[16..24].copy_from_slice(&[0, 1, 0, 0, 0, 1, 0, 0]);
        assert!(read(&bytes).is_err());
        let error = PictureError::TooLarge { width: 65_536, height: 65_536 };
        assert!(error.to_string().contains("65536 by 65536"));
    }

    #[test]
    fn damaged_pictures_are_refused() {
        let bytes = png(100, 100);
        for end in [9, 20, 40, bytes.len() / 2] {
            assert!(read(&bytes[..end]).is_err(), "{end}");
        }
        assert!(read(b"<svg").is_err());
        assert_eq!(read(b"hello"), Err(PictureError::Unknown));
    }

    #[test]
    fn an_svg_keeps_its_shapes_and_nothing_that_acts() {
        let hostile = r##"<?xml version="1.0"?><!-- a plan --><svg xmlns="http://www.w3.org/2000/svg"
            xmlns:xlink="http://www.w3.org/1999/xlink" width="400" height="200" onload="alert(1)">
            <script>alert(2)</script><style>@import url(https://example.invalid/x.css); rect { fill: url(https://example.invalid/y) }</style>
            <a href="https://example.invalid/"><rect width="50" height="20" fill="#123456" onclick="alert(3)"/></a>
            <image href="https://example.invalid/z.png" width="9" height="9"/>
            <image xlink:href="file:///etc/hostname" width="9" height="9"/>
            <foreignObject width="9" height="9"><iframe src="https://example.invalid/"/></foreignObject>
            <use href="https://example.invalid/s.svg#a"/></svg>"##;
        assert!(is_picture(hostile.as_bytes()));
        let read = read(hostile.as_bytes()).unwrap();
        assert_eq!((read.width, read.height), (400., 200.));
        let text = String::from_utf8(inside(&read)).unwrap();
        assert!(text.contains("<path") || text.contains("<rect"), "{text}");
        for word in
            ["alert", "script", "example.invalid", "file:", "iframe", "onload", "foreignObject", "@import"]
        {
            assert!(!text.contains(word), "{word} in {text}");
        }
    }

    #[test]
    fn an_svg_made_to_exhaust_the_reader_is_refused_in_words() {
        let deep = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" height=\"9\">{}{}</svg>",
            "<g>".repeat(200_000),
            "</g>".repeat(200_000)
        );
        assert!(matches!(read(deep.as_bytes()), Err(PictureError::TooDeep)));
        let fine = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" height=\"9\">{}<rect width=\"4\" height=\"4\"/>{}</svg>",
            "<g opacity=\".9\">".repeat(400),
            "</g>".repeat(400)
        );
        let _ = read(fine.as_bytes());
        let laughs = r#"<!DOCTYPE svg [<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;"><!ENTITY c "&b;&b;&b;&b;&b;&b;&b;&b;"><!ENTITY d "&c;&c;&c;&c;&c;&c;&c;&c;"><!ENTITY e "&d;&d;&d;&d;&d;&d;&d;&d;"><!ENTITY f "&e;&e;&e;&e;&e;&e;&e;&e;"><!ENTITY g "&f;&f;&f;&f;&f;&f;&f;&f;">]><svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><title>&g;&g;&g;&g;</title></svg>"#;
        let _ = read(laughs.as_bytes());
    }
}
