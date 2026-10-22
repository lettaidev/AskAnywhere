//! Low-level clipboard access shared by snapshot, capture and paste: opening with retries,
//! reading/writing raw `HGLOBAL` bytes, format ids and the "keep out of history" tags.

use std::sync::OnceLock;
use std::time::Duration;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, GetClipboardOwner, GetClipboardSequenceNumber, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GMEM_ZEROINIT, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT};
use windows::core::w;

const OPEN_ATTEMPTS: u32 = 10;
const OPEN_RETRY_EVERY: Duration = Duration::from_millis(20);

pub const UNICODE_TEXT: u32 = CF_UNICODETEXT.0 as u32;

/// Clipboard opened by this thread; closed on drop.
pub struct OpenClipboardGuard(());

impl Drop for OpenClipboardGuard {
    fn drop(&mut self) {
        // SAFETY: this thread opened the clipboard (guard only exists after success).
        let _ = unsafe { CloseClipboard() };
    }
}

/// Opens the clipboard, retrying while another app holds it (10 × 20 ms). `owner` becomes
/// the clipboard owner on `EmptyClipboard`; writes need one, reads do not.
pub fn open(owner: Option<HWND>) -> Option<OpenClipboardGuard> {
    for attempt in 0..OPEN_ATTEMPTS {
        // SAFETY: plain call; success is paired with CloseClipboard by the guard.
        if unsafe { OpenClipboard(owner) }.is_ok() {
            return Some(OpenClipboardGuard(()));
        }
        if attempt + 1 < OPEN_ATTEMPTS {
            std::thread::sleep(OPEN_RETRY_EVERY);
        }
    }
    None
}

/// The data of a format is larger than the caller's limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooLarge;

/// Copies the bytes of `format` (clipboard must be open) if they fit in `max_len`.
/// `Ok(None)` if the format is absent or not memory-based.
pub fn read_format(
    _open: &OpenClipboardGuard,
    format: u32,
    max_len: usize,
) -> Result<Option<Vec<u8>>, TooLarge> {
    // SAFETY: the clipboard is open on this thread; the handle is only used while locked.
    unsafe {
        let Ok(handle) = GetClipboardData(format) else {
            return Ok(None);
        };
        let global = HGLOBAL(handle.0);
        let len = GlobalSize(global);
        if len > max_len {
            return Err(TooLarge);
        }
        let ptr = GlobalLock(global);
        if ptr.is_null() {
            return Ok(None);
        }
        let bytes = std::slice::from_raw_parts(ptr.cast::<u8>(), len).to_vec();
        let _ = GlobalUnlock(global);
        Ok(Some(bytes))
    }
}

/// Puts `bytes` on the clipboard as `format`. The clipboard must be open with an owner and
/// emptied — or this runs inside that owner's `WM_RENDERFORMAT`.
pub fn write_format(format: u32, bytes: &[u8]) -> windows::core::Result<()> {
    // SAFETY: the allocation is filled while locked; on success the system owns it, on
    // failure it is freed here.
    unsafe {
        let global = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes.len().max(1))?;
        let ptr = GlobalLock(global);
        if ptr.is_null() {
            let _ = GlobalFree(Some(global));
            return Err(windows::core::Error::from_thread());
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast::<u8>(), bytes.len());
        let _ = GlobalUnlock(global);
        SetClipboardData(format, Some(HANDLE(global.0)))
            .map(drop)
            .inspect_err(|_| {
                let _ = GlobalFree(Some(global));
            })
    }
}

/// Marks the current clipboard content as ours-and-temporary: clipboard managers skip it,
/// and it never enters Win+V history or the cloud clipboard. Call after the data formats.
pub fn write_exclusion_tags() {
    let ids = format_ids();
    let zero = 0u32.to_ne_bytes();
    for (format, bytes) in [
        (ids.exclude_from_monitors, &zero),
        (ids.can_include_in_history, &zero),
        (ids.can_upload_to_cloud, &zero),
    ] {
        let _ = write_format(format, bytes);
    }
}

/// Formats saved and restored around a capture or paste. Others (app-private formats,
/// GDI handles) are dropped on restore; that degradation is documented.
pub fn is_whitelisted(format: u32) -> bool {
    let ids = format_ids();
    [CF_UNICODETEXT, CF_DIB, CF_DIBV5, CF_HDROP]
        .iter()
        .any(|cf| u32::from(cf.0) == format)
        || [ids.html, ids.rtf, ids.png].contains(&format)
}

pub fn sequence() -> u32 {
    // SAFETY: plain query.
    unsafe { GetClipboardSequenceNumber() }
}

/// Window currently owning the clipboard (null if none).
pub fn owner_window() -> HWND {
    // SAFETY: plain query.
    unsafe { GetClipboardOwner() }.unwrap_or_default()
}

pub struct FormatIds {
    pub html: u32,
    pub rtf: u32,
    pub png: u32,
    /// VS Code's own copy metadata, and Chromium's container for web-page custom formats
    /// (where Electron apps may put it instead).
    pub vscode_editor_data: u32,
    pub chromium_custom_data: u32,
    exclude_from_monitors: u32,
    can_include_in_history: u32,
    can_upload_to_cloud: u32,
}

pub fn format_ids() -> &'static FormatIds {
    static IDS: OnceLock<FormatIds> = OnceLock::new();
    // SAFETY: registering a format name is idempotent and has no other side effects.
    IDS.get_or_init(|| unsafe {
        FormatIds {
            html: RegisterClipboardFormatW(w!("HTML Format")),
            rtf: RegisterClipboardFormatW(w!("Rich Text Format")),
            png: RegisterClipboardFormatW(w!("PNG")),
            vscode_editor_data: RegisterClipboardFormatW(w!("vscode-editor-data")),
            chromium_custom_data: RegisterClipboardFormatW(w!(
                "Chromium Web Custom MIME Data Format"
            )),
            exclude_from_monitors: RegisterClipboardFormatW(w!(
                "ExcludeClipboardContentFromMonitorProcessing"
            )),
            can_include_in_history: RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")),
            can_upload_to_cloud: RegisterClipboardFormatW(w!("CanUploadToCloudClipboard")),
        }
    })
}

/// UTF-16LE + NUL, as `CF_UNICODETEXT` expects.
pub fn unicode_bytes(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// Decodes `CF_UNICODETEXT` bytes up to the first NUL.
pub fn unicode_text(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|&unit| unit != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::{unicode_bytes, unicode_text};

    #[test]
    fn unicode_text_round_trips_and_stops_at_nul() {
        let text = "Xin chào — 1\r\n2";
        assert_eq!(unicode_text(&unicode_bytes(text)), text);
        let mut padded = unicode_bytes("ab");
        padded.extend([0x63, 0, 0, 0]);
        assert_eq!(unicode_text(&padded), "ab");
    }
}
