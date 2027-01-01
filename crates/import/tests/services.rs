//! Tables of services.

// Helpers outside a test function may unwrap too.
#![allow(clippy::unwrap_used)]

mod common;
#[path = "common/vsdx.rs"]
#[allow(dead_code)]
mod vsdx;

use common::*;
use nexmap_import::{Asked, Field, Group, Meant, Preview, Source, Table, TableKind, read, read_text};
use nexmap_model::{Device, DeviceType, Document, Id, Service, Target};

fn table(preview: &mut Preview) -> &mut Table {
    match &mut preview.source {
        Source::Table(table) => table,
        other => panic!("not a table: {other:?}"),
    }
}

/// Everything about the services of a design in words, sorted.
fn told(doc: &Document) -> Vec<String> {
    let name = |t: &Target| match (t.device_id(), t.service_id()) {
        (Some(id), _) => doc.devices.get(id.as_str()).unwrap().name.clone(),
        (_, Some(id)) => doc.services.get(id.as_str()).unwrap().name.clone(),
        _ => "internet".into(),
    };
    let one = |s: &Service| {
        let on: Vec<String> = s.runs_on.iter().map(name).collect();
        let needs = s.needs.iter().map(|n| {
            let sign = if n.is_optional() { "?" } else { "" };
            n.at_least.map(|least| format!("{least} of ")).unwrap_or_default()
                + &n.any_of.iter().map(name).collect::<Vec<_>>().join("|")
                + sign
        });
        let keepers = s.keepers.iter().map(|k| doc.people.get(k.as_str()).unwrap().name.clone());
        let parts =
            [on.join(">"), needs.collect::<Vec<_>>().join(","), keepers.collect::<Vec<_>>().join(",")];
        format!("{}: {}", s.name, parts.join("; "))
    };
    let mut all: Vec<String> = doc.services.iter().map(one).collect();
    all.sort();
    all
}

fn open(preview: &Preview) -> Vec<&str> {
    preview.questions.iter().filter(|q| q.answer.is_none()).map(|q| q.name.as_str()).collect()
}

fn answer(preview: &mut Preview, doc: &Document, name: &str, meant: Meant) {
    let key =
        preview.questions.iter().find(|q| q.name == name).unwrap_or_else(|| panic!("{name}")).key.clone();
    table(preview).services.answer(&key, Some(meant));
    preview.refresh(doc);
}

const SMALL: &str = "Service;Runs on;Needs;Owner;Address\n\
    DNS;pi;;Mia Holm;192.0.2.3\n\
    Mail;srv01;DNS, internet;Mia Holm;mail.example.net\n\
    Files;srv01;dns;IT team;\n\
    Print;srv-01;Files or Mail;;\n";

#[test]
fn a_plain_table_is_read_without_a_question() {
    let (doc, preview) = import_file(SMALL.as_bytes(), "services.csv", &empty());
    assert_eq!(open(&preview), Vec::<&str>::new());
    assert_eq!(
        told(&doc),
        [
            "DNS: pi; ; Mia Holm",
            "Files: srv01; DNS; IT team",
            "Mail: srv01; DNS,internet; Mia Holm",
            "Print: srv01; Files|Mail; "
        ]
    );
    // One machine, however it is written.
    assert_eq!((doc.devices.len(), doc.people.len()), (2, 2));
    assert!(doc.devices.iter().all(|d| d.device_type == DeviceType::Server));
    let line = preview.changes.iter().find(|c| c.label == "Mail").unwrap();
    assert_eq!(
        line.to,
        "runs on srv01 · needs DNS, the internet · looked after by Mia Holm · mail.example.net"
    );
}

#[test]
fn the_same_table_twice_doubles_nothing_and_a_changed_one_shows_was_and_now() {
    let (doc, _) = import_file(SMALL.as_bytes(), "services.csv", &empty());
    let again = read(SMALL.as_bytes(), Some("services.csv"), &doc).unwrap();
    assert!(again.changes.is_empty(), "{:?}", again.changes);
    assert!(said(&again, "4 services are in your design already"));

    let other = SMALL.replace("Files;srv01;dns", "Files;srv02;Mail").replace("192.0.2.3", "192.0.2.4");
    let mut changed = read(other.as_bytes(), Some("services.csv"), &doc).unwrap();
    let lines: Vec<_> =
        changed.changes.iter().map(|c| (c.label.as_str(), c.from.as_deref(), c.to.as_str(), c.on)).collect();
    assert_eq!(
        lines,
        [
            ("srv02", None, "Server", true),
            ("DNS address", Some("192.0.2.3"), "192.0.2.4", false),
            ("Files runs on", Some("srv01"), "srv02", false),
            ("Files needs as well", None, "Mail", true),
            ("Files needs only", Some("DNS"), "Mail", false),
        ]
    );
    for change in &mut changed.changes {
        change.on = true;
    }
    let mut doc = doc;
    changed.apply(&mut doc);
    assert_eq!(told(&doc)[1], "Files: srv02; Mail; IT team");
    assert!(read(other.as_bytes(), Some("services.csv"), &doc).unwrap().changes.is_empty());
}

#[test]
fn what_is_left_out_leaves_no_loose_end() {
    let mut preview = read(SMALL.as_bytes(), Some("services.csv"), &empty()).unwrap();
    for change in &mut preview.changes {
        change.on = !["srv01", "Mail", "Mia Holm"].contains(&change.label.as_str());
    }
    let mut doc = empty();
    preview.apply(&mut doc);
    assert_eq!(told(&doc), ["DNS: pi; ; ", "Files: ; DNS; IT team", "Print: ; Files; "]);
}

const COUNTED: &str = "Service;Runs on;Can move to;Needs;Better with\n\
    DNS 1;hv1;;;\n\
    DNS 2;hv2;;;\n\
    DNS 3;hv3;;;\n\
    Cache;hv1;;;\n\
    Mail;hv1;hv2, hv3;at least two of DNS 1, DNS 2 or DNS 3;Cache\n\
    Shop;;hv2;any of DNS 1, DNS 2;\n\
    Till;hv1;;\"2 von DNS 1, DNS 2\";\n";

#[test]
fn how_many_it_takes_and_where_it_moves_are_read() {
    let (doc, preview) = import_file(COUNTED.as_bytes(), "services.csv", &empty());
    assert_eq!(open(&preview), Vec::<&str>::new());
    let all = told(&doc);
    assert_eq!(all[4], "Mail: hv1>hv2>hv3; 2 of DNS 1|DNS 2|DNS 3,Cache?; ");
    // Where it moves to is not where it runs.
    assert_eq!(all[5], "Shop: ; DNS 1|DNS 2; ");
    assert!(preview.left_out.iter().any(|t| t.starts_with("Row 7: ") && t.contains("hv2")));
    assert_eq!(all[6], "Till: hv1; DNS 1,DNS 2; ");
    let line = preview.changes.iter().find(|c| c.label == "Mail").unwrap();
    assert_eq!(
        line.to,
        "runs on hv1, then hv2, then hv3 · needs two of DNS 1, DNS 2, DNS 3 · works better with Cache"
    );
    let again = read(COUNTED.as_bytes(), Some("services.csv"), &doc).unwrap();
    assert!(again.changes.is_empty(), "{:?}", again.changes);

    // One is not two, and what it goes on without is not what it needs.
    let other = COUNTED
        .replace("at least two of", "one of")
        .replace(";any of DNS 1, DNS 2;", ";;any of DNS 1, DNS 2");
    let mut changed = read(other.as_bytes(), Some("services.csv"), &doc).unwrap();
    let lines: Vec<_> =
        changed.changes.iter().map(|c| (c.label.as_str(), c.from.as_deref(), c.to.as_str(), c.on)).collect();
    assert_eq!(
        lines,
        [
            ("Mail needs", Some("two of DNS 1, DNS 2, DNS 3"), "DNS 1 or DNS 2 or DNS 3", false),
            ("Shop needs", Some("DNS 1 or DNS 2"), "DNS 1 or DNS 2 (optional)", false),
        ]
    );
    for change in &mut changed.changes {
        change.on = true;
    }
    let mut doc = doc;
    changed.apply(&mut doc);
    assert_eq!(told(&doc)[4], "Mail: hv1>hv2>hv3; DNS 1|DNS 2|DNS 3,Cache?; ");
    assert_eq!(told(&doc)[5], "Shop: ; DNS 1|DNS 2?; ");
    assert!(read(other.as_bytes(), Some("services.csv"), &doc).unwrap().changes.is_empty());
}

/// Two of three cannot be said while one of them is not known, and a second machine is not the
/// first one only because that is spelt wrong.
#[test]
fn half_an_answer_is_none() {
    let csv = COUNTED
        .replace("or DNS 3;Cache", "or DSN 3;Cache")
        .replace("Till;hv1;;", "Till;hv1.example.net, hv3;;");
    let (doc, preview) = import_file(csv.as_bytes(), "services.csv", &empty());
    assert_eq!(open(&preview), ["hv1.example.net", "DSN 3"]);
    let own = |name: &str| doc.services.iter().find(|s| s.name == name).unwrap();
    assert_eq!(own("Mail").needs.iter().find_map(|n| n.open_name()), Some("two of DNS 1, DNS 2, DSN 3"));
    assert_eq!((own("Till").runs_on.len(), own("Till").open_place()), (0, Some("hv1.example.net")));
    assert!(preview.left_out.iter().any(|t| t.contains("hv3")), "{:?}", preview.left_out);

    let mut again = read(csv.as_bytes(), Some("services.csv"), &doc).unwrap();
    assert!(again.changes.is_empty(), "{:?}", again.changes);
    let id = |name: &str| again.questions.iter().find(|q| q.name == name).unwrap().offers[0].meant.clone();
    let (host, dns) = (id("hv1.example.net"), id("DSN 3"));
    answer(&mut again, &doc, "hv1.example.net", host);
    answer(&mut again, &doc, "DSN 3", dns);
    let mut doc = doc;
    again.apply(&mut doc);
    let all = told(&doc);
    assert_eq!(all[4], "Mail: hv1>hv2>hv3; Cache?,2 of DNS 1|DNS 2|DNS 3; ");
    assert_eq!(all[6], "Till: hv1>hv3; DNS 1,DNS 2; ");
    assert!(read(csv.as_bytes(), Some("services.csv"), &doc).unwrap().changes.is_empty());
}

#[test]
fn a_name_that_is_only_near_is_asked_once() {
    let csv = "Service,Runs on,Needs\nDNS,DC01,\nMail,DC01,DNS\nWiki,DCO1,Datenbank\nShop,DC01,\"DSN, Datenbank\"\nTill,DC01,DSN\n";
    let mut preview = read(csv.as_bytes(), Some("a.csv"), &empty()).unwrap();
    let asked: Vec<_> =
        preview.questions.iter().map(|q| (q.name.as_str(), q.rows.as_slice(), q.near)).collect();
    assert_eq!(asked, [("DCO1", &[4][..], 1), ("Datenbank", &[4, 5], 0), ("DSN", &[5, 6], 1)]);
    assert_eq!(preview.questions[2].place(), "rows 5 and 6");
    let doc = empty();
    answer(&mut preview, &doc, "DCO1", Meant::Machine("dc01".into()));
    answer(&mut preview, &doc, "DSN", Meant::Row(2));
    answer(&mut preview, &doc, "Datenbank", Meant::NewService);
    assert!(open(&preview).is_empty());
    let mut doc = empty();
    preview.apply(&mut doc);
    assert_eq!(doc.services.len(), 6);
    assert_eq!(told(&doc)[3], "Shop: DC01; DNS,Datenbank; ");
    // The answers hold when what they are about is in the design.
    preview.refresh(&doc);
    assert!(open(&preview).is_empty() && preview.changes.is_empty(), "{:?}", preview.changes);
}

#[test]
fn strokes_are_asked_once_for_the_table() {
    let csv = "Service,Runs on,Needs\nDC1,a1,\nDC2,b1,\nMail,a1,DC1/DC2\nWiki,b1,DC1/2\n";
    let doc = empty();
    let mut preview = read(csv.as_bytes(), Some("a.csv"), &doc).unwrap();
    assert_eq!(preview.questions.len(), 1);
    assert_eq!(
        (preview.questions[0].asked, preview.questions[0].rows.as_slice()),
        (Asked::Together, &[4, 5][..])
    );
    for (meant, needs) in [(Meant::Both, "DC1,DC2"), (Meant::OneIsEnough, "DC1|DC2")] {
        answer(&mut preview, &doc, "DC1/DC2", meant);
        let mut doc = empty();
        preview.apply(&mut doc);
        assert_eq!(told(&doc)[2..], [format!("Mail: a1; {needs}; "), format!("Wiki: b1; {needs}; ")]);
    }
}

#[test]
fn columns_without_a_name_are_known_by_their_cells() {
    let csv = "Was,Kiste,Basis\nDNS,nas,-\nMail,srv1,DNS\nWiki,srv1,\"DNS, Mail\"\n";
    let mut preview = read(csv.as_bytes(), Some("a.csv"), &empty()).unwrap();
    table(&mut preview).set_kind(TableKind::Services);
    preview.refresh(&empty());
    let columns = [Field::Name, Field::RunsOn, Field::Needs].map(|f| table(&mut preview).column(f));
    assert_eq!(columns, [Some(0), Some(1), Some(2)]);
    assert!(said(&preview, "\"Basis\" is taken for \"Needs\" by what stands in it"));
    // Somebody who says no is not asked again.
    table(&mut preview).set_column(Field::Needs, None);
    preview.refresh(&empty());
    assert_eq!(table(&mut preview).column(Field::Needs), None);
}

#[test]
fn a_list_of_virtual_machines_carries_what_runs_on_them() {
    let list = "VM,Host,IP,Powerstate\nvm-app,pve3,192.0.2.20,poweredOn\nvm-db,pve3,192.0.2.21,poweredOff\n";
    let mut doc = empty();
    doc.devices.insert(Device { name: "PVE3".into(), ..device("PVE3", DeviceType::Server) });
    let (doc, preview) = import_file(list.as_bytes(), "vms.csv", &doc);
    assert!(said(&preview, "\"poweredOff\" is not a status"));
    assert!(
        doc.services.iter().all(|s| s.kind.as_deref() == Some("virtual-machine") && s.suggested.is_empty())
    );
    let (doc, preview) =
        import_file(b"Application,Server,Requires\nShop,VM-APP,vm-db\nDB,vm-db,\n", "b.csv", &doc);
    assert!(preview.questions.is_empty(), "{:?}", preview.questions);
    assert_eq!(told(&doc), ["DB: vm-db; ; ", "Shop: vm-app; vm-db; ", "vm-app: PVE3; ; ", "vm-db: PVE3; ; "]);
    assert_eq!(doc.devices.len(), 1);
}

#[test]
fn a_row_may_go_on_below_and_a_title_is_no_service() {
    let csv = "Service,Runs on,Needs,Notes\nOffice,,,\nMail,srv1,DNS,\n,,Files,old\nFiles,,,\nDNS,srv1,,\nWiki,srv1,Mail,\nFiles,srv1,DNS,\n";
    let (doc, preview) = import_file(csv.as_bytes(), "a.csv", &empty());
    let title = preview.changes.iter().find(|c| c.label == "Office").unwrap();
    assert_eq!((title.on, title.group), (false, Group::Conflict));
    assert_eq!(
        told(&doc),
        ["DNS: srv1; ; ", "Files: srv1; DNS; ", "Mail: srv1; DNS,Files; ", "Wiki: srv1; Mail; "]
    );
    assert!(said(&preview, "Rows 5 and 8 are both about Files"), "{:?}", preview.notes);
}

/// Several rows about one service, in any order and however its name is written. Pasted again they
/// change nothing.
#[test]
fn rows_that_belong_together_do_so_the_next_time_too() {
    fn orders(rows: &[&'static str]) -> Vec<Vec<&'static str>> {
        if rows.is_empty() {
            return vec![Vec::new()];
        }
        let mut out = Vec::new();
        for i in 0..rows.len() {
            let mut rest = rows.to_vec();
            let first = rest.remove(i);
            out.extend(orders(&rest).into_iter().map(|more| [vec![first], more].concat()));
        }
        out
    }
    let mut wrong = Vec::new();
    for (count, rows) in [
        (1, &["Wiki;;DNS", "Wiki;srv01;Mail"][..]),
        (1, &["Wiki;;DNS", "wiki;srv01;Mail", " WIKI ;;Files"]),
        (1, &["Wiki;?;DNS", "Wi ki;SRV01;Mail", "wi-ki;srv 01;"]),
        (2, &["Wiki;;DNS", "wiki;srv01;Mail", "WIKI;srv02;"]),
        (2, &["Wiki;srv01;DNS", "Wiki;srv02;Mail", "Wiki;srv02;Files"]),
        (1, &["Wiki;;DNS", "Wiki;;Mail"]),
        (1, &["Wiki;Docker;DNS", "Wiki;;Mail", "Docker;srv01;"]),
    ] {
        for order in orders(rows) {
            let others = "DNS;srv01;\nMail;srv01;\nFiles;srv01;";
            let text = format!("Service;Runs on;Needs\n{}\n{others}\n", order.join("\n"));
            let (mut doc, _) = import_file(text.as_bytes(), "s.csv", &empty());
            let is_wiki = |s: &&Service| s.name.to_lowercase().replace([' ', '-'], "") == "wiki";
            assert_eq!(doc.services.iter().filter(is_wiki).count(), count, "{order:?}");
            for turn in 2..4 {
                let before = told(&doc);
                let preview = read(text.as_bytes(), Some("s.csv"), &doc).unwrap();
                let on = preview.changes.iter().filter(|c| c.on).count();
                preview.apply(&mut doc);
                if on > 0 || told(&doc) != before {
                    wrong.push(format!("{order:?}, time {turn}: {:?}", told(&doc)));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong, {}", wrong.len(), wrong[0]);
}

#[test]
fn passwords_stay_out() {
    let text =
        "Service\tRuns on\tNotes\nMail\tsrv1\tadmin password: Winter2026!\nWi-Fi password\t\tkuh-gras-99!\n";
    let preview = read_text(text, &empty()).unwrap();
    assert!(!preview.withheld.is_empty());
    let mut doc = empty();
    preview.apply(&mut doc);
    let all = format!("{doc:?}{:?}{:?}", preview.notes, preview.left_out);
    assert!(!all.contains("Winter2026") && !format!("{doc:?}").contains("kuh-gras"));
}

#[test]
fn a_second_table_below_can_be_read_instead() {
    let csv = "Our services\n\nService,Runs on\nMail,srv1\n\nMachines\nVM,Host\nvm1,srv1\nvm2,srv1\n";
    let mut preview = read(csv.as_bytes(), Some("a.csv"), &empty()).unwrap();
    assert_eq!(preview.totals().services, 1);
    assert!(said(&preview, "Another table begins in row 7"), "{:?}", preview.notes);
    let (row, _) = table(&mut preview).next_headings().unwrap();
    table(&mut preview).set_heading_row(row);
    preview.refresh(&empty());
    assert_eq!(preview.totals().services, 2);
    table(&mut preview).set_heading_row(1);
    preview.refresh(&empty());
    assert_eq!(preview.totals().services, 1);
}

#[test]
fn odd_tables_are_read_without_harm() {
    let id = Id::from("x");
    let mut doc = empty();
    doc.services.insert(Service {
        id: id.clone(),
        runs_on: vec![Target::service(id)],
        ..Service::new("Loop")
    });
    for csv in [
        "Service,Runs on,Needs\nA,B,A\nB,A,B\nLoop,Loop,Loop\n",
        "Service,Runs on\nA,A\n",
        "Service,Needs\n???,???\n-,-\n.,.\n",
        "Service,Runs on,Needs\nA,docker,\"((,/,//)\"\n",
        "Service,Runs on,Needs\nA,/,/\nB,a/b/c,a/b/c\n",
        "Service,Runs on,Needs\nß,ẞ,İ or ı optional\n",
    ] {
        let preview = read(csv.as_bytes(), Some("a.csv"), &doc).unwrap();
        let mut doc = doc.clone();
        preview.apply(&mut doc);
        let _ = nexmap_model::Running::new(&doc);
    }
}

/// What nobody has answered comes in by its name, and an answer takes its place in whatever way it
/// is given.
#[test]
fn an_open_name_stays_with_the_service_until_somebody_answers() {
    let csv = "Service,Runs on,Needs\nDNS,DC01,\nMail,DC01,\"DNS, Datenbank\"\nShop,DCO1,DSN or DNS\nTill,DC01,DSN (tills only)\n";
    let mut preview = read(csv.as_bytes(), Some("a.csv"), &empty()).unwrap();
    assert_eq!(open(&preview), ["DCO1", "Datenbank", "DSN"]);
    let line = preview.changes.iter().find(|c| c.label == "Mail").unwrap();
    assert_eq!(line.to, "runs on DC01 · needs DNS, “Datenbank”");
    let mut doc = empty();
    preview.apply(&mut doc);
    let names = |doc: &Document| doc.open_names().into_iter().map(|n| n.name).collect::<Vec<_>>();
    assert_eq!(names(&doc), ["Datenbank", "DSN", "DCO1"]);
    assert!(
        preview.left_out.iter().any(|l| l.contains("Row 4: DSN would do as well")),
        "{:?}",
        preview.left_out
    );
    // The same again says nothing new, and an answer in the window takes the name away.
    preview.refresh(&doc);
    assert!(preview.changes.is_empty(), "{:?}", preview.changes);
    let dns = doc.services.iter().find(|s| s.name == "DNS").unwrap().id.clone();
    answer(&mut preview, &doc, "DSN", Meant::Service(dns.clone()));
    answer(&mut preview, &doc, "Datenbank", Meant::LeaveOut);
    answer(&mut preview, &doc, "DCO1", Meant::Device(doc.devices.iter().next().unwrap().id.clone()));
    assert!(preview.changes.iter().all(|c| c.on && c.from.is_none()), "{:?}", preview.changes);
    let mut answered = doc.clone();
    preview.apply(&mut answered);
    assert!(names(&answered).is_empty());
    assert_eq!(told(&answered)[1..], ["Mail: DC01; DNS; ", "Shop: DC01; DNS; ", "Till: DC01; DNS; "]);
    // Answered by hand in the design, a new reading does not bring the name back.
    doc.answer_name("DSN", &[Target::service(dns)], false);
    doc.forget_name("DCO1");
    let again = read(csv.as_bytes(), Some("a.csv"), &doc).unwrap();
    let lines: Vec<&str> = again.changes.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(lines, ["Shop runs on"], "that one has no place yet");
}

#[test]
fn a_priority_becomes_an_order_and_keeps_its_word() {
    let doc = empty();
    let orders = |preview: &Preview| -> Vec<String> {
        let mut doc = empty();
        preview.apply(&mut doc);
        let one = |s: &Service| {
            let order = s.start_order.as_ref().map_or("-".into(), ToString::to_string);
            format!("{} {order}", s.priority.as_deref().unwrap_or("-"))
        };
        doc.services.iter().map(one).collect()
    };
    let numbers = "Service,Runs on,Priority\nDNS,a1,1\nMail,a1,2\nWiki,a1,3\nShop,a1,\n";
    let mut preview = read(numbers.as_bytes(), Some("a.csv"), &doc).unwrap();
    let question = preview.questions[0].clone();
    assert_eq!((question.asked, question.name.as_str(), question.offers.len()), (Asked::Scale, "1, 2, 3", 2));
    assert_eq!(
        (question.offers[1].name.as_str(), question.offers[1].about.as_str()),
        ("3 comes first", "1 can wait")
    );
    assert_eq!(orders(&preview), ["1 -", "2 -", "3 -", "- -"], "nobody has said which end is the first");
    answer(&mut preview, &doc, "1, 2, 3", Meant::HighFirst);
    assert_eq!(orders(&preview), ["1 later", "2 soon", "3 first", "- -"]);
    // Words say it themselves, and can be told otherwise.
    let words = "Service,Runs on,Criticality\nDNS,a1,High\nMail,a1,low\nWiki,a1,as we like\n";
    let mut preview = read(words.as_bytes(), Some("a.csv"), &doc).unwrap();
    assert_eq!(open(&preview), ["as we like"]);
    assert_eq!(orders(&preview), ["High first", "low later", "as we like -"]);
    answer(&mut preview, &doc, "High, low, as we like", Meant::LeaveOut);
    assert_eq!(orders(&preview), ["High -", "low -", "as we like -"]);
    // A column for the order itself needs no answer.
    let order = "Service,Runs on,Priority,Boot order\nDNS,a1,9,1\nMail,a1,5,2\nWiki,a1,1,3\n";
    let preview = read(order.as_bytes(), Some("a.csv"), &doc).unwrap();
    assert!(preview.questions.is_empty());
    assert_eq!(orders(&preview), ["9 first", "5 soon", "1 later"]);
}

/// A sheet of a school, as Excel writes it, behind one that says something else.
fn school() -> Vec<u8> {
    let rows: Vec<Vec<&str>> = SERVICES_SCHOOL.lines().map(|l| l.split('\t').collect()).collect();
    let rows: Vec<&[&str]> = rows.iter().map(Vec::as_slice).collect();
    vsdx::workbook(&[("Info", &[&["As of autumn"]], &[]), ("Dienste", &rows, &[])])
}

/// Every messy table comes in with few questions, and twice without doubling anything.
#[test]
fn messy_tables_of_forty_services() {
    let machines = import_file(SERVICES_MACHINES.as_bytes(), "vms.csv", &empty()).0;
    assert_eq!((machines.devices.len(), machines.services.len()), (3, 10));
    let tables: [(Vec<u8>, &str, Document, &[&str]); 3] = [
        (school(), "it.xlsx", empty(), &["1, 2, 3", "AD"]),
        (
            SERVICES_WIKI.into(),
            "wiki.txt",
            empty(),
            &["Postgres/Authentik", "DNS", "Cadddy", "Harddisk space", "Prowlar", "Mosquito", "Sambaa"],
        ),
        (SERVICES_COMPANY.into(), "apps.csv", machines, &["Payment provider"]),
    ];
    for (bytes, file, design, asked) in tables {
        let first = read(&bytes, Some(file), &design).unwrap();
        assert_eq!(open(&first), asked, "{file}");
        assert_eq!(first.totals().services, 40, "{file}");
        let mut doc = design.clone();
        first.apply(&mut doc);
        let on = doc.services.iter().filter(|s| !s.runs_on.is_empty()).count();
        assert!(on >= design.services.len() + 25, "{file}: {on}");

        let mut again = read(&bytes, Some(file), &doc).unwrap();
        assert!(again.changes.is_empty(), "{file}: {:?}", again.changes);
        assert_eq!(open(&again), asked, "{file}");
        // The questions can be answered then as well: that only adds to what is there.
        for name in asked {
            let question = again.questions.iter().find(|q| q.name == *name).unwrap();
            let meant = match question.offers.first().filter(|_| question.near > 0) {
                _ if question.asked == Asked::Together => Meant::Both,
                Some(offer) => offer.meant.clone(),
                None => Meant::NewService,
            };
            answer(&mut again, &doc, name, meant);
        }
        assert!(open(&again).is_empty());
        assert!(!again.changes.is_empty());
        assert!(again.changes.iter().all(|c| c.on && c.from.is_none()), "{file}: {:?}", again.changes);
        again.apply(&mut doc);
        let last = read(&bytes, Some(file), &doc).unwrap();
        assert!(last.changes.is_empty(), "{file}: {:?}", last.changes);
    }
}

/// Somebody moves one service, adds a need and hands one on, in each of the messy tables.
#[test]
fn a_changed_messy_table_shows_was_and_now() {
    let machines = import_file(SERVICES_MACHINES.as_bytes(), "vms.csv", &empty()).0;
    let said = |before: &str, after: &str, design: &Document| -> Vec<String> {
        assert_ne!(before, after);
        let mut doc = import_file(before.as_bytes(), "a.csv", design).0;
        let mut preview = read(after.as_bytes(), Some("a.csv"), &doc).unwrap();
        let one = |c: &nexmap_import::Change| {
            let was = c.from.as_ref().map(|from| format!("{from} > ")).unwrap_or_default();
            format!("{}: {was}{}{}", c.label, c.to, if c.on { "" } else { " (off)" })
        };
        let lines = preview.changes.iter().map(one).collect();
        preview.changes.iter_mut().for_each(|c| c.on = true);
        preview.apply(&mut doc);
        let last = read(after.as_bytes(), Some("a.csv"), &doc).unwrap();
        assert!(last.changes.is_empty(), "{:?}", last.changes);
        lines
    };
    let school = SERVICES_SCHOOL
        .replace(
            "Papercut\tSRV-FILE\tDruckserver, SQL Server",
            "Papercut\tSRV-APP\tDruckserver, SQL Server, DNS",
        )
        .replace("DHCP\tSRV-DC01\tDNS\tHr. Lindqvist", "DHCP\tSRV-DC01\tDNS\tFr. Okafor");
    let wiki = SERVICES_WIKI.replace("CI runners\tkrypton\tGitea", "CI runners\targon\tGitea, Redis");
    let company = SERVICES_COMPANY
        .replace("Payroll;vm-erp-01;ERP + ERP database;Lena Vogt", "Payroll;vm-web;ERP;Lena Vogt");
    let lines = [
        said(SERVICES_SCHOOL, &school, &empty()),
        said(SERVICES_WIKI, &wiki, &empty()),
        said(SERVICES_COMPANY, &company, &machines),
    ];
    assert_eq!(
        lines,
        [
            &[
                "DHCP looked after by: Hr. Lindqvist > Fr. Okafor (off)",
                "Papercut runs on: SRV-FILE > SRV-APP (off)",
                "Papercut needs as well: DNS",
            ][..],
            &["CI runners runs on: krypton > argon (off)", "CI runners needs as well: Redis"],
            &[
                "Payroll runs on: VM-ERP-01 > VM-WEB (off)",
                "Payroll needs only: ERP, ERP database > ERP (off)",
            ],
        ]
    );
}

/// Nobody needs three hundred things, and what is not read is said.
#[test]
fn more_than_can_be_read_is_said() {
    let all: Vec<String> = (0..300).map(|n| format!("app {n}")).collect();
    let csv = format!("Service,Runs on,Needs\nEverything,\"{}\",\"{}\"\n", all.join(";"), all.join(";"));
    let preview = read(csv.as_bytes(), Some("a.csv"), &empty()).unwrap();
    for (what, most) in [("needs", 200), ("places", 20)] {
        let words = format!("Row 2: only the first {most} {what} are read.");
        assert!(preview.left_out.contains(&words), "{words} in {:?}", preview.left_out);
    }
}

#[test]
fn blank_places_can_mean_the_same_as_above() {
    let mut preview = read(SERVICES_WIKI.as_bytes(), Some("wiki.txt"), &empty()).unwrap();
    table(&mut preview).services.blank_repeats = true;
    preview.refresh(&empty());
    let mut doc = empty();
    preview.apply(&mut doc);
    assert!(doc.services.iter().all(|s| !s.runs_on.is_empty()));
    assert!(told(&doc).iter().any(|l| l.starts_with("Loki: helium; NFS share")));
}

#[test]
fn what_a_messy_table_says_is_what_comes_in() {
    let (doc, _) = import_file(&school(), "it.xlsx", &empty());
    let all = told(&doc);
    for line in [
        "Papercut: SRV-FILE; Druckserver,SQL Server; IT-Team",
        "Offsite Backup: internet; Backup,internet; IT-Team",
        "Alarm / Durchsage: PBX-01; Telefonanlage; Sekretariat",
        "Lizenzserver: SRV-DC02; ; IT-Team",
    ] {
        assert!(all.iter().any(|l| l == line), "{line} in {all:#?}");
    }
    let nas = doc.devices.iter().find(|d| d.name == "NAS-KELLER").unwrap();
    assert_eq!(nas.device_type, DeviceType::Nas);
    let machines = import_file(SERVICES_MACHINES.as_bytes(), "vms.csv", &empty()).0;
    let (doc, _) = import_file(SERVICES_COMPANY.as_bytes(), "apps.csv", &machines);
    let all = told(&doc);
    for line in [
        "Payroll: VM-ERP-01; ERP,ERP database; Lena Vogt",
        "Reports: VM-ERP-01; ERP database; Lena Vogt",
        "Active Directory: VM-DC1>VM-DC2; DNS; ICT",
        "Remote desktop: VM-TS1>VM-TS2; Active Directory,File shares,License server; ICT",
        "CRM: VM-WEB; CRM database,Single sign-on; Aiko Tanaka",
    ] {
        assert!(all.iter().any(|l| l == line), "{line} in {all:#?}");
    }
}

/// Everything the window says beside the lines and the questions.
fn all_said(preview: &Preview) -> String {
    preview.left_out.iter().chain(&preview.notes).cloned().collect::<Vec<_>>().join("\n")
}

#[test]
fn a_priority_that_is_not_like_the_others_is_asked_about() {
    const LIST: &str =
        "Service;Runs on;Priority\nDNS;pi;High\nDoors;pi;1\nMail;pi;Medium\nWiki;pi;Low\nCams;pi;1\n";
    let doc = empty();
    let order = |preview: &Preview, name: &str| {
        let made = applied(preview, &doc);
        made.services.iter().find(|s| s.name == name).unwrap().start_order.clone().map(|o| o.to_string())
    };
    let mut preview = read(LIST.as_bytes(), Some("services.csv"), &doc).unwrap();
    assert_eq!(open(&preview), ["1"]);
    let asked = preview.questions.iter().find(|q| q.asked == Asked::Step).unwrap();
    assert_eq!((asked.place().as_str(), asked.offers.len()), ("rows 3 and 6", 3));
    assert!(all_said(&preview).contains("\"1\" in Priority (rows 3 and 6)"), "{}", all_said(&preview));
    assert_eq!((order(&preview, "DNS").as_deref(), order(&preview, "Doors")), (Some("first"), None));
    answer(&mut preview, &doc, "1", Meant::First);
    assert_eq!(order(&preview, "Cams").as_deref(), Some("first"));
    assert_eq!(all_said(&preview), "");
}

/// The word and the order to start in go together, also when the table comes a second time.
#[test]
fn a_priority_that_changed_takes_the_order_along() {
    let list = |dns: u8, rest: &str| format!("Service;Runs on;Priority\nDNS;pi;{dns}\n{rest}");
    let rest = "Mail;pi;2\nWiki;pi;3\n";
    for (meant, before, after) in [(Meant::LowFirst, "first", "later"), (Meant::HighFirst, "later", "first")]
    {
        let mut preview = read(list(1, rest).as_bytes(), Some("services.csv"), &empty()).unwrap();
        answer(&mut preview, &empty(), "1, 2, 3", meant);
        let doc = applied(&preview, &empty());
        let dns = |d: &Document| {
            let own = d.services.iter().find(|s| s.name == "DNS").unwrap();
            (own.priority.clone().unwrap(), own.start_order.clone().unwrap().to_string())
        };
        assert_eq!(dns(&doc), ("1".into(), before.into()));
        let all_on = |text: String| {
            let mut preview = read(text.as_bytes(), Some("services.csv"), &doc).unwrap();
            preview.changes.iter_mut().for_each(|c| c.on = true);
            (dns(&applied(&preview, &doc)), all_said(&preview))
        };
        // It is known from the first time which end comes first.
        assert_eq!(all_on(list(3, rest)).0, ("3".into(), after.into()));
        // Nothing in the table tells, so the two stay as they are together, and it is said.
        let (now, said) = all_on(list(7, "Mail;pi;8\n"));
        assert_eq!(now, ("1".into(), before.into()));
        assert!(said.contains("The priority of DNS in row 2 is \"7\" now."), "{said}");
    }
}

/// A cell is in the design, asked about, or named as left out, whichever column it is in.
#[test]
fn no_cell_is_lost_without_a_word() {
    let doc = empty();
    let head = "Service;Runs on;Needs;Owner;Address;Ports;Status;Priority;Start again;Notes\n";
    let first = "DNS;pi;;Mia Holm;192.0.2.3;53/udp;active;High;1;On the wall\n";
    let more = "Wiki;pi;;Mia Holm;;;;Low;2;\n";
    let words = |text: &str| {
        let preview = read(text.as_bytes(), Some("services.csv"), &doc).unwrap();
        let made = applied(&preview, &doc);
        let asked = preview.questions.iter().filter(|q| q.answer.is_none()).map(|q| q.name.clone());
        let asked = asked.collect::<Vec<_>>().join("\n");
        format!("{}\n{asked}\n{}", all_said(&preview), nexmap_model::to_json(&made).unwrap())
    };
    for (row, all) in [
        // An odd word in each column.
        ("Odd;pi;;;;http, 90-80;;;;", vec!["http", "90-80"]),
        ("Odd;pi;;;;;sideways;;;", vec!["sideways"]),
        ("Odd;pi;;;;;;asap;;", vec!["asap"]),
        ("Odd;pi;;;;;;;whenever;", vec!["whenever"]),
        ("Odd;pi;Zebra;;;;;;;", vec!["Zebra"]),
        // A second line about the same one, and one without a name.
        (
            "DNS;pi;;Jo Beck;192.0.2.9;5353/udp;planned;Low;2;Second note",
            vec!["Jo Beck", "192.0.2.9", "5353", "planned", "Low", "\"2\"", "On the wall", "Second note"],
        ),
        (";attic;;Jo Beck;;;;;;a longer story", vec!["attic", "Jo Beck", "a longer story"]),
    ] {
        let text = words(&format!("{head}{first}{more}{row}\n{first}"));
        for word in all {
            assert!(text.contains(word), "{word} of {row}: {text}");
        }
    }
    let long = "n".repeat(300);
    assert!(words(&format!("{head}{first}{more}{long};pi;;;;;;;;")).contains("longer than there is room"));
}
