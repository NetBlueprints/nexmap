//! VLAN lists such as "10,20-30", kept as ranges so that "1-4094" stays one entry.

use std::collections::HashMap;

/// First and last, both included.
pub(super) type Range = (u16, u16);

fn is_vlan(id: u16) -> bool {
    (1..=4094).contains(&id)
}

/// Sorted, with neighbours joined.
pub(super) fn merge(ranges: impl IntoIterator<Item = Range>) -> Vec<Range> {
    let mut sorted: Vec<Range> = ranges.into_iter().collect();
    sorted.sort_unstable();
    let mut out: Vec<Range> = Vec::new();
    for (low, high) in sorted {
        match out.last_mut() {
            Some(last) if low <= last.1.saturating_add(1) => last.1 = last.1.max(high),
            _ => out.push((low, high)),
        }
    }
    out
}

/// "10,20-30"
pub(super) fn format(ranges: &[Range]) -> String {
    let one = |(low, high): &Range| if low == high { low.to_string() } else { format!("{low}-{high}") };
    ranges.iter().map(one).collect::<Vec<_>>().join(",")
}

pub(super) fn contains(ranges: &[Range], id: u16) -> bool {
    ranges.iter().any(|(low, high)| (*low..=*high).contains(&id))
}

/// The VLAN a list names, when it names exactly one.
pub(super) fn single(ranges: &[Range]) -> Option<u16> {
    match ranges {
        [(low, high)] if low == high => Some(*low),
        _ => None,
    }
}

/// Reads the text of a link's VLAN field: numbers, ranges, "VLAN 10", or the name
/// of a VLAN (`names`, in lower case). Returns whether all of it could be read;
/// the rest is reported, never guessed at.
pub(super) fn parse(text: &str, names: &HashMap<String, u16>) -> (Vec<Range>, bool) {
    let mut ranges = Vec::new();
    let mut read = |token: &str| {
        let lower = token.to_lowercase();
        let bare = lower.strip_prefix("vlans").or(lower.strip_prefix("vlan")).unwrap_or(&lower).trim();
        let number = |t: &str| {
            let t = t.trim();
            let digits = (1..=4).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit());
            t.parse::<u16>().ok().filter(|n| digits && is_vlan(*n))
        };
        let looks_numeric = bare.starts_with(|c: char| c.is_ascii_digit())
            && bare.chars().all(|c| c.is_ascii_digit() || c == '-' || c == ' ');
        let (low, high) = bare.split_once('-').unwrap_or((bare, bare));
        let range = match (number(low), number(high)) {
            (Some(low), Some(high)) if low <= high => Some((low, high)),
            _ if looks_numeric => None,
            _ => names.get(&lower).map(|id| (*id, *id)),
        };
        ranges.extend(range);
        range.is_some()
    };
    let mut complete = true;
    let text: String = text.chars().take(2000).collect();
    for part in text.split([',', ';', '\r', '\n']).map(str::trim).filter(|p| !p.is_empty()) {
        if !read(part) {
            complete &= part.split_whitespace().all(&mut read);
        }
    }
    (merge(ranges), complete)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lists_as_people_write_them() {
        let names = HashMap::from([("guest wi-fi".to_owned(), 30)]);
        for (text, want, whole) in [
            ("10,20,30", "10,20,30", true),
            ("20-22, 10 ; 21-25", "10,20-25", true),
            ("VLAN 10", "10", true),
            ("Guest Wi-Fi", "30", true),
            ("10 20", "10,20", true),
            ("1-4094", "1-4094", true),
            ("10, lab", "10", false),
            ("0,4095,30-20", "", false),
            ("", "", true),
        ] {
            let (ranges, complete) = parse(text, &names);
            assert_eq!((format(&ranges).as_str(), complete), (want, whole), "{text}");
        }
    }
}
