//! Provider admin: keys follow the provider id and origin (saved, replaced, cleared, dropped
//! on origin change, delete and reset), tests never send a key to another origin.

use std::cell::RefCell;
use std::collections::HashMap;

use secrecy::ExposeSecret;

use super::*;
use crate::provider_setup::KeyStore;

thread_local! {
    /// In-memory credential store (one per test thread).
    static VAULT: RefCell<HashMap<String, String>> = RefCell::default();
}

const KEYS: KeyStore = KeyStore {
    load: |name| Ok(VAULT.with(|v| v.borrow().get(name).cloned().map(SecretString::from))),
    save: |name, key| {
        VAULT.with(|v| {
            v.borrow_mut()
                .insert(name.into(), key.expose_secret().into())
        });
        Ok(())
    },
    delete: |name| {
        VAULT.with(|v| v.borrow_mut().remove(name));
        Ok(())
    },
};

fn vault() -> Vec<String> {
    let mut names: Vec<_> = VAULT.with(|v| v.borrow().keys().cloned().collect());
    names.sort();
    names
}

fn services(dir: &tempfile::TempDir) -> AppServices {
    let services = AppServices::default();
    services.init(dir.path().join("settings.json"));
    services
}

fn input(id: Option<&str>, endpoint_url: &str, model: &str) -> ProviderInput {
    ProviderInput {
        id: id.map(str::to_owned),
        name: "DeepSeek".into(),
        api_format: ApiFormat::OpenAiChat,
        endpoint_url: endpoint_url.into(),
        model: model.into(),
        models: Vec::new(),
        streaming: true,
        first_token_timeout_secs: 30,
        max_tokens: 4096,
    }
}

fn replace(key: &str) -> KeyInput {
    KeyInput::Replace { value: key.into() }
}

#[test]
fn key_is_bound_to_id_and_origin_and_follows_changes() {
    let dir = tempfile::tempdir().unwrap();
    let services = services(&dir);
    let id = upsert(
        &services,
        &KEYS,
        input(None, "https://api.deepseek.com", "m"),
        replace(" sk-1 "),
    )
    .unwrap();
    assert_eq!(
        vault(),
        [format!(
            "AskAnywhere/api-key/{id}/https://api.deepseek.com:443"
        )]
    );
    let listed = list(&services, &KEYS);
    assert_eq!(listed.default_id.as_deref(), Some(id.as_str()));
    assert!(listed.providers[0].has_key);

    // Same origin, Keep: the key stays.
    upsert(
        &services,
        &KEYS,
        input(Some(&id), "https://api.deepseek.com/", "m2"),
        KeyInput::Keep,
    )
    .unwrap();
    assert_eq!(vault().len(), 1);

    // Other origin, Keep: the old key is gone, nothing is carried over.
    upsert(
        &services,
        &KEYS,
        input(Some(&id), "https://evil.example.com/v1", "m"),
        KeyInput::Keep,
    )
    .unwrap();
    assert!(vault().is_empty());
    assert!(!list(&services, &KEYS).providers[0].has_key);

    upsert(
        &services,
        &KEYS,
        input(Some(&id), "https://evil.example.com/v1", "m"),
        replace("sk-2"),
    )
    .unwrap();
    assert_eq!(vault().len(), 1);
    upsert(
        &services,
        &KEYS,
        input(Some(&id), "https://evil.example.com/v1", "m"),
        KeyInput::Clear,
    )
    .unwrap();
    assert!(vault().is_empty());
}

#[test]
fn delete_and_reset_remove_keys() {
    let dir = tempfile::tempdir().unwrap();
    let services = services(&dir);
    let a = upsert(
        &services,
        &KEYS,
        input(None, "https://a.example.com", "m"),
        replace("sk-a"),
    )
    .unwrap();
    upsert(
        &services,
        &KEYS,
        input(None, "https://b.example.com", "m"),
        replace("sk-b"),
    )
    .unwrap();
    upsert(
        &services,
        &KEYS,
        input(None, "http://localhost:11434/v1", "llama3.2"),
        KeyInput::Keep,
    )
    .unwrap();
    assert_eq!(vault().len(), 2);
    delete(&services, &KEYS, &a).unwrap();
    assert_eq!(vault().len(), 1);
    assert_eq!(list(&services, &KEYS).providers.len(), 2);
    reset_settings(&services, &KEYS).unwrap();
    assert!(vault().is_empty());
    assert!(list(&services, &KEYS).providers.is_empty());
}

#[test]
fn ids_come_from_the_app_and_input_is_checked() {
    let dir = tempfile::tempdir().unwrap();
    let services = services(&dir);
    // An id the window made up is not used (ids are part of credential names).
    let id = upsert(
        &services,
        &KEYS,
        input(Some("../x"), "https://a.example.com", "m"),
        KeyInput::Keep,
    )
    .unwrap();
    assert_ne!(id, "../x");
    assert_eq!(
        upsert(
            &services,
            &KEYS,
            input(None, "https://a.example.com", " "),
            KeyInput::Keep
        )
        .err(),
        Some("modelMissing")
    );
    assert_eq!(
        upsert(
            &services,
            &KEYS,
            input(None, "http://a.example.com", "m"),
            KeyInput::Keep
        )
        .err(),
        Some("insecureUrl")
    );
    assert_eq!(
        upsert(
            &services,
            &KEYS,
            input(None, "https://a.example.com", "m"),
            replace("  ")
        )
        .err(),
        Some("keyMissing")
    );
    assert_eq!(list(&services, &KEYS).providers.len(), 1);
}

#[test]
fn the_model_list_is_saved_with_its_default() {
    let dir = tempfile::tempdir().unwrap();
    let services = services(&dir);
    let listed = ProviderInput {
        models: vec!["flash".into(), " pro ".into(), "flash".into()],
        ..input(None, "https://api.deepseek.com", "pro")
    };
    upsert(&services, &KEYS, listed, KeyInput::Keep).unwrap();
    let view = list(&services, &KEYS);
    assert_eq!(view.providers[0].model, "pro");
    assert_eq!(view.providers[0].models, ["flash", "pro"]);
    // The form of earlier builds sends no list: the default alone.
    upsert(
        &services,
        &KEYS,
        input(None, "https://api.deepseek.com", "m"),
        KeyInput::Keep,
    )
    .unwrap();
    assert_eq!(list(&services, &KEYS).providers[1].models, ["m"]);
    let crowded = ProviderInput {
        models: (0..60).map(|i| format!("m{i}")).collect(),
        ..input(None, "https://api.deepseek.com", "m0")
    };
    assert_eq!(
        upsert(&services, &KEYS, crowded, KeyInput::Keep).err(),
        Some("tooManyModels")
    );
}

#[test]
fn connection_test_uses_the_saved_key_only_for_the_same_provider_and_origin() {
    let dir = tempfile::tempdir().unwrap();
    let services = services(&dir);
    let id = upsert(
        &services,
        &KEYS,
        input(None, "https://api.deepseek.com", "m"),
        replace("sk-1"),
    )
    .unwrap();
    let saved = services
        .settings()
        .unwrap()
        .get()
        .provider(&id)
        .cloned()
        .unwrap();
    let key = |config: &ProviderConfig, saved: bool, input: KeyInput| {
        test_key(&KEYS, config, saved, input)
            .unwrap()
            .map(|k| k.expose_secret().to_owned())
    };
    assert_eq!(key(&saved, true, KeyInput::Keep).as_deref(), Some("sk-1"));
    assert_eq!(
        key(&saved, true, replace("sk-typed")).as_deref(),
        Some("sk-typed")
    );
    assert_eq!(key(&saved, true, KeyInput::Clear), None);
    let moved = ProviderConfig {
        endpoint_url: "https://evil.example.com".into(),
        ..saved.clone()
    };
    assert_eq!(key(&moved, true, KeyInput::Keep), None);
    assert_eq!(key(&saved, false, KeyInput::Keep), None);

    // The test request needs a model; the endpoint URL is taken as typed, query included.
    assert_eq!(
        connection_test(
            &services,
            &KEYS,
            input(Some(&id), "https://api.deepseek.com", ""),
            KeyInput::Keep,
        )
        .err(),
        Some("modelMissing")
    );
    assert!(
        connection_test(
            &services,
            &KEYS,
            input(
                Some(&id),
                "https://x.example.com/chat/completions?api-version=1",
                "m"
            ),
            KeyInput::Keep,
        )
        .is_ok()
    );
}

#[test]
fn keys_of_earlier_providers_are_deleted_at_start_and_the_file_rewritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(
        &path,
        br#"{"schema_version":1,"providers":[{"id":"old","name":"Old","api_format":"openai","base_url":"https://x.example.com/v1","model":"m"}]}"#,
    )
    .unwrap();
    let old_key = "AskAnywhere/api-key/old/https://x.example.com:443";
    (KEYS.save)(old_key, &SecretString::from("sk-old")).unwrap();
    (KEYS.save)(
        "AskAnywhere/api-key/other/https://y.example.com:443",
        &SecretString::from("sk"),
    )
    .unwrap();
    let services = AppServices::default();
    services.init(path.clone());
    assert!(list(&services, &KEYS).providers.is_empty());

    forget_dropped_providers(&services, &KEYS);
    assert_eq!(
        vault(),
        ["AskAnywhere/api-key/other/https://y.example.com:443"]
    );
    assert!(
        services
            .settings()
            .unwrap()
            .get()
            .dropped_providers()
            .is_empty()
    );
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(!saved.contains("base_url"));
}

#[test]
fn a_read_only_file_keeps_the_keys_of_its_earlier_providers() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    // A newer build's file: read-only here, so nothing is deleted or rewritten.
    let newer = br#"{"schema_version":3,"providers":[{"id":"old","name":"Old","api_format":"openai","base_url":"https://x.example.com/v1","model":"m"}]}"#;
    std::fs::write(&path, newer).unwrap();
    let old_key = "AskAnywhere/api-key/old/https://x.example.com:443";
    (KEYS.save)(old_key, &SecretString::from("sk-old")).unwrap();
    let services = AppServices::default();
    services.init(path.clone());
    assert!(services.settings().unwrap().read_only().is_some());

    forget_dropped_providers(&services, &KEYS);
    assert_eq!(vault(), [old_key]);
    assert_eq!(std::fs::read(&path).unwrap(), newer);
}
