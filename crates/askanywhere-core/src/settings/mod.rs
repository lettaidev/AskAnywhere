//! User settings: schema, the durable single-writer store, export and import.

mod legacy_provider_drop;
pub mod provider_config;
pub mod settings_import_export;
pub mod settings_schema;
pub mod settings_store;

pub use provider_config::{CommandModelRef, ModelPick, ProviderConfig, new_provider_id};
pub use settings_schema::{DroppedProvider, SCHEMA_VERSION, Settings, UiLanguage, UiTheme};
pub use settings_store::{
    ReadOnlyReason, ReplaceFile, SettingsError, SettingsStore, TryUpdateError,
};
