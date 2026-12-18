//! P3-05 `search` through the kernel on real git. Ported from `$SRC` `packages/node/test/search-integration.test.ts`
//! (the engine's own cases run on a fake history in `engine.rs`; here `git rev-list`, `git log --no-walk=unsorted <ids>`
//! and pathspecs are proven to behave the way the engine assumes) plus the kernel rules: latest search wins, the index
//! follows `RepoChanged`, a parked tab frees it, searching is read-only and hostile requests are bounded.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_contracts::Origin;
use gx_feature_search::{SearchFeature, SearchState, DONE_EVENT};
use gx_feature_status::StatusFeature;
use gx_feature_workspace::WorkspaceFeature;
use gx_git_model::{SearchResponse, SearchScope, SearchSignal};
use gx_kernel::{CommandRequest, SessionId};
use gx_test_support::{TempRepo, TestKernel};
use serde_json::{json, Value};

fn kernel() -> TestKernel {
    TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(StatusFeature::new())
        .feature(SearchFeature)
        .build()
        .unwrap()
}

/// A repository whose commits are by "Ana Silva", like the original's fixture.
fn repo() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.git(&["config", "user.name", "Ana Silva"]).unwrap();
    repo.git(&["config", "user.email", "ana@example.com"]).unwrap();
    repo
}

fn commit(repo: &TempRepo, path: &str, subject: &str, body: Option<&str>, date: Option<&str>) -> String {
    repo.write(path, &format!("{subject}\n")).unwrap();
    repo.git(&["add", "."]).unwrap();
    let mut args = vec!["commit", "-q", "-m", subject];
    if let Some(body) = body {
        args.extend(["-m", body]);
    }
    // A fixed date (author and committer) when asked, so the day filters and the order do not depend on the clock.
    match date {
        Some(date) => {
            let out = std::process::Command::new("git")
                .args(&args)
                .current_dir(repo.path())
                .envs(repo.env())
                .env("GIT_AUTHOR_DATE", date)
                .env("GIT_COMMITTER_DATE", date)
                .output()
                .unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        }
        None => {
            repo.git(&args).unwrap();
        }
    }
    repo.git(&["rev-parse", "HEAD"]).unwrap()
}

fn open(k: &mut TestKernel, repo: &TempRepo) -> SessionId {
    k.run("workspace.open", json!({ "path": repo.path().to_string_lossy() }))
        .unwrap();
    k.kernel.view().active_session().unwrap()
}

fn search(k: &mut TestKernel, id: SessionId, request: Value) -> SearchResponse {
    k.kernel
        .dispatch(
            CommandRequest::new("search.run", Origin::Ui)
                .on_repo(id)
                .with_params(request),
        )
        .unwrap();
    assert!(k.settle());
    k.kernel
        .view()
        .session::<SearchState>(id)
        .unwrap()
        .response()
        .cloned()
        .expect("a response")
}

fn q(query: &str) -> Value {
    json!({ "query": query })
}

fn subjects(k: &mut TestKernel, id: SessionId, request: Value) -> Vec<String> {
    search(k, id, request)
        .hits
        .into_iter()
        .map(|h| h.subject)
        .collect()
}

fn changed(k: &mut TestKernel, id: SessionId, reason: &str) {
    k.kernel
        .dispatch(
            CommandRequest::new("status.repoChanged", Origin::Ui)
                .on_repo(id)
                .with_params(json!({ "reason": reason })),
        )
        .unwrap();
    k.settle();
}

#[test]
fn indexes_a_real_history_and_finds_by_subject_body_and_author() {
    let repo = repo();
    commit(
        &repo,
        "src/net/fetch.ts",
        "Retry the fetch after a timeout",
        Some("Uses exponential backoff between attempts."),
        None,
    );
    commit(&repo, "docs/readme.md", "docs: describe the readme", None, None);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    assert_eq!(
        subjects(&mut k, id, q("retry fetch")),
        ["Retry the fetch after a timeout"]
    );
    // The body line, which `git log --format` delivers after the subject.
    assert_eq!(
        subjects(&mut k, id, q("exponential")),
        ["Retry the fetch after a timeout"]
    );
    // The author's name.
    assert_eq!(subjects(&mut k, id, q("silva")).len(), 2);
    assert_eq!(search(&mut k, id, q("retry")).status.indexed_commits, 2);
}

#[test]
fn finds_a_commit_by_the_id_git_printed_and_by_a_branch_name() {
    let repo = repo();
    commit(&repo, "a.txt", "first commit", None, None);
    let second = commit(&repo, "b.txt", "second commit", None, None);
    repo.git(&["branch", "release-train"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let by_id = search(&mut k, id, q(&second[..10]));
    assert_eq!(by_id.hits[0].object_id.as_str(), second);
    assert!(by_id.hits[0].matched_by.contains(&SearchSignal::Exact));
    let by_ref = search(&mut k, id, q("release-train"));
    assert_eq!(by_ref.hits[0].object_id.as_str(), second);
}

#[test]
fn reads_only_the_new_commits_after_a_change_through_a_real_no_walk_log() {
    let repo = repo();
    for i in 0..5 {
        commit(
            &repo,
            &format!("f{i}.txt"),
            &format!("old commit number {i}"),
            None,
            None,
        );
    }
    let mut k = kernel();
    let id = open(&mut k, &repo);
    assert_eq!(search(&mut k, id, q("old")).status.indexed_commits, 5);
    let logs_before = k
        .runner
        .calls()
        .iter()
        .filter(|a| a.iter().any(|x| x == "log") && !a.iter().any(|x| x == "bisect"))
        .count();
    // Two new commits: both ids must reach the one `--no-walk` read, not only the first.
    let added = commit(&repo, "new.txt", "zebra stripes in the grid", None, None);
    let added2 = commit(&repo, "new2.txt", "giraffe spots in the grid", None, None);
    changed(&mut k, id, "operation");
    let response = search(&mut k, id, q("zebra"));
    assert_eq!(
        response
            .hits
            .iter()
            .map(|h| h.object_id.as_str().to_owned())
            .collect::<Vec<_>>(),
        std::slice::from_ref(&added)
    );
    assert_eq!(search(&mut k, id, q("giraffe")).hits.len(), 1);
    // The older commits are still there, and nothing was indexed twice.
    assert_eq!(response.status.indexed_commits, 7);
    assert_eq!(search(&mut k, id, q("old")).hits.len(), 5);
    // The refresh was one `--no-walk` read of exactly the one new commit, not a second window read.
    let calls = k.runner.calls();
    let new_logs: Vec<_> = calls
        .iter()
        .filter(|a| a.iter().any(|x| x == "log") && !a.iter().any(|x| x == "bisect"))
        .skip(logs_before)
        .collect();
    assert_eq!(new_logs.len(), 1);
    assert!(
        new_logs[0].iter().any(|a| a == "--no-walk=unsorted")
            && new_logs[0].contains(&added)
            && new_logs[0].contains(&added2)
    );
}

#[test]
fn forgets_a_commit_that_a_reset_removed() {
    let repo = repo();
    commit(&repo, "a.txt", "keep this one", None, None);
    commit(&repo, "b.txt", "drop this one", None, None);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    assert_eq!(subjects(&mut k, id, q("drop")), ["drop this one"]);
    repo.git(&["reset", "-q", "--hard", "HEAD~1"]).unwrap();
    changed(&mut k, id, "operation");
    assert!(subjects(&mut k, id, q("drop")).is_empty());
    assert_eq!(subjects(&mut k, id, q("keep")), ["keep this one"]);
}

#[test]
fn other_branches_are_searched_only_in_the_all_branches_scope() {
    let repo = repo();
    commit(&repo, "a.txt", "main work", None, None);
    repo.git(&["checkout", "-q", "-b", "side"]).unwrap();
    commit(&repo, "side.txt", "zebra stripes on a side branch", None, None);
    repo.git(&["checkout", "-q", "main"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    assert!(subjects(&mut k, id, q("zebra")).is_empty());
    assert_eq!(
        subjects(&mut k, id, json!({ "query": "zebra", "scope": "all-branches" })),
        ["zebra stripes on a side branch"]
    );
}

#[test]
fn narrows_by_path_with_gits_own_pathspec() {
    let repo = repo();
    commit(
        &repo,
        "src/net/fetch.ts",
        "retry in the network layer",
        None,
        None,
    );
    commit(
        &repo,
        "src/ui/button.tsx",
        "retry in the user interface",
        None,
        None,
    );
    let mut k = kernel();
    let id = open(&mut k, &repo);
    assert_eq!(
        subjects(&mut k, id, q("retry path:src/net")),
        ["retry in the network layer"]
    );
    assert_eq!(
        subjects(&mut k, id, q("retry path:src/ui")),
        ["retry in the user interface"]
    );
    let mut both = subjects(&mut k, id, q("retry path:src"));
    both.sort();
    assert_eq!(
        both,
        ["retry in the network layer", "retry in the user interface"]
    );
}

#[test]
fn filters_by_author_and_date_and_lists_a_filter_only_query_newest_first() {
    let repo = repo();
    // Dates weeks apart, so the day filters hold in every time zone and "newest first" is not a same-second tie.
    commit(&repo, "a.txt", "first", None, Some("2026-01-02T12:00:00Z"));
    commit(&repo, "b.txt", "second", None, Some("2026-01-20T12:00:00Z"));
    let mut k = kernel();
    let id = open(&mut k, &repo);
    assert_eq!(subjects(&mut k, id, q("author:ana")), ["second", "first"]);
    assert!(subjects(&mut k, id, q("author:someone-else")).is_empty());
    assert_eq!(subjects(&mut k, id, q("author:ana since:2026-01-10")), ["second"]);
    assert_eq!(subjects(&mut k, id, q("author:ana until:2026-01-10")), ["first"]);
    assert!(subjects(&mut k, id, q("first until:2000-01-01")).is_empty());
}

#[test]
fn finds_multilingual_commit_messages_end_to_end() {
    let repo = repo();
    commit(&repo, "a.txt", "検索機能を追加", None, None);
    commit(&repo, "b.txt", "Réparer le bogue de connexion", None, None);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    assert_eq!(subjects(&mut k, id, q("検索")), ["検索機能を追加"]);
    assert_eq!(
        subjects(&mut k, id, q("réparer")),
        ["Réparer le bogue de connexion"]
    );
}

#[test]
fn a_repository_without_commits_answers_no_results_instead_of_an_error() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let response = search(&mut k, id, q("anything"));
    assert!(response.hits.is_empty());
    assert_eq!(response.status.indexed_commits, 0);
    assert!(k
        .kernel
        .view()
        .session::<SearchState>(id)
        .unwrap()
        .error()
        .is_none());
}

#[test]
fn runs_the_semantic_signal_over_real_commits() {
    let repo = repo();
    commit(&repo, "a.txt", "Revert \"add quick filter bar\"", None, None);
    commit(&repo, "b.txt", "feat: add dark theme toggle", None, None);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    assert!(subjects(&mut k, id, q("undo previous work")).is_empty());
    let response = search(
        &mut k,
        id,
        json!({ "query": "undo previous work", "semantic": true }),
    );
    assert_eq!(response.hits[0].subject, "Revert \"add quick filter bar\"");
    assert_eq!(response.hits[0].matched_by, [SearchSignal::Semantic]);
}

// ------------------------------------------------------------------------------------------------ kernel rules

#[test]
fn a_working_tree_or_config_change_keeps_the_index_without_any_git_read() {
    let repo = repo();
    commit(&repo, "a.txt", "retry once", None, None);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    search(&mut k, id, q("retry"));
    let before = k.runner.calls().len();
    changed(&mut k, id, "worktree");
    changed(&mut k, id, "config");
    let mid = k.runner.calls().len();
    search(&mut k, id, q("retry"));
    let calls = k.runner.calls();
    // Neither the index nor the ref list was read again (status refreshes are the status feature's own).
    assert!(
        !calls[mid..].iter().any(|a| a
            .iter()
            .any(|x| x == "rev-list" || x == "log" || x == "for-each-ref")),
        "{:?}",
        &calls[before..]
    );
}

#[test]
fn only_the_newest_of_overlapping_searches_shows() {
    let repo = repo();
    commit(&repo, "a.txt", "retry once", None, None);
    commit(&repo, "b.txt", "theme toggle", None, None);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    for query in ["retry", "readme", "theme"] {
        k.kernel
            .dispatch(
                CommandRequest::new("search.run", Origin::Ui)
                    .on_repo(id)
                    .with_params(q(query)),
            )
            .unwrap();
    }
    assert!(k.settle());
    let state = k.kernel.view().session::<SearchState>(id).unwrap().clone();
    assert_eq!(state.response().unwrap().hits[0].subject, "theme toggle");
}

#[test]
fn searching_is_read_only_and_never_announces_a_repository_change() {
    let repo = repo();
    commit(&repo, "a.txt", "retry once", None, None);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    search(&mut k, id, json!({ "query": "retry", "semantic": true }));
    search(&mut k, id, q("author:ana"));
    // Every command it ran was a read of history, refs or config.
    let calls = k.runner.calls();
    let search_calls: Vec<_> = calls
        .iter()
        .filter(|a| {
            a.iter()
                .any(|x| x == "rev-list" || x == "log" || x == "for-each-ref")
        })
        .collect();
    assert!(!search_calls.is_empty());
    assert!(calls.iter().all(|a| !a
        .iter()
        .any(|x| ["commit", "add", "checkout", "reset", "push", "fetch"].contains(&x.as_str()))));
    assert_eq!(k.kernel.follow_up_errors().len(), 0);
    let _ = DONE_EVENT;
}

#[test]
fn a_parked_tab_gives_the_index_back_and_still_searches_when_it_is_back() {
    let (a, b) = (repo(), repo());
    commit(&a, "a.txt", "retry once", None, None);
    commit(&b, "b.txt", "other", None, None);
    let mut k = kernel();
    let first = open(&mut k, &a);
    search(&mut k, first, q("retry"));
    assert_eq!(
        k.kernel
            .view()
            .session::<SearchState>(first)
            .unwrap()
            .indexed(SearchScope::CurrentBranch),
        1
    );
    open(&mut k, &b);
    k.clock.advance(gx_feature_workspace::PARK_RELEASE_MS);
    assert!(k.settle());
    assert_eq!(
        k.kernel
            .view()
            .session::<SearchState>(first)
            .unwrap()
            .indexed(SearchScope::CurrentBranch),
        0
    );
    assert_eq!(subjects(&mut k, first, q("retry")), ["retry once"]);
}

#[test]
fn a_hostile_request_is_bounded_before_it_reaches_the_engine() {
    let repo = repo();
    commit(&repo, "a.txt", "retry once", None, None);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    // Wrong types everywhere: no panic, no error, an empty-ish answer.
    let response = search(
        &mut k,
        id,
        json!({ "query": 42, "scope": { "x": 1 }, "limit": "many", "matchCase": "yes", "extra": [1, 2, 3] }),
    );
    assert!(response.hits.is_empty());
    // A giant query is cut and said so.
    let long = "retry ".repeat(300);
    let response = search(&mut k, id, json!({ "query": long, "limit": 1e12 }));
    assert!(response.hits.len() <= 200);
    assert!(!response.notices.is_empty());
    // A non-object request is an empty request.
    assert!(search(&mut k, id, json!("retry")).hits.is_empty());
}

#[test]
fn only_a_job_may_post_a_search_answer() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let forged = k.kernel.dispatch(
        CommandRequest::new("search.done", Origin::Ui)
            .on_repo(id)
            .with_params(json!({ "seq": 1, "response": null, "error": "x" })),
    );
    assert_eq!(forged, Err(gx_kernel::CommandError::Forbidden));
}
