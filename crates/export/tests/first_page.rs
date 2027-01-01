//! The first page of the documentation goes by the same answers as all that follows it: what
//! Lifelines knows of services, power and cables in racks, and not the links on the diagram alone.

#![allow(clippy::unwrap_used)]

use nexmap_export::document::{Outline, Section, outline};
use nexmap_model::*;
use nexmap_running::{
    examples,
    plan::{Design, Weights},
    samples, sizes,
};

struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % n.max(1)
    }
}

fn section<'a>(all: &'a [Section], title: &str) -> Option<&'a Section> {
    all.iter().find_map(|s| if s.title == title { Some(s) } else { section(&s.sections, title) })
}

fn score(made: &Outline) -> Option<u32> {
    let health = section(&made.sections, "Health and risks")?;
    let figure = health.figures.iter().find(|f| f.1.starts_with("Topology score"))?;
    figure.0.split(' ').next()?.parse().ok()
}

fn device(document: &mut Document, kind: DeviceType, name: &str) -> Id {
    let layer = document.layers.at(0).unwrap().id.clone();
    let made = Device { id: name.into(), name: name.into(), ..Device::new(kind, 0., 0., layer) };
    document.devices.insert(made);
    name.into()
}

fn service(document: &mut Document, name: &str, on: &str, needs: &[&str]) {
    let made = Service {
        id: name.into(),
        runs_on: vec![Target::device(on.into())],
        needs: needs.iter().map(|n| Need::new(vec![Target::service((*n).into())])).collect(),
        ..Service::new(name.to_owned())
    };
    document.services.insert(made);
}

/// Machines, with what runs on them and no link at all, as a list of services brings them in.
fn school() -> Document {
    let mut d = Document::new("School");
    for name in ["SRV-01", "SRV-02", "NAS"] {
        device(&mut d, DeviceType::Server, name);
    }
    service(&mut d, "Directory", "SRV-01", &[]);
    service(&mut d, "DNS", "SRV-01", &["Directory"]);
    service(&mut d, "Files", "SRV-02", &["Directory"]);
    service(&mut d, "Backup", "NAS", &["Files"]);
    d
}

/// Phones on the switch of a cabinet, by cables and with no link on the diagram.
fn cabinet() -> Document {
    let mut d = Document::new("Floor");
    let place = Location { id: "floor".into(), ..Location::new("Floor 1", LocationKind::Room) };
    d.locations.insert(place);
    d.racks.insert(Rack { id: "r".into(), location_id: Some("floor".into()), ..Rack::new("Rack 1", 12) });
    device(&mut d, DeviceType::Switch, "Switch");
    let port = |n: usize| Interface {
        id: format!("p{n}").as_str().into(),
        kind: Some("RJ45".into()),
        ..Interface::new(format!("{n}"))
    };
    d.devices.update("Switch", |s| {
        s.interfaces = (0..8).map(port).collect();
        (s.rack_id, s.ru, s.ru_span) = (Some("r".into()), Some(12), Some(1));
    });
    for n in 0..8 {
        let name = format!("Phone {n}");
        let id = device(&mut d, DeviceType::IpPhone, &name);
        d.devices.update(&name, |p| p.interfaces = vec![port(0)]);
        let end = |device_id: Id, n: usize| PortRef { device_id, iface_id: format!("p{n}").as_str().into() };
        d.rack_cables.insert(RackCable::new(end("Switch".into(), n), end(id, 0), "#2563eb"));
    }
    d
}

fn wild(dice: &mut Dice) -> Document {
    let mut d = Document::new("Wild");
    let kinds =
        [DeviceType::Switch, DeviceType::Server, DeviceType::Firewall, DeviceType::EndUser, DeviceType::Isp];
    let count = 2 + dice.roll(7);
    let ids: Vec<Id> =
        (0..count).map(|n| device(&mut d, kinds[dice.roll(kinds.len())].clone(), &format!("d{n}"))).collect();
    let layer = d.layers.at(0).unwrap().id.clone();
    let links = if dice.roll(3) == 0 { 0 } else { dice.roll(count + 2) };
    for _ in 0..links {
        let (a, b) = (dice.roll(count), dice.roll(count));
        if a != b {
            d.links.insert(Link::new(ids[a].clone(), ids[b].clone(), layer.clone()));
        }
    }
    if dice.roll(3) == 0 {
        let ups = device(&mut d, DeviceType::Ups, "ups");
        for id in ids.iter().filter(|_| dice.roll(2) == 0) {
            d.plugs.insert(Plug::new(id.clone(), Some(ups.clone())));
        }
    }
    let services = if dice.roll(3) == 0 { 0 } else { dice.roll(8) };
    for n in 0..services {
        let needs: Vec<String> = (0..n).filter(|_| dice.roll(3) == 0).map(|i| format!("s{i}")).collect();
        let needs: Vec<&str> = needs.iter().map(String::as_str).collect();
        service(&mut d, &format!("s{n}"), ids[dice.roll(count)].as_str(), &needs);
    }
    if dice.roll(4) == 0 {
        d.devices.update(ids[0].as_str(), |own| own.status = Some(Lifecycle::Planned));
    }
    d
}

/// Every device that Lifelines says takes others with it, with its services and its devices.
fn worst(document: &Document) -> Vec<(String, usize, usize)> {
    let design = Design::new(document);
    let weights = Weights::until(&design, &|| false).unwrap();
    let all = weights.all.iter().filter(|own| own.services + own.dark + own.lost > 1);
    all.filter_map(|own| {
        let device = document.devices.get(design.things[own.thing].key.device()?.as_str())?;
        let is_ours = !nexmap_engine::health::is_outside(&device.device_type);
        is_ours.then(|| (device.name.clone(), own.services, own.dark + own.lost))
    })
    .collect()
}

fn check(document: &Document, what: &str) -> usize {
    let made = outline(document, "2027-01-01");
    let Some(summary) = section(&made.sections, "Summary") else { return 0 };
    let Some(health) = section(&made.sections, "Health and risks") else { return 0 };
    let all = worst(document);
    let said = summary.paragraphs.join(" ");
    let table = health.table.as_ref();
    // A service or a provider that takes others with it is named where no device does.
    let later = section(&made.sections, "What stops the most").and_then(|s| s.table.as_ref());
    let later = later.map_or(0, |t| t.rows.iter().filter(|r| r[0] != "Wall sockets").count());
    if later > 0 {
        for denied in ["No single point", "Nothing takes", "No one device"] {
            assert!(!said.contains(denied) && !health.intro.contains(denied), "{what}: {said} {later}");
        }
    }
    if all.is_empty() {
        return 0;
    }
    assert!(!said.contains("No single point") && !said.contains("Nothing takes"), "{what}: {said}");
    assert!(!health.intro.starts_with("No one device"), "{what}: {}", health.intro);
    assert!(score(&made).is_none_or(|s| s < 100), "{what}: {:?}, {all:?}", score(&made));
    let table = table.unwrap_or_else(|| panic!("{what}: no table, and {all:?}"));
    let column = |title: &str| table.columns.iter().position(|c| c == title);
    for (name, services, devices) in &all {
        let row = table.rows.iter().find(|r| r[0] == *name);
        let row = row.unwrap_or_else(|| panic!("{what}: {name} is not on the first page, {all:?}"));
        let number = |title: &str| {
            let cell = column(title).map_or("0", |c| row[c].as_str());
            cell.split([' ', ',']).next().unwrap().parse::<usize>().unwrap()
        };
        assert_eq!(number("Services that stop"), *services, "{what}: {name}");
        assert!(number("Devices that stop or are cut off") >= *devices, "{what}: {name}, {row:?}");
    }
    let count = health.figures.iter().find(|f| f.1 == "Single points of failure").unwrap();
    assert_eq!(count.0, table.rows.len().to_string(), "{what}");
    assert!(said.contains(&format!("{} single point", count.0)), "{what}: {said}");
    1
}

#[test]
fn a_list_of_services_without_a_link_has_its_single_points() {
    assert_eq!(check(&school(), "school"), 1);
    let made = outline(&school(), "2027-01-01");
    let said = section(&made.sections, "Summary").unwrap().paragraphs.join(" ");
    assert!(said.contains("If SRV-01 stops, 4 services stop with it."), "{said}");
    // There is nothing drawn to give a number to.
    assert_eq!(score(&made), None);
}

#[test]
fn cables_in_a_rack_count_without_a_link() {
    assert_eq!(check(&cabinet(), "cabinet"), 1);
    let made = outline(&cabinet(), "2027-01-01");
    let racks = section(&made.sections, "Racks").unwrap().table.as_ref().unwrap();
    let cell = |title: &str| racks.rows[0][racks.columns.iter().position(|c| c == title).unwrap()].as_str();
    assert_eq!(cell("Cables to other rooms"), "0");
    assert_eq!(cell("Cables to devices outside the racks"), "8");
}

#[test]
fn where_nothing_is_joined_nothing_is_called_sound() {
    let mut d = Document::new("Two");
    device(&mut d, DeviceType::Switch, "a");
    device(&mut d, DeviceType::Server, "b");
    let made = outline(&d, "2027-01-01");
    let said = section(&made.sections, "Summary").unwrap().paragraphs.join(" ");
    assert!(said.contains("What fails together is not known"), "{said}");
    let health = section(&made.sections, "Health and risks").unwrap();
    assert!(!health.intro.starts_with("No one device"), "{}", health.intro);
    assert_eq!(score(&made), None);
}

#[test]
fn page_one_never_denies_what_a_later_page_says() {
    let mut dice = Dice(20_270_101);
    let found: usize = (0..600).map(|n| check(&wild(&mut dice), &format!("design {n}"))).sum();
    assert!(found > 300, "{found}");
    for (name, make) in sizes::ALL.iter().filter(|(name, _)| !name.starts_with("8-")) {
        check(&make(), name);
    }
    for (name, made) in
        [("office", examples::office()), ("home", examples::home()), ("sample", samples::office())]
    {
        check(&made, name);
    }
}

/// Whoever only looks after services is known for nothing else, so nobody can say that no one notices.
#[test]
fn nobody_is_counted_as_noticing_nothing_where_no_use_is_written_down() {
    let noticing = |d: &Document| {
        let made = outline(d, "2027-01-01");
        let own = section(&made.sections, "What stops the most").unwrap();
        let table = own.table.as_ref().unwrap();
        let at = table.columns.iter().position(|t| t == "People who notice").unwrap();
        table.rows.iter().map(|r| r[at].to_string()).collect::<Vec<_>>()
    };
    let mut d = school();
    assert!(d.people.is_empty() && !noticing(&d).is_empty());
    assert!(noticing(&d).iter().all(|n| n == "Not said"), "{:?}", noticing(&d));
    let tom = Person::new("Tom", PersonKind::Person);
    let id = tom.id.clone();
    d.people.insert(tom);
    d.services.update("Files", |s| s.keepers = vec![id.clone()]);
    assert!(noticing(&d).iter().all(|n| n == "Not said"), "{:?}", noticing(&d));
    d.people.update(id.as_str(), |p| p.needs = vec![Need::new(vec![Target::service("Backup".into())])]);
    assert!(noticing(&d).iter().all(|n| n == "1"), "{:?}", noticing(&d));
}

/// Nobody has said that such a device is active, so neither the documentation nor a list says it.
#[test]
fn a_status_that_nobody_set_is_left_empty() {
    let mut d = school();
    d.devices.update("NAS", |d| d.status = Some(Lifecycle::Active));
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    let paper = text(nexmap_export::document::markdown(&d, "2027-01-01").bytes);
    let list = text(nexmap_export::csv::inventory(&d, &nexmap_export::diagram::Scope::Whole).bytes);
    let row = |of: &str, start: &str| of.lines().find(|l| l.starts_with(start)).unwrap().to_owned();
    assert!(row(&paper, "| NAS | Server |").contains("active"));
    assert!(!row(&paper, "| SRV-01 | Server |").contains("active"));
    assert!(row(&list, "NAS,").contains("active") && !row(&list, "SRV-01,").contains("active"));
}

/// The same for a service, its protocol, and the kind of a cable that goes by its ports.
#[test]
fn what_nobody_said_of_a_service_or_a_cable_is_not_said_for_them() {
    let mut d = school();
    let port = |protocol| ServicePort { protocol, ..ServicePort::new(53, Protocol::Tcp) };
    d.services.update("DNS", |s| (s.status, s.ports) = (Some(Lifecycle::Active), vec![port(None)]));
    d.services.update("Files", |s| s.ports = vec![port(Some(Protocol::Udp))]);
    let table = String::from_utf8(nexmap_export::services::table(&d).bytes).unwrap();
    let row = |start: &str| table.lines().find(|l| l.starts_with(start)).unwrap().to_owned();
    assert!(row("DNS,").contains(",active,") && !row("Directory,").contains("active"));
    assert!(!table.contains("tcp") && row("Files,").contains("53/udp"));

    for (id, kind) in [("a", None), ("b", Some(CableKind::Cat6a))] {
        let end = |device: &str| PortRef { device_id: device.into(), iface_id: id.into() };
        for device in ["SRV-01", "SRV-02"] {
            let made = Interface { id: id.into(), kind: Some("RJ45".into()), ..Interface::new(id) };
            d.devices.update(device, |d| d.interfaces.push(made));
        }
        let cable = RackCable::new(end("SRV-01"), end("SRV-02"), "#2563eb");
        d.rack_cables.insert(RackCable { id: id.into(), kind, ..cable });
    }
    let all = nexmap_rack::schedules::Scope::All;
    let list = nexmap_export::csv::cable_schedule(&d, all, nexmap_engine::LengthUnit::Metres);
    let list = String::from_utf8(list.bytes).unwrap();
    let guessed: Vec<bool> = list.lines().skip(1).map(|l| l.trim_end().ends_with(",yes")).collect();
    assert_eq!(guessed, [true, false], "{list}");
}
