//! How far along a long export is, and a way to stop it.
//!
//! The work says which part it has reached with [`stage`], and asks now and then
//! whether to go on. When it should not, it unwinds to [`run`] without a word, so
//! nothing in between has to pass the news along. Outside [`run`] all of it does
//! nothing.

use std::{
    cell::RefCell,
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
};

const WHOLE: f64 = 1_000_000.;

/// Shared between the thread that works and the one that watches.
#[derive(Debug, Default)]
pub struct Progress {
    done: AtomicU32,
    stopped: AtomicBool,
}

impl Progress {
    /// From 0 to 1. It never goes back.
    pub fn share(&self) -> f32 {
        (f64::from(self.done.load(Ordering::Relaxed)) / WHOLE) as f32
    }

    /// Asks the work to stop. It does within a moment, and leaves nothing behind.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }
}

/// What unwinds when the work is stopped.
struct Stopped;

struct Job {
    progress: Arc<Progress>,
    /// The part of the whole that is being worked on: where it starts, and its size.
    part: (f64, f64),
}

thread_local! {
    static JOB: RefCell<Option<Job>> = const { RefCell::new(None) };
}

/// Runs work that can be followed and stopped. `None` if it was stopped.
pub fn run<T>(progress: &Arc<Progress>, work: impl FnOnce() -> T) -> Option<T> {
    let job = Job { progress: progress.clone(), part: (0., 1.) };
    let before = JOB.replace(Some(job));
    let result = catch_unwind(AssertUnwindSafe(|| {
        check();
        work()
    }));
    JOB.set(before);
    match result {
        Ok(value) => {
            progress.done.store(WHOLE as u32, Ordering::Relaxed);
            Some(value)
        }
        Err(cause) if cause.is::<Stopped>() => None,
        Err(cause) => resume_unwind(cause),
    }
}

/// Stops here if that was asked for. Cheap enough to call for every item drawn.
pub(crate) fn check() {
    let stopped = JOB.with_borrow(|job| job.as_ref().is_some_and(|job| job.progress.is_stopped()));
    if stopped {
        // Not a fault, so the panic hook is not told.
        resume_unwind(Box::new(Stopped));
    }
}

/// Whether to stop, for threads that help with the work. Whoever started them calls [`check`] once
/// they are done.
pub(crate) fn stopper() -> impl Fn() -> bool + Sync {
    let own = JOB.with_borrow(|job| job.as_ref().map(|job| job.progress.clone()));
    move || own.as_ref().is_some_and(|own| own.is_stopped())
}

/// Work in a number of parts of about the same size. A stage inside another divides
/// the part the other has reached.
pub(crate) struct Stage {
    part: (f64, f64),
    parts: f64,
    at: f64,
}

pub(crate) fn stage(parts: usize) -> Stage {
    let part = JOB.with_borrow(|job| job.as_ref().map_or((0., 1.), |job| job.part));
    Stage { part, parts: parts.max(1) as f64, at: 0. }
}

impl Stage {
    /// Starts the next part.
    pub fn next(&mut self) {
        check();
        let (from, size) = self.part;
        let start = from + size * (self.at / self.parts).min(1.);
        self.at += 1.;
        JOB.with_borrow_mut(|job| {
            if let Some(job) = job {
                job.part = (start, size / self.parts);
                job.progress.done.fetch_max((start * WHOLE) as u32, Ordering::Relaxed);
            }
        });
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        JOB.with_borrow_mut(|job| {
            if let Some(job) = job {
                job.part = self.part;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stages_inside_stages_add_up_and_never_go_back() {
        let progress = Arc::new(Progress::default());
        let mut seen = Vec::new();
        run(&progress, || {
            let mut outer = stage(2);
            for _ in 0..2 {
                outer.next();
                let mut inner = stage(5);
                for _ in 0..5 {
                    inner.next();
                    seen.push((progress.share() * 10.).round() as i32);
                }
            }
        })
        .expect("nothing stopped it");
        assert_eq!(seen, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
        assert_eq!(progress.share(), 1.);
    }

    #[test]
    fn stopping_ends_the_work_at_the_next_check() {
        let progress = Arc::new(Progress::default());
        let mut done = 0;
        let result = run(&progress, || {
            let mut parts = stage(100);
            for i in 0..100 {
                parts.next();
                done = i;
                if i == 3 {
                    progress.stop();
                }
            }
        });
        assert_eq!((result, done), (None, 3));
        // Nothing is left over for the next job on this thread.
        check();
    }

    #[test]
    fn a_fault_in_the_work_is_still_a_fault() {
        let caught = std::panic::catch_unwind(|| run(&Arc::default(), || resume_unwind(Box::new("odd"))));
        assert!(caught.is_err());
    }

    #[test]
    fn a_package_can_be_stopped_on_its_way() {
        let design = crate::testing::office();
        let options = crate::package::PackageOptions::default();
        let progress = Arc::new(Progress::default());
        let watched = progress.clone();
        let watcher = std::thread::spawn(move || {
            while watched.share() < 0.05 {
                std::thread::yield_now();
            }
            watched.stop();
        });
        assert!(run(&progress, || crate::package::handoff(&design, &options)).is_none());
        watcher.join().unwrap();
        assert!(progress.share() < 1.);
    }
}
