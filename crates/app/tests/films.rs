//! The scripts of the short films in `films`: that the app still has everything they point
//! at, and that what they do still comes to what it should. Nothing is drawn.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, dead_code)]

#[path = "../examples/film/player.rs"]
mod player;
#[path = "../examples/film/script.rs"]
mod script;

use std::{collections::HashSet, path::Path, sync::Arc};

use gpui_kit::component::ThemeMode;
use nexmap_app::{assets::Assets, theme};

use self::{
    player::Player,
    script::{Count, Film, Step, Target},
};

fn films() -> Vec<Film> {
    script::all(&Path::new(env!("CARGO_MANIFEST_DIR")).join("films")).unwrap()
}

#[test]
fn every_film_can_still_be_made_and_each_goes_on_from_the_one_before() {
    let text = Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new(theme::SANS));
    let mut player = Player::new(ThemeMode::Dark, text, Arc::new(Assets), || Ok(None), 1.).unwrap();
    let mut before = None;
    for film in films() {
        assert_eq!(film.after, before, "{} begins where the one before it ends", film.name);
        player.play(&film, None).unwrap_or_else(|why| panic!("{why}"));
        before = Some(film.name);
    }
}

#[test]
fn what_is_said_fits_and_every_film_has_what_it_needs() {
    for film in films() {
        let said: Vec<&String> = film
            .steps
            .iter()
            .filter_map(|(_, step)| match step {
                Step::Say(words) => Some(words),
                _ => None,
            })
            .collect();
        for words in &said {
            assert!(script::fits(words), "{}: too long for one line: {words}", film.name);
            assert!(!words.contains('!'), "{}: {words}", film.name);
        }
        assert_eq!(
            said.iter().collect::<HashSet<_>>().len(),
            said.len(),
            "{} says something twice",
            film.name
        );
        let has = |what: fn(&Step) -> bool| film.steps.iter().filter(|(_, s)| what(s)).count();
        assert_eq!(has(|s| matches!(s, Step::Poster)), 1, "{} needs one poster", film.name);
        assert_eq!(has(|s| matches!(s, Step::Film(true))), 1, "{} is filmed in one piece", film.name);
        assert!(has(|s| matches!(s, Step::Check(..))) > 0, "{} checks what it does", film.name);
        assert!(!film.title.is_empty() && film.about.ends_with('.'), "{}", film.name);
    }
}

/// On GitHub the guide shows a picture that leads to the film on the website, and there the
/// film stands in its place.
#[test]
fn the_guide_only_shows_films_there_are_and_has_their_pictures() {
    let guide = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide");
    let films: HashSet<String> = films().iter().map(|f| f.slug().to_owned()).collect();
    let (mut shown, mut listed) = (HashSet::new(), HashSet::new());
    for entry in std::fs::read_dir(&guide).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "md") {
            continue;
        }
        let page = path.file_stem().unwrap().to_string_lossy().into_owned();
        for link in std::fs::read_to_string(&path).unwrap().split("](").skip(1) {
            let address = link.split(')').next().unwrap();
            let Some((before, slug)) = address.split_once("#film-") else { continue };
            assert!(films.contains(slug), "{page}.md names {slug}, and there is no such film");
            let own = format!("https://nexmap.xyz/docs/desktop/{page}/");
            if before != own {
                // A link to a film that stands on another page.
                listed.insert(slug.to_owned());
                let other = before.trim_end_matches('/').rsplit('/').next().unwrap();
                let other = std::fs::read_to_string(guide.join(format!("{other}.md"))).unwrap();
                assert!(other.contains(&format!("]({address})")), "{page}.md: {slug} is not at {before}");
                continue;
            }
            for look in ["dark", "light"] {
                let picture = guide.join(format!("images/film-{slug}-{look}.webp"));
                assert!(picture.exists(), "{} is missing", picture.display());
            }
            assert!(shown.insert(slug.to_owned()), "{slug} is in the guide twice");
        }
    }
    assert_eq!(shown, films, "every film stands on a page of the guide");
    assert_eq!(listed, films, "films.md has all of them");
}

#[test]
fn scripts_are_read_and_mistakes_are_named() {
    let film = script::read(
        "x",
        "title T\nabout A.\n# a note\non\nlook device:FW-1 1.8\ndrag library-switch to device:FW-1 + 0,120 to place:0,-40\ncheck links 3\n",
    )
    .unwrap();
    let near = Target::From(Box::new(Target::Device("FW-1".into())), 0., 120.);
    let steps: Vec<Step> = film.steps.into_iter().map(|(_, step)| step).collect();
    assert_eq!(
        steps,
        [
            Step::Film(true),
            Step::Look(Some(Target::Device("FW-1".into())), f64::from(1.8_f32)),
            Step::Drag(vec![Target::Id("library-switch".into()), near, Target::Place(0., -40.)]),
            Step::Check(Count::Links, 3),
        ]
    );
    for (wrong, why) in [
        ("jump", "line 3: there is no step called jump"),
        ("drop plan.svg", "line 3: drop it on what?"),
        ("look all of it", "line 3: it is not a number"),
        ("drag a", "line 3: drag it to what?"),
        ("click thing:x", "line 3: nothing is pointed at by thing"),
        ("check cats 3", "line 3: nothing is known about cats"),
    ] {
        let found = script::read("x", &format!("title T\nabout A.\n{wrong}")).err().unwrap();
        assert_eq!(found.to_string(), why);
    }
}
