//! A picture whose process ended in the middle is read again. Alone in its file, as the program
//! that reads can be named only once.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used)]

use std::{fs, os::unix::fs::PermissionsExt as _};

use nexmap_picture::{look, process};

#[test]
fn a_picture_whose_process_ended_is_read_once_more() {
    let folder = std::env::temp_dir().join(format!("nexmap-picture-again-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let program = folder.join("ends-once");
    // The first time it says that it has begun, and ends.
    let text = format!(
        "#!/bin/sh\n[ -e '{once}' ] && exec '{real}' \"$@\"\ntouch '{once}'\nprintf 'nxpics\\001\\n\\265'\nsleep 0.5\n",
        once = folder.join("once").display(),
        real = env!("CARGO_BIN_EXE_read-pictures"),
    );
    fs::write(&program, text).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
    process::use_program(program);
    let drawing =
        br#"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><path d="M0 0h9v9z"/></svg>"#;
    assert_eq!(look(drawing), Ok(false));
    assert!(folder.join("once").exists());
    let _ = fs::remove_dir_all(&folder);
}
