//! E2E suite `menu_toolbar`: the menu strip per screen, and the toolbar buttons of the browse window.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions};
use gx_test_support::TempRepo;

fn launch(data: &std::path::Path) -> App {
    launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: vec![("GITEXT_INTERFACE_STYLE".into(), "classic".into())],
        args: vec![],
        data_dir: Some(data.to_path_buf()),
    })
    .unwrap()
}

#[test]
fn menu_strip_and_toolbar() {
    let data = temp_dir("menus").unwrap();
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "one\n", "First").unwrap();
    let mut app = launch(&data);
    // 1. Dashboard: only Start, Tools and Help are in the strip (menu-strip "on the Dashboard").
    app.wait_for_id("dashboard").unwrap();
    for id in ["menu-top-start", "menu-top-tools", "menu-top-help"] {
        app.wait_for_id(id).unwrap();
    }
    let (nodes, _, _) = app.inspect().unwrap();
    for hidden in [
        "menu-top-repository",
        "menu-top-commands",
        "menu-top-navigate",
        "menu-top-view",
        "menu-top-dashboard",
    ] {
        assert!(
            nodes.iter().all(|n| n.id != hidden),
            "{hidden} must be hidden on the Dashboard"
        );
    }
    // 2. Open a repository: the repository menus appear and the toolbar shows its buttons.
    app.fake_pick_folder(repo.path()).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("row-commit").unwrap();
    for id in [
        "menu-top-repository",
        "menu-top-commands",
        "menu-top-navigate",
        "menu-top-view",
        "toolbar-refresh",
        "toolbar-pull",
        "toolbar-push",
        "toolbar-commit",
        "toolbar-branch",
    ] {
        app.wait_for_id(id).unwrap();
    }
    // 3. Refresh keeps the history (a second load answers with the same commit).
    app.click_id("toolbar-refresh").unwrap();
    app.wait_for_id("row-commit").unwrap();
    assert_eq!(app.labels_of_all("row-commit").unwrap(), vec!["First".to_owned()]);
    // 4. The Dashboard button returns to the dashboard and hides the repository menus again.
    app.click_id("toolbar-dashboard").unwrap();
    app.wait_for_id("dashboard").unwrap();
    app.wait_for("repository menus hidden", |nodes| {
        nodes.iter().all(|n| n.id != "menu-top-repository")
    })
    .unwrap();
    assert!(app.quit().unwrap());
}
