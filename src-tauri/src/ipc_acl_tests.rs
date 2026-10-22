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
    "open_link",
];

/// Commands that change providers and keys: settings window only.
const SETTINGS_ONLY: &[&str] = &[
    "providers_list",
    "provider_upsert",
    "provider_delete",
    "provider_set_default",
    "provider_test",
    "settings_reset",
];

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
fn popup_cannot_invoke_non_granted_core_command() {
    let app = app();
    assert!(denied(invoke(&app, "popup", "plugin:window|close")));
}
