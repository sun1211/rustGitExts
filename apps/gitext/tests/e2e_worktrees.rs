//! E2E suite `worktrees` (card P7-06, slice c): the Worktrees dialog and the Create worktree sheet, driven through the real window and
//! proven with real git (`git worktree list`, the working folders, `git branch`), never with what the window says about itself.
//!
//! Ported from `WorktreesDialog` and `CreateWorktreeDialog` (`dialogs/repo-tools-dialogs.tsx`), the left panel's rows (`repo-objects-tree.tsx`
//! `buildNodeMenu` / `buildRootMenu` / `buildEmptySectionNode`) and the one case of `tools-dialogs.test.ts` that creates a worktree and opens it
//! (`wt_08`). Adaptations, each because of how the Rust window differs from the browser one:
//! - the dialog opens from the left panel's "Manage worktrees…" rows (the Commands menu has no host);
//! - the original's `<datalist>` of existing branches is not built: the branch is typed;
//! - "Copy path" is not pressed (it would replace the clipboard of the person running the test).
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use std::path::{Path, PathBuf};

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

/// The reference window content size.
const WINDOW: (f64, f64) = (1280.0, 773.0);

/// A repository with one commit, and the app on it.
fn started(label: &str) -> (TempRepo, App) {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "one\n", "First").unwrap();
    let app = launch(label, &repo);
    (repo, app)
}

/// Starts the app and opens `repo`.
fn launch(label: &str, repo: &TempRepo) -> App {
    let data = temp_dir(label).unwrap();
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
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
    app
}

/// A folder for worktrees: git lists the real path of what it made (`/private/var/…` for `/var/…` on macOS), so tests use that spelling.
fn folder(label: &str) -> PathBuf {
    gx_test_support::real_path(&temp_dir(label).unwrap()).unwrap()
}

/// `git worktree add -b <branch> <folder>/<name>` and the path git lists for it.
fn add_worktree(repo: &TempRepo, parent: &Path, name: &str, branch: &str) -> PathBuf {
    let path = gx_test_support::git_spelling(parent.join(name));
    repo.git(&["worktree", "add", "-q", "-b", branch, &path.to_string_lossy()])
        .unwrap();
    path
}

/// What `git worktree list --porcelain` says: the path, the commit's first ten characters and the branch (`None`: detached).
fn git_worktrees(repo: &TempRepo) -> Vec<(String, String, Option<String>)> {
    let text = repo.git(&["worktree", "list", "--porcelain"]).unwrap();
    let mut out: Vec<(String, String, Option<String>)> = Vec::new();
    for line in text.lines() {
        if let Some(path) = line.strip_prefix("worktree ") {
            out.push((path.to_owned(), String::new(), None));
        } else if let (Some(head), Some(last)) = (line.strip_prefix("HEAD "), out.last_mut()) {
            last.1 = head.chars().take(10).collect();
        } else if let (Some(branch), Some(last)) = (line.strip_prefix("branch refs/heads/"), out.last_mut()) {
            last.2 = Some(branch.to_owned());
        }
    }
    out
}

/// True when no node has `id`.
fn absent(nodes: &[Node], id: &str) -> bool {
    !nodes.iter().any(|n| n.id == id)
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

/// Opens the Worktrees dialog from the header's menu.
fn open_dialog(app: &mut App) {
    open_menu(app, "root:worktrees");
    pick(app, "manage");
    app.wait_for_id("worktrees-dialog").unwrap();
    app.wait_idle().unwrap();
}

/// Types `text` into the box `id`.
fn fill(app: &mut App, id: &str, text: &str) {
    app.type_into(id, text).unwrap();
}

/// The label of the row of worktree `path` in the dialog's table.
fn row_label(app: &mut App, path: &str) -> String {
    app.labels_of_all(&format!("worktree-row:{path}"))
        .unwrap()
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("no row for {path}"))
}

/// Chooses the row of `path` and waits until "Open selected" is enabled.
fn choose(app: &mut App, path: &str) {
    app.click_id(&format!("worktree-row:{path}")).unwrap();
    app.wait_for("Open selected is enabled", |n| enabled(n, "worktree-open"))
        .unwrap();
}

/// A repository with a linked worktree `early-wt` on branch `early`; returns the repository, its folder for worktrees, and the path.
fn with_linked(label: &str) -> (TempRepo, PathBuf, PathBuf) {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "one\n", "First").unwrap();
    let parent = folder(label);
    let linked = add_worktree(&repo, &parent, "early-wt", "early");
    (repo, parent, linked)
}

/// `buildRootMenu` ("root:worktrees") and `buildNodeMenu` ("worktree:"): the header offers only Manage worktrees…, a worktree Open this
/// worktree, Show in folder, Copy path and Manage worktrees…, in the original's order; both Manage rows open the dialog.
#[test]
fn wt_01_the_worktree_menus_have_the_originals_rows_and_open_the_dialog() {
    let (repo, _parent, linked) = with_linked("wt01");
    let mut app = launch("wt01", &repo);
    let id = format!("worktree:{}", linked.to_string_lossy());
    app.wait_for_id(&id).unwrap();
    // 1. The header.
    open_menu(&mut app, "root:worktrees");
    assert_eq!(menu_labels(&mut app), ["Manage worktrees…"]);
    pick(&mut app, "manage");
    app.wait_for_id("worktrees-dialog").unwrap();
    app.click_id_with_label("dialog-ok", "Close").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "worktrees-dialog"))
        .unwrap();
    // 2. The worktree's own menu.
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
    pick(&mut app, "manage");
    app.wait_for_id("worktrees-dialog").unwrap();
}

/// `WorktreesDialog`: the table lists what `git worktree list` says (path, main or linked, branch or "(detached)", ten characters of the
/// commit); nothing is chosen at first, so Open and Delete wait; the main worktree can be opened but not deleted, a linked one both.
#[test]
fn wt_02_the_table_lists_what_git_lists_and_the_buttons_follow_the_choice() {
    let (repo, parent, linked) = with_linked("wt02");
    // A second linked worktree on no branch.
    let detached = parent.join("loose-wt");
    repo.git(&["worktree", "add", "-q", "--detach", &detached.to_string_lossy()])
        .unwrap();
    let mut app = launch("wt02", &repo);
    wait_for_row_source(&mut app, &linked);
    open_dialog(&mut app);
    // 1. A row per worktree, in git's order, saying what git says.
    let listed = git_worktrees(&repo);
    assert_eq!(listed.len(), 3);
    for (index, (path, head, branch)) in listed.iter().enumerate() {
        app.wait_for_id(&format!("worktree-row:{path}")).unwrap();
        let kind = if index == 0 { "main" } else { "linked" };
        let branch = branch.clone().unwrap_or_else(|| "(detached)".to_owned());
        assert_eq!(
            row_label(&mut app, path),
            format!("{path} {kind} {branch} {head}")
        );
    }
    // 2. Nothing is chosen: the buttons that act on a choice wait; Create and Prune do not.
    let nodes = app.inspect().unwrap().0;
    assert!(!enabled(&nodes, "worktree-open"));
    assert!(!enabled(&nodes, "worktree-delete"));
    assert!(enabled(&nodes, "worktree-create"));
    assert!(enabled(&nodes, "worktree-prune"));
    // 3. The main worktree: Open, not Delete.
    choose(&mut app, &listed[0].0);
    let nodes = app.inspect().unwrap().0;
    assert!(enabled(&nodes, "worktree-open"));
    assert!(!enabled(&nodes, "worktree-delete"));
    // 4. A linked one: both.
    choose(&mut app, &listed[1].0);
    app.wait_for("Delete selected is enabled", |n| enabled(n, "worktree-delete"))
        .unwrap();
}

/// Waits until the left panel lists the worktree at `path`.
fn wait_for_row_source(app: &mut App, path: &Path) {
    app.wait_for_id(&format!("worktree:{}", path.to_string_lossy()))
        .unwrap();
}

/// `onOpen(path); onClose()` ("Open selected"): the linked worktree opens as a repository (a tab for its folder, on its branch) and the
/// dialog goes.
#[test]
fn wt_03_open_selected_opens_the_worktree_and_closes_the_dialog() {
    let (repo, _parent, linked) = with_linked("wt03");
    let mut app = launch("wt03", &repo);
    wait_for_row_source(&mut app, &linked);
    open_dialog(&mut app);
    choose(&mut app, &linked.to_string_lossy());
    app.click_id("worktree-open").unwrap();
    app.wait_for("a tab for the worktree", |n| {
        n.iter()
            .any(|x| x.id == "repo-tab" && x.label.as_deref() == Some("early-wt"))
    })
    .unwrap();
    app.wait_idle().unwrap();
    assert!(absent(&app.inspect().unwrap().0, "worktrees-dialog"));
    assert_eq!(
        repo.git(&[
            "-C",
            &linked.to_string_lossy(),
            "rev-parse",
            "--abbrev-ref",
            "HEAD"
        ])
        .unwrap(),
        "early"
    );
}

/// `onDoubleClick`: a double click on a row opens that worktree like "Open selected".
#[test]
fn wt_04_a_double_click_opens_the_worktree() {
    let (repo, _parent, linked) = with_linked("wt04");
    let mut app = launch("wt04", &repo);
    wait_for_row_source(&mut app, &linked);
    open_dialog(&mut app);
    app.dbl_click_id(&format!("worktree-row:{}", linked.to_string_lossy()))
        .unwrap();
    app.wait_for("a tab for the worktree", |n| {
        n.iter()
            .any(|x| x.id == "repo-tab" && x.label.as_deref() == Some("early-wt"))
    })
    .unwrap();
    app.wait_idle().unwrap();
    assert!(absent(&app.inspect().unwrap().0, "worktrees-dialog"));
}

/// Presses the confirmation's OK (its label tells it from the dialog's own `dialog-ok`).
fn confirm(app: &mut App, label: &str) {
    app.wait_for_id("confirm-dialog").unwrap();
    app.click_id_with_label("dialog-ok", label).unwrap();
    app.wait_for("the question closed", |n| absent(n, "confirm-dialog"))
        .unwrap();
}

/// `remove()`: Delete selected asks first (Cancel changes nothing); a yes removes the worktree and its folder, the row goes, no red box.
#[test]
fn wt_05_delete_asks_first_and_removes_the_worktree() {
    let (repo, _parent, linked) = with_linked("wt05");
    let mut app = launch("wt05", &repo);
    wait_for_row_source(&mut app, &linked);
    open_dialog(&mut app);
    let path = linked.to_string_lossy().into_owned();
    choose(&mut app, &path);
    // 1. The question names the worktree; Cancel changes nothing.
    app.click_id("worktree-delete").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    let words = app.labels_of_all("confirm-message").unwrap().concat();
    assert_eq!(
        words,
        format!("The worktree at {path} is removed. This cannot be undone.")
    );
    app.click_id("dialog-cancel").unwrap();
    app.wait_for("the question closed", |n| absent(n, "confirm-dialog"))
        .unwrap();
    app.wait_idle().unwrap();
    assert!(linked.exists());
    assert!(git_worktrees(&repo).iter().any(|w| w.0 == path));
    // 2. Delete Worktree removes it: git agrees, the folder is gone, the row went.
    app.click_id("worktree-delete").unwrap();
    confirm(&mut app, "Delete Worktree");
    app.wait_for("the row went", |n| absent(n, &format!("worktree-row:{path}")))
        .unwrap();
    assert!(!linked.exists());
    assert!(!git_worktrees(&repo).iter().any(|w| w.0 == path));
    assert!(absent(&app.inspect().unwrap().0, "dialog-error"));
    // 3. Nothing is chosen any more: Delete waits again.
    assert!(!enabled(&app.inspect().unwrap().0, "worktree-delete"));
}

/// A refusal of git stays in the red box under the buttons (`setError(result.stderr.trim())`); the worktree stays.
#[test]
fn wt_06_a_refused_delete_leaves_gits_words_and_the_worktree() {
    let (repo, _parent, linked) = with_linked("wt06");
    // An untracked file makes `git worktree remove` refuse without --force.
    std::fs::write(linked.join("scratch.txt"), "mine\n").unwrap();
    let mut app = launch("wt06", &repo);
    wait_for_row_source(&mut app, &linked);
    open_dialog(&mut app);
    let path = linked.to_string_lossy().into_owned();
    choose(&mut app, &path);
    app.click_id("worktree-delete").unwrap();
    confirm(&mut app, "Delete Worktree");
    app.wait_for_id("dialog-error").unwrap();
    let words = app.labels_of_all("dialog-error").unwrap().concat();
    assert!(words.contains("use --force to delete it"), "git's words: {words}");
    // The work is still there, git still lists the worktree, and the row is still chosen.
    assert!(linked.join("scratch.txt").exists());
    assert!(git_worktrees(&repo).iter().any(|w| w.0 == path));
    assert!(enabled(&app.inspect().unwrap().0, "worktree-delete"));
}

/// "Prune deleted worktrees": a worktree whose folder was deleted behind git's back is still listed (prunable); Prune makes git forget it
/// and the row goes.
#[test]
fn wt_07_prune_forgets_a_worktree_whose_folder_is_gone() {
    let (repo, _parent, linked) = with_linked("wt07");
    let path = linked.to_string_lossy().into_owned();
    let mut app = launch("wt07", &repo);
    wait_for_row_source(&mut app, &linked);
    std::fs::remove_dir_all(&linked).unwrap();
    // git still lists it: the folder is gone, the administrative files are not.
    assert!(git_worktrees(&repo).iter().any(|w| w.0 == path));
    open_dialog(&mut app);
    app.wait_for_id(&format!("worktree-row:{path}")).unwrap();
    app.click_id("worktree-prune").unwrap();
    app.wait_for("the row went", |n| absent(n, &format!("worktree-row:{path}")))
        .unwrap();
    assert!(!git_worktrees(&repo).iter().any(|w| w.0 == path));
    assert!(absent(&app.inspect().unwrap().0, "dialog-error"));
}

/// `tools-dialogs.test.ts` "Create worktree offers the existing branches and opens the new worktree from the dialog": Create… opens the sheet
/// over the dialog; Create waits for a branch and a directory; the worktree is made on that existing branch, the sheet closes, the new row is
/// in the table, and "Open selected" opens it.
#[test]
fn wt_08_create_checks_out_an_existing_branch_into_a_new_worktree() {
    let (repo, mut app) = started("wt08");
    repo.git(&["branch", "early"]).unwrap();
    let target = folder("wt08-dir").join("early-wt");
    open_dialog(&mut app);
    app.click_id("worktree-create").unwrap();
    app.wait_for_id("create-worktree-dialog").unwrap();
    // 1. Create waits for both boxes.
    let waiting =
        |app: &mut App| labelled_enabled(&app.inspect().unwrap().0, "dialog-ok", "Create the new worktree");
    assert!(!waiting(&mut app));
    fill(&mut app, "worktree-branch", "early");
    assert!(!waiting(&mut app), "a branch alone is not enough");
    fill(&mut app, "worktree-directory", &target.to_string_lossy());
    app.wait_for("Create is enabled", |n| {
        labelled_enabled(n, "dialog-ok", "Create the new worktree")
    })
    .unwrap();
    // 2. Create: git has the worktree on that branch, the sheet closed, the table has the row.
    app.click_id_with_label("dialog-ok", "Create the new worktree")
        .unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "create-worktree-dialog"))
        .unwrap();
    let listed = git_worktrees(&repo);
    let made = listed
        .iter()
        .find(|w| w.0.ends_with("early-wt"))
        .expect("git lists the new worktree");
    assert_eq!(made.2.as_deref(), Some("early"));
    let path = made.0.clone();
    app.wait_for_id(&format!("worktree-row:{path}")).unwrap();
    assert!(app.has_id("worktrees-dialog").unwrap());
    // 3. The new row opens from the dialog.
    choose(&mut app, &path);
    app.click_id("worktree-open").unwrap();
    app.wait_for("a tab for the worktree", |n| {
        n.iter()
            .any(|x| x.id == "repo-tab" && x.label.as_deref() == Some("early-wt"))
    })
    .unwrap();
}

/// "Create a new branch (from current commit)": the radio enables the New branch box and disables the Branch box; the worktree is made on a
/// new branch that starts at the current commit, with the Branch box empty.
#[test]
fn wt_09_create_makes_a_new_branch_from_the_current_commit() {
    let (repo, mut app) = started("wt09");
    let target = folder("wt09-dir").join("fresh-wt");
    let head = repo.git(&["rev-parse", "HEAD"]).unwrap();
    open_dialog(&mut app);
    app.click_id("worktree-create").unwrap();
    app.wait_for_id("create-worktree-dialog").unwrap();
    // 1. At first the Branch box is the one that works.
    let nodes = app.inspect().unwrap().0;
    assert!(enabled(&nodes, "worktree-branch"));
    assert!(!enabled(&nodes, "worktree-new-branch"));
    // 2. The second radio swaps them; Create then waits for the new name, and for no Branch.
    app.click_id("worktree-mode-new").unwrap();
    app.wait_for("the boxes swapped", |n| {
        enabled(n, "worktree-new-branch") && !enabled(n, "worktree-branch")
    })
    .unwrap();
    fill(&mut app, "worktree-directory", &target.to_string_lossy());
    assert!(!labelled_enabled(
        &app.inspect().unwrap().0,
        "dialog-ok",
        "Create the new worktree"
    ));
    fill(&mut app, "worktree-new-branch", "fresh");
    app.wait_for("Create is enabled", |n| {
        labelled_enabled(n, "dialog-ok", "Create the new worktree")
    })
    .unwrap();
    app.click_id_with_label("dialog-ok", "Create the new worktree")
        .unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "create-worktree-dialog"))
        .unwrap();
    // 3. git: a worktree on `fresh`, which starts where HEAD is.
    let listed = git_worktrees(&repo);
    let made = listed.iter().find(|w| w.0.ends_with("fresh-wt")).unwrap();
    assert_eq!(made.2.as_deref(), Some("fresh"));
    assert_eq!(repo.git(&["rev-parse", "fresh"]).unwrap(), head);
}

/// "Browse" asks the app for a folder and puts it in the directory box; a cancelled picker changes nothing.
#[test]
fn wt_10_browse_fills_the_directory_box() {
    let (_repo, mut app) = started("wt10");
    let picked = folder("wt10-dir");
    open_dialog(&mut app);
    app.click_id("worktree-create").unwrap();
    app.wait_for_id("create-worktree-dialog").unwrap();
    // 1. A cancelled picker (nothing queued): the box stays empty.
    app.click_id("worktree-browse").unwrap();
    app.wait_idle().unwrap();
    assert_eq!(app.labels_of_all("worktree-directory").unwrap().concat(), "");
    // 2. A picked folder goes into the box.
    app.fake_pick_folder(&picked).unwrap();
    app.click_id("worktree-browse").unwrap();
    app.wait_for("the folder is in the box", |n| {
        n.iter().any(|x| {
            x.id == "worktree-directory" && x.label.as_deref() == Some(picked.to_string_lossy().as_ref())
        })
    })
    .unwrap();
}

/// A refusal of git (a branch another worktree has checked out) stays in the sheet in the red box, with the fields as they were; the sheet
/// does not close and the dialog under it is unchanged.
#[test]
fn wt_11_a_refusal_of_git_stays_in_the_sheet() {
    let (repo, mut app) = started("wt11");
    let current = repo.git(&["rev-parse", "--abbrev-ref", "HEAD"]).unwrap();
    let target = folder("wt11-dir").join("again");
    open_dialog(&mut app);
    app.click_id("worktree-create").unwrap();
    app.wait_for_id("create-worktree-dialog").unwrap();
    fill(&mut app, "worktree-branch", &current);
    fill(&mut app, "worktree-directory", &target.to_string_lossy());
    app.click_id_with_label("dialog-ok", "Create the new worktree")
        .unwrap();
    app.wait_for_id("dialog-error").unwrap();
    let words = app.labels_of_all("dialog-error").unwrap().concat();
    assert!(words.contains("already"), "git's words: {words}");
    // The sheet is open, its fields are as typed, git made nothing.
    let nodes = app.inspect().unwrap().0;
    assert!(!absent(&nodes, "create-worktree-dialog"));
    assert_eq!(app.labels_of_all("worktree-branch").unwrap().concat(), current);
    assert_eq!(git_worktrees(&repo).len(), 1);
    assert!(!target.exists());
}

/// `buildEmptySectionNode`: with no additional worktree the section's button "Add Worktree…" opens the sheet by itself (no dialog under it);
/// Cancel closes it.
#[test]
fn wt_12_the_empty_sections_button_opens_the_sheet() {
    let (repo, mut app) = started("wt12");
    app.wait_for_id("left-panel-empty-worktrees-action").unwrap();
    app.click_id("left-panel-empty-worktrees-action").unwrap();
    app.wait_for_id("create-worktree-dialog").unwrap();
    assert!(absent(&app.inspect().unwrap().0, "worktrees-dialog"));
    app.click_id("dialog-cancel").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "create-worktree-dialog"))
        .unwrap();
    assert_eq!(git_worktrees(&repo).len(), 1);
}

/// Close, the close control and Escape close the dialog; Escape with the sheet open closes only the sheet.
#[test]
fn wt_13_close_escape_and_the_sheet_over_the_dialog() {
    let (_repo, mut app) = started("wt13");
    // 1. The footer's Close.
    open_dialog(&mut app);
    app.click_id_with_label("dialog-ok", "Close").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "worktrees-dialog"))
        .unwrap();
    // 2. Escape, with the sheet open first: the sheet goes, the dialog stays; the second Escape closes the dialog.
    open_dialog(&mut app);
    app.click_id("worktree-create").unwrap();
    app.wait_for_id("create-worktree-dialog").unwrap();
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "create-worktree-dialog"))
        .unwrap();
    assert!(app.has_id("worktrees-dialog").unwrap());
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "worktrees-dialog"))
        .unwrap();
    // 3. The close control.
    open_dialog(&mut app);
    app.click_id("dialog-close").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "worktrees-dialog"))
        .unwrap();
}

/// The rectangle of the node `id`, as `[left, top, width, height]` measured from the top-left corner of `origin`.
fn relative(nodes: &[Node], origin: [f64; 4], id: &str) -> [f64; 4] {
    let n = nodes
        .iter()
        .find(|n| n.id == id)
        .unwrap_or_else(|| panic!("no node {id}"));
    [
        n.rect[0] - origin[0],
        n.rect[1] - origin[1],
        n.rect[2] - n.rect[0],
        n.rect[3] - n.rect[1],
    ]
}

/// The dialog and the sheet are laid out as the original's markup is under its CSS. The numbers are `getBoundingClientRect` of the original's
/// own elements (`.push-grid`, `.inline-row`, `.ui-button`, `.ui-groupbox`, `.ui-radio-group`, `.ui-form-row`, `.ui-textbox`), rendered in
/// headless Chromium with the app's three style sheets (`mac` skin), measured from the 760 x 420 panel's top-left corner and from the 620 px
/// sheet's. Positions hold to half a pixel; widths that depend on the font (the original's is the system font, this app's is Inter) hold to
/// four or five.
#[test]
fn wt_14_the_dialog_and_the_sheet_are_laid_out_as_the_originals_markup_is() {
    let (repo, parent, linked) =
        with_linked("wt14-in-a-folder-with-a-name-as-long-as-the-ones-macos-gives-its-temporary-files");
    let detached = parent.join("loose-wt");
    repo.git(&["worktree", "add", "-q", "--detach", &detached.to_string_lossy()])
        .unwrap();
    let mut app = launch("wt14", &repo);
    wait_for_row_source(&mut app, &linked);
    open_dialog(&mut app);
    app.wait_for_id("worktree-open").unwrap();
    let nodes = app.inspect().unwrap().0;
    let panel = nodes.iter().find(|n| n.id == "worktrees-dialog").unwrap().rect;
    assert_eq!((panel[2] - panel[0], panel[3] - panel[1]), (760.0, 420.0));
    let near = |nodes: &[Node], origin: [f64; 4], id: &str, expected: [f64; 4], tolerance: [f64; 4]| {
        let actual = relative(nodes, origin, id);
        for i in 0..4 {
            assert!(
                (actual[i] - expected[i]).abs() <= tolerance[i],
                "{id}: {actual:?} is not {expected:?} within {tolerance:?}"
            );
        }
    };
    let exact = [0.5, 0.5, 0.5, 0.5];
    // 1. The table: 734 wide at the content's corner; the header is 23.84 high and the rows follow it one under the other, each as high as its
    //    lines of text (16.875 each) and 9 px of padding and rule. The temporary folders of a test are long, so the paths wrap and the rows
    //    are taller than the 25.88 of one line (the numbers for short paths are in the unit tests); the frame ends half a pixel under the
    //    last row.
    near(
        &nodes,
        panel,
        "worktree-grid",
        [13.0, 51.0, 734.0, 0.0],
        [0.5, 0.5, 0.5, 1000.0],
    );
    let grid = relative(&nodes, panel, "worktree-grid");
    let rows: Vec<String> = git_worktrees(&repo).into_iter().map(|w| w.0).collect();
    let mut top = 51.0 + 24.34;
    for path in &rows {
        let row = relative(&nodes, panel, &format!("worktree-row:{path}"));
        assert!(
            (row[0] - 13.5).abs() <= 0.5 && (row[2] - 733.0).abs() <= 0.5,
            "{path}: {row:?}"
        );
        assert!(
            (row[1] - top).abs() <= 0.5,
            "{path}: starts at {} not {top}",
            row[1]
        );
        let lines = (row[3] - 9.0) / 16.875;
        assert!(
            (lines - lines.round()).abs() < 0.02 && lines.round() >= 1.0,
            "{path}: a row {} high is not whole lines and 9 px",
            row[3]
        );
        top += row[3];
    }
    assert!(
        (grid[1] + grid[3] - 0.5 - top).abs() <= 0.5,
        "the frame ends under the last row"
    );
    assert!(
        grid[3] > 24.84 + 25.88 * 3.0,
        "the long paths wrapped, so the table is taller than three one-line rows"
    );
    // 2. The buttons under it, after the rule: 4 px under the table, 9 px below the rule, 8 px apart.
    let below = grid[1] + grid[3] + 13.0;
    near(
        &nodes,
        panel,
        "worktree-open",
        [13.0, below, 147.72, 32.0],
        [0.5, 0.5, 4.0, 0.5],
    );
    near(
        &nodes,
        panel,
        "worktree-delete",
        [168.72, below, 154.97, 32.0],
        [4.0, 0.5, 4.0, 0.5],
    );
    // 3. The footer: Create… and Prune at the left, Close at the right, 32 px high.
    near(
        &nodes,
        panel,
        "worktree-create",
        [17.0, 375.0, 107.86, 32.0],
        [0.5, 0.5, 4.0, 0.5],
    );
    near(
        &nodes,
        panel,
        "worktree-prune",
        [132.86, 375.0, 191.89, 32.0],
        [4.0, 0.5, 5.0, 0.5],
    );
    let close = nodes
        .iter()
        .find(|n| n.id == "dialog-ok" && n.label.as_deref() == Some("Close"))
        .unwrap();
    assert!((close.rect[3] - close.rect[1] - 32.0).abs() <= 0.5);
    assert!((close.rect[1] - panel[1] - 375.0).abs() <= 0.5);
    assert!(
        (panel[2] - 17.0 - close.rect[2]).abs() <= 1.0,
        "Close ends 16 px from the inner right edge"
    );
    // 4. The sheet: the group, two radios 21.55 apart, two boxes, the directory row with Browse (the row's box is 24 high in a 32 high row).
    app.click_id("worktree-create").unwrap();
    app.wait_for_id("create-worktree-dialog").unwrap();
    let nodes = app.inspect().unwrap().0;
    let sheet = nodes
        .iter()
        .find(|n| n.id == "create-worktree-dialog")
        .unwrap()
        .rect;
    assert_eq!(sheet[2] - sheet[0], 620.0);
    assert!(
        (sheet[3] - sheet[1] - 366.17).abs() <= 1.0,
        "sheet height {}",
        sheet[3] - sheet[1]
    );
    near(
        &nodes,
        sheet,
        "worktree-group",
        [21.0, 74.0, 578.0, 17.55],
        [0.5, 0.5, 0.5, 6.1],
    );
    near(
        &nodes,
        sheet,
        "worktree-branch",
        [21.0, 155.48, 578.0, 24.0],
        exact,
    );
    near(
        &nodes,
        sheet,
        "worktree-new-branch",
        [21.0, 198.33, 578.0, 24.0],
        exact,
    );
    near(
        &nodes,
        sheet,
        "worktree-directory",
        [21.0, 261.17, 493.38, 24.0],
        [0.5, 0.5, 4.0, 0.5],
    );
    near(
        &nodes,
        sheet,
        "worktree-browse",
        [520.38, 257.17, 78.63, 32.0],
        [4.0, 0.5, 4.0, 0.5],
    );
    let ok = nodes
        .iter()
        .find(|n| n.id == "dialog-ok" && n.label.as_deref() == Some("Create the new worktree"))
        .unwrap();
    assert!((ok.rect[3] - ok.rect[1] - 32.0).abs() <= 0.5);
    assert!(
        // The kit paints a sheet's edges on whole pixels, as the browser does, so a fractional layout (a 366.17 high box) lands on the
        // nearest pixel: within one of the layout's own number.
        (ok.rect[1] - sheet[1] - 315.17).abs() <= 1.0,
        "OK y {}",
        ok.rect[1] - sheet[1]
    );
}

/// Two quick presses on two different rows are two single presses (the original's `dblclick` needs one row): nothing opens.
#[test]
fn wt_15_two_quick_presses_on_different_rows_open_nothing() {
    let (repo, _parent, linked) = with_linked("wt15");
    let mut app = launch("wt15", &repo);
    wait_for_row_source(&mut app, &linked);
    open_dialog(&mut app);
    let main = gx_test_support::git_spelling(gx_test_support::real_path(repo.path()).unwrap())
        .to_string_lossy()
        .into_owned();
    let other = linked.to_string_lossy().into_owned();
    // Away from the menu row that was just pressed (egui would count a third press), then both presses back to back, without the
    // client's wait for the window to settle between them.
    std::thread::sleep(std::time::Duration::from_millis(700));
    for row in [main, other] {
        app.call(
            "ui.clickId",
            serde_json::json!({ "id": format!("worktree-row:{row}") }),
        )
        .unwrap();
    }
    app.wait_idle().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(
        !absent(&nodes, "worktrees-dialog"),
        "a press on a second row opened it"
    );
    assert!(nodes
        .iter()
        .all(|n| !(n.id == "repo-tab" && n.label.as_deref() == Some("early-wt"))));
}
