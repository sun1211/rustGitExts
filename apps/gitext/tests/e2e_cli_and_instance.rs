//! P7-15: the command line, a second launch and a drop on the window (`$SRC` `apps/desktop/src/main/index.ts`).
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions};
use gx_test_support::TempRepo;
use serde_json::json;

fn launch(repo: &TempRepo, args: &[&str]) -> App {
    launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: args.iter().map(|a| (*a).to_owned()).collect(),
        data_dir: Some(temp_dir("cli").unwrap()),
    })
    .unwrap()
}

fn repo(name: &str, subject: &str) -> TempRepo {
    let repo = TempRepo::in_folder(name).unwrap();
    repo.commit_file("a.txt", "a\n", subject).unwrap();
    repo
}

/// Another launch of the app against the same data folder, from the folder `cwd`; it must end by itself with status 0.
fn launch_again(app: &App, repo: &TempRepo, cwd: &Path, args: &[&str]) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_gitext"))
        .args(args)
        .current_dir(cwd)
        .envs(repo.env())
        .env("GITEXT_CONFIG_DIR", app.data_dir.join("config"))
        .env("HOME", &app.data_dir)
        .env("GITEXT_SECURE_STORE", "memory")
        .env("GITEXT_E2E_BEHIND", "1")
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success());
            return;
        }
        if Instant::now() >= until {
            // Only the process this test started.
            child.kill().unwrap();
            panic!("the second launch kept running");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn ci_01_each_verb_opens_its_window_over_the_repository_of_its_path() {
    let repo = repo("cli-verbs", "First");
    let path = repo.path().to_string_lossy().into_owned();
    for (verb, node) in [
        ("commit", "commit-dialog"),
        ("push", "push-dialog"),
        ("pull", "pull-dialog"),
        ("settings", "settings-dialog"),
    ] {
        let mut app = launch(&repo, &[verb, &path]);
        app.wait_for_id(node).unwrap();
        assert!(app.quit().unwrap(), "{verb}");
    }
    // `fetch` runs at once: with no remote git says so in the progress sheet.
    let mut app = launch(&repo, &["fetch", &path]);
    app.wait_for_id("row-commit").unwrap();
    app.wait_for_id("process-dialog").unwrap();
    assert!(app.quit().unwrap());
}

#[test]
fn ci_02_a_verb_without_a_path_does_nothing_and_a_bare_path_only_browses() {
    let repo = repo("cli-bare", "First");
    let mut app = launch(&repo, &["commit"]);
    app.wait_for_id("dashboard-open").unwrap();
    app.wait_idle().unwrap();
    assert!(!app.has_id("commit-dialog").unwrap());
    assert!(app.quit().unwrap());
    let mut app = launch(&repo, &[&repo.path().to_string_lossy()]);
    app.wait_for_id("row-commit").unwrap();
    app.wait_idle().unwrap();
    assert!(!app.has_id("commit-dialog").unwrap());
    assert!(app.quit().unwrap());
}

#[test]
fn ci_03_a_second_launch_ends_and_the_running_window_opens_its_path() {
    let (first, second) = (repo("cli-one", "In the first"), repo("cli-two", "In the second"));
    let mut app = launch(&first, &[&first.path().to_string_lossy()]);
    app.wait_for_id("row-commit").unwrap();
    assert_eq!(
        app.label_of("row-commit").unwrap().as_deref(),
        Some("In the first")
    );
    // A relative path is the second launch's own: it starts in the folder above.
    let name = second.path().file_name().unwrap().to_string_lossy().into_owned();
    launch_again(&app, &second, second.path().parent().unwrap(), &["commit", &name]);
    app.wait_for_id("commit-dialog").unwrap();
    app.wait_for("the second repository's history", |n| {
        n.iter()
            .any(|x| x.id == "row-commit" && x.label.as_deref() == Some("In the second"))
    })
    .unwrap();
    assert!(app.quit().unwrap());
}

#[test]
fn ci_04_a_dropped_file_opens_its_repository() {
    let repo = repo("cli-drop", "Dropped here");
    let mut app = launch(&repo, &[]);
    app.wait_for_id("dashboard-open").unwrap();
    app.call("ui.drop", json!({ "path": repo.path().join("a.txt") }))
        .unwrap();
    app.wait_for_id("row-commit").unwrap();
    assert_eq!(
        app.label_of("row-commit").unwrap().as_deref(),
        Some("Dropped here")
    );
    assert!(app.quit().unwrap());
}

#[test]
fn ci_05_a_path_that_is_not_there_is_refused_with_an_alert_and_no_verb() {
    let repo = repo("cli-missing", "First");
    let gone = repo.path().join("not-there").to_string_lossy().into_owned();
    let mut app = launch(&repo, &["commit", &gone]);
    app.wait_for_id("alert-dialog").unwrap();
    app.wait_idle().unwrap();
    assert!(!app.has_id("commit-dialog").unwrap());
    assert!(app.quit().unwrap());
}
