/// Every app command must be listed here. Tauri then generates an `allow-<command>`
/// permission per command and denies any command not granted by the calling window's
/// capability file in `capabilities/` (one file per window label).
const APP_COMMANDS: &[&str] = &[
    "popup_frame_presented",
    "open_link",
    "app_info",
    "update_check",
    "update_install",
    "close_onboarding",
    "close_launch_screen",
    "session_view",
    "session_commands",
    "run_command",
    "send_prompt",
    "follow_up",
    "regenerate",
    "stop",
    "apply",
    "close_popup",
    "provider_status",
    "open_settings",
    "quit_app",
    "capture_screen_area",
    "model_pick_save",
    "providers_list",
    "provider_upsert",
    "provider_delete",
    "provider_set_default",
    "provider_test",
    "settings_reset",
    "ui_prefs",
    "settings_general",
    "setting_set",
    "hotkey_set",
    "commands_list",
    "command_save",
    "command_delete",
    "command_set_enabled",
    "commands_reorder",
    "commands_restore",
    "settings_export",
    "settings_import",
    "app_rules_list",
    "app_rule_save",
    "app_rule_reset",
    "running_apps_list",
    "privacy_view",
    "history_list",
    "history_entry",
    "history_copy",
    "history_delete",
    "history_clear",
];

fn main() {
    let mut windows = tauri_build::WindowsAttributes::new();
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // DLL side-loading hardening for loader-resolved imports (LOAD_LIBRARY_SEARCH_SYSTEM32).
        // The runtime half lives in `askanywhere_platform::windows::dll_hardening`.
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");

        // Embed the app manifest via the linker for *all* targets (bins and test harnesses);
        // tauri-build's resource-based manifest only reaches bins, so tests could not load.
        windows = tauri_build::WindowsAttributes::new_without_app_manifest();
        let manifest =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("windows-app-manifest.xml");
        println!("cargo:rerun-if-changed={}", manifest.display());
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());
        // Linker warnings become errors so manifest problems (e.g. LNK4078 duplicate
        // manifest section if a resource manifest sneaks back in) fail the build.
        println!("cargo:rustc-link-arg=/WX");
    }

    tauri_build::try_build(
        tauri_build::Attributes::new()
            .windows_attributes(windows)
            .app_manifest(tauri_build::AppManifest::new().commands(APP_COMMANDS)),
    )
    .expect("tauri-build failed");
}
