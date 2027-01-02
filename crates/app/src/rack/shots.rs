//! Pictures of the rack designer. Every name in them is invented.

use std::{collections::HashSet, sync::Arc};

use gpui_kit::{AnyView, App, AppContext as _, Context, Entity, Window, component::ThemeMode, point, px};
use nexmap_engine::LengthUnit;
use nexmap_model::{
    CableKind, Device, DeviceType, Document, Id, Lifecycle, Link, PortRef, PowerFeed, RackCable,
};
use nexmap_rack::{
    Feed, Side,
    buying::{self, There},
    cabling::{connect, fill_lengths},
    catalogue::{GEAR, gear, rack_kind},
    joining::{colour_by_kind, usual_colours},
    notes as kept,
    placement::{Slot, mount_new, unmount},
    racks_in_order,
    schedules::Scope,
    templates::template,
};

use super::view::{Lens, RackDesigner, Schedule, Tab};
use crate::{editor::Session, frames::Shot};

pub(super) type Set = fn(&mut RackDesigner, &mut Window, &mut Context<RackDesigner>);

pub(super) fn build(
    document: fn() -> Document,
    set: impl Fn(&mut RackDesigner, &mut Window, &mut Context<RackDesigner>) + Copy + 'static,
) -> impl Fn(&mut Window, &mut App) -> AnyView + Clone {
    move |window, cx| {
        // A picture shows where a movement ends.
        cx.set_reduce_motion(true);
        let session = cx.new(|_| Session::new(document()));
        let view: Entity<RackDesigner> = cx.new(|cx| RackDesigner::new(session, window, cx));
        // The stage has to be drawn once before the pointer can be put on it.
        let later = view.downgrade();
        window
            .spawn(cx, async move |cx| {
                let _ = cx.update(|window, cx| {
                    window.draw(cx).clear(cx);
                    let _ = later.update(cx, |this, cx| {
                        set(this, window, cx);
                        cx.notify();
                    });
                });
            })
            .detach();
        view.into()
    }
}

/// As if a version were kept before the last things came, with some of the cables in stock.
pub(super) fn with_an_earlier_version(this: &mut RackDesigner, cx: &mut Context<RackDesigner>) {
    let mut before = this.document().clone();
    let skipped = before.devices.len().saturating_sub(3);
    let late: Vec<Id> = before.devices.ids().skip(skipped).cloned().collect();
    for id in &late {
        before.devices.remove(id.as_str());
    }
    let cables: Vec<Id> = before.rack_cables.ids().step_by(2).cloned().collect();
    for id in &cables {
        before.rack_cables.remove(id.as_str());
    }
    let there = There::Version { id: "found".into(), name: "As found".into(), design: Arc::new(before) };
    let list = buying::buying(this.document(), Scope::All, &there, this.unit);
    let cable = list.lines.iter().find(|l| l.key.sort == buying::Sort::Cable && l.to_order() > 0.).cloned();
    this.session.update(cx, |s, _| s.there = there);
    if let Some(line) = cable {
        let unit = this.unit;
        this.edit("Stock", cx, |d| {
            buying::write(d, &line, buying::Typed::Have, "2", unit);
            buying::write(d, &line, buying::Typed::Spare, "1", unit);
        });
    }
}

/// The site as somebody took it over: a few lengths were typed, and a few cables have a label.
fn half_labelled() -> Document {
    let mut document = site();
    let ids: Vec<Id> = document.rack_cables.ids().cloned().collect();
    for (i, id) in ids.iter().enumerate() {
        document.rack_cables.update(id.as_str(), |c| {
            c.label = (i % 9 == 4).then(|| format!("C-{:02}", i / 9 + 1));
            match i % 7 {
                2 => c.give_length(Some(15.)),
                0 | 3 => c.estimate(Some(35.)),
                _ => {}
            }
        });
    }
    document
}

/// The cables of the first rack, with the window for all lengths or all labels.
fn many(this: &mut RackDesigner, numbers: Option<&str>, window: &mut Window, cx: &mut Context<RackDesigner>) {
    this.show_single(true, cx);
    this.show_schedule(Some(Schedule::Cables), cx);
    match numbers {
        None => this.open_lengths(window, cx),
        Some(pattern) => {
            this.open_numbers(window, cx);
            if !pattern.is_empty() {
                this.put_pattern(pattern, window, cx);
            }
        }
    }
}

/// A rack with one power strip, and gear that has a second supply with nowhere to go.
fn one_feed() -> Document {
    let mut document = Document::new("Harbour House");
    let Some(rack) = rack_kind("std-24u-deep").map(|k| k.rack("Rack 1")) else { return document };
    let id = rack.id.clone();
    document.racks.insert(nexmap_model::Rack { ru_height: 12, ..rack });
    for (key, name, ru) in [
        ("firewall-2u", "fw-01", 10),
        ("sw-24-up", "sw-01", 8),
        ("server-1u", "files-01", 5),
        ("nas-1u", "backup-01", 3),
    ] {
        let Some(gear) = gear(key) else { continue };
        if let Ok(device) = mount_new(&mut document, gear, id.as_str(), &gear.slot(ru, gear.span)) {
            document.devices.update(device.as_str(), |d| d.name = name.into());
        }
    }
    nexmap_rack::suggestions::add_strip(&mut document, &id, Feed::A);
    document
}

/// The devices of the site, before there is a rack.
fn drawn_only() -> Document {
    let mut document = site();
    document.racks.retain(|_| false);
    document.rack_cables.retain(|_| false);
    document
}

/// A switch from the library, and a server that was drawn and has no ports.
fn drawn_in_rack() -> Document {
    let mut document = front_to_back();
    document.project.name = "Maple Studio office".into();
    document.rack_cables.retain(|_| false);
    let ids: Vec<Id> = document.devices.ids().cloned().collect();
    for id in ids {
        document.devices.update(id.as_str(), |d| {
            if d.device_type == DeviceType::Server {
                d.name = "web-01".into();
                d.interfaces.clear();
                d.parts.clear();
            } else {
                d.name = "access-01".into();
            }
        });
    }
    document
}

/// A switch and a server, with a cable from a front to a back.
pub fn front_to_back() -> Document {
    let mut document = Document::new("Harbour House");
    let kind = nexmap_rack::catalogue::rack_kind("wall-12u");
    let Some(rack) = kind.map(|k| k.rack("Wall")) else { return document };
    let id = rack.id.clone();
    document.racks.insert(rack);
    let mut put = |key: &str, ru: i32| {
        let gear = gear(key)?;
        mount_new(&mut document, gear, id.as_str(), &gear.slot(ru, gear.span)).ok()
    };
    let (Some(switch), Some(server)) = (put("sw-24", 11), put("server-1u", 8)) else { return document };
    let port = |d: &Document, device: &Id, rear: bool| {
        let own = d.devices.get(device.as_str())?;
        let at = |p: &&nexmap_model::Interface| {
            (nexmap_rack::parts::own_side(own, p) == Side::Rear) == rear
                && !nexmap_rack::gear::is_power_port(own, p)
        };
        let id = own.interfaces.iter().find(at)?.id.clone();
        Some(PortRef { device_id: device.clone(), iface_id: id })
    };
    if let (Some(a), Some(b)) = (port(&document, &switch, false), port(&document, &server, true)) {
        let _ = connect(&mut document, a, b, "#2563eb", LengthUnit::Metres);
    }
    document
}

/// The pointer is where the words about the run would be, with the key open or without.
fn trace_low(this: &mut RackDesigner, key: bool, cx: &mut Context<RackDesigner>) {
    this.show_single(true, cx);
    this.open_kinds(key, cx);
    let cable = this.document().rack_cables.iter().find(|c| c.label.as_deref() == Some("P-009"));
    if let Some(cable) = cable.map(|c| c.id.clone()) {
        this.choose_cable(cable, cx);
    }
    let foot = this.camera.borrow().bounds.bottom_left();
    this.pointer = foot + point(px(80.), px(if key { -180. } else { -60. }));
}

pub fn shots() -> Vec<Shot> {
    let mut shots = super::kind_shots::shots();
    let mut add = |name: &str, width: f32, height: f32, document: fn() -> Document, set: Set| {
        shots.extend(Shot::both(&format!("rack-{name}"), width, height, build(document, set)));
    };
    add("empty", 1440., 900., || Document::new("Harbour House"), |_, _, _| {});
    add("empty-drawn", 1440., 900., drawn_only, |_, _, _| {});
    add("empty-small", 880., 600., || Document::new("Harbour House"), |_, _, _| {});
    add("single", 1440., 900., site, |this, _, cx| this.show_single(true, cx));
    add("row", 1440., 900., site, |_, _, _| {});
    for (size, width, height) in [("", 1440., 900.), ("-small", 880., 600.)] {
        add(&format!("many-lengths{size}"), width, height, half_labelled, |t, w, cx| many(t, None, w, cx));
        add(&format!("many-numbers{size}"), width, height, half_labelled, |t, w, cx| {
            many(t, Some(""), w, cx)
        });
        add(&format!("many-chosen{size}"), width, height, half_labelled, |this, _, cx| {
            this.show_single(true, cx);
            this.show_schedule(Some(Schedule::Cables), cx);
            let some = this.document().rack_cables.ids().take(5).cloned().collect();
            this.choose_cables(some, cx);
        });
    }
    add("many-panel", 1440., 900., half_labelled, |t, w, cx| many(t, Some("{panel}-{port}"), w, cx));
    add("many-twice", 1440., 900., half_labelled, |t, w, cx| many(t, Some("P-{port}"), w, cx));
    add("many-wrong", 1440., 900., half_labelled, |t, w, cx| many(t, Some("{panle}-{port}"), w, cx));
    add("row-small", 880., 600., site, |_, _, _| {});
    add("cable-to-drawn", 1240., 780., drawn_in_rack, |this, _, cx| {
        this.show_single(true, cx);
        this.use_cable_tool(true, cx);
        let ports = ["access-01", "web-01"].map(|name| {
            let id = this.document().devices.iter().find(|d| d.name == name).map(|d| d.id.clone());
            id.and_then(|id| this.port_meant(&super::floor::Hit::Device(id), None))
        });
        if let [Some(a), Some(b)] = ports {
            this.connect(a, b, cx);
        }
        this.show_side(Side::Rear, cx);
    });
    // A screen of 1280 by 800 at 125 and 150 percent.
    add("row-125", 838., 560., site, |_, _, _| {});
    add("row-150", 812., 500., site, |_, _, _| {});
    add("gear", 2400., 1500., every_gear, |this, _, cx| this.pick_gear("sw-chassis-7", cx));
    add("gear-rear", 2400., 1500., every_gear, |this, _, cx| this.show_side(Side::Rear, cx));
    add("single-small", 880., 600., site, |this, _, cx| {
        this.show_single(true, cx);
        select(this, "core-01", cx);
    });
    add("through", 1440., 900., front_to_back, |_, _, _| {});
    add("through-rear", 1440., 900., front_to_back, |this, _, cx| this.show_side(Side::Rear, cx));
    add("rear", 1440., 900., site, |this, _, cx| {
        this.show_single(true, cx);
        this.show_side(Side::Rear, cx);
    });
    add("plugs", 1440., 900., every_plug, |this, _, cx| {
        this.show_single(true, cx);
        this.zoom(3., Some(nexmap_model::Point { x: 330., y: 230. }), cx);
    });
    add("close", 1440., 900., site, |this, _, cx| {
        this.show_single(true, cx);
        this.zoom(3.2, Some(nexmap_model::Point { x: 300., y: 130. }), cx);
    });
    add("device", 1440., 900., site, |this, _, cx| {
        this.show_single(true, cx);
        select(this, "dist-01", cx);
    });
    add("placing", 1440., 900., site, |this, _, cx| {
        this.pick_gear("server-2u", cx);
        let at = this.unit_point("compute", 34);
        this.pointer = at.map(|p| this.window_point(p)).unwrap_or_default();
        this.aim_at(at, cx);
    });
    add("trace", 1440., 900., through_a_panel, |this, _, cx| {
        this.show_single(true, cx);
        let cable = this.document().rack_cables.iter().find(|c| c.label.as_deref() == Some("P-009"));
        if let Some(cable) = cable.map(|c| c.id.clone()) {
            this.choose_cable(cable, cx);
        }
    });
    add("trace-low", 1440., 900., site, |this, _, cx| trace_low(this, false, cx));
    add("trace-low-key", 1440., 900., site, |this, _, cx| trace_low(this, true, cx));
    add("power", 1440., 900., site, |this, _, cx| this.fail_feed(Some(Feed::A), cx));
    add("what-helps", 1440., 900., one_feed, |this, window, cx| {
        let session = this.session.clone();
        let analysis = cx.new(|cx| crate::editor::Analysis::new(session.clone(), cx));
        let tasks = cx.new(|cx| crate::watch::Watcher::sample(session, analysis, cx));
        this.follow_tasks(tasks, cx);
        this.ask_what_helps(window, cx);
    });
    add("checks", 1440., 900., site, |this, _, cx| {
        this.show_single(true, cx);
        this.tab = Tab::Checks;
        // As in any project: there is a task to be made of each.
        let session = this.session.clone();
        let analysis = cx.new(|cx| crate::editor::Analysis::new(session.clone(), cx));
        let tasks = cx.new(|cx| crate::watch::Watcher::sample(session, analysis, cx));
        this.follow_tasks(tasks, cx);
    });
    add("owners", 1440., 900., site, |this, _, cx| this.colour_by(Lens::Owner, cx));
    add("schedule", 1440., 900., site, |this, _, cx| {
        this.every_rack = true;
        this.show_schedule(Some(Schedule::Cables), cx);
    });
    add("materials", 1440., 900., site, |this, _, cx| this.show_schedule(Some(Schedule::Materials), cx));
    for (name, width, height) in [("materials-there", 1440., 900.), ("materials-there-small", 880., 600.)] {
        add(name, width, height, site, |this, _, cx| {
            this.every_rack = true;
            with_an_earlier_version(this, cx);
            this.show_schedule(Some(Schedule::Materials), cx);
        });
    }
    for (name, width, height) in [("materials-own", 1440., 900.), ("materials-own-small", 880., 600.)] {
        add(name, width, height, site, |this, window, cx| {
            this.every_rack = true;
            this.edit("Buy", cx, |d| {
                for (name, needed, have, note) in [
                    ("Cage nuts with screws, M6", "50", "20", "In the van"),
                    ("Cable ties, hook and loop", "2", "", "Rolls of 5 m"),
                    ("Label tape, 12 mm", "1", "1", ""),
                ] {
                    let id = buying::add_line(d, name);
                    d.purchases.update(id.as_str(), |p| {
                        (p.quantity, p.have) = (needed.parse().ok(), have.parse().ok());
                        p.note = Some(note.to_owned()).filter(|n| !n.is_empty());
                    });
                }
            });
            this.show_schedule(Some(Schedule::Materials), cx);
            this.add_bought_line(window, cx);
        });
    }
    add("schedule-small", 880., 600., site, |this, _, cx| this.show_schedule(Some(Schedule::Sources), cx));
    add("several", 1440., 900., site, |this, _, cx| {
        this.show_single(true, cx);
        let ids: HashSet<Id> = this
            .document()
            .devices
            .iter()
            .filter(|d| d.name.starts_with("dist-"))
            .map(|d| d.id.clone())
            .collect();
        this.session.update(cx, |s, cx| s.select(ids, false, cx));
    });
    for (size, width, height) in [("", 1440., 900.), ("-mid", 1000., 700.), ("-small", 880., 600.)] {
        add(&format!("areas{size}"), width, height, school, |_, _, _| {});
        add(&format!("areas-rear{size}"), width, height, school, |this, _, cx| {
            this.show_side(Side::Rear, cx)
        });
        add(&format!("wall{size}"), width, height, company, |this, _, cx| {
            let rack = rack_named(this, "Reception");
            this.go_to_rack(rack, cx);
        });
        add(&format!("wall-single{size}"), width, height, company, |this, _, cx| {
            let rack = rack_named(this, "Reception");
            this.show_single(true, cx);
            this.go_to_rack(rack, cx);
        });
        add(&format!("area{size}"), width, height, coloured, |this, _, cx| {
            let place = area_named(this, "Science block");
            this.choose_area(place, cx);
        });
        add(&format!("area-new{size}"), width, height, company, |this, window, cx| {
            this.open_new_area(window, cx);
            this.name_new_area("Warehouse", window, cx);
        });
    }
    for (size, width, height) in [("", 1440., 900.), ("-small", 880., 600.)] {
        add(&format!("bracket{size}"), width, height, shop, |this, _, cx| {
            let rack = rack_named(this, "Counter");
            this.go_to_rack(rack, cx);
        });
        add(&format!("bracket-single{size}"), width, height, shop, |this, _, cx| {
            let rack = rack_named(this, "Counter");
            this.show_single(true, cx);
            this.go_to_rack(rack, cx);
        });
    }
    add("bracket-ways", 1440., 900., brackets, |_, _, _| {});
    add("bracket-rear", 1440., 900., shop, |this, _, cx| this.show_side(Side::Rear, cx));
    add("bracket-device", 1440., 900., shop, |this, _, cx| select(this, "counter-sw", cx));
    add("bracket-placing", 1440., 900., shop, |this, _, cx| {
        this.pick_gear("pdu", cx);
        let rack = rack_named(this, "Counter");
        let at = this.unit_point(rack.as_str(), 2);
        this.pointer = at.map(|p| this.window_point(p)).unwrap_or_default();
        this.aim_at(at, cx);
    });
    add("brackets-20", 1440., 900., bracket_hall, |_, _, _| {});
    add("area-alone", 1440., 900., coloured, |this, _, cx| {
        let place = area_named(this, "Science block");
        this.look_at_area(Some(place), cx);
    });
    add("area-closed", 1440., 900., coloured, |this, _, cx| {
        let place = area_named(this, "Comms room");
        this.fold_area(place, cx);
    });
    add("areas-overview", 1440., 900., many_areas, |this, _, cx| this.toggle_overview(cx));
    add("areas-list", 1440., 900., coloured, |this, _, cx| this.show_schedule(Some(Schedule::Areas), cx));
    add("areas-between", 1440., 900., coloured, |this, _, cx| {
        this.every_rack = true;
        this.unit = LengthUnit::Metres;
        this.show_schedule(Some(Schedule::Between), cx);
    });
    add("area-drag", 1440., 900., coloured, |this, _, _| {
        let to = this.area_point(area_named(this, "Science block").as_ref().map(|p| p.as_str()));
        let rack = this.floor.place_of(&rack_named(this, "Sports hall"));
        if let (Some(to), Some(rack)) = (to, rack) {
            let to = nexmap_model::Point { x: to.x + 500., y: to.y + 900. };
            let grab = nexmap_model::Point { x: 300., y: 12. };
            this.gesture = super::view::Gesture::Rack { rack, grab, to };
        }
    });
    for (size, width, height) in [("", 1440., 900.), ("-mid", 1000., 700.), ("-small", 880., 600.)] {
        add(&format!("rooms-waiting{size}"), width, height, with_spare, |this, _, cx| {
            let place = area_named(this, "Store room");
            this.choose_area(place, cx);
        });
        add(&format!("rooms-several{size}"), width, height, server_room, |_, _, _| {});
        add(&format!("rooms-add{size}"), width, height, server_room, |this, window, cx| {
            let place = area_named(this, "Server room");
            this.open_add(place, None, window, cx);
            this.ask_for_racks(3, "", window, cx);
        });
        add(&format!("rooms-delete{size}"), width, height, server_room, |this, window, cx| {
            if let Some(place) = area_named(this, "Server room") {
                this.delete_room(&place, window, cx);
            }
        });
        add(&format!("rooms-list{size}"), width, height, many_areas, |this, window, cx| {
            this.open_rooms(window, cx);
        });
        add(&format!("rooms-menu{size}"), width, height, server_room, |this, window, cx| {
            let place = area_named(this, "Server room");
            this.choose_area(place, cx);
            this.open_menu(window, cx);
        });
        add(&format!("rooms-picked{size}"), width, height, server_room, |this, _, cx| {
            let racks = ["Servers", "Storage"].map(|name| rack_named(this, name));
            this.pick_racks(racks.to_vec(), cx);
        });
        add(&format!("rooms-rows{size}"), width, height, rows, |_, _, _| {});
        add(&format!("rooms-choose{size}"), width, height, many_areas, |this, window, cx| {
            let rack = rack_named(this, "Library");
            this.pick_racks(vec![rack], cx);
            this.open_move(window, cx);
        });
        add(&format!("rooms-home{size}"), width, height, with_spare, |this, window, cx| {
            if let Some(place) = area_named(this, "Store room") {
                this.open_home(&place, window, cx);
            }
        });
    }
    add("rooms-bare", 1440., 900., only_a_room, |this, _, cx| {
        let place = area_named(this, "Server room");
        this.choose_area(place, cx);
    });
    add("rooms-naming", 1440., 900., with_spare, |this, window, cx| {
        let place = area_named(this, "Server room");
        this.choose_area(place, cx);
        this.rename(window, cx);
    });
    add("rooms-name-rack", 1440., 900., server_room, |this, window, cx| {
        let rack = rack_named(this, "Servers");
        this.pick_racks(vec![rack], cx);
        this.rename(window, cx);
    });
    add("rooms-drag", 1440., 900., server_room, |this, _, cx| {
        let racks = ["Servers", "Storage"].map(|name| rack_named(this, name));
        this.pick_racks(racks.to_vec(), cx);
        let to = this.area_point(area_named(this, "Front desk").as_ref().map(|p| p.as_str()));
        let rack = this.floor.place_of(&rack_named(this, "Servers"));
        if let (Some(to), Some(rack)) = (to, rack) {
            let to = nexmap_model::Point { x: to.x + 500., y: to.y + 900. };
            let grab = nexmap_model::Point { x: 300., y: 12. };
            this.gesture = super::view::Gesture::Rack { rack, grab, to };
        }
    });
    // Four halls of thirty racks, to look at and to time.
    add("halls-120", 1440., 900., halls, |_, _, _| {});
    add("halls-120-alone", 1440., 900., halls, |this, _, cx| {
        let place = area_named(this, "Hall 2");
        this.look_at_area(Some(place), cx);
    });
    add("halls-120-all", 1440., 900., halls, |this, _, cx| this.zoom(0.2, None, cx));
    add("halls-120-list", 1440., 900., halls, |this, window, cx| this.open_rooms(window, cx));
    add("halls-120-overview", 1440., 900., halls, |this, _, cx| this.toggle_overview(cx));
    add("floors-12", 1440., 900., floors, |_, _, _| {});
    add("floors-12-list", 1440., 900., floors, |this, window, cx| this.open_rooms(window, cx));
    add("area-plain", 1440., 900., floor_and_wall, |_, _, _| {});
    add("templates", 1440., 900., site, |this, window, cx| this.open_templates(window, cx));
    add("parts", 1440., 900., site, |this, window, cx| {
        this.open_parts_list(window, cx);
        this.paste_parts(
            "2x 48-port switch\nPowerEdge R750\n3x server 1U\npatch panel 24 port\n1 x coffee machine\nUPS 3000VA",
            window,
            cx,
        );
    });
    add("parts-table", 1440., 900., site, |this, window, cx| {
        this.open_parts_list(window, cx);
        this.paste_parts(
            "Item\tMake\tQty\tNotes\nPatch panel (48)\t\t2\t\nServer\tDell R750\t3\tfor the east wing, asked for twice, the \
            second time by telephone\nCable manager\t\t400\t\nFan tray\t\t0\t\nCoffee machine\t\t1\t",
            window,
            cx,
        );
    });
    add("patch", 1440., 900., site, |this, window, cx| this.open_patch(window, cx));
    add("cable-drag", 1440., 900., site, |this, _, cx| {
        this.show_single(true, cx);
        let from = PortRef { device_id: named(this.document(), "dist-04"), iface_id: "".into() };
        let port =
            this.floor.device(&from.device_id).and_then(|d| d.interfaces.get(30)).map(|p| p.id.clone());
        this.pick_port(PortRef { iface_id: port.unwrap_or_default(), ..from }, cx);
        this.pointer = this.camera.borrow().bounds.center() + point(px(60.), px(90.));
    });
    add("hover", 1440., 900., site, |this, _, _| {
        let id = named(this.document(), "core-02");
        this.pointer = this.unit_point("core", 36).map(|p| this.window_point(p)).unwrap_or_default();
        this.hover = Some(super::floor::Hit::Device(id));
    });
    add("notes", 1440., 900., noted, |this, _, cx| {
        this.show_single(true, cx);
        let note = kept::on_rack(this.document(), "core").next().map(|n| n.id.clone());
        if let Some(note) = note {
            this.choose_note(note, cx);
        }
    });
    add("notes-near", 1440., 900., noted, |this, _, cx| {
        this.show_single(true, cx);
        this.zoom(3., Some(nexmap_model::Point { x: 560., y: 90. }), cx);
    });
    add("notes-small", 880., 600., noted, |this, _, cx| this.show_single(true, cx));
    add("cable-tool", 1440., 900., site, |this, _, cx| {
        this.show_single(true, cx);
        this.use_cable_tool(true, cx);
    });
    // Ports that a copper cable in the hand does not fit.
    add("cable-fit", 1440., 900., mixed, |this, _, cx| {
        this.show_single(true, cx);
        this.zoom(3.2, Some(nexmap_model::Point { x: 300., y: 130. }), cx);
        if let Some(from) = port(this.document(), "patch-01", 20) {
            this.pick_port(from, cx);
        }
        if let Some(to) = port(this.document(), "patch-02", 13) {
            this.pointer = this.port_point(&to).map(|p| this.window_point(p)).unwrap_or_default();
            this.hover = Some(super::floor::Hit::Port(to));
        }
    });
    add("outside", 1440., 900., with_a_phone, |this, _, cx| {
        this.show_single(true, cx);
        this.reveal(&"phone".into(), cx);
    });
    add("outside-held", 1440., 900., with_a_phone, |this, _, cx| {
        this.show_single(true, cx);
        if let Some(end) = port(this.document(), "patch-02", 30) {
            this.pick_port(end, cx);
        }
        this.reveal(&"phone".into(), cx);
    });
    add("outside-joined", 1440., 900., with_a_phone, |this, _, cx| {
        this.show_single(true, cx);
        if let Some(end) = port(this.document(), "patch-02", 30) {
            this.pick_port(end, cx);
        }
        this.plug_in_outside(&"phone".into(), cx);
    });
    // A phone for a port that has its patch in front, at a panel that is not wired and at one that is.
    for (name, wired) in [("panel-not-wired", false), ("panel-turned", true)] {
        let design = if wired { patched::<true> } else { patched::<false> };
        add(name, 1440., 900., design, |this, _, cx| {
            this.show_single(true, cx);
            let panel = named(this.document(), "patch-01");
            this.reveal(&panel, cx);
            let ends = [port(this.document(), "Phone room 3", 0), port(this.document(), "patch-01", 0)];
            if let [Some(a), Some(b)] = ends {
                this.connect(a, b, cx);
            }
            this.reveal(&panel, cx);
        });
    }
    add("panel-to-the-back", 1440., 900., patched::<true>, |this, _, cx| {
        this.show_single(true, cx);
        let ends = [port(this.document(), "Phone room 3", 0), port(this.document(), "patch-01", 20)];
        if let [Some(a), Some(b)] = ends {
            this.connect(a, b, cx);
        }
    });
    add("panel-behind", 1440., 900., with_a_phone, |this, _, cx| {
        this.show_single(true, cx);
        this.show_side(Side::Rear, cx);
        this.zoom(2.4, Some(nexmap_model::Point { x: 80., y: 130. }), cx);
    });
    // The line "Next" stays the lowest when something is said above it.
    for (name, size) in [("run-said", (1440., 900.)), ("run-said-small", (880., 600.))] {
        add(name, size.0, size.1, site, |this, _, cx| {
            this.show_single(true, cx);
            let ends = (port(this.document(), "patch-01", 20), port(this.document(), "dist-02", 20));
            if let (Some(a), Some(b)) = ends {
                this.connect(a, b, cx);
            }
            this.say("Connected with something said after it.", crate::ui::Tone::Good, cx);
        });
    }
    add("cable-move", 1440., 900., site, |this, _, cx| {
        this.show_single(true, cx);
        let ends = (port(this.document(), "core-01", 1), port(this.document(), "dist-03", 30));
        if let (Some(at), Some(to)) = ends {
            this.take_plug(&at, cx);
            let aim = this.port_point(&to).map(|p| this.window_point(p));
            this.pointer = aim.unwrap_or_default();
            this.hover = Some(super::floor::Hit::Port(to));
        }
    });
    add("run", 1440., 900., site, |this, _, cx| {
        this.show_single(true, cx);
        let ends = (port(this.document(), "patch-01", 20), port(this.document(), "dist-02", 20));
        if let (Some(a), Some(b)) = ends {
            this.connect(a, b, cx);
        }
    });
    for (name, width, height) in [("ports", 1440., 900.), ("ports-small", 880., 600.)] {
        add(name, width, height, site, |this, window, cx| {
            this.open_ports(window, cx);
            let ends = (port(this.document(), "patch-01", 20), port(this.document(), "dist-02", 20));
            let (Some(a), Some(b)) = ends else { return };
            // The lists are read on another thread.
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
                let _ = this.update(cx, |this, cx| this.choose_ports(a, b, cx));
            })
            .detach();
        });
    }
    for (name, width, height) in [("compare", 1440., 900.), ("compare-small", 880., 600.)] {
        add(name, width, height, partly_drawn, |this, _, cx| {
            this.every_rack = true;
            this.show_schedule(Some(Schedule::Compare), cx);
        });
    }
    add("panel", 1440., 900., site, |this, _, cx| {
        this.show_single(true, cx);
        select(this, "patch-02", cx);
    });
    // How fast it is with a room full of racks.
    add("full-20", 1440., 900., full, |_, _, _| {});
    add("full-20-all", 1440., 900., full, |this, _, cx| this.zoom(0.28, None, cx));
    add("full-20-middle", 1440., 900., full, |this, _, cx| this.zoom(1.25, None, cx));
    add("full-parts", 1440., 900., full_of_parts, |this, _, cx| this.zoom(1.25, None, cx));
    add("full-20-near", 1440., 900., full, |this, _, cx| this.zoom(2.2, None, cx));
    let mut whole = |name: &str, width, height, document: fn() -> Document, open: bool| {
        shots.extend(Shot::both(&format!("rack-{name}"), width, height, move |window, cx| {
            cx.set_reduce_motion(true);
            let shell = cx.new(|cx| crate::shell::Shell::over(document(), window, cx));
            let later = shell.clone();
            window.defer(cx, move |window, cx| {
                later.update(cx, |shell, cx| {
                    if open {
                        shell.add_rack_gear(window, cx);
                    }
                });
            });
            shell.into()
        }));
    };
    whole("onto", 1440., 900., partly_drawn, true);
    whole("onto-small", 880., 600., partly_drawn, true);
    whole("onto-empty", 1440., 900., site, true);
    whole("offer", 1440., 900., partly_drawn, false);
    whole("offer-small", 880., 600., partly_drawn, false);
    shots.extend(super::space::shots::shots());
    shots.retain(|s| {
        !["rack-full", "rack-halls"].iter().any(|n| s.name.starts_with(n)) || s.mode == ThemeMode::Dark
    });
    shots
}

fn from_template(key: &str) -> Document {
    let mut document = Document::new("Alder School");
    if let Some(template) = template(key) {
        template.add_to(&mut document);
        document.project.name = template.label.to_owned();
    }
    document
}

pub(super) fn school() -> Document {
    from_template("site-school")
}

pub(super) fn company() -> Document {
    from_template("site-company")
}

pub(super) fn warehouse() -> Document {
    from_template("site-warehouse")
}

pub(super) fn coloured() -> Document {
    let mut document = school();
    let ids: Vec<(Id, String)> = document.locations.iter().map(|l| (l.id.clone(), l.name.clone())).collect();
    for (name, colour) in [
        ("Comms room", "#2563eb"),
        ("Library", "#eab308"),
        ("Science block", "#059669"),
        ("Sports hall", "#9333ea"),
    ] {
        for (id, _) in ids.iter().filter(|(_, n)| n == name) {
            document.locations.update(id.as_str(), |l| l.color = Some(colour.to_owned()));
        }
    }
    // One run that nobody has measured yet.
    let tie = document.rack_cables.iter().find(|c| c.label.as_deref() == Some("T-05")).map(|c| c.id.clone());
    if let Some(tie) = tie {
        document.rack_cables.update(tie.as_str(), |c| c.length_ft = None);
    }
    document
}

fn server_room() -> Document {
    let mut document = from_template("site-server-room");
    let ids: Vec<(Id, String)> = document.locations.iter().map(|l| (l.id.clone(), l.name.clone())).collect();
    for (name, colour) in [("Server room", "#2563eb"), ("Front desk", "#ea580c")] {
        for (id, _) in ids.iter().filter(|(_, n)| n == name) {
            document.locations.update(id.as_str(), |l| l.color = Some(colour.to_owned()));
        }
    }
    document
}

/// Two rooms with a rack each, and one that waits for its first.
pub(super) fn with_spare() -> Document {
    let mut document = company();
    let up = document.locations.iter().find(|l| l.name == "Weir Lane office").map(|l| l.id.clone());
    nexmap_rack::areas::make(&mut document, "Store room", up, Some("#ea580c".into()));
    document
}

pub(super) fn only_a_room() -> Document {
    let mut document = Document::new("Weir Lane office");
    nexmap_rack::areas::make(&mut document, "Server room", None, None);
    document
}

/// A hall whose racks stand in two rows.
fn rows() -> Document {
    let mut document = Document::new("Osprey Yard");
    let hall = nexmap_rack::areas::make(&mut document, "Hall 1", None, Some("#2563eb".into()));
    for (row, racks) in [("Row A", 3), ("Row B", 2)] {
        let like = nexmap_model::Location::new(row, nexmap_model::LocationKind::Row);
        let place = nexmap_rack::areas::row_in(&mut document, &hall, &like);
        for i in 1..=racks {
            let Some(id) = template("office-server-room-24u").and_then(|t| t.add_to(&mut document)) else {
                continue;
            };
            let name = format!("{}{i}", row.replace("Row ", ""));
            document.racks.update(id.as_str(), |r| r.name = name);
            nexmap_rack::areas::stand(&mut document, &[id], Some(&place), None);
        }
    }
    nexmap_rack::areas::make(&mut document, "Hall 2", None, None);
    document
}

/// Four halls of thirty racks, with 800 cables.
pub(super) fn halls() -> Document {
    let mut document = Document::new("Osprey Yard");
    let Some(kind) = rack_kind("std-42u") else { return document };
    let mut switches = Vec::new();
    for hall in 1..=4 {
        let place = nexmap_rack::areas::make(&mut document, &format!("Hall {hall}"), None, None);
        let names = (1..=30).map(|i| format!("{hall}-{i:02}")).collect();
        for rack in nexmap_rack::areas::add_racks(&mut document, kind, names, Some(&place), None) {
            for (ru, key) in
                [(42, "patch-48"), (41, "sw-48"), (38, "server-2u"), (35, "server-2u"), (30, "storage")]
            {
                let made =
                    gear(key).map(|g| mount_new(&mut document, g, rack.as_str(), &Slot::new(ru, g.span)));
                if let (Some(Ok(id)), "sw-48") = (made, key) {
                    switches.push(id);
                }
            }
        }
    }
    for i in 0..800usize {
        let (from, port) = (i % switches.len(), i / switches.len());
        let to = (from + if port % 3 == 2 { 31 } else { 1 }) % switches.len();
        let end = |device: &Id, port: usize| {
            let own = document.devices.get(device.as_str())?.interfaces.get(port)?;
            Some(PortRef { device_id: device.clone(), iface_id: own.id.clone() })
        };
        if let (Some(a), Some(b)) = (end(&switches[from], port), end(&switches[to], 24 + port)) {
            document.rack_cables.insert(RackCable::new(a, b, ["#2563eb", "#eab308", "#059669"][port % 3]));
        }
    }
    document
}

/// Twelve floors with two wall cabinets each.
fn floors() -> Document {
    let mut document = Document::new("Quarry House");
    let house = nexmap_model::Location::new("Quarry House", nexmap_model::LocationKind::Building);
    let up = house.id.clone();
    document.locations.insert(house);
    for floor in 1..=12 {
        let place = nexmap_model::Location {
            parent_id: Some(up.clone()),
            ..nexmap_model::Location::new(format!("Floor {floor}"), nexmap_model::LocationKind::Floor)
        };
        let id = place.id.clone();
        document.locations.insert(place);
        let room = nexmap_rack::areas::make(&mut document, &format!("Riser {floor}"), Some(id), None);
        for _ in 0..2 {
            if let Some(rack) = template("home-media-12u").and_then(|t| t.add_to(&mut document)) {
                nexmap_rack::areas::put(&mut document, &[rack], Some(&room), None);
            }
        }
    }
    document
}

/// Three sites in one design.
pub(super) fn many_areas() -> Document {
    let mut document = school();
    for key in ["site-warehouse", "site-two-floors", "site-shop"] {
        if let Some(template) = template(key) {
            template.add_to(&mut document);
        }
    }
    document
}

/// A shop whose counter has a vertical bracket on the wall behind it.
pub(super) fn shop() -> Document {
    let mut document = Document::new("Tern Street shop");
    for (key, room, colour) in [
        ("office-server-room-24u", "Back office", "#2563eb"),
        ("counter-bracket-5u", "Counter", "#ea580c"),
        ("home-lab-6u", "Stock room", "#059669"),
    ] {
        let Some(rack) = template(key).and_then(|t| t.add_to(&mut document)) else { continue };
        let place = nexmap_rack::areas::make(&mut document, room, None, Some(colour.into()));
        nexmap_rack::areas::put(&mut document, &[rack], Some(&place), None);
    }
    let d = &mut document;
    for i in 0..2 {
        join(d, ("counter-sw", 14 + i), ("patch-01", 20 + i), "#eab308");
    }
    document
}

/// The four ways a bracket hangs, beside a floor rack.
pub(super) fn brackets() -> Document {
    let mut document = Document::new("Tern Street shop");
    let _ = template("office-server-room-24u").and_then(|t| t.add_to(&mut document));
    for facing in nexmap_rack::mounting::Facing::ALL {
        let Some(rack) = template("counter-bracket-5u").and_then(|t| t.add_to(&mut document)) else {
            continue;
        };
        document.racks.update(rack.as_str(), |r| {
            r.post_type = Some(facing.post_type());
            r.name = facing.label().to_owned();
        });
    }
    document
}

/// Twenty full brackets of six units with their cables, to time.
pub(super) fn bracket_hall() -> Document {
    let mut document = Document::new("Osprey Yard");
    let Some(kind) = rack_kind("bracket-6u") else { return document };
    let names = (1..=20).map(|i| format!("B-{i:02}")).collect();
    let racks = nexmap_rack::areas::add_racks(&mut document, kind, names, None, None);
    for (n, rack) in racks.iter().enumerate() {
        let facing = nexmap_rack::mounting::Facing::ALL[n % 4];
        document.racks.update(rack.as_str(), |r| r.post_type = Some(facing.post_type()));
        let mut made = Vec::new();
        for ru in 1..=6 {
            let key = if ru % 2 == 0 { "patch-48" } else { "sw-48" };
            let id = gear(key).map(|g| mount_new(&mut document, g, rack.as_str(), &Slot::new(ru, 1)));
            made.extend(id.and_then(Result::ok));
        }
        for [switch, panel] in made.as_chunks::<2>().0 {
            let ends = |id: &Id| -> Vec<PortRef> {
                let ports = document.devices.get(id.as_str()).map(|d| d.interfaces.as_slice());
                let port =
                    |p: &nexmap_model::Interface| PortRef { device_id: id.clone(), iface_id: p.id.clone() };
                ports.unwrap_or_default().iter().step_by(4).map(port).collect()
            };
            for (a, b) in ends(switch).into_iter().zip(ends(panel)) {
                document.rack_cables.insert(RackCable::new(a, b, "#2563eb"));
            }
        }
    }
    document
}

/// Floor and wall racks of a design that says nothing about places.
fn floor_and_wall() -> Document {
    let mut document = Document::new("Harbour House");
    for key in ["office-server-room-24u", "office-idf-12u", "home-lab-6u", "ent-edge-42u"] {
        if let Some(template) = template(key) {
            template.add_to(&mut document);
        }
    }
    document
}

fn rack_named(this: &RackDesigner, name: &str) -> Id {
    this.document().racks.iter().find(|r| r.name == name).map(|r| r.id.clone()).unwrap_or_default()
}

fn area_named(this: &RackDesigner, name: &str) -> Option<Id> {
    this.document().locations.iter().find(|l| l.name == name).map(|l| l.id.clone())
}

pub(super) fn named(document: &Document, name: &str) -> Id {
    document.devices.iter().find(|d| d.name == name).map(|d| d.id.clone()).unwrap_or_default()
}

pub(super) fn select(this: &mut RackDesigner, name: &str, cx: &mut Context<RackDesigner>) {
    let id = named(this.document(), name);
    this.reveal(&id, cx);
}

/// The site, and a phone in one of its rooms, which no rack shows.
pub(super) fn with_a_phone() -> Document {
    let mut d = site();
    let layer = d.layers.at(0).map(|l| l.id.clone()).unwrap_or_default();
    let phone = Device::new(DeviceType::IpPhone, 0., 0., layer);
    d.devices.insert(Device { id: "phone".into(), name: "Phone room 3".into(), ..phone });
    d
}

/// The same, with the first port of a panel patched, and the panel wired or not.
fn patched<const WIRED: bool>() -> Document {
    let mut d = with_a_phone();
    let lan = nexmap_model::Interface { id: "phone-lan".into(), ..nexmap_model::Interface::new("LAN") };
    d.devices.update("phone", |p| p.interfaces.push(lan));
    let panel = named(&d, "patch-01");
    d.devices.update(panel.as_str(), |p| {
        p.interfaces.retain(|p| p.side != Some(nexmap_model::Face::Rear));
        p.interfaces.iter_mut().for_each(|p| p.through_to = None);
        if WIRED {
            nexmap_rack::trace::wire_panel(p);
        }
    });
    join(&mut d, ("patch-01", 0), ("dist-02", 20), "#2563eb");
    d
}

fn port(document: &Document, device: &str, index: usize) -> Option<PortRef> {
    let device = document.devices.iter().find(|d| d.name == device)?;
    Some(PortRef { device_id: device.id.clone(), iface_id: device.interfaces.get(index)?.id.clone() })
}

fn join(document: &mut Document, a: (&str, usize), b: (&str, usize), colour: &str) {
    let ends = (port(document, a.0, a.1), port(document, b.0, b.1));
    if let (Some(a), Some(b)) = ends {
        let number = document.rack_cables.len() + 1;
        if let Ok(id) = connect(document, a, b, colour, LengthUnit::Metres) {
            document.rack_cables.update(id.as_str(), |c| c.label = Some(format!("P-{number:03}")));
        }
    }
}

/// A server room of three racks, with an owner for everything.
/// The same with a phone in another room behind the panel that the first switch is patched to.
fn through_a_panel() -> Document {
    let mut document = site();
    let layer = document.layers.at(0).map(|l| l.id.clone()).unwrap_or_default();
    let mut phone = Device::new(DeviceType::IpPhone, 0., 0., layer);
    phone.name = "Reception phone".into();
    phone.interfaces = vec![nexmap_model::Interface::new("LAN")];
    let to = PortRef { device_id: phone.id.clone(), iface_id: phone.interfaces[0].id.clone() };
    document.devices.insert(phone);
    let cable = document.rack_cables.iter().find(|c| c.label.as_deref() == Some("P-009")).cloned();
    let ends = cable.iter().flat_map(|c| [&c.a_end, &c.b_end]);
    let is_panel = |end: &&PortRef| {
        document.devices.get(end.device_id.as_str()).is_some_and(|d| d.name.starts_with("patch"))
    };
    let Some(front) = ends.clone().find(is_panel).cloned() else { return document };
    document.devices.update(front.device_id.as_str(), |d| {
        nexmap_rack::trace::wire_panel(d);
    });
    let panel = document.devices.get(front.device_id.as_str());
    let back = panel.and_then(|d| d.interface(front.iface_id.as_str())?.through_to.clone());
    if let Some(iface_id) = back {
        let back = PortRef { device_id: front.device_id, iface_id };
        let _ = connect(&mut document, back, to, "#2563eb", LengthUnit::Metres);
    }
    document
}

pub fn site() -> Document {
    let mut document = Document::new("Harbour House");
    for (key, name) in [("ent-core-42u", "Core"), ("ent-compute-42u", "Compute"), ("ent-edge-42u", "Edge")] {
        if let Some(id) = template(key).and_then(|t| t.add_to(&mut document)) {
            // A fixed id, so the pictures can point at a rack.
            let gear: Vec<Id> = document
                .devices
                .iter()
                .filter(|d| d.rack_id.as_ref() == Some(&id))
                .map(|d| d.id.clone())
                .collect();
            if let Some(rack) = document.racks.remove(id.as_str()) {
                let fixed = Id::from(name.to_lowercase());
                let mut rack = nexmap_model::Rack::clone(&rack);
                rack.id = fixed.clone();
                rack.name = name.into();
                rack.max_watts = Some(9000.);
                rack.max_weight_kg = Some(900.);
                document.racks.insert(rack);
                for device in gear {
                    document.devices.update(device.as_str(), |d| d.rack_id = Some(fixed.clone()));
                }
            }
        }
    }
    let ids: Vec<Id> = document.devices.ids().cloned().collect();
    for (i, id) in ids.iter().enumerate() {
        document.devices.update(id.as_str(), |d: &mut Device| {
            let owner = match d.name.split('-').next().unwrap_or_default() {
                "core" | "dist" | "tor" | "router" | "border" => "Networks",
                "fw" | "vpn" | "ids" => "Security",
                "esxi" | "blade" | "san" | "mgmt" => "Platform",
                "ups" | "pdu" => "Facilities",
                _ => "",
            };
            d.owner = (!owner.is_empty()).then(|| owner.into());
            d.status = match i % 11 {
                3 => Some(Lifecycle::Planned),
                7 => Some(Lifecycle::Maintenance),
                _ => None,
            };
            if i % 3 != 0 {
                d.asset_tag = Some(format!("HH-{:04}", 100 + i));
            }
            let model = match d.name.split('-').next().unwrap_or_default() {
                "patch" => "PF-48 patch panel",
                "fibre" => "FP-24 fibre panel",
                "cm" => "CM-1 cable manager",
                "core" => "CR-2400 core switch",
                "dist" => "DS-48 switch",
                "tor" => "TS-48X switch",
                "router" => "RT-210 router",
                "border" => "BR-420 router",
                "fw" => "FW-320 firewall",
                "lb" => "LB-40 load balancer",
                "san" => "ST-424 storage",
                "blade" => "BL-16 blade chassis",
                "esxi" | "mgmt" => "SV-2200 server",
                "ups" => "UP-3000 UPS",
                "pdu" => "PD-24 power strip",
                _ => "",
            };
            if !model.is_empty() {
                (d.vendor, d.model) = (Some("Northwind".into()), Some(model.into()));
            }
            if matches!(d.name.as_str(), "esxi-02" | "lb-01" | "mgmt-01") {
                d.power_feed = Some(PowerFeed::A);
            }
        });
    }
    const COLOURS: [&str; 5] = ["#2563eb", "#059669", "#eab308", "#ea580c", "#9333ea"];
    let d = &mut document;
    for i in 0..8 {
        join(d, ("patch-01", i), (["dist-01", "dist-02"][i % 2], i / 2), COLOURS[0]);
    }
    for i in 0..12 {
        join(d, ("patch-02", i), (["dist-03", "dist-04"][i % 2], 2 + i / 2), COLOURS[1]);
    }
    for (i, to) in ["dist-01", "dist-02", "dist-03", "dist-04"].into_iter().enumerate() {
        join(d, ("core-01", i), (to, 47), COLOURS[2]);
        join(d, ("core-02", i), (to, 46), COLOURS[2]);
    }
    for (i, to) in ["router-01", "router-02", "fw-01", "fw-02", "lb-01", "lb-02"].into_iter().enumerate() {
        join(d, ("core-01", 8 + i), (to, 0), COLOURS[3]);
        join(d, ("core-02", 8 + i), (to, 1), COLOURS[3]);
    }
    for (i, host) in ["esxi-01", "esxi-02", "esxi-03", "san-02"].into_iter().enumerate() {
        join(d, (host, 0), ("tor-01", i * 2), COLOURS[0]);
        join(d, (host, 1), ("tor-02", i * 2), COLOURS[0]);
    }
    join(d, ("core-01", 20), ("tor-01", 47), COLOURS[4]);
    join(d, ("core-02", 20), ("tor-02", 47), COLOURS[4]);
    join(d, ("core-01", 21), ("border-01", 2), COLOURS[4]);
    join(d, ("core-02", 21), ("border-02", 2), COLOURS[4]);
    let unmeasured: Vec<Id> = d.rack_cables.ids().step_by(9).cloned().collect();
    for id in unmeasured {
        d.rack_cables.update(id.as_str(), |c| c.length_ft = None);
    }
    // Something waiting, and links the diagram has that the racks do not.
    let spare = [named(d, "ids-01")];
    unmount(d, &spare);
    if let Some(layer) = d.layers.at(0).map(|l| l.id.clone()) {
        for (a, b) in
            [("vpn-01", "border-01"), ("mgmt-01", "dist-01"), ("mgmt-01", "dist-02"), ("fw-01", "fw-02")]
        {
            let link = Link::new(named(d, a), named(d, b), layer.clone());
            d.links.insert(link);
        }
    }
    document
}

/// The same room with notes on the first rack.
fn noted() -> Document {
    let mut document = site();
    let d = &mut document;
    let [core, ups] = ["core-01", "ups-b"].map(|name| named(d, name));
    kept::add(
        d,
        "core",
        Some(&core),
        "Swap on Friday",
        "The spare is in the store room.\nCall the night desk first.",
    );
    kept::add(d, "core", Some(&ups), "Battery due in May", "- Order by March\n- Two people to lift it");
    kept::add_written(d, "core", kept::Written::TitleBlock);
    kept::add_written(d, "core", kept::Written::Legend);
    document
}

/// The same room with its switches on the diagram, and only some of their links.
fn partly_drawn() -> Document {
    let mut document = site();
    let mut plan = nexmap_rack::onto_diagram::plan(&document);
    let kept: HashSet<Id> = document
        .devices
        .iter()
        .filter(|d| ["core-", "dist-", "fw-", "lb-"].iter().any(|n| d.name.starts_with(n)))
        .map(|d| d.id.clone())
        .collect();
    plan.places.retain(|(id, _)| kept.contains(id));
    plan.links.retain(|l| kept.contains(&l.source_id) && kept.contains(&l.target_id));
    plan.links.truncate(9);
    plan.apply(&mut document);
    document
}

/// One of everything in the gear library, from the top down.
pub(super) fn every_gear() -> Document {
    let mut document = Document::new("Gear");
    let Some(kind) = rack_kind("std-42u") else { return document };
    let (mut rack, mut top) = (0, 0);
    for gear in &GEAR {
        let span = gear.span_in(42);
        if gear.rail {
            let _ = mount_new(&mut document, gear, &format!("g{rack}"), &gear.slot(1, span));
            continue;
        }
        if top < span {
            rack += 1;
            top = 42;
            let mut next = kind.rack(format!("Rack {rack}"));
            (next.id, next.order) = (format!("g{rack}").as_str().into(), Some(f64::from(rack)));
            document.racks.insert(next);
        }
        let _ = mount_new(&mut document, gear, &format!("g{rack}"), &gear.slot(top - span + 1, span));
        top -= span;
    }
    document
}

/// One rack with every kind of plug side by side, in ports that are free and taken.
pub(super) fn every_plug() -> Document {
    let mut document = Document::new("Plugs");
    let (Some(kind), Some(gear)) = (rack_kind("std-42u"), gear("sw-24")) else { return document };
    let rack = kind.rack("Rack 1");
    let id = rack.id.clone();
    document.racks.insert(rack);
    let all = [
        ("RJ45", CableKind::Cat6),
        ("LC", CableKind::Om4),
        ("SFP+", CableKind::Dac),
        ("QSFP28", CableKind::Dac),
        ("C14", CableKind::Power),
        ("SFP28", CableKind::Aoc),
        ("QSFP28", CableKind::Breakout),
        ("Stack", CableKind::Stacking),
        ("BNC", CableKind::Coax),
        ("USB", CableKind::Usb),
        ("RJ11", CableKind::Phone),
        ("RJ45 console", CableKind::Console),
    ];
    let mut far = Vec::new();
    for (row, start) in [36, 14].into_iter().enumerate() {
        for (i, (port, kind)) in all.iter().enumerate() {
            let slot = Slot { depth_mm: gear.depth_mm, ..Slot::new(start - i as i32, 1) };
            let Ok(unit) = mount_new(&mut document, gear, id.as_str(), &slot) else { continue };
            document.devices.update(unit.as_str(), |d| {
                d.name = format!("{} {}", nexmap_engine::fit::cable::name(kind), row + 1);
                // No more of the large ones than there is room for.
                d.interfaces.truncate(if matches!(*port, "C14" | "Stack") { 10 } else { 24 });
                d.interfaces.iter_mut().for_each(|p| p.kind = Some((*port).into()));
            });
            let Some(device) = document.devices.get(unit.as_str()) else { continue };
            let ports: Vec<PortRef> = [1, 2, 3, 6, 8, 9]
                .iter()
                .filter_map(|n| device.interfaces.get(*n))
                .map(|p| PortRef { device_id: unit.clone(), iface_id: p.id.clone() })
                .collect();
            if row == 0 {
                far.push(ports);
                continue;
            }
            for (a, b) in far.get(i).into_iter().flatten().zip(ports) {
                let mut cable = RackCable::new(a.clone(), b, "#2563eb");
                cable.kind = Some(kind.clone());
                document.rack_cables.insert(cable);
            }
        }
    }
    let cables: Vec<Id> = document.rack_cables.ids().cloned().collect();
    colour_by_kind(&mut document, &cables, &usual_colours());
    document
}

/// Twenty racks with something in every unit, and 800 cables.
pub(super) fn full() -> Document {
    hall_of(false)
}

/// The same where the switches and servers are made of parts, and every cable is what its
/// two ports take.
pub(super) fn full_of_parts() -> Document {
    hall_of(true)
}

fn hall_of(parts: bool) -> Document {
    let mut document = Document::new("Hall 2");
    let (Some(kind), Some(switch), Some(patch), Some(server)) =
        (rack_kind("std-42u"), gear("sw-48"), gear("patch-48"), gear("server-1u"))
    else {
        return document;
    };
    for i in 0..20 {
        let mut rack = kind.rack(format!("H2-{:02}", i + 1));
        rack.order = Some(f64::from(i));
        document.racks.insert(rack);
    }
    let racks: Vec<Id> = racks_in_order(&document).into_iter().map(|r| r.id.clone()).collect();
    for rack in &racks {
        for ru in 1..=42 {
            let gear = match ru % 6 {
                0 | 1 => switch,
                2 => patch,
                _ => server,
            };
            let _ = mount_new(
                &mut document,
                gear,
                rack.as_str(),
                &Slot { depth_mm: gear.depth_mm, ..Slot::new(ru, 1) },
            );
        }
    }
    if parts {
        for (kind, layout) in [(DeviceType::Switch, "stack-48"), (DeviceType::Server, "server-1u-2")] {
            let Some(ready) = nexmap_rack::layouts::READY.iter().find(|r| r.key == layout) else { continue };
            let ids = document.devices.iter().filter(|d| d.device_type == kind).map(|d| d.id.clone());
            let ids: Vec<Id> = ids.collect();
            nexmap_rack::parts::give(&mut document, &ids, ready.layout());
        }
    }
    let ports: Vec<Vec<PortRef>> = racks
        .iter()
        .map(|rack| {
            document
                .devices
                .iter()
                .filter(|d| d.rack_id.as_ref() == Some(rack))
                .flat_map(|d| {
                    d.interfaces.iter().map(|p| PortRef { device_id: d.id.clone(), iface_id: p.id.clone() })
                })
                .collect()
        })
        .collect();
    let colours = ["#2563eb", "#059669", "#eab308", "#ea580c", "#9333ea", "#dc2626"];
    for i in 0..800 {
        let (from, at) = (i % 20, i / 20);
        let to = if i % 8 == 0 { (from + 1) % 20 } else { from };
        let (a, b) = (&ports[from], &ports[to]);
        let a = a[(at * 7) % (a.len() / 2)].clone();
        let b = b[b.len() / 2 + (at * 11) % (b.len() / 2)].clone();
        document.rack_cables.insert(RackCable::new(a, b, colours[i % 6]));
    }
    if parts {
        let all: Vec<Id> = document.rack_cables.ids().cloned().collect();
        colour_by_kind(&mut document, &all, &usual_colours());
    }
    fill_lengths(&mut document, LengthUnit::Metres);
    document
}

/// The sample racks, with fibre in every other port of a panel.
fn mixed() -> Document {
    let mut document = site();
    for (name, step) in [("patch-01", 0), ("patch-02", 2)] {
        let id = named(&document, name);
        document.devices.update(id.as_str(), |d| {
            for (i, port) in d.interfaces.iter_mut().enumerate() {
                let fibre = step > 0 && i % step == 1;
                port.kind = Some(if fibre { "LC" } else { "RJ45" }.into());
            }
        });
    }
    document
}
