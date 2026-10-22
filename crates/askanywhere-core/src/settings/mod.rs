//! User settings: schema and the durable single-writer store.

pub mod settings_schema;
pub mod settings_store;

pub use settings_schema::{ProviderSettings, SCHEMA_VERSION, Settings};
pub use settings_store::{ReadOnlyReason, ReplaceFile, SettingsError, SettingsStore};
