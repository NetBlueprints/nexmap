//! The form on GitHub, filled in through its address. What the person sees in the window
//! is all that goes into it.

use nexmap_update::REPOSITORY;
use url::Url;

/// GitHub answers longer addresses with an error, and Windows does not open them.
const LONGEST: usize = if cfg!(windows) { 2_000 } else { 7_000 };

/// What the person has written and left in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Form {
    pub happened: String,
    pub steps: String,
    pub details: String,
}

/// A form's address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filled {
    pub url: String,
    /// False if some of the text did not fit.
    pub whole: bool,
}

impl Form {
    /// Everything as text, for pasting.
    pub fn text(&self) -> String {
        let parts = [
            ("What happened, and what did you expect?", &self.happened),
            ("How can we make it happen?", &self.steps),
            ("About your computer", &self.details),
        ];
        let parts: Vec<_> = parts
            .iter()
            .filter(|(_, text)| !text.trim().is_empty())
            .map(|(name, text)| format!("### {name}\n\n{}\n", text.trim()))
            .collect();
        parts.join("\n")
    }

    pub fn fill(&self) -> Filled {
        self.fill_within(LONGEST)
    }

    fn fill_within(&self, longest: usize) -> Filled {
        // Taken from the text rather than from the computer, so that what the person
        // takes out stays out.
        let fact = |name: &str| {
            let line = self.details.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(": "));
            line.unwrap_or_default().trim().chars().take(80).collect::<String>()
        };
        let mut url = format!("{REPOSITORY}/issues/new?template=bug.yml");
        let mut whole = true;
        // The most telling first, in case there is no room for all.
        for (field, text) in [
            ("version", fact("Version").as_str()),
            ("system", fact("System").as_str()),
            ("happened", self.happened.trim()),
            ("steps", self.steps.trim()),
            ("details", self.details.trim()),
        ] {
            if text.is_empty() {
                continue;
            }
            let room = longest.saturating_sub(url.len() + field.len() + 2);
            let (value, fits) = encode(text, room);
            whole &= fits;
            if !value.is_empty() {
                url.push_str(&format!("&{field}={value}"));
            }
        }
        debug_assert!(Url::parse(&url).is_ok());
        Filled { url, whole }
    }
}

/// Text as part of an address, and whether all of it fitted.
fn encode(text: &str, room: usize) -> (String, bool) {
    let mut out = String::new();
    let mut buffer = [0; 4];
    for c in text.chars().filter(|c| *c != '\r') {
        let one: String =
            url::form_urlencoded::byte_serialize(c.encode_utf8(&mut buffer).as_bytes()).collect();
        if out.len() + one.len() > room {
            return (out, false);
        }
        out.push_str(&one);
    }
    (out, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(filled: &Filled) -> Vec<(String, String)> {
        Url::parse(&filled.url).unwrap().query_pairs().into_owned().collect()
    }

    fn form() -> Form {
        Form {
            happened: "It went dark & \"stayed\" so = 50% #1\nÉcran".into(),
            steps: "1. Open".into(),
            details: "Version: 0.2.0\nSystem: macOS\nGraphics: A".into(),
        }
    }

    #[test]
    fn every_field_arrives_as_it_was_seen() {
        let filled = form().fill();
        assert!(
            filled.whole && filled.url.starts_with("https://github.com/NetBlueprints/nexmap/issues/new?")
        );
        let expected = [
            ("template", "bug.yml"),
            ("version", "0.2.0"),
            ("system", "macOS"),
            ("happened", "It went dark & \"stayed\" so = 50% #1\nÉcran"),
            ("steps", "1. Open"),
            ("details", "Version: 0.2.0\nSystem: macOS\nGraphics: A"),
        ];
        assert_eq!(values(&filled), expected.map(|(k, v)| (k.to_owned(), v.to_owned())));
        // The form has a place for each.
        let bug = include_str!("../../../../.github/ISSUE_TEMPLATE/bug.yml");
        for (id, _) in &expected[1..] {
            assert!(bug.contains(&format!("id: {id}\n")), "{id}");
        }
    }

    #[test]
    fn what_was_taken_out_stays_out() {
        let filled = Form { details: "Graphics: A".into(), ..form() }.fill();
        assert!(!filled.url.contains("0.2.0") && !filled.url.contains("macOS"));
        assert!(!Form::default().text().contains("About"));
    }

    #[test]
    fn a_long_report_is_cut_to_what_an_address_can_hold() {
        let long = Form { details: format!("Version: 0.2.0\n{}", "é ".repeat(20_000)), ..form() };
        for longest in [300, 2_000, 7_000] {
            let filled = long.fill_within(longest);
            assert!(!filled.whole && filled.url.len() <= longest, "{}", filled.url.len());
            assert!(values(&filled).iter().any(|(k, _)| k == "version"));
            // Never cut in the middle of a character.
            assert!(
                !filled.url.ends_with('%') && values(&filled).iter().all(|(_, v)| !v.contains('\u{fffd}'))
            );
        }
        assert!(long.text().len() > 40_000, "the whole of it can still be copied");
    }
}
