//! E2E suite `submodules` (card P7-06, slice S1): the left panel's submodule and worktree menus, driven through the real window and proven
//! with real git (`git submodule status`, `git config`), never with what the window says about itself.
//!
//! Ported from `repo-objects-tree.tsx` (`buildNodeMenu` for `submodule:` and `worktree:`, `buildRootMenu` for `root:submodules`) and
//! `browse/commands.tsx` (`updateSubmodules`, `syncSubmodules`, `openSubmodule`, `openWorktree`, `openInFileExplorer`); the original's
//! `tools-dialogs.test.ts` cases of these dialogs come with the dialogs in the next slices. Adaptations, each because of how the Rust
//! window differs from the browser one:
//! - "Manage submodules…" and "Manage worktrees…" are not drawn yet (their dialogs are the next slices);
//! - a submodule is cloned from a local folder, which git refuses by default (`protocol.file.allow`); the app and the test's own git
//!   calls get `GIT_CONFIG_COUNT` variables that allow it, which does not touch any file;
//! - "Show in folder" is proven by what the app's OS service is asked to reveal (`GITEXT_E2E_REVEAL_LOG`), as on the Dashboard;
//! - "Copy path" is not pressed (it would replace the clipboard of the person running the test).
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

/// The reference window content size.
const WINDOW: (f64, f64) = (1280.0, 773.0);

/// What lets git clone a submodule from a folder on this disk (`protocol.file.allow=always`), as environment variables.
const ALLOW_FILE: [(&str, &str); 3] = [
    ("GIT_CONFIG_COUNT", "1"),
    ("GIT_CONFIG_KEY_0", "protocol.file.allow"),
    ("GIT_CONFIG_VALUE_0", "always"),
];

fn git(repo: &TempRepo, args: &[&str]) -> String {
    repo.git_env(args, &ALLOW_FILE)
        .unwrap_or_else(|e| panic!("git {args:?}: {e}"))
}

/// A repository with `count` submodules named `sub1`, `sub2`, …, each cloned from a repository of its own that has one commit.
struct Fixture {
    repo: TempRepo,
    /// The repositories the submodules were cloned from: held so their folders live as long as the test (dropping removes them).
    _origins: Vec<TempRepo>,
}

fn fixture(count: usize) -> Fixture {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "one\n", "First").unwrap();
    let mut origins = Vec::new();
    for i in 1..=count {
        let origin = TempRepo::new().unwrap();
        origin
            .commit_file(&format!("s{i}.txt"), "inside\n", &format!("Inside {i}"))
            .unwrap();
        let path = origin.path().to_string_lossy().into_owned();
        git(&repo, &["submodule", "add", "-q", &path, &format!("sub{i}")]);
        origins.push(origin);
    }
    // 1. With no submodule there is nothing to commit.
    if count > 0 {
        git(&repo, &["commit", "-q", "-m", "Add the submodules"]);
    }
    Fixture {
        repo,
        _origins: origins,
    }
}

/// The first character of `git submodule status` for `path`: `-` not initialised, ` ` up to date, `+` another commit.
fn status_mark(repo: &TempRepo, path: &str) -> char {
    let out = repo
        .git_env(&["submodule", "status", "--", path], &ALLOW_FILE)
        .unwrap();
    // `TempRepo::git` trims the output, which drops the leading blank of an up-to-date line: no mark is a space.
    let first = out.chars().next().unwrap_or(' ');
    if "-+U".contains(first) {
        first
    } else {
        ' '
    }
}

/// Starts the app on `repo`; the OS service records what it is asked to reveal in the returned file.
fn launch(label: &str, repo: &TempRepo) -> (App, PathBuf) {
    let data = temp_dir(label).unwrap();
    let reveal_log = data.join("reveals.log");
    let mut env = repo.env();
    env.extend(ALLOW_FILE.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())));
    env.push((
        "GITEXT_E2E_REVEAL_LOG".to_owned(),
        reveal_log.to_string_lossy().into_owned(),
    ));
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env,
        args: vec![],
        data_dir: Some(data),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": WINDOW.0, "height": WINDOW.1 }))
        .unwrap();
    app.wait_for_id("dashboard").unwrap();
    app.fake_pick_folder(repo.path()).unwrap();
    app.click_id("dashboard-open").unwrap();
    app.wait_for_id("toolbar-commit").unwrap();
    app.wait_idle().unwrap();
    (app, reveal_log)
}

/// True when no node has `id`.
fn absent(nodes: &[Node], id: &str) -> bool {
    !nodes.iter().any(|n| n.id == id)
}

/// Opens the menu of the left panel's node `id` and waits for it.
fn open_menu(app: &mut App, id: &str) {
    app.right_click_id(id).unwrap();
    app.wait_for_id("left-panel-menu").unwrap();
}

/// The labels of the open menu's rows, top first.
fn menu_labels(app: &mut App) -> Vec<String> {
    let mut rows: Vec<Node> = app
        .inspect()
        .unwrap()
        .0
        .into_iter()
        .filter(|n| n.id.starts_with("left-menu-"))
        .collect();
    rows.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    rows.into_iter().filter_map(|n| n.label).collect()
}

/// Picks `row` of the open menu.
fn pick(app: &mut App, row: &str) {
    app.click_id(&format!("left-menu-{row}")).unwrap();
    app.wait_for("the menu closed", |n| absent(n, "left-panel-menu"))
        .unwrap();
}

/// The process window of the operation says "Done" and is closed with its OK button.
fn finish_process(app: &mut App) {
    app.wait_for_id("process-dialog").unwrap();
    app.wait_for("the process ended", |n| {
        n.iter()
            .any(|x| x.id == "process-status" && x.label.as_deref() == Some("Done"))
    })
    .unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the process window closed", |n| absent(n, "process-dialog"))
        .unwrap();
    app.wait_idle().unwrap();
}

/// Waits until the left panel lists the node `id`.
fn wait_node(app: &mut App, id: &str) {
    app.wait_for(&format!("the node {id}"), |n| n.iter().any(|x| x.id == id))
        .unwrap();
}

/// `buildRootMenu` ("root:submodules") and `buildNodeMenu` ("submodule:"): the header offers Update all and Synchronize all, a submodule
/// Open this repository, Update and Synchronize, in the original's order ("Manage submodules…" is not drawn yet).
#[test]
fn sm_01_the_submodule_menus_have_the_originals_rows() {
    let f = fixture(1);
    let (mut app, _) = launch("sm01", &f.repo);
    wait_node(&mut app, "submodule:sub1");
    open_menu(&mut app, "root:submodules");
    assert_eq!(
        menu_labels(&mut app),
        ["Update all submodules", "Synchronize all submodules"]
    );
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the menu closed", |n| absent(n, "left-panel-menu"))
        .unwrap();
    open_menu(&mut app, "submodule:sub1");
    assert_eq!(
        menu_labels(&mut app),
        ["Open this repository", "Update", "Synchronize"]
    );
}

/// `updateSubmodules([name])`: Update on a submodule whose folder is empty (`git submodule deinit`) clones it again and checks out its
/// commit, in the process window; the other submodule is left as it is.
#[test]
fn sm_02_update_brings_one_submodule_back() {
    let f = fixture(2);
    git(&f.repo, &["submodule", "deinit", "-q", "-f", "sub1"]);
    git(&f.repo, &["submodule", "deinit", "-q", "-f", "sub2"]);
    assert_eq!(status_mark(&f.repo, "sub1"), '-');
    assert_eq!(status_mark(&f.repo, "sub2"), '-');
    let (mut app, _) = launch("sm02", &f.repo);
    wait_node(&mut app, "submodule:sub1");
    open_menu(&mut app, "submodule:sub1");
    pick(&mut app, "update");
    finish_process(&mut app);
    // git is the witness: sub1 is initialised and has its file, sub2 was not touched.
    assert_eq!(status_mark(&f.repo, "sub1"), ' ');
    assert!(f.repo.path().join("sub1/s1.txt").exists());
    assert_eq!(status_mark(&f.repo, "sub2"), '-');
    assert!(!f.repo.path().join("sub2/s2.txt").exists());
}

/// `updateSubmodules([])`: the header's Update all submodules does every one.
#[test]
fn sm_03_update_all_does_every_submodule() {
    let f = fixture(2);
    git(&f.repo, &["submodule", "deinit", "-q", "-f", "sub1"]);
    git(&f.repo, &["submodule", "deinit", "-q", "-f", "sub2"]);
    let (mut app, _) = launch("sm03", &f.repo);
    wait_node(&mut app, "submodule:sub2");
    open_menu(&mut app, "root:submodules");
    pick(&mut app, "update-all");
    finish_process(&mut app);
    assert_eq!(status_mark(&f.repo, "sub1"), ' ');
    assert_eq!(status_mark(&f.repo, "sub2"), ' ');
    assert!(f.repo.path().join("sub1/s1.txt").exists());
    assert!(f.repo.path().join("sub2/s2.txt").exists());
}

/// `syncSubmodules()`: Synchronize copies the URLs of `.gitmodules` into the repository's own configuration, for EVERY submodule (the
/// row of one submodule is not scoped to it, as in the original); the header's row does the same.
#[test]
fn sm_04_synchronize_copies_the_urls_of_gitmodules() {
    let f = fixture(2);
    let moved = |n: usize| format!("https://example.com/moved/sub{n}.git");
    for n in 1..=2 {
        git(
            &f.repo,
            &[
                "config",
                "-f",
                ".gitmodules",
                &format!("submodule.sub{n}.url"),
                &moved(n),
            ],
        );
        assert_ne!(
            git(&f.repo, &["config", &format!("submodule.sub{n}.url")]),
            moved(n),
            "the repository's own configuration still holds the old URL"
        );
    }
    let (mut app, _) = launch("sm04", &f.repo);
    wait_node(&mut app, "submodule:sub1");
    // 1. The row of one submodule synchronizes both.
    open_menu(&mut app, "submodule:sub1");
    pick(&mut app, "sync");
    finish_process(&mut app);
    for n in 1..=2 {
        assert_eq!(
            git(&f.repo, &["config", &format!("submodule.sub{n}.url")]),
            moved(n),
            "sub{n}"
        );
    }
    // 2. Another change, and the header's row.
    for n in 1..=2 {
        git(
            &f.repo,
            &[
                "config",
                "-f",
                ".gitmodules",
                &format!("submodule.sub{n}.url"),
                &format!("{}/again", moved(n)),
            ],
        );
    }
    open_menu(&mut app, "root:submodules");
    pick(&mut app, "sync-all");
    finish_process(&mut app);
    for n in 1..=2 {
        assert_eq!(
            git(&f.repo, &["config", &format!("submodule.sub{n}.url")]),
            format!("{}/again", moved(n)),
            "sub{n}"
        );
    }
}

/// `openSubmodule(path)`: Open this repository opens the submodule's folder as a repository of its own: a second tab, named for it, and
/// the window now shows it (its branch is the one `git` says the submodule is on).
#[test]
fn sm_05_a_submodule_opens_as_a_repository() {
    let f = fixture(1);
    let (mut app, _) = launch("sm05", &f.repo);
    wait_node(&mut app, "submodule:sub1");
    let before = app.labels_of_all("repo-tab").unwrap();
    open_menu(&mut app, "submodule:sub1");
    pick(&mut app, "open");
    app.wait_for("a tab for the submodule", |n| {
        n.iter()
            .any(|x| x.id == "repo-tab" && x.label.as_deref() == Some("sub1"))
    })
    .unwrap();
    app.wait_idle().unwrap();
    let after = app.labels_of_all("repo-tab").unwrap();
    assert!(
        after.len() > before.len() || after != before,
        "a tab was added: {before:?} -> {after:?}"
    );
    // The grid shows the submodule's own history.
    app.wait_for("the submodule's commit in the grid", |n| {
        n.iter()
            .any(|x| x.id == "row-commit" && x.label.as_deref() == Some("Inside 1"))
    })
    .unwrap();
}

/// `buildNodeMenu` ("worktree:"): Open this worktree, Show in folder and Copy path; Open opens the worktree's folder as a repository,
/// Show in folder asks the OS to reveal exactly that folder (Copy path is not pressed: the clipboard).
#[test]
fn sm_06_a_worktree_opens_and_is_revealed() {
    let f = fixture(0);
    let wt_parent = temp_dir("sm06-wt").unwrap();
    // git lists the real path of the folder (`/private/var/…` for `/var/…` on macOS), and so does the node's id.
    let wt = wt_parent.canonicalize().unwrap().join("linked-tree");
    git(
        &f.repo,
        &["worktree", "add", "-q", "-b", "linked", &wt.to_string_lossy()],
    );
    let (mut app, reveal_log) = launch("sm06", &f.repo);
    let id = format!("worktree:{}", wt.to_string_lossy());
    wait_node(&mut app, &id);
    open_menu(&mut app, &id);
    assert_eq!(
        menu_labels(&mut app),
        ["Open this worktree", "Show in folder", "Copy path"]
    );
    // 1. Show in folder: the OS is asked for exactly the worktree's folder.
    assert!(!reveal_log.exists(), "nothing was revealed yet");
    pick(&mut app, "folder");
    let start = Instant::now();
    let asked = loop {
        if let Ok(text) = std::fs::read_to_string(&reveal_log) {
            break text;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "no reveal was asked of the OS"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(asked, format!("{}\n", wt.to_string_lossy()));
    // 2. Open this worktree: a tab named for the folder, and the grid shows the worktree's branch checked out.
    open_menu(&mut app, &id);
    pick(&mut app, "open");
    app.wait_for("a tab for the worktree", |n| {
        n.iter()
            .any(|x| x.id == "repo-tab" && x.label.as_deref() == Some("linked-tree"))
    })
    .unwrap();
    app.wait_idle().unwrap();
    assert_eq!(git_in(&wt, &["rev-parse", "--abbrev-ref", "HEAD"]), "linked");
}

/// `git` in a folder that is not a `TempRepo`, with the test's isolated environment.
fn git_in(folder: &std::path::Path, args: &[&str]) -> String {
    let probe = TempRepo::new().unwrap();
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(folder)
        .envs(probe.env())
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {:?}", out.stderr);
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}
