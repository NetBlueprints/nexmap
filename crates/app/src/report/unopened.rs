//! What someone is told when NexMap cannot show its own window, which is nearly always for
//! want of a working graphics driver. It takes a window of the system, as there is none of
//! ours, and it never closes without a word.

use std::{
    panic,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
};

const TITLE: &str = "NexMap could not open its window";
const WORDS: &str = "The graphics of this computer could not be started. Most often the driver of the graphics card is missing or out of date. Update it, start the computer again and open NexMap once more.\n\nYour projects are safe.\n\nOpen the page that helps?";
const HELP: &str = "https://nexmap.xyz/docs/desktop/troubleshooting#nexmap-does-not-open";

/// A window has been drawn, so whatever goes wrong from now on is something else.
static DRAWN: AtomicBool = AtomicBool::new(false);
/// It is said once, however many things fail one after another.
static TOLD: AtomicBool = AtomicBool::new(false);

/// From now on, a panic on this thread before there is a window is told to the person.
/// Call before anything of the interface is started.
pub fn watch() {
    let usual = panic::take_hook();
    let main = thread::current().id();
    panic::set_hook(Box::new(move |info| {
        usual(info);
        if thread::current().id() == main {
            tell();
        }
    }));
}

/// Whether there is a screen to open a window on. Linux can be without one, and the app
/// would then run on unseen.
pub fn has_screen() -> bool {
    cfg!(any(windows, target_os = "macos")) || names_screen(|name| std::env::var_os(name))
}

fn names_screen(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> bool {
    ["WAYLAND_DISPLAY", "WAYLAND_SOCKET", "DISPLAY"]
        .iter()
        .any(|name| var(name).is_some_and(|value| !value.is_empty()))
}

/// Call once a window has been drawn.
pub fn drawn() {
    DRAWN.store(true, Ordering::Relaxed);
}

/// Says that there is no window, and waits until the person has read it.
pub fn tell() {
    if !is_due(&DRAWN, &TOLD) {
        return;
    }
    eprintln!("nexmap: {TITLE}. See {HELP}");
    if ask() {
        open(HELP);
    }
}

fn is_due(drawn: &AtomicBool, told: &AtomicBool) -> bool {
    !drawn.load(Ordering::Relaxed) && !told.swap(true, Ordering::Relaxed)
}

/// Shows the words with two buttons. True for the one that opens the page.
#[cfg(windows)]
fn ask() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IDYES, MB_ICONERROR, MB_YESNO};
    show(TITLE, WORDS, MB_YESNO | MB_ICONERROR) == IDYES
}

/// Says that this NexMap has to wait until another one is closed, before there is a window.
/// True to try again. Only Windows can have two that keep lists of their own.
pub fn waits_for_other() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{IDRETRY, MB_ICONINFORMATION, MB_RETRYCANCEL};
        const WORDS: &str = "The NexMap you had before is still open. Close all its windows, then choose Retry.\n\nYour projects, tasks, settings and unsaved work then come along to this one.";
        show("NexMap", WORDS, MB_RETRYCANCEL | MB_ICONINFORMATION) == IDRETRY
    }
    #[cfg(not(windows))]
    false
}

/// A window of the system. Gives the button that was chosen.
#[cfg(windows)]
fn show(title: &str, words: &str, style: u32) -> i32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_SETFOREGROUND, MessageBoxW};
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (words, title) = (wide(words), wide(title));
    #[expect(unsafe_code, reason = "Windows has no other way to ask without a window of our own")]
    // SAFETY: both texts end in a zero and outlive the call, and no window owns it.
    unsafe {
        MessageBoxW(std::ptr::null_mut(), words.as_ptr(), title.as_ptr(), style | MB_SETFOREGROUND)
    }
}

#[cfg(target_os = "macos")]
fn ask() -> bool {
    // The words go in as arguments, so nothing in them is read as a script.
    let script = "on run argv\nset said to display alert (item 1 of argv) message (item 2 of argv) as critical buttons {\"No\", \"Yes\"} default button \"Yes\"\nreturn button returned of said\nend run";
    let done =
        Command::new("/usr/bin/osascript").args(["-e", script, TITLE, WORDS]).stdin(Stdio::null()).output();
    done.is_ok_and(|done| String::from_utf8_lossy(&done.stdout).trim() == "Yes")
}

/// What Linux desktops ask with, and how. The first that can is used.
#[cfg(not(any(windows, target_os = "macos")))]
const ASKERS: [(&str, &[&str]); 5] = [
    ("/usr/bin/kdialog", &["--title", TITLE, "--warningyesno", WORDS]),
    ("/usr/bin/zenity", &["--question", "--no-markup", "--width=460", "--title", TITLE, "--text", WORDS]),
    ("/usr/bin/yad", &["--question", "--no-markup", "--width=460", "--title", TITLE, "--text", WORDS]),
    ("/usr/bin/gxmessage", &["-center", "-title", TITLE, "-buttons", "Yes:0,No:1", WORDS]),
    ("/usr/bin/xmessage", &["-center", "-buttons", "Yes:0,No:1", WORDS]),
];

/// What only says it. The page that helps opens then without being asked for.
#[cfg(not(any(windows, target_os = "macos")))]
const TELLER: (&str, &[&str]) = (
    "/usr/bin/notify-send",
    &["--app-name=NexMap", "--urgency=critical", "--icon=dialog-error", TITLE, SHORT],
);

#[cfg(not(any(windows, target_os = "macos")))]
const SHORT: &str = "The graphics of this computer could not be started. Most often the driver of the graphics card is missing or out of date. Your projects are safe. The page that helps opens in your browser: nexmap.xyz/docs/desktop/troubleshooting";

#[cfg(not(any(windows, target_os = "macos")))]
fn ask() -> bool {
    let run = |program: &str, words: &[&str]| {
        let silent = Stdio::null;
        Command::new(program).args(words).stdin(silent()).stdout(silent()).stderr(silent()).status()
    };
    ask_with(&ASKERS, TELLER, &|program, words| run(program, words).ok()?.code())
}

/// Asks with the first that can. One that is not there, or that crashes or ends with 255 as it
/// can show nothing itself, gives the next one its turn. Closing one is an answer.
#[cfg(not(any(windows, target_os = "macos")))]
fn ask_with(
    askers: &[(&str, &[&str])],
    (teller, words): (&str, &[&str]),
    run: &dyn Fn(&str, &[&str]) -> Option<i32>,
) -> bool {
    let mut answers = askers.iter().filter_map(|(program, words)| run(program, words));
    if let Some(answer) = answers.find(|code| *code != 255) {
        return answer == 0;
    }
    let _ = run(teller, words);
    // Every desktop has something that opens a page.
    true
}

/// Opens a page in the person's browser.
fn open(page: &str) {
    let program = if cfg!(windows) {
        "explorer.exe"
    } else if cfg!(target_os = "macos") {
        "/usr/bin/open"
    } else {
        "/usr/bin/xdg-open"
    };
    let silent = Stdio::null;
    let _ = Command::new(program).arg(page).stdin(silent()).stdout(silent()).stderr(silent()).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_said_once_and_only_without_a_window() {
        let (drawn, told) = (AtomicBool::new(false), AtomicBool::new(false));
        assert!(is_due(&drawn, &told));
        assert!(!is_due(&drawn, &told));
        assert!(!is_due(&AtomicBool::new(true), &AtomicBool::new(false)));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn it_asks_with_what_is_there_and_otherwise_says_it() {
        let askers: [(&str, &[&str]); 2] = [("a", &[]), ("b", &[])];
        let ask = |codes: [Option<i32>; 2]| {
            let ran = std::cell::RefCell::new(String::new());
            let yes = ask_with(&askers, ("c", &[]), &|program, _| {
                ran.borrow_mut().push_str(program);
                *codes.get("ab".find(program)?)?
            });
            (yes, ran.into_inner())
        };
        assert_eq!(ask([Some(0), None]), (true, "a".into()));
        assert_eq!(ask([Some(1), None]), (false, "a".into()), "No is an answer");
        assert_eq!(ask([Some(255), Some(1)]), (false, "ab".into()), "the first could not show it");
        assert_eq!(ask([None, None]), (true, "abc".into()));
    }

    #[test]
    fn a_screen_has_a_name() {
        assert!(!names_screen(|_| None) && !names_screen(|_| Some("".into())));
        assert!(names_screen(|name| (name == "DISPLAY").then(|| ":0".into())));
        assert!(names_screen(|name| (name == "WAYLAND_DISPLAY").then(|| "wayland-0".into())));
    }

    #[test]
    fn the_page_it_opens_has_the_part_it_names() {
        let page = include_str!("../../../../docs/guide/troubleshooting.md");
        let part = HELP.split_once('#').unwrap().1;
        let heading = page.lines().filter_map(|line| line.strip_prefix("## "));
        assert!(heading.map(|h| h.to_lowercase().replace(' ', "-")).any(|h| h == part));
        assert!(page.contains(TITLE));
    }
}
