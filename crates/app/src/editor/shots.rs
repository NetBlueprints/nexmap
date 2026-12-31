use gpui_kit::{App, AppContext as _, Context, Window};
use nexmap_engine::rules::{BuiltIn, make_rule};
use nexmap_model::{
    Anchor, Arrow, Block, CanvasObject, CustomRule, Device, DeviceType, Document, Face, Id, Interface,
    LineStyle, Link, Location, LocationKind, Mark, ObjectContent, Point, PortRef, Rack, RackCable, Rect,
    Routing, RuleKind, ShapeKind, Span, Subnet, Vlan,
};
use nexmap_plan::{
    colour::ColourBy,
    practice,
    sites::{self, Level},
    templates,
};

use super::{Canvas, Event, Plane, Session, Tab, Workbench, review::Ask, spots::Spot};
use crate::{
    frames::Shot,
    watch::{Watcher, Wish},
};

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

/// The sizes that what is new at sites has to look right at.
const SIZES: [(&str, (f32, f32)); 3] = [("", FULL), ("-middle", (1000., 700.)), ("-small", SMALL)];

/// Ten sites, each by itself.
fn sites_tidy() -> Document {
    let mixed = sites::example::enterprise();
    let plan = sites::Plan { level: Level::Site, zones: true };
    let tidy = sites::arrange(&mixed, plan, super::scene::covers, || true).map(|a| a.document);
    let mut document = tidy.unwrap_or(mixed);
    // Something to find in two of them.
    document.devices.update("rs-app2", |d| d.management_ip = Some("10.2.0.4".into()));
    document.devices.update("b4-cam", |d| d.management_ip = Some("10.60.0.8".into()));
    document
}

fn many_sites() -> Document {
    sites::example::many(50, 100)
}

fn many_tidy() -> Document {
    let mixed = many_sites();
    let plan = sites::Plan { level: Level::Site, zones: true };
    sites::arrange(&mixed, plan, super::scene::covers, || true).map_or(mixed, |a| a.document)
}

fn focus_on(bench: &mut Workbench, name: &'static str, cx: &mut Context<Workbench>) {
    // The canvas listens from the next turn on.
    let session = bench.session().clone();
    cx.defer(move |cx| {
        session.update(cx, |session, cx| {
            let split = sites::split(session.document(), Level::Site);
            if let Some(group) = split.groups.iter().find(|g| g.name == name) {
                session.focus_on(&split, Level::Site, &group.key, cx);
            }
        });
    });
}

/// A design by site, gear that belongs in the rack, and the example with a mistake.
fn site_shots(shots: &mut Vec<Shot>) {
    for (small, size) in SIZES {
        let name = |name: &str| format!("{name}{small}");
        shots.extend(bench(&name("sites-mixed"), size, sites::example::enterprise, |_, _, _| {}));
        shots.extend(bench(&name("sites-tidy"), size, sites_tidy, |_, _, _| {}));
        shots.extend(bench(&name("sites-overview"), size, sites_tidy, |b, window, cx| {
            b.toggle_overview(window, cx);
        }));
        shots.extend(bench(&name("sites-one"), size, sites_tidy, |b, _, cx| focus_on(b, "Dunmoor", cx)));
        shots.extend(bench(&name("sites-ask"), size, sites::example::enterprise, |b, window, cx| {
            b.ask_how_to_tidy(window, cx);
        }));
        shots.extend(bench(&name("belongs"), size, racked, |b, _, cx| {
            b.session().update(cx, |s, cx| {
                s.select([Id::from("rack-0-UPS")].into(), false, cx);
                s.hide_rack_gear(true, cx);
            });
        }));
        shots.extend(bench(&name("lesson"), size, practice::design, |b, window, cx| {
            b.start_lesson(window, cx)
        }));
        shots.extend(tabbed(&name("lesson-found"), size, practice::design, Tab::Checks, |b, window, cx| {
            b.start_lesson(window, cx);
        }));
        shots.extend(tabbed(&name("lesson-fix"), size, practice::design, Tab::Checks, |b, window, cx| {
            b.start_lesson(window, cx);
            b.next_in_lesson(window, cx);
        }));
        shots.extend(bench(&name("lesson-done"), size, practice::design, |b, window, cx| {
            b.start_lesson(window, cx);
            b.session().update(cx, |s, cx| {
                let id = practice::device(s.document());
                s.edit("Address", cx, |d| {
                    if let Some(id) = id {
                        d.devices.update(id.as_str(), |d| d.management_ip = Some(practice::RIGHT.into()));
                    }
                });
            });
        }));
    }
    // Added one after another without a place of their own, as with clicks in the library.
    shots.extend(bench(
        "adding",
        FULL,
        || template("home"),
        |b, _, cx| {
            let canvas = b.canvas().clone();
            cx.spawn(async move |_, cx| {
                // The room on the canvas is known once it has been drawn.
                cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
                canvas.update(cx, |canvas, cx| {
                    for _ in 0..5 {
                        canvas.add_device(DeviceType::Server, None, cx);
                    }
                });
            })
            .detach();
        },
    ));
    shots.extend(bench("sites-many", FULL, many_sites, |b, window, cx| b.toggle_overview(window, cx)));
    shots.extend(bench("sites-many-drawn", FULL, many_tidy, |_, _, _| {}));
    shots.extend(bench("sites-many-one", FULL, many_tidy, |b, _, cx| focus_on(b, "Site 7", cx)));
    shots.extend(bench(
        "sites-none",
        FULL,
        || template("small-office"),
        |b, window, cx| {
            b.toggle_overview(window, cx);
        },
    ));
}

/// The ten sites with the gear of one rack on the diagram.
fn racked() -> Document {
    let mut document = sites_tidy();
    let ids: Vec<Id> = document.devices.iter().filter(|d| d.is_parked()).map(|d| d.id.clone()).collect();
    for (i, id) in ids.iter().take(15).enumerate() {
        document.devices.update(id.as_str(), |d| {
            (d.x, d.y) = (-900. + (i % 3) as f64 * 160., (i / 3) as f64 * 160.);
        });
    }
    document
}

pub fn shots() -> Vec<Shot> {
    let mut shots: Vec<Shot> = Vec::new();
    site_shots(&mut shots);
    shots.extend(bench("frame", FULL, || template("small-office"), |_, _, _| {}));
    shots.extend(bench("frame-small", SMALL, || template("small-office"), |_, _, _| {}));
    shots.extend(bench("first-both", (1240., 780.), first_of_both, |_, _, _| {}));
    shots.extend(tabbed("first-health", (1240., 780.), first_of_both, Tab::Health, |_, _, _| {}));
    shots.extend(bench("empty", FULL, || Document::new("Untitled"), |_, _, _| {}));
    shots.extend(bench("picture-locked", FULL, over_a_picture, |_, _, _| {}));
    shots.extend(bench("machine", (1300., 1500.), noted, |b, _, cx| {
        let id =
            b.session().read(cx).document().devices.iter().find(|d| d.name == "ridge").map(|d| d.id.clone());
        b.session().update(cx, |s, cx| s.select(id.into_iter().collect(), false, cx));
    }));
    shots.extend(bench("device", FULL, || template("small-office"), |b, _, cx| select(b, 1, cx)));
    shots.extend(bench("looks", FULL, looks, |b, _, cx| {
        b.session().update(cx, |s, cx| s.select([Id::from("camera/dome")].into(), false, cx));
    }));
    shots.extend(bench("looks-small", SMALL, looks, |b, window, cx| {
        b.show_looks(DeviceType::Switch, window, cx)
    }));
    shots.extend(bench("looks-iso", FULL, looks, |b, _, cx| {
        b.canvas().clone().update(cx, |c, cx| c.set_plane(Plane::Iso, cx));
    }));
    shots.extend(bench("looks-blueprint", FULL, looks, |b, _, cx| {
        b.canvas().clone().update(cx, |c, cx| c.set_blueprint(true, cx));
    }));
    shots.extend(bench(
        "library-open",
        FULL,
        || template("small-office"),
        |b, window, cx| {
            select(b, 2, cx);
            b.show_looks(DeviceType::Switch, window, cx);
        },
    ));
    shots.extend(bench(
        "library-search",
        FULL,
        || template("small-office"),
        |b, window, cx| {
            b.search_library("dome", window, cx);
        },
    ));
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
    for (name, size) in [("what-helps", FULL), ("what-helps-small", SMALL)] {
        shots.extend(tabbed(name, size, crate::helps::sample, Tab::Health, |b, window, cx| {
            b.ask_what_helps(window, cx);
        }));
    }
    // The second line, and a task that was made of the last one.
    let second: fn(&mut Workbench, &mut Window, &mut Context<Workbench>) = |b, window, cx| {
        b.ask_what_helps(window, cx);
        let helps = b.panel().read(cx).helps.clone();
        // What is chosen comes after the answer.
        cx.spawn(async move |_, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(200)).await;
            helps.update(cx, |helps, cx| {
                helps.make_task(2, cx);
                helps.choose(1, cx);
            });
        })
        .detach();
    };
    shots.extend(tabbed("what-helps-link", FULL, crate::helps::sample, Tab::Health, second));
    shots.extend(tabbed("what-helps-iso", FULL, crate::helps::sample, Tab::Health, |b, window, cx| {
        b.canvas().clone().update(cx, |c, cx| c.set_plane(Plane::Iso, cx));
        b.ask_what_helps(window, cx);
    }));
    shots.extend(tabbed("what-helps-blueprint", FULL, crate::helps::sample, Tab::Health, |b, window, cx| {
        b.canvas().clone().update(cx, |c, cx| c.set_blueprint(true, cx));
        b.ask_what_helps(window, cx);
    }));
    shots.extend(tabbed(
        "what-helps-home",
        FULL,
        || template("home"),
        Tab::Health,
        |b, window, cx| {
            b.ask_what_helps(window, cx);
        },
    ));
    shots.extend(tabbed("checks", FULL, untidy, Tab::Checks, |b, _, cx| with_tasks(b, &[0, 2], cx)));
    shots.extend(tabbed("checks-small", SMALL, untidy, Tab::Checks, |b, _, cx| with_tasks(b, &[0, 2], cx)));
    shots.extend(tabbed("rules", FULL, ruled, Tab::Rules, |b, _, cx| with_tasks(b, &[], cx)));
    shots.extend(tabbed("rules-small", SMALL, ruled, Tab::Rules, |b, _, cx| with_tasks(b, &[], cx)));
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
        "compare-prices",
        FULL,
        || template("small-office"),
        |b, _, cx| {
            let before = b.session().read(cx).document().clone();
            b.session().update(cx, |s, cx| {
                s.edit("Change", cx, |d| {
                    let ids: Vec<Id> = d.devices.ids().take(2).cloned().collect();
                    for id in &ids {
                        d.devices.update(id.as_str(), |d| d.price_usd = Some(640.));
                    }
                });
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
    shots.extend(bench("colour-cable", FULL, crate::rack::diagram_of_kinds, |b, _, cx| {
        b.colour_by(Some(ColourBy::Cable), cx);
    }));
    shots.extend(bench("link-between", FULL, crate::rack::diagram_of_kinds, |b, _, cx| {
        b.session().update(cx, |s, cx| s.select([Id::from("asks")].into(), false, cx));
    }));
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
                c.settle(cx);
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
    shots.extend(bench("write", FULL, notes, |b, window, cx| {
        b.canvas().clone().update(cx, |c, cx| c.edit_text(&"note".into(), window, cx));
    }));
    shots.extend(bench("write-small", SMALL, notes, |b, window, cx| {
        b.canvas().clone().update(cx, |c, cx| c.edit_text(&"note".into(), window, cx));
    }));
    shots.extend(bench("zone-iso", FULL, notes, |b, _, cx| {
        b.canvas().clone().update(cx, |c, cx| c.set_plane(Plane::Iso, cx));
        let zone = b.session().read(cx).document().objects.at(1).map(|o| o.id.clone());
        b.session().update(cx, |s, cx| s.select(zone.into_iter().collect(), false, cx));
    }));
    shots.extend(tabbed("places", FULL, housed, Tab::Places, choose_room));
    shots.extend(tabbed("places-small", SMALL, housed, Tab::Places, choose_room));
    shots.extend(tabbed("places-empty", FULL, || template("small-office"), Tab::Places, |_, _, _| {}));
    shots.extend(tabbed("racks", FULL, housed, Tab::Racks, |_, _, _| {}));
    shots.extend(tabbed("racks-small", SMALL, housed, Tab::Racks, |_, _, _| {}));
    for (name, size) in [("port", (1440., 1300.)), ("port-small", SMALL)] {
        shots.extend(bench(name, size, housed, |b, _, cx| {
            b.session().update(cx, |s, cx| s.select([Id::from("SW01")].into(), false, cx));
            // Selecting closes what was open, so the port is opened a moment later.
            let inspector = b.inspector().clone();
            cx.defer(move |cx| inspector.update(cx, |i, cx| i.point_out(Spot::Port("gi13".into()), cx)));
        }));
    }
    shots.extend(bench("description", (1440., 1300.), housed, |b, _, cx| {
        b.session().update(cx, |s, cx| s.select([Id::from("PP1")].into(), false, cx));
    }));
    fn choose(b: &mut Workbench, id: &str, cx: &mut Context<Workbench>) {
        b.session().update(cx, |s, cx| s.select([Id::from(id)].into(), false, cx));
    }
    shots.extend(bench("link-in-use", FULL, panelled, |b, _, cx| choose(b, "in-use", cx)));
    shots.extend(bench("link-on-to", FULL, panelled, |b, _, cx| choose(b, "on-to", cx)));
    shots.extend(bench("link-on-to-small", SMALL, panelled, |b, _, cx| choose(b, "on-to", cx)));
    shots.extend(bench("5000", FULL, large, |_, _, _| {}));
    shots.extend(tabbed("5000-panel", FULL, large, Tab::Inventory, |_, _, _| {}));
    let scattered = || {
        let mut document = large();
        for i in 0..300 {
            document.locations.insert(Location::new(format!("Site {i}"), LocationKind::Site));
        }
        let ids: Vec<Id> = document.devices.ids().cloned().collect();
        for (i, id) in ids.iter().enumerate() {
            document.devices.update(id.as_str(), |d| d.location = Some(format!("Room {}", i % 400)));
        }
        document
    };
    shots.extend(tabbed("5000-places", FULL, scattered, Tab::Places, |_, _, _| {}));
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
            // As in any project: there is a task to be made of each finding.
            let (session, analysis) = (bench.session().clone(), bench.analysis().clone());
            let tasks = cx.new(|cx| Watcher::sample(session, analysis, cx));
            bench.follow_tasks(&tasks, cx);
            prepare(bench, window, cx);
        });
        bench.into()
    })
}

/// Makes tasks of some of the findings, once they are in.
fn with_tasks(bench: &mut Workbench, which: &'static [usize], cx: &mut Context<Workbench>) {
    let (session, analysis) = (bench.session().clone(), bench.analysis().clone());
    let tasks = cx.new(|cx| Watcher::sample(session.clone(), analysis.clone(), cx));
    bench.follow_tasks(&tasks, cx);
    cx.spawn(async move |_, cx| {
        while !analysis.read_with(cx, |analysis, _| analysis.ready) {
            cx.background_executor().timer(std::time::Duration::from_millis(50)).await;
        }
        for at in which {
            let wish = cx.update(|cx| {
                let issue = analysis.read(cx).issues.get(*at).cloned()?;
                Some(Wish::of(session.read(cx).document(), &issue))
            });
            if let Some(wish) = wish {
                tasks.update(cx, |tasks, cx| tasks.make(wish, cx));
                cx.background_executor().timer(std::time::Duration::from_millis(20)).await;
            }
        }
    })
    .detach();
}

/// A design over a picture that is locked in place.
fn over_a_picture() -> Document {
    let mut document = template("small-office");
    let Some(layer) = document.layers.at(0).map(|l| l.id.clone()) else { return document };
    let area = nexmap_model::Rect { x: 0., y: 0., width: 1100., height: 900. };
    // Plain grey is enough of a floor plan here.
    let grey = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEklEQVR4nGNs6JjGwMDAxAAGABN8AaKG90/rAAAAAElFTkSuQmCC";
    if let Some(mut plan) = nexmap_model::CanvasObject::image(area, grey.into(), layer) {
        plan.locked = Some(true);
        document.objects.insert(plan);
    }
    document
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
            let words = |text: &str, marks: &[Mark]| Span { text: text.into(), marks: marks.into() };
            *blocks = vec![
                Block::Heading { spans: vec![words("Replace in spring", &[])], align: None },
                Block::Paragraph {
                    spans: vec![
                        words("Out of support in ", &[]),
                        words("March", &[Mark::Bold]),
                        words(".", &[]),
                    ],
                    align: None,
                },
                Block::Bullets {
                    items: vec![
                        vec![words("Order the new switch", &[])],
                        vec![words("Move ", &[]), words("Gi0/1", &[Mark::Code]), words(" first", &[])],
                    ],
                    align: None,
                },
            ];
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

/// A building with racks in it, cabled through patch panels, and raised names.
fn housed() -> Document {
    let mut document = Document::new("Harbour Street");
    let Some(layer) = document.layers.at(0).map(|l| l.id.clone()) else { return document };
    for (id, name, code, kind, parent) in [
        ("hq", "Head office", "HQ", LocationKind::Site, ""),
        ("b", "Main building", "MB", LocationKind::Building, "hq"),
        ("f1", "First floor", "1", LocationKind::Floor, "b"),
        ("28", "Comms room", "28", LocationKind::Room, "f1"),
        ("30", "Meeting room", "30", LocationKind::Room, "f1"),
        ("f2", "Second floor", "2", LocationKind::Floor, "b"),
        ("wh", "Quay warehouse", "WH", LocationKind::Site, ""),
    ] {
        let place = Location::new(name, kind);
        let parent_id = (!parent.is_empty()).then(|| parent.into());
        document.locations.insert(Location { id: id.into(), code: Some(code.into()), parent_id, ..place });
    }
    for (id, name, place, watts) in [("rk1", "RK001", Some("28"), 1200.), ("rk2", "RK002", None, 3000.)] {
        let rack = Rack::new(name, 24);
        let (location_id, max_watts) = (place.map(Into::into), Some(watts));
        document.racks.insert(Rack { id: id.into(), location_id, max_watts, ..rack });
    }
    document.subnets.insert(Subnet::new("10.20.0.0/24"));
    let mut add = |id: &str, kind: DeviceType, x: f64, y: f64, change: &dyn Fn(&mut Device)| {
        let mut device = Device::new(kind, x, y, layer.clone());
        (device.id, device.name) = (id.into(), id.into());
        change(&mut device);
        document.devices.insert(device);
    };
    let racked = |d: &mut Device, rack: &str, ru: i32| {
        (d.rack_id, d.ru, d.watts, d.weight_kg) = (Some(rack.into()), Some(ru), Some(650.), Some(9.5));
    };
    let port = |id: &str, name: &str, through: &str| Interface {
        id: id.into(),
        through_to: (!through.is_empty()).then(|| through.into()),
        ..Interface::new(name)
    };
    add("SW01", DeviceType::Switch, 200., 160., &|d| {
        racked(d, "rk1", 20);
        d.management_ip = Some("10.20.0.2".into());
        d.interfaces = (1..=16)
            .map(|n| Interface {
                speed: Some("1G".into()),
                ..port(&format!("gi{n}"), &format!("Gi1/0/{n}"), "")
            })
            .collect();
        if let Some(p) = d.interfaces.get_mut(12) {
            (p.kind, p.vlan) = (Some("RJ45".into()), Some(20));
            p.notes = Some("Feeds the front desk.".into());
        }
    });
    for (id, rack, x) in [("PP1", "rk1", 20.), ("PP2", "rk2", 380.)] {
        add(id, DeviceType::PatchPanel, x, 330., &|d| {
            racked(d, rack, 22);
            d.interfaces = vec![
                port(&format!("{id}-1"), "13", &format!("{id}-1r")),
                Interface { side: Some(Face::Rear), ..port(&format!("{id}-1r"), "13r", &format!("{id}-1")) },
            ];
            d.description_html = Some(
                "<p>Copper panel for the <b>first floor</b>.</p><ul><li>Ports 1 to 12: desks</li><li>Port 13: <i>front desk</i></li></ul>"
                    .into(),
            );
            d.label_height = Some(60.);
        });
    }
    add("SRV-1", DeviceType::Server, 560., 160., &|d| {
        racked(d, "rk2", 1);
        d.interfaces = vec![port("eth0", "eth0", "")];
    });
    for (id, place, x) in [("AP-1", "30", 200.), ("AP-2", "f2", 380.)] {
        add(id, DeviceType::AccessPoint, x, 0., &|d| d.location_id = Some(place.into()));
    }
    add("CAM-1", DeviceType::Camera, 560., 0., &|d| d.location = Some("Loading bay".into()));
    let end = |device: &str, port: &str| PortRef { device_id: device.into(), iface_id: port.into() };
    for (a, b) in [
        (end("SW01", "gi13"), end("PP1", "PP1-1")),
        (end("PP1", "PP1-1r"), end("PP2", "PP2-1r")),
        (end("PP2", "PP2-1"), end("SRV-1", "eth0")),
    ] {
        document.rack_cables.insert(RackCable::new(a, b, "#2563eb"));
    }
    for (a, b) in [("SW01", "SRV-1"), ("SW01", "AP-1"), ("SW01", "AP-2")] {
        document.links.insert(Link::new(a.into(), b.into(), layer.clone()));
    }
    document
}

/// A line to a port that has a cable already, and one that ends at a patch panel.
fn panelled() -> Document {
    let mut document = housed();
    let layer = document.layers.at(0).map(|l| l.id.clone()).unwrap_or_default();
    for (id, (a, from), (b, to)) in [
        ("in-use", ("AP-1", None), ("SW01", Some("gi13"))),
        ("on-to", ("AP-2", None), ("PP1", Some("PP1-1r"))),
    ] {
        let mut link = Link::new(a.into(), b.into(), layer.clone());
        (link.id, link.source_iface_id) = (id.into(), from.map(|p: &str| p.into()));
        link.target_iface_id = to.map(|p: &str| p.into());
        document.links.insert(link);
    }
    document
}

fn choose_room(bench: &mut Workbench, _: &mut Window, cx: &mut Context<Workbench>) {
    bench.panel().clone().update(cx, |panel, _| panel.choose_place("28".into()));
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

/// One of each look, in rows by type.
fn looks() -> Document {
    let mut document = Document::new("Looks");
    let layer = document.layers.at(0).map(|l| l.id.clone()).unwrap_or_default();
    let kinds = DeviceType::ALL.iter().flat_map(|kind| {
        let keys: Vec<&str> = kind.looks().iter().map(|l| l.key).collect();
        let keys = if keys.is_empty() { vec![""] } else { keys };
        keys.into_iter().map(move |key| (kind.clone(), key))
    });
    for (i, (kind, key)) in kinds.enumerate() {
        let (x, y) = ((i % 22) as f64 * 96., (i / 22) as f64 * 104.);
        let mut device = Device::new(kind.clone(), x, y, layer.clone());
        device.id = format!("{kind}/{key}").as_str().into();
        device.set_look(key);
        document.devices.insert(device);
    }
    document
}

fn select(bench: &Workbench, count: usize, cx: &mut App) {
    bench.session().update(cx, |session, cx| {
        let ids = session.document().devices.ids().skip(1).take(count).cloned().collect();
        session.select(ids, false, cx);
    });
}

/// A machine with much written down, and some of it only in its notes.
fn noted() -> Document {
    let mut document = nexmap_running::sizes::lab();
    let id = document.devices.iter().find(|d| d.name == "ridge").map(|d| d.id.clone()).unwrap_or_default();
    document.devices.update(id.as_str(), |d| {
        d.system = None;
        d.notes = Some("Proxmox VE 9\nMemory: 16 GB\nAsk Robin before a restart".into());
    });
    document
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

/// What someone gets who starts with an office, on the diagram and in the racks.
fn first_of_both() -> Document {
    crate::start::first(crate::start::Making::Both, crate::intro::Place::Office, Default::default()).0
}
