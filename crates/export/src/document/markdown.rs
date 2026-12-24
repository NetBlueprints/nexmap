//! The document as Markdown.

use super::{Outline, Section, Table};
use crate::names::line;

/// Text that means nothing to Markdown or HTML, in a sentence or a table cell.
fn text(text: &str) -> String {
    let mut out = String::new();
    for c in line(text, 4000).chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\\' | '`' | '*' | '_' | '[' | ']' | '|' | '~' | '!' => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    // These only count at the start of a line.
    let digits = out.len() - out.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if out.starts_with(['#', '+', '-', '=']) {
        out.insert(0, '\\');
    } else if digits > 0
        && out[digits..].starts_with(['.', ')'])
        && !out[digits + 1..].starts_with(|c| c != ' ')
    {
        out.insert(digits, '\\');
    }
    // Many viewers turn a bare address into a link.
    out.replace("://", ":&#47;&#47;")
}

fn table(table: &Table, out: &mut String) {
    let row = |cells: &[String]| {
        let cells: Vec<String> =
            (0..table.columns.len()).map(|i| cells.get(i).map_or(String::new(), |c| text(c))).collect();
        format!("| {} |\n", cells.join(" | "))
    };
    *out += &row(&table.columns);
    *out += &format!("|{}\n", " --- |".repeat(table.columns.len()));
    table.rows.iter().for_each(|r| *out += &row(r));
    out.push('\n');
}

fn section(s: &Section, depth: usize, out: &mut String) {
    // Written out, because every viewer makes its own ids from headings.
    *out += &format!("<a id=\"{}\"></a>\n\n{} {}\n\n", s.id, "#".repeat(depth.min(6)), text(&s.title));
    for p in Some(&s.intro).filter(|i| !i.is_empty()).into_iter().chain(&s.paragraphs) {
        *out += &format!("{}\n\n", text(p));
    }
    let figures = s.figures.iter().map(|(value, name)| format!("{name}: {value}"));
    let bullets: Vec<String> = figures.chain(s.bullets.iter().cloned()).collect();
    bullets.iter().for_each(|b| *out += &format!("- {}\n", text(b)));
    if !bullets.is_empty() {
        out.push('\n');
    }
    if let Some(t) = s.table.as_ref().filter(|t| !t.rows.is_empty()) {
        table(t, out);
    }
    s.sections.iter().for_each(|s| section(s, depth + 1, out));
}

pub(super) fn write(outline: &Outline) -> String {
    let mut out = format!("# {}\n\n{}\n\n", text(&outline.title), text(&outline.subtitle));
    if outline.sections.len() > 1 {
        out += "## Contents\n\n";
        for s in &outline.sections {
            out += &format!("- [{}](#{})\n", text(&s.title), s.id);
        }
        out.push('\n');
    }
    outline.sections.iter().for_each(|s| section(s, 2, &mut out));
    out.truncate(out.trim_end().len());
    out + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_cannot_become_markup() {
        for (name, want) in [
            ("# Hello", "\\# Hello"),
            ("1. one", "1\\. one"),
            ("- a | b", "\\- a \\| b"),
            ("<script>x</script>", "&lt;script&gt;x&lt;/script&gt;"),
            ("![x](https://evil.example)", "\\!\\[x\\](https:&#47;&#47;evil.example)"),
            ("a\n\n## b", "a ## b"),
            ("core_sw*1*", "core\\_sw\\*1\\*"),
            ("10.20.40.0/26", "10.20.40.0/26"),
        ] {
            assert_eq!(text(name), want);
        }
    }
}
