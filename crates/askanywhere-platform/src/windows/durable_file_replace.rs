//! Swapping in a fully written file so the change survives a crash or power loss:
//! `MoveFileExW` with write-through, retried while antivirus or the search indexer briefly
//! holds the destination open.

use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::time::Duration;

use windows::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION,
};
use windows::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};
use windows::core::PCWSTR;

const ATTEMPTS: u32 = 10;
const RETRY_DELAY: Duration = Duration::from_millis(50);

/// Replaces `destination` with `source` (same volume). Matches
/// `askanywhere_core::settings::ReplaceFile`.
pub fn replace(source: &Path, destination: &Path) -> io::Result<()> {
    let source = wide(source);
    let destination = wide(destination);
    let mut attempt = 1;
    loop {
        // SAFETY: both buffers are NUL-terminated UTF-16 paths that outlive the call.
        let moved = unsafe {
            MoveFileExW(
                PCWSTR(source.as_ptr()),
                PCWSTR(destination.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        match moved {
            Ok(()) => return Ok(()),
            Err(e) if attempt < ATTEMPTS && is_transient(&e) => {
                attempt += 1;
                std::thread::sleep(RETRY_DELAY);
            }
            Err(e) => return Err(e.into()),
        }
    }
}

fn is_transient(error: &windows::core::Error) -> bool {
    [
        ERROR_SHARING_VIOLATION,
        ERROR_ACCESS_DENIED,
        ERROR_LOCK_VIOLATION,
    ]
    .iter()
    .any(|code| error.code() == code.to_hresult())
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

#[cfg(test)]
mod tests {
    use super::replace;

    #[test]
    fn replaces_existing_file() {
        let dir = std::env::temp_dir().join(format!("askanywhere-replace-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (source, destination) = (dir.join("new.tmp"), dir.join("settings.json"));
        std::fs::write(&destination, "old").unwrap();
        std::fs::write(&source, "new").unwrap();
        replace(&source, &destination).unwrap();
        assert_eq!(std::fs::read_to_string(&destination).unwrap(), "new");
        assert!(!source.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
