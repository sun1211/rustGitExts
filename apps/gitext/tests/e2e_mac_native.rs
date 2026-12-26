//! The Dock badge, the title bar's folder and "edited" dot, and Quick Look (`browse-window.tsx`, `diff-tab.tsx`, `os-integration.ts`).
//! What the Dock and the window show is read back from the system (`app.native`).
#![cfg(feature = "e2e")]
#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions};
use gx_test_support::TempRepo;
use serde_json::{json, Value};

fn launch(label: &str, repo: &TempRepo) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![repo.path().to_string_lossy().into_owned()],
        data_dir: Some(temp_dir(label).unwrap()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": 1280.0, "height": 773.0 }))
        .unwrap();
    app.wait_for_id("row-commit").unwrap();
    app.wait_idle().unwrap();
    app
}

/// Waits until the system shows `value` under `key`.
fn shows(app: &mut App, key: &str, value: &Value) {
    let mut now = Value::Null;
    for _ in 0..100 {
        now = app.call("app.native", json!({})).unwrap();
        if now[key] == *value {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    panic!("{key}: wanted {value}, the system shows {now}");
}

fn set_badge(app: &mut App, mode: &str) {
    let patch = json!({ "values": { "appearance.dockBadge": mode } });
    app.engine_execute("settings.update", patch).unwrap();
}

/// The setting "Dock badge": off, the number of changed files, the commits to push; the dot follows the working tree.
#[test]
fn mn_01_the_dock_badge_and_the_edited_dot_follow_the_repository() {
    let repo = TempRepo::in_folder("badge").unwrap();
    repo.commit_file("a.txt", "a\n", "First").unwrap();
    // An upstream that is one commit behind.
    repo.git(&["update-ref", "refs/remotes/origin/main", "HEAD"])
        .unwrap();
    repo.git(&["config", "remote.origin.url", "/nowhere"]).unwrap();
    repo.git(&[
        "config",
        "remote.origin.fetch",
        "+refs/heads/*:refs/remotes/origin/*",
    ])
    .unwrap();
    let branch = repo
        .git(&["symbolic-ref", "--short", "HEAD"])
        .unwrap()
        .trim()
        .to_owned();
    repo.git(&["update-ref", &format!("refs/remotes/origin/{branch}"), "HEAD"])
        .unwrap();
    repo.git(&["config", &format!("branch.{branch}.remote"), "origin"])
        .unwrap();
    repo.git(&[
        "config",
        &format!("branch.{branch}.merge"),
        &format!("refs/heads/{branch}"),
    ])
    .unwrap();
    repo.commit_file("a.txt", "b\n", "Second").unwrap();
    let mut app = launch("mac-badge", &repo);
    // 1. Clean, and the setting is off as it is delivered.
    shows(&mut app, "represented", &json!(repo.path()));
    shows(&mut app, "edited", &json!(false));
    shows(&mut app, "badge", &json!(""));
    // 2. Two changed files: the dot, and with the setting their number.
    repo.write("a.txt", "c\n").unwrap();
    repo.write("new.txt", "n\n").unwrap();
    app.click_id("toolbar-refresh").unwrap();
    shows(&mut app, "edited", &json!(true));
    shows(&mut app, "badge", &json!(""));
    set_badge(&mut app, "changes");
    shows(&mut app, "badge", &json!("2"));
    // 3. The other choice counts the commits to push.
    set_badge(&mut app, "aheadBehind");
    shows(&mut app, "badge", &json!("1"));
    // 4. The Dashboard stands for no repository.
    app.engine_execute("workspace.clearCurrent", Value::Null).unwrap();
    shows(&mut app, "badge", &json!(""));
    shows(&mut app, "edited", &json!(false));
    shows(&mut app, "represented", &json!(""));
    assert!(app.quit().unwrap());
}

/// The Diff tab's Quick Look: a commit's file as it was then, from the menu and with Space; the working tree's file itself.
#[test]
fn mn_02_quick_look_previews_the_chosen_file() {
    let repo = TempRepo::in_folder("preview").unwrap();
    repo.commit_file("a.txt", "committed\n", "First").unwrap();
    repo.write("a.txt", "on disk\n").unwrap();
    let mut app = launch("mac-preview", &repo);
    app.click_id_with_label("row-commit", "First").unwrap();
    app.click_id("tab-diff").unwrap();
    app.wait_for_id("diff-file-row").unwrap();
    // 1. From the menu.
    app.right_click_id("diff-file-row").unwrap();
    app.click_id("diff-file-menu-quick-look").unwrap();
    let previewed = |app: &mut App, not: &str| -> String {
        for _ in 0..100 {
            let now = app.call("app.native", json!({})).unwrap();
            if let Some(file) = now["previewed"].as_str().filter(|file| *file != not) {
                return file.to_owned();
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        panic!("nothing was previewed");
    };
    let menu = previewed(&mut app, "");
    assert!(menu.ends_with("/a.txt"), "{menu}");
    assert_eq!(std::fs::read_to_string(&menu).unwrap(), "committed\n");
    // 2. With Space, while the list has the keyboard.
    app.click_id("diff-file-row").unwrap();
    app.key("Space", false, false, false).unwrap();
    let space = previewed(&mut app, &menu);
    assert_eq!(std::fs::read_to_string(&space).unwrap(), "committed\n");
    // 3. In the filter field Space is a character.
    app.type_into("diff-file-filter", "a").unwrap();
    app.key("Space", false, false, false).unwrap();
    app.wait_idle().unwrap();
    let still = app.call("app.native", json!({})).unwrap();
    assert_eq!(still["previewed"], json!(space));
    app.key("Escape", false, false, false).unwrap();
    // 4. The working tree's own file.
    app.click_id("row-worktree").unwrap();
    app.wait_for_id("diff-file-row").unwrap();
    app.click_id("diff-file-row").unwrap();
    app.key("Space", false, false, false).unwrap();
    assert_eq!(
        previewed(&mut app, &space),
        repo.path().join("a.txt").to_string_lossy()
    );
    assert!(app.quit().unwrap());
}
