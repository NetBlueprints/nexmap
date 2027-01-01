//! Pictures of the export and import windows. Every name in them is invented.

use std::path::PathBuf;

use gpui_kit::*;
use nexmap_export::{Export, labels, labels::Style, pages::Pages};
use nexmap_library::{Library, NewProject, Places};
use nexmap_model::{Device, DeviceType, Document, Id, Layer, PortRef, RackCable, Rect};
use nexmap_plan::{
    sites::{self, Level},
    templates,
};
use nexmap_rack::{cabling::connect, templates::template};

use super::{
    Card, Drawn, Input, Kind, Picture, Reach, StockPick, Transfer,
    formats::{Choices, Ground},
    from_racks,
};
use crate::{
    editor::{Session, Workbench},
    frames::Shot,
    intro::Look,
    project::Project,
    store::Store,
};

const WIDE: (f32, f32) = (1440., 900.);
const SMALL: (f32, f32) = (880., 600.);

/// The editor with a window over it.
struct Scene {
    under: AnyView,
    transfer: Entity<Transfer>,
}

impl Render for Scene {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.under.clone()).child(self.transfer.clone())
    }
}

/// A floor plan, invented, and two files after it.
fn plans() -> Vec<Input> {
    let walls = "<rect x='20' y='20' width='860' height='500'/><path d='M320 20v210M320 300v220M320 260h240M620 20v160M620 240v280M620 330h260'/>";
    let doors = "<path d='M320 230a70 70 0 0 1 70 70M620 180a60 60 0 0 0 -60 60'/>";
    let names = "<text x='110' y='280'>Comms room</text><text x='400' y='150'>Open office</text><text x='690' y='170'>Meeting</text><text x='690' y='440'>Kitchen</text>";
    let plan = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='900' height='540'><rect width='900' height='540' fill='#fbfbf9'/><g fill='none' stroke='#333' stroke-width='8'>{walls}</g><g fill='none' stroke='#999' stroke-width='2'>{doors}</g><g font-family='sans-serif' font-size='24' fill='#666'>{names}</g></svg>"
    );
    let path =
        std::env::temp_dir().join(format!("nexmap-frames-{}", std::process::id())).join("Ground floor.svg");
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let _ = std::fs::write(&path, plan);
    vec![Input::File(path), Input::Text(CSV.into()), Input::Text(OUTPUT.into())]
}

fn nothing_yet() -> Document {
    Document::new("Home and office")
}

type Set = fn(&mut Transfer, &mut Window, &mut Context<Transfer>);

/// How the design is kept: in no file, in one, or in one with a password.
#[derive(Clone, Copy, PartialEq)]
enum Kept {
    Nowhere,
    Plain,
    Protected,
}

fn build(
    design: fn() -> Document,
    kept: Kept,
    set: Set,
) -> impl Fn(&mut Window, &mut App) -> AnyView + Clone {
    move |window, cx| {
        cx.set_reduce_motion(true);
        let design = design();
        let project = (kept != Kept::Nowhere).then(|| in_a_file(&design, kept, cx)).flatten();
        let session = match &project {
            Some(project) => project.read(cx).session.clone(),
            None => cx.new(|_| Session::new(design)),
        };
        let under = cx.new(|cx| Workbench::new(session.clone(), window, cx));
        let transfer = cx.new(|_| Transfer::new());
        transfer.update(cx, |transfer, cx| {
            transfer.attach(session, project, cx);
            set(transfer, window, cx);
            if let Some(view) = transfer.export_window().cloned() {
                view.update(cx, |view, cx| view.as_ones_own(cx));
            }
        });
        cx.new(|_| Scene { under: under.into(), transfer }).into()
    }
}

/// Puts the design in a library of its own, in the temporary folder.
fn in_a_file(design: &Document, kept: Kept, cx: &mut App) -> Option<Entity<Project>> {
    let root = std::env::temp_dir().join(format!("nexmap-frames-{}-{}", std::process::id(), Id::new()));
    let places = Places { data: root.join("data"), library: root.join("designs") };
    let (mut library, _) = Library::open(places.clone()).ok()?;
    let password = (kept == Kept::Protected).then_some("an invented password");
    let opened =
        library.create_project(design.clone(), &NewProject { password, ..Default::default() }).ok()?;
    drop(library);
    let store = Store::init(places, cx).ok()?;
    Some(Project::new(opened, store, cx))
}

fn choose(transfer: &mut Transfer, cx: &mut Context<Transfer>, change: impl FnOnce(&mut Choices)) {
    if let Some(view) = transfer.export_window().cloned() {
        view.update(cx, |view, cx| view.set(cx, change));
    }
}

fn open(kind: Kind, transfer: &mut Transfer, window: &mut Window, cx: &mut Context<Transfer>) {
    transfer.export(super::Start { kind: Some(kind), ..Default::default() }, window, cx);
}

/// An office with a second floor that is not drawn yet.
fn two_floors() -> Document {
    let mut doc = nexmap_ground::samples::drawn();
    let size = nexmap_ground::plans::Start::Sized { width: 20., height: 12. };
    let _ = nexmap_ground::plans::add(&mut doc, Some(&"upper".into()), size);
    doc
}

/// The same, with what somebody has noted about a thing.
fn noted() -> Document {
    let mut doc = two_floors();
    if let Some(id) = doc.devices.at(0).map(|d| d.id.clone()) {
        doc.devices.update(id.as_str(), |d| d.notes = Some("The key is with the caretaker".into()));
    }
    doc
}

/// Ten sites, each by itself.
fn sites_tidy() -> Document {
    let mixed = sites::example::enterprise();
    let plan = sites::Plan { level: Level::Site, zones: true };
    let covers = |d: &Device| Rect { x: d.x - 40., y: d.y - 14., width: d.width + 80., height: 102. };
    sites::arrange(&mixed, plan, covers, || true).map_or(mixed, |a| a.document)
}

fn by_site(t: &mut Transfer, page: usize, window: &mut Window, cx: &mut Context<Transfer>) {
    open(Kind::Pdf, t, window, cx);
    choose(t, cx, |c| (c.pages, c.page) = (Pages::Sites(Level::Site), page));
}

pub fn shots() -> Vec<Shot> {
    let mut shots = Vec::new();
    let mut add = |name: &str, size: (f32, f32), design: fn() -> Document, kept: Kept, set: Set| {
        shots.extend(Shot::both(&format!("transfer-{name}"), size.0, size.1, build(design, kept, set)));
    };
    use Kept::*;
    add("picture", WIDE, harbour, Plain, |t, w, cx| open(Kind::Diagram, t, w, cx));
    add("picture-small", SMALL, harbour, Plain, |t, w, cx| open(Kind::Diagram, t, w, cx));
    add("picture-hidden", WIDE, harbour_hidden, Plain, |t, w, cx| open(Kind::Diagram, t, w, cx));
    add("picture-clear", WIDE, harbour, Plain, |t, w, cx| {
        open(Kind::Diagram, t, w, cx);
        choose(t, cx, |c| {
            c.ground = Ground::Clear;
            c.projection = Drawn::Iso;
        });
    });
    add("blueprint", WIDE, harbour, Plain, |t, w, cx| {
        let dark = gpui_kit::component::ActiveTheme::theme(&**cx).is_dark();
        crate::settings::change(cx, |s| {
            s.name = "Robin Example".into();
            s.look = if dark { Look::Dark } else { Look::Light };
        });
        open(Kind::Diagram, t, w, cx);
        choose(t, cx, |c| {
            c.projection = Drawn::Blueprint;
            c.picture = Picture::Svg;
        });
    });
    add("racks", WIDE, harbour, Plain, |t, w, cx| t.export(from_racks(None, None), w, cx));
    add("wall-rack", WIDE, crate::rack::front_to_back, Nowhere, |t, w, cx| {
        t.export(from_racks(None, None), w, cx);
    });
    add("one-rack", WIDE, harbour, Plain, |t, w, cx| {
        t.export(from_racks(Some("rack-b".into()), None), w, cx);
        choose(t, cx, |c| c.rack_picture = super::formats::RackPicture::Png);
    });
    add("pdf", WIDE, harbour, Plain, |t, w, cx| open(Kind::Pdf, t, w, cx));
    add("pages", WIDE, sites_tidy, Plain, |t, w, cx| by_site(t, 0, w, cx));
    add("pages-site", WIDE, sites_tidy, Plain, |t, w, cx| by_site(t, 1, w, cx));
    add("pages-middle", (1000., 700.), sites_tidy, Plain, |t, w, cx| by_site(t, 3, w, cx));
    add("pages-small", SMALL, sites_tidy, Plain, |t, w, cx| by_site(t, 0, w, cx));
    add("pages-one", WIDE, sites_tidy, Plain, |t, w, cx| {
        open(Kind::Pdf, t, w, cx);
        choose(t, cx, |c| c.pages = Pages::One);
    });
    add("documentation", WIDE, harbour, Plain, |t, w, cx| open(Kind::Documentation, t, w, cx));
    add("page", WIDE, sites_tidy, Plain, |t, w, cx| open(Kind::Viewer, t, w, cx));
    add("page-bare", WIDE, sites_tidy, Plain, |t, w, cx| {
        open(Kind::Viewer, t, w, cx);
        choose(t, cx, |c| c.show_names(false));
    });
    add("page-bare-small", SMALL, sites_tidy, Plain, |t, w, cx| {
        open(Kind::Viewer, t, w, cx);
        choose(t, cx, |c| (c.labels, c.names_on_click) = (false, true));
    });
    add("page-bare-middle", (1000., 700.), sites_tidy, Plain, |t, w, cx| {
        open(Kind::Viewer, t, w, cx);
        choose(t, cx, |c| c.show_names(false));
    });
    add("page-bare-addresses", (1000., 700.), sites_tidy, Plain, |t, w, cx| {
        open(Kind::Viewer, t, w, cx);
        choose(t, cx, |c| (c.labels, c.bare_addresses) = (false, true));
    });
    add("racks-bare", WIDE, harbour, Plain, |t, w, cx| {
        t.export(from_racks(None, None), w, cx);
        choose(t, cx, |c| c.names = false);
    });
    add("logo-picture", WIDE, harbour_logo, Plain, |t, w, cx| open(Kind::Diagram, t, w, cx));
    add("logo-dark", WIDE, harbour_logo, Plain, |t, w, cx| {
        open(Kind::Diagram, t, w, cx);
        choose(t, cx, |c| c.ground = Ground::Dark);
    });
    add("logo-no-names", WIDE, harbour_logo, Plain, |t, w, cx| {
        open(Kind::Diagram, t, w, cx);
        choose(t, cx, |c| c.labels = false);
    });
    add("logo-packet", WIDE, harbour_logo, Plain, |t, w, cx| open(Kind::InstallPacket, t, w, cx));
    add("logo-documentation", WIDE, harbour_logo, Plain, |t, w, cx| open(Kind::Documentation, t, w, cx));
    add("logo-labels", WIDE, harbour_logo, Plain, |t, w, cx| {
        open(Kind::Labels, t, w, cx);
        choose(t, cx, |c| (c.label.logo, c.label.stock) = (true, StockPick::Sheet(1)));
    });
    add("logo-safe-copy", WIDE, harbour_logo, Plain, |t, w, cx| open(Kind::SafeCopy, t, w, cx));
    let runs = nexmap_running::examples::office as fn() -> Document;
    add("sheet", WIDE, runs, Plain, |t, w, cx| open(Kind::Sheet, t, w, cx));
    add("services", WIDE, runs, Plain, |t, w, cx| open(Kind::Plan, t, w, cx));
    add("typed-list", WIDE, runs, Plain, |t, w, cx| open(Kind::TypedList, t, w, cx));
    add("services-list", WIDE, runs, Plain, |t, w, cx| open(Kind::Services, t, w, cx));
    add("services-document", WIDE, runs, Plain, |t, w, cx| open(Kind::Documentation, t, w, cx));
    add("devices", WIDE, harbour, Plain, |t, w, cx| open(Kind::Inventory, t, w, cx));
    add("cables-small", SMALL, harbour, Plain, |t, w, cx| open(Kind::Cables, t, w, cx));
    add("configs", WIDE, harbour, Plain, |t, w, cx| open(Kind::Configs, t, w, cx));
    add("configs-small", SMALL, harbour, Plain, |t, w, cx| open(Kind::Configs, t, w, cx));
    add("labels", WIDE, harbour, Plain, |t, w, cx| {
        open(Kind::Labels, t, w, cx);
        choose(t, cx, |c| {
            c.label.stock = StockPick::Sheet(1);
            c.label.start = 5;
            c.label.fields.qr = true;
        });
    });
    add("labels-small", SMALL, harbour, Plain, |t, w, cx| open(Kind::Labels, t, w, cx));
    add("labels-tape", WIDE, harbour, Plain, |t, w, cx| {
        open(Kind::Labels, t, w, cx);
        choose(t, cx, |c| {
            c.label.stock = StockPick::Tape(2);
            c.label.style = Style::Flag;
        });
    });
    add("labels-own", WIDE, harbour, Plain, |t, w, cx| {
        open(Kind::Labels, t, w, cx);
        choose(t, cx, |c| {
            c.label.kind = labels::Kind::Devices;
            c.label.stock = StockPick::Own;
            c.label.own.columns = 4;
        });
    });
    add("package", WIDE, harbour, Protected, |t, w, cx| open(Kind::Package, t, w, cx));
    add("package-making", WIDE, harbour, Nowhere, |t, w, cx| {
        open(Kind::Package, t, w, cx);
        if let Some(view) = t.export_window().cloned() {
            view.update(cx, |view, cx| view.pretend_making(cx));
        }
    });
    add("safe-copy", WIDE, harbour, Plain, |t, w, cx| open(Kind::SafeCopy, t, w, cx));
    add("safe-copy-kinds", WIDE, nexmap_ground::samples::drawn, Plain, |t, w, cx| {
        open(Kind::SafeCopy, t, w, cx);
        choose(t, cx, |c| c.leave_out = ["Camera".to_owned(), "Printer".to_owned()].into());
    });
    add("safe-copy-words", WIDE, own_words, Plain, |t, w, cx| open(Kind::SafeCopy, t, w, cx));
    add("safe-copy-small", SMALL, harbour_hidden, Plain, |t, w, cx| open(Kind::SafeCopy, t, w, cx));
    let floors = nexmap_ground::samples::drawn as fn() -> Document;
    add("floor", WIDE, floors, Plain, |t, w, cx| open(Kind::Floor, t, w, cx));
    add("floor-only", WIDE, floors, Plain, |t, w, cx| {
        open(Kind::Floor, t, w, cx);
        choose(t, cx, |c| {
            let all = ["PC", "Printer", "Door controller", "Sensor", "IP Phone"];
            (c.floor_leave_out, c.floor_racks) = (all.map(String::from).into(), false);
        });
    });
    add("floor-small", SMALL, two_floors, Plain, |t, w, cx| {
        open(Kind::Floor, t, w, cx);
        choose(t, cx, |c| c.rack_picture = super::formats::RackPicture::Png);
    });
    add("floor-two", WIDE, two_floors, Plain, |t, w, cx| {
        t.export(
            super::Start { kind: Some(Kind::Floor), floor: Some("plan".into()), ..Default::default() },
            w,
            cx,
        );
        choose(t, cx, |c| c.labels = false);
    });
    add("package-floors", WIDE, floors, Protected, |t, w, cx| open(Kind::Package, t, w, cx));
    add("package-floors-small", SMALL, floors, Protected, |t, w, cx| open(Kind::Package, t, w, cx));
    add("package-notes", WIDE, noted, Plain, |t, w, cx| open(Kind::Package, t, w, cx));
    add("package-notes-small", SMALL, noted, Plain, |t, w, cx| open(Kind::Package, t, w, cx));
    add("documentation-notes", WIDE, noted, Plain, |t, w, cx| open(Kind::Documentation, t, w, cx));
    add("documentation-notes-small", SMALL, noted, Plain, |t, w, cx| open(Kind::Documentation, t, w, cx));
    for (name, size) in [("safe-copy-as-before", WIDE), ("safe-copy-as-before-small", SMALL)] {
        add(name, size, floors, Plain, |t, w, cx| {
            open(Kind::SafeCopy, t, w, cx);
            choose(t, cx, |c| c.leave_out = ["Camera".to_owned()].into());
            if let Some(view) = t.export_window().cloned() {
                view.update(cx, |view, cx| view.keep_without(cx));
            }
            open(Kind::SafeCopy, t, w, cx);
        });
    }
    for (name, size) in [("floor-as-last", WIDE), ("floor-as-last-small", SMALL)] {
        add(name, size, floors, Plain, |t, w, cx| {
            open(Kind::Floor, t, w, cx);
            choose(t, cx, |c| {
                let all = ["PC", "Printer", "Door controller", "Sensor", "IP Phone"];
                (c.floor_leave_out, c.floor_racks) = (all.map(String::from).into(), false);
                c.floor_ratio = Some(200);
            });
            open(Kind::Floor, t, w, cx);
        });
    }
    let photo = super::formats::photographed as fn() -> Document;
    add("floor-photo", WIDE, photo, Plain, |t, w, cx| {
        open(Kind::Floor, t, w, cx);
        choose(t, cx, |c| c.floor_ratio = Some(200));
    });
    add("floor-photo-png", SMALL, photo, Plain, |t, w, cx| {
        open(Kind::Floor, t, w, cx);
        choose(t, cx, |c| c.rack_picture = super::formats::RackPicture::Png);
    });
    add("sheet-floors", WIDE, floors, Plain, |t, w, cx| open(Kind::Sheet, t, w, cx));
    add("safe-copy-floors", WIDE, floors, Plain, |t, w, cx| open(Kind::SafeCopy, t, w, cx));
    add("safe-copy-pictures", WIDE, floors, Plain, |t, w, cx| {
        open(Kind::SafeCopy, t, w, cx);
        choose(t, cx, |c| (c.keep_floors, c.keep_floor_pictures) = (true, true));
    });
    add("empty", WIDE, || Document::new("Untitled"), Nowhere, |t, w, cx| open(Kind::Diagram, t, w, cx));
    add("no-racks", WIDE, office, Nowhere, |t, w, cx| t.export(from_racks(None, None), w, cx));
    add("nothing-selected", WIDE, office, Nowhere, |t, w, cx| {
        open(Kind::Inventory, t, w, cx);
        choose(t, cx, |c| c.reach = Reach::Selection);
    });

    let apps: Set = |t, w, cx| t.import(Some(Input::Text(APPS.into())), w, cx);
    add("import-services", WIDE, nothing_yet, Plain, apps);
    add("import-services-small", SMALL, nothing_yet, Plain, apps);
    let school: Set = |t, w, cx| t.import(Some(Input::Text(SCHOOL.into())), w, cx);
    add("import-services-order", WIDE, nothing_yet, Plain, school);
    add("import-services-order-small", SMALL, nothing_yet, Plain, school);
    for (name, size) in [("parts-one-rack", WIDE), ("parts-one-rack-small", SMALL)] {
        add(name, size, harbour, Plain, |t, w, cx| {
            open(Kind::PartsList, t, w, cx);
            let rack = harbour().racks.at(0).map(|r| r.id.clone());
            choose(t, cx, |c| (c.reach, c.reach_as_open) = (rack.map_or(Reach::All, Reach::Rack), false));
        });
    }
    add("parts-marked", WIDE, harbour, Plain, |t, w, cx| {
        open(Kind::PartsList, t, w, cx);
        choose(t, cx, |c| c.there = nexmap_rack::buying::There::Marked);
    });
    for (name, kept) in [("package-prices", Plain), ("package-prices-protected", Protected)] {
        add(name, WIDE, harbour_priced, kept, |t, w, cx| open(Kind::Package, t, w, cx));
    }
    add("import", WIDE, harbour, Nowhere, |t, w, cx| t.import(None, w, cx));
    add("import-plan", WIDE, harbour, Nowhere, |t, w, cx| t.import_all(plans(), w, cx));
    add("import-plan-small", SMALL, harbour, Nowhere, |t, w, cx| t.import_all(plans(), w, cx));
    add("packet-png", WIDE, harbour, Plain, |t, w, cx| {
        open(Kind::InstallPacket, t, w, cx);
        choose(t, cx, |c| c.packet_png = true);
    });
    add("import-small", SMALL, harbour, Nowhere, |t, w, cx| t.import(None, w, cx));
    add("import-failed", WIDE, harbour, Nowhere, |t, w, cx| {
        t.import(Some(Input::Text("Dear all, please find the plan attached.".into())), w, cx);
    });
    add("import-too-large", SMALL, harbour, Nowhere, |t, w, cx| {
        t.import(Some(Input::File(large_file())), w, cx);
    });
    add("import-table", WIDE, harbour, Nowhere, |t, w, cx| t.import(Some(Input::Text(CSV.into())), w, cx));
    add("import-table-small", SMALL, harbour, Nowhere, |t, w, cx| {
        t.import(Some(Input::Text(CSV.into())), w, cx);
    });
    add("import-quantities", (1280., 800.), harbour, Nowhere, |t, w, cx| {
        let table =
            "Item\tQty\nAccess point\t3\nSwitch\t2\nServer\t1.5\nCamera\t-3\nPrinter\ttwo\nLaptop\t0\n";
        t.import(Some(Input::Text(table.into())), w, cx);
    });
    add("import-columns", WIDE, harbour, Nowhere, |t, w, cx| {
        t.import(Some(Input::Text(CSV.replace("Hostname", "Label on the box"))), w, cx);
    });
    for (name, size) in [("import-unused", WIDE), ("import-unused-small", SMALL)] {
        add(
            name,
            size,
            || Document::new("Untitled"),
            Nowhere,
            |t, w, cx| {
                let row = |n: usize| {
                    let (kind, site) = (["Desktop", "Phone"][n % 2], ["North", "South"][n / 7]);
                    format!("{kind} {n},{kind},{site},Person {n},10.0.{}.{n},Blue\n", n / 7)
                };
                let rows: String = (0..14).map(row).collect();
                t.import(Some(Input::Text(format!("Name,Type,Site,Used by,IP,Colour\n{rows}"))), w, cx);
            },
        );
    }
    add("import-output", WIDE, harbour, Nowhere, |t, w, cx| {
        t.import(Some(Input::Text(OUTPUT.into())), w, cx);
    });
    add("import-output-small", SMALL, harbour, Nowhere, |t, w, cx| {
        t.import(Some(Input::Text(OUTPUT.into())), w, cx);
    });
    add("import-find", WIDE, harbour, Nowhere, |t, w, cx| {
        t.import(Some(Input::Text(OUTPUT.into())), w, cx);
        later(t, w, cx, |view, w, cx| view.look_for("seen|sw.example.net".into(), w, cx));
    });
    add("import-conflicts", WIDE, harbour, Nowhere, |t, w, cx| {
        t.import(Some(Input::Text(OUTPUT.into())), w, cx);
        later(t, w, cx, |view, _, cx| view.show_conflicts(cx));
    });
    add("configs-todo", WIDE, harbour, Plain, |t, w, cx| {
        open(Kind::Configs, t, w, cx);
        if let Some(view) = t.export_window().cloned() {
            view.update(cx, |view, _| {
                let found = view.design.devices.iter().find(|d| d.name == "FW-1").map(|d| d.id.clone());
                view.config = found;
            });
        }
    });
    add(
        "import-drawing",
        WIDE,
        || Document::new("Quayside"),
        Nowhere,
        |t, w, cx| {
            t.import(Some(Input::File(drawing())), w, cx);
        },
    );
    for (name, size) in [("import-between", WIDE), ("import-between-small", SMALL)] {
        add(name, size, crate::rack::diagram_of_kinds, Nowhere, |t, w, cx| {
            let rows = (10..16).map(|n| format!("leaf-01,Twe1/0/{n},access-01,Gi1/0/{n}\n"));
            let table = format!("from,from port,to,to port\n{}", rows.collect::<String>());
            t.import(Some(Input::Text(table)), w, cx);
            later(t, w, cx, |view, _, cx| view.apply(cx));
        });
    }
    for (name, size) in [("import-cables", WIDE), ("import-cables-small", SMALL)] {
        add(name, size, crate::rack::diagram_of_kinds, Nowhere, |t, w, cx| {
            let table = "From device,From port,To device,To port,Kind,Length,Label\n\
                leaf-01,Twe1/0/20,leaf-02,Twe1/0/20,DAC,2 m,C-0101\n\
                leaf-01,Twe1/0/21,leaf-02,Twe1/0/21,DAC,2 m,C-0102\n\
                leaf-01,Twe1/0/22,access-01,Gi1/0/22,,3 m,C-0103\n\
                leaf-01,Twe1/0/23,access-01,Gi1/0/99,,3 m,C-0104\n\
                access-01,Gi1/0/30,access-02,Gi1/0/30,Cat 6,1.5 m,C-0105\n";
            t.import(Some(Input::Text(table.into())), w, cx);
        });
    }
    add("import-nothing-new", WIDE, harbour, Nowhere, |t, w, cx| {
        t.import(Some(Input::Text("vlan_id,name\n".into())), w, cx);
    });

    add("password", WIDE, harbour, Plain, |t, w, cx| t.password(w, cx));
    add("password-change", WIDE, harbour, Protected, |t, w, cx| t.password(w, cx));
    add("cards", WIDE, harbour, Nowhere, |t, _, cx| {
        let progress = std::sync::Arc::new(nexmap_export::progress::Progress::default());
        t.say(Card::Working { what: "Handoff package".into(), progress }, cx);
        let file = Export {
            file_name: "Harbour House handoff.zip".into(),
            media_type: "application/zip",
            bytes: vec![0; 3_400_000],
            notes: vec!["2 link labels were left out for lack of room.".into()],
        };
        t.failed("There is not enough space for it. Nothing was written.".into(), file.into(), cx);
        t.say(
            Card::Saved { path: PathBuf::from("/files/Documents/Harbour House.pdf"), notes: Vec::new() },
            cx,
        );
    });
    shots
}

/// Does something once the import has been read.
fn later(
    transfer: &Transfer,
    window: &mut Window,
    cx: &mut Context<Transfer>,
    then: fn(&mut super::ImportWindow, &mut Window, &mut Context<super::ImportWindow>),
) {
    let Some(view) = transfer.import_window().map(Entity::downgrade) else { return };
    window
        .spawn(cx, async move |cx| {
            for _ in 0..200 {
                cx.background_executor().timer(std::time::Duration::from_millis(2)).await;
                let done = view.update_in(cx, |view, window, cx| {
                    view.review().is_some().then(|| then(view, window, cx)).is_some()
                });
                if done.unwrap_or(true) {
                    break;
                }
            }
        })
        .detach();
}

const APPS: &str = include_str!("../../../import/tests/fixtures/services_wiki.txt");
const SCHOOL: &str = include_str!("../../../import/tests/fixtures/services_school.txt");
const CSV: &str = include_str!("samples/devices.csv");
const OUTPUT: &str = include_str!("samples/switches.txt");

fn sample(name: &str, bytes: &[u8]) -> PathBuf {
    let path = std::env::temp_dir().join(format!("nexmap-frames-{}-{name}", std::process::id()));
    let _ = std::fs::write(&path, bytes);
    path
}

fn drawing() -> PathBuf {
    let folder = std::env::temp_dir().join(format!("nexmap-frames-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&folder);
    let path = folder.join("Old network map.vsdx");
    let _ = std::fs::write(&path, include_bytes!("samples/office.vsdx"));
    path
}

fn large_file() -> PathBuf {
    let path = sample("scan.xml", b"");
    let _ = std::fs::File::create(&path).and_then(|file| file.set_len(48 * 1024 * 1024));
    path
}

fn office() -> Document {
    templates::build("small-office").unwrap_or_else(|| Document::new("No such template"))
}

/// The same, with what is of one kind on a layer that is hidden.
fn harbour_hidden() -> Document {
    let mut d = harbour();
    let mut layer = Layer::new("Later", 9.);
    layer.visible = false;
    let ids: Vec<Id> =
        d.devices.iter().filter(|x| x.device_type == DeviceType::Server).map(|x| x.id.clone()).collect();
    for id in &ids {
        d.devices.update(id.as_str(), |x| x.layer_id = layer.id.clone());
    }
    d.layers.insert(layer);
    d
}

/// The same, with the logo of an invented organisation.
/// Gear whose model somebody has written themselves.
fn own_words() -> Document {
    let mut d = harbour();
    let ids: Vec<Id> =
        d.devices.iter().filter(|x| x.device_type == DeviceType::Server).map(|x| x.id.clone()).collect();
    for (id, model) in ids.iter().zip(["DS920+ (Anna)", "Box 10.1.2.3", "N700"]) {
        d.devices.update(id.as_str(), |x| x.model = Some(model.into()));
    }
    d
}

fn harbour_logo() -> Document {
    crate::logo::with_logo(harbour())
}

/// The same with what some of it cost.
fn harbour_priced() -> Document {
    let mut d = harbour();
    let ids: Vec<Id> = d.devices.ids().take(4).cloned().collect();
    for id in &ids {
        d.devices.update(id.as_str(), |x| x.price_usd = Some(640.));
    }
    let own = nexmap_rack::buying::add_line(&mut d, "Cage nuts, M6");
    d.purchases.update(own.as_str(), |p| (p.have, p.note) = (Some(20.), Some("In the van".into())));
    d
}

/// An office with two racks, makes and models, and cables.
fn harbour() -> Document {
    let mut d = templates::build("redundant-office").unwrap_or_else(|| Document::new(""));
    d.project.name = "Harbour House".into();
    let ids: Vec<Id> = d.devices.ids().cloned().collect();
    for id in &ids {
        d.devices.update(id.as_str(), |device: &mut Device| {
            let (vendor, model) = match device.device_type {
                DeviceType::Switch => ("Cisco", "Catalyst 9300-48P"),
                DeviceType::Router => ("Juniper", "MX204"),
                DeviceType::Firewall => ("Contoso", "C80"),
                DeviceType::Server => ("Northwind", "N700"),
                _ => return,
            };
            (device.vendor, device.model) = (Some(vendor.into()), Some(model.into()));
        });
    }
    for (key, id, name) in
        [("office-server-room-24u", "rack-a", "Server room"), ("office-idf-12u", "rack-b", "Second floor")]
    {
        let Some(made) = template(key).and_then(|t| t.add_to(&mut d)) else { continue };
        if let Some(rack) = d.racks.remove(made.as_str()) {
            let mut rack = nexmap_model::Rack::clone(&rack);
            (rack.id, rack.name) = (id.into(), name.into());
            d.racks.insert(rack);
        }
        let gear: Vec<Id> =
            d.devices.iter().filter(|x| x.rack_id.as_ref() == Some(&made)).map(|x| x.id.clone()).collect();
        for device in gear {
            d.devices.update(device.as_str(), |x| x.rack_id = Some(id.into()));
        }
    }
    let find = |d: &Document, name: &str, rack: &str, port: usize| {
        let device = d
            .devices
            .iter()
            .find(|x| x.name == name && x.rack_id.as_ref().is_some_and(|r| r.as_str() == rack))?;
        Some(PortRef { device_id: device.id.clone(), iface_id: device.interfaces.get(port)?.id.clone() })
    };
    let colours = ["#2563eb", "#059669", "#eab308", "#ea580c"];
    for i in 0..18 {
        let ends = match i {
            0..12 => (find(&d, "patch-01", "rack-a", i), find(&d, "access-01", "rack-a", i)),
            _ => (find(&d, "patch-02", "rack-a", i), find(&d, "access-02", "rack-a", i)),
        };
        if let (Some(a), Some(b)) = ends
            && let Ok(id) = connect(&mut d, a, b, colours[i % 4], nexmap_engine::LengthUnit::Metres)
        {
            d.rack_cables.update(id.as_str(), |c: &mut RackCable| {
                c.label = Some(format!("HH-{:03}", i + 1));
                c.length_ft = Some(3.);
            });
        }
    }
    d
}
