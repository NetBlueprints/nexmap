//! Pictures of ports, parts and the kinds of cable. Every name in them is invented.

use gpui_kit::{AppContext as _, Context, Window};
use nexmap_engine::LengthUnit;
use nexmap_model::{Device, DeviceType, Document, Id, Interface, Mount, PortRef, PowerFeed, RackCable};
use nexmap_rack::{
    Side,
    cabling::fill_lengths,
    catalogue::{gear, rack_kind},
    gear::PARKED,
    joining::{colour_by_kind, usual_colours},
    layouts::{READY, Ready},
    placement::{Slot, mount_new},
};

use super::{
    PartsEditor,
    parts::Offer,
    shots::{Set, build},
};
use crate::{editor::Session, frames::Shot};

/// A device with the ports and parts of a ready-made layout.
fn built(document: &mut Document, key: &str, name: &str, ru: i32) {
    let Some(ready) = READY.iter().find(|r| r.key == key) else { return };
    let ready: &'static Ready = ready;
    let layout = ready.layout();
    let layer = document.layers.at(0).map(|l| l.id.clone()).unwrap_or_default();
    // Each port needs an id of its own in the design, and names stay as they are.
    let interfaces = layout.interfaces.iter().map(|p| Interface {
        id: format!("{name}:{}", p.name).as_str().into(),
        through_to: p.through_to.as_ref().and_then(|to| {
            let far = layout.interfaces.iter().find(|q| q.id == *to)?;
            Some(format!("{name}:{}", far.name).as_str().into())
        }),
        ..p.clone()
    });
    document.devices.insert(Device {
        id: name.into(),
        name: name.into(),
        rack_id: Some("k1".into()),
        ru: Some(ru),
        ru_span: Some(ready.span),
        mount: Some(Mount::Rack),
        watts: match ready.device_type {
            DeviceType::Server => Some(420.),
            DeviceType::PatchPanel | DeviceType::Ups => None,
            _ => Some(140.),
        },
        depth_mm: Some(400.),
        power_feed: (!matches!(ready.device_type, DeviceType::PatchPanel)).then_some(PowerFeed::Both),
        parts: layout.parts.clone(),
        redundancy: layout.redundancy.clone(),
        look: (key == "blade-10u").then(|| "blade".to_owned()),
        interfaces: interfaces.collect(),
        ..Device::new(ready.device_type.clone(), PARKED, PARKED, layer)
    });
}

fn at(device: &str, port: &str) -> PortRef {
    PortRef { device_id: device.into(), iface_id: format!("{device}:{port}").as_str().into() }
}

/// One rack with a cable of every kind.
pub(super) fn kinds() -> Document {
    let mut document = Document::new("Harbour House");
    let Some(kind) = rack_kind("std-24u").or_else(|| rack_kind("std-42u")) else { return document };
    let mut rack = kind.rack("Comms 1");
    rack.id = "k1".into();
    document.racks.insert(rack);
    for (key, name, ru) in [
        ("patch-24", "patch-01", 20),
        ("stack-48", "access-01", 18),
        ("stack-48", "access-02", 17),
        ("fibre-24", "fibre-01", 15),
        ("leaf", "leaf-01", 13),
        ("spine", "spine-01", 12),
        ("firewall", "fw-01", 10),
        ("server-1u-2", "app-01", 8),
        ("server-2u-2", "db-01", 6),
        ("nas", "backup-01", 4),
        ("ups", "ups-01", 1),
    ] {
        built(&mut document, key, name, ru);
    }
    for (name, feed, width) in [
        ("PDU A", PowerFeed::A, nexmap_rack::Width::Right),
        ("PDU B", PowerFeed::B, nexmap_rack::Width::Left),
    ] {
        let Some(strip) = gear("pdu") else { continue };
        let slot = Slot { width, ..strip.slot(6, 12) };
        if let Ok(id) = mount_new(&mut document, strip, "k1", &slot) {
            document.devices.update(id.as_str(), |d| {
                d.name = name.into();
                d.power_feed = Some(feed);
                (d.rated_amps, d.rated_volts) = (Some(16.), Some(230.));
            });
        }
    }
    let mut join = |a: PortRef, b: PortRef| document.rack_cables.insert(RackCable::new(a, b, "#2563eb"));
    for i in 1..=6 {
        join(at("patch-01", &i.to_string()), at("access-01", &format!("Gi1/0/{i}")));
        join(at("patch-01", &(i + 8).to_string()), at("access-02", &format!("Gi1/0/{}", i + 8)));
    }
    join(at("access-01", "Te1/1/1"), at("leaf-01", "Twe1/0/1"));
    join(at("access-02", "Te1/1/1"), at("leaf-01", "Twe1/0/3"));
    join(at("leaf-01", "Hu1/0/49"), at("spine-01", "Hu1/0/1"));
    join(at("leaf-01", "Hu1/0/50"), at("spine-01", "Hu1/0/2"));
    join(at("fibre-01", "LC1"), at("leaf-01", "Twe1/0/21"));
    join(at("fibre-01", "LC2"), at("leaf-01", "Twe1/0/22"));
    join(at("fw-01", "port9"), at("leaf-01", "Twe1/0/30"));
    join(at("access-01", "Gi1/0/40"), at("fw-01", "port1"));
    for (a, b) in [("Twe1/0/40", 5), ("Twe1/0/41", 6)] {
        join(at("spine-01", "Hu1/0/3"), at("leaf-01", a));
        let _ = b;
    }
    // At the back.
    join(at("access-01", "Stack 1"), at("access-02", "Stack 2"));
    join(at("access-01", "Stack 2"), at("access-02", "Stack 1"));
    join(at("access-01", "Console"), at("leaf-01", "Console"));
    join(at("app-01", "Mgmt"), at("db-01", "Mgmt"));
    join(at("app-01", "nic1"), at("db-01", "nic1"));
    join(at("app-01", "USB 1"), at("ups-01", "USB 1"));
    let strips: Vec<(Id, Vec<Id>)> = document
        .devices
        .iter()
        .filter(|d| d.name.starts_with("PDU"))
        .map(|d| (d.id.clone(), d.interfaces.iter().map(|p| p.id.clone()).collect()))
        .collect();
    let mut free = [0usize; 2];
    for name in ["app-01", "db-01", "spine-01", "leaf-01"] {
        for (i, (strip, ports)) in strips.iter().enumerate() {
            let Some(outlet) = ports.get(free[i]).cloned() else { continue };
            free[i] += 1;
            let from = PortRef { device_id: strip.clone(), iface_id: outlet };
            document.rack_cables.insert(RackCable::new(from, at(name, &format!("PSU {}", i + 1)), "#262626"));
        }
    }
    document.devices.update("leaf-01", |d| {
        for port in &mut d.interfaces {
            if port.name == "Twe1/0/21" || port.name == "Twe1/0/22" {
                port.module = Some("10gbase-lr".into());
            }
        }
    });
    let all: Vec<Id> = document.rack_cables.ids().cloned().collect();
    fill_lengths(&mut document, LengthUnit::Metres);
    colour_by_kind(&mut document, &all, &usual_colours());
    document
}

/// The same with fewer cables, so that there are free ports to join.
fn few() -> Document {
    let mut document = kinds();
    document.rack_cables = Default::default();
    document
}

const SIZES: [(&str, f32, f32); 3] = [("", 1440., 900.), ("-mid", 1000., 700.), ("-small", 880., 600.)];

/// The switch of a shop, with what hangs on it by the notes of its ports.
fn shop() -> Document {
    let mut document = kinds();
    let set =
        [(1, 10, "Till 1"), (2, 10, "Till 2"), (3, 20, "Phone 3"), (4, 30, "Camera yard"), (5, 10, "Office")];
    let number = |p: &Interface| p.name.strip_prefix("Gi1/0/").and_then(|n| n.parse::<usize>().ok());
    document.devices.update("access-01", |d| {
        for port in &mut d.interfaces {
            let Some(n) = number(port) else { continue };
            let own = set.iter().find(|s| s.0 == n);
            port.vlan = Some(own.map_or(if n > 30 { 20 } else { 10 }, |s| s.1));
            port.notes = own.map(|s| s.2.into());
        }
    });
    let names = [(10, "Staff"), (20, "Voice"), (30, "Cameras")];
    document.vlans.extend(names.map(|(number, name)| nexmap_model::Vlan::new(number, name)));
    document
}

/// Puts the end of a cable from one port of the shop's switch in another, as a hand does.
fn move_end(this: &mut super::RackDesigner, from: usize, to: usize, cx: &mut Context<super::RackDesigner>) {
    this.show_single(true, cx);
    let [from, to] = [from, to].map(|n| at("access-01", &format!("Gi1/0/{n}")));
    this.pointer = this.port_point(&to).map(|p| this.window_point(p)).unwrap_or_default();
    if let Some((moving, _)) = this.plug_in(&from) {
        this.move_plug(&moving, to, cx);
    }
}

pub(super) fn shots() -> Vec<Shot> {
    let mut shots = Vec::new();
    let mut add = |name: &str, width: f32, height: f32, document: fn() -> Document, set: Set| {
        shots.extend(Shot::both(&format!("ports-{name}"), width, height, build(document, set)));
    };
    for (size, width, height) in SIZES {
        add(&format!("kinds{size}"), width, height, kinds, |this, _, cx| {
            this.show_single(true, cx);
            this.open_kinds(true, cx);
        });
        add(&format!("kinds-rear{size}"), width, height, kinds, |this, _, cx| {
            this.show_single(true, cx);
            this.show_side(Side::Rear, cx);
            this.open_kinds(true, cx);
        });
        add(&format!("schedule{size}"), width, height, kinds, |this, _, cx| {
            this.show_schedule(Some(super::Schedule::Cables), cx);
        });
        add(&format!("question{size}"), width, height, few, |this, _, cx| {
            this.show_single(true, cx);
            let (a, b) = (at("leaf-01", "Twe1/0/5"), at("access-01", "Gi1/0/5"));
            let spot = this.port_point(&b).map(|p| this.window_point(p)).unwrap_or_default();
            this.pointer = spot;
            this.connect(a, b, cx);
        });
    }
    // For the website: what 0.9.0 is about in one picture.
    add("work", 1440., 900., shop, |this, _, cx| {
        this.show_single(true, cx);
        this.every_rack = true;
        super::shots::with_an_earlier_version(this, cx);
        this.show_schedule(Some(super::Schedule::Materials), cx);
        move_end(this, 1, 3, cx);
    });
    for (size, width, height) in SIZES {
        add(&format!("used{size}"), width, height, shop, |this, _, cx| move_end(this, 1, 3, cx));
        add(&format!("vlan{size}"), width, height, shop, |this, _, cx| move_end(this, 3, 12, cx));
        add(&format!("vlans{size}"), width, height, shop, |this, window, cx| {
            move_end(this, 1, 3, cx);
            this.swap_cables(window, cx);
        });
    }
    add("vlan-later", 1440., 900., shop, |this, window, cx| {
        for (from, to) in [(3, 12), (4, 14), (5, 35)] {
            move_end(this, from, to, cx);
            this.drop_matter(window, cx);
        }
        this.tab = super::view::Tab::Checks;
    });
    add("checks", 1440., 900., kinds, |this, _, cx| {
        this.show_single(true, cx);
        this.tab = super::view::Tab::Checks;
    });
    add("materials", 1440., 900., kinds, |this, _, cx| {
        this.show_schedule(Some(super::Schedule::Materials), cx);
    });
    for (name, rear, width, height) in
        [("3d", false, 1440., 900.), ("3d-rear", true, 1440., 900.), ("3d-small", false, 880., 600.)]
    {
        let set: Set = match rear {
            true => |this, _, cx| {
                this.show_in_3d(true, cx);
                this.show_side(Side::Rear, cx);
                this.open_kinds(true, cx);
            },
            false => |this, _, cx| {
                this.show_in_3d(true, cx);
                this.open_kinds(true, cx);
            },
        };
        add(name, width, height, kinds, set);
    }
    add("close", 1440., 900., kinds, |this, _, cx| {
        this.show_single(true, cx);
        this.zoom(2.4, Some(nexmap_model::Point { x: 430., y: 200. }), cx);
    });
    add("close-rear", 1440., 900., kinds, |this, _, cx| {
        this.show_single(true, cx);
        this.show_side(Side::Rear, cx);
        this.zoom(2.6, Some(nexmap_model::Point { x: 430., y: 420. }), cx);
    });
    add("cable", 1440., 900., kinds, |this, _, cx| {
        this.show_single(true, cx);
        let cable = this.document().rack_cables.at(14).map(|c| c.id.clone());
        if let Some(cable) = cable {
            this.choose_cable(cable, cx);
        }
    });
    for (size, width, height) in SIZES {
        shots.extend(editor(&format!("parts{size}"), width, height, "db-01", |_, _, _| {}));
        shots.extend(editor(&format!("parts-chosen{size}"), width, height, "app-01", |this, _, cx| {
            this.choose_named("PSU 2", cx);
        }));
        shots.extend(editor(&format!("parts-port{size}"), width, height, "leaf-01", |this, _, cx| {
            this.choose_named("Twe1/0/21", cx);
        }));
    }
    shots.extend(editor("parts-block", 1440., 900., "access-01", |this, window, cx| {
        this.choose_named("Gi1/0/1", cx);
        let _ = window;
        this.up(cx);
    }));
    shots.extend(editor("parts-layouts", 1440., 900., "db-01", |this, _, cx| {
        this.show_offer(Offer::Layouts, cx);
    }));
    shots.extend(editor("parts-give", 1440., 900., "access-01", |this, _, cx| this.give_to_others(cx)));
    for ready in [
        "server-4u-4",
        "blade-10u",
        "tower",
        "ups",
        "isp-box",
        "9300-48P",
        "9336C-FX2",
        "R650",
        "FG-100F",
        "MX204",
        "pdu",
        "patch-24",
        "converter",
        "san",
        "nas",
        "router",
    ] {
        shots.extend(layout_shot(ready));
    }
    shots.extend(phone_shot());
    shots
}

fn editor(
    name: &str,
    width: f32,
    height: f32,
    device: &'static str,
    set: fn(&mut PartsEditor, &mut Window, &mut Context<PartsEditor>),
) -> [Shot; 2] {
    Shot::both(&format!("ports-{name}"), width, height, move |window, cx| {
        cx.set_reduce_motion(true);
        let session = cx.new(|_| Session::new(kinds()));
        let view = cx.new(|cx| PartsEditor::new(session, device.into(), window, cx));
        view.update(cx, |this, cx| set(this, window, cx));
        view.into()
    })
}

/// What stands on a desk, in the editor.
fn phone_shot() -> [Shot; 2] {
    Shot::both("ports-phone", 1440., 900., |window, cx| {
        cx.set_reduce_motion(true);
        let session = cx.new(|_| Session::new(super::shots::with_a_phone()));
        cx.new(|cx| PartsEditor::new(session, "phone".into(), window, cx)).into()
    })
}

/// A device that is just this layout, in the editor.
fn layout_shot(key: &'static str) -> [Shot; 2] {
    Shot::both(&format!("ports-layout-{key}"), 1440., 900., move |window, cx| {
        cx.set_reduce_motion(true);
        let mut document = Document::new("Layouts");
        built(&mut document, key, "unit-01", 1);
        let session = cx.new(|_| Session::new(document));
        cx.new(|cx| PartsEditor::new(session, "unit-01".into(), window, cx)).into()
    })
}

/// A small network whose links are of several kinds, and one of them takes a module.
pub fn diagram() -> Document {
    let mut document = Document::new("Harbour House");
    for (key, name, x, y) in [
        ("firewall", "fw-01", 380., 40.),
        ("spine", "spine-01", 380., 200.),
        ("leaf", "leaf-01", 180., 370.),
        ("leaf", "leaf-02", 580., 370.),
        ("server-1u-2", "app-01", 60., 540.),
        ("server-2u-2", "db-01", 300., 540.),
        ("stack-48", "access-01", 560., 540.),
        ("nas", "backup-01", 760., 540.),
    ] {
        built(&mut document, key, name, 1);
        document.devices.update(name, |d| {
            (d.x, d.y) = (x, y);
            (d.rack_id, d.ru, d.mount) = (None, None, None);
        });
    }
    let layer = document.layers.at(0).map(|l| l.id.clone()).unwrap_or_default();
    let mut join = |id: &str, a: (&str, &str), b: (&str, &str), kind: Option<&str>| {
        let port = |(device, port): (&str, &str)| Some(Id::from(format!("{device}:{port}").as_str()));
        document.links.insert(nexmap_model::Link {
            id: id.into(),
            source_iface_id: port(a).filter(|_| kind.is_none()),
            target_iface_id: port(b).filter(|_| kind.is_none()),
            link_type: kind.map(Into::into),
            ..nexmap_model::Link::new(a.0.into(), b.0.into(), layer.clone())
        });
    };
    join("up", ("fw-01", ""), ("spine-01", ""), Some("Single-mode fibre"));
    join("one", ("spine-01", "Hu1/0/1"), ("leaf-01", "Hu1/0/49"), None);
    join("two", ("spine-01", "Hu1/0/2"), ("leaf-02", "Hu1/0/49"), None);
    join("peer", ("leaf-01", ""), ("leaf-02", ""), Some("AOC"));
    join("app", ("leaf-01", ""), ("app-01", ""), Some("Cat 6A"));
    join("db", ("leaf-01", ""), ("db-01", ""), Some("Cat 6A"));
    join("asks", ("leaf-02", "Twe1/0/4"), ("access-01", "Gi1/0/1"), None);
    join("nas", ("leaf-02", ""), ("backup-01", ""), Some("DAC"));
    document
}
