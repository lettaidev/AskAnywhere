//! Settings window commands: providers (list, save, remove, default, Test connection) and
//! resetting an unusable settings file. Granted to the `settings` window only; keys go in,
//! never out. All async: credential and settings-file I/O stays off the main thread (which
//! runs the hotkey and the popup).

use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};

use crate::app_state::AppServices;
use crate::provider_admin::{self, KeyInput, ProviderInput, ProvidersView};
use crate::provider_setup::CREDENTIAL_MANAGER;
use crate::session_view::{ErrorView, SessionError};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestView {
    /// Model names, or `None` when the server lists none (a small request succeeded).
    models: Option<Vec<String>>,
}

#[tauri::command(async)]
pub fn providers_list<R: Runtime>(app: AppHandle<R>) -> ProvidersView {
    provider_admin::list(&app.state::<AppServices>(), &CREDENTIAL_MANAGER)
}

/// Returns the provider id. Errors are codes the window translates.
#[tauri::command(async)]
pub fn provider_upsert<R: Runtime>(
    app: AppHandle<R>,
    provider: ProviderInput,
    key: KeyInput,
) -> Result<String, &'static str> {
    provider_admin::upsert(
        &app.state::<AppServices>(),
        &CREDENTIAL_MANAGER,
        provider,
        key,
    )
}

#[tauri::command(async)]
pub fn provider_delete<R: Runtime>(app: AppHandle<R>, id: String) -> Result<(), &'static str> {
    provider_admin::delete(&app.state::<AppServices>(), &CREDENTIAL_MANAGER, &id)
}

#[tauri::command(async)]
pub fn provider_set_default<R: Runtime>(app: AppHandle<R>, id: String) -> Result<(), &'static str> {
    provider_admin::set_default(&app.state::<AppServices>(), &id)
}

/// Test connection with the form's values (saved or not). Without a model it only lists
/// models, so the user can pick one. Form problems come back as an `ErrorView` without
/// status whose code the form looks up in its own messages.
#[tauri::command]
pub async fn provider_test<R: Runtime>(
    app: AppHandle<R>,
    provider: ProviderInput,
    key: KeyInput,
) -> Result<TestView, ErrorView> {
    let test = provider_admin::connection_test(
        &app.state::<AppServices>(),
        &CREDENTIAL_MANAGER,
        provider,
        key,
    )
    .map_err(|code| ErrorView::from(&SessionError::app(code)))?;
    let result = if test.listing_only {
        test.provider.list_models().await.map(Some)
    } else {
        test.provider
            .test_connection()
            .await
            .map(|check| check.models)
    };
    match result {
        Ok(models) => {
            tracing::info!(listed = models.is_some(), "connection test passed");
            Ok(TestView { models })
        }
        Err(e) => {
            // Code only: the provider's message may echo request details.
            tracing::info!(code = e.code(), "connection test failed");
            Err(ErrorView::from(&SessionError::from(e)))
        }
    }
}

/// After the user confirmed: replace an unusable settings file with defaults.
#[tauri::command(async)]
pub fn settings_reset<R: Runtime>(app: AppHandle<R>) -> Result<(), &'static str> {
    provider_admin::reset_settings(&app.state::<AppServices>(), &CREDENTIAL_MANAGER)?;
    // Commands, language and theme are back to defaults in the popup too.
    crate::settings_admin::notify_popup(&app);
    Ok(())
}
