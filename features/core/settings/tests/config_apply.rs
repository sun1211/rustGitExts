//! `settings.applyConfig` and the system scope, on real git. Own test binary: it points `GIT_CONFIG_GLOBAL` at a temp file for the whole
//! process and switches the system file off, so the user's real git config is never touched.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Once};

use gx_feature_settings::{SettingsFeature, SettingsState};
use gx_platform::JsonFileStore;
use gx_test_support::{TempRepo, TestKernel};
use serde_json::{json, Value};

static ISOLATE: Once = Once::new();

/// The global and the system config of this process are files of this test, not the user's.
fn isolate() {
    ISOLATE.call_once(|| {
        let dir = tempfile::tempdir().unwrap().keep();
        let global = dir.join("global.gitconfig");
        std::fs::write(&global, "[user]\n\tname = Global Dev\n").unwrap();
        // Why: every test of this binary runs after this call, and none of them changes the variables again.
        std::env::set_var("GIT_CONFIG_GLOBAL", &global);
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
    });
}

fn kernel() -> (TestKernel, tempfile::TempDir) {
    isolate();
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(JsonFileStore::open(dir.path().join("settings.json")));
    let k = TestKernel::builder()
        .feature(SettingsFeature::new(store))
        .build()
        .unwrap();
    (k, dir)
}

fn state(k: &TestKernel) -> SettingsState {
    k.kernel.view().slice::<SettingsState>().unwrap().clone()
}

/// `git config --local --get <key>` in `repo`, or `None` when the key is not set.
fn local(repo: &TempRepo, key: &str) -> Option<String> {
    repo.git(&["config", "--local", "--get", key])
        .ok()
        .map(|text| text.trim().to_owned())
}

fn apply(k: &mut TestKernel, repo: &TempRepo, changes: Value) -> Result<(), String> {
    k.run(
        "settings.applyConfig",
        json!({ "scope": "local", "repoPath": repo.path(), "changes": changes }),
    )
    .map(|_| ())
    .map_err(|e| format!("{e:?}"))
}

/// Spec (`settings-dialog.tsx` `save`): each pending change is written in order (`setConfig`), and a value that is empty removes the key
/// (`unsetConfig`); the scope is read back afterwards, so the page shows what git holds.
#[test]
fn a_batch_writes_values_in_order_and_an_empty_value_removes_the_key() {
    let (mut k, _dir) = kernel();
    let repo = TempRepo::new().unwrap();
    apply(
        &mut k,
        &repo,
        json!([
            { "key": "user.name", "value": "Repo Dev" },
            { "key": "gitext.sample", "value": "x" }
        ]),
    )
    .unwrap();
    assert_eq!(local(&repo, "user.name").as_deref(), Some("Repo Dev"));
    assert_eq!(local(&repo, "gitext.sample").as_deref(), Some("x"));
    // 1. The answer is the local scope as git holds it now.
    let held = state(&k).config().clone();
    assert_eq!(held.scope.as_deref(), Some("local"));
    assert_eq!(held.error, None);
    assert!(held
        .entries
        .iter()
        .any(|e| e.key == "gitext.sample" && e.value == "x"));
    // 2. An empty value removes the key; so does a change without a value.
    apply(
        &mut k,
        &repo,
        json!([{ "key": "gitext.sample", "value": "" }, { "key": "user.name" }]),
    )
    .unwrap();
    assert_eq!(local(&repo, "gitext.sample"), None);
    assert_eq!(local(&repo, "user.name"), None);
    assert_eq!(state(&k).config().error, None);
}

/// Spec (`settings-pages.test.ts` "unsetting a key that was never set is not an error"): `git config --unset` exits 5 for a key that is not
/// there, which is "already as wanted".
#[test]
fn unsetting_a_key_that_was_never_set_is_not_an_error() {
    let (mut k, _dir) = kernel();
    let repo = TempRepo::new().unwrap();
    apply(&mut k, &repo, json!([{ "key": "gitext.never", "value": "" }])).unwrap();
    assert_eq!(state(&k).config().error, None);
}

/// Spec (`save` throws at the first failure with `<key>: <stderr>`): the batch stops there, the words name the key, the keys before it
/// stay written, the ones after it are not tried, and the scope is read back all the same.
#[test]
fn a_refused_change_stops_the_batch_and_names_its_key() {
    let (mut k, _dir) = kernel();
    let repo = TempRepo::new().unwrap();
    // 1. A first change goes in, then a stale lock file makes git refuse every write to the file.
    apply(&mut k, &repo, json!([{ "key": "gitext.before", "value": "1" }])).unwrap();
    std::fs::write(repo.path().join(".git").join("config.lock"), "").unwrap();
    apply(
        &mut k,
        &repo,
        json!([
            { "key": "gitext.first", "value": "1" },
            { "key": "gitext.second", "value": "2" }
        ]),
    )
    .unwrap();
    let held = state(&k).config().clone();
    let words = held.error.expect("the refusal is reported");
    assert!(words.starts_with("gitext.first: "), "{words}");
    // 1a. The words are git's own (its stderr, as the original's `result.stderr.trim()`), not only "exited with code 255".
    assert!(words.contains("could not lock config file"), "{words}");
    assert!(!words.ends_with(char::is_whitespace), "{words:?}");
    // 2. The entries were read back: what was there before is still listed.
    assert!(held.entries.iter().any(|e| e.key == "gitext.before"));
    // 3. Nothing after the refused key was tried.
    std::fs::remove_file(repo.path().join(".git").join("config.lock")).unwrap();
    assert_eq!(local(&repo, "gitext.second"), None);
    assert_eq!(local(&repo, "gitext.first"), None);
}

/// Spec (`save`: `throw new Error(`${key}: ${result.stderr.trim()}`)` where `key` is the registry key, `git:<gitKey>`): a change may carry the
/// words that name it, and a refusal then starts with those words instead of the git key.
#[test]
fn a_refusal_names_the_change_by_its_label_when_it_has_one() {
    let (mut k, _dir) = kernel();
    let repo = TempRepo::new().unwrap();
    std::fs::write(repo.path().join(".git").join("config.lock"), "").unwrap();
    apply(
        &mut k,
        &repo,
        json!([{ "key": "user.name", "value": "x", "label": "git:user.name" }]),
    )
    .unwrap();
    let words = state(&k).config().error.clone().expect("refused");
    assert!(words.starts_with("git:user.name: "), "{words}");
    std::fs::remove_file(repo.path().join(".git").join("config.lock")).unwrap();
}

/// Every answer of the core is a new one, so a dialog that sent a batch can tell that its own answer has arrived even when the entries
/// are the same as before.
#[test]
fn every_answer_has_a_newer_revision() {
    let (mut k, _dir) = kernel();
    let repo = TempRepo::new().unwrap();
    let first = state(&k).config().revision;
    apply(&mut k, &repo, json!([{ "key": "gitext.same", "value": "1" }])).unwrap();
    let second = state(&k).config().revision;
    // 1. The same value again leaves the entries as they were; the answer is newer all the same.
    apply(&mut k, &repo, json!([{ "key": "gitext.same", "value": "1" }])).unwrap();
    let third = state(&k).config().revision;
    assert!(first < second && second < third, "{first} {second} {third}");
    k.run("settings.loadConfig", json!({ "scope": "global" }))
        .unwrap();
    assert!(state(&k).config().revision > third);
}

/// Spec (`getConfigEntries("system")`): the system file can be read and is shown, but nothing is written to it, and neither is the merged
/// view.
#[test]
fn the_system_scope_is_read_only() {
    let (mut k, _dir) = kernel();
    let repo = TempRepo::new().unwrap();
    k.run("settings.loadConfig", json!({ "scope": "system" }))
        .unwrap();
    assert_eq!(state(&k).config().scope.as_deref(), Some("system"));
    assert!(k.runner.calls().iter().any(
        |argv| argv.first().map(String::as_str) == Some("config") && argv.iter().any(|a| a == "--system")
    ));
    for scope in ["system", "effective"] {
        let refused = k.run(
            "settings.applyConfig",
            json!({ "scope": scope, "repoPath": repo.path(), "changes": [{ "key": "gitext.x", "value": "1" }] }),
        );
        assert!(refused.is_err(), "{scope} must refuse a write");
    }
    assert_eq!(local(&repo, "gitext.x"), None);
}

/// A key git cannot take as a name is refused before any process starts, and nothing of the batch is written.
#[test]
fn a_bad_key_refuses_the_whole_batch_before_git_runs() {
    let (mut k, _dir) = kernel();
    let repo = TempRepo::new().unwrap();
    let before = k.runner.calls().len();
    let refused = apply(
        &mut k,
        &repo,
        json!([{ "key": "gitext.fine", "value": "1" }, { "key": "--bad", "value": "2" }]),
    );
    assert!(refused.is_err());
    assert_eq!(k.runner.calls().len(), before, "git was not asked");
    assert_eq!(local(&repo, "gitext.fine"), None);
}

/// The local scope needs the repository's folder.
#[test]
fn the_local_scope_needs_a_repository() {
    let (mut k, _dir) = kernel();
    let refused = k.run(
        "settings.applyConfig",
        json!({ "scope": "local", "changes": [{ "key": "gitext.x", "value": "1" }] }),
    );
    assert!(refused.is_err());
}
