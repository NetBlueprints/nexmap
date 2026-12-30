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
        let kept =
            ["name", "kind", "runs_on", "address", "ports", "needs", "looked_after_by", "status", "notes"];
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
