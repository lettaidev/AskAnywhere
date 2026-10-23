// Release builds run without a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Must run before anything loads a DLL. Fail closed: SetDefaultDllDirectories exists on
    // every supported Windows build, so an error here means a tampered or broken environment.
    #[cfg(windows)]
    askanywhere_platform::windows::dll_hardening::harden_dll_search_order()
        .expect("DLL search-order hardening failed");

    // The uninstaller's cleanup run: no window, no single-instance check, no logging.
    if let Some(code) = askanywhere_lib::uninstall_cleanup(std::env::args_os().nth(1)) {
        std::process::exit(code);
    }

    askanywhere_lib::run();
}
