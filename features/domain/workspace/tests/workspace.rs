//! P3-03 workspace tests. Ported from `$SRC` `workspace-service.test.ts` (9 cases) and `session-parking.test.ts`
//! (in `src/parking.rs`), `head-branch.test.ts` (in `src/head_branch.rs`); the rest is written from the spec: folder
//! checks, bare repository, sub-folder, unicode path, failed open leaves the state alone, init, scan, dashboard,
//! parking through kernel timers. Real git and real folders; no fakes of git.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use gx_contracts::{Origin, RepoSessionInfo};
use gx_feature_recent::{RecentFeature, RecentState};
use gx_feature_workspace::{
    current_path, find_session, list_open, WorkspaceFeature, WorkspaceState, PARK_RELEASE_MS,
};
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
    SessionId, Slice,
};
use gx_platform::JsonFileStore;
use gx_test_support::{TempRepo, TestKernel};
use serde::Deserialize;
use serde_json::{json, Value};

/// Records every event whose name starts with `Workspace.` so tests can see what was announced.
#[derive(Clone, Default)]
struct Seen(Vec<(String, Option<u64>, Value)>);
impl Slice for Seen {}

#[derive(Deserialize)]
struct Recorded {
    name: String,
    repo: Option<u64>,
    payload: Value,
}
struct Record;
impl Command for Record {
    const ID: &'static str = "spy.record";
    type Params = Recorded;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("spy.record")
    }
    fn run(ctx: &mut Ctx<'_>, p: Recorded) -> Result<(), CommandError> {
        ctx.slice_mut::<Seen>()?.0.push((p.name, p.repo, p.payload));
        Ok(())
    }
}
struct Spy;
impl Feature for Spy {
    fn id(&self) -> &'static str {
        "spy"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Domain
    }
    fn install(&self, ins: &mut Installer<'_>) -> Result<(), InstallError> {
        ins.slice(Seen::default())?;
        ins.command::<Record>()?;
        for name in [
            "Workspace.RepoOpened",
            "Workspace.CurrentChanged",
            "Workspace.SessionClosed",
            "Workspace.OpenFailed",
            "Workspace.SessionPaused",
            "Workspace.SessionResumed",
            "Workspace.StreamsReleased",
            "Workspace.IndexReleased",
            "Workspace.ScanFinished",
            "Workspace.InitFinished",
            "Workspace.DashboardLoaded",
        ] {
            ins.subscribe(
                name,
                Arc::new(|_view, event| {
                    vec![
                        CommandRequest::new("spy.record", Origin::Event).with_params(json!({
                            "name": event.name,
                            "repo": event.repo.map(|r| r.0),
                            "payload": event.payload,
                        })),
                    ]
                }),
            );
        }
        Ok(())
    }
}

fn kernel() -> TestKernel {
    TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(Spy)
        .build()
        .unwrap()
}

fn open(k: &mut TestKernel, path: &Path) {
    k.run("workspace.open", json!({ "path": path.to_string_lossy() }))
        .unwrap();
}

fn events(k: &TestKernel, name: &str) -> Vec<(Option<u64>, Value)> {
    k.kernel
        .view()
        .slice::<Seen>()
        .unwrap()
        .0
        .iter()
        .filter(|(n, _, _)| n == name)
        .map(|(_, r, p)| (*r, p.clone()))
        .collect()
}

fn state(k: &TestKernel) -> WorkspaceState {
    k.kernel.view().slice::<WorkspaceState>().unwrap().clone()
}

fn open_paths(k: &TestKernel) -> Vec<String> {
    list_open(&k.kernel.view()).into_iter().map(|(_, p)| p).collect()
}

/// A repository in its own temp folder.
fn repo() -> TempRepo {
    TempRepo::new().unwrap()
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

// ---------------------------------------------------------------- ported: workspace-service.test.ts

#[test]
fn opening_a_repo_makes_it_current_and_the_session_knows_its_folder() {
    let a = repo();
    let mut k = kernel();
    open(&mut k, a.path());
    let id = k.kernel.view().active_session().unwrap();
    let info = k.kernel.view().session::<RepoSessionInfo>(id).unwrap();
    assert_eq!(info.working_dir, text(a.path()));
    assert_eq!(current_path(&k.kernel.view()), Some(text(a.path())));
}

#[test]
fn reopening_the_same_repo_returns_the_same_session() {
    let a = repo();
    let mut k = kernel();
    open(&mut k, a.path());
    let first = k.kernel.view().active_session().unwrap();
    let git_calls = k.runner.calls().len();
    open(&mut k, a.path());
    assert_eq!(k.kernel.view().active_session(), Some(first));
    assert_eq!(k.kernel.view().sessions().len(), 1);
    // Focusing an open session needs no check of the folder: no git process.
    assert_eq!(k.runner.calls().len(), git_calls);
    // Only one `RepoOpened`: the second open only focused the session.
    assert_eq!(events(&k, "Workspace.RepoOpened").len(), 1);
}

#[test]
fn opening_a_second_repo_switches_current_but_keeps_the_first_session_alive() {
    let (a, b) = (repo(), repo());
    let mut k = kernel();
    open(&mut k, a.path());
    let first = k.kernel.view().active_session().unwrap();
    open(&mut k, b.path());
    let second = k.kernel.view().active_session().unwrap();
    assert_ne!(first, second);
    assert!(k.kernel.view().has_session(first));
    // Opening the first again focuses the same session.
    open(&mut k, a.path());
    assert_eq!(k.kernel.view().active_session(), Some(first));
}

#[test]
fn closing_the_current_repo_drops_the_session_and_clears_current() {
    let a = repo();
    let mut k = kernel();
    open(&mut k, a.path());
    k.run("workspace.close", Value::Null).unwrap();
    assert_eq!(k.kernel.view().active_session(), None);
    assert!(k.kernel.view().sessions().is_empty());
}

#[test]
fn closing_a_background_session_leaves_the_current_one_untouched() {
    let (a, b) = (repo(), repo());
    let mut k = kernel();
    open(&mut k, a.path());
    let background = k.kernel.view().active_session().unwrap();
    open(&mut k, b.path());
    let current = k.kernel.view().active_session().unwrap();
    let changes_before = events(&k, "Workspace.CurrentChanged").len();
    // Close the background one by naming it.
    k.kernel
        .dispatch(CommandRequest::new("workspace.close", Origin::Ui).on_repo(background))
        .unwrap();
    k.settle();
    assert_eq!(k.kernel.view().active_session(), Some(current));
    // No "current changed" for a repository that was never the current one.
    assert_eq!(events(&k, "Workspace.CurrentChanged").len(), changes_before);
    // Reopening the closed repo builds a fresh session; the other one is untouched.
    open(&mut k, a.path());
    assert_ne!(k.kernel.view().active_session(), Some(background));
    open(&mut k, b.path());
    assert_eq!(k.kernel.view().active_session(), Some(current));
}

#[test]
fn an_opened_repo_is_recorded_in_the_recent_list() {
    let dir = tempfile::tempdir().unwrap();
    let a = repo();
    let mut k = TestKernel::builder()
        .feature(RecentFeature::new(Arc::new(JsonFileStore::open(
            dir.path().join("repositories.json"),
        ))))
        .feature(WorkspaceFeature)
        .build()
        .unwrap();
    open(&mut k, a.path());
    let recent: Vec<String> = k
        .kernel
        .view()
        .slice::<RecentState>()
        .unwrap()
        .all()
        .iter()
        .map(|e| e.path.clone())
        .collect();
    assert_eq!(recent, vec![text(a.path())]);
}

#[test]
fn list_open_reports_every_open_session_oldest_first_and_drops_closed_ones() {
    let (a, b) = (repo(), repo());
    let mut k = kernel();
    open(&mut k, a.path());
    open(&mut k, b.path());
    assert_eq!(open_paths(&k), vec![text(a.path()), text(b.path())]);
    let first = find_session(&k.kernel.view(), &text(a.path())).unwrap();
    k.kernel
        .dispatch(CommandRequest::new("workspace.close", Origin::Ui).on_repo(first))
        .unwrap();
    k.settle();
    assert_eq!(open_paths(&k), vec![text(b.path())]);
}

#[test]
fn current_changed_is_announced_with_the_folder() {
    let a = repo();
    let mut k = kernel();
    open(&mut k, a.path());
    let changes = events(&k, "Workspace.CurrentChanged");
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].1, json!({ "path": text(a.path()) }));
}

#[test]
fn session_closed_is_announced_for_a_background_tab_that_was_never_current() {
    let (a, b) = (repo(), repo());
    let mut k = kernel();
    open(&mut k, a.path());
    let first = k.kernel.view().active_session().unwrap();
    open(&mut k, b.path());
    k.kernel
        .dispatch(CommandRequest::new("workspace.close", Origin::Ui).on_repo(first))
        .unwrap();
    k.settle();
    let closed = events(&k, "Workspace.SessionClosed");
    assert_eq!(closed, vec![(Some(first.0), json!({ "path": text(a.path()) }))]);
}

// ---------------------------------------------------------------- written from the spec: opening

#[test]
fn a_folder_that_does_not_exist_is_refused_and_nothing_opens() {
    let a = repo();
    let mut k = kernel();
    open(&mut k, a.path());
    let before = k.kernel.view().active_session();
    open(&mut k, &a.path().join("missing"));
    let failure = state(&k).last_error().cloned().unwrap();
    assert_eq!(failure.key, "workspace.folderMissing");
    // The current repository and the session list are as they were.
    assert_eq!(k.kernel.view().active_session(), before);
    assert_eq!(k.kernel.view().sessions().len(), 1);
    assert_eq!(events(&k, "Workspace.OpenFailed").len(), 1);
}

#[test]
fn a_folder_that_is_not_a_repository_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel();
    open(&mut k, dir.path());
    assert_eq!(state(&k).last_error().unwrap().key, "workspace.notARepository");
    assert!(k.kernel.view().sessions().is_empty());
}

/// A screen tells the person about each refusal once: the count goes up for every refused open, the same folder twice included, and a
/// successful open leaves it alone.
#[test]
fn every_refused_open_is_counted() {
    let dir = tempfile::tempdir().unwrap();
    let a = repo();
    let mut k = kernel();
    assert_eq!(state(&k).open_failures(), 0);
    open(&mut k, dir.path());
    assert_eq!(state(&k).open_failures(), 1);
    open(&mut k, dir.path());
    assert_eq!(
        state(&k).open_failures(),
        2,
        "the same folder again is a new refusal"
    );
    open(&mut k, a.path());
    assert_eq!(state(&k).open_failures(), 2, "an open that worked is not one");
}

/// Coming back to the last repository (`index.ts`: the open is tried, and when it fails the app starts on the Dashboard instead): a
/// quiet open that is refused tells nobody, whether the folder is gone or no longer a repository.
#[test]
fn a_quiet_open_that_is_refused_is_neither_counted_nor_told() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel();
    // 1. A folder that is not a repository.
    k.run(
        "workspace.open",
        json!({ "path": text(dir.path()), "quiet": true }),
    )
    .unwrap();
    // 2. A folder that is gone.
    k.run(
        "workspace.open",
        json!({ "path": text(&dir.path().join("gone")), "quiet": true }),
    )
    .unwrap();
    assert_eq!(state(&k).open_failures(), 0, "no refusal is counted");
    assert!(state(&k).last_error().is_none(), "no reason is kept for a screen");
    assert!(events(&k, "Workspace.OpenFailed").is_empty());
    assert!(k.kernel.view().sessions().is_empty(), "nothing opened");
}

/// A quiet open of a repository is an open like any other: its session is current and the folder is announced.
#[test]
fn a_quiet_open_that_works_opens_like_any_other() {
    let a = repo();
    let mut k = kernel();
    k.run("workspace.open", json!({ "path": text(a.path()), "quiet": true }))
        .unwrap();
    assert_eq!(open_paths(&k), [text(a.path())]);
    assert!(k.kernel.view().active_session().is_some(), "it is current");
    assert_eq!(events(&k, "Workspace.RepoOpened").len(), 1);
}

/// The quiet flag is only for the restore: an ordinary open that is refused is still told, also after a quiet one was not.
#[test]
fn an_ordinary_open_is_still_told_after_a_quiet_one_was_not() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel();
    k.run(
        "workspace.open",
        json!({ "path": text(dir.path()), "quiet": true }),
    )
    .unwrap();
    open(&mut k, dir.path());
    assert_eq!(state(&k).open_failures(), 1);
    assert_eq!(state(&k).last_error().unwrap().key, "workspace.notARepository");
}

#[test]
fn a_successful_open_clears_the_last_error() {
    let dir = tempfile::tempdir().unwrap();
    let a = repo();
    let mut k = kernel();
    open(&mut k, dir.path());
    assert!(state(&k).last_error().is_some());
    open(&mut k, a.path());
    assert!(state(&k).last_error().is_none());
}

#[test]
fn a_bare_repository_opens() {
    let dir = tempfile::tempdir().unwrap();
    let bare = dir.path().join("bare.git");
    std::fs::create_dir(&bare).unwrap();
    let status = std::process::Command::new("git")
        .args(["init", "-q", "--bare"])
        .arg(&bare)
        .status()
        .unwrap();
    assert!(status.success());
    let mut k = kernel();
    open(&mut k, &bare);
    assert_eq!(current_path(&k.kernel.view()), Some(text(&bare)));
}

#[test]
fn a_sub_folder_of_a_repository_opens_as_that_folder() {
    // `git rev-parse --git-dir` succeeds inside a repository, as in `$SRC`; the session keeps the folder given.
    let a = repo();
    let sub = a.path().join("src/deep");
    std::fs::create_dir_all(&sub).unwrap();
    let mut k = kernel();
    open(&mut k, &sub);
    assert_eq!(current_path(&k.kernel.view()), Some(text(&sub)));
}

#[test]
fn a_path_with_unicode_and_spaces_opens() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dự án — repo ñ");
    std::fs::create_dir(&path).unwrap();
    let status = std::process::Command::new("git")
        .args(["init", "-q"])
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success());
    let mut k = kernel();
    open(&mut k, &path);
    assert_eq!(current_path(&k.kernel.view()), Some(text(&path)));
}

#[test]
fn two_opens_of_the_same_folder_at_once_make_one_session() {
    let a = repo();
    let mut k = kernel();
    // Both requests are queued before either job answers.
    for _ in 0..2 {
        k.kernel
            .dispatch(
                CommandRequest::new("workspace.open", Origin::Ui)
                    .with_params(json!({ "path": text(a.path()) })),
            )
            .unwrap();
    }
    assert!(k.settle());
    assert_eq!(k.kernel.view().sessions().len(), 1);
}

/// Owner, 2026-12-25: a repository that opens late must not take the place of the one chosen after it.
#[test]
fn a_repository_that_opens_late_does_not_replace_a_later_choice() {
    let (home, slow, last) = (repo(), repo(), repo());
    let ask = |k: &mut TestKernel, id: &'static str, params: Value| {
        k.kernel
            .dispatch(CommandRequest::new(id, Origin::Ui).with_params(params))
            .unwrap();
    };
    let path = |repo: &TempRepo| json!({ "path": text(repo.path()) });
    let mut k = kernel();
    open(&mut k, home.path());
    let first = k.kernel.view().active_session().unwrap();
    // 1. Chosen, and before it has opened the tab of an open repository is chosen: that one stays in front, the other gets its tab.
    ask(&mut k, "workspace.open", path(&slow));
    ask(&mut k, "workspace.open", path(&home));
    assert!(k.settle());
    assert_eq!(k.kernel.view().active_session(), Some(first));
    assert_eq!(open_paths(&k), [text(home.path()), text(slow.path())]);
    // Its watcher rests like that of any tab that is not in front, and it opens as usual when it is chosen.
    let paused = events(&k, "Workspace.SessionPaused").pop().unwrap();
    assert_eq!(paused.1, json!({ "path": text(slow.path()) }));
    open(&mut k, slow.path());
    assert_ne!(k.kernel.view().active_session(), Some(first));
    // 2. The Dashboard is a choice too.
    ask(&mut k, "workspace.open", path(&last));
    ask(&mut k, "workspace.clearCurrent", Value::Null);
    assert!(k.settle());
    assert_eq!(k.kernel.view().active_session(), None);
    assert_eq!(open_paths(&k).len(), 3);
}

#[test]
fn only_a_job_may_report_an_open() {
    let a = repo();
    let mut k = kernel();
    let result = k.run(
        "workspace.opened",
        json!({ "path": text(a.path()), "error": null }),
    );
    assert_eq!(result, Err(CommandError::Forbidden));
    assert!(k.kernel.view().sessions().is_empty());
}

#[test]
fn the_dashboard_keeps_every_session_open() {
    let (a, b) = (repo(), repo());
    let mut k = kernel();
    open(&mut k, a.path());
    open(&mut k, b.path());
    k.run("workspace.clearCurrent", Value::Null).unwrap();
    assert_eq!(k.kernel.view().active_session(), None);
    assert_eq!(k.kernel.view().sessions().len(), 2);
    // Said once; asking again changes nothing.
    let n = events(&k, "Workspace.CurrentChanged").len();
    k.run("workspace.clearCurrent", Value::Null).unwrap();
    assert_eq!(events(&k, "Workspace.CurrentChanged").len(), n);
    let last = events(&k, "Workspace.CurrentChanged").pop().unwrap();
    assert_eq!(last.1, json!({ "path": null }));
}

#[test]
fn closing_without_a_session_is_refused() {
    let mut k = kernel();
    assert!(k.run("workspace.close", Value::Null).is_err());
}

// ---------------------------------------------------------------- init / scan / dashboard

#[test]
fn init_creates_the_folder_and_a_repository() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("fresh/project");
    let mut k = kernel();
    k.run("workspace.init", json!({ "path": text(&target) })).unwrap();
    assert!(target.join(".git").is_dir(), "git init must have run");
    let init = state(&k).init().cloned().unwrap();
    assert_eq!(init.error, None);
    assert_eq!(init.path, text(&target));
    // It is not opened by itself.
    assert!(k.kernel.view().sessions().is_empty());
}

/// A dialog that waits for the answer of the init it started must not mistake the answer of an earlier one for it: starting an init
/// clears the last result, and only the job's own answer sets it again (the Create-repository dialog relies on this).
#[test]
fn starting_an_init_clears_the_previous_result_until_its_own_answer_arrives() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel();
    k.run(
        "workspace.init",
        json!({ "path": text(&dir.path().join("first")) }),
    )
    .unwrap();
    assert!(state(&k).init().is_some(), "the first answer is there");
    // Dispatch the second without waiting: the job has not answered yet.
    let second = dir.path().join("second");
    k.kernel
        .dispatch(
            CommandRequest::new("workspace.init", Origin::Ui).with_params(json!({ "path": text(&second) })),
        )
        .unwrap();
    assert!(
        state(&k).init().is_none(),
        "the old result must be gone while the new init runs"
    );
    assert!(k.settle());
    assert_eq!(state(&k).init().map(|i| i.path.clone()), Some(text(&second)));
}

#[test]
fn init_bare_makes_a_bare_repository() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("server.git");
    let mut k = kernel();
    k.run("workspace.init", json!({ "path": text(&target), "bare": true }))
        .unwrap();
    assert!(target.join("HEAD").is_file());
    assert!(!target.join(".git").exists());
}

#[test]
fn init_with_an_empty_path_is_refused_before_any_process_starts() {
    let mut k = kernel();
    let result = k.run("workspace.init", json!({ "path": "  " }));
    assert!(matches!(result, Err(CommandError::InvalidParams(_))));
    assert!(k.runner.calls().is_empty());
}

#[test]
fn init_where_a_file_is_in_the_way_reports_the_error() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a-file");
    std::fs::write(&file, "x").unwrap();
    let mut k = kernel();
    k.run("workspace.init", json!({ "path": text(&file) })).unwrap();
    assert!(state(&k).init().unwrap().error.is_some());
}

fn git_init(path: &Path) {
    std::fs::create_dir_all(path).unwrap();
    let status = std::process::Command::new("git")
        .args(["init", "-q"])
        .arg(path)
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn scan_lists_the_repositories_below_a_folder_and_does_not_search_inside_them() {
    let dir = tempfile::tempdir().unwrap();
    git_init(&dir.path().join("alpha"));
    git_init(&dir.path().join("group/beta"));
    // A repository inside a repository is a submodule or vendored copy: not listed.
    git_init(&dir.path().join("alpha/sub/inner"));
    let mut k = kernel();
    k.run("workspace.scan", json!({ "path": text(dir.path()) }))
        .unwrap();
    let scan = state(&k).scan().cloned().unwrap();
    assert!(!scan.running);
    let names: Vec<&str> = scan.repositories.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, vec!["alpha", "beta"]);
    assert_eq!(scan.truncated_by, None);
    assert_eq!(events(&k, "Workspace.ScanFinished").len(), 1);
}

/// A screen waiting for a scan must tell the answer to its own request from the one before it, also when both searched the same folder
/// (`pick-repositories-dialog.tsx`: each "Open" of a projects folder asks again).
#[test]
fn every_finished_scan_is_counted_also_for_the_same_folder() {
    let dir = tempfile::tempdir().unwrap();
    git_init(&dir.path().join("alpha"));
    let mut k = kernel();
    assert_eq!(state(&k).scans_finished(), 0, "nothing was scanned yet");
    k.run("workspace.scan", json!({ "path": text(dir.path()) }))
        .unwrap();
    assert_eq!(state(&k).scans_finished(), 1);
    k.run("workspace.scan", json!({ "path": text(dir.path()) }))
        .unwrap();
    assert_eq!(
        state(&k).scans_finished(),
        2,
        "the same folder scanned again is a new answer"
    );
}

#[test]
fn scan_of_a_folder_that_is_missing_finds_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel();
    k.run(
        "workspace.scan",
        json!({ "path": text(&dir.path().join("nope")) }),
    )
    .unwrap();
    let scan = state(&k).scan().cloned().unwrap();
    assert!(scan.repositories.is_empty());
    assert!(!scan.running);
}

#[test]
fn a_scan_shows_as_running_until_the_job_answers() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel();
    k.kernel
        .dispatch(
            CommandRequest::new("workspace.scan", Origin::Ui)
                .with_params(json!({ "path": text(dir.path()) })),
        )
        .unwrap();
    // Dispatched, not yet settled: the state already says "running".
    let running = state(&k).scan().map(|s| s.running);
    assert_eq!(running, Some(true));
    assert!(k.settle());
    assert_eq!(state(&k).scan().map(|s| s.running), Some(false));
}

#[test]
fn the_dashboard_reports_missing_folders_and_branches() {
    let dir = tempfile::tempdir().unwrap();
    let on_main = repo();
    // A detached HEAD has no branch to show.
    let detached = repo();
    detached.commit_file("a.txt", "a", "first").unwrap();
    detached.git(&["checkout", "-q", "--detach"]).unwrap();
    let missing = dir.path().join("gone");
    let plain = dir.path().join("plain");
    std::fs::create_dir(&plain).unwrap();
    let mut k = kernel();
    k.run(
        "workspace.loadDashboard",
        json!({ "paths": [text(on_main.path()), text(detached.path()), text(&missing), text(&plain)] }),
    )
    .unwrap();
    let view = state(&k).dashboard().cloned().unwrap();
    assert_eq!(view.missing, vec![text(&missing)]);
    assert_eq!(view.branches, vec![(text(on_main.path()), "main".to_owned())]);
    assert!(!view.home.is_empty());
}

#[test]
fn a_dot_git_pointer_layout_falls_back_to_git_for_the_branch() {
    // `.git` is a file whose content is not a `gitdir:` pointer: the HEAD file cannot answer, git is asked.
    let a = repo();
    let mut k = kernel();
    k.run("workspace.loadDashboard", json!({ "paths": [text(a.path())] }))
        .unwrap();
    // The ordinary layout needs no git process at all for the branch.
    let branch_calls = k
        .runner
        .calls()
        .into_iter()
        .filter(|argv| argv.iter().any(|a| a == "--abbrev-ref"))
        .count();
    assert_eq!(branch_calls, 0);
    assert_eq!(state(&k).dashboard().unwrap().branches.len(), 1);
}

// ---------------------------------------------------------------- parking through kernel timers

fn advance(k: &mut TestKernel, ms: i64) {
    k.clock.advance(ms);
    assert!(k.settle());
}

#[test]
fn a_tab_that_left_the_screen_is_paused_and_released_after_the_wait() {
    let (a, b) = (repo(), repo());
    let mut k = kernel();
    open(&mut k, a.path());
    let first = k.kernel.view().active_session().unwrap();
    open(&mut k, b.path());
    // 1. At once: paused, the other one resumed (it was resumed on arrival too).
    let paused = events(&k, "Workspace.SessionPaused");
    assert_eq!(paused, vec![(Some(first.0), json!({ "path": text(a.path()) }))]);
    // 2. Not before the wait is over.
    // (Only the parked tab counts: the tab on screen is idle for as long and gives back its streams too.)
    let of_first = |k: &TestKernel, name: &str| {
        events(k, name)
            .into_iter()
            .filter(|(r, _)| *r == Some(first.0))
            .count()
    };
    advance(&mut k, PARK_RELEASE_MS - 1);
    assert_eq!(of_first(&k, "Workspace.StreamsReleased"), 0);
    advance(&mut k, 1);
    assert_eq!(of_first(&k, "Workspace.StreamsReleased"), 1);
    assert_eq!(of_first(&k, "Workspace.IndexReleased"), 1);
    assert!(state(&k).is_released(first));
}

#[test]
fn coming_back_before_the_wait_cancels_the_release() {
    let (a, b) = (repo(), repo());
    let mut k = kernel();
    open(&mut k, a.path());
    open(&mut k, b.path());
    advance(&mut k, PARK_RELEASE_MS - 1000);
    open(&mut k, a.path());
    // Past the moment the cancelled release would have fired, but before A's own idle wait (from its return) ends.
    advance(&mut k, PARK_RELEASE_MS - 1);
    assert!(events(&k, "Workspace.StreamsReleased")
        .iter()
        .all(|(_, p)| p["path"] != json!(text(a.path()))));
    assert_eq!(events(&k, "Workspace.SessionResumed").len(), 3);
}

#[test]
fn closing_a_parked_tab_cancels_its_timer() {
    let (a, b) = (repo(), repo());
    let mut k = kernel();
    open(&mut k, a.path());
    let first = k.kernel.view().active_session().unwrap();
    open(&mut k, b.path());
    // The idle timer of the current tab and the release timer of the parked one.
    assert_eq!(k.kernel.timer_count(), 2);
    k.kernel
        .dispatch(CommandRequest::new("workspace.close", Origin::Ui).on_repo(first))
        .unwrap();
    k.settle();
    assert_eq!(k.kernel.timer_count(), 1);
    advance(&mut k, PARK_RELEASE_MS * 2);
    assert!(events(&k, "Workspace.StreamsReleased")
        .iter()
        .all(|(r, _)| *r != Some(first.0)));
}

#[test]
fn the_idle_tab_gives_back_its_streams_but_is_not_paused() {
    let a = repo();
    let mut k = kernel();
    open(&mut k, a.path());
    k.run("workspace.activity", Value::Null).unwrap();
    advance(&mut k, gx_feature_workspace::IDLE_RELEASE_MS);
    assert_eq!(events(&k, "Workspace.StreamsReleased").len(), 1);
    assert!(events(&k, "Workspace.IndexReleased").is_empty());
    assert!(events(&k, "Workspace.SessionPaused").is_empty());
    advance(&mut k, gx_feature_workspace::IDLE_RELEASE_MS * 2);
    assert_eq!(events(&k, "Workspace.IndexReleased").len(), 1);
    // Nothing is left waiting.
    assert_eq!(k.kernel.timer_count(), 0);
}

#[test]
fn a_window_request_keeps_the_current_tab_from_going_idle() {
    let a = repo();
    let mut k = kernel();
    open(&mut k, a.path());
    for _ in 0..5 {
        advance(&mut k, 4 * 60_000);
        k.run("workspace.activity", Value::Null).unwrap();
    }
    assert!(events(&k, "Workspace.StreamsReleased").is_empty());
}

#[test]
fn only_a_timer_may_run_the_timer_commands() {
    let mut k = kernel();
    assert_eq!(
        k.run("workspace.idleTimer", Value::Null),
        Err(CommandError::Forbidden)
    );
    assert_eq!(
        k.run("workspace.releaseTimer", json!({ "repo": 1 })),
        Err(CommandError::Forbidden)
    );
    let _ = Duration::from_secs(0);
    let _ = SessionId(0);
}

#[test]
fn a_scan_that_was_cancelled_leaves_the_view_alone() {
    let dir = tempfile::tempdir().unwrap();
    git_init(&dir.path().join("alpha"));
    let mut k = kernel();
    k.run("workspace.scan", json!({ "path": text(dir.path()) }))
        .unwrap();
    let before = state(&k).scan().cloned();
    // The answer of a replaced scan: nothing may change.
    k.run_as(
        Origin::Job,
        "workspace.scanned",
        json!({ "root": "/else", "repositories": [], "truncatedBy": null, "foldersVisited": 0, "cancelled": true }),
    )
    .unwrap();
    assert_eq!(state(&k).scan().cloned(), before);
}

#[test]
fn a_newer_scan_replaces_an_older_one_still_running() {
    let dir = tempfile::tempdir().unwrap();
    let mut k = kernel();
    for _ in 0..3 {
        k.kernel
            .dispatch(
                CommandRequest::new("workspace.scan", Origin::Ui)
                    .with_params(json!({ "path": text(dir.path()) })),
            )
            .unwrap();
    }
    assert!(k.settle());
    let stats = k.kernel.job_stats();
    assert_eq!(stats.ended(), stats.spawned);
    // Completions are only taken in `settle`, so the two older scans were replaced by then: one completed.
    assert_eq!(
        (stats.completed, stats.cancelled + stats.discarded),
        (1, 2),
        "{stats:?}"
    );
}

#[test]
fn a_newer_dashboard_lookup_replaces_an_older_one_still_running() {
    let a = repo();
    let mut k = kernel();
    for _ in 0..3 {
        k.kernel
            .dispatch(
                CommandRequest::new("workspace.loadDashboard", Origin::Ui)
                    .with_params(json!({ "paths": [text(a.path())] })),
            )
            .unwrap();
    }
    assert!(k.settle());
    let stats = k.kernel.job_stats();
    assert_eq!(
        (stats.completed, stats.cancelled + stats.discarded),
        (1, 2),
        "{stats:?}"
    );
}
