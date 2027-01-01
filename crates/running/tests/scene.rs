//! The drawing of the sample designs: everything is in it, in an order that can be painted.

use nexmap_art::{Theme, solid::project};
use nexmap_model::{
    Device, DeviceType, Document, FloorPlan, Id, Location, LocationKind, Point, Service, Spot, SpotThing,
    Target,
};
use nexmap_rack::solid::Room;
use nexmap_running::{
    batch::batches,
    examples,
    layout::{blocks, set_out},
    page::{Edge, Shape, Tone, colour},
    plan::Design,
    scene::{Plan, Scene, Setting, What},
    services::Grid,
};

/// Every look at a design, drawn.
fn drawn(document: &Document, fine: bool) -> (Design, Vec<Scene>) {
    let design = Design::new(document);
    let room = Room::new(document, None);
    let made = blocks(&design)
        .iter()
        .map(|b| Scene::new(document, &design.net, &room, set_out(&design, b, &room), fine))
        .collect();
    (design, made)
}

fn layer(document: &Document) -> Id {
    document.layers.ids().next().cloned().unwrap_or_default()
}

/// Every device of a design is drawn once, or counted.
fn is_whole(document: &Document) {
    let (design, scenes) = drawn(document, false);
    let mut seen = std::collections::HashSet::new();
    for scene in &scenes {
        let s = &scene.setting;
        for (node, at, wide) in &s.gear {
            assert!(seen.insert(*node), "{} stands twice", design.net.nodes[*node].name);
            assert!(at.iter().all(|v| v.is_finite()) && *wide > 0.);
        }
        // No room is of no use, and none runs into the next.
        for (i, a) in s.rooms.iter().enumerate() {
            let meets = |b: &Plan| (0..2).all(|k| a.lo[k] < b.hi[k] - 0.1 && b.lo[k] < a.hi[k] - 0.1);
            assert!(!s.rooms[i + 1..].iter().any(meets), "{:?}", s.rooms);
        }
        // A corridor has no name, and is as long as the house.
        let wide = |r: &Plan| r.name.is_empty() || (150. ..900.).contains(&(r.hi[0] - r.lo[0]));
        assert!(s.rooms.iter().all(wide), "{:?}", s.rooms);
        assert!(s.runs.iter().all(|r| r.points.iter().flatten().all(|v| v.is_finite())));
        assert_eq!(s.runs.len(), scene.runs.len(), "a cable has not found its port");
    }
}

#[test]
fn every_design_is_furnished() {
    let mut damaged = examples::office();
    for id in damaged.racks.ids().cloned().collect::<Vec<_>>() {
        damaged.racks.remove(id.as_str());
    }
    for document in [
        examples::home(),
        examples::office(),
        examples::bare(),
        examples::large(60, 540),
        examples::large(200, 600),
        Document::new("Nothing"),
        damaged,
    ] {
        is_whole(&document);
    }
}

#[test]
fn a_home_has_its_cat_and_an_office_its_cleaner() {
    let (_, home) = drawn(&examples::home(), false);
    let (_, office) = drawn(&examples::office(), false);
    assert_eq!((home.len(), office.len()), (1, 1));
    let (home, office) = (&home[0].setting, &office[0].setting);
    assert!(home.strip.is_some() && home.cleaner.is_none());
    assert!(office.strip.is_some() && office.cleaner.is_some());
    assert!(home.coffee.is_some() && home.line.is_some() && home.people.len() == 4);
    // Machines come after the people, and what is under the sky has no room.
    let names = |s: &Setting| s.rooms.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(home), ["Living room", "Study", "Cupboard"]);
    assert_eq!(names(office), ["Reception", "Open office", "Server room"]);
}

#[test]
fn what_nobody_gave_a_place_gets_sensible_rooms() {
    let mut document = Document::new("New");
    let layer = layer(&document);
    for (kind, name) in [(DeviceType::Server, "Box"), (DeviceType::EndUser, "Desk"), (DeviceType::Tv, "TV")] {
        document.devices.insert(Device { name: name.into(), ..Device::new(kind, 0., 0., layer.clone()) });
    }
    let (_, scenes) = drawn(&document, false);
    let rooms: Vec<&str> = scenes[0].setting.rooms.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(rooms, ["Living room", "Cupboard"]);
    assert_eq!(scenes[0].setting.gear.len(), 3);
    assert!(scenes[0].setting.line.is_none(), "there is no line in it");
}

#[test]
fn too_much_of_anything_is_put_together_or_counted() {
    let mut document = Document::new("Many");
    let layer = layer(&document);
    let hall = Location::new("Server room", LocationKind::Room);
    let place = hall.id.clone();
    document.locations.insert(hall);
    for n in 0..60 {
        let device = Device {
            name: format!("host-{n}"),
            location_id: Some(place.clone()),
            ..Device::new(DeviceType::Server, 0., 0., layer.clone())
        };
        let id = device.id.clone();
        document.devices.insert(device);
        if n == 0 {
            for i in 0..90 {
                document.services.insert(Service {
                    kind: Some(["postgresql", "nginx", "grafana"][i % 3].into()),
                    runs_on: vec![Target::device(id.clone())],
                    ..Service::new(format!("s{i}"))
                });
            }
        }
    }
    let (_, scenes) = drawn(&document, false);
    let setting = &scenes[0].setting;
    assert_eq!(setting.gear.len() + setting.rooms[0].more, 60);
    assert!(setting.gear.len() >= 8);
    let stacks = &setting.shelves[0].2;
    assert_eq!(stacks.len(), 3, "one for each kind");
    assert!(stacks.iter().all(|s| s.nodes.len() == 30 && s.name.ends_with("(30)")));
}

#[test]
fn rooms_of_many_places_come_a_few_at_a_time() {
    let mut document = Document::new("Campus");
    let layer = layer(&document);
    for house in 0..3 {
        let building = Location::new(format!("House {house}"), LocationKind::Building);
        let above = building.id.clone();
        document.locations.insert(building);
        for n in 0..6 {
            let room = Location {
                parent_id: Some(above.clone()),
                ..Location::new(format!("Office {house}{n}"), LocationKind::Room)
            };
            let place = room.id.clone();
            document.locations.insert(room);
            document.devices.insert(Device {
                name: format!("pc-{house}{n}"),
                location_id: Some(place),
                ..Device::new(DeviceType::EndUser, 0., 0., layer.clone())
            });
        }
    }
    let design = Design::new(&document);
    let made = blocks(&design);
    assert_eq!(made.len(), 6);
    assert_eq!(made[0].name, "House 0");
    is_whole(&document);
}

/// Set for a room in one house and put on a floor of the other, it is drawn in that other house.
#[test]
fn a_room_is_in_the_house_where_its_gear_stands() {
    let mut document = Document::new("Campus");
    let layer = layer(&document);
    let mut rooms = Vec::new();
    for house in ["North", "South"] {
        let building = Location::new(house, LocationKind::Building);
        let room = Location {
            parent_id: Some(building.id.clone()),
            ..Location::new(format!("Hall {house}"), LocationKind::Floor)
        };
        rooms.push(room.id.clone());
        document.locations.insert(building);
        document.locations.insert(room);
    }
    let own =
        Device { location_id: Some(rooms[0].clone()), ..Device::new(DeviceType::EndUser, 0., 0., layer) };
    let plan = FloorPlan::new(Some(rooms[1].clone()), 90., 50.);
    let at = Point { x: 9., y: 9. };
    let names = |document: &Document| -> Vec<String> {
        blocks(&Design::new(document)).iter().map(|b| b.name.clone()).collect()
    };
    document.devices.insert(own.clone());
    assert_eq!(names(&document), ["North"]);
    document.spots.insert(Spot::new(plan.id.clone(), SpotThing::device(own.id), at));
    document.floor_plans.insert(plan);
    assert_eq!(names(&document), ["South"]);
}

#[test]
fn a_cable_that_is_pulled_hangs_from_the_end_that_is_still_in() {
    let (design, scenes) = drawn(&examples::home(), false);
    let scene = &scenes[0];
    let router = design.net.named("Switch").unwrap();
    let run = scene.runs.iter().position(|r| r.from == router).unwrap();
    let port = project(scene.runs[run].points[0]);
    let hang = scene.hanging(run, 1., 0.);
    assert!(!hang.shapes.is_empty());
    let near = hang.shapes[0].points.iter().any(|p| (p[0] - port[0]).hypot(p[1] - port[1]) < 4.);
    assert!(near, "it has left its port");
}

#[test]
fn whoever_sits_is_drawn_over_the_seat() {
    let (_, scenes) = drawn(&examples::home(), false);
    let scene = &scenes[0];
    for (n, (_, at, _)) in scene.setting.people.iter().enumerate() {
        let who = scene.items.iter().position(|i| matches!(i.what, What::Person(p) if p == n)).unwrap();
        let under = |i: &nexmap_running::scene::Item| {
            matches!(i.what, What::Still(_)) && (0..2).all(|k| i.lo[k] < at[k] && at[k] < i.hi[k])
        };
        let seat = scene.items.iter().position(under).unwrap();
        assert!(seat < who);
    }
}

#[test]
fn shapes_are_finite_and_grouping_keeps_them_all() {
    for document in [examples::home(), examples::office()] {
        let (_, scenes) = drawn(&document, true);
        let scene = &scenes[0];
        let stills = scene.items.iter().filter_map(|i| match &i.what {
            What::Still(solid) => Some(&solid.shapes),
            _ => None,
        });
        for shapes in stills.chain([&scene.back]) {
            assert!(shapes.iter().flat_map(|s| &s.points).all(|p| p[0].is_finite() && p[1].is_finite()));
            let due: usize =
                shapes.iter().map(|s| usize::from(s.fill) + usize::from(s.edge != Edge::None)).sum();
            assert_eq!(batches(shapes).iter().map(|b| b.shapes.len()).sum::<usize>(), due);
        }
    }
}

#[test]
fn a_shelf_grows_slowly() {
    for count in [1, 2, 5, 6, 7, 24, 60, 200] {
        let grid = Grid::of(count);
        assert!(grid.across * grid.deep >= count);
        let (w, d) = grid.size();
        assert!(w <= 320. && d <= 260., "{count}: {w} by {d}");
    }
    assert!(Grid::of(60).size().0 < Grid::of(5).size().0 * 2.);
}

#[test]
fn light_and_dark_are_told_apart() {
    for tone in [Tone::Floor, Tone::Wall, Tone::Fur, Tone::Page] {
        let bright = |theme| colour(tone, 0.5, theme).map(u32::from).iter().sum::<u32>();
        assert!(bright(Theme::Light) > bright(Theme::Dark), "{tone:?}");
    }
    let bounds = Shape::new(vec![[0., 0.], [2., 0.], [2., 3.]], Tone::Ink).bounds();
    assert_eq!(bounds, [0., 0., 2., 3.]);
}

#[test]
fn the_examples_can_be_read_on_the_diagram_too() {
    for document in [examples::home(), examples::office()] {
        let drawn: Vec<_> = document.devices.iter().filter(|d| !d.is_parked()).map(|d| d.bounds()).collect();
        assert!(drawn.len() > 10);
        for (i, a) in drawn.iter().enumerate() {
            for b in &drawn[i + 1..] {
                assert!((a.x - b.x).abs() + (a.y - b.y).abs() > 60., "two stand on each other");
            }
        }
    }
}

#[test]
fn many_rooms_stand_in_two_rows() {
    let (_, scenes) = drawn(&examples::large(60, 540), false);
    let s = &scenes[0].setting;
    let named = || s.rooms.iter().filter(|r| !r.name.is_empty());
    assert_eq!(named().count(), 4);
    assert_eq!(named().filter(|r| r.lo[1] > 0.).count(), 2);
    let (long, deep) = (s.house[0], s.house[1]);
    assert!(long < deep * 1.6, "{long} by {deep}");
    // Everything stands in the house or in front of it.
    assert!(s.gear.iter().all(|g| g.1[0] >= 0. && g.1[0] + g.2 < long && g.1[1] > 0.));
}
