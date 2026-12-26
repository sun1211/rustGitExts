//! P8-04j: the rows picked in the revision grid (`revision-grid.test.ts` "Shift+↓ extends …", "two selected commits show their difference
//! in the Diff tab"; `browse-window.tsx` `selectedRows`, `diff-tab.tsx` `getSource`).
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_e2e_client::{launch_app, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::{json, Value};

fn launch(repo: &TempRepo) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![repo.path().to_string_lossy().into_owned()],
        data_dir: None,
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": 1280.0, "height": 773.0 }))
        .unwrap();
    app.wait_for_id("row-commit").unwrap();
    app.wait_idle().unwrap();
    app
}

/// `count` commits, "Commit 1" the oldest; each writes its number into a.txt.
fn repo(count: usize) -> TempRepo {
    let repo = TempRepo::in_folder("grid-selection").unwrap();
    for i in 1..=count {
        repo.commit_file("a.txt", &format!("{i}\n"), &format!("Commit {i}"))
            .unwrap();
    }
    repo
}

fn pick(app: &mut App, subject: &str, cmd: bool, shift: bool) {
    app.click_id_with_label_holding("row-commit", subject, cmd, shift)
        .unwrap();
    app.wait_idle().unwrap();
}

/// The Commit tab's message.
fn shown(app: &mut App, subject: &str) {
    app.wait_for(&format!("{subject} in the Commit tab"), |n: &[Node]| {
        n.iter()
            .any(|x| x.id == "commit-info-message" && x.label.as_deref().is_some_and(|l| l.trim() == subject))
    })
    .unwrap();
}

/// The subjects of the selected rows, by their nodes.
fn selected(app: &mut App) -> Vec<String> {
    app.labels_of_all("grid-row-selected").unwrap()
}

fn item(nodes: &Value, id: &str) -> Option<Value> {
    nodes.as_array()?.iter().find_map(|node| {
        if node["id"] == id && node.get("items").is_none() {
            return Some(node.clone());
        }
        item(&node["items"], id).or_else(|| item(&node["children"], id))
    })
}

/// The added and removed lines of the file on show in the Diff tab.
fn diff_lines(app: &mut App) -> Vec<String> {
    app.click_id_with_label("diff-file-row", "a.txt").unwrap();
    app.wait_for("the diff", |n: &[Node]| {
        n.iter().any(|x| x.id.starts_with("diff-line-0-"))
    })
    .unwrap();
    let nodes = app.inspect().unwrap().0;
    let lines = nodes.iter().filter(|x| x.id.starts_with("diff-line-0-"));
    lines.filter_map(|x| x.label.clone()).collect()
}

#[test]
fn gs_01_two_commits_are_compared_from_the_first_picked_to_the_second() {
    let repo = repo(4);
    let mut app = launch(&repo);
    // 1. Commit 1, then Commit 4: the Commit tab follows the last one, the diff goes from 1 to 4.
    pick(&mut app, "Commit 1", false, false);
    pick(&mut app, "Commit 4", true, false);
    shown(&mut app, "Commit 4");
    app.click_id("tab-diff").unwrap();
    assert_eq!(diff_lines(&mut app), ["-1", "+4"]);
    // 2. Picked the other way round, so is the diff.
    pick(&mut app, "Commit 3", false, false);
    pick(&mut app, "Commit 1", true, false);
    assert_eq!(diff_lines(&mut app), ["-3", "+1"]);
    // 3. The menu bar compares them in the same order.
    let menu = app.call("app.menu", json!({})).unwrap();
    let compare = item(&menu, "compare-selected").expect("Compare Selected Commits");
    assert_eq!(compare["enabled"], json!(true));
    app.call("app.menuChoose", json!({ "id": "compare-selected" }))
        .unwrap();
    app.wait_for_id("compare-dialog").unwrap();
    let full = |rev: &str| repo.git(&["rev-parse", rev]).unwrap().trim().to_owned();
    let value = |app: &mut App, id: &str| app.label_of(id).unwrap().unwrap_or_default();
    assert!(value(&mut app, "compare-first").contains(&full("HEAD~1")[..8]));
    assert!(value(&mut app, "compare-second").contains(&full("HEAD~3")[..8]));
    assert!(app.quit().unwrap());
}

#[test]
fn gs_02_shift_extends_command_toggles_and_the_keys_bring_the_row_into_view() {
    let repo = repo(40);
    let mut app = launch(&repo);
    // 1. Shift and an arrow, Shift and a click, Command and a click.
    pick(&mut app, "Commit 40", false, false);
    app.key("ArrowDown", false, true, false).unwrap();
    app.wait_idle().unwrap();
    assert_eq!(selected(&mut app), ["Commit 40", "Commit 39"]);
    shown(&mut app, "Commit 39");
    pick(&mut app, "Commit 40", false, false);
    pick(&mut app, "Commit 38", false, true);
    assert_eq!(selected(&mut app), ["Commit 40", "Commit 39", "Commit 38"]);
    pick(&mut app, "Commit 38", true, false);
    assert_eq!(selected(&mut app), ["Commit 40", "Commit 39"]);
    // Two clicks on the row within the double-click time also open the Diff tab, as in the original.
    app.click_id("tab-commit").unwrap();
    // 2. End goes to the oldest commit and shows it; Home comes back.
    app.key("End", false, false, false).unwrap();
    shown(&mut app, "Commit 1");
    app.wait_for("Commit 1 is in view", |n: &[Node]| {
        n.iter()
            .any(|x| x.id == "row-commit" && x.label.as_deref() == Some("Commit 1"))
    })
    .unwrap();
    app.key("Home", false, false, false).unwrap();
    shown(&mut app, "Commit 40");
    app.wait_for("Commit 40 is in view", |n: &[Node]| {
        n.iter()
            .any(|x| x.id == "row-commit" && x.label.as_deref() == Some("Commit 40"))
    })
    .unwrap();
    assert!(app.quit().unwrap());
}
