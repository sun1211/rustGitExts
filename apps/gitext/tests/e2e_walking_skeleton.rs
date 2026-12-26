//! E2E suite `walking_skeleton`: dashboard -> open a picked folder -> grid shows the commits -> restart -> Recent lists it.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions};
use gx_test_support::TempRepo;

fn launch(data_dir: &std::path::Path) -> App {
    launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: vec![],
        args: vec![],
        data_dir: Some(data_dir.to_path_buf()),
    })
    .unwrap()
}

/// The recipe: three commits, oldest first.
const SUBJECTS: [&str; 3] = ["Initial commit", "Add app module", "Write the guide"];

fn recipe_repo() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("readme.md", "# Repo\n", SUBJECTS[0]).unwrap();
    repo.commit_file("src/app.ts", "export const a = 1;\n", SUBJECTS[1])
        .unwrap();
    repo.commit_file("docs/guide.md", "guide\n", SUBJECTS[2]).unwrap();
    repo
}

fn expected_newest_first() -> Vec<String> {
    SUBJECTS.iter().rev().map(|s| (*s).to_owned()).collect()
}

#[test]
fn walking_skeleton() {
    let data = temp_dir("skeleton").unwrap();
    let repo = recipe_repo();
    let path = repo.path().to_string_lossy().into_owned();
    {
        // 1. A fresh data folder: the dashboard shows no repositories.
        let mut app = launch(&data);
        app.wait_for_id("dashboard").unwrap();
        app.wait_for_id("dashboard-list").unwrap();
        assert!(app.labels_of_all("dashboard-repo").unwrap().is_empty());
        // 2. Open a picked folder: the browse window shows exactly the recipe's subjects, newest first.
        app.fake_pick_folder(repo.path()).unwrap();
        app.open_picked("dashboard-open").unwrap();
        app.wait_for("the history of the opened repository", |nodes| {
            nodes.iter().filter(|n| n.id == "row-commit").count() == SUBJECTS.len()
        })
        .unwrap();
        assert_eq!(app.labels_of_all("row-commit").unwrap(), expected_newest_first());
        // 3. repositories.json (the system, not only the UI) contains the path.
        let saved = std::fs::read_to_string(data.join("config").join("GitExt").join("repositories.json"))
            .or_else(|_| find_repositories_json(&data))
            .unwrap();
        // The list is JSON inside JSON, so a Windows path's `\` is written four times.
        assert!(
            saved.contains(&path.replace('\\', r"\\\\")),
            "repositories.json: {saved}"
        );
        assert!(app.quit().unwrap());
    }
    {
        // 4. Restart with the same data folder: Recent lists the repository; open it from there.
        let mut app = launch(&data);
        app.wait_for("the recent list", |nodes| {
            nodes.iter().any(|n| n.id == "dashboard-repo")
        })
        .unwrap();
        let labels = app.labels_of_all("dashboard-repo").unwrap();
        assert_eq!(
            labels,
            vec![path.clone()],
            "recent lists exactly the opened repository"
        );
        app.click_id_with_label("dashboard-repo", &path).unwrap();
        app.wait_for("the grid after reopening", |nodes| {
            nodes.iter().filter(|n| n.id == "row-commit").count() == SUBJECTS.len()
        })
        .unwrap();
        assert_eq!(app.labels_of_all("row-commit").unwrap(), expected_newest_first());
        // 5. Closing the repository's tab (the native layout's way back) asks first; a yes returns to the list.
        app.click_id("repo-tab-close").unwrap();
        app.wait_for_id("confirm-dialog").unwrap();
        app.click_id("dialog-ok").unwrap();
        app.wait_for_id("dashboard").unwrap();
        assert!(app.quit().unwrap());
    }
    let _ = std::fs::remove_dir_all(&data);
}

/// `Paths::under` adds the app folder; find the file wherever it is under the config folder.
fn find_repositories_json(data: &std::path::Path) -> std::io::Result<String> {
    let mut stack = vec![data.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_name().is_some_and(|n| n == "repositories.json") {
                return std::fs::read_to_string(path);
            }
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        "repositories.json not found",
    ))
}
