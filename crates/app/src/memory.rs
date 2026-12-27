//! Giving memory back to the system.
//!
//! Large work such as drawing a preview is done on other threads. On Linux, what such a thread
//! has freed stays set aside for it, so the process looks as large as at its busiest for good:
//! a few previews of a large design come to hundreds of megabytes that nobody uses.

use std::time::Duration;

use gpui_kit::{App, Global, Task};

/// Whatever was closed is gone by then, and so are the drawings that were still under way.
const SOON: Duration = Duration::from_secs(1);

/// The next time, which takes the place of one that has not come yet.
struct Next {
    _task: Task<()>,
}

impl Global for Next {}

/// Gives back what is free, a moment from now. Call it when something large has closed.
pub fn give_back(cx: &mut App) {
    if !cfg!(all(target_os = "linux", target_env = "gnu")) {
        return;
    }
    let executor = cx.background_executor().clone();
    let _task = cx.background_executor().spawn(async move {
        executor.timer(SOON).await;
        trim();
    });
    cx.set_global(Next { _task });
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn trim() {
    #[expect(unsafe_code, reason = "the C library has no other way to be asked")]
    // SAFETY: the function is there in every glibc, and may be called at any time by any thread.
    unsafe {
        unsafe extern "C" {
            fn malloc_trim(pad: usize) -> i32;
        }
        malloc_trim(0);
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn trim() {}

#[cfg(all(test, target_os = "linux", target_env = "gnu"))]
mod tests {
    /// How much this process holds that is no file, in megabytes.
    fn held() -> usize {
        let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let line = status.lines().find_map(|l| l.strip_prefix("RssAnon:")).unwrap_or_default();
        line.split_whitespace().next().and_then(|n| n.parse::<usize>().ok()).unwrap_or(0) / 1024
    }

    #[test]
    fn what_other_threads_have_freed_is_given_back() {
        // All at once, so that each has a part of the memory to itself. Small pieces, of which
        // the last is still in use, as something always is.
        let together = std::sync::Arc::new(std::sync::Barrier::new(4));
        let work = |together: std::sync::Arc<std::sync::Barrier>| {
            let pieces: Vec<Vec<u8>> = (0..50_000).map(|_| vec![1; 1000]).collect();
            together.wait();
            pieces.into_iter().last()
        };
        let threads: Vec<_> = (0..4)
            .map(|_| {
                let together = together.clone();
                std::thread::spawn(move || work(together))
            })
            .collect();
        let kept: Vec<_> = threads.into_iter().map(std::thread::JoinHandle::join).collect();
        let before = held();
        super::trim();
        let after = held();
        assert!(after + 60 < before, "{before} MB, and then {after} MB");
        drop(kept);
    }
}
