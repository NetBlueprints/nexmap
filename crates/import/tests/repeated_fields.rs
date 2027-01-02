//! A returning service table can say less than the design already knows.
#![allow(clippy::unwrap_used)]
use nexmap_import::{Preview, read_text};
use nexmap_model::{Document, Lifecycle, Service, StartOrder};

fn paste(text: &str) -> Document {
    let mut doc = Document::new("Site");
    read_text(text, &doc).unwrap().apply(&mut doc);
    doc.settle_names();
    doc
}

fn files(doc: &Document) -> &Service {
    doc.services.iter().find(|s| s.name == "Files").unwrap()
}

fn notes(p: &Preview) -> String {
    p.notes.iter().chain(&p.left_out).cloned().collect::<Vec<_>>().join(" ")
}

#[test]
fn adding_a_port_does_not_erase_what_another_one_is_for() {
    let text = "Service\tRuns on\tPorts\tNotes\nFiles\tBox\t443 Archive\tRed\nMail\tBox\t25\tBlue\n";
    let mut d = paste(text);
    assert_eq!(files(&d).ports[0].name.as_deref(), Some("Archive"));
    let next = text.replace("443 Archive", "443, 8443").replace("Red", "Green");
    let mut p = read_text(&next, &d).unwrap();
    for c in &mut p.changes {
        c.on = c.label == "Files ports";
    }
    let c = p.chosen().next().unwrap();
    let before = c.from.as_deref().unwrap();
    p.apply(&mut d);
    assert_eq!(files(&d).notes.as_deref(), Some("Red"));
    assert_eq!(files(&d).ports.len(), 2);
    let https = files(&d).ports.iter().find(|p| p.port == Some(443)).unwrap();
    assert!(
        https.name.as_deref() == Some("Archive") || before.contains("Archive"),
        "{before} -> {}: {:?}",
        c.to,
        https.name
    );
}

#[test]
fn an_unknown_status_in_a_returning_table_does_not_put_a_planned_service_in_use() {
    let text = "Service\tRuns on\tStatus\nFiles\tBox\tPlanned\nMail\tBox\tActive\n";
    let mut d = paste(text);
    let p = read_text(&text.replace("Planned", "unknown"), &d).unwrap();
    p.apply(&mut d);
    assert_eq!(files(&d).status, Some(Lifecycle::Planned));
    assert!(!notes(&p).contains("counts as in use"), "{}", notes(&p));
}

#[test]
fn a_change_to_a_port_name_is_a_change() {
    let text = "Service\tRuns on\tPorts\nFiles\tBox\t443 Archive\nMail\tBox\t25\n";
    let d = paste(text);
    assert_eq!(files(&d).ports[0].name.as_deref(), Some("Archive"));
    let p = read_text(&text.replace("Archive", "Records"), &d).unwrap();
    assert!(
        !notes(&p).contains("2 services are in your design already, just as the table says"),
        "{}",
        notes(&p)
    );
}

#[test]
fn an_open_machine_name_is_not_replaced_without_a_conflict() {
    let text = "Service\tRuns on\nFiles\tDocker\nMail\tBox\n";
    let mut d = paste(text);
    assert_eq!(files(&d).open_place(), Some("Docker"));
    let p = read_text(&text.replace("Docker", "Unit"), &d).unwrap();
    let place = p.changes.iter().find(|c| c.label == "Files runs on").unwrap();
    p.apply(&mut d);
    d.settle_names();
    assert_eq!(
        files(&d).open_place(),
        Some("Docker"),
        "Was {:?}, now {}, ticked {}",
        place.from,
        place.to,
        place.on
    );
}

#[test]
fn an_unreadable_step_does_not_claim_to_clear_an_existing_step() {
    let text = "Service\tRuns on\tPriority\tStart again\n\
                Files\tBox\tHigh\tFirst\n\
                Mail\tBox\tLow\tLater\n\
                Print\tBox\tMedium\tSoon\n";
    let mut d = paste(text);
    let next = text.replace("High\tFirst", "Low\tbogus");
    let mut p = read_text(&next, &d).unwrap();
    for c in &mut p.changes {
        c.on = c.label == "Files priority";
    }
    p.apply(&mut d);
    assert_eq!(files(&d).priority.as_deref(), Some("Low"));
    let p = read_text(&next, &d).unwrap();
    assert_eq!(files(&d).start_order, Some(StartOrder::First));
    assert!(!notes(&p).contains("no order is set"), "{}", notes(&p));
}

#[test]
fn declining_the_new_machine_does_not_erase_an_open_name() {
    let text = "Service\tRuns on\nFiles\tDocker\nMail\tBox\n";
    let mut d = paste(text);
    assert_eq!(files(&d).open_place(), Some("Docker"));
    let next = text.replace("Docker", "Unit");
    let mut p = read_text(&next, &d).unwrap();
    for c in &mut p.changes {
        if c.label == "Unit" {
            c.on = false;
        }
    }
    p.apply(&mut d);
    d.settle_names();
    assert!(files(&d).runs_on.is_empty());
    assert_eq!(files(&d).open_place(), Some("Docker"));
}

#[test]
fn an_unreadable_protocol_is_not_silently_taken_for_tcp() {
    let text = "Service\tRuns on\tPorts\nFiles\tBox\t53/udp\nMail\tBox\t25\n";
    let d = paste(text);
    let p = read_text(&text.replace("53/udp", "53/udpp"), &d).unwrap();
    let tcp = p.changes.iter().any(|c| c.label == "Files ports" && c.to == "53/tcp");
    assert!(!tcp || notes(&p).contains("udpp"), "53/udpp offered as 53/tcp. {}", notes(&p));
}

#[test]
fn repeating_a_shorter_port_list_does_not_claim_a_match() {
    let text = "Service\tRuns on\tPorts\nFiles\tBox\t80, 443\nMail\tBox\t25\n";
    let d = paste(text);
    assert_eq!(files(&d).ports.len(), 2);
    let p = read_text(&text.replace("80, 443", "443"), &d).unwrap();
    assert!(
        !notes(&p).contains("2 services are in your design already, just as the table says"),
        "{}",
        notes(&p)
    );
}

/// The change is ticked, and the machine or the person it is about is not.
#[test]
fn what_was_there_stays_where_nothing_takes_its_place() {
    let text = "Service\tRuns on\tOwner\nFiles\tDocker\tAnna\nMail\tBox\tAnna\n";
    let mut d = paste(text);
    let keepers = files(&d).keepers.clone();
    assert_eq!(keepers.len(), 1);
    let next = text.replace("Docker\tAnna", "Unit\tBea");
    let mut p = read_text(&next, &d).unwrap();
    for c in &mut p.changes {
        c.on = !["Unit", "Bea"].contains(&c.label.as_str());
    }
    assert!(p.chosen().count() >= 2, "{:?}", p.changes);
    p.apply(&mut d);
    d.settle_names();
    assert_eq!(files(&d).open_place(), Some("Docker"));
    assert_eq!(files(&d).keepers, keepers);
}
