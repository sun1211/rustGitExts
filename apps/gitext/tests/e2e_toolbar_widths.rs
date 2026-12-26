//! P8-04b: the main toolbar at different window widths and its counts (`toolbars.tsx` `useToolbarLevel`, `more-menu.tsx`,
//! `native-toolbar.test.ts`). The exact places are a unit test against `parity/electron-native/toolbar-widths.json`.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

fn launch(repo: &TempRepo, width: f64) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![repo.path().to_string_lossy().into_owned()],
        data_dir: Some(temp_dir("toolbar").unwrap()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": width, "height": 773.0 }))
        .unwrap();
    app.wait_for_id("row-commit").unwrap();
    app.wait_idle().unwrap();
    app
}

/// The strip's own buttons, left to right.
const BUTTONS: [&str; 17] = [
    "toolbar-toggle-left",
    "toolbar-repo",
    "toolbar-branch",
    "toolbar-search",
    "toolbar-pull",
    "toolbar-pull-menu",
    "toolbar-push",
    "toolbar-commit",
    "toolbar-stash",
    "toolbar-refresh",
    "toolbar-file-explorer",
    "toolbar-terminal",
    "toolbar-command-log",
    "toolbar-filter-options",
    "toolbar-settings",
    "toolbar-more",
    "toolbar-smart",
];

/// The buttons that are there; none may cover another or reach out of the window.
fn shown(app: &mut App, width: f64) -> Vec<&'static str> {
    app.wait_idle().unwrap();
    let nodes = app.inspect().unwrap().0;
    let mut found: Vec<(&'static str, [f64; 4])> = BUTTONS
        .iter()
        .filter_map(|id| nodes.iter().find(|n| n.id == *id).map(|n| (*id, n.rect)))
        .collect();
    found.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
    for pair in found.windows(2) {
        assert!(pair[0].1[2] <= pair[1].1[0] + 0.5, "{pair:?} overlap at {width}");
    }
    let last = found.last().unwrap();
    assert!(last.1[2] <= width, "{last:?} is cut at {width}");
    found.into_iter().map(|(id, _)| id).collect()
}

fn count(app: &mut App, id: &str, want: Option<&str>) {
    app.wait_for(&format!("{id} reads {want:?}"), |n: &[Node]| {
        n.iter().find(|x| x.id == id).and_then(|x| x.label.as_deref()) == want
    })
    .unwrap();
}

#[test]
fn tw_01_a_narrow_window_folds_buttons_into_more_and_covers_none() {
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&repo, 1280.0);
    // 1. The standard state.
    let standard = shown(&mut app, 1280.0);
    for id in [
        "toolbar-refresh",
        "toolbar-file-explorer",
        "toolbar-settings",
        "toolbar-more",
    ] {
        assert!(standard.contains(&id), "{id} at 1280");
    }
    assert!(!standard.contains(&"toolbar-stash"));
    // 2. Finder and Settings go first.
    app.call("ui.resize", json!({ "width": 1180.0, "height": 773.0 }))
        .unwrap();
    app.wait_for("Settings folded", |n| {
        n.iter().all(|x| x.id != "toolbar-settings")
    })
    .unwrap();
    let compact = shown(&mut app, 1180.0);
    assert!(compact.contains(&"toolbar-refresh") && !compact.contains(&"toolbar-file-explorer"));
    // 3. Then Refresh and the words; More lists all six.
    app.call("ui.resize", json!({ "width": 1080.0, "height": 773.0 }))
        .unwrap();
    app.wait_for("Refresh folded", |n| n.iter().all(|x| x.id != "toolbar-refresh"))
        .unwrap();
    shown(&mut app, 1080.0);
    let push = app.wait_for_id("toolbar-push").unwrap();
    assert_eq!(push.rect[2] - push.rect[0], 32.0, "the icon alone");
    assert_eq!(
        push.label.as_deref(),
        Some("Push"),
        "a screen reader still says it"
    );
    app.click_id("toolbar-more").unwrap();
    for id in [
        "stash",
        "refresh",
        "file-explorer",
        "terminal",
        "command-log",
        "settings",
    ] {
        app.wait_for_id(&format!("more-menu-{id}")).unwrap();
    }
    // 4. The rows do what the buttons did: Refresh reads a change made outside, Settings opens.
    count(&mut app, "toolbar-commit-badge", Some("2"));
    std::fs::write(repo.path().join("third.txt"), "x\n").unwrap();
    app.click_id("more-menu-refresh").unwrap();
    count(&mut app, "toolbar-commit-badge", Some("3"));
    app.click_id("toolbar-more").unwrap();
    app.click_id("more-menu-settings").unwrap();
    app.wait_for_id("settings-dialog").unwrap();
    assert!(app.quit().unwrap());
}

#[test]
fn tw_02_a_wide_window_shows_everything_and_no_more_button() {
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&repo, 1440.0);
    let wide = shown(&mut app, 1440.0);
    assert!(!wide.contains(&"toolbar-more"), "{wide:?}");
    for id in [
        "toolbar-stash",
        "toolbar-terminal",
        "toolbar-command-log",
        "toolbar-settings",
    ] {
        assert!(wide.contains(&id), "{id}");
    }
    app.click_id("toolbar-stash").unwrap();
    app.wait_for_id("stash-dialog").unwrap();
    assert!(app.quit().unwrap());
}

#[test]
fn tw_03_fetch_push_and_the_branch_show_how_far_the_branch_is_from_its_upstream() {
    let repo = TempRepo::in_folder("counts").unwrap();
    let bare = temp_dir("toolbar-bare").unwrap();
    let bare = bare.to_string_lossy().into_owned();
    let git = |args: &[&str]| repo.git(args).unwrap();
    // 1. One commit only on the remote and one only here.
    git(&["init", "-q", "--bare", &bare]);
    repo.commit_file("a.txt", "one\n", "First").unwrap();
    git(&["branch", "-M", "main"]);
    git(&["remote", "add", "origin", &bare]);
    git(&["push", "-q", "-u", "origin", "main"]);
    git(&["checkout", "-q", "-b", "elsewhere"]);
    repo.commit_file("b.txt", "b\n", "From elsewhere").unwrap();
    git(&["push", "-q", "origin", "elsewhere:main"]);
    git(&["checkout", "-q", "main"]);
    repo.commit_file("c.txt", "c\n", "Local work").unwrap();
    let mut app = launch(&repo, 1280.0);
    count(&mut app, "toolbar-pull-badge", Some("↓1"));
    count(&mut app, "toolbar-push-badge", Some("1"));
    count(&mut app, "toolbar-branch-badge", Some("1↑"));
    shown(&mut app, 1280.0);
    // 2. Level with the remote: no counts.
    git(&["merge", "-q", "--no-edit", "origin/main"]);
    git(&["push", "-q", "origin", "main"]);
    app.click_id("toolbar-refresh").unwrap();
    for id in ["toolbar-pull-badge", "toolbar-push-badge", "toolbar-branch-badge"] {
        count(&mut app, id, None);
    }
    assert!(app.quit().unwrap());
}
