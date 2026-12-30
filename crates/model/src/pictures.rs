//! Pictures that belong to a design: they are entries of its `assets`, named by the hash of
//! what is in them, and whatever shows one refers to it by that id. So the same picture in
//! ten places is there once.
//!
//! This crate only keeps them. `nexmap-images` makes them, and is the only one to open them:
//! a file may come from anyone, and hold anything under any name. What is not a picture of
//! ours is kept as it is and never shown.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use serde_json::{Value, json};

use crate::{Document, Id, SCHEMA_VERSION};

const KIND: &str = "picture";
/// A drawing kept as shapes, such as a page of a PDF. Only a floor plan shows one, so
/// [`Document::picture`] does not give it out.
const DRAWING: &str = "drawing";
/// How the id of a picture begins, before the hash.
const NAMED: &str = "sha256-";

/// The most that all pictures of a design may take, in bytes.
pub const MOST_PICTURES: usize = 20 * 1024 * 1024;

/// The pictures of a design would come to more than [`MOST_PICTURES`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooManyPictures;

impl std::fmt::Display for TooManyPictures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "The pictures of this project would come to more than {} MB, which is the most it can hold. Remove one you do not need first.",
            MOST_PICTURES >> 20
        )
    }
}

impl std::error::Error for TooManyPictures {}

/// One picture, as a `data:image/` address that holds all of it. Cheap to clone.
#[derive(Clone, Debug)]
pub struct Picture {
    pub id: Id,
    pub href: Arc<str>,
    /// In pixels.
    pub width: u32,
    pub height: u32,
}

impl PartialEq for Picture {
    /// The id is made from the content.
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.href.len() == other.href.len()
    }
}

impl Picture {
    /// Reads an entry, without looking into the picture itself.
    fn read(entry: &Value) -> Option<Self> {
        Self::of_kind(entry, KIND)
    }

    fn of_kind(entry: &Value, kind: &str) -> Option<Self> {
        let side = |name: &str| entry[name].as_u64().and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0);
        if entry["kind"].as_str() != Some(kind) {
            return None;
        }
        let id = entry["id"].as_str().filter(|id| id.starts_with(NAMED))?;
        let href = entry["href"].as_str().filter(|href| crate::is_embedded_image(href))?;
        Some(Self { id: id.into(), href: href.into(), width: side("width")?, height: side("height")? })
    }

    pub(crate) fn from_value(value: &Value) -> Option<Self> {
        Self::read(value)
    }

    pub(crate) fn to_value(&self) -> Value {
        let kind = if self.is_drawing() { DRAWING } else { KIND };
        json!({
            "id": self.id, "kind": kind, "width": self.width, "height": self.height, "href": &*self.href,
        })
    }

    /// Whether it is kept as shapes, and not as pixels.
    pub fn is_drawing(&self) -> bool {
        self.href.starts_with("data:image/svg+xml")
    }

    /// Bytes in it, near enough.
    fn weight(&self) -> usize {
        self.href.len() / 4 * 3
    }
}

/// Whether an entry is a picture that this program put there.
fn is_ours(entry: &Value) -> bool {
    let known = entry["kind"].as_str().is_some_and(|kind| kind == KIND || kind == DRAWING);
    known && entry["id"].as_str().is_some_and(|id| id.starts_with(NAMED))
}

impl Document {
    /// The picture with this id. `None` when it is not there or is no picture of ours.
    /// Whether it can be drawn is not known before it is opened.
    pub fn picture(&self, id: &Id) -> Option<Picture> {
        Picture::read(self.assets.iter().find(|entry| entry["id"].as_str() == Some(id.as_str()))?)
    }

    /// The same for what lies under a floor plan, which may also be a drawing.
    pub fn picture_or_drawing(&self, id: &Id) -> Option<Picture> {
        let entry = self.assets.iter().find(|entry| entry["id"].as_str() == Some(id.as_str()))?;
        Picture::read(entry).or_else(|| Picture::of_kind(entry, DRAWING))
    }

    /// Puts a picture into the design, once. Whatever shows it then refers to its id.
    pub fn add_picture(&mut self, picture: &Picture) {
        let there = self.picture_or_drawing(&picture.id);
        if there.is_some_and(|other| other == *picture && other.href == picture.href) {
            return;
        }
        let mut assets = Vec::clone(&self.assets);
        // A damaged one under the same name gives way.
        assets.retain(|entry| entry["id"].as_str() != Some(picture.id.as_str()));
        assets.push(picture.to_value());
        self.assets = Arc::new(assets);
    }

    /// Everything in the design that refers to a picture. A new kind of thing with a picture
    /// adds itself here, or its pictures go at the next save.
    fn pictures_shown(&self) -> HashSet<&str> {
        let logo = self.project.logo.iter().flat_map(|logo| [&logo.light, &logo.dark]);
        let services = self.services.iter().filter_map(|service| service.picture_id.as_ref());
        let plans = self.floor_plans.iter().filter_map(|p| Some(&p.picture.as_ref()?.picture_id));
        logo.flatten().chain(services).chain(plans).map(Id::as_str).collect()
    }

    /// The pictures of services that are there, each once, by their ids. A service whose
    /// picture is not among them has its symbol. This copies them, so keep what it gives.
    pub fn pictures_of_services(&self) -> HashMap<Id, Picture> {
        let used: HashSet<&str> =
            self.services.iter().filter_map(|s| s.picture_id.as_ref()).map(Id::as_str).collect();
        if used.is_empty() {
            return HashMap::new();
        }
        let mut out = HashMap::new();
        for entry in self.assets.iter() {
            // A damaged list may use an id twice, and the first is the one.
            if entry["id"].as_str().is_some_and(|id| used.contains(id) && !out.contains_key(id))
                && let Some(picture) = Picture::read(entry)
            {
                out.insert(picture.id.clone(), picture);
            }
        }
        out
    }

    /// Gives a service a picture of its own, or takes it away. Returns false, and changes
    /// nothing, when there is no such service.
    pub fn set_picture(&mut self, service: &Id, picture: Option<&Picture>) -> bool {
        if !self.services.contains(service.as_str()) {
            return false;
        }
        picture.into_iter().for_each(|picture| self.add_picture(picture));
        self.services.update(service.as_str(), |s| s.picture_id = picture.map(|p| p.id.clone()));
        true
    }

    /// Whether these pictures still fit beside those that are shown. The rest go anyway.
    pub fn room_for<'a>(
        &self,
        pictures: impl IntoIterator<Item = &'a Picture>,
    ) -> Result<(), TooManyPictures> {
        let shown = self.pictures_shown();
        let mut held: Vec<Picture> = self
            .assets
            .iter()
            .filter(|entry| entry["id"].as_str().is_some_and(|id| shown.contains(id)))
            .filter_map(Picture::read)
            .collect();
        for picture in pictures {
            if !held.iter().any(|other| other.id == picture.id) {
                held.push(picture.clone());
            }
        }
        let drawings = self
            .assets
            .iter()
            .filter(|entry| entry["kind"].as_str() == Some(DRAWING))
            .filter(|entry| entry["id"].as_str().is_some_and(|id| shown.contains(id)))
            .filter_map(|entry| Some(entry["href"].as_str()?.len()));
        let weight = held.iter().map(Picture::weight).sum::<usize>() + drawings.sum::<usize>();
        if weight <= MOST_PICTURES { Ok(()) } else { Err(TooManyPictures) }
    }

    /// The pictures to write into a file: without those that nothing shows any more. The
    /// open design keeps them, as undo may bring back what showed them. `None` when all of
    /// them stay. In a file from a later version something may show one that is not known
    /// here, so there they all stay.
    pub(crate) fn assets_to_save(&self) -> Option<Arc<Vec<Value>>> {
        if self.schema_version != SCHEMA_VERSION {
            return None;
        }
        let shown = self.pictures_shown();
        let stays =
            |entry: &&Value| !is_ours(entry) || entry["id"].as_str().is_some_and(|id| shown.contains(id));
        let count = self.assets.iter().filter(stays).count();
        (count < self.assets.len()).then(|| Arc::new(self.assets.iter().filter(stays).cloned().collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Logos, Service, load, to_json};

    pub(crate) fn picture(word: &str) -> Picture {
        Picture {
            id: format!("sha256-{word}").as_str().into(),
            href: format!("data:image/png;base64,{word}").into(),
            width: 40,
            height: 10,
        }
    }

    fn logo(word: &str) -> Logos {
        Logos { light: Some(picture(word)), ..Logos::default() }
    }

    fn reopened(d: &Document) -> Document {
        load(to_json(d).unwrap().as_bytes()).unwrap().document
    }

    #[test]
    fn a_picture_goes_when_nothing_shows_it_but_not_while_undo_may_need_it() {
        let mut d = Document::new("Office");
        let theirs = json!({"id": "theirs", "kind": "sound"});
        d.assets = Arc::new(vec![theirs.clone(), json!(7)]);
        let mut editor = crate::Editor::new(d);
        editor.edit("One", |d| d.set_logos(&logo("AAAA")));
        editor.edit("Two", |d| d.set_logos(&logo("BBBB")));
        assert_eq!(editor.document().assets.len(), 4);
        let saved = reopened(editor.document());
        assert_eq!((saved.assets.len(), saved.logos()), (3, logo("BBBB")));
        assert_eq!(saved.assets[0], theirs);
        editor.undo();
        assert_eq!(reopened(editor.document()).logos(), logo("AAAA"));
    }

    #[test]
    fn a_picture_of_a_service_stays_as_long_as_one_shows_it() {
        let mut d = Document::new("House");
        d.services = ["A", "B"].map(Service::new).into_iter().collect();
        let ids: Vec<Id> = d.services.ids().cloned().collect();
        assert!(d.set_picture(&ids[0], Some(&picture("AAAA"))));
        assert!(d.set_picture(&ids[1], Some(&picture("AAAA"))));
        d.set_logos(&logo("AAAA"));
        assert_eq!((d.assets.len(), reopened(&d) == d), (1, true));
        d.set_logos(&Logos::default());
        d.remove_services(&[ids[0].clone()].into());
        assert_eq!(reopened(&d).pictures_of_services().len(), 1);
        assert!(d.set_picture(&ids[1], None) && !d.set_picture(&ids[0], None));
        assert!(reopened(&d).assets.is_empty());
        // One that is not there, or is no picture of ours, is passed over and kept.
        let theirs = json!({"id": "sha256-x", "kind": "picture", "href": "https://example.net/a.png"});
        d.assets = Arc::new(vec![theirs]);
        d.services.update(ids[1].as_str(), |s| s.picture_id = Some("sha256-x".into()));
        assert!(d.pictures_of_services().is_empty());
        assert_eq!(reopened(&d), d);
    }

    #[test]
    fn a_file_from_a_later_version_keeps_every_picture() {
        let mut d = Document::new("Office");
        d.add_picture(&picture("AAAA"));
        assert!(reopened(&d).assets.is_empty());
        d.schema_version = SCHEMA_VERSION + 1;
        d.min_reader = Some(8);
        assert_eq!(reopened(&d).assets.len(), 1);
    }

    #[test]
    fn a_floor_plan_keeps_its_picture_and_its_drawing() {
        let mut d = Document::new("Office");
        d.add_picture(&picture("AAAA"));
        let mut assets = Vec::clone(&d.assets);
        assets.push(json!({"id": "sha256-shapes", "kind": "drawing", "href": "A".repeat(MOST_PICTURES)}));
        assets.push(json!({"id": "sha256-old", "kind": "drawing", "href": "A"}));
        d.assets = Arc::new(assets);
        for shown in ["sha256-AAAA", "sha256-shapes"] {
            let mut plan = crate::FloorPlan::new(None, 40., 10.);
            plan.picture = Some(crate::PlanPicture::new(shown.into()));
            d.floor_plans.insert(plan);
        }
        let saved = reopened(&d);
        assert_eq!(saved.assets.len(), 2);
        assert!(saved.picture(&"sha256-shapes".into()).is_none(), "it is kept, and not taken for a picture");
        assert_eq!(d.room_for([&picture("BBBB")]), Err(TooManyPictures));
        d.floor_plans.retain(|_| false);
        assert!(reopened(&d).assets.is_empty());
    }

    #[test]
    fn a_design_holds_only_so_much() {
        let mut d = Document::new("Office");
        let large = |n: usize| Picture { href: "A".repeat(700_000).into(), ..picture(&n.to_string()) };
        let many: Vec<Picture> = (0..41).map(large).collect();
        assert_eq!(d.room_for(&many[..39]), Ok(()));
        assert_eq!(d.room_for(&many), Err(TooManyPictures));
        // The same one again takes no more room, and one that nothing shows takes none.
        many.iter().for_each(|p| d.add_picture(p));
        assert_eq!(d.room_for(many.iter().take(39).chain(&many[..1])), Ok(()));
        assert!(TooManyPictures.to_string().contains("20 MB"));
    }

    #[test]
    fn a_picture_in_many_places_is_there_once() {
        let mut d = Document::new("Office");
        for _ in 0..10_000 {
            d.add_picture(&picture("AAAA"));
        }
        assert_eq!(d.assets.len(), 1);
    }
}
