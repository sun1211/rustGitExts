//! P8-04h: what View shows and hides (`mac-spec.ts` View, `layout-state.ts`, `browse-window.tsx` `renderRevisionArea`): the grid's columns, the
//! details and where they are. Each is remembered.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::{json, Value};
use std::path::Path;

fn launch(repo: &TempRepo, data: &Path) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![repo.path().to_string_lossy().into_owned()],
        data_dir: Some(data.to_owned()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": 1280.0, "height": 773.0 }))
        .unwrap();
    app.wait_for_id("row-commit").unwrap();
    app.wait_idle().unwrap();
    app
}

/// Too long for one line of a 420 px pane, not for the lower pane.
const LONG: &str = "A subject that is long enough to need a second line beside the grid";

fn fixture() -> TempRepo {
    let repo = TempRepo::in_folder("view-menu").unwrap();
    repo.commit_file("a.txt", "a\n", LONG).unwrap();
    repo
}

fn item(nodes: &Value, id: &str) -> Option<Value> {
    nodes.as_array()?.iter().find_map(|node| {
        if node["id"] == id && node.get("items").is_none() {
            return Some(node.clone());
        }
        item(&node["items"], id).or_else(|| item(&node["children"], id))
    })
}

fn field(app: &mut App, id: &str, key: &str) -> Value {
    let menu = app.call("app.menu", json!({})).unwrap();
    item(&menu, id).unwrap_or_else(|| panic!("no menu item {id}"))[key].clone()
}

fn choose(app: &mut App, id: &str) {
    app.call("app.menuChoose", json!({ "id": id })).unwrap();
    app.wait_idle().unwrap();
}

fn rect(app: &mut App, id: &str) -> [f64; 4] {
    app.wait_for_id(id).unwrap().rect
}

fn columns(app: &mut App) -> Vec<String> {
    app.labels_of_all("grid-column").unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1.5
}

#[test]
fn vw_01_a_column_hides_shows_and_stays_hidden_after_a_restart() {
    let (repo, data) = (fixture(), temp_dir("view-menu").unwrap());
    let mut app = launch(&repo, &data);
    assert_eq!(columns(&mut app), ["MESSAGE", "AUTHOR", "DATE", "ID"]);
    for column in ["col-graph", "col-author", "col-date", "col-id"] {
        assert_eq!(field(&mut app, column, "checked"), json!(true), "{column}");
    }
    let with_graph = rect(&mut app, "row-commit");
    choose(&mut app, "col-author");
    assert_eq!(field(&mut app, "col-author", "checked"), json!(false));
    assert_eq!(columns(&mut app), ["MESSAGE", "DATE", "ID"]);
    // Without the graph the message starts at the grid's edge.
    choose(&mut app, "col-graph");
    let (grid, row) = (rect(&mut app, "revision-grid"), rect(&mut app, "row-commit"));
    assert!(
        row[0] < with_graph[0] && row[0] - grid[0] < 12.0,
        "{row:?} in {grid:?}"
    );
    assert!(app.quit().unwrap());
    let mut app = launch(&repo, &data);
    assert_eq!(columns(&mut app), ["MESSAGE", "DATE", "ID"]);
    choose(&mut app, "col-author");
    choose(&mut app, "col-graph");
    assert_eq!(columns(&mut app), ["MESSAGE", "AUTHOR", "DATE", "ID"]);
    assert!(near(rect(&mut app, "row-commit")[0], with_graph[0]));
    assert!(app.quit().unwrap());
}

#[test]
fn vw_02_the_details_hide_by_the_menu_and_the_key_and_the_grid_takes_their_room() {
    let (repo, data) = (fixture(), temp_dir("view-menu").unwrap());
    let mut app = launch(&repo, &data);
    let (before, pane) = (rect(&mut app, "revision-grid"), rect(&mut app, "lower-tabs"));
    assert_eq!(field(&mut app, "toggle-lower", "label"), json!("Hide Details"));
    choose(&mut app, "toggle-lower");
    assert_eq!(field(&mut app, "toggle-lower", "label"), json!("Show Details"));
    assert!(!app.has_id("lower-tabs").unwrap());
    assert!(near(rect(&mut app, "revision-grid")[3], pane[3]));
    assert!(app.quit().unwrap());
    // Remembered; the key (⌥⌘J) shows them again.
    let mut app = launch(&repo, &data);
    assert!(!app.has_id("lower-tabs").unwrap());
    // The Windows/Linux keymap has no key for them: there the menu item does it.
    if cfg!(target_os = "macos") {
        app.call("ui.key", json!({ "key": "J", "cmd": true, "alt": true }))
            .unwrap();
    } else {
        choose(&mut app, "toggle-lower");
    }
    app.wait_for_id("lower-tabs").unwrap();
    assert!(near(rect(&mut app, "revision-grid")[3], before[3]));
    assert!(app.quit().unwrap());
}

#[test]
fn vw_03_the_details_stand_right_or_left_of_the_grid() {
    let (repo, data) = (fixture(), temp_dir("view-menu").unwrap());
    let mut app = launch(&repo, &data);
    let whole = rect(&mut app, "revision-grid");
    app.wait_for_id("commit-info-message").unwrap();
    let below = [
        rect(&mut app, "commit-info-hash"),
        rect(&mut app, "commit-info-message"),
    ];
    // 1. Right: 420 px wide, the commit's message in it, and no Commit tab below (the Diff tab stands in for it).
    choose(&mut app, "info-right");
    assert_eq!(field(&mut app, "info-right", "checked"), json!(true));
    assert_eq!(field(&mut app, "info-below", "checked"), json!(false));
    let (grid, info) = (
        rect(&mut app, "revision-grid"),
        rect(&mut app, "commit-info-pane"),
    );
    assert!(
        near(info[2] - info[0], 420.0) && near(info[2], whole[2]),
        "{info:?}"
    );
    assert!(
        near(grid[2], info[0]) && near(info[3], grid[3]),
        "{grid:?} {info:?}"
    );
    let message = rect(&mut app, "commit-info-message");
    assert!(
        message[0] > info[0] && message[2] < info[2],
        "{message:?} in {info:?}"
    );
    // In the narrow pane the header's first line and the subject wrap instead of running past the edge.
    let (hash, pane_top) = (rect(&mut app, "commit-info-hash"), info[1]);
    let tabs = rect(&mut app, "commit-info")[1];
    assert!(near(tabs, pane_top));
    assert!(hash[1] - pane_top > 35.0 + 20.0, "{hash:?} in {info:?}");
    let height = |r: [f64; 4]| r[3] - r[1];
    assert!(height(message) > height(below[1]) + 15.0, "{message:?} {below:?}");
    assert!(near(height(hash), height(below[0])));
    assert!(!app.has_id("tab-commit").unwrap() && app.has_id("diff-file-row").unwrap());
    // 2. The line between them is dragged, and the width is kept on the other side too.
    app.drag_id("browse-splitter-info", -80.0, 0.0).unwrap();
    app.wait_idle().unwrap();
    let info = rect(&mut app, "commit-info-pane");
    assert!((info[2] - info[0] - 500.0).abs() < 4.0, "{info:?}");
    choose(&mut app, "info-left");
    let (grid, info) = (
        rect(&mut app, "revision-grid"),
        rect(&mut app, "commit-info-pane"),
    );
    assert!(near(info[0], whole[0]) && near(grid[0], info[2]) && near(grid[2], whole[2]));
    assert!((info[2] - info[0] - 500.0).abs() < 4.0, "{info:?}");
    // 3. Hiding the details hides the lower pane only.
    choose(&mut app, "toggle-lower");
    assert!(!app.has_id("lower-tabs").unwrap() && app.has_id("commit-info-pane").unwrap());
    choose(&mut app, "toggle-lower");
    // 4. Below again: the Commit tab is back, and it is the one that was chosen.
    choose(&mut app, "info-below");
    app.wait_for("the Commit tab", |n: &[Node]| {
        n.iter().any(|x| x.id == "tab-commit") && n.iter().any(|x| x.id == "commit-info-message")
    })
    .unwrap();
    assert!(!app.has_id("commit-info-pane").unwrap());
    assert!(app.quit().unwrap());
}
