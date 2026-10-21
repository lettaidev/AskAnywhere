// Release builds run without a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Must run before anything loads a DLL. Fail closed: SetDefaultDllDirectories exists on
    // every supported Windows build, so an error here means a tampered or broken environment.
    #[cfg(windows)]
    askanywhere_platform::windows::dll_hardening::harden_dll_search_order()
        .expect("DLL search-order hardening failed");

    askanywhere_lib::run();
}
