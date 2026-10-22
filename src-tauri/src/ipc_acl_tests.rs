//! IPC permission tests: each window may call only the commands its capability grants.

use super::configure;
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;
use tauri::{App, Manager, WebviewUrl, WebviewWindowBuilder};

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

#[test]
fn popup_may_invoke_its_granted_command() {
    let app = app();
    assert!(invoke(&app, "popup", "popup_dismiss").is_ok());
}

#[test]
fn other_window_cannot_invoke_popup_command() {
    let app = app();
    let err = invoke(&app, "settings", "popup_dismiss").expect_err("must be denied");
    assert!(
        err.to_string().contains("not allowed"),
        "unexpected error: {err}"
    );
}

#[test]
fn other_window_cannot_read_captured_selection() {
    let app = app();
    let err = invoke(&app, "settings", "popup_capture_state").expect_err("must be denied");
    assert!(
        err.to_string().contains("not allowed"),
        "unexpected error: {err}"
    );
}

#[test]
fn popup_may_read_capture_state() {
    let app = app();
    assert!(invoke(&app, "popup", "popup_capture_state").is_ok());
}

#[test]
fn other_window_cannot_paste() {
    let app = app();
    let err = invoke(&app, "settings", "popup_apply").expect_err("must be denied");
    assert!(
        err.to_string().contains("not allowed"),
        "unexpected error: {err}"
    );
}

#[test]
fn popup_may_invoke_paste_command() {
    let app = app();
    // Allowed by the ACL; the command itself refuses (no args, nothing captured).
    let err = invoke(&app, "popup", "popup_apply").expect_err("nothing to paste");
    assert!(
        !err.to_string().contains("not allowed"),
        "denied by ACL: {err}"
    );
}

#[test]
fn popup_cannot_invoke_non_granted_core_command() {
    let app = app();
    let err = invoke(&app, "popup", "plugin:window|close").expect_err("must be denied");
    assert!(
        err.to_string().contains("not allowed"),
        "unexpected error: {err}"
    );
}
