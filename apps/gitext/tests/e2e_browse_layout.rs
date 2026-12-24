//! E2E suite `browse_layout` (card P5-01, layout persistence): the browse window's two splitters and what the window remembers.
//!
//! Ported from `ui-components.test.ts` (the left divider is a focusable separator that an arrow key resizes; the bottom divider is
//! the horizontal one) and `left-panel.test.ts` "the toggles above the tree show and hide each category, and remember it after a
//! reload", plus the rest of `layout-state.ts`: the panel's visibility, the lower pane's tab, and the two sizes, each remembered
//! after a restart. Adaptations, each because of how the Rust window differs from the browser one:
//! - "after a reload" is a second process on the same data folder (`LaunchOptions::data_dir`);
//! - a drag is `drag_id` from the middle of the splitter's line, so the pane ends at the pointer minus half the original's 5 px.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use std::path::Path;

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

/// The reference window content size.
const WINDOW: (f64, f64) = (1280.0, 773.0);

/// Starts the app on `data` (the Dashboard shows).
fn launch(data: &Path) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: vec![],
        args: vec![],
        data_dir: Some(data.to_path_buf()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": WINDOW.0, "height": WINDOW.1 }))
        .unwrap();
    app.wait_for_id("dashboard").unwrap();
    app.wait_idle().unwrap();
    app
}

/// Opens the demo repository through the Dashboard and waits until its refs are on screen.
fn open_demo(app: &mut App, repo: &TempRepo) {
    app.fake_pick_folder(repo.path()).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("toolbar-commit").unwrap();
    app.wait_for_id("tag:v1.0").unwrap();
    app.wait_idle().unwrap();
}

/// `[x, y, w, h]` of the node `id`, which must be on screen.
fn rect_in(app: &mut App, id: &str) -> [f64; 4] {
    let (nodes, _, _) = app.inspect().unwrap();
    let node: &Node = nodes
        .iter()
        .find(|n| n.id == id)
        .unwrap_or_else(|| panic!("no node {id}"));
    [
        node.rect[0],
        node.rect[1],
        node.rect[2] - node.rect[0],
        node.rect[3] - node.rect[1],
    ]
}

/// The left panel's width.
fn panel_width(app: &mut App) -> f64 {
    rect_in(app, "left-panel")[2]
}

/// The lower pane's height.
fn lower_height(app: &mut App) -> f64 {
    rect_in(app, "lower-tabs")[3]
}

/// True when a node `id` is on screen.
fn shown(app: &mut App, id: &str) -> bool {
    app.has_id(id).unwrap()
}

/// Presses Tab until the splitter `id` has the keyboard (a press on it does not take it, as in the original).
fn focus_splitter(app: &mut App, id: &str) {
    let mut tabs = 0;
    while !app.inspect().unwrap().0.iter().any(|n| n.id == id && n.focused) {
        assert!(tabs < 80, "Tab never reached {id}");
        app.key("Tab", false, false, false).unwrap();
        tabs += 1;
    }
}

/// Waits until the preference file holds `needle`: what the app remembers is written by another thread.
fn wait_remembered(data: &Path, needle: &str) {
    let file = data.join("config").join("GitExt").join("ui.json");
    let started = std::time::Instant::now();
    loop {
        // The file is a JSON text inside a JSON text: the needle is looked for in the inner one's escaped form too.
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        if text.contains(needle) || text.contains(&needle.replace('"', "\\\"")) {
            return;
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "timed out waiting for {needle} in {file:?}: {text}"
        );
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
}

/// The starting layout is the reference's (`layout.leftWidth` 260, `layout.bottomHeight` 300), with both splitters on screen.
#[test]
fn blay_01_the_window_starts_with_the_original_sizes_and_both_splitters() {
    let data = temp_dir("blay01").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&data);
    open_demo(&mut app, &repo);
    assert_eq!(panel_width(&mut app), 260.0);
    assert_eq!(lower_height(&mut app), 300.0);
    assert!(shown(&mut app, "browse-splitter-left"));
    assert!(shown(&mut app, "browse-splitter-bottom"));
    // The splitters are a line wide and a line high: the vertical one is as tall as the body, the horizontal one as wide as the content.
    let left = rect_in(&mut app, "browse-splitter-left");
    let bottom = rect_in(&mut app, "browse-splitter-bottom");
    assert!(left[3] > left[2], "the left splitter is vertical: {left:?}");
    assert!(
        bottom[2] > bottom[3],
        "the bottom splitter is horizontal: {bottom:?}"
    );
    assert!(app.quit().unwrap());
}

/// A drag of the left splitter puts the panel at the pointer minus 2.5 (the line's middle is at 260.5), the panel keeps 190 and the
/// content keeps 300.
#[test]
fn blay_02_dragging_the_left_splitter_resizes_the_panel_within_its_minimums() {
    let data = temp_dir("blay02").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&data);
    open_demo(&mut app, &repo);
    app.drag_id("browse-splitter-left", 100.0, 0.0).unwrap();
    assert_eq!(panel_width(&mut app), 358.0, "260.5 + 100 - 2.5");
    // The content begins right after the panel and its 1 px divider.
    assert_eq!(rect_in(&mut app, "browse-split-bottom")[0], 359.0);
    app.drag_id("browse-splitter-left", -1000.0, 0.0).unwrap();
    assert_eq!(panel_width(&mut app), 190.0, "the panel keeps its minimum");
    app.drag_id("browse-splitter-left", 3000.0, 0.0).unwrap();
    let content = rect_in(&mut app, "browse-split-bottom");
    assert!(
        (300.0..=306.0).contains(&content[2]),
        "the content keeps its 300 (and the arithmetic's splitter): {content:?}"
    );
    assert!(app.quit().unwrap());
}

/// The bottom splitter sets the lower pane's height: the line's middle is at y 472.5 of a 721 px content, so the pane is
/// 721 - 420.5 - 2.5 = 298 when it is dragged by nothing, and each pixel up makes it one taller; it keeps 100, the grid keeps 120.
#[test]
fn blay_03_dragging_the_bottom_splitter_resizes_the_lower_pane_within_its_minimums() {
    let data = temp_dir("blay03").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&data);
    open_demo(&mut app, &repo);
    app.drag_id("browse-splitter-bottom", 0.0, -100.0).unwrap();
    assert_eq!(lower_height(&mut app), 398.0, "721 - (420.5 - 100) - 2.5");
    app.drag_id("browse-splitter-bottom", 0.0, 1000.0).unwrap();
    assert_eq!(lower_height(&mut app), 100.0, "the lower pane keeps its minimum");
    app.drag_id("browse-splitter-bottom", 0.0, -3000.0).unwrap();
    assert_eq!(
        lower_height(&mut app),
        596.0,
        "721 - 120 - 5: the grid keeps its minimum"
    );
    assert!(app.quit().unwrap());
}

/// `ui-components.test.ts` "the left-panel divider is a focusable, keyboard-resizable separator": Tab reaches it, an arrow key
/// moves it 16 px (Right grows the panel); the bottom one answers Up and Down (Down shrinks the lower pane, which is the fixed one).
#[test]
fn blay_04_the_splitters_take_the_keyboard() {
    let data = temp_dir("blay04").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&data);
    open_demo(&mut app, &repo);
    focus_splitter(&mut app, "browse-splitter-left");
    app.key("ArrowRight", false, false, false).unwrap();
    app.key("ArrowRight", false, false, false).unwrap();
    assert_eq!(panel_width(&mut app), 292.0, "two presses of 16");
    app.key("ArrowLeft", false, false, false).unwrap();
    assert_eq!(panel_width(&mut app), 276.0);
    focus_splitter(&mut app, "browse-splitter-bottom");
    app.key("ArrowDown", false, false, false).unwrap();
    assert_eq!(lower_height(&mut app), 284.0, "Down shrinks the fixed lower pane");
    app.key("ArrowUp", false, false, false).unwrap();
    app.key("ArrowUp", false, false, false).unwrap();
    assert_eq!(lower_height(&mut app), 316.0);
    // The first splitter kept what it was set to while the second was used.
    assert_eq!(panel_width(&mut app), 276.0);
    assert!(app.quit().unwrap());
}

/// `layout.leftWidth` and `layout.bottomHeight` come back after a restart.
#[test]
fn blay_05_the_two_sizes_are_remembered_after_a_restart() {
    let data = temp_dir("blay05").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&data);
    open_demo(&mut app, &repo);
    app.drag_id("browse-splitter-left", 100.0, 0.0).unwrap();
    app.drag_id("browse-splitter-bottom", 0.0, -100.0).unwrap();
    assert_eq!((panel_width(&mut app), lower_height(&mut app)), (358.0, 398.0));
    wait_remembered(&data, "\"layout.leftWidth\":358");
    wait_remembered(&data, "\"layout.bottomHeight\":398");
    assert!(app.quit().unwrap());
    let mut again = launch(&data);
    open_demo(&mut again, &repo);
    assert_eq!(panel_width(&mut again), 358.0);
    assert_eq!(lower_height(&mut again), 398.0);
    assert!(again.quit().unwrap());
}

/// A stored size that is no positive number is the default, not a broken window.
#[test]
fn blay_06_a_junk_stored_size_is_the_default() {
    let data = temp_dir("blay06").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let folder = data.join("config").join("GitExt");
    std::fs::create_dir_all(&folder).unwrap();
    let inner = r#"{"layout.leftWidth":"wide","layout.bottomHeight":-40}"#;
    std::fs::write(
        folder.join("ui.json"),
        serde_json::to_string(&json!({ "gitext.ui": inner })).unwrap(),
    )
    .unwrap();
    let mut app = launch(&data);
    open_demo(&mut app, &repo);
    assert_eq!(panel_width(&mut app), 260.0);
    assert_eq!(lower_height(&mut app), 300.0);
    assert!(app.quit().unwrap());
}

/// `layout.showLeftPanel`: hiding the panel with the toolbar's toggle is remembered after a restart, and so is showing it again. With
/// the panel gone its splitter goes too (the collapsed pane has no separator).
#[test]
fn blay_07_the_panel_being_hidden_is_remembered_after_a_restart() {
    let data = temp_dir("blay07").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&data);
    open_demo(&mut app, &repo);
    app.click_id("toolbar-toggle-left").unwrap();
    app.wait_for("the panel to go", |n| !n.iter().any(|x| x.id == "left-panel"))
        .unwrap();
    assert!(
        !shown(&mut app, "browse-splitter-left"),
        "no splitter for a collapsed pane"
    );
    assert!(shown(&mut app, "browse-splitter-bottom"));
    wait_remembered(&data, "\"layout.showLeftPanel\":false");
    assert!(app.quit().unwrap());
    // The next start: the panel is still hidden.
    let mut again = launch(&data);
    open_demo_without_refs(&mut again, &repo);
    assert!(!shown(&mut again, "left-panel"), "hidden after the restart");
    // Showing it again is remembered too.
    again.click_id("toolbar-toggle-left").unwrap();
    again.wait_for_id("left-panel").unwrap();
    wait_remembered(&data, "\"layout.showLeftPanel\":true");
    assert!(again.quit().unwrap());
    let mut third = launch(&data);
    open_demo(&mut third, &repo);
    assert!(shown(&mut third, "left-panel"));
    assert!(third.quit().unwrap());
}

/// Opens the demo repository when the left panel is hidden (its refs are not on screen to wait for).
fn open_demo_without_refs(app: &mut App, repo: &TempRepo) {
    app.fake_pick_folder(repo.path()).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("toolbar-commit").unwrap();
    app.wait_for_id("revision-grid").unwrap();
    app.wait_idle().unwrap();
}

/// `layout.selectedTab`: the lower pane starts on the Commit tab; the tab that was chosen is the one after a restart.
#[test]
fn blay_08_the_selected_lower_tab_is_remembered_after_a_restart() {
    let data = temp_dir("blay08").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&data);
    open_demo(&mut app, &repo);
    assert!(shown(&mut app, "commit-info"), "the Commit tab is the first");
    app.click_id("tab-tree").unwrap();
    app.wait_for_id("file-tree-toolbar").unwrap();
    wait_remembered(&data, "\"layout.selectedTab\":\"tree\"");
    assert!(app.quit().unwrap());
    let mut again = launch(&data);
    open_demo(&mut again, &repo);
    again.wait_for_id("file-tree-toolbar").unwrap();
    assert!(
        !shown(&mut again, "commit-info"),
        "the File tree tab, not the Commit tab"
    );
    again.click_id("tab-diff").unwrap();
    again.wait_for_id("toolbar-group-by").unwrap();
    wait_remembered(&data, "\"layout.selectedTab\":\"diff\"");
    assert!(again.quit().unwrap());
    let mut third = launch(&data);
    open_demo(&mut third, &repo);
    third.wait_for_id("toolbar-group-by").unwrap();
    assert!(!shown(&mut third, "file-tree-toolbar"));
    assert!(third.quit().unwrap());
}

/// `left-panel.test.ts` "the toggles above the tree show and hide each category, and remember it after a reload".
#[test]
fn blay_09_the_category_toggles_are_remembered_after_a_restart() {
    let data = temp_dir("blay09").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&data);
    open_demo(&mut app, &repo);
    // Every category shows at first.
    for slug in [
        "branches",
        "remotes",
        "tags",
        "stashes",
        "worktrees",
        "submodules",
    ] {
        assert!(shown(&mut app, &format!("root:{slug}")), "{slug} shows");
    }
    app.click_id("left-panel-footer-toggle-tags").unwrap();
    app.wait_for("the Tags section to go", |n| {
        !n.iter().any(|x| x.id == "root:tags")
    })
    .unwrap();
    wait_remembered(&data, "\"tags\":false");
    assert!(app.quit().unwrap());
    // After the restart the section is still gone, the others are there.
    let mut again = launch(&data);
    open_demo_without_tags(&mut again, &repo);
    assert!(!shown(&mut again, "root:tags"));
    assert!(shown(&mut again, "root:branches"));
    // Showing it again brings it back; another category goes and comes back.
    again.click_id("left-panel-footer-toggle-tags").unwrap();
    again.wait_for_id("root:tags").unwrap();
    again.click_id("left-panel-footer-toggle-stashes").unwrap();
    again
        .wait_for("the Stashes section to go", |n| {
            !n.iter().any(|x| x.id == "root:stashes")
        })
        .unwrap();
    again.click_id("left-panel-footer-toggle-stashes").unwrap();
    again.wait_for_id("root:stashes").unwrap();
    wait_remembered(&data, "\"tags\":true");
    assert!(again.quit().unwrap());
}

/// Opens the demo repository when the Tags section is hidden (the tag rows are not on screen to wait for).
fn open_demo_without_tags(app: &mut App, repo: &TempRepo) {
    app.fake_pick_folder(repo.path()).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("toolbar-commit").unwrap();
    app.wait_for_id("root:branches").unwrap();
    app.wait_idle().unwrap();
}

/// The tabs' own dividers (`diff.listWidth` 280, `filetree.width` 300): they move, keep 140 px for the list, and are remembered.
#[test]
fn blay_10_the_tabs_dividers_move_and_are_remembered() {
    let data = temp_dir("blay10").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&data);
    open_demo(&mut app, &repo);
    let width = |app: &mut App, id: &str| rect_in(app, id)[2];
    // 1. The Diff tab.
    app.click_id("tab-diff").unwrap();
    app.wait_for_id("diff-split").unwrap();
    assert_eq!(width(&mut app, "diff-file-list"), 280.0);
    app.drag_id("diff-split", 60.0, 0.0).unwrap();
    assert_eq!(width(&mut app, "diff-file-list"), 338.0, "280.5 + 60 - 2.5");
    // 2. The File tree tab.
    app.click_id("tab-tree").unwrap();
    app.wait_for_id("file-tree-split").unwrap();
    assert_eq!(width(&mut app, "file-tree"), 300.0);
    app.drag_id("file-tree-split", -400.0, 0.0).unwrap();
    assert_eq!(width(&mut app, "file-tree"), 140.0);
    wait_remembered(&data, "filetree.width");
    assert!(app.quit().unwrap());
    // 3. After a restart.
    let mut app = launch(&data);
    open_demo(&mut app, &repo);
    app.click_id("tab-diff").unwrap();
    app.wait_for_id("diff-split").unwrap();
    assert_eq!(width(&mut app, "diff-file-list"), 338.0);
    app.click_id("tab-tree").unwrap();
    app.wait_for_id("file-tree-split").unwrap();
    assert_eq!(width(&mut app, "file-tree"), 140.0);
    assert!(app.quit().unwrap());
}

/// Spec `file-tree-tab.tsx` `showMenu`: a file has Copy path, File history and Blame; a folder has no menu.
#[test]
fn ftm_01_a_file_in_the_tree_has_a_menu_and_a_folder_has_none() {
    let data = temp_dir("ftm01").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&data);
    open_demo(&mut app, &repo);
    app.click_id("tab-tree").unwrap();
    app.wait_for_id("file-tree-row").unwrap();
    // 1. The folder.
    app.right_click_id_with_label("file-tree-row", "src").unwrap();
    app.wait_idle().unwrap();
    assert!(!shown(&mut app, "file-tree-menu-blame"));
    // 2. The file: its menu does not choose it, and opens the two dialogs.
    app.right_click_id_with_label("file-tree-row", "README.md")
        .unwrap();
    app.wait_for_id("file-tree-menu-copy-path").unwrap();
    assert!(!shown(&mut app, "file-tree-file-header"));
    app.click_id("file-tree-menu-history").unwrap();
    app.wait_for_id("file-history-dialog").unwrap();
    app.key("Escape", false, false, false).unwrap();
    app.wait_idle().unwrap();
    app.right_click_id_with_label("file-tree-row", "README.md")
        .unwrap();
    app.click_id("file-tree-menu-blame").unwrap();
    app.wait_for_id("blame-dialog").unwrap();
    assert!(app.quit().unwrap());
}

/// Spec `file-tree-tab.tsx` `getRevisionSpec`: the uncommitted row shows the files of the checked-out commit, headed "HEAD".
#[test]
fn ftm_02_the_uncommitted_row_shows_the_tree_of_head() {
    let data = temp_dir("ftm02").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&data);
    open_demo(&mut app, &repo);
    app.click_id("row-worktree").unwrap();
    app.click_id("tab-tree").unwrap();
    app.wait_for("the files of HEAD", |n| {
        n.iter()
            .any(|x| x.id == "file-tree-row" && x.label.as_deref() == Some("README.md"))
    })
    .unwrap();
    app.click_id_with_label("file-tree-row", "README.md").unwrap();
    app.wait_for_id("file-tree-file-header").unwrap();
    assert!(app.quit().unwrap());
}
