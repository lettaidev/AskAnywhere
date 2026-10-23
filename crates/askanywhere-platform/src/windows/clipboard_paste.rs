//! Pasting a result into the target app through the clipboard, then restoring the user's
//! clipboard.
//!
//! Two stages, so a failure before anything changed leaves the popup (and its result) up:
//! 1. [`prepare`] while the popup is still visible: target identity + clipboard snapshot.
//! 2. [`paste`] after the popup hid and handed the foreground back: keys up → offer the
//!    payload (delayed rendering) → verify foreground/focus → insert below: line-break batch,
//!    settle, verify again → Ctrl+V batch → wait until the target read it (+150 ms grace,
//!    3 s ceiling) → restore if we still own the clipboard.

use std::time::Duration;

use askanywhere_core::SensitiveText;
use windows::Win32::System::DataExchange::{EmptyClipboard, GetOpenClipboardWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, VK_CONTROL, VK_MENU, VK_RETURN, VK_RIGHT, VK_SHIFT,
};

use crate::paste::{NewlineKey, PasteMode, PasteOutcome, PastePayload};
use crate::target_window::TargetWindow;
use crate::windows::clipboard_access::{self as access, UNICODE_TEXT};
use crate::windows::clipboard_owner_window::{self, ClipboardOwner, PayloadRead};
use crate::windows::clipboard_snapshot::{self, ClipboardSnapshot};
use crate::windows::target_window_info::{is_in_front, is_still_same};
use crate::windows::{clipboard_html_format, keyboard_input, wait_until};

const KEYS_UP_WAIT: Duration = Duration::from_millis(500);
const FRONT_WAIT: Duration = Duration::from_millis(300);
const READ_GRACE: Duration = Duration::from_millis(150);
const READ_CEILING: Duration = Duration::from_secs(3);
/// Clipboard watchers (e.g. Remote Desktop/WSLg's `msrdc.exe`) read new content at once;
/// a Ctrl+V landing while one holds the clipboard open makes the target's paste fail
/// silently. Give them this long to start, then wait until the clipboard is free.
const WATCHERS_SETTLE: Duration = Duration::from_millis(100);
const WATCHERS_MAX_WAIT: Duration = Duration::from_millis(300);
/// Insert below: time for the target to finish the line break before Ctrl+V. Windows 11
/// Notepad needs about 30 ms.
const NEWLINE_SETTLE: Duration = Duration::from_millis(100);

/// Checks that need nothing changed yet. On error the clipboard was not touched.
pub fn prepare(target: &TargetWindow) -> Result<ClipboardSnapshot, PasteOutcome> {
    if !is_still_same(target) {
        return Err(PasteOutcome::TargetUnavailable);
    }
    // Terminals run commands on Enter or multi-line paste: results there are Copy-only.
    if target.elevated || target.is_terminal {
        return Err(PasteOutcome::RefusedUnsafe);
    }
    if clipboard_owner_window::get().is_none() {
        return Err(PasteOutcome::ClipboardBusy);
    }
    clipboard_snapshot::take().map_err(|error| {
        tracing::info!(?error, "clipboard not saved; paste skipped");
        PasteOutcome::ClipboardBusy
    })
}

/// Pastes `payload` into `target`, which the caller has just handed the foreground back to.
pub fn paste(
    target: &TargetWindow,
    payload: &PastePayload,
    mode: PasteMode,
    snapshot: &ClipboardSnapshot,
) -> PasteOutcome {
    let Some(owner) = clipboard_owner_window::get() else {
        return PasteOutcome::ClipboardBusy;
    };
    if !keyboard_input::wait_all_keys_up(KEYS_UP_WAIT) {
        return PasteOutcome::RefusedUnsafe;
    }
    // The target restores its focused child only when it handles the activation, which
    // happens asynchronously after the handoff.
    if !wait_until(FRONT_WAIT, || is_in_front(target)) {
        return PasteOutcome::TargetChanged;
    }
    if !owner.offer(payload_formats(payload), target) {
        restore(owner, snapshot);
        return PasteOutcome::ClipboardBusy;
    }
    std::thread::sleep(WATCHERS_SETTLE);
    if !wait_until(WATCHERS_MAX_WAIT, clipboard_is_free) {
        tracing::info!("clipboard still held by another app; pasting anyway");
    }
    // Re-check right before sending: keys must never go to another window.
    if !is_in_front(target) {
        restore(owner, snapshot);
        return PasteOutcome::TargetChanged;
    }
    // Insert below: the line break is its own batch. Apps that handle Enter slowly (Windows
    // 11 Notepad) see Ctrl as already released when a Ctrl+V right behind it reaches them,
    // and type a plain "v" instead of pasting.
    let newline = newline_keys(mode);
    if let Some(keys) = &newline {
        if !keyboard_input::send(keys) {
            restore(owner, snapshot);
            return PasteOutcome::RefusedUnsafe;
        }
        std::thread::sleep(NEWLINE_SETTLE);
        // Enter may have closed a dialog or moved focus to another control.
        if !is_in_front(target) {
            restore(owner, snapshot);
            return PasteOutcome::LineBreakOnly;
        }
    }
    if !keyboard_input::send(&paste_keys()) {
        restore(owner, snapshot);
        return if newline.is_some() {
            PasteOutcome::LineBreakOnly
        } else {
            PasteOutcome::RefusedUnsafe
        };
    }
    let outcome = if is_in_front(target) {
        PasteOutcome::Pasted
    } else {
        PasteOutcome::FocusMovedAfterSend
    };
    match owner.wait_for_target_read(READ_CEILING) {
        PayloadRead::ByTarget => std::thread::sleep(READ_GRACE),
        PayloadRead::TimedOut => tracing::info!("paste payload not read by target in time"),
        PayloadRead::Lost => return outcome,
    }
    restore(owner, snapshot);
    outcome
}

/// Puts `text` on the clipboard as an ordinary copy the user asked for: no restore, kept
/// after AskAnywhere exits, and clipboard history applies as for any copy.
pub fn copy(text: &SensitiveText) -> bool {
    let Some(owner) = clipboard_owner_window::get() else {
        return false;
    };
    let Some(_open) = access::open(Some(owner.hwnd())) else {
        return false;
    };
    // SAFETY: the clipboard is open on this thread with our window as owner. Emptying it
    // also ends any payload we were still offering (WM_DESTROYCLIPBOARD to our owner).
    if unsafe { EmptyClipboard() }.is_err() {
        return false;
    }
    access::write_format(UNICODE_TEXT, &access::unicode_bytes(text.expose())).is_ok()
}

/// No app has the clipboard open right now.
fn clipboard_is_free() -> bool {
    // SAFETY: plain query; null when nobody (or a window-less reader) has it open.
    unsafe { GetOpenClipboardWindow() }
        .unwrap_or_default()
        .is_invalid()
}

fn restore(owner: &ClipboardOwner, snapshot: &ClipboardSnapshot) {
    if !owner.restore_over_payload(snapshot) {
        tracing::warn!("clipboard could not be restored after paste");
    }
}

/// HTML first: apps treat earlier formats as preferred.
fn payload_formats(payload: &PastePayload) -> Vec<(u32, Vec<u8>)> {
    let mut formats = Vec::with_capacity(2);
    if let Some(html) = &payload.html {
        formats.push((
            access::format_ids().html,
            clipboard_html_format::cf_html(html.expose()),
        ));
    }
    formats.push((UNICODE_TEXT, access::unicode_bytes(payload.plain.expose())));
    formats
}

/// Insert below only: move to the end of the selection, then start a new line.
fn newline_keys(mode: PasteMode) -> Option<Vec<INPUT>> {
    let PasteMode::InsertBelow { newline } = mode else {
        return None;
    };
    let modifiers = match newline {
        NewlineKey::Enter => &[][..],
        NewlineKey::ShiftEnter => &[VK_SHIFT][..],
        NewlineKey::AltEnter => &[VK_MENU][..],
    };
    let mut keys = keyboard_input::chord(&[], VK_RIGHT);
    keys.extend(keyboard_input::chord(modifiers, VK_RETURN));
    Some(keys)
}

fn paste_keys() -> Vec<INPUT> {
    keyboard_input::chord(&[VK_CONTROL], keyboard_input::letter(b'V'))
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, KEYEVENTF_KEYUP, VK_CONTROL, VK_MENU, VK_RETURN, VK_RIGHT, VK_SHIFT,
    };

    use super::{newline_keys, paste_keys};
    use crate::paste::{NewlineKey, PasteMode};

    /// (virtual key, is key-up) per injected event.
    fn events(inputs: &[INPUT]) -> Vec<(u16, bool)> {
        inputs
            .iter()
            // SAFETY: these helpers only build keyboard inputs, so `ki` is the live variant.
            .map(|input| unsafe {
                let ki = input.Anonymous.ki;
                (ki.wVk.0, ki.dwFlags.0 & KEYEVENTF_KEYUP.0 != 0)
            })
            .collect()
    }

    const V: u16 = b'V' as u16;

    #[test]
    fn paste_is_a_single_ctrl_v() {
        let ctrl = VK_CONTROL.0;
        assert_eq!(
            events(&paste_keys()),
            [(ctrl, false), (V, false), (V, true), (ctrl, true)]
        );
    }

    #[test]
    fn replace_sends_no_newline() {
        assert!(newline_keys(PasteMode::Replace).is_none());
    }

    #[test]
    fn insert_below_moves_right_then_starts_a_new_line() {
        let (alt, enter, right) = (VK_MENU.0, VK_RETURN.0, VK_RIGHT.0);
        let mode = PasteMode::InsertBelow {
            newline: NewlineKey::AltEnter,
        };
        assert_eq!(
            events(&newline_keys(mode).unwrap()),
            [
                (right, false),
                (right, true),
                (alt, false),
                (enter, false),
                (enter, true),
                (alt, true),
            ]
        );
    }

    /// Ctrl+V right behind Enter in one batch types "v" in Windows 11 Notepad; the paste
    /// must go out in a later batch.
    #[test]
    fn insert_below_newline_batch_never_carries_the_paste() {
        for newline in [
            NewlineKey::Enter,
            NewlineKey::ShiftEnter,
            NewlineKey::AltEnter,
        ] {
            let keys = events(&newline_keys(PasteMode::InsertBelow { newline }).unwrap());
            assert!(
                keys.iter().all(|&(vk, _)| vk != V && vk != VK_CONTROL.0),
                "{newline:?}"
            );
            let shift = keys.iter().any(|&(vk, _)| vk == VK_SHIFT.0);
            assert_eq!(shift, newline == NewlineKey::ShiftEnter);
        }
    }
}
