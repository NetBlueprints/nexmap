//! Drawings. They are programs of a kind, so they are looked through before anything is
//! made of them, and only what they look like goes on. Scripts, web content and anything
//! outside the file have no place in that.

use std::{
    borrow::Cow,
    collections::HashMap,
    sync::{
        Arc, LazyLock,
        atomic::{AtomicU64, Ordering},
    },
    thread,
};

use image::RgbaImage;
use resvg::{
    tiny_skia,
    usvg::{self, roxmltree},
};

use crate::{ImageError, LONGEST, MAX_PIXELS, anew, check, raster};

/// The most text in a drawing.
const MAX_TEXT: usize = 8 * 1024 * 1024;
const MAX_DEPTH: usize = 256;
const MAX_ELEMENTS: u32 = 100_000;
/// Elements once everything that is used again has been put where it is used.
const MAX_SPREAD: u64 = 300_000;
/// Reading a drawing follows its nesting down.
const STACK: usize = 64 * 1024 * 1024;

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

/// What comes before the drawing itself: comments and declarations.
struct Start<'a> {
    /// The text from the first element on.
    rest: &'a str,
    /// It defines entities, or could.
    defines: bool,
}

fn start(text: &str) -> Option<Start<'_>> {
    let mut rest = text.trim_start_matches('\u{feff}').trim_start();
    let mut defines = false;
    loop {
        let end = match rest {
            r if r.starts_with("<!--") => "-->",
            r if r.starts_with("<?") => "?>",
            r if r.starts_with("<!") => match (r.find('['), r.find('>')) {
                (Some(open), Some(close)) if open < close => {
                    defines = true;
                    "]"
                }
                _ => ">",
            },
            r => return r.starts_with('<').then_some(Start { rest: r, defines }),
        };
        rest = &rest[rest.find(end)? + end.len()..];
        rest = rest.trim_start().strip_prefix('>').filter(|_| end == "]").unwrap_or(rest).trim_start();
    }
}

pub(crate) fn is_svg(bytes: &[u8]) -> bool {
    let text = decode(bytes.get(..bytes.len().min(64 * 1024)).unwrap_or_default());
    start(&text).is_some_and(|start| {
        let name = start.rest[1..].split(|c: char| c.is_whitespace() || c == '>' || c == '/').next();
        name.is_some_and(|n| n == "svg" || n.ends_with(":svg"))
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

/// Draws a drawing as pixels.
pub(crate) fn draw(bytes: &[u8]) -> Result<(RgbaImage, Vec<String>), ImageError> {
    let bytes = bytes.to_vec();
    thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || redraw(&bytes))
        .map_err(|_| ImageError::Damaged)?
        .join()
        .map_err(|_| ImageError::Damaged)?
}

static FONTS: LazyLock<Arc<usvg::fontdb::Database>> = LazyLock::new(|| {
    let mut fonts = usvg::fontdb::Database::new();
    fonts.load_system_fonts();
    Arc::new(fonts)
});

fn redraw(bytes: &[u8]) -> Result<(RgbaImage, Vec<String>), ImageError> {
    let text = decode(bytes);
    if text.len() > MAX_TEXT || depth(&text) > MAX_DEPTH {
        return Err(ImageError::TooComplicated);
    }
    let start = start(&text).ok_or(ImageError::Damaged)?;
    if start.defines || start.rest.contains("<!ENTITY") {
        return Err(ImageError::Entities);
    }
    // Many programs begin a drawing with a document type, which only names the standard. It
    // goes, and with it any other.
    let options =
        roxmltree::ParsingOptions { allow_dtd: false, nodes_limit: MAX_ELEMENTS * 4, ..Default::default() };
    let document = roxmltree::Document::parse_with_options(start.rest, options).map_err(|why| match why {
        roxmltree::Error::NodesLimitReached => ImageError::TooComplicated,
        _ => ImageError::Damaged,
    })?;
    look_through(&document)?;
    let mut notes = Vec::new();
    if document.descendants().any(is_left_out) {
        notes.push("It has web content or pictures from elsewhere in it. Those are left out.".to_owned());
    }
    let mut settings = usvg::Options { image_href_resolver: resolver(), ..Default::default() };
    if document.descendants().any(|n| n.tag_name().name() == "text") {
        settings.fontdb = FONTS.clone();
    }
    let tree = usvg::Tree::from_xmltree(&document, &settings).map_err(|_| ImageError::Damaged)?;
    if !nexmap_picture::is_fair(&tree) {
        return Err(ImageError::TooComplicated);
    }
    let (width, height) = (tree.size().width(), tree.size().height());
    if !(width.is_finite() && height.is_finite() && width > 0. && height > 0.) {
        return Err(ImageError::Damaged);
    }
    // First the whole page, to find what is on it.
    let whole = page(&tree, [0., 0., width, height], 1024.)?;
    let Some([x, y, w, h]) = anew::content(&whole) else { return Err(ImageError::Empty) };
    // Then that alone, at its full size. A little more, as the edges were only found
    // roughly, and the rest is cut off again.
    let (across, down) = (width / whole.width() as f32, height / whole.height() as f32);
    let left = (x as f32 - 2.).max(0.) * across;
    let top = (y as f32 - 2.).max(0.) * down;
    let right = ((x + w) as f32 + 2.).min(whole.width() as f32) * across;
    let bottom = ((y + h) as f32 + 2.).min(whole.height() as f32) * down;
    let drawn = page(&tree, [left, top, right - left, bottom - top], LONGEST as f32)?;
    Ok((anew::trim(drawn).ok_or(ImageError::Empty)?, notes))
}

/// Whether an element is something that cannot be drawn from the file alone.
fn is_left_out(node: roxmltree::Node) -> bool {
    match node.tag_name().name() {
        "foreignObject" => true,
        "image" => href(node).is_some_and(|href| !href.trim_start().starts_with("data:")),
        _ => false,
    }
}

fn href<'a>(node: roxmltree::Node<'a, '_>) -> Option<&'a str> {
    node.attribute("href").or_else(|| node.attribute(("http://www.w3.org/1999/xlink", "href")))
}

/// Counts what a drawing comes to once everything it uses again, inside something that is
/// used again itself, has been put in place. A few lines can come to billions.
fn look_through(document: &roxmltree::Document) -> Result<(), ImageError> {
    let nodes: Vec<roxmltree::Node> = document.descendants().filter(|n| n.is_element()).collect();
    if nodes.len() > MAX_ELEMENTS as usize {
        return Err(ImageError::TooComplicated);
    }
    let by_id: HashMap<&str, roxmltree::Node> =
        nodes.iter().rev().filter_map(|n| Some((n.attribute("id")?, *n))).collect();
    let mut known: HashMap<roxmltree::NodeId, Option<u64>> = HashMap::with_capacity(nodes.len());
    let total = spread(document.root_element(), &by_id, &mut known, 0);
    if total.is_some_and(|total| total <= MAX_SPREAD) { Ok(()) } else { Err(ImageError::TooComplicated) }
}

/// The elements in one, all it refers to included. `None` for one that comes back to
/// itself, or goes too deep.
fn spread<'a, 'i>(
    node: roxmltree::Node<'a, 'i>,
    by_id: &HashMap<&'a str, roxmltree::Node<'a, 'i>>,
    known: &mut HashMap<roxmltree::NodeId, Option<u64>>,
    deep: usize,
) -> Option<u64> {
    if let Some(found) = known.get(&node.id()) {
        return *found;
    }
    if deep > 4 * MAX_DEPTH {
        return None;
    }
    // What is found again while it is being counted refers to itself.
    known.insert(node.id(), None);
    let mut total = 1u64;
    for child in node.children().filter(|n| n.is_element()) {
        total = total.saturating_add(spread(child, by_id, known, deep + 1)?);
    }
    let mut refers = |id: &str| -> Option<()> {
        if let Some(target) = by_id.get(id) {
            total = total.saturating_add(spread(*target, by_id, known, deep + 1)?);
        }
        Some(())
    };
    // A link leads somewhere, and draws nothing.
    let link = Some(node).filter(|n| n.tag_name().name() != "a");
    if let Some(id) = link.and_then(href).and_then(|h| h.trim().strip_prefix('#')) {
        refers(id)?;
    }
    for attribute in node.attributes() {
        let mut rest = attribute.value();
        while let Some(at) = rest.find("url(") {
            rest = &rest[at + 4..];
            let end = rest.find(')').unwrap_or(rest.len());
            if let Some(id) = rest[..end].trim_matches(['"', '\'', ' ']).strip_prefix('#') {
                refers(id)?;
            }
        }
    }
    known.insert(node.id(), Some(total));
    Some(total)
}

/// Finds the pictures inside a drawing. They are looked at like any other, and drawings
/// inside drawings are left out, as is all that is outside the file.
fn resolver() -> usvg::ImageHrefResolver<'static> {
    let seen = AtomicU64::new(0);
    usvg::ImageHrefResolver {
        resolve_data: Box::new(move |_, data, _| {
            let kind = check::kind(&data)?;
            let pixels = check::sides(check::size(&data, kind)?).ok()?;
            // One picture may be shown many times over, and is read again for each.
            if seen.fetch_add(pixels, Ordering::Relaxed) + pixels > MAX_PIXELS {
                return None;
            }
            let picture = raster::decode(&data, kind).ok()?;
            let mut out = Vec::new();
            picture.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).ok()?;
            Some(usvg::ImageKind::PNG(Arc::new(out)))
        }),
        resolve_string: Box::new(|_, _| None),
    }
}

/// A part of a drawing as pixels, its longest side as asked.
fn page(tree: &usvg::Tree, [x, y, w, h]: [f32; 4], longest: f32) -> Result<RgbaImage, ImageError> {
    let scale = longest / w.max(h);
    if !(scale.is_finite() && scale > 0.) {
        return Err(ImageError::Damaged);
    }
    let side = |n: f32| (n * scale).round().clamp(1., longest) as u32;
    let mut pixels = tiny_skia::Pixmap::new(side(w), side(h)).ok_or(ImageError::Damaged)?;
    let at = tiny_skia::Transform::from_translate(-x, -y).post_scale(scale, scale);
    resvg::render(tree, at, &mut pixels.as_mut());
    let (width, height) = (pixels.width(), pixels.height());
    let plain = pixels.pixels().iter().flat_map(|p| {
        let p = p.demultiply();
        [p.red(), p.green(), p.blue(), p.alpha()]
    });
    RgbaImage::from_raw(width, height, plain.collect()).ok_or(ImageError::Damaged)
}
