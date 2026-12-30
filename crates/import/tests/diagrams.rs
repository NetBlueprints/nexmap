//! GraphML, draw.io, Nmap, NetBox and topology files, and Visio drawings.

// Helpers outside a test function may unwrap too.
#![allow(clippy::unwrap_used)]

mod common;
#[path = "common/vsdx.rs"]
mod vsdx;

use common::*;
use nexmap_import::{
    Drawing, Format, ImportError, Preview, ShapeRole, Source, StencilChoice, read, read_text,
};
use nexmap_model::{Device, DeviceType, Document, Link, ObjectContent};
use vsdx::{Shape, Visio};

fn error(text: &str) -> ImportError {
    read_text(text, &empty()).unwrap_err()
}

#[test]
fn graphml_nodes_become_devices_and_edges_links() {
    let xml = r#"<?xml version="1.0"?>
      <graphml xmlns="http://graphml.graphdrawing.org/xmlns">
        <key id="d0" for="node" attr.name="ip"/>
        <key id="d1" for="node" attr.name="label"/>
        <graph>
          <node id="a"><data key="d0">10.0.0.1</data><data key="d1">Core Router</data></node>
          <node id="b"><data key="label">Switch1</data></node>
          <node id="c"/>
          <edge source="a" target="b"/>
          <edge source="a" target="ghost"/>
        </graph>
      </graphml>"#;
    let (doc, preview) = import_file(xml.as_bytes(), "x.graphml", &empty());
    assert_eq!(preview.format, Format::GraphMl);
    assert_eq!(names(&doc), ["Core Router", "Switch1", "c"]);
    assert_eq!(named(&doc, "Core Router").device_type, DeviceType::Router);
    assert_eq!((doc.links.len(), preview.skipped), (1, 1));
    assert!(said(&preview, "Edge 2 ends on a node that is not in the file"));
}

#[test]
fn graphml_labels_deep_inside_a_node_are_found() {
    let xml = r#"<graphml><key id="g" yfiles.type="nodegraphics"/><graph>
        <node id="a"><data key="g"><y:ShapeNode><y:NodeLabel>Edge firewall</y:NodeLabel></y:ShapeNode></data></node>
        <node id="group"><graph><node id="inner"><data key="name">sw1</data></node></graph></node>
      </graph></graphml>"#;
    let (doc, _) = import(xml, &empty());
    assert_eq!(names(&doc), ["Edge firewall", "group", "sw1"]);
}

const PAGE_A: &str = r#"<diagram name="Site A"><mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/>
    <mxCell id="2" value="A1" vertex="1" parent="1"/><mxCell id="3" value="A2" vertex="1" parent="1"/>
    <mxCell id="4" edge="1" source="2" target="3"/><mxCell id="9" value="A3" vertex="1"/></root></mxGraphModel></diagram>"#;

#[test]
fn drawio_shapes_and_connectors_are_read() {
    let xml = r#"<mxGraphModel><root><mxCell id="0"/>
      <mxCell id="1" value="&lt;b&gt;Firewall&lt;/b&gt;&lt;br&gt;main" vertex="1"><mxGeometry x="1" y="2"/></mxCell>
      <object label="Web server" id="2" owner="ops"><mxCell vertex="1"/></object>
      <mxCell id="3" edge="1" source="1" target="2" value="uplink"/>
      <mxCell id="4" edge="1" source="2" target="1"/>
      <mxCell id="5" value="10G" vertex="1" connectable="0" parent="4"/>
      <mxCell id="6" edge="1" source="2"/>
    </root></mxGraphModel>"#;
    let (doc, preview) = import(xml, &empty());
    assert_eq!(preview.format, Format::DrawIo);
    assert_eq!(names(&doc), ["Firewall main", "Web server"]);
    assert_eq!(named(&doc, "Firewall main").device_type, DeviceType::Firewall);
    let labels: Vec<_> = doc.links.iter().map(|l| l.name.as_deref()).collect();
    assert_eq!(labels, [Some("uplink"), Some("10G")]);
    assert_eq!(preview.skipped, 1);
    assert!(said(&preview, "1 connector is not attached to a shape at both ends"));
}

/// What is drawn and is in the design already is one device, and an address below a name is its
/// address and not a part of the name.
#[test]
fn drawio_shapes_that_are_there_already_get_the_links_and_the_address() {
    let shape = |id: &str, label: &str| {
        format!(
            "<mxCell id=\"{id}\" value=\"{label}\" vertex=\"1\" parent=\"1\"><mxGeometry x=\"{}\" y=\"20\" width=\"80\" height=\"60\"/></mxCell>",
            100 * id.len()
        )
    };
    let wire = |id: &str, a: &str, b: &str| {
        format!("<mxCell id=\"{id}\" edge=\"1\" parent=\"1\" source=\"{a}\" target=\"{b}\"/>")
    };
    let cells = [
        shape("a", "&lt;b&gt;edge-1&lt;/b&gt;&lt;br&gt;10.0.0.1"),
        shape("bb", "CORE-1&#10;10.0.0.2/24"),
        shape("ccc", "nas-1"),
        shape("dddd", "10.0.0.9"),
        shape("eeeee", "switch-1 10.0.0.77"),
        wire("x", "a", "bb"),
        wire("y", "bb", "ccc"),
        wire("z", "a", "ccc"),
    ];
    let file = format!(
        "<mxGraphModel><root><mxCell id=\"0\"/><mxCell id=\"1\" parent=\"0\"/>{}</root></mxGraphModel>",
        cells.concat()
    );
    let mut document = Document::new("There");
    let layer = document.layers.at(0).unwrap().id.clone();
    for (name, address) in [("edge-1", None), ("core-1", Some("10.0.0.2")), ("switch-1", Some("10.0.0.5"))] {
        let own = Device::new(DeviceType::Switch, 0., 0., layer.clone());
        let address = address.map(str::to_owned);
        document.devices.insert(Device { id: name.into(), name: name.into(), management_ip: address, ..own });
    }
    document.links.insert(Link::new("core-1".into(), "edge-1".into(), layer));
    let preview = nexmap_import::read_text(&file, &document).unwrap();
    let totals = preview.totals();
    assert_eq!((totals.devices, totals.links, totals.updates), (2, 2, 1), "{:#?}", preview.changes);
    let conflict: Vec<_> = preview.changes.iter().filter(|c| !c.on).collect();
    assert_eq!(conflict.len(), 1);
    assert_eq!((conflict[0].from.as_deref(), conflict[0].to.as_str()), (Some("10.0.0.5"), "10.0.0.77"));
    assert!(preview.notes.iter().any(|n| n.starts_with("3 devices are in your design already")));
    preview.apply(&mut document);
    let names: Vec<&str> = document.devices.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["edge-1", "core-1", "switch-1", "nas-1", "10.0.0.9"]);
    assert_eq!(document.devices.get("edge-1").unwrap().management_ip.as_deref(), Some("10.0.0.1"));
    assert_eq!(document.links.len(), 3);
    assert!(document.links.iter().skip(1).all(|l| ["edge-1", "core-1"].contains(&l.source_id.as_str())));
}

#[test]
fn drawio_pages_reuse_ids_without_being_mixed_up() {
    // Page B's second connector points at id 9, which only page A has.
    let page_b = PAGE_A.replace("Site A", "Site B").replace("\"A", "\"B").replace(
        r#"<mxCell id="9" value="B3" vertex="1"/>"#,
        r#"<mxCell id="5" edge="1" source="2" target="9"/>"#,
    );
    let (doc, preview) = import(&format!("<mxfile>{PAGE_A}{page_b}</mxfile>"), &empty());
    assert_eq!(links(&doc), ["A1: - A2:", "B1: - B2:"]);
    assert_eq!(preview.skipped, 1);
    assert!(said(&preview, "2 pages were joined into one diagram: Site A, Site B."));
    assert!(said(&preview, "Page \"Site B\": 1 connector"));
    // Each page starts on a row of its own.
    let (a, b) = (named(&doc, "A1"), named(&doc, "B1"));
    assert!(a.x == b.x && b.y > a.y);
}

#[test]
fn drawio_shapes_stay_where_they_stand() {
    let shape = |id: &str, name: &str, parent: &str, x: i32, y: i32| {
        format!(
            r#"<mxCell id="{id}" value="{name}" vertex="1" parent="{parent}"><mxGeometry x="{x}" y="{y}" width="60" height="60" as="geometry"/></mxCell>"#
        )
    };
    let page = |name: &str, cells: String| {
        format!(
            r#"<diagram name="{name}"><mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/>{cells}</root></mxGraphModel></diagram>"#
        )
    };
    let hall = r#"<mxCell id="h" value="Hall" vertex="1" parent="1"><mxGeometry x="400" y="200" width="400" height="200" as="geometry"/></mxCell>"#;
    let first = page(
        "Ground",
        [
            shape("a", "Router", "1", 300, 0),
            shape("b", "Switch", "1", 300, 120),
            hall.to_owned(),
            r#"<mxCell id="t" value="The old mill" style="text;html=1;" vertex="1" parent="1"><mxGeometry x="0" y="0" width="200" height="30" as="geometry"/></mxCell>"#.to_owned(),
            shape("c", "Printer", "h", 20, 40),
            shape("d", "Camera", "h", 300, 40),
            r#"<mxCell id="e" edge="1" source="a" target="b"/>"#.to_owned(),
        ]
        .concat(),
    );
    let second = page("Attic", shape("a", "Bridge", "1", 0, 0) + &shape("b", "Mast", "1", 240, 0));
    let (doc, preview) = import(&format!("<mxfile>{first}{second}</mxfile>"), &empty());
    assert_eq!(names(&doc), ["Bridge", "Camera", "Mast", "Printer", "Router", "Switch"]);
    let at = |name: &str| (named(&doc, name).x, named(&doc, name).y);
    let from = |a: &str, b: &str| (at(b).0 - at(a).0, at(b).1 - at(a).1);
    assert_eq!(from("Router", "Switch"), (0., 120.));
    // What is in a group is measured from the group.
    assert_eq!(from("Router", "Printer"), (120., 240.));
    assert_eq!(from("Printer", "Camera"), (280., 0.));
    assert!(at("Bridge").1 > at("Printer").1 + 100., "the next page is below the first");
    // The frame is a zone round what it holds, and no device.
    assert!(preview.changes.iter().any(|c| c.label == "Zone: Hall"));
    // Words by themselves are a note, and no device.
    assert!(preview.changes.iter().any(|c| c.label == "Note: The old mill"));
    let zone =
        doc.objects.iter().find(|o| matches!(o.content, ObjectContent::Shape { .. })).unwrap().bounds();
    for name in ["Printer", "Camera"] {
        let device = named(&doc, name).bounds();
        assert!(zone.x < device.x && zone.x + zone.width > device.x + device.width, "{name}");
        assert!(zone.y < device.y && zone.y + zone.height > device.y + device.height, "{name}");
    }

    // Groups that hold each other, and places that are none, do no harm.
    let odd = page(
        "Odd",
        shape("a", "One", "b", 0, 0)
            + &shape("b", "Two", "a", 9, 9)
            + &shape("c", "Far", "1", 1, 1).replace("x=\"1\"", "x=\"1e300\""),
    );
    let (doc, _) = import(&format!("<mxfile>{odd}</mxfile>"), &empty());
    assert!(doc.devices.iter().all(|d| d.x.is_finite() && d.x.abs() < 10_000.));
}

#[test]
fn compressed_drawio_pages_are_named_and_the_rest_is_read() {
    let old = r#"<diagram name="Old">eJzLSM3JyQcABiwCFQ==</diagram>"#;
    let (doc, preview) = import(&format!("<mxfile>{PAGE_A}{old}</mxfile>"), &empty());
    assert_eq!(names(&doc), ["A1", "A2", "A3"]);
    assert!(said(&preview, "Page \"Old\" has no shapes that NexMap can read"));
    let (_, preview) = import(&format!("<mxfile>{old}</mxfile>"), &empty());
    assert!(said(&preview, "turn off File > Properties > Compressed"));
}

#[test]
fn nmap_hosts_that_were_up_become_devices() {
    // Nmap names its document type and a style sheet, neither of which is opened.
    let xml = r#"<?xml version="1.0"?><!DOCTYPE nmaprun><?xml-stylesheet href="file:///usr/share/nmap/nmap.xsl"?>
    <nmaprun><host><status state="up"/>
        <address addr="AA:BB:CC:00:00:01" addrtype="mac"/><address addr="10.0.0.1" addrtype="ipv4"/>
        <hostnames><hostname name="gw.example"/></hostnames><ports><port/></ports>
        <os><osmatch name="Cisco IOS router"/></os></host>
      <host><status state="down"/><address addr="10.0.0.2" addrtype="ipv4"/></host>
      <host><address addr="AA:BB:CC:00:00:03" addrtype="mac"/></host></nmaprun>"#;
    let (doc, preview) = import_file(xml.as_bytes(), "scan.xml", &empty());
    assert_eq!(preview.format, Format::Nmap);
    assert_eq!(names(&doc), ["gw.example", "host-1"]);
    let gateway = named(&doc, "gw.example");
    assert_eq!(gateway.management_ip.as_deref(), Some("10.0.0.1"));
    assert_eq!(gateway.device_type, DeviceType::Router);
    assert_eq!(named(&doc, "host-1").management_ip, None);
    assert!(said(&preview, "1 host was down"));
}

#[test]
fn netbox_devices_keep_role_model_site_and_address() {
    let json = r#"{"count": 4, "results": [
        {"name": "sw-core-1", "device_role": {"name": "switch"}, "site": {"name": "HQ"}, "tags": [1, [2]],
         "device_type": {"model": "C9300", "manufacturer": {"name": "Cisco"}}, "primary_ip": {"address": "10.0.0.2/24"}},
        null, {"name": "fw-1", "site": "HQ", "device_type": null, "role": {"name": "firewall"}}, "x"]}"#;
    let (doc, preview) = import_file(json.as_bytes(), "netbox.json", &empty());
    assert_eq!(preview.format, Format::NetBox);
    let sw = named(&doc, "sw-core-1");
    let fields = [&sw.vendor, &sw.model, &sw.location, &sw.role, &sw.management_ip];
    assert_eq!(
        fields.map(Option::as_deref),
        [Some("Cisco"), Some("C9300"), Some("HQ"), Some("switch"), Some("10.0.0.2/24")]
    );
    assert_eq!(sw.device_type, DeviceType::Switch);
    let fw = named(&doc, "fw-1");
    assert_eq!((&fw.device_type, fw.location.as_deref()), (&DeviceType::Firewall, None));
    assert_eq!(preview.skipped, 2);
    assert_eq!(preview.left_out[0], "Entry 2 is not a device, so it was skipped.");
}

#[test]
fn netbox_ports_go_to_the_devices_of_the_design() {
    let device = r#""device": {"id": 1, "name": "sw-1"}"#;
    let json = format!(
        r#"{{"count": 6, "results": [
        {{"url": "https://netbox.example/api/dcim/interfaces/1/", {device}, "name": "Gi1/0/1", "speed": 1000000,
          "type": {{"value": "1000base-t", "label": "1000BASE-T (1GE)"}}, "untagged_vlan": {{"vid": 20, "name": "Staff"}},
          "description": "Printer", "tagged_vlans": [{{"vid": 1}}]}},
        {{"url": "https://netbox.example/api/dcim/interfaces/2/", {device}, "name": "Vlan20", "type": {{"value": "virtual"}}}},
        {{"url": "https://netbox.example/api/dcim/console-ports/3/", {device}, "name": "con0", "type": {{"value": "rj-45"}}}},
        {{"url": "https://netbox.example/api/dcim/power-ports/4/", {device}, "name": "PSU1", "type": {{"value": "iec-60320-c14"}}}},
        {{"url": "https://netbox.example/api/dcim/rear-ports/5/", {device}, "name": "R1", "type": {{"value": "lc-upc"}}, "positions": 1}},
        {{"url": "https://netbox.example/api/dcim/interfaces/6/", "device": {{"name": "ghost"}}, "name": "x"}}]}}"#
    );
    let (doc, _) = import(r#"{"results":[{"name":"sw-1","role":{"name":"switch"}}]}"#, &empty());
    let (doc, preview) = import_file(json.as_bytes(), "ports.json", &doc);
    assert_eq!(preview.format, Format::NetBox);
    let ports = &named(&doc, "sw-1").interfaces;
    let seen: Vec<_> = ports.iter().map(|p| (p.name.as_str(), p.kind.as_deref())).collect();
    assert_eq!(
        seen,
        [
            ("Gi1/0/1", Some("RJ45")),
            ("con0", Some("Console RJ45")),
            ("PSU1", Some("C14 inlet")),
            ("R1", Some("LC"))
        ]
    );
    let first = &ports[0];
    assert_eq!(
        (first.speed.as_deref(), first.vlan, first.notes.as_deref()),
        (Some("1G"), Some(20), Some("Printer"))
    );
    assert_eq!(ports[3].side, Some(nexmap_model::Face::Rear));
    assert!(said(&preview, "no device called ghost") && said(&preview, "1 virtual port"));
}

#[test]
fn devices_bring_the_ports_listed_with_them() {
    let json = r#"{"results": [{"name": "sw-1", "interfaces": [
        {"name": "Te1", "type": {"value": "10gbase-x-sfpp"}, "speed": 10000000}, null, 7, {"name": "Te1"}, {"type": "x"}],
        "power_ports": [{"name": "PSU1"}], "console_ports": "none"}]}"#;
    let (doc, _) = import(json, &empty());
    let ports: Vec<_> =
        named(&doc, "sw-1").interfaces.iter().map(|p| (p.name.as_str(), p.kind.as_deref())).collect();
    assert_eq!(ports, [("Te1", Some("SFP+")), ("PSU1", Some("C14 inlet"))]);

    let many: Vec<String> = (0..3000).map(|n| format!(r#"{{"name":"p{n}"}}"#)).collect();
    let json = format!(r#"{{"devices":[{{"name":"big","ports":[{}]}}]}}"#, many.join(","));
    let (doc, preview) = import(&json, &empty());
    assert_eq!(named(&doc, "big").interfaces.len(), nexmap_import::limits::MAX_PORTS);
    assert!(said(&preview, "big has more ports than fit, so 952 were left out"));
}

#[test]
fn topology_files_keep_good_rows_and_explain_the_rest() {
    let json = r#"{"devices": [{"name": "R1", "type": "router", "ip": "10.0.0.1"}, null, "SW1", [], {"name": "SW1"}, {"name": 7}],
        "links": [{"source": "R1", "target": "sw1"}, null, 42, {"source": "R1", "target": "ghost"},
                  {"source": {"name": "R1"}, "target": "SW1"}, {"source": 7, "target": "R1"}]}"#;
    let (doc, preview) = import(json, &empty());
    assert_eq!(preview.format, Format::Topology);
    assert_eq!(names(&doc), ["7", "R1", "SW1"]);
    assert_eq!(links(&doc), ["7: - R1:", "R1: - SW1:"]);
    assert_eq!(named(&doc, "R1").management_ip.as_deref(), Some("10.0.0.1"));
    assert_eq!(preview.skipped, 7);
    assert_eq!(preview.left_out[0], "Device 2 is not a device, so it was skipped.");
    assert_eq!(preview.left_out[3], "Link 2 is not a link, so it was skipped.");
    assert!(said(&preview, "2 links name a device that is not in the file"));

    let (doc, preview) = import(r#"{"devices":[{"name":"R1"}],"links":{"a":1}}"#, &empty());
    assert_eq!(doc.devices.len(), 1);
    assert_eq!(preview.notes, ["\"links\" is not a list, so no links were read."]);
}

#[test]
fn a_topology_link_to_a_repeated_name_is_not_guessed_at() {
    let row = r#"{"name": "core"},"#.repeat(2000);
    let links = r#"{"source": "core", "target": "core"},"#.repeat(2000);
    let json = format!(
        r#"{{"devices": [{}], "links": [{}]}}"#,
        row.trim_end_matches(','),
        links.trim_end_matches(',')
    );
    let preview = read_text(&json, &empty()).unwrap();
    assert_eq!(preview.skipped, 2000);
    assert!(
        preview.left_out[0].contains("matches 2000 devices") && preview.left_out[0].contains("and 1995 more")
    );
    assert!(preview.left_out.concat().len() < 200_000);
}

#[test]
fn json_that_holds_no_devices_says_why() {
    let missing = ImportError::NoList { list: "devices" };
    for json in [r#"{"foo":1}"#, r#"{"devices":null}"#, r#"{"devices":{}}"#] {
        assert_eq!(error(json), missing, "{json}");
    }
    for json in ["null", "[]", "7"] {
        assert_eq!(read(json.as_bytes(), Some("x.json"), &empty()).unwrap_err(), missing, "{json}");
    }
    assert_eq!(error("{not json"), ImportError::BadJson);
    assert_eq!(error(r#"{"schemaVersion": 8, "devices": []}"#), ImportError::IsProject);
    assert_eq!(error(r#"{"format": "nexmap-protected", "data": ""}"#), ImportError::IsProject);
    let web = [
        r#"{"schemaVersion": 8, "madeWith": "nexmap-web", "devices": []}"#,
        r#"{"format": "nexmap-protected", "madeWith": "nexmap-web", "data": ""}"#,
    ];
    for file in web {
        assert_eq!(error(file), ImportError::IsWebProject);
    }
}

#[test]
fn unknown_xml_is_refused() {
    assert_eq!(error("<html><body/></html>"), ImportError::Unrecognised);
    assert_eq!(error("<graphml><graph>"), ImportError::BadXml);
}

// Visio.

fn drawing(preview: &mut Preview) -> &mut Drawing {
    match &mut preview.source {
        Source::Drawing(drawing) => drawing,
        other => panic!("not a drawing: {other:?}"),
    }
}

fn visio(bytes: &[u8]) -> Preview {
    read(bytes, Some("x.vsdx"), &empty()).unwrap()
}

fn in_order(preview: &Preview) -> Vec<Device> {
    applied(preview, &empty()).devices.iter().cloned().collect()
}

#[test]
fn a_drawing_keeps_types_names_and_shape_data() {
    let mut preview = visio(&vsdx::office());
    let pages: Vec<_> =
        drawing(&mut preview).pages().iter().map(|p| (p.name.clone(), p.background)).collect();
    assert_eq!(pages, [("Head office".into(), false), ("Branch".into(), false), ("Frame".to_owned(), true)]);
    // The background is not chosen unless the person asks for it.
    assert_eq!(drawing(&mut preview).chosen_pages, [0, 1].into());

    let doc = applied(&preview, &empty());
    let router = named(&doc, "edge-rtr1");
    assert_eq!(router.device_type, DeviceType::Router);
    assert_eq!(router.management_ip.as_deref(), Some("10.0.0.1"));
    assert_eq!(router.notes, None);
    let server = named(&doc, "www1");
    let fields = [&server.management_ip, &server.vendor, &server.serial];
    assert_eq!(fields.map(Option::as_deref), [Some("10.0.0.80"), Some("Dell"), Some("ABC123")]);
    assert_eq!(links(&doc), ["Reception: - br-fw1:", "core-sw1: - edge-rtr1:", "core-sw1: - www1:"]);
    let names: Vec<_> = doc.links.iter().map(|l| l.name.as_deref()).collect();
    assert_eq!(names, [Some("Gi0/1"), None, None]);
}

#[test]
fn a_drawing_keeps_its_arrangement_with_room_between_icons() {
    let mut preview = visio(&vsdx::office());
    drawing(&mut preview).chosen_pages = [0].into();
    preview.refresh(&empty());
    let devices = in_order(&preview);
    let [router, switch, server] = devices.as_slice() else { panic!("{devices:?}") };
    assert_eq!(router.x, switch.x);
    assert!(switch.y - router.y >= 110.);
    assert!(server.x < switch.x);
    assert!(devices.iter().all(|d| d.x >= 80.));

    let doc = applied(&preview, &empty());
    let kinds: Vec<_> = doc
        .objects
        .iter()
        .map(|o| match &o.content {
            ObjectContent::Text { .. } => "note",
            ObjectContent::Shape { label, .. } => label.as_deref().unwrap_or(""),
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["note", "Server room"]);
}

#[test]
fn pages_are_placed_side_by_side() {
    let devices = in_order(&visio(&vsdx::office()));
    let office = devices[..3].iter().map(|d| d.x).fold(0., f64::max);
    assert!(devices[3..].iter().all(|d| d.x > office));
}

#[test]
fn stencils_can_be_retyped_or_left_out() {
    let mut preview = visio(&vsdx::office());
    let d = drawing(&mut preview);
    d.chosen_pages = [0].into();
    d.with_notes = false;
    let uses: Vec<_> = d.stencil_uses().into_iter().map(|u| (u.stencil, u.count, u.known)).collect();
    assert_eq!(
        uses,
        [
            ("Router".into(), 1, true),
            ("Web server".into(), 1, true),
            ("Workgroup switch".to_owned(), 1, true)
        ]
    );
    d.stencils.insert("Web server".into(), StencilChoice::LeaveOut);
    d.stencils.insert("Workgroup switch".into(), StencilChoice::As(DeviceType::Router));
    preview.refresh(&empty());
    let doc = applied(&preview, &empty());
    assert!(doc.devices.iter().all(|d| d.device_type == DeviceType::Router));
    assert_eq!((doc.devices.len(), doc.links.len(), doc.objects.len()), (2, 1, 0));
}

#[test]
fn a_connector_on_part_of_a_stencil_shape_links_the_whole_shape() {
    let mut v = Visio::default();
    let deep = v.shape(Shape { id: 11, ..Shape::default() });
    let inner = v.shape(Shape { id: 10, inner: deep, ..Shape::default() });
    let router = v.shape(Shape {
        id: 1,
        master: "Router",
        at: Some((1., 1.)),
        text: Some("r1"),
        inner,
        ..Shape::default()
    });
    let (wire, ends) = v.wire(9, 11, 2, None);
    let shapes = router + &v.device(2, "Switch", 4., 1., "s1") + &wire;
    let doc = applied(&visio(&v.page(shapes, ends)), &empty());
    assert_eq!(links(&doc), ["r1: - s1:"]);
    assert_eq!(doc.devices.len(), 2);
}

#[test]
fn a_plain_group_is_opened_up_in_place() {
    let mut v = Visio::default();
    let inner = v.device(6, "Router", 1., 1., "a") + &v.device(7, "Switch", 3., 1., "b");
    let group = v.shape(Shape { id: 5, at: Some((5., 5.)), size: Some((4., 2.)), inner, ..Shape::default() });
    // The lower left corner of the group is at 3, 4, so "a" is at 4, 5.
    let shapes = group + &v.device(8, "Server", 4., 3., "c");
    let devices = in_order(&visio(&v.page(shapes, String::new())));
    let at = |name: &str| devices.iter().find(|d| d.name == name).map(|d| (d.x, d.y)).unwrap();
    assert_eq!(at("a").0, at("c").0);
    assert_eq!(at("a").1, at("b").1);
    assert_eq!(at("b").0 - at("a").0, at("c").1 - at("a").1);
}

#[test]
fn a_plain_box_with_a_connector_on_it_is_a_device() {
    let mut v = Visio::default();
    let (wire, ends) = v.wire(3, 1, 2, None);
    let shapes =
        v.device(1, "", 1., 1., "Core switch") + &v.device(2, "Rectangle", 3., 1., "Billing") + &wire;
    let mut preview = visio(&v.page(shapes, ends));
    let shapes = &drawing(&mut preview).pages()[0].shapes;
    assert!(shapes.iter().all(|s| s.role == ShapeRole::Device && !s.known));
    let doc = applied(&preview, &empty());
    assert_eq!(named(&doc, "Core switch").device_type, DeviceType::Switch);
    assert_eq!(named(&doc, "Billing").device_type, DeviceType::Generic);
}

#[test]
fn a_password_in_a_drawing_is_in_no_word_of_the_preview() {
    let mut v = Visio::default();
    let line = Shape {
        id: 3,
        line: Some([1.3, 1., 3.7, 1.]),
        text: Some("uplink password: Zebra99x"),
        ..Shape::default()
    };
    let shapes = v.device(1, "Router", 1., 1., "pw: Zebra99x")
        + &v.device(2, "Switch", 4., 1., "admin / pw: Zebra99x")
        + &v.shape(line);
    let (doc, preview) = import_file(&v.page(shapes, String::new()), "x.vsdx", &empty());
    assert_eq!((doc.devices.len(), doc.links.len()), (2, 1), "the things come in");
    for own in &preview.changes {
        let words = format!("{} {} {:?} {} {:?}", own.section, own.label, own.from, own.to, own.source);
        assert!(!words.contains("Zebra99x"), "{words}");
    }
    let told: Vec<&str> = preview.withheld.iter().map(|w| w.words.as_str()).collect();
    assert!(
        told.len() >= 3 && !format!("{told:?}{:?}{:?}", preview.notes, preview.left_out).contains("Zebra99x"),
        "{told:?}"
    );
    assert!(!nexmap_model::to_json(&doc).unwrap().contains("Zebra99x"));
}

#[test]
fn a_folder_with_a_sign_in_in_it_is_named_and_left_out() {
    let file = "services:\n  films:\n    image: jellyfin/jellyfin\n    volumes:\n      \
        - robin:Zebra99x@nas.example:/films:/films\n      \
        - type: bind\n        source: /srv/password=Zebra99x/data\n        target: /data\n      \
        - /srv/music:/music\n";
    let compose = nexmap_import::read_compose(file.as_bytes()).unwrap();
    assert_eq!(compose.services[0].folders, ["/srv/music → /music"]);
    let said = compose.left_out.join("\n");
    assert!(!format!("{compose:?}").contains("Zebra99x"), "{compose:?}");
    assert!(said.contains("nas.example") && said.contains("…:/data") && said.contains("films"), "{said}");
}

#[test]
fn a_line_that_only_touches_devices_still_links_them() {
    let mut v = Visio::default();
    let line = |id, master, line| Shape { id, master, line: Some(line), ..Shape::default() };
    let shapes = v.device(1, "Router", 1., 1., "a")
        + &v.device(2, "Switch", 4., 1., "b")
        + &v.shape(line(3, "", [1.3, 1., 3.7, 1.]))
        + &v.shape(line(4, "Dynamic connector", [1.3, 1., 9., 9.]));
    let (doc, preview) = import_file(&v.page(shapes, String::new()), "x.vsdx", &empty());
    assert_eq!(links(&doc), ["a: - b:"]);
    assert_eq!(preview.skipped, 1);
    assert!(said(&preview, "1 line is not attached in the drawing"));
    assert!(said(&preview, "1 connector has a loose end"));
}

#[test]
fn an_ethernet_bus_is_linked_to_every_device_it_reaches() {
    let mut v = Visio::default();
    let bus = Shape {
        id: 1,
        master: "Ethernet",
        at: Some((4., 3.)),
        line: Some([1., 3., 7., 3.]),
        text: Some("LAN"),
        ..Shape::default()
    };
    let shapes = v.shape(bus) + &v.device(2, "PC", 2., 1., "pc1") + &v.device(3, "PC", 6., 1., "pc2");
    let ends = [2, 3].map(|t| format!("<Connect FromSheet='1' FromCell='Controls.Row_{t}' ToSheet='{t}'/>"));
    let doc = applied(&visio(&v.page(shapes, ends.concat())), &empty());
    assert_eq!(links(&doc), ["LAN: - pc1:", "LAN: - pc2:"]);
}

#[test]
fn text_keeps_its_order_around_fields_and_its_markup_as_text() {
    let mut v = Visio::default();
    let long = "A".repeat(50_000);
    let shapes = v.device(1, "Router", 1., 1., "rtr-<fld IX='0'>07</fld><cp IX='1'/>-east")
        + &v.device(2, "Router", 3., 1., &format!("&lt;img src=x&gt;{long}"));
    let doc = applied(&visio(&v.page(shapes, String::new())), &empty());
    assert!(names(&doc).contains(&"rtr-07-east"));
    let other = doc.devices.iter().find(|d| d.name.starts_with("<img src=x>")).unwrap();
    assert_eq!(other.name.chars().count(), 256);
}

#[test]
fn a_name_that_is_already_in_the_design_is_pointed_out() {
    let doc = design(vec![switch("Core-SW1", &[])], vec![], vec![]);
    let preview = read(&vsdx::office(), Some("x.vsdx"), &doc).unwrap();
    assert!(said(&preview, "1 of these names is already in your design"));
}

#[test]
fn a_stencil_or_a_scan_says_what_an_unnamed_thing_is() {
    let xml = r#"<mxGraphModel><root><mxCell id="0"/><mxCell id="1" value="Lobby" vertex="1"
      style="html=1;shape=mxgraph.cisco.misc.ip_camera;fillColor=none"/></root></mxGraphModel>"#;
    let (doc, _) = import(xml, &empty());
    assert_eq!(named(&doc, "Lobby").device_type, DeviceType::Camera);
    let xml = r#"<nmaprun><host><status state="up"/><address addr="192.0.2.9" addrtype="ipv4"/>
      <os><osmatch name="Embedded thing"><osclass type="VoIP phone"/></osmatch></os></host></nmaprun>"#;
    let (doc, _) = import(xml, &empty());
    assert_eq!(doc.devices.at(0).unwrap().device_type, DeviceType::IpPhone);
}
