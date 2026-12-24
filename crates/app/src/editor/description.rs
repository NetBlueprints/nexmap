//! A device's description. Files hold it as HTML from anywhere, so it is read as
//! data and never shown as it is: only words, paragraphs, lists and a few marks
//! come through.

use nexmap_model::{Block, Mark, Span};

/// The most HTML that is read, in bytes.
const MOST: usize = 256 * 1024;

pub fn underline() -> Mark {
    Mark::Other("underline".into())
}

pub fn strike() -> Mark {
    Mark::Other("strike".into())
}

pub struct Read {
    pub blocks: Vec<Block>,
    /// Some of it is not shown, and would go when the text is changed.
    pub leaves_out: bool,
}

/// Reads a description. `None` when it is too long to read here.
pub fn read(html: &str) -> Option<Read> {
    if html.len() > MOST {
        return None;
    }
    let mut reader = Reader::default();
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        let (text, tail) = rest.split_at(at);
        reader.words(text);
        rest = tail;
        if let Some(after) = rest.strip_prefix("<!--") {
            rest = after.find("-->").map_or("", |end| &after[end + 3..]);
            continue;
        }
        let next = rest.as_bytes().get(1).copied().unwrap_or(b' ');
        if !(next.is_ascii_alphabetic() || matches!(next, b'/' | b'!' | b'?')) {
            // A sign that begins no tag is only a sign.
            reader.words("<");
            rest = &rest[1..];
            continue;
        }
        let Some(end) = tag_end(rest) else {
            reader.leaves_out = true;
            rest = "";
            break;
        };
        let (tag, tail) = (&rest[1..end], &rest[end + 1..]);
        rest = tail;
        let (closes, tag) = tag.strip_prefix('/').map_or((false, tag), |t| (true, t));
        let long = tag.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(tag.len());
        let name = tag[..long].to_ascii_lowercase();
        reader.leaves_out |= !closes && tag[long..].contains('=');
        // What is inside these is not text to read.
        const HIDDEN: [&str; 9] =
            ["script", "style", "title", "template", "iframe", "noscript", "object", "svg", "math"];
        if !closes && HIDDEN.contains(&name.as_str()) {
            reader.leaves_out = true;
            rest = after_closing(rest, &name);
            continue;
        }
        reader.tag(&name, closes);
    }
    reader.words(rest);
    reader.end_line();
    Some(Read { blocks: reader.blocks, leaves_out: reader.leaves_out })
}

/// Where a tag ends, past any `>` inside quotes.
fn tag_end(tag: &str) -> Option<usize> {
    let mut quote = None;
    for (i, b) in tag.bytes().enumerate() {
        match (quote, b) {
            (Some(q), b) if b == q => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') => quote = Some(b),
            (None, b'>') => return Some(i),
            _ => {}
        }
    }
    None
}

fn after_closing<'a>(text: &'a str, name: &str) -> &'a str {
    let mut rest = text;
    while let Some(at) = rest.find("</") {
        rest = &rest[at + 2..];
        if rest.get(..name.len()).is_some_and(|n| n.eq_ignore_ascii_case(name)) {
            return rest.find('>').map_or("", |end| &rest[end + 1..]);
        }
    }
    ""
}

#[derive(Default)]
struct Reader {
    blocks: Vec<Block>,
    spans: Vec<Span>,
    marks: Vec<Mark>,
    /// The lists being read, and whether each is numbered.
    lists: Vec<bool>,
    /// The next line is an item: of a new list, or of the one above.
    item: Option<bool>,
    in_item: bool,
    leaves_out: bool,
}

impl Reader {
    fn words(&mut self, text: &str) {
        let mut out = String::new();
        let mut spaced = self.spans.last().is_none_or(|s| s.text.ends_with([' ', '\n']));
        for c in unescape(text).chars() {
            // Spaces in a row count as one. The kind that does not break is kept.
            if c.is_ascii_whitespace() {
                if !spaced {
                    out.push(' ');
                }
                spaced = true;
            } else if !c.is_control() {
                out.push(c);
                spaced = false;
            }
        }
        if out.is_empty() {
            return;
        }
        match self.spans.last_mut() {
            Some(last) if last.marks == self.marks => last.text.push_str(&out),
            _ => self.spans.push(Span { text: out, marks: self.marks.clone() }),
        }
    }

    fn tag(&mut self, name: &str, closes: bool) {
        let mark = match name {
            "b" | "strong" => Some(Mark::Bold),
            "i" | "em" => Some(Mark::Italic),
            "u" => Some(underline()),
            "s" | "strike" | "del" => Some(strike()),
            _ => None,
        };
        if let Some(mark) = mark {
            match closes {
                true => {
                    if let Some(at) = self.marks.iter().rposition(|m| *m == mark) {
                        self.marks.remove(at);
                    }
                }
                false if !self.marks.contains(&mark) => self.marks.push(mark),
                false => {}
            }
            return;
        }
        match name {
            "br" => {
                let marks = self.marks.clone();
                self.spans.push(Span { text: "\n".into(), marks });
            }
            "ul" | "ol" => {
                self.end_line();
                if closes {
                    self.lists.pop();
                } else {
                    // A list in a list is shown as one.
                    self.leaves_out |= !self.lists.is_empty();
                    self.lists.push(name == "ol");
                    self.item = Some(true);
                }
            }
            "li" => {
                self.end_line();
                self.in_item = !closes;
            }
            "p" | "div" => self.end_line(),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "pre" | "blockquote" | "table" | "tr" | "section"
            | "article" | "hr" => {
                self.leaves_out |= !closes;
                self.end_line();
            }
            "span" | "html" | "body" => {}
            _ => self.leaves_out |= !closes,
        }
    }

    fn end_line(&mut self) {
        let mut spans = std::mem::take(&mut self.spans);
        // The break that holds an empty line open is not a line of its own.
        if let Some(last) = spans.last_mut()
            && last.text.ends_with('\n')
        {
            last.text.pop();
            if spans.len() == 1 && spans[0].text.is_empty() {
                self.blocks.push(Block::Paragraph { spans: vec![Span::default()], align: None });
                return;
            }
        }
        if let Some(last) = spans.last_mut().filter(|s| s.text.ends_with(' ')) {
            last.text.pop();
        }
        spans.retain(|s| !s.text.is_empty());
        if spans.is_empty() {
            return;
        }
        if !self.in_item {
            self.blocks.push(Block::Paragraph { spans, align: None });
            return;
        }
        let fresh = self.item.take().unwrap_or(false);
        match (self.lists.last().copied().unwrap_or(false), self.blocks.last_mut()) {
            (true, Some(Block::Numbers { items, .. })) if !fresh => items.push(spans),
            (false, Some(Block::Bullets { items, .. })) if !fresh => items.push(spans),
            (true, _) => self.blocks.push(Block::Numbers { items: vec![spans], align: None }),
            (false, _) => self.blocks.push(Block::Bullets { items: vec![spans], align: None }),
        }
    }
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        // No name is this long, so a stray sign is not searched past.
        let end = rest.bytes().take(12).position(|b| b == b';');
        let known = end.and_then(|end| {
            let c = match &rest[1..end] {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => '\u{a0}',
                name => {
                    let number = name.strip_prefix('#')?;
                    let code = match number.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => number.parse().ok()?,
                    };
                    char::from_u32(code)?
                }
            };
            Some((c, end + 1))
        });
        let (c, long) = known.unwrap_or(('&', 1));
        out.push(c);
        rest = &rest[long..];
    }
    out.push_str(rest);
    out
}

/// Writes a description with nothing in it but what [`read`] reads. `None` when
/// there are no words.
pub fn write(blocks: &[Block]) -> Option<String> {
    let mut out = String::new();
    let mut words = false;
    let mut line = |spans: &[Span], out: &mut String| {
        let from = out.len();
        for span in spans.iter().filter(|s| !s.text.is_empty()) {
            words |= !span.text.trim().is_empty();
            let tags: Vec<&str> = span
                .marks
                .iter()
                .filter_map(|m| match m.as_str() {
                    "bold" => Some("b"),
                    "italic" => Some("i"),
                    "underline" => Some("u"),
                    "strike" => Some("s"),
                    _ => None,
                })
                .collect();
            tags.iter().for_each(|t| *out += &format!("<{t}>"));
            for c in span.text.chars() {
                match c {
                    '&' => out.push_str("&amp;"),
                    '<' => out.push_str("&lt;"),
                    '>' => out.push_str("&gt;"),
                    '\u{a0}' => out.push_str("&nbsp;"),
                    '\n' => out.push_str("<br>"),
                    c => out.push(c),
                }
            }
            tags.iter().rev().for_each(|t| *out += &format!("</{t}>"));
        }
        if out.len() == from {
            out.push_str("<br>");
        }
    };
    for block in blocks {
        match block {
            Block::Heading { spans, .. }
            | Block::Subheading { spans, .. }
            | Block::Paragraph { spans, .. } => {
                out.push_str("<p>");
                line(spans, &mut out);
                out.push_str("</p>");
            }
            Block::Code { text } => {
                out.push_str("<p>");
                line(&[Span { text: text.clone(), marks: Vec::new() }], &mut out);
                out.push_str("</p>");
            }
            Block::Bullets { items, .. } | Block::Numbers { items, .. } => {
                let tag = if matches!(block, Block::Bullets { .. }) { "ul" } else { "ol" };
                out += &format!("<{tag}>");
                for item in items {
                    out.push_str("<li>");
                    line(item, &mut out);
                    out.push_str("</li>");
                }
                out += &format!("</{tag}>");
            }
        }
    }
    words.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(html: &str) -> String {
        super::super::rich::Prose::read(&read(html).unwrap().blocks).text()
    }

    #[test]
    fn a_description_from_the_web_app_reads_and_writes_the_same() {
        let html = "<p>Core <b>switch</b> &amp; <i>spare</i></p><ul><li><u>Left</u></li><li>Right</li></ul>\
                    <ol><li>First<br>and more</li></ol><p><s>Old</s></p>";
        let read = read(html).unwrap();
        assert!(!read.leaves_out);
        assert_eq!(read.blocks.len(), 4);
        assert_eq!(write(&read.blocks).as_deref(), Some(html));
        assert_eq!(
            words("Core<div>Second line</div><div><br></div><div>Last</div>"),
            "Core\nSecond line\n\nLast"
        );
    }

    #[test]
    fn nothing_but_words_comes_through() {
        for hostile in [
            "<script>alert(1)</script>Safe",
            "<ScRiPt>x</sCrIpT >Safe",
            "<img src=x onerror=alert(1)>Safe",
            "<a href=\"javascript:alert(1)\">Safe</a>",
            "<style>p{}</style>Safe<!-- <b>x -->",
            "<p title='>'>Safe</p><iframe src=x>",
            "Safe<b onclick=\"x",
        ] {
            let read = read(hostile).unwrap();
            assert!(read.leaves_out || hostile.contains("title"), "{hostile}");
            assert_eq!(words(hostile), "Safe", "{hostile}");
            let safe = write(&read.blocks).unwrap();
            assert_eq!(safe, "<p>Safe</p>", "{hostile}");
        }
        assert_eq!(words("1 < 2 && 3 &gt; 2 &#8364; &bogus;"), "1 < 2 && 3 > 2 € &bogus;");
        assert_eq!(write(&read("<p>&lt;script&gt;</p>").unwrap().blocks).unwrap(), "<p>&lt;script&gt;</p>");
        assert_eq!(write(&read("<p> </p>").unwrap().blocks), None);
        assert!(read(&"x".repeat(MOST + 1)).is_none());
    }
}
