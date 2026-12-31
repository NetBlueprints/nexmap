//! Where a thing stands is told by the plan of a floor, by its rack and by what is written down. None
//! of these names may be in a safe copy, nor in a drawing or a page without names.

#![allow(clippy::unwrap_used)]

use nexmap_app::transfer::{Choices, Kind, Picture, RackPicture, make_as};
use nexmap_model::*;
use nexmap_plan::{colour::ColourBy, places::Located};

struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % n
    }
}

/// Rooms on floors, some of them drawn, with gear on the floors and in racks there. Every name of a
/// place or a rack begins with "Quokka", and nothing else does.
fn drawn(dice: &mut Dice) -> Document {
    let mut doc = Document::new("Plan");
    let layer = doc.layers.at(0).unwrap().id.clone();
    let name = |what: &str, n: usize| format!("Quokka{what}{n}");
    let mut places: Vec<Id> = Vec::new();
    let mut plans: Vec<(Id, Vec<Id>)> = Vec::new();
    for f in 0..1 + dice.roll(2) {
        let site = Location::new(name("site", f), LocationKind::Site);
        let floor = Location {
            parent_id: Some(site.id.clone()),
            ..Location::new(name("floor", f), LocationKind::Floor)
        };
        let plan = FloorPlan::new((dice.roll(5) > 0).then(|| floor.id.clone()), 90., 50.);
        for r in 0..3 {
            let room = Location {
                parent_id: Some(floor.id.clone()),
                code: Some(name("code", r)),
                notes: Some(name("note", r)),
                ..Location::new(name("room", 10 * f + r), LocationKind::Room)
            };
            if dice.roll(4) > 0 {
                let x = 30. * r as f64;
                let corners = [(x, 0.), (x + 30., 0.), (x + 30., 50.), (x, 50.)].map(|(x, y)| Point { x, y });
                let of = (dice.roll(6) > 0).then(|| room.id.clone());
                doc.room_outlines.insert(RoomOutline::new(plan.id.clone(), of, corners.into()));
            }
            places.push(room.id.clone());
            doc.locations.insert(room);
        }
        places.extend([site.id.clone(), floor.id.clone()]);
        doc.locations.extend([site, floor]);
        plans.push((plan.id.clone(), Vec::new()));
        doc.floor_plans.insert(plan);
    }
    let any = |dice: &mut Dice| places.get(dice.roll(places.len() + 3)).cloned();
    let mut racks = Vec::new();
    for r in 0..1 + dice.roll(3) {
        let mut rack = Rack::new(name("rack", r), 42);
        rack.location_id = any(dice);
        rack.site = (dice.roll(3) == 0).then(|| name("words", r));
        racks.push(rack.id.clone());
        doc.racks.insert(rack);
    }
    let put = |doc: &mut Document, dice: &mut Dice, what: SpotThing| {
        if dice.roll(4) > 0 {
            let plan = plans[dice.roll(plans.len())].0.clone();
            let at = Point { x: dice.roll(90) as f64, y: dice.roll(50) as f64 };
            doc.spots.insert(Spot::new(plan, what, at));
        }
    };
    racks.iter().for_each(|r| put(&mut doc, dice, SpotThing::rack(r.clone())));
    let mut before: Option<Id> = None;
    for d in 0..6 {
        let kind = [DeviceType::Switch, DeviceType::Server, DeviceType::Printer][d % 3].clone();
        let mut own = Device::new(kind, 150. * d as f64, 0., layer.clone());
        own.name = format!("gear {d}");
        own.location_id = any(dice);
        own.location = match dice.roll(4) {
            0 => Some(name("typed", d)),
            1 => Some(name("room", dice.roll(3))),
            _ => None,
        };
        if dice.roll(2) == 0 {
            (own.rack_id, own.ru) = (Some(racks[dice.roll(racks.len())].clone()), Some(1 + 4 * d as i32));
        }
        let id = own.id.clone();
        doc.devices.insert(own);
        put(&mut doc, dice, SpotThing::device(id.clone()));
        if let Some(before) = before.replace(id.clone()) {
            doc.links.insert(Link::new(before, id, layer.clone()));
        }
    }
    doc
}

fn text(design: &Document, choices: &Choices) -> String {
    let made = make_as(design, choices).unwrap();
    let notes = made.notes.join("\n");
    format!("{}\n{notes}\n{}", made.file_name, String::from_utf8_lossy(&made.bytes)).to_lowercase()
}

fn near(text: &str) -> Option<String> {
    let at = text.find("quokka")?;
    Some(
        text[..at]
            .chars()
            .rev()
            .take(80)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .chain(text[at..].chars().take(60))
            .collect(),
    )
}

#[test]
fn no_place_or_rack_is_named_in_a_copy_or_without_names() {
    let seed = std::env::var("SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(301);
    let rounds = std::env::var("ROUNDS").ok().and_then(|s| s.parse().ok()).unwrap_or(40);
    let mut dice = Dice(seed);
    let (mut noted, mut by_rack, mut by_spot) = (0, 0, 0);
    let base = || Choices { picture: Picture::Svg, rack_picture: RackPicture::Svg, ..Default::default() };
    for n in 0..rounds {
        let design = drawn(&mut dice);
        let located = Located::of(&design);
        for d in design.devices.iter() {
            let said = located.say(d);
            noted += usize::from(said.contains(", written down for "));
            let is_set = d.location_id.is_some() || d.location.is_some();
            by_rack += usize::from(!said.is_empty() && !is_set && d.rack_id.is_some());
            by_spot += usize::from(!said.is_empty() && !is_set && d.rack_id.is_none());
        }
        for bits in 0..16 {
            let on = |bit: u32| bits >> bit & 1 == 1;
            let choices = Choices {
                kind: Kind::SafeCopy,
                keep_hardware: on(0),
                keep_floors: on(1),
                keep_floor_pictures: on(2),
                keep_secrets: on(3),
                ..base()
            };
            let made = make_as(&design, &choices).unwrap();
            assert_eq!(near(&text(&design, &choices)), None, "round {n}, {bits}");
            // And what is made from the copy, with its names on.
            let copy = load(&made.bytes).unwrap().document;
            for (kind, markdown) in [
                (Kind::Inventory, false),
                (Kind::Documentation, false),
                (Kind::Documentation, true),
                (Kind::Viewer, false),
            ] {
                let all = text(&copy, &Choices { kind, markdown, ..base() });
                assert_eq!(near(&all), None, "round {n}, {bits}, {kind:?} of a copy");
            }
        }
        let colours = [None].into_iter().chain(ColourBy::ALL.map(Some));
        for colour_by in colours {
            for kind in [Kind::Diagram, Kind::Viewer, Kind::Plan, Kind::Floor, Kind::RackDrawing] {
                let off = Choices { kind, colour_by, labels: false, names: false, ..base() };
                assert_eq!(near(&text(&design, &off)), None, "round {n}, {kind:?} {colour_by:?}");
            }
        }
        // With names they are there, or this would prove nothing.
        for (kind, markdown) in [
            (Kind::Inventory, false),
            (Kind::Documentation, false),
            (Kind::Documentation, true),
            (Kind::Viewer, false),
        ] {
            let on = text(&design, &Choices { kind, markdown, ..base() });
            for d in design.devices.iter() {
                let said = if kind == Kind::Inventory {
                    located.put(&d.id).unwrap_or_default()
                } else {
                    located.say(d)
                };
                assert!(on.contains(&said.to_lowercase()), "round {n}, {kind:?}: {said}");
            }
        }
    }
    assert!(
        noted > rounds / 4 && by_rack > rounds / 4 && by_spot > rounds / 8,
        "{noted} {by_rack} {by_spot}"
    );
}

/// What is left with the names off in the files that are lists as well.
#[test]
#[ignore = "prints"]
fn print_lists_without_names() {
    let design = drawn(&mut Dice(5));
    for (kind, markdown) in [(Kind::Documentation, false), (Kind::Documentation, true)] {
        let all = text(&design, &Choices { kind, markdown, labels: false, ..base_svg() });
        println!("{kind:?} {markdown}: {} times", all.matches("quokka").count());
        all.lines()
            .filter(|l| l.contains("quokka"))
            .take(12)
            .for_each(|l| println!("  {}", &l[..l.len().min(200)]));
    }
}

fn base_svg() -> Choices {
    Choices { picture: Picture::Svg, ..Default::default() }
}
