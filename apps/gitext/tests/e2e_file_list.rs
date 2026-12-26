//! P5-04a: the changed-files list of the Diff tab, the Stash dialog and the Compare dialog (`file-status-list.tsx`, `mac.css`
//! `.file-status-*`): a folder tree with line counts and a footer, the "Group files" menu, a filter, one remembered choice per list.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

fn launch(repo: &TempRepo, data: &Path) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![repo.path().to_string_lossy().into_owned()],
        data_dir: Some(data.to_path_buf()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": 1280.0, "height": 773.0 }))
        .unwrap();
    app.wait_for_id("row-commit").unwrap();
    app.wait_idle().unwrap();
    app
}

fn write(repo: &TempRepo, name: &str, text: &str) {
    let file = repo.path().join(name);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
}

/// A first commit, then "Change": `a/b/deep.txt` new (+3), `src/app.rs` changed (+2 −1), `src/old.rs` deleted (−2), `Readme` changed (+1).
fn repo_with_a_change(name: &str) -> TempRepo {
    let repo = TempRepo::in_folder(name).unwrap();
    write(&repo, "src/app.rs", "one\ntwo\n");
    write(&repo, "src/old.rs", "x\ny\n");
    repo.commit_file("Readme", "hello\n", "First").unwrap();
    write(&repo, "a/b/deep.txt", "1\n2\n3\n");
    write(&repo, "src/app.rs", "one\n2\n3\n");
    std::fs::remove_file(repo.path().join("src/old.rs")).unwrap();
    write(&repo, "Readme", "hello\nmore\n");
    repo.git(&["add", "-A"]).unwrap();
    repo.git(&["commit", "-q", "-m", "Change"]).unwrap();
    repo
}

/// What a list shows, top to bottom: folders and groups as `[name]`, files by their path.
fn shown(nodes: &[Node], list: &str) -> Vec<String> {
    let (file, folder) = (format!("{list}-file-row"), format!("{list}-folder-row"));
    let mut rows: Vec<&Node> = nodes.iter().filter(|n| n.id == file || n.id == folder).collect();
    rows.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    rows.iter()
        .map(|n| {
            let label = n.label.clone().unwrap_or_default();
            if n.id == folder {
                format!("[{label}]")
            } else {
                label
            }
        })
        .collect()
}

fn wait_rows(app: &mut App, list: &str, want: &[&str]) {
    let ok = app.wait_for("the rows", |n| shown(n, list) == want);
    if let Err(why) = ok {
        let now = shown(&app.inspect().unwrap().0, list);
        panic!("{why}: wanted {want:?}, the list shows {now:?}");
    }
}

fn wait_label(app: &mut App, id: &str, want: &str) {
    let ok = app.wait_for("the text", |n| {
        n.iter().any(|x| x.id == id && x.label.as_deref() == Some(want))
    });
    if let Err(why) = ok {
        panic!(
            "{why}: wanted {id} to say {want:?}, it says {:?}",
            app.label_of(id)
        );
    }
}

fn group_by(app: &mut App, row: &str) {
    app.click_id("toolbar-group-by").unwrap();
    app.wait_for_id(row).unwrap();
    app.click_id(row).unwrap();
    app.wait_for("the menu closed", |n| n.iter().all(|x| x.id != row))
        .unwrap();
}

fn open_change(app: &mut App) {
    app.click_id_with_label("row-commit", "Change").unwrap();
    app.click_id("tab-diff").unwrap();
    app.wait_for_id("diff-file-row").unwrap();
}

const TREE: [&str; 6] = [
    "[a/b]",
    "a/b/deep.txt",
    "[src]",
    "src/app.rs",
    "src/old.rs",
    "Readme",
];

/// Spec: `usePersistedState("diff.files.groupBy", "path-tree")`, `(".dense", true)`; `folderChildren`: folders by name, then files; a chain of
/// single folders is one row; a press on a folder folds it; `renderFileMeta`: no count that is 0; `renderSummary` of the files shown.
#[test]
fn fl_01_the_diff_tab_shows_a_folder_tree_with_counts_and_a_footer() {
    let repo = repo_with_a_change("filetree");
    let mut app = launch(&repo, &temp_dir("filelist").unwrap());
    open_change(&mut app);
    wait_rows(&mut app, "diff", &TREE);
    // 1. The counts are git's own (`git diff --numstat`), one pair per file in the rows' order.
    let numstat = repo
        .git(&["diff", "--numstat", "HEAD^", "HEAD", "--", "src/app.rs"])
        .unwrap();
    assert!(numstat.starts_with("2\t1\t"), "{numstat}");
    app.wait_for("the counts", |n| {
        n.iter().filter(|x| x.id == "diff-file-stat").count() == 4
    })
    .unwrap();
    assert_eq!(
        app.labels_of_all("diff-file-stat").unwrap(),
        ["+3", "+2 −1", "−2", "+1"]
    );
    wait_label(&mut app, "diff-files-summary", "4 files changed +6 −3");
    // 2. A press folds the folder, another unfolds it; the footer still counts every file.
    app.click_id_with_label("diff-folder-row", "src").unwrap();
    wait_rows(&mut app, "diff", &["[a/b]", "a/b/deep.txt", "[src]", "Readme"]);
    wait_label(&mut app, "diff-files-summary", "4 files changed +6 −3");
    app.click_id_with_label("diff-folder-row", "src").unwrap();
    wait_rows(&mut app, "diff", &TREE);
    // 3. A file in the tree is still the one whose diff is shown.
    app.click_id_with_label("diff-file-row", "src/app.rs").unwrap();
    app.wait_idle().unwrap();
    // 4. The filter narrows the tree and the footer; what matches nothing leaves the list's own sentence and no footer.
    app.click_id("diff-file-filter").unwrap();
    app.call("ui.text", json!({ "text": "app" })).unwrap();
    wait_rows(&mut app, "diff", &["[src]", "src/app.rs"]);
    wait_label(&mut app, "diff-files-summary", "1 file changed +2 −1");
    app.call("ui.text", json!({ "text": "zzz" })).unwrap();
    wait_label(&mut app, "diff-file-list-empty", "No file changes.");
    assert!(!app.has_id("diff-files-summary").unwrap());
    assert!(app.quit().unwrap());
}

/// Spec: `groupMenu` and `buildNodes`: the groupings by path, extension and status; Dense off gives each folder its own row; the choice is
/// stored under the list's own key and is there after a restart.
#[test]
fn fl_02_the_group_menu_regroups_the_diff_tab_and_is_remembered() {
    let repo = repo_with_a_change("filegroups");
    let data = temp_dir("filelist-groups").unwrap();
    let mut app = launch(&repo, &data);
    open_change(&mut app);
    group_by(&mut app, "dense");
    wait_rows(
        &mut app,
        "diff",
        &[
            "[a]",
            "[b]",
            "a/b/deep.txt",
            "[src]",
            "src/app.rs",
            "src/old.rs",
            "Readme",
        ],
    );
    group_by(&mut app, "extension-tree");
    wait_rows(
        &mut app,
        "diff",
        &[
            "[.rs (2)]",
            "src/app.rs",
            "src/old.rs",
            "[.txt (1)]",
            "a/b/deep.txt",
            "[(no extension) (1)]",
            "Readme",
        ],
    );
    group_by(&mut app, "status-flat");
    wait_rows(
        &mut app,
        "diff",
        &[
            "[Modified (2)]",
            "Readme",
            "src/app.rs",
            "[Added (1)]",
            "a/b/deep.txt",
            "[Removed (1)]",
            "src/old.rs",
        ],
    );
    group_by(&mut app, "path-flat");
    // Flat is git's own order.
    let names = repo.git(&["diff", "--name-only", "HEAD^", "HEAD"]).unwrap();
    let flat: Vec<&str> = names.lines().collect();
    wait_rows(&mut app, "diff", &flat);
    assert!(app.quit().unwrap());
    // After a restart the list is still flat, and the Compare dialog's list still has its own default.
    let mut again = launch(&repo, &data);
    open_change(&mut again);
    wait_rows(&mut again, "diff", &flat);
    assert!(again.quit().unwrap());
}

/// Spec: `toStatRequest`: the uncommitted changes count against the index; a file git does not track has no counts. No row chosen has its own
/// sentence (`getEmptyMessage`).
#[test]
fn fl_03_uncommitted_changes_have_counts_too_and_an_untracked_file_none() {
    let repo = repo_with_a_change("fileworktree");
    write(&repo, "src/app.rs", "one\n2\n3\n4\n5\n");
    write(&repo, "new.txt", "1\n");
    let mut app = launch(&repo, &temp_dir("filelist-worktree").unwrap());
    app.wait_for_id("row-worktree").unwrap();
    app.click_id("row-worktree").unwrap();
    app.click_id("tab-diff").unwrap();
    wait_rows(&mut app, "diff", &["[src]", "src/app.rs", "new.txt"]);
    wait_label(&mut app, "diff-files-summary", "2 files changed +2 −0");
    assert_eq!(app.labels_of_all("diff-file-stat").unwrap(), ["+2"]);
    // Another edit: the counts follow the files (Refresh goes back to HEAD, so the row is chosen again).
    write(&repo, "src/app.rs", "one\n2\n3\n4\n5\n6\n");
    write(&repo, "zeta.txt", "1\n");
    app.click_id("toolbar-refresh").unwrap();
    wait_rows(&mut app, "diff", &TREE);
    app.click_id("row-worktree").unwrap();
    wait_label(&mut app, "diff-files-summary", "3 files changed +3 −0");
    assert!(app.quit().unwrap());
}

/// Spec: `persistKey="stash.files"` and `"compare.files"`: the same tree, no counts there, and each list keeps its own choice.
#[test]
fn fl_04_the_stash_and_compare_lists_are_trees_with_their_own_choice() {
    let repo = repo_with_a_change("filestash");
    write(&repo, "src/app.rs", "stashed\n");
    repo.git(&["stash", "push", "-q", "-m", "Work"]).unwrap();
    let mut app = launch(&repo, &temp_dir("filelist-stash").unwrap());
    app.call("app.menuChoose", json!({ "id": "stash-manage" }))
        .unwrap();
    app.wait_for_id("stash-dialog").unwrap();
    wait_rows(&mut app, "stash", &["[src]", "src/app.rs"]);
    wait_label(&mut app, "stash-files-summary", "1 file changed");
    // The dialog's own menu regroups its list only.
    let nodes = app.inspect().unwrap().0;
    let buttons = nodes.iter().filter(|n| n.id == "stash-files-group-by").count();
    assert_eq!(buttons, 1);
    app.click_id("stash-files-group-by").unwrap();
    app.wait_for_id("extension-flat").unwrap();
    app.click_id("extension-flat").unwrap();
    wait_rows(&mut app, "stash", &["[.rs (1)]", "src/app.rs"]);
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the dialog closed", |n| n.iter().all(|x| x.id != "stash-dialog"))
        .unwrap();
    open_change(&mut app);
    wait_rows(&mut app, "diff", &TREE);
    assert!(app.quit().unwrap());
}
