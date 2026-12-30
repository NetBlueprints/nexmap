use gpui_kit::{AnyView, App, AppContext as _, Window};
use nexmap_model::{Camera, Document, Projection, View};
use nexmap_plan::templates;

use super::{Begin, Presentation};
use crate::{frames::Shot, rack::hall};

fn talk() -> Document {
    let mut document = hall();
    let office = templates::build("redundant-office").unwrap_or_else(|| Document::new(""));
    let layer = document.layers.at(0).map(|l| l.id.clone()).unwrap_or_default();
    let devices: Vec<_> = document.devices.ids().cloned().collect();
    // The racks stay, and the diagram is the office's.
    for id in devices {
        document.devices.update(id.as_str(), |d| (d.x, d.y) = (-9999., -9999.));
    }
    document.links.retain(|_| false);
    for device in office.devices.iter() {
        let device = device.clone();
        document.devices.insert(nexmap_model::Device { layer_id: layer.clone(), ..device });
    }
    for link in office.links.iter() {
        document.links.insert(nexmap_model::Link { layer_id: layer.clone(), ..link.clone() });
    }
    document.project.name = "Harbour office".into();
    let mut view = View::new("Core and edge");
    view.camera = Some(Camera { tx: -120., ty: -60., scale: 1.3 });
    document.views.insert(view);
    let mut plan = View::new("As a blueprint");
    plan.projection = Some(Projection::Blueprint);
    document.views.insert(plan);
    document
}

pub fn shots() -> Vec<Shot> {
    let at = |step: usize| {
        move |window: &mut Window, cx: &mut App| -> AnyView {
            cx.set_reduce_motion(true);
            let document = talk();
            cx.new(|cx| {
                let seen = Some((1000., 700.));
                let mut show =
                    Presentation::new(&document, Projection::Flat, seen, &Begin::Diagram, window, cx);
                show.go_to(step, cx);
                show
            })
            .into()
        }
    };
    let mut shots = Vec::new();
    for (name, step) in [("diagram", 0), ("view", 1), ("blueprint", 2), ("rack", 3)] {
        shots.extend(Shot::both(&format!("present-{name}"), 1600., 900., at(step)));
    }
    shots.extend(Shot::both("present-small", 880., 600., at(0)));
    shots.extend(Shot::both("present-small-rack", 880., 600., at(3)));
    let runs = |begin: Begin| {
        move |window: &mut Window, cx: &mut App| -> AnyView {
            cx.set_reduce_motion(true);
            let document = nexmap_running::examples::office();
            cx.new(|cx| Presentation::new(&document, Projection::Flat, None, &begin, window, cx)).into()
        }
    };
    shots.extend(Shot::both("present-sheet", 1600., 900., runs(Begin::Sheet)));
    let plan = Begin::Plan(nexmap_running::plan::Arranged::ByMachine);
    shots.extend(Shot::both("present-plan", 1600., 900., runs(plan.clone())));
    shots.extend(Shot::both("present-plan-small", 880., 600., runs(plan)));
    let floors = |window: &mut Window, cx: &mut App| -> AnyView {
        cx.set_reduce_motion(true);
        let document = nexmap_ground::samples::drawn();
        let begin = Begin::Floor("plan".into());
        cx.new(|cx| Presentation::new(&document, Projection::Flat, None, &begin, window, cx)).into()
    };
    shots.extend(Shot::both("present-floor", 1600., 900., floors));
    shots.extend(Shot::both("present-floor-small", 880., 600., floors));
    shots.extend(Shot::both("present-rooms", 1600., 900., runs(Begin::Rooms(0))));
    shots
}
