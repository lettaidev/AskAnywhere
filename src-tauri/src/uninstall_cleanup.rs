//! `askanywhere.exe --uninstall-cleanup`: run by the uninstaller when the user ticks "delete
//! app data" (never during an update). The uninstaller itself deletes the app data folders
//! (settings, history, logs, WebView2 data) and the startup entry; this removes what lives
//! elsewhere: the API keys in Credential Manager and the crash-report exclusion.

use askanywhere_core::providers::API_KEY_PREFIX;
use askanywhere_platform::windows::{credential_store, error_reporting};

/// The command-line flag (first argument).
pub const FLAG: &str = "--uninstall-cleanup";

/// Removes our keys and settings outside the data folders; returns the process exit code
/// (0: everything removed).
pub fn run() -> i32 {
    let keys = credential_store::delete_all(API_KEY_PREFIX).is_ok();
    let reporting = error_reporting::remove_exclusion().is_ok();
    if keys && reporting { 0 } else { 1 }
}
