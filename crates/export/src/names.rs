//! Text from a file made fit to show, and file names that work everywhere.

use unicode_normalization::UnicodeNormalization;

/// The longest file name stem, in bytes. Every common file system takes 255
/// for the whole name, and this leaves room for a suffix.
const MAX_STEM: usize = 120;

/// Characters that are never drawn: control codes, and marks that reorder or
/// hide the text around them, so a name cannot pretend to be another.
fn is_invisible(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffc}' | '\u{fffe}' | '\u{ffff}'
            | '\u{e0000}'..='\u{e007f}')
}

/// One line of plain text, at most `max` characters: line breaks become spaces
/// and invisible characters go.
pub(crate) fn line(text: &str, max: usize) -> String {
    let mut out = String::with_capacity(text.len().min(max * 4));
    let mut count = 0;
    let mut gap = false;
    // A name of only invisible characters must not take long to read past.
    for c in text.chars().take(max.saturating_mul(8)) {
        if c.is_whitespace() {
            gap = count > 0;
        } else if !is_invisible(c) {
            if count + usize::from(gap) >= max {
                break;
            }
            if std::mem::take(&mut gap) {
                out.push(' ');
                count += 1;
            }
            out.push(c);
            count += 1;
        }
    }
    out
}

/// As [`line`], with an ellipsis when something was cut.
pub(crate) fn short(text: &str, max: usize) -> String {
    let whole = line(text, max + 1);
    if whole.chars().count() <= max {
        return whole;
    }
    let mut out: String = whole.chars().take(max.saturating_sub(1)).collect();
    out.truncate(out.trim_end().len());
    out.push('…');
    out
}

pub(crate) fn filled(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|t| !t.is_empty())
}

/// "1 device", "2 devices".
pub(crate) fn plural(count: usize, word: &str) -> String {
    plural_as(count, word, &format!("{word}{}", if word.ends_with('s') { "es" } else { "s" }))
}

pub(crate) fn plural_as(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// "A, B and 3 more"
pub(crate) fn few(words: &[String], most: usize) -> String {
    match words.len().saturating_sub(most) {
        0 => words.join(", "),
        more => format!("{} and {more} more", words[..most].join(", ")),
    }
}

/// A file name that Windows, macOS and Linux all accept, and that cannot leave
/// the folder it is saved in. `ext` has no dot.
pub fn file_name(stem: &str, ext: &str) -> String {
    // One spelling of an accented letter, or macOS and Linux disagree on whether
    // two files are the same.
    let mut out = String::new();
    for c in line(stem, 400).nfc() {
        let c = if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '-' } else { c };
        if out.len() + c.len_utf8() > MAX_STEM {
            break;
        }
        // "a//b" reads better as "a-b".
        if !(c == '-' && out.ends_with('-')) {
            out.push(c);
        }
    }
    // Windows drops trailing dots and spaces; a leading dot hides a file and a
    // leading dash looks like an option.
    let mut stem = out.trim_matches([' ', '.', '-']).to_owned();
    if stem.is_empty() {
        stem = "nexmap".into();
    }
    // These name devices on Windows, whatever comes after the first dot.
    let first = stem.split('.').next().unwrap_or_default().trim_end().to_ascii_lowercase();
    let numbered = |prefix: &str| {
        first.strip_prefix(prefix).is_some_and(|n| {
            n.chars().count() == 1 && n.chars().all(|c| c.is_ascii_digit() || "¹²³".contains(c))
        })
    };
    if matches!(first.as_str(), "con" | "prn" | "aux" | "nul" | "conin$" | "conout$")
        || numbered("com")
        || numbered("lpt")
    {
        stem.insert(0, '_');
    }
    format!("{stem}.{ext}")
}

/// Today as `YYYY-MM-DD`, where the person is.
pub(crate) fn today() -> String {
    jiff::ZonedDateTime::now().strftime("%Y-%m-%d").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_are_safe_on_every_system() {
        for (stem, want) in [
            ("HQ network", "HQ network.svg"),
            ("../../etc/passwd\n", "etc-passwd.svg"),
            ("C:\\Windows\\system32", "C-Windows-system32.svg"),
            ("a<b>c|d?e*f\"g", "a-b-c-d-e-f-g.svg"),
            ("CON", "_CON.svg"),
            ("com1.backup", "_com1.backup.svg"),
            ("console", "console.svg"),
            ("report. . ", "report.svg"),
            (".hidden", "hidden.svg"),
            ("", "nexmap.svg"),
            ("\u{202e}gvs.exe", "gvs.exe.svg"),
            ("Zürich 東京", "Zürich 東京.svg"),
        ] {
            assert_eq!(file_name(stem, "svg"), want, "{stem:?}");
        }
        let long = file_name(&"東".repeat(500), "pdf");
        assert!(long.len() <= MAX_STEM + 4 && long.starts_with('東'));
    }

    #[test]
    fn a_line_has_no_breaks_or_hidden_marks() {
        assert_eq!(line(" a\n\tb\u{202e}c\u{0}d\u{feff} ", 50), "a bcd");
        assert_eq!(line("abcdef", 3), "abc");
        assert_eq!(short("abcdef", 4), "abc…");
        assert_eq!(short("abcd", 4), "abcd");
        assert_eq!(line(&"\u{200b}".repeat(1_000_000), 10), "");
    }

    #[test]
    fn counts_read_as_words() {
        let all: Vec<_> =
            [(1, "device"), (2, "device"), (2, "address"), (1, "address")].map(|(n, w)| plural(n, w)).into();
        assert_eq!(all, ["1 device", "2 devices", "2 addresses", "1 address"]);
    }
}
