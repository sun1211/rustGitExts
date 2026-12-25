//! Port of `external-refs.test.ts`: a branch, a stash and a fetch made by git outside the app show up with no press of Refresh and no
//! change of focus.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

fn launch(repo: &TempRepo) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![],
        data_dir: Some(temp_dir("extrefs").unwrap()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": 1280.0, "height": 773.0 }))
        .unwrap();
    app.fake_pick_folder(repo.path()).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("remote:origin").unwrap();
    app.wait_idle().unwrap();
    app
}

/// Opens the node `id` unless `child` already shows.
fn expand(app: &mut App, id: &str, child: &str) {
    app.wait_for_id(id).unwrap();
    // A node that is already open gets its child by itself; a click would close it. So it is given time before the click.
    let arrived = (0..30).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(100));
        app.has_id(child).unwrap()
    });
    if !arrived {
        app.click_id(&format!("twisty:{id}")).unwrap();
    }
    app.wait_for_id(child).unwrap();
}

#[test]
fn xr_01_to_03_changes_made_outside_show_up_on_their_own() {
    let repo = TempRepo::in_folder("extrefs").unwrap();
    repo.commit_file("a.txt", "one\n", "First").unwrap();
    let origin = temp_dir("extrefs-origin").unwrap().join("origin.git");
    let origin_text = origin.to_string_lossy().into_owned();
    repo.git(&["init", "-q", "--bare", "-b", "main", &origin_text])
        .unwrap();
    repo.git(&["remote", "add", "origin", &origin_text]).unwrap();
    repo.git(&["push", "-q", "-u", "origin", "main"]).unwrap();
    // A second repository stands in for a teammate who pushes.
    let other = TempRepo::in_folder("teammate").unwrap();
    other.git(&["fetch", "-q", &origin_text, "main"]).unwrap();
    other
        .git(&["checkout", "-q", "-B", "main", "FETCH_HEAD"])
        .unwrap();
    let mut app = launch(&repo);

    // 1. A nested branch.
    repo.git(&["branch", "feature/from-terminal"]).unwrap();
    expand(&mut app, "folder:branch:feature", "branch:feature/from-terminal");

    // 2. A stash.
    std::fs::write(repo.path().join("wip.txt"), "work in progress\n").unwrap();
    repo.git(&["stash", "push", "-q", "-u", "-m", "from-terminal"])
        .unwrap();
    expand(&mut app, "root:stashes", "stash:stash@{0}");
    assert!(app
        .label_of("stash:stash@{0}")
        .unwrap()
        .unwrap_or_default()
        .contains("from-terminal"));

    // 3. A fetch that brings a remote branch in, then one that only moves it.
    other.commit_file("t.txt", "t\n", "Teammate work").unwrap();
    other
        .git(&["push", "-q", &origin_text, "HEAD:refs/heads/team/work"])
        .unwrap();
    repo.git(&["fetch", "-q", "origin"]).unwrap();
    expand(&mut app, "remote:origin", "folder:remote-origin:team");
    expand(
        &mut app,
        "folder:remote-origin:team",
        "remote-branch:origin/team/work",
    );
    other.commit_file("t2.txt", "t2\n", "More teammate work").unwrap();
    other
        .git(&["push", "-q", &origin_text, "HEAD:refs/heads/team/work"])
        .unwrap();
    repo.git(&["fetch", "-q", "origin"]).unwrap();
    // The label sits on the row of the new commit: same height as that row's subject.
    app.wait_for("the moved ref's label in the grid", |n: &[Node]| {
        let labelled = |id: &str, text: &str| {
            n.iter()
                .find(|x| x.id == id && x.label.as_deref().is_some_and(|l| l.contains(text)))
        };
        match (
            labelled("row-commit", "More teammate work"),
            labelled("row-ref", "origin/team/work"),
        ) {
            (Some(row), Some(tag)) => (row.rect[1] + row.rect[3] - tag.rect[1] - tag.rect[3]).abs() < 8.0,
            _ => false,
        }
    })
    .unwrap();
    assert!(app.quit().unwrap());
}
