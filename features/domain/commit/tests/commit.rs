//! P3-07 `commit` and staging. Ported: `commit-service.test.ts` (5: refuse during conflicts, refuse empty message,
//! allow it when permitted, commit with a clean state, commit once conflicts are resolved) and
//! `staging-service.test.ts` (5: stage, unstage, check-before-apply for lines, discard lines); written on real
//! git: unicode and dash-leading names, amend/sign-off/author/no-verify, fixup, flags, confirmations.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_contracts::Origin;
use gx_feature_commit::{CommitFeature, CommitState};
use gx_feature_operations::{OperationsFeature, OperationsState, Outcome};
use gx_feature_status::StatusFeature;
use gx_feature_workspace::WorkspaceFeature;
use gx_kernel::{CommandError, CommandRequest, SessionId};
use gx_test_support::{TempRepo, TestKernel};
use serde_json::{json, Value};

fn kernel() -> TestKernel {
    TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(StatusFeature::new())
        .feature(OperationsFeature)
        .feature(CommitFeature)
        .build()
        .unwrap()
}

fn repo() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "one\ntwo\nthree\nfour\nfive\nsix\n", "first")
        .unwrap();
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

fn finished_count(k: &TestKernel, id: SessionId) -> usize {
    k.kernel
        .view()
        .session::<OperationsState>(id)
        .unwrap()
        .finished()
        .len()
}

fn subject(repo: &TempRepo) -> String {
    repo.git(&["log", "-1", "--format=%B"])
        .unwrap()
        .trim_end()
        .to_owned()
}

fn count(repo: &TempRepo) -> usize {
    repo.git(&["rev-list", "--count", "HEAD"])
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

// -- commit ----------------------------------------------------------------------------------------------------

#[test]
fn commits_the_staged_changes_with_a_multi_line_unicode_message() {
    let repo = repo();
    repo.write("b.txt", "x").unwrap();
    repo.git(&["add", "b.txt"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "commit.create",
        json!({ "message": "Fix: café ☕\n\nBody line with \"quotes\" and $HOME" }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(
        subject(&repo),
        "Fix: café ☕\n\nBody line with \"quotes\" and $HOME"
    );
}

#[test]
fn refuses_an_empty_message_before_anything_starts() {
    let repo = repo();
    repo.write("b.txt", "x").unwrap();
    repo.git(&["add", "b.txt"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    for message in ["", "   \n\t"] {
        let err = on(&mut k, id, "commit.create", json!({ "message": message })).unwrap_err();
        assert!(
            matches!(err, CommandError::Failed { ref key, .. } if key == "commit.emptyMessage"),
            "{err:?}"
        );
    }
    assert_eq!(finished_count(&k, id), 0);
    assert_eq!(count(&repo), 1);
}

#[test]
fn an_empty_message_the_caller_allows_still_goes_to_git() {
    let repo = repo();
    repo.write("b.txt", "x").unwrap();
    repo.git(&["add", "b.txt"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "commit.create",
        json!({ "message": "", "allowEmptyMessage": true }),
    )
    .unwrap();
    // The operation ran (git has the last word: it aborts a commit with no message).
    assert_eq!(finished_count(&k, id), 1);
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    assert_eq!(count(&repo), 1);
}

#[test]
fn refuses_to_commit_while_conflicts_are_unresolved_and_allows_it_once_resolved() {
    let repo = repo();
    repo.git(&["checkout", "-q", "-b", "side"]).unwrap();
    repo.commit_file("a.txt", "side\n", "side").unwrap();
    repo.git(&["checkout", "-q", "-"]).unwrap();
    repo.commit_file("a.txt", "main\n", "main").unwrap();
    assert!(repo.git(&["merge", "side"]).is_err());
    let before = count(&repo);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "commit.create", json!({ "message": "merge" })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Blocked);
    assert_eq!(count(&repo), before);
    // Resolved (file added): the merge commit may be made.
    repo.write("a.txt", "both\n").unwrap();
    repo.git(&["add", "a.txt"]).unwrap();
    on(&mut k, id, "commit.create", json!({ "message": "merge side" })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(subject(&repo), "merge side");
}

#[test]
fn amend_sign_off_and_author_reach_git() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "commit.create",
        json!({ "message": "reworded", "amend": true, "signOff": true, "author": "Ann <ann@example.org>" }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(count(&repo), 1);
    assert!(subject(&repo).starts_with("reworded"));
    assert!(subject(&repo).contains("Signed-off-by: "));
    assert_eq!(
        repo.git(&["log", "-1", "--format=%an <%ae>"]).unwrap().trim(),
        "Ann <ann@example.org>"
    );
}

#[test]
fn hooks_run_by_default_and_no_verify_only_by_choice() {
    let repo = repo();
    let hook = repo.path().join(".git/hooks/pre-commit");
    gx_test_support::write_program(&hook, "#!/bin/sh\necho refused >&2\nexit 1\n");
    repo.write("b.txt", "x").unwrap();
    repo.git(&["add", "b.txt"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "commit.create", json!({ "message": "m" })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    assert!(last(&k, id).stderr.contains("refused"));
    assert_eq!(count(&repo), 1);
    on(
        &mut k,
        id,
        "commit.create",
        json!({ "message": "m", "noVerify": true }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(count(&repo), 2);
}

#[test]
fn fixup_makes_a_fixup_commit_and_refuses_a_revision_that_looks_like_an_option() {
    let repo = repo();
    repo.write("a.txt", "changed\n").unwrap();
    repo.git(&["add", "a.txt"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "commit.fixup",
        json!({ "revision": "HEAD", "kind": "fixup" }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(subject(&repo), "fixup! first");
    for bad in ["", "--amend"] {
        let err = on(
            &mut k,
            id,
            "commit.fixup",
            json!({ "revision": bad, "kind": "fixup" }),
        )
        .unwrap_err();
        assert!(
            matches!(err, CommandError::Failed { ref key, .. } if key == "commit.badRevision"),
            "{err:?}"
        );
    }
    assert_eq!(finished_count(&k, id), 1);
}

#[test]
fn only_a_person_or_a_feature_may_commit() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    for origin in [Origin::Timer, Origin::Watch, Origin::Job] {
        let err = k
            .kernel
            .dispatch(
                CommandRequest::new("commit.create", origin)
                    .on_repo(id)
                    .with_params(json!({ "message": "x" })),
            )
            .unwrap_err();
        assert_eq!(err, CommandError::Forbidden);
    }
}

// -- staging ---------------------------------------------------------------------------------------------------

fn status(repo: &TempRepo) -> String {
    repo.git(&["status", "--porcelain", "-z"]).unwrap()
}

#[test]
fn stages_and_unstages_files_including_odd_names() {
    let repo = repo();
    let names = ["ünï cödé.txt", "with space.txt", "-dash.txt"];
    for n in names {
        repo.write(n, "x").unwrap();
    }
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "commit.stageFiles", json!({ "paths": names })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    let staged = repo.git(&["diff", "--cached", "--name-only", "-z"]).unwrap();
    assert_eq!(
        staged.split('\0').filter(|s| !s.is_empty()).count(),
        3,
        "{staged:?}"
    );
    on(
        &mut k,
        id,
        "commit.unstageFiles",
        json!({ "paths": ["-dash.txt"] }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(
        repo.git(&["diff", "--cached", "--name-only", "-z"])
            .unwrap()
            .split('\0')
            .filter(|s| !s.is_empty())
            .count(),
        2
    );
    // No paths, or an empty one, never reaches git.
    for paths in [json!([]), json!([""])] {
        let err = on(&mut k, id, "commit.stageFiles", json!({ "paths": paths })).unwrap_err();
        assert!(matches!(err, CommandError::Failed { ref key, .. } if key == "commit.badPaths"));
    }
}

#[test]
fn discarding_changes_asks_first_and_then_restores_the_file() {
    let repo = repo();
    repo.write("a.txt", "mine\n").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let err = on(&mut k, id, "commit.discardChanges", json!({ "paths": ["a.txt"] })).unwrap_err();
    assert!(matches!(err, CommandError::NeedsConfirm(_)), "{err:?}");
    assert_eq!(
        std::fs::read_to_string(repo.path().join("a.txt")).unwrap(),
        "mine\n"
    );
    on(
        &mut k,
        id,
        "commit.discardChanges",
        json!({ "paths": ["a.txt"], "confirmed": true }),
    )
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(repo.path().join("a.txt")).unwrap(),
        "one\ntwo\nthree\nfour\nfive\nsix\n"
    );
}

#[test]
fn assume_unchanged_skip_worktree_and_stop_tracking() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "commit.assumeUnchanged",
        json!({ "paths": ["a.txt"], "value": true }),
    )
    .unwrap();
    assert!(repo.git(&["ls-files", "-v"]).unwrap().starts_with("h a.txt"));
    on(
        &mut k,
        id,
        "commit.assumeUnchanged",
        json!({ "paths": ["a.txt"], "value": false }),
    )
    .unwrap();
    assert!(repo.git(&["ls-files", "-v"]).unwrap().starts_with("H a.txt"));
    on(
        &mut k,
        id,
        "commit.skipWorktree",
        json!({ "paths": ["a.txt"], "value": true }),
    )
    .unwrap();
    assert!(repo.git(&["ls-files", "-v"]).unwrap().starts_with("S a.txt"));
    on(
        &mut k,
        id,
        "commit.skipWorktree",
        json!({ "paths": ["a.txt"], "value": false }),
    )
    .unwrap();
    on(&mut k, id, "commit.stopTracking", json!({ "path": "a.txt" })).unwrap();
    assert_eq!(repo.git(&["ls-files"]).unwrap().trim(), "");
    assert!(repo.path().join("a.txt").exists());
}

/// A patch of only the FIRST change of the file, from two separate edits (lines 1 and 6). Line endings are kept.
fn first_hunk_patch(repo: &TempRepo, extra: &[&str]) -> String {
    let mut args = vec!["diff", "-U1"];
    args.extend_from_slice(extra);
    let full = repo.git(&args).unwrap();
    // Header (4 lines) + the first hunk; cut where the second hunk header starts.
    let lines: Vec<&str> = full.split_inclusive('\n').collect();
    let second = lines
        .iter()
        .enumerate()
        .skip(5)
        .find(|(_, l)| l.starts_with("@@"))
        .map_or(lines.len(), |(i, _)| i);
    // `TempRepo::git` trims the output; a patch must end with a newline.
    format!("{}\n", lines[..second].concat().trim_end_matches('\n'))
}

#[test]
fn stages_only_the_lines_of_a_patch_then_unstages_them_again() {
    let repo = repo();
    repo.write("a.txt", "ONE\ntwo\nthree\nfour\nfive\nSIX\n").unwrap();
    let patch = first_hunk_patch(&repo, &[]);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "commit.lines",
        json!({ "action": "stage", "patch": patch }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    let cached = repo.git(&["diff", "--cached", "-U0"]).unwrap();
    assert!(cached.contains("+ONE") && !cached.contains("+SIX"), "{cached}");
    // The same change, now in the index, is taken out again by a reverse apply of the index patch.
    let index_patch = format!("{}\n", repo.git(&["diff", "--cached", "-U1"]).unwrap());
    on(
        &mut k,
        id,
        "commit.lines",
        json!({ "action": "unstage", "patch": index_patch }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(repo.git(&["diff", "--cached"]).unwrap(), "");
    // The working file kept both edits.
    assert_eq!(
        std::fs::read_to_string(repo.path().join("a.txt")).unwrap(),
        "ONE\ntwo\nthree\nfour\nfive\nSIX\n"
    );
}

#[test]
fn a_patch_that_no_longer_fits_changes_nothing() {
    let repo = repo();
    repo.write("a.txt", "ONE\ntwo\nthree\nfour\nfive\nsix\n").unwrap();
    let patch = first_hunk_patch(&repo, &[]);
    // The INDEX changes under the patch (staging applies to the index): line 1 is not "one" there any more.
    repo.write("a.txt", "other\ntwo\nthree\nfour\nfive\nsix\n")
        .unwrap();
    repo.git(&["add", "a.txt"]).unwrap();
    repo.write("a.txt", "ONE\ntwo\nthree\nfour\nfive\nsix\n").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "commit.lines",
        json!({ "action": "stage", "patch": patch }),
    )
    .unwrap();
    let finished = last(&k, id);
    assert_eq!(finished.outcome, Outcome::Failed);
    assert!(repo.git(&["diff", "--cached"]).unwrap().contains("+other"));
    assert!(!repo.git(&["diff", "--cached"]).unwrap().contains("+ONE"));
    // The failed check was the last step that ran: no change is announced (nothing was changed).
}

#[test]
fn discarding_lines_asks_first_and_reverts_only_those_lines() {
    let repo = repo();
    repo.write("a.txt", "ONE\ntwo\nthree\nfour\nfive\nSIX\n").unwrap();
    let patch = first_hunk_patch(&repo, &[]);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let err = on(
        &mut k,
        id,
        "commit.lines",
        json!({ "action": "discard", "patch": patch }),
    )
    .unwrap_err();
    assert!(matches!(err, CommandError::NeedsConfirm(_)));
    assert_eq!(finished_count(&k, id), 0);
    on(
        &mut k,
        id,
        "commit.lines",
        json!({ "action": "discard", "patch": patch, "confirmed": true }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(
        std::fs::read_to_string(repo.path().join("a.txt")).unwrap(),
        "one\ntwo\nthree\nfour\nfive\nSIX\n"
    );
}

#[test]
fn line_staging_works_on_a_file_with_windows_line_endings() {
    let repo = TempRepo::new().unwrap();
    repo.git(&["config", "core.autocrlf", "false"]).unwrap();
    repo.commit_file("w.txt", "one\r\ntwo\r\nthree\r\nfour\r\nfive\r\nsix\r\n", "crlf")
        .unwrap();
    repo.write("w.txt", "ONE\r\ntwo\r\nthree\r\nfour\r\nfive\r\nSIX\r\n")
        .unwrap();
    let patch = first_hunk_patch(&repo, &[]);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "commit.lines",
        json!({ "action": "stage", "patch": patch }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    let cached = repo.git(&["diff", "--cached", "-U0"]).unwrap();
    assert!(cached.contains("+ONE") && !cached.contains("+SIX"), "{cached}");
    assert!(!status(&repo).is_empty());
}

#[test]
fn an_empty_patch_never_reaches_git() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let err = on(
        &mut k,
        id,
        "commit.lines",
        json!({ "action": "stage", "patch": "  \n" }),
    )
    .unwrap_err();
    assert!(matches!(err, CommandError::Failed { ref key, .. } if key == "commit.badPatch"));
}

// -- commit template ---------------------------------------------------------------------------------------------

fn template_kernel() -> TestKernel {
    let fs: std::sync::Arc<dyn gx_platform::FileSystem> = std::sync::Arc::new(gx_platform::StdFileSystem);
    TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(StatusFeature::new())
        .feature(OperationsFeature)
        .feature(CommitFeature)
        .service(fs)
        .build()
        .unwrap()
}

fn template(k: &TestKernel, id: SessionId) -> Option<String> {
    k.kernel
        .view()
        .session::<CommitState>(id)
        .unwrap()
        .template()
        .map(str::to_owned)
}

#[test]
fn reads_the_template_a_relative_path_names_and_nothing_when_unset_or_missing() {
    let repo = repo();
    let mut k = template_kernel();
    let id = open(&mut k, &repo);
    // 1. Not configured: nothing to pre-fill.
    on(&mut k, id, "commit.readTemplate", json!(null)).unwrap();
    assert_eq!(template(&k, id), None);
    // 2. A relative path is read from the working tree root, text kept as written.
    repo.write("tpl.txt", "type(scope): subject ☕\n\n# why\n")
        .unwrap();
    repo.git(&["config", "commit.template", "tpl.txt"]).unwrap();
    on(&mut k, id, "commit.readTemplate", json!(null)).unwrap();
    assert_eq!(
        template(&k, id).as_deref(),
        Some("type(scope): subject ☕\n\n# why\n")
    );
    // 3. A template that is gone must not block committing: the pre-fill is simply empty again.
    repo.git(&["config", "commit.template", "missing.txt"]).unwrap();
    on(&mut k, id, "commit.readTemplate", json!(null)).unwrap();
    assert_eq!(template(&k, id), None);
    repo.git(&["config", "commit.template", "  "]).unwrap();
    on(&mut k, id, "commit.readTemplate", json!(null)).unwrap();
    assert_eq!(template(&k, id), None);
}

/// What the last `commit.readTemplate` found, as the dialog sees it: nothing before any ask, "no template" once an ask found none, the
/// text once it found one (`readCommitTemplate()` answers `undefined` for no template, which the dialog must tell from "not yet"); each
/// answer carries a number higher than the one before, so a dialog can tell its own answer from an earlier opening's.
#[test]
fn the_answer_tells_no_template_from_not_asked_yet() {
    let repo = repo();
    repo.write("tpl.txt", "subject\n").unwrap();
    let mut k = template_kernel();
    let id = open(&mut k, &repo);
    let answer = |k: &TestKernel| -> Option<(u64, Option<String>)> {
        k.kernel
            .view()
            .session::<CommitState>(id)
            .unwrap()
            .template_answer()
            .map(|(seq, t)| (seq, t.map(str::to_owned)))
    };
    assert_eq!(answer(&k), None, "nothing asked yet");
    // The repository's own setting wins over the machine's global one, so this test does not depend on the developer's `~/.gitconfig`.
    repo.git(&["config", "commit.template", "missing.txt"]).unwrap();
    on(&mut k, id, "commit.readTemplate", json!(null)).unwrap();
    let (first, text) = answer(&k).expect("asked, so answered");
    assert_eq!(text, None, "asked, and the template cannot be read");
    repo.git(&["config", "commit.template", "tpl.txt"]).unwrap();
    on(&mut k, id, "commit.readTemplate", json!(null)).unwrap();
    let (second, text) = answer(&k).unwrap();
    assert_eq!(text.as_deref(), Some("subject\n"));
    repo.git(&["config", "commit.template", "  "]).unwrap();
    on(&mut k, id, "commit.readTemplate", json!(null)).unwrap();
    let (third, text) = answer(&k).unwrap();
    assert_eq!(text, None, "the earlier text is not kept");
    assert!(first < second && second < third, "{first} {second} {third}");
}

#[test]
fn the_most_specific_template_setting_wins() {
    let repo = repo();
    repo.write("local.txt", "local\n").unwrap();
    repo.write("other.txt", "other\n").unwrap();
    // Two values in one layered list: the later one is the one git uses.
    repo.git(&["config", "--add", "commit.template", "other.txt"])
        .unwrap();
    repo.git(&["config", "--add", "commit.template", "local.txt"])
        .unwrap();
    let mut k = template_kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "commit.readTemplate", json!(null)).unwrap();
    assert_eq!(template(&k, id).as_deref(), Some("local\n"));
}

#[test]
fn without_a_file_system_service_there_is_no_template_and_no_error() {
    let repo = repo();
    repo.git(&["config", "commit.template", "x"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "commit.readTemplate", json!(null)).unwrap();
    assert_eq!(template(&k, id), None);
}

/// What the last `commit.readHeadMessage` found: `None` before any answer, `Some(None)` when there is no commit to read.
fn head_message(k: &TestKernel, id: SessionId) -> Option<Option<String>> {
    k.kernel
        .view()
        .session::<CommitState>(id)
        .unwrap()
        .head_message()
        .map(|message| message.map(str::to_owned))
}

/// Spec (`loadHeadMessage`, the Amend box): the full message of the last commit, subject and body, is what the box is filled with.
/// Nothing is there until it was asked for, a newer commit gives a newer answer, and the question itself changes nothing.
#[test]
fn reads_the_full_message_of_the_last_commit_for_amending() {
    let repo = repo();
    repo.write("b.txt", "x").unwrap();
    repo.git(&["add", "b.txt"]).unwrap();
    repo.git(&[
        "commit",
        "-q",
        "-m",
        "Second: café ☕",
        "-m",
        "Body line one\nBody line two",
    ])
    .unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    assert_eq!(head_message(&k, id), None, "nothing before it was asked for");
    let head = repo.git(&["rev-parse", "HEAD"]).unwrap();
    on(&mut k, id, "commit.readHeadMessage", json!(null)).unwrap();
    assert_eq!(
        head_message(&k, id),
        Some(Some("Second: café ☕\n\nBody line one\nBody line two".to_owned()))
    );
    assert_eq!(
        repo.git(&["rev-parse", "HEAD"]).unwrap(),
        head,
        "reading changes nothing"
    );
    // A single-line message has no body, and the subject is the message.
    repo.git(&["commit", "-q", "--allow-empty", "-m", "Third"])
        .unwrap();
    on(&mut k, id, "commit.readHeadMessage", json!(null)).unwrap();
    assert_eq!(head_message(&k, id), Some(Some("Third".to_owned())));
}

/// Spec (`loadHeadMessage` returns `undefined` without a commit): an empty repository answers, with no text, so the box stays as it is.
#[test]
fn a_repository_without_a_commit_has_no_message_to_amend() {
    let repo = TempRepo::new().unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "commit.readHeadMessage", json!(null)).unwrap();
    assert_eq!(head_message(&k, id), Some(None));
}

/// Bug: git reads a path as a pattern, so discarding `a[1].txt` also discarded `a1.txt`. Only the named file may change.
#[test]
fn discarding_a_file_with_pattern_characters_in_its_name_leaves_the_other_files_alone() {
    for (picked, bystander) in [
        ("a[1].txt", "a1.txt"),
        ("*.txt", "b.txt"),
        ("c?.txt", "cd.txt"),
        (":(top)e.txt", "e.txt"),
    ] {
        // Windows allows none of `*`, `?` and `:` in a file name, so there is no such file to discard there.
        if cfg!(windows) && picked.contains(['*', '?', ':']) {
            continue;
        }
        let repo = repo();
        repo.commit_file(picked, "old\n", "picked").unwrap();
        repo.commit_file(bystander, "old\n", "bystander").unwrap();
        repo.write(picked, "new\n").unwrap();
        repo.write(bystander, "new\n").unwrap();
        let mut k = kernel();
        let id = open(&mut k, &repo);
        on(
            &mut k,
            id,
            "commit.discardChanges",
            json!({ "paths": [picked], "confirmed": true }),
        )
        .unwrap();
        assert_eq!(last(&k, id).outcome, Outcome::Succeeded, "{picked}");
        let read = |name: &str| std::fs::read_to_string(repo.path().join(name)).unwrap();
        assert_eq!(read(picked), "old\n", "{picked} is discarded");
        assert_eq!(read(bystander), "new\n", "{bystander} keeps its change");
    }
}

/// Bug: a diff is shown as text, so bytes that are not UTF-8 become U+FFFD. Staging or discarding lines of such a patch wrote that
/// character into the index or the file. The line actions refuse; nothing changes.
#[test]
fn line_actions_refuse_a_patch_whose_text_lost_bytes() {
    let repo = repo();
    repo.commit_file("l.txt", "x\ny\n", "latin").unwrap();
    std::fs::write(repo.path().join("l.txt"), b"x\ncaf\xe9\ny\n").unwrap();
    let patch = String::from_utf8_lossy(
        &std::process::Command::new("git")
            .args(["diff", "--", "l.txt"])
            .current_dir(repo.path())
            .envs(repo.env())
            .output()
            .unwrap()
            .stdout,
    )
    .into_owned();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    for action in ["stage", "discard"] {
        let err = on(
            &mut k,
            id,
            "commit.lines",
            json!({ "patch": patch, "action": action, "confirmed": true }),
        )
        .unwrap_err();
        assert!(
            matches!(err, CommandError::Failed { ref key, .. } if key == "commit.notUtf8"),
            "{action}: {err:?}"
        );
    }
    assert_eq!(repo.git(&["diff", "--cached", "--name-only"]).unwrap().trim(), "");
    assert_eq!(
        std::fs::read(repo.path().join("l.txt")).unwrap(),
        b"x\ncaf\xe9\ny\n"
    );
}

/// Bug: stage, unstage and stop tracking read a picked name as a pattern, so `a[1].txt` also took `a1.txt`.
#[test]
fn stage_unstage_and_stop_tracking_take_only_the_named_file() {
    let repo = repo();
    repo.commit_file("a[1].txt", "old\n", "picked").unwrap();
    repo.commit_file("a1.txt", "old\n", "other").unwrap();
    repo.write("a[1].txt", "new\n").unwrap();
    repo.write("a1.txt", "new\n").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let staged = |repo: &TempRepo| {
        repo.git(&["diff", "--cached", "--name-only"])
            .unwrap()
            .trim()
            .to_owned()
    };
    on(&mut k, id, "commit.stageFiles", json!({ "paths": ["a[1].txt"] })).unwrap();
    assert_eq!(staged(&repo), "a[1].txt", "stage");
    repo.git(&["add", "a1.txt"]).unwrap();
    on(
        &mut k,
        id,
        "commit.unstageFiles",
        json!({ "paths": ["a[1].txt"] }),
    )
    .unwrap();
    assert_eq!(staged(&repo), "a1.txt", "unstage");
    repo.git(&["reset", "-q"]).unwrap();
    on(&mut k, id, "commit.stopTracking", json!({ "path": "a[1].txt" })).unwrap();
    assert_eq!(
        repo.git(&["ls-files", "a1.txt"]).unwrap().trim(),
        "a1.txt",
        "stop tracking"
    );
    assert_eq!(staged(&repo), "a[1].txt");
}
