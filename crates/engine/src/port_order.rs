//! The order that the ports of a device are in on its front, by the numbers in their names.
//! What a switch says of itself, and what its neighbours say of it, comes in any order.

use std::collections::{HashMap, HashSet};

use crate::iface;

/// "Gi1/0/12" as "gi" and 1, 0, 12.
fn split(name: &str) -> (String, Vec<u64>) {
    let key = iface::key(name);
    let is_number = |c: char| c.is_ascii_digit() || matches!(c, '/' | '.' | ':');
    let word = key.trim_end_matches(is_number);
    let numbers = key[word.len()..].split(['/', '.', ':']).filter(|n| !n.is_empty());
    // More digits than that are no number of a port.
    let numbers = numbers.map(|n| n.parse().unwrap_or(u64::MAX)).collect();
    (word.trim_end().to_owned(), numbers)
}

/// Of two kinds of port in one row, the slower has the lower numbers: the faster are the uplinks.
fn pace(word: &str) -> u8 {
    match word.trim_end_matches('-') {
        "fa" | "fe" => 1,
        "tw" | "mge" => 3,
        "fi" => 4,
        "te" | "xe" => 5,
        "twe" => 6,
        "fo" => 7,
        "hu" | "et" => 8,
        word if word.contains("qsfp") => 7,
        word if word.contains("sfp") => 5,
        _ => 2,
    }
}

/// Its row, and its place there. Rows are in order too.
type Place = (u8, Vec<(usize, u64)>);

/// The words in one row, what has each number, and whether some number is there twice.
type Row<'a> = (Vec<&'a str>, HashMap<u64, &'a str>, bool);

fn places(names: &[&str]) -> Vec<Place> {
    let split: Vec<(String, Vec<u64>)> = names.iter().map(|n| split(n)).collect();
    let longest = split.iter().map(|(_, n)| n.len()).max().unwrap_or(0);
    let like = |a: &(String, Vec<u64>)| (a.0.clone(), a.1.len());
    let mut alike: HashMap<(String, usize), usize> = HashMap::new();
    split.iter().for_each(|own| *alike.entry(like(own)).or_default() += 1);
    // Gi0/0 beside Gi1/0/1 is the port to run the device from, and so is one that says so.
    let is_aside = |name: &str, own: &(String, Vec<u64>)| {
        let is_zero = !own.1.is_empty() && own.1.len() < longest && own.1.iter().all(|n| *n == 0);
        is_zero && alike.get(&like(own)) == Some(&1)
            || iface::is_management(name)
            || matches!(own.0.as_str(), "fxp" | "me" | "vme" | "ap" | "appgigabitethernet")
    };
    let row = |numbers: &[u64]| numbers.split_last().map_or(Vec::new(), |(_, row)| row.to_vec());
    let last = |numbers: &[u64]| numbers.last().copied().unwrap_or(0);

    // Words that count for themselves in one row, as Gi1/1/1 and Te1/1/1 do, go one after the other.
    // Where the numbers go on, as from Tw1/0/36 to Te1/0/37, they are one row.
    let mut rows: HashMap<Vec<u64>, Row> = HashMap::new();
    for (word, numbers) in &split {
        let (words, taken, twice) = rows.entry(row(numbers)).or_default();
        if !words.contains(&word.as_str()) {
            words.push(word);
        }
        *twice |= *taken.entry(last(numbers)).or_insert(word) != word;
    }
    for (words, ..) in rows.values_mut() {
        words.sort_by_key(|word| pace(word));
    }
    let of = |(name, own): (&&str, &(String, Vec<u64>))| {
        let class = if iface::is_virtual(name) { 2 } else { u8::from(is_aside(name, own)) };
        let mut place: Vec<(usize, u64)> = row(&own.1).into_iter().map(|n| (0, n)).collect();
        let word = rows
            .get(&row(&own.1))
            .filter(|(.., twice)| *twice)
            .and_then(|(words, ..)| words.iter().position(|w| *w == own.0));
        place.push((word.unwrap_or(0), last(&own.1)));
        (class, place)
    };
    names.iter().zip(&split).map(of).collect()
}

/// The places of these names in their order. The first `settled` of them stay as they are among
/// each other, and the others go in beside those they come after.
pub fn in_order(names: &[&str], settled: usize) -> Vec<usize> {
    let places = places(names);
    let mut sorted: Vec<usize> = (0..names.len()).collect();
    sorted.sort_by(|a, b| places[*a].cmp(&places[*b]));
    if settled == 0 {
        return sorted;
    }
    // Behind which of the settled ones each new one goes. Those before all of them go in front of
    // the one that comes next.
    let mut behind: Vec<Vec<usize>> = vec![Vec::new(); settled + 1];
    let next = sorted.iter().copied().find(|i| *i < settled).unwrap_or(0);
    let mut at = next;
    for i in sorted {
        if i < settled { at = i + 1 } else { behind[at].push(i) }
    }
    let mut out = Vec::with_capacity(names.len());
    for (i, new) in behind.into_iter().enumerate() {
        out.extend(new);
        out.extend((i < settled).then_some(i));
    }
    out
}

/// Whether a port comes before one with a lower number in its own row, as only a mistake puts it.
pub fn is_mixed_up(names: &[&str]) -> bool {
    let mut last: HashMap<(String, Vec<u64>), u64> = HashMap::new();
    let mut seen = HashSet::new();
    names.iter().filter(|name| !iface::is_virtual(name)).any(|name| {
        let (word, mut numbers) = split(name);
        let Some(number) = numbers.pop() else { return false };
        // The two sides of a jack have one name.
        if !seen.insert((word.clone(), numbers.clone(), number)) {
            return false;
        }
        last.insert((word, numbers), number).is_some_and(|before| before > number)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(names: &str, settled: usize) -> String {
        let names: Vec<&str> = names.split(' ').collect();
        in_order(&names, settled).into_iter().map(|i| names[i]).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn numbers_and_not_letters_say_the_order() {
        for (from, want) in [
            ("Gi1/0/10 Gi1/0/9 Gi1/0/1", "Gi1/0/1 Gi1/0/9 Gi1/0/10"),
            // Uplinks after the copper, unit by unit.
            (
                "Te1/1/1 Gi2/0/1 Gi1/1/1 Gi1/0/2 Te1/1/2 Gi1/1/2",
                "Gi1/0/2 Gi1/1/1 Gi1/1/2 Te1/1/1 Te1/1/2 Gi2/0/1",
            ),
            ("Gi0/2 Fa0/24 Gi0/1 Fa0/1", "Fa0/1 Fa0/24 Gi0/1 Gi0/2"),
            // The numbers go on from one speed to the next.
            ("Te1/0/37 Tw1/0/36 Te1/0/38 Tw1/0/1", "Tw1/0/1 Tw1/0/36 Te1/0/37 Te1/0/38"),
            ("xe-0/1/0 ge-0/0/1 me0 ge-0/0/0", "ge-0/0/0 ge-0/0/1 xe-0/1/0 me0"),
            ("Eth49/1 Eth2 Ma1 Eth1", "Eth1 Eth2 Eth49/1 Ma1"),
            ("Eth1/50 Eth1/49/2 Eth1/49/1 Eth1/48", "Eth1/48 Eth1/49/1 Eth1/49/2 Eth1/50"),
            ("sfp1 ether2 ether1", "ether1 ether2 sfp1"),
            ("1/1/10 1/1/2", "1/1/2 1/1/10"),
            // What is no socket, and what is there to run the device from, takes no hole of the others.
            ("Vl1 Gi0/0 Ap1/0/1 Gi1/0/2 Po1 Gi1/0/1", "Gi1/0/1 Gi1/0/2 Gi0/0 Ap1/0/1 Vl1 Po1"),
            ("Gi0/1 Vl1.1 Gi0/0", "Gi0/0 Gi0/1 Vl1.1"),
            // Without a number, as they were told.
            ("wan lan dmz", "wan lan dmz"),
        ] {
            assert_eq!(sorted(from, 0), want);
        }
    }

    #[test]
    fn what_is_there_stays_and_the_rest_goes_in_between() {
        assert_eq!(sorted("Gi0/1 Gi0/3 Gi0/2", 2), "Gi0/1 Gi0/2 Gi0/3");
        // Somebody wanted it like that.
        assert_eq!(sorted("Gi0/3 Gi0/1 Gi0/2 Gi0/4", 2), "Gi0/3 Gi0/4 Gi0/1 Gi0/2");
        assert_eq!(sorted("Gi0/2 Gi0/1 Vl1", 1), "Gi0/1 Gi0/2 Vl1");
        assert!(in_order(&[], 0).is_empty());
    }

    #[test]
    fn only_a_mistake_is_mixed_up() {
        assert!(is_mixed_up(&["Gi1/0/48", "Gi1/0/1"]));
        for sound in [
            &["Gi1/0/1", "Gi1/0/2", "Te1/1/1"][..],
            &["Te1/1/1", "Gi1/0/1"],
            &["1", "2", "1", "2"],
            &["Vl20", "Vl1"],
            &["wan", "lan"],
        ] {
            assert!(!is_mixed_up(sound), "{sound:?}");
        }
    }
}
