//! The effective config scope and the git version, on real git (the Settings checklist reads both). Own test binary: it points
//! `GIT_CONFIG_GLOBAL` at a temp file for the whole process, so the user's real `~/.gitconfig` is never touched.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use gx_feature_settings::{SettingsFeature, SettingsState};
use gx_platform::JsonFileStore;
use gx_test_support::{TempRepo, TestKernel};
use serde_json::json;

/// Spec (`ChecklistPage`, `getConfigEntries()` without a scope): the entries are the merged view git uses: the repository's own file
/// over the global one; and the page needs the version of the git that answered ("Git is found and its version is supported").
#[test]
fn the_effective_scope_merges_the_repository_over_global_and_reads_the_git_version() {
    let dir = tempfile::tempdir().unwrap();
    let global = dir.path().join("global.gitconfig");
    std::fs::write(
        &global,
        "[user]\n\tname = Global Dev\n\temail = dev@example.com\n[merge]\n\ttool = vimdiff\n",
    )
    .unwrap();
    // Single test in this binary: no other thread reads the environment meanwhile.
    std::env::set_var("GIT_CONFIG_GLOBAL", &global);
    std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
    let repo = TempRepo::new().unwrap();
    repo.git(&["config", "user.name", "Repo Dev"]).unwrap();
    let store = Arc::new(JsonFileStore::open(dir.path().join("settings.json")));
    let mut k = TestKernel::builder()
        .feature(SettingsFeature::new(store))
        .build()
        .unwrap();

    // 1. Without a repository: the global file is what git uses.
    k.run("settings.loadConfig", json!({ "scope": "effective" }))
        .unwrap();
    let state = k.kernel.view().slice::<SettingsState>().unwrap().clone();
    assert_eq!(state.config().scope.as_deref(), Some("effective"));
    let value = |key: &str| {
        state
            .config()
            .entries
            .iter()
            .rev()
            .find(|e| e.key == key)
            .map(|e| e.value.clone())
    };
    assert_eq!(value("user.name").as_deref(), Some("Global Dev"));
    assert_eq!(value("merge.tool").as_deref(), Some("vimdiff"));
    // 2. The version is the number git printed: digits and dots, no "git version" prefix.
    let version = state.config().git_version.clone().unwrap();
    assert!(
        version.chars().next().is_some_and(|c| c.is_ascii_digit()) && version.contains('.'),
        "{version}"
    );
    // 3. The question to git had no scope flag, so the layers merge.
    let asked = k
        .runner
        .calls()
        .into_iter()
        .find(|argv| argv.first().map(String::as_str) == Some("config"))
        .unwrap();
    assert!(
        !asked
            .iter()
            .any(|a| a == "--global" || a == "--local" || a == "--system"),
        "{asked:?}"
    );

    // 4. With the repository: its own value wins and the global-only ones stay.
    k.run(
        "settings.loadConfig",
        json!({ "scope": "effective", "repoPath": repo.path() }),
    )
    .unwrap();
    let state = k.kernel.view().slice::<SettingsState>().unwrap().clone();
    let value = |key: &str| {
        state
            .config()
            .entries
            .iter()
            .rev()
            .find(|e| e.key == key)
            .map(|e| e.value.clone())
    };
    assert_eq!(value("user.name").as_deref(), Some("Repo Dev"));
    assert_eq!(value("merge.tool").as_deref(), Some("vimdiff"));
}

/// A global or local load does not ask for the version (only the checklist needs it).
#[test]
fn only_the_effective_scope_reads_the_git_version() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(JsonFileStore::open(dir.path().join("settings.json")));
    let mut k = TestKernel::builder()
        .feature(SettingsFeature::new(store))
        .build()
        .unwrap();
    k.run("settings.loadConfig", json!({ "scope": "global" }))
        .unwrap();
    let state = k.kernel.view().slice::<SettingsState>().unwrap().clone();
    assert_eq!(state.config().git_version, None);
    assert!(!k
        .runner
        .calls()
        .iter()
        .any(|argv| argv.iter().any(|a| a == "--version")));
}
