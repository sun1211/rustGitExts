//! E2E suite `settings_effects` (card P7-08, slice c3): the git settings of the Settings dialog, option by option. Each value is set
//! through the real dialog (Local source, OK), then the behaviour it controls is exercised through the real window and checked against real
//! git, so a setting that saves but is never used fails here.
//!
//! Ported from `settings-effects.test.ts` (12 cases, the `core.autocrlf` one three times). Adaptations, each because of how the Rust
//! window differs from the browser one:
//! - the dialog opens from the toolbar's gear (the menu bar has no host); the Merge, Rebase and Pull dialogs open from the left panel's
//!   branch menu and the Fetch button's drop-down for the same reason; the original calls the bridge (`stageFiles`, `commit`,
//!   `mergeBranch`, `rebase`) where this suite presses the window's own buttons;
//! - the original's F5 is the toolbar's Refresh (the window has no global F5);
//! - a check box's state is not a node attribute, so the Rebase dialog's presets are proven by what git was given: the app runs with
//!   `GIT_TRACE`, which writes the command line of every command it runs (as the `rebase` suite does);
//! - the rerere case goes back to the commit before the merge with a new branch for each round instead of `git reset --hard` (the rounds
//!   run on branches that start at the same commit, which is all the original's reset is for);
//! - every repository has its own empty home, so the machine's own git configuration never leaks in (the original sets
//!   `GIT_CONFIG_GLOBAL=/dev/null`).
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

/// The reference window content size.
const WINDOW: (f64, f64) = (1280.0, 773.0);

/// A repository with a bare `origin` and a second working copy of it, as the original's `freshRepo` makes: `base.txt` holds five lines.
struct Setup {
    repo: TempRepo,
    other: TempRepo,
    // Why: the folder of the bare remote; it stays in the system's temp folder like the data folders of the other suites.
    _origin: PathBuf,
}

fn fresh_repo() -> Setup {
    let origin = temp_dir("eff-origin").unwrap();
    let repo = TempRepo::new().unwrap();
    let url = origin.to_string_lossy().into_owned();
    Command::new("git")
        .args(["init", "-q", "--bare", "-b", "main", &url])
        .envs(repo.env())
        .status()
        .unwrap();
    repo.commit_file("base.txt", "1\n2\n3\n4\n5\n", "Base").unwrap();
    repo.git(&["remote", "add", "origin", &url]).unwrap();
    repo.git(&["push", "-q", "-u", "origin", "main"]).unwrap();
    let other = TempRepo::new().unwrap();
    other.git(&["remote", "add", "origin", &url]).unwrap();
    other.git(&["fetch", "-q", "origin"]).unwrap();
    other
        .git(&["checkout", "-q", "-B", "main", "origin/main"])
        .unwrap();
    Setup {
        repo,
        other,
        _origin: origin,
    }
}

/// Starts the app on `repo` (git's command lines go to the returned file when `trace` is asked for) and opens the repository.
fn launch(repo: &TempRepo, label: &str, trace: bool) -> (App, PathBuf) {
    let data = temp_dir(label).unwrap();
    let trace_file = temp_dir(&format!("{label}-trace")).unwrap().join("trace.txt");
    let mut env = repo.env();
    if trace {
        env.push(("GIT_TRACE".into(), trace_file.to_string_lossy().into_owned()));
    }
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env,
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
    (app, trace_file)
}

/// True when no node has `id`.
fn absent(nodes: &[Node], id: &str) -> bool {
    !nodes.iter().any(|n| n.id == id)
}

/// Whether the node `id` is there and enabled.
fn enabled(nodes: &[Node], id: &str) -> bool {
    nodes.iter().any(|n| n.id == id && n.enabled)
}

/// The label of the node `id`, if there is one.
fn label_of(nodes: &[Node], id: &str) -> Option<String> {
    nodes.iter().find(|n| n.id == id).and_then(|n| n.label.clone())
}

/// `git config --local --get <key>` of the repository: the value, or an empty text when the key is not set.
fn local_config(repo: &TempRepo, key: &str) -> String {
    repo.git(&["config", "--local", "--get", key]).unwrap_or_default()
}

/// What `git` prints for `args` in `repo`, with `input` on its standard input.
fn git_with_input(repo: &TempRepo, args: &[&str], input: &str) -> String {
    let mut child = Command::new("git")
        .args(args)
        .current_dir(repo.path())
        .envs(repo.env())
        .env_remove("GIT_EDITOR")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Waits (15 s) until `git <args>` in `repo` prints something `ok` accepts, and returns it.
fn wait_for_git(repo: &TempRepo, args: &[&str], ok: impl Fn(&str) -> bool) -> String {
    let until = Instant::now() + Duration::from_secs(15);
    loop {
        let out = repo.git(args).unwrap_or_default();
        if ok(&out) {
            return out;
        }
        assert!(Instant::now() < until, "git {args:?} stayed at {out:?}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// A commit pushed to `origin` from the second working copy (`remoteCommit`).
fn remote_commit(other: &TempRepo, file: &str, subject: &str) {
    other
        .git(&["pull", "-q", "--no-rebase", "--no-edit", "origin", "main"])
        .unwrap();
    other.commit_file(file, &format!("{subject}\n"), subject).unwrap();
    other.git(&["push", "-q", "origin", "main"]).unwrap();
}

// ---------------------------------------------------------------------------------------------------------------------------------
// the Settings dialog
// ---------------------------------------------------------------------------------------------------------------------------------

/// One edit of a git setting at the Local source.
enum Edit<'a> {
    /// A text box: its new text (an empty one unsets the key).
    Text(&'a str, &'a str),
    /// A check box that is off: press it once (the keys start unset, so "off" is "leave it").
    Tick(&'a str),
    /// A select: the label of the row to pick.
    Pick(&'a str, &'a str),
}

impl Edit<'_> {
    fn key(&self) -> &str {
        match self {
            Edit::Text(key, _) | Edit::Tick(key) | Edit::Pick(key, _) => key,
        }
    }
}

/// Opens the Settings dialog from the gear, goes to `page`, picks the Local source, makes `edits` and presses OK (`setThroughUi`).
fn set_through_ui(app: &mut App, page: &str, edits: &[Edit<'_>]) {
    app.click_id("toolbar-settings").unwrap();
    app.wait_for_id("settings-dialog").unwrap();
    app.wait_idle().unwrap();
    app.click_id(&format!("settings-page-{page}")).unwrap();
    let want = page.to_owned();
    app.wait_for(&format!("the page is {page}"), move |n| {
        label_of(n, "settings-page").as_deref() == Some(want.as_str())
    })
    .unwrap();
    app.click_id("settings-source-local").unwrap();
    // 1. The Local file is read after the source is picked: the page waits for the control and, on Config, for the repository's name.
    let first = format!("setting-git:{}", edits[0].key());
    app.wait_for("the first control is on", |n| enabled(n, &first))
        .unwrap();
    if page == "gitconfig" {
        app.wait_for("the local file is read", |n| {
            label_of(n, "setting-git:user.name").as_deref() == Some("E2E Tester")
        })
        .unwrap();
    }
    app.wait_idle().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    // 2. Each edit, with its control scrolled into view first.
    for edit in edits {
        let id = format!("setting-git:{}", edit.key());
        reveal(app, &id);
        match edit {
            Edit::Text(_, text) => {
                app.click_id(&id).unwrap();
                app.key("A", true, false, false).unwrap();
                app.key("Backspace", false, false, false).unwrap();
                app.type_into(&id, text).unwrap();
            }
            Edit::Tick(_) => app.click_id(&id).unwrap(),
            Edit::Pick(_, label) => {
                app.click_id(&id).unwrap();
                app.wait_for_id("setting-option").unwrap();
                app.click_id_with_label("setting-option", label).unwrap();
                app.wait_for("the list closed", |n| absent(n, "setting-option"))
                    .unwrap();
            }
        }
    }
    // 3. OK writes to git and closes the dialog once it is written.
    app.click_id("settings-ok").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "settings-dialog"))
        .unwrap();
}

/// Scrolls the page until the control `id` is fully inside it (the page scrolls when it is taller than the dialog).
fn reveal(app: &mut App, id: &str) {
    for _ in 0..8 {
        let (nodes, _, _) = app.inspect().unwrap();
        let page = nodes.iter().find(|n| n.id == "settings-page").expect("page").rect;
        let control = nodes
            .iter()
            .find(|n| n.id == id)
            .unwrap_or_else(|| panic!("no node {id}"))
            .rect;
        if control[1] >= page[1] && control[3] <= page[3] {
            return;
        }
        // 1. Down when the control is below the page's bottom, up when it is above its top.
        let dy = if control[3] > page[3] {
            control[3] - page[3] + 8.0
        } else {
            control[1] - page[1] - 8.0
        };
        app.scroll_id("settings-page", dy).unwrap();
        app.wait_idle().unwrap();
    }
    panic!("could not scroll {id} into view");
}

// ---------------------------------------------------------------------------------------------------------------------------------
// the window's own flows
// ---------------------------------------------------------------------------------------------------------------------------------

/// Presses Refresh and waits until the window has reloaded (it fetches every remote first).
fn refresh(app: &mut App) {
    app.click_id("toolbar-refresh").unwrap();
    app.wait_idle().unwrap();
}

/// Opens the Commit dialog and waits for the file `name` to be listed.
fn open_commit_with(app: &mut App, name: &str) {
    app.click_id("toolbar-commit").unwrap();
    app.wait_for_id("commit-dialog").unwrap();
    app.wait_for(&format!("{name} is listed"), |n| {
        n.iter()
            .any(|x| x.id == "commit-row" && x.label.as_deref() == Some(name))
    })
    .unwrap();
    app.wait_idle().unwrap();
}

/// Refreshes, opens the Commit dialog and stages the file `name` with the toolbar's Stage button, until the strip counts `staged` files
/// (the ones staged earlier included); the dialog stays open.
fn stage_in_app(app: &mut App, name: &str, staged: usize) {
    refresh(app);
    open_commit_with(app, name);
    app.click_id_with_label("commit-row", name).unwrap();
    app.click_id("toolbar-stage").unwrap();
    let want = format!("Staged: {staged}");
    let waited = app.wait_for("the staged strip counts the file", |n| {
        n.iter()
            .any(|x| x.id == "commit-status-strip" && x.label.as_deref().is_some_and(|l| l.contains(&want)))
    });
    if let Err(error) = waited {
        let strip = label_of(&app.inspect().unwrap().0, "commit-status-strip");
        panic!("{error}; the strip says {strip:?}");
    }
}

/// Closes the Commit dialog with Escape.
fn close_commit_dialog(app: &mut App) {
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the Commit dialog closed", |n| absent(n, "commit-dialog"))
        .unwrap();
}

/// Opens the Commit dialog (nothing in particular to stage) and returns what its message box holds once the template had its time.
fn message_of_new_commit(app: &mut App, expected: Option<&str>) -> String {
    app.click_id("toolbar-commit").unwrap();
    app.wait_for_id("commit-dialog").unwrap();
    // 1. The author strip shows once the merged config is in; the template is asked at the same time and arrives a moment later.
    app.wait_for("the config is in", |n| {
        label_of(n, "commit-status-strip").is_some_and(|l| l.contains("<"))
    })
    .unwrap();
    app.wait_idle().unwrap();
    match expected {
        Some(want) => {
            let waited = app.wait_for("the template is in the box", |n| {
                label_of(n, "commit-message").as_deref() == Some(want)
            });
            if let Err(error) = waited {
                let held = label_of(&app.inspect().unwrap().0, "commit-message");
                panic!("{error}; the box holds {held:?}, wanted {want:?}");
            }
        }
        // 2. No template: there is nothing to wait for, so give an answer that would come time to come.
        None => std::thread::sleep(Duration::from_millis(600)),
    }
    label_of(&app.inspect().unwrap().0, "commit-message").unwrap_or_default()
}

/// Opens the Merge dialog on `branch` from the left panel's menu and presses Merge. Returns `true` when the dialog closed (the merge
/// worked, or stopped on conflicts and handed over to the banner) and `false` when git refused it (the red box; the dialog is closed
/// again here).
fn merge_in_app(app: &mut App, branch: &str) -> bool {
    let row = format!("branch:{branch}");
    app.wait_for_id(&row).unwrap();
    app.right_click_id(&row).unwrap();
    app.wait_for_id("left-panel-menu").unwrap();
    app.click_id("left-menu-merge").unwrap();
    app.wait_for("the menu closed", |n| absent(n, "left-panel-menu"))
        .unwrap();
    app.wait_for_id("merge-dialog").unwrap();
    app.wait_for("the name box holds the branch", |n| {
        label_of(n, "branch-selector-input").as_deref() == Some(branch)
    })
    .unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the dialog closed or git's words", |n| {
        absent(n, "merge-dialog") || !absent(n, "dialog-error")
    })
    .unwrap();
    if absent(&app.inspect().unwrap().0, "merge-dialog") {
        return true;
    }
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "merge-dialog"))
        .unwrap();
    false
}

/// Opens the Rebase dialog from the menu of the left panel's branch `onto`, waits until it lists `rows` commits and until the
/// configuration had its time to preset the switches.
fn open_rebase_dialog(app: &mut App, onto: &str, rows: usize) {
    let node = format!("branch:{onto}");
    app.wait_for_id(&node).unwrap();
    app.right_click_id(&node).unwrap();
    app.wait_for_id("left-panel-menu").unwrap();
    app.click_id("left-menu-rebase").unwrap();
    app.wait_for("the menu closed", |n| absent(n, "left-panel-menu"))
        .unwrap();
    app.wait_for_id("rebase-dialog").unwrap();
    app.wait_for("the name box holding the branch and the commits listed", |n| {
        label_of(n, "branch-selector-input").as_deref() == Some(onto)
            && (0..rows).all(|i| !absent(n, &format!("rebase-row-{i}")))
            && absent(n, &format!("rebase-row-{rows}"))
    })
    .unwrap();
    // The configuration arrives after the dialog opened; the dialog follows it until a switch is touched.
    std::thread::sleep(Duration::from_millis(500));
}

/// Presses Rebase and sees the operation through; returns the status line it ended with ("Done", "Failed (exit code 1)").
fn rebase_and_dismiss(app: &mut App) -> String {
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the dialog closed and the process window open", |n| {
        absent(n, "rebase-dialog") && !absent(n, "process-dialog")
    })
    .unwrap();
    app.wait_for("the process ended", |n| !absent(n, "dialog-ok"))
        .unwrap();
    let status = label_of(&app.inspect().unwrap().0, "process-status").unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the window closed", |n| absent(n, "process-dialog"))
        .unwrap();
    status
}

/// The command lines of the `git rebase` runs the app made, in order (the lines git's trace wrote for them), without the time and source
/// prefix.
fn rebase_commands(trace: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(trace).unwrap_or_default();
    text.lines()
        .filter_map(|l| l.split_once("trace: built-in: ").map(|(_, rest)| rest.to_owned()))
        .filter(|command| command.starts_with("git rebase "))
        .collect()
}

/// Opens the Pull dialog from the Fetch button's drop-down.
fn open_pull_dialog(app: &mut App) {
    app.click_id("toolbar-pull-menu").unwrap();
    app.wait_for_id("pull-menu-dialog").unwrap();
    app.click_id("pull-menu-dialog").unwrap();
    app.wait_for_id("pull-dialog").unwrap();
    app.wait_idle().unwrap();
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Config page
// ---------------------------------------------------------------------------------------------------------------------------------

/// "user.name and user.email become the author and committer of commits made in the app": the identity set in the dialog signs a commit
/// made with the Commit dialog's own button.
#[test]
fn eff_01_user_name_and_email_sign_the_commits_made_in_the_app() {
    let setup = fresh_repo();
    let repo = &setup.repo;
    let (mut app, _) = launch(repo, "eff-01", false);
    set_through_ui(
        &mut app,
        "gitconfig",
        &[
            Edit::Text("user.name", "Effect Tester"),
            Edit::Text("user.email", "effect@example.com"),
        ],
    );
    assert_eq!(local_config(repo, "user.name"), "Effect Tester");
    repo.write("identity.txt", "x\n").unwrap();
    stage_in_app(&mut app, "identity.txt", 1);
    app.type_into("commit-message", "Identity check").unwrap();
    app.click_id("commit-button").unwrap();
    wait_for_git(repo, &["log", "-1", "--format=%s"], |s| s == "Identity check");
    assert_eq!(
        repo.git(&["log", "-1", "--format=%an <%ae> | %cn <%ce>"])
            .unwrap(),
        "Effect Tester <effect@example.com> | Effect Tester <effect@example.com>"
    );
    assert!(app.quit().unwrap());
}

/// "credential.helper is used by git when it asks for credentials": the helper set in the dialog stores what git approves and gives it
/// back when git asks.
#[test]
fn eff_02_credential_helper_is_used_by_git_when_it_asks_for_credentials() {
    let setup = fresh_repo();
    let repo = &setup.repo;
    let (mut app, _) = launch(repo, "eff-02", false);
    let store = temp_dir("eff-02-cred").unwrap().join("credentials");
    // git runs the helper in a shell, where `\` is an escape.
    let helper = format!("store --file={}", store.to_string_lossy().replace('\\', "/"));
    set_through_ui(&mut app, "gitconfig", &[Edit::Text("credential.helper", &helper)]);
    assert_eq!(local_config(repo, "credential.helper"), helper);
    // What git does after a successful login: hand the credential to the configured helper.
    git_with_input(
        repo,
        &["credential", "approve"],
        "protocol=https\nhost=example.test\nusername=eff\npassword=secret\n\n",
    );
    assert!(std::fs::read_to_string(&store)
        .unwrap()
        .contains("https://eff:secret@example.test"));
    let filled = git_with_input(
        repo,
        &["credential", "fill"],
        "protocol=https\nhost=example.test\n\n",
    );
    assert!(filled.contains("username=eff"), "{filled}");
    assert!(app.quit().unwrap());
}

/// "core.editor is what git reports as its editor".
#[test]
fn eff_03_core_editor_is_what_git_reports_as_its_editor() {
    let setup = fresh_repo();
    let repo = &setup.repo;
    let (mut app, _) = launch(repo, "eff-03", false);
    set_through_ui(
        &mut app,
        "gitconfig",
        &[Edit::Text("core.editor", "my-e2e-editor --wait")],
    );
    // A GIT_EDITOR in the environment would win over the config, so git is asked without it.
    let reported = git_with_input(repo, &["var", "GIT_EDITOR"], "");
    assert_eq!(reported.trim(), "my-e2e-editor --wait");
    assert!(app.quit().unwrap());
}

/// "core.autocrlf=<choice> decides the line endings staged in the app": `true` and `input` stage Unix line endings, `false` keeps them as
/// they are. One window, the three choices in turn, as the original's `it.each` does in one app.
#[test]
fn eff_04_core_autocrlf_decides_the_line_endings_staged_in_the_app() {
    let setup = fresh_repo();
    let repo = &setup.repo;
    let (mut app, _) = launch(repo, "eff-04", false);
    for (round, (choice, label, expected)) in [
        (
            "true",
            "Checkout Windows-style, commit Unix-style (\"core.autocrlf\" is set to \"true\")",
            "i/lf",
        ),
        (
            "input",
            "Checkout as-is, commit Unix-style (\"core.autocrlf\" is set to \"input\")",
            "i/lf",
        ),
        (
            "false",
            "Checkout as-is, commit as-is (\"core.autocrlf\" is set to \"false\")",
            "i/crlf",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        set_through_ui(&mut app, "gitconfig", &[Edit::Pick("core.autocrlf", label)]);
        assert_eq!(local_config(repo, "core.autocrlf"), choice);
        let name = format!("crlf-{choice}.txt");
        repo.write(&name, "one\r\ntwo\r\n").unwrap();
        // Each round leaves its file staged, so the strip counts one more.
        stage_in_app(&mut app, &name, round + 1);
        close_commit_dialog(&mut app);
        let eol = repo.git(&["ls-files", "--eol", &name]).unwrap();
        assert!(
            eol.contains(expected),
            "core.autocrlf={choice} should stage {expected}: {eol}"
        );
    }
    assert!(app.quit().unwrap());
}

/// "commit.template pre-fills the commit message (comment lines dropped); a relative path is read from the working tree root": a
/// relative template, an absolute one, and none (the box starts empty again).
#[test]
fn eff_05_commit_template_pre_fills_the_commit_message() {
    let setup = fresh_repo();
    let repo = &setup.repo;
    repo.write(
        ".gitmessage",
        "# Describe the change\nTemplate subject\n\nTemplate body\n",
    )
    .unwrap();
    let (mut app, _) = launch(repo, "eff-05", false);
    // 1. A relative path, read from the working tree root; the `#` line is dropped.
    set_through_ui(
        &mut app,
        "gitconfig",
        &[Edit::Text("commit.template", ".gitmessage")],
    );
    assert_eq!(
        message_of_new_commit(&mut app, Some("Template subject\n\nTemplate body\n")),
        "Template subject\n\nTemplate body\n"
    );
    close_commit_dialog(&mut app);
    // 2. An absolute path works the same.
    let absolute = temp_dir("eff-05-tpl").unwrap().join("tpl.txt");
    std::fs::write(&absolute, "Absolute template\n").unwrap();
    set_through_ui(
        &mut app,
        "gitconfig",
        &[Edit::Text("commit.template", &absolute.to_string_lossy())],
    );
    assert_eq!(
        message_of_new_commit(&mut app, Some("Absolute template\n")),
        "Absolute template\n"
    );
    close_commit_dialog(&mut app);
    // 3. With no template the box starts empty (the earlier template is not kept).
    set_through_ui(&mut app, "gitconfig", &[Edit::Text("commit.template", "")]);
    assert_eq!(local_config(repo, "commit.template"), "");
    assert_eq!(message_of_new_commit(&mut app, None), "");
    assert!(app.quit().unwrap());
}

/// "i18n.filesEncoding is saved to the repository config".
#[test]
fn eff_06_files_encoding_is_saved_to_the_repository_config() {
    let setup = fresh_repo();
    let repo = &setup.repo;
    let (mut app, _) = launch(repo, "eff-06", false);
    set_through_ui(
        &mut app,
        "gitconfig",
        &[Edit::Text("i18n.filesEncoding", "ISO-8859-1")],
    );
    assert_eq!(local_config(repo, "i18n.filesEncoding"), "ISO-8859-1");
    assert!(app.quit().unwrap());
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Advanced page
// ---------------------------------------------------------------------------------------------------------------------------------

/// "fetch.prune: Refresh removes remote branches deleted on the server only when it is on".
#[test]
fn eff_07_fetch_prune_decides_whether_refresh_removes_deleted_remote_branches() {
    let setup = fresh_repo();
    let (repo, other) = (&setup.repo, &setup.other);
    let (mut app, _) = launch(repo, "eff-07", false);
    for (prune, branch) in [(false, "stale-off"), (true, "stale-on")] {
        other
            .git(&["push", "-q", "origin", &format!("HEAD:refs/heads/{branch}")])
            .unwrap();
        repo.git(&["fetch", "-q", "origin"]).unwrap();
        let listed = || {
            repo.git(&["branch", "-r", "--list", &format!("origin/{branch}")])
                .unwrap()
        };
        assert_ne!(listed(), "", "{branch} is known before it is deleted");
        other.git(&["push", "-q", "origin", "--delete", branch]).unwrap();
        if prune {
            set_through_ui(&mut app, "gitadvanced", &[Edit::Tick("fetch.prune")]);
        }
        // Unticking a box that was never ticked leaves the key unset, which git reads as false.
        assert_eq!(local_config(repo, "fetch.prune") == "true", prune);
        // Refresh fetches every remote (`git fetch --all`), then reloads.
        refresh(&mut app);
        if prune {
            wait_for_git(
                repo,
                &["branch", "-r", "--list", &format!("origin/{branch}")],
                |s| s.is_empty(),
            );
        } else {
            std::thread::sleep(Duration::from_millis(1500));
            assert_ne!(listed(), "", "without fetch.prune the branch stays");
        }
    }
    assert!(app.quit().unwrap());
}

/// "pull.rebase makes the Pull dialog rebase instead of merge": with a commit on each side, the Pull dialog merges (one merge commit more)
/// until `pull.rebase` is ticked, then it rebases (none).
#[test]
fn eff_08_pull_rebase_makes_the_pull_dialog_rebase_instead_of_merge() {
    let setup = fresh_repo();
    let (repo, other) = (&setup.repo, &setup.other);
    let (mut app, _) = launch(repo, "eff-08", false);
    for rebase in [false, true] {
        remote_commit(
            other,
            &format!("remote-{rebase}.txt"),
            &format!("Remote {rebase}"),
        );
        repo.commit_file(&format!("local-{rebase}.txt"), "l\n", &format!("Local {rebase}"))
            .unwrap();
        if rebase {
            set_through_ui(&mut app, "gitadvanced", &[Edit::Tick("pull.rebase")]);
        }
        let merges = |repo: &TempRepo| -> i64 {
            repo.git(&["rev-list", "--merges", "--count", "HEAD"])
                .unwrap()
                .parse()
                .unwrap()
        };
        let before = merges(repo);
        refresh(&mut app);
        open_pull_dialog(&mut app);
        app.wait_for("the remote is origin", |n| {
            label_of(n, "pull-remote").as_deref() == Some("origin")
        })
        .unwrap();
        // The config-driven default settles before OK is pressed.
        std::thread::sleep(Duration::from_millis(500));
        app.click_id("dialog-ok").unwrap();
        app.wait_for("the dialog closed", |n| absent(n, "pull-dialog"))
            .unwrap();
        app.wait_for_id("process-dialog").unwrap();
        app.wait_for("the process ended", |n| !absent(n, "dialog-ok"))
            .unwrap();
        assert_eq!(
            label_of(&app.inspect().unwrap().0, "process-status").as_deref(),
            Some("Done")
        );
        app.click_id("dialog-ok").unwrap();
        app.wait_for("the sheet closed", |n| absent(n, "process-dialog"))
            .unwrap();
        assert_eq!(merges(repo) - before, i64::from(!rebase), "pull.rebase={rebase}");
        repo.git(&["push", "-q", "origin", "main"]).unwrap();
    }
    assert!(app.quit().unwrap());
}

/// "merge.autostash lets a merge run over local changes that git would otherwise refuse".
#[test]
fn eff_09_merge_autostash_lets_a_merge_run_over_local_changes() {
    let setup = fresh_repo();
    let repo = &setup.repo;
    repo.git(&["checkout", "-q", "-b", "feat"]).unwrap();
    repo.commit_file("base.txt", "ONE\n2\n3\n4\n5\n", "Feature edit")
        .unwrap();
    repo.git(&["checkout", "-q", "main"]).unwrap();
    let (mut app, _) = launch(repo, "eff-09", false);
    for autostash in [false, true] {
        repo.write("base.txt", "1\n2\n3\n4\nLOCAL\n").unwrap();
        if autostash {
            set_through_ui(&mut app, "gitadvanced", &[Edit::Tick("merge.autostash")]);
        }
        let worked = merge_in_app(&mut app, "feat");
        let text = std::fs::read_to_string(repo.path().join("base.txt")).unwrap();
        if autostash {
            assert!(worked, "the merge runs over the local change");
            assert_eq!(text, "ONE\n2\n3\n4\nLOCAL\n");
            assert_eq!(repo.git(&["stash", "list"]).unwrap(), "");
        } else {
            assert!(!worked, "git refuses a merge over the local change");
            assert_eq!(text, "1\n2\n3\n4\nLOCAL\n");
        }
    }
    assert!(app.quit().unwrap());
}

/// "rebase.autostash lets a rebase run over local changes".
#[test]
fn eff_10_rebase_autostash_lets_a_rebase_run_over_local_changes() {
    let setup = fresh_repo();
    let repo = &setup.repo;
    repo.git(&["checkout", "-q", "-b", "topic"]).unwrap();
    repo.commit_file("topic.txt", "t\n", "Topic work").unwrap();
    repo.git(&["checkout", "-q", "main"]).unwrap();
    repo.commit_file("base.txt", "ONE\n2\n3\n4\n5\n", "Main moves")
        .unwrap();
    repo.git(&["checkout", "-q", "topic"]).unwrap();
    let (mut app, _) = launch(repo, "eff-10", false);
    for autostash in [false, true] {
        repo.write("base.txt", "ONE\n2\n3\n4\nLOCAL\n").unwrap();
        if autostash {
            set_through_ui(&mut app, "gitadvanced", &[Edit::Tick("rebase.autostash")]);
        }
        refresh(&mut app);
        open_rebase_dialog(&mut app, "main", 1);
        let status = rebase_and_dismiss(&mut app);
        if autostash {
            assert_eq!(status, "Done");
            assert_eq!(
                repo.git(&["log", "--format=%s", "-2"]).unwrap(),
                "Topic work\nMain moves"
            );
            assert_eq!(
                std::fs::read_to_string(repo.path().join("base.txt")).unwrap(),
                "ONE\n2\n3\n4\nLOCAL\n"
            );
        } else {
            assert_ne!(status, "Done", "git refuses a rebase over the local change");
        }
    }
    assert!(app.quit().unwrap());
}

/// "rebase.autosquash, rebase.autostash and rebase.updaterefs pre-set the Rebase dialog's options": nothing configured, an interactive
/// rebase is given `--no-autosquash --no-update-refs`; with the three ticked in the dialog it is given `--autosquash --update-refs
/// --autostash`. The check boxes' state is not readable here, so what git was given is the witness.
#[test]
fn eff_11_rebase_settings_pre_set_the_rebase_dialogs_options() {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("base.txt", "base\n", "Base").unwrap();
    repo.git(&["checkout", "-q", "-b", "stack"]).unwrap();
    repo.commit_file("s1.txt", "1\n", "Stack one").unwrap();
    repo.commit_file("s2.txt", "2\n", "Stack two").unwrap();
    // A second stack with the same commits, for the second round (a rebase moves the branch it rebases).
    repo.git(&["branch", "stack2", "stack"]).unwrap();
    repo.git(&["checkout", "-q", "main"]).unwrap();
    repo.commit_file("m.txt", "m\n", "Main moved").unwrap();
    repo.git(&["checkout", "-q", "stack"]).unwrap();
    let (mut app, trace) = launch(&repo, "eff-11", true);
    // 1. Nothing configured: all three off, as in git.
    refresh(&mut app);
    open_rebase_dialog(&mut app, "main", 2);
    app.click_id("rebase-interactive").unwrap();
    app.wait_for("the editor on", |n| enabled(n, "rebase-down-0"))
        .unwrap();
    assert_eq!(rebase_and_dismiss(&mut app), "Done");
    assert_eq!(
        rebase_commands(&trace),
        ["git rebase -i --no-autosquash --no-update-refs main"]
    );
    // 2. The three ticked through the Settings dialog: the dialog opens with them on. The first rebase moved `stack`, so the second
    //    round rebases its copy.
    repo.git(&["checkout", "-q", "stack2"]).unwrap();
    set_through_ui(
        &mut app,
        "gitadvanced",
        &[
            Edit::Tick("rebase.autosquash"),
            Edit::Tick("rebase.autostash"),
            Edit::Tick("rebase.updaterefs"),
        ],
    );
    assert_eq!(local_config(&repo, "rebase.autosquash"), "true");
    refresh(&mut app);
    open_rebase_dialog(&mut app, "main", 2);
    app.click_id("rebase-interactive").unwrap();
    app.wait_for("the editor on", |n| enabled(n, "rebase-down-0"))
        .unwrap();
    assert_eq!(rebase_and_dismiss(&mut app), "Done");
    assert_eq!(
        rebase_commands(&trace),
        [
            "git rebase -i --no-autosquash --no-update-refs main",
            "git rebase -i --autosquash --update-refs --autostash main"
        ]
    );
    assert!(app.quit().unwrap());
}

/// "rerere.enabled records conflict resolutions and rerere.autoupdate stages the reused resolution": with rerere on, a conflicting merge
/// leaves a recorded preimage; once resolved by hand, the same merge elsewhere has the resolution replayed into the file, and with
/// `rerere.autoupdate` it is staged too, so no conflict is left to resolve.
#[test]
fn eff_12_rerere_records_resolutions_and_autoupdate_stages_them() {
    let setup = fresh_repo();
    let repo = &setup.repo;
    repo.git(&["checkout", "-q", "-b", "left"]).unwrap();
    repo.commit_file("conflict.txt", "left\n", "Left").unwrap();
    repo.git(&["checkout", "-q", "main"]).unwrap();
    repo.git(&["checkout", "-q", "-b", "right"]).unwrap();
    repo.commit_file("conflict.txt", "right\n", "Right").unwrap();
    // The rounds after the first one start from the same commit as the first, each on a branch of its own.
    repo.git(&["branch", "left2", "left"]).unwrap();
    repo.git(&["branch", "left3", "left"]).unwrap();
    let (mut app, _) = launch(repo, "eff-12", false);
    set_through_ui(&mut app, "gitadvanced", &[Edit::Tick("rerere.enabled")]);
    assert_eq!(local_config(repo, "rerere.enabled"), "true");

    // 1. The first merge conflicts and leaves a recorded preimage; it is resolved by hand so rerere records the resolution.
    repo.git(&["checkout", "-q", "left"]).unwrap();
    refresh(&mut app);
    assert!(
        merge_in_app(&mut app, "right"),
        "a conflict hands over to the banner"
    );
    let cache = repo.path().join(".git").join("rr-cache");
    let recorded = std::fs::read_dir(&cache).map_or(0, Iterator::count);
    assert!(recorded > 0, "rerere recorded the conflict");
    repo.write("conflict.txt", "resolved\n").unwrap();
    repo.git(&["add", "conflict.txt"]).unwrap();
    repo.git(&["-c", "core.editor=true", "commit", "-q", "--no-edit"])
        .unwrap();

    // 2. The same merge on a branch that never had it: replayed either way, staged only with `rerere.autoupdate`.
    for (branch, autoupdate) in [("left2", false), ("left3", true)] {
        repo.git(&["checkout", "-q", branch]).unwrap();
        if autoupdate {
            set_through_ui(&mut app, "gitadvanced", &[Edit::Tick("rerere.autoupdate")]);
        }
        refresh(&mut app);
        // With conflicts left the dialog hands over to the banner. When rerere staged the reused resolution (autoupdate) none is left to
        // resolve, so the original's `hasUnresolvedConflicts` is false and git's "Automatic merge failed" stays in the red box.
        assert_eq!(
            merge_in_app(&mut app, "right"),
            !autoupdate,
            "{branch}: the dialog hands over exactly when conflicts remain"
        );
        // The recorded resolution is replayed into the file either way ...
        assert_eq!(
            std::fs::read_to_string(repo.path().join("conflict.txt")).unwrap(),
            "resolved\n",
            "{branch}"
        );
        // ... and with autoupdate it is also staged, so no conflict is left to resolve.
        assert_eq!(
            repo.git(&["ls-files", "-u"]).unwrap().is_empty(),
            autoupdate,
            "rerere.autoupdate={autoupdate}"
        );
        repo.git(&["merge", "--abort"]).unwrap();
    }
    assert!(app.quit().unwrap());
}
