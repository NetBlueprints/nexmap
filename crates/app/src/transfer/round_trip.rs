//! What the app shows and exports, its import understands.

use nexmap_export::{csv, diagram::Scope};
use nexmap_import::{Preview, Source, Table, TableKind, read_text};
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

/// The last column of a list of devices changes nothing: the import says the same as without it. It is
/// not taken for the words typed in `location`, and whoever has changed it is told.
#[test]
fn the_places_in_a_list_of_devices_change_nothing() {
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
    let notes = without.2;
    let moved = says(&list.replace("/Reception", "/Kitchen")).2;
    assert_eq!((&moved[..notes.len()], moved.len()), (&notes[..], notes.len() + 1), "{moved:?}");

    let mut fresh = Document::new("Another");
    read(&list, &fresh).apply(&mut fresh);
    let words: Vec<_> = fresh.devices.iter().map(|d| (d.location.as_deref(), &d.location_id)).collect();
    assert_eq!(words, [(Some("Entrance"), &None), (None, &None)]);
}
