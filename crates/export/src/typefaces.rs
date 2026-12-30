//! Text with letters that the bundled fonts lack.
//!
//! One name can hold several scripts, and no font has them all. So a text is cut into pieces
//! that are each in one typeface that has every letter of it, put in the order they are read
//! in, and set side by side. Left to itself, the reader of drawings looks for one font after
//! another for the whole text, and gives up at the first letter nobody has.

use std::{
    collections::HashMap,
    ops::Range,
    sync::{Arc, Mutex, OnceLock, PoisonError},
};

use resvg::usvg::{self, fontdb};
use unicode_bidi::BidiInfo;
use unicode_segmentation::UnicodeSegmentation as _;

use crate::{
    draw::{Anchor, Drawing, Item, Text},
    fonts::{self, Font},
    raster, svg,
};

/// Letters that say how others are joined or shown, and are not seen themselves.
fn is_unseen(c: char) -> bool {
    matches!(u32::from(c), 0xad | 0x200b..=0x200f | 0x202a..=0x202e | 0x2060..=0x206f | 0xfe00..=0xfe0f | 0xe0000..=0xe0fff)
}

fn is_emoji(c: char) -> bool {
    matches!(u32::from(c), 0x2600..=0x27bf | 0x1f000..=0x1faff)
}

/// Whether a typeface has a letter.
fn has(db: &fontdb::Database, face: fontdb::ID, c: char) -> bool {
    let there = db.with_face_data(face, |data, index| {
        let face = ttf_parser::Face::parse(data, index).ok()?;
        face.glyph_index(c)
    });
    there.flatten().is_some()
}

/// A font that claims every letter there is and draws a box for each. macOS has one.
fn is_last_resort(family: &str) -> bool {
    family.to_lowercase().replace([' ', '.', '-'], "").starts_with("lastresort")
}

/// The languages that share letters and draw them differently, each with fonts of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Tongue {
    Japanese,
    Korean,
    /// As in mainland China.
    Simplified,
    /// As in Taiwan and Hong Kong.
    Traditional,
    Other,
}

impl Tongue {
    /// The language that a text is in, by letters that no other has. Without any of those it
    /// is that of the system, and otherwise Chinese, as most such texts are.
    fn of(text: &str, system: Option<&str>) -> Self {
        let mut shared = false;
        for c in text.chars().map(u32::from) {
            match c {
                0x3040..=0x30ff | 0x31f0..=0x31ff | 0xff66..=0xff9d => return Self::Japanese,
                0x1100..=0x11ff | 0x3130..=0x318f | 0xac00..=0xd7af => return Self::Korean,
                0x3100..=0x312f | 0x31a0..=0x31bf => return Self::Traditional,
                0x2e80..=0x9fff | 0xf900..=0xfaff | 0xff00..=0xffef | 0x20000..=0x3ffff => shared = true,
                _ => {}
            }
        }
        if !shared {
            return Self::Other;
        }
        let system = system.unwrap_or_default().to_lowercase().replace('_', "-");
        match system.split(['-', '.']).next() {
            Some("ja") => Self::Japanese,
            Some("ko") => Self::Korean,
            Some("zh") if ["tw", "hk", "mo", "hant"].iter().any(|t| system.contains(t)) => Self::Traditional,
            _ => Self::Simplified,
        }
    }

    /// What systems themselves show this language in, the best first.
    fn fonts(self) -> &'static [&'static str] {
        match self {
            Self::Japanese => &[
                "Yu Gothic UI",
                "Hiragino Sans",
                "Noto Sans CJK JP",
                "Noto Sans JP",
                "Meiryo UI",
                "Meiryo",
                "Yu Gothic",
                "Source Han Sans JP",
                "Source Han Sans",
                "IPAexGothic",
                "MS PGothic",
            ],
            Self::Korean => &[
                "Malgun Gothic",
                "Apple SD Gothic Neo",
                "Noto Sans CJK KR",
                "Noto Sans KR",
                "Source Han Sans KR",
                "NanumGothic",
            ],
            Self::Simplified => &[
                "Microsoft YaHei UI",
                "PingFang SC",
                "Noto Sans CJK SC",
                "Noto Sans SC",
                "Microsoft YaHei",
                "Source Han Sans SC",
                "WenQuanYi Micro Hei",
            ],
            Self::Traditional => &[
                "Microsoft JhengHei UI",
                "PingFang TC",
                "Noto Sans CJK TC",
                "Noto Sans TC",
                "Microsoft JhengHei",
                "Source Han Sans TC",
            ],
            Self::Other => &["Segoe UI", "Leelawadee UI", "Nirmala UI", "Ebrima", "Gadugi"],
        }
    }
}

fn system_language() -> Option<&'static str> {
    static KNOWN: OnceLock<Option<String>> = OnceLock::new();
    KNOWN.get_or_init(sys_locale::get_locale).as_deref()
}

/// How well a family suits a language by its name: the lowest is best.
fn suits(name: &str, tongue: Tongue) -> (usize, bool, bool) {
    let known = tongue.fonts().iter().position(|f| f.eq_ignore_ascii_case(name));
    // Strokes with feet are thin on a small label.
    let feet = ["Serif", "Ming", "Mincho", "Song", "SimSun", "Batang", "Gungsuh", "Kai"];
    let has_feet = feet.iter().any(|w| name.contains(w)) && !name.contains("Sans");
    (known.unwrap_or(usize::MAX), has_feet, !name.contains("Sans"))
}

/// The typeface of the system that suits a letter best, found once for each letter.
fn choose(c: char, font: Font, tongue: Tongue) -> Option<fontdb::ID> {
    type Chosen = HashMap<(char, u16, Tongue), Option<fontdb::ID>>;
    static CHOSEN: OnceLock<Mutex<Chosen>> = OnceLock::new();
    let chosen = CHOSEN.get_or_init(Mutex::default);
    let known =
        chosen.lock().unwrap_or_else(PoisonError::into_inner).get(&(c, font.weight(), tongue)).copied();
    if let Some(known) = known {
        return known;
    }
    let db = fonts::database(false);
    let rank = |face: &fontdb::FaceInfo| {
        let name = family(face);
        (
            // Fonts whose name begins with a dot are for the system's own use.
            name.starts_with('.'),
            // Neither a letter in the style of an emoji, nor the other way round.
            name.contains("Emoji") != is_emoji(c),
            face.style != fontdb::Style::Normal,
            suits(name, tongue),
            face.monospaced,
            face.stretch != fontdb::Stretch::Normal,
            // Variants for special uses have longer names than the family itself.
            name.len(),
            face.weight.0.abs_diff(font.weight()),
            name.to_owned(),
        )
    };
    let found = db
        .faces()
        .filter(|face| !is_last_resort(family(face)) && has(&db, face.id, c))
        .min_by_key(|face| rank(face));
    let found = found.map(|face| face.id);
    chosen.lock().unwrap_or_else(PoisonError::into_inner).insert((c, font.weight(), tongue), found);
    found
}

/// The name of the family, in English where it has one.
fn family(face: &fontdb::FaceInfo) -> &str {
    let english = face.families.iter().find(|f| f.1 == fontdb::Language::English_UnitedStates);
    english.or(face.families.first()).map_or("", |f| f.0.as_str())
}

/// One stretch of a text, all of it in the same typeface. `None` is the text's own.
#[derive(Clone, Debug, PartialEq)]
struct Piece {
    range: Range<usize>,
    face: Option<fontdb::ID>,
}

/// Cuts a stretch into pieces of one typeface each, as it is written. A letter that joins
/// the one before it stays with it.
fn pieces(text: &str, stretch: Range<usize>, font: Font) -> Vec<Piece> {
    let db = fonts::database(false);
    let mut out: Vec<Piece> = Vec::new();
    let tongue = Tongue::of(text, system_language());
    let whole = text.get(stretch.clone()).unwrap_or_default();
    for (at, cluster) in whole.grapheme_indices(true) {
        let seen = || cluster.chars().filter(|c| !is_unseen(*c));
        let all = |face: fontdb::ID| seen().all(|c| has(&db, face, c));
        let before = out.last().and_then(|p| p.face);
        let face = if seen().all(|c| font.glyph(c).is_some()) {
            None
        } else if let Some(before) = before.filter(|face| all(*face)) {
            Some(before)
        } else {
            seen().find(|c| font.glyph(*c).is_none()).and_then(|c| choose(c, font, tongue))
        };
        let from = stretch.start + at;
        match out.last_mut().filter(|last| last.face == face) {
            Some(last) => last.range.end = from + cluster.len(),
            None => out.push(Piece { range: from..from + cluster.len(), face }),
        }
    }
    out
}

/// The text of a piece, as it is to be set. Read from the right, brackets and the like that
/// stand alone would come out as if they were read from the left.
fn set(text: &str, from_right: bool) -> String {
    // What says how a line is read has done its work by now, and is nothing to be seen.
    let told = |c: &char| matches!(u32::from(*c), 0xfe00..=0xfe0f | 0x200e | 0x200f | 0x2066..=0x2069);
    let shown: String = text.chars().filter(|c| !told(c)).collect();
    if !from_right || text.chars().any(char::is_alphanumeric) {
        return shown;
    }
    let turned = |c: char| match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        '«' => '»',
        '»' => '«',
        other => other,
    };
    // Several signs that make one letter stay together, as in the picture of a family.
    shown.graphemes(true).rev().flat_map(|letter| letter.chars().map(turned)).collect()
}

/// Whether the letters of a family are coloured shapes laid over each other, as the emoji of
/// Windows are. They have shades and cut-outs that plain outlines cannot show.
pub(crate) fn in_shapes(family: &str) -> bool {
    let db = fonts::database(false);
    let face = db.faces().find(|face| self::family(face) == family).map(|face| face.id);
    let tables = face.and_then(|id| {
        db.with_face_data(id, |data, index| {
            let face = ttf_parser::Face::parse(data, index).ok()?;
            Some(face.tables().colr.is_some() || face.tables().svg.is_some())
        })
    });
    tables.flatten().unwrap_or(false)
}

/// How wide a text comes out that is in one typeface.
pub(crate) fn width(text: &Text) -> f64 {
    type Widths = HashMap<(Font, Option<Arc<str>>, String), f64>;
    static WIDTHS: OnceLock<Mutex<Widths>> = OnceLock::new();
    if text.family.is_none() {
        return text.width();
    }
    let spaces = text.tracking * text.text.chars().count() as f64;
    let key = (text.font, text.family.clone(), text.text.clone());
    let widths = WIDTHS.get_or_init(Mutex::default);
    if let Some(known) = widths.lock().unwrap_or_else(PoisonError::into_inner).get(&key) {
        return known * text.size + spaces;
    }
    const SIZE: f64 = 100.;
    let mut alone =
        Drawing { view: nexmap_model::Rect { x: 0., y: 0., width: 1., height: 1. }, ..Drawing::default() };
    alone.items.push(Item::Text(Text {
        family: text.family.clone(),
        ..Text::new(0., 0., SIZE, &text.text).font(text.font)
    }));
    let wide = usvg::Tree::from_str(&svg::write(&alone, svg::Fonts::Named), &raster::options(false))
        .ok()
        .and_then(|tree| set_width(tree.root()))
        .unwrap_or_else(|| fonts::width(text.font, &text.text, SIZE))
        / SIZE;
    let mut widths = widths.lock().unwrap_or_else(PoisonError::into_inner);
    // Names change while a design is drawn, and the old ones are not worth keeping.
    if widths.len() > 20_000 {
        widths.clear();
    }
    widths.insert(key, wide);
    wide * text.size + spaces
}

fn set_width(group: &usvg::Group) -> Option<f64> {
    group.children().iter().find_map(|node| match node {
        usvg::Node::Text(text) => Some(f64::from(text.bounding_box().width())),
        usvg::Node::Group(group) => set_width(group),
        _ => None,
    })
}

/// The same text as one or more, side by side, each with letters of one typeface.
pub(crate) fn split(text: &Text) -> Vec<Text> {
    if text.family.is_some() || text.text.chars().all(|c| text.font.glyph(c).is_some()) {
        return vec![text.clone()];
    }
    let db = fonts::database(false);
    let mut parts: Vec<Text> = Vec::new();
    let read = BidiInfo::new(&text.text, None);
    for paragraph in &read.paragraphs {
        let (levels, stretches) = read.visual_runs(paragraph, paragraph.range.clone());
        for stretch in stretches {
            let from_right = levels.get(stretch.start).is_some_and(|level| level.is_rtl());
            let mut own = pieces(&text.text, stretch, text.font);
            if from_right {
                own.reverse();
            }
            parts.extend(own.into_iter().map(|piece| Text {
                text: set(text.text.get(piece.range).unwrap_or_default(), from_right),
                family: piece.face.and_then(|id| db.face(id)).map(|face| family(face).into()),
                anchor: Anchor::Start,
                ..text.clone()
            }));
        }
    }
    parts.retain(|part| !part.text.is_empty());
    let wide: Vec<f64> = parts.iter().map(width).collect();
    let mut x = match text.anchor {
        Anchor::Start => text.at.x,
        Anchor::Middle => text.at.x - wide.iter().sum::<f64>() / 2.,
        Anchor::End => text.at.x - wide.iter().sum::<f64>(),
    };
    for (part, wide) in parts.iter_mut().zip(wide) {
        part.at.x = x;
        x += wide;
    }
    parts
}

/// Splits every text of a drawing that needs it.
pub(crate) fn split_all(items: Vec<Item>) -> Vec<Item> {
    let split_one = |item: Item| match item {
        Item::Text(text) => split(&text).into_iter().map(Item::Text).collect(),
        Item::Group(mut group) => {
            group.items = split_all(std::mem::take(&mut group.items));
            vec![Item::Group(group)]
        }
        other => vec![other],
    };
    items.into_iter().flat_map(split_one).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_font_of_boxes_is_never_chosen() {
        for name in ["LastResort", ".LastResort", "Last Resort", "Last Resort High-Efficiency"] {
            assert!(super::is_last_resort(name), "{name}");
        }
        assert!(!super::is_last_resort("Arial Hebrew"));
    }

    use super::*;

    const MIXED: [&str; 7] = [
        "🖨️ 日本語 プリンター",
        "خادم قاعدة البيانات 01 (الرئيسي)",
        "שרת-01 mixed abc",
        "मुख्य सर्वर เครื่องพิมพ์ AP",
        "👨‍👩‍👧 ครอบครัว & सर्वर",
        "日本 🧿\u{10fffd} हिन्दी",
        "plain",
    ];

    /// What Windows has, and what it shows each language in itself.
    #[test]
    fn a_language_is_set_in_what_the_system_shows_it_in() {
        let windows = [
            "SimSun",
            "NSimSun",
            "MS Gothic",
            "MS PGothic",
            "Yu Gothic",
            "Yu Gothic UI",
            "Yu Mincho",
            "Meiryo",
            "Malgun Gothic",
            "Microsoft YaHei",
            "Microsoft YaHei UI",
            "Microsoft JhengHei UI",
            "MingLiU-ExtB",
            "Microsoft Sans Serif",
            "Segoe UI",
        ];
        let best = |text: &str, system: &str| {
            let tongue = Tongue::of(text, Some(system));
            *windows.iter().min_by_key(|name| (suits(name, tongue), name.len())).unwrap()
        };
        for (text, system, wanted) in [
            ("会議室のプリンター", "en-US", "Yu Gothic UI"),
            ("会議室", "ja-JP", "Yu Gothic UI"),
            ("会议室", "en-US", "Microsoft YaHei UI"),
            ("會議室", "zh_TW.UTF-8", "Microsoft JhengHei UI"),
            ("회의실 會議室", "de-DE", "Malgun Gothic"),
            ("חדר ישיבות", "en-US", "Segoe UI"),
        ] {
            assert_eq!(best(text, system), wanted, "{text}");
        }
        // Without any of those, letters without feet all the same.
        let rest = ["Song", "SomeMincho", "A Font With A Very Long Name"];
        let plain = rest.iter().min_by_key(|name| (suits(name, Tongue::Japanese), name.len()));
        assert_eq!(plain, Some(&"A Font With A Very Long Name"));
    }

    /// Every letter that some font has is in a piece whose font has it.
    #[test]
    fn a_letter_nobody_has_leaves_the_others_as_they_are() {
        let db = fonts::database(false);
        for text in MIXED {
            for piece in pieces(text, 0..text.len(), Font::SansSemi) {
                for c in text[piece.range.clone()].chars().filter(|c| !is_unseen(*c)) {
                    let there = match piece.face {
                        Some(face) => has(&db, face, c),
                        None => Font::SansSemi.glyph(c).is_some(),
                    };
                    let real = |face: &fontdb::FaceInfo| !is_last_resort(family(face));
                    let known = db.faces().any(|face| real(face) && has(&db, face.id, c));
                    assert!(there || !known, "{c:?} of {text:?} in {piece:?}");
                }
            }
        }
    }

    #[test]
    fn the_pieces_stand_side_by_side_and_lose_nothing() {
        for text in MIXED {
            for anchor in [Anchor::Start, Anchor::Middle, Anchor::End] {
                let whole = Text::new(500., 0., 10., text).anchor(anchor);
                let parts = split(&whole);
                let count = |t: &str| t.chars().filter(|c| !is_unseen(*c)).count();
                assert_eq!(parts.iter().map(|p| count(&p.text)).sum::<usize>(), count(text), "{text}");
                for pair in parts.windows(2) {
                    let gap = pair[1].at.x - (pair[0].at.x + width(&pair[0]));
                    assert!(gap.abs() < 0.01, "{text}: {gap}");
                }
                let (from, last) = (parts[0].at.x, parts.last().unwrap());
                let to = last.at.x + width(last);
                let at = match anchor {
                    Anchor::Start => from,
                    Anchor::Middle => f64::midpoint(from, to),
                    Anchor::End => to,
                };
                if parts.len() > 1 {
                    assert!((at - 500.).abs() < 0.01, "{text}: {from} to {to}");
                }
            }
        }
    }

    #[test]
    fn what_is_read_from_the_right_is_put_in_that_order() {
        let parts = split(&Text::new(0., 0., 10., "AP אבג דהו"));
        assert!(parts[0].text.starts_with("AP"), "{parts:?}");
        assert_eq!(set(" (", true), ") ");
        assert_eq!(set(" (", false), " (");
        assert_eq!(set("👨‍👩‍👧 ", true), " 👨‍👩‍👧");
    }
}
