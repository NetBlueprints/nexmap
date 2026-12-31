//! What the app shows and exports, its import understands.

use nexmap_export::{csv, diagram::Scope};
use nexmap_import::{Meant, Preview, Source, Table, TableKind, read_text};
use nexmap_model::*;

use crate::editor::{device_looks, device_types};

fn read(text: &str, into: &Document) -> Preview {
    read_text(text, into).unwrap()
}

fn table(preview: &Preview) -> &Table {
    let Source::Table(table) = &preview.source else { panic!("not a table") };
    table
}

fn text(export: nexmap_export::Export) -> String {
    String::from_utf8(export.bytes).unwrap()
}

/// Every spelling of a name that a person may use.
fn cases(name: &str) -> [String; 3] {
    [name.to_owned(), name.to_lowercase(), name.to_uppercase()]
}

#[test]
fn every_type_and_look_the_app_shows_is_understood() {
    let nothing = Document::new("Names");
    let types = device_types().map(|(kind, _, name, _)| (kind, None, name.to_owned()));
    let looks = device_looks().map(|(kind, _, name, _)| (kind.device_type, kind.look, name));
    let mut wrong = Vec::new();
    for (kind, look, name) in types.chain(looks) {
        for name in cases(&name) {
            let mut made = nothing.clone();
            read(&format!("Name,Type\nA,\"{name}\"\n"), &nothing).apply(&mut made);
            let device = made.devices.at(0).unwrap();
            // The usual look goes without saying.
            let want = look.filter(|key| kind.looks().first().is_none_or(|usual| usual.key != *key));
            if device.device_type != kind || device.known_look().map(|l| l.key) != want {
                wrong.push(format!("{name}: {} {:?}", device.device_type, device.look));
            }
        }
    }
    assert!(wrong.is_empty(), "{} names are not read back:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn every_heading_the_import_shows_is_one_it_finds() {
    for kind in TableKind::ALL {
        let titles: Vec<&str> = kind.fields().map(|f| f.label()).collect();
        let row = vec!["1"; titles.len()].join(",");
        let preview = read(&format!("{}\n{row}\n", titles.join(",")), &Document::new("Headings"));
        let table: &Table = table(&preview);
        assert_eq!(table.kind(), kind, "{titles:?}");
        for (i, field) in kind.fields().enumerate() {
            assert_eq!(table.column(field), Some(i), "{} in {titles:?}", field.label());
        }
    }
}

/// One device of every type and look, with every detail the list has, and links between.
fn everything() -> Document {
    let mut document = Document::new("Everything");
    let looks = device_looks().map(|(kind, ..)| (kind.device_type, kind.look));
    for (n, (kind, look)) in device_types().map(|(kind, ..)| (kind, None)).chain(looks).enumerate() {
        let mut device = Device::new(kind, 0., 0., "l".into());
        device.name = format!("Device {n}");
        device.set_look(look.unwrap_or_default());
        device.vendor = Some("Example, Ltd".into());
        device.model = Some("=X\"1\"".into());
        device.role = Some("-edge".into());
        device.location = Some("Main room".into());
        device.management_ip = Some(format!("192.0.2.{}", n % 250));
        device.status = [None, Some(Lifecycle::Planned), Some(Lifecycle::Maintenance)][n % 3].clone();
        device.serial = Some(format!("+SN{n}"));
        device.asset_tag = Some(format!("@{n}"));
        device.owner = Some("Night shift".into());
        device.warranty_expiry = Some("2030-01-31".into());
        device.notes = Some("One\nTwo; three".into());
        document.devices.insert(device);
    }
    let ids: Vec<Id> = document.devices.ids().cloned().collect();
    for (n, pair) in ids.windows(2).enumerate() {
        let mut link = Link::new(pair[0].clone(), pair[1].clone(), "l".into());
        link.name = Some(format!("Link {n}"));
        link.source_interface = Some("Gi1/0/1".into());
        link.target_interface = Some("-".into());
        link.link_type = Some("fibre".into());
        link.bandwidth = Some("10G".into());
        link.vlan = Some("10, 20".into());
        link.native_vlan = Some("99".into());
        link.mode = Some(LinkMode::Trunk);
        link.lacp = Some("Po1".into());
        link.circuit_id = Some("C-1".into());
        document.links.insert(link);
    }
    document
}

#[test]
fn the_lists_the_app_exports_are_read_back_the_same() {
    let from = everything();
    let mut to = Document::new("Back");
    let (devices, links) =
        (text(csv::inventory(&from, &Scope::Whole)), text(csv::links(&from, &Scope::Whole)));
    let preview = read(&devices, &to);
    assert_eq!((preview.notes.as_slice(), preview.left_out.len()), ([].as_slice(), 0));
    preview.apply(&mut to);
    let preview = read(&links, &to);
    assert_eq!(table(&preview).kind(), TableKind::Links);
    // One link here joins a copper panel to a fibre one, which is said and kept.
    assert!(preview.notes.iter().all(|note| note.contains("do not fit")), "{:?}", preview.notes);
    assert_eq!(preview.skipped, 0);
    preview.apply(&mut to);
    assert_eq!(text(csv::inventory(&to, &Scope::Whole)), devices);
    assert_eq!(text(csv::links(&to, &Scope::Whole)), links);
}

/// Our own list of services has more columns than can be read back, and those that can say the
/// same again.
#[test]
fn the_list_of_services_is_read_back_the_same() {
    let from = nexmap_running::examples::office();
    let list = text(nexmap_export::services::table(&from));
    let asked = |p: &Preview| p.questions.iter().map(|q| q.name.clone()).collect::<Vec<_>>();
    let same = read(&list, &from);
    assert_eq!(table(&same).kind(), TableKind::Services);
    assert_eq!((asked(&same).len(), same.changes.as_slice()), (0, [].as_slice()));

    let mut to = Document::new("Back");
    let mut preview = read(&list, &to);
    // Two devices that the list only names as something that is needed.
    assert_eq!(asked(&preview), ["Printer", "Entrance"]);
    for question in preview.questions.clone() {
        let Source::Table(table) = &mut preview.source else { panic!("a table") };
        table.services.answer(&question.key, Some(Meant::NewMachine));
    }
    preview.refresh(&to);
    preview.apply(&mut to);
    let told = |list: &str| {
        let preview = read(list, &Document::new("Told"));
        let table = table(&preview);
        let kept = [
            "name",
            "kind",
            "runs_on",
            "address",
            "ports",
            "needs",
            "looked_after_by",
            "status",
            "notes",
            "better_with",
            "can_move_to",
        ];
        let kept: Vec<usize> =
            kept.iter().map(|k| table.headings().iter().position(|h| h == k).unwrap()).collect();
        table
            .rows()
            .iter()
            .map(|r| kept.iter().map(|c| r[*c].clone()).collect())
            .collect::<Vec<Vec<String>>>()
    };
    let back = text(nexmap_export::services::table(&to));
    for (before, after) in told(&list).iter().zip(told(&back)) {
        assert_eq!(*before, after);
    }
}

/// How many it takes, what it goes on without, and where else it can run.
#[test]
fn how_much_is_needed_is_read_back_the_same() {
    use nexmap_model::{Need, Service, Target};
    let mut from = Document::new("Three of a kind");
    let [one, two, three, cache] = ["DNS 1", "DNS 2", "DNS 3", "Cache"].map(|name| {
        let made = Service::new(name);
        let target = Target::service(made.id.clone());
        from.services.insert(made);
        target
    });
    let [host, spare] = ["host-1", "host-2"].map(|name| {
        let mut made = Device::new(DeviceType::Server, 0., 0., "l".into());
        made.name = name.into();
        let target = Target::device(made.id.clone());
        from.devices.insert(made);
        target
    });
    let of = |any: &[&Target], at_least, optional| Need {
        at_least,
        optional,
        ..Need::new(any.iter().map(|t| (*t).clone()).collect::<Vec<_>>())
    };
    let mut mail = Service::new("Mail");
    mail.runs_on = vec![host.clone(), spare.clone()];
    mail.needs = vec![
        of(&[&one, &two, &three], Some(2), None),
        of(&[&host], None, None),
        of(&[&cache], None, Some(true)),
    ];
    let mut shop = Service::new("Shop");
    shop.runs_on = vec![host.clone()];
    shop.needs = vec![of(&[&one, &two], None, Some(true)), of(&[&cache, &three], Some(2), None)];
    from.services.insert(mail);
    from.services.insert(shop);

    let list = text(nexmap_export::services::table(&from));
    let same = read(&list, &from);
    assert_eq!((same.questions.len(), same.changes.as_slice()), (0, [].as_slice()), "{list}");
    let mut to = Document::new("Back");
    let preview = read(&list, &to);
    assert_eq!((preview.questions.len(), preview.left_out.len()), (0, 0), "{list}");
    preview.apply(&mut to);
    let own = |name: &str| to.services.iter().find(|s| s.name == name).unwrap();
    let told = |name: &str| {
        let one = |n: &Need| (n.any_of.len(), n.at_least, n.is_optional());
        own(name).needs.iter().map(one).collect::<Vec<_>>()
    };
    assert_eq!(told("Mail"), [(3, Some(2), false), (1, None, false), (1, None, true)]);
    // "Cache and DNS 3" are two needs, which says the same.
    assert_eq!(told("Shop"), [(1, None, false), (1, None, false), (2, None, true)]);
    assert_eq!((own("Mail").runs_on.len(), own("Shop").runs_on.len()), (2, 1));
}

/// The order to start in, the word of the table, and names that nobody has explained.
#[test]
fn what_is_open_in_the_list_of_services_stays_open() {
    use nexmap_model::{Need, StartOrder};
    let mut from = nexmap_running::examples::office();
    let id = |name: &str| from.services.iter().find(|s| s.name == name).unwrap().id.clone();
    let (first, open) = (id("PostgreSQL"), id("Handbook"));
    from.services.update(first.as_str(), |s| {
        (s.start_order, s.priority) = (Some(StartOrder::First), Some("gold".into()));
    });
    from.services.update(open.as_str(), |s| {
        s.start_order = Some(StartOrder::Later);
        s.runs_on.clear();
        s.runs_on_named = Some("Bakcup host".into());
        s.needs.push(Need { named: Some("time server".into()), ..Need::new([]) });
    });
    let list = text(nexmap_export::services::table(&from));
    assert_eq!(read(&list, &from).changes, [], "{list}");

    let mut to = Document::new("Back");
    let preview = read(&list, &to);
    preview.apply(&mut to);
    let own = |name: &str| to.services.iter().find(|s| s.name == name).unwrap();
    let (first, open) = (own("PostgreSQL"), own("Handbook"));
    assert_eq!((&first.start_order, first.priority.as_deref()), (&Some(StartOrder::First), Some("gold")));
    assert_eq!((&open.start_order, open.open_place()), (&Some(StartOrder::Later), Some("Bakcup host")));
    assert!(open.needs.iter().any(|n| n.open_name() == Some("time server")), "{:?}", open.needs);
}

/// The last column of a list of devices is the place, and not the words typed in `location`. In a list
/// that nobody changed it says nothing new. A device goes to another place only where somebody ticks it.
#[test]
fn the_places_in_a_list_of_devices_are_read_back() {
    let mut design = Document::new("Finch Lane");
    let site = Location { id: "site".into(), ..Location::new("=Finch Lane", LocationKind::Site) };
    let desk = Location { parent_id: Some("site".into()), ..Location::new("Reception", LocationKind::Room) };
    let camera = |name: &str, words: &str, place: Option<&Id>| Device {
        name: name.into(),
        location: Some(words.to_owned()).filter(|w| !w.is_empty()),
        location_id: place.cloned(),
        ..Device::new(DeviceType::Camera, 0., 0., "l".into())
    };
    for device in [camera("CAM-1", "Entrance", Some(&desk.id)), camera("CAM-2", "", Some(&site.id))] {
        design.devices.insert(device);
    }
    design.locations.extend([site, desk]);
    let list = text(csv::inventory(&design, &Scope::Whole));
    assert!(list.contains("Finch Lane/Reception"), "{list}");
    let says = |list: &str| {
        let preview = read(list, &design);
        let changes: Vec<_> =
            preview.changes.into_iter().map(|c| (c.on, c.label, c.from, c.to, c.about)).collect();
        (changes, preview.left_out, preview.notes)
    };
    let bare: String = list.lines().map(|l| format!("{}\n", &l[..l.rfind(',').unwrap()])).collect();
    let without = says(&bare);
    assert_eq!(says(&list), without);
    assert!(without.0.iter().all(|change| !change.0), "{:?}", without.0);
    let moved = says(&list.replace("/Reception", "/Kitchen")).2;
    let note = "\"=Finch Lane/Kitchen\" is not one of your Places. Make it first if devices are to be in it.";
    assert_eq!(moved.last().map(String::as_str), Some(note));

    // Somebody has taken the first camera to the whole site.
    let changed = list.replace("Finch Lane/Reception", "Finch Lane");
    let mut preview = read(&changed, &design);
    let own = preview.changes.iter_mut().find(|c| c.section == "Places").unwrap();
    assert_eq!((own.label.as_str(), own.on, own.to.as_str()), ("CAM-1", false, "=Finch Lane"));
    assert_eq!(own.from.as_deref(), Some("=Finch Lane/Reception"));
    own.on = true;
    let mut after = design.clone();
    preview.apply(&mut after);
    let first = after.devices.at(0).unwrap();
    assert_eq!((after.devices.len(), &first.location_id), (2, &Some("site".into())));
    assert_eq!(first.location.as_deref(), Some("Entrance"));

    // One that stands on a floor plan stays where it stands, and that is said.
    let mut drawn = design.clone();
    let plan = nexmap_model::FloorPlan::new(
        Some(drawn.devices.at(0).unwrap().location_id.clone().unwrap()),
        90.,
        50.,
    );
    let what = nexmap_model::SpotThing::device(drawn.devices.at(0).unwrap().id.clone());
    drawn.spots.insert(nexmap_model::Spot::new(plan.id.clone(), what, nexmap_model::Point { x: 9., y: 9. }));
    drawn.floor_plans.insert(plan);
    let list = text(csv::inventory(&drawn, &Scope::Whole));
    assert!(read(&list, &drawn).changes.iter().all(|c| c.section != "Places"));
    let notes = read(&list.replace("Finch Lane/Reception", "Finch Lane"), &drawn).notes;
    let stands = "On its floor plan, CAM-1 stands in =Finch Lane/Reception.";
    assert!(notes.iter().any(|note| note.starts_with(stands)), "{notes:?}");

    // In a project that has the places, and in one that has none.
    let mut same = Document { devices: Default::default(), ..design.clone() };
    let mut fresh = Document::new("Another");
    for project in [&mut same, &mut fresh] {
        read(&list, project).apply(project);
    }
    let of = |d: &Document| -> Vec<_> {
        d.devices.iter().map(|d| (d.location.clone(), d.location_id.clone())).collect()
    };
    let words = |text: &str| Some(text.to_owned());
    let (site, desk) = (design.locations.at(0).unwrap(), design.locations.at(1).unwrap());
    assert_eq!(of(&same), [(words("Entrance"), Some(desk.id.clone())), (None, Some(site.id.clone()))]);
    assert_eq!(of(&fresh), [(words("Entrance"), None), (words("=Finch Lane"), None)]);
}
