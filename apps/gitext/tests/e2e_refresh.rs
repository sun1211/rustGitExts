//! E2E suite `refresh` (card P5-05): what the window does when the repository changes under it, and what the toolbar's Refresh does.
//!
//! Ported from the original `apps/desktop/e2e/auto-refresh.test.ts`, `refresh-fetch-and-focus.test.ts` and `head-jump-on-checkout.test.ts`
//! (the card names three suites; `cargo xtask e2e` runs one target per `--suite`, so the six cases live in this one file). Every outcome
//! is read back from git or from what the window shows (the commit-info hash is what the original reads to see which row is selected).
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use std::path::Path;

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions};
use gx_test_support::TempRepo;
use serde_json::json;

/// The reference window content size.
const WINDOW: (f64, f64) = (1280.0, 773.0);

/// Starts the app on a fresh data folder at the reference size; `env` is the environment the app and the git it runs get.
fn launch(data_dir: &Path, env: Vec<(String, String)>) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env,
        args: vec![],
        data_dir: Some(data_dir.to_path_buf()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": WINDOW.0, "height": WINDOW.1 }))
        .unwrap();
    app.wait_idle().unwrap();
    app
}

/// `git <args>` in `dir` with the environment the app's git has (no global or system config); returns trimmed stdout and fails the test
/// with git's words when git fails.
fn git_in(dir: &Path, env: &[(String, String)], args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?} in {dir:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// Opens `repo` from the Dashboard's folder picker and waits for the toolbar.
fn open_repository(app: &mut App, repo: &Path) {
    app.wait_for_id("dashboard").unwrap();
    app.fake_pick_folder(repo).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("toolbar-commit").unwrap();
    app.wait_idle().unwrap();
}

/// Waits until the commit-info pane shows the commit `id` (its first ten characters): the commit the grid has selected.
fn wait_for_selected(app: &mut App, id: &str, what: &str) {
    let short = id[..10].to_owned();
    app.wait_for(what, |n| {
        n.iter()
            .any(|x| x.id == "commit-info-hash" && x.label.as_deref().is_some_and(|l| l.starts_with(&short)))
    })
    .unwrap_or_else(|e| {
        let seen = app.label_of("commit-info-hash").unwrap();
        panic!("{e}; the commit-info hash reads {seen:?}, wanted {short}");
    });
}

/// Waits until a grid row with this subject exists.
fn wait_for_row(app: &mut App, subject: &str) {
    app.wait_for(&format!("a row for {subject:?}"), |n| {
        n.iter()
            .any(|x| x.id == "row-commit" && x.label.as_deref() == Some(subject))
    })
    .unwrap();
}

/// Case 1 of `auto-refresh`: a commit made outside the app (a terminal) shows in the grid on its own, with no Refresh pressed.
#[test]
fn refresh_01_a_commit_made_outside_shows_without_pressing_refresh() {
    let data = temp_dir("refresh-auto-data").unwrap();
    let repo = TempRepo::in_folder("gitext-e2e-auto-refresh").unwrap();
    repo.commit_file("a.txt", "one\n", "First").unwrap();
    let mut app = launch(&data, repo.env());
    open_repository(&mut app, repo.path());
    wait_for_row(&mut app, "First");
    // 1. A commit from outside the app: nothing is pressed afterwards.
    repo.commit_file("b.txt", "two\n", "Made from the terminal")
        .unwrap();
    // 2. The watcher and its debounce pick it up within ten seconds, as in the original.
    wait_for_row(&mut app, "Made from the terminal");
    assert!(app.quit().unwrap());
}

/// A repository with a remote that has two commits on `main`, opened in the app; returns the first and second commit ids.
struct WithRemote {
    repo: TempRepo,
    origin: std::path::PathBuf,
    first: String,
    second: String,
}

fn with_remote(name: &str) -> WithRemote {
    let origin = temp_dir(&format!("{name}-origin")).unwrap().join("origin.git");
    let repo = TempRepo::in_folder(name).unwrap();
    repo.git(&["init", "-q", "--bare", "-b", "main", origin.to_str().unwrap()])
        .unwrap();
    let first = repo.commit_file("a.txt", "one\n", "First").unwrap();
    let second = repo.commit_file("a.txt", "one\ntwo\n", "Second").unwrap();
    repo.git(&["remote", "add", "origin", origin.to_str().unwrap()])
        .unwrap();
    repo.git(&["push", "-q", "origin", "main"]).unwrap();
    WithRemote {
        repo,
        origin,
        first,
        second,
    }
}

/// Cases 2 and 3 of `refresh-fetch-and-focus`: Refresh fetches every remote (a branch somebody else pushed becomes known), leaves the
/// current branch alone and selects HEAD again; with a remote that cannot be reached it still reloads the local state.
#[test]
fn refresh_02_refresh_fetches_all_remotes_and_returns_to_head() {
    let data = temp_dir("refresh-fetch-data").unwrap();
    let w = with_remote("gitext-e2e-refresh-fetch");
    let env = w.repo.env();
    let mut app = launch(&data, env.clone());
    open_repository(&mut app, w.repo.path());
    wait_for_selected(&mut app, &w.second, "HEAD is selected on open");
    // 1. Somebody else pushes a new branch to the shared remote.
    let other = temp_dir("refresh-fetch-other").unwrap();
    git_in(&other, &env, &["clone", "-q", w.origin.to_str().unwrap(), "."]);
    git_in(&other, &env, &["config", "user.email", "o@example.com"]);
    git_in(&other, &env, &["config", "user.name", "Other"]);
    git_in(&other, &env, &["checkout", "-q", "-b", "teammate/feature"]);
    git_in(&other, &env, &["push", "-q", "origin", "teammate/feature"]);
    // 2. The selection moves away from HEAD, so the jump back can be seen.
    app.click_id_with_label("row-commit", "First").unwrap();
    wait_for_selected(&mut app, &w.first, "the First row is selected");
    // 3. Refresh: the remote branch becomes known, HEAD is selected again, nothing else moved.
    app.click_id("toolbar-refresh").unwrap();
    wait_for_git(w.repo.path(), &env, &["branch", "-r"], |out| {
        out.contains("origin/teammate/feature")
    });
    wait_for_selected(&mut app, &w.second, "HEAD is selected again after Refresh");
    assert_eq!(git_in(w.repo.path(), &env, &["branch", "--show-current"]), "main");
    assert_eq!(git_in(w.repo.path(), &env, &["rev-parse", "HEAD"]), w.second);
    // 4. With the remote gone the local state is still refreshed.
    let gone = other.join("no-such-remote");
    w.repo
        .git(&["remote", "set-url", "origin", gone.to_str().unwrap()])
        .unwrap();
    w.repo.commit_file("b.txt", "x\n", "Offline commit").unwrap();
    app.click_id("toolbar-refresh").unwrap();
    wait_for_row(&mut app, "Offline commit");
    assert!(app.quit().unwrap());
}

/// Runs `git <args>` in `dir` until `ok(stdout)` holds; fails with the last output after 15 s.
fn wait_for_git(dir: &Path, env: &[(String, String)], args: &[&str], ok: impl Fn(&str) -> bool) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(15);
    loop {
        let out = git_in(dir, env, args);
        if ok(&out) {
            return;
        }
        assert!(
            std::time::Instant::now() < until,
            "git {args:?} in {dir:?} stayed at {out:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Cases 2 and 3 of `head-jump-on-checkout`: once HEAD moves to another commit the grid selects that row, whether the checkout is made
/// outside the app or the branch only changes while the commit stays the same. (Case 1, an in-app checkout of an older commit through the
/// grid menu's "Checkout this commit", needs the Checkout revision dialog of P7-03 and is not ported; the in-app checkout of a branch
/// by double click, which moves HEAD the same way, is the first step here.)
#[test]
fn refresh_03_the_grid_jumps_to_the_new_head_after_a_checkout() {
    let data = temp_dir("refresh-jump-data").unwrap();
    let repo = TempRepo::in_folder("gitext-e2e-head-jump").unwrap();
    let env = repo.env();
    let first = repo.commit_file("a.txt", "one\n", "First").unwrap();
    let second = repo.commit_file("a.txt", "one\ntwo\n", "Second").unwrap();
    repo.git(&["branch", "feature1", &first]).unwrap();
    let mut app = launch(&data, env.clone());
    open_repository(&mut app, repo.path());
    wait_for_selected(&mut app, &second, "HEAD is selected on open");
    // 1. In the app: double click `feature1` (at the first commit) checks it out; the grid selects that commit.
    app.wait_for_id("branch:feature1").unwrap();
    // A double click is two presses a few milliseconds apart: the window must be idle for both to land on the row.
    app.wait_idle().unwrap();
    app.dbl_click_id("branch:feature1").unwrap();
    wait_for_selected(&mut app, &first, "the grid follows an in-app checkout");
    // 2. Outside the app: main is moved back to the second commit and checked out; the grid follows.
    git_in(repo.path(), &env, &["checkout", "-q", "-B", "main", &second]);
    wait_for_selected(&mut app, &second, "the grid follows a checkout made outside");
    // 3. Only the branch changes (`develop` is at the same commit): the selection moved away from HEAD jumps back.
    git_in(repo.path(), &env, &["branch", "develop", &second]);
    app.click_id_with_label("row-commit", "First").unwrap();
    wait_for_selected(&mut app, &first, "the First row is selected");
    git_in(repo.path(), &env, &["switch", "-q", "develop"]);
    app.wait_for("the branch pill reads develop", |n| {
        n.iter()
            .any(|x| x.id == "toolbar-branch" && x.label.as_deref() == Some("develop"))
    })
    .unwrap();
    wait_for_selected(&mut app, &second, "the selection jumps back to HEAD");
    assert!(app.quit().unwrap());
}

/// The git processes the app has run that read the working tree's status, as the trace `GIT_TRACE` wrote them (every git process of the
/// app appends there, so this is what git itself says was run).
fn status_reads(trace: &Path) -> usize {
    std::fs::read_to_string(trace)
        .unwrap_or_default()
        .lines()
        .filter(|line| line.contains("built-in: git status"))
        .count()
}

/// Waits until `value()` has not changed for `quiet` (the opening's reads and their debounces are over).
fn wait_until_steady(value: impl Fn() -> usize, quiet: std::time::Duration) -> usize {
    let mut last = value();
    let mut since = std::time::Instant::now();
    loop {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let now = value();
        if now != last {
            last = now;
            since = std::time::Instant::now();
        } else if since.elapsed() >= quiet {
            return now;
        }
    }
}

/// Focus check (`focus-check.ts`): when the window gets the focus back the repository is looked at once, through the watcher's
/// `check_now` (a status is read), and at most once per five seconds however often the window is switched to. The window's focus is
/// reported by the e2e build on request (`ui.focus`); the status reads are counted from git's own trace.
#[test]
fn refresh_04_regaining_focus_looks_at_the_repository_once_per_interval() {
    let data = temp_dir("refresh-focus-data").unwrap();
    let repo = TempRepo::in_folder("gitext-e2e-focus").unwrap();
    repo.commit_file("a.txt", "one\n", "First").unwrap();
    let trace = data.join("git-trace.log");
    let mut env = repo.env();
    env.push(("GIT_TRACE".to_owned(), trace.to_str().unwrap().to_owned()));
    let mut app = launch(&data, env);
    open_repository(&mut app, repo.path());
    wait_for_row(&mut app, "First");
    let quiet = std::time::Duration::from_millis(1500);
    // 1. Once the opening's own reads are over, nothing reads the status by itself.
    let before = wait_until_steady(|| status_reads(&trace), quiet);
    assert!(before > 0, "the opening read the status at least once");
    // 2. The window loses the focus and gets it back: the repository is looked at, so a status is read.
    app.set_focused(false).unwrap();
    app.set_focused(true).unwrap();
    let started = std::time::Instant::now();
    while status_reads(&trace) <= before {
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "regaining the focus read no status ({before} reads before)"
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let after_first = wait_until_steady(|| status_reads(&trace), quiet);
    // 3. Switched to again inside the five seconds: nothing more is read.
    app.set_focused(false).unwrap();
    app.set_focused(true).unwrap();
    assert_eq!(
        wait_until_steady(|| status_reads(&trace), quiet),
        after_first,
        "a second focus inside the interval read the status again"
    );
    // 4. After the interval it asks again.
    std::thread::sleep(std::time::Duration::from_secs(5));
    app.set_focused(false).unwrap();
    app.set_focused(true).unwrap();
    let started = std::time::Instant::now();
    while status_reads(&trace) <= after_first {
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "a focus after the interval read no status"
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(app.quit().unwrap());
}

/// `getIconButtonTooltip` ("Refreshing…" while it runs) and `refreshAndFocusHead` (a fetch that fails is told in a notice, no dialog, and the
/// local state is read all the same). The remote's transport waits three seconds and then fails, so both can be seen.
#[test]
fn refresh_05_the_button_says_it_is_refreshing_and_a_failed_fetch_is_told() {
    let data = temp_dir("refresh-notice-data").unwrap();
    let w = with_remote("gitext-e2e-refresh-notice");
    w.repo
        .git(&["remote", "set-url", "origin", "ssh://nobody@localhost/none.git"])
        .unwrap();
    w.repo
        .git(&["config", "core.sshCommand", "sleep 3; false"])
        .unwrap();
    let mut app = launch(&data, w.repo.env());
    open_repository(&mut app, w.repo.path());
    wait_for_selected(&mut app, &w.second, "HEAD is selected on open");
    // The client's own click waits until nothing runs, which would be after the fetch: the press and the looks are sent without waiting.
    for (method, id) in [
        ("ui.clickId", "toolbar-refresh"),
        // A press puts a tooltip away until the pointer comes back.
        ("ui.hoverId", "toolbar-commit"),
        ("ui.hoverId", "toolbar-refresh"),
    ] {
        app.call(method, json!({ "id": id })).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let busy = (0..50).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(50));
        let (nodes, _, _) = app.inspect().unwrap();
        nodes
            .iter()
            .any(|x| x.id == "tooltip" && x.label.as_deref() == Some("Refreshing…"))
    });
    assert!(busy, "the busy tooltip");
    app.wait_for("the notice", |n| {
        n.iter().any(|x| {
            x.id == "toast"
                && x.label.as_deref() == Some("Couldn't fetch from the remotes; showing the local state.")
        })
    })
    .unwrap();
    app.wait_for("the plain tooltip again", |n| {
        n.iter()
            .any(|x| x.id == "tooltip" && x.label.as_deref() == Some("Refresh"))
    })
    .unwrap();
    assert!(app.quit().unwrap());
}
