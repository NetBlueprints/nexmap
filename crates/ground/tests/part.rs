//! Only what is shown of a page goes to others, really cut.

#![allow(clippy::unwrap_used)]

use nexmap_ground::{
    part::{self, Cut, Partly},
    picture, plans,
    samples::{drawn, page},
};
use nexmap_model::*;
use nexmap_picture::{Lying, Part};
use nexmap_plan::redact::{RedactOptions, redact};

fn pictures() -> RedactOptions {
    RedactOptions { keep_floor_plans: true, keep_floor_pictures: true, ..Default::default() }
}

fn cut(whole: &Partly) -> Option<Cut> {
    let bytes = nexmap_picture::embedded(&whole.picture.href)?;
    let (cut, at) = nexmap_picture::cut(&bytes, Part { corners: whole.corners }).unwrap()?;
    let picture = picture::keep(&cut.href, cut.width, cut.height)?;
    Some(Cut { picture, place: [at.x, at.y, at.width, at.height] })
}

/// Words of the page that others must not get. An id is 21 letters by chance and a design has dozens of
/// them, so a word of three letters stands in one of them every few hundred times. These never do.
const WORDS: [&str; 3] = ["5550100", "Quaysidemarket", "Adalbertina"];

/// The office on a page that has words in its title block, cropped to the building.
fn cropped() -> Document {
    let mut doc = drawn();
    let marked = page(&doc, "plan", "Ground floor").replace(
        "<rect width=\"2100\"",
        "<title>Quaysidemarket 12</title><desc id=\"tel-5550100\">x</desc><rect width=\"2100\"",
    );
    let bytes = marked.replace("Scale 1:50", "Adalbertina Example 5550100");
    assert!(WORDS.iter().all(|word| bytes.contains(word)));
    // As it is brought in: words are drawn, and no longer written.
    let made = nexmap_picture::read(bytes.as_bytes()).unwrap();
    let made = picture::keep(&made.href, made.width, made.height).unwrap();
    plans::set_picture(&mut doc, &"plan".into(), &made).unwrap();
    plans::crop(&mut doc, &"plan".into(), Rect { x: 40., y: 40., width: 1920., height: 1220. }).unwrap();
    doc
}

/// The sheet of a floor, a pixel for every two units.
fn seen(doc: &Document) -> nexmap_picture::Pixels {
    let plan = doc.floor_plans.at(0).unwrap();
    let lies = plan.picture.as_ref().unwrap();
    let picture = doc.picture_or_drawing(&lies.picture_id).unwrap();
    let lying = Lying {
        turn: lies.turn.unwrap_or(0.),
        wide: f64::from(picture.width) * lies.scale / 2.,
        x: lies.x / 2.,
        y: lies.y / 2.,
        width: (plan.width / 2.) as u32,
        height: (plan.height / 2.) as u32,
    };
    nexmap_picture::to_lie(&nexmap_picture::embedded(&picture.href).unwrap(), lying).unwrap()
}

/// Places where the two are not the same, not even one pixel further.
fn apart(a: &nexmap_picture::Pixels, b: &nexmap_picture::Pixels) -> usize {
    assert_eq!((a.width, a.height), (b.width, b.height));
    let at = |of: &nexmap_picture::Pixels, x: u32, y: u32| of.rgba[((y * a.width + x) * 4 + 1) as usize];
    let places = (3..a.height - 3).flat_map(|y| (3..a.width - 3).map(move |x| (x, y)));
    places
        .filter(|(x, y)| {
            let one = at(a, *x, *y);
            !(y - 1..=y + 1).any(|v| (x - 1..=x + 1).any(|u| at(b, u, v).abs_diff(one) < 50))
        })
        .count()
}

/// Every shape that is in the picture of the first plan, as points of the sheet.
fn reach(doc: &Document) -> f64 {
    let plan = doc.floor_plans.at(0).unwrap();
    let lies = plan.picture.as_ref().unwrap();
    let picture = doc.picture_or_drawing(&lies.picture_id).unwrap();
    let corners = [(0., 0.), (1., 0.), (1., 1.), (0., 1.)]
        .map(|(x, y)| Point { x: x * f64::from(picture.width), y: y * f64::from(picture.height) });
    let over = corners
        .map(|p| lies.onto_plan(p))
        .map(|p| (-p.x).max(-p.y).max(p.x - plan.width).max(p.y - plan.height));
    over.into_iter().fold(0., f64::max)
}

fn picture_text(doc: &Document) -> String {
    let id = &doc.floor_plans.at(0).unwrap().picture.as_ref().unwrap().picture_id;
    let bytes = nexmap_picture::embedded(&doc.picture_or_drawing(id).unwrap().href).unwrap();
    String::from_utf8(bytes).unwrap()
}

#[test]
fn a_safe_copy_has_only_the_part_of_a_page_that_is_shown() {
    let doc = cropped();
    // Whoever forgets to cut it gives nothing away.
    let forgot = redact(&doc, pictures());
    assert_eq!((forgot.dropped.floor_pictures, forgot.document.assets.len()), (1, 0));

    let safe = redact(&part::only_shown(&doc, cut), pictures());
    assert_eq!((safe.dropped.floor_pictures, safe.document.assets.len()), (0, 1));
    let safe = safe.document;
    assert!(apart(&seen(&doc), &seen(&safe)) < 20);
    assert!(reach(&doc) > 100. && reach(&safe) < 0.6, "{}", reach(&safe));

    // The words are curves by now, so they are counted: those of the block at the bottom, and the
    // letters of the grid along the top, are gone and those in the rooms are there.
    let letters =
        |doc: &Document| picture_text(doc).matches('z').count() + picture_text(doc).matches('Z').count();
    let (whole, left) = (letters(&doc), letters(&safe));
    assert!(left < whole - 20 && left > whole / 3, "{left} of {whole}");
    let file = to_json(&safe).unwrap();
    for word in WORDS {
        assert!(!file.contains(word) && !picture_text(&safe).contains(word), "{word}");
    }
}

#[test]
fn a_floor_that_was_turned_is_cut_as_it_lies() {
    for degrees in [90., 180., 270., 7.] {
        let mut doc = cropped();
        let plan = Id::from("plan");
        if degrees == 7. {
            let (sin, cos) = 7f64.to_radians().sin_cos();
            let from = Point { x: 100., y: 100. };
            plans::straighten(&mut doc, &plan, from, Point { x: 100. + 900. * cos, y: 100. - 900. * sin })
                .unwrap();
        } else {
            plans::turn(&mut doc, &plan, (degrees / 90.) as u8).unwrap();
        }
        let safe = part::only_shown(&doc, cut);
        assert_eq!(part::of(&safe, &plan), None);
        let off = apart(&seen(&doc), &seen(&safe));
        assert!(off < 40, "{degrees}: {off}");
        assert_ne!(safe.floor_plans.at(0).unwrap().picture, doc.floor_plans.at(0).unwrap().picture);
    }
}

#[test]
fn the_rest_of_a_page_is_thrown_away_in_one_step() {
    let doc = cropped();
    let plan = Id::from("plan");
    let whole = part::of(&doc, &plan).unwrap();
    let cut = cut(&whole).unwrap();
    let mut editor = Editor::new(doc.clone());
    editor.edit("Throw it away", |d| part::keep_only(d, &whole, Some(&cut)).unwrap());
    let after = editor.document().clone();
    assert!(!plans::is_cropped(&after, after.floor_plans.at(0).unwrap()));
    assert_eq!((&after.spots, &after.room_outlines), (&doc.spots, &doc.room_outlines));
    // What is saved has the page no more.
    let saved = load(to_json(&after).unwrap().as_bytes()).unwrap().document;
    assert_eq!(saved.assets.len(), 1);
    assert!(saved.picture_or_drawing(&whole.picture.id).is_none());
    // Somebody moved it in the meantime: nothing is done.
    let mut moved = after;
    let was = moved.clone();
    assert!(part::keep_only(&mut moved, &whole, Some(&cut)).is_err());
    assert_eq!(moved, was);
    editor.undo();
    assert_eq!(*editor.document(), doc);
}

#[test]
fn a_picture_beside_its_sheet_does_not_go_along() {
    let mut doc = cropped();
    doc.floor_plans.update("plan", |p| p.picture.as_mut().unwrap().x = 1e5);
    let safe = redact(&part::only_shown(&doc, cut), pictures());
    assert!(safe.document.assets.is_empty() && safe.document.floor_plans.at(0).unwrap().picture.is_none());
}
