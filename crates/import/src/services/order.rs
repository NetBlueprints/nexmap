//! What the words of a "Priority" column say of the order to start things in.

use nexmap_model::StartOrder;

/// More words than these are no scale, but notes.
const MOST: usize = 12;

/// Words that say which end they are at, from the first to the last.
const LEVELS: [&[&str]; 4] = [
    &[
        "critical",
        "business critical",
        "mission critical",
        "highest",
        "very high",
        "urgent",
        "vital",
        "essential",
        "must",
        "must have",
        "first",
        "top",
        "kritisch",
        "sehr hoch",
        "höchste",
        "zuerst",
        "critique",
        "crítica",
        "crítico",
        "kritiek",
    ],
    &["high", "important", "gold", "hoch", "wichtig", "hoog", "haute", "élevée", "alta"],
    &[
        "medium",
        "mid",
        "middle",
        "moderate",
        "normal",
        "standard",
        "average",
        "soon",
        "should",
        "silver",
        "mittel",
        "bald",
        "gemiddeld",
        "middel",
        "moyenne",
        "media",
    ],
    &[
        "low",
        "lowest",
        "very low",
        "minor",
        "later",
        "last",
        "can wait",
        "could wait",
        "nice to have",
        "unimportant",
        "bronze",
        "niedrig",
        "gering",
        "unwichtig",
        "später",
        "kann warten",
        "laag",
        "basse",
        "faible",
        "baja",
    ],
];

/// The words of a column, each once, in their order.
#[derive(Debug, PartialEq)]
pub(super) enum Scale {
    /// They say themselves which come first: each with its level.
    Clear(Vec<(String, usize)>),
    /// Numbers, letters or stars, from the smallest. Which end is the first, nobody can know.
    Counted(Vec<String>),
    /// No order can be taken from them.
    None,
}

pub(super) fn plain(text: &str) -> String {
    text.trim().to_lowercase().replace(['-', '_'], " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn level(text: &str) -> Option<usize> {
    let text = plain(text);
    let at = |t: &str| LEVELS.iter().position(|words| words.contains(&t));
    // "1 - High" and "High (4h)" say it with a word of their own.
    let parts = || text.split(['(', ')', '/', ':', ',', '!', '.']).map(str::trim);
    at(&text)
        .or_else(|| parts().find_map(at))
        .or_else(|| at(text.trim_start_matches(|c: char| !c.is_alphabetic())))
}

/// "2", "P2", "Tier 2", "prio 2", "B", "**"
fn number(text: &str) -> Option<u32> {
    let text = plain(text);
    if !text.is_empty() && text.chars().all(|c| c == '*' || c == '★') {
        return Some(text.chars().count() as u32);
    }
    if let [letter @ b'a'..=b'f'] = text.as_bytes() {
        return Some(u32::from(*letter));
    }
    let digits = text.trim_start_matches(|c: char| c.is_alphabetic() || c == ' ' || c == '#');
    let word = text[..text.len() - digits.len()].trim();
    const WORDS: [&str; 14] = [
        "",
        "p",
        "prio",
        "priority",
        "tier",
        "t",
        "level",
        "class",
        "#",
        "priorität",
        "stufe",
        "klasse",
        "sev",
        "priorité",
    ];
    digits.parse().ok().filter(|_| WORDS.contains(&word))
}

pub(super) fn scale<'a>(all: impl Iterator<Item = &'a str>) -> Scale {
    let mut words: Vec<&str> = Vec::new();
    for word in all {
        if !words.iter().any(|w| plain(w) == plain(word)) {
            words.push(word);
        }
    }
    let mut clear: Vec<(String, usize)> =
        words.iter().filter_map(|w| Some(((*w).to_owned(), level(w)?))).collect();
    let mut counted: Vec<(u32, String)> =
        words.iter().filter_map(|w| Some((number(w)?, (*w).to_owned()))).collect();
    if words.len() > MOST && counted.len() < words.len() {
        return Scale::None;
    }
    if !clear.is_empty() {
        clear.sort_by_key(|(_, level)| *level);
        return Scale::Clear(clear);
    }
    counted.sort();
    // One number by itself is at no end.
    let is_scale = counted.first().zip(counted.last()).is_some_and(|(a, b)| a.0 != b.0);
    if is_scale { Scale::Counted(counted.into_iter().map(|(_, word)| word).collect()) } else { Scale::None }
}

/// Whether the largest number comes first, by the steps that services have: where a larger number never
/// has an earlier step than a smaller one, or never a later one. `None` where nothing says it.
pub(super) fn is_turned<'a>(all: impl Iterator<Item = (&'a str, &'a StartOrder)>) -> Option<bool> {
    let step = |order: &StartOrder| match order {
        StartOrder::First => Some(0),
        StartOrder::Soon => Some(1),
        StartOrder::Later => Some(2),
        StartOrder::Other(_) => None,
    };
    let mut all: Vec<(u32, i32)> =
        all.filter_map(|(text, order)| Some((number(text)?, step(order)?))).collect();
    all.sort_unstable();
    all.dedup();
    let apart = |a: &(u32, i32), b: &(u32, i32)| a.0 != b.0 && a.1 != b.1;
    let pairs = all.iter().enumerate().flat_map(|(i, a)| all[i + 1..].iter().map(move |b| (a, b)));
    let mut turned = pairs.filter(|(a, b)| apart(a, b)).map(|(a, b)| a.1 > b.1);
    let first = turned.next()?;
    turned.all(|own| own == first).then_some(first)
}

impl Scale {
    /// The first and the last word.
    pub(super) fn ends(&self) -> Option<(&str, &str)> {
        match self {
            Self::Clear(all) => Some((&all.first()?.0, &all.last()?.0)),
            Self::Counted(all) => Some((all.first()?, all.last()?)),
            Self::None => None,
        }
    }

    /// What a word says, once it is known which end is the first.
    pub(super) fn order(&self, text: &str, is_turned: bool) -> Option<StartOrder> {
        let is = |own: &str| plain(own) == plain(text);
        let order = match self {
            Self::Clear(all) => {
                let own = all.iter().find(|(word, _)| is(word))?.1;
                let first = all.first()?.1;
                match own {
                    3 => StartOrder::Later,
                    2 => StartOrder::Soon,
                    _ if own == first => StartOrder::First,
                    _ => StartOrder::Soon,
                }
            }
            Self::Counted(all) => {
                let at = all.iter().position(|word| is(word))?;
                // Of many steps the first third comes first, and of few only the first of them.
                let third = (all.len() / 3).max(1);
                match at {
                    _ if at < third => StartOrder::First,
                    _ if at >= all.len() - third => StartOrder::Later,
                    _ => StartOrder::Soon,
                }
            }
            Self::None => return None,
        };
        Some(match order {
            StartOrder::First if is_turned => StartOrder::Later,
            StartOrder::Later if is_turned => StartOrder::First,
            order => order,
        })
    }
}

/// How a step is called on screen.
pub(crate) fn order_words(order: &StartOrder) -> &str {
    match order {
        StartOrder::First => "first",
        StartOrder::Soon => "soon",
        StartOrder::Later => "can wait",
        StartOrder::Other(word) => word,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(all: &[&str], is_turned: bool) -> String {
        let scale = scale(all.iter().copied());
        let one = |w: &&str| scale.order(w, is_turned).map_or("-".to_owned(), |o| o.to_string());
        all.iter().map(one).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn words_say_their_order_and_numbers_only_with_an_answer() {
        assert_eq!(read(&["High", "low", "Medium"], false), "first later soon");
        assert_eq!(read(&["critical", "High", "asap?"], false), "first soon -");
        assert_eq!(read(&["1 - High", "3 - Low", "2 - Medium"], false), "first later soon");
        assert_eq!(read(&["hoch", "mittel", "niedrig"], false), "first soon later");
        assert_eq!(read(&["nice-to-have", "Must"], false), "later first");
        assert_eq!(read(&["P1", "P2", "P3", "P4"], false), "first soon soon later");
        assert_eq!(read(&["1", "2", "3"], true), "later soon first");
        assert_eq!(read(&["B", "A"], false), "later first");
        assert_eq!(read(&["*", "***", "**"], true), "later first soon");
        assert!(matches!(scale(["1", "2"].into_iter()), Scale::Counted(_)));
        assert!(matches!(scale(["Tier 2"].into_iter()), Scale::None), "one step is no scale");
    }

    #[test]
    fn services_say_which_end_came_first() {
        use StartOrder::{First, Later, Soon};
        let turned = |all: &[(&str, StartOrder)]| is_turned(all.iter().map(|(t, o)| (*t, o)));
        assert_eq!(turned(&[("1", First), ("2", Soon), ("3", Later)]), Some(false));
        assert_eq!(turned(&[("P1", Later), ("P2", Soon)]), Some(true));
        assert_eq!(turned(&[("2", Soon), ("2", Soon)]), None, "the middle fits both ways");
        assert_eq!(turned(&[("1", First), ("2", Later), ("3", First)]), None);
    }

    #[test]
    fn notes_are_no_scale() {
        let notes: Vec<String> = (0..20).map(|n| format!("call number {n} when it is down")).collect();
        assert_eq!(scale(notes.iter().map(String::as_str)), Scale::None);
        assert_eq!(scale(["99999999999", "", "ß", "p"].into_iter()), Scale::None);
        let many: Vec<String> = (1..=30).map(|n| n.to_string()).collect();
        let scale = scale(many.iter().map(String::as_str));
        assert_eq!(scale.order("10", false), Some(StartOrder::First));
        assert_eq!(scale.order("30", false), Some(StartOrder::Later));
    }
}
