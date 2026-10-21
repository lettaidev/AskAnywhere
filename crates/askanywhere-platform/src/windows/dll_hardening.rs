//! DLL search-order hardening against side-loading (e.g. a planted `version.dll` next to
//! the installer or in the working directory).
//!
//! Runtime half: restrict `LoadLibrary` lookups to System32 + the app directory.
//! Link-time half (`/DEPENDENTLOADFLAG:0x800`, set in `src-tauri/build.rs`) covers the
//! static imports resolved by the loader before `main` runs.

use windows::Win32::System::LibraryLoader::{
    LOAD_LIBRARY_SEARCH_APPLICATION_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
};

/// Must be the first call in `main`, before any delay-loaded DLL is touched.
pub fn harden_dll_search_order() -> windows::core::Result<()> {
    // SAFETY: plain Win32 call with constant flags; no pointers involved.
    unsafe {
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_APPLICATION_DIR)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn hardening_call_succeeds() {
        super::harden_dll_search_order().expect("SetDefaultDllDirectories failed");
    }
}
