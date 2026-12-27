//! What a drawing asks for, found out from its text. Reading it for real makes it whole in
//! memory, with every piece that is used again written out again, so this comes first.

use std::collections::HashMap;

use resvg::usvg::roxmltree::{Document, Node, NodeId, ParsingOptions};
use svgtypes::{PathParser, PathSegment, Transform, ViewBox};

use crate::PictureError;

/// The largest number a drawing may work with. Those of a map in millimetres are smaller.
const FARTHEST: f64 = 1e9;
/// Corners and curves a drawing may come to when everything is written out.
const MOST: f64 = 6e6;
/// How deeply it may nest then.
const DEEPEST: usize = 1024;
/// Corners in the outline of a letter, about.
const LETTER: f64 = 30.;
/// What a dash comes to, in corners.
const DASH: f64 = 6.;
/// What belongs to one element alone, and not to those inside it.
const OWN: [&str; 3] = ["clipPath", "mask", "filter"];
/// How exactly the reader follows an arc.
const ROUND: f64 = 0.1;

/// Refuses a drawing that would be endless to read.
pub(crate) fn check(text: &str) -> Result<(), PictureError> {
    let options = ParsingOptions { allow_dtd: true, ..Default::default() };
    let document = Document::parse_with_options(text, options).map_err(|_| PictureError::Damaged)?;
    let mut look = Look { ids: HashMap::new(), known: HashMap::new(), dash: None, size: 0., scale: 1. };
    let mut styles = String::new();
    for node in document.descendants().filter(Node::is_element) {
        if let Some(id) = node.attribute("id") {
            look.ids.entry(id).or_insert(node);
        }
        if node.tag_name().name() == "style" {
            styles.extend(node.descendants().filter_map(|n| n.text()));
        }
        for a in node.attributes() {
            let far = match a.name() {
                "d" | "points" | "transform" | "gradientTransform" | "patternTransform" | "viewBox" => {
                    is_far(a.value(), false)
                }
                "href" | "id" | "class" => false,
                _ => a.namespace().is_none() && is_far(a.value(), true),
            };
            if far {
                return Err(PictureError::TooFar);
            }
        }
    }
    if is_far(&styles, true) {
        return Err(PictureError::TooFar);
    }
    // Colours and arrowheads are handed down, so each may belong to any shape. The styles may give
    // anything to any.
    let mut shared: Vec<&str> = links(&styles).collect();
    for node in document.descendants().filter(Node::is_element) {
        shared.extend(node.attributes().flat_map(|a| links(a.value())).filter(|id| {
            let kind = look.ids.get(id).map(|n| n.tag_name().name());
            !kind.is_some_and(|kind| OWN.contains(&kind))
        }));
    }
    look.dash = dashes(&styles);
    look.scale = scaled(&styles);
    let root = document.root_element();
    let sides = ["width", "height"].map(|a| root.attribute(a).map_or(0., first));
    // Without a size it is as large as it says inside.
    look.size = sides.into_iter().fold(100., f64::max);
    shared.sort_unstable();
    shared.dedup();
    let (mut arrow, mut colour) = (0f64, 0f64);
    for id in shared {
        if let Some(node) = look.ids.get(id).copied() {
            let weight = look.weigh(node, 0)?;
            if weight.reach > FARTHEST {
                return Err(PictureError::TooFar);
            }
            let heaviest = if node.tag_name().name() == "marker" { &mut arrow } else { &mut colour };
            *heaviest = heaviest.max(weight.whole());
        }
    }
    let all = look.weigh(root, 0)?;
    if all.reach * look.scale > FARTHEST {
        return Err(PictureError::TooFar);
    }
    if all.whole() + all.corners * arrow + all.shapes * colour > MOST {
        Err(PictureError::TooSlow)
    } else {
        Ok(())
    }
}

/// The ids that text such as `url(#a)` names.
fn links(text: &str) -> impl Iterator<Item = &str> {
    text.split("url(").skip(1).filter_map(|rest| {
        let inside = rest.split(')').next()?.trim_matches(|c: char| c.is_whitespace() || "'\"".contains(c));
        inside.strip_prefix('#')
    })
}

#[derive(Clone, Copy, Default)]
struct Weight {
    corners: f64,
    shapes: f64,
    /// How far anything in it reaches, after its transforms. The outline of something vast is
    /// followed as closely as that of something small.
    reach: f64,
}

impl Weight {
    fn whole(self) -> f64 {
        self.corners + self.shapes
    }

    fn add(&mut self, other: Self) {
        self.corners += other.corners;
        self.shapes += other.shapes;
        self.reach = self.reach.max(other.reach);
    }
}

struct Look<'a, 'b> {
    ids: HashMap<&'a str, Node<'a, 'b>>,
    /// What is known of a part, and how deep it goes. Empty while it is being weighed.
    known: HashMap<NodeId, Option<(Weight, usize)>>,
    /// The finest dashes in the styles, which may be for anything.
    dash: Option<f64>,
    /// The size of the drawing itself, and what the styles make larger.
    size: f64,
    scale: f64,
}

impl<'a, 'b> Look<'a, 'b> {
    fn weigh(&mut self, node: Node<'a, 'b>, depth: usize) -> Result<Weight, PictureError> {
        Ok(self.part(node, depth)?.0)
    }

    fn part(&mut self, node: Node<'a, 'b>, depth: usize) -> Result<(Weight, usize), PictureError> {
        if depth > DEEPEST {
            return Err(PictureError::TooDeep);
        }
        match self.known.get(&node.id()) {
            Some(Some((_, deep))) if depth + deep > DEEPEST => return Err(PictureError::TooDeep),
            Some(Some(known)) => return Ok(*known),
            // It holds itself, which the reader leaves out.
            Some(None) => return Ok((Weight::default(), 0)),
            None => {}
        }
        self.known.insert(node.id(), None);
        let mut weight = Weight { corners: self.own(node), shapes: 1., reach: extent(node) };
        let mut deep = 0;
        let used = node.attributes().find(|a| node.tag_name().name() == "use" && a.name() == "href");
        let used = used.and_then(|a| self.ids.get(a.value().trim().strip_prefix('#')?).copied());
        let own = node.attributes().flat_map(|a| links(a.value())).filter_map(|id| self.ids.get(id).copied());
        let own: Vec<_> = own.filter(|n| OWN.contains(&n.tag_name().name())).collect();
        for inside in node.children().filter(Node::is_element).chain(used).chain(own) {
            let (more, further) = self.part(inside, depth + 1)?;
            weight.add(more);
            deep = deep.max(further + 1);
        }
        weight.reach = self.moved(node, used, weight.reach);
        self.known.insert(node.id(), Some((weight, deep)));
        Ok((weight, deep))
    }

    /// How far something reaches once the element around it has had its say.
    fn moved(&self, node: Node, used: Option<Node>, reach: f64) -> f64 {
        let mut reach = reach;
        // What is used may be fitted into another size.
        for fitted in [Some(node), used].into_iter().flatten() {
            let Some(view) = fitted.attribute("viewBox").and_then(|v| v.parse::<ViewBox>().ok()) else {
                continue;
            };
            let sides = [node, fitted]
                .into_iter()
                .flat_map(|n| SIDES[..4].iter().filter_map(move |a| n.attribute(*a)));
            let size = sides.map(first).fold(self.size, f64::max);
            reach *= (size / view.w.min(view.h)).max(1.);
        }
        let style = node.attribute("style").map_or(1., scaled);
        let own = node.attribute("transform").and_then(|t| t.parse::<Transform>().ok());
        own.map_or(reach, |t| reach * t.a.hypot(t.b).max(t.c.hypot(t.d)) + t.e.abs().max(t.f.abs())) * style
    }

    /// Corners and curves of one element, without what is inside.
    fn own(&self, node: Node) -> f64 {
        let number = |a: &str| node.attribute(a).map_or(0., first);
        let (corners, length) = match node.tag_name().name() {
            "path" => node.attribute("d").map_or((0., 0.), path),
            "polyline" | "polygon" => node.attribute("points").map_or((0., 0.), points),
            "rect" | "circle" | "ellipse" | "line" | "image" => {
                let sides = ["width", "height", "r", "rx", "ry", "x1", "y1", "x2", "y2"];
                (8., 7. * sides.into_iter().map(number).sum::<f64>())
            }
            "text" | "tspan" | "textPath" => {
                let letters =
                    node.children().filter_map(|n| n.text()).map(|t| t.chars().count()).sum::<usize>();
                (letters as f64 * LETTER, 0.)
            }
            _ => return 0.,
        };
        // Handed down from whatever it is in.
        let own = node.ancestors().find_map(|n| {
            let style = n.attribute("style").and_then(dashes);
            style.or_else(|| n.attribute("stroke-dasharray").map(round))
        });
        let dash = own.unwrap_or(f64::MAX).min(self.dash.unwrap_or(f64::MAX));
        // The reader stops at so many in one line.
        let count = if dash > 0. { (length / dash).min(1e6) } else { 0. };
        corners + count * DASH
    }
}

const SIDES: [&str; 13] = [
    "width",
    "height",
    "markerWidth",
    "markerHeight",
    "r",
    "rx",
    "ry",
    "x1",
    "y1",
    "x2",
    "y2",
    "stroke-width",
    "x",
];

/// How far one element reaches by itself, at most.
fn extent(node: Node) -> f64 {
    let sides = SIDES.into_iter().chain(["y", "cx", "cy"]).filter_map(|a| node.attribute(a)).map(first);
    let own = sides.sum::<f64>();
    let listed = match node.tag_name().name() {
        "path" => node.attribute("d").map_or(0., |d| path(d).1),
        "polyline" | "polygon" => node.attribute("points").map_or(0., |p| {
            let numbers = p.split(|c: char| c == ',' || c.is_whitespace());
            numbers.map(first).fold(0., f64::max)
        }),
        _ => 0.,
    };
    own + listed
}

/// How much larger a style makes things.
fn scaled(style: &str) -> f64 {
    let all = style.split("transform").skip(1).filter_map(|rest| {
        let value = rest.trim_start().strip_prefix(':')?.split([';', '}']).next()?;
        let numbers = value.split(|c: char| !(c.is_ascii_digit() || ".eE".contains(c)));
        Some(numbers.map(first).fold(1., f64::max))
    });
    all.fold(1., f64::max)
}

/// The number that text begins with, without its sign.
fn first(text: &str) -> f64 {
    let text = text.trim().trim_start_matches(['-', '+']);
    let end = text.find(|c: char| !(c.is_ascii_digit() || ".eE-+".contains(c))).unwrap_or(text.len());
    text[..end].trim_end_matches(['e', 'E']).parse().unwrap_or(0.)
}

/// How long one dash with its gap is, about.
fn round(text: &str) -> f64 {
    let numbers = text.split(|c: char| c == ',' || c.is_whitespace()).filter(|n| !n.is_empty());
    let (count, sum) = numbers.fold((0., 0.), |(count, sum), n| (count + 1., sum + first(n)));
    if count > 0. { 2. * sum / count } else { 0. }
}

/// The finest dashes that a style asks for.
fn dashes(style: &str) -> Option<f64> {
    let all = style.split("stroke-dasharray").skip(1).filter_map(|rest| {
        let value = rest.trim_start().strip_prefix(':')?;
        Some(round(value.split([';', '}', '"']).next()?)).filter(|round| *round > 0.)
    });
    all.reduce(f64::min)
}

fn points(text: &str) -> (f64, f64) {
    let numbers = text.split(|c: char| c == ',' || c.is_whitespace()).filter(|n| !n.is_empty());
    let numbers: Vec<f64> = numbers.map(|n| n.parse().unwrap_or(0.)).collect();
    let corners = numbers.as_chunks::<2>().0;
    let length: f64 = corners.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
    (corners.len() as f64, 2. * length)
}

/// Its corners and curves, and how long it is at most.
fn path(d: &str) -> (f64, f64) {
    let (mut x, mut y, mut start) = (0f64, 0f64, (0., 0.));
    let (mut corners, mut length) = (0., 0.);
    for segment in PathParser::from(d).map_while(Result::ok) {
        let (from_x, from_y) = if segment.is_abs() { (0., 0.) } else { (x, y) };
        let far = |a: f64, b: f64| (from_x + a - x).hypot(from_y + b - y);
        corners += 1.;
        // How far a curve may go out of its way.
        let mut detour = 0.;
        let to = match segment {
            PathSegment::MoveTo { x: a, y: b, .. } => {
                start = (from_x + a, from_y + b);
                (x, y) = start;
                continue;
            }
            PathSegment::HorizontalLineTo { x: a, .. } => (from_x + a, y),
            PathSegment::VerticalLineTo { y: b, .. } => (x, from_y + b),
            PathSegment::ClosePath { .. } => start,
            PathSegment::EllipticalArc { rx, ry, x: a, y: b, .. } => {
                corners += arc(rx.abs(), ry.abs(), far(a, b));
                detour = 7. * rx.abs().max(ry.abs()).max(far(a, b));
                (from_x + a, from_y + b)
            }
            PathSegment::CurveTo { x1, y1, x2, y2, x: a, y: b, .. } => {
                detour = 2. * (far(x1, y1) + far(x2, y2));
                (from_x + a, from_y + b)
            }
            PathSegment::SmoothCurveTo { x2: x1, y2: y1, x: a, y: b, .. }
            | PathSegment::Quadratic { x1, y1, x: a, y: b, .. } => {
                detour = 2. * far(x1, y1);
                (from_x + a, from_y + b)
            }
            PathSegment::LineTo { x: a, y: b, .. } | PathSegment::SmoothQuadratic { x: a, y: b, .. } => {
                (from_x + a, from_y + b)
            }
        };
        length += (to.0 - x).hypot(to.1 - y) + detour;
        (x, y) = to;
    }
    (corners, length)
}

/// The most pieces that an arc is cut into. One too small to reach its end is made larger.
fn arc(rx: f64, ry: f64, across: f64) -> f64 {
    let (small, large) = (rx.min(ry), rx.max(ry));
    if small <= 0. {
        return 1.;
    }
    let pieces = (1.2 * large * (across / small).max(1.) / ROUND).powf(1. / 6.);
    if pieces.is_finite() { pieces.max(4.) } else { MOST }
}

/// Whether text has a number that is too large. In `words`, digits that belong to a name or
/// a colour are not numbers.
fn is_far(text: &str, words: bool) -> bool {
    let bytes = text.as_bytes();
    let (mut at, mut before) = (0, b' ');
    while let Some(&c) = bytes.get(at) {
        if !(c.is_ascii_digit() || c == b'.') {
            before = c;
            at += 1;
            continue;
        }
        let mut end = at;
        let mut dots = 0;
        while let Some(&c) = bytes.get(end) {
            dots += usize::from(c == b'.');
            if !(c.is_ascii_digit() || c == b'.' && dots < 2) {
                break;
            }
            end += 1;
        }
        if bytes.get(end).is_some_and(|c| c.eq_ignore_ascii_case(&b'e')) {
            let sign = usize::from(bytes.get(end + 1).is_some_and(|c| b"+-".contains(c)));
            let digits = bytes[(end + 1 + sign).min(bytes.len())..].iter().take_while(|c| c.is_ascii_digit());
            let digits = digits.count();
            if digits > 0 {
                end += 1 + sign + digits;
            }
        }
        let named =
            words && (before.is_ascii_alphabetic() || before == b'_' || before == b'#' || before >= 128);
        // Digits that do not make a number are not one.
        if !named && text.get(at..end).and_then(|n| n.parse::<f64>().ok()).is_some_and(|n| n.abs() > FARTHEST)
        {
            return true;
        }
        before = if named { b'_' } else { b'0' };
        at = end.max(at + 1);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_that_lead_nowhere_are_told_from_names_and_colours() {
        for far in ["M0 0L1e10 0", "2949672954", "0-1e38", "1.5.2e30", "scale(99999999999)"] {
            assert!(is_far(far, false), "{far}");
        }
        for fine in ["M0 0L5500000.25 1e-40", "1e", "1e+", ".", "..", "9e8", ""] {
            assert!(!is_far(fine, false), "{fine}");
        }
        assert!(is_far("fill:red;stroke-width:1e12", true));
        assert!(!is_far(".st20261226123456{fill:#99999999999} a_12345678901", true));
    }

    #[test]
    fn an_arc_counts_for_what_it_becomes() {
        assert!(arc(10., 10., 14.) < 5.);
        assert!(arc(1., 1e9, 1e9) > 500.);
        let (corners, length) = path("M0 0A10 10 0 0 1 9 9a10 10 0 0 1 9 9zH4v5");
        assert!((corners - 14.).abs() < 1. && (100. ..300.).contains(&length), "{corners} {length}");
        assert_eq!(path("M1 1h3v4zm9 9l0-2"), (6., 14.));
        assert_eq!(points("0,0 3,4 3 0"), (3., 18.));
    }

    #[test]
    fn dashes_are_found_wherever_they_are_said() {
        assert_eq!(dashes(".a{stroke-dasharray:4,2}.b{ stroke-dasharray : 1 1 }"), Some(2.));
        assert_eq!(dashes("fill:red;stroke-dasharray:none"), None);
        assert_eq!((round("3"), round("1 2 3"), round("")), (6., 4., 0.));
    }
}
