//! E2E suite `parity`: photographs the Rust app in the states of the Electron reference pictures
//! (`docs/plan/05-rust-migration/parity/electron-native/`), into `target/parity/rust/<id>.png` + `<id>.json`.
//! `cargo xtask parity` then measures them. This suite takes pictures only; behaviour is asserted by the screen suites.
//!
//! A state whose opener cannot be reached (a widget the screen does not have yet) is NOT photographed: a picture of
//! another state would compare two different screens.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use std::path::PathBuf;

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions};
use gx_test_support::TempRepo;
use serde_json::json;

/// The Electron pictures are the window's content area: 1280 x 773 logical pixels.
const WINDOW: (f64, f64) = (1280.0, 773.0);

fn out_dir() -> PathBuf {
    // Why: the workspace `target/` folder, next to where `cargo xtask parity` reads from.
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/parity/rust");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn launch(data_dir: &std::path::Path) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: vec![],
        args: vec![],
        data_dir: Some(data_dir.to_path_buf()),
    })
    .unwrap();
    // 1. The window has the size of the reference pictures; then wait for the new layout to settle.
    app.call("ui.resize", json!({ "width": WINDOW.0, "height": WINDOW.1 }))
        .unwrap();
    app.wait_idle().unwrap();
    app
}

/// Photographs the window as state `id`; writes the picture and its sidecar (scale, size).
fn capture(app: &mut App, id: &str) {
    app.wait_settled().unwrap();
    let path = out_dir().join(format!("{id}.png"));
    // 1. The app answers with the display scale it drew at.
    let reply = app.call("ui.screenshot", json!({ "path": path })).unwrap();
    // 2. The sidecar is what the measuring tool reads the scale from.
    std::fs::write(
        out_dir().join(format!("{id}.json")),
        serde_json::to_string_pretty(&json!({
            "scale": reply["scale"],
            "width": reply["width"],
            "height": reply["height"],
        }))
        .unwrap(),
    )
    .unwrap();
}

/// Removes the picture of a state that cannot be reached, so an old picture is never measured as the current one.
fn forget(id: &str) {
    for ext in ["png", "json"] {
        std::fs::remove_file(out_dir().join(format!("{id}.{ext}"))).ok();
    }
}

/// What it takes to reach a state after the one before it.
enum Step {
    /// Click the widget with this test id.
    Click(&'static str),
    /// Click the opener, photograph the popover with this test id, then close it with Escape.
    Popover(&'static str, &'static str),
    /// Click the opener, wait for the widget that says the sheet has its result, photograph it, close it with Escape.
    Sheet(&'static str, &'static str),
}

#[test]
fn photograph_the_reference_states() {
    let data = temp_dir("parity").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&data);

    // 001: the dashboard with no repositories.
    app.wait_for_id("dashboard").unwrap();
    capture(&mut app, "001-dashboard-empty");

    // 002: the demo repository open, nothing selected.
    app.fake_pick_folder(repo.path()).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for("the history of the demo repository", |nodes| {
        nodes.iter().any(|n| n.id == "row-commit")
    })
    .unwrap();
    // The reference picture was taken with the pointer elsewhere; the click on "open" left it over a grid row, which then shows the
    // hover tint (`.ui-grid-row:hover`) instead of its own. A click on the lower pane's blank area moves it off the grid.
    app.click_id("browse-split-bottom").unwrap();
    capture(&mut app, "002-browse-no-selection");

    // 003: the second row (the stash's index commit) selected, as in the reference picture.
    let labels = app.labels_of_all("row-commit").unwrap();
    app.click_id_with_label("row-commit", &labels[1]).unwrap();
    capture(&mut app, "003-browse-commit-selected");

    // 004..006: the three lower-pane tabs; a tab the screen does not have yet leaves no picture.
    for (id, tab) in [
        ("004-lower-tab-commit", "tab-commit"),
        ("005-lower-tab-diff", "tab-diff"),
        ("006-lower-tab-file-tree", "tab-tree"),
    ] {
        if app.has_id(tab).unwrap() {
            app.click_id(tab).unwrap();
            capture(&mut app, id);
        } else {
            forget(id);
        }
    }

    // 007: the working tree row selected.
    if app.has_id("row-worktree").unwrap() {
        app.click_id("row-worktree").unwrap();
        capture(&mut app, "007-browse-worktree-row");
    } else {
        forget("007-browse-worktree-row");
    }

    // 009..033 are cumulative in the reference: its script clicked each toolbar control in turn without resetting, so from 009 on
    // the left panel stays hidden and from 016 on the Smart toggle is on. They start from the state of 008 (the first row, the
    // stash, selected; the File tree tab open). Steps whose opener is not built yet (the Fetch menu 018, file explorer 022, filter
    // options 023) leave no picture and change nothing here.
    if app.has_id("tab-tree").unwrap() {
        // 008: a right click on the first commit row selects it (the native menu is drawn by the OS and is not in the picture).
        app.right_click_id_with_label("row-commit", &labels[0]).unwrap();
        app.click_id("tab-tree").unwrap();
        capture(&mut app, "008-context-menu-commit-row");
        let steps: [(&str, Step); 22] = [
            (
                "009-toolbar-toolbar-toggle-left",
                Step::Click("toolbar-toggle-left"),
            ),
            (
                "010-toolbar-toolbar-repo",
                Step::Popover("toolbar-repo", "repo-popover"),
            ),
            (
                "011-toolbar-toolbar-branch",
                Step::Popover("toolbar-branch", "branch-popover"),
            ),
            ("012-toolbar-toolbar-search", Step::Click("toolbar-search")),
            (
                "013-toolbar-toolbar-match-case",
                Step::Click("toolbar-match-case"),
            ),
            (
                "014-toolbar-toolbar-whole-word",
                Step::Click("toolbar-whole-word"),
            ),
            ("015-toolbar-toolbar-regex", Step::Click("toolbar-regex")),
            ("016-toolbar-toolbar-smart", Step::Click("toolbar-smart")),
            (
                "017-toolbar-toolbar-pull",
                Step::Sheet("toolbar-pull", "dialog-ok"),
            ),
            (
                "019-toolbar-toolbar-push",
                Step::Sheet("toolbar-push", "push-dialog"),
            ),
            (
                "020-toolbar-toolbar-commit",
                Step::Sheet("toolbar-commit", "commit-dialog"),
            ),
            ("021-toolbar-toolbar-refresh", Step::Click("toolbar-refresh")),
            (
                "024-toolbar-toolbar-settings",
                Step::Sheet("toolbar-settings", "settings-dialog"),
            ),
            (
                "025-toolbar-toolbar-more",
                Step::Popover("toolbar-more", "more-menu"),
            ),
            (
                "026-toolbar-toolbar-branch",
                Step::Popover("toolbar-branch", "branch-popover"),
            ),
            (
                "027-toolbar-toolbar-pull",
                Step::Sheet("toolbar-pull", "dialog-ok"),
            ),
            (
                "028-toolbar-toolbar-push",
                Step::Sheet("toolbar-push", "push-dialog"),
            ),
            (
                "029-toolbar-toolbar-commit",
                Step::Sheet("toolbar-commit", "commit-dialog"),
            ),
            ("030-toolbar-toolbar-search", Step::Click("toolbar-search")),
            (
                "031-toolbar-toolbar-settings",
                Step::Sheet("toolbar-settings", "settings-dialog"),
            ),
            (
                "032-toolbar-toolbar-repo",
                Step::Popover("toolbar-repo", "repo-popover"),
            ),
            ("033-toolbar-toolbar-refresh", Step::Click("toolbar-refresh")),
        ];
        for (id, step) in steps {
            match step {
                Step::Click(opener) => {
                    if app.has_id(opener).unwrap() {
                        app.click_id(opener).unwrap();
                        capture(&mut app, id);
                    } else {
                        forget(id);
                    }
                }
                Step::Sheet(opener, ready) => {
                    if app.has_id(opener).unwrap() {
                        app.click_id(opener).unwrap();
                        app.wait_for_id(ready).unwrap();
                        app.wait_idle().unwrap();
                        capture(&mut app, id);
                        app.key("Escape", false, false, false).unwrap();
                        app.wait_settled().unwrap();
                    } else {
                        forget(id);
                    }
                }
                Step::Popover(opener, popover) => {
                    app.click_id(opener).unwrap();
                    if app.has_id(popover).unwrap() {
                        capture(&mut app, id);
                    } else {
                        forget(id);
                    }
                    // Escape closes it; the next step starts from the closed state.
                    app.key("Escape", false, false, false).unwrap();
                    app.wait_settled().unwrap();
                }
            }
        }
    }

    // 037, 039, 041: the menu bar's New Repository…, Clone Repository… and Keyboard Shortcuts….
    for (item, dialog, id) in [
        ("new", "init-dialog", "037-menu-file-new-repository"),
        ("clone", "clone-dialog", "039-menu-file-clone-repository"),
        ("shortcuts", "settings-dialog", "041-menu-help-keyboard-shortcuts"),
    ] {
        app.call("app.menuChoose", json!({ "id": item })).unwrap();
        app.wait_for_id(dialog).unwrap();
        app.wait_idle().unwrap();
        // A dialog fades in; its picture is taken when it is all there.
        std::thread::sleep(std::time::Duration::from_millis(250));
        capture(&mut app, id);
        app.key("Escape", false, false, false).unwrap();
        app.wait_settled().unwrap();
    }

    // 040: Window > Show Dashboard (here the repository pill's "Open Dashboard…", the native layout's way back) with the demo
    // repository listed under Recent repositories. The reference pictures 034-036, 038 and 042 show a
    // native menu, a folder picker, a deferred feature or a screen that another picture has.
    if app.has_id("toolbar-repo").unwrap() {
        app.click_id("toolbar-repo").unwrap();
        app.click_id("repo-popover-dashboard").unwrap();
        app.wait_for_id("dashboard").unwrap();
        capture(&mut app, "040-menu-window-show-dashboard");
    } else {
        forget("040-menu-window-show-dashboard");
    }
    assert!(app.quit().unwrap());
}

/// The menu bar items whose dialogs were photographed in the Electron app on macOS (P8-01): the item, the picture's name after
/// `mac-<theme>-`, the dialog's test id and its box (x, y, width, height) in the picture's `*.layout.json`.
const DIALOGS: [(&str, &str, &str, [f64; 4]); 27] = [
    (
        "clean",
        "changes-clean",
        "cleanup-dialog",
        [330.0, 37.0, 620.0, 700.0],
    ),
    (
        "sparse",
        "repo-sparse",
        "sparse-dialog",
        [280.0, 127.0, 720.0, 520.0],
    ),
    (
        "bisect-dialog",
        "bisect-dialog",
        "bisect-dialog",
        [480.0, 225.0, 320.0, 324.0],
    ),
    (
        "patch-format",
        "patch-format",
        "format-patch-dialog",
        [250.0, 107.0, 780.0, 560.0],
    ),
    (
        "patch-apply",
        "patch-apply",
        "apply-patch-dialog",
        [290.0, 287.0, 700.0, 198.0],
    ),
    (
        "patch-view",
        "patch-view",
        "view-patch-dialog",
        [210.0, 107.0, 860.0, 560.0],
    ),
    (
        "verify",
        "repo-verify",
        "verify-dialog",
        [190.0, 67.0, 900.0, 640.0],
    ),
    (
        "add-files",
        "changes-addfiles",
        "add-files-dialog",
        [360.0, 272.0, 560.0, 228.0],
    ),
    (
        "gitignore",
        "repo-editfile-gitignore",
        "edit-repo-file-dialog",
        [210.0, 107.0, 860.0, 560.0],
    ),
    (
        "config",
        "repo-editfile-config",
        "edit-repo-file-dialog",
        [210.0, 107.0, 860.0, 560.0],
    ),
    (
        "history.reflog",
        "history-reflog",
        "reflog-dialog",
        [250.0, 127.0, 780.0, 520.0],
    ),
    (
        "archive",
        "branch-archive",
        "archive-dialog",
        [320.0, 87.0, 640.0, 600.0],
    ),
    (
        "new-branch",
        "branch-create",
        "create-branch-dialog",
        [360.0, 226.0, 560.0, 322.0],
    ),
    (
        "new-tag",
        "tag-create",
        "create-tag-dialog",
        [380.0, 153.0, 520.0, 468.0],
    ),
    (
        "merge",
        "branch-merge",
        "merge-dialog",
        [360.0, 203.0, 560.0, 367.0],
    ),
    (
        "rebase",
        "branch-rebase",
        "rebase-dialog",
        [210.0, 77.0, 860.0, 620.0],
    ),
    (
        "cherry-pick",
        "branch-cherrypick",
        "cherry-pick-dialog",
        [320.0, 229.0, 640.0, 315.0],
    ),
    (
        "revert",
        "branch-revert",
        "revert-dialog",
        [320.0, 262.0, 640.0, 250.0],
    ),
    (
        "stash-manage",
        "stash-manage",
        "stash-dialog",
        [160.0, 77.0, 960.0, 620.0],
    ),
    (
        "sub-manage",
        "repo-submodules",
        "submodules-dialog",
        [210.0, 147.0, 860.0, 480.0],
    ),
    (
        "worktrees",
        "repo-worktrees",
        "worktrees-dialog",
        [260.0, 177.0, 760.0, 420.0],
    ),
    (
        "remotes",
        "repo-remotes",
        "remotes-dialog",
        [230.0, 147.0, 820.0, 480.0],
    ),
    (
        "go-commit",
        "history-gocommit",
        "go-to-commit-dialog",
        [360.0, 188.0, 560.0, 397.0],
    ),
    (
        "grep",
        "history-grep",
        "grep-dialog",
        [260.0, 127.0, 760.0, 520.0],
    ),
    (
        "filter-dialog",
        "history-filterdialog",
        "revision-filter-dialog",
        [410.0, 21.0, 460.0, 732.0],
    ),
    (
        "reset",
        "changes-reset",
        "reset-changes-dialog",
        [400.0, 304.0, 480.0, 165.0],
    ),
    (
        "commit",
        "changes-commit",
        "commit-dialog",
        [100.0, 27.0, 1080.0, 720.0],
    ),
];

/// Photographs every dialog of [`DIALOGS`] in one theme, over the demo repository with its second row selected.
fn photograph_dialogs(theme: &str) {
    let data = temp_dir(&format!("parity-{theme}")).unwrap();
    // 1. The theme is a stored setting, there before the start.
    let settings = data.join("config").join("GitExt").join("settings.json");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let inner = json!({ "appearance": { "theme": theme } }).to_string();
    std::fs::write(&settings, json!({ "gitext.settings": inner }).to_string()).unwrap();
    // 2. The state every picture starts from.
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&data);
    app.wait_for_id("dashboard").unwrap();
    app.fake_pick_folder(repo.path()).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("row-commit").unwrap();
    let labels = app.labels_of_all("row-commit").unwrap();
    app.click_id_with_label("row-commit", &labels[1]).unwrap();
    capture(&mut app, &format!("mac-{theme}-browse"));
    // 3. Each dialog: choose it in the menu bar, photograph it, close it.
    let mut wrong = Vec::new();
    for (item, state, dialog, want) in DIALOGS {
        let name = format!("mac-{theme}-{state}");
        app.call("app.menuChoose", json!({ "id": item })).unwrap();
        app.wait_settled().unwrap();
        // An item whose dialog is not on screen leaves no picture: the window alone is another state.
        let nodes = app.inspect().unwrap().0;
        let Some(node) = nodes.iter().find(|n| n.id == dialog) else {
            forget(&name);
            wrong.push(format!("{state}: no {dialog}"));
            continue;
        };
        // The box is the original's within 2 px (the plan's tolerance for places and sizes).
        // The app reports left, top, right, bottom.
        let [left, top, right, bottom] = node.rect;
        let got = [left, top, right - left, bottom - top];
        // The one exception: New tag's message box keeps the 85 px its source asks for (`rows={4}`), where the original's style sheet
        // squeezes it to 24, so the box is 61 px higher (for the owner's sign-off, P8-06).
        let extra = if state == "tag-create" { 61.0 } else { 0.0 };
        let want = [want[0], want[1] - extra / 2.0, want[2], want[3] + extra];
        if got.iter().zip(want).any(|(g, w)| (g - w).abs() > 2.0) {
            wrong.push(format!("{state}: {got:?}, the original {want:?}"));
        }
        // A dialog fades in; its picture is taken when it is all there.
        std::thread::sleep(std::time::Duration::from_millis(250));
        capture(&mut app, &name);
        // Escape closes it; more than one when the first only closes a list inside the dialog.
        for _ in 0..3 {
            if !app.has_id(dialog).unwrap() {
                break;
            }
            app.key("Escape", false, false, false).unwrap();
            app.wait_settled().unwrap();
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(app.quit().unwrap());
}

#[test]
fn photograph_the_menu_dialogs_in_the_light_theme() {
    photograph_dialogs("light");
}

#[test]
fn photograph_the_menu_dialogs_in_the_dark_theme() {
    photograph_dialogs("dark");
}
