//! The logo of a project: a picture for light backgrounds, one for dark ones, and the
//! name of the organisation. The pictures are kept with the others of the design, and the
//! project says which is which.

use serde_json::{Value, json};

use crate::{Document, Id, Logo, Picture};

/// Which backgrounds a picture is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LogoSide {
    Light,
    Dark,
}

impl LogoSide {
    pub const ALL: [Self; 2] = [Self::Light, Self::Dark];

    pub fn other(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
        }
    }
}

/// Everything a project's logo is, taken out of its design to show, change or give to
/// another. Cheap to clone.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Logos {
    pub light: Option<Picture>,
    pub dark: Option<Picture>,
    /// Empty when it is not said.
    pub organisation: String,
}

impl Logos {
    pub fn is_empty(&self) -> bool {
        !self.has_picture() && self.organisation.trim().is_empty()
    }

    pub fn has_picture(&self) -> bool {
        self.light.is_some() || self.dark.is_some()
    }

    pub fn get(&self, side: LogoSide) -> Option<&Picture> {
        match side {
            LogoSide::Light => self.light.as_ref(),
            LogoSide::Dark => self.dark.as_ref(),
        }
    }

    /// The picture for a background, or the other one where that is missing.
    pub fn fitting(&self, side: LogoSide) -> Option<&Picture> {
        self.get(side).or_else(|| self.get(side.other()))
    }

    pub fn set(&mut self, side: LogoSide, picture: Option<Picture>) {
        match side {
            LogoSide::Light => self.light = picture,
            LogoSide::Dark => self.dark = picture,
        }
    }

    fn pictures(&self) -> impl Iterator<Item = &Picture> {
        [&self.light, &self.dark].into_iter().flatten()
    }

    /// Written down by itself, to keep outside a project.
    pub fn to_value(&self) -> Value {
        json!({
            "light": self.light.as_ref().map(Picture::to_value),
            "dark": self.dark.as_ref().map(Picture::to_value),
            "organisation": self.organisation,
        })
    }

    /// Reads what [`Self::to_value`] wrote. What cannot be read is left out.
    pub fn from_value(value: &Value) -> Self {
        Self {
            light: Picture::from_value(&value["light"]),
            dark: Picture::from_value(&value["dark"]),
            organisation: value["organisation"].as_str().unwrap_or_default().to_owned(),
        }
    }
}

impl Document {
    /// Whether the project has a logo or the name of an organisation. It does not look
    /// into the pictures, so it costs nothing.
    pub fn has_logo(&self) -> bool {
        self.project.logo.is_some()
    }

    /// The project's logo. A picture that is missing is as if there were none.
    pub fn logos(&self) -> Logos {
        let Some(logo) = &self.project.logo else { return Logos::default() };
        let picture = |id: &Option<Id>| self.picture(id.as_ref()?);
        Logos {
            light: picture(&logo.light),
            dark: picture(&logo.dark),
            organisation: logo.organisation.clone().unwrap_or_default(),
        }
    }

    /// Gives the project this logo in place of the one it has.
    pub fn set_logos(&mut self, logos: &Logos) {
        logos.pictures().for_each(|picture| self.add_picture(picture));
        let before = self.project.logo.take().unwrap_or_default();
        let id = |picture: &Option<Picture>| picture.as_ref().map(|p| p.id.clone());
        let organisation = Some(logos.organisation.trim().to_owned()).filter(|name| !name.is_empty());
        let logo = Logo { light: id(&logos.light), dark: id(&logos.dark), organisation, other: before.other };
        self.project.logo = Some(logo).filter(|logo| *logo != Logo::default());
    }

    /// The same design without its logo and the name of the organisation.
    pub fn without_logo(&self) -> Self {
        let mut plain = self.clone();
        plain.project.logo = None;
        plain
    }

    /// Whether this logo still fits beside the other pictures of the design.
    pub fn room_for_logos(&self, logos: &Logos) -> Result<(), crate::TooManyPictures> {
        self.without_logo().room_for(logos.pictures())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{PLAIN_VERSION, load, to_json};

    fn picture(word: &str) -> Picture {
        Picture {
            id: format!("sha256-{word}").as_str().into(),
            href: format!("data:image/png;base64,{word}").into(),
            width: 40,
            height: 10,
        }
    }

    fn reopened(document: &Document) -> Document {
        let loaded = load(to_json(document).unwrap().as_bytes()).unwrap();
        assert_eq!(loaded.repairs, Vec::<String>::new());
        loaded.document
    }

    #[test]
    fn a_logo_is_set_read_back_and_taken_away_without_a_trace() {
        let mut d = Document::new("Office");
        d.assets = Arc::new(vec![json!({"id": "theirs", "kind": "sound"}), json!(7)]);
        let plain = to_json(&d).unwrap();
        let mut logos = Logos { light: Some(picture("AAAA")), dark: None, organisation: " Kestrel ".into() };
        d.set_logos(&logos);
        logos.organisation = "Kestrel".into();
        assert_eq!(reopened(&d).logos(), logos);
        assert_eq!(logos.fitting(LogoSide::Dark), logos.light.as_ref());
        // The same picture for both is there once.
        logos.dark = logos.light.clone();
        d.set_logos(&logos);
        assert_eq!((d.logos(), d.assets.len()), (logos, 3));
        assert_eq!(to_json(&d.without_logo()).unwrap(), plain);
        d.set_logos(&Logos::default());
        assert_eq!(to_json(&d).unwrap(), plain);
    }

    #[test]
    fn what_is_foreign_or_damaged_is_kept_and_not_shown() {
        let good = json!({"id": "sha256-a", "kind": "picture", "href": "data:image/png;base64,AA", "width": 4, "height": 4});
        let with = |field: &str, value: Value| {
            let mut entry = good.clone();
            entry[field] = value;
            entry
        };
        for (entry, shown) in [
            (good.clone(), true),
            (with("href", json!("https://example.invalid/a.png")), false),
            (with("href", json!(7)), false),
            (with("width", json!(-4)), false),
            (with("kind", json!("font")), false),
            (json!({"id": 7}), false),
            (json!(null), false),
            (json!([["a"]]), false),
        ] {
            let mut d = Document::new("Office");
            d.assets = Arc::new(vec![entry.clone()]);
            d.project.logo =
                Some(Logo { light: Some("sha256-a".into()), dark: Some("gone".into()), ..Logo::default() });
            let d = reopened(&d);
            assert_eq!(d.logos().light.is_some(), shown, "{entry}");
            assert!(d.logos().dark.is_none());
            assert_eq!(d.assets[0], entry);
        }
    }

    #[test]
    fn a_choice_that_is_no_choice_is_repaired() {
        let mut file = serde_json::to_value(Document::new("Office")).unwrap();
        file["project"]["logo"] = json!("https://example.invalid/a.png");
        let loaded = load(file.to_string().as_bytes()).unwrap();
        assert_eq!((loaded.document.project.logo, loaded.repair_count), (None, 1));
        file["project"]["logo"] = json!({"light": 7, "dark": [], "organisation": {}, "later": [1]});
        let logo = load(file.to_string().as_bytes()).unwrap().document.project.logo.unwrap();
        assert_eq!((logo.light, logo.dark, logo.organisation), (Some("7".into()), None, None));
        assert_eq!(logo.other["later"], json!([1]));
    }

    #[test]
    fn only_a_design_with_a_logo_is_written_in_the_format_of_logos() {
        let format = |d: &Document| {
            let file: Value = serde_json::from_str(&to_json(d).unwrap()).unwrap();
            (file["schemaVersion"].as_u64(), file["minReader"].as_u64())
        };
        let mut d = Document::new("Office");
        assert_eq!(format(&d), (Some(PLAIN_VERSION.into()), None));
        d.set_logos(&Logos { organisation: "Kestrel".into(), ..Logos::default() });
        assert_eq!(format(&d), (Some(11), Some(8)));
        assert_eq!(format(&d.without_logo()), (Some(PLAIN_VERSION.into()), None));
    }

    #[test]
    fn a_logo_kept_by_itself_reads_back() {
        let logos = Logos { dark: Some(picture("CCCC")), organisation: "Kestrel".into(), light: None };
        assert_eq!(Logos::from_value(&logos.to_value()), logos);
        assert!(Logos::from_value(&json!([1])).is_empty());
        assert!(
            Logos::from_value(&json!({"light": {"href": "file:///x", "width": 1, "height": 1}})).is_empty()
        );
    }

    #[test]
    fn steps_of_undo_share_the_pictures() {
        let mut d = Document::new("Office");
        d.set_logos(&Logos { light: Some(picture(&"A".repeat(1000))), ..Logos::default() });
        let mut editor = crate::Editor::new(d.clone());
        assert!(editor.edit("Rename", |d| d.project.name = "Depot".into()));
        assert!(Arc::ptr_eq(&editor.document().assets, &d.assets));
        // Setting the same again is no change, and makes no other copy.
        let logos = d.logos();
        assert!(!editor.edit("Logo", |d| d.set_logos(&logos)));
    }
}
