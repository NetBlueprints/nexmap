//! What is new, read from the changelog. Only the little Markdown the changelog uses is
//! understood, and everything else is shown as the words it is.

use semver::Version;

use crate::REPOSITORY;

/// More than any version has said, so that a mistake cannot fill the screen for ever.
const LONGEST: usize = 100_000;
const MOST_BLOCKS: usize = 1_000;

/// One version in the changelog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry<'a> {
    pub version: &'a str,
    pub text: &'a str,
}

/// The versions in a changelog, in the order it has them. Each starts with a line such
/// as `## 1.2.0`.
pub fn entries(changelog: &str) -> Vec<Entry<'_>> {
    let mut starts = Vec::new();
    let mut at = 0;
    for line in changelog.split_inclusive('\n') {
        if let Some(title) = line.strip_prefix("## ") {
            starts.push((at, at + line.len(), title));
        }
        at += line.len();
    }
    let ends = starts.iter().skip(1).map(|(at, ..)| *at).chain([changelog.len()]);
    starts
        .iter()
        .zip(ends)
        .filter_map(|(&(_, from, title), end)| {
            let version = title.split_whitespace().next()?.trim_matches(['[', ']']);
            Version::parse(version).ok()?;
            Some(Entry { version, text: changelog.get(from..end)?.trim() })
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Heading(Vec<Span>),
    Paragraph(Vec<Span>),
    Item(Vec<Span>),
}

/// Words that look alike.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub code: bool,
    /// An address of our own project. Links to anywhere else are shown as their words.
    pub link: Option<String>,
}

/// Reads notes for showing.
pub fn read(text: &str) -> Vec<Block> {
    #[derive(Clone, Copy, PartialEq)]
    enum Open {
        Nothing,
        Paragraph,
        Item,
    }
    let mut end = text.len().min(LONGEST);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut out: Vec<Block> = Vec::new();
    let mut words = String::new();
    let mut open = Open::Nothing;
    let close = |open: &mut Open, words: &mut String, out: &mut Vec<Block>| {
        let line = std::mem::take(words);
        match std::mem::replace(open, Open::Nothing) {
            Open::Nothing => {}
            Open::Paragraph => out.push(Block::Paragraph(spans(&line))),
            Open::Item => out.push(Block::Item(spans(&line))),
        }
    };
    for line in text.get(..end).unwrap_or_default().lines() {
        if out.len() >= MOST_BLOCKS {
            break;
        }
        let line = line.trim();
        let heading = line.trim_start_matches('#');
        let depth = line.len() - heading.len();
        if line.is_empty() {
            close(&mut open, &mut words, &mut out);
        } else if (1..=6).contains(&depth) && heading.starts_with(' ') {
            close(&mut open, &mut words, &mut out);
            out.push(Block::Heading(spans(heading.trim())));
        } else if let Some(item) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            close(&mut open, &mut words, &mut out);
            (open, words) = (Open::Item, item.trim().to_owned());
        } else {
            // A long line goes on in the next one.
            if open == Open::Nothing {
                open = Open::Paragraph;
            } else {
                words.push(' ');
            }
            words.push_str(line);
        }
    }
    close(&mut open, &mut words, &mut out);
    out
}

/// Whether notes may link to an address.
pub fn is_ours(url: &str) -> bool {
    let rest = url.strip_prefix(REPOSITORY);
    // `..` could climb out of the project, and a browser would follow.
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '#', '?']))
        && !url.contains("..")
        && !url.to_ascii_lowercase().contains("%2e")
        && url.chars().all(|c| c.is_ascii_graphic() && !"\\\"<>`".contains(c))
}

fn spans(text: &str) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let mut bold = false;
    let mut rest = text;
    let mut push = |text: &str, bold: bool, code: bool, link: Option<String>| {
        // Characters that reorder or hide text have no place here.
        let text: String = text.chars().filter(|c| !c.is_control() && !is_sly(*c)).collect();
        if text.is_empty() {
            return;
        }
        match out.last_mut() {
            Some(last) if (last.bold, last.code, &last.link) == (bold, code, &link) => {
                last.text.push_str(&text)
            }
            _ => out.push(Span { text, bold, code, link }),
        }
    };
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("**")
            && (bold || after.contains("**"))
        {
            (bold, rest) = (!bold, after);
        } else if let Some((code, after)) = rest.strip_prefix('`').and_then(|r| r.split_once('`')) {
            push(code, bold, true, None);
            rest = after;
        } else if let Some((words, url, after)) = link(rest) {
            push(words, bold, false, is_ours(url).then(|| url.to_owned()));
            rest = after;
        } else {
            let next = rest
                .char_indices()
                .skip(1)
                .find(|(_, c)| ['*', '`', '['].contains(c))
                .map_or(rest.len(), |(i, _)| i);
            let (words, after) = rest.split_at(next);
            push(words, bold, false, None);
            rest = after;
        }
    }
    out
}

/// `[words](address)`, and what follows it.
fn link(text: &str) -> Option<(&str, &str, &str)> {
    let (words, rest) = text.strip_prefix('[')?.split_once("](")?;
    let (url, rest) = rest.split_once(')')?;
    (!words.contains(['[', ']', '\n'])).then_some((words, url, rest))
}

fn is_sly(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(text: &str) -> Span {
        Span { text: text.into(), ..Span::default() }
    }

    #[test]
    fn the_changelog_is_split_by_version() {
        let text = "# Changelog\n\nWords.\n\n## Unreleased\n\nx\n\n## 1.1.0 - 2026-01-02\n\n- b\n\n### More\n\n## 1.0.0\na";
        let found = entries(text);
        assert_eq!(
            found,
            [Entry { version: "1.1.0", text: "- b\n\n### More" }, Entry { version: "1.0.0", text: "a" }]
        );
        assert!(entries("").is_empty());
    }

    #[test]
    fn our_own_changelog_reads_cleanly() {
        let found = entries(include_str!("../../../CHANGELOG.md"));
        assert!(found.iter().any(|e| e.version == "0.2.0") && found.iter().any(|e| e.version == "0.1.0"));
        for entry in &found {
            let blocks = read(entry.text);
            assert!(!blocks.is_empty(), "{} says nothing", entry.version);
            for block in blocks {
                let (Block::Heading(spans) | Block::Paragraph(spans) | Block::Item(spans)) = block;
                for span in spans {
                    assert!(!span.text.contains("**") && !span.text.contains("]("), "{}", span.text);
                }
            }
        }
    }

    #[test]
    fn lines_join_into_blocks() {
        let blocks = read("Intro\ngoes on.\n\n### Racks\n- **Bold** and `code`\n  carried on\n- two\n");
        assert_eq!(
            blocks,
            [
                Block::Paragraph(vec![plain("Intro goes on.")]),
                Block::Heading(vec![plain("Racks")]),
                Block::Item(vec![
                    Span { bold: true, ..plain("Bold") },
                    plain(" and "),
                    Span { code: true, ..plain("code") },
                    plain(" carried on"),
                ]),
                Block::Item(vec![plain("two")]),
            ]
        );
    }

    #[test]
    fn links_go_to_our_own_pages_or_nowhere() {
        let ours = format!("{REPOSITORY}/issues/3");
        let found = read(&format!("See [this]({ours}), or [that](https://example.net/x)."));
        assert_eq!(
            found,
            [Block::Paragraph(vec![
                plain("See "),
                Span { link: Some(ours), ..plain("this") },
                plain(", or that."),
            ])]
        );
        for bad in [
            "https://github.com/NetBlueprints/nexmap-evil",
            "https://github.com/NetBlueprints/nexmap/../../x/y",
            "https://github.com/NetBlueprints/nexmap/%2E%2e/x",
            "https://github.com/NetBlueprints/nexmap@example.net",
            "http://github.com/NetBlueprints/nexmap/",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "",
        ] {
            assert!(!is_ours(bad), "{bad}");
        }
    }

    #[test]
    fn odd_text_is_shown_as_it_is() {
        for odd in ["**", "`", "[", "a ** b", "[x](", "[x]", "]()", "****", "#", "- ", "é**é`é", "[[a](b)"]
        {
            let _ = read(odd);
        }
        assert_eq!(read("2 ** 3"), [Block::Paragraph(vec![plain("2 ** 3")])]);
        assert_eq!(read("a\u{202e}b\u{7}"), [Block::Paragraph(vec![plain("ab")])]);
        assert!(read(&"- é\n".repeat(60_000)).len() <= MOST_BLOCKS + 1);
    }
}
