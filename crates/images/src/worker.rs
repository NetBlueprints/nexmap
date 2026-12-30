//! Decoding in a process of its own.
//!
//! A thread cannot be stopped from outside, and a decoder that runs out of stack or memory
//! takes the whole program with it. So the app starts itself again with [`ASKED`], gives
//! that process the bytes and nothing else, and waits. It is ended when it takes too long and
//! when the person has closed the dialog, and ends by itself when it asks for too much memory.

use std::{
    ffi::OsString,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, OnceLock, mpsc},
    thread,
    time::{Duration, Instant},
};

use nexmap_picture::limit;

use crate::{Cancel, ImageError, MAX_BITMAP, MOST_KEPT, Made, PATIENCE, check::Kind, make as here, pdf};

/// The argument that makes this program read a picture and end. After it may come what is wanted of
/// a PDF.
pub const ASKED: &str = "--read-picture";
const GLANCE: Duration = Duration::from_millis(4);
/// Before a picture is tried once more, so that whatever stopped it can pass.
const PAUSE: Duration = Duration::from_millis(400);
/// The most memory it may take. The largest picture there may be needs about half.
const MEMORY: u64 = 1536 * 1024 * 1024;
/// More than an answer ever has.
const ANSWER: u64 = MOST_KEPT as u64 + 64 * 1024;
/// The same for pages of a PDF, with their small pictures.
const PAGES: u64 = 32 * 1024 * 1024;
/// A PDF may nest deeply, and reading it follows it down.
const STACK: usize = 64 * 1024 * 1024;

static PROGRAM: OnceLock<PathBuf> = OnceLock::new();

/// Names the program that answers to [`ASKED`]. Without one, pictures are read on a thread,
/// which stops being waited for but goes on until it is done. Call it once, at start-up.
pub fn use_program(program: PathBuf) {
    let _ = PROGRAM.set(program);
}

/// The same for this very program, whose `main` calls [`answer`] first. It reads the other
/// pictures of a design too, which `nexmap-picture` has a process for that stays.
pub fn use_this_program() {
    // An update replaces the file, and this still leads to the one that is running.
    let own = PathBuf::from("/proc/self/exe");
    let own =
        if cfg!(target_os = "linux") && own.exists() { Some(own) } else { std::env::current_exe().ok() };
    if let Some(own) = own {
        nexmap_picture::process::use_program(own.clone());
        use_program(own);
    }
}

/// Reads a picture if that is what this process was started for, and says so. Call it before
/// anything else.
pub fn answer(arguments: impl IntoIterator<Item = OsString>) -> bool {
    let mut arguments = arguments.into_iter().skip(1);
    if arguments.next().is_none_or(|asked| asked != ASKED) {
        return false;
    }
    let about: Vec<OsString> = arguments.collect();
    limit::has_started();
    limit::this_process(MEMORY);
    // What goes wrong is told to the one that asked, and nobody else.
    std::panic::set_hook(Box::new(|_| {}));
    let most = if about.is_empty() { MAX_BITMAP } else { pdf::MAX_BYTES };
    let mut bytes = Vec::new();
    if io::stdin().lock().take(most as u64 + 1).read_to_end(&mut bytes).is_err() {
        return true;
    }
    let say = |answer: &[u8]| {
        let _ = io::stdout().lock().write_all(answer);
    };
    if about.is_empty() {
        say(&written(&here(&bytes)));
        return true;
    }
    let read = move || pdf::answer(&about, bytes).iter().for_each(|answer| say(answer));
    let _ = thread::Builder::new().stack_size(STACK).spawn(read).map(thread::JoinHandle::join);
    true
}

/// Asks the process about a PDF. It is not read any other way.
pub(crate) fn ask(
    words: &[&str],
    bytes: Arc<Vec<u8>>,
    cancel: &Cancel,
    patience: Duration,
) -> Result<Vec<u8>, pdf::PdfError> {
    let program = PROGRAM.get().ok_or(pdf::PdfError::NoProcess)?;
    let ask = || in_process(program, words, bytes.clone(), cancel, patience);
    let first = ask().ok_or(pdf::PdfError::NoProcess)?;
    if !first.as_ref().is_ok_and(Vec::is_empty) || cancel.is_stopped() {
        return Ok(first?);
    }
    // As with pictures: it need not be the fault of the file.
    thread::sleep(PAUSE);
    Ok(ask().ok_or(pdf::PdfError::NoProcess)??)
}

pub(crate) fn make(bytes: Vec<u8>, cancel: &Cancel) -> Result<Made, ImageError> {
    let answer = match PROGRAM.get() {
        Some(program) => twice(program, bytes.into(), cancel, PATIENCE)?,
        None => on_thread(bytes, cancel, PATIENCE)?,
    };
    understood(&answer).unwrap_or(Err(ImageError::Damaged))
}

/// Waits for an answer, and looks now and then whether to go on.
fn wait(
    told: &mpsc::Receiver<Vec<u8>>,
    cancel: &Cancel,
    patience: Duration,
    mut fine: impl FnMut() -> Result<(), ImageError>,
) -> Result<Vec<u8>, ImageError> {
    let began = Instant::now();
    loop {
        match told.recv_timeout(GLANCE) {
            Ok(answer) => return Ok(answer),
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err(ImageError::Damaged),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if cancel.is_stopped() {
            return Err(ImageError::Stopped);
        }
        if began.elapsed() > patience {
            return Err(ImageError::TooSlow);
        }
        fine()?;
    }
}

fn on_thread(bytes: Vec<u8>, cancel: &Cancel, patience: Duration) -> Result<Vec<u8>, ImageError> {
    let (tell, told) = mpsc::channel();
    thread::spawn(move || {
        let _ = tell.send(written(&here(&bytes)));
    });
    wait(&told, cancel, patience, || Ok(()))
}

/// Ends the process however this is left.
struct Ended(Child);

impl Drop for Ended {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Tries once more when the process ended with nothing said, which need not be the picture's fault,
/// as when the computer has no memory left. One that took too long is not: a person is waiting, and
/// can choose it again.
fn twice(
    program: &Path,
    bytes: Arc<Vec<u8>>,
    cancel: &Cancel,
    patience: Duration,
) -> Result<Vec<u8>, ImageError> {
    // It is safer in a process, and still safe without: every other check holds.
    let ask = || {
        in_process(program, &[], bytes.clone(), cancel, patience)
            .unwrap_or_else(|| on_thread(bytes.to_vec(), cancel, patience))
    };
    let answer = ask();
    let ended = answer.as_ref().is_ok_and(Vec::is_empty);
    if !ended || cancel.is_stopped() {
        return answer;
    }
    thread::sleep(PAUSE);
    ask()
}

/// `None` when it cannot be started.
fn in_process(
    program: &Path,
    words: &[&str],
    bytes: Arc<Vec<u8>>,
    cancel: &Cancel,
    patience: Duration,
) -> Option<Result<Vec<u8>, ImageError>> {
    let child = Command::new(program)
        .arg(ASKED)
        .args(words)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut child = Ended(child);
    let (mut stdin, stdout) = (child.0.stdin.take()?, child.0.stdout.take()?);
    let most = if words.is_empty() { ANSWER } else { PAGES };
    let (tell, told) = mpsc::channel();
    // Both end by themselves once the process has.
    thread::spawn(move || {
        let _ = stdin.write_all(&bytes);
    });
    thread::spawn(move || {
        let mut answer = Vec::new();
        if stdout.take(most).read_to_end(&mut answer).is_ok() {
            let _ = tell.send(answer);
        }
    });
    let answer = match wait(&told, cancel, patience, || Ok(())) {
        Ok(answer) => answer,
        Err(why) => return Some(Err(why)),
    };
    // It ends by itself when it has asked for too much memory, with nothing said.
    let mut over = || child.0.wait().is_ok_and(|how| how.code() == Some(limit::OVER));
    Some(if answer.is_empty() && over() { Err(ImageError::TooComplicated) } else { Ok(answer) })
}

/// An answer as bytes: how it went, the size, the notes and the picture.
fn written(made: &Result<Made, ImageError>) -> Vec<u8> {
    let mut out = Vec::new();
    match made {
        Ok(made) => {
            let notes = made.notes.join("\n");
            out.push(u8::from(made.kind == Kind::WebP));
            for n in [made.width, made.height, notes.len() as u32] {
                out.extend(n.to_le_bytes());
            }
            out.extend(notes.as_bytes());
            out.extend(&made.bytes);
        }
        Err(why) => {
            let (code, w, h) = match why {
                ImageError::TooManyPixels { width, height } => (10, *width, *height),
                ImageError::Empty => (11, 0, 0),
                ImageError::TooComplicated => (12, 0, 0),
                ImageError::Entities => (13, 0, 0),
                ImageError::NotAPicture => (14, 0, 0),
                _ => (15, 0, 0),
            };
            out.push(code);
            out.extend(w.to_le_bytes());
            out.extend(h.to_le_bytes());
        }
    }
    out
}

/// Reads an answer. `None` for one that makes no sense.
fn understood(answer: &[u8]) -> Option<Result<Made, ImageError>> {
    let (code, rest) = answer.split_first()?;
    let number = |at: usize| Some(u32::from_le_bytes(rest.get(at..at + 4)?.try_into().ok()?));
    let (width, height) = (number(0)?, number(4)?);
    let kind = match code {
        0 => Kind::Png,
        1 => Kind::WebP,
        10 => return Some(Err(ImageError::TooManyPixels { width, height })),
        11 => return Some(Err(ImageError::Empty)),
        12 => return Some(Err(ImageError::TooComplicated)),
        13 => return Some(Err(ImageError::Entities)),
        14 => return Some(Err(ImageError::NotAPicture)),
        _ => return Some(Err(ImageError::Damaged)),
    };
    let (notes, bytes) = rest.get(12..)?.split_at_checked(number(8)? as usize)?;
    let notes = std::str::from_utf8(notes).ok()?.lines().map(str::to_owned).collect();
    Some(Ok(Made { kind, bytes: bytes.to_vec(), width, height, notes }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program that never answers. It says which process it is.
    #[cfg(unix)]
    #[test]
    fn a_process_that_takes_too_long_or_is_not_wanted_is_ended() {
        use std::os::unix::fs::PermissionsExt as _;
        let folder = std::env::temp_dir().join(format!("nexmap-images-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (program, says) = (folder.join("never"), folder.join("id"));
        let text = format!("#!/bin/sh\necho $$ > '{}'\nexec sleep 600\n", says.display());
        std::fs::write(&program, text).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
        let ended = |asked: Cancel, patience| {
            let why =
                in_process(&program, &[], vec![1; 9_000_000].into(), &asked, patience).unwrap().unwrap_err();
            let id = std::fs::read_to_string(&says).unwrap();
            assert!(!Path::new("/proc").join(id.trim()).join("cmdline").exists(), "it still runs");
            why
        };
        assert_eq!(ended(Cancel::default(), Duration::from_millis(400)), ImageError::TooSlow);
        let cancel = Cancel::default();
        let other = cancel.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(400));
            other.stop();
        });
        let began = Instant::now();
        assert_eq!(ended(cancel, Duration::from_secs(30)), ImageError::Stopped);
        assert!(began.elapsed() < Duration::from_secs(5));
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A program that ends without a word the first time, and answers after that.
    #[cfg(unix)]
    #[test]
    fn a_process_that_ended_without_a_word_is_asked_once_more() {
        use std::os::unix::fs::PermissionsExt as _;
        let folder = std::env::temp_dir().join(format!("nexmap-images-again-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let program = folder.join("again");
        let text = "#!/bin/sh\ncat > /dev/null\ncd \"$(dirname \"$0\")\"\n[ -e once ] && printf answer\ntouch once\n";
        std::fs::write(&program, text).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
        let answer = twice(&program, vec![1; 9_000].into(), &Cancel::default(), Duration::from_secs(30));
        assert_eq!(answer, Ok(b"answer".to_vec()));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn an_answer_that_makes_no_sense_is_a_damaged_file() {
        let made = Made {
            kind: Kind::WebP,
            bytes: vec![1, 2, 3],
            width: 4,
            height: 5,
            notes: vec!["a".into(), "b".into()],
        };
        let answer = written(&Ok(made.clone()));
        assert_eq!(understood(&answer), Some(Ok(made)));
        for end in 0..13 {
            assert!(understood(&answer[..end]).is_none(), "{end}");
        }
        let mut lies = answer.clone();
        lies[9..13].fill(0xff);
        assert!(understood(&lies).is_none());
        for why in
            [ImageError::Empty, ImageError::Entities, ImageError::TooManyPixels { width: 7, height: 9 }]
        {
            assert_eq!(understood(&written(&Err(why.clone()))), Some(Err(why)));
        }
    }
}
