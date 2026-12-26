//! E2E suite `submodules` (card P7-06, slice S1): the left panel's submodule and worktree menus, driven through the real window and proven
//! with real git (`git submodule status`, `git config`), never with what the window says about itself.
//!
//! Ported from `repo-objects-tree.tsx` (`buildNodeMenu` for `submodule:` and `worktree:`, `buildRootMenu` for `root:submodules`) and
//! `browse/commands.tsx` (`updateSubmodules`, `syncSubmodules`, `openSubmodule`, `openWorktree`, `openInFileExplorer`), and from the four
//! cases of `submodules.test.ts` for the Submodules dialog (`sm_07`…`sm_10`); the Worktrees dialogs are in the `worktrees` suite. Adaptations,
//! each because of how the Rust window differs from the browser one:
//! - the Submodules dialog opens from the left panel's "Manage submodules…" row (the Commands menu has no host);
//! - the worktree menu's "Manage worktrees…" row opens the Worktrees dialog, which the `worktrees` suite covers;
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
    app.open_picked("dashboard-open").unwrap();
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
    close_process(app);
}

/// Presses the process window's own Close button (a panel under it has a `dialog-ok` of its own, so the button is found by where it is).
fn close_process(app: &mut App) {
    let nodes = app.inspect().unwrap().0;
    let window = nodes.iter().find(|n| n.id == "process-dialog").unwrap().rect;
    let button = nodes
        .iter()
        .find(|n| {
            n.id == "dialog-ok"
                && n.rect[0] >= window[0]
                && n.rect[2] <= window[2]
                && n.rect[1] >= window[1]
                && n.rect[3] <= window[3]
        })
        .expect("the process window has a Close button")
        .rect;
    app.click_at((button[0] + button[2]) / 2.0, (button[1] + button[3]) / 2.0)
        .unwrap();
    app.wait_for("the process window closed", |n| absent(n, "process-dialog"))
        .unwrap();
    app.wait_idle().unwrap();
}

/// Waits until the left panel lists the node `id`.
fn wait_node(app: &mut App, id: &str) {
    app.wait_for(&format!("the node {id}"), |n| n.iter().any(|x| x.id == id))
        .unwrap();
}

/// `buildRootMenu` ("root:submodules") and `buildNodeMenu` ("submodule:"): the header offers Manage submodules…, Update all and
/// Synchronize all, a submodule Open this repository, Update, Synchronize and Manage submodules…, in the original's order.
#[test]
fn sm_01_the_submodule_menus_have_the_originals_rows() {
    let f = fixture(1);
    let (mut app, _) = launch("sm01", &f.repo);
    wait_node(&mut app, "submodule:sub1");
    open_menu(&mut app, "root:submodules");
    assert_eq!(
        menu_labels(&mut app),
        [
            "Manage submodules…",
            "Update all submodules",
            "Synchronize all submodules"
        ]
    );
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the menu closed", |n| absent(n, "left-panel-menu"))
        .unwrap();
    open_menu(&mut app, "submodule:sub1");
    assert_eq!(
        menu_labels(&mut app),
        [
            "Open this repository",
            "Update",
            "Synchronize",
            "Manage submodules…"
        ]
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
    let wt = gx_test_support::real_path(&wt_parent)
        .unwrap()
        .join("linked-tree");
    let wt = gx_test_support::git_spelling(wt);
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
        [
            "Open this worktree",
            "Show in folder",
            "Copy path",
            "Manage worktrees…"
        ]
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

// ---------------------------------------------------------------------------------------------------------------------------------
// The Submodules dialog and the Add submodule sheet
// ---------------------------------------------------------------------------------------------------------------------------------

/// The labels of the nodes with `id`, top to bottom.
fn labels(app: &mut App, id: &str) -> Vec<String> {
    app.labels_of_all(id).unwrap()
}

/// Whether the node `id` is enabled (a missing node is not).
fn enabled(nodes: &[Node], id: &str) -> bool {
    nodes.iter().any(|n| n.id == id && n.enabled)
}

/// Whether the button `id` labelled `label` is enabled (a panel under a sheet has a `dialog-ok` of its own, so the label tells them apart).
fn labelled_enabled(nodes: &[Node], id: &str, label: &str) -> bool {
    nodes
        .iter()
        .any(|n| n.id == id && n.label.as_deref() == Some(label) && n.enabled)
}

/// Opens the Submodules dialog from the header's "Manage submodules…" row.
fn open_dialog(app: &mut App) {
    open_menu(app, "root:submodules");
    pick(app, "manage");
    app.wait_for_id("submodules-dialog").unwrap();
    app.wait_idle().unwrap();
}

/// A repository with nothing in it but a commit, a second repository to add from, and the app on the first.
fn started(label: &str) -> (TempRepo, TempRepo, App) {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "a\n", "Seed").unwrap();
    let source = TempRepo::new().unwrap();
    source
        .commit_file("readme.md", "sub\n", "Seed submodule")
        .unwrap();
    let (app, _) = launch(label, &repo);
    (repo, source, app)
}

/// Types `text` into the box `id`.
fn fill(app: &mut App, id: &str, text: &str) {
    app.type_into(id, text).unwrap();
}

/// `submodules.test.ts` "adds a submodule from a local path and lists it": the dialog opens on an empty list, Add submodule opens the
/// sheet over it (Add waits for a remote), a remote and a local path make the submodule, the list shows it, and git agrees
/// (`.gitmodules`, the working tree).
#[test]
fn sm_07_a_submodule_is_added_from_a_local_path_and_listed() {
    let (repo, source, mut app) = started("sm07");
    open_dialog(&mut app);
    // 1. Nothing to list yet, and the buttons that act on a chosen submodule wait.
    let nodes = app.inspect().unwrap().0;
    assert!(nodes.iter().all(|n| !n.id.starts_with("submodule-item:")));
    for id in [
        "submodule-sync",
        "submodule-update",
        "submodule-pull",
        "submodule-remove",
    ] {
        assert!(!enabled(&nodes, id), "{id} waits for a submodule");
    }
    assert!(enabled(&nodes, "submodule-add"));
    // 2. The sheet: Add waits for a remote, then adds.
    app.click_id("submodule-add").unwrap();
    app.wait_for_id("add-submodule-dialog").unwrap();
    assert!(!labelled_enabled(&app.inspect().unwrap().0, "dialog-ok", "Add"));
    fill(&mut app, "submodule-remote", &source.path().to_string_lossy());
    fill(&mut app, "submodule-local", "vendor/sub");
    app.wait_for("Add is on", |n| labelled_enabled(n, "dialog-ok", "Add"))
        .unwrap();
    app.click_id_with_label("dialog-ok", "Add").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "add-submodule-dialog"))
        .unwrap();
    // 3. The list shows it; git is the witness. No process window opened (the sheet runs the operation by itself).
    app.wait_for_id("submodule-item:vendor/sub").unwrap();
    assert!(!app.has_id("process-dialog").unwrap());
    assert_eq!(
        git(
            &repo,
            &[
                "config",
                "--file",
                ".gitmodules",
                "--get",
                "submodule.vendor/sub.path"
            ]
        ),
        "vendor/sub"
    );
    assert!(repo.path().join("vendor/sub/readme.md").exists());
    assert_eq!(
        labels(&mut app, "submodule-item:vendor/sub"),
        ["vendor/sub (up-to-date)"]
    );
}

/// `submodules.test.ts` "shows the selected submodule's details": the first submodule is chosen on its own, and the five read-only boxes
/// hold what git says about it; choosing the other shows the other; one that is not cloned says so in its row and in Status.
#[test]
fn sm_08_the_details_show_what_git_says() {
    let f = fixture(2);
    git(&f.repo, &["submodule", "deinit", "-q", "-f", "sub2"]);
    let (mut app, _) = launch("sm08", &f.repo);
    wait_node(&mut app, "submodule:sub1");
    open_dialog(&mut app);
    // 1. The first submodule is chosen when the dialog opens.
    app.wait_for("sub1's details", |n| {
        n.iter()
            .any(|x| x.id == "submodule-path" && x.label.as_deref() == Some("sub1"))
    })
    .unwrap();
    let recorded = git(&f.repo, &["rev-parse", "HEAD:sub1"]);
    assert_eq!(labels(&mut app, "submodule-name"), ["sub1"]);
    assert_eq!(
        labels(&mut app, "submodule-url"),
        [f._origins[0].path().to_string_lossy().into_owned()]
    );
    assert_eq!(labels(&mut app, "submodule-commit"), [recorded]);
    assert_eq!(labels(&mut app, "submodule-status"), ["up-to-date"]);
    assert_eq!(labels(&mut app, "submodule-item:sub1"), ["sub1 (up-to-date)"]);
    // 2. The other one is not cloned: its row and the Status box say so, and Update is what brings it.
    assert_eq!(
        labels(&mut app, "submodule-item:sub2"),
        ["sub2 (not-initialized)"]
    );
    app.click_id("submodule-item:sub2").unwrap();
    app.wait_for("sub2's details", |n| {
        n.iter()
            .any(|x| x.id == "submodule-path" && x.label.as_deref() == Some("sub2"))
    })
    .unwrap();
    assert_eq!(labels(&mut app, "submodule-status"), ["not-initialized"]);
    assert_eq!(
        labels(&mut app, "submodule-url"),
        [f._origins[1].path().to_string_lossy().into_owned()]
    );
}

/// `submodules.test.ts` "updates and synchronizes the submodule without error", with what each does proven by git: Synchronize puts the
/// URL of `.gitmodules` into the configuration for the chosen submodule only (the dialog names it), Update clones one that was not
/// cloned; each shows its output in a process window over the dialog and ends with no red box.
#[test]
fn sm_09_synchronize_and_update_run_in_the_process_window() {
    let f = fixture(3);
    let moved = |n: usize| format!("https://example.com/moved/sub{n}.git");
    // sub1 and sub2 have a new URL in `.gitmodules`; sub3 is not cloned (its URL is the local folder, which Update can clone from).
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
    }
    git(&f.repo, &["submodule", "deinit", "-q", "-f", "sub3"]);
    let (mut app, _) = launch("sm09", &f.repo);
    wait_node(&mut app, "submodule:sub1");
    open_dialog(&mut app);
    // 1. Synchronize on sub2: its URL follows `.gitmodules`; sub1's does not.
    app.click_id("submodule-item:sub2").unwrap();
    app.click_id("submodule-sync").unwrap();
    finish_process(&mut app);
    assert_eq!(git(&f.repo, &["config", "submodule.sub2.url"]), moved(2));
    assert_ne!(git(&f.repo, &["config", "submodule.sub1.url"]), moved(1));
    // 2. Update on sub3: it is cloned.
    app.click_id("submodule-item:sub3").unwrap();
    app.click_id("submodule-update").unwrap();
    finish_process(&mut app);
    assert!(f.repo.path().join("sub3/s3.txt").exists());
    assert!(!app.has_id("dialog-error").unwrap());
    // 3. The list says what git now says.
    app.wait_for("sub3 up to date", |n| {
        n.iter()
            .any(|x| x.id == "submodule-item:sub3" && x.label.as_deref() == Some("sub3 (up-to-date)"))
    })
    .unwrap();
}

/// What separates Pull from Update (`updateSubmodules(paths, { remote: true })`): after the submodule's own repository moved on, Update
/// leaves the submodule at the commit the repository records, Pull takes what the remote branch has.
#[test]
fn sm_10_pull_takes_the_remote_branch_where_update_keeps_the_recorded_commit() {
    let f = fixture(1);
    let recorded = git(&f.repo, &["rev-parse", "HEAD:sub1"]);
    // 1. The source gets a second commit, on the branch the submodule follows.
    f._origins[0].commit_file("s1.txt", "more\n", "Second").unwrap();
    let newest = f._origins[0].git(&["rev-parse", "HEAD"]).unwrap();
    assert_ne!(newest, recorded);
    // The submodule must be able to fetch from its source and follow its branch.
    git(
        &f.repo,
        &["config", "-f", ".gitmodules", "submodule.sub1.branch", "HEAD"],
    );
    let (mut app, _) = launch("sm10", &f.repo);
    wait_node(&mut app, "submodule:sub1");
    open_dialog(&mut app);
    app.wait_for_id("submodule-item:sub1").unwrap();
    // 2. Update: the submodule stays at the recorded commit.
    app.click_id("submodule-update").unwrap();
    finish_process(&mut app);
    assert_eq!(
        git_in(&f.repo.path().join("sub1"), &["rev-parse", "HEAD"]),
        recorded
    );
    // 3. Pull: it moves to the source's newest commit, and the status says it differs from the one the repository records.
    app.click_id("submodule-pull").unwrap();
    finish_process(&mut app);
    assert_eq!(
        git_in(&f.repo.path().join("sub1"), &["rev-parse", "HEAD"]),
        newest
    );
    assert_eq!(status_mark(&f.repo, "sub1"), '+');
    app.wait_for("sub1 shows another commit", |n| {
        n.iter()
            .any(|x| x.id == "submodule-item:sub1" && x.label.as_deref() == Some("sub1 (different-commit)"))
    })
    .unwrap();
    assert_eq!(labels(&mut app, "submodule-status"), ["different-commit"]);
}

/// `submodules.test.ts` "removes the submodule and its working tree": Remove asks first (Cancel changes nothing), then the process
/// window runs and the list says "No submodules."; git agrees: the folder, the `.gitmodules` entry and the gitlink are gone.
#[test]
fn sm_11_remove_asks_first_and_takes_the_submodule_away() {
    let f = fixture(1);
    let (mut app, _) = launch("sm11", &f.repo);
    wait_node(&mut app, "submodule:sub1");
    open_dialog(&mut app);
    app.wait_for_id("submodule-item:sub1").unwrap();
    // 1. The question, in the original's words; Cancel leaves everything.
    app.click_id("submodule-remove").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    app.click_id_with_label("dialog-cancel", "Cancel").unwrap();
    app.wait_for("the question closed", |n| absent(n, "confirm-dialog"))
        .unwrap();
    assert!(f.repo.path().join("sub1/s1.txt").exists());
    assert_eq!(status_mark(&f.repo, "sub1"), ' ');
    // 2. Remove Submodule runs it.
    app.click_id("submodule-remove").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    app.click_id_with_label("dialog-ok", "Remove Submodule").unwrap();
    finish_process(&mut app);
    app.wait_for("the list is empty", |n| absent(n, "submodule-item:sub1"))
        .unwrap();
    assert!(!f.repo.path().join("sub1").exists());
    assert!(
        f.repo
            .git_env(
                &["config", "--file", ".gitmodules", "--get", "submodule.sub1.path"],
                &ALLOW_FILE
            )
            .is_err(),
        "the entry left .gitmodules"
    );
    assert_eq!(git(&f.repo, &["ls-files", "--stage", "sub1"]), "");
    // 3. With nothing left the buttons wait again.
    let nodes = app.inspect().unwrap().0;
    assert!(!enabled(&nodes, "submodule-remove"));
}

/// The sheet keeps git's words and the fields when git refuses (`OperationDialog`'s `ErrorBox`), and Cancel closes it with nothing added.
#[test]
fn sm_12_a_remote_git_refuses_stays_in_the_sheet_with_its_words() {
    let (repo, _source, mut app) = started("sm12");
    open_dialog(&mut app);
    app.click_id("submodule-add").unwrap();
    app.wait_for_id("add-submodule-dialog").unwrap();
    fill(&mut app, "submodule-remote", "/no/such/remote/anywhere");
    fill(&mut app, "submodule-branch", "main");
    app.click_id_with_label("dialog-ok", "Add").unwrap();
    app.wait_for_id("dialog-error").unwrap();
    // The sheet is still open with what was typed, and git's own words are in the box.
    let nodes = app.inspect().unwrap().0;
    assert!(!absent(&nodes, "add-submodule-dialog"));
    assert_eq!(labels(&mut app, "submodule-remote"), ["/no/such/remote/anywhere"]);
    assert_eq!(labels(&mut app, "submodule-branch"), ["main"]);
    let words = labels(&mut app, "dialog-error").concat();
    assert!(words.contains("/no/such/remote/anywhere"), "git's words: {words}");
    // Cancel closes it; nothing was added.
    app.click_id_with_label("dialog-cancel", "Cancel").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "add-submodule-dialog"))
        .unwrap();
    assert_eq!(git(&repo, &["submodule", "status"]), "");
    assert!(!repo.path().join(".gitmodules").exists());
}

/// `submoduleLocalPath` and the branch: with Local path left empty the folder is the remote's own name, and a Branch is passed to git
/// (`-b`), which records it in `.gitmodules`.
#[test]
fn sm_13_an_empty_local_path_takes_the_remotes_name_and_a_branch_is_recorded() {
    let (repo, source, mut app) = started("sm13");
    open_dialog(&mut app);
    let folder = source.path().file_name().unwrap().to_string_lossy().into_owned();
    app.click_id("submodule-add").unwrap();
    app.wait_for_id("add-submodule-dialog").unwrap();
    fill(&mut app, "submodule-remote", &source.path().to_string_lossy());
    fill(&mut app, "submodule-branch", "main");
    app.click_id_with_label("dialog-ok", "Add").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "add-submodule-dialog"))
        .unwrap();
    app.wait_for_id(&format!("submodule-item:{folder}")).unwrap();
    assert!(repo.path().join(&folder).join("readme.md").exists());
    assert_eq!(
        git(
            &repo,
            &[
                "config",
                "--file",
                ".gitmodules",
                "--get",
                &format!("submodule.{folder}.branch")
            ]
        ),
        "main"
    );
}

/// The empty section's "Add Submodule…" button opens the sheet by itself (no dialog under it); the added submodule appears in the left
/// panel, which replaces the sentence "No submodules".
#[test]
fn sm_14_the_empty_sections_button_adds_a_submodule() {
    let (repo, source, mut app) = started("sm14");
    app.wait_for_id("left-panel-empty-submodules-action").unwrap();
    app.click_id("left-panel-empty-submodules-action").unwrap();
    app.wait_for_id("add-submodule-dialog").unwrap();
    assert!(!app.has_id("submodules-dialog").unwrap());
    fill(&mut app, "submodule-remote", &source.path().to_string_lossy());
    fill(&mut app, "submodule-local", "libs/in");
    app.click_id_with_label("dialog-ok", "Add").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "add-submodule-dialog"))
        .unwrap();
    wait_node(&mut app, "submodule:libs/in");
    assert!(repo.path().join("libs/in/readme.md").exists());
    assert!(absent(
        &app.inspect().unwrap().0,
        "left-panel-empty-submodules-action"
    ));
}

/// Close, the close control and Escape close the dialog; Escape with the sheet open closes only the sheet.
#[test]
fn sm_15_close_escape_and_the_sheet_over_the_dialog() {
    let (_repo, _source, mut app) = started("sm15");
    // 1. The footer's Close.
    open_dialog(&mut app);
    app.click_id_with_label("dialog-ok", "Close").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "submodules-dialog"))
        .unwrap();
    // 2. Escape, with the sheet open first: the sheet goes, the dialog stays; the second Escape closes the dialog.
    open_dialog(&mut app);
    app.click_id("submodule-add").unwrap();
    app.wait_for_id("add-submodule-dialog").unwrap();
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "add-submodule-dialog"))
        .unwrap();
    assert!(app.has_id("submodules-dialog").unwrap());
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "submodules-dialog"))
        .unwrap();
    // 3. The close control.
    open_dialog(&mut app);
    app.click_id("dialog-close").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "submodules-dialog"))
        .unwrap();
}

/// The rectangle of the node `id`, as `[left, top, width, height]` measured from the top-left corner of the panel `panel`.
fn relative(nodes: &[Node], panel: [f64; 4], id: &str) -> [f64; 4] {
    let n = nodes
        .iter()
        .find(|n| n.id == id)
        .unwrap_or_else(|| panic!("no node {id}"));
    [
        n.rect[0] - panel[0],
        n.rect[1] - panel[1],
        n.rect[2] - n.rect[0],
        n.rect[3] - n.rect[1],
    ]
}

/// The dialog is laid out as the original's markup is under its CSS. The numbers are `getBoundingClientRect` of the original's own
/// elements (`.two-pane`, `.ui-list`, `.ui-groupbox`, `.ui-form-row`, `.inline-row`, `.ui-button`), rendered in headless Chromium with the
/// app's three style sheets (`mac` skin), measured from the 860 x 480 panel's top-left corner. Positions hold to half a pixel; the widths
/// of the buttons depend on the font (the original's is the system font, this app's is Inter) and hold to four or five; their tops hold
/// to half a pixel.
#[test]
fn sm_16_the_dialog_is_laid_out_as_the_originals_markup_is() {
    let f = fixture(2);
    let (mut app, _) = launch("sm16", &f.repo);
    wait_node(&mut app, "submodule:sub1");
    open_dialog(&mut app);
    app.wait_for_id("submodule-item:sub2").unwrap();
    let nodes = app.inspect().unwrap().0;
    let panel = nodes.iter().find(|n| n.id == "submodules-dialog").unwrap().rect;
    assert_eq!((panel[2] - panel[0], panel[3] - panel[1]), (860.0, 480.0));
    let near = |id: &str, expected: [f64; 4], tolerance: [f64; 4]| {
        let actual = relative(&nodes, panel, id);
        for i in 0..4 {
            assert!(
                (actual[i] - expected[i]).abs() <= tolerance[i],
                "{id}: {actual:?} is not {expected:?} within {tolerance:?}"
            );
        }
    };
    let exact = [0.5, 0.5, 0.5, 0.5];
    // The left column: the list card, its two rows 30 px high, and the button under it.
    near("submodule-list", [13.0, 51.0, 300.0, 323.0], exact);
    near("submodule-item:sub1", [14.0, 52.0, 298.0, 30.0], exact);
    near("submodule-item:sub2", [14.0, 82.0, 298.0, 30.0], exact);
    near("submodule-add", [13.0, 378.0, 300.0, 32.0], exact);
    // The right column: the legend of the group, five boxes 27 px apart, and the four buttons under the rule.
    near("submodule-group", [323.0, 70.0, 524.0, 23.55], exact);
    for (k, id) in [
        "submodule-name",
        "submodule-url",
        "submodule-path",
        "submodule-commit",
        "submodule-status",
    ]
    .iter()
    .enumerate()
    {
        near(id, [500.67, 93.55 + 27.0 * k as f64, 346.33, 24.0], exact);
    }
    near(
        "submodule-sync",
        [323.0, 255.55, 133.52, 32.0],
        [0.5, 0.5, 4.0, 0.5],
    );
    near(
        "submodule-update",
        [464.52, 255.55, 100.3, 32.0],
        [4.0, 0.5, 4.0, 0.5],
    );
    near(
        "submodule-pull",
        [572.81, 255.55, 76.33, 32.0],
        [8.0, 0.5, 5.0, 0.5],
    );
    near(
        "submodule-remove",
        [657.14, 255.55, 82.58, 32.0],
        [12.0, 0.5, 5.0, 0.5],
    );
    // The footer's Close button (the panel's own, 32 px high, 16 px from the right).
    let close = nodes
        .iter()
        .find(|n| n.id == "dialog-ok" && n.label.as_deref() == Some("Close"))
        .unwrap();
    assert!((close.rect[3] - close.rect[1] - 32.0).abs() <= 1.0);
    assert!(
        (panel[2] - 17.0 - close.rect[2]).abs() <= 1.0,
        "Close ends 16 px from the inner right edge"
    );
}

/// A command git refuses: the process window says it failed, and once it is closed git's words stay in the red box under the panes
/// (`setError(result.stderr.trim())`); the next press clears them (`setError(undefined)`).
#[test]
fn sm_17_a_refused_update_leaves_gits_words_under_the_panes() {
    let f = fixture(1);
    git(&f.repo, &["submodule", "deinit", "-q", "-f", "sub1"]);
    // `deinit` keeps the clone's git folder; without it Update has to clone, and the source is gone, so it cannot.
    std::fs::remove_dir_all(f.repo.path().join(".git/modules/sub1")).unwrap();
    let origin = f._origins[0].path().to_path_buf();
    let moved = origin.with_extension("gone");
    std::fs::rename(&origin, &moved).unwrap();
    let (mut app, _) = launch("sm17", &f.repo);
    wait_node(&mut app, "submodule:sub1");
    open_dialog(&mut app);
    app.wait_for_id("submodule-item:sub1").unwrap();
    app.click_id("submodule-update").unwrap();
    app.wait_for_id("process-dialog").unwrap();
    app.wait_for("the process failed", |n| {
        n.iter()
            .any(|x| x.id == "process-status" && x.label.as_deref().is_some_and(|l| l.starts_with("Failed")))
    })
    .unwrap();
    close_process(&mut app);
    // git's own words are in the box; nothing was cloned.
    app.wait_for_id("dialog-error").unwrap();
    let words = labels(&mut app, "dialog-error").concat();
    assert!(
        words.contains(&origin.to_string_lossy().into_owned()),
        "git's words: {words}"
    );
    assert!(!f.repo.path().join("sub1/s1.txt").exists());
    // Put the source back: the next press succeeds and the words go as it starts.
    std::fs::rename(&moved, &origin).unwrap();
    app.click_id("submodule-update").unwrap();
    app.wait_for("the old words are gone", |n| absent(n, "dialog-error"))
        .unwrap();
    finish_process(&mut app);
    assert!(f.repo.path().join("sub1/s1.txt").exists());
    assert!(!app.has_id("dialog-error").unwrap());
}
