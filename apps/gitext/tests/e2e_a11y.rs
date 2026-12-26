//! P8-05: what a screen reader is told (`aria-*` attributes of the original; `app-dialogs.test.ts` "every input has an accessible name").
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions};
use gx_test_support::TempRepo;
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// The menu bar's items that open a dialog, with the dialog's id.
const DIALOGS: [(&str, &str); 27] = [
    ("clean", "cleanup-dialog"),
    ("sparse", "sparse-dialog"),
    ("bisect-dialog", "bisect-dialog"),
    ("patch-format", "format-patch-dialog"),
    ("patch-apply", "apply-patch-dialog"),
    ("patch-view", "view-patch-dialog"),
    ("verify", "verify-dialog"),
    ("add-files", "add-files-dialog"),
    ("gitignore", "edit-repo-file-dialog"),
    ("config", "edit-repo-file-dialog"),
    ("history.reflog", "reflog-dialog"),
    ("archive", "archive-dialog"),
    ("new-branch", "create-branch-dialog"),
    ("new-tag", "create-tag-dialog"),
    ("merge", "merge-dialog"),
    ("rebase", "rebase-dialog"),
    ("cherry-pick", "cherry-pick-dialog"),
    ("revert", "revert-dialog"),
    ("stash-manage", "stash-dialog"),
    ("sub-manage", "submodules-dialog"),
    ("worktrees", "worktrees-dialog"),
    ("remotes", "remotes-dialog"),
    ("go-commit", "go-to-commit-dialog"),
    ("grep", "grep-dialog"),
    ("filter-dialog", "revision-filter-dialog"),
    ("reset", "reset-changes-dialog"),
    ("commit", "commit-dialog"),
];

fn launch(repo: &TempRepo, data: &std::path::Path) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![],
        data_dir: Some(data.to_path_buf()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": 1280.0, "height": 773.0 }))
        .unwrap();
    app
}

/// Adds every widget of the screen that takes a click and has no role or no name to `wrong` (one line for equal ones).
fn check(app: &mut App, screen: &str, wrong: &mut BTreeSet<String>) {
    app.wait_idle().unwrap();
    // 1. The first call turns the list on; the frames after it fill it.
    app.wait_until_spoken().unwrap();
    let nodes = app.call("ui.spoken", json!({})).unwrap();
    let nodes = nodes.as_array().unwrap().clone();
    // 2. A screen always has something to press: an empty list would prove nothing.
    assert!(nodes.len() > 1, "{screen}: only {} widgets", nodes.len());
    let side = |node: &Value, a: usize, b: usize| {
        node["rect"][b].as_f64().unwrap() - node["rect"][a].as_f64().unwrap()
    };
    let text = |node: &Value, key: &str| node[key].as_str().map(str::to_owned);
    for node in &nodes {
        let role = text(node, "role").unwrap_or_default();
        // A divider has no name in the original either (`role="separator"`), and the toolkit's own scroll bars say nothing.
        let scroll_bar = node["id"].is_null() && side(node, 0, 2).min(side(node, 1, 3)) <= 12.0;
        if role == "Splitter" || scroll_bar {
            continue;
        }
        if role != "Unknown" && role != "GenericContainer" && node["name"].is_string() {
            continue;
        }
        let id = text(node, "id").unwrap_or_else(|| format!("no id at {}", node["rect"]));
        wrong.insert(format!("{screen}: {id}, role {role}, name {}", node["name"]));
    }
}

/// Every screen's pressable widgets have a role and a name: the dashboard, the main window, 27 dialogs and every settings page.
#[test]
fn a11y_tree_every_widget_that_takes_a_click_has_a_role_and_a_name() {
    let data = temp_dir("a11y").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&repo, &data);
    let mut wrong = BTreeSet::new();
    // 1. The dashboard, empty.
    app.wait_for_id("dashboard").unwrap();
    check(&mut app, "dashboard", &mut wrong);
    // 2. The main window: a commit in each tab, then the uncommitted changes.
    app.fake_pick_folder(repo.path()).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("row-commit").unwrap();
    let labels = app.labels_of_all("row-commit").unwrap();
    app.click_id_with_label("row-commit", &labels[1]).unwrap();
    for tab in ["tab-commit", "tab-diff", "tab-tree"] {
        app.click_id(tab).unwrap();
        check(&mut app, tab, &mut wrong);
    }
    // 2b. The menus of the toolbar and of a row.
    for (opener, menu) in [
        ("toolbar-repo", "repo-popover"),
        ("toolbar-branch", "branch-popover"),
        ("toolbar-more", "more-menu"),
    ] {
        app.click_id(opener).unwrap();
        app.wait_for_id(menu).unwrap();
        check(&mut app, menu, &mut wrong);
        app.key("Escape", false, false, false).unwrap();
        app.wait_settled().unwrap();
    }
    // 3. Every dialog of the menu bar.
    for (item, dialog) in DIALOGS {
        app.call("app.menuChoose", json!({ "id": item })).unwrap();
        app.wait_for_id(dialog).unwrap();
        check(&mut app, dialog, &mut wrong);
        // Escape closes it; more than one when the first only closes a list inside the dialog.
        for _ in 0..3 {
            if !app.has_id(dialog).unwrap() {
                break;
            }
            app.key("Escape", false, false, false).unwrap();
            app.wait_settled().unwrap();
        }
    }
    // 4. Every settings page.
    app.call("app.menuChoose", json!({ "id": "settings" })).unwrap();
    app.wait_for_id("settings-dialog").unwrap();
    let nodes = app.inspect().unwrap().0;
    let pages: BTreeSet<String> = nodes
        .into_iter()
        .map(|n| n.id)
        .filter(|id| id.starts_with("settings-page-"))
        .collect();
    assert!(pages.len() >= 14, "{pages:?}");
    for page in pages {
        app.click_id(&page).unwrap();
        check(&mut app, &page, &mut wrong);
    }
    let wrong: Vec<String> = wrong.into_iter().collect();
    assert!(wrong.is_empty(), "{} widgets:\n{}", wrong.len(), wrong.join("\n"));
    assert!(app.quit().unwrap());
}

/// The test ids that have the keyboard.
fn focused(app: &mut App) -> Vec<String> {
    let nodes = app.inspect().unwrap().0;
    nodes.into_iter().filter(|n| n.focused).map(|n| n.id).collect()
}

/// Presses Tab until `id` has the keyboard.
fn tab_to(app: &mut App, id: &str) {
    let mut stops = Vec::new();
    for _ in 0..90 {
        let now = focused(app);
        if now.iter().any(|f| f == id) {
            return;
        }
        stops.extend(now);
        app.key("Tab", false, false, false).unwrap();
    }
    panic!("Tab never reached {id}: {stops:?}");
}

/// Spec `dialog.tsx` (a modal form): Tab goes round inside the dialog, never into the window behind it; Enter presses the button that has the
/// keyboard, so on Cancel it cancels, and in a field it submits.
#[test]
fn keyboard_paths_a_dialog_keeps_tab_and_enter_presses_the_focused_button() {
    let data = temp_dir("a11y-keys").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&repo, &data);
    app.wait_for_id("dashboard").unwrap();
    app.fake_pick_folder(repo.path()).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("row-commit").unwrap();
    let branches = |repo: &TempRepo| repo.git(&["branch", "--list", "by-keyboard"]).unwrap();
    // 1. The name field has the keyboard when the dialog opens.
    app.call("app.menuChoose", json!({ "id": "new-branch" })).unwrap();
    app.wait_for_id("create-branch-dialog").unwrap();
    app.wait_settled().unwrap();
    assert_eq!(focused(&mut app), ["branch-name"]);
    app.call("ui.text", json!({ "text": "by-keyboard" })).unwrap();
    app.wait_settled().unwrap();
    // 2. Two rounds of Tab: only the dialog's own controls, and it comes back to the field.
    let mut seen = Vec::new();
    for _ in 0..16 {
        app.key("Tab", false, false, false).unwrap();
        seen.extend(focused(&mut app));
    }
    let behind: Vec<&String> = seen
        .iter()
        .filter(|id| {
            [
                "toolbar-",
                "repo-tab",
                "left-panel",
                "root:",
                "twisty:",
                "tab-",
                "grid-",
            ]
            .iter()
            .any(|p| id.starts_with(p))
        })
        .collect();
    assert!(behind.is_empty(), "behind the dialog: {behind:?}");
    assert!(
        seen.iter().filter(|id| *id == "branch-name").count() >= 2,
        "{seen:?}"
    );
    // 3. Enter on Cancel cancels.
    tab_to(&mut app, "dialog-cancel");
    app.key("Enter", false, false, false).unwrap();
    app.wait_for("the dialog closed", |n| {
        n.iter().all(|x| x.id != "create-branch-dialog")
    })
    .unwrap();
    app.wait_idle().unwrap();
    assert_eq!(branches(&repo), "", "Enter on Cancel made the branch");
    // 4. Enter in the field submits.
    app.call("app.menuChoose", json!({ "id": "new-branch" })).unwrap();
    app.wait_for_id("create-branch-dialog").unwrap();
    app.wait_settled().unwrap();
    app.call("ui.text", json!({ "text": "by-keyboard" })).unwrap();
    app.wait_settled().unwrap();
    app.key("Enter", false, false, false).unwrap();
    app.wait_for("the dialog closed", |n| {
        n.iter().all(|x| x.id != "create-branch-dialog")
    })
    .unwrap();
    app.wait_idle().unwrap();
    assert!(branches(&repo).contains("by-keyboard"));
    assert!(app.quit().unwrap());
}

/// Spec `confirm` with a danger: Cancel has the keyboard when the question opens. Tab reaches the other button, and Enter presses the one that
/// has it.
#[test]
fn keyboard_paths_a_question_presses_the_button_that_has_the_keyboard() {
    let data = temp_dir("a11y-question").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    std::fs::write(repo.path().join("left-over.txt"), "not tracked\n").unwrap();
    let mut app = launch(&repo, &data);
    app.wait_for_id("dashboard").unwrap();
    app.fake_pick_folder(repo.path()).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("row-commit").unwrap();
    app.call("app.menuChoose", json!({ "id": "clean" })).unwrap();
    app.wait_for_id("cleanup-dialog").unwrap();
    app.wait_idle().unwrap();
    // 1. Tab to Cancel and Enter: the file stays. Tab to the other button and Enter: it is deleted.
    for (button, stays) in [("dialog-cancel", true), ("dialog-ok", false)] {
        app.click_id("dialog-ok").unwrap();
        app.wait_for_id("confirm-dialog").unwrap();
        tab_to(&mut app, button);
        app.key("Enter", false, false, false).unwrap();
        app.wait_for("the question closed", |n| {
            n.iter().all(|x| x.id != "confirm-dialog")
        })
        .unwrap();
        app.wait_idle().unwrap();
        assert_eq!(repo.path().join("left-over.txt").exists(), stays, "{button}");
    }
    assert!(app.quit().unwrap());
}

/// The main window by keyboard only (`virtual-grid.tsx` and `tab-control.tsx`: one Tab stop each, the arrows go through them; `ui-components`
/// "TabControl: arrow keys move focus between the lower tabs", "SplitContainer: … keyboard-resizable separator").
#[test]
fn keyboard_paths_the_main_window_is_reached_and_used_by_keyboard() {
    let data = temp_dir("a11y-window").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&repo, &data);
    app.wait_for_id("dashboard").unwrap();
    app.fake_pick_folder(repo.path()).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("row-commit").unwrap();
    app.wait_idle().unwrap();
    // 1. Tab goes from the toolbar to the left panel, the rows, the tabs and the dividers, and the rows are one stop.
    let mut stops = Vec::new();
    for _ in 0..70 {
        app.key("Tab", false, false, false).unwrap();
        stops.extend(focused(&mut app));
    }
    let first = |id: &str| {
        stops
            .iter()
            .position(|s| s == id)
            .unwrap_or_else(|| panic!("no stop {id}: {stops:?}"))
    };
    let order = [
        "toolbar-toggle-left",
        "left-panel-filter",
        "grid-rows",
        "tab-commit",
        "browse-splitter-left",
    ]
    .map(first);
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?} in {stops:?}");
    let after = &stops[first("grid-rows") + 1..first("tab-commit")];
    assert!(after.is_empty(), "between the rows and the tabs: {after:?}");
    assert!(
        !stops.iter().any(|s| s == "tab-diff"),
        "only the chosen tab is a stop"
    );
    let rows = |s: &&String| s.starts_with("grid-resize") || s.starts_with("root:");
    assert_eq!(
        stops.iter().find(rows),
        None,
        "a column edge or a tree row is a stop"
    );
    // 2. The arrows go through the rows.
    tab_to(&mut app, "grid-rows");
    app.key("End", false, false, false).unwrap();
    app.key("ArrowUp", false, false, false).unwrap();
    app.wait_idle().unwrap();
    let picked = app.labels_of_all("grid-row-selected").unwrap();
    assert_eq!(picked, ["Add app module"], "the row above the oldest commit");
    assert_eq!(focused(&mut app), ["grid-rows"]);
    // 3. Right and Left go along the tabs and round the end; the rows' choice stays.
    tab_to(&mut app, "tab-commit");
    for (key, tab) in [
        ("ArrowRight", "tab-diff"),
        ("ArrowRight", "tab-tree"),
        ("ArrowRight", "tab-commit"),
        ("ArrowLeft", "tab-tree"),
        ("ArrowLeft", "tab-diff"),
    ] {
        app.key(key, false, false, false).unwrap();
        app.wait_settled().unwrap();
        assert_eq!(focused(&mut app), [tab], "after {key}");
    }
    assert!(app.has_id("diff-files").unwrap() || app.has_id("diff-file-row").unwrap());
    app.key("ArrowDown", false, false, false).unwrap();
    app.wait_idle().unwrap();
    assert_eq!(
        app.labels_of_all("grid-row-selected").unwrap(),
        picked,
        "the arrow went to the rows"
    );
    // 4. The divider of the left panel moves by 16 px a press.
    tab_to(&mut app, "browse-splitter-left");
    let left = |app: &mut App| {
        let nodes = app.inspect().unwrap().0;
        nodes
            .iter()
            .find(|n| n.id == "browse-splitter-left")
            .unwrap()
            .rect[0]
    };
    let before = left(&mut app);
    app.key("ArrowRight", false, false, false).unwrap();
    app.key("ArrowRight", false, false, false).unwrap();
    app.wait_idle().unwrap();
    assert!(
        (left(&mut app) - before - 32.0).abs() < 1.0,
        "{before} to {}",
        left(&mut app)
    );
    let shot = std::env::var("GITEXT_A11Y_SHOT").unwrap_or_default();
    if !shot.is_empty() {
        tab_to(&mut app, "toolbar-refresh");
        app.screenshot(std::path::Path::new(&shot)).unwrap();
    }
    assert!(app.quit().unwrap());
}

/// Spec `tree-view.tsx` `handleTreeKey`: the left panel and a file list are one Tab stop each; the arrows choose, open and close.
#[test]
fn keyboard_paths_the_trees_are_walked_with_the_arrows() {
    let data = temp_dir("a11y-trees").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&repo, &data);
    app.wait_for_id("dashboard").unwrap();
    app.fake_pick_folder(repo.path()).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("branch:main").unwrap();
    app.wait_idle().unwrap();
    let press = |app: &mut App, key: &str| {
        app.key(key, false, false, false).unwrap();
        app.wait_idle().unwrap();
    };
    // 1. The left panel. The first row is a header: Left closes it, Right opens it again.
    tab_to(&mut app, "repo-tree");
    press(&mut app, "Home");
    press(&mut app, "ArrowLeft");
    assert!(!app.has_id("branch:main").unwrap(), "Left closes Branches");
    press(&mut app, "ArrowRight");
    assert!(app.has_id("branch:main").unwrap(), "Right opens Branches");
    // 2. Down passes over the folder to the branch, and the grid goes to its commit.
    press(&mut app, "ArrowDown");
    let head = repo.git(&["log", "-1", "--format=%s", "main"]).unwrap();
    app.wait_for("the branch's commit is selected", |n| {
        n.iter()
            .any(|x| x.id == "grid-row-selected" && x.label.as_deref() == Some(head.trim()))
    })
    .unwrap();
    assert_eq!(focused(&mut app), ["repo-tree"], "the arrows stay in the tree");
    // 3. The Diff tab's list: Down goes to the first file and shows its diff.
    app.click_id_with_label("row-commit", "Add app module").unwrap();
    app.click_id("tab-diff").unwrap();
    app.wait_for_id("diff-file-row").unwrap();
    tab_to(&mut app, "diff-file-list-tree");
    press(&mut app, "ArrowDown");
    app.wait_for("the file's diff", |n| {
        n.iter().any(|x| x.id.starts_with("diff-line-0-"))
    })
    .unwrap();
    assert_eq!(
        app.labels_of_all("grid-row-selected").unwrap(),
        ["Add app module"]
    );
    assert!(app.quit().unwrap());
}

/// Spec `dialog.tsx` (`previouslyFocused.focus()`): a dialog that closes gives the keyboard back to the widget that had it.
#[test]
fn keyboard_paths_a_closed_dialog_gives_the_keyboard_back() {
    let data = temp_dir("a11y-back").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&repo, &data);
    app.wait_for_id("dashboard").unwrap();
    app.fake_pick_folder(repo.path()).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("toolbar-settings").unwrap();
    app.wait_idle().unwrap();
    // 1. Settings, opened from its button and closed with Escape; then the same with the next one.
    for (button, dialog) in [
        ("toolbar-settings", "settings-dialog"),
        ("toolbar-commit", "commit-dialog"),
    ] {
        tab_to(&mut app, button);
        app.key("Enter", false, false, false).unwrap();
        app.wait_for_id(dialog).unwrap();
        app.wait_idle().unwrap();
        app.key("Escape", false, false, false).unwrap();
        app.wait_for("the dialog is gone", |n| n.iter().all(|x| x.id != dialog))
            .unwrap();
        app.wait_idle().unwrap();
        assert_eq!(focused(&mut app), [button], "after {dialog}");
    }
    assert!(app.quit().unwrap());
}

/// Spec `dialog.tsx` `focusFirstField`: a dialog that opens has the keyboard in its first field (the names are those of the original's
/// pictures); one without a usable field has it in none.
#[test]
fn keyboard_paths_a_dialog_opens_in_its_first_field() {
    let data = temp_dir("a11y-first").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&repo, &data);
    app.wait_for_id("dashboard").unwrap();
    app.fake_pick_folder(repo.path()).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("row-commit").unwrap();
    for (item, field) in [
        ("patch-view", Some("view-patch-path")),
        ("history.reflog", Some("reflog-ref")),
        ("stash-manage", Some("stash-file-filter")),
        ("remotes", Some("remote-url")),
        ("sub-manage", Some("submodule-name")),
        ("archive", Some("archive-revision")),
        // Its text is read after it opened.
        ("config", None),
        // A loading dialog without fields opened first.
        ("settings", None),
        ("worktrees", None),
    ] {
        app.call("app.menuChoose", json!({ "id": item })).unwrap();
        app.wait_for("the dialog", |n| n.iter().any(|x| x.id == "dialog-close"))
            .unwrap();
        app.wait_idle().unwrap();
        assert_eq!(focused(&mut app), Vec::from_iter(field), "{item}");
        app.key("Escape", false, false, false).unwrap();
        app.wait_for("no dialog", |n| n.iter().all(|x| x.id != "dialog-close"))
            .unwrap();
    }
    assert!(app.quit().unwrap());
}
