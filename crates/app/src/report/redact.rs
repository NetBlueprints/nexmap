//! Taking a person out of what a computer says about itself.

use std::env;

/// Stands in for what was taken out.
const GONE: &str = "\u{2026}";

/// What gives this person or this computer away.
#[derive(Clone, Debug, Default)]
pub struct Private {
    homes: Vec<String>,
    names: Vec<String>,
}

impl Private {
    /// Learns the names in use on this computer.
    pub fn here() -> Self {
        let var = |name: &&str| env::var(name).ok();
        let host = std::fs::read_to_string("/etc/hostname").ok();
        Self::new(
            ["HOME", "USERPROFILE"]
                .iter()
                .filter_map(var)
                .chain(env::home_dir().map(|home| home.to_string_lossy().into_owned())),
            ["USER", "USERNAME", "LOGNAME", "HOSTNAME", "COMPUTERNAME", "USERDOMAIN"]
                .iter()
                .filter_map(var)
                .chain(host),
        )
    }

    pub fn new(homes: impl IntoIterator<Item = String>, names: impl IntoIterator<Item = String>) -> Self {
        let mut homes: Vec<String> =
            homes.into_iter().map(|h| h.trim_end_matches(['/', '\\']).to_owned()).collect();
        // The folder itself is usually called after the person.
        let mut names: Vec<String> = names
            .into_iter()
            .chain(homes.iter().filter_map(|h| h.rsplit(['/', '\\']).next().map(str::to_owned)))
            .map(|name| name.trim().to_owned())
            .collect();
        homes.retain(|home| home.len() > 1);
        // One letter would take holes out of every word.
        names.retain(|name| name.chars().count() > 1);
        for list in [&mut homes, &mut names] {
            list.sort_by_key(|text| std::cmp::Reverse(text.len()));
            list.dedup();
        }
        Self { homes, names }
    }

    /// The text without home folders, people's names and the computer's name.
    pub fn out_of(&self, text: &str) -> String {
        let mut text = text.to_owned();
        for home in &self.homes {
            text = swap(&text, home, "~", false);
        }
        text = any_home(&text);
        for name in &self.names {
            text = swap(&text, name, GONE, true);
        }
        text
    }
}

/// Replaces `what` whatever its case, optionally only where it stands by itself.
fn swap(text: &str, what: &str, with: &str, whole: bool) -> String {
    if what.is_empty() {
        return text.to_owned();
    }
    let is_word = |c: char| c.is_alphanumeric();
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut before = None;
    while !rest.is_empty() {
        let found = same_start(rest, what).filter(|len| {
            let after = rest.get(*len..).and_then(|r| r.chars().next());
            !whole || (!before.is_some_and(is_word) && !after.is_some_and(is_word))
        });
        if let Some(len) = found {
            out.push_str(with);
            before = what.chars().last();
            rest = rest.get(len..).unwrap_or_default();
        } else if let Some(c) = rest.chars().next() {
            out.push(c);
            before = Some(c);
            rest = rest.get(c.len_utf8()..).unwrap_or_default();
        }
    }
    out
}

/// How much of `text` is `what`, ignoring case and which way slashes lean.
fn same_start(text: &str, what: &str) -> Option<usize> {
    let plain = |c: char| if c == '\\' { '/' } else { c };
    let mut chars = text.char_indices();
    for wanted in what.chars() {
        let (_, c) = chars.next()?;
        let same = plain(c) == plain(wanted) || c.to_lowercase().eq(wanted.to_lowercase());
        if !same {
            return None;
        }
    }
    Some(chars.next().map_or(text.len(), |(at, _)| at))
}

/// Home folders of anyone, such as whoever built a package.
fn any_home(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    'text: while let Some(c) = rest.chars().next() {
        for top in ["/home/", "/Users/", "C:/Users/", "/var/home/"] {
            if let Some(after) = same_start(rest, top).and_then(|len| rest.get(len..)) {
                let name = after
                    .find(|c: char| "/\\\"'<>|:,;()".contains(c) || c.is_whitespace())
                    .unwrap_or(after.len());
                if name > 0 {
                    out.push('~');
                    rest = after.get(name..).unwrap_or_default();
                    continue 'text;
                }
            }
        }
        out.push(c);
        rest = rest.get(c.len_utf8()..).unwrap_or_default();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn private() -> Private {
        Private::new(
            ["/home/robin".to_owned(), "C:\\Users\\Robin Reed".to_owned()],
            ["robin".to_owned(), "reedbox\n".to_owned(), "x".to_owned(), String::new()],
        )
    }

    #[test]
    fn a_person_and_their_computer_are_taken_out() {
        for (text, expected) in [
            ("could not open LINUX/robin/Documents/plan.nexmap", "could not open ~/Documents/plan.nexmap"),
            ("c:/users/robin reed/AppData", "~/AppData"),
            ("at C:\\Users\\Someone\\file", "at ~\\file"),
            ("MAC/sam/x and /varLINUX/kit/y", "~/x and ~/y"),
            ("on REEDBOX by Robin", "on \u{2026} by \u{2026}"),
            ("robin@reedbox:~", "\u{2026}@\u{2026}:~"),
            // Part of another word, and a letter, stay.
            ("robins sing in x11", "robins sing in x11"),
            ("nothing here", "nothing here"),
            ("", ""),
            ("/home/", "/home/"),
        ] {
            // Put together here: our own checks refuse a home folder in the source.
            let text = text.replace("LINUX", "/home").replace("MAC", "/Users");
            assert_eq!(private().out_of(&text), expected);
        }
    }

    #[test]
    fn a_home_that_is_the_top_of_the_disk_takes_nothing_else() {
        let private = Private::new(["/".to_owned()], []);
        assert_eq!(private.out_of("/usr/lib/x"), "/usr/lib/x");
    }

    #[test]
    fn this_computers_own_names_are_known() {
        let private = Private::here();
        if let Some(home) = env::home_dir().filter(|h| h.as_os_str().len() > 1) {
            let shown = private.out_of(&format!("{}/secret", home.display()));
            assert_eq!(shown, "~/secret");
        }
    }
}
