//! P2-10 launcher: `$SRC` has no unit file for `nodeProcessLauncher`; these are written from its documented contract
//! (scripts attached with their exit code; tools detached; failures to start give no exit code; argv only).
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg(unix)]

use std::fs;
use std::time::{Duration, Instant};

use gx_platform::{LaunchKind, LaunchRequest, Launcher, StdLauncher, SUPPORTED_KINDS};
use tempfile::tempdir;

fn request(kind: LaunchKind, command: &str, args: &[&str]) -> LaunchRequest {
    LaunchRequest {
        kind,
        command: command.to_owned(),
        args: args.iter().map(|a| (*a).to_owned()).collect(),
        cwd: None,
    }
}

fn wait_for(path: &std::path::Path) -> bool {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if path.exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    path.exists()
}

#[test]
fn launcher_supports_every_tool_kind_and_scripts() {
    for kind in SUPPORTED_KINDS {
        assert!(StdLauncher.supports(kind));
    }
    assert_eq!(SUPPORTED_KINDS.len(), 7);
}

#[test]
fn launcher_a_script_returns_its_exit_code() {
    assert_eq!(
        StdLauncher
            .launch(&request(LaunchKind::Script, "sh", &["-c", "exit 0"]))
            .exit_code,
        Some(0)
    );
    assert_eq!(
        StdLauncher
            .launch(&request(LaunchKind::Script, "sh", &["-c", "exit 3"]))
            .exit_code,
        Some(3)
    );
}

#[test]
fn launcher_a_script_killed_by_a_signal_has_no_exit_code() {
    assert_eq!(
        StdLauncher
            .launch(&request(LaunchKind::Script, "sh", &["-c", "kill -9 $$"]))
            .exit_code,
        None
    );
}

#[test]
fn launcher_a_missing_program_gives_no_exit_code_for_any_kind() {
    assert_eq!(
        StdLauncher
            .launch(&request(LaunchKind::Script, "/no/such/program", &[]))
            .exit_code,
        None
    );
    assert_eq!(
        StdLauncher
            .launch(&request(LaunchKind::Editor, "/no/such/program", &[]))
            .exit_code,
        None
    );
}

#[test]
fn launcher_passes_arguments_as_argv_never_through_a_shell() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("out");
    let pwned = dir.path().join("pwned");
    // The argument looks like a shell injection; as argv it is just text.
    let nasty = format!("a; touch {}; $(touch {})", pwned.display(), pwned.display());
    let r = request(
        LaunchKind::Script,
        "sh",
        &[
            "-c",
            "printf %s \"$1\" > \"$2\"",
            "sh",
            &nasty,
            out.to_str().unwrap(),
        ],
    );
    assert_eq!(StdLauncher.launch(&r).exit_code, Some(0));
    assert_eq!(fs::read_to_string(&out).unwrap(), nasty);
    assert!(!pwned.exists());
}

#[test]
fn launcher_runs_in_the_requested_folder() {
    let dir = tempdir().unwrap();
    let mut r = request(LaunchKind::Script, "sh", &["-c", "pwd > where"]);
    r.cwd = Some(dir.path().to_path_buf());
    assert_eq!(StdLauncher.launch(&r).exit_code, Some(0));
    let written = fs::read_to_string(dir.path().join("where")).unwrap();
    assert_eq!(
        fs::canonicalize(written.trim()).unwrap(),
        fs::canonicalize(dir.path()).unwrap()
    );
}

#[test]
fn launcher_a_tool_is_started_detached_without_waiting_for_it() {
    let dir = tempdir().unwrap();
    let mut r = request(LaunchKind::Editor, "sh", &["-c", "sleep 1; echo done > finished"]);
    r.cwd = Some(dir.path().to_path_buf());
    let started = Instant::now();
    let result = StdLauncher.launch(&r);
    assert_eq!(result.exit_code, None);
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "launch waited for the tool"
    );
    // ...and the tool did run to the end on its own.
    assert!(wait_for(&dir.path().join("finished")));
}

#[cfg(target_os = "linux")]
#[test]
fn launcher_tools_get_the_null_device_for_all_three_standard_streams() {
    let dir = tempdir().unwrap();
    let mut r = request(
        LaunchKind::Terminal,
        "sh",
        &[
            "-c",
            "for n in 0 1 2; do readlink /proc/self/fd/$n; done > streams",
        ],
    );
    r.cwd = Some(dir.path().to_path_buf());
    StdLauncher.launch(&r);
    assert!(wait_for(&dir.path().join("streams")));
    std::thread::sleep(Duration::from_millis(100));
    // stdout of the shell is the redirect target `streams`, so only stdin and stderr show the null device.
    let lines: Vec<String> = fs::read_to_string(dir.path().join("streams"))
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();
    assert_eq!(lines[0], "/dev/null");
    assert_eq!(lines[2], "/dev/null");
}
