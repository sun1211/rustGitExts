//! P9-02 Linux OS integration, proven with scripts in place of the desktop's programs: what each one is asked, and what happens when
//! it is missing or refuses. Expected values: `$SRC` `service-map.ts` `openTerminalAt` / `shell.*` on Linux.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg(target_os = "linux")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use gx_platform::{LinuxOsIntegration, OsIntegration, Unsupported};
use tempfile::{tempdir, TempDir};

/// A program that writes its folder and arguments to `<name>.log`, one per line, then ends with `code`.
fn program(dir: &TempDir, name: &str, code: i32) -> PathBuf {
    let file = dir.path().join(name);
    let log = dir.path().join(format!("{name}.log"));
    let text = format!(
        "#!/bin/sh\n{{ pwd; for a in \"$@\"; do echo \"$a\"; done; }} > '{0}.tmp'\nmv '{0}.tmp' '{0}'\nexit {code}\n",
        log.display()
    );
    // Why a shell writes it: a file this process has open for writing is inherited for a moment by every program another test starts, and
    // Linux refuses to run a file that is open for writing ("text file busy").
    let written = Command::new("sh")
        .args(["-c", "printf %s \"$1\" > \"$2\" && chmod 755 \"$2\"", "sh", &text])
        .arg(&file)
        .status()
        .unwrap();
    assert!(written.success());
    file
}

/// What the program recorded: its folder, then its arguments.
fn record(dir: &TempDir, name: &str) -> Vec<String> {
    let log = dir.path().join(format!("{name}.log"));
    let deadline = Instant::now() + Duration::from_secs(5);
    while !log.exists() {
        assert!(Instant::now() < deadline, "{name} did not run");
        std::thread::sleep(Duration::from_millis(10));
    }
    fs::read_to_string(log)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

fn desktop(dir: &TempDir, bus_code: i32) -> LinuxOsIntegration {
    LinuxOsIntegration::with_programs(
        program(dir, "opener", 0),
        program(dir, "terminal", 0),
        program(dir, "bus", bus_code),
    )
}

#[test]
fn the_terminal_starts_in_the_folder_without_arguments() {
    let dir = tempdir().unwrap();
    let repo = dir.path().join("my repo");
    fs::create_dir(&repo).unwrap();
    assert_eq!(desktop(&dir, 0).open_in_terminal("Terminal", &repo), Ok(true));
    assert_eq!(
        record(&dir, "terminal"),
        [repo.canonicalize().unwrap().to_str().unwrap()]
    );
}

#[test]
fn a_terminal_named_in_the_settings_is_used_and_a_missing_one_is_reported() {
    let dir = tempdir().unwrap();
    let os = desktop(&dir, 0);
    let mine = program(&dir, "mine", 0);
    assert_eq!(os.open_in_terminal(mine.to_str().unwrap(), dir.path()), Ok(true));
    assert_eq!(record(&dir, "mine").len(), 1);
    // `false` is what makes the caller fall back to the default terminal.
    assert_eq!(os.open_in_terminal("/no/such/terminal", dir.path()), Ok(false));
    assert_eq!(os.open_in_terminal("Terminal", Path::new("relative")), Ok(false));
    assert_eq!(
        os.open_in_terminal("Terminal", Path::new("/no/such/folder")),
        Ok(false)
    );
}

#[test]
fn showing_a_file_asks_the_file_manager_to_select_it() {
    let dir = tempdir().unwrap();
    assert_eq!(
        desktop(&dir, 0).reveal_in_file_manager(Path::new("/r/a b,c.txt")),
        Ok(())
    );
    let asked = record(&dir, "bus");
    assert!(
        asked.contains(&"--dest=org.freedesktop.FileManager1".to_owned()),
        "{asked:?}"
    );
    assert!(
        asked.contains(&"org.freedesktop.FileManager1.ShowItems".to_owned()),
        "{asked:?}"
    );
    assert!(
        asked.contains(&"array:string:file:///r/a%20b%2Cc.txt".to_owned()),
        "{asked:?}"
    );
    // The folder is not opened as well.
    std::thread::sleep(Duration::from_millis(100));
    assert!(!dir.path().join("opener.log").exists());
}

#[test]
fn without_a_file_manager_service_the_folder_is_opened() {
    let dir = tempdir().unwrap();
    assert_eq!(
        desktop(&dir, 1).reveal_in_file_manager(Path::new("/r/a.txt")),
        Ok(())
    );
    assert_eq!(record(&dir, "opener")[1..], ["/r"]);
}

#[test]
fn a_link_or_a_file_goes_to_its_default_application_as_one_argument() {
    let dir = tempdir().unwrap();
    let url = "https://example.com/?a=1&b=$(touch x);c";
    assert_eq!(desktop(&dir, 0).open_external(url), Ok(()));
    assert_eq!(record(&dir, "opener")[1..], [url]);
}

#[test]
fn what_cannot_be_opened_is_unsupported_never_a_silent_success() {
    let dir = tempdir().unwrap();
    let nothing = LinuxOsIntegration::with_programs("/no/opener", "/no/terminal", "/no/bus");
    assert_eq!(nothing.open_external("https://example.com"), Err(Unsupported));
    assert_eq!(nothing.reveal_in_file_manager(dir.path()), Err(Unsupported));
    assert_eq!(nothing.open_in_terminal("Terminal", dir.path()), Ok(false));
    let os = desktop(&dir, 0);
    for refused in ["", "--help"] {
        assert_eq!(os.open_external(refused), Err(Unsupported), "{refused:?}");
    }
    assert_eq!(os.reveal_in_file_manager(Path::new("a.txt")), Err(Unsupported));
    // The Dock and the recent documents list are a Mac's (`os-integration.ts`).
    assert_eq!(os.set_dock_badge("3"), Err(Unsupported));
    assert_eq!(os.add_recent_document(dir.path()), Err(Unsupported));
}
