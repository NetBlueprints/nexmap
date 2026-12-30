//! Name templates such as `FW-#`.

use std::collections::HashSet;

use nexmap_model::{DeviceType, Document, RuleKind};

use super::{normal, term::Term};

/// Longer templates and names never match. Both can come from a file, and a
/// megabyte of each would freeze every check.
const MAX_TEMPLATE: usize = 256;
const MAX_NAME: usize = 4096;

/// `#` stands for a number, `*` for any text of one letter or more, and
/// everything else for itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameTemplate(Vec<char>);

impl NameTemplate {
    /// `None` for a blank template.
    pub fn new(text: &str) -> Option<Self> {
        let text = text.trim();
        (!text.is_empty()).then(|| Self(text.chars().take(MAX_TEMPLATE + 1).collect()))
    }

    /// Whether a name follows the template. Takes time proportional to both
    /// lengths whatever they hold, unlike a backtracking pattern.
    pub fn matches(&self, name: &str) -> bool {
        let name: Vec<char> = name.trim().chars().take(MAX_NAME + 1).collect();
        if self.0.len() > MAX_TEMPLATE || name.len() > MAX_NAME {
            return false;
        }
        // `rest[i]`: whether the template after the current mark fits name[i..].
        let mut rest = vec![false; name.len() + 1];
        rest[name.len()] = true;
        for mark in self.0.iter().rev() {
            let mut fits = vec![false; name.len() + 1];
            for (i, c) in name.iter().enumerate().rev() {
                fits[i] = match mark {
                    '#' => c.is_ascii_digit() && (fits[i + 1] || rest[i + 1]),
                    '*' => fits[i + 1] || rest[i + 1],
                    _ => mark == c && rest[i + 1],
                };
            }
            rest = fits;
        }
        rest[0]
    }

    /// Whether names can be made from it: exactly one `#` and no `*`.
    pub fn can_generate(&self) -> bool {
        self.0.len() <= MAX_TEMPLATE
            && self.0.iter().filter(|c| **c == '#').count() == 1
            && !self.0.contains(&'*')
    }

    /// The name with this number, when [`can_generate`](Self::can_generate).
    pub fn generate(&self, number: usize) -> Option<String> {
        self.can_generate().then(|| self.0.iter().collect::<String>().replace('#', &number.to_string()))
    }
}

/// The next free name for a device under the first naming rule that covers it and
/// can make names. `None` when no rule does. `taken` holds names in lower case, as
/// they are compared.
pub fn standard_name(
    document: &Document,
    kind: &DeviceType,
    role: Option<&str>,
    taken: &HashSet<String>,
) -> Option<String> {
    let role = normal(role.unwrap_or_default());
    let template = document.custom_rules.iter().find_map(|rule| {
        let covers = rule.kind == RuleKind::Naming && {
            let term = Term::new(&rule.from_role);
            !term.word.is_empty() && (term.is_role(&role) || term.covers(kind))
        };
        let template = NameTemplate::new(rule.pattern.as_deref()?)?;
        (covers && template.can_generate()).then_some(template)
    })?;
    // One more number than there are names, so one of them is always free.
    (1..=taken.len() + 1)
        .filter_map(|n| template.generate(n))
        .find(|name| !taken.contains(&name.to_lowercase()))
}
