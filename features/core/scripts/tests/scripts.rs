//! P3-02 scripts tests. Ported: `$SRC` `packages/core/test/services/scripts-service.test.ts` (5 cases, tagged
//! `// Ported:`); the rest is written from the spec (rejected entries survive, unknown keys survive, corrupt file,
//! refusals, ids, event hooks). `fixtures/data/v1.2` does not exist (P0-04 BLOCKED): v1.2 files are inline.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io;
use std::sync::{Arc, Mutex};

use gx_feature_scripts::{ScriptsFeature, ScriptsState, STORAGE_KEY};
use gx_kernel::CommandError;
use gx_platform::{JsonFileStore, KeyValueStore, LaunchKind, LaunchRequest, LaunchResult, Launcher};
use gx_scripts_model::ScriptEvent;
use gx_test_support::TestKernel;
use serde_json::{json, Value};

/// Records launches; `supports_script` switches the capability off.
struct FakeLauncher {
    supports_script: bool,
    exit_code: Option<i32>,
    launched: Mutex<Vec<LaunchRequest>>,
}

impl FakeLauncher {
    fn new(supports_script: bool, exit_code: Option<i32>) -> Arc<Self> {
        Arc::new(Self {
            supports_script,
            exit_code,
            launched: Mutex::new(Vec::new()),
        })
    }
}

impl Launcher for FakeLauncher {
    fn supports(&self, kind: LaunchKind) -> bool {
        self.supports_script && kind == LaunchKind::Script
    }
    fn launch(&self, request: &LaunchRequest) -> LaunchResult {
        self.launched.lock().unwrap().push(request.clone());
        LaunchResult {
            exit_code: self.exit_code,
        }
    }
}

fn kernel_with(store: Arc<dyn KeyValueStore>, launcher: &Arc<FakeLauncher>) -> TestKernel {
    let handle: Arc<dyn Launcher> = launcher.clone();
    TestKernel::builder()
        .feature(ScriptsFeature::new(store))
        .service(handle)
        .build()
        .unwrap()
}

fn file(dir: &tempfile::TempDir) -> Arc<JsonFileStore> {
    Arc::new(JsonFileStore::open(dir.path().join("scripts.json")))
}

fn state(k: &TestKernel) -> ScriptsState {
    k.kernel.view().slice::<ScriptsState>().unwrap().clone()
}

fn names(k: &TestKernel) -> Vec<String> {
    state(k).scripts().iter().map(|s| s.name.clone()).collect()
}

fn new_script(name: &str, command: &str, arguments: &str, event: Option<&str>, enabled: bool) -> Value {
    let mut v = json!({ "name": name, "command": command, "arguments": arguments, "enabled": enabled, "askConfirmation": true, "runInBackground": false });
    if let Some(event) = event {
        v["event"] = json!(event);
    }
    v
}

// Ported: scripts-service.test.ts "adds a script, assigning it an id, and persists it"
#[test]
fn adds_a_script_assigning_it_an_id_and_persists_it() {
    let dir = tempfile::tempdir().unwrap();
    let launcher = FakeLauncher::new(true, Some(0));
    let mut k = kernel_with(file(&dir), &launcher);
    let added = k
        .run(
            "scripts.add",
            new_script("Notify", "notify-send", "hi", None, true),
        )
        .unwrap();
    assert!(!added["id"].as_str().unwrap().is_empty());
    assert_eq!(state(&k).scripts().len(), 1);
    assert_eq!(state(&k).scripts()[0].name, "Notify");
    let reloaded = kernel_with(file(&dir), &launcher);
    assert_eq!(state(&reloaded).scripts(), state(&k).scripts());
}

// Ported: scripts-service.test.ts "update() merges a patch and remove() deletes the script"
#[test]
fn update_merges_a_patch_and_remove_deletes_the_script() {
    let dir = tempfile::tempdir().unwrap();
    let launcher = FakeLauncher::new(true, Some(0));
    let mut k = kernel_with(file(&dir), &launcher);
    let added = k
        .run("scripts.add", new_script("A", "a", "", None, true))
        .unwrap();
    let id = added["id"].as_str().unwrap().to_owned();
    let updated = k.run("scripts.update", json!({ "id": id, "name": "B" })).unwrap();
    assert_eq!(updated["name"], json!("B"));
    assert_eq!(updated["command"], json!("a"));
    assert_eq!(state(&k).scripts().len(), 1);
    assert_eq!(k.run("scripts.remove", json!(id)).unwrap(), json!(true));
    assert!(state(&k).scripts().is_empty());
}

// Ported: scripts-service.test.ts "listForEvent returns only enabled scripts bound to that event"
#[test]
fn for_event_returns_only_enabled_scripts_bound_to_that_event() {
    let dir = tempfile::tempdir().unwrap();
    let launcher = FakeLauncher::new(true, Some(0));
    let mut k = kernel_with(file(&dir), &launcher);
    k.run(
        "scripts.add",
        new_script("on-commit", "a", "", Some("BeforeCommit"), true),
    )
    .unwrap();
    k.run(
        "scripts.add",
        new_script("disabled", "b", "", Some("BeforeCommit"), false),
    )
    .unwrap();
    k.run(
        "scripts.add",
        new_script("on-push", "c", "", Some("BeforePush"), true),
    )
    .unwrap();
    k.run(
        "scripts.add",
        new_script("second-commit", "d", "", Some("BeforeCommit"), true),
    )
    .unwrap();
    let state = state(&k);
    let found: Vec<&str> = state
        .for_event(ScriptEvent::BeforeCommit)
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    // Definition order is kept.
    assert_eq!(found, vec!["on-commit", "second-commit"]);
}

// Ported: scripts-service.test.ts "run() substitutes tokens and launches through the ProcessLauncher"
#[test]
fn run_substitutes_tokens_and_launches_through_the_launcher() {
    let dir = tempfile::tempdir().unwrap();
    let launcher = FakeLauncher::new(true, Some(0));
    let mut k = kernel_with(file(&dir), &launcher);
    let added = k
        .run(
            "scripts.add",
            new_script("greet", "echo", "{RepoName}", None, true),
        )
        .unwrap();
    let id = added["id"].as_str().unwrap().to_owned();
    k.run(
        "scripts.run",
        json!({ "id": id, "context": { "workingDir": "/repo", "repoName": "myrepo" } }),
    )
    .unwrap();
    let launched = launcher.launched.lock().unwrap().clone();
    assert_eq!(
        launched,
        vec![LaunchRequest {
            kind: LaunchKind::Script,
            command: "echo".into(),
            args: vec!["myrepo".into()],
            cwd: Some("/repo".into())
        }]
    );
    let run = state(&k).last_run().cloned().unwrap();
    assert_eq!(
        (run.id.as_str(), run.exit_code, run.error),
        (id.as_str(), Some(0), None)
    );
}

// Ported: scripts-service.test.ts "run() throws when the launcher doesn't support the script kind"
#[test]
fn run_fails_when_the_launcher_does_not_support_the_script_kind() {
    let dir = tempfile::tempdir().unwrap();
    let launcher = FakeLauncher::new(false, Some(0));
    let mut k = kernel_with(file(&dir), &launcher);
    let added = k
        .run("scripts.add", new_script("x", "echo", "", None, true))
        .unwrap();
    k.run(
        "scripts.run",
        json!({ "id": added["id"], "context": { "workingDir": "/repo", "repoName": "r" } }),
    )
    .unwrap();
    assert!(launcher.launched.lock().unwrap().is_empty());
    assert_eq!(
        state(&k).last_run().unwrap().error.as_deref(),
        Some("scripts.unsupported")
    );
}

#[test]
fn run_without_any_launcher_registered_is_the_same_capability_gap() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = TestKernel::builder()
        .feature(ScriptsFeature::new(file(&dir)))
        .build()
        .unwrap();
    let added = k
        .run("scripts.add", new_script("x", "echo", "", None, true))
        .unwrap();
    k.run("scripts.run", json!({ "id": added["id"] })).unwrap();
    assert_eq!(
        state(&k).last_run().unwrap().error.as_deref(),
        Some("scripts.unsupported")
    );
}

#[test]
fn run_of_an_unknown_id_is_refused_before_anything_starts() {
    let dir = tempfile::tempdir().unwrap();
    let launcher = FakeLauncher::new(true, Some(0));
    let mut k = kernel_with(file(&dir), &launcher);
    let r = k.run("scripts.run", json!({ "id": "nope" }));
    assert!(
        matches!(r, Err(CommandError::Failed { ref key, .. }) if key == "scripts.notFound"),
        "{r:?}"
    );
    assert_eq!(k.kernel.job_stats().spawned, 0);
}

#[test]
fn a_failing_script_shows_its_exit_code_and_a_script_that_did_not_start_shows_none() {
    let dir = tempfile::tempdir().unwrap();
    for code in [Some(3), None] {
        let launcher = FakeLauncher::new(true, code);
        let mut k = kernel_with(file(&dir), &launcher);
        let id = k
            .run("scripts.add", new_script("x", "false", "", None, true))
            .unwrap()["id"]
            .clone();
        k.run("scripts.run", json!({ "id": id })).unwrap();
        let run = state(&k).last_run().cloned().unwrap();
        assert_eq!((run.exit_code, run.error), (code, None));
    }
}

#[test]
fn token_values_stay_single_arguments_and_nothing_goes_through_a_shell() {
    let dir = tempfile::tempdir().unwrap();
    let launcher = FakeLauncher::new(true, Some(0));
    let mut k = kernel_with(file(&dir), &launcher);
    let id = k
        .run(
            "scripts.add",
            new_script("m", "git-notify", "-m \"{sSubject}\" {sHash}", None, true),
        )
        .unwrap()["id"]
        .clone();
    let context = json!({ "workingDir": "/r", "repoName": "r", "selected": { "hash": "abc123", "subject": "fix; rm -rf / && echo $HOME" } });
    k.run("scripts.run", json!({ "id": id, "context": context }))
        .unwrap();
    let launched = launcher.launched.lock().unwrap().clone();
    assert_eq!(
        launched[0].args,
        vec![
            "-m".to_owned(),
            "fix; rm -rf / && echo $HOME".to_owned(),
            "abc123".to_owned()
        ]
    );
}

#[test]
fn ids_are_unique_even_when_scripts_are_added_in_the_same_millisecond() {
    let dir = tempfile::tempdir().unwrap();
    let launcher = FakeLauncher::new(true, Some(0));
    let mut k = kernel_with(file(&dir), &launcher);
    for n in 0..60 {
        k.run("scripts.add", new_script(&format!("s{n}"), "x", "", None, true))
            .unwrap();
    }
    let mut ids: Vec<String> = state(&k).scripts().iter().map(|s| s.id.clone()).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 60);
    assert!(ids.iter().all(|id| id.starts_with("script-")));
}

#[test]
fn defaults_for_a_new_script_follow_the_schema() {
    let dir = tempfile::tempdir().unwrap();
    let launcher = FakeLauncher::new(true, Some(0));
    let mut k = kernel_with(file(&dir), &launcher);
    k.run("scripts.add", json!({ "name": "n", "command": "c" }))
        .unwrap();
    let s = state(&k).scripts()[0].clone();
    // Confirmation on by default (a Before* script can be destructive), enabled, foreground, manual-run only.
    assert_eq!(
        (
            s.arguments.as_str(),
            s.event,
            s.enabled,
            s.ask_confirmation,
            s.run_in_background
        ),
        ("", None, true, true, false)
    );
}

#[test]
fn a_script_needs_a_name_and_a_command_and_a_known_event() {
    let dir = tempfile::tempdir().unwrap();
    let store = file(&dir);
    let launcher = FakeLauncher::new(true, Some(0));
    let mut k = kernel_with(store.clone(), &launcher);
    for bad in [
        json!({ "name": "", "command": "c" }),
        json!({ "name": "n", "command": "" }),
        json!({ "command": "c" }),
    ] {
        let r = k.run("scripts.add", bad.clone());
        assert!(
            matches!(r, Err(CommandError::Failed { ref key, .. }) if key == "scripts.invalid"),
            "{bad}: {r:?}"
        );
    }
    let r = k.run(
        "scripts.add",
        json!({ "name": "n", "command": "c", "event": "AfterLunch" }),
    );
    assert!(
        matches!(r, Err(CommandError::Failed { ref key, .. }) if key == "scripts.unknownEvent"),
        "{r:?}"
    );
    let r = k.run(
        "scripts.add",
        json!({ "name": "n", "command": "c", "enabled": "yes" }),
    );
    assert!(matches!(r, Err(CommandError::InvalidParams(_))), "{r:?}");
    assert!(matches!(
        k.run("scripts.add", json!([1])),
        Err(CommandError::InvalidParams(_))
    ));
    assert!(state(&k).scripts().is_empty());
    assert_eq!(
        store.get(STORAGE_KEY),
        None,
        "nothing written for a refused request"
    );
}

#[test]
fn update_can_clear_the_event_and_a_bad_patch_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let launcher = FakeLauncher::new(true, Some(0));
    let mut k = kernel_with(file(&dir), &launcher);
    let id = k
        .run("scripts.add", new_script("a", "a", "", Some("AfterPush"), true))
        .unwrap()["id"]
        .clone();
    k.run("scripts.update", json!({ "id": id, "event": null }))
        .unwrap();
    assert_eq!(state(&k).scripts()[0].event, None);
    let before = state(&k).scripts().to_vec();
    let r = k.run(
        "scripts.update",
        json!({ "id": id, "name": "", "enabled": false }),
    );
    assert!(matches!(r, Err(CommandError::Failed { .. })));
    assert_eq!(state(&k).scripts(), before.as_slice());
    let r = k.run(
        "scripts.update",
        json!({ "id": id, "enabled": false, "command": 5 }),
    );
    assert!(matches!(r, Err(CommandError::InvalidParams(_))));
    assert_eq!(state(&k).scripts(), before.as_slice(), "all or nothing");
    assert!(matches!(
        k.run("scripts.update", json!({ "name": "x" })),
        Err(CommandError::InvalidParams(_))
    ));
}

#[test]
fn update_or_remove_of_an_unknown_id_answers_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    let store = file(&dir);
    let launcher = FakeLauncher::new(true, Some(0));
    let mut k = kernel_with(store.clone(), &launcher);
    assert_eq!(
        k.run("scripts.update", json!({ "id": "ghost", "name": "x" }))
            .unwrap(),
        Value::Null
    );
    assert_eq!(k.run("scripts.remove", json!("ghost")).unwrap(), json!(false));
    assert_eq!(store.get(STORAGE_KEY), None);
}

#[test]
fn entries_this_version_rejects_and_unknown_keys_survive_a_rewrite() {
    let dir = tempfile::tempdir().unwrap();
    let bad = json!({ "id": "x1", "name": "", "command": "c" });
    let good = json!({ "id": "g1", "name": "Good", "command": "c", "futureKey": [1, 2] });
    let blob = json!([good, bad]).to_string();
    std::fs::write(
        dir.path().join("scripts.json"),
        json!({ STORAGE_KEY: blob }).to_string(),
    )
    .unwrap();
    let store = file(&dir);
    let launcher = FakeLauncher::new(true, Some(0));
    let mut k = kernel_with(store.clone(), &launcher);
    assert_eq!(names(&k), vec!["Good".to_owned()]);
    k.run("scripts.update", json!({ "id": "g1", "name": "Better" }))
        .unwrap();
    let written: Vec<Value> = serde_json::from_str(&store.get(STORAGE_KEY).unwrap()).unwrap();
    assert_eq!(written[0]["futureKey"], json!([1, 2]));
    assert_eq!(written[0]["name"], json!("Better"));
    assert_eq!(written[1], bad);
}

#[test]
fn a_corrupt_list_gives_an_empty_list_and_an_error_and_the_file_is_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let original = json!({ STORAGE_KEY: "[{ broken" }).to_string();
    std::fs::write(dir.path().join("scripts.json"), &original).unwrap();
    let launcher = FakeLauncher::new(true, Some(0));
    let k = kernel_with(file(&dir), &launcher);
    assert!(state(&k).scripts().is_empty());
    assert!(state(&k).load_error().is_some());
    assert_eq!(
        std::fs::read_to_string(dir.path().join("scripts.json")).unwrap(),
        original
    );
}

#[test]
fn a_list_that_is_not_an_array_is_empty_without_an_error() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("scripts.json"),
        json!({ STORAGE_KEY: "{\"a\":1}" }).to_string(),
    )
    .unwrap();
    let launcher = FakeLauncher::new(true, Some(0));
    let k = kernel_with(file(&dir), &launcher);
    assert!(state(&k).scripts().is_empty());
    assert_eq!(state(&k).load_error(), None);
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
fn a_failed_write_is_visible_and_only_the_effect_may_report_it() {
    let launcher = FakeLauncher::new(true, Some(0));
    let mut k = kernel_with(Arc::new(FailingStore), &launcher);
    k.run("scripts.add", new_script("a", "a", "", None, true))
        .unwrap();
    assert_eq!(state(&k).scripts().len(), 1);
    assert!(state(&k).save_error().is_some_and(|e| e.contains("disk full")));
    assert_eq!(
        k.run("scripts.saveFailed", json!("x")),
        Err(CommandError::Forbidden)
    );
    assert_eq!(
        k.run(
            "scripts.runFinished",
            json!({ "id": "x", "exitCode": 0, "error": null })
        ),
        Err(CommandError::Forbidden)
    );
}

#[test]
fn a_new_id_never_equals_an_id_already_in_the_list() {
    // The fake clock is fixed, so a fresh kernel makes the same first id again: learn it, then preload a list that
    // already holds it.
    let probe_dir = tempfile::tempdir().unwrap();
    let launcher = FakeLauncher::new(true, Some(0));
    let mut probe = kernel_with(file(&probe_dir), &launcher);
    let first = probe
        .run("scripts.add", new_script("p", "p", "", None, true))
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let second = {
        let id = probe
            .run("scripts.add", new_script("q", "q", "", None, true))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        id
    };
    assert_ne!(first, second);

    // A fresh kernel would make `first` again; the list already holds it, so the add must skip to another id.
    let dir = tempfile::tempdir().unwrap();
    let existing = json!([{ "id": first, "name": "old", "command": "c" }]).to_string();
    std::fs::write(
        dir.path().join("scripts.json"),
        json!({ STORAGE_KEY: existing }).to_string(),
    )
    .unwrap();
    let mut k = kernel_with(file(&dir), &launcher);
    let made = k
        .run("scripts.add", new_script("new", "c", "", None, true))
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(made, first);
    assert_eq!(state(&k).scripts().len(), 2);
}

#[test]
fn a_change_emits_the_changed_event() {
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
                gx_feature_scripts::CHANGED_EVENT,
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
        .feature(ScriptsFeature::new(file(&dir)))
        .feature(Listener(count.clone()))
        .build()
        .unwrap();
    let id = k
        .run("scripts.add", new_script("a", "a", "", None, true))
        .unwrap()["id"]
        .clone();
    k.run("scripts.update", json!({ "id": id, "name": "b" })).unwrap();
    k.run("scripts.remove", id).unwrap();
    assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 3);
}
