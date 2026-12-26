//! P7-02, P7-04, P7-05, P7-06: the dialogs that open from the menu bar only (`repo-tools.test.ts`, `misc-components.test.ts`,
//! `app-dialogs.test.ts`, `tools-dialogs.test.ts`).
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

fn repo(name: &str) -> TempRepo {
    let repo = TempRepo::in_folder(name).unwrap();
    repo.commit_file("a.txt", "a\n", "First").unwrap();
    repo
}

fn launch(repo: &TempRepo) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![repo.path().to_string_lossy().into_owned()],
        data_dir: Some(temp_dir("menudlg").unwrap()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": 1280.0, "height": 773.0 }))
        .unwrap();
    app.wait_for_id("row-commit").unwrap();
    app.wait_idle().unwrap();
    app
}

fn choose(app: &mut App, id: &str, dialog: &str) {
    app.call("app.menuChoose", json!({ "id": id })).unwrap();
    app.wait_for_id(dialog).unwrap();
}

fn gone(app: &mut App, id: &str) {
    app.wait_for(&format!("{id} closed"), |n: &[Node]| n.iter().all(|x| x.id != id))
        .unwrap();
}

fn fill(app: &mut App, id: &str, text: &str) {
    app.click_id(id).unwrap();
    app.call("ui.key", json!({ "key": "A", "cmd": true })).unwrap();
    app.wait_settled().unwrap();
    app.call("ui.text", json!({ "text": text })).unwrap();
    app.wait_settled().unwrap();
}

/// Waits until a node `id` says `text`.
fn says(app: &mut App, id: &str, text: &str) {
    let found = app.wait_for(&format!("{id}: {text}"), |n: &[Node]| {
        n.iter()
            .any(|x| x.id == id && x.label.as_deref().is_some_and(|l| l.contains(text)))
    });
    if let Err(why) = found {
        panic!("{why}; it says {:?}", app.label_of(id));
    }
}

#[test]
fn md_01_cleanup_previews_asks_and_deletes_only_what_was_chosen() {
    let repo = repo("cleanup");
    repo.commit_file(".gitignore", "*.log\n", "Ignore logs").unwrap();
    let file = |name: &str| repo.path().join(name);
    std::fs::write(file("loose.txt"), "1\n").unwrap();
    std::fs::write(file("debug.log"), "1\n").unwrap();
    std::fs::create_dir(file("junk-dir")).unwrap();
    std::fs::write(file("junk-dir/x.txt"), "1\n").unwrap();
    let mut app = launch(&repo);
    choose(&mut app, "clean", "cleanup-dialog");
    // 1. Without directories the folder is not listed; with them it is.
    app.click_id("cleanup-mode-non-ignored").unwrap();
    app.click_id("cleanup-directories").unwrap();
    app.click_id("cleanup-preview").unwrap();
    says(&mut app, "cleanup-output", "loose.txt");
    let listed = app.label_of("cleanup-output").unwrap().unwrap();
    assert!(
        !listed.contains("junk-dir") && !listed.contains("debug.log"),
        "{listed}"
    );
    app.click_id("cleanup-directories").unwrap();
    app.click_id("cleanup-preview").unwrap();
    says(&mut app, "cleanup-output", "junk-dir");
    // 2. Cleanup asks; Escape answers no and closes the question only.
    app.click_id("dialog-ok").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    app.key("Escape", false, false, false).unwrap();
    gone(&mut app, "confirm-dialog");
    assert!(app.has_id("cleanup-dialog").unwrap());
    assert!(file("loose.txt").exists() && file("junk-dir").exists());
    // 3. Yes deletes; the ignored and the tracked files stay.
    app.click_id("dialog-ok").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    app.click_id_with_label("dialog-ok", "Delete Files").unwrap();
    says(&mut app, "cleanup-output", "Removing loose.txt");
    assert!(!file("loose.txt").exists() && !file("junk-dir").exists());
    assert!(file("debug.log").exists() && file("a.txt").exists());
    app.click_id("dialog-cancel").unwrap();
    gone(&mut app, "cleanup-dialog");
    assert!(app.quit().unwrap());
}

#[test]
fn md_02_sparse_checkout_limits_the_files_and_disable_brings_them_back() {
    let repo = repo("sparse");
    repo.commit_file("keep/x.txt", "x\n", "Keep").unwrap();
    repo.commit_file("drop/y.txt", "y\n", "Drop").unwrap();
    let dropped = repo.path().join("drop/y.txt");
    let mut app = launch(&repo);
    choose(&mut app, "sparse", "sparse-dialog");
    app.click_id("sparse-enable").unwrap();
    app.wait_for_id("sparse-disable").unwrap();
    fill(&mut app, "sparse-rules", "keep");
    app.click_id("dialog-ok").unwrap();
    gone(&mut app, "sparse-dialog");
    assert!(!dropped.exists());
    assert!(repo.path().join("keep/x.txt").exists());
    // Opened again it shows the rule; Disable works in place, and every file is back.
    choose(&mut app, "sparse", "sparse-dialog");
    app.wait_for_id("sparse-disable").unwrap();
    app.click_id("sparse-disable").unwrap();
    app.wait_for_id("sparse-enable").unwrap();
    assert!(dropped.exists());
    app.click_id("dialog-cancel").unwrap();
    gone(&mut app, "sparse-dialog");
    assert!(app.quit().unwrap());
}

#[test]
fn md_03_bisect_starts_and_stops_from_its_dialog() {
    let repo = repo("bisect");
    repo.commit_file("b.txt", "b\n", "Second").unwrap();
    let started = repo.path().join(".git/BISECT_START");
    let mut app = launch(&repo);
    choose(&mut app, "bisect-dialog", "bisect-dialog");
    // Marks are off before a bisect.
    assert!(app.click_id("bisect-bad").unwrap_err().contains("disabled"));
    app.click_id("bisect-start").unwrap();
    app.wait_for_id("bisect-banner").unwrap();
    assert!(started.exists());
    assert!(app.has_id("bisect-dialog").unwrap());
    app.click_id("bisect-stop").unwrap();
    gone(&mut app, "bisect-dialog");
    gone(&mut app, "bisect-banner");
    assert!(!started.exists());
    assert!(app.quit().unwrap());
}

#[test]
fn md_04_reflog_lists_a_reference_and_opens_a_branch_dialog_on_a_row() {
    let repo = repo("reflog");
    repo.commit_file("b.txt", "b\n", "Second").unwrap();
    repo.git(&["branch", "reflog-probe"]).unwrap();
    let mut app = launch(&repo);
    choose(&mut app, "history.reflog", "reflog-dialog");
    says(&mut app, "reflog-row", "commit: Second");
    fill(&mut app, "reflog-ref", "reflog-probe");
    says(&mut app, "reflog-row", "Created from");
    // A reference that does not exist says so in the original's words (`execution.ts`), not as an empty list.
    fill(&mut app, "reflog-ref", "no-such-ref");
    says(&mut app, "reflog-empty", "git reflog exited with code 128");
    fill(&mut app, "reflog-ref", "HEAD");
    says(&mut app, "reflog-row", "commit: Second");
    app.right_click_id("reflog-row").unwrap();
    app.click_id("reflog-menu-branch").unwrap();
    app.wait_for_id("create-branch-dialog").unwrap();
    assert!(!app.has_id("reflog-dialog").unwrap());
    assert!(app.quit().unwrap());
}

/// The `.patch` files of `folder`, by name.
fn patches(folder: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".patch"))
        .collect();
    names.sort();
    names
}

fn process_done(app: &mut App) {
    says(app, "process-status", "Done");
    app.key("Escape", false, false, false).unwrap();
    gone(app, "process-dialog");
}

/// The whole label of the first `id` that has `text`.
fn row_with(app: &mut App, id: &str, text: &str) -> String {
    says(app, id, text);
    let nodes = app.inspect().unwrap().0;
    let found = nodes
        .iter()
        .filter(|x| x.id == id)
        .filter_map(|x| x.label.clone())
        .find(|l| l.contains(text));
    found.unwrap()
}

#[test]
fn md_05_format_patch_writes_one_file_per_chosen_commit() {
    let repo = repo("format-patch");
    repo.commit_file("b.txt", "b\n", "Add b").unwrap();
    repo.commit_file("c.txt", "c\n", "Add c file").unwrap();
    // A commit of another branch: a range of the list would not be a range of this branch (`getRevisions` without `allBranches`).
    repo.git(&["checkout", "-q", "-b", "side"]).unwrap();
    repo.commit_file("s.txt", "s\n", "Only on side").unwrap();
    repo.git(&["checkout", "-q", "main"]).unwrap();
    let mut app = launch(&repo);
    // 1. Without a commit, then without a folder, it says what is missing.
    choose(&mut app, "patch-format", "format-patch-dialog");
    let c = row_with(&mut app, "format-patch-row", "Add c file");
    let rows = app.labels_of_all("format-patch-row").unwrap();
    assert!(rows.iter().all(|row| !row.contains("Only on side")), "{rows:?}");
    app.click_id("dialog-ok").unwrap();
    says(
        &mut app,
        "dialog-error",
        "You need to select at least one revision.",
    );
    app.click_id_with_label("format-patch-row", &c).unwrap();
    app.click_id("dialog-ok").unwrap();
    says(
        &mut app,
        "dialog-error",
        "Choose the folder to save the patches in.",
    );
    // 2. Browse fills the folder; one commit is one file.
    let one = temp_dir("fp-one").unwrap();
    app.fake_pick_folder(&one).unwrap();
    app.click_id("patch-browse").unwrap();
    app.click_id("dialog-ok").unwrap();
    process_done(&mut app);
    assert_eq!(patches(&one), ["0001-Add-c-file.patch"]);
    // 3. The folder is remembered; two commits are two files.
    choose(&mut app, "patch-format", "format-patch-dialog");
    assert_eq!(
        app.label_of("format-patch-dir").unwrap(),
        Some(one.to_string_lossy().into_owned())
    );
    let two = temp_dir("fp-two").unwrap();
    fill(&mut app, "format-patch-dir", &two.to_string_lossy());
    let c = row_with(&mut app, "format-patch-row", "Add c file");
    let b = row_with(&mut app, "format-patch-row", "Add b");
    app.click_id_with_label("format-patch-row", &c).unwrap();
    app.click_id_with_label_holding("format-patch-row", &b, true, false)
        .unwrap();
    app.click_id("dialog-ok").unwrap();
    process_done(&mut app);
    assert_eq!(patches(&two), ["0001-Add-b.patch", "0002-Add-c-file.patch"]);
    assert!(app.quit().unwrap());
}

#[test]
fn md_06_apply_patch_takes_a_mail_a_folder_and_a_plain_diff() {
    // The patches of three commits, applied to a repository that has only the first commit's file.
    let source = repo("apply-source");
    source.commit_file("b.txt", "b\n", "Add b").unwrap();
    source.commit_file("c.txt", "c\n", "Add c file").unwrap();
    source.commit_file("d.txt", "d\n", "Add d").unwrap();
    let folder = temp_dir("apply").unwrap();
    let out = folder.to_string_lossy().into_owned();
    source
        .git(&["format-patch", "-o", &out, "HEAD~3..HEAD~1"])
        .unwrap();
    let plain = folder.join("d.txt-plain");
    std::fs::write(&plain, source.git(&["diff", "HEAD~1", "HEAD"]).unwrap() + "\n").unwrap();
    let repo = repo("apply-target");
    let subject = |repo: &TempRepo| repo.git(&["log", "-1", "--format=%s"]).unwrap().trim().to_owned();
    let mut app = launch(&repo);
    choose(&mut app, "patch-apply", "apply-patch-dialog");
    app.click_id("dialog-ok").unwrap();
    says(&mut app, "dialog-error", "Choose a patch file or directory.");
    // 1. A folder: every patch in it, in name order, as commits.
    app.click_id("patch-mode-directory").unwrap();
    fill(&mut app, "patch-path", &out);
    app.click_id("dialog-ok").unwrap();
    process_done(&mut app);
    assert_eq!(subject(&repo), "Add c file");
    assert!(repo.path().join("b.txt").exists());
    // 2. A plain diff changes the files and commits nothing.
    app.click_id("patch-mode-file").unwrap();
    fill(&mut app, "patch-path", &plain.to_string_lossy());
    app.click_id("dialog-ok").unwrap();
    process_done(&mut app);
    assert_eq!(subject(&repo), "Add c file");
    assert_eq!(std::fs::read_to_string(repo.path().join("d.txt")).unwrap(), "d\n");
    // 3. A file that is not there says why.
    fill(&mut app, "patch-path", "/no/such.patch");
    app.click_id("dialog-ok").unwrap();
    says(&mut app, "dialog-error", "No such file");
    assert!(app.quit().unwrap());
}

#[test]
fn md_07_view_patch_lists_the_files_and_changes_nothing() {
    let repo = repo("view-patch");
    repo.commit_file("a.txt", "a2\n", "Change a").unwrap();
    repo.commit_file("c.txt", "c line\n", "Add c file").unwrap();
    let file = temp_dir("view").unwrap().join("both.patch");
    let text = repo
        .git(&["format-patch", "-k", "--stdout", "HEAD~2..HEAD"])
        .unwrap();
    std::fs::write(&file, text + "\n").unwrap();
    let mut app = launch(&repo);
    choose(&mut app, "patch-view", "view-patch-dialog");
    fill(&mut app, "view-patch-path", &file.to_string_lossy());
    app.click_id("dialog-ok").unwrap();
    says(&mut app, "view-patch-file", "a.txt (Modified)");
    says(&mut app, "view-patch-text", "+a2");
    app.click_id_with_label("view-patch-file", "c.txt (Added)")
        .unwrap();
    says(&mut app, "view-patch-text", "+c line");
    assert_eq!(repo.git(&["status", "--porcelain"]).unwrap().trim(), "");
    app.click_id("dialog-cancel").unwrap();
    gone(&mut app, "view-patch-dialog");
    assert!(app.quit().unwrap());
}

#[test]
fn md_08_lost_commits_are_listed_looked_at_recovered_and_removed() {
    let repo = repo("lost");
    repo.git(&["checkout", "-q", "-b", "temp-lost"]).unwrap();
    repo.commit_file("lost.txt", "lost\n", "The lost commit").unwrap();
    let lost = repo.git(&["rev-parse", "HEAD"]).unwrap().trim().to_owned();
    let expire = |repo: &TempRepo| {
        repo.git(&["reflog", "expire", "--expire=now", "--all"]).unwrap();
    };
    repo.git(&["checkout", "-q", "-"]).unwrap();
    repo.git(&["branch", "-q", "-D", "temp-lost"]).unwrap();
    expire(&repo);
    let branch = format!("recovered-{}", &lost[..8]);
    let mut app = launch(&repo);
    // 1. Listed with its subject and hash; a double click shows the object.
    choose(&mut app, "verify", "verify-dialog");
    let row = row_with(&mut app, "verify-row", "The lost commit");
    assert!(row.starts_with("commit") && row.contains(&lost[..8]), "{row}");
    app.call("ui.dblClickId", json!({ "id": "verify-row", "label": row }))
        .unwrap();
    says(&mut app, "verify-preview", "The lost commit");
    // 2. Recovered as a branch on that very commit.
    app.click_id_with_label("verify-check", &format!("Select {lost}"))
        .unwrap();
    app.click_id("verify-recover-branch").unwrap();
    app.wait_idle().unwrap();
    assert_eq!(repo.git(&["rev-parse", &branch]).unwrap().trim(), lost);
    app.click_id("dialog-ok").unwrap();
    gone(&mut app, "verify-dialog");
    // 3. Lost again: Remove asks; No keeps the object, Yes deletes it.
    repo.git(&["branch", "-q", "-D", &branch]).unwrap();
    expire(&repo);
    choose(&mut app, "verify", "verify-dialog");
    says(&mut app, "verify-row", "The lost commit");
    app.click_id("verify-remove").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    app.key("Escape", false, false, false).unwrap();
    gone(&mut app, "confirm-dialog");
    assert!(repo.git(&["cat-file", "-e", &lost]).is_ok());
    app.click_id("verify-remove").unwrap();
    app.click_id_with_label("dialog-ok", "Remove Objects").unwrap();
    says(&mut app, "verify-status", "0 object(s)");
    assert!(repo.git(&["cat-file", "-e", &lost]).is_err());
    assert!(app.quit().unwrap());
}
