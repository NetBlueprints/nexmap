//! Lays out and draws the text of a note.

use gpui_kit::{
    App, Bounds, FontStyle, FontWeight, Hsla, Pixels, SharedString, TextAlign, TextRun, Window, font, point,
    px,
};
use nexmap_model::{Align, Block, Mark, ObjectContent, Span};

use crate::theme::{MONO, SANS};

pub const PADDING: f64 = 10.;
const DEFAULT_SIZE: f64 = 13.;
const LEADING: f64 = 1.45;

struct Piece {
    text: String,
    marks: Vec<Mark>,
}

struct Paragraph {
    pieces: Vec<Piece>,
    /// Against the note's text size.
    scale: f64,
    weight: FontWeight,
    muted: bool,
    code: bool,
    align: Option<Align>,
}

fn paragraphs(blocks: &[Block]) -> Vec<Paragraph> {
    // Files are untrusted, and nobody reads a note this long on a diagram.
    const MOST: usize = 200;
    let clean = |text: &str| -> String {
        text.chars().map(|c| if c.is_control() && c != '\n' { ' ' } else { c }).take(4000).collect()
    };
    let pieces = |spans: &[Span], lead: Option<String>| -> Vec<Piece> {
        lead.into_iter()
            .map(|text| Piece { text, marks: Vec::new() })
            .chain(spans.iter().map(|s| Piece { text: clean(&s.text), marks: s.marks.clone() }))
            .collect()
    };
    let plain = |pieces, align: &Option<Align>| Paragraph {
        pieces,
        scale: 1.,
        weight: FontWeight::NORMAL,
        muted: false,
        code: false,
        align: align.clone(),
    };
    let mut out = Vec::new();
    for block in blocks {
        match block {
            Block::Heading { spans, align } => out.push(Paragraph {
                scale: 1.25,
                weight: FontWeight::SEMIBOLD,
                ..plain(pieces(spans, None), align)
            }),
            Block::Subheading { spans, align } => {
                out.push(Paragraph { muted: true, ..plain(pieces(spans, None), align) })
            }
            Block::Paragraph { spans, align } => out.push(plain(pieces(spans, None), align)),
            Block::Bullets { items, align } => {
                out.extend(items.iter().map(|i| plain(pieces(i, Some("•  ".into())), align)))
            }
            Block::Numbers { items, align } => out.extend(
                items.iter().enumerate().map(|(n, i)| plain(pieces(i, Some(format!("{}.  ", n + 1))), align)),
            ),
            Block::Code { text } => out.push(Paragraph {
                code: true,
                scale: 0.9,
                ..plain(vec![Piece { text: clean(text), marks: Vec::new() }], &None)
            }),
        }
        if out.len() >= MOST {
            break;
        }
    }
    out
}

/// Roughly how tall a note needs to be for its text. Close enough to size its box
/// without shaping any text.
pub fn height(content: &ObjectContent, width: f64) -> f64 {
    let ObjectContent::Text { blocks, font_size, .. } = content else { return 0. };
    let size = text_size(*font_size);
    let room = (width - 2. * PADDING).max(20.);
    let lines: f64 = paragraphs(blocks)
        .iter()
        .map(|p| {
            let letter = size * p.scale * if p.code { 0.6 } else { 0.51 };
            let text: String = p.pieces.iter().map(|p| p.text.as_str()).collect();
            let wrapped: f64 =
                text.split('\n').map(|l| (l.chars().count() as f64 * letter / room).ceil().max(1.)).sum();
            wrapped * size * p.scale * LEADING + 3.
        })
        .sum();
    lines + 2. * PADDING
}

fn text_size(size: Option<f64>) -> f64 {
    size.unwrap_or(DEFAULT_SIZE).clamp(8., 96.)
}

/// Draws a note's text inside its box.
#[allow(clippy::too_many_arguments)]
pub fn paint(
    content: &ObjectContent,
    area: Bounds<Pixels>,
    zoom: f64,
    ink: Hsla,
    muted: Hsla,
    window: &mut Window,
    cx: &mut App,
) {
    let ObjectContent::Text { blocks, font_size, .. } = content else { return };
    let pad = px((PADDING * zoom) as f32);
    let room = area.size.width - pad * 2.;
    let mut at = point(area.left() + pad, area.top() + pad);
    for p in paragraphs(blocks) {
        let size = px((text_size(*font_size) * p.scale * zoom) as f32);
        let mut text = String::new();
        let mut runs = Vec::new();
        for piece in &p.pieces {
            let has = |mark: &Mark| piece.marks.contains(mark);
            let mut font = font(if p.code || has(&Mark::Code) { MONO } else { SANS });
            font.weight = if has(&Mark::Bold) { FontWeight::SEMIBOLD } else { p.weight };
            if has(&Mark::Italic) {
                font.style = FontStyle::Italic;
            }
            text.push_str(&piece.text);
            runs.push(TextRun {
                len: piece.text.len(),
                font,
                color: if p.muted { muted } else { ink },
                background_color: None,
                underline: None,
                strikethrough: None,
            });
        }
        let leading = size * LEADING as f32;
        let align = match p.align {
            Some(Align::Center) => TextAlign::Center,
            Some(Align::Right) => TextAlign::Right,
            _ => TextAlign::Left,
        };
        let shaped = window.text_system().shape_text(SharedString::from(text), size, &runs, Some(room), None);
        for line in shaped.unwrap_or_default() {
            // Text that cannot be drawn is not worth failing a frame over.
            let bounds = Bounds { origin: at, size: gpui_kit::size(room, leading) };
            let _ = line.paint(at, leading, align, Some(bounds), window, cx);
            at.y += line.size(leading).height;
        }
        at.y += px((3. * zoom) as f32);
        if at.y > area.bottom() {
            break;
        }
    }
}

/// A note's words, for editing as plain text. A first line above a gap is its heading.
pub fn to_plain(content: &ObjectContent) -> (String, String) {
    let ObjectContent::Text { blocks, .. } = content else { return Default::default() };
    let join = |spans: &[Span]| spans.iter().map(|s| s.text.as_str()).collect::<String>();
    let mut heading = String::new();
    let mut lines = Vec::new();
    for (i, block) in blocks.iter().enumerate() {
        match block {
            Block::Heading { spans, .. } if i == 0 => heading = join(spans),
            Block::Heading { spans, .. }
            | Block::Subheading { spans, .. }
            | Block::Paragraph { spans, .. } => lines.push(join(spans)),
            Block::Bullets { items, .. } => lines.extend(items.iter().map(|i| format!("- {}", join(i)))),
            Block::Numbers { items, .. } => {
                lines.extend(items.iter().enumerate().map(|(n, i)| format!("{}. {}", n + 1, join(i))))
            }
            Block::Code { text } => lines.push(text.clone()),
        }
    }
    (heading, lines.join("\n"))
}

/// The blocks for plain text: lines that start with a dash become bullets.
pub fn from_plain(heading: &str, body: &str) -> Vec<Block> {
    let spans = |text: &str| vec![Span { text: text.to_owned(), marks: Vec::new() }];
    let mut blocks = Vec::new();
    if !heading.is_empty() {
        blocks.push(Block::Heading { spans: spans(heading), align: None });
    }
    for line in body.lines() {
        match (line.strip_prefix("- "), blocks.last_mut()) {
            (Some(item), Some(Block::Bullets { items, .. })) => items.push(spans(item)),
            (Some(item), _) => blocks.push(Block::Bullets { items: vec![spans(item)], align: None }),
            (None, _) => blocks.push(Block::Paragraph { spans: spans(line), align: None }),
        }
    }
    if blocks.is_empty() {
        blocks.push(Block::Paragraph { spans: spans(""), align: None });
    }
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_survives_the_round_trip() {
        let (heading, body) =
            ("Core move", "Friday night.\n- Swap the uplinks\n- Check the path\nThen go home.");
        let content = ObjectContent::Text {
            blocks: from_plain(heading, body),
            font_size: None,
            color: None,
            anchor: None,
            leader: None,
            rack_scope: None,
            role: None,
        };
        assert_eq!(to_plain(&content), (heading.to_owned(), body.to_owned()));
        assert!(height(&content, 120.) > height(&content, 400.));
    }
}
