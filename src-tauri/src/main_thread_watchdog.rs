//! Detects a stalled main (UI) thread and logs which popup step it was in, so a freeze leaves
//! a trace in the log before Windows (or the user) kills the "not responding" process.
//!
//! Main-thread code marks its blocking steps with [`enter`]; a background thread posts one
//! heartbeat at a time to the main thread and warns when it stays unanswered.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::Duration;

use tauri::{AppHandle, Runtime};

const CHECK_EVERY: Duration = Duration::from_secs(2);
/// Consecutive checks a heartbeat must stay unanswered (≥ 4 s; Windows calls a window
/// "not responding" after 5 s). Needing two misses also skips one-off gaps such as the
/// first check after the PC resumes from sleep.
const STALL_CHECKS: u32 = 2;

/// Popup steps that call into Win32 / WebView2 on the main thread.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Step {
    Idle,
    ShowWindow,
    Activate,
    RestoreFocus,
    HideWindow,
    WebviewVisibility,
    Emit,
}

impl Step {
    /// Indexed by discriminant; the unit test keeps it in sync with the enum.
    const ALL: [Self; 7] = [
        Self::Idle,
        Self::ShowWindow,
        Self::Activate,
        Self::RestoreFocus,
        Self::HideWindow,
        Self::WebviewVisibility,
        Self::Emit,
    ];

    fn from_raw(raw: u8) -> Self {
        Self::ALL
            .get(usize::from(raw))
            .copied()
            .unwrap_or(Self::Idle)
    }
}

static CURRENT_STEP: AtomicU8 = AtomicU8::new(Step::Idle as u8);

/// Restores the previous step when dropped (also when a panic unwinds).
#[must_use = "the step ends when the guard is dropped"]
pub struct StepGuard(u8);

impl Drop for StepGuard {
    fn drop(&mut self) {
        CURRENT_STEP.store(self.0, Ordering::Relaxed);
    }
}

/// Marks the step the main thread is running until the returned guard is dropped.
pub fn enter(step: Step) -> StepGuard {
    StepGuard(CURRENT_STEP.swap(step as u8, Ordering::Relaxed))
}

/// Starts the watchdog thread. It stops when the event loop no longer accepts messages;
/// otherwise it ends with the process.
pub fn spawn<R: Runtime>(app: AppHandle<R>) {
    let watchdog = move || {
        let pending = Arc::new(AtomicBool::new(false));
        let mut missed = 0;
        loop {
            std::thread::sleep(CHECK_EVERY);
            if pending.load(Ordering::Relaxed) {
                missed += 1;
                if missed == STALL_CHECKS {
                    let step = Step::from_raw(CURRENT_STEP.load(Ordering::Relaxed));
                    tracing::warn!(?step, "main thread not responding for >= 4 s");
                }
                continue;
            }
            if missed >= STALL_CHECKS {
                let stalled_s = u64::from(missed) * CHECK_EVERY.as_secs();
                tracing::warn!(stalled_s, "main thread responsive again");
            }
            missed = 0;
            pending.store(true, Ordering::Relaxed);
            let answer = Arc::clone(&pending);
            if app
                .run_on_main_thread(move || answer.store(false, Ordering::Relaxed))
                .is_err()
            {
                return;
            }
        }
    };
    if let Err(e) = std::thread::Builder::new()
        .name("main-thread-watchdog".into())
        .spawn(watchdog)
    {
        tracing::warn!(error = %e, "main thread watchdog not started");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_table_matches_discriminants() {
        for (index, step) in Step::ALL.into_iter().enumerate() {
            assert_eq!(usize::from(step as u8), index);
            assert_eq!(Step::from_raw(step as u8), step);
        }
        assert_eq!(Step::from_raw(u8::MAX), Step::Idle);
    }
}
