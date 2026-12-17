//! The global config scope on real git. Own test binary: it points `GIT_CONFIG_GLOBAL` at a temp file for the whole
//! process, so the user's real `~/.gitconfig` is never touched.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use gx_feature_settings::{SettingsFeature, SettingsState};
use gx_platform::JsonFileStore;
use gx_test_support::TestKernel;
use serde_json::json;

#[test]
fn set_and_unset_a_global_value_use_the_global_file_only() {
    let dir = tempfile::tempdir().unwrap();
    let global = dir.path().join("global.gitconfig");
    std::fs::write(&global, "").unwrap();
    // Single test in this binary: no other thread reads the environment meanwhile.
    std::env::set_var("GIT_CONFIG_GLOBAL", &global);
    std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");

    let store = Arc::new(JsonFileStore::open(dir.path().join("settings.json")));
    let mut k = TestKernel::builder()
        .feature(SettingsFeature::new(store))
        .build()
        .unwrap();

    k.run(
        "settings.setConfig",
        json!({ "key": "gitext.sample", "value": "g", "scope": "global" }),
    )
    .unwrap();
    let text = std::fs::read_to_string(&global).unwrap();
    assert!(text.contains("sample = g"), "{text}");
    let state = k.kernel.view().slice::<SettingsState>().unwrap().clone();
    assert_eq!(state.config().scope.as_deref(), Some("global"));
    assert!(state
        .config()
        .entries
        .iter()
        .any(|e| e.key == "gitext.sample" && e.value == "g"));
    // The argv carries `--global`.
    assert_eq!(
        k.runner.calls()[0],
        vec![
            "config".to_owned(),
            "--global".to_owned(),
            "gitext.sample".to_owned(),
            "g".to_owned()
        ]
    );

    k.run(
        "settings.unsetConfig",
        json!({ "key": "gitext.sample", "scope": "global" }),
    )
    .unwrap();
    assert!(!std::fs::read_to_string(&global).unwrap().contains("sample"));
}
