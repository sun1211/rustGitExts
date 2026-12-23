//! P3-02 settings tests. Ported: `$SRC` `packages/core/test/services/settings-service.test.ts` (2 cases, tagged
//! `// Ported:`); the rest is written from the spec (unknown keys survive, corrupt blob, refused patch, failed save,
//! git config scopes on real git). `fixtures/data/v1.2` does not exist (P0-04 BLOCKED): the v1.2 file is inline.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io;
use std::sync::{Arc, Mutex};

use gx_feature_settings::{SettingsFeature, SettingsState, SAVED_EVENT, STORAGE_KEY};
use gx_kernel::CommandError;
use gx_platform::{JsonFileStore, KeyValueStore};
use gx_settings_model::{decode_app_settings, default_app_settings, encode_app_settings, ThemeName};
use gx_test_support::{TempRepo, TestKernel};
use serde_json::{json, Value};

fn kernel_with(store: Arc<dyn KeyValueStore>) -> TestKernel {
    TestKernel::builder()
        .feature(SettingsFeature::new(store))
        .build()
        .unwrap()
}

fn state(k: &TestKernel) -> SettingsState {
    k.kernel.view().slice::<SettingsState>().unwrap().clone()
}

fn file_store(dir: &tempfile::TempDir) -> Arc<JsonFileStore> {
    Arc::new(JsonFileStore::open(dir.path().join("settings.json")))
}

fn theme(k: &TestKernel) -> ThemeName {
    state(k).settings().appearance.theme
}

// Ported: settings-service.test.ts "starts with defaults when nothing is stored"
#[test]
fn starts_with_defaults_when_nothing_is_stored() {
    let dir = tempfile::tempdir().unwrap();
    let k = kernel_with(file_store(&dir));
    assert_eq!(state(&k).settings(), &default_app_settings());
    assert_eq!(state(&k).load_error(), None);
    // Reading never creates the file.
    assert!(!dir.path().join("settings.json").exists());
}

// Ported: settings-service.test.ts "update() merges a patch, persists it, and notifies listeners"
#[test]
fn update_merges_a_patch_persists_it_and_notifies() {
    let dir = tempfile::tempdir().unwrap();
    let store = file_store(&dir);
    let mut k = kernel_with(store.clone());
    // The "listener" is an event subscriber: a second feature records the theme in each Settings.Saved payload.
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = Arc::clone(&seen);
    struct Listener(Arc<Mutex<Vec<String>>>);
    impl gx_kernel::Feature for Listener {
        fn id(&self) -> &'static str {
            "listener"
        }
        fn kind(&self) -> gx_kernel::FeatureKind {
            gx_kernel::FeatureKind::Domain
        }
        fn install(&self, ins: &mut gx_kernel::Installer<'_>) -> Result<(), gx_kernel::InstallError> {
            let sink = Arc::clone(&self.0);
            ins.subscribe(
                SAVED_EVENT,
                Arc::new(move |_view, event| {
                    sink.lock().unwrap().push(
                        event.payload["appearance"]["theme"]
                            .as_str()
                            .unwrap_or("")
                            .to_owned(),
                    );
                    Vec::new()
                }),
            );
            Ok(())
        }
    }
    drop(k);
    k = TestKernel::builder()
        .feature(SettingsFeature::new(store.clone()))
        .feature(Listener(sink))
        .build()
        .unwrap();

    let mut appearance = serde_json::to_value(&default_json()["appearance"]).unwrap();
    appearance["theme"] = json!("dark");
    k.run("settings.update", json!({ "appearance": appearance }))
        .unwrap();

    assert_eq!(theme(&k), ThemeName::Dark);
    assert_eq!(*seen.lock().unwrap(), vec!["dark".to_owned()]);
    // A second kernel reading the same file picks up the persisted value.
    let reloaded = kernel_with(file_store(&dir));
    assert_eq!(theme(&reloaded), ThemeName::Dark);
}

fn default_json() -> Value {
    serde_json::from_str(&encode_app_settings(&default_app_settings())).unwrap()
}

#[test]
fn update_returns_the_saved_settings_and_leaves_other_sections_alone() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel_with(file_store(&dir));
    let out = k
        .run("settings.update", json!({ "telemetryEnabled": true }))
        .unwrap();
    assert_eq!(out["telemetryEnabled"], json!(true));
    assert_eq!(out["recentRepositoriesLimit"], json!(20));
    assert!(state(&k).settings().telemetry_enabled);
    assert_eq!(state(&k).settings().appearance, default_app_settings().appearance);
}

#[test]
fn update_keeps_keys_this_version_does_not_know() {
    let dir = tempfile::tempdir().unwrap();
    let store = file_store(&dir);
    // A newer app wrote `futureKey`; an update from this app must not drop it.
    let mut blob = default_json();
    blob["futureKey"] = json!({ "a": 1 });
    store.set(STORAGE_KEY, &blob.to_string()).unwrap();
    let mut k = kernel_with(store.clone());
    k.run("settings.update", json!({ "telemetryEnabled": true }))
        .unwrap();
    let written: Value = serde_json::from_str(&store.get(STORAGE_KEY).unwrap()).unwrap();
    assert_eq!(written["futureKey"], json!({ "a": 1 }));
    assert_eq!(written["telemetryEnabled"], json!(true));
}

#[test]
fn a_v1_2_file_shows_its_saved_values() {
    // Shape written by v1.2 (one JSON string under `gitext.settings`, other keys of the file untouched).
    let dir = tempfile::tempdir().unwrap();
    let mut blob = default_json();
    blob["appearance"]["theme"] = json!("dark");
    blob["appearance"]["fontSizePx"] = json!(15);
    blob["recentRepositoriesLimit"] = json!(50);
    let file = json!({ "gitext.settings": blob.to_string(), "other.key": "kept" });
    std::fs::write(dir.path().join("settings.json"), file.to_string()).unwrap();
    let mut k = kernel_with(file_store(&dir));
    assert_eq!(theme(&k), ThemeName::Dark);
    assert_eq!(state(&k).settings().appearance.font_size_px, 15);
    assert_eq!(state(&k).settings().recent_repositories_limit, 50);
    // Saving keeps the other keys of the file.
    k.run("settings.update", json!({ "telemetryEnabled": true }))
        .unwrap();
    let on_disk: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.path().join("settings.json")).unwrap()).unwrap();
    assert_eq!(on_disk["other.key"], json!("kept"));
}

#[test]
fn a_corrupt_blob_gives_defaults_and_an_error_and_the_file_is_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let original = json!({ "gitext.settings": "{ this is not json" }).to_string();
    std::fs::write(dir.path().join("settings.json"), &original).unwrap();
    let k = kernel_with(file_store(&dir));
    assert_eq!(state(&k).settings(), &default_app_settings());
    assert!(
        state(&k)
            .load_error()
            .is_some_and(|e| e.contains("not valid JSON")),
        "{:?}",
        state(&k).load_error()
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("settings.json")).unwrap(),
        original
    );
}

#[test]
fn a_blob_that_breaks_the_schema_gives_defaults_without_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let mut blob = default_json();
    blob["appearance"]["fontSizePx"] = json!("big");
    std::fs::write(
        dir.path().join("settings.json"),
        json!({ "gitext.settings": blob.to_string() }).to_string(),
    )
    .unwrap();
    let k = kernel_with(file_store(&dir));
    assert_eq!(state(&k).settings(), &default_app_settings());
    assert_eq!(state(&k).load_error(), None);
}

#[test]
fn a_patch_that_breaks_the_schema_is_refused_and_nothing_changes() {
    let dir = tempfile::tempdir().unwrap();
    let store = file_store(&dir);
    let mut k = kernel_with(store.clone());
    k.run("settings.update", json!({ "telemetryEnabled": true }))
        .unwrap();
    let before = store.get(STORAGE_KEY);
    let result = k.run("settings.update", json!({ "recentRepositoriesLimit": 1000 }));
    assert!(
        matches!(result, Err(CommandError::Failed { ref key, .. }) if key == "settings.invalidPatch"),
        "{result:?}"
    );
    // Still the earlier value, not reset to defaults.
    assert!(state(&k).settings().telemetry_enabled);
    assert_eq!(store.get(STORAGE_KEY), before);
    assert!(matches!(
        k.run("settings.update", json!([1, 2])),
        Err(CommandError::InvalidParams(_))
    ));
    assert!(matches!(
        k.run("settings.update", json!("x")),
        Err(CommandError::InvalidParams(_))
    ));
}

#[test]
fn an_empty_patch_saves_the_current_settings_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel_with(file_store(&dir));
    k.run("settings.update", json!({})).unwrap();
    assert_eq!(state(&k).settings(), &default_app_settings());
}

/// A store whose writes fail.
struct FailingStore;
impl KeyValueStore for FailingStore {
    fn get(&self, _key: &str) -> Option<String> {
        None
    }
    fn set(&self, _key: &str, _value: &str) -> io::Result<()> {
        Err(io::Error::other("disk full"))
    }
    fn delete(&self, _key: &str) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_failed_write_is_shown_and_the_next_update_clears_it() {
    let mut k = kernel_with(Arc::new(FailingStore));
    k.run("settings.update", json!({ "telemetryEnabled": true }))
        .unwrap();
    // The value is in memory (as in `$SRC`), and the failure is visible.
    assert!(state(&k).settings().telemetry_enabled);
    assert!(
        state(&k).save_error().is_some_and(|e| e.contains("disk full")),
        "{:?}",
        state(&k).save_error()
    );
    // Only the effect may report it.
    assert_eq!(
        k.run("settings.saveFailed", json!("x")),
        Err(CommandError::Forbidden)
    );
}

/// A store that fails while `fail` is set.
struct FlakyStore {
    fail: std::sync::atomic::AtomicBool,
}
impl KeyValueStore for FlakyStore {
    fn get(&self, _key: &str) -> Option<String> {
        None
    }
    fn set(&self, _key: &str, _value: &str) -> io::Result<()> {
        if self.fail.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(io::Error::other("disk full"));
        }
        Ok(())
    }
    fn delete(&self, _key: &str) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_later_successful_update_clears_the_save_error() {
    let store = Arc::new(FlakyStore {
        fail: std::sync::atomic::AtomicBool::new(true),
    });
    let mut k = kernel_with(store.clone());
    k.run("settings.update", json!({ "telemetryEnabled": true }))
        .unwrap();
    assert!(state(&k).save_error().is_some());
    store.fail.store(false, std::sync::atomic::Ordering::SeqCst);
    k.run("settings.update", json!({ "telemetryEnabled": false }))
        .unwrap();
    assert_eq!(state(&k).save_error(), None);
}

#[test]
fn loading_the_entries_of_a_folder_that_does_not_exist_shows_an_error_and_no_entries() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel_with(file_store(&dir));
    let missing = dir.path().join("missing").to_string_lossy().into_owned();
    k.run(
        "settings.loadConfig",
        json!({ "scope": "local", "repoPath": missing }),
    )
    .unwrap();
    let (scope, entries, error) = config_of(&k);
    assert_eq!(scope.as_deref(), Some("local"));
    assert!(entries.is_empty());
    assert!(error.is_some());
}

#[test]
fn what_is_written_decodes_back_to_the_same_settings() {
    let dir = tempfile::tempdir().unwrap();
    let store = file_store(&dir);
    let mut k = kernel_with(store.clone());
    k.run(
        "settings.update",
        json!({ "telemetryEnabled": true, "recentRepositoriesLimit": 7 }),
    )
    .unwrap();
    let decoded = decode_app_settings(store.get(STORAGE_KEY).as_deref()).unwrap();
    assert_eq!(&decoded, state(&k).settings());
}

// ---------------- git config scopes (real git) ----------------

fn config_of(k: &TestKernel) -> (Option<String>, Vec<(String, String)>, Option<String>) {
    let s = state(k);
    let c = s.config();
    (
        c.scope.clone(),
        c.entries
            .iter()
            .map(|e| (e.key.clone(), e.value.clone()))
            .collect(),
        c.error.clone(),
    )
}

#[test]
fn set_and_unset_a_local_config_value_change_the_real_repository() {
    let repo = TempRepo::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel_with(file_store(&dir));
    let path = repo.path().to_string_lossy().into_owned();

    k.run(
        "settings.setConfig",
        json!({ "key": "gitext.sample", "value": "hello world", "scope": "local", "repoPath": path }),
    )
    .unwrap();
    assert_eq!(
        repo.git(&["config", "--local", "gitext.sample"]).unwrap(),
        "hello world"
    );
    let (scope, entries, error) = config_of(&k);
    assert_eq!((scope.as_deref(), error), (Some("local"), None));
    assert!(
        entries.contains(&("gitext.sample".to_owned(), "hello world".to_owned())),
        "{entries:?}"
    );

    k.run(
        "settings.unsetConfig",
        json!({ "key": "gitext.sample", "scope": "local", "repoPath": path }),
    )
    .unwrap();
    assert!(repo.git(&["config", "--local", "gitext.sample"]).is_err());
    assert!(!config_of(&k).1.iter().any(|(key, _)| key == "gitext.sample"));
}

#[test]
fn the_config_argv_is_exactly_what_the_commands_library_builds() {
    let repo = TempRepo::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel_with(file_store(&dir));
    let path = repo.path().to_string_lossy().into_owned();
    k.run(
        "settings.setConfig",
        json!({ "key": "a.b", "value": "--not-an-option; rm", "scope": "local", "repoPath": path }),
    )
    .unwrap();
    let calls = k.runner.calls();
    assert_eq!(
        calls[0],
        vec![
            "config".to_owned(),
            "a.b".to_owned(),
            "--not-an-option; rm".to_owned()
        ]
    );
    assert_eq!(calls[1][0], "config");
    // The value was stored verbatim: no shell, no option parsing.
    assert_eq!(
        repo.git(&["config", "--local", "a.b"]).unwrap(),
        "--not-an-option; rm"
    );
}

#[test]
fn a_bad_key_or_a_missing_repository_path_is_refused_before_git_runs() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel_with(file_store(&dir));
    for key in ["", "-c", "has space", "--global"] {
        let r = k.run(
            "settings.setConfig",
            json!({ "key": key, "value": "v", "scope": "global" }),
        );
        assert!(
            matches!(r, Err(CommandError::Failed { ref key, .. }) if key == "settings.invalidConfigKey"),
            "{key:?}: {r:?}"
        );
    }
    let r = k.run(
        "settings.setConfig",
        json!({ "key": "a.b", "value": "v", "scope": "local" }),
    );
    assert!(
        matches!(r, Err(CommandError::Failed { ref key, .. }) if key == "settings.noRepositoryPath"),
        "{r:?}"
    );
    let r = k.run(
        "settings.setConfig",
        json!({ "key": "a.b", "scope": "local", "repoPath": "/x" }),
    );
    assert!(matches!(r, Err(CommandError::InvalidParams(_))), "{r:?}");
    let r = k.run(
        "settings.setConfig",
        json!({ "key": "a.b", "value": "v", "scope": "worktree", "repoPath": "/x" }),
    );
    assert!(matches!(r, Err(CommandError::InvalidParams(_))), "{r:?}");
    assert!(
        k.runner.calls().is_empty(),
        "git must not run for a refused request"
    );
}

/// Spec (`SCOPE_HELP.effective`: "Read-only: there's no single file to write a change back to"; `SCOPE_HELP.system`: "Read-only here."): a
/// change to the merged view or to the system file is refused before git runs, for a set and for an unset.
#[test]
fn a_change_to_the_effective_or_system_scope_is_refused_before_git_runs() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel_with(file_store(&dir));
    for scope in ["effective", "system"] {
        for command in ["settings.setConfig", "settings.unsetConfig"] {
            let r = k.run(command, json!({ "key": "a.b", "value": "v", "scope": scope }));
            assert!(
                matches!(r, Err(CommandError::Failed { ref key, .. }) if key == "settings.configReadOnly"),
                "{command} {scope}: {r:?}"
            );
        }
    }
    assert!(
        k.runner.calls().is_empty(),
        "git must not run for a refused request"
    );
}

#[test]
fn a_git_failure_is_shown_with_the_entries_still_loaded() {
    let repo = TempRepo::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel_with(file_store(&dir));
    let path = repo.path().to_string_lossy().into_owned();
    // Unsetting a key that does not exist makes `git config --unset` exit 5.
    k.run(
        "settings.unsetConfig",
        json!({ "key": "no.such", "scope": "local", "repoPath": path }),
    )
    .unwrap();
    let (scope, entries, error) = config_of(&k);
    assert_eq!(scope.as_deref(), Some("local"));
    assert!(error.is_some(), "the failure must be visible");
    assert!(entries.iter().any(|(key, _)| key == "user.name"), "{entries:?}");
}

#[test]
fn only_a_job_may_send_the_config_result() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel_with(file_store(&dir));
    let r = k.run(
        "settings.configResult",
        json!({ "scope": "local", "entries": [], "error": null }),
    );
    assert_eq!(r, Err(CommandError::Forbidden));
}

#[test]
fn a_newer_config_request_replaces_an_older_one() {
    let repo = TempRepo::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel_with(file_store(&dir));
    let path = repo.path().to_string_lossy().into_owned();
    for value in ["one", "two", "three"] {
        k.kernel
            .dispatch(
                gx_kernel::CommandRequest::new("settings.setConfig", gx_contracts::Origin::Ui).with_params(
                    json!({ "key": "gitext.n", "value": value, "scope": "local", "repoPath": path }),
                ),
            )
            .unwrap();
    }
    assert!(k.settle());
    let stats = k.kernel.job_stats();
    assert_eq!(stats.ended(), stats.spawned);
    // Completions are only taken in `settle`, so the two older jobs were replaced (cancelled) by then: one completed.
    assert_eq!(
        (stats.completed, stats.cancelled + stats.discarded),
        (1, 2),
        "{stats:?}"
    );
    // Whatever ran last decides what the view shows.
    let shown = config_of(&k)
        .1
        .into_iter()
        .find(|(key, _)| key == "gitext.n")
        .map(|(_, v)| v);
    let real = repo.git(&["config", "--local", "gitext.n"]).ok();
    assert!(
        shown.is_none() || shown == real,
        "view {shown:?} vs repo {real:?}"
    );
}
