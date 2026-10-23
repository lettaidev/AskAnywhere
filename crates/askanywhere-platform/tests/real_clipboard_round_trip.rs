//! Tests against the real Windows clipboard. Ignored by default because they replace the
//! user's clipboard for a moment (it is saved first and restored at the end). Run with:
//! `cargo test -p askanywhere-platform --test real_clipboard_round_trip -- --ignored --test-threads=1`
#![cfg(windows)]

use std::time::Duration;

use askanywhere_platform::platform_types::WindowHandle;
use askanywhere_platform::target_window::TargetWindow;
use askanywhere_platform::windows::clipboard_access::{self as access, UNICODE_TEXT};
use askanywhere_platform::windows::clipboard_owner_window::{self, PayloadRead};
use askanywhere_platform::windows::{clipboard_html_format, clipboard_snapshot};

const CF_DIB: u32 = 8;
const CF_HDROP: u32 = 15;

/// 2×2 32-bit bottom-up DIB: BITMAPINFOHEADER + pixels.
fn tiny_dib() -> Vec<u8> {
    let mut bytes = Vec::new();
    for field in [40u32, 2, 2] {
        bytes.extend(field.to_le_bytes());
    }
    bytes.extend(1u16.to_le_bytes()); // planes
    bytes.extend(32u16.to_le_bytes()); // bits per pixel
    for field in [0u32, 16, 0, 0, 0, 0] {
        bytes.extend(field.to_le_bytes()); // BI_RGB, image size, ppm x/y, colours
    }
    bytes.extend((0u8..16).map(|b| b.wrapping_mul(17)));
    bytes
}

/// DROPFILES header (wide) + one path + list terminator.
fn hdrop_one_file() -> Vec<u8> {
    let mut bytes = Vec::new();
    for field in [20u32, 0, 0, 0, 1] {
        bytes.extend(field.to_le_bytes()); // pFiles, pt.x, pt.y, fNC, fWide
    }
    for unit in r"C:\Windows\notepad.exe".encode_utf16().chain([0, 0]) {
        bytes.extend(unit.to_le_bytes());
    }
    bytes
}

/// A target identified only by its process; the window fields are unused here.
fn target(pid: u32) -> TargetWindow {
    TargetWindow {
        hwnd: WindowHandle::from_raw(0),
        pid,
        process_start: 0,
        content_pid: pid,
        exe_name: String::new(),
        app_name: String::new(),
        is_terminal: false,
        focus: None,
        elevated: false,
        password_edit: false,
    }
}

fn with_user_clipboard_saved(test: impl FnOnce()) {
    let owner = clipboard_owner_window::get().expect("owner window");
    let original = clipboard_snapshot::take().expect("save user clipboard");
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(test));
    assert!(
        owner.restore(&original, || true),
        "user clipboard not restored"
    );
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

#[test]
#[ignore = "touches the real clipboard"]
fn snapshot_restore_is_byte_identical_for_whitelisted_formats() {
    with_user_clipboard_saved(|| {
        let owner = clipboard_owner_window::get().unwrap();
        let formats = vec![
            (
                access::format_ids().html,
                clipboard_html_format::cf_html("<b>Xin chào</b>"),
            ),
            (UNICODE_TEXT, access::unicode_bytes("Xin chào — round trip")),
            (CF_DIB, tiny_dib()),
            (CF_HDROP, hdrop_one_file()),
        ];
        assert!(owner.offer(formats, &target(u32::MAX)));

        let before = clipboard_snapshot::take().expect("snapshot");
        for format in [access::format_ids().html, UNICODE_TEXT, CF_DIB, CF_HDROP] {
            assert!(before.format(format).is_some(), "format {format} missing");
        }
        assert!(owner.restore_over_payload(&before));
        let after = clipboard_snapshot::take().expect("snapshot after restore");
        assert_eq!(before, after);
    });
}

#[test]
#[ignore = "touches the real clipboard"]
fn payload_read_by_target_is_reported_and_others_are_not() {
    with_user_clipboard_saved(|| {
        let owner = clipboard_owner_window::get().unwrap();
        let text = access::unicode_bytes("payload");

        // A reader that is not the target (here: no reader window at all) does not count.
        assert!(owner.offer(
            vec![(UNICODE_TEXT, text.clone())],
            &target(std::process::id())
        ));
        let read =
            clipboard_snapshot::read(|f| f == UNICODE_TEXT, Duration::from_millis(500)).unwrap();
        assert_eq!(read.format(UNICODE_TEXT), Some(text.as_slice()));
        assert_eq!(
            owner.wait_for_target_read(Duration::from_millis(100)),
            PayloadRead::TimedOut
        );

        // This process opening the clipboard through its own window counts as the target.
        assert!(owner.offer(
            vec![(UNICODE_TEXT, text.clone())],
            &target(std::process::id())
        ));
        {
            let open = access::open(Some(owner.hwnd())).unwrap();
            assert_eq!(
                access::read_format(&open, UNICODE_TEXT, usize::MAX),
                Ok(Some(text))
            );
        }
        assert_eq!(
            owner.wait_for_target_read(Duration::from_millis(100)),
            PayloadRead::ByTarget
        );
        assert!(owner.still_owner());
    });
}
