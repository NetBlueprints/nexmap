//! Pictures of floors. All of them are drawn by us, with invented names.

use gpui_kit::{AnyView, App, AppContext as _, Context, Window};
use nexmap_ground::samples;
use nexmap_model::{Device, DeviceType, Document, Id, Point as Place, SpotThing};

use super::view::{Floors, Tool};
use crate::{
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

fn office() -> Document {
    samples::office()
}

/// The office before anybody drew it.
fn undrawn() -> Document {
    let mut doc = samples::office();
    doc.remove_floor_plan(&"plan".into());
    doc
}

fn unscaled() -> Document {
    let mut doc = samples::office();
    doc.floor_plans.update("plan", |p| p.metres_per_unit = None);
    doc
}

fn choose(floors: &mut Floors, thing: &str, cx: &mut Context<Floors>) {
    let spot = floors.doc.spots.iter().find(|s| s.what.id.as_str() == thing).map(|s| s.id.clone());
    floors.choose(spot.into_iter().collect(), cx);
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

type Pictured = (&'static str, fn() -> Document, (f32, f32), Then);

pub fn shots() -> Vec<Shot> {
    const WIDE: (f32, f32) = (1440., 900.);
    const SMALL: (f32, f32) = (880., 600.);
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
        ("21-measured", office, WIDE, |f, _, cx| {
            f.use_tool(Tool::Measure, cx);
            f.measured = vec![Place { x: 640., y: 1000. }, Place { x: 1420., y: 1000. }];
        }),
    ];
    all.into_iter()
        .flat_map(|(name, make, (w, h), then)| Shot::both(&format!("floors-{name}"), w, h, shown(make, then)))
        .collect()
}
