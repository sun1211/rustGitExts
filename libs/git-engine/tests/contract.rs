// Integration-test file: failing loudly is the intended behaviour, so the product-code lints against
// unwrap/expect/panic are relaxed here only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Engine contract suite (P1-10): every `GitRepository` member against a REAL repository made by `TempRepo`,
//! run through the real `git` binary (`ProcessGitRunner`). Each scenario is built with plain git commands, and the
//! expected values are what git itself reports for that scenario.

use gx_contracts::{CancelToken, GitOutput, GitRequest, GitRunError, GitRunner, GitRunnerInfo, GitStream};
use gx_git_commands::commands::read::{
    ConfigScope, DescribeOptions, DiffFileOptions, DiffOptions, LogOptions, LsTreeOptions, RefsFilter,
    StatusOptions,
};
use gx_git_commands::{mutate_command, read_command};
use gx_git_engine::{
    BlameRequest, CliGitRepository, DiffRequest, EngineCapabilityLevel, EngineFeature, GitRepository,
    OperationResultKind, OperationSink,
};
use gx_git_model::{try_parse_object_id, GitExtError, RefKind, RepoState};
use gx_git_parsers::TreeEntryKind;
use gx_test_support::{ProcessGitRunner, TempRepo};
use std::ffi::OsString;
use std::sync::Arc;

/// The real runner plus the repository's isolated environment (own HOME, no global config, fixed identity).
struct IsolatedGit {
    inner: ProcessGitRunner,
    env: Vec<(OsString, OsString)>,
}

impl GitRunner for IsolatedGit {
    fn run(&self, req: &GitRequest, cancel: &CancelToken) -> Result<GitOutput, GitRunError> {
        self.inner.run(&self.with_env(req), cancel)
    }
    fn stream(
        &self,
        req: &GitRequest,
        cancel: &CancelToken,
        sink: GitStream<'_>,
    ) -> Result<gx_contracts::ExitStatus, GitRunError> {
        self.inner.stream(&self.with_env(req), cancel, sink)
    }
    fn info(&self) -> GitRunnerInfo {
        self.inner.info()
    }
}

impl IsolatedGit {
    /// The isolation first, so the module's own read environment (GIT_OPTIONAL_LOCKS, LC_ALL) still wins.
    fn with_env(&self, req: &GitRequest) -> GitRequest {
        let mut env = self.env.clone();
        env.extend(req.env.clone());
        GitRequest { env, ..req.clone() }
    }
}

fn engine(repo: &TempRepo) -> CliGitRepository {
    let env = repo
        .env()
        .into_iter()
        .map(|(k, v)| (OsString::from(k), OsString::from(v)))
        .collect();
    CliGitRepository::new(
        Arc::new(IsolatedGit {
            inner: ProcessGitRunner,
            env,
        }),
        repo.path().to_path_buf(),
    )
}

/// `main` with two commits (a.txt "one", b.txt "two") and a lightweight tag `v1` on the second.
fn history() -> TempRepo {
    let repo = TempRepo::new().expect("temp repo");
    repo.commit_file("a.txt", "one\n", "first").expect("commit");
    repo.commit_file("b.txt", "two\n", "second").expect("commit");
    repo.git(&["tag", "v1"]).expect("tag");
    repo
}

fn id(text: &str) -> gx_git_model::ObjectId {
    try_parse_object_id(text).expect("valid object id")
}

/// Leaves the repository in a merge conflict on `a.txt` (main says "main", topic says "topic").
fn merge_conflict() -> TempRepo {
    let repo = TempRepo::new().expect("temp repo");
    repo.commit_file("a.txt", "base\n", "base").expect("commit");
    repo.git(&["checkout", "-q", "-b", "topic"]).expect("branch");
    repo.commit_file("a.txt", "topic\n", "topic change")
        .expect("commit");
    repo.git(&["checkout", "-q", "main"]).expect("checkout");
    repo.commit_file("a.txt", "main\n", "main change")
        .expect("commit");
    // The merge stops on the conflict, so git exits 1: that is the scenario, not a failure.
    assert!(repo.git(&["merge", "topic"]).is_err());
    repo
}

#[test]
fn contract_capabilities_and_working_dir() {
    let repo = history();
    let e = engine(&repo);
    assert_eq!(e.working_dir(), repo.path());
    assert!(EngineFeature::ALL
        .iter()
        .all(|f| e.capabilities().level(*f) == EngineCapabilityLevel::Full));
}

#[test]
fn contract_get_state_clean_merging_and_rebasing() {
    assert_eq!(engine(&history()).get_state().unwrap(), RepoState::Clean);
    // Merge stopped on a conflict.
    assert_eq!(
        engine(&merge_conflict()).get_state().unwrap(),
        RepoState::Merging { has_conflicts: true }
    );
    // Rebase stopped on a conflict.
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "base\n", "base").unwrap();
    repo.git(&["checkout", "-q", "-b", "topic"]).unwrap();
    repo.commit_file("a.txt", "topic\n", "topic change").unwrap();
    repo.git(&["checkout", "-q", "main"]).unwrap();
    repo.commit_file("a.txt", "main\n", "main change").unwrap();
    repo.git(&["checkout", "-q", "topic"]).unwrap();
    assert!(repo.git(&["rebase", "main"]).is_err());
    assert_eq!(
        engine(&repo).get_state().unwrap(),
        RepoState::Rebasing {
            step: 0,
            total: 0,
            has_conflicts: true
        }
    );
}

#[test]
fn contract_get_state_cherry_pick_and_bisect() {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "base\n", "base").unwrap();
    repo.git(&["checkout", "-q", "-b", "topic"]).unwrap();
    let topic = repo.commit_file("a.txt", "topic\n", "topic change").unwrap();
    repo.git(&["checkout", "-q", "main"]).unwrap();
    repo.commit_file("a.txt", "main\n", "main change").unwrap();
    assert!(repo.git(&["cherry-pick", &topic]).is_err());
    assert_eq!(
        engine(&repo).get_state().unwrap(),
        RepoState::CherryPicking { has_conflicts: true }
    );
    repo.git(&["cherry-pick", "--abort"]).unwrap();
    // `bisect start` alone, before any mark, already counts as bisecting.
    repo.git(&["bisect", "start"]).unwrap();
    assert_eq!(engine(&repo).get_state().unwrap(), RepoState::Bisecting);
}

#[test]
fn contract_read_revisions_newest_first_in_one_batch() {
    let repo = history();
    let mut batches = Vec::new();
    engine(&repo)
        .read_revisions(&LogOptions::default(), &CancelToken::new(), &mut |b| {
            batches.push(b)
        })
        .unwrap();
    assert_eq!(batches.len(), 1);
    let subjects: Vec<&str> = batches[0].iter().map(|r| r.subject.as_str()).collect();
    assert_eq!(subjects, ["second", "first"]);
    assert_eq!(batches[0][0].author.as_deref(), Some("E2E Tester"));
    assert_eq!(
        batches[0][0].object_id.as_str(),
        repo.git(&["rev-parse", "HEAD"]).unwrap()
    );
    // The newest commit's parent is the first commit.
    assert_eq!(
        batches[0][0]
            .parent_ids
            .as_ref()
            .map(|p| p[0].as_str().to_string()),
        Some(repo.git(&["rev-parse", "HEAD~1"]).unwrap())
    );
}

#[test]
fn contract_open_revision_stream_pages_through_the_history_then_is_exhausted() {
    let repo = history();
    let stream = engine(&repo)
        .open_revision_stream(&LogOptions::default())
        .expect("the cli engine streams")
        .unwrap();
    assert_eq!(stream.read(1).unwrap()[0].subject, "second");
    assert!(!stream.is_exhausted());
    let rest = stream.read(10).unwrap();
    assert_eq!(
        rest.iter().map(|r| r.subject.as_str()).collect::<Vec<_>>(),
        ["first"]
    );
    assert!(stream.is_exhausted());
    stream.close();
}

#[test]
fn contract_open_revision_stream_reports_git_failure_with_stderr() {
    // An empty repository has no commits: `git log` exits 128.
    let repo = TempRepo::new().unwrap();
    let stream = engine(&repo)
        .open_revision_stream(&LogOptions::default())
        .unwrap()
        .unwrap();
    let err = stream.read(5).expect_err("no commits yet");
    assert!(
        matches!(&err, GitExtError::Git { exit_code: 128, stderr, .. } if stderr.contains("does not have any commits")),
        "{err:?}"
    );
}

#[test]
fn contract_get_refs_lists_branches_and_tags_with_their_kinds() {
    let repo = history();
    repo.git(&["branch", "feature"]).unwrap();
    let refs = engine(&repo).get_refs(RefsFilter::All).unwrap();
    let find = |name: &str| {
        refs.iter()
            .find(|r| r.name == name)
            .unwrap_or_else(|| panic!("no ref {name}: {refs:?}"))
    };
    assert_eq!(find("main").kind, RefKind::Head);
    assert_eq!(find("feature").kind, RefKind::Head);
    assert_eq!(find("v1").kind, RefKind::Tag);
    assert_eq!(
        find("v1").object_id.as_str(),
        repo.git(&["rev-parse", "HEAD"]).unwrap()
    );
    // The filter narrows it.
    let tags = engine(&repo).get_refs(RefsFilter::Tags).unwrap();
    assert_eq!(tags.len(), 1);
}

#[test]
fn contract_get_status_reports_modified_and_untracked_files() {
    let repo = history();
    repo.write("a.txt", "changed\n").unwrap();
    repo.write("new.txt", "fresh\n").unwrap();
    let status = engine(&repo).get_status(&StatusOptions::default()).unwrap();
    let a = status.iter().find(|s| s.name == "a.txt").expect("a.txt");
    assert!(a.is_tracked && a.is_changed && !a.is_new);
    let new = status.iter().find(|s| s.name == "new.txt").expect("new.txt");
    assert!(!new.is_tracked && new.is_new);
    // Without untracked files only the modification remains.
    let tracked_only = engine(&repo)
        .get_status(&StatusOptions {
            include_untracked: false,
            ..StatusOptions::default()
        })
        .unwrap();
    assert_eq!(tracked_only.len(), 1);
}

#[test]
fn contract_get_changed_files_and_diff_stat_between_two_revisions() {
    let repo = history();
    let range = DiffOptions {
        from_revision: Some("HEAD~1".into()),
        to_revision: Some("HEAD".into()),
        ..DiffOptions::default()
    };
    let files = engine(&repo).get_changed_files(&range).unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].name, "b.txt");
    assert!(files[0].is_new);
    let stat = engine(&repo).get_diff_stat(&range).unwrap();
    assert_eq!(stat.len(), 1);
    assert_eq!(
        (stat[0].path.as_str(), stat[0].added, stat[0].removed),
        ("b.txt", Some(1), Some(0))
    );
}

#[test]
fn contract_get_diff_returns_the_patch_of_a_working_tree_change_and_of_an_untracked_file() {
    let repo = history();
    repo.write("a.txt", "uno\n").unwrap();
    let patch = engine(&repo)
        .get_diff(&DiffRequest {
            path: "a.txt".into(),
            options: DiffFileOptions::default(),
        })
        .unwrap()
        .patch;
    assert!(patch.contains("-one\n") && patch.contains("+uno\n"), "{patch}");
    // An untracked file is diffed against /dev/null; git exits 1 for "differs", which is accepted.
    repo.write("new.txt", "fresh\n").unwrap();
    let untracked = engine(&repo)
        .get_diff(&DiffRequest {
            path: "new.txt".into(),
            options: DiffFileOptions {
                no_index: true,
                ..DiffFileOptions::default()
            },
        })
        .unwrap()
        .patch;
    assert!(untracked.contains("+fresh"), "{untracked}");
}

#[test]
fn contract_get_blame_attributes_each_line_to_its_commit() {
    let repo = history();
    let first = repo.git(&["rev-parse", "HEAD~1"]).unwrap();
    let blame = engine(&repo)
        .get_blame(&BlameRequest {
            path: "a.txt".into(),
            revision: None,
        })
        .unwrap();
    assert_eq!(blame.len(), 1);
    assert_eq!(blame[0].object_id.as_str(), first);
    assert_eq!(blame[0].author, "E2E Tester");
    assert_eq!(blame[0].final_line_number, 1);
}

#[test]
fn contract_get_file_content_returns_the_bytes_at_a_revision() {
    let repo = history();
    repo.write("a.txt", "working copy differs\n").unwrap();
    assert_eq!(engine(&repo).get_file_content("HEAD", "a.txt").unwrap(), b"one\n");
    assert!(engine(&repo).get_file_content("HEAD", "missing.txt").is_err());
}

#[test]
fn contract_get_conflicts_and_conflicted_file_paths_during_a_merge() {
    let repo = merge_conflict();
    let paths = engine(&repo).get_conflicted_file_paths().unwrap();
    assert_eq!(paths.iter().map(|p| p.as_str()).collect::<Vec<_>>(), ["a.txt"]);
    let conflicts = engine(&repo).get_conflicts().unwrap();
    assert_eq!(conflicts.len(), 1);
    let blob = |rev: &str| repo.git(&["rev-parse", &format!("{rev}:a.txt")]).unwrap();
    // Stage 1 = common ancestor, 2 = ours (main), 3 = theirs (topic).
    assert_eq!(
        conflicts[0].base.as_ref().unwrap().object_id.as_str(),
        blob("main~1")
    );
    assert_eq!(
        conflicts[0].local.as_ref().unwrap().object_id.as_str(),
        blob("main")
    );
    assert_eq!(
        conflicts[0].remote.as_ref().unwrap().object_id.as_str(),
        blob("topic")
    );
    // A clean repository has none.
    assert!(engine(&history()).get_conflicts().unwrap().is_empty());
}

#[test]
fn contract_get_reflog_lists_head_movements_newest_first() {
    let repo = history();
    let entries = engine(&repo).get_reflog("HEAD").unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].selector, "HEAD@{0}");
    assert!(
        entries[0].message.starts_with("commit: second"),
        "{}",
        entries[0].message
    );
    assert_eq!(
        entries[0].object_id.as_str(),
        repo.git(&["rev-parse", "HEAD"]).unwrap()
    );
}

#[test]
fn contract_get_submodules_reports_a_registered_submodule_with_its_url() {
    let repo = history();
    // The submodule's own repository lives next to the working tree.
    let sub = repo.path().parent().unwrap().join("sub-origin");
    std::fs::create_dir_all(&sub).unwrap();
    let sub_git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(&sub)
            .envs(repo.env())
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    };
    sub_git(&["init", "-q", "-b", "main"]);
    sub_git(&["config", "user.email", "e2e@example.com"]);
    sub_git(&["config", "user.name", "E2E Tester"]);
    std::fs::write(sub.join("s.txt"), "s").unwrap();
    sub_git(&["add", "."]);
    sub_git(&["commit", "-q", "-m", "sub first"]);
    let url = sub.to_string_lossy().into_owned();
    repo.git(&[
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "add",
        "-q",
        &url,
        "libs/sub",
    ])
    .unwrap();
    let submodules = engine(&repo).get_submodules().unwrap();
    assert_eq!(submodules.len(), 1);
    assert_eq!(submodules[0].path.as_str(), "libs/sub");
    assert_eq!(submodules[0].url.as_deref(), Some(url.as_str()));
    assert_eq!(submodules[0].commit_id.as_str(), sub_head(&sub, &repo));
}

/// The submodule origin's HEAD id, read with plain git.
fn sub_head(sub: &std::path::Path, repo: &TempRepo) -> String {
    let out = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(sub)
        .envs(repo.env())
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn contract_get_worktrees_lists_the_main_and_a_linked_worktree() {
    let repo = history();
    let linked = repo.path().parent().unwrap().join("linked-wt");
    repo.git(&[
        "worktree",
        "add",
        "-q",
        "-b",
        "wt-branch",
        &linked.to_string_lossy(),
    ])
    .unwrap();
    let trees = engine(&repo).get_worktrees().unwrap();
    assert_eq!(trees.len(), 2);
    assert_eq!(trees[0].branch.as_deref(), Some("main"));
    let second = &trees[1];
    assert_eq!(second.branch.as_deref(), Some("wt-branch"));
    assert!(!second.is_bare && !second.is_detached);
}

#[test]
fn contract_get_merge_base_of_two_diverged_branches() {
    let repo = history();
    let fork = repo.git(&["rev-parse", "HEAD"]).unwrap();
    repo.git(&["checkout", "-q", "-b", "feature"]).unwrap();
    repo.commit_file("f.txt", "f\n", "feature work").unwrap();
    repo.git(&["checkout", "-q", "main"]).unwrap();
    repo.commit_file("m.txt", "m\n", "main work").unwrap();
    let base = engine(&repo)
        .get_merge_base(&["main".into(), "feature".into()])
        .unwrap();
    assert_eq!(base.map(|b| b.as_str().to_string()), Some(fork));
    // Two unrelated histories have no merge base: exit 1 is "none", not an error.
    repo.git(&["checkout", "-q", "--orphan", "other"]).unwrap();
    repo.commit_file("o.txt", "o\n", "orphan").unwrap();
    assert_eq!(
        engine(&repo)
            .get_merge_base(&["main".into(), "other".into()])
            .unwrap(),
        None
    );
}

#[test]
fn contract_get_current_branch_and_detached_head() {
    let repo = history();
    assert_eq!(
        engine(&repo).get_current_branch().unwrap(),
        Some("main".to_string())
    );
    repo.git(&["checkout", "-q", "--detach"]).unwrap();
    assert_eq!(engine(&repo).get_current_branch().unwrap(), None);
}

#[test]
fn contract_get_revision_with_and_without_a_note_and_for_an_unknown_id() {
    let repo = history();
    let head = id(&repo.git(&["rev-parse", "HEAD"]).unwrap());
    let plain = engine(&repo).get_revision(&head).unwrap().expect("found");
    assert_eq!(
        (plain.subject.as_str(), plain.notes.as_deref()),
        ("second", Some(""))
    );
    repo.git(&["notes", "add", "-m", "Reviewed by me", "HEAD"])
        .unwrap();
    let noted = engine(&repo).get_revision(&head).unwrap().expect("found");
    assert_eq!(noted.notes.as_deref(), Some("Reviewed by me"));
    // An id that is no commit: git fails, which is an error, not "found".
    assert!(engine(&repo).get_revision(&id(&"1".repeat(40))).is_err());
}

#[test]
fn contract_get_remotes_with_a_distinct_push_url_and_a_color() {
    let repo = history();
    repo.git(&["remote", "add", "origin", "https://example.com/r.git"])
        .unwrap();
    repo.git(&[
        "remote",
        "set-url",
        "--push",
        "origin",
        "https://push.example.com/r.git",
    ])
    .unwrap();
    repo.git(&["config", "remote.origin.color", "red"]).unwrap();
    let remotes = engine(&repo).get_remotes().unwrap();
    assert_eq!(remotes.len(), 1);
    assert_eq!(remotes[0].name, "origin");
    assert_eq!(remotes[0].fetch_url, "https://example.com/r.git");
    assert_eq!(
        remotes[0].push_url.as_deref(),
        Some("https://push.example.com/r.git")
    );
    assert_eq!(remotes[0].color.as_deref(), Some("red"));
    assert!(engine(&TempRepo::new().unwrap())
        .get_remotes()
        .unwrap()
        .is_empty());
}

#[test]
fn contract_get_stashes_lists_a_stash_with_its_message() {
    let repo = history();
    repo.write("a.txt", "wip\n").unwrap();
    repo.git(&["stash", "push", "-q", "-m", "work in progress"])
        .unwrap();
    let stashes = engine(&repo).get_stashes().unwrap();
    assert_eq!(stashes.len(), 1);
    assert_eq!(stashes[0].index, 0);
    assert!(
        stashes[0].message.contains("work in progress"),
        "{}",
        stashes[0].message
    );
    assert_eq!(
        stashes[0].object_id.as_str(),
        repo.git(&["rev-parse", "stash@{0}"]).unwrap()
    );
}

/// `main` pushed to a bare repository next to the working tree, with one more local commit (ahead 1, behind 0).
fn tracking() -> TempRepo {
    let repo = history();
    let bare = repo.path().parent().unwrap().join("remote.git");
    std::fs::create_dir_all(&bare).unwrap();
    let out = std::process::Command::new("git")
        .args(["init", "-q", "--bare", "-b", "main"])
        .current_dir(&bare)
        .envs(repo.env())
        .output()
        .unwrap();
    assert!(out.status.success());
    repo.git(&["remote", "add", "origin", &bare.to_string_lossy()])
        .unwrap();
    repo.git(&["push", "-q", "-u", "origin", "main"]).unwrap();
    repo.commit_file("c.txt", "three\n", "third").unwrap();
    repo
}

#[test]
fn contract_get_branch_tracking_and_ahead_behind() {
    let repo = tracking();
    let tracking = engine(&repo).get_branch_tracking().unwrap();
    let main = tracking.iter().find(|t| t.name == "main").expect("main");
    assert_eq!(main.upstream.as_deref(), Some("origin/main"));
    assert_eq!((main.ahead, main.behind), (1, 0));
    let counts = engine(&repo)
        .get_ahead_behind("main", "origin/main")
        .unwrap()
        .expect("counts");
    assert_eq!((counts.ahead, counts.behind), (1, 0));
    // A branch that does not exist has no counts (git exits 128).
    assert_eq!(
        engine(&repo).get_ahead_behind("nope", "origin/main").unwrap(),
        None
    );
}

#[test]
fn contract_get_ignored_directories_lists_whole_ignored_folders() {
    let repo = TempRepo::new().unwrap();
    repo.write(".gitignore", "dist/\n").unwrap();
    repo.write("dist/out/a.js", "x").unwrap();
    repo.git(&["add", ".gitignore"]).unwrap();
    repo.git(&["commit", "-q", "-m", "ignore"]).unwrap();
    assert_eq!(engine(&repo).get_ignored_directories().unwrap(), ["dist"]);
}

#[test]
fn contract_containing_queries_for_branches_tags_and_all_refs() {
    let repo = tracking();
    let first = repo.git(&["rev-parse", "HEAD~2"]).unwrap();
    let third = repo.git(&["rev-parse", "HEAD"]).unwrap();
    let e = engine(&repo);
    // The first commit is in main and in the remote-tracking branch; the third only in main.
    assert_eq!(
        e.get_branches_containing(&first, false).unwrap(),
        ["refs/heads/main"]
    );
    let with_remote = e.get_branches_containing(&first, true).unwrap();
    assert!(
        with_remote.iter().any(|b| b.contains("origin/main")),
        "{with_remote:?}"
    );
    assert_eq!(
        e.get_branches_containing(&third, true).unwrap(),
        ["refs/heads/main"]
    );
    // v1 is on the second commit, so the first is contained in it, the third is not.
    assert_eq!(e.get_tags_containing(&first).unwrap(), ["v1"]);
    assert!(e.get_tags_containing(&third).unwrap().is_empty());
    let refs = e.get_refs_containing(&first).unwrap();
    assert!(
        refs.contains(&"refs/heads/main".to_string()) && refs.contains(&"refs/tags/v1".to_string()),
        "{refs:?}"
    );
    // OPEN FINDING (as in $SRC): for an unknown commit `for-each-ref --contains` exits 129 ("no such commit"), and only
    // exit 128 is accepted, so the read is an error. Pinned so a change is deliberate.
    let err = e
        .get_refs_containing(&"1".repeat(40))
        .expect_err("unknown commit");
    assert!(matches!(err, GitExtError::Git { exit_code: 129, .. }), "{err:?}");
}

#[test]
fn contract_get_describe_by_tag_and_without_a_tag() {
    let repo = history();
    let e = engine(&repo);
    // Plain `describe` only knows annotated tags; v1 is lightweight.
    assert_eq!(e.get_describe("HEAD", &DescribeOptions::default()).unwrap(), None);
    assert_eq!(
        e.get_describe(
            "HEAD",
            &DescribeOptions {
                tags: true,
                always: false
            }
        )
        .unwrap(),
        Some("v1".to_string())
    );
    let first = repo.git(&["rev-parse", "--short", "HEAD~1"]).unwrap();
    let described = e
        .get_describe(
            "HEAD~1",
            &DescribeOptions {
                tags: false,
                always: true,
            },
        )
        .unwrap()
        .unwrap();
    assert!(described.starts_with(&first[..7]), "{described} vs {first}");
}

#[test]
fn contract_get_tree_lists_one_level_and_recursively() {
    let repo = history();
    repo.commit_file("dir/deep.txt", "d\n", "deep").unwrap();
    let e = engine(&repo);
    let top = e.get_tree("HEAD", &LsTreeOptions::default()).unwrap();
    let names: Vec<&str> = top.iter().map(|t| t.path.as_str()).collect();
    assert_eq!(names, ["a.txt", "b.txt", "dir"]);
    assert_eq!(top[2].kind, TreeEntryKind::Tree);
    assert_eq!(top[0].kind, TreeEntryKind::Blob);
    let all = e
        .get_tree(
            "HEAD",
            &LsTreeOptions {
                recursive: true,
                path: None,
            },
        )
        .unwrap();
    assert!(all.iter().any(|t| t.path.as_str() == "dir/deep.txt"));
}

#[test]
fn contract_get_config_entries_by_scope() {
    let repo = history();
    let local = engine(&repo)
        .get_config_entries(Some(ConfigScope::Local))
        .unwrap();
    let email = local.iter().find(|c| c.key == "user.email").expect("user.email");
    assert_eq!(email.value, "e2e@example.com");
    // REAL git output keeps the origin (P1-10 finding: $SRC lost it) and adds no bogus entry per origin token.
    assert_eq!(email.origin.as_deref(), Some("file:.git/config"));
    assert!(local.iter().all(|c| !c.key.starts_with("file:")), "{local:?}");
    // The whole layered list holds it too.
    let all = engine(&repo).get_config_entries(None).unwrap();
    assert!(all
        .iter()
        .any(|c| c.key == "user.name" && c.value == "E2E Tester"));
    // OPEN FINDING (as in $SRC): `config --list --global` on a MISSING global file exits 128, and only exit 1 is
    // accepted, so the read fails. Pinned here so a change is deliberate; callers must treat it as "no global config".
    let err = engine(&repo)
        .get_config_entries(Some(ConfigScope::Global))
        .expect_err("missing global file");
    assert!(matches!(err, GitExtError::Git { exit_code: 128, .. }), "{err:?}");
    // Once the file exists the scope answers.
    repo.git(&["config", "--global", "core.editor", "vi"]).unwrap();
    let global = engine(&repo)
        .get_config_entries(Some(ConfigScope::Global))
        .unwrap();
    assert!(global.iter().any(|c| c.key == "core.editor" && c.value == "vi"));
}

#[test]
fn contract_fill_credential_asks_git_s_credential_helper() {
    let repo = history();
    // A helper that answers at once, so no prompt is needed (GIT_TERMINAL_PROMPT=0 in the isolated env).
    repo.git(&[
        "config",
        "credential.helper",
        "!f() { echo username=alice; echo password=secret; }; f",
    ])
    .unwrap();
    let credential = engine(&repo)
        .fill_credential("https://example.com/repo.git")
        .unwrap();
    assert_eq!(credential.protocol.as_deref(), Some("https"));
    assert_eq!(credential.host.as_deref(), Some("example.com"));
    assert_eq!(credential.username.as_deref(), Some("alice"));
    assert_eq!(credential.password.as_deref(), Some("secret"));
    // The secret never shows in the Debug text.
    assert!(!format!("{credential:?}").contains("secret"));
}

#[test]
fn contract_execute_runs_a_mutation_reports_a_failure_and_honours_cancel() {
    let repo = history();
    let e = engine(&repo);
    // A mutation runs and the next read sees it.
    repo.write("n.txt", "n\n").unwrap();
    let added = e
        .execute(
            &mutate_command(vec!["add".into(), "n.txt".into()]),
            OperationSink::default(),
            &CancelToken::new(),
        )
        .unwrap();
    assert_eq!(added.kind, OperationResultKind::Succeeded);
    let status = e.get_status(&StatusOptions::default()).unwrap();
    assert!(status.iter().any(|s| s.name == "n.txt" && s.is_new));
    // A failing command is `Failed` with git's exit code and stderr, not an Err.
    let failed = e
        .execute(
            &read_command(vec!["rev-parse".into(), "--verify".into(), "nope".into()]),
            OperationSink::default(),
            &CancelToken::new(),
        )
        .unwrap();
    assert_eq!(failed.kind, OperationResultKind::Failed);
    assert_eq!(failed.exit_code, 128);
    assert!(!failed.stderr.is_empty());
    // A cancelled token never runs git.
    let cancel = CancelToken::new();
    cancel.cancel();
    let cancelled = e
        .execute(
            &read_command(vec!["status".into()]),
            OperationSink::default(),
            &cancel,
        )
        .unwrap();
    assert_eq!(cancelled.kind, OperationResultKind::Cancelled);
}

#[test]
fn contract_background_view_reads_the_same_repository() {
    let repo = history();
    let view = engine(&repo).background();
    assert_eq!(view.working_dir(), repo.path());
    assert_eq!(view.get_current_branch().unwrap(), Some("main".to_string()));
    let mut count = 0;
    view.read_revisions(&LogOptions::default(), &CancelToken::new(), &mut |b| {
        count = b.len()
    })
    .unwrap();
    assert_eq!(count, 2);
}
