//! Durable settings store: one JSON file, one writer at a time, readers get snapshots.
//!
//! A write goes to `settings.json.tmp` (flushed to disk), the previous file is copied to
//! `settings.json.bak`, then the injected [`ReplaceFile`] swaps the new file in (write-through
//! on Windows). A file that cannot be read, or one written by a newer version, is never
//! overwritten: the store runs read-only on what it could load until the user confirms
//! [`SettingsStore::reset`].

use std::ffi::OsString;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::{Mutex, RwLock};

use super::legacy_provider_drop::settings_from_value;
use super::settings_schema::{SCHEMA_VERSION, Settings};

/// Atomically replaces `destination` with `source` (platform-specific durability).
pub type ReplaceFile = fn(source: &Path, destination: &Path) -> io::Result<()>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadOnlyReason {
    /// The file exists but could not be read or parsed; defaults are in use.
    Unreadable,
    /// Written by a newer AskAnywhere; known fields are in use.
    NewerVersion,
}

#[derive(Debug)]
pub enum SettingsError {
    ReadOnly(ReadOnlyReason),
    Io(io::Error),
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReadOnly(reason) => write!(f, "settings are read-only ({reason:?})"),
            Self::Io(e) => write!(f, "settings not saved: {e}"),
        }
    }
}

impl std::error::Error for SettingsError {}

/// Why [`SettingsStore::try_update`] changed nothing.
#[derive(Debug)]
pub enum TryUpdateError<E> {
    /// The change itself refused.
    Refused(E),
    Settings(SettingsError),
}

pub struct SettingsStore {
    path: PathBuf,
    replace: ReplaceFile,
    current: RwLock<Arc<Settings>>,
    /// Held for the whole of every write, so writes never interleave. `Some` = read-only.
    writer: Mutex<Option<ReadOnlyReason>>,
}

impl SettingsStore {
    /// Loads `path`. A missing file means defaults; nothing is written until the first change.
    pub fn open(path: PathBuf, replace: ReplaceFile) -> Self {
        let (settings, read_only) = load(&path);
        if let Some(reason) = read_only {
            tracing::warn!(?reason, "settings file not usable; running read-only");
        }
        Self {
            path,
            replace,
            current: RwLock::new(Arc::new(settings)),
            writer: Mutex::new(read_only),
        }
    }

    /// Snapshot of the current settings.
    pub fn get(&self) -> Arc<Settings> {
        self.current.read().clone()
    }

    pub fn read_only(&self) -> Option<ReadOnlyReason> {
        *self.writer.lock()
    }

    /// Applies `change` and saves. Readers see the new settings only once they are on disk.
    pub fn update(
        &self,
        change: impl FnOnce(&mut Settings),
    ) -> Result<Arc<Settings>, SettingsError> {
        let read_only = self.writer.lock();
        if let Some(reason) = *read_only {
            return Err(SettingsError::ReadOnly(reason));
        }
        let mut next = (*self.get()).clone();
        change(&mut next);
        next.schema_version = SCHEMA_VERSION;
        self.save(next, true)
    }

    /// Like [`Self::update`], for a change that can refuse: on `Err` nothing is written.
    pub fn try_update<T, E>(
        &self,
        change: impl FnOnce(&mut Settings) -> Result<T, E>,
    ) -> Result<T, TryUpdateError<E>> {
        let read_only = self.writer.lock();
        if let Some(reason) = *read_only {
            return Err(TryUpdateError::Settings(SettingsError::ReadOnly(reason)));
        }
        let mut next = (*self.get()).clone();
        let out = change(&mut next).map_err(TryUpdateError::Refused)?;
        next.schema_version = SCHEMA_VERSION;
        self.save(next, true).map_err(TryUpdateError::Settings)?;
        Ok(out)
    }

    /// The user confirmed replacing an unusable file with defaults.
    pub fn reset(&self) -> Result<Arc<Settings>, SettingsError> {
        let mut read_only = self.writer.lock();
        // The unusable file must not become the backup: `.bak` keeps the last good version.
        let saved = self.save(Settings::default(), read_only.is_none())?;
        *read_only = None;
        Ok(saved)
    }

    /// Writes `settings` and publishes them. Caller holds `writer`.
    fn save(&self, settings: Settings, backup: bool) -> Result<Arc<Settings>, SettingsError> {
        self.write_file(&settings, backup)
            .map_err(SettingsError::Io)?;
        let settings = Arc::new(settings);
        *self.current.write() = settings.clone();
        Ok(settings)
    }

    fn write_file(&self, settings: &Settings, backup: bool) -> io::Result<()> {
        let json = serde_json::to_vec_pretty(settings).map_err(io::Error::other)?;
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = with_suffix(&self.path, ".tmp");
        let mut file = File::create(&tmp)?;
        file.write_all(&json)?;
        file.sync_all()?;
        drop(file);
        if backup && self.path.exists() {
            fs::copy(&self.path, with_suffix(&self.path, ".bak"))?;
        }
        (self.replace)(&tmp, &self.path)
    }
}

fn load(path: &Path) -> (Settings, Option<ReadOnlyReason>) {
    let unreadable = || (Settings::default(), Some(ReadOnlyReason::Unreadable));
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return (Settings::default(), None),
        Err(e) => {
            tracing::warn!(kind = ?e.kind(), "settings file not readable");
            return unreadable();
        }
    };
    // Parse errors are not logged: their text can quote file content.
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return unreadable();
    };
    let newer = value
        .get("schema_version")
        .and_then(serde_json::Value::as_u64)
        .is_some_and(|version| version > u64::from(SCHEMA_VERSION));
    match (settings_from_value(value), newer) {
        (Ok(mut settings), false) => {
            settings.upgrade();
            (settings, None)
        }
        (Ok(mut settings), true) => {
            settings.upgrade();
            (settings, Some(ReadOnlyReason::NewerVersion))
        }
        (Err(_), true) => (Settings::default(), Some(ReadOnlyReason::NewerVersion)),
        (Err(_), false) => unreadable(),
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path.as_os_str());
    name.push(suffix);
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::ApiFormat;
    use crate::settings::ProviderConfig;

    fn rename(source: &Path, destination: &Path) -> io::Result<()> {
        fs::rename(source, destination)
    }

    fn store_in(dir: &tempfile::TempDir) -> (SettingsStore, PathBuf) {
        let path = dir.path().join("settings.json");
        (SettingsStore::open(path.clone(), rename), path)
    }

    fn provider() -> ProviderConfig {
        ProviderConfig::new(
            "default".into(),
            "Example".into(),
            ApiFormat::OpenAiChat,
            "https://api.example.com/v1/chat/completions".into(),
            "m".into(),
        )
    }

    #[test]
    fn missing_file_gives_writable_defaults_without_writing() {
        let dir = tempfile::tempdir().unwrap();
        let (store, path) = store_in(&dir);
        assert_eq!(*store.get(), Settings::default());
        assert_eq!(store.read_only(), None);
        assert!(!path.exists());
    }

    #[test]
    fn update_round_trips_and_keeps_backup() {
        let dir = tempfile::tempdir().unwrap();
        let (store, path) = store_in(&dir);
        store.update(|s| s.close_on_blur = true).unwrap();
        store.update(|s| s.upsert_provider(provider())).unwrap();

        let reopened = SettingsStore::open(path.clone(), rename);
        assert_eq!(reopened.get(), store.get());
        assert_eq!(reopened.get().providers, [provider()]);
        let backup: Settings =
            serde_json::from_slice(&fs::read(with_suffix(&path, ".bak")).unwrap()).unwrap();
        assert!(backup.close_on_blur);
        assert!(backup.providers.is_empty());
        assert!(!with_suffix(&path, ".tmp").exists());
    }

    #[test]
    fn missing_fields_take_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let (_, path) = store_in(&dir);
        fs::write(&path, br#"{"schema_version":1,"close_on_blur":true}"#).unwrap();
        let store = SettingsStore::open(path, rename);
        assert_eq!(store.read_only(), None);
        assert!(store.get().close_on_blur);
        assert!(store.get().share_app_name);
    }

    #[test]
    fn base_url_providers_of_earlier_files_are_dropped_and_rewritten_away() {
        let dir = tempfile::tempdir().unwrap();
        let (_, path) = store_in(&dir);
        let old = br#"{"schema_version":1,"providers":[{"id":"a","name":"A","api_format":"openai","base_url":"https://x.example.com/v1","model":"m"}],"default_provider":"a"}"#;
        fs::write(&path, old).unwrap();
        let store = SettingsStore::open(path.clone(), rename);
        assert_eq!(store.read_only(), None);
        assert!(store.get().providers.is_empty());
        assert_eq!(store.get().default_provider, None);
        assert_eq!(store.get().dropped_providers().len(), 1);

        store.update(Settings::clear_dropped_providers).unwrap();
        let reopened = SettingsStore::open(path.clone(), rename);
        assert!(reopened.get().dropped_providers().is_empty());
        let saved: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved["schema_version"], SCHEMA_VERSION);
        assert_eq!(saved["providers"], serde_json::json!([]));
        assert_eq!(fs::read(with_suffix(&path, ".bak")).unwrap(), old);
    }

    #[test]
    fn corrupt_file_is_read_only_until_reset() {
        let dir = tempfile::tempdir().unwrap();
        let (_, path) = store_in(&dir);
        fs::write(&path, b"{ not json").unwrap();
        fs::write(with_suffix(&path, ".bak"), b"last good").unwrap();
        let store = SettingsStore::open(path.clone(), rename);
        assert_eq!(store.read_only(), Some(ReadOnlyReason::Unreadable));
        assert_eq!(*store.get(), Settings::default());
        assert!(matches!(
            store.update(|s| s.close_on_blur = true),
            Err(SettingsError::ReadOnly(ReadOnlyReason::Unreadable))
        ));
        assert_eq!(fs::read(&path).unwrap(), b"{ not json");

        store.reset().unwrap();
        assert_eq!(store.read_only(), None);
        assert_eq!(fs::read(with_suffix(&path, ".bak")).unwrap(), b"last good");
        store.update(|s| s.close_on_blur = true).unwrap();
        assert!(SettingsStore::open(path, rename).get().close_on_blur);
    }

    #[test]
    fn newer_schema_keeps_known_fields_read_only() {
        let dir = tempfile::tempdir().unwrap();
        let (_, path) = store_in(&dir);
        let newer = br#"{"schema_version":3,"close_on_blur":true,"future":{"x":1}}"#;
        fs::write(&path, newer).unwrap();
        let store = SettingsStore::open(path.clone(), rename);
        assert_eq!(store.read_only(), Some(ReadOnlyReason::NewerVersion));
        assert!(store.get().close_on_blur);
        assert!(store.update(|s| s.close_on_blur = false).is_err());
        assert_eq!(fs::read(&path).unwrap(), newer);
    }

    #[test]
    fn refused_change_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (store, path) = store_in(&dir);
        let refused = store.try_update(|s| {
            s.close_on_blur = true;
            Err::<(), _>("no")
        });
        assert!(matches!(refused, Err(TryUpdateError::Refused("no"))));
        assert!(!path.exists());
        assert!(!store.get().close_on_blur);
        let saved = store.try_update(|s| {
            s.close_on_blur = true;
            Ok::<_, ()>(7)
        });
        assert_eq!(saved.ok(), Some(7));
        assert!(SettingsStore::open(path, rename).get().close_on_blur);
    }

    #[test]
    fn failed_replace_keeps_old_settings() {
        fn fail(_: &Path, _: &Path) -> io::Result<()> {
            Err(io::Error::other("locked"))
        }
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::open(dir.path().join("settings.json"), fail);
        assert!(matches!(
            store.update(|s| s.close_on_blur = true),
            Err(SettingsError::Io(_))
        ));
        assert!(!store.get().close_on_blur);
    }
}
