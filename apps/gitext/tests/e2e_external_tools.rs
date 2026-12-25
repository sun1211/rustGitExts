//! P7-14 "external tools": Show in Finder, Open in Terminal, a revision link in the browser. The app is given a script in place of `/usr/bin/open`, so no window of
//! the real Finder or Terminal opens; the script's record is the witness.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions};
use gx_test_support::TempRepo;
use serde_json::json;

fn launch(label: &str, repo: &TempRepo, opener: &Path) -> App {
    let mut env = repo.env();
    env.push((
        "GITEXT_E2E_OPEN_PROGRAM".to_owned(),
        opener.to_string_lossy().into_owned(),
    ));
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env,
        args: vec![],
        data_dir: Some(temp_dir(label).unwrap()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": 1280.0, "height": 773.0 }))
        .unwrap();
    app.fake_pick_folder(repo.path()).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("toolbar-more").unwrap();
    app.wait_idle().unwrap();
    app
}

/// The lines the script recorded, once there are `count` of them.
fn recorded(log: &Path, count: usize) -> Vec<String> {
    for _ in 0..100 {
        let lines: Vec<String> = std::fs::read_to_string(log)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect();
        if lines.len() >= count {
            return lines;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    panic!("the opener ran fewer than {count} times");
}

#[test]
fn xt_01_finder_and_terminal_are_asked_for_the_repository_folder() {
    let repo = TempRepo::in_folder("tools").unwrap();
    repo.commit_file("a.txt", "a\n", "First").unwrap();
    let dir = temp_dir("tools-opener").unwrap();
    let (log, script) = (dir.join("opened"), dir.join("open.sh"));
    std::fs::write(
        &script,
        format!("#!/bin/sh\necho \"$*\" >> \"{}\"\n", log.display()),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut app = launch("xt01", &repo, &script);
    let folder = repo.path().to_string_lossy().into_owned();
    let folder_name = repo.path().file_name().unwrap().to_string_lossy().into_owned();
    // $SRC: `shell.showItemInFolder` selects in Finder on a Mac and asks the desktop's file manager (FileManager1) on Linux.
    let is_reveal = |line: &str| {
        if cfg!(target_os = "macos") {
            line.starts_with("-R ") && line.ends_with(&folder_name)
        } else {
            line.contains("FileManager1.ShowItems") && line.contains(&format!("/{folder_name} string:"))
        }
    };
    // 1. The toolbar's File explorer button.
    app.click_id("toolbar-file-explorer").unwrap();
    let line = recorded(&log, 1).remove(0);
    assert!(is_reveal(&line), "{line} for {folder}");
    // 2. More > Open in Terminal: the default application.
    app.click_id("toolbar-more").unwrap();
    app.click_id("more-menu-terminal").unwrap();
    let line = recorded(&log, 2).remove(1);
    // $SRC: `openTerminalAt` names the application and the folder on a Mac; Linux's `x-terminal-emulator` gets no argument (it starts
    // in the folder, see `crates/platform/tests/linux_os.rs`).
    let is_terminal = |line: &str| {
        if cfg!(target_os = "macos") {
            line.starts_with("-a Terminal ") && line.ends_with(&folder_name)
        } else {
            line.is_empty()
        }
    };
    assert!(is_terminal(&line), "{line}");
    // 3. The shortcut does the same: the terminal's on a Mac; the Windows/Linux keymap has one for the file manager instead (Ctrl+Shift+O).
    let key = if cfg!(target_os = "macos") {
        json!({"key": "T", "cmd": true, "alt": true})
    } else {
        json!({"key": "O", "cmd": true, "shift": true})
    };
    app.call("ui.key", key).unwrap();
    let line = recorded(&log, 3).remove(2);
    let done = if cfg!(target_os = "macos") {
        is_terminal(&line)
    } else {
        is_reveal(&line)
    };
    assert!(done, "{line}");
    assert!(app.quit().unwrap());
}

/// "see #42" with a rule for `#\d+`: the Links row shows it and a press opens the address.
#[test]
fn xt_02_a_revision_link_opens_in_the_browser() {
    let repo = TempRepo::in_folder("links").unwrap();
    repo.commit_file("a.txt", "a\n", "Fix, see #42").unwrap();
    let dir = temp_dir("links-opener").unwrap();
    let (log, script) = (dir.join("opened"), dir.join("open.sh"));
    std::fs::write(
        &script,
        format!("#!/bin/sh\necho \"$*\" >> \"{}\"\n", log.display()),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let data = temp_dir("xt02").unwrap();
    let rules = json!([{ "name": "t", "enabled": true, "searchPattern": "#\\d+", "nestedPattern": "\\d+",
        "urlTemplate": "https://tracker.example/issues/{0}", "category": "", "searchIn": ["message"] }]);
    let settings = json!({ "values": { "links.definitions": rules.to_string() } });
    let mut env = repo.env();
    env.push((
        "GITEXT_E2E_OPEN_PROGRAM".to_owned(),
        script.to_string_lossy().into_owned(),
    ));
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env,
        args: vec![],
        data_dir: Some(data),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": 1280.0, "height": 773.0 }))
        .unwrap();
    app.call(
        "engine.execute",
        json!({ "id": "settings.update", "params": settings }),
    )
    .unwrap();
    app.fake_pick_folder(repo.path()).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("commit-info-link").unwrap();
    assert_eq!(app.label_of("commit-info-link").unwrap().as_deref(), Some("#42"));
    app.click_id("commit-info-link").unwrap();
    assert_eq!(recorded(&log, 1)[0], "https://tracker.example/issues/42");
    assert!(app.quit().unwrap());
}

/// The Diff tab's right-click menu: the configured diff tool gets the commit's file, and File history opens.
#[test]
fn xt_03_the_file_menu_runs_the_difftool_and_opens_history() {
    let repo = TempRepo::in_folder("difftool").unwrap();
    repo.commit_file("a.txt", "a\n", "First").unwrap();
    repo.commit_file("a.txt", "b\n", "Second").unwrap();
    let dir = temp_dir("difftool-script").unwrap();
    let (log, script) = (dir.join("ran"), dir.join("diff.sh"));
    std::fs::write(
        &script,
        format!("#!/bin/sh\ncat \"$2\" >> \"{}\"\n", log.display()),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    repo.git(&["config", "diff.tool", "probe"]).unwrap();
    repo.git(&[
        "config",
        "difftool.probe.cmd",
        &format!("{} \"$LOCAL\" \"$REMOTE\"", script.display()),
    ])
    .unwrap();
    let mut app = launch("xt03", &repo, &script);
    app.click_id("tab-diff").unwrap();
    app.wait_for_id("diff-file-row").unwrap();
    app.right_click_id("diff-file-row").unwrap();
    app.click_id("diff-file-menu-difftool").unwrap();
    assert_eq!(
        recorded(&log, 1)[0],
        "b",
        "the tool was given the new side of the file"
    );
    // A commit's file has no worktree rows; History opens its dialog.
    app.right_click_id("diff-file-row").unwrap();
    app.wait_for_id("diff-file-menu-history").unwrap();
    assert!(!app.has_id("diff-file-menu-stage").unwrap());
    app.click_id("diff-file-menu-history").unwrap();
    app.wait_for_id("file-history-dialog").unwrap();
    assert!(app.quit().unwrap());
}

/// The Diff tab's "Open working directory file" and the author's mail link both go to the system; a file that is gone is said.
#[test]
fn xt_05_a_working_file_and_the_authors_address_open_in_the_system() {
    let repo = TempRepo::in_folder("openfile").unwrap();
    repo.commit_file("sub/a.txt", "a\n", "First").unwrap();
    let dir = temp_dir("openfile-opener").unwrap();
    let (log, script) = (dir.join("opened"), dir.join("open.sh"));
    std::fs::write(
        &script,
        format!("#!/bin/sh\necho \"$*\" >> \"{}\"\n", log.display()),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut app = launch("xt05", &repo, &script);
    // 1. The author's name in the commit's header.
    app.click_id("commit-info-author").unwrap();
    assert_eq!(recorded(&log, 1)[0], "mailto:e2e@example.com");
    // 2. The file on disk.
    app.click_id("tab-diff").unwrap();
    app.right_click_id("diff-file-row").unwrap();
    app.click_id("diff-file-menu-open").unwrap();
    let line = recorded(&log, 2).remove(1);
    assert!(line.starts_with('/') && line.ends_with("/sub/a.txt"), "{line}");
    // 3. The commit still lists the file after it was removed from disk.
    std::fs::remove_file(repo.path().join("sub/a.txt")).unwrap();
    app.right_click_id("diff-file-row").unwrap();
    app.click_id("diff-file-menu-open").unwrap();
    app.wait_for("the notice", |n| {
        n.iter()
            .any(|x| x.label.as_deref() == Some("Could not open the file."))
    })
    .unwrap();
    assert_eq!(recorded(&log, 2).len(), 2, "nothing more was opened");
    assert!(app.quit().unwrap());
}

/// A built-in tool name with a chosen path runs that program; a configured tool that is not installed says so.
#[test]
fn xt_04_a_built_in_tool_with_a_path_runs_and_a_missing_tool_is_reported() {
    let repo = TempRepo::in_folder("difftool").unwrap();
    repo.commit_file("a.txt", "a\n", "First").unwrap();
    repo.commit_file("a.txt", "b\n", "Second").unwrap();
    let dir = temp_dir("difftool-builtin").unwrap();
    let (log, script) = (dir.join("ran"), dir.join("fake-meld.sh"));
    std::fs::write(
        &script,
        format!("#!/bin/sh\ncat \"$2\" >> \"{}\"\n", log.display()),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    repo.git(&["config", "diff.tool", "meld"]).unwrap();
    repo.git(&["config", "difftool.meld.path", &script.to_string_lossy()])
        .unwrap();
    let mut app = launch("xt04", &repo, &script);
    app.click_id("tab-diff").unwrap();
    let run = |app: &mut App| {
        app.wait_for_id("diff-file-row").unwrap();
        app.right_click_id("diff-file-row").unwrap();
        app.click_id("diff-file-menu-difftool").unwrap();
    };
    run(&mut app);
    assert_eq!(recorded(&log, 1)[0], "b");
    // The same menu row with a tool that is not there.
    let gone = format!("{}/gone \"$LOCAL\" \"$REMOTE\"", dir.display());
    repo.git(&["config", "diff.tool", "gone"]).unwrap();
    repo.git(&["config", "difftool.gone.cmd", &gone]).unwrap();
    run(&mut app);
    app.wait_for_id("process-dialog").unwrap();
    assert!(app.quit().unwrap());
}

/// Two commits: the tool gets the file of the first picked and of the second, not the working tree's (owner, 2026-12-25).
#[test]
fn xt_06_the_difftool_compares_the_two_picked_commits() {
    let repo = TempRepo::in_folder("difftool").unwrap();
    for (text, subject) in [("a\n", "First"), ("b\n", "Second"), ("c\n", "Third")] {
        repo.commit_file("a.txt", text, subject).unwrap();
    }
    // A change of the working tree, which must not be shown.
    repo.write("a.txt", "working tree\n").unwrap();
    let dir = temp_dir("difftool-two").unwrap();
    let (log, script) = (dir.join("ran"), dir.join("diff.sh"));
    std::fs::write(
        &script,
        format!("#!/bin/sh\ncat \"$1\" \"$2\" >> \"{}\"\n", log.display()),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    repo.git(&["config", "diff.tool", "probe"]).unwrap();
    repo.git(&[
        "config",
        "difftool.probe.cmd",
        &format!("{} \"$LOCAL\" \"$REMOTE\"", script.display()),
    ])
    .unwrap();
    let mut app = launch("xt06", &repo, &script);
    app.click_id_with_label("row-commit", "First").unwrap();
    app.click_id_with_label_holding("row-commit", "Second", true, false)
        .unwrap();
    app.click_id("tab-diff").unwrap();
    app.wait_for_id("diff-file-row").unwrap();
    app.right_click_id("diff-file-row").unwrap();
    app.click_id("diff-file-menu-difftool").unwrap();
    assert_eq!(recorded(&log, 2), ["a", "b"]);
    assert!(app.quit().unwrap());
}
