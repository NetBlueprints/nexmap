//! A limit on the memory of this process, for one that reads pictures and nothing else.
//!
//! Two of them, one inside the other. [`Counted`] counts what the program itself asks for, and
//! ends it when that is too much. It is the same everywhere, but the program has to be built
//! with it. Behind it is the system's own: `RLIMIT_DATA` on Linux and a job object on Windows.
//! macOS has none that it keeps to, so there [`Counted`] is alone.

use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicI64, Ordering},
};

/// How a process ends that wanted too much.
pub const OVER: i32 = 97;
/// What the system lets through past the other limit, for what is not counted: the libraries,
/// and room between the pieces.
const BEYOND: u64 = 256 * 1024 * 1024;

/// Zero for no limit.
static LIMIT: AtomicI64 = AtomicI64::new(0);
static HELD: AtomicI64 = AtomicI64::new(0);

/// The usual memory, which is counted once [`this_process`] has set a limit. Until then it costs
/// a glance at one number.
pub struct Counted;

impl Counted {
    fn more(bytes: i64) {
        let limit = LIMIT.load(Ordering::Relaxed);
        if limit > 0 && HELD.fetch_add(bytes, Ordering::Relaxed) + bytes > limit {
            over();
        }
    }

    fn got(piece: *mut u8) -> *mut u8 {
        // The system says no. Left to itself the program would go down as if it had crashed.
        if piece.is_null() && LIMIT.load(Ordering::Relaxed) > 0 {
            over();
        }
        piece
    }
}

fn over() -> ! {
    // What is done on the way out must not end up here again.
    LIMIT.store(0, Ordering::Relaxed);
    std::process::exit(OVER)
}

#[expect(unsafe_code, reason = "there is no other way to count memory")]
// SAFETY: everything goes to the system's own, which does all that is asked of one. Counting
// asks for no memory.
unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        Self::more(layout.size() as i64);
        Self::got(unsafe { System.alloc(layout) })
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        Self::more(layout.size() as i64);
        Self::got(unsafe { System.alloc_zeroed(layout) })
    }

    unsafe fn dealloc(&self, piece: *mut u8, layout: Layout) {
        Self::more(-(layout.size() as i64));
        unsafe { System.dealloc(piece, layout) }
    }

    unsafe fn realloc(&self, piece: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // While it moves, both are there.
        Self::more(size as i64);
        let moved = Self::got(unsafe { System.realloc(piece, layout, size) });
        Self::more(-(layout.size() as i64));
        moved
    }
}

/// Says that this process has started, where the system waits for that. Windows shows the busy
/// pointer for some seconds after a program starts, until it takes its first message or has a
/// window, which this one never has. Call it before anything that takes time.
pub fn has_started() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::{
            System::Threading::GetCurrentThreadId,
            UI::WindowsAndMessaging::{
                GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_NULL,
            },
        };
        let mut message = MSG::default();
        let any = std::ptr::null_mut();
        #[expect(unsafe_code, reason = "the messages of Windows have no other way in")]
        // SAFETY: the message is made here and outlives the calls, and there is no window. The
        // first call gives this thread a queue, without which nothing can be posted to it. The
        // last one waits for a message, so it is made only when there is one.
        unsafe {
            PeekMessageW(&mut message, any, 0, 0, PM_NOREMOVE);
            if PostThreadMessageW(GetCurrentThreadId(), WM_NULL, 0, 0) != 0 {
                GetMessageW(&mut message, any, 0, 0);
            }
        }
    }
}

/// Limits this process for good. What goes over ends it with [`OVER`].
pub fn this_process(bytes: u64) {
    LIMIT.store(bytes as i64, Ordering::Relaxed);
    let whole = bytes + BEYOND;
    #[cfg(target_os = "linux")]
    {
        use rustix::process::{
            DumpableBehavior, Resource, Rlimit, getrlimit, set_dumpable_behavior, setrlimit,
        };
        let hard = getrlimit(Resource::Data).maximum;
        let whole = Some(hard.map_or(whole, |hard| hard.min(whole)));
        let _ = setrlimit(Resource::Data, Rlimit { current: whole, maximum: whole });
        // If it goes down, nothing of the picture is written anywhere, and nobody is told that
        // NexMap has crashed.
        let _ = set_dumpable_behavior(DumpableBehavior::NotDumpable);
    }
    #[cfg(windows)]
    job(whole as usize);
    #[cfg(not(any(target_os = "linux", windows)))]
    let _ = whole;
}

#[cfg(windows)]
fn job(bytes: usize) {
    use windows_sys::Win32::System::{
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION,
            JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JobObjectExtendedLimitInformation, SetInformationJobObject,
        },
        Threading::GetCurrentProcess,
    };
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags =
        JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
    limits.ProcessMemoryLimit = bytes;
    #[expect(unsafe_code, reason = "Windows has no other way to limit a process")]
    // SAFETY: the job is made here and checked, the limits live until the call is over, and their
    // size is their own. The job is never closed, as it has to last as long as the process.
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if !job.is_null() {
            let size = size_of_val(&limits) as u32;
            let set = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&limits).cast(),
                size,
            );
            if set != 0 {
                AssignProcessToJobObject(job, GetCurrentProcess());
            }
        }
    }
}
