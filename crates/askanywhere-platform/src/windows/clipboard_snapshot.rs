//! Saving and restoring the user's clipboard around a capture or paste.
//!
//! Reading can block: `GetClipboardData` waits for the owner app to render delayed formats.
//! So reads run on a short-lived worker with a total deadline; if the owner is hung, the
//! read is too slow or the data too large, the caller must not touch the clipboard at all
//! (sending Ctrl+C would overwrite data we could not save).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::DataExchange::{EmptyClipboard, EnumClipboardFormats};
use windows::Win32::UI::WindowsAndMessaging::IsHungAppWindow;

use crate::windows::clipboard_access as access;
use crate::windows::wait_until;

/// Reader threads still running (possibly with the clipboard open).
static ACTIVE_READERS: AtomicUsize = AtomicUsize::new(0);

const SNAPSHOT_DEADLINE: Duration = Duration::from_millis(500);
/// How long a restore waits for timed-out readers to let go of the clipboard.
const READERS_WAIT: Duration = Duration::from_secs(2);
const MAX_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotError {
    OwnerHung,
    /// Another app kept the clipboard open.
    Busy,
    TooLarge,
    TimedOut,
}

/// Raw bytes per clipboard format, in the clipboard's own order (apps treat earlier
/// formats as preferred). `Debug` shows formats and sizes only, never content.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct ClipboardSnapshot {
    items: Vec<(u32, Vec<u8>)>,
}

impl std::fmt::Debug for ClipboardSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let sizes: Vec<(u32, usize)> = self.items.iter().map(|(id, b)| (*id, b.len())).collect();
        f.debug_struct("ClipboardSnapshot")
            .field("formats", &sizes)
            .finish()
    }
}

impl ClipboardSnapshot {
    pub fn format(&self, format: u32) -> Option<&[u8]> {
        self.items
            .iter()
            .find(|(id, _)| *id == format)
            .map(|(_, bytes)| bytes.as_slice())
    }

    pub fn formats(&self) -> impl Iterator<Item = u32> + '_ {
        self.items.iter().map(|(id, _)| *id)
    }
}

/// Number of [`take`]s so far (one per capture or paste). Held while saving and by
/// [`restore_unless_taken_since`], so a late restore never runs during or after a newer
/// save.
static TAKES: Mutex<u64> = Mutex::new(0);

/// Saves all whitelisted formats.
pub fn take() -> Result<ClipboardSnapshot, SnapshotError> {
    let mut takes = TAKES.lock();
    *takes += 1;
    read(access::is_whitelisted, SNAPSHOT_DEADLINE)
}

/// Number of [`take`]s so far, for [`restore_unless_taken_since`].
pub fn takes() -> u64 {
    *TAKES.lock()
}

/// [`restore`], unless a capture or paste saved the clipboard since `takes` was read: that
/// operation now looks after the clipboard. `true` when skipped.
pub fn restore_unless_taken_since(
    takes: u64,
    snapshot: &ClipboardSnapshot,
    owner: HWND,
    still_ours: impl FnOnce() -> bool,
) -> bool {
    let now = TAKES.lock();
    *now != takes || restore(snapshot, owner, still_ours)
}

/// Reads the formats accepted by `wanted` on a worker, within `deadline`. After a timeout
/// the worker may still hold the clipboard open; [`restore`] waits for it.
pub fn read(
    wanted: fn(u32) -> bool,
    deadline: Duration,
) -> Result<ClipboardSnapshot, SnapshotError> {
    let owner = access::owner_window();
    // SAFETY: IsHungAppWindow tolerates null/stale handles.
    if !owner.is_invalid() && unsafe { IsHungAppWindow(owner) }.as_bool() {
        return Err(SnapshotError::OwnerHung);
    }
    let (tx, rx) = mpsc::channel();
    let started = Instant::now();
    ACTIVE_READERS.fetch_add(1, Ordering::AcqRel);
    let spawned = std::thread::Builder::new()
        .name("clipboard-read".into())
        .spawn(move || {
            let result = read_on_this_thread(wanted, started, deadline);
            ACTIVE_READERS.fetch_sub(1, Ordering::AcqRel);
            // The receiver may be gone after a timeout; the result is then dropped.
            let _ = tx.send(result);
        });
    if spawned.is_err() {
        ACTIVE_READERS.fetch_sub(1, Ordering::AcqRel);
        return Err(SnapshotError::Busy);
    }
    rx.recv_timeout(deadline)
        .unwrap_or(Err(SnapshotError::TimedOut))
}

fn read_on_this_thread(
    wanted: fn(u32) -> bool,
    started: Instant,
    deadline: Duration,
) -> Result<ClipboardSnapshot, SnapshotError> {
    let open = access::open(None).ok_or(SnapshotError::Busy)?;
    let mut items = Vec::new();
    let mut total = 0;
    let mut format = 0;
    loop {
        // SAFETY: the clipboard is open on this thread.
        format = unsafe { EnumClipboardFormats(format) };
        if format == 0 {
            break;
        }
        if !wanted(format) {
            continue;
        }
        let bytes = access::read_format(&open, format, MAX_BYTES - total)
            .map_err(|_| SnapshotError::TooLarge)?;
        if started.elapsed() > deadline {
            return Err(SnapshotError::TimedOut);
        }
        if let Some(bytes) = bytes {
            total += bytes.len();
            items.push((format, bytes));
        }
    }
    Ok(ClipboardSnapshot { items })
}

/// Replaces the clipboard with `snapshot`, owned by `owner` and tagged as excluded from
/// clipboard history/cloud (the content was already there before we touched it).
/// `still_ours` is checked while the clipboard is open, right before it is emptied, so a
/// copy made by another app in the meantime is never overwritten.
pub fn restore(
    snapshot: &ClipboardSnapshot,
    owner: HWND,
    still_ours: impl FnOnce() -> bool,
) -> bool {
    // A reader that missed its deadline may still hold the clipboard open.
    if !wait_until(READERS_WAIT, || ACTIVE_READERS.load(Ordering::Acquire) == 0) {
        return false;
    }
    let Some(_open) = access::open(Some(owner)) else {
        return false;
    };
    if !still_ours() {
        return true;
    }
    // SAFETY: the clipboard is open on this thread with an owner window.
    if unsafe { EmptyClipboard() }.is_err() {
        return false;
    }
    let mut ok = true;
    for (format, bytes) in &snapshot.items {
        ok &= access::write_format(*format, bytes).is_ok();
    }
    access::write_exclusion_tags();
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_restore_leaves_the_clipboard_alone_after_a_newer_save() {
        let stale = takes().wrapping_sub(1);
        let restored = restore_unless_taken_since(
            stale,
            &ClipboardSnapshot::default(),
            HWND::default(),
            || panic!("the clipboard must not be opened"),
        );
        assert!(restored, "skipped counts as done");
    }
}
