//! What the window says of a table that comes a second time, and what a list says in so many words.

#![allow(clippy::unwrap_used)]

use nexmap_import::{Meant, Preview, Source, read_text};
use nexmap_model::{DeviceType, Document, Lifecycle, StartOrder};

fn table(all: &[&str]) -> String {
    let rows = all.iter().enumerate().map(|(i, p)| format!("Service {i}\tsrv-01\t{p}\n"));
    String::from("Service\tRuns on\tPriority\n") + &rows.collect::<String>()
}

fn answer(preview: &mut Preview, document: &Document, meant: &Meant) {
    let Source::Table(own) = &mut preview.source else { panic!("no table") };
    own.services.answer("scale", Some(meant.clone()));
    preview.refresh(document);
}

fn said(preview: &Preview) -> String {
    preview.left_out.iter().chain(&preview.notes).cloned().collect::<Vec<_>>().join("\n")
}

/// The first answer, which end of 1, 2 and 3 comes first, is in the design. So the table is understood
/// when it comes again with two of them the other way round.
#[test]
fn the_end_that_comes_first_is_known_the_second_time() {
    for meant in [Meant::LowFirst, Meant::HighFirst] {
        let mut document = Document::new("Site");
        let mut preview = read_text(&table(&["1", "2", "3"]), &document).unwrap();
        answer(&mut preview, &document, &meant);
        preview.apply(&mut document);
        assert!(document.services.iter().all(|s| s.start_order.is_some()));
        let mut preview = read_text(&table(&["3", "2", "1"]), &document).unwrap();
        // The priority and its step are one change, as one alone would say something else.
        assert_eq!(preview.changes.len(), 2, "{meant:?}: {:?}", preview.changes);
        preview.changes.iter_mut().for_each(|c| c.on = true);
        preview.apply(&mut document);
        let first = document.services.iter().next().unwrap();
        assert_eq!(first.priority.as_deref(), Some("3"), "{meant:?}: {}", said(&preview));
        let order = if meant == Meant::LowFirst { StartOrder::Later } else { StartOrder::First };
        assert_eq!(first.start_order, Some(order));
    }
}

/// A service whose priority is another one now is not "just as the table says".
#[test]
fn what_differs_is_not_called_the_same() {
    let mut document = Document::new("Site");
    let mut preview = read_text(&table(&["1", "2", "3"]), &document).unwrap();
    answer(&mut preview, &document, &Meant::LowFirst);
    preview.apply(&mut document);
    let preview = read_text(&table(&["3", "2", "1"]), &document).unwrap();
    let said = said(&preview);
    assert!(!said.contains("3 services are in your design already, just as the table says"), "{said}");
}

/// "Not set" and "Active" are two things since a device without a status is called "Not set".
#[test]
fn a_list_that_says_active_is_taken_at_its_word() {
    let mut document = Document::new("Site");
    let text = "Name\tType\tStatus\nsw-01\tswitch\tactive\nsw-02\tswitch\tplanned\nsw-03\tswitch\t\n";
    read_text(text, &document).unwrap().apply(&mut document);
    let all: Vec<_> = document.devices.iter().map(|d| d.status.clone()).collect();
    assert!(document.devices.iter().all(|d| d.device_type == DeviceType::Switch));
    assert_eq!(all, [Some(Lifecycle::Active), Some(Lifecycle::Planned), None]);
}

#[test]
#[ignore = "An unread Start again column splits the two changes derived from Priority"]
fn an_unread_column_cannot_separate_a_priority_from_its_step() {
    let mut doc = Document::new("Site");
    let mut first = read_text(&table(&["1", "2", "3"]), &doc).unwrap();
    answer(&mut first, &doc, &Meant::LowFirst);
    first.apply(&mut doc);
    let text = "Service\tRuns on\tPriority\tStart again\n\
              Service 0\tsrv-01\t3\ttbd\n\
              Service 1\tsrv-01\t2\ttbd\n\
              Service 2\tsrv-01\t1\ttbd\n";
    let mut again = read_text(text, &doc).unwrap();
    assert!(said(&again).contains("left out"));
    // Take just the first change. Whichever it is, both fields must agree.
    for (i, c) in again.changes.iter_mut().enumerate() {
        c.on = i == 0;
    }
    again.apply(&mut doc);
    let first = doc.services.at(0).unwrap();
    assert_eq!(
        (first.priority.as_deref(), first.start_order.as_ref()),
        (Some("3"), Some(&StartOrder::Later))
    );
}

#[test]
#[ignore = "When every priority becomes the same number it can still keep three different steps"]
fn a_repeated_table_with_one_level_does_not_leave_the_old_order_unexplained() {
    let mut doc = Document::new("Site");
    let mut first = read_text(&table(&["1", "2", "3"]), &doc).unwrap();
    answer(&mut first, &doc, &Meant::LowFirst);
    first.apply(&mut doc);
    let mut again = read_text(&table(&["3", "3", "3"]), &doc).unwrap();
    again.changes.iter_mut().for_each(|c| c.on = true);
    again.apply(&mut doc);
    let first = doc.services.at(0).unwrap();
    let conflict =
        doc.services.iter().any(|s| s.priority == first.priority && s.start_order != first.start_order);
    assert!(!conflict || said(&again).contains("stays as it is"), "{}", said(&again));
}

#[test]
#[ignore = "An explicit Active on a second import is called identical to Not set"]
fn not_set_and_active_are_different_in_a_returning_table() {
    let mut doc = Document::new("Site");
    let table = "Service\tRuns on\tStatus\nFiles\tsrv\t\nMail\tsrv\tActive\n";
    read_text(table, &doc).unwrap().apply(&mut doc);
    let again = read_text(&table.replace("srv\t\n", "srv\tActive\n"), &doc).unwrap();
    assert!(
        !said(&again).contains("2 services are in your design already, just as the table says"),
        "{}",
        said(&again)
    );
}
