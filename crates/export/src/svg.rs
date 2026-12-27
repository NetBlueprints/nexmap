//! Writes a drawing as SVG. All text from a design passes through [`escape`], and
//! all numbers through `num`, on their way out.

use std::fmt::Write;

use nexmap_model::Rect;

use crate::{
    draw::{Affine, Anchor, Drawing, Group, Item, Paint, Seg, Text},
    fonts::{Font, Used},
};

/// Text made safe inside XML and HTML, in content and in quoted attributes.
/// Characters XML cannot carry are dropped.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if c < ' ' || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
    out
}

/// A number with at most three decimals. Anything not finite is 0.
struct Num(f64);

impl std::fmt::Display for Num {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let n = if self.0.is_finite() { (self.0 * 1000.).round() / 1000. } else { 0. };
        // Not "-0".
        write!(f, "{}", if n == 0. { 0. } else { n })
    }
}

fn num(n: f64) -> Num {
    Num(n)
}

fn hex([r, g, b]: nexmap_art::Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Whether the file carries its own fonts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fonts {
    /// Yes, cut down to the letters used, so that it looks the same everywhere.
    Embedded,
    /// No: whoever draws it has them.
    Named,
}

/// The drawing as a complete SVG file.
pub fn write(drawing: &Drawing, fonts: Fonts) -> String {
    let Rect { x, y, width, height } = drawing.view;
    let (width, height) = (width.max(1.), height.max(1.));
    let unit = drawing.unit.suffix();
    let mut out = String::with_capacity(64 * 1024);
    // Kerning is off so that text is exactly as wide as it was measured.
    let _ = write!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}{unit}" height="{h}{unit}" viewBox="{} {} {w} {h}" font-family="Geist, sans-serif" style="font-kerning:none;font-variant-ligatures:none;text-rendering:geometricPrecision">"#,
        num(x),
        num(y),
        w = num(width),
        h = num(height),
    );
    let title = crate::names::line(&drawing.title, 200);
    if !title.is_empty() {
        let _ = write!(out, "<title>{}</title>", escape(&title));
    }
    if fonts == Fonts::Embedded {
        let mut used = Used::default();
        drawing.each_text(&mut |t| used.add(t.font, &t.text));
        let css = used.css();
        if !css.is_empty() {
            let _ = write!(out, "<style>{css}</style>");
        }
    }
    if !drawing.symbols.is_empty() {
        out.push_str("<defs>");
        for (name, items) in &drawing.symbols {
            let _ = write!(out, r#"<g id="nx-{name}">"#);
            items.iter().for_each(|i| item(&mut out, i));
            out.push_str("</g>");
        }
        out.push_str("</defs>");
    }
    if let Some(ground) = drawing.ground {
        item(&mut out, &Item::rect(x, y, width, height, 0., Paint::fill(ground)));
    }
    drawing.items.iter().for_each(|i| item(&mut out, i));
    out.push_str("</svg>");
    out
}

fn paint(out: &mut String, paint: &Paint) {
    match paint.fill {
        Some((colour, opacity)) => {
            let _ = write!(out, r#" fill="{}""#, hex(colour));
            if opacity < 1. {
                let _ = write!(out, r#" fill-opacity="{}""#, num(opacity));
            }
        }
        None => out.push_str(r#" fill="none""#),
    }
    if let Some(stroke) = &paint.stroke {
        let _ = write!(out, r#" stroke="{}" stroke-width="{}""#, hex(stroke.colour), num(stroke.width));
        if stroke.opacity < 1. {
            let _ = write!(out, r#" stroke-opacity="{}""#, num(stroke.opacity));
        }
        if !stroke.dash.is_empty() {
            let dash: Vec<String> = stroke.dash.iter().map(|n| num(*n).to_string()).collect();
            let _ = write!(out, r#" stroke-dasharray="{}""#, dash.join(" "));
        }
        if stroke.round {
            out.push_str(r#" stroke-linecap="round" stroke-linejoin="round""#);
        }
    }
}

fn matrix(out: &mut String, Affine([a, b, c, d, e, f]): Affine) {
    let _ = match (a, b, c, d) {
        (1., 0., 0., 1.) => write!(out, r#" transform="translate({} {})""#, num(e), num(f)),
        // More decimals than a position: a small scale has large effects.
        _ => write!(out, r#" transform="matrix({a:.6} {b:.6} {c:.6} {d:.6} {} {})""#, num(e), num(f)),
    };
}

fn item(out: &mut String, item: &Item) {
    crate::progress::check();
    match item {
        Item::Path { segs, paint: p } => {
            out.push_str(r#"<path d=""#);
            for seg in segs {
                let _ = match seg {
                    Seg::Move(p) => write!(out, "M{} {}", num(p.x), num(p.y)),
                    Seg::Line(p) => write!(out, "L{} {}", num(p.x), num(p.y)),
                    Seg::Cubic(a, b, c) => write!(
                        out,
                        "C{} {} {} {} {} {}",
                        num(a.x),
                        num(a.y),
                        num(b.x),
                        num(b.y),
                        num(c.x),
                        num(c.y)
                    ),
                    Seg::Close => write!(out, "Z"),
                };
            }
            out.push('"');
            paint(out, p);
            out.push_str("/>");
        }
        Item::Rect { rect, radius, paint: p } => {
            let _ = write!(
                out,
                r#"<rect x="{}" y="{}" width="{}" height="{}""#,
                num(rect.x),
                num(rect.y),
                num(rect.width.max(0.)),
                num(rect.height.max(0.))
            );
            if *radius > 0. {
                let _ = write!(out, r#" rx="{}""#, num(*radius));
            }
            paint(out, p);
            out.push_str("/>");
        }
        Item::Ellipse { centre, radii, paint: p } => {
            let _ = write!(
                out,
                r#"<ellipse cx="{}" cy="{}" rx="{}" ry="{}""#,
                num(centre.x),
                num(centre.y),
                num(radii.x),
                num(radii.y)
            );
            paint(out, p);
            out.push_str("/>");
        }
        Item::Text(t) => text(out, t),
        Item::Image { at, href, opacity } => {
            // Never a link: opening the file would fetch it.
            if !nexmap_model::is_embedded_image(href) {
                return;
            }
            let _ = write!(
                out,
                r#"<image width="1" height="1" preserveAspectRatio="none" opacity="{}" href="{}""#,
                num(*opacity),
                escape(href)
            );
            matrix(out, *at);
            out.push_str("/>");
        }
        Item::Use { symbol, x, y, scale } => {
            let _ = write!(out, r##"<use href="#nx-{symbol}""##);
            matrix(out, Affine::place(*x, *y, *scale));
            out.push_str("/>");
        }
        Item::Group(group) => self::group(out, group),
    }
}

fn group(out: &mut String, group: &Group) {
    out.push_str("<g");
    if let Some(id) = &group.id {
        let _ = write!(out, r#" data-id="{}""#, escape(id));
    }
    if group.transform != Affine::NONE {
        matrix(out, group.transform);
    }
    out.push('>');
    if let Some(clip) = group.clip {
        // A nested view clips without needing an id that has to be unique.
        let _ = write!(
            out,
            r#"<svg x="{x}" y="{y}" width="{w}" height="{h}" viewBox="{x} {y} {w} {h}">"#,
            x = num(clip.x),
            y = num(clip.y),
            w = num(clip.width.max(0.)),
            h = num(clip.height.max(0.))
        );
    }
    group.items.iter().for_each(|i| item(out, i));
    if group.clip.is_some() {
        out.push_str("</svg>");
    }
    out.push_str("</g>");
}

fn text(out: &mut String, t: &Text) {
    if t.text.is_empty() {
        return;
    }
    let _ = write!(
        out,
        r#"<text x="{}" y="{}" font-size="{}" fill="{}""#,
        num(t.at.x),
        num(t.at.y),
        num(t.size),
        hex(t.colour)
    );
    if let Some(family) = &t.family {
        let _ = write!(out, r#" font-family="'{}'""#, escape(&family.replace(['\'', '\\'], "")));
    } else if t.font.family() != "Geist" {
        out.push_str(r#" font-family="Geist Mono, monospace""#);
    }
    if t.font != Font::Sans && t.font.weight() != 400 {
        let _ = write!(out, r#" font-weight="{}""#, t.font.weight());
    }
    match t.anchor {
        Anchor::Start => {}
        Anchor::Middle => out.push_str(r#" text-anchor="middle""#),
        Anchor::End => out.push_str(r#" text-anchor="end""#),
    }
    if t.italic {
        out.push_str(r#" font-style="italic""#);
    }
    if t.tracking != 0. {
        let _ = write!(out, r#" letter-spacing="{}""#, num(t.tracking));
    }
    if let Some((colour, width)) = t.halo {
        let _ = write!(
            out,
            r#" stroke="{}" stroke-width="{}" stroke-linejoin="round" paint-order="stroke""#,
            hex(colour),
            num(width)
        );
    }
    let _ = write!(out, r#" xml:space="preserve">{}</text>"#, escape(&t.text));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostile_text_cannot_leave_its_element() {
        let hostile = "\"/><script>alert(1)</script>&'\u{0}\u{1b}\u{ffff}";
        let safe = escape(hostile);
        assert_eq!(safe, "&quot;/&gt;&lt;script&gt;alert(1)&lt;/script&gt;&amp;&#39;");
        let drawing = Drawing {
            title: hostile.into(),
            items: vec![
                Item::group(Some(hostile.into()), vec![Item::Text(Text::new(f64::NAN, 0., 10., hostile))]),
                Item::Image { at: Affine::NONE, href: "https://evil.example/x.png".into(), opacity: 1. },
            ],
            ..Drawing::default()
        };
        let svg = write(&drawing, Fonts::Embedded);
        assert!(!svg.contains("<script") && !svg.contains("evil.example"), "{svg}");
        assert!(resvg::usvg::Tree::from_str(&svg, &Default::default()).is_ok());
    }

    #[test]
    fn numbers_are_short_and_always_finite() {
        let all = [1., 1.23456, -0.0001, f64::NAN, f64::INFINITY, 1e7].map(|n| num(n).to_string());
        assert_eq!(all, ["1", "1.235", "0", "0", "0", "10000000"]);
    }
}
