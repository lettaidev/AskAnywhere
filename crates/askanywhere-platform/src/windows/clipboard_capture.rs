//! Reading the selection by sending Ctrl+C to the target app, then putting the user's
//! clipboard back.
//!
//! Rules that keep the user's clipboard safe:
//! - no snapshot, no Ctrl+C (`ClipboardUnsafe`);
//! - the clipboard did not change → nothing was copied, nothing to restore (this also keeps
//!   Excel's "marching ants" copy mode); a copy by the target that lands up to 2 s later
//!   is still undone, unless a newer capture or paste saved the clipboard first;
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
use crate::windows::clipboard_owner_window::ClipboardOwner;
use crate::windows::clipboard_snapshot::ClipboardSnapshot;
use crate::windows::target_window_info::{belongs_to_target, window_pid};
use crate::windows::{clipboard_owner_window, clipboard_snapshot, keyboard_input, wait_until};

const MODIFIER_RELEASE_WAIT: Duration = Duration::from_millis(300);
const COPY_WAIT: Duration = Duration::from_millis(400);
/// How long a copy that missed [`COPY_WAIT`] is still undone (see [`restore_late_copy`]).
const LATE_COPY_WATCH: Duration = Duration::from_secs(2);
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
        restore_late_copy(owner, snapshot, target.clone(), before);
        return CaptureResult::Empty;
    }
    if !copied_by_target(target) {
        tracing::info!("clipboard changed by another app during capture");
        return CaptureResult::Empty;
    }

    let copied = clipboard_snapshot::read(
        |format| {
            let ids = access::format_ids();
            format == UNICODE_TEXT
                || format == ids.vscode_editor_data
                || format == ids.chromium_custom_data
        },
        TEXT_READ_DEADLINE,
    )
    .ok();
    let text = copied
        .as_ref()
        .and_then(|copied| copied.format(UNICODE_TEXT).map(access::unicode_text));
    let empty_selection = copied.as_ref().is_some_and(copied_from_empty_selection);
    if !owner.restore(&snapshot, || copied_by_target(target)) {
        tracing::warn!("clipboard could not be restored after capture");
    }

    match text {
        Some(_) if empty_selection => {
            tracing::info!("editor copied the whole line for an empty selection");
            CaptureResult::Empty
        }
        Some(text) if !text.is_empty() => CaptureResult::Selected {
            text: SensitiveText::from(text),
            method: CaptureMethod::Clipboard,
        },
        _ => CaptureResult::Empty,
    }
}

/// Nothing was copied within [`COPY_WAIT`], but the target may still answer our Ctrl+C
/// (remote desktop and VM clients sync the copy back late; busy apps): if its copy lands
/// within [`LATE_COPY_WATCH`], the user's clipboard is put back. A capture or paste started
/// meanwhile has saved the clipboard itself, so the watch then leaves it alone.
fn restore_late_copy(
    owner: &'static ClipboardOwner,
    snapshot: ClipboardSnapshot,
    target: TargetWindow,
    before: u32,
) {
    // No other capture or paste runs before this one returns (the caller holds the work).
    let takes = clipboard_snapshot::takes();
    let spawned = std::thread::Builder::new()
        .name("clipboard-late-copy".into())
        .spawn(move || {
            if !wait_until(LATE_COPY_WATCH, || access::sequence() != before) {
                return;
            }
            if owner.restore_unless_taken_since(takes, &snapshot, || copied_by_target(&target)) {
                tracing::info!("late copy checked after capture");
            } else {
                tracing::warn!("clipboard could not be restored after a late copy");
            }
        });
    if spawned.is_err() {
        tracing::warn!("late copy watch not started");
    }
}

fn copied_by_target(target: &TargetWindow) -> bool {
    let owner = access::owner_window();
    owner.is_invalid() || belongs_to_target(window_pid(owner), target)
}

/// VS Code (and editors built on it) copy the whole line when nothing is selected and mark
/// that copy in their metadata; such a copy is no selection.
fn copied_from_empty_selection(copied: &ClipboardSnapshot) -> bool {
    let ids = access::format_ids();
    [ids.vscode_editor_data, ids.chromium_custom_data]
        .iter()
        .filter_map(|&format| copied.format(format))
        .any(has_empty_selection_marker)
}

/// The marker as JSON text, in UTF-8 (own format) or UTF-16 (Chromium's custom-data pickle).
fn has_empty_selection_marker(bytes: &[u8]) -> bool {
    const MARKER: &str = "\"isFromEmptySelection\":true";
    let utf16: Vec<u8> = MARKER.encode_utf16().flat_map(u16::to_le_bytes).collect();
    [MARKER.as_bytes(), &utf16[..]]
        .iter()
        .any(|needle| bytes.windows(needle.len()).any(|window| window == *needle))
}

#[cfg(test)]
mod tests {
    use super::has_empty_selection_marker;

    #[test]
    fn finds_the_empty_selection_marker_in_both_encodings() {
        let json = r#"{"version":1,"isFromEmptySelection":true,"mode":"rust"}"#;
        assert!(has_empty_selection_marker(json.as_bytes()));
        let utf16: Vec<u8> = json.encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert!(has_empty_selection_marker(&utf16));
        let selected = r#"{"version":1,"isFromEmptySelection":false}"#;
        assert!(!has_empty_selection_marker(selected.as_bytes()));
    }
}
