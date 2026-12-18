//! E2E suite `layout`: in the real window at 1280 x 773, the widgets sit where the Electron reference pictures put them.
//!
//! The expected rectangles are read from the reference dumps (`docs/plan/05-rust-migration/parity/electron-native/
//! <state>.layout.json`: the `data-testid` rect of every element), never from the Rust code. A tolerance of 2 logical px
//! covers rounding of the browser's fractional layout. Each case names the cards of `parity/PLAN.md` it proves.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use std::path::PathBuf;

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::{json, Value};

/// The reference window content size.
const WINDOW: (f64, f64) = (1280.0, 773.0);

/// Allowed difference between the reference rectangle and the Rust one, in logical pixels. The reference rectangles are
/// whole numbers, so 1 only absorbs anti-aliased widths such as the search field (858 wide in the reference).
const TOLERANCE: f64 = 1.0;

fn reference(state: &str) -> Vec<Value> {
    // Why: the dumps live next to the pictures, in the repository.
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/plan/05-rust-migration/parity/electron-native")
        .join(format!("{state}.layout.json"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// `[x, y, w, h]` of the nth element with this test id in a reference dump.
fn expected_rect(dump: &[Value], test_id: &str, nth: usize) -> [f64; 4] {
    let row = dump
        .iter()
        .filter(|e| e["testid"] == json!(test_id))
        .nth(nth)
        .unwrap_or_else(|| panic!("the reference has no {test_id} #{nth}"));
    ["x", "y", "w", "h"].map(|k| row[k].as_f64().unwrap())
}

fn launch(data_dir: &std::path::Path) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: vec![],
        args: vec![],
        data_dir: Some(data_dir.to_path_buf()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": WINDOW.0, "height": WINDOW.1 }))
        .unwrap();
    app.wait_idle().unwrap();
    app
}

/// `[x, y, w, h]` of a Rust node.
fn rect_of(node: &Node) -> [f64; 4] {
    [
        node.rect[0],
        node.rect[1],
        node.rect[2] - node.rect[0],
        node.rect[3] - node.rect[1],
    ]
}

/// Asserts that every listed test id sits at its reference rectangle; the message names the id, both rects and the state.
fn assert_layout(app: &mut App, state: &str, ids: &[(&str, usize)]) {
    let dump = reference(state);
    for (id, nth) in ids {
        let want = expected_rect(&dump, id, *nth);
        let nodes = app.wait_for(&format!("{id} on screen"), |n| n.iter().any(|x| x.id == *id));
        let nodes = nodes.unwrap();
        let got = rect_of(nodes.iter().filter(|n| n.id == *id).nth(*nth).unwrap());
        for (axis, (g, w)) in ["x", "y", "w", "h"].iter().zip(got.iter().zip(want.iter())) {
            assert!(
                (g - w).abs() <= TOLERANCE,
                "{state}: {id} {axis}: Rust {g:.1}, Electron {w:.1} (rect Rust {got:?}, Electron {want:?})"
            );
        }
    }
}

/// UI-S5: the dashboard's three start buttons and its list area sit where the reference puts them.
#[test]
fn ui_s5_01_dashboard_start_buttons_and_list() {
    let data = temp_dir("layout-dashboard").unwrap();
    let mut app = launch(&data);
    app.wait_for_id("dashboard").unwrap();
    assert_layout(
        &mut app,
        "001-dashboard-empty",
        &[
            ("dashboard-open", 0),
            ("dashboard-clone", 0),
            ("dashboard-create", 0),
            ("dashboard-search", 0),
            ("dashboard-list", 0),
        ],
    );
    assert!(app.quit().unwrap());
}

/// UI-S5: the three start buttons carry the reference labels, in the reference order.
#[test]
fn ui_s5_02_dashboard_button_labels() {
    let data = temp_dir("layout-dashboard-labels").unwrap();
    let mut app = launch(&data);
    app.wait_for_id("dashboard").unwrap();
    let dump = reference("001-dashboard-empty");
    for id in ["dashboard-open", "dashboard-clone", "dashboard-create"] {
        let want = dump
            .iter()
            .find(|e| e["testid"] == json!(id))
            .and_then(|e| e["text"].as_str())
            .unwrap()
            .to_owned();
        assert_eq!(app.label_of(id).unwrap().as_deref(), Some(want.as_str()), "{id}");
    }
    assert!(app.quit().unwrap());
}

/// Opens the demo repository (the reference recipe: two uncommitted changes, branch `main`) and waits for the toolbar.
fn open_demo(app: &mut App, repo: &TempRepo) {
    app.wait_for_id("dashboard").unwrap();
    app.fake_pick_folder(repo.path()).unwrap();
    app.click_id("dashboard-open").unwrap();
    app.wait_for_id("toolbar-commit").unwrap();
    app.wait_idle().unwrap();
}

/// UI-S1: every toolbar element of the native layout sits where the Electron reference puts it (state 003).
#[test]
fn ui_s1_01_toolbar_rectangles() {
    let data = temp_dir("layout-toolbar").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&data);
    open_demo(&mut app, &repo);
    assert_layout(
        &mut app,
        "003-browse-commit-selected",
        &[
            ("browse-window", 0),
            ("toolbars", 0),
            ("toolbar-toggle-left", 0),
            ("toolbar-repo", 0),
            ("toolbar-branch", 0),
            ("toolbar-search", 0),
            ("toolbar-match-case", 0),
            ("toolbar-whole-word", 0),
            ("toolbar-regex", 0),
            ("toolbar-smart", 0),
            ("toolbar-pull", 0),
            ("toolbar-pull-menu", 0),
            ("toolbar-push", 0),
            ("toolbar-commit", 0),
            ("toolbar-refresh", 0),
            ("toolbar-file-explorer", 0),
            ("toolbar-filter-options", 0),
            ("toolbar-settings", 0),
            ("toolbar-more", 0),
        ],
    );
    assert!(app.quit().unwrap());
}

/// UI-S1: the pills show the folder and the branch of the open repository; Commit counts the changed files (spec
/// native-toolbar: "Commit shows the number of changed files").
#[test]
fn ui_s1_02_pills_and_commit_badge() {
    let data = temp_dir("layout-pills").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&data);
    open_demo(&mut app, &repo);
    let folder = repo.path().file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(
        app.label_of("toolbar-repo").unwrap().as_deref(),
        Some(folder.as_str())
    );
    assert_eq!(app.label_of("toolbar-branch").unwrap().as_deref(), Some("main"));
    // the demo repository has `src/app.ts` modified and `notes.txt` untracked
    app.wait_for("the Commit badge reads 2", |nodes| {
        nodes
            .iter()
            .any(|n| n.id == "toolbar-commit-badge" && n.label.as_deref() == Some("2"))
    })
    .unwrap();
    assert!(app.quit().unwrap());
}

/// Opens the demo repository and waits until the left panel shows loaded refs (the `v1.0` tag row exists).
fn open_demo_with_refs(app: &mut App, repo: &TempRepo) {
    open_demo(app, repo);
    app.wait_for_id("tag:v1.0").unwrap();
    app.wait_idle().unwrap();
}

/// True when no node has `id`.
fn absent(nodes: &[Node], id: &str) -> bool {
    !nodes.iter().any(|n| n.id == id)
}

/// UI-S2: the panel, its regions, the footer toggles, the empty-section rows and the split containers sit where the
/// Electron reference puts them (state 003).
#[test]
fn ui_s2_01_left_panel_rectangles() {
    let data = temp_dir("layout-left-panel").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&data);
    open_demo_with_refs(&mut app, &repo);
    assert_layout(
        &mut app,
        "003-browse-commit-selected",
        &[
            ("browse-split-left", 0),
            ("browse-split-bottom", 0),
            ("left-panel", 0),
            ("sidebar-repo-tabs", 0),
            ("repo-tree", 0),
            ("left-panel-empty-worktrees", 0),
            ("left-panel-empty-worktrees-action", 0),
            ("left-panel-empty-submodules", 0),
            ("left-panel-empty-submodules-action", 0),
            ("left-panel-footer", 0),
            ("left-panel-footer-toggle-branches", 0),
            ("left-panel-footer-toggle-remotes", 0),
            ("left-panel-footer-toggle-tags", 0),
            ("left-panel-footer-toggle-stashes", 0),
            ("left-panel-footer-toggle-worktrees", 0),
            ("left-panel-footer-toggle-submodules", 0),
        ],
    );
    assert!(app.quit().unwrap());
}

/// UI-S2: the rows of the reference repository (spec `left-panel.test.ts` "structure": the six roots in the original's
/// order; branches, remotes with their branches, tags, stashes); closed folders and remotes hide their children.
#[test]
fn ui_s2_02_tree_rows_of_the_demo_repository() {
    let data = temp_dir("layout-tree-rows").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&data);
    open_demo_with_refs(&mut app, &repo);
    let (nodes, _, _) = app.inspect().unwrap();
    // 1. The six roots in the original's order: their rows run down the panel.
    let roots = [
        "root:branches",
        "root:remotes",
        "root:tags",
        "root:stashes",
        "root:worktrees",
        "root:submodules",
    ];
    let top = |id: &str| {
        rect_of(
            nodes
                .iter()
                .find(|n| n.id == id)
                .unwrap_or_else(|| panic!("{id}")),
        )[1]
    };
    for pair in roots.windows(2) {
        assert!(top(pair[0]) < top(pair[1]), "{} above {}", pair[0], pair[1]);
    }
    // 2. The rows and their labels.
    for (id, label) in [
        ("root:branches", "Branches"),
        ("folder:branch:feature", "feature"),
        ("branch:main", "main"),
        ("remote:origin", "origin"),
        ("tag:v1.0", "v1.0"),
        ("tag:v1.1", "v1.1"),
        ("stash:stash@{0}", "On main: WIP on app"),
    ] {
        assert_eq!(app.label_of(id).unwrap().as_deref(), Some(label), "{id}");
    }
    // 3. Closed folders and remotes show none of their children; the peeled tag entry is not a row.
    for id in ["branch:feature/login", "remote-branch:origin/main", "tag:v1.1^{}"] {
        assert!(absent(&nodes, id), "{id} should be hidden");
    }
    assert!(app.quit().unwrap());
}

/// UI-S2 (spec `left-panel.test.ts`): the twisty opens and closes a folder, a remote and a root; the footer toggles show and hide a
/// category; the search box filters every category and hides the categories without a match.
#[test]
fn ui_s2_03_twisties_toggles_and_search() {
    let data = temp_dir("layout-tree-interact").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&data);
    open_demo_with_refs(&mut app, &repo);
    // 1. A folder opens to its branches (the leaf shows its last segment) and closes again.
    app.click_id("twisty:folder:branch:feature").unwrap();
    app.wait_for_id("branch:feature/login").unwrap();
    assert_eq!(
        app.label_of("branch:feature/login").unwrap().as_deref(),
        Some("login")
    );
    app.click_id("twisty:folder:branch:feature").unwrap();
    app.wait_for("the folder closed", |n| absent(n, "branch:feature/login"))
        .unwrap();
    // 2. A remote opens to its branches, grouped like the local ones.
    app.click_id("twisty:remote:origin").unwrap();
    app.wait_for_id("remote-branch:origin/main").unwrap();
    // 3. A root closes without being selected, and opens again.
    app.click_id("twisty:root:tags").unwrap();
    app.wait_for("tags closed", |n| absent(n, "tag:v1.0")).unwrap();
    app.click_id("twisty:root:tags").unwrap();
    app.wait_for_id("tag:v1.0").unwrap();
    // 4. A footer toggle hides its category and brings it back.
    app.click_id("left-panel-footer-toggle-tags").unwrap();
    app.wait_for("tags hidden", |n| absent(n, "root:tags")).unwrap();
    app.click_id("left-panel-footer-toggle-tags").unwrap();
    app.wait_for_id("root:tags").unwrap();
    // 5. The search box filters: the matching branch shows (its folder opens), the categories without a match disappear. The
    //    demo's `origin` only has `main`, so it stays as a bare remote row (the original lists every configured remote).
    app.type_into("left-panel-filter", "login").unwrap();
    app.wait_for("filtered", |n| absent(n, "root:tags")).unwrap();
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(
        !absent(&nodes, "branch:feature/login"),
        "feature/login should match"
    );
    assert!(!absent(&nodes, "remote:origin"), "origin stays listed");
    for id in [
        "root:stashes",
        "root:worktrees",
        "root:submodules",
        "branch:main",
        "remote-branch:origin/main",
    ] {
        assert!(absent(&nodes, id), "{id} should be hidden while searching");
    }
    // 6. Clearing the search brings every category back.
    for _ in 0..5 {
        app.key("Backspace", false, false, false).unwrap();
    }
    app.wait_for_id("root:tags").unwrap();
    assert!(app.quit().unwrap());
}

/// UI-S2 (spec `native-toolbar.test.ts`): the sidebar toggle hides the panel (the content takes its place) and shows it again.
#[test]
fn ui_s2_04_sidebar_toggle_hides_and_shows_the_panel() {
    let data = temp_dir("layout-sidebar-toggle").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&data);
    open_demo_with_refs(&mut app, &repo);
    app.click_id("toolbar-toggle-left").unwrap();
    let nodes = app.wait_for("panel hidden", |n| absent(n, "left-panel")).unwrap();
    let content = nodes.iter().find(|n| n.id == "browse-split-bottom").unwrap();
    assert_eq!(
        rect_of(content)[0],
        0.0,
        "the content starts at the window's left edge"
    );
    app.click_id("toolbar-toggle-left").unwrap();
    let nodes = app.wait_for("panel shown", |n| !absent(n, "left-panel")).unwrap();
    let content = nodes.iter().find(|n| n.id == "browse-split-bottom").unwrap();
    assert_eq!(rect_of(content)[0], 261.0);
    assert!(app.quit().unwrap());
}

/// UI-S2 (spec `left-panel.test.ts` "selecting and activating"): double-clicking a local branch checks it out; the branch pill
/// follows. Closing the repository tab returns to the Dashboard.
#[test]
fn ui_s2_05_double_click_checks_out_and_the_tab_closes() {
    let data = temp_dir("layout-activate").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&data);
    open_demo_with_refs(&mut app, &repo);
    app.click_id("twisty:folder:branch:feature").unwrap();
    app.wait_for_id("branch:feature/login").unwrap();
    app.dbl_click_id("branch:feature/login").unwrap();
    app.wait_for("the branch pill reads feature/login", |nodes| {
        nodes
            .iter()
            .any(|n| n.id == "toolbar-branch" && n.label.as_deref() == Some("feature/login"))
    })
    .unwrap();
    // The tab's close button closes the repository; with no repository left the Dashboard shows.
    app.click_id("repo-tab-close").unwrap();
    app.wait_for_id("dashboard").unwrap();
    assert!(app.quit().unwrap());
}
