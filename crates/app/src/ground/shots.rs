//! Pictures of floors. All of them are drawn by us, with invented names.

use gpui_kit::{AnyView, App, AppContext as _, Context, Window};
use nexmap_ground::samples;
use nexmap_model::{Device, DeviceType, Document, Id, Point as Place, SpotThing};

use super::{
    adding::Goal,
    view::{Floors, Tool},
};
use crate::{
    editor::Kind,
    frames::Shot,
    shell::{Shell, Side},
};

type Then = fn(&mut Floors, &mut Window, &mut Context<Floors>);

fn shown(make: fn() -> Document, then: Then) -> impl Fn(&mut Window, &mut App) -> AnyView + Clone {
    move |window, cx| {
        let shell = cx.new(|cx| Shell::over(make(), window, cx));
        shell.update(cx, |shell, cx| shell.turn_to(Side::Floors, window, cx));
        if let Some(view) = shell.read(cx).floors() {
            // The size of the drawing is known after the first frame only.
            let width = f32::from(window.viewport_size().width);
            view.update(cx, |floors, cx| {
                let (list, panel) = floors.sides(width);
                let beside =
                    if list { super::shelf::WIDE } else { 0. } + if panel { super::panel::WIDE } else { 0. };
                floors.size = (width - beside, f32::from(window.viewport_size().height) - 108.);
                floors.eye = floors.fitted();
                then(floors, window, cx);
            });
        }
        shell.into()
    }
}

fn several(f: &mut Floors, things: &[&str], cx: &mut Context<Floors>) {
    f.choose(things.iter().map(|id| format!("spot-{id}").into()).collect(), cx);
}

/// Two thousand things on one floor.
fn crowded() -> Document {
    let mut doc = samples::large();
    let first: Id = "plan-0".into();
    let spots: Vec<Id> = doc.spots.iter().map(|s| s.id.clone()).collect();
    for (i, id) in spots.iter().enumerate() {
        doc.spots.update(id.as_str(), |s| {
            s.floor_plan_id = first.clone();
            s.x += (i / 400) as f64 * 24.;
            s.y += (i / 400) as f64 * 24.;
        });
    }
    doc
}

/// A camera and a screen for each of the eight ways that a front can look.
fn all_ways() -> Document {
    let mut doc = Document::new("Ways");
    doc.floor_plans.insert(nexmap_model::FloorPlan {
        id: "plan".into(),
        metres_per_unit: Some(0.01),
        ..nexmap_model::FloorPlan::new(None, 1700., 900.)
    });
    let rows = [(DeviceType::Camera, None), (DeviceType::Camera, Some("turret")), (DeviceType::Tv, None)];
    for (row, (kind, look)) in rows.into_iter().enumerate() {
        for way in 0..8 {
            let device = Device::new(kind.clone(), 0., 0., "l".into());
            let id: Id = format!("{row}-{way}").into();
            let (name, look) = (format!("{} degrees", way * 45), look.map(str::to_owned));
            doc.devices.insert(Device { id: id.clone(), name, look, ..device });
            let at = Place { x: 150. + 200. * way as f64, y: 160. + 280. * row as f64 };
            let spot = nexmap_model::Spot::new("plan".into(), SpotThing::device(id), at);
            doc.spots.insert(nexmap_model::Spot { turn: Some(45. * way as f64), ..spot });
        }
    }
    doc
}

/// The office with its plan, its cables and every room, for the guide.
fn whole() -> Document {
    let mut doc = samples::to_try();
    doc.project.name = "Harbour office".into();
    let corners = [(1470., 810.), (1990., 810.), (1990., 1290.), (1470., 1290.)].map(|(x, y)| Place { x, y });
    let _ = nexmap_ground::outlines::draw(&mut doc, &"plan".into(), &corners, Some(&"kitchen".into()));
    doc
}

fn office() -> Document {
    samples::office()
}

/// The office before anybody drew it.
fn undrawn() -> Document {
    let mut doc = samples::office();
    doc.remove_floor_plan(&"plan".into());
    doc
}

/// An empty floor and devices of a list, with the rooms that it names.
fn listed() -> Document {
    let mut doc = undrawn();
    let _ = nexmap_ground::plans::begin(&mut doc, (20., 12.));
    doc.locations.retain(|l| l.kind != nexmap_model::LocationKind::Room);
    let names = ["Open office", "Copy room", "Meeting", "Open office", "Reception"];
    let all: Vec<_> = doc.devices.ids().cloned().collect();
    for (i, id) in all.into_iter().enumerate() {
        doc.devices.update(id.as_str(), |d| {
            (d.location_id, d.location) = (None, Some(names[i % names.len()].into()));
        });
    }
    doc
}

/// The ground floor with the page of the architect under it.
fn drawn() -> Document {
    samples::drawn()
}

/// The same before anybody drew a room or placed anything.
fn traced() -> Document {
    let mut doc = samples::drawn();
    let page = doc.floor_plans.get("plan").cloned();
    doc.remove_floor_plan(&"plan".into());
    doc.floor_plans.extend(page.map(|p| nexmap_model::FloorPlan { metres_per_unit: None, north: None, ..p }));
    doc
}

/// A picture that is not in the file any more.
fn without_picture() -> Document {
    let mut doc = samples::drawn();
    doc.assets = Default::default();
    doc
}

fn strong(floors: &mut Floors, strength: f64, cx: &mut Context<Floors>) {
    floors.set_strength(strength, cx);
}

/// Three pages: two floors, and both on one page.
const PAGES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/plans/office.pdf");
/// One page, which names its scale.
const PAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../images/tests/plans/cairo-a3.pdf");

fn unscaled() -> Document {
    let mut doc = samples::office();
    doc.floor_plans.update("plan", |p| p.metres_per_unit = None);
    doc
}

/// A room of which nothing is placed yet.
fn waiting() -> Document {
    let mut doc = samples::office();
    let here: Vec<Id> = doc
        .devices
        .iter()
        .filter(|d| d.location_id == Some("reception".into()))
        .map(|d| d.id.clone())
        .collect();
    doc.spots.retain(|s| !here.contains(&s.what.id));
    let layer = doc.layers.at(0).unwrap().id.clone();
    for (n, kind) in [DeviceType::Camera, DeviceType::Printer].into_iter().enumerate() {
        let name = ["Entrance", "Welcome printer"][n].to_owned();
        let place = Some("reception".into());
        doc.devices.insert(Device { name, location_id: place, ..Device::new(kind, 0., 0., layer.clone()) });
    }
    doc
}

fn choose(floors: &mut Floors, thing: &str, cx: &mut Context<Floors>) {
    let spot = floors.doc.spots.iter().find(|s| s.what.id.as_str() == thing).map(|s| s.id.clone());
    floors.choose(spot.into_iter().collect(), cx);
}

fn put_reception(floors: &mut Floors, _: &mut Window, cx: &mut Context<Floors>) {
    floors.choose_room(Some("outline-reception".into()), cx);
    floors.put_all(cx);
}

fn draw(floors: &mut Floors, corners: &[(f64, f64)], to: Option<(f64, f64)>, cx: &mut Context<Floors>) {
    floors.use_tool(Tool::Room, cx);
    for (x, y) in corners {
        let _ = floors.draft.go(Place { x: *x, y: *y }, 1.);
    }
    if let Some((x, y)) = to {
        let from = corners.last().map(|(x, y)| Place { x: *x, y: *y });
        floors.snapped = Some(nexmap_ground::sheet::Snapped {
            at: Place { x, y },
            to: from.into_iter().map(nexmap_ground::sheet::To::Square).collect(),
        });
    }
}

/// With somebody at a desk, and one more desk that nobody has placed.
fn people() -> Document {
    use nexmap_model::{Person, PersonKind};
    let mut doc = samples::cabled();
    let robin = Person::new("Robin Deskmoor", PersonKind::Person);
    doc.people.insert(Person { devices: vec!["desk-3".into()], ..robin });
    doc.devices.update("spare", |d| d.name = "Desk 4".into());
    doc
}

fn search(floors: &mut Floors, typed: &str, window: &mut Window, cx: &mut Context<Floors>) {
    floors.begin_finding(window, cx);
    floors.find.update(cx, |input, cx| input.set_value(typed, window, cx));
    floors.sift(cx);
}

/// Led here from the room in the racks, or about to be from a device on the diagram.
fn led(side: Side) -> impl Fn(&mut Window, &mut App) -> AnyView + Clone {
    move |window, cx| {
        let shell = cx.new(|cx| Shell::over(samples::cabled(), window, cx));
        shell.update(cx, |shell, cx| {
            shell.turn_to(side, window, cx);
            if side == Side::Racks {
                let room = nexmap_ground::find::Target::Room("server".into());
                // The window's root is there from the next turn on.
                let later = cx.entity();
                window.defer(cx, move |window, cx| {
                    later.update(cx, |shell, cx| shell.show_on_floor(Some(room), window, cx));
                });
            } else if let Some(design) = shell.design() {
                design.session.clone().update(cx, |s, cx| s.reveal(vec!["camera".into()], cx));
            }
        });
        shell.into()
    }
}

type Pictured = (&'static str, fn() -> Document, (f32, f32), Then);

pub fn shots() -> Vec<Shot> {
    const WIDE: (f32, f32) = (1440., 900.);
    const SMALL: (f32, f32) = (880., 600.);
    const GUIDE: (f32, f32) = (1280., 800.);
    const HUGE: (f32, f32) = (2560., 1440.);
    let large = samples::large as fn() -> Document;
    let all: Vec<Pictured> = vec![
        ("01-first", undrawn, WIDE, |_, _, _| {}),
        ("01-first-small", undrawn, SMALL, |_, _, _| {}),
        ("02-empty", undrawn, WIDE, |f, _, cx| f.begin_floor(cx)),
        ("03-drawing", undrawn, WIDE, |f, _, cx| {
            f.begin_floor(cx);
            draw(f, &[(100., 100.), (900., 100.), (900., 620.), (520., 620.)], Some((520., 900.)), cx);
        }),
        ("04-naming", undrawn, WIDE, |f, w, cx| {
            f.begin_floor(cx);
            f.use_tool(Tool::Room, cx);
            let corners = [(100., 100.), (900., 100.), (900., 620.), (100., 620.)];
            f.ask_name(corners.map(|(x, y)| Place { x, y }).to_vec(), w, cx);
        }),
        ("05-office", office, WIDE, |_, _, _| {}),
        ("06-camera", office, WIDE, |f, _, cx| choose(f, "camera", cx)),
        ("07-rack", office, WIDE, |f, _, cx| choose(f, "rack-1", cx)),
        ("08-room", office, WIDE, |f, _, cx| f.choose_room(Some("outline-meeting".into()), cx)),
        ("09-put-all", office, WIDE, |f, _, cx| {
            f.choose_room(Some("outline-meeting".into()), cx);
            f.put_all(cx);
        }),
        ("09-put-all-small", waiting, SMALL, put_reception),
        ("09-put-all-page", waiting, GUIDE, put_reception),
        ("10-offer", office, WIDE, |f, _, cx| {
            f.put(&SpotThing::device("spare".into()), Place { x: 1680., y: 900. }, cx);
        }),
        ("11-placing", office, WIDE, |f, w, cx| f.take_up(SpotThing::device("spare".into()), w, cx)),
        ("12-close", office, WIDE, |f, _, cx| {
            f.go_to(nexmap_model::Rect { x: 1400., y: 40., width: 560., height: 540. }, cx);
        }),
        ("13-unscaled", unscaled, WIDE, |_, _, _| {}),
        ("14-full", large, WIDE, |_, _, _| {}),
        ("15-full-nearer", large, WIDE, |f, _, cx| {
            f.go_to(nexmap_model::Rect { x: 560., y: 560., width: 1850., height: 1200. }, cx);
        }),
        ("16-full-near", large, WIDE, |f, _, cx| {
            f.go_to(nexmap_model::Rect { x: 560., y: 560., width: 1100., height: 560. }, cx);
        }),
        ("17-full-huge", large, HUGE, |_, _, _| {}),
        ("18-small", office, SMALL, |_, _, _| {}),
        ("19-small-camera", office, SMALL, |f, _, cx| {
            choose(f, "camera", cx);
            f.panel_open = Some(true);
        }),
        ("20-small-full", large, SMALL, |_, _, _| {}),
        ("23-ways", all_ways, WIDE, |_, _, _| {}),
        ("22-crowded", crowded, WIDE, |_, _, _| {}),
        ("24-plan", drawn, WIDE, |_, _, _| {}),
        ("25-plan-strong", drawn, WIDE, |f, _, cx| strong(f, 1., cx)),
        ("26-plan-faint", drawn, WIDE, |f, _, cx| strong(f, 0.25, cx)),
        ("27-plan-near", drawn, WIDE, |f, _, cx| {
            f.go_to(nexmap_model::Rect { x: 60., y: 440., width: 700., height: 500. }, cx);
        }),
        ("28-plan-small", drawn, SMALL, |_, _, _| {}),
        ("29-plan-4k", drawn, (3840., 2160.), |_, _, _| {}),
        ("30-pages", undrawn, WIDE, |f, w, cx| f.read_plan(PAGES.as_ref(), Goal::New, w, cx)),
        ("30-pages-small", undrawn, SMALL, |f, w, cx| f.read_plan(PAGES.as_ref(), Goal::New, w, cx)),
        ("31-scale", undrawn, WIDE, |f, w, cx| f.read_plan(PAGE.as_ref(), Goal::New, w, cx)),
        ("31-scale-small", undrawn, SMALL, |f, w, cx| f.read_plan(PAGE.as_ref(), Goal::New, w, cx)),
        ("32-length", traced, WIDE, |f, w, cx| {
            f.use_tool(Tool::Scale, cx);
            f.measured = vec![Place { x: 110., y: 110. }, Place { x: 1470., y: 110. }];
            f.long.update(cx, |input, cx| input.set_value("13.6 m", w, cx));
        }),
        ("33-crop", traced, WIDE, |f, _, cx| {
            f.use_tool(Tool::Crop, cx);
            f.drag = Some(super::stage::Drag::Box {
                from: Place { x: 60., y: 70. },
                to: Place { x: 2040., y: 1330. },
            });
        }),
        ("39-cropped", drawn, WIDE, |f, _, cx| {
            f.use_tool(Tool::Crop, cx);
            f.crop(nexmap_model::Rect { x: 60., y: 60., width: 1200., height: 1000. }, cx);
        }),
        ("40-by-keys", traced, SMALL, |f, _, cx| {
            f.use_tool(Tool::Room, cx);
            let _ = f.draft.go(Place { x: 110., y: 110. }, 1.);
            let _ = f.draft.go(Place { x: 700., y: 110. }, 1.);
            f.cross = Some(Place { x: 700., y: 610. });
        }),
        ("41-scale-small", traced, SMALL, |f, _, cx| {
            f.use_tool(Tool::Scale, cx);
            f.cross = Some(Place { x: 700., y: 610. });
        }),
        ("34-line-up", drawn, WIDE, |f, _, cx| {
            f.use_tool(Tool::LineUp, cx);
            f.measured = vec![Place { x: 700., y: 1290. }, Place { x: 690., y: 1290. }];
        }),
        ("35-missing", without_picture, WIDE, |_, _, _| {}),
        ("36-dropped", drawn, WIDE, |f, w, cx| f.take_plan("Upper floor.pdf".as_ref(), w, cx)),
        ("37-refused", undrawn, WIDE, |f, w, cx| {
            f.read_plan("Harbour.dwg".as_ref(), Goal::New, w, cx);
        }),
        ("38-traced", traced, WIDE, |_, _, _| {}),
        ("42-joined", samples::cabled, WIDE, |f, _, cx| choose(f, "ap", cx)),
        ("43-search", people, WIDE, |f, w, cx| search(f, "desk", w, cx)),
        ("43-search-small", people, SMALL, |f, w, cx| search(f, "desk", w, cx)),
        ("44-search-none", office, WIDE, |f, w, cx| search(f, "gate", w, cx)),
        ("47-several", office, WIDE, |f, _, cx| several(f, &["desk-1", "desk-2", "ap"], cx)),
        ("47-several-small", office, SMALL, |f, _, cx| {
            several(f, &["desk-1", "desk-2", "ap"], cx);
            f.panel_open = Some(true);
        }),
        ("48-several-racks", office, WIDE, |f, _, cx| several(f, &["rack-1", "rack-2", "printer"], cx)),
        ("49-names", drawn, WIDE, |f, _, cx| several(f, &["ap"], cx)),
        ("50-kinds", office, WIDE, |f, w, cx| f.begin_device(Some(Place { x: 1000., y: 700. }), w, cx)),
        ("50-kinds-small", office, SMALL, |f, w, cx| f.begin_device(None, w, cx)),
        ("51-new", office, WIDE, |f, w, cx| {
            f.begin_kind(Kind::from_key("camera"), Some(Place { x: 1000., y: 700. }), w, cx);
        }),
        ("52-new-in-hand", office, WIDE, |f, w, cx| f.begin_kind(Kind::from_key("printer"), None, w, cx)),
        ("56-racks", office, WIDE, |f, w, cx| {
            f.begin_kind(Kind::from_key("rack"), Some(Place { x: 1000., y: 700. }), w, cx);
        }),
        ("57-filling", office, WIDE, |f, w, cx| {
            choose(f, "rack-1", cx);
            f.begin_gear("rack-1".into(), w, cx);
        }),
        ("58-filled", office, SMALL, |f, _, cx| {
            choose(f, "rack-1", cx);
            f.mount(&"rack-1".into(), nexmap_rack::catalogue::gear("sw-24").unwrap(), cx);
        }),
        ("53-listed", listed, WIDE, |f, w, cx| {
            f.use_tool(Tool::Room, cx);
            let corners = [(100., 100.), (900., 100.), (900., 620.), (100., 620.)];
            f.ask_name(corners.map(|(x, y)| Place { x, y }).to_vec(), w, cx);
        }),
        ("54-rename", drawn, WIDE, |f, w, cx| f.rename_floor(None, w, cx)),
        ("55-straighten-small", drawn, SMALL, |f, _, cx| {
            f.use_tool(Tool::Straighten, cx);
            f.measured = vec![Place { x: 110., y: 110. }];
            f.pointer = Some(f.window_at(Place { x: 1470., y: 130. }));
        }),
        ("guide-whole", whole, GUIDE, |f, _, cx| choose(f, "camera", cx)),
        ("guide-scale", traced, GUIDE, |f, w, cx| {
            f.use_tool(Tool::Scale, cx);
            f.measured = vec![Place { x: 110., y: 110. }, Place { x: 1470., y: 110. }];
            f.long.update(cx, |input, cx| input.set_value("13.6 m", w, cx));
        }),
        ("guide-room", samples::to_try, GUIDE, |f, _, cx| {
            draw(f, &[(1470., 810.), (1990., 810.), (1990., 1290.)], Some((1470., 1290.)), cx);
        }),
        ("guide-search", whole, GUIDE, |f, w, cx| search(f, "desk", w, cx)),
        ("guide-several", whole, GUIDE, |f, _, cx| several(f, &["desk-1", "desk-2", "ap"], cx)),
        ("readme", whole, WIDE, |f, _, cx| choose(f, "desk-1", cx)),
        ("21-measured", office, WIDE, |f, _, cx| {
            f.use_tool(Tool::Measure, cx);
            f.measured = vec![Place { x: 640., y: 1000. }, Place { x: 1420., y: 1000. }];
        }),
    ];
    let mut all: Vec<Shot> = all
        .into_iter()
        .flat_map(|(name, make, (w, h), then)| Shot::both(&format!("floors-{name}"), w, h, shown(make, then)))
        .collect();
    for (name, (w, h), side) in [
        ("45-back", WIDE, Side::Racks),
        ("45-back-small", SMALL, Side::Racks),
        ("46-link", WIDE, Side::Diagram),
    ] {
        all.extend(Shot::both(&format!("floors-{name}"), w, h, led(side)));
    }
    all
}
