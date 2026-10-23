//! Whether Windows keeps what is copied: clipboard history (Win+V) and cloud sync to the
//! user's other devices. When on, the target app's own Ctrl+C during a clipboard capture is
//! kept there like any copy (our own payload and restores are tagged to stay out), so the
//! user is asked once before that path is used.

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW,
};
use windows::core::{PCWSTR, w};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ClipboardHistory {
    /// Win+V history keeps copied text.
    pub history: bool,
    /// Copied text is synced to the user's other devices.
    pub cloud_sync: bool,
}

impl ClipboardHistory {
    pub fn keeps_copies(self) -> bool {
        self.history || self.cloud_sync
    }
}

/// Current settings (user choice, limited by group policy). Off when unreadable: Windows
/// ships both off.
pub fn read() -> ClipboardHistory {
    let user = w!("Software\\Microsoft\\Clipboard");
    let policy = w!("SOFTWARE\\Policies\\Microsoft\\Windows\\System");
    let allowed = |value| dword(HKEY_LOCAL_MACHINE, policy, value) != Some(0);
    let on = |value| dword(HKEY_CURRENT_USER, user, value) == Some(1);
    ClipboardHistory {
        history: allowed(w!("AllowClipboardHistory")) && on(w!("EnableClipboardHistory")),
        cloud_sync: allowed(w!("AllowCrossDeviceClipboard")) && on(w!("EnableCloudClipboard")),
    }
}

fn dword(root: HKEY, key: PCWSTR, value: PCWSTR) -> Option<u32> {
    let mut data = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: `data` holds `size` bytes; RRF_RT_REG_DWORD makes the call write a DWORD only.
    let status = unsafe {
        RegGetValueW(
            root,
            key,
            value,
            RRF_RT_REG_DWORD,
            None,
            Some(std::ptr::from_mut(&mut data).cast()),
            Some(&mut size),
        )
    };
    (status == ERROR_SUCCESS).then_some(data)
}

#[cfg(test)]
mod tests {
    use super::{ClipboardHistory, read};

    #[test]
    fn reading_never_fails() {
        let settings = read();
        assert_eq!(
            settings.keeps_copies(),
            settings.history || settings.cloud_sync
        );
        assert!(!ClipboardHistory::default().keeps_copies());
    }
}
