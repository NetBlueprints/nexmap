//! Pictures of starting something new, and of the designers that stand on their own.

use gpui_kit::{AnyView, App, AppContext as _, Context, Window};
use nexmap_model::Document;
use nexmap_rack::rooms;

use super::Making;
use crate::{
    frames::Shot,
    home::sample,
    shell::{Shell, Side},
    start,
};

const SIZES: [(&str, f32, f32); 3] = [("", 1440., 900.), ("-middle", 1000., 700.), ("-small", 880., 600.)];

fn asked(making: Option<Making>) -> impl Fn(&mut Window, &mut App) -> AnyView + Clone {
    move |window, cx| {
        let home = sample(window, cx);
        // As for someone whose last was a rack design.
        start::adopt(Some(&serde_json::json!({ "making": "racks" })), cx);
        let shell = cx.new(|cx| Shell::over_home(home, window, cx));
        let later = shell.clone();
        window.defer(cx, move |window, cx| later.update(cx, |s, cx| s.begin(making, window, cx)));
        shell.into()
    }
}

fn opened(
    document: fn() -> Document,
    then: fn(&mut Shell, &mut Window, &mut Context<Shell>),
) -> impl Fn(&mut Window, &mut App) -> AnyView + Clone {
    move |window, cx| {
        cx.set_reduce_motion(true);
        let shell = cx.new(|cx| Shell::over(document(), window, cx));
        let later = shell.clone();
        window.defer(cx, move |window, cx| later.update(cx, |s, cx| then(s, window, cx)));
        shell.into()
    }
}

fn server_room() -> Document {
    rooms::ROOMS[3].document(Default::default())
}

fn both() -> Document {
    rooms::Ready::Room(&rooms::ROOMS[3]).on_both_sides(Default::default()).unwrap_or_else(server_room)
}

fn row() -> Document {
    rooms::ROOMS[4].document(Default::default())
}

fn office() -> Document {
    nexmap_plan::templates::build("small-office").unwrap_or_else(|| Document::new("Small office"))
}

/// The server room with a few things done to it since.
fn later(shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let before = server_room();
    let mut now = before.clone();
    let named = |d: &Document, name: &str| d.devices.iter().find(|x| x.name == name).map(|x| x.id.clone());
    if let Some(id) = named(&now, "lb-01") {
        now.devices.remove(id.as_str());
        nexmap_rack::cabling::remove_dangling(&mut now);
    }
    if let Some(id) = named(&now, "esxi-02") {
        now.devices.update(id.as_str(), |d| (d.ru, d.model) = (Some(9), Some("N900".into())));
    }
    let rack = now.racks.ids().next().cloned();
    if let Some((gear, rack)) = nexmap_rack::catalogue::gear("nas-1u").zip(rack) {
        let _ = nexmap_rack::placement::mount_new(&mut now, gear, rack.as_str(), &gear.slot(6, 1));
    }
    shell.show(now, window, cx);
    shell.compare("Agreed with the client".into(), before, window, cx);
}

pub fn shots() -> Vec<Shot> {
    let mut shots = Vec::new();
    for (size, width, height) in SIZES {
        let mut add = |name: &str, making| {
            shots.extend(Shot::both(&format!("start-{name}{size}"), width, height, asked(making)));
        };
        add("what", None);
        add("network", Some(Making::Network));
        add("racks", Some(Making::Racks));
        add("both", Some(Making::Both));
        add("services", Some(Making::Services));
    }
    for (size, width, height) in SIZES {
        let mut add = |name: &str,
                       document: fn() -> Document,
                       then: fn(&mut Shell, &mut Window, &mut Context<Shell>)| {
            shots.extend(Shot::both(&format!("alone-{name}{size}"), width, height, opened(document, then)));
        };
        add("racks", row, |_, _, _| {});
        add("rack", server_room, |_, _, _| {});
        add("network", office, |_, _, _| {});
        add("empty", || Document::new("Untitled"), |_, _, _| {});
        add("both", both, |s, window, cx| s.turn_to(Side::Racks, window, cx));
        add("add-diagram", server_room, |s, window, cx| s.add_side(Side::Diagram, window, cx));
        add("add-racks", office, |s, window, cx| s.add_side(Side::Racks, window, cx));
        add("changes", server_room, later);
        add("changes-prices", server_room, |shell, window, cx| {
            let before = server_room();
            let mut now = before.clone();
            let ids: Vec<nexmap_model::Id> = now.devices.ids().take(2).cloned().collect();
            for id in &ids {
                now.devices.update(id.as_str(), |d| {
                    (d.price_usd, d.asset_tag) = (Some(640.), Some("HH-0200".into()))
                });
            }
            shell.show(now, window, cx);
            shell.compare("Agreed with the client".into(), before, window, cx);
        });
        add("export", server_room, |_, window, cx| {
            window.dispatch_action(Box::new(crate::editor::Export), cx);
        });
    }
    shots
}
