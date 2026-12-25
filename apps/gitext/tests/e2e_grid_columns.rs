//! P8-04i: the revision grid's columns and rows under the pointer (`revision-grid.test.ts` "column resizing", "double-clicking …";
//! `lower-pane.test.ts` "the parent and child links jump the grid to that commit"; `revision-grid.tsx` `graphScroll`).
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;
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

/// One commit, always of the same second: git orders commits by their time, so a clock that ticks between two of them gives another
/// graph (two lanes instead of three when it ticked before the last branch of `gc_03`).
fn commit(repo: &TempRepo, file: &str, text: &str, subject: &str) {
    repo.write(file, text).unwrap();
    repo.git(&["add", file]).unwrap();
    let date = "2025-03-01T10:00:00";
    repo.git_env(
        &["commit", "-q", "-m", subject],
        &[("GIT_AUTHOR_DATE", date), ("GIT_COMMITTER_DATE", date)],
    )
    .unwrap();
}

fn repo() -> TempRepo {
    let repo = TempRepo::in_folder("grid-columns").unwrap();
    for name in ["First", "Second", "Third"] {
        commit(&repo, "a.txt", &format!("{name}\n"), name);
    }
    repo
}

/// The header cell with this title.
fn header(app: &mut App, title: &str) -> [f64; 4] {
    let (nodes, _, _) = app.inspect().unwrap();
    let cell = |n: &&Node| n.id == "grid-column" && n.label.as_deref() == Some(title);
    nodes.iter().find(cell).unwrap().rect
}

fn width(r: [f64; 4]) -> f64 {
    r[2] - r[0]
}

fn selected(app: &mut App, subject: &str) {
    app.wait_for(&format!("{subject} is selected"), |n: &[Node]| {
        n.iter()
            .any(|x| x.id == "commit-info-message" && x.label.as_deref().is_some_and(|l| l.trim() == subject))
    })
    .unwrap();
}

fn double_click(app: &mut App, id: &str) {
    app.wait_for_id(id).unwrap();
    app.dbl_click_id(id).unwrap();
    app.wait_idle().unwrap();
}

#[test]
fn gc_01_a_dragged_edge_changes_the_width_and_it_is_remembered() {
    let (repo, data) = (repo(), temp_dir("grid-columns").unwrap());
    let mut app = launch(&repo, &data);
    let (author, date) = (header(&mut app, "AUTHOR"), header(&mut app, "DATE"));
    app.drag_id("grid-resize-author", 40.0, 0.0).unwrap();
    app.wait_idle().unwrap();
    assert_eq!(
        width(header(&mut app, "AUTHOR")).round(),
        width(author).round() + 40.0
    );
    assert_eq!(header(&mut app, "DATE")[0].round(), date[0].round() + 40.0);
    // Not under its minimum.
    app.drag_id("grid-resize-date", -300.0, 0.0).unwrap();
    app.wait_idle().unwrap();
    assert_eq!(width(header(&mut app, "DATE")).round(), 25.0);
    assert!(app.quit().unwrap());
    let mut app = launch(&repo, &data);
    assert_eq!(
        width(header(&mut app, "AUTHOR")).round(),
        width(author).round() + 40.0
    );
    assert_eq!(width(header(&mut app, "DATE")).round(), 25.0);
    assert!(app.quit().unwrap());
}

#[test]
fn gc_02_columns_wider_than_the_grid_scroll_sideways() {
    let (repo, data) = (repo(), temp_dir("grid-columns").unwrap());
    let mut app = launch(&repo, &data);
    // 1. Everything fits: nothing to scroll.
    let start = header(&mut app, "MESSAGE");
    app.scroll_sideways("revision-grid", 200.0).unwrap();
    app.wait_idle().unwrap();
    assert_eq!(header(&mut app, "MESSAGE"), start);
    // 2. With the details beside the grid the ID is out of sight; scrolled to the end it is at the grid's edge, and so are the rows.
    app.call("app.menuChoose", json!({ "id": "info-right" })).unwrap();
    app.wait_for_id("commit-info-pane").unwrap();
    let grid = app.wait_for_id("revision-grid").unwrap().rect;
    assert!(header(&mut app, "ID")[0] > grid[2]);
    let row = app.wait_for_id("row-commit").unwrap().rect;
    app.scroll_sideways("revision-grid", 2000.0).unwrap();
    app.wait_idle().unwrap();
    let id = header(&mut app, "ID");
    assert!((id[2] - grid[2]).abs() < 1.0, "{id:?} in {grid:?}");
    let moved = start[0] - header(&mut app, "MESSAGE")[0];
    let after = app.wait_for_id("row-commit").unwrap().rect;
    assert!(
        moved > 50.0 && (row[0] - after[0] - moved).abs() < 1.0,
        "{row:?} {after:?}"
    );
    // 3. Back to the start.
    app.scroll_sideways("revision-grid", -2000.0).unwrap();
    app.wait_idle().unwrap();
    assert_eq!(header(&mut app, "MESSAGE")[0], start[0]);
    assert!(app.quit().unwrap());
}

#[test]
fn gc_03_a_narrow_graph_scrolls_inside_its_column() {
    let (repo, data) = (repo(), temp_dir("grid-columns").unwrap());
    // Four branches side by side.
    for i in 0..4 {
        repo.git(&["checkout", "-q", "-b", &format!("b{i}"), "main~1"])
            .unwrap();
        commit(&repo, &format!("b{i}.txt"), "x\n", &format!("Branch {i}"));
    }
    let mut app = launch(&repo, &data);
    let before = header(&mut app, "MESSAGE");
    app.drag_id("grid-resize-graph", -400.0, 0.0).unwrap();
    app.wait_idle().unwrap();
    let narrow = header(&mut app, "MESSAGE");
    let grid = app.wait_for_id("revision-grid").unwrap().rect;
    assert!(
        narrow[0] < before[0] - 20.0 && narrow[0] > grid[0] + 10.0,
        "{before:?} {narrow:?}"
    );
    // The wheel over the graph moves the graph, not the columns.
    let picture = |app: &mut App, name: &str| {
        let path = temp_dir("grid-columns-png").unwrap().join(name);
        app.screenshot(&path).unwrap();
        std::fs::read(path).unwrap()
    };
    let first = picture(&mut app, "a.png");
    app.scroll_sideways("grid-graph", 30.0).unwrap();
    app.wait_idle().unwrap();
    assert_eq!(header(&mut app, "MESSAGE"), narrow);
    assert!(picture(&mut app, "b.png") != first, "the graph did not move");
    assert!(app.quit().unwrap());
}

#[test]
fn gc_04_the_parent_and_child_links_go_to_that_commit() {
    let (repo, data) = (repo(), temp_dir("grid-columns").unwrap());
    let short = |rev: &str| repo.git(&["rev-parse", rev]).unwrap()[..8].to_owned();
    let (first, second) = (short("HEAD~2"), short("HEAD~1"));
    let mut app = launch(&repo, &data);
    selected(&mut app, "Third");
    app.click_id_with_label("commit-info-go", &second).unwrap();
    selected(&mut app, "Second");
    app.click_id_with_label("commit-info-go", &first).unwrap();
    selected(&mut app, "First");
    // Its child.
    app.click_id_with_label("commit-info-go", &second).unwrap();
    selected(&mut app, "Second");
    assert!(app.quit().unwrap());
}

#[test]
fn gc_05_a_double_click_opens_the_diff_or_the_commit_dialog() {
    let (repo, data) = (repo(), temp_dir("grid-columns").unwrap());
    let mut app = launch(&repo, &data);
    // 1. A commit: the Diff tab, also when the details are hidden.
    app.call("app.menuChoose", json!({ "id": "toggle-lower" }))
        .unwrap();
    app.wait_for("the details are hidden", |n: &[Node]| {
        n.iter().all(|x| x.id != "lower-tabs")
    })
    .unwrap();
    double_click(&mut app, "row-commit");
    app.wait_for_id("diff-file-row").unwrap();
    assert!(!app.has_id("commit-dialog").unwrap());
    // 2. Two quick clicks on two rows are no double click.
    app.click_id("tab-commit").unwrap();
    app.click_id_with_label("row-commit", "Second").unwrap();
    app.click_id_with_label("row-commit", "First").unwrap();
    selected(&mut app, "First");
    // 3. The uncommitted row: the Commit dialog.
    std::fs::write(repo.path().join("a.txt"), "changed\n").unwrap();
    app.click_id("toolbar-refresh").unwrap();
    double_click(&mut app, "row-worktree");
    app.wait_for_id("commit-dialog").unwrap();
    assert!(app.quit().unwrap());
}
