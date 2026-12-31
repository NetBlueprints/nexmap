//! Words in letters that the document's own typefaces lack: how wide they really come out, and
//! how a line reads that has some of them from the right and some from the left.

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock, PoisonError},
};

use unicode_bidi::{BidiClass, bidi_class};

use crate::{
    draw::Text,
    fonts::{self, Font},
    typefaces,
};

/// Makes what follows it stand where it does in a line that is read from the left.
const FROM_LEFT: char = '\u{200e}';

fn is_plain(font: Font, text: &str) -> bool {
    text.is_ascii() || text.chars().all(|c| font.glyph(c).is_some())
}

/// How wide a text is, in the letters it is drawn with.
pub fn width(font: Font, text: &str, size: f64) -> f64 {
    type Widths = HashMap<(Font, String), f64>;
    static WIDTHS: OnceLock<Mutex<Widths>> = OnceLock::new();
    if is_plain(font, text) {
        return fonts::width(font, text, size);
    }
    let widths = WIDTHS.get_or_init(Mutex::default);
    let key = (font, text.to_owned());
    if let Some(known) = widths.lock().unwrap_or_else(PoisonError::into_inner).get(&key) {
        return known * size;
    }
    let parts = typefaces::split(&Text::new(0., 0., 1., text).font(font));
    let wide = parts.iter().map(typefaces::width).sum::<f64>();
    let mut widths = widths.lock().unwrap_or_else(PoisonError::into_inner);
    // Names change while a design is drawn, and the old ones are not worth keeping.
    if widths.len() > 20_000 {
        widths.clear();
    }
    widths.insert(key, wide);
    wide * size
}

/// Cuts a text with an ellipsis so that it fits.
pub fn fit(font: Font, text: &str, size: f64, room: f64) -> String {
    if is_plain(font, text) {
        return fonts::fit(font, text, size, room);
    }
    if width(font, text, size) <= room {
        return text.to_owned();
    }
    let ends: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    let cut = |n: usize| ends.get(n).and_then(|end| text.get(..*end)).unwrap_or_default().trim_end();
    let most = ends.partition_point(|end| {
        let kept = text.get(..*end).unwrap_or_default().trim_end();
        width(font, &format!("{kept}…"), size) <= room
    });
    match cut(most.saturating_sub(1)) {
        "" => String::new(),
        kept => format!("{kept}…"),
    }
}

/// Breaks a text into lines that are no wider than the room.
pub fn wrap(font: Font, text: &str, size: f64, room: f64) -> Vec<String> {
    if is_plain(font, text) {
        fonts::wrap(font, text, size, room)
    } else {
        fonts::wrap_by(text, room, |part| width(font, part, size))
    }
}

/// A line of the sheet is a sentence in English, or a list, with names in it. Where some of them
/// are written from the right, it is read from the left all the same, one name after the other.
/// A name by itself stays as it is.
pub fn in_order(text: String) -> String {
    let class = |wanted: &[BidiClass]| text.chars().any(|c| wanted.contains(&bidi_class(c)));
    if text.is_ascii() || !class(&[BidiClass::R, BidiClass::AL]) || !class(&[BidiClass::L]) {
        return text;
    }
    let mut out = String::from(FROM_LEFT);
    let mut chars = text.chars().filter(|c| *c != FROM_LEFT).peekable();
    while let Some(c) = chars.next() {
        out.push(c);
        // Without this, two names from the right that a comma parts would change places.
        let ends = chars.peek().is_none_or(|next| next.is_whitespace());
        if ends && matches!(c, ',' | ';' | ':' | '.' | '·' | '→' | '…') {
            out.push(FROM_LEFT);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use unicode_bidi::BidiInfo;

    use super::*;

    /// What somebody sees from the left to the right, by the places of some words.
    fn seen(text: &str, words: &[&str]) -> Vec<usize> {
        let read = BidiInfo::new(text, None);
        let all = &read.paragraphs[0];
        let shown = read.reorder_line(all, all.range.clone());
        let turned = |w: &str| w.chars().rev().collect::<String>();
        let at = |w: &&str| shown.find(*w).or_else(|| shown.find(&turned(w))).unwrap();
        let mut order: Vec<usize> = (0..words.len()).collect();
        order.sort_by_key(|i| at(&words[*i]));
        order
    }

    #[test]
    fn names_from_the_right_keep_their_order_in_a_line_from_the_left() {
        let (one, two) = ("خادم الملفات", "قاعدة البيانات");
        for (line, words) in [
            (format!("{one}, {two} and mail"), vec![one, two, "mail"]),
            (format!("{one} · {two} · 3 stop"), vec![one, two, "stop"]),
            (format!("{one}: 4 services, {two}"), vec![one, "services", two]),
            (format!("{one} → {two}, on the switch"), vec![one, two, "switch"]),
        ] {
            let order: Vec<usize> = (0..words.len()).collect();
            assert_ne!(seen(&line, &words), order, "it would be jumbled: {line}");
            let laid = in_order(line.clone());
            assert_eq!(seen(&laid, &words), order, "{line}");
            assert_eq!(in_order(laid.clone()), laid, "only once");
        }
        // A name by itself is read as whoever wrote it reads it.
        for alone in [one, "خادم 01 (الرئيسي)", "file server, mail"] {
            assert_eq!(in_order(alone.into()), alone);
        }
    }

    #[test]
    fn a_name_is_cut_only_where_it_does_not_fit() {
        for name in ["قاعدة البيانات الرئيسية في المكتب", "שרת הקבצים הראשי", "file server"]
        {
            let wide = width(Font::Sans, name, 12.);
            assert_eq!(fit(Font::Sans, name, 12., wide + 0.1), name);
            let cut = fit(Font::Sans, name, 12., wide * 0.6);
            assert!(cut.ends_with('…') && width(Font::Sans, &cut, 12.) <= wide * 0.6, "{cut}");
            assert!(width(Font::Sans, &cut, 12.) > wide * 0.35, "and no more than it must: {cut}");
            let lines = wrap(Font::Sans, name, 12., wide * 0.6);
            assert!(lines.len() > 1 && lines.iter().all(|l| width(Font::Sans, l, 12.) <= wide * 0.6 + 0.1));
        }
        assert_eq!(width(Font::Sans, "\u{200e}a", 12.).round(), width(Font::Sans, "a", 12.).round());
    }
}
