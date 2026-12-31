//! CSV tables of devices, links, subnets and VLANs.

// Helpers outside a test function may unwrap too.
#![allow(clippy::unwrap_used)]

mod common;
#[path = "common/vsdx.rs"]
#[allow(dead_code)]
mod vsdx;

use common::*;
use nexmap_import::{
    Field, Format, Group, ImportError, Preview, Source, Table, TableKind, limits, read, read_text,
};
use nexmap_model::{CableKind, Device, DeviceType, LinkMode, Location, LocationKind, Rack, Subnet, Vlan};

fn table(preview: &mut Preview) -> &mut Table {
    match &mut preview.source {
        Source::Table(table) => table,
        other => panic!("not a table: {other:?}"),
    }
}

#[test]
fn devices_keep_every_field_and_odd_rows_are_explained() {
    let csv = "Name,Type,Vendor,Model,Role,Location,Management IP,Notes\n\
        edge-rtr-1,Router,Acme,X100,WAN edge,\"HQ, row 2\",10.0.0.1/24,primary uplink\n\
        Widget,frobnicator,,,,,10.0.0.2,\n\
        ,switch,,,,,10.0.0.3,\n";
    let (doc, preview) = import_file(csv.as_bytes(), "devices.csv", &empty());
    assert_eq!(preview.format, Format::Table);
    let router = named(&doc, "edge-rtr-1");
    assert_eq!(router.device_type, DeviceType::Router);
    let fields = [&router.vendor, &router.model, &router.role, &router.location, &router.management_ip];
    assert_eq!(
        fields.map(Option::as_deref),
        [Some("Acme"), Some("X100"), Some("WAN edge"), Some("HQ, row 2"), Some("10.0.0.1/24")]
    );
    assert_eq!(router.notes.as_deref(), Some("primary uplink"));
    assert_eq!(named(&doc, "Widget").device_type, DeviceType::Generic);
    assert_eq!(preview.skipped, 1);
    assert!(said(&preview, "Row 3: \"frobnicator\" is not a type"));
    assert!(said(&preview, "Row 4 has no name"));
}

#[test]
fn a_row_is_named_by_its_number_in_the_sheet() {
    let csv = "Our kit;;\n\nName;Type;Notes\nsw-1;switch;\"two\nlines\"\n;;\n;switch;\n";
    let (_, preview) = import_file(csv.as_bytes(), "devices.csv", &empty());
    assert!(said(&preview, "Row 6 has no name"), "{:?}", preview.notes);
}

/// The names decide which device a list of links or cables means, so two of one name matter.
#[test]
fn a_name_that_is_there_already_is_said() {
    let csv = "Name,Type\nedge,router\nAP,access point\nap,access point\n";
    let (doc, preview) = import_file(csv.as_bytes(), "devices.csv", &empty());
    assert!(!said(&preview, "in your design"), "nothing is there yet");
    assert!(said(&preview, "1 name stands more than once in the table"));
    let (doc, preview) = import_file(b"Name,Type\nEdge,router\nnew,switch\n", "more.csv", &doc);
    assert!(said(&preview, "1 of these names is already in your design"));
    assert_eq!(doc.devices.len(), 4, "the one that is there waits to be ticked");
}

#[test]
fn each_row_says_what_is_there_already_or_twice() {
    let mut printer = device("Printer", DeviceType::Printer);
    printer.management_ip = Some("192.168.1.11/24".into());
    let doc = design(vec![printer], vec![], vec![]);
    let csv = "Name,IP\nprinter,192.168.1.11\nPrinter,192.168.1.12\nScanner,192.168.1.11\n\
        Tablet,192.168.1.40\nTablet,192.168.1.41\nA,10.0.0.1/24\nB,10.0.0.1\nC,10.0.0.2\n";
    let (_, preview) = import_file(csv.as_bytes(), "x.csv", &doc);
    let said: Vec<_> = preview.changes.iter().map(|c| (c.on, c.about.as_deref().unwrap_or(""))).collect();
    assert_eq!(
        said,
        [
            (false, "Already in your design"),
            (false, "Name is in your design"),
            (true, "Address is in your design"),
            (true, "Name is twice in the table"),
            (true, "Name is twice in the table"),
            (true, "Address is twice in the table"),
            (true, "Address is twice in the table"),
            (true, ""),
        ]
    );
}

#[test]
fn semicolons_tabs_byte_order_marks_and_windows_text_are_read() {
    for bytes in [
        b"name;type\r\nR1;router\r\n".to_vec(),
        b"\xef\xbb\xbfname\ttype\nR1\trouter".to_vec(),
        "\u{feff}name,type\nR1,router".encode_utf16().flat_map(u16::to_le_bytes).collect(),
    ] {
        let (doc, _) = import_file(&bytes, "x.csv", &empty());
        assert_eq!(named(&doc, "R1").device_type, DeviceType::Router);
    }
    let (doc, _) = import_file(b"name,type\nCaf\xe9,switch", "x.csv", &empty());
    assert_eq!(names(&doc), ["Caf\u{e9}"]);
}

#[test]
fn devices_do_not_overlap() {
    let csv = format!("name\n{}", (0..20).map(|i| format!("D{i}\n")).collect::<String>());
    let (doc, _) = import_file(csv.as_bytes(), "x.csv", &empty());
    let mut places: Vec<_> = doc.devices.iter().map(|d| (d.x as i64, d.y as i64)).collect();
    places.sort_unstable();
    places.dedup();
    assert_eq!(places.len(), 20);
}

#[test]
fn links_keep_their_ports_vlans_and_settings() {
    let doc = design(vec![switch("core-01", &[]), switch("acc-01", &[])], vec![], vec![]);
    let csv = "Source,Source Port,Target,Target Port,VLAN,Native VLAN,Mode,Speed,LAG,Circuit ID\n\
        core-01,Te1/0/2,ACC-01,Te1/1/1,\"10,20\",99,Trunk,10G,Po1,C-1";
    let (after, preview) = import_file(csv.as_bytes(), "links.csv", &doc);
    let link = after.links.at(0).unwrap();
    let fields = [&link.vlan, &link.native_vlan, &link.bandwidth, &link.lacp, &link.circuit_id];
    assert_eq!(
        fields.map(Option::as_deref),
        [Some("10,20"), Some("99"), Some("10G"), Some("Po1"), Some("C-1")]
    );
    assert_eq!(link.mode, Some(LinkMode::Trunk));
    assert_eq!(links(&after), ["acc-01:Te1/1/1 - core-01:Te1/0/2"]);
    assert_eq!(preview.notes, [""; 0]);
}

#[test]
fn a_mode_or_column_that_cannot_be_used_is_named() {
    let doc = design(vec![switch("a1", &[]), switch("b1", &[])], vec![], vec![]);
    let csv = "Source,Target,Mode,Cable length,Blank\na1,b1,routed,3m,";
    let (after, preview) = import_file(csv.as_bytes(), "links.csv", &doc);
    assert_eq!(after.links.at(0).unwrap().mode, None);
    assert_eq!(
        preview.notes,
        [
            "Row 2: mode \"routed\" is not access or trunk, so it was left blank.",
            "The column \"Cable length\" is not matched to a field, so is not used.",
        ]
    );
}

#[test]
fn a_link_to_an_unknown_device_is_skipped() {
    let doc = design(vec![switch("R1", &[]), switch("SW1", &[])], vec![], vec![]);
    let (after, preview) = import("source,target\nR1,SW1\nR1,Ghost\n,SW1", &doc);
    assert_eq!((after.links.len(), preview.skipped), (1, 2));
    assert_eq!(preview.left_out[0], "Row 3: there is no device called Ghost, so the link was skipped.");
    assert_eq!(
        preview.left_out[1],
        "Row 4: there is no device called (blank source), so the link was skipped."
    );
}

#[test]
fn a_name_that_two_devices_share_is_never_guessed_at() {
    let hq = Device { location: Some("HQ".into()), ..device("core", DeviceType::Router) };
    let other = Device { management_ip: Some("10.9.0.2".into()), ..switch("core", &[]) };
    let mut devices = vec![hq, other, switch("edge", &[])];
    let csv = "source,target\ncore,edge";
    for _ in 0..2 {
        let (after, preview) = import(csv, &design(devices.clone(), vec![], vec![]));
        assert_eq!(after.links.len(), 0);
        assert!(
            preview.left_out[0].starts_with("Row 2: \"core\" matches 2 devices: "),
            "{}",
            preview.left_out[0]
        );
        assert!(preview.left_out[0].contains("core (Router, HQ)"));
        assert!(preview.left_out[0].contains("core (Switch, 10.9.0.2)"));
        assert!(preview.left_out[0].ends_with("Give those devices different names and try again."));
        devices.reverse();
    }
}

#[test]
fn an_exact_name_beats_one_that_differs_in_case_or_spacing() {
    let (lower, upper, edge) = (switch("core", &[]), switch("CORE", &[]), switch("Edge  SW 1", &[]));
    let doc = design(vec![lower.clone(), upper.clone(), edge], vec![], vec![]);
    let (after, preview) = import("source,target\ncore,edge sw 1\nCORE,EDGE SW 1\nCore,edge sw 1", &doc);
    let sources: Vec<_> = after.links.iter().map(|l| l.source_id.clone()).collect();
    assert_eq!(sources, [lower.id, upper.id]);
    assert_eq!(preview.skipped, 1);
}

#[test]
fn subnets_are_read_with_or_without_a_usable_vlan() {
    let csv = "cidr,gateway,vlan_id,name\n10.0.0.0/24,10.0.0.1,10,Servers\n10.0.1.0/24,,VLAN-ten,\n10.0.2.0/24,,1e1,\n,,5,";
    let (doc, preview) = import(csv, &empty());
    let subnets: Vec<_> = doc.subnets.iter().map(|s| (s.cidr.as_str(), s.vlan_id)).collect();
    assert_eq!(subnets, [("10.0.0.0/24", Some(10)), ("10.0.1.0/24", None), ("10.0.2.0/24", None)]);
    let first = doc.subnets.at(0).unwrap();
    assert_eq!((first.gateway.as_deref(), first.name.as_deref()), (Some("10.0.0.1"), Some("Servers")));
    assert_eq!(preview.skipped, 1);
    assert!(said(&preview, "Row 3: VLAN \"VLAN-ten\" is not a number, so 10.0.1.0/24 is added without one."));
}

#[test]
fn vlans_with_impossible_numbers_are_kept_or_skipped_as_they_deserve() {
    let csv = "vlan_id,name,zone\nVLAN-ten,A,\n10.5,C,\n 10 ,Voice,Floor 1\n5000,F,\n20,,";
    let (doc, preview) = import(csv, &empty());
    let vlans: Vec<_> = doc.vlans.iter().map(|v| (v.vlan_id, v.name.as_str())).collect();
    assert_eq!(vlans, [(10, "Voice"), (5000, "F"), (20, "VLAN 20")]);
    assert_eq!(preview.skipped, 2);
    assert!(said(&preview, "VLAN 5000 is outside 1 to 4094"));
}

#[test]
fn what_the_design_already_has_is_not_added_again() {
    let mut doc = design(vec![], vec![], vec![Vlan::new(10, "Users"), Vlan::new(20, "Voice")]);
    let preview = read_text("vlan,name\n10,users\n20,Phones\n30,Guest", &doc).unwrap();
    let groups: Vec<_> = preview.changes.iter().map(|c| (c.group, c.on, c.label.as_str())).collect();
    assert_eq!(groups, [(Group::Conflict, false, "VLAN 20 name"), (Group::New, true, "VLAN 30")]);
    assert_eq!(preview.skipped, 1);

    doc.subnets.insert(Subnet::new("10.0.0.0/24"));
    let preview = read(b"cidr\n10.0.0.7/24\n10.0.1.0/24", Some("x.csv"), &doc).unwrap();
    assert_eq!((preview.changes.len(), preview.skipped), (1, 1));
}

#[test]
fn columns_and_kind_can_be_matched_by_hand() {
    let mut preview = read(b"box,what,extra\nR1,router,x", Some("x.csv"), &empty()).unwrap();
    assert!(preview.changes.is_empty());
    assert_eq!(preview.skipped, 1);
    assert!(said(&preview, "Choose which column holds \"Name\""));
    let t = table(&mut preview);
    assert_eq!((t.kind(), t.missing_column()), (TableKind::Devices, Some(Field::Name)));
    t.set_column(Field::Name, Some(0));
    t.set_column(Field::Type, Some(1));
    t.set_column(Field::Notes, Some(99));
    assert_eq!(t.unused_columns(), ["extra"]);
    preview.refresh(&empty());
    let doc = applied(&preview, &empty());
    assert_eq!(named(&doc, "R1").device_type, DeviceType::Router);

    let t = table(&mut preview);
    t.set_kind(TableKind::Vlans);
    t.set_column(Field::Vlan, Some(0));
    preview.refresh(&empty());
    assert!(preview.changes.is_empty());
    assert!(said(&preview, "is not a number"));
}

#[test]
fn a_file_name_settles_only_what_the_contents_do_not() {
    let read_as = |text: &str, name: &str| read(text.as_bytes(), Some(name), &empty()).map(|p| p.format);
    assert_eq!(read_as("name,type\nsw1,switch", "devices.txt"), Ok(Format::Table));
    assert_eq!(read_as("just some prose about my network", "notes.txt"), Err(ImportError::NoCommandOutput));
    assert_eq!(read_as("Dear all, the network is down.", "mail"), Err(ImportError::Unrecognised));
    assert_eq!(read_as(CDP_DETAIL_IOS, "capture.anything"), Ok(Format::CommandOutput));
    // A CSV is never read as command output.
    assert_eq!(read_as("name,notes\nsw1,\"interface Gi1/0/1\"", "x.csv"), Ok(Format::Table));
    assert_eq!(read_as("", "x.csv"), Err(ImportError::Empty));
    assert_eq!(read_as(" \n ", "x.txt"), Err(ImportError::Empty));
}

#[test]
fn a_table_of_many_rows_is_cut_and_says_so() {
    let csv = format!("vlan,name\n{}", "7,x\n".repeat(limits::MAX_ROWS + 5));
    let preview = read(csv.as_bytes(), Some("x.csv"), &empty()).unwrap();
    assert_eq!(preview.changes.len(), limits::MAX_ROWS);
    assert!(said(&preview, "Only the first 50,000 rows were read"));
}

#[test]
fn a_look_comes_from_its_own_column_or_with_the_type() {
    let csv = "name,type,look\ncam1,camera,Dome\ncam2,Dome camera,\nsw1,switch,48-port\nsw2,switch,wobbly\n";
    let (doc, preview) = import_file(csv.as_bytes(), "x.csv", &empty());
    assert!(said(&preview, "\"wobbly\" is not a look NexMap knows for sw2"));
    let look = |name: &str| named(&doc, name).look.clone();
    assert_eq!((look("cam1").as_deref(), look("cam2").as_deref()), (Some("dome"), Some("dome")));
    assert_eq!((look("sw1").as_deref(), look("sw2")), (Some("rack-48"), None));
}

/// "Left out (2)" listed rows that were added too, and one without a name came after later ones.
#[test]
fn what_is_added_with_a_remark_is_not_listed_as_left_out() {
    let csv = "name,type,look,status,qty\n\
        a,toaster oven,,,\n,switch,,,\nb,switch,wobbly,,\nc,switch,,asleep,\nd,switch,,,0\ne,switch,,,1.5\n";
    let (doc, preview) = import_file(csv.as_bytes(), "x.csv", &empty());
    assert_eq!(doc.devices.len(), 4);
    let rows = |lines: &[String]| -> Vec<char> {
        lines.iter().map(|l| l.strip_prefix("Row ").unwrap().chars().next().unwrap()).collect()
    };
    assert_eq!((rows(&preview.left_out), preview.skipped), (vec!['3', '6'], 2));
    assert_eq!((rows(&preview.notes), preview.amounts), (vec!['2', '4', '5', '7'], 2));
}

#[test]
fn a_tablet_is_found_by_that_word_and_not_by_smartphone() {
    let csv = "name,type\nt1,Tablet\nt2,tablets\np1,Smartphone\np2,mobile\n";
    let (doc, preview) = import_file(csv.as_bytes(), "x.csv", &empty());
    assert_eq!(preview.notes, Vec::<String>::new());
    let found = |word: &str| -> Vec<&str> {
        let plays = |d: &&Device| nexmap_engine::rules::plays(d, word);
        doc.devices.iter().filter(plays).map(|d| d.name.as_str()).collect()
    };
    assert_eq!(found("tablet"), ["t1", "t2"]);
    assert_eq!(found("smartphone"), ["p1", "p2"]);
    assert_eq!(found("mobile").len(), 4);
}

#[test]
fn links_between_ports_that_do_not_fit_come_in_and_are_reported() {
    let mut design = nexmap_model::Document::new("Import");
    let read = |text: &str, design: &nexmap_model::Document| nexmap_import::read_text(text, design).unwrap();
    read("Name,Type\nups-1,UPS\nsw-1,Switch\n", &design).apply(&mut design);
    let table =
        "From device,From port,To device,To port\nups-1,C13-1,sw-1,Gi1/0/1\nups-1,Mgmt,sw-1,Gi1/0/2\n";
    let preview = read(table, &design);
    let said = preview.notes.iter().find(|n| n.contains("do not fit")).expect("a note");
    assert!(said.starts_with("1 link joins ports that do not fit. It is brought in as it is"), "{said}");
    assert!(said.contains("C13-1 is a C13 outlet."), "{said}");
    preview.apply(&mut design);
    assert_eq!(design.links.len(), 2);
}

#[test]
fn ports_come_with_their_connector_and_module() {
    let doc = design(vec![switch("SW1", &["Gi1/0/1"])], vec![], vec![]);
    // As NetBox lists interfaces.
    let csv = "Device,Name,Type,Speed (Kbps),Description\n\
        SW1,GigabitEthernet1/0/1,1000BASE-T (1GE),1000000,Printer\n\
        SW1,Te1/1/1,SFP+ (10GE),10000000,\n\
        SW1,Te1/1/2,10gbase-x-sfpp,,\n\
        SW1,Vlan10,Virtual,,\n\
        SW9,Gi1/0/1,1000BASE-T (1GE),,\n\
        SW1,Te1/1/2,10gbase-x-sfpp,,\n";
    let (after, preview) = import_file(csv.as_bytes(), "ports.csv", &doc);
    let sw = named(&after, "SW1");
    let seen: Vec<_> = sw
        .interfaces
        .iter()
        .map(|p| (p.name.as_str(), p.kind.as_deref(), p.speed.as_deref(), p.notes.as_deref()))
        .collect();
    assert_eq!(
        seen,
        [
            ("Gi1/0/1", Some("RJ45"), Some("1G"), Some("Printer")),
            ("Te1/1/1", Some("SFP+"), Some("10G"), None),
            ("Te1/1/2", Some("SFP+"), None, None),
        ]
    );
    let notes = [&preview.left_out[..], &preview.notes].concat().join("\n");
    for want in ["1 virtual port was left out", "no device called SW9", "is in the table twice"] {
        assert!(notes.contains(want), "{notes}");
    }

    // Our own list, with the module by its name.
    let csv = "device,port,connector,module,speed,vlan,side\n\
        SW1,Te1/1/1,SFP+,\"SFP+ module, 10G short range (10GBASE-SR)\",10G,20,front\n\
        SW1,Te1/1/9,,SFP-10G-LR,,,rear\n";
    let (after, _) = import_file(csv.as_bytes(), "ports.csv", &after);
    let port = |name: &str| named(&after, "SW1").interfaces.iter().find(|p| p.name == name).unwrap().clone();
    let one = port("Te1/1/1");
    assert_eq!(
        (one.module.as_deref(), one.vlan, one.speed.as_deref()),
        (Some("10gbase-sr"), Some(20), Some("10G"))
    );
    let two = port("Te1/1/9");
    assert_eq!((two.kind.as_deref(), two.module.as_deref()), (Some("SFP+"), Some("10gbase-lr")));
    assert_eq!(two.side, Some(nexmap_model::Face::Rear));

    // A port that says something else waits for a decision.
    let (kept, preview) = import_file(b"device,port,connector\nSW1,Te1/1/1,RJ45\n", "ports.csv", &after);
    assert_eq!(preview.changes[0].group, Group::Conflict);
    assert!(kept == after);
}

#[test]
fn links_find_the_ports_they_name() {
    let doc = design(["A", "B"].map(|name| switch(name, &["Gi1/0/1"])).into(), vec![], vec![]);
    let (after, _) =
        import_file(b"from,from port,to,to port\nA,GigabitEthernet1/0/1,B,Gi9/9\n", "links.csv", &doc);
    let link = after.links.iter().next().unwrap();
    assert_eq!(link.source_iface_id.as_ref(), Some(&named(&doc, "A").interfaces[0].id));
    assert_eq!((link.target_iface_id.as_ref(), link.target_interface.as_deref()), (None, Some("Gi9/9")));
}

#[test]
fn patch_cables_come_in_with_kind_length_and_label() {
    let mut sw = switch("sw-1", &["Gi1/0/1", "Gi1/0/2", "Te1/1/1"]);
    let mut other = switch("sw-2", &["Gi1/0/1", "Gi1/0/2", "Te1/1/1"]);
    for device in [&mut sw, &mut other] {
        for port in &mut device.interfaces {
            port.kind = Some(if port.name.starts_with("Te") { "SFP+" } else { "RJ45" }.into());
        }
    }
    let doc = design(vec![sw, other], vec![], vec![]);
    let csv = "From device,From port,To device,To port,Kind,Length,Label,Colour\n\
        sw-1,GigabitEthernet1/0/1,sw-2,Gi1/0/1,Cat 6,3 m,C-001,green\n\
        SW-1,Te1/1/1,sw-2,Te1/1/1,DAC,50 cm,,\n\
        sw-1,Gi1/0/1,sw-2,Gi1/0/2,,,,\n\
        sw-1,Gi1/0/2,sw-9,Gi1/0/2,,,,\n\
        sw-1,Gi1/0/2,sw-2,Gi7/0/2,,,,\n\
        sw-1,Gi1/0/2,sw-2,,,,,\n\
        sw-2,Gi1/0/1,sw-1,Gi1/0/1,,,,\n\
        sw-1,Gi1/0/2,sw-2,Gi1/0/2,string,long,,\n";
    let (after, preview) = import_file(csv.as_bytes(), "cables.csv", &doc);
    let Source::Table(table) = &preview.source else { panic!("a table") };
    assert_eq!(table.kind(), TableKind::Cables);
    assert_eq!((preview.totals().cables, preview.skipped), (3, 5));
    let cables: Vec<_> = after.rack_cables.iter().collect();
    assert_eq!((cables[0].label.as_deref(), cables[0].color.as_str()), (Some("C-001"), "#059669"));
    assert!((cables[0].length_ft.unwrap() * 0.3048 - 3.).abs() < 0.01);
    assert!((cables[1].length_ft.unwrap() * 0.3048 - 0.5).abs() < 0.01);
    assert_eq!(cables[1].kind, Some(CableKind::Dac), "said is said, whatever its length becomes");
    assert_eq!((&cables[2].kind, cables[2].length_ft), (&None, None));
    let notes = [&preview.left_out[..], &preview.notes].concat().join("\n");
    for want in [
        "sw-1 Gi1/0/1 has a cable already",
        "no device called sw-9",
        "sw-2 has no port Gi7/0/2",
        "no port of sw-2 is named",
        "is cabled already",
        "\"string\" is not a kind of cable NexMap knows",
        "\"long\" is no length",
    ] {
        assert!(notes.contains(want), "{want}: {notes}");
    }
    // The same table again brings nothing.
    let (again, _) = import_file(csv.as_bytes(), "cables.csv", &after);
    assert_eq!(again.rack_cables.len(), 3);
}

#[test]
fn both_ends_may_be_in_one_column_and_feet_in_the_heading() {
    let doc = design(vec![switch("a:b", &["Eth1:1"]), switch("c", &["Eth2"])], vec![], vec![]);
    let (after, preview) =
        import_file(b"color,from,to,length_ft\n2563eb,a:b:Eth1:1,c:Eth2,10\n", "x.csv", &doc);
    let cable = after.rack_cables.iter().next().unwrap_or_else(|| panic!("{:?}", preview.notes));
    assert_eq!((cable.color.as_str(), cable.length_ft), ("#2563eb", Some(10.)));
}

#[test]
fn four_legs_of_a_breakout_share_a_port_and_a_fifth_does_not() {
    let mut doc = design(
        vec![switch("spine", &["Q1"]), switch("leaf", &["T1", "T2", "T3", "T4", "T5"])],
        vec![],
        vec![],
    );
    let ids: Vec<_> = doc.devices.iter().map(|d| d.id.clone()).collect();
    for id in ids {
        doc.devices.update(id.as_str(), |d| {
            for port in &mut d.interfaces {
                port.kind = Some(if port.name == "Q1" { "QSFP28" } else { "SFP28" }.into());
            }
        });
    }
    let rows: String = (1..=5).map(|n| format!("spine,Q1,leaf,T{n},3 m\n")).collect();
    let csv = format!("from,from port,to,to port,length\n{rows}");
    let (after, preview) = import_file(csv.as_bytes(), "cables.csv", &doc);
    assert_eq!((after.rack_cables.len(), preview.skipped), (4, 1));
}

#[test]
fn what_comes_in_goes_under_the_drawing_and_not_under_gear_that_is_only_in_a_rack() {
    let mut start = empty();
    let layer = start.layers.at(0).map(|l| l.id.clone()).unwrap();
    start.devices.insert(Device::new(DeviceType::Switch, 300., 200., layer.clone()));
    // Gear that waits in a rack, and a note that is on the drawing of a rack only.
    start.devices.insert(Device::new(DeviceType::Ups, -9999., -9999., layer.clone()));
    let mut note = nexmap_model::CanvasObject::text(5000., 5000., "for the rack", layer);
    if let nexmap_model::ObjectContent::Text { rack_scope, .. } = &mut note.content {
        *rack_scope = Some("r1".into());
    }
    start.objects.insert(note);
    let (doc, _) = import_file(b"name\nD1\nD2", "x.csv", &start);
    let at = ["D1", "D2"].map(|name| named(&doc, name)).map(|d| (d.x, d.y));
    assert!(at.iter().all(|(x, y)| (300. ..700.).contains(x) && (200. ..500.).contains(y)), "{at:?}");
}

#[test]
fn a_table_puts_devices_in_places_that_are_there() {
    let mut start = empty();
    let site = Location::new("Harbour", LocationKind::Site);
    let [lab, store] = ["Lab", "Store"]
        .map(|name| Location { parent_id: Some(site.id.clone()), ..Location::new(name, LocationKind::Room) });
    let rack = Rack { location_id: Some(lab.id.clone()), ..Rack::new("R1", 42) };
    let mut own = |name: &str, place: Option<&Location>, rack: Option<&Rack>| {
        let mut device = Device::new(DeviceType::Camera, 0., 0., "l".into());
        device.name = name.into();
        (device.location_id, device.rack_id) = (place.map(|p| p.id.clone()), rack.map(|r| r.id.clone()));
        start.devices.insert(device);
    };
    own("nowhere", None, None);
    own("lab", Some(&lab), None);
    own("racked", None, Some(&rack));
    own("twin", Some(&lab), None);
    own("twin", Some(&store), None);
    let ids = [lab.id.clone(), store.id.clone()];
    start.locations.extend([site, lab, store]);
    let [lab, store] = ids;
    start.racks.insert(rack);
    let csv = "Name,Place\nnew,Harbour/Store\nNowhere,harbour / store\nlab,Harbour/Store\nracked,Harbour/Store\n\
        twin,Harbour\nother,Harbour/Attic\nlast,\n";
    let preview = read(csv.as_bytes(), Some("x.csv"), &start).unwrap();
    let places: Vec<_> = preview.changes.iter().filter(|c| c.section == "Places").collect();
    let told: Vec<_> =
        places.iter().map(|c| (c.label.as_str(), c.on, c.from.as_deref(), c.to.as_str())).collect();
    let to = "Harbour/Store";
    assert_eq!(told, [("nowhere", true, None, to), ("lab", false, Some("Harbour/Lab"), to)]);
    for note in [
        "racked is in the rack R1, and stays with it.",
        "twin is there more than once",
        "\"Harbour/Attic\" is not one of your Places.",
    ] {
        assert!(said(&preview, note), "{note}: {:?}", preview.notes);
    }
    let mut doc = start.clone();
    preview.apply(&mut doc);
    let at = |name: &str| named(&doc, name).location_id.clone();
    assert_eq!([at("new"), at("nowhere"), at("lab")], [Some(store.clone()), Some(store), Some(lab)]);
    assert_eq!((at("other"), named(&doc, "other").location.as_deref()), (None, Some("Harbour/Attic")));
}

#[test]
fn thousands_of_devices_come_in_about_as_wide_as_high() {
    let csv = format!("name\n{}", (0..2000).map(|i| format!("D{i}\n")).collect::<String>());
    let (doc, _) = import_file(csv.as_bytes(), "x.csv", &empty());
    let far = |of: fn(&Device) -> f64| doc.devices.iter().map(of).fold(0., f64::max);
    let (wide, high) = (far(|d| d.x), far(|d| d.y));
    assert!(wide < high * 1.5 && high < wide * 1.5, "{wide} by {high}");
    let places: std::collections::HashSet<_> = doc.devices.iter().map(|d| (d.x as i64, d.y as i64)).collect();
    assert_eq!(places.len(), 2000);
}

// The lists of somebody who had never seen NexMap.

const INVENTORY: &[u8] = include_bytes!("first/devices.csv");
const WORKBOOK: &[u8] = include_bytes!("first/devices.xlsx");
const PATCHING: &[u8] = include_bytes!("first/cables.csv");

#[test]
fn a_list_of_what_a_company_has_is_read_at_once() {
    let (doc, preview) = import_file(INVENTORY, "devices.csv", &empty());
    assert_eq!((doc.devices.len(), preview.skipped), (250, 0));
    let phone = named(&doc, "PHN-030");
    let fields = [&phone.vendor, &phone.model, &phone.location, &phone.management_ip];
    let expected = [Some("Yealink"), Some("T46U"), Some("Head Office, Second"), Some("10.1.30.50")];
    assert_eq!(fields.map(Option::as_deref), expected);
    let core = named(&doc, "SW-HO-CORE");
    assert_eq!(core.location.as_deref(), Some("Head Office, Ground, Comms room"));
    assert_eq!(named(&doc, "SCN-002").notes.as_deref(), Some("ask Priya"));
    assert!(said(&preview, "The columns \"VLAN\", \"Connected to\", \"Dept\", \"Bought\" are not matched"));

    // Another column for the place is that column alone.
    let mut preview = read(INVENTORY, Some("devices.csv"), &empty()).unwrap();
    table(&mut preview).set_column(Field::Location, Some(4));
    preview.refresh(&empty());
    let mut doc = empty();
    preview.apply(&mut doc);
    assert_eq!(named(&doc, "PHN-030").location.as_deref(), Some("Second"));
}

#[test]
fn a_workbook_is_the_same_as_the_list_saved_from_it() {
    let (from_csv, _) = import_file(INVENTORY, "devices.csv", &empty());
    let (doc, preview) = import_file(WORKBOOK, "devices.xlsx", &empty());
    assert_eq!(preview.format, Format::Table);
    let what = |doc: &nexmap_model::Document| {
        let mut all: Vec<_> = doc
            .devices
            .iter()
            .map(|d| (d.name.clone(), d.device_type.clone(), d.model.clone(), d.location.clone()))
            .collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        all
    };
    assert_eq!(what(&doc), what(&from_csv));
}

#[test]
fn a_workbook_as_excel_writes_it_is_read() {
    let file = vsdx::zip(&[
        (
            "xl/workbook.xml",
            br#"<workbook xmlns:r="x"><sheets><sheet name="Old" state="hidden" r:id="r1"/><sheet name="Kit &amp; more" r:id="r2"/><sheet name="To do" r:id="r3"/></sheets></workbook>"#.as_slice(),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            br#"<Relationships><Relationship Id="r1" Target="worksheets/a.xml"/><Relationship Id="r2" Target="/xl/worksheets/b.xml"/><Relationship Id="r3" Target="worksheets/c.xml"/></Relationships>"#.as_slice(),
        ),
        (
            "xl/sharedStrings.xml",
            br#"<sst><si><t>Name</t></si><si><r><rPr/><t>Serial </t></r><r><t>no</t></r></si><si><t>Warranty</t></si><si><t>nas-1</t></si></sst>"#.as_slice(),
        ),
        (
            "xl/styles.xml",
            br#"<styleSheet><numFmts><numFmt numFmtId="170" formatCode="[Red]dd/mm/yyyy"/></numFmts><cellXfs><xf numFmtId="0"/><xf numFmtId="170"/></cellXfs></styleSheet>"#.as_slice(),
        ),
        ("xl/worksheets/a.xml", b"<worksheet><sheetData><row><c><v>1</v></c></row></sheetData></worksheet>".as_slice()),
        ("xl/worksheets/c.xml", br#"<worksheet><sheetData><row><c t="inlineStr"><is><t>Label the cables</t></is></c></row></sheetData></worksheet>"#.as_slice()),
        (
            "xl/worksheets/b.xml",
            br#"<worksheet><cols><col/></cols><sheetData>
                <row r="1"><c r="A1" t="inlineStr"><is><t>Our kit, 2026</t></is></c></row>
                <row r="3"><c r="A3" t="s"><v>0</v></c><c r="C3" t="s"><v>1</v></c><c r="D3" t="s"><v>2</v></c></row>
                <row r="4"><c r="A4" t="s"><v>3</v></c><c r="B4" t="e"><v>#N/A</v></c><c r="C4"><v>40017</v></c><c r="D4" s="1"><f>TODAY()</f><v>46383</v></c></row>
                <row r="7"><c r="C7"><v>40018</v></c></row>
                </sheetData></worksheet>"#.as_slice(),
        ),
    ]);
    let (doc, preview) = import_file(&file, "kit.xlsx", &empty());
    assert!(said(&preview, "Row 7 has no name"), "{:?}", preview.notes);
    let nas = named(&doc, "nas-1");
    let fields = [&nas.serial, &nas.warranty_expiry].map(Option::as_deref);
    assert_eq!(fields, [Some("40017"), Some("2026-12-27")]);
    assert!(
        said(&preview, "This is the sheet \"Kit & more\". The 1 other sheet is not read."),
        "{:?}",
        preview.notes
    );
}

#[test]
fn the_sheet_with_a_table_is_read_and_another_can_be_chosen() {
    let file = vsdx::workbook(&[
        ("Read me", &[&["All we have"], &["Ask the office"]], &[]),
        (
            "Kit",
            &[&["Room", "Name", "Type"], &["Cellar", "sw-1", "switch"], &["", "nas-1", "nas"]],
            &["A2:A3"],
        ),
        ("Networks", &[&["VLAN", "Name"], &["10", "Office"]], &["A1:XFD1048576", "bad", "B9:A1"]),
    ]);
    let (doc, mut preview) = import_file(&file, "kit.xlsx", &empty());
    // A cell that spans two rows says it for both.
    assert_eq!(
        ["sw-1", "nas-1"].map(|n| named(&doc, n).location.clone()),
        [Some("Cellar".into()), Some("Cellar".into())]
    );
    assert!(said(&preview, "This is the sheet \"Kit\". The 2 other sheets are not read."));
    assert_eq!(
        (table(&mut preview).sheets().join(", "), table(&mut preview).sheet()),
        ("Read me, Kit, Networks".to_owned(), 1)
    );
    table(&mut preview).set_sheet(2);
    preview.refresh(&empty());
    assert_eq!((table(&mut preview).kind(), preview.totals().vlans), (TableKind::Vlans, 1));
}

#[test]
fn what_is_no_table_and_no_drawing_says_what_to_do() {
    let why = |bytes: &[u8], name: &str| read(bytes, Some(name), &empty()).unwrap_err().to_string();
    let old = [0xd0, 0xcf, 0x11, 0xe0, 0, 0, 0, 0];
    let other = vsdx::zip(&[("content.xml", b"<a/>")]);
    for words in [why(&old, "kit.XLS"), why(&old, "kit.xlsx"), why(&other, "kit.ods")] {
        assert!(words.contains("CSV") && words.contains("copy the cells and paste them here"), "{words}");
        assert!(!words.contains("Visio"), "{words}");
    }
    assert!(why(&old, "plan.vsd").contains("Visio"));
}

#[test]
fn a_list_of_cables_whose_ports_are_not_there_makes_them_or_becomes_links() {
    let (doc, _) = import_file(INVENTORY, "devices.csv", &empty());
    let mut preview = read(PATCHING, Some("cables.csv"), &doc).unwrap();
    assert_eq!((preview.totals().cables, preview.missing_ports), (0, 248));

    table(&mut preview).make_ports = true;
    preview.refresh(&doc);
    assert_eq!(
        (preview.totals().cables, preview.missing_ports, preview.skipped),
        (248, 0, 0),
        "{:?}",
        preview.notes
    );
    let mut with_cables = doc.clone();
    preview.apply(&mut with_cables);
    assert_eq!(with_cables.rack_cables.len(), 248);
    let first = with_cables.rack_cables.at(0).unwrap();
    let port = |end: &nexmap_model::PortRef| {
        let device = with_cables.devices.get(end.device_id.as_str()).unwrap();
        format!("{} {}", device.name, device.interface(end.iface_id.as_str()).unwrap().name)
    };
    assert_eq!([port(&first.a_end), port(&first.b_end)], ["SW-HO-CORE 49", "SW-HO-1F 49"]);
    // A cable goes only with its ports.
    let new_port = preview.changes.iter_mut().find(|c| c.label == "49" && c.section == "SW-HO-1F").unwrap();
    new_port.on = false;
    assert_eq!(preview.totals().cables, 247);

    table(&mut preview).set_kind(TableKind::Links);
    preview.refresh(&doc);
    let mut with_links = doc.clone();
    preview.apply(&mut with_links);
    assert_eq!(with_links.links.len(), 248);
    let link = with_links.links.at(0).unwrap();
    assert_eq!(link.source_interface.as_deref(), Some("49"));
}

#[test]
fn a_list_of_devices_with_what_each_is_connected_to_gives_links_too() {
    let (doc, _) = import_file(INVENTORY, "devices.csv", &empty());
    let mut preview = read(INVENTORY, Some("devices.csv"), &doc).unwrap();
    assert_eq!(table(&mut preview).kind(), TableKind::Devices);
    table(&mut preview).set_kind(TableKind::Links);
    preview.refresh(&doc);
    let link = preview.changes.iter().find(|c| c.label.starts_with("PHN-030")).unwrap();
    assert_eq!(link.label, "PHN-030 ↔ SW-HO-2F");
}

/// It is named, left out, and comes in when somebody says so.
#[test]
fn what_looks_like_a_password_stays_out_until_it_is_ticked() {
    let csv = "Name;Type;Password;Notes\nsw-3;switch;hunter2;up\nsw-4;switch;hunter2;Hall, admin pw: hunter2\nsw-5;switch;;Password: ask Robin\n";
    let mut preview = read(csv.as_bytes(), Some("a.csv"), &empty()).unwrap();
    let told: Vec<&str> = preview.withheld.iter().map(|w| w.words.as_str()).collect();
    assert_eq!(told, ["Row 3, notes: admin pw: …"]);
    let notes = |preview: &Preview, name: &str| {
        let mut doc = empty();
        preview.apply(&mut doc);
        named(&doc, name).notes.clone()
    };
    assert_eq!(notes(&preview, "sw-4").as_deref(), Some("Hall"));
    assert_eq!(notes(&preview, "sw-5").as_deref(), Some("Password: ask Robin"));
    let id = preview.withheld[0].id.clone();
    preview.keep(&id, true);
    preview.refresh(&empty());
    assert!(preview.withheld[0].keep);
    assert_eq!(notes(&preview, "sw-4").as_deref(), Some("Hall, admin pw: hunter2"));

    // The column itself comes in for nobody who has not asked for it twice.
    table(&mut preview).set_column(Field::Notes, Some(2));
    preview.refresh(&empty());
    assert_eq!(preview.withheld[0].words, "The column \"Password\"");
    assert!(table(&mut preview).samples(Field::Notes).is_empty());
    assert_eq!(notes(&preview, "sw-3"), None);
    let id = preview.withheld[0].id.clone();
    preview.keep(&id, true);
    preview.refresh(&empty());
    assert_eq!(notes(&preview, "sw-3").as_deref(), Some("hunter2"));
}

#[test]
fn a_list_as_a_company_has_it_is_read_in_a_moment_and_loses_nothing() {
    let (_, preview) = import_file(INVENTORY, "devices.csv", &empty());
    assert_eq!(preview.withheld, []);
    let line = format!("name,notes\nsw-1,{}\n", "DB_PASS=a1 ".repeat(100_000));
    let began = std::time::Instant::now();
    let (doc, _) = import_file(line.as_bytes(), "a.csv", &empty());
    assert!(began.elapsed().as_secs() < 20 && names(&doc) == ["sw-1"]);
}

#[test]
fn a_row_that_is_a_password_stays_out_as_a_whole() {
    let csv = "Name,Type,Notes\nsw-1,switch,up\nWi-Fi password,other,hunter2\nAdmin password,,sunflower\nPassword safe,server,on vault-01\n";
    let mut preview = read(csv.as_bytes(), Some("a.csv"), &empty()).unwrap();
    let told: Vec<&str> = preview.withheld.iter().map(|w| w.words.as_str()).collect();
    assert_eq!(told, ["Row 3, Wi-Fi password: …", "Row 4, Admin password: …"]);
    let made = |preview: &Preview| {
        let mut doc = empty();
        preview.apply(&mut doc);
        assert_eq!(preview.totals().devices, doc.devices.len());
        doc
    };
    assert_eq!(names(&made(&preview)), ["Password safe", "sw-1"]);
    let shown: String = preview.changes.iter().map(|c| format!("{} {}\n", c.label, c.to)).collect();
    assert!(!shown.contains("hunter2") && !shown.contains("sunflower"), "{shown}");
    let id = preview.withheld[0].id.clone();
    preview.keep(&id, true);
    preview.refresh(&empty());
    let doc = made(&preview);
    assert_eq!(names(&doc), ["Password safe", "Wi-Fi password", "sw-1"]);
    assert_eq!(named(&doc, "Wi-Fi password").notes.as_deref(), Some("hunter2"));
}
