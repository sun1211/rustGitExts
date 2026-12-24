//! E2E suite `open_parent_folder` (card P5-06): "Open" on a folder that is not a repository but holds many (a projects folder). The app
//! searches every level below it and offers what it found in the "Open repositories" dialog.
//!
//! Ported from the original `apps/desktop/e2e/open-parent-folder.test.ts` (5 cases, same steps, same expected values, same test ids).
//! Adaptations, each because of how the Rust window differs from the browser one:
//! - the folder comes from the Dashboard's folder picker, answered by the e2e build (`fake_pick_folder`), as in every Rust suite;
//! - the original reads the recent list with `getRecentRepos` after "Open"; here the open sessions are counted and the open repository
//!   and the repository popover's recent rows are read (the first listed repository is the one left open, the second is a recent);
//! - the original counts 1,000 check boxes in the list; the Rust list draws only the rows in view, so the number listed is read from
//!   the dialog's own "n of m" count.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use std::path::{Path, PathBuf};

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions};
use gx_test_support::TempRepo;
use serde_json::json;

/// The reference window content size.
const WINDOW: (f64, f64) = (1280.0, 773.0);

/// A started app with the environment its git runs in (nothing of the person's own configuration, and no keychain).
struct Session {
    app: App,
    env: Vec<(String, String)>,
    /// Keeps the isolated home alive for as long as the app runs.
    _home: TempRepo,
}

fn launch(name: &str) -> Session {
    let data = temp_dir(&format!("{name}-data")).unwrap();
    let home = TempRepo::in_folder(&format!("gitext-e2e-{name}-home")).unwrap();
    let env = home.env();
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: env.clone(),
        args: vec![],
        data_dir: Some(data),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": WINDOW.0, "height": WINDOW.1 }))
        .unwrap();
    app.wait_idle().unwrap();
    Session {
        app,
        env,
        _home: home,
    }
}

/// A real repository (one commit) at `parent/<parts>`, created with its intermediate folders (`initRepo`).
fn init_repo(env: &[(String, String)], parent: &Path, parts: &[&str]) -> PathBuf {
    let dir = parts.iter().fold(parent.to_path_buf(), |p, part| p.join(part));
    std::fs::create_dir_all(&dir).unwrap();
    let run = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(&dir)
            .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?} in {dir:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    run(&["init", "-q", "-b", "main"]);
    run(&["config", "user.email", "e2e@example.com"]);
    run(&["config", "user.name", "E2E Tester"]);
    std::fs::write(dir.join("README.md"), format!("# {}\n", parts.join("/"))).unwrap();
    run(&["add", "."]);
    run(&["commit", "-q", "-m", "Initial commit"]);
    dir
}

/// A folder of `count` folders that only look like repositories to the scan (a `.git` directory): enough to fill the dialog cheaply
/// (`fakeRepos`).
fn fake_repos(count: usize) -> PathBuf {
    let parent = temp_dir("gitext-e2e-many").unwrap();
    for index in 0..count {
        std::fs::create_dir_all(
            parent
                .join(format!("group-{}", index % 10))
                .join(format!("repo-{index:04}"))
                .join(".git"),
        )
        .unwrap();
    }
    parent
}

/// "Open" on `folder` from the Dashboard (`openRepositoryViaDialog`).
fn open_folder(app: &mut App, folder: &Path) {
    app.wait_for_id("dashboard").unwrap();
    app.fake_pick_folder(folder).unwrap();
    app.open_picked("dashboard-open").unwrap();
}

/// The label of the one node `id`.
fn label(app: &mut App, id: &str) -> String {
    let labels = app.labels_of_all(id).unwrap();
    assert_eq!(labels.len(), 1, "{id}: {labels:?}");
    labels[0].clone()
}

/// Whether the node `id` is on screen.
fn has(app: &mut App, id: &str) -> bool {
    app.has_id(id).unwrap()
}

/// Waits until the "Open repositories" dialog is on screen and has settled.
fn wait_for_dialog(app: &mut App) {
    app.wait_for_id("pick-repositories-dialog").unwrap();
    app.wait_idle().unwrap();
}

/// Case 1: the search goes as deep as the clones are, and a small folder starts fully ticked.
#[test]
fn opf_01_offers_repositories_at_every_depth_including_clones_many_levels_below_the_folder() {
    let mut s = launch("opf-depth");
    // Regression in the original: the search used to stop three levels down, so the deep clone was never offered.
    let parent = temp_dir("gitext-e2e-parent").unwrap();
    init_repo(&s.env, &parent, &["alpha"]);
    init_repo(&s.env, &parent, &["client", "team", "beta"]);
    init_repo(&s.env, &parent, &["a", "b", "c", "d", "e", "gamma"]);
    open_folder(&mut s.app, &parent);
    wait_for_dialog(&mut s.app);
    assert!(
        label(&mut s.app, "pick-repositories-intro").contains("3 were found"),
        "{}",
        label(&mut s.app, "pick-repositories-intro")
    );
    for name in ["alpha", "beta", "gamma"] {
        s.app.wait_for_id(&format!("pick-repository-{name}")).unwrap();
    }
    // A small folder starts with everything ticked, so the common "import this folder" is one click.
    assert!(
        label(&mut s.app, "dialog-ok").contains("Open 3 repositories"),
        "{}",
        label(&mut s.app, "dialog-ok")
    );
    assert!(s.app.quit().unwrap());
}

/// Case 2: the filter narrows the list and keeps the ticks; "Select all" / "Select none" act only on the rows it shows.
#[test]
fn opf_02_filters_the_list_and_select_all_none_act_only_on_what_the_filter_shows() {
    let mut s = launch("opf-filter");
    let parent = temp_dir("gitext-e2e-parent").unwrap();
    init_repo(&s.env, &parent, &["web-app"]);
    init_repo(&s.env, &parent, &["web-site"]);
    init_repo(&s.env, &parent, &["api"]);
    open_folder(&mut s.app, &parent);
    wait_for_dialog(&mut s.app);
    assert_eq!(label(&mut s.app, "pick-repositories-count"), "3 of 3");
    // 1. Filtering narrows the list but keeps the selection.
    s.app.type_into("pick-repositories-filter", "web").unwrap();
    assert_eq!(label(&mut s.app, "pick-repositories-count"), "2 of 3");
    assert!(!has(&mut s.app, "pick-repository-api"), "the filter hides api");
    // 2. "Select none" clears only the two shown, leaving `api` ticked.
    s.app.click_id("pick-repositories-select-none").unwrap();
    assert_eq!(label(&mut s.app, "dialog-ok"), "Open");
    // Added by the port: "Open" with one ticked repository is enabled, with none it is not, so this tells "clears the two shown" from
    // "clears all three", which the label alone cannot (both read "Open").
    let enabled = s
        .app
        .inspect()
        .unwrap()
        .0
        .iter()
        .any(|n| n.id == "dialog-ok" && n.enabled);
    assert!(enabled, "api, which the filter hid, is still ticked");
    // 3. ... and "Select all" brings them back.
    s.app.click_id("pick-repositories-select-all").unwrap();
    assert!(
        label(&mut s.app, "dialog-ok").contains("Open 3 repositories"),
        "{}",
        label(&mut s.app, "dialog-ok")
    );
    // 4. A filter nothing matches says so (the three characters of `web` are erased, then the new word typed).
    for _ in 0..3 {
        s.app.key("Backspace", false, false, false).unwrap();
    }
    s.app
        .type_into("pick-repositories-filter", "zzz-no-such")
        .unwrap();
    s.app.wait_for_id("pick-repositories-empty").unwrap();
    assert!(s.app.quit().unwrap());
}

/// Case 3: a folder of more than 50 repositories starts with nothing ticked, so "Open" never silently opens dozens.
#[test]
fn opf_03_starts_a_big_folder_with_nothing_selected_so_open_never_silently_opens_dozens() {
    let mut s = launch("opf-big");
    let parent = fake_repos(60);
    open_folder(&mut s.app, &parent);
    wait_for_dialog(&mut s.app);
    assert!(
        label(&mut s.app, "pick-repositories-intro").contains("60 were found"),
        "{}",
        label(&mut s.app, "pick-repositories-intro")
    );
    let ok = |app: &mut App| {
        app.inspect()
            .unwrap()
            .0
            .iter()
            .find(|n| n.id == "dialog-ok")
            .map(|n| n.enabled)
            .unwrap()
    };
    assert!(!ok(&mut s.app), "nothing is ticked, so Open is disabled");
    // One tick enables it.
    s.app.click_id("pick-repository-repo-0000").unwrap();
    assert!(ok(&mut s.app), "one tick enables Open");
    assert!(s.app.quit().unwrap());
}

/// Case 4: a list that was cut says so, with what to do about it, instead of silently showing fewer repositories.
#[test]
fn opf_04_says_when_a_huge_folders_list_was_cut_instead_of_silently_showing_fewer() {
    let mut s = launch("opf-huge");
    // Regression in the original: the search used to stop at 200 results without a word.
    let parent = fake_repos(1_050);
    open_folder(&mut s.app, &parent);
    s.app.wait_for_id("pick-repositories-dialog").unwrap();
    s.app.wait_for_id("pick-repositories-truncated").unwrap();
    s.app.wait_idle().unwrap();
    assert!(
        label(&mut s.app, "pick-repositories-truncated").contains("more specific folder"),
        "{}",
        label(&mut s.app, "pick-repositories-truncated")
    );
    assert!(
        label(&mut s.app, "pick-repositories-intro").contains("at least 1000 were found"),
        "{}",
        label(&mut s.app, "pick-repositories-intro")
    );
    // Exactly the first thousand are listed (not the 1,050 that exist).
    assert_eq!(label(&mut s.app, "pick-repositories-count"), "1000 of 1000");
    assert!(s.app.quit().unwrap());
}

/// Case 5: "Open" opens exactly the ticked repositories, and the first listed one is left on screen.
#[test]
fn opf_05_opens_the_chosen_repositories() {
    let mut s = launch("opf-open");
    let parent = temp_dir("gitext-e2e-parent").unwrap();
    init_repo(&s.env, &parent, &["alpha"]);
    init_repo(&s.env, &parent, &["client", "beta"]);
    init_repo(&s.env, &parent, &["skipped"]);
    open_folder(&mut s.app, &parent);
    wait_for_dialog(&mut s.app);
    // 1. Untick one: the dialog opens exactly the ticked ones.
    s.app.click_id("pick-repository-skipped").unwrap();
    assert!(
        label(&mut s.app, "dialog-ok").contains("Open 2 repositories"),
        "{}",
        label(&mut s.app, "dialog-ok")
    );
    s.app.click_id("dialog-ok").unwrap();
    // 2. The dialog closes at once and the repositories open one after another: wait until both are open.
    s.app
        .wait_for("the dialog closes", |n| {
            !n.iter().any(|x| x.id == "pick-repositories-dialog")
        })
        .unwrap();
    let started = std::time::Instant::now();
    loop {
        let sessions = s.app.call("state.inspect", json!({})).unwrap()["sessions"]
            .as_u64()
            .unwrap();
        if sessions == 2 {
            break;
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(15),
            "{sessions} repositories are open, wanted 2"
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    s.app.wait_for_id("toolbar-commit").unwrap();
    s.app.wait_idle().unwrap();
    // 3. Both have a tab, and the first listed (alpha) is the one on screen; beta, opened after it, is a recent repository; the unticked one was never opened.
    assert_eq!(s.app.labels_of_all("repo-tab").unwrap(), ["alpha", "beta"]);
    assert_eq!(label(&mut s.app, "toolbar-repo"), "alpha");
    s.app.click_id("toolbar-repo").unwrap();
    s.app.wait_for_id("repo-popover-dashboard").unwrap();
    let recents = s.app.labels_of_all("repo-popover-item").unwrap();
    assert!(
        recents.iter().any(|r| r == "beta"),
        "beta was opened and is a recent repository: {recents:?}"
    );
    assert!(
        !recents.iter().any(|r| r == "skipped"),
        "the unticked repository was never opened: {recents:?}"
    );
    assert_eq!(
        s.app.call("state.inspect", json!({})).unwrap()["sessions"]
            .as_u64()
            .unwrap(),
        2,
        "exactly the two ticked repositories are open"
    );
    assert!(s.app.quit().unwrap());
}

/// Not in the original suite (added by the port, found by looking at the first screenshot of the dialog): a repository whose path is
/// longer than the list is wide wraps onto more lines inside the sheet, the way the original's check box label wraps; it must not run
/// past the sheet's edge, and it takes more lines than the shorter one next to it (a macOS temp folder is long, so the short one wraps
/// too: only the difference is asserted).
#[test]
fn opf_06_a_path_longer_than_the_list_wraps_inside_the_sheet() {
    let mut s = launch("opf-wrap");
    let parent = temp_dir("gitext-e2e-parent").unwrap();
    let long = "long-folder-name-".repeat(9);
    init_repo(&s.env, &parent, &[&long]);
    init_repo(&s.env, &parent, &["short"]);
    open_folder(&mut s.app, &parent);
    wait_for_dialog(&mut s.app);
    s.app.wait_for_id(&format!("pick-repository-{long}")).unwrap();
    let nodes = s.app.inspect().unwrap().0;
    let rect = |id: &str| {
        nodes
            .iter()
            .find(|n| n.id == id)
            .unwrap_or_else(|| panic!("no node {id}"))
            .rect
    };
    let sheet = rect("pick-repositories-dialog");
    let (wrapped, short) = (
        rect(&format!("pick-repository-{long}")),
        rect("pick-repository-short"),
    );
    // A node's rectangle is [left, top, right, bottom]. The body keeps 20 px (and the border one) on each side of the sheet.
    assert!(
        wrapped[2] <= sheet[2] - 20.0,
        "the label stays inside the sheet's body: label {wrapped:?}, sheet {sheet:?}"
    );
    let high = |r: [f64; 4]| r[3] - r[1];
    assert!(
        short[2] <= sheet[2] - 20.0,
        "the short label stays inside the sheet's body too: {short:?}"
    );
    // One line is 17.55 px: the longer label has at least one more.
    assert!(
        high(wrapped) >= high(short) + 17.0,
        "the long label takes more lines than the short one: {wrapped:?} against {short:?}"
    );
    assert!(s.app.quit().unwrap());
}
