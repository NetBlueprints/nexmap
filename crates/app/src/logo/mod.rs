//! The logo of a project on the screen: small, beside its name, in its own colours. The
//! dialog that sets it is in [`view`].

#[cfg(feature = "frames")]
mod shots;
mod view;

use std::{path::Path, sync::Arc};

use gpui_kit::*;
use nexmap_model::{Document, Logo, LogoSide, Logos};
use serde_json::{Value, json};

use crate::{
    pictures::{self, Look, Place, Small},
    store::Store,
};
#[cfg(feature = "frames")]
pub use shots::shots;
#[cfg(feature = "frames")]
pub(crate) use shots::{kestrel, with_logo};
pub use view::{How, LogoChanged, LogoView, Whose};

/// Where the library keeps the logo that new projects get, and whether exports have one.
pub const KEPT: &str = "logo";
/// Files over this size are not opened only to look for a logo.
const MAX_FILE: u64 = 64 * 1024 * 1024;

/// What this computer remembers about logos.
#[derive(Clone, Debug, PartialEq)]
struct Kept {
    /// For new projects. Empty for none.
    usual: Logos,
    on_exports: bool,
}

impl Default for Kept {
    fn default() -> Self {
        Self { usual: Logos::default(), on_exports: true }
    }
}

impl Global for Kept {}

/// Takes over what the library remembers.
pub(crate) fn adopt(stored: Option<&Value>, cx: &mut App) {
    let nothing = Value::Null;
    let stored = stored.unwrap_or(&nothing);
    cx.set_global(Kept {
        usual: Logos::from_value(&stored["usual"]),
        on_exports: stored["onExports"].as_bool().unwrap_or(true),
    });
}

fn keep(change: impl FnOnce(&mut Kept), cx: &mut App) {
    let before = cx.try_global::<Kept>().cloned().unwrap_or_default();
    let mut kept = before.clone();
    change(&mut kept);
    if kept == before {
        return;
    }
    cx.set_global(kept.clone());
    if let Some(store) = Store::global(cx) {
        let work = move |l: &mut nexmap_library::Library| {
            // Words a later version put there stay.
            let mut stored = l.setting(KEPT)?.filter(Value::is_object).unwrap_or_else(|| json!({}));
            stored["onExports"] = kept.on_exports.into();
            stored["usual"] = if kept.usual.is_empty() { Value::Null } else { kept.usual.to_value() };
            l.set_setting(KEPT, &stored)
        };
        store.read(cx).read(cx, work).detach_and_log_err(cx);
    }
}

/// Whether what is exported has the logo, as it was chosen last.
pub(crate) fn on_exports(cx: &App) -> bool {
    cx.try_global::<Kept>().is_none_or(|kept| kept.on_exports)
}

pub(crate) fn set_on_exports(on: bool, cx: &mut App) {
    keep(|kept| kept.on_exports = on, cx);
}

/// The logo that new projects get. Empty for none.
pub(crate) fn usual(cx: &App) -> Logos {
    cx.try_global::<Kept>().map(|kept| kept.usual.clone()).unwrap_or_default()
}

pub(crate) fn set_usual(logos: Logos, cx: &mut App) {
    keep(|kept| kept.usual = logos, cx);
}

/// Gives a new project the logo that new projects get, unless it has one.
pub(crate) fn give(document: &mut Document, cx: &App) {
    let usual = usual(cx);
    if !document.has_logo() && !usual.is_empty() {
        document.set_logos(&usual);
    }
}

/// The logo in a project's file. Empty for a protected one, and for one that cannot be read.
pub(crate) fn of_file(path: &Path) -> Logos {
    let small = std::fs::metadata(path).is_ok_and(|about| about.is_file() && about.len() <= MAX_FILE);
    let Some(bytes) = small.then(|| std::fs::read(path).ok()).flatten() else { return Logos::default() };
    // Most have none, and reading one of those in full would be for nothing.
    if !bytes.windows(7).any(|w| w == b"\"logo\":") {
        return Logos::default();
    }
    // Whether it may open is for the library to say, and it has.
    nexmap_model::load_any(&bytes).map(|loaded| loaded.document.logos()).unwrap_or_default()
}

/// The logo on a background, or the other one where that is missing or damaged. The second
/// value says that it is the other.
pub(crate) fn look(
    logos: &Logos,
    on: Hsla,
    room: (f32, f32),
    window: &mut Window,
    cx: &mut App,
) -> Option<(Small, bool)> {
    let ground = pictures::ground(on);
    let dark = ground.iter().map(|c| u32::from(*c)).sum::<u32>() < 384;
    let side = if dark { LogoSide::Dark } else { LogoSide::Light };
    let place = Place { room, ground: Some(ground) };
    for (side, stands_in) in [(side, false), (side.other(), true)] {
        let Some(picture) = logos.get(side) else { continue };
        match pictures::look(picture, place, window, cx) {
            Look::Waiting => return None,
            Look::Ready(small) => return Some((small, stands_in)),
            Look::Nothing => {}
        }
    }
    None
}

/// The logo of an organisation that does not exist, for a sample.
pub(crate) fn example() -> Logos {
    const LIGHT: &[u8] = include_bytes!("../../assets/example-logo-light.svg");
    const DARK: &[u8] = include_bytes!("../../assets/example-logo-dark.svg");
    let take = |bytes: &[u8]| {
        let source = nexmap_images::Source::Bytes(bytes.to_vec());
        pictures::take(source, &Default::default()).ok().map(|(picture, _)| picture)
    };
    Logos { light: take(LIGHT), dark: take(DARK), organisation: "Kestrel Harbour Works".into() }
}

/// What the interface says for a logo.
pub(crate) fn spoken(logos: &Logos) -> SharedString {
    match logos.organisation.trim() {
        "" => "Logo".into(),
        name => format!("Logo of {name}").into(),
    }
}

/// The logo of the design a view shows, looked up again only when it has changed.
#[derive(Default)]
pub struct Followed {
    seen: Option<(Arc<Vec<Value>>, Option<Logo>)>,
    logos: Logos,
}

impl Followed {
    pub fn logos(&mut self, document: &Document) -> &Logos {
        let same = self.seen.as_ref().is_some_and(|(assets, logo)| {
            Arc::ptr_eq(assets, &document.assets) && *logo == document.project.logo
        });
        if !same {
            self.seen = Some((document.assets.clone(), document.project.logo.clone()));
            self.logos = document.logos();
        }
        &self.logos
    }

    /// The logo, no larger than `room`, for a background of this colour.
    pub fn badge(
        &mut self,
        id: &'static str,
        document: &Document,
        on: Hsla,
        room: (f32, f32),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Stateful<Div>> {
        if !document.has_logo() {
            return None;
        }
        let logos = self.logos(document);
        let (small, _) = look(logos, on, room, window, cx)?;
        let spoken = spoken(logos);
        Some(small.draw().id(id).debug_selector(move || id.into()).role(Role::Image).aria_label(spoken))
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::{Document, Logos, adopt, give, json, of_file, on_exports, pictures, usual};

    const LIGHT: &[u8] = include_bytes!("../../../images/tests/pictures/kestrel-light.svg");

    fn kestrel() -> Logos {
        let source = nexmap_images::Source::Bytes(LIGHT.to_vec());
        let (light, _) = pictures::take(source, &Default::default()).unwrap();
        Logos { light: Some(light), dark: None, organisation: "Kestrel Harbour Works".into() }
    }

    #[test]
    fn a_protected_file_gives_nothing_away() {
        let folder = tempfile::tempdir().unwrap();
        let places = nexmap_library::Places {
            data: folder.path().join("data"),
            library: folder.path().join("designs"),
        };
        let (mut library, _) = nexmap_library::Library::open(places).unwrap();
        let mut document = Document::new("Office");
        document.set_logos(&kestrel());
        let mut paths = Vec::new();
        for password in [None, Some("an invented password")] {
            let place = nexmap_library::NewProject { password, ..Default::default() };
            let mut own = document.clone();
            own.project.id = nexmap_model::Id::new();
            paths.push(library.create_project(own, &place).unwrap().project.path().to_owned());
        }
        assert_eq!(of_file(&paths[0]), kestrel());
        assert!(of_file(&paths[1]).is_empty());
        // Nor is it anywhere else that the library writes.
        let picture = kestrel().light.unwrap().href;
        let needle = &picture.as_bytes()[40..120];
        let mut found = Vec::new();
        // Some systems have two names for the folder of things that do not last.
        let mut folders = vec![dunce::canonicalize(folder.path()).unwrap()];
        while let Some(next) = folders.pop() {
            for entry in std::fs::read_dir(next).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if std::fs::read(&path).unwrap().windows(needle.len()).any(|w| w == needle) {
                    found.push(path);
                }
            }
        }
        assert_eq!(found, [paths[0].clone()]);
    }

    #[gpui_kit::test]
    fn new_projects_get_the_usual_logo_and_keep_their_own(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let mut document = Document::new("New");
            give(&mut document, cx);
            assert!(!document.has_logo() && on_exports(cx));
            let logos = kestrel();
            adopt(Some(&json!({ "usual": logos.to_value(), "onExports": false })), cx);
            give(&mut document, cx);
            assert_eq!((document.logos(), on_exports(cx)), (logos, false));
            let own = Logos { organisation: "Tern Street".into(), ..Logos::default() };
            document.set_logos(&own);
            give(&mut document, cx);
            assert_eq!(document.logos(), own);
            // Whatever else is there does no harm.
            adopt(Some(&json!(["damaged"])), cx);
            assert!(usual(cx).is_empty() && on_exports(cx));
        });
    }
}
