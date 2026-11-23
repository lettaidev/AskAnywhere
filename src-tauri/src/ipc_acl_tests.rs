//! IPC permission tests: each window may call only the commands its capability grants.

use super::configure;
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;
use tauri::{App, Manager, WebviewUrl, WebviewWindowBuilder};

/// Commands that carry user/AI text or act on the target app or provider setup.
const POPUP_ONLY: &[&str] = &[
    "session_view",
    "run_command",
    "send_prompt",
    "follow_up",
    "regenerate",
    "stop",
    "apply",
    "close_popup",
    "provider_status",
    "open_settings",
    "capture_screen_area",
    "model_pick_save",
];

/// Commands that change providers, keys, preferences, the hotkey or the command list, and
/// export/import: settings window only.
const SETTINGS_ONLY: &[&str] = &[
    "providers_list",
    "provider_upsert",
    "provider_delete",
    "provider_set_default",
    "provider_test",
    "settings_reset",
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
    "app_info",
    "update_check",
    "update_install",
];

/// Saved answers (user and AI text): history window only.
const HISTORY_ONLY: &[&str] = &[
    "history_list",
    "history_entry",
    "history_copy",
    "history_delete",
];

/// Provider setup and the hotkey text: the settings window and the first-run guide.
const ONBOARDING_TOO: &[&str] = &[
    "providers_list",
    "provider_upsert",
    "provider_test",
    "settings_general",
];

/// Closing the guide: the guide only.
const ONBOARDING_ONLY: &[&str] = &["close_onboarding"];

/// Closing the launch screen: the launch screen only.
const LAUNCH_ONLY: &[&str] = &["close_launch_screen"];

/// Opening a web page (checked http(s) URL): the popup (answer links) and the first-run
/// guide (key sign-up page).
const OPEN_LINK: &str = "open_link";

/// Language and theme: every app window.
const SHARED: &[&str] = &["ui_prefs"];

fn app() -> App<MockRuntime> {
    configure(mock_builder(), std::time::Instant::now())
        .build(tauri::generate_context!(test = true))
        .expect("failed to build mock app")
}

fn invoke(app: &App<MockRuntime>, label: &str, cmd: &str) -> Result<(), serde_json::Value> {
    let webview = match app.get_webview_window(label) {
        Some(w) => w,
        None => WebviewWindowBuilder::new(app, label, WebviewUrl::default())
            .build()
            .unwrap(),
    };
    get_ipc_response(
        &webview,
        InvokeRequest {
            cmd: cmd.into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: "http://tauri.localhost".parse().unwrap(),
            body: tauri::ipc::InvokeBody::default(),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .map(|_| ())
}

fn denied(result: Result<(), serde_json::Value>) -> bool {
    result.is_err_and(|e| e.to_string().contains("not allowed"))
}

#[test]
fn popup_may_invoke_its_commands() {
    let app = app();
    assert!(invoke(&app, "popup", "session_view").is_ok());
    assert!(invoke(&app, "popup", "session_commands").is_ok());
    for cmd in POPUP_ONLY {
        // Allowed by the ACL; commands with arguments then refuse the empty body.
        assert!(!denied(invoke(&app, "popup", cmd)), "{cmd} denied by ACL");
    }
}

#[test]
fn other_windows_cannot_invoke_popup_commands() {
    let app = app();
    for cmd in POPUP_ONLY {
        assert!(denied(invoke(&app, "settings", cmd)), "{cmd} not denied");
        assert!(denied(invoke(&app, "other", cmd)), "{cmd} not denied");
    }
}

#[test]
fn only_the_settings_window_may_change_providers() {
    let app = app();
    for cmd in SETTINGS_ONLY {
        assert!(
            !denied(invoke(&app, "settings", cmd)),
            "{cmd} denied by ACL"
        );
        assert!(
            denied(invoke(&app, "popup", cmd)),
            "{cmd} not denied for popup"
        );
        assert!(denied(invoke(&app, "other", cmd)), "{cmd} not denied");
    }
}

#[test]
fn the_first_run_guide_may_only_set_up_a_provider() {
    let app = app();
    for cmd in ONBOARDING_TOO {
        assert!(
            !denied(invoke(&app, "onboarding", cmd)),
            "{cmd} denied by ACL"
        );
    }
    for cmd in ONBOARDING_ONLY {
        assert!(
            !denied(invoke(&app, "onboarding", cmd)),
            "{cmd} denied by ACL"
        );
        for other in ["popup", "settings", "history", "other"] {
            assert!(
                denied(invoke(&app, other, cmd)),
                "{cmd} not denied for {other}"
            );
        }
    }
    // Only the app's own command closes it: never another window by label.
    assert!(denied(invoke(&app, "onboarding", "plugin:window|close")));
    assert!(
        !denied(invoke(&app, "popup", OPEN_LINK)),
        "open_link denied for popup"
    );
    for window in ["settings", "history", "onboarding", "other"] {
        assert!(
            denied(invoke(&app, window, OPEN_LINK)),
            "open_link allowed for {window}"
        );
    }
    let refused = SETTINGS_ONLY
        .iter()
        .chain(POPUP_ONLY)
        .chain(HISTORY_ONLY)
        .chain(&["history_clear"])
        .filter(|cmd| !ONBOARDING_TOO.contains(cmd));
    for cmd in refused {
        assert!(
            denied(invoke(&app, "onboarding", cmd)),
            "{cmd} not denied for onboarding"
        );
    }
}

#[test]
fn only_the_history_window_may_read_saved_answers() {
    let app = app();
    for cmd in HISTORY_ONLY {
        assert!(!denied(invoke(&app, "history", cmd)), "{cmd} denied by ACL");
        for other in ["popup", "settings", "onboarding", "other"] {
            assert!(
                denied(invoke(&app, other, cmd)),
                "{cmd} not denied for {other}"
            );
        }
    }
    // Clearing removes text without showing it: Privacy may do it too.
    for window in ["history", "settings"] {
        assert!(
            !denied(invoke(&app, window, "history_clear")),
            "clear denied for {window}"
        );
    }
    for window in ["popup", "onboarding", "other"] {
        assert!(
            denied(invoke(&app, window, "history_clear")),
            "clear allowed for {window}"
        );
    }
    for cmd in SETTINGS_ONLY.iter().chain(POPUP_ONLY) {
        assert!(
            denied(invoke(&app, "history", cmd)),
            "{cmd} not denied for history"
        );
    }
}

#[test]
fn app_windows_may_read_interface_preferences() {
    let app = app();
    for cmd in SHARED {
        for window in ["popup", "settings", "history", "onboarding"] {
            assert!(
                invoke(&app, window, cmd).is_ok(),
                "{cmd} refused for {window}"
            );
        }
        assert!(denied(invoke(&app, "other", cmd)), "{cmd} not denied");
    }
}

#[test]
fn the_launch_screen_may_only_close_itself() {
    let app = app();
    for cmd in LAUNCH_ONLY {
        assert!(!denied(invoke(&app, "launch", cmd)), "{cmd} denied by ACL");
        for other in ["popup", "settings", "history", "onboarding", "other"] {
            assert!(
                denied(invoke(&app, other, cmd)),
                "{cmd} not denied for {other}"
            );
        }
    }
    let refused = POPUP_ONLY
        .iter()
        .chain(SETTINGS_ONLY)
        .chain(HISTORY_ONLY)
        .chain(ONBOARDING_ONLY)
        .chain(SHARED)
        .chain(&[
            "history_clear",
            "quit_app",
            OPEN_LINK,
            "plugin:window|close",
            "plugin:window|start_dragging",
            "plugin:event|listen",
        ]);
    for cmd in refused {
        assert!(
            denied(invoke(&app, "launch", cmd)),
            "{cmd} not denied for launch"
        );
    }
}

/// Dialog, autostart (and dialog's fs dependency) are used from Rust only. Checked on the
/// capability files: the mock app has no plugins, so invoking them proves nothing.
#[test]
fn rust_only_plugins_grant_nothing_to_windows() {
    for (file, json) in [
        ("popup.json", include_str!("../capabilities/popup.json")),
        (
            "settings.json",
            include_str!("../capabilities/settings.json"),
        ),
        ("history.json", include_str!("../capabilities/history.json")),
        (
            "onboarding.json",
            include_str!("../capabilities/onboarding.json"),
        ),
        ("launch.json", include_str!("../capabilities/launch.json")),
    ] {
        for plugin in ["dialog:", "autostart:", "fs:", "updater:"] {
            assert!(!json.contains(plugin), "{file} grants {plugin}");
        }
    }
}

#[test]
fn popup_cannot_invoke_non_granted_core_command() {
    let app = app();
    for cmd in [
        "plugin:window|close",
        "plugin:window|hide",
        "plugin:window|show",
        "plugin:window|set_focus",
        "plugin:window|set_position",
        "plugin:window|set_size",
    ] {
        assert!(denied(invoke(&app, "popup", cmd)), "{cmd} not denied");
    }
}

/// Quitting the app: the popup's Quit button only (the tray quits from Rust). The popup's
/// grant is checked on its capability file: invoking it would quit the test app.
#[test]
fn only_the_popup_may_quit_the_app() {
    let app = app();
    assert!(include_str!("../capabilities/popup.json").contains("\"allow-quit-app\""));
    for window in ["settings", "history", "onboarding", "other"] {
        assert!(
            denied(invoke(&app, window, "quit_app")),
            "quit_app not denied for {window}"
        );
    }
}

/// The frameless popup is moved by its drag handle; that is its only window permission.
#[test]
fn only_the_popup_may_start_dragging() {
    let app = app();
    assert!(!denied(invoke(
        &app,
        "popup",
        "plugin:window|start_dragging"
    )));
    assert!(denied(invoke(
        &app,
        "other",
        "plugin:window|start_dragging"
    )));
}
