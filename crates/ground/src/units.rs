//! Lengths as people write them, such as `3.5 m`, `350 cm`, `12 ft 6 in` or `12' 6"`.
//! Everything is kept in metres.

use nexmap_engine::LengthUnit;

const FOOT: f64 = 0.3048;
const INCH: f64 = 0.0254;
/// The longest length anybody needs on a floor, in metres.
const LONGEST: f64 = 100_000.;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LengthError {
    #[error("Type a length, such as 3.5 m, 350 cm or 12 ft 6 in.")]
    Empty,
    #[error("“{0}” is not a length NexMap can read. Write it like 3.5 m, 350 cm or 12 ft 6 in.")]
    NotALength(String),
    #[error("“{0}” can mean two lengths. Write it without the comma.")]
    Unclear(String),
    #[error("A length is more than nothing.")]
    Nothing,
    #[error("That is longer than 100 km. Check the length and its unit.")]
    TooLong,
}

/// The unit, in metres, and the one that a number after it is in when nothing is said.
fn unit(word: &str) -> Option<(f64, Option<f64>)> {
    Some(match word {
        "m" | "metre" | "metres" | "meter" | "meters" => (1., Some(0.01)),
        "cm" | "centimetre" | "centimetres" | "centimeter" | "centimeters" => (0.01, None),
        "mm" | "millimetre" | "millimetres" | "millimeter" | "millimeters" => (0.001, None),
        "ft" | "foot" | "feet" | "'" | "\u{2032}" | "\u{2019}" => (FOOT, Some(INCH)),
        "in" | "inch" | "inches" | "\"" | "\u{2033}" | "\u{201d}" | "''" => (INCH, None),
        _ => return None,
    })
}

/// A number, or a fraction such as `1/2`.
fn number(text: &str) -> Option<f64> {
    if let Some((above, below)) = text.split_once('/') {
        let whole = |t: &str| {
            (t.len() <= 4 && t.bytes().all(|b| b.is_ascii_digit())).then(|| t.parse::<f64>().ok())?
        };
        return Some(whole(above)? / whole(below).filter(|n| *n > 0.)?);
    }
    let sound = text.len() <= 20 && text.bytes().any(|b| b.is_ascii_digit());
    text.replace(',', ".").parse().ok().filter(|_| sound)
}

/// Reads a length. A number alone is in `usual`. Gives metres.
pub fn read(text: &str, usual: LengthUnit) -> Result<f64, LengthError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(LengthError::Empty);
    }
    let shown = || text.chars().take(40).collect::<String>();
    let fail = || LengthError::NotALength(shown());
    if text.len() > 100 {
        return Err(fail());
    }
    let is_number = |c: char| c.is_ascii_digit() || matches!(c, '.' | ',' | '/');
    let mut words: Vec<String> = Vec::new();
    let mut last = None;
    for c in text.to_lowercase().chars() {
        // Numbers, letters and marks each go on as long as they last.
        let kind = match c {
            c if c.is_whitespace() => 0,
            c if is_number(c) => 1,
            c if c.is_alphabetic() => 2,
            _ => 3,
        };
        match words.last_mut() {
            Some(word) if last == Some(kind) && kind > 0 => word.push(c),
            _ if kind > 0 => words.push(c.to_string()),
            _ => {}
        }
        last = Some(kind);
    }
    let mut total = 0.;
    // The smallest unit so far, and what a number without one is in.
    let (mut smallest, mut next) = (f64::INFINITY, Some(if usual == LengthUnit::Feet { FOOT } else { 1. }));
    let mut words = words.iter().map(String::as_str).peekable();
    while let Some(word) = words.next() {
        if let Some((_, after)) = word.split_once(',')
            && after.len() == 3
        {
            return Err(LengthError::Unclear(shown()));
        }
        let mut value = number(word).ok_or_else(fail)?;
        // "6 1/2"
        if let Some(part) = words.next_if(|w| w.contains('/')) {
            value += number(part).filter(|_| !word.contains('/')).ok_or_else(fail)?;
        }
        let (size, then) = match words.peek().and_then(|w| unit(w)) {
            Some(found) => {
                words.next();
                found
            }
            // Only the last one may leave its unit out.
            None if words.peek().is_none() => (next.ok_or_else(fail)?, None),
            None => return Err(fail()),
        };
        if size >= smallest {
            return Err(fail());
        }
        total += value * size;
        (smallest, next) = (size, then);
    }
    match total {
        t if !t.is_finite() || t > LONGEST => Err(LengthError::TooLong),
        t if t <= 0. => Err(LengthError::Nothing),
        // What is typed in inches is no whole number of anything here.
        t => Ok((t * 1e7).round() / 1e7),
    }
}

/// "3.25 m" or "12 ft 6 in".
pub fn show(metres: f64, unit: LengthUnit) -> String {
    if !metres.is_finite() {
        return String::new();
    }
    match unit {
        LengthUnit::Metres => format!("{} m", (metres * 100.).round() / 100.),
        LengthUnit::Feet => {
            let inches = (metres / INCH).round();
            let (feet, rest) = ((inches / 12.).trunc(), (inches % 12.).abs());
            match (feet == 0., rest == 0.) {
                (true, _) => format!("{} in", inches + 0.),
                (_, true) => format!("{feet} ft"),
                _ => format!("{feet} ft {rest} in"),
            }
        }
    }
}

/// "12.5 m²" or "135 sq ft".
pub fn show_area(square_metres: f64, unit: LengthUnit) -> String {
    if !square_metres.is_finite() {
        return String::new();
    }
    match unit {
        LengthUnit::Metres => format!("{} m\u{b2}", (square_metres * 10.).round() / 10.),
        LengthUnit::Feet => format!("{} sq ft", (square_metres / (FOOT * FOOT)).round()),
    }
}

#[cfg(test)]
mod tests {
    use LengthUnit::{Feet, Metres};

    use super::*;

    #[test]
    fn lengths_are_read_the_way_people_write_them() {
        for (text, metres) in [
            ("3.5 m", 3.5),
            ("3,5m", 3.5),
            (" 350 CM ", 3.5),
            ("3500mm", 3.5),
            ("3 m 50 cm", 3.5),
            ("3 m 50", 3.5),
            ("3.5 metres", 3.5),
            ("4", 4.),
            ("12 ft 6 in", 3.81),
            ("12' 6\"", 3.81),
            ("12'6", 3.81),
            ("12\u{2019} 6\u{201d}", 3.81),
            ("12 feet", 3.6576),
            ("6 1/2 in", 0.1651),
            ("12 ft 6 1/2 in", 3.8227),
            ("1/2 in", 0.0127),
            ("150\"", 3.81),
        ] {
            assert_eq!(read(text, Metres), Ok(metres), "{text}");
        }
        assert_eq!(read("10", Feet), Ok(3.048));
        assert_eq!(read("10 m", Feet), Ok(10.));
    }

    #[test]
    fn what_is_no_length_is_refused_in_words() {
        for text in [
            "door",
            "m",
            "3 m m",
            "-3 m",
            "3 parsecs",
            "6 in 2 ft",
            "3 4 m",
            "1/0 in",
            "1.2.3",
            "3 cm 4",
            "'",
            "1/2/3",
            "½",
        ] {
            assert!(
                matches!(read(text, Metres), Err(LengthError::NotALength(_))),
                "{text}: {:?}",
                read(text, Metres)
            );
        }
        assert_eq!(read("  ", Metres), Err(LengthError::Empty));
        assert_eq!(read("0 m", Metres), Err(LengthError::Nothing));
        assert_eq!(read("1,200 cm", Metres), Err(LengthError::Unclear("1,200 cm".into())));
        assert_eq!(read("200000 m", Metres), Err(LengthError::TooLong));
        assert!(read(&"9".repeat(90), Metres).is_err());
    }

    #[test]
    fn lengths_are_shown_so_that_they_can_be_read_again() {
        assert_eq!((show(3.254, Metres), show(3.81, Feet)), ("3.25 m".into(), "12 ft 6 in".into()));
        assert_eq!(
            (show(0.1, Feet), show(0.3048, Feet), show(0.3047, Feet)),
            ("4 in".into(), "1 ft".into(), "1 ft".into())
        );
        assert_eq!((show(f64::NAN, Feet), show(0., Feet)), (String::new(), "0 in".into()));
        assert_eq!(
            (show_area(12.52, Metres), show_area(12.5, Feet)),
            ("12.5 m\u{b2}".into(), "135 sq ft".into())
        );
        for inches in 1..2000 {
            let length = f64::from(inches) * INCH;
            assert!((read(&show(length, Feet), Metres).unwrap() - length).abs() < 1e-6);
        }
    }
}
