//! Which app a file was made with. The web app has project files of its own, of the
//! same shape, and the two kinds do not work with each other.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use serde_json::{Map, Value};

/// What files made here say in `madeWith`.
pub const MADE_WITH: &str = "nexmap-desktop";
/// What the web app's files say there.
pub const MADE_WITH_WEB: &str = "nexmap-web";
/// The versions that wrote no mark. They kept the web app's number when they saved one
/// of its files, and the web app has had versions of these numbers too.
const BEFORE_THE_MARK: [&str; 2] = ["0.1.0", "0.2.0"];

/// Where a project file comes from, as far as the file itself tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Marked as made here, or by a version of this app from before there was a mark.
    Desktop,
    /// No mark, and a version number this app never had when it wrote none. Most likely
    /// from the web app, unless an early version here saved it since.
    Unclear,
    /// Marked by the web app.
    Web,
    /// Marked by something else.
    Elsewhere,
}

impl Origin {
    /// Reads `madeWith` and `appVersion`.
    pub fn of(made_with: Option<&str>, app_version: Option<&str>) -> Self {
        match made_with {
            Some(MADE_WITH) => Self::Desktop,
            Some(MADE_WITH_WEB) => Self::Web,
            Some(_) => Self::Elsewhere,
            None if app_version.is_some_and(|v| BEFORE_THE_MARK.contains(&v)) => Self::Desktop,
            None => Self::Unclear,
        }
    }

    pub(crate) fn of_fields(root: &Map<String, Value>) -> Self {
        let text = |name: &str| root.get(name).and_then(Value::as_str);
        Self::of(text("madeWith"), text("appVersion"))
    }

    /// Whether the file says itself that it is no file of ours.
    pub fn is_foreign(self) -> bool {
        matches!(self, Self::Web | Self::Elsewhere)
    }

    /// Where a project comes from, without opening it: `None` if the bytes are no
    /// project at all. For one with a password, only a mark on the outside tells.
    pub fn glance(bytes: &[u8]) -> Option<Self> {
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        // Never more than the names at the top, however large or strange the rest.
        let top: Top = serde_json::from_slice(bytes).ok()?;
        (top.is_project || top.is_protected)
            .then(|| Self::of(top.made_with.as_deref(), top.app_version.as_deref()))
    }
}

#[derive(Default)]
struct Top {
    is_project: bool,
    is_protected: bool,
    made_with: Option<String>,
    app_version: Option<String>,
}

impl<'de> Deserialize<'de> for Top {
    fn deserialize<D: Deserializer<'de>>(reader: D) -> Result<Self, D::Error> {
        struct Names;
        impl<'de> de::Visitor<'de> for Names {
            type Value = Top;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object")
            }

            fn visit_map<A: de::MapAccess<'de>>(self, mut map: A) -> Result<Top, A::Error> {
                let mut top = Top::default();
                while let Some(name) = map.next_key::<String>()? {
                    let word = |value: Value| value.as_str().map(str::to_owned);
                    match name.as_str() {
                        "madeWith" => top.made_with = word(map.next_value()?),
                        "appVersion" => top.app_version = word(map.next_value()?),
                        "format" => {
                            top.is_protected = map.next_value::<Value>()? == "nexmap-protected";
                        }
                        name => {
                            top.is_project |= name == "schemaVersion";
                            map.next_value::<de::IgnoredAny>()?;
                        }
                    }
                }
                Ok(top)
            }
        }
        reader.deserialize_map(Names)
    }
}

/// The mark itself. It holds nothing, so a design cannot be written with another.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MadeHere;

impl Serialize for MadeHere {
    fn serialize<S: Serializer>(&self, writer: S) -> Result<S::Ok, S::Error> {
        writer.serialize_str(MADE_WITH)
    }
}

impl<'de> Deserialize<'de> for MadeHere {
    fn deserialize<D: Deserializer<'de>>(reader: D) -> Result<Self, D::Error> {
        de::IgnoredAny::deserialize(reader).map(|_| Self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_told_by_its_mark_and_then_by_its_version() {
        for (mark, version, origin) in [
            (Some("nexmap-desktop"), "0.6.2", Origin::Desktop),
            (Some("nexmap-web"), "0.1.0", Origin::Web),
            (Some("nexmap-watch"), "0.1.0", Origin::Elsewhere),
            (None, "0.1.0", Origin::Desktop),
            (None, "0.2.0", Origin::Desktop),
            (None, "0.3.0", Origin::Unclear),
            (None, "", Origin::Unclear),
        ] {
            assert_eq!(Origin::of(mark, Some(version)), origin, "{mark:?} {version}");
        }
        assert_eq!(Origin::of(None, None), Origin::Unclear);
    }

    #[test]
    fn a_glance_reads_only_what_is_a_project() {
        let glance = |text: &str| Origin::glance(text.as_bytes());
        assert_eq!(glance(r#"{"schemaVersion":8,"madeWith":"nexmap-web"}"#), Some(Origin::Web));
        assert_eq!(glance(r#"{"format":"nexmap-protected","madeWith":"nexmap-web"}"#), Some(Origin::Web));
        assert_eq!(glance(r#"{"format":"nexmap-protected"}"#), Some(Origin::Unclear));
        // A mark that is not a word is no mark.
        assert_eq!(glance(r#"{"schemaVersion":8,"madeWith":7,"appVersion":"0.2.0"}"#), Some(Origin::Desktop));
        for other in ["", "[]", "{}", "{\"madeWith\":\"nexmap-web\"}", "name,type", "{\"schemaVersion\":8"] {
            assert_eq!(glance(other), None, "{other}");
        }
    }
}
