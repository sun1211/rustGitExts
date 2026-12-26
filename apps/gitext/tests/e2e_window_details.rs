//! P8-04c: the window's title, ⌘., what the filter field matches, tooltips and the empty grid (`native-ui.test.ts`, `native-toolbar.test.ts`,
//! `mac-design.test.ts`).
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

fn launch(repo: &TempRepo, args: Vec<String>) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args,
        data_dir: Some(temp_dir("window-details").unwrap()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": 1280.0, "height": 773.0 }))
        .unwrap();
    app.wait_idle().unwrap();
    app
}

fn opened(repo: &TempRepo) -> App {
    let mut app = launch(repo, vec![repo.path().to_string_lossy().into_owned()]);
    app.wait_for_id("row-commit").unwrap();
    app.wait_idle().unwrap();
    app
}

fn title(app: &mut App, want: &str) {
    let read = |app: &mut App| app.call("ui.window", json!({})).unwrap()["title"].clone();
    for _ in 0..50 {
        if read(app) == json!(want) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    panic!("the title is {}, not {want}", read(app));
}

fn commits(app: &mut App, want: usize) {
    app.wait_for(&format!("{want} commits"), |n: &[Node]| {
        n.iter().filter(|x| x.id == "row-commit").count() == want
    })
    .unwrap();
}

fn type_filter(app: &mut App, text: &str) {
    app.click_id("toolbar-search").unwrap();
    app.call("ui.key", json!({ "key": "A", "cmd": true })).unwrap();
    app.wait_settled().unwrap();
    app.call("ui.text", json!({ "text": text })).unwrap();
    app.wait_settled().unwrap();
}

fn match_by(app: &mut App, kind: &str) {
    app.click_id("toolbar-filter-options").unwrap();
    app.click_id(&format!("filter-menu-kind-{kind}")).unwrap();
    app.wait_for("the menu closed", |n| {
        n.iter().all(|x| x.id != "filter-menu-advanced")
    })
    .unwrap();
}

fn three_commits() -> TempRepo {
    let repo = TempRepo::in_folder("details").unwrap();
    repo.commit_file("a.txt", "alpha\n", "First").unwrap();
    repo.commit_file("b.txt", "beta\n", "Second").unwrap();
    repo.write("c.txt", "gamma\n").unwrap();
    repo.git(&["add", "c.txt"]).unwrap();
    let someone = "Someone Else <else@example.invalid>";
    repo.git(&["commit", "-q", "--author", someone, "-m", "Third"])
        .unwrap();
    repo
}

#[test]
fn wd_01_the_title_names_the_repository_and_its_branch() {
    let repo = three_commits();
    let mut app = launch(&repo, vec![]);
    title(&mut app, "GitExt");
    app.fake_pick_folder(repo.path()).unwrap();
    app.call("app.menuChoose", json!({ "id": "open" })).unwrap();
    // The system's picker answers by itself on macOS; elsewhere the item opens the app's own dialog (`app-commands.tsx` `repo.open`).
    if !cfg!(target_os = "macos") {
        app.pick_in_open_dialog().unwrap();
    }
    app.wait_for_id("row-commit").unwrap();
    title(&mut app, "details — main");
    repo.git(&["checkout", "-q", "-b", "topic"]).unwrap();
    app.click_id("toolbar-refresh").unwrap();
    title(&mut app, "details — topic");
    assert!(app.quit().unwrap());
}

#[test]
fn wd_02_command_period_cancels_a_dialog() {
    let repo = three_commits();
    let mut app = opened(&repo);
    app.call("app.menuChoose", json!({ "id": "new-branch" })).unwrap();
    app.wait_for_id("create-branch-dialog").unwrap();
    app.wait_idle().unwrap();
    app.call("ui.key", json!({ "key": "Period", "cmd": true }))
        .unwrap();
    app.wait_for("the dialog closed", |n| {
        n.iter().all(|x| x.id != "create-branch-dialog")
    })
    .unwrap();
    assert!(app.quit().unwrap());
}

#[test]
fn wd_03_the_filter_field_matches_what_its_menu_says() {
    let repo = three_commits();
    let mut app = opened(&repo);
    // 1. The messages at first: nobody wrote "Someone" in one, and the empty grid says so.
    type_filter(&mut app, "Someone");
    let empty = app.wait_for_id("grid-empty").unwrap();
    assert!(empty.label.unwrap().starts_with("No commits match \"Someone\""));
    // 2. By author one commit is left; by committer none (the same person committed all).
    match_by(&mut app, "author");
    commits(&mut app, 1);
    match_by(&mut app, "committer");
    commits(&mut app, 0);
    // 3. In the changes: the commit that added "beta".
    type_filter(&mut app, "beta");
    match_by(&mut app, "diff");
    commits(&mut app, 1);
    // 4. "Clear Filter" brings everything back, and the field matches messages again.
    type_filter(&mut app, "nothing-has-this");
    app.wait_for_id("grid-empty").unwrap();
    app.wait_idle().unwrap();
    app.click_id("grid-clear-filter").unwrap();
    commits(&mut app, 3);
    assert_eq!(app.label_of("toolbar-search").unwrap().as_deref(), Some(""));
    type_filter(&mut app, "second");
    commits(&mut app, 1);
    assert!(app.quit().unwrap());
}

#[test]
fn wd_04_the_toolbars_buttons_explain_themselves() {
    let repo = three_commits();
    let mut app = opened(&repo);
    for (id, words) in [
        ("toolbar-refresh", "Refresh"),
        ("toolbar-repo", "details — click to switch repos"),
        ("toolbar-pull", "Fetch from the remotes"),
        ("toolbar-more", "More"),
    ] {
        app.hover_id("toolbar-search").unwrap();
        app.wait_for("no tooltip", |n| n.iter().all(|x| x.id != "tooltip"))
            .unwrap();
        app.hover_id(id).unwrap();
        app.wait_for(&format!("the tooltip of {id}"), |n| {
            n.iter()
                .any(|x| x.id == "tooltip" && x.label.as_deref() == Some(words))
        })
        .unwrap();
    }
    assert!(app.quit().unwrap());
}

/// `mac-design.test.ts` "shows only the title of a commit in its row, cut with an ellipsis when it is too long". That it is cut inside its
/// column is seen in a picture; here: the row says the title alone, and stays one row high.
#[test]
fn wd_05_a_row_shows_only_the_title_of_a_long_message() {
    let repo = three_commits();
    let title = format!("Very long commit title {}end", "word ".repeat(60));
    repo.commit_file(
        "long.txt",
        "x\n",
        &format!("{title}\n\nBody first line\nBody second line"),
    )
    .unwrap();
    let mut app = opened(&repo);
    let (nodes, _, _) = app.inspect().unwrap();
    let rows: Vec<&Node> = nodes.iter().filter(|n| n.id == "row-commit").collect();
    let long = rows
        .iter()
        .find(|n| n.label.as_deref().is_some_and(|l| l.contains(&title)))
        .unwrap();
    assert!(!long.label.as_deref().unwrap().contains("Body"));
    let height = |n: &Node| (n.rect[3] - n.rect[1]).round();
    assert_eq!(height(long), height(rows[1]));
    if let Ok(path) = std::env::var("GITEXT_LONG_TITLE_PICTURE") {
        app.screenshot(std::path::Path::new(&path)).unwrap();
    }
    assert!(app.quit().unwrap());
}
