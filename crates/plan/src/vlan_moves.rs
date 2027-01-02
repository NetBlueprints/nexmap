//! A VLAN that got another number, and all that still says the old one.

use std::collections::BTreeSet;

use nexmap_model::{Document, Id};

use crate::colour::{MOST_OF_A_LIST, parse_vlan_list, with_plain_ranges};

/// What says a VLAN by its number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StillOn {
    pub links: usize,
    pub ports: usize,
    pub networks: usize,
    pub subnets: usize,
    /// Links with the number in a text that can't be read for certain.
    pub unclear: usize,
}

impl StillOn {
    /// Whether anything can go along at a press.
    pub fn can_go_along(&self) -> bool {
        *self != Self { unclear: self.unclear, ..Self::default() }
    }

    /// "1 link has 20 in a list that NexMap can't read for certain. Change it by hand."
    pub fn unclear_words(&self, number: u16) -> Option<String> {
        let (who, it) = match self.unclear {
            0 => return None,
            1 => ("1 link has".to_owned(), "it"),
            n => (format!("{n} links have"), "them"),
        };
        Some(format!(
            "{who} {number} in a list of VLANs that can't be read for certain. Change {it} by hand."
        ))
    }

    /// "3 links and 2 ports still use 20", or nothing if nothing does.
    pub fn words(&self, number: u16) -> Option<String> {
        let all = [
            (self.links, "link"),
            (self.ports, "port"),
            (self.networks, "Wi-Fi network"),
            (self.subnets, "subnet"),
        ];
        let sum: usize = all.iter().map(|(n, _)| n).sum();
        let named: Vec<String> = all
            .into_iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, one)| format!("{n} {one}{}", if n == 1 { "" } else { "s" }))
            .collect();
        let (last, rest) = named.split_last()?;
        let who = if rest.is_empty() { last.clone() } else { format!("{} and {last}", rest.join(", ")) };
        Some(format!("{who} still {} {number}", if sum == 1 { "uses" } else { "use" }))
    }
}

pub fn still_on(document: &Document, number: u16) -> StillOn {
    let known: BTreeSet<u16> = document
        .vlans
        .iter()
        .filter_map(|v| u16::try_from(v.vlan_id).ok().filter(|n| (1..=4094).contains(n)))
        .collect();
    let texts = |l: &nexmap_model::Link| [l.vlan.clone(), l.native_vlan.clone()].into_iter().flatten();
    let is_odd = |l: &nexmap_model::Link| texts(l).any(|t| is_unclear_in(&t, number, &known));
    let has = |l: &nexmap_model::Link| texts(l).any(|t| trial(&t, number).is_some());
    let devices = || document.devices.iter();
    StillOn {
        links: document.links.iter().filter(|l| has(l)).count(),
        unclear: document.links.iter().filter(|l| is_odd(l)).count(),
        ports: devices()
            .flat_map(|d| &d.interfaces)
            .filter(|p| p.vlan == Some(number) || p.tagged_vlans.contains(&number))
            .count(),
        networks: devices().flat_map(|d| &d.wifi).filter(|w| w.vlan == Some(number.into())).count(),
        subnets: document.subnets.iter().filter(|s| s.vlan_id == Some(number.into())).count(),
    }
}

/// What is asked about a VLAN that had the number `was` and has `now`, and whether all can go along at a
/// press.
pub fn question(document: &Document, vlan: &Id, was: u16, now: u16) -> Option<(String, bool)> {
    let others = |number: u16| -> Vec<&str> {
        let all = document.vlans.iter().filter(|v| v.id != *vlan && v.vlan_id == i64::from(number));
        all.map(|v| v.name.as_str()).collect()
    };
    let found = still_on(document, was);
    let can_go = found.can_go_along();
    let mut words = match (found.words(was), others(was).first()) {
        // Nobody can tell which of the two they meant.
        (Some(still), Some(other)) => format!("{still}, which is the number of {other} too."),
        (Some(still), None) => format!("{still}."),
        (None, _) => String::new(),
    };
    let is_free = can_go && others(was).is_empty();
    if is_free && !others(now).is_empty() {
        let who = others(now).join(" and ");
        words += &format!(" {who} has the number {now} already: if they go along, the two become one VLAN.");
    }
    if let Some(unclear) = found.unclear_words(was) {
        words = format!("{words} {unclear}");
    }
    let words = words.trim().to_owned();
    (!words.is_empty()).then_some((words, is_free))
}

/// Gives all of them the new number. A list that can't be read for certain stays as it is, and is still
/// counted afterwards.
pub fn take_along(document: &mut Document, from: u16, to: u16) {
    let links: Vec<Id> = document.links.ids().cloned().collect();
    for id in links {
        document.links.update(id.as_str(), |link| {
            for text in [&mut link.vlan, &mut link.native_vlan].into_iter().flatten() {
                if names(text, from)
                    && let Some(next) = renumbered(text, from, to)
                {
                    *text = next;
                }
            }
        });
    }
    let devices: Vec<Id> = document.devices.ids().cloned().collect();
    for id in devices {
        document.devices.update(id.as_str(), |device| {
            for port in &mut device.interfaces {
                if port.vlan == Some(from) {
                    port.vlan = Some(to);
                }
                if port.tagged_vlans.contains(&from) {
                    let old = std::mem::take(&mut port.tagged_vlans);
                    for one in old.into_iter().map(|v| if v == from { to } else { v }) {
                        if !port.tagged_vlans.contains(&one) {
                            port.tagged_vlans.push(one);
                        }
                    }
                }
            }
            for network in device.wifi.iter_mut().filter(|w| w.vlan == Some(from.into())) {
                network.vlan = Some(to.into());
            }
        });
    }
    let subnets: Vec<Id> = document.subnets.ids().cloned().collect();
    for id in subnets {
        document.subnets.update(id.as_str(), |s| {
            if s.vlan_id == Some(from.into()) {
                s.vlan_id = Some(to.into());
            }
        });
    }
}

/// Whether a list says this number. A wide range such as "1-4094" is for whatever there is, and
/// goes on being right.
fn names(text: &str, number: u16) -> bool {
    parse_vlan_list(text, &BTreeSet::new()).contains(&number)
}

/// Try a number that is not in the list yet, so a link can have both a clear and an unclear entry.
fn trial(text: &str, number: u16) -> Option<String> {
    let all = parse_vlan_list(text, &BTreeSet::new());
    if !all.contains(&number) {
        return None;
    }
    let free = (1..=4094).rev().find(|n| !all.contains(n))?;
    renumbered(text, number, free)
}

/// A number left behind may mean something else, even on a link that can go along.
#[cfg_attr(not(test), allow(dead_code))]
fn is_unclear(text: &str, number: u16) -> bool {
    is_unclear_in(text, number, &BTreeSet::new())
}

/// Whether a number stays behind in `text`, counting any wide range that contains a known VLAN
/// unless it is a full trunk such as "1-4094".
fn is_unclear_in(text: &str, number: u16, known: &BTreeSet<u16>) -> bool {
    let next = trial(text, number);
    let text = with_plain_ranges(next.as_deref().unwrap_or(text));
    let digits = |t: &str| t.split(|c: char| !c.is_ascii_digit()).any(|d| d.parse() == Ok(number));
    let in_known_range = |part: &str| !is_full_trunk(part) && parse_vlan_list(part, known).contains(&number);
    let is_wide = |part: &str| {
        part.split_once('-').is_some_and(|(a, b)| {
            let ends = a.parse::<u16>().ok().zip(b.parse::<u16>().ok());
            ends.is_some_and(|(a, b)| a < b && !names(part, number))
        })
    };
    names(&text, number)
        || text.split(is_between).any(|part| in_known_range(part) || digits(part) && !is_wide(part))
}

fn is_full_trunk(part: &str) -> bool {
    let part = part.strip_prefix("vlans").or_else(|| part.strip_prefix("vlan")).unwrap_or(part);
    part.split_once('-').is_some_and(|(a, b)| {
        a.parse::<u16>().ok().zip(b.parse::<u16>().ok()).is_some_and(|(a, b)| a <= 1 && b >= 4094)
    })
}

/// What stands between two parts of a list.
fn is_between(c: char) -> bool {
    matches!(c, ',' | ';' | '/') || c.is_whitespace()
}

fn is_word(part: &str) -> bool {
    matches!(part, "vlan" | "vlans")
}

/// "10, 20-22" as "10, 21-22, 30". Parts that have nothing to do with it stay as they were written.
/// `None` where it can't be written without a doubt.
fn renumbered(text: &str, from: u16, to: u16) -> Option<String> {
    if text.chars().count() > MOST_OF_A_LIST {
        return None;
    }
    let read = |text: &str| parse_vlan_list(text, &BTreeSet::new());
    let wanted: BTreeSet<u16> = read(text).into_iter().map(|v| if v == from { to } else { v }).collect();
    let joined = with_plain_ranges(text);
    let parts: Vec<&str> = joined.split(is_between).filter(|p| !p.is_empty()).collect();
    let has_words = parts.iter().any(|p| !is_word(p) && read(p).is_empty());
    if has_words {
        return swapped(text, from, to, false);
    }
    // Preserve the spelling and separators of a list of VLANs, including slash-separated lists.
    if !names(text, to)
        && !is_end_of_range(text, from)
        && let Some(plain) = swapped(text, from, to, true).filter(|plain| read(plain) == wanted)
    {
        return Some(plain);
    }
    let mut out: Vec<String> = Vec::new();
    for part in parts.into_iter().filter(|p| !is_word(p)) {
        if !names(part, from) {
            out.push(part.to_owned());
            continue;
        }
        let all = read(part);
        let run = |rest: Vec<u16>| match rest.as_slice() {
            [] => None,
            [one] => Some(one.to_string()),
            [first, .., last] => Some(format!("{first}-{last}")),
        };
        out.extend(run(all.iter().copied().filter(|v| *v < from).collect()));
        if all.len() == 1 {
            out.push(to.to_string());
        }
        out.extend(run(all.iter().copied().filter(|v| *v > from).collect()));
        if all.len() > 1 {
            out.push(to.to_string());
        }
    }
    let mut seen = BTreeSet::new();
    // It may have been there already.
    out.retain(|part| *part != to.to_string() || seen.insert(part.clone()));
    Some(out.join(", ")).filter(|next| read(next) == wanted)
}

/// In prose an entry starts after a comma, semicolon or line break. Slashes belong to the
/// address or port that contains them. A list made up entirely of VLANs has no such ambiguity.
fn swapped(text: &str, from: u16, to: u16, list: bool) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let boundary = |c| matches!(c, ',' | ';' | '\n' | '\r');
    for piece in text.split_inclusive(boundary) {
        let entry = piece.trim_end_matches(boundary);
        let plain = with_plain_ranges(entry);
        if !list && plain.contains('-') && !plain.contains(is_between) && names(&plain, from) {
            // A whole range beside prose. Split it just as in a plain list.
            let range = entry.trim();
            let new = renumbered(range, from, to)?;
            out += &piece.replacen(range, &new, 1);
            continue;
        }
        let mut rest = entry;
        let mut before = String::new();
        let mut after_vlan = false;
        let gap = |c: char| c.is_whitespace() || list && c == '/';
        while !rest.is_empty() {
            let label = is_vlan_label(&before);
            let joined = after_vlan && is_conjunction(&before);
            if !list && let Some((range, after_range, chained)) = leading_range(rest) {
                let word = range.to_ascii_lowercase();
                let bare = strip_vlan_prefix(range);
                let has_prefix = bare.len() != range.len();
                let range_plain = with_plain_ranges(bare);
                let qualified = label || joined || has_prefix;
                let safe_after = starts_description(after_range.trim_start());
                let valid =
                    !chained && names(&range_plain, from) && safe_after && (qualified || before.is_empty());
                if valid && let Some(new) = renumbered(bare, from, to) {
                    out += &range[..range.len() - bare.len()];
                    out += &new;
                    after_vlan = true;
                    before = new;
                } else {
                    out += range;
                    after_vlan = false;
                    before = word;
                }
                rest = after_range;
                let between = &rest[..rest.find(|c| !gap(c)).unwrap_or(rest.len())];
                out += between;
                rest = &rest[between.len()..];
                continue;
            }
            let part = &rest[..rest.find(gap).unwrap_or(rest.len())];
            rest = &rest[part.len()..];
            let word = part.to_ascii_lowercase();
            let digits = strip_vlan_prefix(&word);
            let number = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
            let has_prefix = digits != word;
            let safe_after = starts_description(rest.trim_start());
            let allow = if list {
                true
            } else if label || has_prefix {
                !starts_unit(rest.trim_start())
            } else if joined {
                safe_after
            } else {
                before.is_empty() && safe_after
            };
            if number && digits.parse() == Ok(from) && allow {
                out += &part[..part.len() - digits.len()];
                out += &to.to_string();
            } else {
                out += part;
            }
            if !part.is_empty() {
                let qualified = (label || joined || has_prefix) && allow;
                if number || !is_conjunction(&word) {
                    after_vlan = number && qualified;
                }
                // "VLAN ID 20" says the same as "VLAN 20".
                if before != "vlan" || word.trim_end_matches(':') != "id" {
                    before = word;
                }
            }
            let between = &rest[..rest.find(|c| !gap(c)).unwrap_or(rest.len())];
            out += between;
            rest = &rest[between.len()..];
        }
        out += &piece[entry.len()..];
    }
    (out != text).then_some(out)
}

fn strip_vlan_prefix(text: &str) -> &str {
    let lower = text.as_bytes();
    if lower.len() >= 5 && lower[..5].eq_ignore_ascii_case(b"vlans") {
        &text[5..]
    } else if lower.len() >= 4 && lower[..4].eq_ignore_ascii_case(b"vlan") {
        &text[4..]
    } else {
        text
    }
}

fn is_vlan_label(word: &str) -> bool {
    matches!(
        word.trim_end_matches(':'),
        "vlan"
            | "vlans"
            | "vid"
            | "vids"
            | "pvid"
            | "untagged"
            | "tagged"
            | "native"
            | "access"
            | "trunk"
            | "allowed"
    )
}

fn is_conjunction(word: &str) -> bool {
    matches!(word, "and" | "or" | "plus" | "und" | "oder" | "et" | "ou" | "y" | "o" | "en" | "of" | "&" | "+")
}

/// If `rest` begins with a numeric range such as "20-25", "20 - 25" or "20 to 25", returns
/// `(range, after, is_chained)` so a single endpoint is never rewritten on its own.
fn leading_range(rest: &str) -> Option<(&str, &str, bool)> {
    fn next_token(s: &str) -> (&str, &str) {
        let len = s.find(char::is_whitespace).unwrap_or(s.len());
        (&s[..len], &s[len..])
    }
    let is_num = |s: &str| (1..=4).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    let range_sep = |after: &str| -> Option<usize> {
        let ws = after.len() - after.trim_start().len();
        let s = &after[ws..];
        let dash = ["...", "..", "-", "–", "—", "−", "‐", "‑"].into_iter().find(|d| s.starts_with(d));
        if let Some(d) = dash {
            let after_dash = &s[d.len()..];
            let ws2 = after_dash.len() - after_dash.trim_start().len();
            if d.starts_with('.') || (ws == 0 && ws2 == 0) || (ws > 0 && ws2 > 0) {
                return Some(ws + d.len() + ws2);
            }
            return None;
        }
        if ws == 0 {
            return None;
        }
        let (w, tail) = next_token(s);
        let ws2 = tail.len() - tail.trim_start().len();
        let is_word =
            ["to", "through", "thru", "until", "bis", "t/m"].iter().any(|k| w.eq_ignore_ascii_case(k));
        (ws2 > 0 && is_word).then_some(ws + w.len() + ws2)
    };
    let (first, tail) = next_token(rest);
    if first.is_empty() {
        return None;
    }
    let bare = strip_vlan_prefix(first);
    let plain_first = with_plain_ranges(bare);
    let mut end = if let Some((a, b)) = plain_first.split_once('-')
        && is_num(a)
        && is_num(b)
    {
        first.len()
    } else if is_num(bare) {
        let sep = range_sep(tail)?;
        let after_sep = &tail[sep..];
        let (second, _) = next_token(after_sep);
        if !is_num(second) {
            return None;
        }
        first.len() + sep + second.len()
    } else {
        return None;
    };
    let mut chained = false;
    while let Some(sep) = range_sep(&rest[end..]) {
        let after_sep = &rest[end + sep..];
        let (more, _) = next_token(after_sep);
        if !is_num(more) {
            break;
        }
        chained = true;
        end += sep + more.len();
    }
    Some((&rest[..end], &rest[end..], chained))
}

fn starts_unit(rest: &str) -> bool {
    let Some(next) = rest.split_whitespace().next() else { return false };
    let word = next.trim_end_matches(['.', ':', ',', ';']).to_ascii_lowercase();
    matches!(
        word.as_str(),
        "m" | "cm"
            | "mm"
            | "km"
            | "ft"
            | "in"
            | "yd"
            | "mi"
            | "feet"
            | "foot"
            | "inch"
            | "inches"
            | "meter"
            | "meters"
            | "metre"
            | "metres"
            | "u"
            | "ru"
            | "w"
            | "kw"
            | "mw"
            | "watt"
            | "watts"
            | "v"
            | "kv"
            | "mv"
            | "volt"
            | "volts"
            | "a"
            | "ma"
            | "amp"
            | "amps"
            | "va"
            | "kva"
            | "ms"
            | "s"
            | "sec"
            | "min"
            | "mins"
            | "hr"
            | "hrs"
            | "hz"
            | "khz"
            | "mhz"
            | "ghz"
            | "bps"
            | "kbps"
            | "mbps"
            | "gbps"
            | "tbps"
            | "mb/s"
            | "gb/s"
            | "mbit/s"
            | "gbit/s"
            | "mbit"
            | "gbit"
            | "kb"
            | "mb"
            | "gb"
            | "tb"
            | "gbe"
            | "gige"
            | "mbe"
            | "g"
            | "k"
            | "x"
            | "port"
            | "ports"
            | "rack"
            | "racks"
            | "bay"
            | "bays"
            | "slot"
            | "slots"
            | "unit"
            | "units"
    )
}

/// Whether `rest` after a bare number clearly starts a VLAN description, destination or note
/// rather than a unit or count of things. In doubt, leaves the number alone as unclear.
fn starts_description(rest: &str) -> bool {
    let Some(next) = rest.split_whitespace().next() else { return true };
    if next.starts_with('(') {
        return true;
    }
    let word = next.trim_end_matches(['.', ':', ',', ';']).to_ascii_lowercase();
    matches!(
        word.as_str(),
        "to" | "in"
            | "on"
            | "at"
            | "for"
            | "from"
            | "via"
            | "by"
            | "with"
            | "as"
            | "only"
            | "voice"
            | "data"
            | "mgmt"
            | "management"
            | "native"
            | "tagged"
            | "untagged"
            | "trunk"
            | "access"
            | "guest"
            | "guests"
            | "staff"
            | "corp"
            | "corporate"
            | "office"
            | "iot"
            | "dmz"
            | "voip"
            | "video"
            | "wifi"
            | "wlan"
            | "wireless"
            | "lan"
            | "wan"
            | "storage"
            | "iscsi"
            | "nfs"
            | "backup"
            | "vmotion"
            | "prod"
            | "production"
            | "dev"
            | "staging"
            | "test"
            | "lab"
            | "public"
            | "private"
            | "internal"
            | "external"
            | "admin"
            | "quarantine"
            | "default"
            | "pvid"
            | "vid"
            | "vlan"
            | "vlans"
            | "id"
    )
}

/// Whether `from` is where a range begins or ends. Changing it there would change all between.
fn is_end_of_range(text: &str, from: u16) -> bool {
    let joined = with_plain_ranges(text);
    let parts = joined.split(is_between).map(|p| p.trim_start_matches("vlans").trim_start_matches("vlan"));
    let mut ends = parts.filter_map(|p| p.split_once('-'));
    ends.any(|(a, b)| a.parse() == Ok(from) || b.parse() == Ok(from))
}

#[cfg(test)]
mod tests {
    use nexmap_model::{Interface, Subnet, Wifi};

    use super::*;
    use crate::testing::design;

    #[test]
    fn a_list_changes_only_where_it_says_the_number() {
        for (text, wanted) in [
            ("20", "30"),
            ("10, 20", "10, 30"),
            ("10;20 40", "10;30 40"),
            ("vlan 20", "vlan 30"),
            ("19-21", "19, 21, 30"),
            ("18 - 20", "18-19, 30"),
            ("20, 30", "30"),
            ("20-20", "30"),
            ("20 - 22", "21-22, 30"),
            ("20 – 22", "21-22, 30"),
            ("20 to 22", "21-22, 30"),
            ("18 to 20; 40", "18-19, 30, 40"),
            ("18 - 19, 20", "18 - 19, 30"),
            ("VLANs 10 and 20", "VLANs 10 and 30"),
            ("20 voice, 30 data", "30 voice, 30 data"),
            ("1-4094; 20", "1-4094; 30"),
        ] {
            assert_eq!(renumbered(text, 20, 30).as_deref(), Some(wanted), "{text}");
            assert!(!is_unclear(text, 20), "{text}");
        }
        for (text, wanted) in [
            ("Vlan20, 10", "Vlan30, 10"),
            ("10/20/40", "10/30/40"),
            ("10, 20, sw20, 192.0.20.0/24", "10, 30, sw20, 192.0.20.0/24"),
            ("native 20, x20y", "native 30, x20y"),
        ] {
            assert_eq!(renumbered(text, 20, 30).as_deref(), Some(wanted), "{text}");
        }
        // The length of a network, a port, a room: nobody can know that it is a VLAN.
        for text in ["192.0.2.0/20", "10, rack 20", "Gi1/0/20", "1/0/20", "20/0/1", "see room 20"] {
            assert!(is_unclear(text, 20) && renumbered(text, 20, 30).is_none(), "{text}");
        }
        for text in ["all from 20 - 22", "voice 18-20", "22-20", "10+20", "x20"] {
            assert!(is_unclear(text, 20), "{text}");
        }
        assert_eq!(renumbered("voice 18-20", 20, 30), None);
        for text in ["1-4094", "20-4000", "120, 200", "", "twenty"] {
            assert!(!names(text, 20) && !is_unclear(text, 20), "{text}");
        }
    }

    #[test]
    fn all_that_says_the_number_goes_along_and_nothing_else() {
        let mut doc = design("switch:a switch:b switch:c", "a-b b-c");
        let links: Vec<Id> = doc.links.ids().cloned().collect();
        doc.links.update(links[0].as_str(), |l| {
            (l.vlan, l.native_vlan) = (Some("10, 20".into()), Some("20".into()));
        });
        doc.links.update(links[1].as_str(), |l| l.vlan = Some("1-4094".into()));
        doc.devices.update("a", |d| {
            let access = Interface { vlan: Some(20), ..Interface::new("1") };
            let trunk = Interface { vlan: Some(1), tagged_vlans: vec![20, 30], ..Interface::new("2") };
            d.interfaces = vec![access, trunk, Interface { vlan: Some(200), ..Interface::new("3") }];
            d.wifi = vec![Wifi::new("Office", Some(20))];
        });
        doc.subnets.insert(Subnet { vlan_id: Some(20), ..Subnet::new("10.0.20.0/24") });
        let still = still_on(&doc, 20);
        assert_eq!(still, StillOn { links: 1, ports: 2, networks: 1, subnets: 1, unclear: 0 });
        assert_eq!(
            still.words(20).as_deref(),
            Some("1 link, 2 ports, 1 Wi-Fi network and 1 subnet still use 20")
        );
        take_along(&mut doc, 20, 30);
        assert_eq!(still_on(&doc, 20), StillOn::default());
        assert_eq!(still_on(&doc, 20).words(20), None);
        assert_eq!(still_on(&doc, 30), StillOn { links: 1, ports: 2, networks: 1, subnets: 1, unclear: 0 });
        let link = doc.links.get(links[0].as_str()).unwrap();
        assert_eq!((link.vlan.as_deref(), link.native_vlan.as_deref()), (Some("10, 30"), Some("30")));
        assert_eq!(doc.links.get(links[1].as_str()).unwrap().vlan.as_deref(), Some("1-4094"));
        let ports = &doc.devices.get("a").unwrap().interfaces;
        assert_eq!((ports[1].tagged_vlans.as_slice(), ports[2].vlan), (&[30][..], Some(200)));
    }

    #[test]
    fn one_thing_uses_and_two_use() {
        let one = StillOn { ports: 1, ..Default::default() };
        let odd = StillOn { unclear: 1, ..Default::default() };
        assert!(one.can_go_along() && !odd.can_go_along() && odd.words(7).is_none());
        assert_eq!(
            odd.unclear_words(7).as_deref(),
            Some("1 link has 7 in a list of VLANs that can't be read for certain. Change it by hand.")
        );
        assert_eq!(one.words(7).as_deref(), Some("1 port still uses 7"));
    }
}
