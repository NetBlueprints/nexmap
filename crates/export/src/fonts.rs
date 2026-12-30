//! The document's own typefaces: measuring, cutting down to the letters used, and
//! packing for the web. Letters they lack come from the system's fonts.

use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write as _,
    sync::{Arc, OnceLock},
};

use base64::Engine as _;
use flate2::{Compression, write::ZlibEncoder};
use resvg::usvg::fontdb;
use ttf_parser::{Face, GlyphId};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Font {
    #[default]
    Sans,
    SansSemi,
    Mono,
    MonoMedium,
    MonoSemi,
}

impl Font {
    pub const ALL: [Self; 5] = [Self::Sans, Self::SansSemi, Self::Mono, Self::MonoMedium, Self::MonoSemi];

    pub fn family(self) -> &'static str {
        match self {
            Self::Sans | Self::SansSemi => "Geist",
            _ => "Geist Mono",
        }
    }

    pub fn weight(self) -> u16 {
        match self {
            Self::Sans | Self::Mono => 400,
            Self::MonoMedium => 500,
            Self::SansSemi | Self::MonoSemi => 600,
        }
    }

    /// The name a PDF knows it by.
    pub(crate) fn postscript(self) -> &'static str {
        match self {
            Self::Sans => "Geist-Regular",
            Self::SansSemi => "Geist-SemiBold",
            Self::Mono => "GeistMono-Regular",
            Self::MonoMedium => "GeistMono-Medium",
            Self::MonoSemi => "GeistMono-SemiBold",
        }
    }

    fn data(self) -> &'static [u8] {
        match self {
            Self::Sans => include_bytes!("../../app/assets/fonts/Geist-Regular.ttf"),
            Self::SansSemi => include_bytes!("../../app/assets/fonts/Geist-SemiBold.ttf"),
            Self::Mono => include_bytes!("../../app/assets/fonts/GeistMono-Regular.ttf"),
            Self::MonoMedium => include_bytes!("../../app/assets/fonts/GeistMono-Medium.ttf"),
            Self::MonoSemi => include_bytes!("../../app/assets/fonts/GeistMono-SemiBold.ttf"),
        }
    }

    pub(crate) fn face(self) -> &'static Face<'static> {
        static FACES: OnceLock<[Face; 5]> = OnceLock::new();
        let parse = |font: Font| Face::parse(font.data(), 0).expect("the bundled fonts are sound");
        &FACES.get_or_init(|| Font::ALL.map(parse))[self as usize]
    }

    /// The glyph for a character, or `None` when this face lacks it.
    pub(crate) fn glyph(self, c: char) -> Option<GlyphId> {
        self.face().glyph_index(c)
    }

    fn covers(self, text: &str) -> bool {
        text.chars().all(|c| self.glyph(c).is_some())
    }
}

/// The width of a letter in a 1-unit size.
pub(crate) fn advance(font: Font, c: char) -> f64 {
    let face = font.face();
    match font.glyph(c).and_then(|g| face.glyph_hor_advance(g)) {
        Some(width) => f64::from(width) / f64::from(face.units_per_em()),
        // Another font draws it. Wide scripts take a full square.
        None if u32::from(c) >= 0x1100 => 1.,
        None => 0.62,
    }
}

pub fn width(font: Font, text: &str, size: f64) -> f64 {
    text.chars().map(|c| advance(font, c)).sum::<f64>() * size
}

/// Cuts `text` with an ellipsis so that it fits.
pub fn fit(font: Font, text: &str, size: f64, room: f64) -> String {
    if width(font, text, size) <= room {
        return text.to_owned();
    }
    let mut left = room - advance(font, '…') * size;
    let kept: String = text
        .chars()
        .take_while(|c| {
            left -= advance(font, *c) * size;
            left >= 0.
        })
        .collect();
    if kept.is_empty() { String::new() } else { format!("{}…", kept.trim_end()) }
}

/// Breaks text into lines no wider than `room`. A word that is wider than a line
/// is broken where it must be.
pub(crate) fn wrap(font: Font, text: &str, size: f64, room: f64) -> Vec<String> {
    wrap_by(text, room, |part| width(font, part, size))
}

/// The same with another way to measure.
pub(crate) fn wrap_by(text: &str, room: f64, width: impl Fn(&str) -> f64) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut used = 0.;
    let space = width(" ");
    for word in text.split_whitespace() {
        let wide = width(word);
        if !line.is_empty() && used + space + wide > room {
            lines.push(std::mem::take(&mut line));
            used = 0.;
        }
        if !line.is_empty() {
            line.push(' ');
            used += space;
        }
        if wide <= room {
            line.push_str(word);
            used += wide;
            continue;
        }
        for c in word.chars() {
            let own = width(c.encode_utf8(&mut [0; 4]));
            if !line.is_empty() && used + own > room {
                lines.push(std::mem::take(&mut line));
                used = 0.;
            }
            line.push(c);
            used += own;
        }
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    lines
}

/// The fonts for turning text into pixels or outlines. The system's own are only
/// read when a text needs a letter the bundled ones lack.
pub(crate) fn database(plain: bool) -> Arc<fontdb::Database> {
    static OWN: OnceLock<Arc<fontdb::Database>> = OnceLock::new();
    static ALL: OnceLock<Arc<fontdb::Database>> = OnceLock::new();
    let own = || {
        let mut db = fontdb::Database::new();
        for font in Font::ALL {
            db.load_font_data(font.data().to_vec());
        }
        db.set_sans_serif_family("Geist");
        db.set_monospace_family("Geist Mono");
        db
    };
    if plain {
        OWN.get_or_init(|| Arc::new(own())).clone()
    } else {
        ALL.get_or_init(|| {
            let mut db = own();
            db.load_system_fonts();
            #[cfg(test)]
            db.load_font_data(include_bytes!("../tests/fonts/coloured-shapes.ttf").to_vec());
            Arc::new(db)
        })
        .clone()
    }
}

/// The letters a document uses, per face.
#[derive(Clone, Debug, Default)]
pub(crate) struct Used(BTreeMap<Font, BTreeSet<char>>);

impl Used {
    pub fn add(&mut self, font: Font, text: &str) {
        self.0.entry(font).or_default().extend(text.chars());
    }

    pub fn covered(&self) -> bool {
        self.0.iter().all(|(font, chars)| chars.iter().all(|c| font.covers(c.encode_utf8(&mut [0; 4]))))
    }

    /// `@font-face` rules that carry the letters used, so a file looks the same on
    /// a computer without the fonts.
    pub fn css(&self) -> String {
        let mut out = String::new();
        for (font, chars) in &self.0 {
            let glyphs = chars.iter().filter_map(|c| font.glyph(*c)).map(|g| g.0).collect();
            let data = base64::engine::general_purpose::STANDARD.encode(woff(&subset(*font, &glyphs)));
            out += &format!(
                "@font-face{{font-family:\"{}\";font-weight:{};src:url(data:font/woff;base64,{data}) format(\"woff\")}}",
                font.family(),
                font.weight(),
            );
        }
        out
    }
}

type Table = ([u8; 4], Vec<u8>);

fn u16_at(data: &[u8], at: usize) -> usize {
    data.get(at..at + 2).map_or(0, |b| usize::from(u16::from_be_bytes([b[0], b[1]])))
}

fn u32_at(data: &[u8], at: usize) -> usize {
    data.get(at..at + 4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

/// The face with only these glyphs drawn. Glyph numbers stay the same, so the
/// character map and any PDF text keep working.
fn subset(font: Font, glyphs: &BTreeSet<u16>) -> Vec<Table> {
    const KEEP: [&[u8; 4]; 12] = [
        b"OS/2", b"cmap", b"cvt ", b"fpgm", b"glyf", b"head", b"hhea", b"hmtx", b"loca", b"maxp", b"name",
        b"prep",
    ];
    let data = font.data();
    let mut tables: BTreeMap<[u8; 4], &[u8]> = BTreeMap::new();
    for i in 0..u16_at(data, 4) {
        let entry = 12 + 16 * i;
        let Some(tag) = data.get(entry..entry + 4).and_then(|t| <[u8; 4]>::try_from(t).ok()) else {
            continue;
        };
        let (from, len) = (u32_at(data, entry + 8), u32_at(data, entry + 12));
        if let Some(table) = data.get(from..from + len) {
            tables.insert(tag, table);
        }
    }
    let empty: &[u8] = &[];
    let table = |tag: &[u8; 4]| tables.get(tag).copied().unwrap_or(empty);
    let (loca, glyf) = (table(b"loca"), table(b"glyf"));
    let long = u16_at(table(b"head"), 50) == 1;
    let count = u16_at(table(b"maxp"), 4);
    let offset = |g: usize| if long { u32_at(loca, g * 4) } else { u16_at(loca, g * 2) * 2 };
    let outline = |g: usize| glyf.get(offset(g)..offset(g + 1)).unwrap_or(empty);

    // An accented letter is drawn from other glyphs, which must come along.
    let mut keep: BTreeSet<usize> = glyphs.iter().map(|g| usize::from(*g)).chain([0]).collect();
    let mut waiting: Vec<usize> = keep.iter().copied().collect();
    while let Some(glyph) = waiting.pop() {
        let shape = outline(glyph);
        if u16_at(shape, 0) < 0x8000 {
            continue;
        }
        let mut at = 10;
        loop {
            let (flags, part) = (u16_at(shape, at), u16_at(shape, at + 2));
            if keep.insert(part) {
                waiting.push(part);
            }
            at += 4 + if flags & 1 != 0 { 4 } else { 2 };
            at += match flags & 0xc8 {
                f if f & 0x08 != 0 => 2,
                f if f & 0x40 != 0 => 4,
                f if f & 0x80 != 0 => 8,
                _ => 0,
            };
            if flags & 0x20 == 0 || at >= shape.len() {
                break;
            }
        }
    }
    let (mut new_glyf, mut new_loca) = (Vec::new(), Vec::new());
    for glyph in 0..=count {
        if long {
            new_loca.extend((new_glyf.len() as u32).to_be_bytes());
        } else {
            new_loca.extend(((new_glyf.len() / 2) as u16).to_be_bytes());
        }
        if glyph < count && keep.contains(&glyph) {
            new_glyf.extend(outline(glyph));
            new_glyf.resize(new_glyf.len().next_multiple_of(4), 0);
        }
    }
    let mut out: Vec<Table> = KEEP
        .iter()
        .map(|tag| match *tag {
            b"glyf" => (**tag, std::mem::take(&mut new_glyf)),
            b"loca" => (**tag, std::mem::take(&mut new_loca)),
            _ => (**tag, table(tag).to_vec()),
        })
        .collect();
    // Version 3: no glyph names.
    let mut post = table(b"post").get(..32).unwrap_or(empty).to_vec();
    if let Some(version) = post.get_mut(..4) {
        version.copy_from_slice(&[0, 3, 0, 0]);
    }
    out.push((*b"post", post));
    out.sort_by_key(|t| t.0);
    out
}

fn checksum(data: &[u8]) -> u32 {
    data.chunks(4)
        .map(|c| c.iter().chain([0, 0, 0].iter()).take(4).fold(0u32, |n, b| n << 8 | u32::from(*b)))
        .fold(0, u32::wrapping_add)
}

fn padded(len: usize) -> usize {
    len.next_multiple_of(4)
}

/// A TrueType file for a PDF.
pub(crate) fn truetype(font: Font, glyphs: &BTreeSet<u16>) -> Vec<u8> {
    let tables = subset(font, glyphs);
    let count = tables.len() as u16;
    let steps = count.ilog2() as u16;
    let mut out = vec![0, 1, 0, 0];
    for n in [count, 16 << steps, steps, (count - (1 << steps)) * 16] {
        out.extend(n.to_be_bytes());
    }
    let mut at = 12 + 16 * tables.len();
    for (tag, data) in &tables {
        out.extend(tag);
        for n in [checksum(data), at as u32, data.len() as u32] {
            out.extend(n.to_be_bytes());
        }
        at += padded(data.len());
    }
    for (_, data) in &tables {
        out.extend(data);
        out.resize(padded(out.len()), 0);
    }
    out
}

pub(crate) fn zlib(data: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::new(6));
    // Writing to memory cannot fail.
    let _ = encoder.write_all(data);
    encoder.finish().unwrap_or_default()
}

/// A web font: the same tables, each compressed.
fn woff(tables: &[Table]) -> Vec<u8> {
    let packed: Vec<Vec<u8>> = tables
        .iter()
        .map(|(_, data)| {
            let small = zlib(data);
            if small.len() < data.len() { small } else { data.clone() }
        })
        .collect();
    let directory = 44 + 20 * tables.len();
    let total = directory + packed.iter().map(|p| padded(p.len())).sum::<usize>();
    let unpacked = 12 + 16 * tables.len() + tables.iter().map(|(_, d)| padded(d.len())).sum::<usize>();
    let mut out = b"wOFF".to_vec();
    out.extend(0x0001_0000u32.to_be_bytes());
    out.extend((total as u32).to_be_bytes());
    out.extend((tables.len() as u16).to_be_bytes());
    out.extend([0, 0]);
    out.extend((unpacked as u32).to_be_bytes());
    out.extend([0, 1, 0, 0]);
    out.extend([0; 20]);
    let mut at = directory;
    for ((tag, data), small) in tables.iter().zip(&packed) {
        out.extend(tag);
        for n in [at as u32, small.len() as u32, data.len() as u32, checksum(data)] {
            out.extend(n.to_be_bytes());
        }
        at += padded(small.len());
    }
    for small in &packed {
        out.extend(small);
        out.resize(padded(out.len()), 0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_down_font_still_draws_its_letters_and_nothing_else() {
        let glyphs: BTreeSet<u16> = "aé1".chars().filter_map(|c| Font::Sans.glyph(c)).map(|g| g.0).collect();
        let data = truetype(Font::Sans, &glyphs);
        assert!(data.len() < Font::Sans.data().len() / 4, "{}", data.len());
        let face = Face::parse(&data, 0).unwrap();
        struct Count(usize);
        impl ttf_parser::OutlineBuilder for Count {
            fn move_to(&mut self, _: f32, _: f32) {
                self.0 += 1;
            }
            fn line_to(&mut self, _: f32, _: f32) {}
            fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {}
            fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
            fn close(&mut self) {}
        }
        let contours = |c: char| {
            let mut count = Count(0);
            face.outline_glyph(face.glyph_index(c).unwrap(), &mut count);
            count.0
        };
        // The accent of é is a glyph of its own.
        assert_eq!((contours('a'), contours('é'), contours('z')), (2, 3, 0));
        assert_eq!(face.glyph_hor_advance(face.glyph_index('a').unwrap()), {
            let whole = Font::Sans.face();
            whole.glyph_hor_advance(whole.glyph_index('a').unwrap())
        });
    }

    #[test]
    fn text_is_cut_and_wrapped_to_its_room() {
        let text = "distribution-switch-09 in the north building";
        let cut = fit(Font::Sans, text, 10., 80.);
        assert!(cut.ends_with('…') && width(Font::Sans, &cut, 10.) <= 80.);
        assert_eq!(fit(Font::Sans, "short", 10., 80.), "short");
        let lines = wrap(Font::Sans, &format!("{text} {}", "W".repeat(40)), 10., 80.);
        assert!(lines.len() > 5);
        assert!(lines.iter().all(|l| width(Font::Sans, l, 10.) <= 80.01), "{lines:?}");
        assert_eq!(lines.concat().replace(' ', "").len(), text.replace(' ', "").len() + 40);
        assert_eq!(wrap(Font::Sans, "", 10., 80.), [""]);
    }

    #[test]
    fn every_face_is_found_by_its_family_and_weight() {
        let db = database(true);
        for font in Font::ALL {
            let query = fontdb::Query {
                families: &[fontdb::Family::Name(font.family())],
                weight: fontdb::Weight(font.weight()),
                ..Default::default()
            };
            let found = db.query(&query).and_then(|id| db.face(id)).unwrap();
            assert_eq!(found.post_script_name, font.postscript());
        }
    }
}
