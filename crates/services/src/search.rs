//! Finding a kind by any part of its name, also with one wrong letter.

use std::sync::LazyLock;

use crate::{Kind, all};

/// The words to find each kind by, without marks and in small letters.
struct Entry {
    kind: &'static Kind,
    name: String,
    /// The name without spaces, as many type it.
    joined: String,
    /// Other names and the slug.
    others: Vec<String>,
    /// Every word of the name and the other names, to forgive a wrong letter in.
    words: Vec<Vec<char>>,
    what: String,
}

static ENTRIES: LazyLock<Vec<Entry>> = LazyLock::new(|| all().iter().map(Entry::new).collect());

/// Small letters and digits, and one space for anything else.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.truncate(out.trim_end().len());
    out
}

impl Entry {
    fn new(kind: &'static Kind) -> Self {
        let name = plain(kind.name);
        let others: Vec<String> = kind.also.iter().map(|a| plain(a)).chain([plain(kind.slug)]).collect();
        let words = others.iter().chain([&name]).flat_map(|n| n.split(' '));
        let mut words: Vec<Vec<char>> = words.map(|w| w.chars().collect()).collect();
        words.sort_unstable();
        words.dedup();
        Self { kind, joined: name.replace(' ', ""), name, others, words, what: plain(kind.what) }
    }

    /// How well it fits, the lower the better.
    fn fit(&self, asked: &str, joined: &str, letters: &[char]) -> Option<u32> {
        let starts_word = |text: &str| text.split(' ').any(|w| w.starts_with(asked));
        let best = if self.name == asked || self.joined == joined {
            0
        } else if self.others.iter().any(|o| o == asked) {
            1
        } else if self.name.starts_with(asked) || self.joined.starts_with(joined) {
            2
        } else if starts_word(&self.name) {
            3
        } else if self.others.iter().any(|o| o.starts_with(asked) || starts_word(o)) {
            4
        } else if self.name.contains(asked) || self.joined.contains(joined) {
            5
        } else if self.others.iter().any(|o| o.contains(asked)) {
            6
        } else if letters.len() >= 4 && self.words.iter().any(|w| nearly(letters, w)) {
            7
        } else if asked.len() >= 3 && asked.split(' ').all(|part| starts_any(&self.what, &self.name, part)) {
            8
        } else {
            return None;
        };
        Some(best)
    }
}

fn starts_any(what: &str, name: &str, part: &str) -> bool {
    what.split(' ').chain(name.split(' ')).any(|w| w.starts_with(part))
}

/// Whether a word starts as asked but for one letter: a wrong one, one too many, one too
/// few, or two that changed places. The first letter is the one people get right.
fn nearly(asked: &[char], word: &[char]) -> bool {
    if asked.first() != word.first() {
        return false;
    }
    let same = asked.iter().zip(word).take_while(|(a, b)| a == b).count();
    let (a, w) = (&asked[same..], &word[same..]);
    let starts = |rest: Option<&[char]>, with: Option<&[char]>| match (rest, with) {
        (Some(rest), Some(with)) => rest.starts_with(with),
        _ => false,
    };
    starts(w.get(1..), a.get(1..))
        || starts(Some(w), a.get(1..))
        || starts(w.get(1..), Some(a))
        || (a.len() >= 2 && w.len() >= 2 && a[0] == w[1] && a[1] == w[0] && w[2..].starts_with(&a[2..]))
}

/// How many letters have to change to make one word of another, up to three.
pub fn apart(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len().abs_diff(b.len()) > 2 {
        return 3;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    let mut last = row.clone();
    for i in 0..a.len() {
        let mut next = vec![i + 1];
        for j in 0..b.len() {
            let mut least = (row[j] + usize::from(a[i] != b[j])).min(row[j + 1] + 1).min(next[j] + 1);
            // Two letters that changed places.
            if i > 0 && j > 0 && a[i] == b[j - 1] && a[i - 1] == b[j] {
                least = least.min(last[j - 1] + 1);
            }
            next.push(least);
        }
        last = std::mem::replace(&mut row, next);
    }
    row[b.len()].min(3)
}

/// The kinds that fit what is typed, the best first. Nothing typed gives nothing.
pub fn search(typed: &str, most: usize) -> Vec<&'static Kind> {
    // Nobody types more, and a pasted page is no name.
    let asked = plain(&typed.chars().take(80).collect::<String>());
    if asked.is_empty() {
        return Vec::new();
    }
    let joined = asked.replace(' ', "");
    let letters: Vec<char> = asked.chars().collect();
    let mut found: Vec<(u32, usize, &Entry)> = ENTRIES
        .iter()
        .filter_map(|e| Some((e.fit(&asked, &joined, &letters)?, e.name.chars().count(), e)))
        .collect();
    // Of two that fit as well, the shorter name is more of what was typed.
    found.sort_by(|a, b| (a.0, a.1, &a.2.name).cmp(&(b.0, b.1, &b.2.name)));
    found.into_iter().take(most).map(|(_, _, e)| e.kind).collect()
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    fn first(typed: &str) -> &'static str {
        search(typed, 5).first().map_or("", |k| k.slug)
    }

    #[test]
    fn two_letters_are_enough_to_get_near() {
        let slugs = |typed| search(typed, 12).iter().map(|k| k.slug).collect::<Vec<_>>();
        assert!(slugs("je").contains(&"jellyfin"));
        assert!(slugs("Po").contains(&"postgresql"));
        assert!(slugs("ho").contains(&"home-assistant"));
    }

    #[test]
    fn a_name_is_found_however_it_is_written() {
        for (typed, slug) in [
            ("Home Assistant", "home-assistant"),
            ("homeassistant", "home-assistant"),
            ("pihole", "pi-hole"),
            ("PI HOLE", "pi-hole"),
            ("active directory", "active-directory"),
            ("ad ds", "active-directory"),
            ("postgres", "postgresql"),
            ("mssql", "microsoft-sql-server"),
            ("truenas", "truenas"),
            ("vcenter", "vmware-vcenter"),
            ("k8s", "kubernetes"),
            ("npm", "nginx-proxy-manager"),
        ] {
            assert_eq!(first(typed), slug, "{typed}");
        }
    }

    #[test]
    fn one_wrong_letter_is_forgiven() {
        for (typed, slug) in [
            ("jelyfin", "jellyfin"),
            ("jellyfim", "jellyfin"),
            ("jellyfiin", "jellyfin"),
            ("jelylfin", "jellyfin"),
            ("grafanna", "grafana"),
            ("proxmix", "proxmox-ve"),
            ("nextclod", "nextcloud"),
        ] {
            assert_eq!(first(typed), slug, "{typed}");
        }
        assert!(search("qqqq", 5).is_empty());
    }

    #[test]
    fn what_it_does_finds_it_too() {
        assert!(search("subtitles", 5).iter().any(|k| k.slug == "bazarr"));
    }

    #[test]
    fn anything_can_be_typed() {
        for typed in ["", "  ", "💡", "\u{0}", "a\u{301}", "ß", "'; --", &"x".repeat(100_000)] {
            let _ = search(typed, 10);
        }
        let from = Instant::now();
        for _ in 0..200 {
            let _ = search("proxmix", 10);
        }
        // Far more than it takes, to hold on a busy build machine too.
        assert!(from.elapsed().as_millis() < 2000, "{:?}", from.elapsed());
    }
}
