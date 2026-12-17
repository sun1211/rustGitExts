//! P3-02 recent tests. `$SRC` has no unit file for `RepoHistoryService` (the pure functions are ported and tested in
//! `libs/repo-model`), so every case here is written from the spec: ordering, favourites, categories, clear,
//! persistence, corrupt file, unknown keys, write failure. `fixtures/data/v1.2` does not exist (P0-04 BLOCKED).
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use gx_feature_recent::{RecentFeature, RecentState, CHANGED_EVENT, CLEARED_EVENT, STORAGE_KEY};
use gx_kernel::CommandError;
use gx_platform::{JsonFileStore, KeyValueStore};
use gx_test_support::TestKernel;
use serde_json::{json, Value};

fn file(dir: &tempfile::TempDir) -> Arc<JsonFileStore> {
    Arc::new(JsonFileStore::open(dir.path().join("repositories.json")))
}

fn kernel(store: Arc<dyn KeyValueStore>) -> TestKernel {
    TestKernel::builder()
        .feature(RecentFeature::new(store))
        .build()
        .unwrap()
}

fn state(k: &TestKernel) -> RecentState {
    k.kernel.view().slice::<RecentState>().unwrap().clone()
}

fn paths(k: &TestKernel) -> Vec<String> {
    state(k).all().iter().map(|e| e.path.clone()).collect()
}

/// Opens each path, moving the fake clock one second between them (so "newest first" is decided by time).
fn open_all(k: &mut TestKernel, list: &[&str]) {
    for path in list {
        k.run("recent.recordOpened", json!(path)).unwrap();
        k.clock.advance(1000);
    }
}

#[test]
fn opening_puts_a_repository_first_with_the_clock_time_and_reopening_moves_it_up() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel(file(&dir));
    let t0 = k.kernel.now_ms();
    open_all(&mut k, &["/a", "/b", "/c"]);
    assert_eq!(paths(&k), vec!["/c", "/b", "/a"]);
    assert_eq!(state(&k).all()[2].last_opened_at.as_i64(), Some(t0));
    k.run("recent.recordOpened", json!("/a")).unwrap();
    assert_eq!(paths(&k), vec!["/a", "/c", "/b"]);
    assert_eq!(state(&k).all().len(), 3, "no duplicate entry");
}

#[test]
fn favourites_come_first_and_the_flag_survives_reopening() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel(file(&dir));
    open_all(&mut k, &["/a", "/b", "/c"]);
    k.run("recent.setFavorite", json!({ "path": "/a", "favorite": true }))
        .unwrap();
    assert_eq!(paths(&k), vec!["/a", "/c", "/b"]);
    k.run("recent.recordOpened", json!("/a")).unwrap();
    assert!(state(&k).all()[0].is_favorite);
    k.run("recent.setFavorite", json!({ "path": "/a", "favorite": false }))
        .unwrap();
    assert!(!state(&k).all().iter().any(|e| e.is_favorite));
}

#[test]
fn recent_is_capped_at_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel(file(&dir));
    open_all(&mut k, &["/a", "/b", "/c", "/d"]);
    let top: Vec<String> = state(&k).recent(2).iter().map(|e| e.path.clone()).collect();
    assert_eq!(top, vec!["/d", "/c"]);
    assert_eq!(state(&k).recent(0).len(), 0);
}

#[test]
fn remove_forgets_one_repository_and_an_unknown_path_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let store = file(&dir);
    let mut k = kernel(store.clone());
    open_all(&mut k, &["/a", "/b"]);
    k.run("recent.remove", json!("/a")).unwrap();
    assert_eq!(paths(&k), vec!["/b"]);
    let written = store.get(STORAGE_KEY);
    k.run("recent.remove", json!("/ghost")).unwrap();
    assert_eq!(store.get(STORAGE_KEY), written, "no write for a no-op");
}

#[test]
fn categories_can_be_set_renamed_and_cleared() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel(file(&dir));
    open_all(&mut k, &["/a", "/b"]);
    k.run("recent.setCategory", json!({ "path": "/a", "category": "Work" }))
        .unwrap();
    k.run("recent.setCategory", json!({ "path": "/b", "category": "Work" }))
        .unwrap();
    k.run("recent.renameCategory", json!({ "from": "Work", "to": "Job" }))
        .unwrap();
    assert!(state(&k)
        .all()
        .iter()
        .all(|e| e.category.as_deref() == Some("Job")));
    k.run("recent.setCategory", json!({ "path": "/a" })).unwrap();
    assert_eq!(
        state(&k).all().iter().find(|e| e.path == "/a").unwrap().category,
        None
    );
    // Renaming to nothing ungroups.
    k.run("recent.renameCategory", json!({ "from": "Job", "to": "" }))
        .unwrap();
    assert!(state(&k).all().iter().all(|e| e.category.is_none()));
}

#[test]
fn clear_without_a_category_keeps_only_pinned_repositories() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel(file(&dir));
    open_all(&mut k, &["/a", "/b", "/c"]);
    k.run("recent.setFavorite", json!({ "path": "/b", "favorite": true }))
        .unwrap();
    k.run("recent.clear", Value::Null).unwrap();
    assert_eq!(paths(&k), vec!["/b"]);
}

#[test]
fn clear_with_a_category_forgets_only_that_group_even_pinned_ones() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel(file(&dir));
    open_all(&mut k, &["/a", "/b", "/c"]);
    k.run("recent.setCategory", json!({ "path": "/a", "category": "OSS" }))
        .unwrap();
    k.run("recent.setCategory", json!({ "path": "/b", "category": "OSS" }))
        .unwrap();
    k.run("recent.setFavorite", json!({ "path": "/b", "favorite": true }))
        .unwrap();
    k.run("recent.clear", json!("OSS")).unwrap();
    assert_eq!(paths(&k), vec!["/c"]);
}

#[test]
fn the_history_is_stored_in_the_v1_2_shape_and_a_new_kernel_reads_it_back() {
    let dir = tempfile::tempdir().unwrap();
    let store = file(&dir);
    let mut k = kernel(store.clone());
    open_all(&mut k, &["/a"]);
    k.run("recent.setCategory", json!({ "path": "/a", "category": "Work" }))
        .unwrap();
    k.run("recent.setFavorite", json!({ "path": "/a", "favorite": true }))
        .unwrap();
    let stored: Value = serde_json::from_str(&store.get(STORAGE_KEY).unwrap()).unwrap();
    assert_eq!(
        stored,
        json!([{ "path": "/a", "isFavorite": true, "lastOpenedAt": 1_700_000_000_000_i64, "category": "Work" }])
    );
    let again = kernel(file(&dir));
    assert_eq!(state(&again).all(), state(&k).all());
}

#[test]
fn a_file_written_by_v1_2_shows_its_values_and_keeps_unknown_keys_on_a_favourite_toggle() {
    let dir = tempfile::tempdir().unwrap();
    let blob = json!([
        { "path": "/old", "isFavorite": false, "lastOpenedAt": 5, "category": "Work", "futureKey": 1 },
        { "path": "/pinned", "isFavorite": true, "lastOpenedAt": 1 },
        { "path": 7 }
    ])
    .to_string();
    std::fs::write(
        dir.path().join("repositories.json"),
        json!({ STORAGE_KEY: blob, "other": "kept" }).to_string(),
    )
    .unwrap();
    let store = file(&dir);
    let mut k = kernel(store.clone());
    assert_eq!(
        paths(&k),
        vec!["/pinned", "/old"],
        "the malformed entry is dropped, favourites first"
    );
    k.run("recent.setFavorite", json!({ "path": "/old", "favorite": true }))
        .unwrap();
    let written: Vec<Value> = serde_json::from_str(&store.get(STORAGE_KEY).unwrap()).unwrap();
    assert!(
        written
            .iter()
            .any(|e| e["path"] == "/old" && e["futureKey"] == 1 && e["category"] == "Work"),
        "{written:?}"
    );
    let on_disk: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.path().join("repositories.json")).unwrap())
            .unwrap();
    assert_eq!(on_disk["other"], json!("kept"));
}

#[test]
fn a_corrupt_history_is_empty_and_the_file_is_untouched_until_the_first_change() {
    let dir = tempfile::tempdir().unwrap();
    let original = json!({ STORAGE_KEY: "[{ broken" }).to_string();
    std::fs::write(dir.path().join("repositories.json"), &original).unwrap();
    let mut k = kernel(file(&dir));
    assert!(paths(&k).is_empty());
    assert_eq!(
        std::fs::read_to_string(dir.path().join("repositories.json")).unwrap(),
        original
    );
    open_all(&mut k, &["/a"]);
    assert_eq!(paths(&k), vec!["/a"]);
}

#[test]
fn changes_emit_the_changed_event_and_a_full_clear_also_emits_cleared() {
    struct Listener(Arc<AtomicUsize>, Arc<AtomicUsize>);
    impl gx_kernel::Feature for Listener {
        fn id(&self) -> &'static str {
            "listener"
        }
        fn kind(&self) -> gx_kernel::FeatureKind {
            gx_kernel::FeatureKind::Domain
        }
        fn install(&self, ins: &mut gx_kernel::Installer<'_>) -> Result<(), gx_kernel::InstallError> {
            let changed = Arc::clone(&self.0);
            ins.subscribe(
                CHANGED_EVENT,
                Arc::new(move |_v, _e| {
                    changed.fetch_add(1, Ordering::SeqCst);
                    Vec::new()
                }),
            );
            let cleared = Arc::clone(&self.1);
            ins.subscribe(
                CLEARED_EVENT,
                Arc::new(move |_v, _e| {
                    cleared.fetch_add(1, Ordering::SeqCst);
                    Vec::new()
                }),
            );
            Ok(())
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let (changed, cleared) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let mut k = TestKernel::builder()
        .feature(RecentFeature::new(file(&dir)))
        .feature(Listener(changed.clone(), cleared.clone()))
        .build()
        .unwrap();
    open_all(&mut k, &["/a", "/b"]);
    assert_eq!(
        (changed.load(Ordering::SeqCst), cleared.load(Ordering::SeqCst)),
        (2, 0)
    );
    k.run("recent.clear", json!("none-such")).unwrap();
    assert_eq!(
        cleared.load(Ordering::SeqCst),
        0,
        "a category clear leaves the OS list alone"
    );
    k.run("recent.clear", Value::Null).unwrap();
    assert_eq!(cleared.load(Ordering::SeqCst), 1);
}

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
fn a_failed_write_is_visible_and_the_list_still_changes_in_memory() {
    let mut k = kernel(Arc::new(FailingStore));
    open_all(&mut k, &["/a"]);
    assert_eq!(paths(&k), vec!["/a"]);
    assert!(state(&k).save_error().is_some_and(|e| e.contains("disk full")));
    assert_eq!(
        k.run("recent.saveFailed", json!("x")),
        Err(CommandError::Forbidden)
    );
}

#[test]
fn parameters_of_the_wrong_shape_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel(file(&dir));
    assert!(matches!(
        k.run("recent.recordOpened", json!(5)),
        Err(CommandError::InvalidParams(_))
    ));
    assert!(matches!(
        k.run("recent.setFavorite", json!({ "path": "/a" })),
        Err(CommandError::InvalidParams(_))
    ));
    assert!(matches!(
        k.run("recent.renameCategory", json!({ "from": "a" })),
        Err(CommandError::InvalidParams(_))
    ));
}

/// Counts writes; fails them while `fail` is set.
struct CountingStore {
    sets: AtomicUsize,
    fail: std::sync::atomic::AtomicBool,
}
impl KeyValueStore for CountingStore {
    fn get(&self, _key: &str) -> Option<String> {
        None
    }
    fn set(&self, _key: &str, _value: &str) -> io::Result<()> {
        self.sets.fetch_add(1, Ordering::SeqCst);
        if self.fail.load(Ordering::SeqCst) {
            return Err(io::Error::other("disk full"));
        }
        Ok(())
    }
    fn delete(&self, _key: &str) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_command_that_changes_nothing_writes_nothing() {
    let store = Arc::new(CountingStore {
        sets: AtomicUsize::new(0),
        fail: std::sync::atomic::AtomicBool::new(false),
    });
    let mut k = kernel(store.clone());
    k.run("recent.remove", json!("/ghost")).unwrap();
    k.run(
        "recent.setFavorite",
        json!({ "path": "/ghost", "favorite": true }),
    )
    .unwrap();
    k.run("recent.setCategory", json!({ "path": "/ghost", "category": "x" }))
        .unwrap();
    k.run("recent.renameCategory", json!({ "from": "x", "to": "y" }))
        .unwrap();
    k.run("recent.clear", Value::Null).unwrap();
    assert_eq!(store.sets.load(Ordering::SeqCst), 0);
    k.run("recent.recordOpened", json!("/a")).unwrap();
    assert_eq!(store.sets.load(Ordering::SeqCst), 1);
}

#[test]
fn a_later_successful_write_clears_the_save_error() {
    let store = Arc::new(CountingStore {
        sets: AtomicUsize::new(0),
        fail: std::sync::atomic::AtomicBool::new(true),
    });
    let mut k = kernel(store.clone());
    k.run("recent.recordOpened", json!("/a")).unwrap();
    assert!(state(&k).save_error().is_some());
    store.fail.store(false, Ordering::SeqCst);
    k.run("recent.recordOpened", json!("/b")).unwrap();
    assert_eq!(state(&k).save_error(), None);
}

/// Stands in for the workspace feature: a command that announces an opened repository (the shared contract is only
/// the event name and its `path` payload, I4).
struct Announcer;
struct Announce;
impl gx_kernel::Command for Announce {
    const ID: &'static str = "probe.announce";
    type Params = Value;
    type Output = ();
    fn metadata() -> gx_kernel::CommandMeta {
        gx_kernel::CommandMeta::basic("probe.announce")
    }
    fn run(ctx: &mut gx_kernel::Ctx<'_>, payload: Value) -> Result<(), CommandError> {
        ctx.emit("Workspace.RepoOpened", None, payload);
        Ok(())
    }
}
impl gx_kernel::Feature for Announcer {
    fn id(&self) -> &'static str {
        "announcer"
    }
    fn kind(&self) -> gx_kernel::FeatureKind {
        gx_kernel::FeatureKind::Domain
    }
    fn install(&self, ins: &mut gx_kernel::Installer<'_>) -> Result<(), gx_kernel::InstallError> {
        ins.command::<Announce>()
    }
}

#[test]
fn a_repository_that_the_workspace_opened_is_recorded() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = TestKernel::builder()
        .feature(RecentFeature::new(file(&dir)))
        .feature(Announcer)
        .build()
        .unwrap();
    k.run("probe.announce", json!({ "path": "/work/a" })).unwrap();
    assert!(k.settle());
    assert_eq!(paths(&k), vec!["/work/a".to_owned()]);
    // A payload without a path records nothing.
    k.run("probe.announce", json!({})).unwrap();
    assert!(k.settle());
    assert_eq!(paths(&k), vec!["/work/a".to_owned()]);
}
