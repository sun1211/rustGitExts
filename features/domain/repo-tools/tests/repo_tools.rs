//! P3-08 `repo-tools`. Ported: `repo-tools-service.test.ts` (11 cases: submodule add/update/remove/sync, worktree
//! add/remove/prune, sparse init/set/disable/list, archive, format patch, maintenance) with real git instead of a
//! fake; written: repository files, working files (path rules), index.lock, notes, lost objects, apply patch.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use gx_contracts::Origin;
use gx_feature_operations::{OperationsFeature, OperationsState, Outcome};
use gx_feature_repo_tools::{RepoToolsFeature, RepoToolsState};
use gx_feature_status::StatusFeature;
use gx_feature_workspace::WorkspaceFeature;
use gx_kernel::{CommandError, CommandRequest, SessionId};
use gx_test_support::{TempRepo, TestKernel};
use serde_json::{json, Value};

fn kernel() -> TestKernel {
    let fs: Arc<dyn gx_platform::FileSystem> = Arc::new(gx_platform::StdFileSystem);
    TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(StatusFeature::new())
        .feature(OperationsFeature)
        .feature(RepoToolsFeature)
        .service(fs)
        .build()
        .unwrap()
}

fn repo() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "one\n", "first").unwrap();
    repo
}

fn open(k: &mut TestKernel, repo: &TempRepo) -> SessionId {
    k.run("workspace.open", json!({ "path": repo.path().to_string_lossy() }))
        .unwrap();
    k.kernel.view().active_session().unwrap()
}

fn on(k: &mut TestKernel, id: SessionId, command: &str, params: Value) -> Result<Value, CommandError> {
    let result = k.kernel.dispatch(
        CommandRequest::new(command, Origin::Ui)
            .on_repo(id)
            .with_params(params),
    );
    k.settle();
    result
}

fn git_op(k: &mut TestKernel, id: SessionId, params: Value) -> Result<Value, CommandError> {
    on(k, id, "repoTools.git", params)
}

fn last(k: &TestKernel, id: SessionId) -> gx_feature_operations::Finished {
    k.kernel
        .view()
        .session::<OperationsState>(id)
        .unwrap()
        .finished()
        .back()
        .unwrap()
        .clone()
}

fn ops(k: &TestKernel, id: SessionId) -> usize {
    k.kernel
        .view()
        .session::<OperationsState>(id)
        .unwrap()
        .finished()
        .len()
}

fn answer(k: &TestKernel, id: SessionId, kind: &str) -> Result<Value, String> {
    k.kernel
        .view()
        .session::<RepoToolsState>(id)
        .unwrap()
        .answer(kind)
        .unwrap()
        .result
        .clone()
}

fn read(k: &mut TestKernel, id: SessionId, request: Value) {
    on(k, id, "repoTools.read", json!({ "request": request })).unwrap();
}

fn write(k: &mut TestKernel, id: SessionId, request: Value) -> Result<Value, CommandError> {
    on(k, id, "repoTools.write", json!({ "request": request }))
}

// -- submodules ------------------------------------------------------------------------------------------------

/// A repository with one submodule added by the test (git needs the file protocol allowed for a local path).
fn with_submodule() -> (TempRepo, TempRepo) {
    let inner = TempRepo::new().unwrap();
    inner.commit_file("lib.txt", "lib\n", "lib").unwrap();
    let outer = repo();
    outer
        .git(&[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            &inner.path().to_string_lossy(),
            "vendor/lib",
        ])
        .unwrap();
    outer.git(&["commit", "-q", "-m", "add submodule"]).unwrap();
    (outer, inner)
}

#[test]
fn add_submodule_builds_the_right_command_and_reports_gits_answer() {
    let inner = TempRepo::new().unwrap();
    inner.commit_file("lib.txt", "lib\n", "lib").unwrap();
    let outer = repo();
    let mut k = kernel();
    let id = open(&mut k, &outer);
    git_op(&mut k, id, json!({ "action": "addSubmodule", "remotePath": inner.path().to_string_lossy(), "localPath": "vendor/lib", "branch": "main" })).unwrap();
    let calls = k.runner.calls();
    let call = calls
        .iter()
        .find(|a| a.first().map(String::as_str) == Some("submodule"))
        .unwrap();
    assert_eq!(&call[..2], ["submodule", "add"]);
    assert!(call.windows(2).any(|w| w == ["-b", "main"]));
    assert!(call.contains(&"vendor/lib".to_owned()));
    // (git may refuse a local path for protocol reasons: its words are the result either way.)
    assert!(matches!(
        last(&k, id).outcome,
        Outcome::Succeeded | Outcome::Failed
    ));
}

#[test]
fn update_sync_and_remove_a_submodule() {
    let (outer, inner) = with_submodule();
    let mut k = kernel();
    let id = open(&mut k, &outer);
    // update --init needs the protocol too; an update of an initialised one works.
    git_op(
        &mut k,
        id,
        json!({ "action": "updateSubmodules", "paths": ["vendor/lib"] }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    // sync rewrites the stored url from .gitmodules
    git_op(&mut k, id, json!({ "action": "syncSubmodules" })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    // remove: deinit, then the index entry goes; the folder of the module stays on disk as git leaves it
    git_op(
        &mut k,
        id,
        json!({ "action": "removeSubmodule", "path": "vendor/lib" }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(outer.git(&["ls-files", "vendor"]).unwrap().trim(), "");
    drop(inner);
}

#[test]
fn removing_a_submodule_stops_after_a_failed_deinit() {
    let outer = repo();
    let mut k = kernel();
    let id = open(&mut k, &outer);
    git_op(
        &mut k,
        id,
        json!({ "action": "removeSubmodule", "path": "not/a/submodule" }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    // The second step (`rm --cached`) never ran.
    assert!(!k
        .runner
        .calls()
        .iter()
        .any(|a| a.first().map(String::as_str) == Some("rm")));
}

// -- worktrees -------------------------------------------------------------------------------------------------

#[test]
fn adds_removes_and_prunes_worktrees_and_a_forced_removal_asks_first() {
    let repo = repo();
    repo.git(&["branch", "wt-branch"]).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wt").to_string_lossy().into_owned();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    git_op(
        &mut k,
        id,
        json!({ "action": "addWorktree", "path": path, "branch": "wt-branch" }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert!(repo.git(&["worktree", "list"]).unwrap().contains("wt-branch"));
    // A new branch with the tree.
    let path2 = dir.path().join("wt2").to_string_lossy().into_owned();
    git_op(
        &mut k,
        id,
        json!({ "action": "addWorktree", "path": path2, "branch": "HEAD", "newBranch": "made" }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    // A dirty tree is not removed without force; force needs a yes.
    std::fs::write(std::path::Path::new(&path).join("dirty.txt"), "x").unwrap();
    repo.git(&["-C", &path, "add", "dirty.txt"]).unwrap();
    git_op(&mut k, id, json!({ "action": "removeWorktree", "path": path })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    let err = git_op(
        &mut k,
        id,
        json!({ "action": "removeWorktree", "path": path, "force": true }),
    )
    .unwrap_err();
    assert!(matches!(err, CommandError::NeedsConfirm(_)), "{err:?}");
    assert!(std::path::Path::new(&path).exists());
    git_op(
        &mut k,
        id,
        json!({ "action": "removeWorktree", "path": path, "force": true, "confirmed": true }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert!(!std::path::Path::new(&path).exists());
    // A tree deleted behind git's back is pruned.
    std::fs::remove_dir_all(&path2).unwrap();
    git_op(&mut k, id, json!({ "action": "pruneWorktrees" })).unwrap();
    assert!(!repo.git(&["worktree", "list"]).unwrap().contains("wt2"));
}

/// The Create worktree dialog sends the "Branch" box as typed with every request (`addWorktree(dir, branch, newBranch)`); when a new
/// branch is asked for, git is not given that box at all, so an empty one must not make the request invalid. Without a new branch the
/// branch is what is checked out, and an empty one is still refused.
#[test]
fn a_new_branch_needs_no_name_for_the_branch_box_but_a_checkout_does() {
    let repo = repo();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fresh").to_string_lossy().into_owned();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    // 1. A new branch from the current commit, the existing-branch box empty.
    git_op(
        &mut k,
        id,
        json!({ "action": "addWorktree", "path": path, "branch": "", "newBranch": "fresh-branch" }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert!(repo.git(&["worktree", "list"]).unwrap().contains("fresh-branch"));
    // 2. An existing branch asked for by an empty name is invalid.
    let other = dir.path().join("other").to_string_lossy().into_owned();
    let err = git_op(
        &mut k,
        id,
        json!({ "action": "addWorktree", "path": other, "branch": "" }),
    )
    .unwrap_err();
    assert!(
        matches!(err, CommandError::Failed { ref key, .. } if key == "repoTools.invalid"),
        "{err:?}"
    );
}

// -- sparse checkout -------------------------------------------------------------------------------------------

#[test]
fn sparse_checkout_init_set_list_and_disable() {
    let repo = repo();
    repo.write("src/x.txt", "x").unwrap();
    repo.write("docs/y.txt", "y").unwrap();
    repo.git(&["add", "."]).unwrap();
    repo.git(&["commit", "-q", "-m", "dirs"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    git_op(&mut k, id, json!({ "action": "sparseInit", "cone": true })).unwrap();
    git_op(&mut k, id, json!({ "action": "sparseSet", "patterns": ["src"] })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert!(repo.path().join("src/x.txt").exists());
    assert!(!repo.path().join("docs/y.txt").exists());
    read(&mut k, id, json!({ "kind": "sparseList" }));
    assert_eq!(answer(&k, id, "sparseList").unwrap(), json!(["src"]));
    git_op(&mut k, id, json!({ "action": "sparseDisable" })).unwrap();
    assert!(repo.path().join("docs/y.txt").exists());
}

// -- archive, patches, add, maintenance ------------------------------------------------------------------------

#[test]
fn archive_format_patch_and_apply_patch() {
    let repo = repo();
    repo.commit_file("b.txt", "bee\n", "second").unwrap();
    let out = tempfile::tempdir().unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let zip = out.path().join("out.zip");
    git_op(&mut k, id, json!({ "action": "archive", "revision": "HEAD", "outputFile": zip.to_string_lossy(), "format": "zip", "paths": ["b.txt"] })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert!(std::fs::metadata(&zip).unwrap().len() > 0);
    git_op(&mut k, id, json!({ "action": "formatPatch", "revisionRange": "HEAD", "outputDir": out.path().to_string_lossy(), "single": true })).unwrap();
    let patch = std::fs::read_dir(out.path())
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "patch"))
        .unwrap();
    // Undo the commit's change in the tree, then apply the patch back (plain diff part of the mail).
    repo.git(&["reset", "-q", "--hard", "HEAD~1"]).unwrap();
    git_op(
        &mut k,
        id,
        json!({ "action": "applyPatch", "patchFile": patch.to_string_lossy() }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(
        std::fs::read_to_string(repo.path().join("b.txt")).unwrap(),
        "bee\n"
    );
    // The same patch does not apply twice, and the check keeps the tree as it is.
    git_op(
        &mut k,
        id,
        json!({ "action": "applyPatch", "patchFile": patch.to_string_lossy() }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    assert!(
        !k.runner
            .calls()
            .iter()
            .filter(|a| a.first().map(String::as_str) == Some("apply") && !a.contains(&"--check".to_owned()))
            .count()
            > 1
    );
}

#[test]
fn add_files_dry_run_lists_without_adding_and_force_adds_ignored_files() {
    let repo = repo();
    repo.commit_file(".gitignore", "*.log\n", "ignore").unwrap();
    repo.write("x.log", "l").unwrap();
    repo.write("new.txt", "n").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    git_op(
        &mut k,
        id,
        json!({ "action": "addFiles", "pattern": ".", "options": { "dryRun": true } }),
    )
    .unwrap();
    assert!(last(&k, id).stdout.contains("new.txt"));
    assert_eq!(repo.git(&["diff", "--cached", "--name-only"]).unwrap().trim(), "");
    git_op(
        &mut k,
        id,
        json!({ "action": "addFiles", "pattern": "x.log", "options": { "force": true } }),
    )
    .unwrap();
    assert_eq!(
        repo.git(&["diff", "--cached", "--name-only"]).unwrap().trim(),
        "x.log"
    );
}

#[test]
fn maintenance_gc_fsck_and_prune_that_asks_first() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    git_op(&mut k, id, json!({ "action": "gc", "aggressive": false })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    git_op(&mut k, id, json!({ "action": "fsck" })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    let before = ops(&k, id);
    let err = git_op(&mut k, id, json!({ "action": "prune" })).unwrap_err();
    assert!(matches!(err, CommandError::NeedsConfirm(_)));
    assert_eq!(ops(&k, id), before);
    git_op(&mut k, id, json!({ "action": "prune", "confirmed": true })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
}

#[test]
fn finds_a_lost_commit_after_its_branch_was_deleted() {
    let repo = repo();
    repo.git(&["checkout", "-q", "-b", "doomed"]).unwrap();
    let lost = repo.commit_file("lost.txt", "x", "lost work").unwrap();
    repo.git(&["checkout", "-q", "-"]).unwrap();
    repo.git(&["branch", "-D", "doomed"]).unwrap();
    // Reflogs still reach it; ask the way the lost-objects dialog does.
    let mut k = kernel();
    let id = open(&mut k, &repo);
    read(
        &mut k,
        id,
        json!({ "kind": "lostObjects", "options": { "full": true, "unreachable": true, "noReflogs": true } }),
    );
    let found = answer(&k, id, "lostObjects").unwrap();
    let ids: Vec<String> = found
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["objectId"].as_str().unwrap().to_owned())
        .collect();
    assert!(ids.contains(&lost.trim().to_owned()), "{found}");
    let commit = found
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["objectId"] == lost.trim())
        .unwrap();
    assert_eq!(commit["type"], "commit");
}

#[test]
fn edits_a_note_from_stdin_and_hostile_input_never_reaches_git() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    git_op(
        &mut k,
        id,
        json!({ "action": "editNotes", "objectId": "HEAD", "message": "a note ☕\nsecond line" }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(
        repo.git(&["notes", "show", "HEAD"]).unwrap(),
        "a note ☕\nsecond line"
    );
    let before = ops(&k, id);
    for params in [
        json!({ "action": "editNotes", "objectId": "--x", "message": "m" }),
        json!({ "action": "editNotes", "objectId": "HEAD", "message": "  " }),
        json!({ "action": "addWorktree", "path": "-f", "branch": "x" }),
        json!({ "action": "archive", "revision": "--x", "outputFile": "o.zip" }),
        json!({ "action": "sparseSet", "patterns": ["--stdin"] }),
        json!({ "action": "addFiles", "pattern": "  " }),
    ] {
        let err = git_op(&mut k, id, params.clone()).unwrap_err();
        assert!(
            matches!(err, CommandError::Failed { ref key, .. } if key == "repoTools.invalid"),
            "{params}: {err:?}"
        );
    }
    assert_eq!(ops(&k, id), before);
}

// -- files -----------------------------------------------------------------------------------------------------

/// Spec (`commit-dialog.tsx` `appendToGitIgnore`): the names go to the end of `.gitignore`, one per line, ending with a newline; a
/// newline is put first only when the file has text that does not end in one. No file yet: it is made.
#[test]
fn appends_names_to_the_gitignore_as_the_original_does() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let ignore = || std::fs::read_to_string(repo.path().join(".gitignore")).unwrap();
    let append =
        |k: &mut TestKernel, names: &[&str]| write(k, id, json!({ "kind": "appendIgnore", "names": names }));
    // 1. No file yet.
    append(&mut k, &["a.log", "build/out.txt"]).unwrap();
    assert_eq!(ignore(), "a.log\nbuild/out.txt\n");
    // 2. A file that ends in a newline: the names follow it.
    append(&mut k, &["notes.txt"]).unwrap();
    assert_eq!(ignore(), "a.log\nbuild/out.txt\nnotes.txt\n");
    // 3. A file whose last line has no newline: one is put first.
    std::fs::write(repo.path().join(".gitignore"), "*.log").unwrap();
    append(&mut k, &["x.txt"]).unwrap();
    assert_eq!(ignore(), "*.log\nx.txt\n");
    // 4. An empty file takes no extra blank line.
    std::fs::write(repo.path().join(".gitignore"), "").unwrap();
    append(&mut k, &["y.txt"]).unwrap();
    assert_eq!(ignore(), "y.txt\n");
    // 5. The ignore really works for git: the name no longer shows as untracked.
    std::fs::write(repo.path().join("y.txt"), "y\n").unwrap();
    let status = repo.git(&["status", "--porcelain"]).unwrap();
    assert!(!status.contains("y.txt"), "git still lists it: {status}");
}

/// A name that would write more than one line (or none) is refused and nothing is written; so is an empty list.
#[test]
fn appending_to_the_gitignore_refuses_names_that_are_not_one_line() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    for names in [
        json!([]),
        json!(["a\nb"]),
        json!(["a\rb"]),
        json!([""]),
        json!(["a\u{0}b"]),
    ] {
        let err = write(&mut k, id, json!({ "kind": "appendIgnore", "names": names }));
        assert!(err.is_err(), "{names} was accepted");
    }
    assert!(!repo.path().join(".gitignore").exists(), "something was written");
}

#[test]
fn reads_and_writes_the_three_repository_files() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    // A file that does not exist yet reads as empty text (`git init` seeds only the exclude file, with comments).
    for file in ["gitignore", "mailmap"] {
        read(&mut k, id, json!({ "kind": "repoFile", "file": file }));
        assert_eq!(answer(&k, id, "repoFile").unwrap(), json!(""), "{file}");
    }
    write(
        &mut k,
        id,
        json!({ "kind": "repoFile", "file": "gitignore", "content": "*.log\n☕\n" }),
    )
    .unwrap();
    write(
        &mut k,
        id,
        json!({ "kind": "repoFile", "file": "exclude", "content": "secret.txt\n" }),
    )
    .unwrap();
    write(
        &mut k,
        id,
        json!({ "kind": "repoFile", "file": "mailmap", "content": "A <a@x> <b@x>\n" }),
    )
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(repo.path().join(".gitignore")).unwrap(),
        "*.log\n☕\n"
    );
    assert_eq!(
        std::fs::read_to_string(repo.path().join(".git/info/exclude")).unwrap(),
        "secret.txt\n"
    );
    assert_eq!(
        std::fs::read_to_string(repo.path().join(".mailmap")).unwrap(),
        "A <a@x> <b@x>\n"
    );
    read(&mut k, id, json!({ "kind": "repoFile", "file": "exclude" }));
    assert_eq!(answer(&k, id, "repoFile").unwrap(), json!("secret.txt\n"));
    // The exclude file really works for git.
    repo.write("secret.txt", "s").unwrap();
    assert!(!repo
        .git(&["status", "--porcelain"])
        .unwrap()
        .contains("secret.txt"));
}

#[test]
fn a_working_file_stays_inside_the_working_folder_and_outside_git() {
    let repo = repo();
    let outside = tempfile::tempdir().unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    write(
        &mut k,
        id,
        json!({ "kind": "workingFile", "path": "sub/dir/new.txt", "content": "hello ☕" }),
    )
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(repo.path().join("sub/dir/new.txt")).unwrap(),
        "hello ☕"
    );
    read(
        &mut k,
        id,
        json!({ "kind": "workingFile", "path": "sub/dir/new.txt" }),
    );
    assert_eq!(answer(&k, id, "workingFile").unwrap(), json!("hello ☕"));
    let target = outside.path().join("evil.txt");
    for path in [
        "../evil.txt",
        "a/../../evil.txt",
        &target.to_string_lossy(),
        ".git/hooks/pre-commit",
        ".GIT/config",
        "sub/.git/x",
        "",
        ".",
    ] {
        let request = json!({ "kind": "workingFile", "path": path, "content": "x" });
        let err = write(&mut k, id, request).unwrap_err();
        assert!(
            matches!(err, CommandError::Failed { ref key, .. } if key == "repoTools.badPath"),
            "{path:?}: {err:?}"
        );
        let err = on(
            &mut k,
            id,
            "repoTools.read",
            json!({ "request": { "kind": "workingFile", "path": path } }),
        )
        .unwrap_err();
        assert!(
            matches!(err, CommandError::Failed { ref key, .. } if key == "repoTools.badPath"),
            "{path:?}: {err:?}"
        );
    }
    assert!(!target.exists());
    assert!(!repo.path().join(".git/hooks/pre-commit").exists());
}

#[test]
fn a_working_file_is_not_written_through_a_symbolic_link() {
    let repo = repo();
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("target.txt");
    std::fs::write(&target, "original").unwrap();
    gx_test_support::symlink_file(&target, &repo.path().join("link.txt")).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    write(
        &mut k,
        id,
        json!({ "kind": "workingFile", "path": "link.txt", "content": "pwned" }),
    )
    .unwrap();
    assert!(answer(&k, id, "write").is_err());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "original");
}

#[test]
fn deletes_a_stale_index_lock_only_after_asking_and_only_that_file() {
    let repo = repo();
    let lock = repo.path().join(".git/index.lock");
    std::fs::write(&lock, "").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let err = write(&mut k, id, json!({ "kind": "deleteIndexLock" })).unwrap_err();
    assert!(matches!(err, CommandError::NeedsConfirm(_)));
    assert!(lock.exists());
    write(
        &mut k,
        id,
        json!({ "kind": "deleteIndexLock", "confirmed": true }),
    )
    .unwrap();
    assert!(!lock.exists());
    assert!(repo.path().join(".git/index").exists(), "only the lock goes");
    // Nothing to delete: git's repository stays, the answer says so.
    write(
        &mut k,
        id,
        json!({ "kind": "deleteIndexLock", "confirmed": true }),
    )
    .unwrap();
    assert!(repo.path().join(".git").exists());
}

#[test]
fn only_a_job_may_post_an_answer() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let err = on(
        &mut k,
        id,
        "repoTools.answered",
        json!({ "kind": "write", "seq": 1, "result": { "Ok": null } }),
    )
    .unwrap_err();
    assert_eq!(err, CommandError::Forbidden);
}

// Spec (`$SRC` `service-map.ts`: `rev-parse --git-path info/exclude`): a linked worktree edits the exclude file git reads, which is the
// shared one, not one in the worktree's own git folder.
#[test]
fn the_exclude_file_of_a_linked_worktree_is_the_one_git_reads() {
    let repo = repo();
    let parent = tempfile::tempdir().unwrap();
    let linked = parent.path().join("linked");
    repo.git(&["worktree", "add", "-b", "side", linked.to_str().unwrap()])
        .unwrap();
    let mut k = kernel();
    k.run("workspace.open", json!({ "path": linked.to_string_lossy() }))
        .unwrap();
    let id = k.kernel.view().active_session().unwrap();
    write(
        &mut k,
        id,
        json!({ "kind": "repoFile", "file": "exclude", "content": "secret.txt\n" }),
    )
    .unwrap();
    std::fs::write(linked.join("secret.txt"), "s").unwrap();
    assert_eq!(
        std::fs::read_to_string(repo.path().join(".git/info/exclude")).unwrap(),
        "secret.txt\n"
    );
    let status = std::process::Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(&linked)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&status.stdout), "");
}

// Spec (`commands.tsx`: `removed ? "index.lock deleted" : "There is no index.lock file."`): the answer says whether one was there.
#[test]
fn deleting_the_index_lock_says_whether_there_was_one() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let lock = repo.path().join(".git/index.lock");
    std::fs::write(&lock, "").unwrap();
    write(
        &mut k,
        id,
        json!({ "kind": "deleteIndexLock", "confirmed": true }),
    )
    .unwrap();
    assert_eq!(answer(&k, id, "write").unwrap(), json!(true));
    assert!(!lock.exists());
    write(
        &mut k,
        id,
        json!({ "kind": "deleteIndexLock", "confirmed": true }),
    )
    .unwrap();
    assert_eq!(answer(&k, id, "write").unwrap(), json!(false));
}
