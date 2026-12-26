//! E2E suite `session_restore` (card P5-06): coming back to where the person was.
//!
//! Ported from `session-restore.test.ts` (3 cases): the repository that was open comes back when "Open last working directory on
//! startup" is on, the Dashboard shows when it is off, and the window's position and size come back. Two more cases cover what the
//! original's `index.ts` says in a comment: a repository that cannot be opened any more starts on the Dashboard, without an alert.
//! Adaptations, each because of how the Rust window differs from the Electron one:
//! - a second launch is a second process on the same data folder (`LaunchOptions::data_dir`), like `launchApp({}, userData)`;
//! - the window is moved and sized through the control channel (`ui.setWindow`) and read back through `ui.window`; the position
//!   compared is the window's outer corner, the size its content (what `with_inner_size` takes).
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions};
use gx_test_support::TempRepo;
use serde_json::json;

/// Where the app keeps its files inside the data folder the harness gives it (`GITEXT_CONFIG_DIR` is `<data>/config`).
fn data_files(data: &Path) -> PathBuf {
    data.join("config").join("GitExt")
}

/// What a test needs to start the app again on the same data: the data folder, the isolated environment and the home that keeps it.
struct World {
    data: PathBuf,
    env: Vec<(String, String)>,
    _home: TempRepo,
}

fn world(test: &str) -> World {
    let home = TempRepo::in_folder(&format!("gitext-e2e-{test}-home")).unwrap();
    World {
        data: temp_dir(&format!("{test}-data")).unwrap(),
        env: home.env(),
        _home: home,
    }
}

impl World {
    /// Starts the app on this world's data folder; the Dashboard (or whatever shows first) is not waited for.
    fn start(&self) -> App {
        launch_app(&LaunchOptions {
            binary: env!("CARGO_BIN_EXE_gitext").into(),
            env: self.env.clone(),
            args: vec![],
            data_dir: Some(self.data.clone()),
        })
        .unwrap()
    }
}

/// A real repository with one commit whose subject is `subject`.
fn repository(world: &World, name: &str, subject: &str) -> PathBuf {
    let parent = temp_dir(&format!("{name}-repos")).unwrap();
    let dir = parent.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(&dir)
            .envs(world.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    git(&["init", "-q", "-b", "main"]);
    git(&["config", "user.email", "e2e@example.com"]);
    git(&["config", "user.name", "E2E Tester"]);
    std::fs::write(dir.join("a.txt"), "one\n").unwrap();
    git(&["add", "."]);
    git(&["commit", "-q", "-m", subject]);
    dir
}

/// Waits until `check` holds, for at most ten seconds.
fn poll(what: &str, mut check: impl FnMut() -> bool) {
    let started = Instant::now();
    while !check() {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// Opens `repo` through the Dashboard's Open button and waits for its window.
fn open_repository(app: &mut App, repo: &Path) {
    app.wait_for_id("dashboard").unwrap();
    app.fake_pick_folder(repo).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("toolbar-commit").unwrap();
    app.wait_idle().unwrap();
}

/// Waits until the file `name` of the data folder holds `needle`: what the app saves is saved by another thread.
fn wait_saved(world: &World, name: &str, needle: &str) {
    let file = data_files(&world.data).join(name);
    poll(&format!("{name} to hold {needle}"), || {
        std::fs::read_to_string(&file).is_ok_and(|text| text.contains(needle))
    });
}

/// What the key-value file `name` holds under `key`: a JSON text inside a JSON text (the store keeps one string per key).
fn stored_value(world: &World, name: &str, key: &str) -> Option<serde_json::Value> {
    let file = std::fs::read_to_string(data_files(&world.data).join(name)).ok()?;
    let outer: serde_json::Value = serde_json::from_str(&file).ok()?;
    serde_json::from_str(outer.get(key)?.as_str()?).ok()
}

/// Opens `repo`, turns "Open last working directory on startup" on or off, waits until both are on disk and quits the app.
fn first_session(world: &World, repo: &Path, setting: bool) {
    let mut app = world.start();
    open_repository(&mut app, repo);
    app.engine_execute(
        "settings.update",
        json!({ "values": { "general.startWithRecent": setting } }),
    )
    .unwrap();
    // The files hold their content as a JSON text inside a JSON text: read both layers.
    poll("the setting to be saved", || {
        stored_value(world, "settings.json", "gitext.settings")
            .is_some_and(|s| s["values"]["general.startWithRecent"] == json!(setting))
    });
    let path = repo.to_string_lossy().into_owned();
    poll("the history to hold the repository", || {
        stored_value(world, "repositories.json", "gitext.repoHistory").is_some_and(|history| {
            history
                .as_array()
                .is_some_and(|entries| entries.iter().any(|e| e["path"] == json!(path)))
        })
    });
    assert!(app.quit().unwrap(), "the first session ends cleanly");
}

/// The subjects of the commits the grid shows.
fn subjects(app: &mut App) -> Vec<String> {
    app.labels_of_all("row-commit").unwrap()
}

/// `session-restore.test.ts` "reopens the last repository when 'Open last working directory on startup' is on".
#[test]
fn restore_01_reopens_the_last_repository_when_the_setting_is_on() {
    let w = world("restore01");
    let repo = repository(&w, "remember-me", "Remember me");
    first_session(&w, &repo, true);
    // The second start: no click, no picker. The repository is there by itself.
    let mut app = w.start();
    app.wait_for_id("toolbar-commit").unwrap();
    app.wait_for("the commit of the repository that was open", |nodes| {
        nodes
            .iter()
            .any(|n| n.id == "row-commit" && n.label.as_deref() == Some("Remember me"))
    })
    .unwrap();
    assert_eq!(app.label_of("repo-tab").unwrap().as_deref(), Some("remember-me"));
    assert_eq!(subjects(&mut app), ["Remember me"]);
    assert!(!app.has_id("alert-dialog").unwrap());
}

/// `session-restore.test.ts` "starts on the Dashboard when the setting is off".
#[test]
fn restore_02_starts_on_the_dashboard_when_the_setting_is_off() {
    let w = world("restore02");
    let repo = repository(&w, "forget-me", "Forget me");
    first_session(&w, &repo, false);
    let mut app = w.start();
    app.wait_for_id("dashboard").unwrap();
    // Give a wrongly started restore the time it would need, then look again.
    app.wait_idle().unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert!(app.has_id("dashboard").unwrap(), "still the Dashboard");
    assert!(!app.has_id("repo-tab").unwrap(), "no repository opened");
    assert!(!app.has_id("toolbar-commit").unwrap());
}

/// `session-restore.test.ts` "restores the window's size and position".
#[test]
fn restore_03_restores_the_windows_size_and_position() {
    let w = world("restore03");
    let mut app = w.start();
    app.wait_for_id("dashboard").unwrap();
    // 1. The window is moved and sized, like a person dragging it; wait until the window system did it.
    app.set_window(60.0, 70.0, 1010.0, 690.0).unwrap();
    poll("the window to take its new place", || {
        let info = app.window().unwrap();
        (
            info.inner[2].round(),
            info.inner[3].round(),
            info.outer[0].round(),
        ) == (1010.0, 690.0, 60.0)
    });
    // 2. The place is written shortly after it stopped changing (the original waits 1 s; the file is what is looked at here).
    wait_saved(&w, "window-state.json", "\"width\":1010.0");
    let before = app.window().unwrap();
    let saved = std::fs::read_to_string(data_files(&w.data).join("window-state.json")).unwrap();
    assert!(saved.contains("\"height\":690.0"), "{saved}");
    assert!(app.quit().unwrap());
    // 3. The next start opens the window where it was.
    let mut again = w.start();
    again.wait_for_id("dashboard").unwrap();
    again.wait_idle().unwrap();
    let after = again.window().unwrap();
    assert_eq!(
        after.inner[2].round(),
        1010.0,
        "width; was {before:?}, now {after:?}"
    );
    assert_eq!(
        after.inner[3].round(),
        690.0,
        "height; was {before:?}, now {after:?}"
    );
    assert_eq!(after.outer[0], 60.0, "left; was {before:?}, now {after:?}");
    assert_eq!(
        after.outer[1], before.outer[1],
        "top; was {before:?}, now {after:?}"
    );
}

/// `fitWindowState`: a saved place that is on no display any more (an unplugged monitor) is dropped, the size stays.
#[test]
fn restore_06_a_window_saved_on_a_display_that_is_gone_opens_on_one_that_is_there() {
    let w = world("restore06");
    let file = data_files(&w.data).join("window-state.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let far = r#"{"x":90000,"y":90000,"width":1010,"height":690,"isMaximized":false,"isFullScreen":false}"#;
    std::fs::write(&file, far).unwrap();
    let mut app = w.start();
    app.wait_for_id("dashboard").unwrap();
    app.wait_idle().unwrap();
    let place = app.window().unwrap();
    assert!(
        place.outer[0] < 20_000.0 && place.outer[1] < 20_000.0,
        "still off every display: {place:?}"
    );
    assert_eq!((place.inner[2].round(), place.inner[3].round()), (1010.0, 690.0));
    assert!(app.quit().unwrap());
}

/// `index.ts`: "The folder is no longer a repository: start on the Dashboard instead". A folder that is gone is the same: the Dashboard,
/// and no alert for a repository the person did not ask to open.
#[test]
fn restore_04_a_repository_that_is_gone_starts_on_the_dashboard_without_an_alert() {
    let w = world("restore04");
    let repo = repository(&w, "vanished", "Vanished");
    first_session(&w, &repo, true);
    std::fs::remove_dir_all(&repo).unwrap();
    let mut app = w.start();
    app.wait_for_id("dashboard").unwrap();
    app.wait_idle().unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert!(app.has_id("dashboard").unwrap(), "the Dashboard");
    assert!(!app.has_id("alert-dialog").unwrap(), "no alert");
    assert!(
        !app.has_id("pick-repositories-dialog").unwrap(),
        "no search of the folder"
    );
}

/// The same for a folder that is still there but no longer a repository (its `.git` was removed): the open is refused by core, and the
/// refusal stays unsaid.
#[test]
fn restore_05_a_folder_that_is_no_longer_a_repository_starts_on_the_dashboard_without_an_alert() {
    let w = world("restore05");
    let repo = repository(&w, "unversioned", "Unversioned");
    first_session(&w, &repo, true);
    std::fs::remove_dir_all(repo.join(".git")).unwrap();
    let mut app = w.start();
    app.wait_for_id("dashboard").unwrap();
    app.wait_idle().unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert!(app.has_id("dashboard").unwrap(), "the Dashboard");
    assert!(!app.has_id("alert-dialog").unwrap(), "no alert");
    assert!(
        !app.has_id("pick-repositories-dialog").unwrap(),
        "no search of the folder"
    );
    // An open the person asks for is still refused out loud: the quiet flag was only the restore's.
    app.fake_pick_folder(&repo).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("alert-dialog").unwrap();
}
