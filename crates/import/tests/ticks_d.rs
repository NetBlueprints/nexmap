//! Exhaustive tick combinations on a returning 3-service table with 2 machines each,
//! needs and owners, some of them new.
#![allow(clippy::unwrap_used)]

use std::collections::{HashMap, HashSet};

use nexmap_import::{Meant, Source, read_text};
use nexmap_model::{Document, Id, Service};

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

fn device_names(doc: &Document, s: &Service) -> Vec<String> {
    s.runs_on
        .iter()
        .map(|t| {
            t.id.as_ref()
                .and_then(|id| {
                    doc.devices
                        .get(id.as_str())
                        .map(|d| d.name.clone())
                        .or_else(|| doc.services.get(id.as_str()).map(|sv| sv.name.clone()))
                })
                .unwrap_or_else(|| "?".into())
        })
        .collect()
}

fn keeper_names(doc: &Document, s: &Service) -> Vec<String> {
    s.keepers
        .iter()
        .map(|id| doc.people.get(id.as_str()).map(|p| p.name.clone()).unwrap_or_else(|| id.to_string()))
        .collect()
}

fn need_names(doc: &Document, s: &Service) -> Vec<Vec<String>> {
    s.needs
        .iter()
        .map(|n| {
            if let Some(open) = n.open_name() {
                vec![format!("open:{open}")]
            } else {
                n.any_of
                    .iter()
                    .map(|t| {
                        t.id.as_ref()
                            .and_then(|id| {
                                doc.services
                                    .get(id.as_str())
                                    .map(|sv| sv.name.clone())
                                    .or_else(|| doc.devices.get(id.as_str()).map(|d| d.name.clone()))
                            })
                            .unwrap_or_else(|| "?".into())
                    })
                    .collect()
            }
        })
        .collect()
}

fn has_dups<T: Eq + std::hash::Hash>(items: &[T]) -> bool {
    let mut seen = HashSet::new();
    items.iter().any(|item| !seen.insert(item))
}

fn check_combinations(initial: &Document, returning_tsv: &str, case_name: &str) -> Vec<String> {
    let base_preview = read_text(returning_tsv, initial).unwrap();
    let n = base_preview.changes.len();
    assert!(n <= 18, "{case_name}: too many changes ({n}) for 2^N check");

    let mut failures = Vec::new();
    let old_services: HashMap<Id, &Service> = initial.services.iter().map(|s| (s.id.clone(), s)).collect();

    for mask in 0..(1usize << n) {
        let mut p = base_preview.clone();
        for (i, c) in p.changes.iter_mut().enumerate() {
            c.on = (mask >> i) & 1 == 1;
        }
        let chosen_labels: Vec<(String, Option<String>, String)> =
            p.chosen().map(|c| (c.label.clone(), c.from.clone(), c.to.clone())).collect();

        let mut doc = initial.clone();
        p.apply(&mut doc);
        doc.settle_names();

        // Check every service (existing and newly added).
        for new_s in doc.services.iter() {
            let sname = &new_s.name;

            // 1. Nothing stands twice.
            let run_ids: Vec<_> = new_s.runs_on.iter().filter_map(|t| t.id.as_ref()).collect();
            if has_dups(&run_ids) {
                failures.push(format!(
                    "{case_name} mask={mask:#x}: {sname} has duplicate runs_on {:?} (chosen={chosen_labels:?})",
                    device_names(&doc, new_s)
                ));
                break;
            }
            if has_dups(&new_s.keepers) {
                failures.push(format!(
                    "{case_name} mask={mask:#x}: {sname} has duplicate keepers {:?} (chosen={chosen_labels:?})",
                    keeper_names(&doc, new_s)
                ));
                break;
            }
            let need_sigs: Vec<Vec<Id>> = new_s
                .needs
                .iter()
                .filter(|n| !n.any_of.is_empty())
                .map(|n| {
                    let mut ids: Vec<Id> = n.any_of.iter().filter_map(|t| t.id.clone()).collect();
                    ids.sort();
                    ids
                })
                .collect();
            if has_dups(&need_sigs) {
                failures.push(format!(
                    "{case_name} mask={mask:#x}: {sname} has duplicate needs {:?} (chosen={chosen_labels:?})",
                    need_names(&doc, new_s)
                ));
                break;
            }
        }

        // Check every existing service.
        for (id, old_s) in &old_services {
            let new_s = doc.services.get(id.as_str()).unwrap();
            let sname = &old_s.name;

            // 2. Nothing the design knew is gone without a ticked line that says so.
            let runs_on_ticked = chosen_labels.iter().any(|(l, _, _)| l == &format!("{sname} runs on"));
            let keepers_ticked =
                chosen_labels.iter().any(|(l, _, _)| l == &format!("{sname} looked after by"));
            let needs_only_ticked = chosen_labels.iter().any(|(l, _, _)| l == &format!("{sname} needs only"));

            for old_t in &old_s.runs_on {
                let kept = new_s.runs_on.iter().any(|t| t.id == old_t.id && t.kind == old_t.kind);
                if !kept && !runs_on_ticked {
                    failures.push(format!(
                        "{case_name} mask={mask:#x}: {sname} lost machine {:?} without ticked runs-on line (got {:?}, chosen={chosen_labels:?})",
                        old_t,
                        device_names(&doc, new_s)
                    ));
                }
            }
            for old_k in &old_s.keepers {
                if !new_s.keepers.contains(old_k) && !keepers_ticked {
                    failures.push(format!(
                        "{case_name} mask={mask:#x}: {sname} lost keeper {old_k} without ticked line"
                    ));
                }
            }
            for old_n in &old_s.needs {
                let kept = new_s.needs.iter().any(|n| n.any_of == old_n.any_of);
                if !kept && !needs_only_ticked {
                    failures.push(format!(
                        "{case_name} mask={mask:#x}: {sname} lost need {:?} without ticked needs-only line",
                        old_n.any_of
                    ));
                }
            }

            // 3. Order of machines matches preview's `to` (including surviving machines when a new one is left out).
            if let Some((_, _, to)) = chosen_labels.iter().find(|(l, _, _)| l == &format!("{sname} runs on"))
            {
                let expected_order: Vec<&str> = to.split(", then ").collect();
                let actual_names = device_names(&doc, new_s);
                let all_present = expected_order.iter().all(|name| actual_names.iter().any(|a| a == name));
                if all_present
                    && actual_names.iter().map(String::as_str).collect::<Vec<_>>() != expected_order
                {
                    failures.push(format!(
                        "{case_name} mask={mask:#x}: {sname} machine order {:?} != preview {expected_order:?}",
                        actual_names
                    ));
                }
                let common_preview: Vec<&str> = expected_order
                    .iter()
                    .copied()
                    .filter(|name| actual_names.iter().any(|a| a == name))
                    .collect();
                let common_actual: Vec<&str> = actual_names
                    .iter()
                    .map(String::as_str)
                    .filter(|name| expected_order.contains(name))
                    .collect();
                if common_actual != common_preview {
                    failures.push(format!(
                        "{case_name} mask={mask:#x}: {sname} surviving preview machine order {common_actual:?} != {common_preview:?} (actual={actual_names:?}, chosen={chosen_labels:?})",
                    ));
                }
            }
        }
    }
    failures
}

#[test]
fn all_tick_combinations_keep_machines_and_owners_without_duplicates() {
    let pass1 = "Service\tRuns on\tCan move to\tNeeds\tOwner\n\
                 Files\tBox\tNAS\tAuth\tAnna\n\
                 Auth\tNAS\tRack\tCache\tBea\n\
                 Cache\tBox\tRack\t\tAnna\n";
    let doc1 = paste(pass1);

    let pass2_three = "Service\tRuns on\tCan move to\tNeeds\tOwner\n\
                       Files\tNAS\tUnit\tAuth\tCarl\n\
                       Auth\tUnit\tBox\tCache\tBea\n\
                       Cache\tBox\tUnit\tFiles\tCarl\n";
    let mut all_failures = Vec::new();
    all_failures.extend(check_combinations(&doc1, pass2_three, "3-existing-new-machine-owner"));

    let pass1_two = "Service\tRuns on\tCan move to\tNeeds\tOwner\n\
                     Files\tBox\tNAS\tAuth\tAnna\n\
                     Auth\tNAS\tRack\t\tBea\n";
    let doc2 = paste(pass1_two);
    let pass2_with_new_svc = "Service\tRuns on\tCan move to\tNeeds\tOwner\n\
                              Files\tUnit\tBox\tAuth, DB\tCarl\n\
                              Auth\tNAS\tUnit\tDB\tAnna\n\
                              DB\tRack\tUnit\t\tCarl\n";
    all_failures.extend(check_combinations(&doc2, pass2_with_new_svc, "2-existing-1-new-svc"));

    let pass2_swap = "Service\tRuns on\tCan move to\tNeeds\tOwner\n\
                      Files\tNAS\tUnit\tCache\tCarl\n\
                      Auth\tRack\tUnit\tFiles\tCarl\n\
                      Cache\tUnit\tBox\tAuth\tBea\n";
    all_failures.extend(check_combinations(&doc1, pass2_swap, "swap-and-replace"));

    assert!(all_failures.is_empty(), "Unexpected failures: {all_failures:?}");
}

#[test]
fn declining_new_service_in_alternative_need_duplicates_existing_need() {
    let pass1_alt = "Service\tRuns on\tCan move to\tNeeds\tBetter with\tOwner\n\
                     Files\tBox\tNAS\tAuth\t\tAnna, Bea\n\
                     Auth\tNAS\tRack\tCache\t\tBea\n\
                     Cache\tBox\tRack\t\t\tAnna\n";
    let doc3 = paste(pass1_alt);
    let pass2_alt = "Service\tRuns on\tCan move to\tNeeds\tBetter with\tOwner\n\
                     Files\tUnit\tNAS\tAuth or DB\tCache\tBea, Carl\n\
                     Auth\tBox\tUnit\tCache\t\tCarl\n\
                     DB\tRack\tUnit\t\tCache\tAnna\n";
    let failures = check_combinations(&doc3, pass2_alt, "alt-need-two-owners");
    assert!(
        failures.is_empty(),
        "Found {} failures: {:?}",
        failures.len(),
        &failures[..failures.len().min(5)]
    );
}
