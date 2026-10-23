//! Windows Error Reporting opt-out. A crash report of this process would carry a memory dump
//! with the user's selected text, answers and possibly an API key, queued under
//! `%LOCALAPPDATA%\Microsoft\Windows\WER` and maybe uploaded. Excluding our exe (per user, no
//! admin) stops WER from collecting it; uninstall removes the exclusion again.

use std::io;

use windows::Win32::System::ErrorReporting::{
    WerAddExcludedApplication, WerRemoveExcludedApplication,
};
use windows::core::HSTRING;

/// File name of the running exe ("askanywhere.exe"): WER matches exclusions by name.
fn exe_name() -> io::Result<HSTRING> {
    let exe = std::env::current_exe()?;
    let name = exe
        .file_name()
        .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
    Ok(HSTRING::from(name))
}

/// Excludes this exe from WER for the current user (idempotent; called at every start).
pub fn exclude_this_app() -> io::Result<()> {
    let name = exe_name()?;
    // SAFETY: `name` is NUL-terminated and outlives the call.
    unsafe { WerAddExcludedApplication(&name, false) }.map_err(io::Error::from)
}

/// Undoes [`exclude_this_app`] (uninstall).
pub fn remove_exclusion() -> io::Result<()> {
    let name = exe_name()?;
    // SAFETY: as above.
    unsafe { WerRemoveExcludedApplication(&name, false) }.map_err(io::Error::from)
}
