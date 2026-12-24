use gpui_kit::{App, AppContext as _, Context, Window};
use nexmap_engine::rules::{BuiltIn, make_rule};
use nexmap_model::{
    Anchor, Arrow, CanvasObject, CustomRule, Device, DeviceType, Document, Id, LineStyle, Link,
    ObjectContent, Point, Rect, Routing, RuleKind, ShapeKind, Vlan,
};
use nexmap_plan::{colour::ColourBy, templates};

use super::{Canvas, Event, Plane, Session, Tab, Workbench, review::Ask};
use crate::frames::Shot;

/// A picture of the whole editor, set up by `prepare`.
fn bench(
    name: &str,
    size: (f32, f32),
    document: fn() -> Document,
    prepare: fn(&mut Workbench, &mut Window, &mut Context<Workbench>),
) -> [Shot; 2] {
    Shot::both(&format!("editor-{name}"), size.0, size.1, move |window: &mut Window, cx: &mut App| {
        // A picture shows where things end up, not where they are on the way.
        cx.set_reduce_motion(true);
        let session = cx.new(|_| Session::new(document()));
        let bench = cx.new(|cx| Workbench::new(session, window, cx));
        bench.update(cx, |bench, cx| prepare(bench, window, cx));
        bench.into()
    })
}

const FULL: (f32, f32) = (1440., 900.);
const SMALL: (f32, f32) = (880., 600.);

pub fn shots() -> Vec<Shot> {
    let mut shots: Vec<Shot> = Vec::new();
    shots.extend(bench("frame", FULL, || template("small-office"), |_, _, _| {}));
    shots.extend(bench("frame-small", SMALL, || template("small-office"), |_, _, _| {}));
    shots.extend(bench("empty", FULL, || Document::new("Untitled"), |_, _, _| {}));
    shots.extend(bench("device", FULL, || template("small-office"), |b, _, cx| select(b, 1, cx)));
    shots.extend(bench("several", FULL, || template("redundant-office"), |b, _, cx| select(b, 6, cx)));
    shots.extend(bench("link", FULL, links, |b, _, cx| {
        b.session().update(cx, |s, cx| s.select([Id::from("trunk")].into(), false, cx));
    }));
    shots.extend(bench("notes", FULL, notes, |b, _, cx| {
        b.session().update(cx, |s, cx| s.select([Id::from("note")].into(), false, cx));
    }));
    for (name, tab) in [
        ("inventory", Tab::Inventory),
        ("links", Tab::Links),
        ("ip-plan", Tab::IpPlan),
        ("vlans", Tab::Vlans),
        ("health", Tab::Health),
        ("text", Tab::Text),
    ] {
        shots.extend(tabbed(name, FULL, || template("redundant-office"), tab, |_, _, _| {}));
    }
    shots.extend(tabbed("checks", FULL, untidy, Tab::Checks, |_, _, _| {}));
    shots.extend(tabbed("checks-small", SMALL, untidy, Tab::Checks, |_, _, _| {}));
    shots.extend(tabbed("rules", FULL, ruled, Tab::Rules, |_, _, _| {}));
    shots.extend(tabbed("rules-small", SMALL, ruled, Tab::Rules, |_, _, _| {}));
    // The badges, and what the inspector says about the core switch.
    shots.extend(tabbed("rules-stakes", FULL, promised, Tab::Rules, |b, _, cx| {
        b.session().update(cx, |s, cx| s.select([Id::from("CORE-1")].into(), false, cx));
    }));
    for (name, size) in [("rules-fix", FULL), ("rules-fix-small", SMALL)] {
        shots.extend(tabbed(name, size, promised, Tab::Rules, |b, _, cx| {
            b.session().update(cx, |_, cx| cx.emit(Event::Propose(Ask::AllRules)));
        }));
    }
    shots.extend(tabbed("rules-cut", FULL, promised, Tab::Rules, |b, _, cx| {
        let ask = Ask::Device { rule: "apart".into(), device: "Guest Wi-Fi".into() };
        b.session().update(cx, |_, cx| cx.emit(Event::Propose(ask)));
    }));
    shots.extend(bench("rules-delete", FULL, promised, |b, _, cx| {
        b.session().update(cx, |s, cx| {
            s.select([Id::from("CORE-1"), Id::from("CORE-2")].into(), false, cx);
            cx.emit(Event::Propose(Ask::Delete));
        });
    }));
    shots.extend(bench("rules-refused", FULL, promised, |b, _, cx| {
        b.session().update(cx, |s, cx| {
            s.edit("Rename", cx, |d| {
                d.devices.update("CORE-1", |d| d.name = "Old core".into());
            })
        });
    }));
    shots.extend(tabbed("checks-fix", FULL, untidy, Tab::Checks, |b, _, cx| {
        b.session().update(cx, |_, cx| cx.emit(Event::Propose(Ask::Safe)));
    }));
    shots.extend(bench("detours", FULL, crossed, |b, _, cx| {
        b.session().update(cx, |s, cx| s.route_around(cx));
    }));
    shots.extend(tabbed(
        "path",
        FULL,
        || template("redundant-office"),
        Tab::Path,
        |b, _, cx| {
            b.session().update(cx, |s, cx| {
                let ends = ["PC-1", "File server"];
                let ids = s.document().devices.iter().filter(|d| ends.contains(&d.name.as_str()));
                let ids = ids.map(|d| d.id.clone()).collect();
                s.select(ids, false, cx);
            });
            b.panel().clone().update(cx, |p, cx| p.path_from_selection(cx));
            b.session().update(cx, |s, cx| s.select(Default::default(), false, cx));
        },
    ));
    shots.extend(bench(
        "compare",
        FULL,
        || template("small-office"),
        |b, _, cx| {
            let before = b.session().read(cx).document().clone();
            b.session().update(cx, |s, cx| {
                s.edit("Change", cx, |d| {
                    let ids: Vec<Id> = d.devices.ids().cloned().collect();
                    d.devices.update(ids[1].as_str(), |d| d.management_ip = Some("10.10.99.254".into()));
                    d.devices.update(ids[3].as_str(), |d| d.name = "Reception".into());
                    d.remove_devices(&[ids[5].clone()].into());
                });
                let id = s.document().devices.at(2).map(|d| d.id.clone());
                if let Some(id) = id {
                    s.add_twin(&id, cx);
                }
                s.select(Default::default(), false, cx);
            });
            b.compare_with("version 3", before, cx);
        },
    ));
    shots.extend(bench(
        "colour",
        FULL,
        || template("redundant-office"),
        |b, _, cx| {
            b.colour_by(Some(ColourBy::Vlan), cx);
        },
    ));
    shots.extend(bench(
        "stress",
        FULL,
        || template("small-office"),
        |b, _, cx| {
            let switch = b.session().read(cx).document().devices.at(2).map(|d| d.id.clone());
            b.canvas().clone().update(cx, |c, cx| {
                c.start_stress_test(cx);
                if let Some(id) = switch {
                    c.toggle_failure(&id, cx);
                }
                c.settle();
            });
        },
    ));
    shots.extend(bench(
        "iso",
        FULL,
        || template("campus"),
        |b, _, cx| {
            b.canvas().clone().update(cx, |c, cx| c.set_plane(Plane::Iso, cx));
        },
    ));
    shots.extend(bench(
        "blueprint",
        FULL,
        || template("campus"),
        |b, _, cx| {
            b.canvas().clone().update(cx, |c, cx| c.set_blueprint(true, cx));
        },
    ));
    shots.extend(bench(
        "calculator",
        FULL,
        || template("small-office"),
        |b, _, cx| {
            b.panel().clone().update(cx, |p, cx| p.open_calculator(cx));
        },
    ));
    shots.extend(bench(
        "menu",
        FULL,
        || template("small-office"),
        |b, window, cx| {
            select(b, 3, cx);
            b.canvas().clone().update(cx, |c, cx| c.open_menu(Point { x: 700., y: 150. }, window, cx));
        },
    ));
    shots.extend(bench("find", FULL, || template("small-office"), |b, window, cx| b.find(window, cx)));
    shots.extend(bench(
        "add",
        FULL,
        || template("small-office"),
        |b, window, cx| {
            b.canvas().clone().update(cx, |c, cx| c.open_add(Point { x: 800., y: 250. }, window, cx));
        },
    ));
    shots.extend(bench("rename", FULL, notes, |b, window, cx| {
        b.views_open = true;
        b.canvas().clone().update(cx, |c, cx| c.edit_text(&"note".into(), window, cx));
    }));
    shots.extend(bench("5000", FULL, large, |_, _, _| {}));
    shots.extend(tabbed("5000-panel", FULL, large, Tab::Inventory, |_, _, _| {}));
    for t in templates::TEMPLATES {
        let key = t.key;
        shots.extend(Shot::both(&format!("editor-template-{key}"), 1200., 800., move |_, cx| {
            let session = cx.new(|_| Session::new(template(key)));
            cx.new(|cx| Canvas::new(session, cx)).into()
        }));
    }
    shots
}

fn tabbed(
    name: &str,
    size: (f32, f32),
    document: fn() -> Document,
    tab: Tab,
    prepare: fn(&mut Workbench, &mut Window, &mut Context<Workbench>),
) -> [Shot; 2] {
    Shot::both(&format!("editor-{name}"), size.0, size.1, move |window: &mut Window, cx: &mut App| {
        // A picture shows where things end up, not where they are on the way.
        cx.set_reduce_motion(true);
        let session = cx.new(|_| Session::new(document()));
        let bench = cx.new(|cx| Workbench::new(session, window, cx));
        bench.update(cx, |bench, cx| {
            bench.open_tab(tab, cx);
            prepare(bench, window, cx);
        });
        bench.into()
    })
}

/// Every way to draw a link.
fn links() -> Document {
    let mut document = Document::new("Links");
    let Some(layer) = document.layers.at(0).map(|l| l.id.clone()) else { return document };
    for (number, name, colour) in [
        (10, "Staff", "#2a6fd6"),
        (20, "Voice", "#dd9000"),
        (30, "Guests", "#00916a"),
        (40, "Cameras", "#c86fa6"),
    ] {
        document.vlans.insert(Vlan { color: Some(colour.into()), ..Vlan::new(number, name) });
    }
    let mut add = |id: &str, kind: DeviceType, x: f64, y: f64| {
        let device = Device::new(kind, x, y, layer.clone());
        document.devices.insert(Device { id: id.into(), name: id.into(), ..device });
    };
    add("Core", DeviceType::Switch, 300., 0.);
    add("Edge", DeviceType::Switch, 300., 260.);
    add("Router", DeviceType::Router, 0., 0.);
    add("Server", DeviceType::Server, 620., 120.);
    add("Archive", DeviceType::Storage, 620., 330.);
    add("Branch", DeviceType::Firewall, 0., 330.);
    let mut link = |from: &str, to: &str, change: fn(&mut Link)| {
        let mut link = Link::new(from.into(), to.into(), layer.clone());
        change(&mut link);
        document.links.insert(link);
    };
    link("Core", "Edge", |l| {
        l.id = "trunk".into();
        l.vlan = Some("10, 20, 30, 40".into());
        l.split_vlans = Some(true);
        l.name = Some("Trunk to the edge".into());
        l.arrow = Some(Arrow::None);
        l.source_interface = Some("Te1/1".into());
        l.target_interface = Some("Te1/49".into());
    });
    link("Router", "Core", |l| l.bandwidth = Some("10G".into()));
    link("Router", "Core", |l| {
        l.bandwidth = Some("1G".into());
        l.style = Some(LineStyle::Dashed);
        l.arrow = Some(Arrow::Both);
    });
    link("Core", "Server", |l| {
        l.routing = Some(Routing::Orthogonal);
        l.name = Some("Right-angled".into());
        l.color = Some("#00916a".into());
        l.width = Some(3.);
    });
    link("Edge", "Archive", |l| {
        l.routing = Some(Routing::Curved);
        l.name = Some("Curved".into());
        l.color = Some("#c03a1e".into());
    });
    link("Router", "Branch", |l| {
        l.name = Some("Bent by hand".into());
        l.waypoints = Some(vec![Point { x: -90., y: 120. }, Point { x: -90., y: 260. }]);
    });
    document
}

/// Notes, zones and a grouped area.
fn notes() -> Document {
    let mut document = template("small-office");
    let Some(layer) = document.layers.at(0).map(|l| l.id.clone()) else { return document };
    let at = |d: &Document, name: &str| {
        d.devices.iter().find(|d| d.name == name).map(|d| (d.id.clone(), d.bounds().center()))
    };
    if let Some((id, c)) = at(&document, "SW-1") {
        let mut note = CanvasObject::text(c.x + 170., c.y - 150., "", layer.clone());
        note.id = "note".into();
        (note.width, note.height) = (230., 90.);
        if let ObjectContent::Text { blocks, anchor, font_size, .. } = &mut note.content {
            *blocks = super::notes::from_plain(
                "Replace in spring",
                "Out of support in March.\n- Order the new switch\n- Move the uplink first",
            );
            *anchor = Some(Anchor::Device { id });
            *font_size = Some(13.);
        }
        document.objects.insert(note);
    }
    if let (Some((_, a)), Some((_, b))) = (at(&document, "PC-1"), at(&document, "Printer")) {
        let area = Rect { x: a.x - 80., y: a.y - 70., width: b.x - a.x + 160., height: 170. };
        let mut zone = CanvasObject::shape(area, ShapeKind::Rect, layer);
        zone.content = ObjectContent::Shape {
            shape: ShapeKind::Rect,
            label: Some("Front office".into()),
            fill: Some("#dd900014".into()),
            stroke: Some("#dd9000".into()),
        };
        document.objects.insert(zone);
    }
    document
}

/// A design with something of every kind to put right.
fn untidy() -> Document {
    let mut document = template("small-office");
    let ids: Vec<Id> = document.devices.ids().cloned().collect();
    let address = document.devices.at(3).and_then(|d| d.management_ip.clone());
    let mut change = |i: usize, edit: &dyn Fn(&mut Device)| {
        if let Some(id) = ids.get(i) {
            document.devices.update(id.as_str(), edit);
        }
    };
    change(4, &|d| d.management_ip = address.clone());
    change(5, &|d| d.name = String::new());
    change(6, &|d| d.name = "PC-1".into());
    change(7, &|d| d.management_ip = Some("192.0.2.40".into()));
    let subnet = document.subnets.ids().next().cloned();
    if let Some(id) = subnet {
        document.subnets.update(id.as_str(), |s| s.gateway = None);
    }
    let vlan = document.vlans.at(0).map(|v| v.vlan_id).unwrap_or(10);
    document.vlans.insert(Vlan::new(vlan, "Copy"));
    document
}

fn ruled() -> Document {
    let mut document = template("small-office");
    document.invariants =
        BuiltIn::ALL.iter().map(|r| r.id().to_owned()).filter(|r| r != "gateways").collect();
    document.custom_rules.insert(make_rule(RuleKind::Count, "firewall", "", 2));
    document.custom_rules.insert(make_rule(RuleKind::Naming, "switch", "SW-#", 0));
    document.enforced_rules = Some(vec![BuiltIn::EveryDeviceNamed.id().to_owned()]);
    document
}

/// Rules that are kept, broken and enforced, and devices that hold them up.
fn promised() -> Document {
    let mut document = Document::new("Head office");
    let Some(layer) = document.layers.at(0).map(|l| l.id.clone()) else { return document };
    for (id, kind, role, x, y) in [
        ("Provider", DeviceType::Isp, "", 330., -160.),
        ("FW-1", DeviceType::Firewall, "", 330., 0.),
        ("CORE-1", DeviceType::Switch, "core", 180., 150.),
        ("CORE-2", DeviceType::Switch, "core", 480., 150.),
        ("Floor 1", DeviceType::Switch, "access", 0., 310.),
        ("ACC-2", DeviceType::Switch, "access", 220., 310.),
        ("ACC-3", DeviceType::Switch, "access", 440., 310.),
        ("Payroll", DeviceType::Server, "internal", 660., 310.),
        ("Guest Wi-Fi", DeviceType::AccessPoint, "guest", 440., 470.),
    ] {
        let device = Device::new(kind, x, y, layer.clone());
        let role = (!role.is_empty()).then(|| role.to_owned());
        document.devices.insert(Device { id: id.into(), name: id.into(), role, ..device });
    }
    for (a, b) in [
        ("Provider", "FW-1"),
        ("FW-1", "CORE-1"),
        ("FW-1", "CORE-2"),
        ("Floor 1", "CORE-1"),
        ("ACC-2", "CORE-1"),
        ("ACC-2", "CORE-2"),
        ("ACC-3", "CORE-2"),
        ("ACC-3", "CORE-1"),
        ("Payroll", "CORE-2"),
        ("Guest Wi-Fi", "ACC-3"),
    ] {
        document.links.insert(Link::new(a.into(), b.into(), layer.clone()));
    }
    for (id, rule) in [
        ("cores", make_rule(RuleKind::Count, "core", "", 2)),
        ("cored", make_rule(RuleKind::Naming, "core", "CORE-#", 0)),
        ("wired", make_rule(RuleKind::Connectivity, "access", "core", 2)),
        ("named", make_rule(RuleKind::Naming, "access", "ACC-#", 0)),
        ("walls", make_rule(RuleKind::Count, "firewall", "", 2)),
        ("apart", make_rule(RuleKind::Isolation, "guest", "internal", 0)),
    ] {
        document.custom_rules.insert(CustomRule { id: id.into(), ..rule });
    }
    document.enforced_rules = Some(vec!["cores".into(), "cored".into()]);
    document
}

/// Links that run through devices they do not join.
fn crossed() -> Document {
    let mut document = Document::new("Crossed");
    let Some(layer) = document.layers.at(0).map(|l| l.id.clone()) else { return document };
    for i in 0..12 {
        let (x, y) = (f64::from(i % 4) * 190., f64::from(i / 4) * 170.);
        let device = Device::new(DeviceType::Switch, x, y, layer.clone());
        let name = format!("SW-{}", i + 1);
        document.devices.insert(Device { id: name.as_str().into(), name, ..device });
    }
    for (a, b, routing) in [
        ("SW-1", "SW-4", Routing::Straight),
        ("SW-1", "SW-11", Routing::Straight),
        ("SW-5", "SW-8", Routing::Orthogonal),
        ("SW-2", "SW-10", Routing::Orthogonal),
        ("SW-9", "SW-12", Routing::Straight),
        ("SW-3", "SW-4", Routing::Straight),
    ] {
        let link = Link::new(a.into(), b.into(), layer.clone());
        document.links.insert(Link { routing: Some(routing), ..link });
    }
    document
}

fn select(bench: &Workbench, count: usize, cx: &mut App) {
    bench.session().update(cx, |session, cx| {
        let ids = session.document().devices.ids().skip(1).take(count).cloned().collect();
        session.select(ids, false, cx);
    });
}

fn template(key: &str) -> Document {
    templates::build(key).unwrap_or_else(|| Document::new("No such template"))
}

/// A design at the size the app promises to stay smooth at.
fn large() -> Document {
    let mut document = Document::new("Large");
    let Some(layer) = document.layers.at(0).map(|l| l.id.clone()) else { return document };
    let id = |i: usize| Id::from(format!("d{i}"));
    for i in 0..5000 {
        // Not quite in rows, as people draw, so that lines run at every angle.
        let (dx, dy) = ((i * 37 % 41) as f64, (i * 53 % 31) as f64);
        let (x, y) = ((i % 100) as f64 * 130. + dx, (i / 100) as f64 * 110. + dy);
        let device = Device::new(DeviceType::ALL[i % 34].clone(), x, y, layer.clone());
        document.devices.insert(Device { id: id(i), ..device });
    }
    for i in 0..10_000 {
        let (from, step) = (i % 4900, if i < 4900 { 1 } else { 100 });
        document.links.insert(Link::new(id(from), id(from + step), layer.clone()));
    }
    document
}
