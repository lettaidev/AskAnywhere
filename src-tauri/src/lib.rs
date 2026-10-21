//! AskAnywhere app shell: wires windows, plugins and IPC commands.

mod navigation_guard;

use tauri::{Manager, Runtime, WebviewWindow};

/// Popup asks to hide itself (Esc). Granted only to the `popup` window.
#[tauri::command]
fn popup_dismiss<R: Runtime>(window: WebviewWindow<R>) -> Result<(), String> {
    window.hide().map_err(|e| e.to_string())
}

/// Runtime-agnostic part of the app, shared by `run()` and the IPC/ACL tests.
fn configure<R: Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {
    builder
        .plugin(navigation_guard::init())
        .invoke_handler(tauri::generate_handler![popup_dismiss])
}

pub fn run() {
    // Before anything can panic: panic payloads may hold user text.
    askanywhere_core::logging::install_redacting_panic_hook();

    // Single-instance must be the first plugin registered. Its callback runs inside the
    // plugin's Win32 window procedure, hence the guard.
    let builder = tauri::Builder::default().plugin(tauri_plugin_single_instance::init(
        |_app, _argv, _cwd| {
            askanywhere_platform::ffi_guard!((), {
                // argv/cwd intentionally not logged.
                tracing::info!("second launch ignored; instance already running");
            })
        },
    ));

    configure(builder)
        .setup(|app| {
            // A missing/locked log file must never stop the app from starting.
            let log_dir = app.path().app_log_dir().ok();
            if let Err(e) = askanywhere_core::logging::init(log_dir.as_deref()) {
                tracing::warn!(kind = ?e.kind(), "file logging unavailable");
            }
            tracing::info!(version = env!("CARGO_PKG_VERSION"), "AskAnywhere started");
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("failed to run AskAnywhere");
}

#[cfg(test)]
mod tests {
    use super::configure;
    use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder};
    use tauri::webview::InvokeRequest;
    use tauri::{App, Manager, WebviewUrl, WebviewWindowBuilder};

    fn app() -> App<MockRuntime> {
        configure(mock_builder())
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
    fn popup_cannot_invoke_non_granted_core_command() {
        let app = app();
        let err = invoke(&app, "popup", "plugin:window|close").expect_err("must be denied");
        assert!(
            err.to_string().contains("not allowed"),
            "unexpected error: {err}"
        );
    }
}
