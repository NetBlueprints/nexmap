//! Reading pictures in a process of its own, which stays for the next one.
//!
//! The checks in front know what has been thought of. This holds whatever has not: a picture that
//! takes all the memory, or never ends, or makes the reader fall over, takes along a process that
//! has nothing else to do. It gets bytes and gives back pixels. It is the app itself, started
//! with [`ASKED`]. Where that cannot be started, [`crate::aside`] reads on a thread.

use std::{
    ffi::OsString,
    io::{self, BufWriter, Read, Write},
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio, exit},
    sync::{
        Condvar, Mutex, OnceLock, PoisonError,
        atomic::{AtomicU64, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use crate::{Ask, Done, Lying, MAX_PIXELS, Made, Part, PictureError, Pixels, Place, Use, aside, limit, work};

/// The one argument that makes the app read pictures and nothing else.
pub const ASKED: &str = "--read-pictures";
/// The first thing it says, so that nothing else is taken for it.
const GREETING: [u8; 8] = *b"nxpics\x01\n";
/// It has read all of a picture and begins.
const BEGUN: u8 = 0xb5;

/// The most memory it may take. The largest picture that is let through, with the deepest
/// colours and lying on its side, needs about 1.7 GB.
const MEMORY: u64 = 2048 * 1024 * 1024;
/// How long it may take to start, and to take in a picture.
const START: Duration = Duration::from_secs(10);
/// It ends by itself when nothing has come for so long, so that it holds no memory for nothing.
const IDLE: Duration = Duration::from_secs(60);
/// And when a picture takes longer than anybody waits: whoever asked may be gone.
const ENDLESS: Duration = Duration::from_secs(60);
/// Before a picture is tried once more, so that whatever stopped it can pass.
const PAUSE: Duration = Duration::from_millis(400);
/// How many are kept for the next picture.
const KEPT: usize = 2;
/// How many there may be at once. A library full of logos asks for all of them together.
const AT_ONCE: usize = 4;
/// After so many that would not start it is not tried again.
const TRIES: usize = 2;
/// The most bytes of a picture that are taken in.
const LARGEST: u64 = 1 << 30;

static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
static READY: Mutex<Vec<Worker>> = Mutex::new(Vec::new());
static FAILED: AtomicUsize = AtomicUsize::new(0);
static BUSY: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());

/// Names the program that answers to [`ASKED`]. Without one, pictures are read on a thread. Call
/// it once, at start-up.
pub fn use_program(program: PathBuf) {
    let _ = PROGRAM.set(program);
}

struct Worker {
    child: Child,
    stdin: ChildStdin,
    stdout: ChildStdout,
    /// It has not greeted yet.
    new: bool,
}

/// Ends the process however this is left.
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

enum Answer {
    Done(Result<Done, PictureError>),
    /// It took too long.
    Slow,
    /// It went down over this picture.
    Died,
    /// It never began, so this picture is not to blame.
    Never,
}

/// `None` when no process can be had, and it has to be done another way.
pub(crate) fn run(ask: &Ask, bytes: &[u8]) -> Option<Result<Done, PictureError>> {
    let program = PROGRAM.get()?;
    let _turn = Turn::take();
    run_twice(program, ask, bytes, aside::PATIENCE)
}

/// Tries once more when a process ended or gave no answer, which need not be the picture's fault.
fn run_twice(
    program: &PathBuf,
    ask: &Ask,
    bytes: &[u8],
    patience: Duration,
) -> Option<Result<Done, PictureError>> {
    let unfinished = Err(PictureError::Unfinished);
    let done = run_with(program, ask, bytes, patience)?;
    if done != unfinished {
        return Some(done);
    }
    thread::sleep(PAUSE);
    // Never on a thread after this: it may be the picture after all, and would take the app along.
    Some(run_with(program, ask, bytes, patience).unwrap_or(unfinished))
}

/// Waits until there are few enough at work, and makes room for the next when it goes.
struct Turn;

impl Turn {
    fn take() -> Self {
        let (count, freed) = &BUSY;
        let busy = count.lock().unwrap_or_else(PoisonError::into_inner);
        let mut busy = freed.wait_while(busy, |n| *n >= AT_ONCE).unwrap_or_else(PoisonError::into_inner);
        *busy += 1;
        Self
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        *BUSY.0.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        BUSY.1.notify_one();
    }
}

fn run_with(
    program: &PathBuf,
    ask: &Ask,
    bytes: &[u8],
    patience: Duration,
) -> Option<Result<Done, PictureError>> {
    // The one that waited may have ended by itself a moment ago.
    for _ in 0..=KEPT {
        let waited = READY.lock().unwrap_or_else(PoisonError::into_inner).pop();
        let waits = waited.is_some();
        if !waits && FAILED.load(Ordering::Relaxed) >= TRIES {
            return None;
        }
        let Some(mut worker) = waited.or_else(|| Worker::start(program)) else {
            FAILED.fetch_add(1, Ordering::Relaxed);
            return None;
        };
        match worker.talk(ask, bytes, patience) {
            Answer::Done(done) => {
                FAILED.store(0, Ordering::Relaxed);
                let mut ready = READY.lock().unwrap_or_else(PoisonError::into_inner);
                if ready.len() < KEPT {
                    ready.push(worker);
                }
                return Some(done);
            }
            Answer::Slow => return Some(Err(PictureError::Unfinished)),
            Answer::Died => {
                let over = worker.ended() == Some(limit::OVER);
                return Some(Err(if over { PictureError::TooHeavy } else { PictureError::Unfinished }));
            }
            Answer::Never if waits => {}
            Answer::Never => {
                FAILED.fetch_add(1, Ordering::Relaxed);
                return None;
            }
        }
    }
    None
}

impl Worker {
    fn start(program: &PathBuf) -> Option<Self> {
        let mut child = Command::new(program)
            .arg(ASKED)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let (stdin, stdout) = (child.stdin.take()?, child.stdout.take()?);
        #[cfg(target_os = "linux")]
        {
            // Pixels are many. In larger portions they come over in a fraction of the time.
            let _ = rustix::pipe::fcntl_setpipe_size(&stdin, 1 << 20);
            let _ = rustix::pipe::fcntl_setpipe_size(&stdout, 1 << 20);
        }
        Some(Self { child, stdin, stdout, new: true })
    }

    /// How it ended, if it did so by itself. That takes a moment, and one that still runs is
    /// ended by whoever lets go of it.
    fn ended(&mut self) -> Option<i32> {
        for _ in 0..100 {
            if let Ok(Some(how)) = self.child.try_wait() {
                return how.code();
            }
            thread::sleep(Duration::from_millis(5));
        }
        None
    }

    fn talk(&mut self, ask: &Ask, bytes: &[u8], patience: Duration) -> Answer {
        let Self { child, stdin, stdout, new } = self;
        let (tell, told) = mpsc::channel();
        thread::scope(|scope| {
            // Whatever it does not say or take is not waited for: once the process is ended,
            // this ends too.
            scope.spawn(move || {
                let mut begin = || -> io::Result<()> {
                    if std::mem::take(new) {
                        let mut said = [0; GREETING.len()];
                        stdout.read_exact(&mut said)?;
                        if said != GREETING {
                            return Err(io::ErrorKind::InvalidData.into());
                        }
                    }
                    stdin.write_all(&ask.written(bytes.len() as u64))?;
                    stdin.write_all(bytes)?;
                    stdin.flush()?;
                    if byte(stdout)? == BEGUN { Ok(()) } else { Err(io::ErrorKind::InvalidData.into()) }
                };
                if begin().is_ok() && tell.send(None).is_ok() {
                    let _ = answered(stdout, ask).map(|done| tell.send(Some(done)));
                }
            });
            if !matches!(told.recv_timeout(START), Ok(None)) {
                let _ = child.kill();
                return Answer::Never;
            }
            match told.recv_timeout(patience) {
                Ok(Some(done)) => return Answer::Done(done),
                Ok(None) | Err(mpsc::RecvTimeoutError::Disconnected) => return Answer::Died,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            let _ = child.kill();
            Answer::Slow
        })
    }
}

fn byte(from: &mut impl Read) -> io::Result<u8> {
    let mut one = [0];
    from.read_exact(&mut one)?;
    Ok(one[0])
}

fn number(from: &mut impl Read) -> io::Result<u64> {
    let mut eight = [0; 8];
    from.read_exact(&mut eight)?;
    Ok(u64::from_le_bytes(eight))
}

/// So many bytes, in one piece from the start.
fn piece(from: &mut impl Read, length: u64) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(usize::try_from(length).map_err(io::Error::other)?);
    if from.take(length).read_to_end(&mut out)? as u64 == length {
        Ok(out)
    } else {
        Err(io::ErrorKind::UnexpectedEof.into())
    }
}

/// Long lists go over the pipe as they are, without another copy.
fn lay(out: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    out.write_all(&(bytes.len() as u64).to_le_bytes())?;
    out.write_all(bytes)
}

/// What asks for a part.
const CUT: u8 = 6;

impl Ask {
    /// What is wanted, and how many bytes of picture follow.
    fn written(&self, length: u64) -> Vec<u8> {
        if let Self::Cut(Part { corners }) = self {
            let mut out = vec![CUT];
            out.extend(length.to_le_bytes());
            corners.iter().flatten().for_each(|n| out.extend(n.to_le_bytes()));
            return out;
        }
        let (kind, sizes, most) = match *self {
            Self::Cut(_) => (CUT, [0.; 4], 0),
            Self::Read => (0u8, [0.; 4], 0),
            Self::Look => (1, [0.; 4], 0),
            Self::Fit { place, most } => (2, place, most),
            Self::Draw { wanted: Use::Screen, most } => (3, [0.; 4], most),
            Self::Draw { wanted: Use::Print { width, height }, most } => (4, [width, height, 0., 0.], most),
            Self::Lie(Lying { turn, wide, x, y, width, height }) => {
                (5, [turn, wide, x, y], u64::from(width) << 32 | u64::from(height))
            }
        };
        let mut out = vec![kind];
        sizes.iter().for_each(|n| out.extend(n.to_le_bytes()));
        out.extend(most.to_le_bytes());
        out.extend(length.to_le_bytes());
        out
    }

    fn read(from: &mut impl Read) -> io::Result<(Self, u64)> {
        let kind = byte(from)?;
        if kind == CUT {
            let length = number(from)?;
            let mut corners = [[0.; 2]; 4];
            for n in corners.iter_mut().flatten() {
                *n = f64::from_bits(number(from)?);
            }
            return Ok((Self::Cut(Part { corners }), length));
        }
        let mut sizes = [0.; 4];
        for n in &mut sizes {
            *n = f64::from_bits(number(from)?);
        }
        let (most, length) = (number(from)?, number(from)?);
        let [width, height, x, y] = sizes;
        let ask = match kind {
            0 => Self::Read,
            1 => Self::Look,
            2 => Self::Fit { place: sizes, most },
            3 => Self::Draw { wanted: Use::Screen, most },
            4 => Self::Draw { wanted: Use::Print { width, height }, most },
            5 => {
                let lying = Lying {
                    turn: width,
                    wide: height,
                    x,
                    y,
                    width: (most >> 32) as u32,
                    height: most as u32,
                };
                if !lying.is_sound() {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                Self::Lie(lying)
            }
            _ => return Err(io::ErrorKind::InvalidData.into()),
        };
        Ok((ask, length))
    }

    /// The most pixels that may come back. Rounding to whole ones may add a few.
    fn most(&self) -> u64 {
        match self {
            Self::Read | Self::Look | Self::Cut(_) => 0,
            Self::Fit { most, .. } | Self::Draw { most, .. } => (most + most / 8 + 4096).min(2 * MAX_PIXELS),
            Self::Lie(lying) => u64::from(lying.width) * u64::from(lying.height),
        }
    }
}

const REASONS: [PictureError; 8] = [
    PictureError::Unknown,
    PictureError::Damaged,
    PictureError::TooMuch,
    PictureError::TooDeep,
    PictureError::TooSlow,
    PictureError::TooFar,
    PictureError::NoRoom,
    PictureError::TooHeavy,
];
const KINDS: [&str; 3] = ["image/jpeg", "image/png", "image/svg+xml"];

impl Made {
    fn tell(&self, out: &mut impl Write) -> io::Result<()> {
        let kind = KINDS.iter().position(|kind| *kind == self.kind).unwrap_or(1);
        out.write_all(&[kind as u8])?;
        out.write_all(&self.width.to_le_bytes())?;
        out.write_all(&self.height.to_le_bytes())?;
        lay(out, self.notes.join("\n").as_bytes())?;
        lay(out, &self.bytes)
    }

    fn hear(from: &mut impl Read) -> io::Result<Self> {
        let wrong = || io::Error::from(io::ErrorKind::InvalidData);
        let kind = *KINDS.get(usize::from(byte(from)?)).ok_or_else(wrong)?;
        let (width, height) = (f64::from_bits(number(from)?), f64::from_bits(number(from)?));
        let mut list = |most: u64| {
            let length = number(from)?;
            if length > most { Err(wrong()) } else { piece(from, length) }
        };
        let notes = String::from_utf8(list(1 << 16)?).map_err(|_| wrong())?;
        let bytes = list(LARGEST)?;
        if !(width.is_finite() && height.is_finite() && width > 0. && height > 0.) {
            return Err(wrong());
        }
        Ok(Self { kind, bytes, width, height, notes: notes.lines().map(str::to_owned).collect() })
    }
}

fn tell(out: &mut impl Write, done: &Result<Done, PictureError>) -> io::Result<()> {
    match done {
        Ok(Done::Made(made)) => {
            out.write_all(&[0])?;
            made.tell(out)
        }
        Ok(Done::Cut(None)) => out.write_all(&[6]),
        Ok(Done::Cut(Some((made, place)))) => {
            out.write_all(&[5])?;
            [place.x, place.y, place.width, place.height]
                .iter()
                .try_for_each(|n| out.write_all(&n.to_le_bytes()))?;
            made.tell(out)
        }
        Ok(Done::Pixels(pixels)) => {
            out.write_all(&[1])?;
            out.write_all(&u64::from(pixels.width).to_le_bytes())?;
            out.write_all(&u64::from(pixels.height).to_le_bytes())?;
            out.write_all(&pixels.rgba)
        }
        Ok(Done::Moves(moves)) => out.write_all(&[2, u8::from(*moves)]),
        Err(PictureError::TooLarge { width, height }) => {
            out.write_all(&[3])?;
            out.write_all(&u64::from(*width).to_le_bytes())?;
            out.write_all(&u64::from(*height).to_le_bytes())
        }
        Err(why) => {
            let at = REASONS.iter().position(|reason| reason == why).unwrap_or(1);
            out.write_all(&[4, at as u8])
        }
    }
}

/// What it says, which is believed no more than the picture was. An error for what makes no sense.
fn answered(from: &mut impl Read, ask: &Ask) -> io::Result<Result<Done, PictureError>> {
    let wrong = || io::Error::from(io::ErrorKind::InvalidData);
    let side = |n: u64| u32::try_from(n).map_err(|_| wrong());
    Ok(match (byte(from)?, ask) {
        (0, Ask::Read) => Ok(Done::Made(Made::hear(from)?)),
        (5, Ask::Cut(_)) => {
            let mut place = [0.; 4];
            for n in &mut place {
                *n = f64::from_bits(number(from)?);
            }
            // Within the part, but for whole pixels.
            if place.iter().any(|n| !(-1. ..=2.).contains(n)) || place[2] <= 0. || place[3] <= 0. {
                return Err(wrong());
            }
            let [x, y, width, height] = place;
            Ok(Done::Cut(Some((Made::hear(from)?, Place { x, y, width, height }))))
        }
        (6, Ask::Cut(_)) => Ok(Done::Cut(None)),
        (1, Ask::Fit { .. } | Ask::Draw { .. } | Ask::Lie(_)) => {
            let (width, height) = (side(number(from)?)?, side(number(from)?)?);
            let count = u64::from(width) * u64::from(height);
            if count == 0 || count > ask.most() {
                return Err(wrong());
            }
            Ok(Done::Pixels(Pixels { width, height, rgba: piece(from, count * 4)? }))
        }
        (2, Ask::Look) => Ok(Done::Moves(byte(from)? == 1)),
        (3, _) => Err(PictureError::TooLarge { width: side(number(from)?)?, height: side(number(from)?)? }),
        (4, _) => Err(REASONS.get(usize::from(byte(from)?)).cloned().ok_or_else(wrong)?),
        _ => return Err(wrong()),
    })
}

/// Reads pictures if that is what this process was started for, and says so once nobody wants
/// any more. Call it before anything else.
pub fn answer(arguments: impl IntoIterator<Item = OsString>) -> bool {
    let mut arguments = arguments.into_iter().skip(1);
    if arguments.next().is_none_or(|asked| asked != ASKED) || arguments.next().is_some() {
        return false;
    }
    limit::has_started();
    limit::this_process(MEMORY);
    // What goes wrong is told to the one that asked, and nobody else.
    std::panic::set_hook(Box::new(|_| {}));
    let served = thread::Builder::new().stack_size(aside::STACK).spawn(serve);
    let _ = served.map(thread::JoinHandle::join);
    true
}

fn serve() {
    static SINCE: AtomicU64 = AtomicU64::new(0);
    static WORKS: AtomicU64 = AtomicU64::new(0);
    let began = Instant::now();
    let now = move |busy: bool| {
        SINCE.store(began.elapsed().as_secs(), Ordering::Relaxed);
        WORKS.store(busy.into(), Ordering::Relaxed);
    };
    thread::spawn(move || {
        loop {
            thread::sleep(Duration::from_secs(5));
            let most = if WORKS.load(Ordering::Relaxed) == 1 { ENDLESS } else { IDLE };
            if began.elapsed().as_secs() > SINCE.load(Ordering::Relaxed) + most.as_secs() {
                exit(0);
            }
        }
    });
    let mut stdin = io::stdin().lock();
    // Not the usual one, which looks through everything for the ends of lines.
    let mut stdout = BufWriter::with_capacity(4096, io::stdout().lock());
    let mut say = |bytes: &[u8]| stdout.write_all(bytes).and_then(|()| stdout.flush());
    if say(&GREETING).is_err() {
        return;
    }
    // Until the app closes its end, which it does however it goes.
    while let Ok((ask, length)) = Ask::read(&mut stdin) {
        now(true);
        let Ok(bytes) = (if length <= LARGEST { piece(&mut stdin, length) } else { break }) else { break };
        if stdout.write_all(&[BEGUN]).and_then(|()| stdout.flush()).is_err() {
            break;
        }
        let done = catch_unwind(AssertUnwindSafe(|| work(ask, &bytes)));
        drop(bytes);
        if tell(&mut stdout, &done.unwrap_or(Err(PictureError::Damaged)))
            .and_then(|()| stdout.flush())
            .is_err()
        {
            break;
        }
        now(false);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt as _};

    use super::*;

    #[test]
    fn a_process_that_gives_no_answer_is_tried_twice_and_ended() {
        let folder = std::env::temp_dir().join(format!("nexmap-picture-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let (program, says) = (folder.join("never"), folder.join("runs"));
        // Its greeting, and that it has begun.
        let text = format!(
            "#!/bin/sh\necho $$ >> '{}'\nprintf 'nxpics\\001\\n\\265'\nexec sleep 600\n",
            says.display()
        );
        fs::write(&program, text).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
        let done = run_twice(&program, &Ask::Look, b"picture", Duration::from_millis(300));
        assert!(matches!(done, Some(Err(PictureError::Unfinished))));
        let runs = fs::read_to_string(&says).unwrap();
        assert_eq!(runs.lines().count(), 2);
        let _ = fs::remove_dir_all(&folder);
    }
}
