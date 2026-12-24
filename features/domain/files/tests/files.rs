//! P3-05 `files`. $SRC has no unit file for these methods (they are `service-map.ts` one-liners over the repository),
//! so every case is written from the contract: what the pane must see, on real git.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_contracts::Origin;
use gx_feature_files::{FilesFeature, FilesState, Output, Request, EMPTY_TREE_OBJECT_ID, SIZE_LIMIT_BYTES};
use gx_feature_workspace::WorkspaceFeature;
use gx_kernel::{CommandError, CommandRequest, SessionId};
use gx_test_support::{TempRepo, TestKernel};
use serde_json::{json, Value};

fn kernel() -> TestKernel {
    TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(FilesFeature)
        .build()
        .unwrap()
}

fn open(k: &mut TestKernel, repo: &TempRepo) -> SessionId {
    k.run("workspace.open", json!({ "path": repo.path().to_string_lossy() }))
        .unwrap();
    k.kernel.view().active_session().unwrap()
}

fn read(k: &mut TestKernel, id: SessionId, request: Value) -> Result<(), CommandError> {
    let result = k
        .kernel
        .dispatch(
            CommandRequest::new("files.read", Origin::Ui)
                .on_repo(id)
                .with_params(json!({ "request": request })),
        )
        .map(|_| ());
    k.settle();
    result
}

fn answer(k: &TestKernel, id: SessionId, kind: &str) -> Result<Output, String> {
    k.kernel
        .view()
        .session::<FilesState>(id)
        .unwrap()
        .answer(kind)
        .unwrap()
        .result
        .clone()
}

fn patch(k: &TestKernel, id: SessionId, kind: &str) -> gx_feature_files::Text {
    match answer(k, id, kind).unwrap() {
        Output::Patch(text) => text,
        other => panic!("not a patch: {other:?}"),
    }
}

fn files(k: &TestKernel, id: SessionId, kind: &str) -> Vec<gx_git_model::GitItemStatus> {
    match answer(k, id, kind).unwrap() {
        Output::Files(files) => files,
        other => panic!("not files: {other:?}"),
    }
}

fn repo() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "one\ntwo\nthree\n", "first").unwrap();
    repo.commit_file("b.txt", "bee\n", "second").unwrap();
    repo
}

#[test]
fn request_parses_from_the_wire_form_and_unknown_kinds_are_refused() {
    let parsed: Request = serde_json::from_value(
        json!({ "kind": "fileDiff", "path": "a.txt", "staged": true, "contextLines": 5 }),
    )
    .unwrap();
    assert!(matches!(
        parsed,
        Request::FileDiff {
            staged: true,
            untracked: false,
            ..
        }
    ));
    assert!(serde_json::from_value::<Request>(json!({ "kind": "rm -rf" })).is_err());
}

#[test]
fn commit_files_lists_what_the_commit_changed() {
    let repo = repo();
    let head = repo.git(&["rev-parse", "HEAD"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    read(&mut k, id, json!({ "kind": "commitFiles", "objectId": head })).unwrap();
    let listed = files(&k, id, "commitFiles");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, "b.txt");
    assert!(listed[0].is_new);
}

#[test]
fn a_root_commit_is_compared_with_the_empty_tree() {
    let repo = repo();
    let root = repo.git(&["rev-list", "--max-parents=0", "HEAD"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    read(&mut k, id, json!({ "kind": "commitFiles", "objectId": root })).unwrap();
    assert_eq!(files(&k, id, "commitFiles").len(), 1);
    read(
        &mut k,
        id,
        json!({ "kind": "commitFileDiff", "objectId": root, "path": "a.txt" }),
    )
    .unwrap();
    assert!(patch(&k, id, "commitFileDiff").text.contains("+one"));
    read(
        &mut k,
        id,
        json!({ "kind": "diffStat", "stat": { "target": "commit", "objectId": root } }),
    )
    .unwrap();
    match answer(&k, id, "diffStat").unwrap() {
        Output::Stat(stat) => assert_eq!((stat[0].added, stat[0].removed), (Some(3), Some(0))),
        other => panic!("{other:?}"),
    }
    assert_eq!(EMPTY_TREE_OBJECT_ID.len(), 40);
}

#[test]
fn a_rename_reports_its_old_name_and_similarity() {
    let repo = repo();
    repo.git(&["mv", "a.txt", "renamed.txt"]).unwrap();
    repo.git(&["commit", "-q", "-m", "rename"]).unwrap();
    let head = repo.git(&["rev-parse", "HEAD"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    read(&mut k, id, json!({ "kind": "commitFiles", "objectId": head })).unwrap();
    let listed = files(&k, id, "commitFiles");
    assert_eq!(listed.len(), 1);
    assert!(listed[0].is_renamed);
    assert_eq!(listed[0].name, "renamed.txt");
    assert_eq!(listed[0].old_name.as_deref(), Some("a.txt"));
    assert_eq!(listed[0].rename_copy_percentage.as_deref(), Some("100"));
}

#[test]
fn file_diff_of_the_working_tree_the_index_and_an_untracked_file() {
    let repo = repo();
    repo.write("a.txt", "one\nTWO\nthree\n").unwrap();
    repo.write("new.txt", "fresh\n").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    read(&mut k, id, json!({ "kind": "fileDiff", "path": "a.txt" })).unwrap();
    assert!(patch(&k, id, "fileDiff").text.contains("-two\n+TWO"));
    read(
        &mut k,
        id,
        json!({ "kind": "fileDiff", "path": "a.txt", "staged": true }),
    )
    .unwrap();
    assert!(patch(&k, id, "fileDiff").text.is_empty(), "nothing staged yet");
    repo.git(&["add", "a.txt"]).unwrap();
    read(
        &mut k,
        id,
        json!({ "kind": "fileDiff", "path": "a.txt", "staged": true }),
    )
    .unwrap();
    assert!(patch(&k, id, "fileDiff").text.contains("+TWO"));
    // git exits 1 for `--no-index` when the sides differ: that is the normal case, not an error.
    read(
        &mut k,
        id,
        json!({ "kind": "fileDiff", "path": "new.txt", "untracked": true }),
    )
    .unwrap();
    assert!(patch(&k, id, "fileDiff").text.contains("+fresh"));
}

#[test]
fn whitespace_and_context_options_change_the_patch() {
    let repo = repo();
    repo.write("a.txt", "one\n two\nthree\n").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    read(&mut k, id, json!({ "kind": "fileDiff", "path": "a.txt" })).unwrap();
    assert!(patch(&k, id, "fileDiff").text.contains("+ two"));
    read(
        &mut k,
        id,
        json!({ "kind": "fileDiff", "path": "a.txt", "whitespace": "all" }),
    )
    .unwrap();
    assert!(
        patch(&k, id, "fileDiff").text.is_empty(),
        "whitespace-only change ignored"
    );
    read(
        &mut k,
        id,
        json!({ "kind": "fileDiff", "path": "a.txt", "contextLines": 0 }),
    )
    .unwrap();
    // Zero context: only the changed lines, no unchanged neighbour line (the hunk header's function text is not one).
    let zero = patch(&k, id, "fileDiff").text;
    assert!(zero.contains("@@ -2 +2 @@") && !zero.contains("\n one\n") && !zero.contains("\n three\n"));
    read(
        &mut k,
        id,
        json!({ "kind": "fileDiff", "path": "a.txt", "contextLines": 3 }),
    )
    .unwrap();
    assert!(patch(&k, id, "fileDiff").text.contains("\n three\n"));
}

#[test]
fn diff_between_two_revisions_and_the_files_between() {
    let repo = repo();
    let first = repo.git(&["rev-parse", "HEAD~1"]).unwrap();
    let head = repo.git(&["rev-parse", "HEAD"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    read(
        &mut k,
        id,
        json!({ "kind": "diffBetween", "from": first, "to": head, "path": "b.txt" }),
    )
    .unwrap();
    assert!(patch(&k, id, "diffBetween").text.contains("+bee"));
    read(
        &mut k,
        id,
        json!({ "kind": "filesBetween", "from": first, "to": head }),
    )
    .unwrap();
    assert_eq!(files(&k, id, "filesBetween")[0].name, "b.txt");
}

#[test]
fn diff_stat_counts_lines_and_marks_binary_files() {
    let repo = repo();
    repo.write("a.txt", "one\ntwo\nthree\nfour\n").unwrap();
    std::fs::write(repo.path().join("bin.dat"), [0u8, 1, 2, 3, 0, 0]).unwrap();
    repo.git(&["add", "bin.dat"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    read(
        &mut k,
        id,
        json!({ "kind": "diffStat", "stat": { "target": "worktree" } }),
    )
    .unwrap();
    match answer(&k, id, "diffStat").unwrap() {
        Output::Stat(stat) => assert_eq!(
            (stat[0].path.as_str(), stat[0].added, stat[0].removed),
            ("a.txt", Some(1), Some(0))
        ),
        other => panic!("{other:?}"),
    }
    read(
        &mut k,
        id,
        json!({ "kind": "diffStat", "stat": { "target": "index" } }),
    )
    .unwrap();
    match answer(&k, id, "diffStat").unwrap() {
        Output::Stat(stat) => assert_eq!(
            (stat[0].path.as_str(), stat[0].added),
            ("bin.dat", None),
            "binary has no counts"
        ),
        other => panic!("{other:?}"),
    }
    let (first, head) = (
        repo.git(&["rev-parse", "HEAD~1"]).unwrap(),
        repo.git(&["rev-parse", "HEAD"]).unwrap(),
    );
    read(
        &mut k,
        id,
        json!({ "kind": "diffStat", "stat": { "target": "compare", "from": first, "to": head } }),
    )
    .unwrap();
    assert!(matches!(answer(&k, id, "diffStat").unwrap(), Output::Stat(s) if s.len() == 1));
}

#[test]
fn a_binary_file_diff_is_flagged_and_its_content_is_not_decoded() {
    let repo = repo();
    std::fs::write(repo.path().join("bin.dat"), [0u8, 159, 146, 150, 0]).unwrap();
    repo.git(&["add", "bin.dat"]).unwrap();
    repo.git(&["commit", "-q", "-m", "bin"]).unwrap();
    std::fs::write(repo.path().join("bin.dat"), [0u8, 1, 1, 1, 0]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    read(&mut k, id, json!({ "kind": "fileDiff", "path": "bin.dat" })).unwrap();
    assert!(patch(&k, id, "fileDiff").is_binary);
    read(
        &mut k,
        id,
        json!({ "kind": "fileContent", "revision": "HEAD", "path": "bin.dat" }),
    )
    .unwrap();
    match answer(&k, id, "fileContent").unwrap() {
        Output::Content(text) => assert!(text.is_binary && text.text.is_empty()),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_patch_over_the_limit_answers_too_large_naming_the_limit() {
    let repo = repo();
    // One huge added line: the patch is bigger than the limit.
    repo.write("big.txt", &"x".repeat(SIZE_LIMIT_BYTES + 10)).unwrap();
    repo.git(&["add", "big.txt"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    read(
        &mut k,
        id,
        json!({ "kind": "fileDiff", "path": "big.txt", "staged": true }),
    )
    .unwrap();
    match answer(&k, id, "fileDiff").unwrap() {
        Output::TooLarge { limit, size } => {
            assert_eq!(limit, SIZE_LIMIT_BYTES);
            assert!(size > limit);
        }
        other => panic!("{other:?}"),
    }
    // And the same file at a revision.
    repo.git(&["commit", "-q", "-m", "big"]).unwrap();
    read(
        &mut k,
        id,
        json!({ "kind": "fileContent", "revision": "HEAD", "path": "big.txt" }),
    )
    .unwrap();
    assert!(matches!(
        answer(&k, id, "fileContent").unwrap(),
        Output::TooLarge { .. }
    ));
    // A file exactly at the limit still arrives.
    repo.write("edge.txt", &"y".repeat(SIZE_LIMIT_BYTES)).unwrap();
    repo.git(&["add", "edge.txt"]).unwrap();
    repo.git(&["commit", "-q", "-m", "edge"]).unwrap();
    read(
        &mut k,
        id,
        json!({ "kind": "fileContent", "revision": "HEAD", "path": "edge.txt" }),
    )
    .unwrap();
    assert!(
        matches!(answer(&k, id, "fileContent").unwrap(), Output::Content(t) if t.text.len() == SIZE_LIMIT_BYTES)
    );
}

#[test]
fn tree_content_blame_reflog_and_object_text() {
    let repo = repo();
    std::fs::create_dir_all(repo.path().join("dir")).unwrap();
    repo.commit_file("dir/c.txt", "see\n", "third").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    read(&mut k, id, json!({ "kind": "tree", "revision": "HEAD" })).unwrap();
    match answer(&k, id, "tree").unwrap() {
        Output::Tree(entries) => assert_eq!(entries.len(), 3, "a.txt, b.txt and dir"),
        other => panic!("{other:?}"),
    }
    read(
        &mut k,
        id,
        json!({ "kind": "tree", "revision": "HEAD", "path": "dir/" }),
    )
    .unwrap();
    assert!(matches!(answer(&k, id, "tree").unwrap(), Output::Tree(e) if e.len() == 1));
    read(
        &mut k,
        id,
        json!({ "kind": "fileContent", "revision": "HEAD", "path": "dir/c.txt" }),
    )
    .unwrap();
    assert!(matches!(answer(&k, id, "fileContent").unwrap(), Output::Content(t) if t.text == "see\n"));
    read(&mut k, id, json!({ "kind": "blame", "path": "a.txt" })).unwrap();
    assert!(matches!(answer(&k, id, "blame").unwrap(), Output::Blame(b) if b.len() == 3));
    read(&mut k, id, json!({ "kind": "reflog" })).unwrap();
    assert!(matches!(answer(&k, id, "reflog").unwrap(), Output::Reflog(r) if r.len() == 3));
    let head = repo.git(&["rev-parse", "HEAD"]).unwrap();
    read(&mut k, id, json!({ "kind": "showObject", "objectId": head })).unwrap();
    assert!(matches!(answer(&k, id, "showObject").unwrap(), Output::Object(t) if t.contains("third")));
}

#[test]
fn grep_finds_lines_nothing_is_empty_and_a_bad_regex_fails() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    read(&mut k, id, json!({ "kind": "grep", "pattern": "tw" })).unwrap();
    assert!(
        matches!(answer(&k, id, "grep").unwrap(), Output::Grep(m) if m.len() == 1 && m[0].path == "a.txt" && m[0].line_number == 2)
    );
    read(
        &mut k,
        id,
        json!({ "kind": "grep", "pattern": "TWO", "ignoreCase": true }),
    )
    .unwrap();
    assert!(matches!(answer(&k, id, "grep").unwrap(), Output::Grep(m) if m.len() == 1));
    read(&mut k, id, json!({ "kind": "grep", "pattern": "nope-nope" })).unwrap();
    assert!(matches!(answer(&k, id, "grep").unwrap(), Output::Grep(m) if m.is_empty()));
    read(&mut k, id, json!({ "kind": "grep", "pattern": "   " })).unwrap();
    assert!(matches!(answer(&k, id, "grep").unwrap(), Output::Grep(m) if m.is_empty()));
    read(&mut k, id, json!({ "kind": "grep", "pattern": "(" })).unwrap();
    assert!(
        answer(&k, id, "grep").is_err(),
        "an invalid regex is a failure, not 'nothing found'"
    );
    let first = repo.git(&["rev-parse", "HEAD~1"]).unwrap();
    read(
        &mut k,
        id,
        json!({ "kind": "grep", "pattern": "bee", "revision": first }),
    )
    .unwrap();
    assert!(
        matches!(answer(&k, id, "grep").unwrap(), Output::Grep(m) if m.is_empty()),
        "bee did not exist yet"
    );
}

#[test]
fn a_pattern_that_looks_like_an_option_is_searched_not_obeyed() {
    let repo = repo();
    repo.commit_file("dash.txt", "-minus here\n", "dash").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    read(&mut k, id, json!({ "kind": "grep", "pattern": "-minus" })).unwrap();
    assert!(
        matches!(answer(&k, id, "grep").unwrap(), Output::Grep(m) if m.len() == 1 && m[0].path == "dash.txt")
    );
    // An option that would run a program is just text that matches nothing.
    read(
        &mut k,
        id,
        json!({ "kind": "grep", "pattern": "--open-files-in-pager=touch pwned" }),
    )
    .unwrap();
    assert!(matches!(answer(&k, id, "grep").unwrap(), Output::Grep(m) if m.is_empty()));
    assert!(!repo.path().join("pwned").exists());
}

#[test]
fn a_revision_that_looks_like_an_option_never_reaches_git() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let before = k.runner.calls().len();
    for request in [
        json!({ "kind": "commitFiles", "objectId": "--output=/tmp/x" }),
        json!({ "kind": "filesBetween", "from": "", "to": "HEAD" }),
        json!({ "kind": "tree", "revision": "-r" }),
        json!({ "kind": "showObject", "objectId": "--all" }),
        json!({ "kind": "reflog", "reference": "--all" }),
        json!({ "kind": "blame", "path": "a.txt", "revision": "--contents=/etc/passwd" }),
    ] {
        assert!(
            matches!(
                read(&mut k, id, request.clone()),
                Err(CommandError::InvalidParams(_))
            ),
            "{request}"
        );
    }
    assert_eq!(k.runner.calls().len(), before);
}

#[test]
fn a_failed_read_is_an_error_answer_and_the_next_good_one_replaces_it() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    read(
        &mut k,
        id,
        json!({ "kind": "fileContent", "revision": "HEAD", "path": "missing.txt" }),
    )
    .unwrap();
    assert!(answer(&k, id, "fileContent").is_err());
    read(
        &mut k,
        id,
        json!({ "kind": "fileContent", "revision": "HEAD", "path": "a.txt" }),
    )
    .unwrap();
    assert!(matches!(
        answer(&k, id, "fileContent").unwrap(),
        Output::Content(_)
    ));
}

#[test]
fn only_the_newest_request_of_a_kind_shows_and_kinds_do_not_cancel_each_other() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let (first, head) = (
        repo.git(&["rev-parse", "HEAD~1"]).unwrap(),
        repo.git(&["rev-parse", "HEAD"]).unwrap(),
    );
    for object_id in [&first, &head, &first] {
        k.kernel
            .dispatch(
                CommandRequest::new("files.read", Origin::Ui)
                    .on_repo(id)
                    .with_params(json!({ "request": { "kind": "commitFiles", "objectId": object_id } })),
            )
            .unwrap();
    }
    k.kernel
        .dispatch(
            CommandRequest::new("files.read", Origin::Ui)
                .on_repo(id)
                .with_params(json!({ "request": { "kind": "reflog" } })),
        )
        .unwrap();
    assert!(k.settle());
    let state = k.kernel.view().session::<FilesState>(id).unwrap().clone();
    let shown = state.answer("commitFiles").unwrap();
    assert_eq!(shown.request, Request::CommitFiles { object_id: first });
    assert!(matches!(&shown.result, Ok(Output::Files(f)) if f[0].name == "a.txt"));
    assert!(state.answer("reflog").is_some());
}

#[test]
fn a_forged_completion_from_the_ui_is_refused() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let forged = k.kernel.dispatch(
        CommandRequest::new("files.answered", Origin::Ui)
            .on_repo(id)
            .with_params(json!({ "kind": "tree", "seq": 1 })),
    );
    assert_eq!(forged, Err(CommandError::Forbidden));
    // A completion for a request that was never made changes nothing.
    k.kernel
        .dispatch(
            CommandRequest::new("files.answered", Origin::Job)
                .on_repo(id)
                .with_params(json!({ "kind": "tree", "seq": 1 })),
        )
        .unwrap();
    assert!(k
        .kernel
        .view()
        .session::<FilesState>(id)
        .unwrap()
        .answer("tree")
        .is_none());
}

#[test]
fn unicode_file_names_and_a_path_with_spaces_diff_and_read() {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("tệp có dấu/ünï cödé.txt", "xin chào\n", "unicode")
        .unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let head = repo.git(&["rev-parse", "HEAD"]).unwrap();
    read(&mut k, id, json!({ "kind": "commitFiles", "objectId": head })).unwrap();
    assert_eq!(files(&k, id, "commitFiles")[0].name, "tệp có dấu/ünï cödé.txt");
    read(
        &mut k,
        id,
        json!({ "kind": "commitFileDiff", "objectId": head, "path": "tệp có dấu/ünï cödé.txt" }),
    )
    .unwrap();
    assert!(patch(&k, id, "commitFileDiff").text.contains("+xin chào"));
}

#[test]
fn reflog_defaults_to_head_even_when_head_is_detached() {
    let repo = repo();
    repo.git(&["checkout", "-q", "--detach", "HEAD~1"]).unwrap();
    let on_head = repo.git(&["reflog", "show", "HEAD"]).unwrap().lines().count();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    read(&mut k, id, json!({ "kind": "reflog" })).unwrap();
    assert!(matches!(answer(&k, id, "reflog").unwrap(), Output::Reflog(r) if r.len() == on_head));
    read(&mut k, id, json!({ "kind": "reflog", "reference": "main" })).unwrap();
    assert!(matches!(answer(&k, id, "reflog").unwrap(), Output::Reflog(r) if r.len() < on_head));
}

/// The subjects of a history answer, newest first.
fn history(k: &TestKernel, id: SessionId) -> Vec<String> {
    match answer(k, id, "fileHistory").unwrap() {
        Output::History(revisions) => revisions.iter().map(|r| r.subject.clone()).collect(),
        other => panic!("not a history: {other:?}"),
    }
}

/// `getRevisions({ paths: [path], follow, allBranches: false, maxCount: 1000 })` (the File history dialog): the commits of the checked-out
/// branch that touched the path, newest first, each with its message and author; a commit that touched another file is not listed. The
/// witness is git's own `git log -- <path>`.
#[test]
fn file_history_lists_the_commits_that_touched_the_path_newest_first() {
    let repo = repo();
    repo.commit_file("a.txt", "one\ntwo\nthree\nfour\n", "third\n\nthe body of third")
        .unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    read(
        &mut k,
        id,
        json!({ "kind": "fileHistory", "path": "a.txt", "follow": true }),
    )
    .unwrap();
    assert_eq!(history(&k, id), ["third", "first"]);
    assert_eq!(
        history(&k, id).join("\n"),
        repo.git(&["log", "--format=%s", "--", "a.txt"]).unwrap(),
        "git's own answer"
    );
    // 1. The message and the author come with each commit: the Commit tab shows them without another read.
    let Output::History(revisions) = answer(&k, id, "fileHistory").unwrap() else {
        panic!("not a history");
    };
    // The body is the whole message, subject included (`GitRevision.body`: "full message excluding notes"); the dialog shows it as it is.
    assert_eq!(
        revisions[0].body.as_deref().map(str::trim),
        Some("third\n\nthe body of third")
    );
    assert_eq!(revisions[0].author.as_deref(), Some("E2E Tester"));
    assert_eq!(
        revisions[0].object_id.as_str(),
        repo.git(&["rev-parse", "HEAD"]).unwrap()
    );
    // 2. A path nothing touched has no history, and that is an answer, not an error.
    read(
        &mut k,
        id,
        json!({ "kind": "fileHistory", "path": "missing.txt", "follow": true }),
    )
    .unwrap();
    assert_eq!(history(&k, id), Vec::<String>::new());
}

/// "Detect and follow renames": with it on, the history of the new name goes on through the rename; with it off it stops there. Each
/// equals git's `--follow` and plain answers.
#[test]
fn file_history_follows_a_rename_only_when_asked() {
    let repo = repo();
    repo.git(&["mv", "a.txt", "c.txt"]).unwrap();
    repo.git(&["commit", "-q", "-m", "rename a to c"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    read(
        &mut k,
        id,
        json!({ "kind": "fileHistory", "path": "c.txt", "follow": true }),
    )
    .unwrap();
    assert_eq!(history(&k, id), ["rename a to c", "first"]);
    assert_eq!(
        history(&k, id).join("\n"),
        repo.git(&["log", "--follow", "--format=%s", "--", "c.txt"])
            .unwrap()
    );
    read(
        &mut k,
        id,
        json!({ "kind": "fileHistory", "path": "c.txt", "follow": false }),
    )
    .unwrap();
    assert_eq!(history(&k, id), ["rename a to c"]);
    assert_eq!(
        history(&k, id).join("\n"),
        repo.git(&["log", "--format=%s", "--", "c.txt"]).unwrap()
    );
}

/// `allBranches: false`: only what the checked-out branch can reach is listed, not a side branch's commits.
#[test]
fn file_history_is_the_checked_out_branch_only() {
    let repo = repo();
    let main = repo.git(&["rev-parse", "--abbrev-ref", "HEAD"]).unwrap();
    repo.git(&["checkout", "-q", "-b", "side"]).unwrap();
    repo.commit_file("a.txt", "side\n", "only on side").unwrap();
    repo.git(&["checkout", "-q", &main]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    read(
        &mut k,
        id,
        json!({ "kind": "fileHistory", "path": "a.txt", "follow": true }),
    )
    .unwrap();
    assert_eq!(history(&k, id), ["first"]);
}

/// `maxCount: 1000`, one path after `--` (so a path that looks like an option is a path), `--follow` only when asked.
#[test]
fn the_history_query_is_one_path_at_most_a_thousand_commits_and_follow_when_asked() {
    let options = gx_feature_files::history_options("-dash.txt", true);
    assert_eq!(options.max_count, Some(1000));
    assert_eq!(options.paths, ["-dash.txt"]);
    assert!(options.follow);
    assert!(!gx_feature_files::history_options("a.txt", false).follow);
    assert_eq!(gx_feature_files::HISTORY_LIMIT, 1000);
    // 1. A path that begins with a dash reaches git after `--` and is not read as an option.
    let repo = repo();
    repo.commit_file("-dash.txt", "x\n", "dash").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    read(
        &mut k,
        id,
        json!({ "kind": "fileHistory", "path": "-dash.txt", "follow": true }),
    )
    .unwrap();
    assert_eq!(history(&k, id), ["dash"]);
}

/// The dialog's Diff and View tabs read on their own channels: the lower pane's `commitFileDiff` and `fileContent` answers (what the
/// pane shows behind the dialog) are not replaced, and each channel answers what the pane's own kind answers for the same request.
#[test]
fn the_history_dialog_reads_diffs_and_content_on_channels_of_its_own() {
    let repo = repo();
    let first = repo.git(&["rev-parse", "HEAD~1"]).unwrap();
    let head = repo.git(&["rev-parse", "HEAD"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    // 1. The pane's own reads: a diff of b.txt in HEAD and the content of a.txt at the first commit.
    read(
        &mut k,
        id,
        json!({ "kind": "commitFileDiff", "objectId": head, "path": "b.txt" }),
    )
    .unwrap();
    read(
        &mut k,
        id,
        json!({ "kind": "fileContent", "revision": first, "path": "a.txt" }),
    )
    .unwrap();
    let pane_diff = patch(&k, id, "commitFileDiff").text;
    // 2. The dialog's reads, for other commits and files.
    read(
        &mut k,
        id,
        json!({ "kind": "historyDiff", "objectId": first, "path": "a.txt", "contextLines": 3 }),
    )
    .unwrap();
    read(
        &mut k,
        id,
        json!({ "kind": "historyContent", "revision": head, "path": "b.txt" }),
    )
    .unwrap();
    // 3. The pane's answers are the ones it asked for.
    assert_eq!(patch(&k, id, "commitFileDiff").text, pane_diff);
    assert!(matches!(
        answer(&k, id, "fileContent").unwrap(),
        Output::Content(t) if t.text == "one\ntwo\nthree\n"
    ));
    // 4. The dialog's answers are what git says for its own request.
    let shown = patch(&k, id, "historyDiff").text;
    assert!(shown.contains("+one") && shown.contains("a.txt"), "{shown}");
    assert!(matches!(
        answer(&k, id, "historyContent").unwrap(),
        Output::Content(t) if t.text == "bee\n"
    ));
    // 5. The same request on the pane's kind gives the same text.
    read(
        &mut k,
        id,
        json!({ "kind": "commitFileDiff", "objectId": first, "path": "a.txt", "contextLines": 3 }),
    )
    .unwrap();
    assert_eq!(patch(&k, id, "commitFileDiff").text, shown);
}

/// The dialog's channels take the same care as the pane's: an id that looks like an option never reaches git.
#[test]
fn the_history_channels_refuse_a_revision_that_looks_like_an_option() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let before = k.runner.calls().len();
    for request in [
        json!({ "kind": "historyDiff", "objectId": "--output=/tmp/x", "path": "a.txt" }),
        json!({ "kind": "historyContent", "revision": "-r", "path": "a.txt" }),
    ] {
        assert!(
            matches!(
                read(&mut k, id, request.clone()),
                Err(CommandError::InvalidParams(_))
            ),
            "{request}"
        );
    }
    assert_eq!(k.runner.calls().len(), before);
}

/// Owner, 2026-12-25: a commit whose old text cannot be read is an error, not a diff that shows the whole file as added. Only a first commit
/// is compared with the empty tree.
#[test]
fn a_damaged_old_version_is_an_error_not_an_added_file() {
    let repo = repo();
    let head = repo.commit_file("a.txt", "changed\n", "third").unwrap();
    let blob = repo.git(&["rev-parse", "HEAD~1:a.txt"]).unwrap();
    let (folder, file) = blob.trim().split_at(2);
    let object = repo.path().join(".git/objects").join(folder).join(file);
    std::fs::remove_file(&object).unwrap();
    std::fs::write(&object, "damaged").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let _ = read(
        &mut k,
        id,
        json!({ "kind": "commitFileDiff", "objectId": head, "path": "a.txt" }),
    );
    assert!(answer(&k, id, "commitFileDiff").is_err());
}
