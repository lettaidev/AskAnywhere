//! Popup timing instrumentation (durations only): startup → page ready, and hotkey → first
//! painted frame after the popup is ready (selection captured, focus taken).

use std::time::Instant;

use parking_lot::Mutex;
use tauri::{AppHandle, Manager, Runtime};

use crate::latency_stats::LatencyStats;

pub struct FrameTiming {
    process_start: Instant,
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    /// Show sequence + hotkey time, consumed by the first-frame report.
    pending_frame: Option<(u64, Instant)>,
    startup_reported: bool,
    latency: LatencyStats,
}

impl FrameTiming {
    pub fn new(process_start: Instant) -> Self {
        Self {
            process_start,
            inner: Mutex::default(),
        }
    }

    /// The next frame reported for `seq` closes the hotkey → ready measurement.
    pub fn expect_frame(&self, seq: u64, hotkey_at: Instant) {
        self.inner.lock().pending_frame = Some((seq, hotkey_at));
    }
}

/// The popup reports its first painted frame. `seq == 0` is the initial page load
/// (startup measurement); otherwise the hotkey → ready latency for that show.
pub fn frame_presented<R: Runtime>(app: &AppHandle<R>, seq: u64, webview_focused: bool) {
    let timing = app.state::<FrameTiming>();
    let mut inner = timing.inner.lock();
    if seq == 0 {
        if !inner.startup_reported {
            inner.startup_reported = true;
            tracing::info!(startup_ms = elapsed_ms(timing.process_start), "popup ready");
        }
        return;
    }
    let Some((pending_seq, hotkey_at)) = inner.pending_frame else {
        return;
    };
    if pending_seq != seq {
        return;
    }
    inner.pending_frame = None;
    let latency_ms = elapsed_ms(hotkey_at);
    tracing::info!(seq, latency_ms, webview_focused, "popup first frame");
    if let Some(s) = inner.latency.record(latency_ms) {
        tracing::info!(
            count = s.count,
            p50_ms = s.p50_ms,
            p95_ms = s.p95_ms,
            max_ms = s.max_ms,
            "popup latency summary"
        );
    }
}

pub fn elapsed_ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}
