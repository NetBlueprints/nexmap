//! Small wording helpers, so counts and names read the same everywhere.

use std::{cmp::Ordering, collections::HashSet};

use nexmap_model::{DeviceType, Document};

/// "1 device", "3 devices".
pub fn plural(n: usize, one: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") }
}

/// A type in words, including types this version does not know.
pub fn type_label(device_type: &DeviceType) -> &str {
    match device_type {
        outlet if outlet.is_wall_outlet() => "Wall outlet",
        DeviceType::Other(text) if !text.trim().is_empty() => text,
        known => known.label(),
    }
}

/// "A", "A and B", "A, B and 3 others".
pub(crate) fn list_names<S: AsRef<str>>(names: &[S]) -> String {
    match names {
        [] => String::new(),
        [a] => a.as_ref().to_owned(),
        [a, b] => format!("{} and {}", a.as_ref(), b.as_ref()),
        [a, b, rest @ ..] => {
            format!("{}, {} and {}", a.as_ref(), b.as_ref(), plural(rest.len(), "other"))
        }
    }
}

/// `text` cut to at most `max` characters, ending in an ellipsis if it was cut.
pub(crate) fn clip(text: &str, max: usize) -> String {
    if text.chars().nth(max).is_none() {
        return text.to_owned();
    }
    let kept: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}

/// Orders "SW2" before "SW10", ignoring case. Never equal for different text, so
/// sorting by it is stable from run to run.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(p), Some(q)) if p.is_ascii_digit() && q.is_ascii_digit() => {
                let (m, n) = (take_digits(&mut x), take_digits(&mut y));
                // Without leading zeros a longer number is a larger one, however long.
                let order = m.len().cmp(&n.len()).then_with(|| m.cmp(&n));
                if order.is_ne() {
                    return order;
                }
            }
            (Some(p), Some(q)) => {
                let order = p.to_lowercase().cmp(q.to_lowercase());
                if order.is_ne() {
                    return order;
                }
                x.next();
                y.next();
            }
        }
    }
}

fn take_digits(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut digits = String::new();
    while let Some(c) = chars.next_if(char::is_ascii_digit) {
        digits.push(c);
    }
    digits.trim_start_matches('0').to_owned()
}

/// Every device name in use, lower-cased, as validation compares them.
pub(crate) fn names_in_use(doc: &Document) -> HashSet<String> {
    doc.devices.iter().map(|d| d.name.trim().to_lowercase()).filter(|n| !n.is_empty()).collect()
}

/// `name` if it is free, else the next free one in the same style: a trailing
/// number counts on and keeps its zeros ("SW-1" to "SW-2", "acc-09" to "acc-10"),
/// anything else gets one ("Core" to "Core 2"). The name handed out joins `taken`.
pub(crate) fn next_free_name(name: &str, taken: &mut HashSet<String>) -> String {
    let base = name.trim();
    if base.is_empty() {
        return name.to_owned();
    }
    let digits = base.bytes().rev().take(9).take_while(u8::is_ascii_digit).count();
    let (stem, number) = base.split_at(base.len() - digits);
    let start: Option<u64> = number.parse().ok();
    let mut next = base.to_owned();
    let mut step = 0;
    while !taken.insert(next.to_lowercase()) {
        step += 1;
        next = match start {
            Some(n) => format!("{stem}{:0digits$}", n + step),
            None => format!("{base} {}", step + 1),
        };
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_count_on_in_their_own_style() {
        let mut taken: HashSet<String> = ["sw-1", "acc-09", "core"].map(String::from).into();
        assert_eq!(next_free_name("SW-1", &mut taken), "SW-2");
        assert_eq!(next_free_name("SW-1", &mut taken), "SW-3");
        assert_eq!(next_free_name("acc-09", &mut taken), "acc-10");
        assert_eq!(next_free_name("Core", &mut taken), "Core 2");
        assert_eq!(next_free_name("new", &mut taken), "new");
        assert_eq!(next_free_name("  ", &mut taken), "  ");
    }

    #[test]
    fn numbers_sort_by_value() {
        let mut names = ["sw10", "SW2", "sw1", "a", "sw99999999999999999999999", "sw3"];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(names, ["a", "sw1", "SW2", "sw3", "sw10", "sw99999999999999999999999"]);
    }

    #[test]
    fn clipping_counts_characters_not_bytes() {
        assert_eq!(clip("héllo", 5), "héllo");
        assert_eq!(clip("héllo wörld", 6), "héllo…");
    }
}
