//! E2E suite `perf_marks` (RES-M2): `GITEXT_PERF_LOG` makes the app write when each phase of its start and of an open was reached.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions};
use gx_test_support::TempRepo;

const START: [&str; 5] = [
    "main_entered",
    "git_found",
    "kernel_ready",
    "window_created",
    "first_frame",
];

/// Starts the app with the marks on (`log`) or off, on a repository or on the Dashboard.
fn launch(log: Option<&Path>, repo: Option<&TempRepo>) -> App {
    let mut env = repo.map(TempRepo::env).unwrap_or_default();
    env.extend(log.map(|path| ("GITEXT_PERF_LOG".to_owned(), path.to_string_lossy().into_owned())));
    launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env,
        args: repo
            .map(|r| r.path().to_string_lossy().into_owned())
            .into_iter()
            .collect(),
        data_dir: None,
    })
    .unwrap()
}

fn log_file(name: &str) -> PathBuf {
    temp_dir(name).unwrap().join("perf.txt")
}

/// The marks in the order they were written.
fn marks(log: &Path) -> Vec<(String, f64)> {
    let text = std::fs::read_to_string(log).unwrap();
    text.lines()
        .map(|line| line.split_once(' ').unwrap())
        .map(|(name, at)| (name.to_owned(), at.parse().unwrap()))
        .collect()
}

fn names(marks: &[(String, f64)]) -> Vec<&str> {
    marks.iter().map(|(name, _)| name.as_str()).collect()
}

fn small_repo() -> TempRepo {
    let repo = TempRepo::in_folder("perf-marks-secret-name").unwrap();
    repo.commit_file("a.txt", "one\n", "First secret subject")
        .unwrap();
    repo.commit_file("a.txt", "two\n", "Second secret subject")
        .unwrap();
    repo
}

#[test]
fn pm_01_a_start_writes_the_start_marks_in_order() {
    let log = log_file("perf-start");
    let mut app = launch(Some(&log), None);
    app.wait_for_id("dashboard-open").unwrap();
    let marks = marks(&log);
    assert_eq!(names(&marks), START);
    assert!(marks.windows(2).all(|pair| pair[0].1 <= pair[1].1), "{marks:?}");
}

#[test]
fn pm_02_opening_a_repo_writes_repo_opened_then_first_rows() {
    let (repo, log) = (small_repo(), log_file("perf-repo"));
    let mut app = launch(Some(&log), Some(&repo));
    app.wait_for_id("row-commit").unwrap();
    app.wait_settled().unwrap();
    let marks = marks(&log);
    let names = names(&marks);
    let at = |name: &str| names.iter().position(|n| *n == name).unwrap();
    assert!(at("repo_opened") < at("first_rows"), "{names:?}");
    // Each of these once, although the window went on drawing.
    for name in ["repo_opened", "first_rows", "status_ready"] {
        assert_eq!(
            names.iter().filter(|n| **n == name).count(),
            1,
            "{name} in {names:?}"
        );
    }
    // A diff on screen is a mark too.
    app.click_id_with_label("row-commit", "First secret subject")
        .unwrap();
    app.click_id("tab-diff").unwrap();
    app.click_id_with_label("diff-file-row", "a.txt").unwrap();
    app.wait_settled().unwrap();
    let text = std::fs::read_to_string(&log).unwrap();
    assert!(text.lines().any(|line| line.starts_with("diff_ready ")), "{text}");
}

#[test]
fn pm_03_without_the_variable_nothing_is_written() {
    let log = log_file("perf-off");
    let mut app = launch(None, None);
    app.wait_for_id("dashboard-open").unwrap();
    assert!(!log.exists());
}

#[test]
fn pm_04_no_mark_holds_a_path_or_a_value() {
    let (repo, log) = (small_repo(), log_file("perf-private"));
    let mut app = launch(Some(&log), Some(&repo));
    app.wait_for_id("row-commit").unwrap();
    app.wait_settled().unwrap();
    // Every line is a fixed lower-case name and a time.
    let marks = marks(&log);
    assert!(marks.len() >= 8, "{marks:?}");
    let plain = |name: &str| name.chars().all(|c| c.is_ascii_lowercase() || c == '_');
    assert!(marks.iter().all(|(name, _)| plain(name)), "{marks:?}");
    let text = std::fs::read_to_string(&log).unwrap();
    assert!(!text.contains(['/', '=']) && !text.contains("secret"), "{text}");
}
