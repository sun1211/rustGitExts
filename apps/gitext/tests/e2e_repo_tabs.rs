//! P8-04d: the open repositories as tabs in the left panel (`repo-objects-tree.tsx` `renderRepoRow`, `App.tsx` `closeRepository` and
//! `showDashboard`, `mac-components.test.ts`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

fn repo(folder: &str, subjects: &[&str]) -> TempRepo {
    let repo = TempRepo::in_folder(folder).unwrap();
    for (n, subject) in subjects.iter().enumerate() {
        repo.commit_file(&format!("f{n}.txt"), "x\n", subject).unwrap();
    }
    repo
}

/// The app with `alpha` and `beta` open; `beta` was opened last and is shown.
fn both(alpha: &TempRepo, beta: &TempRepo) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: alpha.env(),
        args: vec![alpha.path().to_string_lossy().into_owned()],
        data_dir: Some(temp_dir("repo-tabs").unwrap()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": 1280.0, "height": 773.0 }))
        .unwrap();
    shows(&mut app, "alpha", &["Alpha two", "Alpha one"]);
    open(&mut app, beta);
    shows(&mut app, "beta", &["Beta two", "Beta one"]);
    app
}

fn open(app: &mut App, repo: &TempRepo) {
    app.call("ui.drop", json!({ "path": repo.path() })).unwrap();
}

/// The window shows repository `name` with exactly these commits.
fn shows(app: &mut App, name: &str, commits: &[&str]) {
    app.wait_for(&format!("{name} with {commits:?}"), |n: &[Node]| {
        let rows: Vec<&str> = n
            .iter()
            .filter(|x| x.id == "row-commit")
            .filter_map(|x| x.label.as_deref())
            .collect();
        n.iter()
            .any(|x| x.id == "toolbar-repo" && x.label.as_deref() == Some(name))
            && rows == commits
    })
    .unwrap();
    app.wait_idle().unwrap();
}

fn tabs(app: &mut App) -> Vec<String> {
    app.labels_of_all("repo-tab").unwrap()
}

fn gone(app: &mut App, id: &str) {
    app.wait_for(&format!("{id} gone"), |n| n.iter().all(|x| x.id != id))
        .unwrap();
}

#[test]
fn rt_01_a_tab_per_repository_and_nothing_of_one_shows_in_the_other() {
    let (alpha, beta) = (
        repo("alpha", &["Alpha one", "Alpha two"]),
        repo("beta", &["Beta one", "Beta two"]),
    );
    let mut app = both(&alpha, &beta);
    assert_eq!(tabs(&mut app), ["alpha", "beta"]);
    // 1. A filter typed in beta, and a commit selected there.
    app.click_id("toolbar-search").unwrap();
    app.call("ui.text", json!({ "text": "Beta one" })).unwrap();
    shows(&mut app, "beta", &["Beta one"]);
    app.click_id_with_label("row-commit", "Beta one").unwrap();
    // 2. alpha has its own whole history and an empty field.
    app.click_id_with_label("repo-tab", "alpha").unwrap();
    shows(&mut app, "alpha", &["Alpha two", "Alpha one"]);
    assert_eq!(app.label_of("toolbar-search").unwrap().as_deref(), Some(""));
    assert_eq!(tabs(&mut app), ["alpha", "beta"], "the order stays");
    // 3. Back in beta the view starts anew, as the original's does.
    app.click_id_with_label("repo-tab", "beta").unwrap();
    shows(&mut app, "beta", &["Beta two", "Beta one"]);
    assert_eq!(app.label_of("toolbar-search").unwrap().as_deref(), Some(""));
    assert!(app.quit().unwrap());
}

#[test]
fn rt_02_the_dashboard_closes_nothing() {
    let (alpha, beta) = (
        repo("alpha", &["Alpha one", "Alpha two"]),
        repo("beta", &["Beta one", "Beta two"]),
    );
    let mut app = both(&alpha, &beta);
    app.click_id("toolbar-repo").unwrap();
    app.click_id("repo-popover-dashboard").unwrap();
    app.wait_for_id("dashboard").unwrap();
    assert!(
        !app.has_id("confirm-dialog").unwrap(),
        "nothing closes, nothing is asked"
    );
    open(&mut app, &alpha);
    shows(&mut app, "alpha", &["Alpha two", "Alpha one"]);
    assert_eq!(tabs(&mut app), ["alpha", "beta"]);
    assert!(app.quit().unwrap());
}

#[test]
fn rt_03_closing_asks_and_falls_back_to_the_repository_that_stays() {
    let (alpha, beta, gamma) = (
        repo("alpha", &["Alpha one", "Alpha two"]),
        repo("beta", &["Beta one", "Beta two"]),
        repo("gamma", &["Gamma one"]),
    );
    let mut app = both(&alpha, &beta);
    open(&mut app, &gamma);
    shows(&mut app, "gamma", &["Gamma one"]);
    let close = |app: &mut App, name: &str| {
        app.click_id_with_label("repo-tab-close", &format!("Close {name}"))
            .unwrap();
        let asked = app.wait_for_id("confirm-question").unwrap().label.unwrap();
        assert_eq!(asked, format!("Close \"{name}\"?"));
        app.click_id("dialog-ok").unwrap();
        gone(app, "confirm-dialog");
    };
    // 1. A tab in the background: the one shown stays.
    close(&mut app, "alpha");
    shows(&mut app, "gamma", &["Gamma one"]);
    assert_eq!(tabs(&mut app), ["beta", "gamma"]);
    // 2. The one shown: the other takes its place; the last one leaves the Dashboard.
    close(&mut app, "gamma");
    shows(&mut app, "beta", &["Beta two", "Beta one"]);
    assert_eq!(tabs(&mut app), ["beta"]);
    close(&mut app, "beta");
    app.wait_for_id("dashboard").unwrap();
    assert!(app.quit().unwrap());
}

/// A folder dropped on the window while a commit message is being written: the message is not lost and does not go to the other repository.
#[test]
fn rt_04_a_half_written_commit_message_waits_in_its_own_repository() {
    let (alpha, beta) = (
        repo("alpha", &["Alpha one", "Alpha two"]),
        repo("beta", &["Beta one", "Beta two"]),
    );
    let mut app = both(&alpha, &beta);
    app.click_id("toolbar-commit").unwrap();
    app.wait_for_id("commit-message").unwrap();
    app.type_into("commit-message", "Half written").unwrap();
    open(&mut app, &alpha);
    shows(&mut app, "alpha", &["Alpha two", "Alpha one"]);
    assert!(
        !app.has_id("commit-dialog").unwrap(),
        "beta's dialog is not over alpha"
    );
    app.click_id_with_label("repo-tab", "beta").unwrap();
    app.wait_for("beta's message", |n| {
        n.iter()
            .any(|x| x.id == "commit-message" && x.label.as_deref() == Some("Half written"))
    })
    .unwrap();
    assert!(app.quit().unwrap());
}

/// Each view is built anew (`key={repoPath}`), so it starts at its first row: how far one history was scrolled says nothing about another.
#[test]
fn rt_05_a_scrolled_history_does_not_scroll_the_other_repository() {
    let subjects = |name: &str| -> Vec<String> { (1..=60).map(|n| format!("{name} {n}")).collect() };
    let make = |name: &str| {
        let all = subjects(name);
        repo(name, &all.iter().map(String::as_str).collect::<Vec<_>>())
    };
    let (alpha, beta) = (make("alpha"), make("beta"));
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: alpha.env(),
        args: vec![alpha.path().to_string_lossy().into_owned()],
        data_dir: Some(temp_dir("repo-tabs-scroll").unwrap()),
    })
    .unwrap();
    let first_row = |app: &mut App, subject: &str| {
        app.wait_for(subject, |n: &[Node]| {
            n.iter()
                .any(|x| x.id == "row-commit" && x.label.as_deref() == Some(subject))
        })
        .unwrap();
        app.wait_idle().unwrap();
    };
    first_row(&mut app, "alpha 60");
    open(&mut app, &beta);
    first_row(&mut app, "beta 60");
    // Beta is read to its end; alpha, never scrolled, still shows its newest commit.
    app.scroll_id("grid-rows", 5000.0).unwrap();
    first_row(&mut app, "beta 1");
    app.click_id_with_label("repo-tab", "alpha").unwrap();
    first_row(&mut app, "alpha 60");
    // And beta starts at its first row again.
    app.click_id_with_label("repo-tab", "beta").unwrap();
    first_row(&mut app, "beta 60");
    assert!(app.quit().unwrap());
}
