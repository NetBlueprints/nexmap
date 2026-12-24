//! Text from a file made safe to sit in a device's configuration.
//!
//! A configuration is a list of commands, so a name that smuggles in a line break
//! is not untidy: it is another command. Everything here is an allow-list. What is
//! not a letter, a digit or one of a few harmless marks never reaches the output:
//! no breaks, quotes, backslashes, `$`, `;`, `#`, `!`, `[` or `{`, and no `?`,
//! which asks for help even in the middle of a pasted line.

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// The most of a value that is looked at. Names are short; more is noise.
const LONGEST: usize = 2000;

/// Accented letters become plain ones: "Zürich" to "Zurich".
fn plain(text: &str) -> impl Iterator<Item = char> {
    text.chars().take(LONGEST).nfkd().filter(|c| !is_combining_mark(*c))
}

/// Keeps the characters `keep` accepts and turns each run of others into `gap`.
fn only(text: &str, keep: impl Fn(char) -> bool, gap: char) -> String {
    let mut out = String::new();
    for c in plain(text) {
        if keep(c) {
            out.push(c);
        } else if !out.ends_with(gap) {
            out.push(gap);
        }
    }
    out
}

/// The first `max` characters. The text is ASCII by now.
fn cut(text: &str, max: usize) -> &str {
    text.get(..max).unwrap_or(text)
}

/// Descriptions and comments: one line, harmless marks only.
pub(super) fn text(value: &str, max: usize) -> String {
    let kept = only(value, |c| c.is_ascii_alphanumeric() || " ._:/()+,-".contains(c), ' ');
    let mut out = String::new();
    for c in kept.trim().chars() {
        if !(c == ' ' && out.ends_with(' ')) {
            out.push(c);
        }
    }
    cut(&out, max).trim().to_owned()
}

/// A host name: letters, digits and hyphens, starting with a letter. Empty when
/// nothing usable is left.
pub(super) fn hostname(value: &str, max: usize) -> String {
    let kept = only(value, |c| c.is_ascii_alphanumeric(), '-');
    let from = kept.trim_start_matches(|c: char| !c.is_ascii_alphabetic());
    cut(from, max).trim_end_matches('-').to_owned()
}

/// A VLAN's name: one word of letters, digits, `_` and `-`.
pub(super) fn vlan_name(value: &str, max: usize) -> String {
    let kept = only(value.trim(), |c| c.is_ascii_alphanumeric() || c == '_' || c == '-', '-');
    cut(kept.trim_start_matches('-'), max).trim_end_matches('-').to_owned()
}

/// A port's name as one word. Whether a platform knows it is for the platform.
pub(super) fn port_name(value: &str) -> String {
    plain(value).filter(|c| c.is_ascii_alphanumeric() || "/.:_-".contains(*c)).take(40).collect()
}

/// The last gate: a line leaves as one line of printable ASCII, even if something
/// before this forgot its part.
pub(super) fn one_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    for c in line.chars() {
        match c {
            '?' => {}
            ' '..='~' => out.push(c),
            _ if out.ends_with(' ') => {}
            _ => out.push(' '),
        }
    }
    out
}

/// The stem of a file: no path, and nothing any system objects to.
pub(super) fn file_stem(value: &str) -> String {
    let kept = only(value, |c| c.is_ascii_alphanumeric() || c == '_' || c == '-', '-');
    let stem = cut(kept.trim_start_matches('-'), 60).trim_end_matches('-').to_owned();
    if stem.is_empty() { "device".into() } else { stem }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_names_stay_readable() {
        assert_eq!(text("to core-sw Gi1/0/1 (uplink)", 120), "to core-sw Gi1/0/1 (uplink)");
        assert_eq!(hostname("Zürich core_sw.1", 63), "Zurich-core-sw-1");
        assert_eq!(hostname("10 Main St", 63), "Main-St");
        assert_eq!(hostname("東京", 63), "");
        assert_eq!(vlan_name("Guest Wi-Fi", 32), "Guest-Wi-Fi");
    }

    #[test]
    fn quotes_breaks_and_shell_marks_go() {
        assert_eq!(text("a\"b\\c\nd;e$f?g", 120), "a b c d e f g");
        assert_eq!(one_line("a\r\nb\u{85}\u{0}c?"), "a b c");
    }
}
