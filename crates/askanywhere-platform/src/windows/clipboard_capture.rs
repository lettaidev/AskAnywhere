//! Reading the selection by sending Ctrl+C to the target app, then putting the user's
//! clipboard back.
//!
//! Rules that keep the user's clipboard safe:
//! - no snapshot, no Ctrl+C (`ClipboardUnsafe`);
//! - the clipboard did not change → nothing was copied, nothing to restore (this also keeps
//!   Excel's "marching ants" copy mode);
//! - it changed but clearly by another app → `Empty`, and we leave that app's data alone;
//! - restore only while the copy is still the target's (checked with the clipboard open;
//!   the user cannot copy in the meantime: the key guard swallows their keys).
//!
//! "The target's copy": owned by the target, its Store-app content process or a helper
//! process below it, or by no window at all (apps that copy with `OpenClipboard(NULL)`;
//! nothing but our Ctrl+C can have caused that change).

use std::time::Duration;

use askanywhere_core::SensitiveText;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_SHIFT};

use crate::capture::{CaptureMethod, CaptureResult, UnsupportedReason};
use crate::target_window::TargetWindow;
use crate::windows::clipboard_access::{self as access, UNICODE_TEXT};
use crate::windows::target_window_info::{belongs_to_target, window_pid};
use crate::windows::{clipboard_owner_window, clipboard_snapshot, keyboard_input, wait_until};

const MODIFIER_RELEASE_WAIT: Duration = Duration::from_millis(300);
const COPY_WAIT: Duration = Duration::from_millis(400);
/// The snapshot is already safe, so the copied text may take longer to render (Excel).
const TEXT_READ_DEADLINE: Duration = Duration::from_millis(1000);

pub fn capture(target: &TargetWindow, ctrl_shift: bool) -> CaptureResult {
    let unsafe_clipboard = CaptureResult::Unsupported(UnsupportedReason::ClipboardUnsafe);
    let Some(owner) = clipboard_owner_window::get() else {
        return unsafe_clipboard;
    };
    if !keyboard_input::wait_modifiers_released(MODIFIER_RELEASE_WAIT)
        && !keyboard_input::release_held_modifiers()
    {
        tracing::warn!("held modifiers could not be released before copying");
    }
    let snapshot = match clipboard_snapshot::take() {
        Ok(snapshot) => snapshot,
        Err(error) => {
            tracing::info!(?error, "clipboard not saved; capture skipped");
            return unsafe_clipboard;
        }
    };

    let before = access::sequence();
    let modifiers = if ctrl_shift {
        &[VK_CONTROL, VK_SHIFT][..]
    } else {
        &[VK_CONTROL][..]
    };
    if !keyboard_input::send(&keyboard_input::chord(
        modifiers,
        keyboard_input::letter(b'C'),
    )) {
        tracing::info!("copy keystroke blocked");
        return CaptureResult::Empty;
    }
    if !wait_until(COPY_WAIT, || access::sequence() != before) {
        return CaptureResult::Empty;
    }
    if !copied_by_target(target) {
        tracing::info!("clipboard changed by another app during capture");
        return CaptureResult::Empty;
    }

    let text = clipboard_snapshot::read(|format| format == UNICODE_TEXT, TEXT_READ_DEADLINE)
        .ok()
        .and_then(|copied| copied.format(UNICODE_TEXT).map(access::unicode_text));
    if !owner.restore(&snapshot, || copied_by_target(target)) {
        tracing::warn!("clipboard could not be restored after capture");
    }

    match text {
        Some(text) if !text.is_empty() => CaptureResult::Selected {
            text: SensitiveText::from(text),
            method: CaptureMethod::Clipboard,
        },
        _ => CaptureResult::Empty,
    }
}

fn copied_by_target(target: &TargetWindow) -> bool {
    let owner = access::owner_window();
    owner.is_invalid() || belongs_to_target(window_pid(owner), target)
}
