//! A small note of what went wrong, written as it goes wrong and offered the next time.
//!
//! It holds where in our own code it happened. What a panic says can quote anything,
//! such as the name of a device, so only sentences known to be harmless are kept.

use std::{
    any::Any,
    backtrace::Backtrace,
    fs, io,
    io::Read as _,
    panic,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use super::Private;

const NAME: &str = "crash-note.txt";
const LONGEST: usize = 4_000;
const MOST_STEPS: usize = 24;

/// What the language itself says, with `#` for any number.
const HARMLESS: [&str; 9] = [
    "index out of bounds: the len is # but the index is #",
    "range start index # out of range for slice of length #",
    "range end index # out of range for slice of length #",
    "slice index starts at # but ends at #",
    "called `Option::unwrap()` on a `None` value",
    "RefCell already borrowed",
    "RefCell already mutably borrowed",
    "already borrowed: BorrowMutError",
    "already mutably borrowed: BorrowError",
];

/// From now on, a panic leaves a note in the app's own folder.
pub fn watch(data: PathBuf) {
    static WRITTEN: AtomicBool = AtomicBool::new(false);
    let private = Private::here();
    let usual = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        usual(info);
        // The first is the cause. Others follow from it.
        if !WRITTEN.swap(true, Ordering::Relaxed) {
            let place = info.location().map(|l| (l.file(), l.line()));
            let steps = Backtrace::force_capture().to_string();
            // There is nobody to tell if this fails too.
            let _ = write(&data, &describe(info.payload(), place, &steps, &private));
        }
    }));
}

/// What the note says.
pub fn describe(
    payload: &(dyn Any + Send),
    place: Option<(&str, u32)>,
    steps: &str,
    private: &Private,
) -> String {
    let said = match (payload.downcast_ref::<&'static str>(), payload.downcast_ref::<String>()) {
        // Written in the code, so it cannot hold anything of the person's.
        (Some(said), _) => (*said).to_owned(),
        (None, Some(said)) => {
            harmless(said).unwrap_or_else(|| "(not kept, as it could quote a design)".into())
        }
        _ => "(nothing)".into(),
    };
    let mut note = format!("Version: {}\nIt said: {said}\n", env!("CARGO_PKG_VERSION"));
    if let Some((file, line)) = place {
        note.push_str(&format!("In: {}, line {line}\n", file.replace('\\', "/")));
    }
    let ours: Vec<&str> = steps
        .lines()
        .filter_map(|line| line.trim().split_once(": ").map(|(_, name)| name.trim()))
        .filter(|name| name.contains("nexmap") && !name.contains("report::crash"))
        .take(MOST_STEPS)
        .collect();
    if !ours.is_empty() {
        note.push_str(&format!("By way of:\n  {}\n", ours.join("\n  ")));
    }
    private.out_of(&note).chars().take(LONGEST).collect()
}

/// The sentence, if it is one of the language's own.
fn harmless(said: &str) -> Option<String> {
    let mut shape = String::new();
    for c in said.chars().take(200) {
        match c {
            '0'..='9' if shape.ends_with('#') => {}
            '0'..='9' => shape.push('#'),
            c => shape.push(c),
        }
    }
    HARMLESS.contains(&shape.as_str()).then(|| said.to_owned())
}

fn write(data: &Path, note: &str) -> io::Result<()> {
    fs::create_dir_all(data)?;
    fs::write(data.join(NAME), note)
}

/// The note from last time, if there is one. It is only ever offered once.
pub fn take(data: &Path) -> Option<String> {
    let path = data.join(NAME);
    let mut note = String::new();
    let read = fs::File::open(&path).and_then(|file| file.take(LONGEST as u64 * 4).read_to_string(&mut note));
    if read.is_err() && !path.exists() {
        return None;
    }
    let _ = fs::remove_file(path);
    let note = note.trim();
    (read.is_ok() && !note.is_empty()).then(|| note.chars().take(LONGEST).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn private() -> Private {
        Private::new(["/home/robin".to_owned()], ["robin".to_owned()])
    }

    #[test]
    fn a_note_never_quotes_a_design() {
        let quoting: [Box<dyn Any + Send>; 4] = [
            Box::new(
                "byte index 3 is not a char boundary; it is inside 'é' of `Vault router 192.0.2.1`"
                    .to_owned(),
            ),
            Box::new("called `Result::unwrap()` on an `Err` value: \"Vault router\"".to_owned()),
            Box::new("no entry found for Vault router".to_owned()),
            Box::new("index out of bounds: the len is 3 but the index is Vault router".to_owned()),
        ];
        for payload in quoting {
            let note = describe(&*payload, Some(("crates/app/src/x.rs", 7)), "", &private());
            assert!(!note.contains("Vault"), "{note}");
            assert!(note.contains("In: crates/app/src/x.rs, line 7"));
        }
    }

    #[test]
    fn what_helps_is_kept() {
        // Put together here, because our own checks refuse a home folder in the source.
        let home = ["", "home", "robin"].join("/");
        let steps = &"   0: std::panicking::begin\n             at HOME/.rustup/x.rs:1\n   1: nexmap_app::report::crash::watch\n   2: nexmap_engine::rules::check\n             at HOME/work/rules.rs:12:3\n  13: core::ops::call".replace("HOME", &home);
        let note = describe(
            &"index out of bounds: the len is 3 but the index is 3".to_owned(),
            Some((&format!("{home}/work/crates\\engine/src/rules.rs"), 12)),
            steps,
            &private(),
        );
        assert_eq!(
            note,
            format!(
                "Version: {}\nIt said: index out of bounds: the len is 3 but the index is 3\nIn: ~/work/crates/engine/src/rules.rs, line 12\nBy way of:\n  nexmap_engine::rules::check\n",
                env!("CARGO_PKG_VERSION")
            )
        );
        let fixed = describe(&"a rack has no top", None, "", &private());
        assert!(fixed.contains("It said: a rack has no top"));
    }

    #[test]
    fn a_note_is_offered_once() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(take(folder.path()), None);
        write(folder.path(), "In: here\n").unwrap();
        assert_eq!(take(folder.path()).as_deref(), Some("In: here"));
        assert_eq!(take(folder.path()), None);
        // Damaged: nothing to offer, and it does not come back.
        fs::write(folder.path().join(NAME), [0xff, 0xfe]).unwrap();
        assert_eq!(take(folder.path()), None);
        assert!(!folder.path().join(NAME).exists());
    }
}
