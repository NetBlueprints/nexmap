//! Passwords written into every field of what runs, in the forms in which people write them:
//! whether they are found before anything is saved, and whether they are gone from every file.

#![allow(clippy::unwrap_used)]

use nexmap_engine::LengthUnit;
use nexmap_export::{
    Stamp, csv,
    diagram::DiagramOptions,
    document,
    onesheet::{self, SheetOptions},
    package,
    services::{self, PlanOptions},
    viewer,
};
use nexmap_model::*;
use nexmap_rack::{buying::There, schedules::Scope};

/// The password, and how somebody writes it down. What stands before the bar has to be plain.
const FORMS: [&str; 30] = [
    "password: {}",
    "Password = {}",
    "pw: {}",
    "pwd {}",
    "Passwort: {}",
    "admin / {}",
    "admin:{}",
    "user admin, password {}",
    "login admin pass {}",
    "The password is {}",
    "DB_PASSWORD={}",
    "docker run -e DB_PASSWORD={} -p 80:80 app",
    "docker run -e MYSQL_ROOT_PASSWORD={} mysql",
    "curl -u admin:{} http://192.0.2.7/start",
    "mysql -u root -p{} shop",
    "sshpass -p {} ssh root@host",
    "Authorization: Bearer {}",
    "https://admin:{}@192.0.2.7/",
    "postgres://shop:{}@db/shop",
    "rtsp://cam:{}@192.0.2.9/1",
    "api key {}",
    "API_KEY={}",
    "token: {}",
    "smbclient //nas/share -U robin%{}",
    "PGPASSWORD={} psql -h db",
    "systemctl start shop --password={}",
    "restic -r rest:https://b:{}@backup/ snapshots",
    "PIN: {}",
    "wifi key: {}",
    "root/{}",
];

/// Names that are said of a service and of people.
const FIELDS: [&str; 24] = [
    "notes",
    "data",
    "backup",
    "start",
    "address",
    "public name",
    "network",
    "version",
    "image",
    "size",
    "name",
    "port",
    "need, notes",
    "need, role",
    "person, contact",
    "person, notes",
    "person, need",
    "need, named",
    "runs on, named",
    "priority",
    "line to buy, name",
    "line to buy, note",
    "cable, notes",
    "pattern of labels",
];

fn design(field: &str, text: &str) -> Document {
    let mut doc = nexmap_running::examples::home();
    let id = doc.services.at(0).unwrap().id.clone();
    let who = doc.people.at(0).unwrap().id.clone();
    let some = Some(text.to_owned());
    doc.services.update(id.as_str(), |s| match field {
        "notes" => s.notes = some.clone(),
        "data" => s.data = some.clone(),
        "backup" => s.backup = some.clone(),
        "start" => s.start = some.clone(),
        "address" => s.address = some.clone(),
        "public name" => s.public_name = some.clone(),
        "network" => s.network = some.clone(),
        "version" => s.version = some.clone(),
        "image" => s.image = some.clone(),
        "size" => s.size = some.clone(),
        "name" => s.name = text.to_owned(),
        "port" => s.ports = vec![ServicePort { name: some.clone(), ..ServicePort::new(80, Protocol::Tcp) }],
        "need, notes" => s.needs.push(Need { notes: some.clone(), ..Need::new([]) }),
        "need, named" => s.needs.push(Need { named: some.clone(), ..Need::new([]) }),
        "runs on, named" => (s.runs_on, s.runs_on_named) = (Vec::new(), some.clone()),
        "priority" => s.priority = some.clone(),
        "need, role" => s.needs.push(Need { role: some.clone(), ..Need::new([]) }),
        _ => {}
    });
    doc.people.update(who.as_str(), |p| match field {
        "person, contact" => p.contact = some.clone(),
        "person, notes" => p.notes = some.clone(),
        "person, need" => p.needs.push(Need { notes: some.clone(), ..Need::new([]) }),
        _ => {}
    });
    let line = || Purchase { own: Some(true), name: Some("Cage nuts".into()), ..Purchase::new() };
    match field {
        "line to buy, name" => drop(doc.purchases.insert(Purchase { name: some, ..line() })),
        "line to buy, note" => drop(doc.purchases.insert(Purchase { note: some, ..line() })),
        "cable, notes" => {
            let layer = doc.layers.at(0).unwrap().id.clone();
            let mut end = |name: &str| {
                let port = Interface::new("1");
                let at = PortRef { device_id: name.into(), iface_id: port.id.clone() };
                let device = Device::new(DeviceType::Switch, 0., 0., layer.clone());
                doc.devices.insert(Device { id: name.into(), interfaces: vec![port], ..device });
                at
            };
            let cable = RackCable { notes: some, ..RackCable::new(end("one"), end("two"), "#2563eb") };
            doc.rack_cables.insert(cable);
        }
        "pattern of labels" => doc.project.label_scheme = some,
        _ => {}
    }
    doc
}

/// Every file that says something of what runs, as text.
fn files(doc: &Document) -> Vec<(&'static str, String)> {
    let text = |e: nexmap_export::Export| String::from_utf8_lossy(&e.bytes).into_owned();
    let diagram = DiagramOptions::default();
    vec![
        ("the design", to_json(doc).unwrap()),
        ("documentation.md", text(document::markdown(doc, Stamp::from("2026-01-02")))),
        ("documentation.html", text(document::html(doc, &diagram))),
        ("services.csv", text(services::table(doc))),
        ("services.svg", text(services::svg(doc, &PlanOptions::default()))),
        ("sheet.svg", text(onesheet::svg(doc, &SheetOptions::default()))),
        ("page.html", text(viewer::html(doc, &diagram))),
        ("cables.csv", text(csv::cable_schedule(doc, Scope::All, LengthUnit::Metres))),
        ("what to order.csv", text(csv::what_to_order(doc, Scope::All, &There::Nothing, LengthUnit::Metres))),
        ("the typed list", nexmap_running::typed::write(doc)),
    ]
}

#[test]
#[ignore = "prints which forms are not known in which field"]
fn passwords_in_every_field() {
    for secret in ["Kx7hunterQ2", "blauwal-42", "Sommer2024!"] {
        let (mut asked, mut unseen, mut left) = (0, Vec::new(), Vec::new());
        for form in FORMS {
            let (mut no, mut stays) = (Vec::new(), Vec::new());
            for field in FIELDS {
                asked += 1;
                let doc = design(field, &form.replace("{}", secret));
                if doc.secrets(Care::Strict).is_empty() {
                    no.push(field);
                    continue;
                }
                let clean = doc.without_secrets(Care::Strict);
                if to_json(&clean).unwrap().contains(secret) {
                    stays.push(field);
                }
            }
            if !no.is_empty() {
                let all = if no.len() == FIELDS.len() { "every field".into() } else { no.join("; ") };
                unseen.push(format!("{form}: {all}"));
            }
            if !stays.is_empty() {
                left.push(format!("{form}: {}", stays.join("; ")));
            }
        }
        println!(
            "== {secret}: {asked} asked\nnot found:\n   {}\nfound, but stays:\n   {}",
            unseen.join("\n   "),
            left.join("\n   ")
        );
    }
}

/// Where a password in a field gets to, and that none of it is there once it is left out.
#[test]
fn what_is_left_out_is_in_no_file() {
    let secret = "Kx7hunterQ2";
    // The latter two are what a line break lost makes of a note.
    let forms = ["password: {}", "Old onepw: {}", "Sparesnmp-server community {} RO"];
    for (field, form) in FIELDS.into_iter().flat_map(|field| forms.map(|form| (field, form))) {
        let doc = design(field, &form.replace("{}", secret));
        assert!(!doc.secrets(Care::Strict).is_empty(), "{field}");
        let at: Vec<&str> = files(&doc).into_iter().filter(|f| f.1.contains(secret)).map(|f| f.0).collect();
        println!("{field}: {}", at.join(", "));
        let clean = doc.without_secrets(Care::Strict);
        for (file, text) in files(&clean) {
            assert!(!text.contains(secret), "{field} is in {file}");
        }
        let all = package::handoff(&clean, &package::PackageOptions { buying: true, ..Default::default() })
            .unwrap();
        assert!(!String::from_utf8_lossy(&all.bytes).contains(secret));
    }
}
