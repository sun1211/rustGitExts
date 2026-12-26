//! P3-10 `external`. `$SRC` has no unit file for these services, so the tests are written from the spec: the launcher /
//! OS calls recorded by fakes have the exact argv, a difftool really runs through git with the generic `difftool.cmd`
//! override, hostile input never starts a process.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gx_contracts::Origin;
use gx_feature_external::{ExternalFeature, ExternalState, Preview, PREVIEW_KEPT_MS};
use gx_feature_operations::{OperationsFeature, OperationsState, Outcome};
use gx_feature_status::StatusFeature;
use gx_feature_workspace::WorkspaceFeature;
use gx_kernel::{CommandError, CommandRequest, SessionId};
use gx_platform::{LaunchKind, LaunchRequest, LaunchResult, Launcher, OsIntegration, Unsupported};
use gx_test_support::{TempRepo, TestKernel};
use serde_json::{json, Value};

#[derive(Default)]
struct FakeLauncher {
    launches: Mutex<Vec<LaunchRequest>>,
}

impl Launcher for FakeLauncher {
    fn supports(&self, _kind: LaunchKind) -> bool {
        true
    }
    fn launch(&self, request: &LaunchRequest) -> LaunchResult {
        self.launches.lock().unwrap().push(request.clone());
        LaunchResult { exit_code: None }
    }
}

#[derive(Default)]
struct FakeOs {
    calls: Mutex<Vec<String>>,
}

impl OsIntegration for FakeOs {
    fn add_recent_document(&self, _p: &Path) -> Result<(), Unsupported> {
        Err(Unsupported)
    }
    fn clear_recent_documents(&self) -> Result<(), Unsupported> {
        Err(Unsupported)
    }
    fn set_dock_badge(&self, _t: &str) -> Result<(), Unsupported> {
        Err(Unsupported)
    }
    fn bounce_dock(&self) -> Result<(), Unsupported> {
        Err(Unsupported)
    }
    fn open_in_terminal(&self, app: &str, dir: &Path) -> Result<bool, Unsupported> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("terminal {app} {}", dir.display()));
        Ok(true)
    }
    fn reveal_in_file_manager(&self, path: &Path) -> Result<(), Unsupported> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("reveal {}", path.display()));
        Ok(())
    }
    fn open_external(&self, url: &str) -> Result<(), Unsupported> {
        self.calls.lock().unwrap().push(format!("open {url}"));
        Ok(())
    }
}

struct Setup {
    k: TestKernel,
    launcher: Arc<FakeLauncher>,
    os: Arc<FakeOs>,
    repo: TempRepo,
    id: SessionId,
}

fn setup() -> Setup {
    let launcher = Arc::new(FakeLauncher::default());
    let os = Arc::new(FakeOs::default());
    let runner: Arc<dyn gx_contracts::GitRunner> = Arc::new(gx_platform::StdGitRunner::new(
        "git",
        "git version test",
        Vec::new(),
    ));
    let mut k = TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(StatusFeature::new())
        .feature(OperationsFeature)
        .feature(ExternalFeature)
        .git(runner)
        .service(Arc::clone(&launcher) as Arc<dyn Launcher>)
        .service(Arc::clone(&os) as Arc<dyn OsIntegration>)
        .build()
        .unwrap();
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "one\n", "first").unwrap();
    k.run("workspace.open", json!({ "path": repo.path().to_string_lossy() }))
        .unwrap();
    let id = k.kernel.view().active_session().unwrap();
    Setup {
        k,
        launcher,
        os,
        repo,
        id,
    }
}

fn on(s: &mut Setup, command: &str, params: Value) -> Result<Value, CommandError> {
    let result = s.k.kernel.dispatch(
        CommandRequest::new(command, Origin::Ui)
            .on_repo(s.id)
            .with_params(params),
    );
    s.k.settle();
    result
}

fn app(s: &mut Setup, command: &str, params: Value) -> Result<Value, CommandError> {
    let result =
        s.k.kernel
            .dispatch(CommandRequest::new(command, Origin::Ui).with_params(params));
    s.k.settle();
    result
}

fn invalid(err: &CommandError) -> bool {
    matches!(err, CommandError::Failed { key, .. } if key == "external.invalid")
}

#[test]
fn a_difftool_really_runs_through_git_with_the_generic_cmd_override() {
    let mut s = setup();
    let out: PathBuf = s.repo.path().join("tool-ran.txt");
    // `diff.tool` names a tool git has no driver for; the settings page edits only the generic `difftool.cmd`.
    s.repo.git(&["config", "diff.tool", "mytool"]).unwrap();
    s.repo
        .git(&[
            "config",
            "difftool.cmd",
            &format!("echo \"$LOCAL|$REMOTE\" > '{}'", out.display()),
        ])
        .unwrap();
    s.repo.write("a.txt", "two\n").unwrap();
    on(&mut s, "external.difftool", json!({ "path": "a.txt" })).unwrap();
    let state =
        s.k.kernel
            .view()
            .session::<OperationsState>(s.id)
            .unwrap()
            .finished()
            .back()
            .unwrap()
            .clone();
    assert_eq!(state.outcome, Outcome::Succeeded, "{state:?}");
    let text = std::fs::read_to_string(&out).unwrap();
    assert!(text.contains("a.txt"), "{text}");
    // The override went in front of the subcommand, and the path after `--`.
    let call =
        s.k.runner
            .calls()
            .into_iter()
            .find(|a| a.contains(&"difftool".to_owned()))
            .unwrap();
    let expected_override = format!(
        "difftool.mytool.cmd=echo \"$LOCAL|$REMOTE\" > '{}'",
        out.display()
    );
    assert_eq!(
        call,
        [
            "-c",
            expected_override.as_str(),
            "difftool",
            "--no-prompt",
            "--",
            "a.txt"
        ]
    );
}

#[test]
fn a_failing_tool_is_reported_as_a_failed_operation() {
    let mut s = setup();
    s.repo.git(&["config", "diff.tool", "mytool"]).unwrap();
    s.repo.git(&["config", "difftool.mytool.cmd", "exit 3"]).unwrap();
    // git ignores a tool's exit code unless told to trust it.
    s.repo.git(&["config", "difftool.trustExitCode", "true"]).unwrap();
    s.repo.write("a.txt", "two\n").unwrap();
    on(&mut s, "external.difftool", json!({})).unwrap();
    let state =
        s.k.kernel
            .view()
            .session::<OperationsState>(s.id)
            .unwrap()
            .finished()
            .back()
            .unwrap()
            .clone();
    assert_eq!(state.outcome, Outcome::Failed);
}

#[test]
fn mergetool_passes_the_conflicted_path_after_double_dash() {
    let mut s = setup();
    s.repo.git(&["config", "merge.tool", "mt"]).unwrap();
    s.repo.git(&["config", "mergetool.cmd", "true"]).unwrap();
    on(&mut s, "external.mergetool", json!({ "path": "a.txt" })).unwrap();
    let call =
        s.k.runner
            .calls()
            .into_iter()
            .find(|a| a.contains(&"mergetool".to_owned()))
            .unwrap();
    assert_eq!(
        &call[call.len() - 4..],
        ["mergetool", "--no-prompt", "--", "a.txt"]
    );
    assert!(call.iter().any(|a| a == "mergetool.mt.cmd=true"));
}

#[test]
fn editor_gitk_and_git_gui_start_as_argv_in_the_working_folder() {
    let mut s = setup();
    on(
        &mut s,
        "external.launch",
        json!({ "program": "editor", "command": "my editor", "args": ["a b.txt", "$(touch x)"] }),
    )
    .unwrap();
    on(
        &mut s,
        "external.launch",
        json!({ "program": "gitk", "command": "gitk" }),
    )
    .unwrap();
    on(
        &mut s,
        "external.launch",
        json!({ "program": "gitGui", "command": "git", "args": ["gui"] }),
    )
    .unwrap();
    let launches = s.launcher.launches.lock().unwrap().clone();
    let cwd = Some(PathBuf::from(s.repo.path()));
    assert_eq!(
        launches,
        vec![
            LaunchRequest {
                kind: LaunchKind::Editor,
                command: "my editor".into(),
                args: vec!["a b.txt".into(), "$(touch x)".into()],
                cwd: cwd.clone()
            },
            LaunchRequest {
                kind: LaunchKind::Gitk,
                command: "gitk".into(),
                args: vec![],
                cwd: cwd.clone()
            },
            LaunchRequest {
                kind: LaunchKind::GitGui,
                command: "git".into(),
                args: vec!["gui".into()],
                cwd
            },
        ]
    );
}

#[test]
fn a_terminal_is_a_named_app_or_a_program_but_not_both() {
    let mut s = setup();
    on(&mut s, "external.openTerminal", json!({ "app": "iTerm" })).unwrap();
    assert_eq!(
        s.os.calls.lock().unwrap()[0],
        format!("terminal iTerm {}", s.repo.path().display())
    );
    on(
        &mut s,
        "external.openTerminal",
        json!({ "command": "xterm", "args": ["-e", "bash"] }),
    )
    .unwrap();
    assert_eq!(s.launcher.launches.lock().unwrap()[0].kind, LaunchKind::Terminal);
    for params in [
        json!({}),
        json!({ "app": "a", "command": "b" }),
        json!({ "app": "  " }),
    ] {
        let err = on(&mut s, "external.openTerminal", params).unwrap_err();
        assert!(invalid(&err), "{err:?}");
    }
    assert_eq!(s.os.calls.lock().unwrap().len(), 1);
    assert_eq!(s.launcher.launches.lock().unwrap().len(), 1);
}

#[test]
fn only_web_and_mail_links_are_opened() {
    let mut s = setup();
    for url in [
        "https://example.com/a?b=c",
        "http://localhost:8080",
        "mailto:a@example.com",
        "HTTPS://EXAMPLE.COM",
    ] {
        app(&mut s, "external.openExternal", json!({ "url": url })).unwrap();
    }
    assert_eq!(s.os.calls.lock().unwrap().len(), 4);
    let before = s.os.calls.lock().unwrap().len();
    for url in [
        "file:///etc/passwd",
        "javascript:alert(1)",
        "gitext://open?path=/",
        "ftp://x",
        "https://x\nfile:///etc",
        "https://a b",
        "",
        "/usr/bin/open",
    ] {
        let err = app(&mut s, "external.openExternal", json!({ "url": url })).unwrap_err();
        assert!(invalid(&err), "{url}: {err:?}");
    }
    assert_eq!(s.os.calls.lock().unwrap().len(), before);
}

#[test]
fn reveal_stays_inside_the_repository_for_relative_paths() {
    let mut s = setup();
    on(&mut s, "external.reveal", json!({ "path": "sub/dir" })).unwrap();
    assert_eq!(
        slashes(&s.os.calls.lock().unwrap()[0]),
        slashes(&format!("reveal {}/sub/dir", s.repo.path().display()))
    );
    // An absolute path is the caller's own business (a path the UI shows).
    let absolute = if cfg!(windows) { "C:/tmp" } else { "/tmp" };
    app(&mut s, "external.reveal", json!({ "path": absolute })).unwrap();
    assert_eq!(
        slashes(&s.os.calls.lock().unwrap()[1]),
        format!("reveal {absolute}")
    );
    for path in ["../outside", "a/../../b"] {
        let err = on(&mut s, "external.reveal", json!({ "path": path })).unwrap_err();
        assert!(invalid(&err), "{path}: {err:?}");
    }
    assert_eq!(s.os.calls.lock().unwrap().len(), 2);
}

// Spec `openPath` of the file menu: a file inside the working folder, never one outside it.
#[test]
fn open_path_opens_only_files_of_the_repository() {
    let mut s = setup();
    on(&mut s, "external.openPath", json!({ "path": "sub/-a.txt" })).unwrap();
    assert_eq!(
        slashes(&s.os.calls.lock().unwrap()[0]),
        slashes(&format!("open {}/sub/-a.txt", s.repo.path().display()))
    );
    for path in ["../outside", "/etc/hosts", ""] {
        let err = on(&mut s, "external.openPath", json!({ "path": path })).unwrap_err();
        assert!(invalid(&err), "{path}: {err:?}");
    }
    assert_eq!(s.os.calls.lock().unwrap().len(), 1);
}

#[test]
fn hostile_revisions_and_paths_never_reach_git() {
    let mut s = setup();
    let before = s.k.runner.calls().len();
    for (command, params) in [
        ("external.difftool", json!({ "revisions": ["--output=/tmp/x"] })),
        ("external.difftool", json!({ "revisions": ["a", "b", "c"] })),
        ("external.difftool", json!({ "path": "-x" })),
        ("external.mergetool", json!({ "path": "--tool=evil" })),
        ("external.launch", json!({ "program": "editor", "command": "" })),
        (
            "external.launch",
            json!({ "program": "editor", "command": "ed", "args": ["a\nb"] }),
        ),
    ] {
        let err = on(&mut s, command, params.clone()).unwrap_err();
        assert!(invalid(&err), "{command} {params}: {err:?}");
    }
    assert_eq!(s.k.runner.calls().len(), before);
    assert!(s.launcher.launches.lock().unwrap().is_empty());
}

// -- Quick Look (`service-map.ts` `quickLookFile`, `quickLookRevision`) ------------------------------------------

/// The number and the file of the last answer.
fn preview(s: &Setup) -> (u64, std::path::PathBuf) {
    let view = s.k.kernel.view();
    match view.slice::<ExternalState>().unwrap().preview() {
        Some((n, Preview::File(file))) => (n, file.clone()),
        other => panic!("no file: {other:?}"),
    }
}

#[test]
fn quick_look_shows_the_file_on_disk_or_the_committed_one() {
    let mut s = setup();
    let commit = s.repo.git(&["rev-parse", "HEAD"]).unwrap().trim().to_owned();
    s.repo.write("a.txt", "changed\n").unwrap();
    // 1. Without a commit: the file itself.
    on(&mut s, "external.quickLook", json!({ "path": "a.txt" })).unwrap();
    let (first, file) = preview(&s);
    assert_eq!(file, s.repo.path().join("a.txt"));
    // 2. With one: a copy under its own name, with the committed content, in a folder only this user reads.
    on(
        &mut s,
        "external.quickLook",
        json!({ "path": "a.txt", "revision": commit }),
    )
    .unwrap();
    let (second, copy) = preview(&s);
    assert!(second > first);
    assert_eq!(copy.file_name().unwrap(), "a.txt");
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "one\n");
    let folder = copy.parent().unwrap().to_owned();
    // Unix only: the folder is private by its mode; Windows has none (it inherits the profile's access list).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&folder).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }
    #[cfg(not(unix))]
    assert!(folder.is_dir());
    // 3. The copy goes after five minutes, not before; the repository's file is never touched.
    s.k.clock.advance(i64::try_from(PREVIEW_KEPT_MS).unwrap() - 1);
    s.k.settle();
    assert!(copy.exists());
    s.k.clock.advance(1);
    s.k.settle();
    assert!(!folder.exists());
    assert_eq!(
        std::fs::read_to_string(s.repo.path().join("a.txt")).unwrap(),
        "changed\n"
    );
}

#[test]
fn quick_look_says_why_and_refuses_what_is_not_in_the_repository() {
    let mut s = setup();
    on(
        &mut s,
        "external.quickLook",
        json!({ "path": "gone.txt", "revision": "HEAD" }),
    )
    .unwrap();
    let view = s.k.kernel.view();
    assert!(matches!(
        view.slice::<ExternalState>().unwrap().preview(),
        Some((_, Preview::Failed(why))) if !why.is_empty()
    ));
    for params in [
        json!({ "path": "../secret" }),
        json!({ "path": "/etc/hosts" }),
        json!({ "path": "a.txt", "revision": "--output=x" }),
    ] {
        assert!(
            on(&mut s, "external.quickLook", params.clone()).is_err(),
            "{params}"
        );
    }
    // Nobody but the timer removes a folder.
    let folder = json!({ "folder": s.repo.path() });
    assert_eq!(
        app(&mut s, "external.previewExpired", folder),
        Err(CommandError::Forbidden)
    );
    assert!(s.repo.path().exists());
}

/// Windows takes both separators and the two ways of building a path mix them; which file is named is what counts.
fn slashes(call: &str) -> String {
    call.replace('\\', "/")
}
