//! Text in the cell of a table that a spreadsheet may open.
//!
//! What starts a formula gets a quote mark before it, and is then shown as text. Where a comma
//! is the decimal mark, spreadsheets split at `;` and do not see the quotes around a cell. So
//! what follows a `;`, a tab or a line break inside one is guarded too, whatever spaces and
//! quotes are between.

/// The wide forms are read as formulas by some spreadsheets too.
const TRIGGERS: [char; 8] = ['=', '+', '-', '@', '＝', '＋', '－', '＠'];
const BREAKS: [char; 4] = [';', '\t', '\r', '\n'];

/// Text that no spreadsheet runs. [`read_cell`] gives it back as it was.
pub fn guard_cell(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 1);
    // So is one that a stranger has guarded already, or it would lose its mark when read.
    if text.trim_start_matches('\'').starts_with(TRIGGERS) || text.starts_with(['\t', '\r']) {
        out.push('\'');
    }
    let mut at = 0;
    for (start, part) in parts(text) {
        out.push_str(&text[at..start]);
        if part.trim_start_matches('\'').starts_with(TRIGGERS) && !is_list_item(part) {
            out.push('\'');
        }
        at = start;
    }
    out.push_str(&text[at..]);
    out
}

/// Takes the marks of [`guard_cell`] away again.
pub fn read_cell(text: &str) -> String {
    let guarded = |text: &str, more: &[char]| {
        text.strip_prefix('\'')
            .is_some_and(|rest| rest.trim_start_matches('\'').starts_with(TRIGGERS) || rest.starts_with(more))
    };
    let text = if guarded(text, &['\t', '\r']) { &text[1..] } else { text };
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (start, part) in parts(text) {
        out.push_str(&text[at..start]);
        at = start + usize::from(guarded(part, &[]));
    }
    out.push_str(&text[at..]);
    out
}

/// "- a thing" in a note is a list. Nothing in it can call or fetch anything.
fn is_list_item(part: &str) -> bool {
    let line = part.split(BREAKS).next().unwrap_or_default();
    line.starts_with(['-', '+']) && line[1..].starts_with(' ') && !line.contains(['(', '|', '!'])
}

/// Where a part inside the text begins that could become a cell of its own.
fn parts(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut after_break = false;
    text.char_indices().filter_map(move |(at, c)| {
        if BREAKS.contains(&c) {
            after_break = true;
        } else if after_break && c != '"' && !c.is_whitespace() {
            after_break = false;
            return Some((at, &text[at..]));
        }
        None
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_that_could_become_a_cell_begins_a_formula() {
        for (bad, good) in [
            ("=1+1", "'=1+1"),
            ("\t=1", "'\t'=1"),
            ("x;=1+1;", "x;'=1+1;"),
            ("x;\"=1+1\";", "x;\"'=1+1\";"),
            ("x; \" =1+1", "x; \" '=1+1"),
            ("x\t@SUM(A1)", "x\t'@SUM(A1)"),
            ("x\n=1+1", "x\n'=1+1"),
            ("x\r\n- cmd|a", "x\r\n'- cmd|a"),
            ("x;-cmd", "x;'-cmd"),
            ("-1;＝2;-3", "'-1;'＝2;'-3"),
            ("x;'=1", "x;''=1"),
            ("'=1", "''=1"),
        ] {
            assert_eq!(guard_cell(bad), good);
            assert_eq!(read_cell(good), bad, "{good}");
        }
    }

    #[test]
    fn ordinary_text_stays_as_it_is() {
        for fine in [
            "",
            "a; b",
            "Rack 3; shelf 2",
            "to do:\n- label it\n- test it; then go",
            "a = b",
            "me@example.org; you@example.org",
            "x-1;y-2",
            "it's; 'quoted'",
            "ends with;",
        ] {
            assert_eq!(guard_cell(fine), fine);
            assert_eq!(read_cell(fine), fine);
        }
    }
}
