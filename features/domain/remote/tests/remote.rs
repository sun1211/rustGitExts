//! P3-09 `remote`. Ported: `remote-service.test.ts` (4 cases: fetch/pull/push/clone argv and result) and
//! `credential-service.test.ts` (1 case: a credential is resolved through askpass), now on real git; written: force
//! policy, remotes list, credentials over a local smart-HTTP server (prompted password, wrong password, cancel,
//! remembered answer), clone (progress-free result, cancel leaves no git process, open after clone), hostile names.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gx_contracts::Origin;
use gx_feature_operations::{OperationsFeature, OperationsState, Outcome};
use gx_feature_remote::{credential_notifier, CloneState, RemoteFeature};
use gx_feature_status::StatusFeature;
use gx_feature_workspace::WorkspaceFeature;
use gx_kernel::{CommandError, CommandRequest, SessionId};
use gx_platform::{AskpassSetup, CredentialBroker, MemorySecureStore, SecureStore};
use gx_test_support::{GitHttpServer, TempRepo, TestKernel};
use serde_json::{json, Value};

// -- helpers ---------------------------------------------------------------------------------------------------

fn std_runner() -> Arc<dyn gx_contracts::GitRunner> {
    // git on macOS has the keychain as its password store in the system settings: it would keep the test's login and answer the next
    // question itself, so no prompt came. The person's own settings may name one too. Set once, for this test binary only.
    static OWN_SETTINGS: std::sync::Once = std::sync::Once::new();
    OWN_SETTINGS.call_once(|| {
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
        std::env::set_var("GIT_CONFIG_GLOBAL", "/dev/null");
    });
    Arc::new(gx_platform::StdGitRunner::new(
        "git",
        "git version test",
        Vec::new(),
    ))
}

fn plain_kernel() -> TestKernel {
    TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(StatusFeature::new())
        .feature(OperationsFeature)
        .feature(RemoteFeature)
        .git(std_runner())
        .build()
        .unwrap()
}

/// A kernel with the askpass bridge wired: helper script, broker with a memory secure store, notifier into the inbox.
struct Credentials {
    k: TestKernel,
    store: Arc<MemorySecureStore>,
    _dir: tempfile::TempDir,
}

fn credential_kernel() -> Credentials {
    let dir = tempfile::tempdir().unwrap();
    let helper = dir.path().join("askpass-helper.sh");
    // The helper speaks the bridge's line protocol (token, prompt) and prints the answer; no answer = exit 1.
    gx_test_support::write_program(
        &helper,
        "#!/bin/bash\nexec 3<>\"/dev/tcp/127.0.0.1/${GITEXT_ASKPASS_PORT}\" || exit 1\nprintf '%s\\n%s\\n' \"$GITEXT_ASKPASS_TOKEN\" \"$1\" >&3\nIFS= read -r answer <&3 || exit 1\nprintf '%s' \"$answer\"\n",
    );
    let store = Arc::new(MemorySecureStore::default());
    let broker = Arc::new(CredentialBroker::new(Arc::clone(&store) as Arc<dyn SecureStore>));
    let k = TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(StatusFeature::new())
        .feature(OperationsFeature)
        .feature(RemoteFeature)
        .git(std_runner())
        .service(AskpassSetup {
            executable: helper,
            broker: Arc::clone(&broker),
        })
        .build()
        .unwrap();
    broker.set_notifier(credential_notifier(k.kernel.inbox()));
    Credentials { k, store, _dir: dir }
}

fn wait_until(what: &str, mut ok: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !ok() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn repo() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "one\n", "first").unwrap();
    repo
}

fn branch(repo: &TempRepo) -> String {
    repo.git(&["symbolic-ref", "--short", "HEAD"]).unwrap()
}

/// A bare repository next to the working one, set up as `origin` with the current branch pushed.
fn with_origin(repo: &TempRepo) -> PathBuf {
    let bare = repo.path().parent().unwrap().join("origin.git");
    std::process::Command::new("git")
        .args(["init", "-q", "--bare"])
        .arg(&bare)
        .output()
        .unwrap();
    repo.git(&["remote", "add", "origin", &bare.to_string_lossy()])
        .unwrap();
    repo.git(&["push", "-q", "-u", "origin", &branch(repo)]).unwrap();
    // The bare repository's HEAD names the pushed branch, so a clone checks it out.
    std::process::Command::new("git")
        .arg("--git-dir")
        .arg(&bare)
        .args(["symbolic-ref", "HEAD", &format!("refs/heads/{}", branch(repo))])
        .output()
        .unwrap();
    bare
}

/// Another working copy that moves the remote ahead by one commit.
fn move_remote(repo: &TempRepo, bare: &Path, file: &str) -> String {
    let other = repo.path().parent().unwrap().join(format!("other-{file}"));
    let git = |args: &[&str], dir: &Path| {
        let out = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .current_dir(dir)
            .envs(repo.env())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    git(
        &["clone", "-q", &bare.to_string_lossy(), &other.to_string_lossy()],
        repo.path().parent().unwrap(),
    );
    std::fs::write(other.join(file), "x\n").unwrap();
    git(&["add", "."], &other);
    git(&["commit", "-q", "-m", &format!("remote {file}")], &other);
    git(&["push", "-q", "origin", "HEAD"], &other);
    git(&["rev-parse", "HEAD"], &other)
}

fn open(k: &mut TestKernel, repo: &TempRepo) -> SessionId {
    k.run("workspace.open", json!({ "path": repo.path().to_string_lossy() }))
        .unwrap();
    k.kernel.view().active_session().unwrap()
}

/// Runs a repository command and waits for everything it started.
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

fn finished(k: &TestKernel, id: SessionId) -> usize {
    k.kernel
        .view()
        .session::<OperationsState>(id)
        .unwrap()
        .finished()
        .len()
}

fn calls_of(k: &TestKernel, name: &str) -> Vec<Vec<String>> {
    k.runner
        .calls()
        .into_iter()
        .filter(|a| a.first().map(String::as_str) == Some(name))
        .collect()
}

// -- fetch, pull -----------------------------------------------------------------------------------------------

#[test]
fn fetch_brings_the_remote_commit_and_asks_git_with_progress() {
    let repo = repo();
    let bare = with_origin(&repo);
    let remote_head = move_remote(&repo, &bare, "b.txt");
    let mut k = plain_kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "remote.fetch", json!({ "remote": "origin" })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(
        repo.git(&["rev-parse", &format!("origin/{}", branch(&repo))])
            .unwrap(),
        remote_head
    );
    assert_eq!(calls_of(&k, "fetch")[0], ["fetch", "--progress", "origin"]);
}

#[test]
fn pull_merges_rebases_and_fetch_only_leaves_the_branch_alone() {
    let repo = repo();
    let bare = with_origin(&repo);
    let mut k = plain_kernel();
    let id = open(&mut k, &repo);
    let b = branch(&repo);
    // fetch-only: the remote moved, the local branch did not.
    let first = move_remote(&repo, &bare, "b.txt");
    let before = repo.git(&["rev-parse", "HEAD"]).unwrap();
    on(
        &mut k,
        id,
        "remote.pull",
        json!({ "remote": "origin", "branch": b, "strategy": "fetch-only" }),
    )
    .unwrap();
    assert_eq!(repo.git(&["rev-parse", "HEAD"]).unwrap(), before);
    assert_eq!(repo.git(&["rev-parse", &format!("origin/{b}")]).unwrap(), first);
    // merge (a local commit and a remote one -> a merge commit)
    repo.commit_file("local.txt", "l\n", "local").unwrap();
    on(
        &mut k,
        id,
        "remote.pull",
        json!({ "remote": "origin", "branch": b, "strategy": "merge" }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(
        repo.git(&["rev-list", "--parents", "-n1", "HEAD"])
            .unwrap()
            .split(' ')
            .count(),
        3
    );
    // rebase: local commit goes on top of the new remote one, history stays linear
    repo.git(&["push", "-q", "origin", &b]).unwrap();
    move_remote(&repo, &bare, "c.txt");
    repo.commit_file("local2.txt", "l\n", "local2").unwrap();
    on(
        &mut k,
        id,
        "remote.pull",
        json!({ "remote": "origin", "branch": b, "strategy": "rebase" }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(
        repo.git(&["rev-list", "--parents", "-n1", "HEAD"])
            .unwrap()
            .split(' ')
            .count(),
        2
    );
    assert!(repo.path().join("c.txt").exists());
}

#[test]
fn pull_with_auto_stash_keeps_local_changes() {
    let repo = repo();
    let bare = with_origin(&repo);
    move_remote(&repo, &bare, "b.txt");
    repo.write("a.txt", "dirty\n").unwrap();
    let mut k = plain_kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "remote.pull",
        json!({ "remote": "origin", "branch": branch(&repo), "autoStash": true }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(
        std::fs::read_to_string(repo.path().join("a.txt")).unwrap(),
        "dirty\n"
    );
    assert!(repo.path().join("b.txt").exists());
}

#[test]
fn a_pull_cannot_start_in_the_middle_of_a_rebase() {
    let repo = repo();
    with_origin(&repo);
    // A rebase stopped by a conflict.
    let b = branch(&repo);
    repo.git(&["checkout", "-q", "-b", "topic"]).unwrap();
    repo.commit_file("a.txt", "topic\n", "topic").unwrap();
    repo.git(&["checkout", "-q", &b]).unwrap();
    repo.commit_file("a.txt", "main\n", "main").unwrap();
    repo.git(&["checkout", "-q", "topic"]).unwrap();
    assert!(repo.git(&["rebase", &b]).is_err());
    let mut k = plain_kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "remote.pull",
        json!({ "remote": "origin", "branch": b }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Blocked);
    assert!(calls_of(&k, "pull").is_empty(), "git pull must not run");
}

// -- push ------------------------------------------------------------------------------------------------------

fn push_params(repo: &TempRepo, extra: Value) -> Value {
    let mut p = json!({ "remote": "origin", "fromBranch": branch(repo) });
    p.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    p
}

#[test]
fn push_is_plain_by_default_and_a_rejected_push_says_so() {
    let repo = repo();
    let bare = with_origin(&repo);
    let mut k = plain_kernel();
    let id = open(&mut k, &repo);
    repo.commit_file("b.txt", "b\n", "second").unwrap();
    on(&mut k, id, "remote.push", push_params(&repo, json!({}))).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(
        calls_of(&k, "push")[0],
        ["push", "--progress", "origin", &branch(&repo)]
    );
    // The remote moves; a plain push of a diverged branch is refused by git, nothing is overwritten.
    let theirs = move_remote(&repo, &bare, "theirs.txt");
    repo.commit_file("c.txt", "c\n", "third").unwrap();
    on(&mut k, id, "remote.push", push_params(&repo, json!({}))).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    assert_eq!(
        repo.git(&["--git-dir", &bare.to_string_lossy(), "rev-parse", &branch(&repo)])
            .unwrap(),
        theirs
    );
}

#[test]
fn force_with_lease_is_refused_by_git_when_the_remote_moved_and_works_when_it_did_not() {
    let repo = repo();
    let bare = with_origin(&repo);
    let mut k = plain_kernel();
    let id = open(&mut k, &repo);
    // Rewrite the last commit, remote unchanged since our last fetch: allowed.
    repo.git(&["commit", "-q", "--amend", "-m", "rewritten"]).unwrap();
    on(
        &mut k,
        id,
        "remote.push",
        push_params(&repo, json!({ "force": "force-with-lease" })),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(
        repo.git(&["--git-dir", &bare.to_string_lossy(), "rev-parse", &branch(&repo)])
            .unwrap(),
        repo.git(&["rev-parse", "HEAD"]).unwrap()
    );
    // Someone else pushes; we rewrite again without fetching: the lease fails, their commit survives.
    let theirs = move_remote(&repo, &bare, "theirs.txt");
    repo.git(&["commit", "-q", "--amend", "-m", "rewritten again"])
        .unwrap();
    on(
        &mut k,
        id,
        "remote.push",
        push_params(&repo, json!({ "force": "force-with-lease" })),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    assert_eq!(
        repo.git(&["--git-dir", &bare.to_string_lossy(), "rev-parse", &branch(&repo)])
            .unwrap(),
        theirs
    );
}

#[test]
fn a_plain_force_push_asks_first_and_then_overwrites() {
    let repo = repo();
    let bare = with_origin(&repo);
    let mut k = plain_kernel();
    let id = open(&mut k, &repo);
    move_remote(&repo, &bare, "theirs.txt");
    repo.git(&["commit", "-q", "--amend", "-m", "mine"]).unwrap();
    let before = finished(&k, id);
    let err = on(
        &mut k,
        id,
        "remote.push",
        push_params(&repo, json!({ "force": "force" })),
    )
    .unwrap_err();
    assert!(matches!(err, CommandError::NeedsConfirm(_)), "{err:?}");
    assert_eq!(finished(&k, id), before, "nothing ran");
    on(
        &mut k,
        id,
        "remote.push",
        push_params(&repo, json!({ "force": "force", "confirmed": true })),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(
        repo.git(&["--git-dir", &bare.to_string_lossy(), "rev-parse", &branch(&repo)])
            .unwrap(),
        repo.git(&["rev-parse", "HEAD"]).unwrap()
    );
    // The same rule holds for the other push commands.
    for (command, params) in [
        ("remote.pushAll", json!({ "remote": "origin", "force": "force" })),
        (
            "remote.pushTags",
            json!({ "remote": "origin", "all": true, "force": "force" }),
        ),
        (
            "remote.pushRefs",
            json!({ "remote": "origin", "refs": [{ "localBranch": "x", "force": "force" }] }),
        ),
    ] {
        let err = on(&mut k, id, command, params).unwrap_err();
        assert!(matches!(err, CommandError::NeedsConfirm(_)), "{command}: {err:?}");
    }
}

/// The original deletes a tag on a remote with `pushMultiple(remote, [{ localBranch: "", remoteBranch: "refs/tags/<tag>", delete: true }])`
/// (`DeleteTagDialog`): a deleting ref has no local side, so the empty local name is not a mistake; a push still needs one, and a
/// deleting ref still needs a usable remote name.
#[test]
fn a_tag_is_deleted_on_the_remote_by_a_deleting_ref_that_has_no_local_name() {
    let repo = repo();
    let bare = with_origin(&repo);
    let gitdir = bare.to_string_lossy().into_owned();
    repo.git(&["tag", "v1"]).unwrap();
    repo.git(&["tag", "v2"]).unwrap();
    let mut k = plain_kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "remote.pushTags",
        json!({ "remote": "origin", "all": true }),
    )
    .unwrap();
    assert_eq!(
        repo.git(&["--git-dir", &gitdir, "tag", "--list"]).unwrap(),
        "v1\nv2"
    );
    // 1. The deleting ref with an empty local name removes the tag on the remote and keeps the local one.
    on(
        &mut k,
        id,
        "remote.pushRefs",
        json!({ "remote": "origin", "confirmed": true, "refs": [{ "localBranch": "", "remoteBranch": "refs/tags/v1", "delete": true }] }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(repo.git(&["--git-dir", &gitdir, "tag", "--list"]).unwrap(), "v2");
    assert_eq!(
        repo.git(&["tag", "--list"]).unwrap(),
        "v1\nv2",
        "the local tags stay"
    );
    // 2. A push with no local name, and a deleting ref whose remote name is empty or an option, are refused before git runs.
    let before = k.runner.calls().len();
    for refs in [
        json!([{ "localBranch": "", "remoteBranch": "x" }]),
        json!([{ "localBranch": "", "remoteBranch": "", "delete": true }]),
        json!([{ "localBranch": "", "remoteBranch": "-x", "delete": true }]),
    ] {
        let err = on(
            &mut k,
            id,
            "remote.pushRefs",
            json!({ "remote": "origin", "refs": refs }),
        )
        .unwrap_err();
        assert!(
            matches!(err, CommandError::Failed { ref key, .. } if key == "remote.invalid"),
            "{refs}: {err:?}"
        );
    }
    assert_eq!(k.runner.calls().len(), before, "git was not run");
}

#[test]
fn push_all_tags_several_refs_and_deleting_remote_branches() {
    let repo = repo();
    let bare = with_origin(&repo);
    let gitdir = bare.to_string_lossy().into_owned();
    repo.git(&["branch", "side"]).unwrap();
    repo.git(&["tag", "v1"]).unwrap();
    repo.git(&["tag", "v2"]).unwrap();
    let mut k = plain_kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "remote.pushAll",
        json!({ "remote": "origin", "track": true }),
    )
    .unwrap();
    assert!(repo
        .git(&["--git-dir", &gitdir, "branch", "--list", "side"])
        .unwrap()
        .contains("side"));
    on(
        &mut k,
        id,
        "remote.pushTags",
        json!({ "remote": "origin", "tag": "v1" }),
    )
    .unwrap();
    assert_eq!(repo.git(&["--git-dir", &gitdir, "tag", "--list"]).unwrap(), "v1");
    on(
        &mut k,
        id,
        "remote.pushTags",
        json!({ "remote": "origin", "all": true }),
    )
    .unwrap();
    assert_eq!(
        repo.git(&["--git-dir", &gitdir, "tag", "--list"]).unwrap(),
        "v1\nv2"
    );
    repo.git(&["branch", "other"]).unwrap();
    on(&mut k, id, "remote.pushRefs", json!({ "remote": "origin", "confirmed": true, "refs": [{ "localBranch": "other" }, { "localBranch": "side", "remoteBranch": "side", "delete": true }] })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    let heads = repo.git(&["--git-dir", &gitdir, "branch", "--list"]).unwrap();
    assert!(heads.contains("other") && !heads.contains("side"), "{heads}");
    // Deleting asks first.
    let err = on(
        &mut k,
        id,
        "remote.deleteBranches",
        json!({ "remote": "origin", "branches": ["other"] }),
    )
    .unwrap_err();
    assert!(matches!(err, CommandError::NeedsConfirm(_)));
    assert!(repo
        .git(&["--git-dir", &gitdir, "branch", "--list", "other"])
        .unwrap()
        .contains("other"));
    on(
        &mut k,
        id,
        "remote.deleteBranches",
        json!({ "remote": "origin", "branches": ["other"], "confirmed": true }),
    )
    .unwrap();
    assert_eq!(
        repo.git(&["--git-dir", &gitdir, "branch", "--list", "other"])
            .unwrap(),
        ""
    );
}

// -- the remotes list ------------------------------------------------------------------------------------------

#[test]
fn adds_renames_sets_url_colour_prunes_and_removes_a_remote() {
    let repo = repo();
    let bare = with_origin(&repo);
    let mut k = plain_kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "remote.add",
        json!({ "name": "up", "url": bare.to_string_lossy() }),
    )
    .unwrap();
    assert!(repo.git(&["remote"]).unwrap().contains("up"));
    on(
        &mut k,
        id,
        "remote.rename",
        json!({ "name": "up", "newName": "upstream" }),
    )
    .unwrap();
    assert!(repo.git(&["remote"]).unwrap().contains("upstream"));
    on(
        &mut k,
        id,
        "remote.setUrl",
        json!({ "name": "upstream", "url": "https://example.com/x.git" }),
    )
    .unwrap();
    assert_eq!(
        repo.git(&["remote", "get-url", "upstream"]).unwrap(),
        "https://example.com/x.git"
    );
    on(
        &mut k,
        id,
        "remote.setUrl",
        json!({ "name": "upstream", "url": "https://example.com/p.git", "push": true }),
    )
    .unwrap();
    assert_eq!(
        repo.git(&["remote", "get-url", "--push", "upstream"]).unwrap(),
        "https://example.com/p.git"
    );
    on(
        &mut k,
        id,
        "remote.setColor",
        json!({ "name": "upstream", "color": "#aa00ff" }),
    )
    .unwrap();
    assert_eq!(repo.git(&["config", "remote.upstream.color"]).unwrap(), "#aa00ff");
    on(&mut k, id, "remote.setColor", json!({ "name": "upstream" })).unwrap();
    assert!(repo.git(&["config", "remote.upstream.color"]).is_err());
    // prune: the branch deleted on the remote leaves origin/*
    repo.git(&["push", "-q", "origin", "HEAD:refs/heads/gone"])
        .unwrap();
    repo.git(&["fetch", "-q", "origin"]).unwrap();
    repo.git(&["--git-dir", &bare.to_string_lossy(), "branch", "-D", "gone"])
        .unwrap();
    on(&mut k, id, "remote.prune", json!({ "name": "origin" })).unwrap();
    assert!(!repo.git(&["branch", "-r"]).unwrap().contains("origin/gone"));
    on(&mut k, id, "remote.remove", json!({ "name": "upstream" })).unwrap();
    assert!(!repo.git(&["remote"]).unwrap().contains("upstream"));
}

/// The "Default pull behavior" tab sets two keys of one branch. They go in one operation: `settings.setConfig` is a job where a newer
/// request replaces an older one still running, so two of them sent back to back could lose the first.
#[test]
fn the_default_pull_behaviour_sets_both_keys_in_one_operation_and_stops_at_the_first_refusal() {
    let repo = repo();
    with_origin(&repo);
    let mut k = plain_kernel();
    let id = open(&mut k, &repo);
    let name = branch(&repo);
    let key = |what: &str| format!("branch.{name}.{what}");
    // 1. Both keys are written by one operation, the merge name under `refs/heads/`.
    let before = finished(&k, id);
    on(
        &mut k,
        id,
        "remote.setPullDefault",
        json!({ "branch": name, "remote": "origin", "mergeWith": "release/1.0" }),
    )
    .unwrap();
    assert_eq!(finished(&k, id), before + 1, "one operation, not two");
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(repo.git(&["config", &key("remote")]).unwrap(), "origin");
    assert_eq!(
        repo.git(&["config", &key("merge")]).unwrap(),
        "refs/heads/release/1.0"
    );
    // 2. A branch whose name has a dot and a slash keeps its own section.
    on(
        &mut k,
        id,
        "remote.setPullDefault",
        json!({ "branch": "release/1.0", "remote": "origin", "mergeWith": "main" }),
    )
    .unwrap();
    assert_eq!(
        repo.git(&["config", "branch.release/1.0.merge"]).unwrap(),
        "refs/heads/main"
    );
    // 3. When git refuses the first key (a stale lock on the config file), the second key is not written.
    repo.git(&["config", "--unset", &key("merge")]).unwrap();
    let lock = repo.path().join(".git").join("config.lock");
    std::fs::write(&lock, "").unwrap();
    on(
        &mut k,
        id,
        "remote.setPullDefault",
        json!({ "branch": name, "remote": "backup", "mergeWith": "other" }),
    )
    .unwrap();
    let ended = last(&k, id);
    assert_ne!(ended.outcome, Outcome::Succeeded);
    assert!(ended.stderr.contains("lock"), "git's own words: {}", ended.stderr);
    std::fs::remove_file(&lock).unwrap();
    assert_eq!(
        repo.git(&["config", &key("remote")]).unwrap(),
        "origin",
        "the first key was not touched"
    );
    assert!(
        repo.git(&["config", &key("merge")]).is_err(),
        "the second key was not written"
    );
}

#[test]
fn hostile_input_never_reaches_git() {
    let repo = repo();
    with_origin(&repo);
    let mut k = plain_kernel();
    let id = open(&mut k, &repo);
    let before = k.runner.calls().len();
    for (command, params) in [
        ("remote.fetch", json!({ "remote": "--upload-pack=touch /tmp/x" })),
        ("remote.pull", json!({ "remote": "-x" })),
        (
            "remote.push",
            json!({ "remote": "--receive-pack=evil", "fromBranch": "main" }),
        ),
        ("remote.add", json!({ "name": "-x", "url": "u" })),
        ("remote.add", json!({ "name": "ok", "url": "--upload-pack=x" })),
        ("remote.rename", json!({ "name": "origin", "newName": "a\nb" })),
        ("remote.setColor", json!({ "name": "a.b", "color": "#ffffff" })),
        ("remote.setColor", json!({ "name": "origin", "color": "red; rm" })),
        ("remote.pushRefs", json!({ "remote": "origin", "refs": [] })),
        (
            "remote.deleteBranches",
            json!({ "remote": "origin", "branches": [], "confirmed": true }),
        ),
        ("remote.prune", json!({ "name": "  " })),
        (
            "remote.setPullDefault",
            json!({ "branch": "-x", "remote": "origin", "mergeWith": "main" }),
        ),
        (
            "remote.setPullDefault",
            json!({ "branch": "main", "remote": "--global", "mergeWith": "main" }),
        ),
        (
            "remote.setPullDefault",
            json!({ "branch": "main", "remote": "origin", "mergeWith": "a\nb" }),
        ),
    ] {
        let err = on(&mut k, id, command, params.clone()).unwrap_err();
        assert!(
            matches!(err, CommandError::Failed { ref key, .. } if key == "remote.invalid"),
            "{command} {params}: {err:?}"
        );
    }
    assert_eq!(k.runner.calls().len(), before, "git was not run");
}

// -- credentials over HTTP -------------------------------------------------------------------------------------

/// A bare repository served over HTTP with basic auth, and a working copy that has it as `origin`.
fn http_origin(user: &str, password: &str) -> (TempRepo, GitHttpServer, tempfile::TempDir) {
    let root = tempfile::tempdir().unwrap();
    let bare = root.path().join("r.git");
    std::process::Command::new("git")
        .args(["init", "-q", "--bare"])
        .arg(&bare)
        .output()
        .unwrap();
    std::process::Command::new("git")
        .arg("--git-dir")
        .arg(&bare)
        .args(["symbolic-ref", "HEAD", &format!("refs/heads/{}", "main")])
        .output()
        .unwrap();
    let server = GitHttpServer::start(root.path(), user, password).unwrap();
    let repo = repo();
    repo.git(&["remote", "add", "origin", &format!("{}/r.git", server.url())])
        .unwrap();
    // Seed through the file path so the HTTP tests start from a repository that has the branch.
    repo.git(&[
        "push",
        "-q",
        &bare.to_string_lossy(),
        &format!("HEAD:refs/heads/{}", branch(&repo)),
    ])
    .unwrap();
    (repo, server, root)
}

/// Waits for the dialog (the operation waits for a credential) and returns the operation id and prompt text.
fn wait_prompt(k: &mut TestKernel, id: SessionId) -> (String, String) {
    let mut found = None;
    wait_until("a credential prompt", || {
        k.kernel.process_inbox();
        found = k
            .kernel
            .view()
            .session::<OperationsState>(id)
            .unwrap()
            .awaiting()
            .map(|a| (a.operation.clone(), a.kind.clone(), a.detail.clone()));
        found.is_some()
    });
    let (operation, kind, detail) = found.unwrap();
    assert_eq!(kind, "credential");
    (operation, detail)
}

fn answer(k: &mut TestKernel, id: SessionId, operation: &str, value: Option<&str>, remember: bool) {
    k.kernel
        .dispatch(
            CommandRequest::new("remote.answerCredential", Origin::Ui).with_params(json!({
                "session": id.0,
                "operation": operation,
                "value": value,
                "remember": remember,
            })),
        )
        .unwrap();
}

/// Starts a push without waiting (the operation will block on the prompt).
fn start_push(k: &mut TestKernel, id: SessionId, repo: &TempRepo) {
    k.kernel
        .dispatch(
            CommandRequest::new("remote.push", Origin::Ui)
                .on_repo(id)
                .with_params(push_params(repo, json!({}))),
        )
        .unwrap();
}

fn finish(k: &mut TestKernel, id: SessionId, count: usize) {
    wait_until("the operation to finish", || {
        k.kernel.process_inbox();
        finished(k, id) >= count
    });
}

#[test]
fn a_push_with_a_prompted_password_asks_the_person_and_succeeds() {
    let (repo, server, root) = http_origin("alice", "s3cret");
    // Git asks for the user name from the URL when it has none; put it in the URL so only the password is prompted.
    repo.git(&[
        "remote",
        "set-url",
        "origin",
        &format!(
            "http://alice@{}/r.git",
            server.url().trim_start_matches("http://")
        ),
    ])
    .unwrap();
    let mut c = credential_kernel();
    let id = open(&mut c.k, &repo);
    repo.commit_file("b.txt", "b\n", "second").unwrap();
    start_push(&mut c.k, id, &repo);
    let (operation, prompt) = wait_prompt(&mut c.k, id);
    assert!(prompt.starts_with("Password for"), "{prompt}");
    assert!(!prompt.contains("s3cret"));
    answer(&mut c.k, id, &operation, Some("s3cret"), false);
    finish(&mut c.k, id, 1);
    assert_eq!(last(&c.k, id).outcome, Outcome::Succeeded, "{:?}", last(&c.k, id));
    // The waiting marker is gone and the secret was not saved.
    assert!(c
        .k
        .kernel
        .view()
        .session::<OperationsState>(id)
        .unwrap()
        .awaiting()
        .is_none());
    assert_eq!(c.store.get(&prompt), None);
    assert_eq!(
        repo.git(&[
            "--git-dir",
            &root.path().join("r.git").to_string_lossy(),
            "rev-parse",
            &branch(&repo)
        ])
        .unwrap(),
        repo.git(&["rev-parse", "HEAD"]).unwrap()
    );
}

#[test]
fn a_wrong_password_fails_the_push_and_nothing_reaches_the_remote() {
    let (repo, server, root) = http_origin("alice", "s3cret");
    repo.git(&[
        "remote",
        "set-url",
        "origin",
        &format!(
            "http://alice@{}/r.git",
            server.url().trim_start_matches("http://")
        ),
    ])
    .unwrap();
    let mut c = credential_kernel();
    let id = open(&mut c.k, &repo);
    let remote_before = repo
        .git(&[
            "--git-dir",
            &root.path().join("r.git").to_string_lossy(),
            "rev-parse",
            &branch(&repo),
        ])
        .unwrap();
    repo.commit_file("b.txt", "b\n", "second").unwrap();
    start_push(&mut c.k, id, &repo);
    let (operation, _) = wait_prompt(&mut c.k, id);
    answer(&mut c.k, id, &operation, Some("wrong"), true);
    finish(&mut c.k, id, 1);
    let result = last(&c.k, id);
    assert_eq!(result.outcome, Outcome::Failed);
    assert!(
        result.stderr.to_lowercase().contains("authentication failed") || result.stderr.contains("401"),
        "{}",
        result.stderr
    );
    assert_eq!(
        repo.git(&[
            "--git-dir",
            &root.path().join("r.git").to_string_lossy(),
            "rev-parse",
            &branch(&repo)
        ])
        .unwrap(),
        remote_before
    );
    assert!(server.unauthorized() >= 1);
}

#[test]
fn cancelling_the_prompt_fails_the_push_without_hanging() {
    let (repo, server, _root) = http_origin("alice", "s3cret");
    repo.git(&[
        "remote",
        "set-url",
        "origin",
        &format!(
            "http://alice@{}/r.git",
            server.url().trim_start_matches("http://")
        ),
    ])
    .unwrap();
    let mut c = credential_kernel();
    let id = open(&mut c.k, &repo);
    repo.commit_file("b.txt", "b\n", "second").unwrap();
    start_push(&mut c.k, id, &repo);
    let (operation, _) = wait_prompt(&mut c.k, id);
    answer(&mut c.k, id, &operation, None, true);
    finish(&mut c.k, id, 1);
    assert_eq!(last(&c.k, id).outcome, Outcome::Failed);
    assert!(c
        .k
        .kernel
        .view()
        .session::<OperationsState>(id)
        .unwrap()
        .awaiting()
        .is_none());
    // A cancelled answer is never remembered.
    assert_eq!(c.store.get("Password for 'http://alice@127.0.0.1': "), None);
}

/// Bug: a mistyped or revoked password saved with "Remember" was replayed for ever. A refused sign-in forgets it, so the person is
/// asked again; a push that fails for another reason keeps it.
#[test]
fn a_saved_password_that_the_server_refuses_is_forgotten() {
    let (repo, server, root) = http_origin("alice", "s3cret");
    repo.git(&[
        "remote",
        "set-url",
        "origin",
        &format!(
            "http://alice@{}/r.git",
            server.url().trim_start_matches("http://")
        ),
    ])
    .unwrap();
    let mut c = credential_kernel();
    let id = open(&mut c.k, &repo);
    repo.commit_file("b.txt", "b\n", "second").unwrap();
    start_push(&mut c.k, id, &repo);
    let (operation, prompt) = wait_prompt(&mut c.k, id);
    answer(&mut c.k, id, &operation, Some("wrong"), true);
    finish(&mut c.k, id, 1);
    assert_eq!(last(&c.k, id).outcome, Outcome::Failed);
    assert_eq!(c.store.get(&prompt), None, "the refused answer is gone");
    // The next push asks again; the right answer is kept.
    start_push(&mut c.k, id, &repo);
    let (operation, _) = wait_prompt(&mut c.k, id);
    answer(&mut c.k, id, &operation, Some("s3cret"), true);
    finish(&mut c.k, id, 2);
    assert_eq!(last(&c.k, id).outcome, Outcome::Succeeded, "{:?}", last(&c.k, id));
    // A rejected push (the remote moved) is not a refused sign-in.
    let bare = root.path().join("r.git");
    let bare = bare.to_string_lossy();
    repo.git(&[
        "--git-dir",
        &bare,
        "config",
        "receive.denyNonFastForwards",
        "true",
    ])
    .unwrap();
    repo.git(&["commit", "-q", "--amend", "-m", "rewritten"]).unwrap();
    start_push(&mut c.k, id, &repo);
    finish(&mut c.k, id, 3);
    assert_eq!(last(&c.k, id).outcome, Outcome::Failed);
    assert_eq!(c.store.get(&prompt), Some("s3cret".into()));
}

#[test]
fn a_remembered_answer_is_used_without_asking_again() {
    let (repo, server, _root) = http_origin("alice", "s3cret");
    repo.git(&[
        "remote",
        "set-url",
        "origin",
        &format!(
            "http://alice@{}/r.git",
            server.url().trim_start_matches("http://")
        ),
    ])
    .unwrap();
    let mut c = credential_kernel();
    let id = open(&mut c.k, &repo);
    repo.commit_file("b.txt", "b\n", "second").unwrap();
    start_push(&mut c.k, id, &repo);
    let (operation, prompt) = wait_prompt(&mut c.k, id);
    answer(&mut c.k, id, &operation, Some("s3cret"), true);
    finish(&mut c.k, id, 1);
    assert_eq!(c.store.get(&prompt), Some("s3cret".into()));
    // Second push: no dialog at all.
    repo.commit_file("c.txt", "c\n", "third").unwrap();
    start_push(&mut c.k, id, &repo);
    finish(&mut c.k, id, 2);
    assert_eq!(last(&c.k, id).outcome, Outcome::Succeeded);
}

#[test]
fn an_answer_for_nothing_that_waits_changes_nothing_and_only_the_ui_may_answer() {
    let (repo, _server, _root) = http_origin("alice", "s3cret");
    let mut c = credential_kernel();
    let id = open(&mut c.k, &repo);
    answer(&mut c.k, id, "op-77", Some("x"), true);
    assert!(c
        .k
        .kernel
        .view()
        .session::<OperationsState>(id)
        .unwrap()
        .awaiting()
        .is_none());
    assert_eq!(c.store.get("anything"), None);
    for origin in [Origin::Job, Origin::Askpass, Origin::Timer, Origin::Watch] {
        let err =
            c.k.kernel
                .dispatch(
                    CommandRequest::new("remote.answerCredential", origin)
                        .with_params(json!({ "operation": "op-1", "value": "x" })),
                )
                .unwrap_err();
        assert_eq!(err, CommandError::Forbidden, "{origin:?}");
    }
}

// -- clone -----------------------------------------------------------------------------------------------------

fn clone_state(k: &TestKernel) -> CloneState {
    k.kernel.view().slice::<CloneState>().unwrap().clone()
}

#[test]
fn clones_a_local_repository_and_opens_it_when_asked() {
    let repo = repo();
    let bare = with_origin(&repo);
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("deep/er/copy");
    let mut k = plain_kernel();
    k.run(
        "remote.clone",
        json!({ "from": bare.to_string_lossy(), "to": target.to_string_lossy(), "open": true }),
    )
    .unwrap();
    assert!(k.settle());
    let state = clone_state(&k);
    assert!(state.running().is_none());
    let result = state.last().unwrap();
    assert!(result.ok, "{result:?}");
    assert!(target.join("a.txt").exists());
    // `open: true` opened it as a repository.
    assert!(k.kernel.view().active_session().is_some());
    // A clone into a folder that is not empty is git's refusal, reported as the failure message.
    k.run(
        "remote.clone",
        json!({ "from": bare.to_string_lossy(), "to": target.to_string_lossy() }),
    )
    .unwrap();
    assert!(k.settle());
    let result = clone_state(&k).last().unwrap().clone();
    assert!(
        !result.ok && !result.cancelled && result.message.contains("already exists"),
        "{result:?}"
    );
}

/// Spec (the original's process sheet after a clone, `app-context.tsx` `runWithProcessWindow`): the sheet shows git's output and, once it
/// ended, "Done" or "Failed (exit code N)". So a result carries git's exit code and its words whether it worked or not, and a counter
/// tells a sheet that opened before the clone a new result from the one of the clone before.
#[test]
fn a_clone_reports_how_it_ended_with_git_s_exit_code_and_words() {
    let repo = repo();
    let bare = with_origin(&repo);
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("copy");
    let mut k = plain_kernel();
    assert_eq!(clone_state(&k).completed(), 0, "nothing has ended yet");
    // 1. It worked: exit code 0 and git's own words ("Cloning into ...") are kept.
    k.run(
        "remote.clone",
        json!({ "from": bare.to_string_lossy(), "to": target.to_string_lossy() }),
    )
    .unwrap();
    assert!(k.settle());
    let state = clone_state(&k);
    let worked = state.last().unwrap();
    assert!(worked.ok && worked.exit_code == 0, "{worked:?}");
    assert!(worked.message.contains("Cloning into"), "{worked:?}");
    assert_eq!(state.completed(), 1);
    // 2. Git refused (the folder is not empty): git's exit code 128 and its refusal.
    k.run(
        "remote.clone",
        json!({ "from": bare.to_string_lossy(), "to": target.to_string_lossy() }),
    )
    .unwrap();
    assert!(k.settle());
    let state = clone_state(&k);
    let refused = state.last().unwrap();
    assert!(!refused.ok && refused.exit_code == 128, "{refused:?}");
    assert!(refused.message.contains("already exists"), "{refused:?}");
    assert_eq!(state.completed(), 2);
}

#[test]
fn clone_options_become_git_flags_and_hostile_sources_are_refused() {
    let repo = repo();
    let bare = with_origin(&repo);
    let dir = tempfile::tempdir().unwrap();
    let mut k = plain_kernel();
    let to = dir.path().join("shallow");
    k.run("remote.clone", json!({ "from": format!("file://{}", bare.to_string_lossy()), "to": to.to_string_lossy(), "bare": true, "depth": 1 })).unwrap();
    assert!(k.settle());
    assert!(clone_state(&k).last().unwrap().ok);
    // Without `open` the new repository is not opened.
    assert!(k.kernel.view().active_session().is_none());
    let call = calls_of(&k, "clone").remove(0);
    assert!(
        call.contains(&"--bare".to_owned()) && call.windows(2).any(|w| w == ["--depth", "1"]),
        "{call:?}"
    );
    let before = k.runner.calls().len();
    for params in [
        json!({ "from": "--upload-pack=x", "to": "/tmp/never" }),
        json!({ "from": "ok", "to": "-x" }),
        json!({ "from": "", "to": "/tmp/never" }),
    ] {
        let err = k.run("remote.clone", params.clone()).unwrap_err();
        assert!(
            matches!(err, CommandError::Failed { ref key, .. } if key == "remote.invalid"),
            "{params}: {err:?}"
        );
    }
    assert_eq!(k.runner.calls().len(), before);
}

#[test]
fn clone_over_http_asks_for_the_password_and_a_wrong_one_fails() {
    let (_repo, server, _root) = http_origin("alice", "s3cret");
    let dir = tempfile::tempdir().unwrap();
    let url = format!(
        "http://alice@{}/r.git",
        server.url().trim_start_matches("http://")
    );
    let mut c = credential_kernel();
    let target = dir.path().join("ok");
    c.k.run(
        "remote.clone",
        json!({ "from": url, "to": target.to_string_lossy() }),
    )
    .unwrap();
    wait_until("the clone prompt", || {
        c.k.kernel.process_inbox();
        clone_state(&c.k).awaiting().is_some()
    });
    assert!(clone_state(&c.k).awaiting().unwrap().starts_with("Password for"));
    c.k.kernel
        .dispatch(
            CommandRequest::new("remote.answerCredential", Origin::Ui)
                .with_params(json!({ "operation": "clone", "value": "s3cret" })),
        )
        .unwrap();
    wait_until("the clone to end", || {
        c.k.kernel.process_inbox();
        clone_state(&c.k).running().is_none()
    });
    assert!(
        clone_state(&c.k).last().unwrap().ok,
        "{:?}",
        clone_state(&c.k).last()
    );
    assert!(target.join("a.txt").exists());
    // Wrong password.
    let bad = dir.path().join("bad");
    c.k.run(
        "remote.clone",
        json!({ "from": url, "to": bad.to_string_lossy() }),
    )
    .unwrap();
    wait_until("the clone prompt", || {
        c.k.kernel.process_inbox();
        clone_state(&c.k).awaiting().is_some()
    });
    c.k.kernel
        .dispatch(
            CommandRequest::new("remote.answerCredential", Origin::Ui)
                .with_params(json!({ "operation": "clone", "value": "nope" })),
        )
        .unwrap();
    wait_until("the clone to end", || {
        c.k.kernel.process_inbox();
        clone_state(&c.k).running().is_none()
    });
    assert!(!clone_state(&c.k).last().unwrap().ok);
    assert!(!bad.join("a.txt").exists());
}

#[test]
fn cancelling_a_clone_that_waits_for_a_password_leaves_no_git_process() {
    let (_repo, server, _root) = http_origin("alice", "s3cret");
    let dir = tempfile::tempdir().unwrap();
    let marker = format!("cancelclone{}", std::process::id());
    let target = dir.path().join(&marker);
    let url = format!(
        "http://alice@{}/r.git",
        server.url().trim_start_matches("http://")
    );
    let mut c = credential_kernel();
    c.k.run(
        "remote.clone",
        json!({ "from": url, "to": target.to_string_lossy() }),
    )
    .unwrap();
    wait_until("the clone prompt", || {
        c.k.kernel.process_inbox();
        clone_state(&c.k).awaiting().is_some()
    });
    assert!(c
        .k
        .run("remote.cancelClone", json!(null))
        .unwrap()
        .as_bool()
        .unwrap());
    wait_until("the clone to end", || {
        c.k.kernel.process_inbox();
        clone_state(&c.k).running().is_none()
    });
    assert!(clone_state(&c.k).last().unwrap().cancelled);
    // A clone the person stopped is counted and has no exit code of git's own.
    assert_eq!(clone_state(&c.k).last().unwrap().exit_code, -1);
    assert_eq!(clone_state(&c.k).completed(), 1);
    // No git is left that mentions the target.
    let alive = std::process::Command::new("pgrep")
        .args(["-f", &marker])
        .output()
        .unwrap();
    assert!(
        alive.stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&alive.stdout)
    );
    // Cancelling again with nothing running is a plain "false".
    assert!(!c
        .k
        .run("remote.cancelClone", json!(null))
        .unwrap()
        .as_bool()
        .unwrap());
}

#[test]
fn a_second_clone_is_refused_while_one_runs() {
    let (_repo, server, _root) = http_origin("alice", "s3cret");
    let dir = tempfile::tempdir().unwrap();
    let url = format!(
        "http://alice@{}/r.git",
        server.url().trim_start_matches("http://")
    );
    let mut c = credential_kernel();
    c.k.run(
        "remote.clone",
        json!({ "from": url, "to": dir.path().join("a").to_string_lossy() }),
    )
    .unwrap();
    wait_until("the clone prompt", || {
        c.k.kernel.process_inbox();
        clone_state(&c.k).awaiting().is_some()
    });
    let err =
        c.k.run(
            "remote.clone",
            json!({ "from": url, "to": dir.path().join("b").to_string_lossy() }),
        )
        .unwrap_err();
    assert!(
        matches!(err, CommandError::Failed { ref key, .. } if key == "remote.cloneBusy"),
        "{err:?}"
    );
    c.k.run("remote.cancelClone", json!(null)).unwrap();
    wait_until("the clone to end", || {
        c.k.kernel.process_inbox();
        clone_state(&c.k).running().is_none()
    });
}

/// Bug: `git push --force` covers every ref of the command, so ticking Force on one row of "Push multiple branches" also overwrote the
/// others. Only the forced row may overwrite; the other one is rejected like any push that is behind.
#[test]
fn force_on_one_of_several_pushed_branches_does_not_overwrite_the_others() {
    let repo = repo();
    let bare = with_origin(&repo);
    let current = branch(&repo);
    repo.git(&["branch", "side"]).unwrap();
    repo.git(&["push", "-q", "origin", "side"]).unwrap();
    // The remote's `side` moves ahead, so the local one is behind it; the current branch is rewritten and needs the force.
    let git_dir = bare.to_string_lossy().into_owned();
    let theirs = {
        let tree = repo
            .git(&["--git-dir", &git_dir, "rev-parse", "side^{tree}"])
            .unwrap();
        let commit = repo
            .git(&[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "--git-dir",
                &git_dir,
                "commit-tree",
                &tree,
                "-p",
                "side",
                "-m",
                "theirs",
            ])
            .unwrap();
        repo.git(&["--git-dir", &git_dir, "update-ref", "refs/heads/side", &commit])
            .unwrap();
        commit
    };
    repo.git(&["commit", "-q", "--amend", "-m", "mine"]).unwrap();
    let mut k = plain_kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "remote.pushRefs",
        json!({ "remote": "origin", "confirmed": true, "refs": [
            { "localBranch": current, "remoteBranch": current, "force": "force" },
            { "localBranch": "side", "remoteBranch": "side" },
        ] }),
    )
    .unwrap();
    let remote = |name: &str| repo.git(&["--git-dir", &git_dir, "rev-parse", name]).unwrap();
    assert_eq!(
        remote(&current),
        repo.git(&["rev-parse", "HEAD"]).unwrap(),
        "the forced row"
    );
    assert_eq!(remote("side"), theirs, "the row without Force keeps their commit");
    assert_eq!(
        last(&k, id).outcome,
        Outcome::Failed,
        "git says the other row was rejected"
    );
}

/// Bug: a bare `--force-with-lease` covers every ref of the command, so a lease on one row also let another, older row overwrite.
#[test]
fn force_with_lease_on_one_of_several_pushed_branches_does_not_overwrite_the_others() {
    let repo = repo();
    let bare = with_origin(&repo);
    let current = branch(&repo);
    // `side` is on the remote with a commit the local branch does not have, and the remote-tracking ref is up to date.
    repo.git(&["checkout", "-q", "-b", "side"]).unwrap();
    repo.commit_file("t.txt", "t\n", "theirs").unwrap();
    repo.git(&["push", "-q", "origin", "side"]).unwrap();
    let theirs = repo.git(&["rev-parse", "HEAD"]).unwrap();
    repo.git(&["reset", "-q", "--hard", "HEAD~1"]).unwrap();
    repo.git(&["checkout", "-q", &current]).unwrap();
    repo.git(&["commit", "-q", "--amend", "-m", "mine"]).unwrap();
    let mut k = plain_kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "remote.pushRefs",
        json!({ "remote": "origin", "refs": [
            { "localBranch": current, "remoteBranch": current, "force": "force-with-lease" },
            { "localBranch": "side", "remoteBranch": "side" },
        ] }),
    )
    .unwrap();
    let git_dir = bare.to_string_lossy().into_owned();
    let remote = |name: &str| repo.git(&["--git-dir", &git_dir, "rev-parse", name]).unwrap();
    assert_eq!(
        remote(&current),
        repo.git(&["rev-parse", "HEAD"]).unwrap(),
        "the leased row"
    );
    assert_eq!(remote("side"), theirs, "the row without Force keeps their commit");
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
}

/// Bug: `remote.pushRefs` deleted a remote branch with no yes, unlike `remote.deleteBranches`. Deleting asks first, whoever calls.
#[test]
fn deleting_a_remote_branch_by_a_multi_ref_push_asks_first() {
    let repo = repo();
    let bare = with_origin(&repo);
    let git_dir = bare.to_string_lossy().into_owned();
    repo.git(&["push", "-q", "origin", "HEAD:refs/heads/side"])
        .unwrap();
    let mut k = plain_kernel();
    let id = open(&mut k, &repo);
    let params = |confirmed: bool| json!({ "remote": "origin", "confirmed": confirmed, "refs": [{ "remoteBranch": "side", "localBranch": "", "delete": true }] });
    let heads = || {
        repo.git(&["--git-dir", &git_dir, "branch", "--list", "side"])
            .unwrap()
    };
    let before = finished(&k, id);
    let err = on(&mut k, id, "remote.pushRefs", params(false)).unwrap_err();
    assert!(matches!(err, CommandError::NeedsConfirm(_)), "{err:?}");
    assert_eq!(finished(&k, id), before, "nothing ran");
    assert!(heads().contains("side"));
    on(&mut k, id, "remote.pushRefs", params(true)).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(heads(), "");
}
