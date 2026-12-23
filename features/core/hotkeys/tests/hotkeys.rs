//! P3-02 hotkeys tests. Ported: `$SRC` `packages/core/test/services/hotkey-service.test.ts` (4 cases, tagged
//! `// Ported:`); the rest is written from the spec (stored shape, unknown entries, legacy full keymap, refusals).
//! `fixtures/data/v1.2` does not exist (P0-04 BLOCKED): v1.2 files are inline.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io;
use std::sync::Arc;

use gx_feature_hotkeys::{HotkeyState, HotkeysFeature, CHANGED_EVENT, STORAGE_KEY};
use gx_hotkeys_model::{
    default_hotkeys, default_hotkeys_mac, HotkeyCommand, HotkeyPlatform, HotkeyScope, KeyInput,
};
use gx_kernel::CommandError;
use gx_platform::{JsonFileStore, KeyValueStore};
use gx_test_support::TestKernel;
use serde_json::{json, Value};

fn kernel(store: Arc<dyn KeyValueStore>, platform: HotkeyPlatform) -> TestKernel {
    TestKernel::builder()
        .feature(HotkeysFeature::new(store, platform))
        .build()
        .unwrap()
}

fn state(k: &TestKernel) -> HotkeyState {
    k.kernel.view().slice::<HotkeyState>().unwrap().clone()
}

fn file(dir: &tempfile::TempDir) -> Arc<JsonFileStore> {
    Arc::new(JsonFileStore::open(dir.path().join("hotkeys.json")))
}

fn key(name: &str) -> KeyInput {
    KeyInput {
        key: name.into(),
        ctrl_key: false,
        meta_key: false,
        shift_key: false,
        alt_key: false,
    }
}

// Ported: hotkey-service.test.ts "starts with the default keymap when nothing is stored"
#[test]
fn starts_with_the_default_keymap_when_nothing_is_stored() {
    let dir = tempfile::tempdir().unwrap();
    let k = kernel(file(&dir), HotkeyPlatform::Other);
    assert_eq!(state(&k).keymap(), default_hotkeys().to_vec());
    assert!(state(&k).overrides().is_empty());
    assert!(
        !dir.path().join("hotkeys.json").exists(),
        "reading must not create the file"
    );
}

// Ported: hotkey-service.test.ts "resolve() dispatches through the current keymap"
#[test]
fn resolve_dispatches_through_the_current_keymap() {
    let dir = tempfile::tempdir().unwrap();
    let k = kernel(file(&dir), HotkeyPlatform::Other);
    assert_eq!(
        state(&k).resolve(&key("F5"), HotkeyScope::Browse),
        Some(HotkeyCommand::Refresh)
    );
}

// Ported: hotkey-service.test.ts "setBinding() persists an override that a new instance picks up"
#[test]
fn set_binding_persists_an_override_that_a_new_instance_picks_up() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel(file(&dir), HotkeyPlatform::Other);
    k.run(
        "hotkeys.setBinding",
        json!({ "scope": "Browse", "command": "refresh", "binding": { "key": "F9" } }),
    )
    .unwrap();
    let reloaded = kernel(file(&dir), HotkeyPlatform::Other);
    assert_eq!(
        state(&reloaded).resolve(&key("F9"), HotkeyScope::Browse),
        Some(HotkeyCommand::Refresh)
    );
    assert_eq!(state(&reloaded).resolve(&key("F5"), HotkeyScope::Browse), None);
}

// Ported: hotkey-service.test.ts "resetToDefaults() discards overrides"
#[test]
fn reset_discards_overrides() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel(file(&dir), HotkeyPlatform::Other);
    k.run(
        "hotkeys.setBinding",
        json!({ "scope": "Browse", "command": "refresh", "binding": { "key": "F9" } }),
    )
    .unwrap();
    k.run("hotkeys.reset", Value::Null).unwrap();
    assert_eq!(state(&k).keymap(), default_hotkeys().to_vec());
    assert_eq!(file(&dir).get(STORAGE_KEY).as_deref(), Some("[]"));
}

#[test]
fn only_the_overrides_are_stored_in_the_documented_shape() {
    let dir = tempfile::tempdir().unwrap();
    let store = file(&dir);
    let mut k = kernel(store.clone(), HotkeyPlatform::Other);
    k.run(
        "hotkeys.setBinding",
        json!({ "scope": "Browse", "command": "fetch", "binding": { "key": "L", "mod": true, "shift": true } }),
    )
    .unwrap();
    let stored: Value = serde_json::from_str(&store.get(STORAGE_KEY).unwrap()).unwrap();
    assert_eq!(
        stored,
        json!([{ "scope": "Browse", "command": "fetch", "binding": { "key": "L", "mod": true, "shift": true } }])
    );
}

#[test]
fn the_command_returns_the_new_keymap_with_the_override_last() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel(file(&dir), HotkeyPlatform::Other);
    let out = k
        .run(
            "hotkeys.setBinding",
            json!({ "scope": "Browse", "command": "refresh", "binding": { "key": "F9" } }),
        )
        .unwrap();
    let list = out.as_array().unwrap();
    assert_eq!(list.len(), default_hotkeys().len());
    assert_eq!(
        list.last().unwrap(),
        &json!({ "scope": "Browse", "command": "refresh", "binding": { "key": "F9" } })
    );
}

#[test]
fn a_second_override_of_the_same_command_replaces_the_first() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel(file(&dir), HotkeyPlatform::Other);
    for key in ["F9", "F10"] {
        k.run(
            "hotkeys.setBinding",
            json!({ "scope": "Browse", "command": "refresh", "binding": { "key": key } }),
        )
        .unwrap();
    }
    assert_eq!(state(&k).overrides().len(), 1);
    assert_eq!(
        state(&k).resolve(&key("F10"), HotkeyScope::Browse),
        Some(HotkeyCommand::Refresh)
    );
    assert_eq!(state(&k).resolve(&key("F9"), HotkeyScope::Browse), None);
}

#[test]
fn the_mac_platform_starts_from_the_mac_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let k = kernel(file(&dir), HotkeyPlatform::Mac);
    assert_eq!(state(&k).keymap(), default_hotkeys_mac().to_vec());
}

#[test]
fn an_older_build_that_stored_the_whole_keymap_keeps_only_the_users_own_choices() {
    // The old file holds every shipped default plus one changed entry.
    let mut all: Vec<Value> = default_hotkeys()
        .iter()
        .map(|d| {
            let mut b = serde_json::Map::new();
            b.insert("key".into(), json!(d.binding.key));
            if d.binding.mod_key {
                b.insert("mod".into(), json!(true));
            }
            if d.binding.shift {
                b.insert("shift".into(), json!(true));
            }
            if d.binding.alt {
                b.insert("alt".into(), json!(true));
            }
            json!({ "scope": d.scope.as_str(), "command": d.command.as_str(), "binding": b })
        })
        .collect();
    all.retain(|e| !(e["scope"] == "Browse" && e["command"] == "refresh"));
    all.push(json!({ "scope": "Browse", "command": "refresh", "binding": { "key": "F9" } }));
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("hotkeys.json"),
        json!({ STORAGE_KEY: Value::Array(all).to_string() }).to_string(),
    )
    .unwrap();
    let k = kernel(file(&dir), HotkeyPlatform::Other);
    assert_eq!(state(&k).overrides().len(), 1);
    assert_eq!(
        state(&k).resolve(&key("F9"), HotkeyScope::Browse),
        Some(HotkeyCommand::Refresh)
    );
}

#[test]
fn a_corrupt_or_wrongly_shaped_value_means_no_overrides_and_is_not_rewritten_on_load() {
    for bad in ["{ nope", "{\"a\":1}", "\"text\"", "7"] {
        let dir = tempfile::tempdir().unwrap();
        let original = json!({ STORAGE_KEY: bad }).to_string();
        std::fs::write(dir.path().join("hotkeys.json"), &original).unwrap();
        let k = kernel(file(&dir), HotkeyPlatform::Other);
        assert!(state(&k).overrides().is_empty(), "{bad}");
        assert_eq!(state(&k).keymap(), default_hotkeys().to_vec(), "{bad}");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("hotkeys.json")).unwrap(),
            original
        );
    }
}

#[test]
fn entries_of_a_newer_version_survive_a_rewrite_but_never_resolve() {
    let dir = tempfile::tempdir().unwrap();
    let future = json!({ "scope": "Timeline", "command": "teleport", "binding": { "key": "Q" } });
    let blob =
        json!([future, { "scope": "Browse", "command": "fetch", "binding": { "key": "L" } }]).to_string();
    std::fs::write(
        dir.path().join("hotkeys.json"),
        json!({ STORAGE_KEY: blob }).to_string(),
    )
    .unwrap();
    let store = file(&dir);
    let mut k = kernel(store.clone(), HotkeyPlatform::Other);
    assert_eq!(state(&k).resolve(&key("Q"), HotkeyScope::Browse), None);
    k.run(
        "hotkeys.setBinding",
        json!({ "scope": "Browse", "command": "refresh", "binding": { "key": "F9" } }),
    )
    .unwrap();
    let stored: Vec<Value> = serde_json::from_str(&store.get(STORAGE_KEY).unwrap()).unwrap();
    assert!(stored.contains(&future), "{stored:?}");
    assert_eq!(stored.len(), 3);
}

#[test]
fn a_request_with_an_unknown_scope_or_command_or_without_a_binding_is_refused_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let store = file(&dir);
    let mut k = kernel(store.clone(), HotkeyPlatform::Other);
    let r = k.run(
        "hotkeys.setBinding",
        json!({ "scope": "Nowhere", "command": "refresh", "binding": { "key": "F9" } }),
    );
    assert!(matches!(r, Err(CommandError::InvalidParams(_))), "{r:?}");
    let r = k.run(
        "hotkeys.setBinding",
        json!({ "scope": "Browse", "command": "explode", "binding": { "key": "F9" } }),
    );
    assert!(matches!(r, Err(CommandError::InvalidParams(_))), "{r:?}");
    let r = k.run(
        "hotkeys.setBinding",
        json!({ "scope": "Browse", "command": "refresh" }),
    );
    assert!(matches!(r, Err(CommandError::InvalidParams(_))), "{r:?}");
    assert!(state(&k).overrides().is_empty());
    assert_eq!(store.get(STORAGE_KEY), None);
}

// Spec: settings-pages.test.ts "Clear removes the key; Reset brings it back" — the page's Clear sends a binding whose key is empty
// (`custom-pages.tsx` `apply({ key: "" })`) and `HotkeyService.setBinding` stores it as it is.
#[test]
fn clearing_a_binding_stores_an_empty_key_and_reset_brings_the_default_back() {
    let dir = tempfile::tempdir().unwrap();
    let store = file(&dir);
    let mut k = kernel(store.clone(), HotkeyPlatform::Other);
    k.run(
        "hotkeys.setBinding",
        json!({ "scope": "Browse", "command": "refresh", "binding": { "key": "" } }),
    )
    .unwrap();
    // 1. The command is still in its scope's list, with no key on it.
    let cleared: Vec<_> = state(&k)
        .keymap()
        .into_iter()
        .filter(|d| d.scope == HotkeyScope::Browse && d.command == HotkeyCommand::Refresh)
        .collect();
    assert_eq!(cleared.len(), 1, "{cleared:?}");
    assert_eq!(cleared[0].binding.key, "");
    // 2. The old key no longer runs it.
    assert_eq!(state(&k).resolve(&key("F5"), HotkeyScope::Browse), None);
    // 3. It is kept in the file, so it is still cleared after a restart.
    let again = kernel(store.clone(), HotkeyPlatform::Other);
    assert_eq!(state(&again).resolve(&key("F5"), HotkeyScope::Browse), None);
    // 4. Reset brings the default key back.
    k.run("hotkeys.reset", Value::Null).unwrap();
    assert_eq!(
        state(&k).resolve(&key("F5"), HotkeyScope::Browse),
        Some(HotkeyCommand::Refresh)
    );
}

#[test]
fn a_change_emits_the_changed_event_for_menu_accelerators() {
    struct Listener(Arc<std::sync::atomic::AtomicUsize>);
    impl gx_kernel::Feature for Listener {
        fn id(&self) -> &'static str {
            "listener"
        }
        fn kind(&self) -> gx_kernel::FeatureKind {
            gx_kernel::FeatureKind::Domain
        }
        fn install(&self, ins: &mut gx_kernel::Installer<'_>) -> Result<(), gx_kernel::InstallError> {
            let count = Arc::clone(&self.0);
            ins.subscribe(
                CHANGED_EVENT,
                Arc::new(move |_v, _e| {
                    count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    Vec::new()
                }),
            );
            Ok(())
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut k = TestKernel::builder()
        .feature(HotkeysFeature::new(file(&dir), HotkeyPlatform::Other))
        .feature(Listener(count.clone()))
        .build()
        .unwrap();
    k.run(
        "hotkeys.setBinding",
        json!({ "scope": "Browse", "command": "refresh", "binding": { "key": "F9" } }),
    )
    .unwrap();
    k.run("hotkeys.reset", Value::Null).unwrap();
    assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 2);
}

struct FailingStore;
impl KeyValueStore for FailingStore {
    fn get(&self, _key: &str) -> Option<String> {
        None
    }
    fn set(&self, _key: &str, _value: &str) -> io::Result<()> {
        Err(io::Error::other("read-only disk"))
    }
    fn delete(&self, _key: &str) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_failed_write_is_visible_and_the_keymap_still_changes_in_memory() {
    let mut k = kernel(Arc::new(FailingStore), HotkeyPlatform::Other);
    k.run(
        "hotkeys.setBinding",
        json!({ "scope": "Browse", "command": "refresh", "binding": { "key": "F9" } }),
    )
    .unwrap();
    assert_eq!(
        state(&k).resolve(&key("F9"), HotkeyScope::Browse),
        Some(HotkeyCommand::Refresh)
    );
    assert!(state(&k)
        .save_error()
        .is_some_and(|e| e.contains("read-only disk")));
    assert_eq!(
        k.run("hotkeys.saveFailed", json!("x")),
        Err(CommandError::Forbidden)
    );
    // The next change starts clean.
    k.run("hotkeys.reset", Value::Null).unwrap();
    assert!(state(&k).save_error().is_some(), "the reset write fails too");
}

#[test]
fn reset_also_removes_entries_this_version_does_not_understand() {
    let dir = tempfile::tempdir().unwrap();
    let blob = json!([{ "scope": "Timeline", "command": "teleport", "binding": { "key": "Q" } }]).to_string();
    std::fs::write(
        dir.path().join("hotkeys.json"),
        json!({ STORAGE_KEY: blob }).to_string(),
    )
    .unwrap();
    let store = file(&dir);
    let mut k = kernel(store.clone(), HotkeyPlatform::Other);
    k.run("hotkeys.reset", Value::Null).unwrap();
    assert_eq!(store.get(STORAGE_KEY).as_deref(), Some("[]"));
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
fn a_later_successful_change_clears_the_save_error() {
    let store = Arc::new(FlakyStore {
        fail: std::sync::atomic::AtomicBool::new(true),
    });
    let mut k = kernel(store.clone(), HotkeyPlatform::Other);
    k.run(
        "hotkeys.setBinding",
        json!({ "scope": "Browse", "command": "refresh", "binding": { "key": "F9" } }),
    )
    .unwrap();
    assert!(state(&k).save_error().is_some());
    store.fail.store(false, std::sync::atomic::Ordering::SeqCst);
    k.run(
        "hotkeys.setBinding",
        json!({ "scope": "Browse", "command": "refresh", "binding": { "key": "F8" } }),
    )
    .unwrap();
    assert_eq!(state(&k).save_error(), None);
    store.fail.store(true, std::sync::atomic::Ordering::SeqCst);
    k.run("hotkeys.reset", Value::Null).unwrap();
    store.fail.store(false, std::sync::atomic::Ordering::SeqCst);
    k.run("hotkeys.reset", Value::Null).unwrap();
    assert_eq!(state(&k).save_error(), None);
}
