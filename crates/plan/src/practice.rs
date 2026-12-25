//! A small design with one real mistake in it, for someone to find and put right.

use nexmap_model::{Document, Id};

use crate::templates;

pub const NAME: &str = "Find the mistake";
/// The device with the mistake.
const DEVICE: &str = "PC-2";
/// An address that cannot exist: a number in one goes no higher than 255.
pub const WRONG: &str = "10.10.10.322";
/// What was meant.
pub const RIGHT: &str = "10.10.10.22";

/// The small office from the templates, with one slip of the hand in an address.
pub fn design() -> Document {
    let mut document = templates::build("small-office").unwrap_or_else(|| Document::new(NAME));
    document.project.name = NAME.into();
    let id = document.devices.iter().find(|d| d.name == DEVICE).map(|d| d.id.clone());
    if let Some(id) = id {
        document.devices.update(id.as_str(), |d| d.management_ip = Some(WRONG.into()));
    }
    document
}

/// The device to put right, if this is that design as it is made.
pub fn device(document: &Document) -> Option<Id> {
    let wrong = document.devices.iter().find(|d| d.management_ip.as_deref() == Some(WRONG))?;
    (document.project.name == NAME).then(|| wrong.id.clone())
}

#[cfg(test)]
mod tests {
    use nexmap_engine::{Severity, validate};

    use super::*;

    #[test]
    fn there_is_one_mistake_and_putting_it_right_clears_the_verdict() {
        let mut document = design();
        let worth_a_look = |d: &Document| {
            validate(d).into_iter().filter(|i| i.severity() > Severity::Info).collect::<Vec<_>>()
        };
        let found = worth_a_look(&document);
        let id = device(&document).unwrap();
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].severity(), &found[0].objects[..]), (Severity::Error, &[id.clone()][..]));
        document.devices.update(id.as_str(), |d| d.management_ip = Some(RIGHT.into()));
        assert_eq!(worth_a_look(&document), []);
        assert_eq!(device(&document), None);
    }
}
