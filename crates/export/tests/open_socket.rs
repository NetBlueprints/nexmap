//! What the Sheet, Health and the order after a power cut say about incomplete runs.
#![allow(clippy::unwrap_used)]
use nexmap_export::{
    document::{Section, outline},
    onesheet::{Facts, Shape, Sheet, SheetOptions, Tolls},
};
use nexmap_model::*;
use nexmap_running::plan::Alones;

fn health_report(d: &Document) -> nexmap_engine::health::HealthReport {
    let mut report = nexmap_engine::analyze_health(d);
    report.granted.extend(nexmap_running::net::planned_in_health(d));
    let points = nexmap_engine::health::single_points(d);
    Alones::of(d, &points, &|| false).unwrap().add_to(d, &mut report);
    report
}

fn section<'a>(all: &'a [Section], title: &str) -> Option<&'a Section> {
    all.iter().find_map(|s| if s.title == title { Some(s) } else { section(&s.sections, title) })
}

fn sheet(d: &Document) -> String {
    let f = Facts::read(d);
    let t = Tolls::new(&f);
    let sheet = Sheet::new(&f, &SheetOptions::default(), &t);
    sheet
        .pages
        .iter()
        .flat_map(|p| p.marks.iter())
        .filter_map(|m| if let Shape::Text { text, .. } = &m.shape { Some(text.as_str()) } else { None })
        .collect::<Vec<_>>()
        .join(" ")
}

fn outlets() -> Document {
    nexmap_model::load(include_bytes!("../../rack/tests/outlets.nexmap")).unwrap().document
}

#[test]
#[ignore = "The Sheet calls the port free although a cable runs to the front of the panel"]
fn a_cabled_port_is_not_free_when_the_panel_has_no_cable_on_the_back() {
    let mut d = outlets();
    d.rack_cables.remove("w3");
    d.devices.remove("o3");
    // Ports 1 to 3 have cables to the panel. Port 8 has the uplink.
    d.devices.update("sw", |s| s.interfaces.retain(|i| matches!(i.id.as_str(), "s1" | "s2" | "s3" | "s8")));
    d.rack_cables.insert(RackCable::new(
        PortRef { device_id: "fw".into(), iface_id: "f1".into() },
        PortRef { device_id: "sw".into(), iface_id: "s8".into() },
        "#000",
    ));
    let all = outline(&d, "2027-01-01").sections;
    let h = section(&all, "Health and risks").unwrap();
    assert!(h.bullets.join(" ").contains("1 port of PP-1"));
    let words = sheet(&d);
    assert!(!words.split_whitespace().any(|w| w == "free"), "{words}");
}

fn open_panel() -> Document {
    let mut d = outlets();
    d.links.remove("k2");
    d.remove_devices(&["cam", "pc", "o1", "o2", "o3"].into_iter().map(Id::from).collect());
    d
}

#[test]
#[ignore = "The Sheet says that no cable is written down for a switch with three cables"]
fn a_switch_cabled_to_a_panel_has_a_cable() {
    let d = open_panel();
    assert_eq!(d.rack_cables.len(), 3);
    let words = sheet(&d);
    assert!(!words.contains("No cable or link of theirs is written down. SW-1"), "{words}");
}

#[test]
#[ignore = "Health counts the planned switch but drops the warning about its open panel ports"]
fn a_planned_switch_counted_in_health_has_open_ends_too() {
    let mut d = open_panel();
    let health = |d: &Document| {
        let all = outline(d, "2027-01-01").sections;
        let h = section(&all, "Health and risks").unwrap();
        (h.bullets.join(" "), h.figures[0].0.clone(), section(&all, "Summary").unwrap().paragraphs.join(" "))
    };
    let open = "3 ports of PP-1";
    assert!(health(&d).0.contains(open));
    d.devices.update("sw", |s| s.status = Some(Lifecycle::Planned));
    let seen = health(&d);
    assert!(seen.0.contains("One planned device"));
    let report = health_report(&d);
    assert!(report.granted.join(" ").contains("One planned device"));
    assert!(
        report.open.join(" ").contains(open) && seen.0.contains(open) && seen.2.contains(open),
        "Health {:?}, documentation {seen:?}",
        report.open
    );
}

#[test]
#[ignore = "The order after a power cut tells people to start passive wall sockets"]
fn a_passive_wall_outlet_does_not_need_starting() {
    let mut d = outlets();
    d.services.insert(Service::new("Files"));
    let all = outline(&d, "2027-01-01").sections;
    let list = section(&all, "After a power cut").unwrap().table.as_ref().unwrap();
    assert!(!list.rows.iter().any(|r| r[1] == "W-103"), "{:?}", list.rows);
}

#[test]
#[ignore = "Health and the Sheet count three open wall sockets as three devices cut off"]
fn three_empty_wall_sockets_are_not_three_machines_cut_off() {
    let mut d = outlets();
    d.rack_cables.remove("x1");
    d.rack_cables.remove("x2");
    d.links.remove("k3");
    d.links.remove("k4");
    let all = outline(&d, "2027-01-01").sections;
    let h = section(&all, "Health and risks").unwrap();
    let words = sheet(&d);
    let risk =
        h.table.as_ref().is_some_and(|t| t.rows.iter().any(|r| r[0] == "SW-1" && r.last().unwrap() == "3"));
    let report = health_report(&d);
    assert!(report.open.join(" ").contains("3 wall sockets"));
    assert!(
        !report.single_points.contains(&Id::from("sw")) && !risk && !words.contains("SW-1 3 cut off"),
        "{:?} {words}",
        h.table.as_ref().map(|t| &t.rows)
    );
}

#[test]
#[ignore = "The restart order merges two services by name and says only one is missing"]
fn two_unplaced_services_of_the_same_name_are_still_two() {
    let mut d = switches(None);
    d.services.insert(Service::new("Files"));
    d.services.insert(Service::new("Files"));
    let all = outline(&d, "2027-01-01").sections;
    let summary = section(&all, "Summary").unwrap().paragraphs.join(" ");
    assert!(summary.contains("2 services go on"), "{summary}");
    let intro = &section(&all, "After a power cut").unwrap().intro;
    assert!(
        intro.contains("Files") && (intro.matches("Files").count() == 2 || intro.contains("2 ")),
        "{intro}"
    );
}

fn switches(status: Option<Lifecycle>) -> Document {
    let mut d = Document::new("Site");
    let layer = d.layers.at(0).unwrap().id.clone();
    for id in ["East", "West"] {
        d.devices.insert(Device {
            id: id.into(),
            name: id.into(),
            status: status.clone(),
            ..Device::new(DeviceType::Switch, 0., 0., layer.clone())
        });
    }
    d.links.insert(Link::new("East".into(), "West".into(), layer));
    d
}

#[test]
#[ignore = "Two retired switches give 100 and an all-clear with an unplaced service"]
fn retiring_the_last_switches_does_not_determine_where_files_runs() {
    let mut d = switches(Some(Lifecycle::Decommissioned));
    d.services.insert(Service::new("Files"));
    let all = outline(&d, "2027-01-01").sections;
    let h = section(&all, "Health and risks").unwrap();
    let summary = section(&all, "Summary").unwrap().paragraphs.join(" ");
    let report = health_report(&d);
    assert!(
        (report.not_known || report.score < 100)
            && h.figures[0].0 != "100 / 100"
            && summary.contains("not known"),
        "Health {} with {:?}, documentation {:?} {summary}",
        report.score,
        report.open,
        h.figures
    );
}
