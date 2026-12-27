//! Colours. Those from a file are parsed into numbers, never copied as text, so
//! nothing in a colour field can reach the output.

use nexmap_art::Rgb;

/// Near-black ink, for headings and names.
pub const INK: Rgb = [0x14, 0x14, 0x14];
/// Body text.
pub const BODY: Rgb = [0x3a, 0x3a, 0x3a];
/// Supporting text.
pub const MUTED: Rgb = [0x73, 0x73, 0x73];
/// A hairline edge.
pub const EDGE: Rgb = [0xd4, 0xd4, 0xd4];
/// A lighter edge, between rows.
pub const RULE: Rgb = [0xe6, 0xe6, 0xe6];
/// A wash behind headings.
pub const WASH: Rgb = [0xf7, 0xf7, 0xf7];
pub const WHITE: Rgb = [255; 3];
pub const BLACK: Rgb = [0; 3];
/// The one live colour.
pub const SPARK: Rgb = [0x25, 0x63, 0xeb];
pub const WARNING: Rgb = [0xb4, 0x53, 0x09];
pub const BAD: Rgb = [0xe1, 0x1d, 0x48];

/// Reads `#rgb`, `#rrggbb` (with or without transparency, which is dropped),
/// `rgb(…)` and the common colour names. Anything else is not a colour.
pub fn parse(text: &str) -> Option<Rgb> {
    let text = text.trim();
    if text.len() > 64 {
        return None;
    }
    if let Some(hex) = text.strip_prefix('#') {
        let digits: Vec<u8> = hex.chars().map(|c| c.to_digit(16).map(|d| d as u8)).collect::<Option<_>>()?;
        return match digits.as_slice() {
            [r, g, b] | [r, g, b, _] => Some([r * 17, g * 17, b * 17]),
            [a, b, c, d, e, f] | [a, b, c, d, e, f, _, _] => Some([a * 16 + b, c * 16 + d, e * 16 + f]),
            _ => None,
        };
    }
    let lower = text.to_ascii_lowercase();
    if let Some(inner) = lower.strip_prefix("rgb").map(|t| t.trim_start_matches('a').trim()) {
        let inner = inner.strip_prefix('(')?.strip_suffix(')')?;
        let mut parts = inner.split([',', ' ', '/']).filter(|p| !p.is_empty()).map(|p| {
            let (number, scale) = p.strip_suffix('%').map_or((p, 1.), |n| (n, 2.55));
            number.parse::<f64>().ok().filter(|n| n.is_finite()).map(|n| (n * scale).clamp(0., 255.) as u8)
        });
        return Some([parts.next()??, parts.next()??, parts.next()??]);
    }
    Some(match lower.as_str() {
        "black" => [0, 0, 0],
        "white" => [255, 255, 255],
        "red" => [220, 38, 38],
        "green" => [22, 163, 74],
        "blue" => [37, 99, 235],
        "yellow" => [234, 179, 8],
        "orange" => [234, 88, 12],
        "amber" => [245, 158, 11],
        "purple" | "violet" => [124, 58, 237],
        "pink" => [219, 39, 119],
        "cyan" | "aqua" => [6, 182, 212],
        "teal" => [13, 148, 136],
        "brown" => [133, 77, 14],
        "gray" | "grey" => [107, 114, 128],
        _ => return None,
    })
}

pub(crate) fn or(text: Option<&str>, fallback: Rgb) -> Rgb {
    text.and_then(parse).unwrap_or(fallback)
}

/// `colour` moved towards `to` by a share from 0 to 1.
pub(crate) fn mix(colour: Rgb, to: Rgb, share: f64) -> Rgb {
    let mut out = colour;
    for (c, t) in out.iter_mut().zip(to) {
        *c = (f64::from(*c) + (f64::from(t) - f64::from(*c)) * share.clamp(0., 1.)).round() as u8;
    }
    out
}

/// How light a colour looks, from 0 to 1.
pub(crate) fn lightness([r, g, b]: Rgb) -> f64 {
    (0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b)) / 255.
}

/// How far apart two colours are to the eye, from 1 to 21, as WCAG counts it.
pub(crate) fn contrast(a: Rgb, b: Rgb) -> f64 {
    let light = |colour: Rgb| {
        let [r, g, b] = colour.map(|c| {
            let c = f64::from(c) / 255.;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// A colour for small words on a ground: the same hue, darker or lighter as far as it
/// takes to read it.
pub(crate) fn readable(colour: Rgb, ground: Rgb) -> Rgb {
    let away = if contrast([0; 3], ground) > contrast([0xff; 3], ground) { [0; 3] } else { [0xff; 3] };
    let shades = (0..=20).map(|step| mix(colour, away, f64::from(step) / 20.));
    shades.into_iter().find(|shade| contrast(*shade, ground) >= 5.).unwrap_or(away)
}

/// A colour for lines and marks on a ground: moved away from it only as far as it takes to be
/// seen there.
pub(crate) fn seen(colour: Rgb, ground: Rgb) -> Rgb {
    let away = if contrast([0; 3], ground) > contrast([0xff; 3], ground) { [0; 3] } else { [0xff; 3] };
    let shades = (0..=20).map(|step| mix(colour, away, f64::from(step) / 20.));
    shades.into_iter().find(|shade| contrast(*shade, ground) >= 2.4).unwrap_or(away)
}

/// A plain name for a cable's colour, for labels printed in black.
pub fn name([r, g, b]: Rgb) -> &'static str {
    match [r, g, b] {
        [0xf5, 0x9e, 0x0b] => return "amber",
        [0x06, 0xb6, 0xd4] => return "cyan",
        [0x6b, 0x72, 0x80] => return "grey",
        [0x11, 0x18, 0x27] => return "black",
        _ => {}
    }
    let [r, g, b] = [r, g, b].map(|c| f64::from(c) / 255.);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (d, light) = (max - min, (max + min) / 2.);
    if light < 0.12 {
        return "black";
    } else if light > 0.94 {
        return "white";
    } else if d < 0.12 {
        return "grey";
    }
    let hue = 60.
        * if max == r {
            ((g - b) / d).rem_euclid(6.)
        } else if max == g {
            (b - r) / d + 2.
        } else {
            (r - g) / d + 4.
        };
    match hue {
        h if (15. ..48.).contains(&h) && light < 0.36 => "brown",
        h if !(15. ..345.).contains(&h) => {
            if light > 0.7 {
                "pink"
            } else {
                "red"
            }
        }
        h if h < 36. => "orange",
        h if h < 48. => "amber",
        h if h < 70. => "yellow",
        h if h < 165. => "green",
        h if h < 200. => "cyan",
        h if h < 252. => "blue",
        h if h < 290. => "violet",
        _ => "pink",
    }
}

/// How solid a colour is, from 0 to 1: the last part of `#rgba`, `#rrggbbaa` and
/// `rgba(r, g, b, a)`. Any other is solid.
pub fn solidity(text: &str) -> f64 {
    let text = text.trim();
    let Some(hex) = text.strip_prefix('#') else {
        let inner = text.split_once('(').and_then(|(_, inner)| inner.strip_suffix(')'));
        let last = inner.and_then(|inner| inner.split([',', ' ', '/']).filter(|p| !p.is_empty()).nth(3));
        let share = last.and_then(|p| match p.strip_suffix('%') {
            Some(n) => n.parse::<f64>().ok().map(|n| n / 100.),
            None => p.parse().ok(),
        });
        return share.filter(|n| n.is_finite()).map_or(1., |n| n.clamp(0., 1.));
    };
    let part = match hex.len() {
        _ if !hex.is_ascii() => None,
        4 => hex.get(3..).map(|digit| digit.repeat(2)),
        8 => hex.get(6..).map(str::to_owned),
        _ => None,
    };
    part.and_then(|p| u8::from_str_radix(&p, 16).ok()).map_or(1., |alpha| f64::from(alpha) / 255.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_ways_a_colour_is_written() {
        for text in ["#2563eb", "#2563EBcc", " #2563eb ", "rgb(37, 99, 235)", "rgba(37 99 235 / 0.5)"] {
            assert_eq!(parse(text), Some(SPARK), "{text}");
        }
        assert_eq!(parse("#fff"), Some(WHITE));
        assert_eq!(parse("White"), Some(WHITE));
    }

    #[test]
    fn a_wash_of_colour_is_read_however_it_is_written() {
        for (text, share) in [
            ("rgba(37, 99, 235, 0.08)", 0.08),
            ("rgba(37 99 235 / 50%)", 0.5),
            ("rgb(37, 99, 235)", 1.),
            ("rgba(1, 2, 3, 7)", 1.),
            ("rgba(1, 2, 3, x)", 1.),
            ("#2563eb80", 128. / 255.),
            ("#0008", 136. / 255.),
            ("#\u{e9}\u{e9}", 1.),
            ("blue", 1.),
            ("", 1.),
        ] {
            assert!((solidity(text) - share).abs() < 1e-9, "{text}: {}", solidity(text));
        }
    }

    #[test]
    fn refuses_what_is_not_a_colour() {
        for text in [
            "",
            "#12",
            "#ggg",
            "url(https://evil.example/x)",
            "red\"/><script>",
            "rgb(1,2)",
            "rgb(a,b,c)",
            "é#123",
        ] {
            assert_eq!(parse(text), None, "{text}");
        }
    }

    #[test]
    fn names_a_cable_colour_in_words() {
        let names = ["#2563EB", "#ffffff", "#ffff00", "#ff8800", "#00ff00", "#ff00aa", "#8b4513", "#6b7280"]
            .map(|c| name(parse(c).unwrap()));
        assert_eq!(names, ["blue", "white", "yellow", "orange", "green", "pink", "brown", "grey"]);
    }

    #[test]
    fn a_see_through_colour_says_how_much() {
        assert_eq!(
            (solidity("#2563eb"), solidity("#fff"), solidity("red"), solidity("#ééé")),
            (1., 1., 1., 1.)
        );
        assert!((solidity("#2563eb14") - 0.078).abs() < 0.001 && solidity("#fff0") == 0.);
    }
}
