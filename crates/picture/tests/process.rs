//! Pictures read by a process of their own, as in the app.
#![allow(clippy::unwrap_used)]

use std::{process::Command, sync::Once};

use nexmap_picture::{limit, process};

mod strangers;

fn begin() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| process::use_program(env!("CARGO_BIN_EXE_read-pictures").into()));
}

/// How it ended, and the megabytes it held if it could say.
fn hold(how: &str, limit: u64, wanted: u64) -> (Option<i32>, String) {
    let made = Command::new(env!("CARGO_BIN_EXE_read-pictures"))
        .args([how, &limit.to_string(), &wanted.to_string()])
        .output()
        .unwrap();
    (made.status.code(), String::from_utf8(made.stdout).unwrap().trim().to_owned())
}

#[test]
fn a_process_that_wants_too_much_memory_ends_and_says_why() {
    assert_eq!(hold("--hold", 300, 200), (Some(0), "200".into()));
    assert_eq!(hold("--hold", 300, 100_000), (Some(limit::OVER), String::new()));
}

/// What does not count itself is held by the system, where it can.
#[cfg(any(target_os = "linux", windows))]
#[test]
fn the_system_holds_what_is_not_counted() {
    let (how, held) = hold("--hold-uncounted", 100, 2_000);
    let held: u64 = held.parse().unwrap();
    assert!(how == Some(0) && (200..400).contains(&held), "{held}");
}
