//! E2E suite `perf_marks` (RES-M2): `GITEXT_PERF_LOG` makes the app write when each phase of its start and of an open was reached.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions};
use gx_test_support::TempRepo;

/// `git_found` is not one of them: git is looked for while the window opens (RES-S1).
const START: [&str; 4] = ["main_entered", "kernel_ready", "window_created", "first_frame"];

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
    // Git is found at some moment of the start, once.
    let deadline = Instant::now() + Duration::from_secs(5);
    while !names(&marks(&log)).contains(&"git_found") && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    let (git, marks): (Vec<_>, Vec<_>) = marks(&log).into_iter().partition(|(name, _)| name == "git_found");
    assert_eq!(git.len(), 1);
    assert_eq!(names(&marks), START);
    assert!(marks.windows(2).all(|pair| pair[0].1 <= pair[1].1), "{marks:?}");
}

// Spec (RES-S1): the first frame does not wait for the search for git; a repository given at the start opens once git is found.
#[test]
fn pm_06_the_first_frame_does_not_wait_for_the_git_probe() {
    let (repo, log) = (small_repo(), log_file("perf-probe"));
    let mut env = repo.env();
    env.push(("GITEXT_PERF_LOG".to_owned(), log.to_string_lossy().into_owned()));
    env.push(("GITEXT_E2E_GIT_PROBE_MS".to_owned(), "2000".to_owned()));
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env,
        args: vec![repo.path().to_string_lossy().into_owned()],
        data_dir: None,
    })
    .unwrap();
    app.wait_for_id("row-commit").unwrap();
    let marks = marks(&log);
    let at = |name: &str| marks.iter().find(|m| m.0 == name).unwrap().1;
    assert!(at("first_frame") < at("git_found"), "{marks:?}");
    assert!(at("git_found") < at("first_rows"), "{marks:?}");
}

// Spec (`main/index.ts`, ARCHITECTURE 9.1 step 4): without git the person is told so in an error box, and the app ends.
#[test]
fn pm_07_without_git_the_app_says_so_and_ends() {
    let dir = temp_dir("perf-no-git").unwrap();
    let told = dir.join("told.txt");
    let start = |args: &[&str]| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_gitext"))
            .args(args)
            .env("GITEXT_CONFIG_DIR", dir.join("config"))
            .env("GITEXT_SECURE_STORE", "memory")
            .env("GITEXT_E2E_NO_GIT", "1")
            .env("GITEXT_E2E_ERROR_BOX", &told)
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                return status;
            }
            if Instant::now() > deadline {
                let _ = child.kill();
                panic!("the app without git still runs");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    assert!(!start(&[]).success());
    assert_eq!(
        std::fs::read_to_string(&told).unwrap(),
        "git was not found on this system. Install git >= 2.43 (see docs/architect.md §2.2) and restart GitExt."
    );
    // The smoke run of a package check fails as well.
    assert!(!start(&["--smoke-exit"]).success());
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
