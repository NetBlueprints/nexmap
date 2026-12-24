//! Formatted text while it is being changed. An edit touches only the spans it
//! falls in, so everything else in a note stays exactly as it was written.

use std::ops::Range;

use nexmap_model::{Align, Block, Mark, Span};

/// What a line is. A list is one line for each item, and a block of code is one
/// line that holds its own line breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Paragraph,
    Heading,
    Subheading,
    Bullet,
    Number,
    Code,
}

impl Kind {
    fn is_list(self) -> bool {
        matches!(self, Self::Bullet | Self::Number)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub kind: Kind,
    pub align: Option<Align>,
    pub spans: Vec<Span>,
    /// Items with the same number that follow each other are one list.
    list: usize,
    /// Lists without items just above. They show nothing, but they are kept.
    hollow: Vec<Block>,
}

impl Line {
    fn new(kind: Kind, align: Option<Align>, spans: Vec<Span>, list: usize) -> Self {
        Self { kind, align, spans, list, hollow: Vec::new() }
    }

    pub fn len(&self) -> usize {
        self.spans.iter().map(|s| s.text.len()).sum()
    }

    pub fn text(&self) -> String {
        self.spans.iter().map(|s| s.text.as_str()).collect()
    }

    fn joins(&self, above: &Self) -> bool {
        self.kind.is_list() && (self.kind, self.list, &self.align) == (above.kind, above.list, &above.align)
    }
}

/// Lines of formatted text. Places in it are counted in bytes, with one for the
/// break after each line, as if it were one plain text.
#[derive(Clone, Debug, PartialEq)]
pub struct Prose {
    lines: Vec<Line>,
    /// Lists without items after the last line.
    hollow: Vec<Block>,
    lists: usize,
}

/// Splits spans at a byte, and says whether a span was cut in two.
fn cut(spans: Vec<Span>, at: usize) -> (Vec<Span>, Vec<Span>, bool) {
    let (mut left, mut right, mut torn, mut seen) = (Vec::new(), Vec::new(), false, 0);
    for span in spans {
        let end = seen + span.text.len();
        if end <= at {
            left.push(span);
        } else if seen >= at {
            right.push(span);
        } else {
            let (a, b) = span.text.split_at(at - seen);
            left.push(Span { text: a.to_owned(), marks: span.marks.clone() });
            right.push(Span { text: b.to_owned(), marks: span.marks });
            torn = true;
        }
        seen = end;
    }
    (left, right, torn)
}

/// Puts two runs of spans together. Where a span was cut, its halves are one again.
fn join(mut left: Vec<Span>, mut right: Vec<Span>, torn: bool) -> Vec<Span> {
    let same = |a: &Span, b: &Span| a.marks == b.marks;
    if torn && left.last().zip(right.first()).is_some_and(|(a, b)| same(a, b)) {
        let rest = right.remove(0);
        if let Some(last) = left.last_mut() {
            last.text.push_str(&rest.text);
        }
    }
    left.extend(right);
    left
}

fn plain(text: &str) -> Vec<Span> {
    vec![Span { text: text.to_owned(), marks: Vec::new() }]
}

impl Prose {
    pub fn read(blocks: &[Block]) -> Self {
        let mut this = Self { lines: Vec::new(), hollow: Vec::new(), lists: 0 };
        for block in blocks {
            let from = this.lines.len();
            let mut one = |kind, align: &Option<Align>, spans| {
                this.lines.push(Line::new(kind, align.clone(), spans, 0));
            };
            match block {
                Block::Heading { spans, align } => one(Kind::Heading, align, spans.clone()),
                Block::Subheading { spans, align } => one(Kind::Subheading, align, spans.clone()),
                Block::Paragraph { spans, align } => one(Kind::Paragraph, align, spans.clone()),
                Block::Code { text } => one(Kind::Code, &None, plain(text)),
                Block::Bullets { items, .. } | Block::Numbers { items, .. } if items.is_empty() => {
                    this.hollow.push(block.clone());
                    continue;
                }
                Block::Bullets { items, align } | Block::Numbers { items, align } => {
                    let kind =
                        if matches!(block, Block::Bullets { .. }) { Kind::Bullet } else { Kind::Number };
                    this.lists += 1;
                    let list = this.lists;
                    this.lines.extend(items.iter().map(|i| Line::new(kind, align.clone(), i.clone(), list)));
                }
            }
            if let Some(line) = this.lines.get_mut(from) {
                line.hollow = std::mem::take(&mut this.hollow);
            }
        }
        if this.lines.is_empty() {
            this.lines.push(Line::new(Kind::Paragraph, None, plain(""), 0));
        }
        this
    }

    pub fn blocks(&self) -> Vec<Block> {
        let mut out: Vec<Block> = Vec::new();
        let mut above: Option<&Line> = None;
        for line in &self.lines {
            out.extend(line.hollow.iter().cloned());
            let (spans, align) = (line.spans.clone(), line.align.clone());
            let joins = line.hollow.is_empty() && above.is_some_and(|a| line.joins(a));
            above = Some(line);
            match (line.kind, out.last_mut()) {
                (Kind::Bullet, Some(Block::Bullets { items, .. }))
                | (Kind::Number, Some(Block::Numbers { items, .. }))
                    if joins =>
                {
                    items.push(spans);
                    continue;
                }
                _ => {}
            }
            out.push(match line.kind {
                Kind::Paragraph => Block::Paragraph { spans, align },
                Kind::Heading => Block::Heading { spans, align },
                Kind::Subheading => Block::Subheading { spans, align },
                Kind::Bullet => Block::Bullets { items: vec![spans], align },
                Kind::Number => Block::Numbers { items: vec![spans], align },
                Kind::Code => Block::Code { text: line.text() },
            });
        }
        out.extend(self.hollow.iter().cloned());
        out
    }

    pub fn lines(&self) -> &[Line] {
        &self.lines
    }

    /// Leaves out what is past a number of lines, and of letters in each part of a
    /// line, for drawing.
    pub fn shorten(&mut self, lines: usize, letters: usize) {
        self.lines.truncate(lines);
        for span in self.lines.iter_mut().flat_map(|l| &mut l.spans) {
            if let Some((at, _)) = span.text.char_indices().nth(letters) {
                span.text.truncate(at);
            }
        }
    }

    /// The number an item of a numbered list shows.
    pub fn number(&self, line: usize) -> usize {
        let before = self.lines.get(..=line).unwrap_or_default();
        1 + before.windows(2).rev().take_while(|w| w[1].joins(&w[0])).count()
    }

    /// The words alone, one line under another.
    pub fn text(&self) -> String {
        self.lines.iter().map(Line::text).collect::<Vec<_>>().join("\n")
    }

    pub fn len(&self) -> usize {
        self.lines.iter().map(|l| l.len() + 1).sum::<usize>().saturating_sub(1)
    }

    pub fn is_blank(&self) -> bool {
        self.lines.iter().all(|l| l.spans.iter().all(|s| s.text.trim().is_empty()))
    }

    /// The line a place is on, and how far along.
    pub fn find(&self, place: usize) -> (usize, usize) {
        let mut left = place;
        for (i, line) in self.lines.iter().enumerate() {
            let long = line.len();
            if left <= long {
                return (i, left);
            }
            left -= long + 1;
        }
        let last = self.lines.len().saturating_sub(1);
        (last, self.lines.get(last).map_or(0, Line::len))
    }

    /// Where a line begins.
    pub fn start_of(&self, line: usize) -> usize {
        self.lines.iter().take(line).map(|l| l.len() + 1).sum()
    }

    /// The marks that text typed at a place takes: those of the letter before it.
    pub fn marks_at(&self, place: usize) -> Vec<Mark> {
        let (line, at) = self.find(place);
        let Some(line) = self.lines.get(line) else { return Vec::new() };
        let mut seen = 0;
        for span in line.spans.iter().filter(|s| !s.text.is_empty()) {
            seen += span.text.len();
            if at <= seen {
                return span.marks.clone();
            }
        }
        line.spans.last().map(|s| s.marks.clone()).unwrap_or_default()
    }

    /// Takes a range out. The line it starts on takes in the rest of the last.
    pub fn remove(&mut self, range: Range<usize>) {
        if range.is_empty() {
            return;
        }
        let ((first, from), (last, to)) = (self.find(range.start), self.find(range.end));
        let mut gone: Vec<Line> = self.lines.splice(first..=last, []).collect();
        let Some(mut end) = gone.pop() else { return };
        let (rest, right, torn) = cut(end.spans, to);
        let mut line = match gone.is_empty() {
            true => {
                let (left, _, also) = cut(rest, from);
                Line { spans: join(left, right, torn || also), ..end }
            }
            false => {
                let start = gone.remove(0);
                let (left, _, _) = cut(start.spans, from);
                if from == 0 && !right.is_empty() {
                    // Nothing is left of the first line, so the last keeps its look.
                    end.hollow = start.hollow;
                    Line { spans: right, ..end }
                } else {
                    let right = if start.kind == Kind::Code {
                        plain(&right.iter().map(|s| s.text.as_str()).collect::<String>())
                    } else {
                        right
                    };
                    Line { spans: join(left, right, true), ..start }
                }
            }
        };
        let filled = line.spans.iter().any(|s| !s.text.is_empty());
        // An emptied line keeps one span, so that it keeps the marks it had.
        if filled {
            line.spans.retain(|s| !s.text.is_empty());
        } else {
            line.spans.truncate(1);
        }
        self.lines.insert(first, line);
    }

    /// Writes text at a place, with line breaks starting new lines. Returns the
    /// place after it.
    pub fn insert(&mut self, place: usize, text: &str, marks: &[Mark]) -> usize {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let mut place = place.min(self.len());
        let (line, _) = self.find(place);
        if self.lines.get(line).is_some_and(|l| l.kind == Kind::Code) {
            self.write(place, &text, &[]);
            return place + text.len();
        }
        for (i, piece) in text.split('\n').enumerate() {
            if i > 0 {
                place = self.break_at(place);
            }
            self.write(place, piece, marks);
            place += piece.len();
            place = self.listed(place);
        }
        place
    }

    fn write(&mut self, place: usize, text: &str, marks: &[Mark]) {
        if text.is_empty() {
            return;
        }
        let (line, at) = self.find(place);
        let Some(line) = self.lines.get_mut(line) else { return };
        let (mut left, mut right, torn) = cut(std::mem::take(&mut line.spans), at);
        while left.last().is_some_and(|s| s.text.is_empty()) {
            left.pop();
        }
        match (left.last_mut(), right.first_mut()) {
            (Some(last), _) if last.marks == marks => last.text.push_str(text),
            (_, Some(next)) if next.marks == marks => next.text.insert_str(0, text),
            _ => left.push(Span { text: text.to_owned(), marks: marks.to_vec() }),
        }
        line.spans = join(left, right, torn);
    }

    /// Turns a line that starts as people write lists into an item of one.
    fn listed(&mut self, place: usize) -> usize {
        let (at, along) = self.find(place);
        let Some(line) = self.lines.get(at).filter(|l| l.kind == Kind::Paragraph) else { return place };
        let text = line.text();
        let (kind, sign) = match text.as_bytes() {
            [b'-' | b'*', b' ', ..] => (Kind::Bullet, 2),
            [b'1', b'.', b' ', ..] => (Kind::Number, 3),
            _ => return place,
        };
        if along < sign {
            return place;
        }
        let start = self.start_of(at);
        self.remove(start..start + sign);
        self.set_kind(start..start, kind);
        place - sign
    }

    /// Starts a new line, or a new row in code. An empty item ends its list, and an
    /// empty row ends its code. Returns the place after it.
    pub fn break_at(&mut self, place: usize) -> usize {
        let (at, along) = self.find(place);
        let Some(line) = self.lines.get_mut(at) else { return place };
        match line.kind {
            Kind::Code => {
                if along == line.len() && line.text().ends_with('\n') {
                    self.remove(place - 1..place);
                    self.lines.insert(at + 1, Line::new(Kind::Paragraph, None, plain(""), 0));
                    return place;
                }
                self.write(place, "\n", &[]);
                return place + 1;
            }
            Kind::Bullet | Kind::Number if line.len() == 0 => {
                line.kind = Kind::Paragraph;
                return place;
            }
            _ => {}
        }
        let (left, right, _) = cut(std::mem::take(&mut line.spans), along);
        // What follows a heading is not one, unless it was cut in the middle.
        let kind = match line.kind {
            Kind::Heading | Kind::Subheading if right.is_empty() => Kind::Paragraph,
            kind => kind,
        };
        let marks = left.last().map(|s| s.marks.clone()).unwrap_or_default();
        let marks = if kind == line.kind { marks } else { Vec::new() };
        line.spans = left;
        let spans = if right.is_empty() { vec![Span { text: String::new(), marks }] } else { right };
        let next = Line::new(kind, line.align.clone(), spans, line.list);
        self.lines.insert(at + 1, next);
        place + 1
    }

    /// What Backspace does with nothing selected: takes out the letter before, or
    /// at the start of a line first its bullet or code, then the break.
    /// `before` is where the letter before begins.
    pub fn back(&mut self, place: usize, before: usize) -> usize {
        let (at, along) = self.find(place);
        let Some((kind, long)) = self.lines.get(at).map(|l| (l.kind, l.len())) else { return place };
        if along == 0 && (kind.is_list() || (kind == Kind::Code && long == 0)) {
            self.set_kind(place..place, kind);
            return place;
        }
        self.remove(before..place);
        before
    }

    /// The lines a range touches.
    pub fn touched(&self, range: &Range<usize>) -> Range<usize> {
        let (first, last) = (self.find(range.start).0, self.find(range.end).0);
        first..last + 1
    }

    /// The kind of every line in a range, when they are the same.
    pub fn kind(&self, range: &Range<usize>) -> Option<Kind> {
        let mut kinds = self.lines.get(self.touched(range))?.iter().map(|l| l.kind);
        let first = kinds.next()?;
        kinds.all(|k| k == first).then_some(first)
    }

    /// Makes the lines in a range one kind, or plain again when they already are.
    /// Places stay where they are.
    pub fn set_kind(&mut self, range: Range<usize>, kind: Kind) {
        let kind = if self.kind(&range) == Some(kind) { Kind::Paragraph } else { kind };
        let touched = self.touched(&range);
        let above = touched.start.checked_sub(1).and_then(|i| self.lines.get(i)).cloned();
        let first = self.lines.get(touched.start).and_then(|l| l.align.clone());
        let list = match above {
            Some(line) if line.kind == kind && kind.is_list() && line.align == first => line.list,
            _ if kind.is_list() => {
                self.lists += 1;
                self.lists
            }
            _ => 0,
        };
        let old: Vec<Line> = self.lines.splice(touched.clone(), []).collect();
        let mut new: Vec<Line> = Vec::new();
        if kind == Kind::Code {
            let text: Vec<String> = old.iter().map(Line::text).collect();
            let hollow = old.into_iter().flat_map(|l| l.hollow).collect();
            new.push(Line { hollow, ..Line::new(kind, None, plain(&text.join("\n")), 0) });
        } else {
            for line in old {
                if line.kind != Kind::Code {
                    let align = if kind.is_list() { first.clone() } else { line.align.clone() };
                    new.push(Line { kind, list, align, ..line });
                    continue;
                }
                let mut hollow = line.hollow.clone();
                for row in line.text().split('\n') {
                    let hollow = std::mem::take(&mut hollow);
                    new.push(Line { hollow, ..Line::new(kind, first.clone(), plain(row), list) });
                }
            }
        }
        self.lines.splice(touched.start..touched.start, new);
    }

    pub fn align(&self, range: &Range<usize>) -> Option<Align> {
        let mut all = self.lines.get(self.touched(range))?.iter().map(|l| l.align.as_ref());
        let first = all.next()?;
        all.all(|a| a == first).then(|| first.cloned().unwrap_or(Align::Left))
    }

    /// Lines text up. A list is lined up as a whole, and code never is.
    pub fn set_align(&mut self, range: Range<usize>, align: Align) {
        let touched = self.touched(&range);
        let lists: Vec<usize> =
            self.lines[touched.clone()].iter().filter(|l| l.kind.is_list()).map(|l| l.list).collect();
        for (i, line) in self.lines.iter_mut().enumerate() {
            let hit = touched.contains(&i) || (line.kind.is_list() && lists.contains(&line.list));
            let now = line.align.as_ref().unwrap_or(&Align::Left);
            if hit && line.kind != Kind::Code && *now != align {
                line.align = (align != Align::Left).then(|| align.clone());
            }
        }
    }

    /// The part of each line in a range that can carry marks.
    fn parts(&self, range: &Range<usize>) -> Vec<(usize, Range<usize>)> {
        let mut start = 0;
        let mut out = Vec::new();
        for (i, line) in self.lines.iter().enumerate() {
            let end = start + line.len();
            let (from, to) = (range.start.max(start), range.end.min(end));
            if from < to && line.kind != Kind::Code {
                out.push((i, from - start..to - start));
            }
            start = end + 1;
        }
        out
    }

    /// Whether everything in a range has a mark.
    pub fn has_mark(&self, range: &Range<usize>, mark: &Mark) -> bool {
        let parts = self.parts(range);
        !parts.is_empty()
            && parts.into_iter().all(|(line, part)| {
                let mut seen = 0;
                self.lines[line].spans.iter().all(|s| {
                    let (from, to) = (seen, seen + s.text.len());
                    seen = to;
                    to <= part.start || from >= part.end || s.marks.contains(mark)
                })
            })
    }

    /// Adds a mark to a range, or takes it off when all of it has it.
    pub fn toggle_mark(&mut self, range: Range<usize>, mark: &Mark) {
        let on = !self.has_mark(&range, mark);
        for (line, part) in self.parts(&range) {
            let spans = std::mem::take(&mut self.lines[line].spans);
            let (rest, right, _) = cut(spans, part.end);
            let (left, mut middle, _) = cut(rest, part.start);
            for span in &mut middle {
                span.marks.retain(|m| m != mark);
                if on {
                    span.marks.push(mark.clone());
                }
            }
            // Pieces that look the same again become one.
            let middle = middle.into_iter().fold(Vec::new(), |all, s| join(all, vec![s], true));
            self.lines[line].spans = join(join(left, middle, true), right, true);
        }
    }

    /// The part of the text in a range, with its formatting.
    pub fn slice(&self, range: Range<usize>) -> Vec<Block> {
        let mut part = self.clone();
        part.remove(range.end..self.len());
        part.remove(0..range.start);
        part.blocks()
    }

    /// Puts formatted text in at a place. Returns the place after it.
    pub fn insert_blocks(&mut self, place: usize, blocks: &[Block]) -> usize {
        let new = Self::read(blocks);
        let (at, along) = self.find(place);
        let code = self.lines.get(at).is_some_and(|l| l.kind == Kind::Code);
        let long = new.len();
        if code {
            return self.insert(place, &new.text(), &[]);
        }
        let mut lines = new.lines;
        for line in lines.iter_mut().filter(|l| l.kind.is_list()) {
            line.list += self.lists;
        }
        self.lists += new.lists;
        let Some(here) = self.lines.get_mut(at) else { return place };
        let empty = here.len() == 0;
        let (left, right, _) = cut(std::mem::take(&mut here.spans), along);
        // One line goes into the line it is put in, unless that is empty.
        if lines.len() == 1 && !empty && lines[0].kind != Kind::Code {
            let middle = std::mem::take(&mut lines[0].spans);
            here.spans = join(join(left, middle, true), right, true);
            return place + long;
        }
        let tail = Line { spans: right, hollow: Vec::new(), ..here.clone() };
        here.spans = left;
        let mut index = at + 1;
        if along == 0 {
            // Nothing stands before it.
            lines[0].hollow = std::mem::take(&mut here.hollow);
            self.lines.remove(at);
            index = at;
        }
        let count = lines.len();
        self.lines.splice(index..index, lines);
        if tail.spans.iter().any(|s| !s.text.is_empty()) {
            self.lines.insert(index + count, tail);
        }
        self.start_of(index) + long
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(text: &str, marks: &[Mark]) -> Span {
        Span { text: text.into(), marks: marks.to_vec() }
    }

    /// Something of every kind, cut into spans in ways the editor never would.
    fn everything() -> Vec<Block> {
        let centre = Some(Align::Center);
        vec![
            Block::Heading { spans: vec![span("Core ", &[]), span("move", &[Mark::Italic])], align: centre },
            Block::Bullets { items: vec![], align: None },
            Block::Subheading { spans: vec![span("Friday", &[])], align: Some(Align::Left) },
            Block::Paragraph {
                spans: vec![
                    span("Swap ", &[]),
                    span("the ", &[]),
                    span("uplinks", &[Mark::Bold, Mark::Other("blink".into())]),
                    span("", &[Mark::Code]),
                    span(" on ", &[]),
                    span("Gi0/1", &[Mark::Code]),
                    span(" first.\nThen rest.", &[]),
                ],
                align: Some(Align::Right),
            },
            Block::Bullets { items: vec![vec![span("One", &[Mark::Bold])], vec![]], align: None },
            Block::Bullets { items: vec![vec![span("Another list", &[])]], align: None },
            Block::Numbers { items: vec![vec![span("First", &[])], vec![span("Second", &[])]], align: None },
            Block::Code { text: "show version\nshow run".into() },
            Block::Paragraph { spans: vec![], align: None },
        ]
    }

    #[test]
    fn reading_and_writing_a_note_changes_nothing() {
        assert_eq!(Prose::read(&everything()).blocks(), everything());
        let last = vec![Block::Numbers { items: vec![], align: None }];
        assert_eq!(Prose::read(&last).blocks().last(), last.last());
    }

    #[test]
    fn changing_a_word_changes_only_that_word() {
        let mut prose = Prose::read(&everything());
        let at = prose.text().find("uplinks").unwrap();
        let marks = prose.marks_at(at + 3);
        prose.remove(at..at + 7);
        prose.insert(at, "power leads", &marks);
        let mut wanted = everything();
        if let Block::Paragraph { spans, .. } = &mut wanted[3] {
            spans[2].text = "power leads".into();
            // The empty span beside the word goes with it.
            spans.remove(3);
        }
        assert_eq!(prose.blocks(), wanted);

        // In the middle of a span, nothing around it is cut up either.
        let mut prose = Prose::read(&everything());
        let at = prose.text().find("run").unwrap();
        prose.remove(at..at + 3);
        prose.insert(at, "vlan", &[]);
        let mut wanted = everything();
        wanted[7] = Block::Code { text: "show version\nshow vlan".into() };
        assert_eq!(prose.blocks(), wanted);
    }

    #[test]
    fn lists_go_on_and_end_with_an_empty_item() {
        let mut prose = Prose::read(&[]);
        let at = prose.insert(0, "Friday\n- Swap the leads\nCheck", &[]);
        let at = prose.break_at(at);
        let at = prose.break_at(at);
        prose.insert(at, "Go home", &[]);
        let paragraph = |text| Block::Paragraph { spans: vec![span(text, &[])], align: None };
        let items = vec![vec![span("Swap the leads", &[])], vec![span("Check", &[])]];
        assert_eq!(
            prose.blocks(),
            [paragraph("Friday"), Block::Bullets { items, align: None }, paragraph("Go home")]
        );
    }

    #[test]
    fn a_mark_goes_on_part_of_a_line_and_comes_off_again() {
        let mut prose = Prose::read(&everything());
        let at = prose.text().find("Second").unwrap();
        prose.toggle_mark(at + 1..at + 4, &Mark::Bold);
        assert!(
            prose.has_mark(&(at + 1..at + 4), &Mark::Bold) && !prose.has_mark(&(at..at + 4), &Mark::Bold)
        );
        assert_ne!(prose.blocks(), everything());
        prose.toggle_mark(at + 1..at + 4, &Mark::Bold);
        assert_eq!(prose.blocks(), everything());
    }

    #[test]
    fn a_kind_can_be_given_and_taken_back() {
        let mut prose = Prose::read(&everything());
        let at = prose.text().find("show version").unwrap();
        prose.set_kind(at..at + 15, Kind::Number);
        assert_eq!((prose.number(prose.find(at).0), prose.number(prose.find(at + 14).0)), (3, 4));
        prose.set_kind(at..at + 15, Kind::Code);
        assert_eq!(prose.blocks(), everything());
        // A second bullet taken out of its list leaves two lists around it.
        let mut prose = Prose::read(&[]);
        prose.insert(0, "- a\nb\nc", &[]);
        prose.set_kind(2..2, Kind::Bullet);
        assert_eq!(prose.blocks().len(), 3);
        prose.set_kind(2..2, Kind::Bullet);
        assert_eq!(prose.blocks().len(), 1);
    }

    #[test]
    fn a_copied_part_goes_in_with_its_formatting() {
        let prose = Prose::read(&everything());
        let at = prose.text().find("uplinks").unwrap();
        let word = prose.slice(at..at + 7);
        let mut other =
            Prose::read(&[Block::Paragraph { spans: vec![span("Check the .", &[])], align: None }]);
        assert_eq!(other.insert_blocks(10, &word), 17);
        assert_eq!(other.text(), "Check the uplinks.");
        assert!(other.has_mark(&(10..17), &Mark::Bold) && !other.has_mark(&(0..10), &Mark::Bold));
        let mut fresh = Prose::read(&[]);
        assert_eq!(fresh.insert_blocks(0, &everything()), fresh.len());
        assert_eq!(fresh.text(), prose.text());
    }

    #[test]
    fn any_edits_at_all_keep_the_words_in_step() {
        // The words must always be what the same edits make of plain text.
        let mut prose = Prose::read(&everything());
        let mut dice = 7usize;
        let mut roll = |n: usize| {
            dice = dice.wrapping_mul(1_103_515_245).wrapping_add(12_345) & 0x7fff_ffff;
            (dice >> 8) % n.max(1)
        };
        for _ in 0..3000 {
            let mut words = prose.text();
            let (a, b) = (roll(words.len() + 1), roll(words.len() + 1));
            let range = a.min(b)..a.max(b).min(a.min(b) + 9);
            match roll(6) {
                0 | 1 => {
                    prose.remove(range.clone());
                    words.replace_range(range, "");
                }
                2 => {
                    let marks = prose.marks_at(range.start);
                    prose.insert(range.start, "xy", &marks);
                    words.insert_str(range.start, "xy");
                }
                3 => prose.toggle_mark(range, &Mark::Bold),
                4 => prose.set_align(range, Align::Center),
                _ => {
                    let kinds = [Kind::Paragraph, Kind::Bullet, Kind::Number, Kind::Code, Kind::Heading];
                    prose.set_kind(range, kinds[roll(5)]);
                }
            }
            assert_eq!(prose.text(), words);
            assert_eq!(prose.len(), words.len());
            assert_eq!(Prose::read(&prose.blocks()).text(), words);
            if words.is_empty() {
                prose = Prose::read(&everything());
            }
        }
    }
}
