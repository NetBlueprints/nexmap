//! What a plan says about its scale. It is written for people, so this only ever suggests.

/// A scale that is written on the page.
#[derive(Clone, Debug, PartialEq)]
pub struct Scale {
    /// Millimetres of the building to a millimetre of this paper.
    pub ratio: f64,
    /// As it is written.
    pub written: String,
    /// The paper it was meant for, when this one is another size. `ratio` allows for that.
    pub meant_for: Option<&'static str>,
}

/// A piece of text and where it begins, in hundredths of a millimetre.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Line {
    pub text: String,
    pub at: (f64, f64),
    pub size: f64,
}

/// How many are offered.
const MOST: usize = 5;
const PAPERS: [(&str, f64, f64); 11] = [
    ("A0", 1189., 841.),
    ("A1", 841., 594.),
    ("A2", 594., 420.),
    ("A3", 420., 297.),
    ("A4", 297., 210.),
    ("Letter", 279.4, 215.9),
    ("Tabloid", 431.8, 279.4),
    ("Arch C", 609.6, 457.2),
    ("Arch D", 914.4, 609.6),
    ("Arch E", 1219.2, 914.4),
    ("ANSI D", 863.6, 558.8),
];
/// What plans are drawn at.
const USUAL: [u32; 24] = [
    5, 10, 20, 25, 30, 40, 50, 75, 100, 125, 150, 200, 250, 300, 400, 500, 600, 750, 1000, 1250, 1500, 2000,
    2500, 5000,
];
/// The word before it, in the languages plans come in.
const WORDS: [&str; 9] =
    ["scale", "maßstab", "massstab", "échelle", "echelle", "escala", "scala", "schaal", "skala"];

pub(super) fn paper(width: f64, height: f64) -> Option<&'static str> {
    let (long, short) = (width.max(height), width.min(height));
    let near = |a: f64, b: f64| (a - b).abs() <= 3.;
    PAPERS.iter().find(|(_, l, s)| near(long, *l) && near(short, *s)).map(|(name, ..)| *name)
}

/// What the file itself says, and then what is written, the likeliest first.
pub(super) fn find(lines: &[Line], (width, height): (f64, f64), measured: Vec<Scale>) -> Vec<Scale> {
    let words: Vec<&Line> = lines.iter().filter(|line| has_word(&line.text)).collect();
    let mut found = Vec::new();
    for line in lines {
        for (scale, plain) in in_text(&line.text) {
            // In a title block the word often stands above or beside, in a cell of its own.
            let near = || {
                words.iter().any(|word| {
                    let (x, y) = (word.at.0 - line.at.0, word.at.1 - line.at.1);
                    x.hypot(y) < 9. * line.size.max(word.size)
                })
            };
            let named = has_word(&line.text) || near();
            if named || (plain && USUAL.iter().any(|n| f64::from(*n) == scale.ratio)) {
                found.push((named, scale));
            }
        }
    }
    // Details are drawn larger than the floor, and steep ramps look like scales.
    found.sort_by_key(|(named, scale)| (!*named, scale.ratio < 40.));
    let mut out: Vec<Scale> = measured;
    let long = width.max(height);
    // Only a whole sheet can have been made larger or smaller. A part of one was cut out.
    let whole = paper(width, height).is_some();
    for (_, mut scale) in found {
        if let Some((_, meant, _)) = PAPERS.iter().find(|(name, ..)| Some(*name) == scale.meant_for) {
            let factor = meant / long;
            if whole && (factor - 1.).abs() > 0.03 { scale.ratio *= factor } else { scale.meant_for = None }
        }
        if !out.iter().any(|other| (other.ratio / scale.ratio - 1.).abs() < 0.01) {
            out.push(scale);
        }
    }
    out.truncate(MOST);
    out
}

fn has_word(text: &str) -> bool {
    let text = text.to_lowercase();
    WORDS.iter().any(|word| text.contains(word)) || text.starts_with("m 1:") || text.starts_with("m1:")
}

/// Every scale in a piece of text, and whether it is written with a colon and so clear enough to
/// stand alone.
fn in_text(text: &str) -> Vec<(Scale, bool)> {
    let chars: Vec<char> = text
        .chars()
        .take(2000)
        .map(|c| match c {
            '″' | '”' | '“' => '"',
            '′' | '’' | '‘' => '\'',
            '∶' => ':',
            '\u{a0}' | '\u{202f}' | '\u{2009}' => ' ',
            c => c,
        })
        .collect();
    let mut out = Vec::new();
    for (at, c) in chars.iter().enumerate() {
        let found = match c {
            ':' | '/' => ratio(&chars, at),
            '=' => feet(&chars, at),
            _ => None,
        };
        let Some((from, to, ratio)) = found.filter(|(.., ratio)| (1. ..=100_000.).contains(ratio)) else {
            continue;
        };
        let written = |from: usize, to: usize| chars[from..to].iter().collect::<String>().trim().to_owned();
        let (meant_for, to) = match sheet(&chars, to) {
            Some((name, end)) => (Some(name), end),
            None => (None, to),
        };
        out.push((Scale { ratio, written: written(from, to), meant_for }, *c != '/'));
    }
    out
}

fn back_over(chars: &[char], mut at: usize, what: impl Fn(char) -> bool) -> usize {
    while at > 0 && what(chars[at - 1]) {
        at -= 1;
    }
    at
}

fn on_over(chars: &[char], mut at: usize, what: impl Fn(char) -> bool) -> usize {
    while at < chars.len() && what(chars[at]) {
        at += 1;
    }
    at
}

/// `1:50`, `1 : 1,000` and, beside the word, `1/50`.
fn ratio(chars: &[char], at: usize) -> Option<(usize, usize, f64)> {
    let space = |c: char| c == ' ';
    let one = back_over(chars, at, space).checked_sub(1)?;
    if chars[one] != '1' {
        return None;
    }
    let before = one.checked_sub(1).map(|i| chars[i]);
    if before.is_some_and(|c| c.is_alphanumeric() && !matches!(c, 'M' | 'm') || ".,:/-".contains(c)) {
        return None;
    }
    let from = on_over(chars, at + 1, space);
    let mut to = on_over(chars, from, |c| c.is_ascii_digit());
    let mut digits: String = chars[from..to].iter().collect();
    // Thousands may be set apart.
    let three = |at: usize| on_over(chars, at, |c| c.is_ascii_digit()) == at + 3;
    if digits.len() < 3 && chars.get(to).is_some_and(|c| ",. '".contains(*c)) && three(to + 1) {
        digits.extend(&chars[to + 1..to + 4]);
        to += 4;
    }
    let more = chars.get(to).is_some_and(|c| c.is_alphanumeric() || ":/\"".contains(*c))
        || (chars.get(to).is_some_and(|c| ".,".contains(*c))
            && chars.get(to + 1).is_some_and(char::is_ascii_digit));
    if digits.len() > 6 || digits.starts_with('0') || more {
        return None;
    }
    Some((one, to, digits.parse().ok()?))
}

/// `1/4" = 1'-0"` and `1" = 20'`.
fn feet(chars: &[char], at: usize) -> Option<(usize, usize, f64)> {
    let space = |c: char| c == ' ';
    let quote = back_over(chars, at, space).checked_sub(1).filter(|i| chars[*i] == '"')?;
    let from = back_over(chars, quote, |c| c.is_ascii_digit() || " /.".contains(c));
    let inches: String = chars[from..quote].iter().collect();
    let inches: f64 = inches.split_whitespace().map(number).sum::<Option<f64>>()?;
    let right = on_over(chars, at + 1, space);
    let end = on_over(chars, right, |c| c.is_ascii_digit() || c == '.');
    let feet: f64 = chars[right..end].iter().collect::<String>().parse().ok()?;
    if chars.get(end) != Some(&'\'') || inches <= 0. {
        return None;
    }
    let to = on_over(chars, end + 1, |c| c.is_ascii_digit() || "- \"".contains(c));
    Some((from, to, feet * 12. / inches))
}

fn number(text: &str) -> Option<f64> {
    match text.split_once('/') {
        Some((a, b)) => Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok().filter(|b| *b > 0.)?),
        None => text.parse().ok(),
    }
}

/// `@ A1` or `(A1)` close behind.
fn sheet(chars: &[char], from: usize) -> Option<(&'static str, usize)> {
    let end = chars.len().min(from + 12);
    (from..end).find_map(|at| {
        let before = at.checked_sub(1).is_none_or(|i| !chars[i].is_alphanumeric());
        let after = chars.get(at + 2).is_none_or(|c| !c.is_alphanumeric());
        let name = PAPERS[..5].iter().map(|(name, ..)| *name).find(|name| {
            chars[at] == 'A' && chars.get(at + 1).copied() == name.chars().nth(1) && before && after
        })?;
        let end = at + 2 + usize::from(chars.get(at + 2) == Some(&')'));
        Some((name, end))
    })
}

/// Millimetres in a unit, as a file names it.
pub(super) fn unit(name: &str) -> Option<f64> {
    Some(match name.trim().to_lowercase().as_str() {
        "mm" | "millimeters" | "millimetres" => 1.,
        "cm" => 10.,
        "m" | "meters" | "metres" => 1000.,
        "km" => 1e6,
        "in" | "inch" | "inches" | "\"" => 25.4,
        "ft" | "feet" | "foot" | "'" | "ft-in" => 304.8,
        "yd" => 914.4,
        "mi" => 1_609_344.,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(text: &str) -> Option<(f64, String)> {
        in_text(text).into_iter().next().map(|(scale, _)| (scale.ratio, scale.written))
    }

    #[test]
    fn scales_are_read_as_people_write_them() {
        for (text, ratio, written) in [
            ("Scale 1:50", 50., "1:50"),
            ("M1:100", 100., "1:100"),
            ("1 : 200", 200., "1 : 200"),
            ("ÉCHELLE 1/50", 50., "1/50"),
            ("Maßstab 1:1.000", 1000., "1:1.000"),
            ("1:1,250 @ A1", 1250., "1:1,250 @ A1"),
            ("Scale: 1:100 (A3)", 100., "1:100 (A3)"),
            ("SCALE 1/4\" = 1'-0\"", 48., "1/4\" = 1'-0\""),
            ("1/8”=1’", 96., "1/8\"=1'"),
            ("1 1/2\" = 1'-0\"", 8., "1 1/2\" = 1'-0\""),
            ("1\" = 20'", 240., "1\" = 20'"),
        ] {
            assert_eq!(one(text), Some((ratio, written.to_owned())), "{text}");
        }
        for text in [
            "11:50",
            "1:50:22",
            "21/12/2026",
            "2:50",
            "1:0",
            "1:",
            ":",
            "=",
            "\"=",
            "a=b",
            "1/0\" = 1'",
            "1:100000000000000",
            "v1:50b",
        ] {
            assert_eq!(one(text), None, "{text}");
        }
    }

    fn line(text: &str, x: f64, y: f64) -> Line {
        Line { text: text.into(), at: (x, y), size: 250. }
    }

    #[test]
    fn the_scale_of_the_plan_comes_before_details_and_ramps() {
        let a3 = (420., 297.);
        let found = |lines: &[Line], size| -> Vec<f64> {
            find(lines, size, Vec::new()).iter().map(|scale| scale.ratio).collect()
        };
        let lines = [
            line("Ramp 1:12", 100., 100.),
            line("Detail 1:5", 9000., 100.),
            line("1:200 key plan", 20_000., 100.),
            line("SCALE", 30_000., 28_000.),
            line("1:50", 30_000., 28_500.),
        ];
        assert_eq!(found(&lines, a3), [50., 200., 5.]);
        // Drawn for a larger sheet and printed on this one.
        let lines = [line("Scale 1:50 @ A1", 0., 0.)];
        let scales = find(&lines, a3, Vec::new());
        assert!((scales[0].ratio - 100.).abs() < 0.2 && scales[0].meant_for == Some("A1"), "{scales:?}");
        let scales = find(&lines, (841., 594.), Vec::new());
        assert_eq!((scales[0].ratio, scales[0].meant_for), (50., None));
        assert_eq!(find(&lines, (300., 233.), Vec::new())[0].ratio, 50.);
        // A date is none, and neither is a slash without the word.
        assert_eq!(found(&[line("1/50", 0., 0.)], a3), [0.; 0]);
        assert_eq!((paper(297., 420.), paper(300., 300.)), (Some("A3"), None));
    }
}
