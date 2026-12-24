//! Turning untrusted bytes and strings into something safe to store and show.

use std::borrow::Cow;

use crate::limits;

/// Compiles a pattern once. Patterns are constants, and the engine runs in time
/// linear in the text, so no input can make one slow.
macro_rules! pattern {
    ($($name:ident = $pattern:expr;)*) => {
        $(static $name: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| regex::Regex::new($pattern).expect("a valid built-in pattern"));)*

        /// Patterns are compiled on first use, so a bad one would only show up then.
        #[cfg(test)]
        #[test]
        fn every_pattern_compiles() {
            $(std::sync::LazyLock::force(&$name);)*
        }
    };
}
pub(crate) use pattern;

/// Reads bytes as text: UTF-16 with a byte order mark, UTF-8, and otherwise
/// Latin-1, which is what older spreadsheets write.
pub(crate) fn decode(bytes: &[u8]) -> Cow<'_, str> {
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

/// The first `max` characters.
pub(crate) fn clip(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    text.char_indices().nth(max).map_or(text, |(end, _)| &text[..end])
}

/// One line, trimmed, without control characters, at most `max` characters.
pub(crate) fn tidy(text: &str, max: usize) -> String {
    let mut out = String::new();
    // Clipping first keeps the work small; runs of blanks may shorten it further.
    for word in clip(text.trim(), max * 4).split(|c: char| c.is_whitespace() || c.is_control()) {
        if !word.is_empty() {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(word);
        }
    }
    clip(&out, max).trim_end().to_owned()
}

/// A short field, or `None` when it is blank.
pub(crate) fn short(text: &str) -> Option<String> {
    Some(tidy(text, limits::MAX_NAME)).filter(|t| !t.is_empty())
}

/// Longer text that may hold line breaks, or `None` when it is blank.
pub(crate) fn long(text: &str) -> Option<String> {
    let clean: String = clip(text.trim(), limits::MAX_TEXT)
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect();
    Some(clean).filter(|t| !t.is_empty())
}

/// Equal when upper and lower case do not matter.
pub(crate) fn same_text(a: &str, b: &str) -> bool {
    fold(a.trim()).eq(fold(b.trim()))
}

/// Whether `text` begins with `start` when case does not matter.
pub(crate) fn starts_like(text: &str, start: &str) -> bool {
    let mut text = fold(text);
    fold(start).all(|c| text.next() == Some(c))
}

fn fold(text: &str) -> impl Iterator<Item = char> {
    text.chars().flat_map(char::to_lowercase)
}

/// `1 link`, `2 links`, `5,000 links`.
pub(crate) fn count(n: usize, one: &str, many: &str) -> String {
    format!("{} {}", thousands(n), if n == 1 { one } else { many })
}

pub(crate) fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// Things worth telling the person, with a cap so that a file of a million bad
/// rows does not produce a million messages.
#[derive(Clone, Debug, Default)]
pub(crate) struct Notes {
    lines: Vec<String>,
    more: usize,
}

impl Notes {
    pub fn add(&mut self, line: impl Into<String>) {
        if self.lines.len() < limits::MAX_NOTES {
            self.lines.push(line.into());
        } else {
            self.more += 1;
        }
    }

    pub fn into_lines(mut self) -> Vec<String> {
        if self.more > 0 {
            self.lines.push(format!("There are {} more like these.", thousands(self.more)));
        }
        self.lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_read_in_the_encodings_spreadsheets_use() {
        assert_eq!(decode(b"\xef\xbb\xbfname"), "name");
        assert_eq!(decode(b"\xff\xfea\0b\0"), "ab");
        assert_eq!(decode(b"\xfe\xff\0a\0b\0"), "ab");
        assert_eq!(decode(b"caf\xe9"), "caf\u{e9}");
    }

    #[test]
    fn clipping_never_splits_a_character() {
        assert_eq!(clip("h\u{e9}llo", 2), "h\u{e9}");
        assert_eq!(clip("abc", 9), "abc");
        assert_eq!(tidy("  a\t\u{0}b  c ", 10), "a b c");
        assert_eq!(tidy(&"x ".repeat(1000), 5), "x x x");
    }

    #[test]
    fn case_is_ignored_when_comparing() {
        assert!(same_text(" \u{c9}dge ", "\u{e9}DGE"));
        assert!(starts_like("C9300-48P", "c9300"));
        assert!(!starts_like("C93", "c9300"));
    }

    #[test]
    fn notes_are_counted_past_the_cap() {
        let mut notes = Notes::default();
        for i in 0..limits::MAX_NOTES + 1500 {
            notes.add(format!("row {i}"));
        }
        let lines = notes.into_lines();
        assert_eq!(lines.len(), limits::MAX_NOTES + 1);
        assert_eq!(lines.last().unwrap(), "There are 1,500 more like these.");
    }
}
