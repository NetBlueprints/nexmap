//! Pictures of the racks in the round.

use gpui_kit::{App, AppContext as _, Context, Entity, Window};
use nexmap_engine::fit::cable::Family;
use nexmap_model::{Document, Id, PortRef};
use nexmap_rack::{
    Feed,
    solid::{Outlook, v3},
};

use super::super::{
    floor::Hit,
    kinds::Shown,
    shots::{
        Set, bracket_hall, brackets, build, coloured, company, every_gear, every_plug, full, full_of_parts,
        named, only_a_room, select, shop, site, warehouse, with_spare,
    },
    view::{Lens, RackDesigner},
};
use crate::frames::Shot;

/// Points the camera, and keeps it there.
fn aim(this: &mut RackDesigner, target: (f32, f32, f32), yaw: f32, pitch: f32, distance: f32) {
    let mut eye = this.space.eye.borrow_mut();
    eye.to = nexmap_rack::solid::Camera { target: v3(target.0, target.1, target.2), yaw, pitch, distance };
    eye.now = eye.to;
    eye.fits = false;
    drop(eye);
    this.face_camera();
}

fn single(this: &mut RackDesigner, rack: &str, cx: &mut Context<RackDesigner>) {
    this.show_in_3d(true, cx);
    this.show_single(true, cx);
    this.go_to_rack(Id::from(rack), cx);
    this.notice = None;
}

fn row(this: &mut RackDesigner, cx: &mut Context<RackDesigner>) {
    this.show_in_3d(true, cx);
    this.notice = None;
}

pub fn shots() -> Vec<Shot> {
    let mut shots = Vec::new();
    let mut add = |name: &str, width: f32, height: f32, document: fn() -> Document, set: Set| {
        shots.extend(Shot::both(&format!("rack3d-{name}"), width, height, build(document, set)));
    };
    add("row", 1440., 900., site, |this, _, cx| row(this, cx));
    add("row-small", 880., 600., site, |this, _, cx| row(this, cx));
    add("gear", 2000., 1200., every_gear, |this, _, cx| row(this, cx));
    add("one", 1440., 900., site, |this, _, cx| single(this, "core", cx));
    add("one-small", 880., 600., site, |this, _, cx| single(this, "core", cx));
    add("front", 1440., 900., site, |this, _, cx| {
        single(this, "core", cx);
        this.look_from(Outlook::Front, cx);
    });
    add("rear", 1440., 900., site, |this, _, cx| {
        single(this, "compute", cx);
        this.look_from(Outlook::Rear, cx);
    });
    add("rear-corner", 1440., 900., site, |this, _, cx| {
        row(this, cx);
        this.go_to_stop(2.5, 0.3, cx);
    });
    add("left", 1440., 900., site, |this, _, cx| {
        single(this, "compute", cx);
        this.look_from(Outlook::Left, cx);
    });
    add("right", 1440., 900., site, |this, _, cx| {
        row(this, cx);
        this.look_from(Outlook::Right, cx);
    });
    add("above", 1440., 900., site, |this, _, cx| {
        row(this, cx);
        this.go_to_stop(0.5, 0.85, cx);
    });
    add("close", 1440., 900., site, |this, _, cx| {
        single(this, "core", cx);
        aim(this, (240., 1500., 0.), 0.5, 0.2, 900.);
    });
    add("close-rear", 1440., 900., site, |this, _, cx| {
        single(this, "core", cx);
        aim(this, (240., 1890., -100.), 3.3, 0.05, 700.);
    });
    add("near", 1440., 900., site, |this, _, cx| {
        row(this, cx);
        aim(this, (300., 1560., 0.), -0.45, 0.16, 2300.);
    });
    add("cabinet", 1440., 900., site, |this, _, cx| {
        row(this, cx);
        this.space.panels = true;
        this.space.doors = true;
    });
    add("sides", 1440., 900., site, |this, _, cx| {
        single(this, "core", cx);
        this.space.panels = true;
    });
    add("selected", 1440., 900., site, |this, _, cx| {
        single(this, "core", cx);
        select(this, "core-01", cx);
    });
    add("hover", 1440., 900., site, |this, _, cx| {
        single(this, "core", cx);
        let id = named(this.document(), "core-02");
        this.hover = Some(Hit::Device(id));
        this.pointer = this.camera.borrow().bounds.center();
    });
    add("trace", 1440., 900., site, |this, _, cx| {
        row(this, cx);
        let cable = this.document().rack_cables.iter().find(|c| c.color == "#9333ea");
        if let Some(cable) = cable.map(|c| c.id.clone()) {
            this.choose_cable(cable, cx);
        }
    });
    add("power", 1440., 900., site, |this, _, cx| {
        row(this, cx);
        this.fail_feed(Some(Feed::A), cx);
    });
    add("owners", 1440., 900., site, |this, _, cx| {
        row(this, cx);
        this.colour_by(Lens::Owner, cx);
    });
    add("placing", 1440., 900., site, |this, _, cx| {
        row(this, cx);
        this.pick_gear("server-2u", cx);
        let at = this.unit_point("compute", 34);
        this.aim_at(at, cx);
    });
    add("placing-small", 880., 600., site, |this, _, cx| {
        row(this, cx);
        this.pick_gear("server-2u", cx);
        let at = this.unit_point("compute", 34);
        this.aim_at(at, cx);
    });
    add("cable", 1440., 900., site, |this, _, cx| {
        single(this, "core", cx);
        aim(this, (300., 1400., 0.), 0.35, 0.1, 2000.);
        let id = named(this.document(), "dist-04");
        let port = this.floor.device(&id).and_then(|d| d.interfaces.get(30)).map(|p| p.id.clone());
        this.pick_port(PortRef { device_id: id, iface_id: port.unwrap_or_default() }, cx);
        this.pointer = this.camera.borrow().bounds.center();
    });
    for (size, width, height) in [("", 1440., 900.), ("-mid", 1000., 700.), ("-small", 880., 600.)] {
        add(&format!("areas{size}"), width, height, coloured, |this, _, cx| row(this, cx));
        add(&format!("wall{size}"), width, height, company, |this, _, cx| row(this, cx));
    }
    for (size, width, height) in [("", 1440., 900.), ("-small", 880., 600.)] {
        add(&format!("bracket{size}"), width, height, shop, |this, _, cx| row(this, cx));
    }
    add("bracket-ways", 1440., 900., brackets, |this, _, cx| row(this, cx));
    add("bracket-one", 1440., 900., shop, |this, _, cx| {
        let rack = this.floor.rack(1).map(|r| r.id.to_string()).unwrap_or_default();
        single(this, &rack, cx);
        this.go_to_stop(0.5, 0.6, cx);
    });
    add("bracket-hall", 1440., 900., bracket_hall, |this, _, cx| {
        row(this, cx);
        this.refit(cx);
    });
    add("areas-rear", 1440., 900., coloured, |this, _, cx| {
        row(this, cx);
        this.go_to_stop(2.6, 0.3, cx);
    });
    add("areas-frames", 1440., 900., warehouse, |this, _, cx| {
        row(this, cx);
        this.go_to_stop(-0.55, 0.3, cx);
    });
    add("waiting", 1440., 900., with_spare, |this, _, cx| row(this, cx));
    add("bare", 1440., 900., only_a_room, |this, _, cx| this.show_in_3d(true, cx));
    add("wall-one", 1440., 900., company, |this, _, cx| {
        let rack = this.floor.racks.last().map(|r| r.to_string()).unwrap_or_default();
        single(this, &rack, cx);
    });
    add("hall", 1440., 900., full, |this, _, cx| row(this, cx));
    add("hall-all", 1440., 900., full, |this, _, cx| {
        row(this, cx);
        this.refit(cx);
    });
    // Plugs from close by: among ordinary gear, and one of every kind.
    let angles = [("a", 0.05, 0.05), ("b", 0.5, 0.2), ("c", 1.0, 0.1), ("d", -0.9, 0.35), ("e", 0.3, 0.8)];
    let designs: [(_, fn() -> Document, _); 3] = [
        ("plug", full_of_parts, (300., 1560., 0.)),
        ("plugs", every_plug, (280., 1500., 0.)),
        ("plugs-low", every_plug, (280., 1240., 0.)),
    ];
    for (name, document, at) in designs {
        for (angle, yaw, pitch) in angles {
            let set = move |this: &mut RackDesigner, _: &mut Window, cx: &mut Context<RackDesigner>| {
                row(this, cx);
                aim(this, at, yaw, pitch, 620.);
            };
            shots.extend(Shot::both(&format!("rack3d-{name}-{angle}"), 1440., 900., build(document, set)));
        }
    }
    // What is done with them there: one followed, some faint and some away, and one in the hand.
    let mut add = |name: &str, set: Set| {
        shots.extend(Shot::both(&format!("rack3d-look-{name}"), 1440., 900., build(every_plug, set)));
    };
    fn near(this: &mut RackDesigner, cx: &mut Context<RackDesigner>) {
        row(this, cx);
        aim(this, (280., 1240., 0.), 0.5, 0.2, 620.);
    }
    add("trace", |this, _, cx| {
        near(this, cx);
        let console = this.document().rack_cables.iter().last().map(|c| c.id.clone());
        if let Some(cable) = console {
            this.choose_cable(cable, cx);
        }
    });
    add("faint", |this, _, cx| {
        near(this, cx);
        this.show_kind(Family::Coax, Shown::Faint, cx);
        this.show_kind(Family::Phone, Shown::Faint, cx);
        this.show_kind(Family::Breakout, Shown::Hidden, cx);
    });
    add("hand", |this, _, cx| {
        near(this, cx);
        let id = named(this.document(), "Console cable 1");
        let port = this.floor.device(&id).and_then(|d| d.interfaces.get(12)).map(|p| p.id.clone());
        this.pick_port(PortRef { device_id: id, iface_id: port.unwrap_or_default() }, cx);
        this.pointer = this.camera.borrow().bounds.center();
    });
    add("kinds", |this, _, cx| {
        near(this, cx);
        this.colour_cables_by_kind(true, cx);
    });
    shots
}

/// Puts the racks of the hall in five rooms, some of them on the wall.
fn in_areas(design: &mut Document) {
    let racks: Vec<Id> = nexmap_rack::racks_in_order(design).iter().map(|r| r.id.clone()).collect();
    for (i, some) in racks.chunks(4).enumerate() {
        let place = nexmap_rack::areas::make(design, &format!("Hall {}", i + 1), None, None);
        nexmap_rack::areas::put(design, some, Some(&place), None);
        if let Some(rack) = some.last() {
            design.racks.update(rack.as_str(), |r| nexmap_rack::mounting::stand(r, true));
        }
    }
}

/// A hall of twenty full racks and 800 cables with one of the views worth
/// timing, for the `turn` example.
pub fn hall(view: &str, window: &mut Window, cx: &mut App) -> Entity<RackDesigner> {
    cx.set_reduce_motion(true);
    let brackets = view.ends_with("brackets");
    let mut design = match view {
        _ if brackets => bracket_hall(),
        _ if view.ends_with("parts") => full_of_parts(),
        _ => full(),
    };
    let flat = view.starts_with("flat");
    if flat && !brackets {
        in_areas(&mut design);
    }
    let session = cx.new(|_| crate::editor::Session::new(design));
    let designer = cx.new(|cx| RackDesigner::new(session, window, cx));
    let view = view.to_owned();
    designer.update(cx, |this, cx| {
        if flat {
            match view.as_str() {
                "flat-all" | "flat-all-parts" => this.zoom(0.45, None, cx),
                "flat-near-parts" => this.zoom(1.25, None, cx),
                _ => {}
            }
            return;
        }
        row(this, cx);
        match view.as_str() {
            "all" | "all-parts" | "brackets" => this.refit(cx),
            "rear" => this.go_to_stop(2.5, 0.3, cx),
            "near" | "near-parts" => aim(this, (1000., 1200., 0.), 0.5, 0.2, 2600.),
            _ => {}
        }
    });
    designer
}
