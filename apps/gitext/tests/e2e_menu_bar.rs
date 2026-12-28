//! The macOS menu bar (decision 2026-12-24). The system menu itself cannot be clicked by the control channel: `app.menu` reads what
//! was installed and `app.menuChoose` sends an item as the system does, so these cases cover everything but the press on the menu.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::{json, Value};

fn launch(label: &str, repo: &TempRepo) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![],
        data_dir: Some(temp_dir(label).unwrap()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": 1280.0, "height": 773.0 }))
        .unwrap();
    app.wait_for_id("dashboard-open").unwrap();
    app.wait_idle().unwrap();
    app
}

fn find(nodes: &Value, id: &str) -> Option<Value> {
    nodes.as_array()?.iter().find_map(|node| {
        if node["id"] == id && node.get("items").is_none() {
            return Some(node.clone());
        }
        find(&node["items"], id).or_else(|| find(&node["children"], id))
    })
}

fn enabled(app: &mut App, id: &str) -> Option<bool> {
    let menu = app.call("app.menu", json!({})).unwrap();
    find(&menu, id).and_then(|n| n["enabled"].as_bool())
}

fn choose(app: &mut App, id: &str) {
    app.call("app.menuChoose", json!({ "id": id })).unwrap();
    app.wait_idle().unwrap();
}

/// The menu's "Open Repository…" with the faked folder: "macOS: the system folder picker as a sheet; elsewhere the app's own folder
/// browser" (`app-commands.tsx`).
fn choose_open(app: &mut App) {
    choose(app, "open");
    if !cfg!(target_os = "macos") {
        app.pick_in_open_dialog().unwrap();
        app.wait_idle().unwrap();
    }
}

fn present(app: &mut App, id: &str) {
    app.wait_for_id(id).unwrap();
}

fn close_dialog(app: &mut App, id: &str) {
    app.key("Escape", false, false, false).unwrap();
    app.wait_for(&format!("{id} closed"), |n: &[Node]| n.iter().all(|x| x.id != id))
        .unwrap();
}

#[test]
fn mb_01_the_menu_follows_the_window_and_runs_commands() {
    let repo = TempRepo::in_folder("menubar").unwrap();
    repo.commit_file("a.txt", "a\n", "First").unwrap();
    let mut app = launch("mb01", &repo);
    // 1. Dashboard: repository commands are greyed out.
    assert_eq!(enabled(&mut app, "open"), Some(true));
    assert_eq!(enabled(&mut app, "refresh"), Some(false));
    assert_eq!(enabled(&mut app, "clone"), Some(true));
    // 2. "Open Repository…" asks the folder picker.
    app.fake_pick_folder(repo.path()).unwrap();
    choose_open(&mut app);
    present(&mut app, "toolbar-more");
    app.wait_idle().unwrap();
    assert_eq!(enabled(&mut app, "refresh"), Some(true));
    // The original puts no condition on Clone: it opens over a repository too.
    choose(&mut app, "clone");
    present(&mut app, "clone-dialog");
    close_dialog(&mut app, "clone-dialog");
    assert_eq!(enabled(&mut app, "blame"), Some(false));
    // 3. A dialog of the window, by the menu.
    choose(&mut app, "new-branch");
    present(&mut app, "create-branch-dialog");
    // 4. While it is open the menu does nothing.
    choose(&mut app, "new-tag");
    assert!(!app.has_id("create-tag-dialog").unwrap());
    close_dialog(&mut app, "create-branch-dialog");
    choose(&mut app, "new-tag");
    present(&mut app, "create-tag-dialog");
    close_dialog(&mut app, "create-tag-dialog");
    // 5. A toggle is ticked after it was chosen, and the recent list holds this repository.
    choose(&mut app, "first-parent");
    let menu = app.call("app.menu", json!({})).unwrap();
    assert_eq!(find(&menu, "first-parent").unwrap()["checked"], json!(true));
    assert!(find(&menu, "recent-0").is_some());
    // The commit's hash is copied: enabled with one commit selected (the copy itself is the grid menu's own).
    assert_eq!(enabled(&mut app, "copy-hash"), Some(true));
    choose(&mut app, "copy-hash");
    // 6. The command log, then Close Repository (which asks).
    choose(&mut app, "command-log");
    present(&mut app, "command-log-window");
    choose(&mut app, "close");
    present(&mut app, "confirm-dialog");
    close_dialog(&mut app, "confirm-dialog");
    assert!(app.quit().unwrap());
}

#[test]
fn mb_02_quit_closes_the_app() {
    let repo = TempRepo::in_folder("menubar").unwrap();
    repo.commit_file("a.txt", "a\n", "First").unwrap();
    let mut app = launch("mb02", &repo);
    app.call("app.menuChoose", json!({ "id": "quit" })).unwrap();
    let gone = (0..100).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(100));
        app.call("ui.windows", json!({})).is_err()
    });
    assert!(gone, "the app is still answering");
}

/// A merge that stopped on a conflict: "Resolve Conflicts…" opens the resolver and "Abort Merge" asks before it aborts.
#[test]
fn mb_03_the_operation_in_progress_is_run_from_the_menu() {
    let repo = TempRepo::in_folder("menubar").unwrap();
    repo.commit_file("a.txt", "a\n", "First").unwrap();
    repo.git(&["checkout", "-q", "-b", "side"]).unwrap();
    repo.commit_file("a.txt", "side\n", "Side").unwrap();
    repo.git(&["checkout", "-q", "main"]).unwrap();
    repo.commit_file("a.txt", "main\n", "Main").unwrap();
    assert!(repo.git(&["merge", "side"]).is_err(), "the merge must stop");
    let mut app = launch("mb03", &repo);
    app.fake_pick_folder(repo.path()).unwrap();
    choose_open(&mut app);
    present(&mut app, "banner-abort");
    app.wait_idle().unwrap();
    choose(&mut app, "resolve");
    present(&mut app, "resolve-conflicts-dialog");
    close_dialog(&mut app, "resolve-conflicts-dialog");
    choose(&mut app, "op-abort");
    present(&mut app, "confirm-dialog");
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the merge is gone", |n: &[Node]| {
        n.iter().all(|x| x.id != "banner-abort")
    })
    .unwrap();
    assert!(!repo.path().join(".git/MERGE_HEAD").exists());
    assert!(app.quit().unwrap());
}

#[test]
fn mb_04_about_and_changelog_open_with_and_without_a_repository() {
    let repo = TempRepo::in_folder("about").unwrap();
    repo.commit_file("a.txt", "a\n", "First").unwrap();
    let mut app = launch("mb04", &repo);
    let git = repo.git(&["--version"]).unwrap();
    let version = git.split_whitespace().nth(2).unwrap().to_owned();
    // 1. Over the Dashboard: the version and git's, then OK closes it.
    choose(&mut app, "about");
    present(&mut app, "about-dialog");
    app.wait_for("git's version", |n| {
        n.iter()
            .any(|x| x.id == "about-git" && x.label.as_deref().is_some_and(|l| l.contains(&version)))
    })
    .unwrap();
    assert_eq!(
        app.label_of("about-version").unwrap().as_deref(),
        Some(env!("CARGO_PKG_VERSION"))
    );
    app.click_id("dialog-ok").unwrap();
    app.wait_for("About closed", |n| n.iter().all(|x| x.id != "about-dialog"))
        .unwrap();
    // 2. Over a repository: the changelog's seven lines, closed by Escape.
    app.fake_pick_folder(repo.path()).unwrap();
    choose_open(&mut app);
    present(&mut app, "toolbar-more");
    app.wait_idle().unwrap();
    choose(&mut app, "changelog");
    present(&mut app, "changelog-dialog");
    let lines = app.inspect().unwrap().0;
    assert!(lines.iter().filter(|x| x.id == "changelog-item").count() > 3);
    close_dialog(&mut app, "changelog-dialog");
    // 3. This build has no update feed, so the menu has no "Check for Updates…" (the original's rule).
    assert_eq!(enabled(&mut app, "updates"), None);
    app.quit().unwrap();
}

/// Whether a row `id` names the folder `path`.
fn listed(app: &mut App, id: &str, path: &str) -> bool {
    let nodes = app.inspect().unwrap().0;
    nodes
        .iter()
        .any(|x| x.id == id && x.label.as_deref().is_some_and(|l| l.contains(path)))
}

#[test]
fn mb_05_the_recent_repositories_settings_pin_unpin_and_forget() {
    let repo = TempRepo::in_folder("recent-settings").unwrap();
    repo.commit_file("a.txt", "a\n", "First").unwrap();
    let mut app = launch("mb05", &repo);
    // 1. It opens over the Dashboard too; with nothing chosen the buttons are off.
    choose(&mut app, "configure");
    present(&mut app, "recent-settings-dialog");
    app.click_id("dialog-ok").unwrap();
    app.wait_for("closed", |n| n.iter().all(|x| x.id != "recent-settings-dialog"))
        .unwrap();
    app.fake_pick_folder(repo.path()).unwrap();
    choose_open(&mut app);
    present(&mut app, "toolbar-more");
    app.wait_idle().unwrap();
    choose(&mut app, "configure");
    present(&mut app, "recent-row");
    for id in ["recent-anchor", "recent-unanchor", "recent-remove"] {
        assert!(app.click_id(id).unwrap_err().contains("disabled"), "{id}");
    }
    // 2. Pinned it is a top repository, unpinned a recent one again, removed it is in neither list.
    let name = "recent-settings";
    app.click_id("recent-row").unwrap();
    app.click_id("recent-anchor").unwrap();
    present(&mut app, "recent-top-row");
    assert!(listed(&mut app, "recent-top-row", name) && !listed(&mut app, "recent-row", name));
    app.click_id("recent-unanchor").unwrap();
    present(&mut app, "recent-row");
    assert!(!app.has_id("recent-top-row").unwrap());
    // 3. An option is kept: it is still set when the dialog opens again.
    app.click_id("recent-max-top").unwrap();
    app.call("ui.key", json!({ "key": "A", "cmd": true })).unwrap();
    app.call("ui.text", json!({ "text": "7" })).unwrap();
    app.wait_settled().unwrap();
    app.click_id("recent-row").unwrap();
    app.click_id("recent-remove").unwrap();
    app.wait_for("forgotten", |n| n.iter().all(|x| x.id != "recent-row"))
        .unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("closed", |n| n.iter().all(|x| x.id != "recent-settings-dialog"))
        .unwrap();
    choose(&mut app, "configure");
    present(&mut app, "recent-settings-dialog");
    assert_eq!(app.label_of("recent-max-top").unwrap().as_deref(), Some("7"));
    app.click_id("dialog-ok").unwrap();
    assert!(app.quit().unwrap());
}

/// The field `key` of the item `id`.
fn field(app: &mut App, id: &str, key: &str) -> Value {
    let menu = app.call("app.menu", json!({})).unwrap();
    find(&menu, id).unwrap_or_else(|| panic!("no menu item {id}"))[key].clone()
}

/// Waits until the item `id` is enabled (or greyed out).
fn until_enabled(app: &mut App, id: &str, wanted: bool) {
    for _ in 0..80 {
        if enabled(app, id) == Some(wanted) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    panic!("{id} is not {wanted}");
}

fn open(app: &mut App, repo: &TempRepo) {
    app.fake_pick_folder(repo.path()).unwrap();
    choose_open(app);
    present(app, "row-commit");
    app.wait_idle().unwrap();
}

/// `native-menu.test.ts`: "has the documented top-level menus in order", "shows accelerators from the keymap", "toggling the sidebar flips its
/// label"; Settings and Keyboard Shortcuts also open with no repository.
#[test]
fn mb_06_the_menus_their_order_their_keys_and_the_settings_over_the_dashboard() {
    let repo = TempRepo::in_folder("menubar").unwrap();
    repo.commit_file("a.txt", "a\n", "First").unwrap();
    let mut app = launch("mb06", &repo);
    let menu = app.call("app.menu", json!({})).unwrap();
    let titles: Vec<&str> = menu
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["label"].as_str())
        .collect();
    assert_eq!(
        titles,
        [
            "GitExt",
            "File",
            "Edit",
            "View",
            "Repository",
            "Changes",
            "Branch",
            "Remote",
            "History",
            "Window",
            "Help"
        ]
    );
    for item in ["settings", "shortcuts"] {
        choose(&mut app, item);
        present(&mut app, "settings-dialog");
        close_dialog(&mut app, "settings-dialog");
    }
    open(&mut app, &repo);
    // Each platform's own keymap (`keymap.ts` `DEFAULT_HOTKEYS_MAC`, `DEFAULT_HOTKEYS`, where New Branch has no key).
    let keys = if cfg!(target_os = "macos") {
        [
            ("settings", json!("CommandOrControl+,")),
            ("refresh", json!("CommandOrControl+R")),
            ("pull", json!("CommandOrControl+Alt+Down")),
            ("push", json!("CommandOrControl+Alt+Up")),
            ("go-commit", json!("CommandOrControl+Shift+G")),
            ("new-branch", json!("CommandOrControl+Shift+B")),
        ]
    } else {
        [
            ("settings", json!("CommandOrControl+,")),
            ("refresh", json!("F5")),
            ("pull", json!("CommandOrControl+Down")),
            ("push", json!("CommandOrControl+Up")),
            ("go-commit", json!("CommandOrControl+G")),
            ("new-branch", Value::Null),
        ]
    };
    for (item, keys) in keys {
        assert_eq!(field(&mut app, item, "accelerator"), keys, "{item}");
    }
    assert_eq!(field(&mut app, "toggle-left", "label"), json!("Hide Sidebar"));
    choose(&mut app, "toggle-left");
    assert_eq!(field(&mut app, "toggle-left", "label"), json!("Show Sidebar"));
    assert!(!app.has_id("branch:main").unwrap());
    choose(&mut app, "toggle-left");
    present(&mut app, "branch:main");
    // "follows a rebound key without a restart".
    assert_eq!(
        field(&mut app, "fetch", "accelerator"),
        json!("CommandOrControl+Shift+F")
    );
    let binding = json!({ "scope": "Browse", "command": "fetch", "binding": { "key": "U", "mod": true, "shift": true } });
    app.call(
        "engine.execute",
        json!({ "id": "hotkeys.setBinding", "params": binding }),
    )
    .unwrap();
    app.wait_idle().unwrap();
    assert_eq!(
        field(&mut app, "fetch", "accelerator"),
        json!("CommandOrControl+Shift+U")
    );
    assert!(app.quit().unwrap());
}

/// "gates Undo Last Commit and In Progress items on repository state", and the undo itself: asked first, the changes stay.
#[test]
fn mb_07_undo_last_commit_asks_and_keeps_the_changes_and_is_off_during_a_merge() {
    let repo = TempRepo::in_folder("menubar").unwrap();
    repo.commit_file("a.txt", "a\n", "First").unwrap();
    let first = repo.git(&["rev-parse", "HEAD"]).unwrap();
    repo.commit_file("a.txt", "b\n", "Second").unwrap();
    let second = repo.git(&["rev-parse", "HEAD"]).unwrap();
    let mut app = launch("mb07", &repo);
    open(&mut app, &repo);
    until_enabled(&mut app, "undo-commit", true);
    assert_eq!(enabled(&mut app, "op-abort"), Some(false));
    // 1. No: nothing happens.
    choose(&mut app, "undo-commit");
    present(&mut app, "confirm-dialog");
    close_dialog(&mut app, "confirm-dialog");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]).unwrap(), second);
    // 2. Yes: the commit is gone, its change is still there.
    choose(&mut app, "undo-commit");
    present(&mut app, "confirm-dialog");
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the commit is gone", |n: &[Node]| {
        n.iter()
            .all(|x| !(x.id == "row-commit" && x.label.as_deref() == Some("Second")))
    })
    .unwrap();
    app.wait_idle().unwrap();
    assert_eq!(repo.git(&["rev-parse", "HEAD"]).unwrap(), first);
    assert_eq!(std::fs::read_to_string(repo.path().join("a.txt")).unwrap(), "b\n");
    // 3. A merge that stopped: no undo, no Continue while conflicts remain; Abort and Resolve.
    repo.git(&["commit", "-q", "-am", "Main side"]).unwrap();
    repo.git(&["checkout", "-q", "-b", "other", &first]).unwrap();
    repo.commit_file("a.txt", "other\n", "Other side").unwrap();
    repo.git(&["checkout", "-q", "main"]).unwrap();
    assert!(repo.git(&["merge", "other"]).is_err(), "the merge must stop");
    choose(&mut app, "refresh");
    until_enabled(&mut app, "op-abort", true);
    assert_eq!(field(&mut app, "op-abort", "label"), json!("Abort Merge"));
    assert_eq!(enabled(&mut app, "undo-commit"), Some(false));
    assert_eq!(enabled(&mut app, "op-continue"), Some(false));
    assert_eq!(enabled(&mut app, "op-resolve"), Some(true));
    assert_eq!(enabled(&mut app, "resolve"), Some(true));
    assert!(app.quit().unwrap());
}

/// "tracks the selection: compare and merge-base need the right number of commits"; the merge base is gone to.
#[test]
fn mb_08_the_history_menu_follows_the_selected_commits_and_the_selected_file() {
    let repo = TempRepo::in_folder("menubar").unwrap();
    repo.commit_file("a.txt", "a\n", "Base").unwrap();
    repo.git(&["checkout", "-q", "-b", "side"]).unwrap();
    repo.commit_file("b.txt", "b\n", "Side one").unwrap();
    repo.git(&["checkout", "-q", "main"]).unwrap();
    repo.commit_file("a.txt", "a2\n", "Main one").unwrap();
    let mut app = launch("mb08", &repo);
    open(&mut app, &repo);
    // 1. One commit, then two.
    app.click_id_with_label("row-commit", "Side one").unwrap();
    until_enabled(&mut app, "compare-current", true);
    assert_eq!(enabled(&mut app, "go-merge-base"), Some(false));
    app.click_id_with_label_holding("row-commit", "Main one", true, false)
        .unwrap();
    until_enabled(&mut app, "go-merge-base", true);
    assert_eq!(enabled(&mut app, "compare-selected"), Some(true));
    choose(&mut app, "go-merge-base");
    app.wait_for("the merge base is selected", |n: &[Node]| {
        n.iter()
            .any(|x| x.id == "commit-info-message" && x.label.as_deref().is_some_and(|l| l.trim() == "Base"))
    })
    .unwrap();
    // 2. File History and Blame need a file selected in the Diff tab.
    assert_eq!(enabled(&mut app, "blame"), Some(false));
    app.click_id("tab-diff").unwrap();
    present(&mut app, "diff-file-row");
    app.click_id("diff-file-row").unwrap();
    until_enabled(&mut app, "blame", true);
    choose(&mut app, "blame");
    present(&mut app, "blame-dialog");
    close_dialog(&mut app, "blame-dialog");
    choose(&mut app, "file-history");
    present(&mut app, "file-history-dialog");
    close_dialog(&mut app, "file-history-dialog");
    app.click_id("tab-commit").unwrap();
    until_enabled(&mut app, "blame", false);
    assert!(app.quit().unwrap());
}

/// The rows that run git at once: Stash Staged Changes, Pop Stash, Fetch All, Pull (Merge), Bisect ▸ Start.
#[test]
fn mb_09_stash_fetch_pull_and_bisect_run_from_the_menu() {
    let origin = TempRepo::in_folder("menubar-origin").unwrap();
    origin.commit_file("a.txt", "a\n", "First").unwrap();
    let repo = TempRepo::in_folder("menubar").unwrap();
    let url = origin.path().to_string_lossy().into_owned();
    repo.git(&["remote", "add", "origin", &url]).unwrap();
    repo.git(&["fetch", "-q", "origin"]).unwrap();
    repo.git(&["checkout", "-q", "-B", "main", "--track", "origin/main"])
        .unwrap();
    let mut app = launch("mb09", &repo);
    open(&mut app, &repo);
    let wait = |app: &mut App, what: &str, done: &dyn Fn() -> bool| {
        for _ in 0..100 {
            if done() {
                app.wait_idle().unwrap();
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        panic!("{what}");
    };
    // 1. Only the staged file is stashed; Pop brings it back.
    std::fs::write(repo.path().join("a.txt"), "changed\n").unwrap();
    std::fs::write(repo.path().join("new.txt"), "staged\n").unwrap();
    repo.git(&["add", "new.txt"]).unwrap();
    choose(&mut app, "stash-staged");
    wait(&mut app, "nothing was stashed", &|| {
        !repo.git(&["stash", "list"]).unwrap().is_empty()
    });
    assert!(
        !repo.path().join("new.txt").exists(),
        "the staged file is stashed"
    );
    assert_eq!(
        std::fs::read_to_string(repo.path().join("a.txt")).unwrap(),
        "changed\n"
    );
    choose(&mut app, "stash-pop");
    wait(&mut app, "the stash was not popped", &|| {
        repo.git(&["stash", "list"]).unwrap().is_empty()
    });
    assert!(repo.path().join("new.txt").exists());
    repo.git(&["rm", "-q", "-f", "new.txt"]).unwrap();
    repo.git(&["checkout", "-q", "--", "a.txt"]).unwrap();
    // 2. Fetch All brings the new commit of the remote; Pull (Merge) moves the branch to it.
    origin.commit_file("b.txt", "b\n", "Second").unwrap();
    let second = origin.git(&["rev-parse", "HEAD"]).unwrap();
    choose(&mut app, "fetch-all");
    wait(&mut app, "nothing was fetched", &|| {
        repo.git(&["rev-parse", "origin/main"]).unwrap() == second
    });
    finish(&mut app);
    choose(&mut app, "pull-merge");
    wait(&mut app, "nothing was pulled", &|| {
        repo.git(&["rev-parse", "main"]).unwrap() == second
    });
    finish(&mut app);
    // 3. Bisect.
    choose(&mut app, "bisect-start");
    wait(&mut app, "no bisect", &|| {
        repo.path().join(".git/BISECT_START").exists()
    });
    until_enabled(&mut app, "bisect-stop", true);
    choose(&mut app, "bisect-stop");
    wait(&mut app, "still bisecting", &|| {
        !repo.path().join(".git/BISECT_START").exists()
    });
    assert!(app.quit().unwrap());
}

/// The process window of a fetch or pull stays to say Done: it is closed.
fn finish(app: &mut App) {
    app.wait_for("the process window says Done", |n: &[Node]| {
        n.iter().any(|x| x.id == "process-dialog") && n.iter().any(|x| x.label.as_deref() == Some("Done"))
    })
    .unwrap();
    close_dialog(app, "process-dialog");
}

/// Without a system menu bar the menus are a strip in the window (owner's decision 2026-12-25), and there they can be pressed for real: a
/// menu opens, its item runs, and the rows use this platform's words and keys.
#[cfg(not(target_os = "macos"))]
#[test]
fn mb_08_the_strip_in_the_window_opens_its_menus_and_runs_their_items() {
    let repo = TempRepo::in_folder("menubar").unwrap();
    repo.commit_file("a.txt", "a\n", "First").unwrap();
    let mut app = launch("mb08", &repo);
    // 1. File > Open Repository… opens the app's own dialog, and the folder picked there opens.
    app.fake_pick_folder(repo.path()).unwrap();
    app.click_id("menu-top-file").unwrap();
    present(&mut app, "menu-open");
    app.click_id("menu-open").unwrap();
    app.pick_in_open_dialog().unwrap();
    present(&mut app, "row-commit");
    app.wait_idle().unwrap();
    // 2. The file manager is not called the Finder, and its key is the Windows/Linux one.
    assert_eq!(field(&mut app, "reveal", "label"), json!("File Explorer"));
    assert_eq!(field(&mut app, "reveal", "shortcutText"), json!("Ctrl+Shift+O"));
    // 3. View > Hide Sidebar hides it.
    present(&mut app, "branch:main");
    app.click_id("menu-top-view").unwrap();
    present(&mut app, "menu-toggle-left");
    app.click_id("menu-toggle-left").unwrap();
    app.wait_for("the sidebar is gone", |n| n.iter().all(|x| x.id != "branch:main"))
        .unwrap();
    assert!(app.quit().unwrap());
}

/// The Windows menus have room (owner, 2026-12-28), and the tallest one still fits the smallest window: egui's menus do not scroll, so a row
/// below the edge could not be reached.
#[cfg(target_os = "windows")]
#[test]
fn mb_10_the_roomy_menus_fit_the_smallest_window() {
    let repo = TempRepo::in_folder("menubar").unwrap();
    repo.commit_file("a.txt", "a\n", "First").unwrap();
    let mut app = launch("mb10", &repo);
    open(&mut app, &repo);
    // 1. The smallest window is 900 x 560; the harness counts from under the 22 px strip.
    let bottom = 538.0;
    app.call("ui.resize", json!({ "width": 900.0, "height": bottom }))
        .unwrap();
    app.wait_idle().unwrap();
    // 2. History is the tallest menu: its rows are 28 px high and its last one lies inside the window.
    app.click_id("menu-top-history").unwrap();
    let first = app.wait_for_id("menu-go-head").unwrap();
    let last = app.wait_for_id("menu-reset-filters").unwrap();
    assert!(
        (first.rect[3] - first.rect[1] - 28.0).abs() < 0.01,
        "{:?}",
        first.rect
    );
    assert!(last.rect[3] < bottom, "{:?}", last.rect);
    // 3. The last row can be pressed: the menu closes.
    app.click_id("menu-reset-filters").unwrap();
    app.wait_for("the menu is closed", |n| n.iter().all(|x| x.id != "menu-go-head"))
        .unwrap();
    assert!(app.quit().unwrap());
}
