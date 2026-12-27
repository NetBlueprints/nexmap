//! Reading on a thread that need not be waited for. A picture can be made so that reading it
//! goes wrong or never ends, and neither may take anything else along.

use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use crate::PictureError;

/// A drawing may nest deeply, and reading it follows it down.
pub(crate) const STACK: usize = 64 * 1024 * 1024;
/// How long a picture may take. The most detailed ones that are let through take a few seconds.
/// A build that is not optimised is many times slower.
pub(crate) const PATIENCE: Duration = Duration::from_secs(if cfg!(debug_assertions) { 180 } else { 20 });
/// Threads that may be left behind, still busy. After that no drawing is read until one ends.
const LEFT: usize = 2;

static BUSY: AtomicUsize = AtomicUsize::new(0);

/// `drawing` is for what follows orders, as an SVG does. Photographs always end.
pub(crate) fn run<T: Send + 'static>(
    drawing: bool,
    work: impl FnOnce() -> Result<T, PictureError> + Send + 'static,
) -> Result<T, PictureError> {
    run_for(PATIENCE, &BUSY, drawing, work)
}

fn run_for<T: Send + 'static>(
    patience: Duration,
    left: &'static AtomicUsize,
    drawing: bool,
    work: impl FnOnce() -> Result<T, PictureError> + Send + 'static,
) -> Result<T, PictureError> {
    if drawing && left.load(Ordering::Relaxed) >= LEFT {
        return Err(PictureError::TooSlow);
    }
    let (tell, told) = mpsc::channel();
    // Whoever comes second, the one that waits or the work, says what becomes of the count.
    let turn = Arc::new(AtomicUsize::new(0));
    let own = turn.clone();
    let spawned = thread::Builder::new().name("picture".into()).stack_size(STACK).spawn(move || {
        struct Ends(Arc<AtomicUsize>, &'static AtomicUsize);
        impl Drop for Ends {
            fn drop(&mut self) {
                if self.0.fetch_add(1, Ordering::AcqRel) == 1 {
                    self.1.fetch_sub(1, Ordering::Relaxed);
                }
            }
        }
        let _ends = Ends(own, left);
        let _ = tell.send(work());
    });
    if spawned.is_err() {
        return Err(PictureError::Damaged);
    }
    match told.recv_timeout(patience) {
        Ok(done) => done,
        // It went wrong on the way.
        Err(mpsc::RecvTimeoutError::Disconnected) => Err(PictureError::Damaged),
        Err(mpsc::RecvTimeoutError::Timeout) => {
            left.fetch_add(1, Ordering::Relaxed);
            if turn.fetch_add(1, Ordering::AcqRel) == 1 {
                left.fetch_sub(1, Ordering::Relaxed);
            }
            Err(PictureError::TooSlow)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    #[test]
    fn what_never_ends_is_left_behind_and_only_twice() {
        static LEFT_HERE: AtomicUsize = AtomicUsize::new(0);
        let short = Duration::from_millis(50);
        let (end, ends) = mpsc::channel::<()>();
        let ends = Arc::new(std::sync::Mutex::new(ends));
        let endless = || {
            let ends = ends.clone();
            run_for(short, &LEFT_HERE, true, move || {
                let _ = ends.lock().map(|e| e.recv());
                Ok(())
            })
        };
        let began = Instant::now();
        for _ in 0..50 {
            assert_eq!(endless(), Err(PictureError::TooSlow));
        }
        assert!(began.elapsed() < Duration::from_secs(5));
        assert_eq!(LEFT_HERE.load(Ordering::Relaxed), 2);
        assert_eq!(run_for(short, &LEFT_HERE, true, || Ok(1)), Err(PictureError::TooSlow));
        assert_eq!(run_for(PATIENCE, &LEFT_HERE, false, || Ok(1)), Ok(1));
        // Once they have ended, there is room again.
        drop(end);
        while LEFT_HERE.load(Ordering::Relaxed) > 0 {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(run_for(PATIENCE, &LEFT_HERE, true, || Ok(1)), Ok(1));
        let wrong = || -> Result<(), PictureError> { std::panic::resume_unwind(Box::new(())) };
        assert_eq!(run_for(PATIENCE, &LEFT_HERE, true, wrong), Err(PictureError::Damaged));
        assert_eq!(LEFT_HERE.load(Ordering::Relaxed), 0);
    }
}
