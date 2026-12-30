//! A long time of random work, with undo, saving and damage, and nothing breaks.

#![allow(clippy::unwrap_used)]

use std::collections::HashSet;

use nexmap_engine::LengthUnit;
use nexmap_ground::{
    find, outlines, picture, placing,
    plans::{self, Start},
    samples::office,
    shape,
    sheet::{Aim, Sheet, Sizes},
    units,
};
use nexmap_model::*;
use nexmap_plan::{clone, diff, places, redact};
use nexmap_rack::{areas, placement};

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % sides.max(1)
    }

    fn number(&mut self) -> f64 {
        match self.roll(40) {
            0 => f64::NAN,
            1 => f64::INFINITY,
            2 => -1e300,
            3 => 0.,
            _ => self.roll(24_000) as f64 / 10. - 200.,
        }
    }

    fn point(&mut self) -> Point {
        Point { x: self.number(), y: self.number() }
    }

    fn one<T: Clone>(&mut self, all: &[T]) -> Option<T> {
        all.get(self.roll(all.len())).cloned()
    }
}

fn work(d: &mut Document, dice: &mut Dice) {
    let plan = dice.one(&d.floor_plans.ids().cloned().collect::<Vec<_>>()).unwrap_or("none".into());
    let outline = dice.one(&d.room_outlines.ids().cloned().collect::<Vec<_>>()).unwrap_or("none".into());
    let spot = dice.one(&d.spots.ids().cloned().collect::<Vec<_>>()).unwrap_or("none".into());
    let place = dice.one(&d.locations.ids().cloned().collect::<Vec<_>>()).unwrap_or("none".into());
    let device = dice.one(&d.devices.ids().cloned().collect::<Vec<_>>()).unwrap_or("none".into());
    let rack = dice.one(&d.racks.ids().cloned().collect::<Vec<_>>()).unwrap_or("none".into());
    let what =
        if dice.roll(4) == 0 { SpotThing::rack(rack.clone()) } else { SpotThing::device(device.clone()) };
    let spots = HashSet::from([spot]);
    let corner = dice.roll(7);
    match dice.roll(36) {
        0 if d.floor_plans.len() < 4 => {
            let start = [Start::Empty, Start::Sized { width: dice.number(), height: dice.number() }];
            let _ = plans::add(d, Some(&place), dice.one(&start).unwrap());
        }
        1 => drop(plans::set_scale(d, &plan, dice.point(), dice.point(), dice.number() / 40.)),
        2 => drop(plans::clear_scale(d, &plan)),
        3 | 4 => {
            let word = ["QUFB", "QUFC", "QUFD"][dice.roll(3)];
            let href = format!("data:image/png;base64,{word}");
            if let Some(made) = picture::keep(&href, dice.number(), dice.number()) {
                let _ = plans::set_picture(d, &plan, &made);
            }
        }
        5 if dice.roll(4) == 0 => {
            let (from, size) = (dice.point(), dice.point());
            drop(plans::crop(d, &plan, Rect { x: from.x, y: from.y, width: size.x, height: size.y }));
        }
        5 if dice.roll(3) == 0 => drop(plans::turn(d, &plan, dice.roll(9) as u8)),
        5 if dice.roll(3) == 0 => drop(plans::straighten(d, &plan, dice.point(), dice.point())),
        5 if dice.roll(4) == 0 => drop(plans::whole_page(d, &plan)),
        5 if dice.roll(4) == 0 => drop(plans::set_strength(d, &plan, dice.number())),
        6 if dice.roll(6) == 0 => drop(plans::another_of(d, &plan)),
        5 => drop(plans::line_up(d, &plan, [dice.point(), dice.point()], [dice.point(), dice.point()])),
        6 if dice.roll(6) == 0 => _ = d.remove_floor_plan(&plan),
        7 => drop(plans::move_before(d, &plan, None)),
        8 | 9 => {
            let mut draft = outlines::Draft::default();
            for _ in 0..3 + dice.roll(6) {
                let _ = draft.go(dice.point(), 10.);
            }
            let _ = outlines::draw(d, &plan, draft.corners(), Some(&place));
        }
        10 => drop(outlines::move_corner(d, &outline, corner, dice.point())),
        11 => drop(outlines::add_corner(d, &outline, corner, dice.point())),
        12 => drop(outlines::remove_corner(d, &outline, corner)),
        13 => drop(outlines::move_wall(d, &outline, corner, dice.point())),
        14 => drop(outlines::move_all(d, &outline, dice.point())),
        15 => _ = outlines::remove(d, &outline),
        16 => drop(outlines::set_room(d, &outline, Some(&place))),
        17 => drop(outlines::new_room(d, &plan, "Room")),
        18..=20 => {
            if let Ok(put) = placing::put(d, &plan, &what, dice.point())
                && let placing::Offer::Set(room) | placing::Offer::Change { to: room, .. } = put.offer
            {
                placing::accept(d, &what, &room).unwrap();
                let at = d.spots.get(put.spot.as_str()).unwrap().at();
                assert_eq!(placing::offer(d, &what, &plan, at), placing::Offer::Nothing);
            }
        }
        21 => placing::move_by(d, &spots, dice.point()),
        22 => placing::turn(d, &spots, dice.number()),
        23 => placing::take_away(d, &spots),
        24 => {
            let size = dice.number();
            let _ = placing::put_all(d, &plan, &place, &|_| size);
        }
        25 if d.devices.len() < 60 => drop(clone::duplicate(d, &HashSet::from([device]), Point::default())),
        26 if d.devices.len() > 8 => d.remove_devices(&HashSet::from([device])),
        27 if d.racks.len() > 1 => _ = placement::remove_rack(d, rack.as_str()),
        28 if d.locations.len() > 6 => places::remove(d, &place),
        29 if d.locations.len() < 20 => drop(areas::duplicate(d, &place)),
        30 if d.locations.len() > 6 => {
            let to = d.locations.at(0).unwrap().id.clone();
            let _ = areas::merge(d, &place, &to);
        }
        31 => {
            d.devices.update(device.as_str(), |d| d.rack_id = d.rack_id.is_none().then_some(rack));
        }
        32 => {
            // Words of any kind, those of a room among them.
            let words = d.locations.get(place.as_str()).map(|l| l.name.to_uppercase());
            d.devices.update(device.as_str(), |d| (d.location, d.location_id) = (words, None));
        }
        33 => {
            let settled = placing::settle(d, &outline);
            let on = d.room_outlines.get(outline.as_str()).map(|o| o.floor_plan_id.clone());
            for what in settled.elsewhere {
                assert_ne!(
                    placing::offer(d, &what, on.as_ref().unwrap(), d.spot_of(&what).unwrap().at()),
                    placing::Offer::Nothing
                );
            }
        }
        _ => {}
    }
}

/// Everything that only looks, with whatever there is.
fn look(d: &Document, dice: &mut Dice) {
    let size = |_: &Spot| (60., 40.);
    for plan in d.floor_plans.iter() {
        let sheet = Sheet::new(d, &plan.id).unwrap();
        let (a, b, reach) = (dice.point(), dice.point(), dice.number().abs());
        let changing = d.room_outlines.at(0).map(|o| &o.id);
        sheet.hit(a, &Sizes { reach, spot: &size }, changing);
        sheet.snap(&Aim {
            at: a,
            reach,
            from: &[b],
            before: Some((b, a)),
            first: Some(b),
            leave_out: changing,
        });
        sheet.within(Rect { x: a.x, y: a.y, width: b.x, height: b.y });
        plans::picture_corners(d, plan);
        plans::bounds(d, plan);
        plans::title(d, plan);
        outlines::rooms_to_choose(d, &plan.id, &[]);
        let waiting = placing::not_placed(d, Some(&plan.id), None);
        // Everything is either placed or in the list, and never both.
        let gear = d.racks.len() + d.devices.iter().filter(|x| x.rack_id.is_none()).count();
        let placed = d.spots.iter().filter(|s| d.is_standing(s)).count();
        assert!(waiting.len() + placed >= gear, "{} waiting, {placed} placed, {gear} in all", waiting.len());
        assert!(waiting.iter().all(|w| placing::whereabouts(d, &w.what).is_none()));
    }
    find::find(d, ["r", "camera", "192", "open off"][dice.roll(4)], None);
    let options = redact::RedactOptions { keep_floor_plans: true, ..Default::default() };
    redact::redact(d, options);
}

/// The plans as a file has them. Reading a number may change its last digit.
fn rounded(d: &Document) -> serde_json::Value {
    fn round(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Number(n) => *value = format!("{:.6e}", n.as_f64().unwrap()).into(),
            serde_json::Value::Array(all) => all.iter_mut().for_each(round),
            serde_json::Value::Object(all) => all.values_mut().for_each(round),
            _ => {}
        }
    }
    let mut all = serde_json::json!([d.floor_plans, d.room_outlines, d.spots]);
    round(&mut all);
    all
}

#[test]
fn random_work_can_be_undone_saved_and_opened() {
    for seed in 0..30 {
        let mut dice = Dice(seed);
        let mut editor = Editor::new(office());
        let mut past = vec![editor.document().clone()];
        for _ in 0..150 {
            if editor.edit("Work", |d| work(d, &mut dice)) {
                past.push(editor.document().clone());
            }
            if dice.roll(12) == 0 {
                look(editor.document(), &mut dice);
            }
        }
        let last = past.last().unwrap();
        for outline in last.room_outlines.iter() {
            assert_eq!(shape::fault(&outline.corners), None, "seed {seed}");
        }
        let opened = load(to_json(last).unwrap().as_bytes()).unwrap();
        assert_eq!(opened.repairs, Vec::<String>::new(), "seed {seed}");
        assert_eq!(rounded(&opened.document), rounded(last), "seed {seed}");
        diff::compare(&past[0], last);
        let steps = past.len();
        for back in past.iter().rev().skip(1) {
            if editor.undo().is_none() {
                break;
            }
            assert_eq!(editor.document(), back, "seed {seed}");
        }
        while editor.redo().is_some() {}
        assert_eq!(editor.document(), past.last().unwrap(), "seed {seed}, {steps} steps");
    }
}

/// Puts something wrong in one place of the file.
fn damage(value: &mut serde_json::Value, dice: &mut Dice) {
    use serde_json::{Value, json};
    let wrong =
        [json!(null), json!(-7), json!(1e308), json!("x"), json!([]), json!({}), json!(true), json!("NaN")];
    let deeper = dice.roll(5) > 0;
    let child = match value {
        Value::Object(all) if deeper && !all.is_empty() => {
            let n = dice.roll(all.len());
            all.values_mut().nth(n)
        }
        Value::Array(all) if deeper && !all.is_empty() => {
            let n = dice.roll(all.len());
            if dice.roll(6) == 0 {
                let twin = all[n].clone();
                all.push(twin);
            }
            all.get_mut(n)
        }
        _ => None,
    };
    match child {
        Some(child) => damage(child, dice),
        None => *value = dice.one(&wrong).unwrap(),
    }
}

#[test]
fn a_damaged_plan_never_stops_the_app() {
    let mut whole = office();
    let made = picture::keep("data:image/png;base64,QUFB", 900., 600.).unwrap();
    plans::set_picture(&mut whole, &"plan".into(), &made).unwrap();
    let whole: serde_json::Value = serde_json::from_str(&to_json(&whole).unwrap()).unwrap();
    let mut opened = 0;
    for seed in 0..3000 {
        let mut dice = Dice(seed);
        let mut file = whole.clone();
        for _ in 0..1 + dice.roll(5) {
            let list = ["floorPlans", "roomOutlines", "spots", "assets"][dice.roll(4)];
            damage(&mut file[list], &mut dice);
        }
        let Ok(design) = load(file.to_string().as_bytes()) else { continue };
        opened += 1;
        let mut doc = design.document;
        look(&doc, &mut dice);
        for _ in 0..4 {
            work(&mut doc, &mut dice);
        }
        // What was mended is sound from then on.
        let again = load(to_json(&doc).unwrap().as_bytes()).unwrap();
        assert_eq!(again.repairs, Vec::<String>::new(), "seed {seed}");
    }
    assert_eq!(opened, 3000, "the rest of the design is always kept");
}

#[test]
fn any_text_may_be_typed_as_a_length() {
    let parts = [
        "1",
        "2.5",
        "3,4",
        "'",
        "\"",
        "ft",
        "in",
        "m",
        "cm",
        "mm",
        " ",
        "-",
        "e9",
        "½",
        "İ",
        "999999999999",
        ".",
    ];
    let mut dice = Dice(7);
    for _ in 0..20_000 {
        let text: String = (0..dice.roll(6)).map(|_| parts[dice.roll(parts.len())]).collect();
        if let Ok(metres) = units::read(&text, LengthUnit::Metres) {
            assert!(metres.is_finite() && metres > 0., "{text}");
            units::show(metres, LengthUnit::Feet);
        }
    }
}
