//! Spec: `apps/desktop/src/renderer/use-persisted-state.ts`: "`useState` that survives reloads: layout preferences only (splitter
//! sizes, shown toolbars, tab choice), never repository data. Storage can be unavailable or hold junk, so every access is guarded and
//! falls back to `initial`." Every case below is written from that sentence: a value set under a key comes back, also after a restart;
//! junk is the same as nothing; a failing disk does not lose the value for the session.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io;
use std::sync::Arc;

use gx_feature_ui_prefs::{UiPrefsFeature, UiPrefsState, STORAGE_KEY};
use gx_kernel::CommandError;
use gx_platform::{JsonFileStore, KeyValueStore};
use gx_test_support::TestKernel;
use serde_json::{json, Value};

fn file(dir: &tempfile::TempDir) -> Arc<JsonFileStore> {
    Arc::new(JsonFileStore::open(dir.path().join("ui.json")))
}

fn kernel(store: Arc<dyn KeyValueStore>) -> TestKernel {
    TestKernel::builder()
        .feature(UiPrefsFeature::new(store))
        .build()
        .unwrap()
}

fn read(k: &TestKernel, key: &str) -> Option<Value> {
    k.kernel.view().slice::<UiPrefsState>().unwrap().get(key).cloned()
}

fn set(k: &mut TestKernel, key: &str, value: Value) -> Result<(), CommandError> {
    k.run("uiPrefs.set", json!({ "key": key, "value": value }))
        .map(|_| ())
}

#[test]
fn nothing_is_stored_until_something_is_set() {
    let dir = tempfile::tempdir().unwrap();
    let k = kernel(file(&dir));
    assert_eq!(read(&k, "commit.options"), None);
}

#[test]
fn a_value_comes_back_as_it_was_set_and_replaces_the_older_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel(file(&dir));
    set(
        &mut k,
        "commit.options",
        json!({ "signOff": true, "author": "A <a@x.org>" }),
    )
    .unwrap();
    assert_eq!(
        read(&k, "commit.options"),
        Some(json!({ "signOff": true, "author": "A <a@x.org>" }))
    );
    set(&mut k, "commit.options", json!({ "signOff": false })).unwrap();
    assert_eq!(read(&k, "commit.options"), Some(json!({ "signOff": false })));
}

#[test]
fn setting_one_key_keeps_the_others() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel(file(&dir));
    set(&mut k, "commit.options", json!({ "noVerify": true })).unwrap();
    set(&mut k, "commit.messageHistory", json!(["one", "two"])).unwrap();
    set(&mut k, "commit.options", json!({ "noVerify": false })).unwrap();
    assert_eq!(read(&k, "commit.messageHistory"), Some(json!(["one", "two"])));
    assert_eq!(read(&k, "commit.options"), Some(json!({ "noVerify": false })));
    // The file keeps both: after a restart neither is lost.
    k.settle();
    let again = kernel(file(&dir));
    assert_eq!(read(&again, "commit.messageHistory"), Some(json!(["one", "two"])));
    assert_eq!(read(&again, "commit.options"), Some(json!({ "noVerify": false })));
}

#[test]
fn what_was_set_is_there_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut k = kernel(file(&dir));
        set(
            &mut k,
            "commit.options",
            json!({ "gpg": "key", "gpgKey": "ABCD" }),
        )
        .unwrap();
        k.settle();
    }
    // A new kernel on the same file: the value is there, and the file is a JSON object under one key.
    let k = kernel(file(&dir));
    assert_eq!(
        read(&k, "commit.options"),
        Some(json!({ "gpg": "key", "gpgKey": "ABCD" }))
    );
    let raw = file(&dir).get(STORAGE_KEY).unwrap();
    assert!(serde_json::from_str::<Value>(&raw).unwrap().is_object(), "{raw}");
}

#[test]
fn junk_in_the_file_is_the_same_as_nothing_and_the_next_save_repairs_it() {
    for junk in ["not json {", "[1, 2]", "\"text\"", "42", ""] {
        let dir = tempfile::tempdir().unwrap();
        let store = file(&dir);
        store.set(STORAGE_KEY, junk).unwrap();
        let mut k = kernel(store.clone());
        assert_eq!(read(&k, "commit.options"), None, "junk {junk:?}");
        set(&mut k, "commit.options", json!({ "signOff": true })).unwrap();
        k.settle();
        let raw = store.get(STORAGE_KEY).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&raw).unwrap(),
            json!({ "commit.options": { "signOff": true } }),
            "junk {junk:?}"
        );
    }
}

#[test]
fn an_empty_key_or_an_oversized_value_is_refused_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel(file(&dir));
    assert!(matches!(
        set(&mut k, "", json!(1)),
        Err(CommandError::InvalidParams(_))
    ));
    let huge = "x".repeat(70 * 1024);
    assert!(matches!(
        set(&mut k, "commit.messageHistory", json!(huge)),
        Err(CommandError::InvalidParams(_))
    ));
    assert_eq!(read(&k, "commit.messageHistory"), None);
}

/// A store whose writes fail (a full disk).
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
fn a_failing_disk_does_not_lose_the_value_for_the_session() {
    let mut k = kernel(Arc::new(FailingStore));
    set(&mut k, "commit.options", json!({ "signOff": true })).unwrap();
    k.settle();
    assert_eq!(read(&k, "commit.options"), Some(json!({ "signOff": true })));
}

#[test]
fn an_equal_value_does_not_write_again() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct Counting(AtomicUsize);
    impl KeyValueStore for Counting {
        fn get(&self, _key: &str) -> Option<String> {
            None
        }
        fn set(&self, _key: &str, _value: &str) -> io::Result<()> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
        fn delete(&self, _key: &str) -> io::Result<()> {
            Ok(())
        }
    }
    let store = Arc::new(Counting(AtomicUsize::new(0)));
    let mut k = kernel(store.clone());
    set(&mut k, "a", json!([1])).unwrap();
    set(&mut k, "a", json!([1])).unwrap();
    k.settle();
    assert_eq!(store.0.load(Ordering::SeqCst), 1);
}
