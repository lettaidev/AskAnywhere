//! User settings: schema and the durable single-writer store.

pub mod provider_config;
pub mod settings_schema;
pub mod settings_store;

pub use provider_config::{CommandModelRef, ProviderConfig, new_provider_id};
pub use settings_schema::{SCHEMA_VERSION, Settings};
pub use settings_store::{ReadOnlyReason, ReplaceFile, SettingsError, SettingsStore};
