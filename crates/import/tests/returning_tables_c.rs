//! Probes returning service tables across multiple passes with missing, changed,
//! and unreadable columns, and partial ticks.
#![allow(clippy::unwrap_used)]

use nexmap_import::{Meant, Preview, Source, read_text};
use nexmap_model::{Document, Lifecycle, Protocol, Service, StartOrder};

fn paste(text: &str) -> Document {
    let mut doc = Document::new("Site");
    let mut p = read_text(text, &doc).unwrap();
    if let Source::Table(t) = &mut p.source
        && p.questions.iter().any(|q| q.key == "scale")
    {
        t.services.answer("scale", Some(Meant::LowFirst));
        p.refresh(&doc);
    }
    p.apply(&mut doc);
    doc.settle_names();
    doc
}

fn srv<'a>(doc: &'a Document, name: &str) -> &'a Service {
    doc.services.iter().find(|s| s.name == name).unwrap()
}

fn notes(p: &Preview) -> String {
    p.notes.iter().chain(&p.left_out).cloned().collect::<Vec<_>>().join("\n")
}

#[test]
fn three_passes_with_missing_columns_keep_existing_fields() {
    let pass1 = "Service\tType\tRuns on\tCan move to\tNeeds\tBetter with\tOwner\tPriority\tStart again\tAddress\tPorts\tStatus\tNotes\n\
                 Files\tFile server\tSrv1\tSrv2\tAuth\tCache\tAnna\tHigh\tFirst\t192.0.2.10\t443 Archive, 8080/tcp Web\tActive\tMain share\n\
                 Auth\tDirectory\tSrv1\t\t\t\tBea\tHigh\tFirst\t192.0.2.11\t636/tcp\tActive\tLDAP\n\
                 Cache\tCache\tSrv2\t\t\t\tAnna\tLow\tLater\t192.0.2.12\t6379/tcp\tPlanned\tRedis\n";
    let mut doc = paste(pass1);

    // Pass 2: only Service, Runs on, Ports (with new port), Notes (changed).
    let pass2 = "Service\tRuns on\tPorts\tNotes\n\
                 Files\tSrv1\t443, 8443\tUpdated share\n\
                 Auth\tSrv1\t636\tLDAP\n";
    let mut p2 = read_text(pass2, &doc).unwrap();
    // Tick only Ports on Files, leave Notes unticked.
    for c in &mut p2.changes {
        c.on = c.label == "Files ports";
    }
    p2.apply(&mut doc);
    doc.settle_names();

    let f = srv(&doc, "Files");
    assert_eq!(f.kind.as_deref(), Some("file-server"));
    assert_eq!(f.runs_on.len(), 2, "Can move to Srv2 must stay");
    assert_eq!(f.needs.len(), 2, "Needs and Better with must stay");
    assert_eq!(f.keepers.len(), 1, "Keeper must stay");
    assert_eq!(f.priority.as_deref(), Some("High"));
    assert_eq!(f.start_order, Some(StartOrder::First));
    assert_eq!(f.address.as_deref(), Some("192.0.2.10"));
    assert_eq!(f.status, Some(Lifecycle::Active));
    assert_eq!(f.notes.as_deref(), Some("Main share"));
    // Port 443 keeps its name Archive, 8443 added, 8080 was shown in preview from->to.
    assert_eq!(f.ports.len(), 2);
    assert_eq!(f.ports[0].name.as_deref(), Some("Archive"));
    assert_eq!(f.ports[1].port, Some(8443));

    // Pass 3: only Service, Priority, Status (missing everything else).
    let pass3 = "Service\tPriority\tStatus\nFiles\tLow\tPlanned\n";
    let mut p3 = read_text(pass3, &doc).unwrap();
    // Tick only Status.
    for c in &mut p3.changes {
        c.on = c.label == "Files status";
    }
    p3.apply(&mut doc);
    doc.settle_names();
    let f = srv(&doc, "Files");
    assert_eq!(f.status, Some(Lifecycle::Planned));
    assert_eq!(f.priority.as_deref(), Some("High"));
    assert_eq!(f.start_order, Some(StartOrder::First));
    assert_eq!(f.ports.len(), 2);
}

#[test]
fn unreadable_type_in_returning_table_claims_exact_match() {
    let pass1 = "Service\tType\tRuns on\nFiles\tWeb server\tBox\nMail\tMail server\tBox\n";
    let doc = paste(pass1);
    assert_eq!(srv(&doc, "Files").kind.as_deref(), Some("web-server"));

    let pass2 = "Service\tType\tRuns on\nFiles\tbogus-type\tBox\nMail\tMail server\tBox\n";
    let p2 = read_text(pass2, &doc).unwrap();
    let said = notes(&p2);
    // It warns about bogus-type, AND claims 2 services match?
    println!("unreadable_type notes:\n{said}");
    assert!(!said.contains("2 services are in your design already, just as the table says"), "{said}");
}

#[test]
fn partly_unreadable_start_order_with_changed_priority_creates_contradiction() {
    let pass1 = "Service\tRuns on\tPriority\tStart again\n\
                 Files\tBox\tHigh\tFirst\n\
                 Mail\tBox\tLow\tLater\n\
                 Print\tBox\tMedium\tSoon\n";
    let mut doc = paste(pass1);
    // Pass 2: Files priority changes to Low while Start again is bogus, Mail and Print stay valid.
    let pass2 = "Service\tRuns on\tPriority\tStart again\n\
                 Files\tBox\tLow\tbogus\n\
                 Mail\tBox\tLow\tLater\n\
                 Print\tBox\tMedium\tSoon\n";
    let mut p2 = read_text(pass2, &doc).unwrap();
    for c in &mut p2.changes {
        c.on = true;
    }
    p2.apply(&mut doc);
    let f = srv(&doc, "Files");
    println!("after pass2: priority={:?} start_order={:?} notes={}", f.priority, f.start_order, notes(&p2));
}

#[test]
fn unreadable_owner_or_moves_to_is_noted() {
    let pass1 = "Service\tRuns on\tCan move to\tOwner\nFiles\tBox\tNAS\tAnna\n";
    let doc = paste(pass1);
    let pass2 = "Service\tRuns on\tCan move to\tOwner\nFiles\tBox\tunknown\tunknown\n";
    let p2 = read_text(pass2, &doc).unwrap();
    let said = notes(&p2);
    println!("unreadable_owner_or_moves_to: changes={:?}\nnotes={said}", p2.changes);
}

#[test]
fn partial_tick_with_open_need_and_unticked_new_service() {
    let pass1 = "Service\tRuns on\tNeeds\nFiles\tBox\tAuth\nAuth\tBox\t\n";
    let mut doc = paste(pass1);
    // Pass 2 adds Cache (new) and DB (new), changes Files needs.
    let pass2 = "Service\tRuns on\tNeeds\nFiles\tBox\tAuth, Cache\nAuth\tBox\t\nCache\tBox\t\n";
    let mut p2 = read_text(pass2, &doc).unwrap();
    // Tick Files needs as well, untick Cache.
    for c in &mut p2.changes {
        c.on = c.label != "Cache";
    }
    p2.apply(&mut doc);
    doc.settle_names();
    let f = srv(&doc, "Files");
    assert_eq!(f.needs.len(), 1);
    assert!(doc.services.iter().any(|s| s.name == "Auth"));
}

#[test]
fn duplicate_port_number_with_different_protocol_or_range() {
    let pass1 = "Service\tRuns on\tPorts\nDNS\tBox\t53/tcp Primary, 53/udp Query\n";
    let mut doc = paste(pass1);
    let pass2 = "Service\tRuns on\tPorts\nDNS\tBox\t53/tcp, 53/udp, 853/tcp\n";
    let mut p2 = read_text(pass2, &doc).unwrap();
    for c in &mut p2.changes {
        c.on = true;
    }
    p2.apply(&mut doc);
    let d = srv(&doc, "DNS");
    assert_eq!(d.ports.len(), 3);
    assert_eq!(d.ports[0].name.as_deref(), Some("Primary"));
    assert_eq!(d.ports[1].name.as_deref(), Some("Query"));
    assert_eq!(d.ports[2].port, Some(853));
    assert_eq!(d.ports[2].protocol, Some(Protocol::Tcp));
}

#[test]
fn unticking_new_primary_machine_does_not_drop_existing_primary_and_promote_failover() {
    let pass1 = "Service\tRuns on\tCan move to\nFiles\tBox\tNAS\n";
    let mut doc = paste(pass1);
    let box_id = doc.devices.iter().find(|d| d.name == "Box").unwrap().id.clone();
    let nas_id = doc.devices.iter().find(|d| d.name == "NAS").unwrap().id.clone();
    assert_eq!(srv(&doc, "Files").runs_on.len(), 2);

    let pass2 = "Service\tRuns on\tCan move to\nFiles\tUnit\tNAS\n";
    let mut p2 = read_text(pass2, &doc).unwrap();
    // User unticks the new machine "Unit" while keeping "Files runs on" ticked.
    for c in &mut p2.changes {
        c.on = c.label != "Unit";
    }
    p2.apply(&mut doc);
    doc.settle_names();
    let f = srv(&doc, "Files");
    let ids: Vec<_> = f.runs_on.iter().filter_map(|t| t.device_id().cloned()).collect();
    println!("runs_on after unticking Unit: {ids:?} (box={box_id}, nas={nas_id})");
    assert!(
        ids.contains(&box_id),
        "Box was lost and NAS promoted to primary when Unit was unticked: {ids:?}"
    );
}

#[test]
fn a_declined_second_machine_leaves_the_one_that_was_there() {
    let mut doc = paste("Service\tRuns on\tCan move to\nFiles\tBox\tNAS\n");
    let mut p = read_text("Service\tRuns on\tCan move to\nFiles\tBox\tUnit\n", &doc).unwrap();
    for c in &mut p.changes {
        c.on = c.label != "Unit";
    }
    p.apply(&mut doc);
    doc.settle_names();
    let on: Vec<_> = srv(&doc, "Files")
        .runs_on
        .iter()
        .map(|t| doc.devices.get(t.id.as_ref().unwrap().as_str()).unwrap().name.as_str())
        .collect();
    assert_eq!(on, ["Box", "NAS"]);
}
