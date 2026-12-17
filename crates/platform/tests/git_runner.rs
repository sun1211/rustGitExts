//! Contract tests of the git runner, run against the REAL system git: ported from `$SRC`
//! `packages/node/test/node-git-runner.test.ts` (the askpass cases belong to P2-10) plus the edge cases the plan asks
//! for: a cancel ends the child AND its grandchildren, git missing, non-UTF-8 output.
// Test code asserts with unwrap/expect/panic: a failure must stop the test with a message.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gx_contracts::{CancelToken, GitChunk, GitRequest, GitRunError, GitRunner};
use gx_platform::{discover_system_git, StdGitRunner};
use gx_test_support::ProcessGitRunner;

/// A runner for the git found on this machine.
fn runner() -> StdGitRunner {
    let found = discover_system_git().expect("git must be installed to run the platform tests");
    StdGitRunner::new(found.path, found.version, found.path_prepend)
}

fn request(args: &[&str], cwd: PathBuf) -> GitRequest {
    GitRequest {
        argv: args.iter().map(OsString::from).collect(),
        cwd,
        ..GitRequest::default()
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Whatever a real runner must do, whichever implementation it is (the contract).
fn contract(runner: &dyn GitRunner) {
    let dir = tempfile::tempdir().unwrap();
    // Reports a version and a zero exit
    let out = runner
        .run(
            &request(&["--version"], dir.path().to_path_buf()),
            &CancelToken::new(),
        )
        .unwrap();
    assert_eq!(out.status.code, 0);
    assert!(text(&out.stdout).contains("git version"));
    // A git failure is an exit code, not an error
    let failed = runner
        .run(
            &request(&["no-such-subcommand"], dir.path().to_path_buf()),
            &CancelToken::new(),
        )
        .unwrap();
    assert_eq!(failed.status.code, 1);
    assert!(!failed.stderr.is_empty());
    // A missing working directory cannot start
    let missing = runner.run(
        &request(&["status"], PathBuf::from("/definitely/not/here")),
        &CancelToken::new(),
    );
    assert!(matches!(missing, Err(GitRunError::Spawn(_))), "{missing:?}");
    // stdin reaches git
    let hashed = runner
        .run(
            &GitRequest {
                stdin: Some(Arc::from(&b"hello\n"[..])),
                ..request(&["hash-object", "--stdin"], dir.path().to_path_buf())
            },
            &CancelToken::new(),
        )
        .unwrap();
    assert_eq!(
        text(&hashed.stdout).trim(),
        "ce013625030ba8dba906f756967f9e9ca394464a"
    );
    // A token cancelled up front never starts git
    let cancelled = CancelToken::new();
    cancelled.cancel();
    assert_eq!(
        runner.run(&request(&["--version"], dir.path().to_path_buf()), &cancelled),
        Err(GitRunError::Cancelled)
    );
}

#[test]
fn contract_holds_for_the_production_runner() {
    contract(&runner());
}

#[test]
fn contract_holds_for_the_test_runner_too() {
    contract(&ProcessGitRunner);
}

/// A temporary repository with one untracked file.
fn repo_with_file() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["config", "user.email", "a@x.com"],
        &["config", "user.name", "Alice"],
    ] {
        assert!(Command::new("git")
            .args(args)
            .current_dir(dir.path())
            .status()
            .unwrap()
            .success());
    }
    std::fs::write(dir.path().join("file.txt"), "hello\n").unwrap();
    dir
}

#[test]
fn runs_status_in_a_real_temp_repo() {
    let dir = repo_with_file();
    let out = runner()
        .run(
            &request(&["status", "--porcelain=2", "-z"], dir.path().to_path_buf()),
            &CancelToken::new(),
        )
        .unwrap();
    assert_eq!(out.status.code, 0);
    assert!(text(&out.stdout).contains("file.txt"));
}

#[test]
fn info_reports_the_version_discovery_found() {
    let found = discover_system_git().unwrap();
    assert_eq!(runner().info().git_version, found.version);
}

/// `!` aliases run in a shell with git's own environment: the cheapest way to read the PATH git was given.
fn path_seen_by_git(path_prepend: Vec<String>) -> String {
    let found = discover_system_git().unwrap();
    let runner = StdGitRunner::new(found.path, found.version, path_prepend);
    let out = runner
        .run(
            &request(
                &["-c", "alias.showpath=!printenv PATH", "showpath"],
                std::env::temp_dir(),
            ),
            &CancelToken::new(),
        )
        .unwrap();
    text(&out.stdout).trim().to_owned()
}

#[cfg(unix)]
#[test]
fn path_prepend_puts_the_folders_in_front_of_the_inherited_path() {
    let seen = path_seen_by_git(vec!["/gitext/first".into(), "/gitext/second".into()]);
    // git puts its own exec-path in front of an alias's PATH, so look for the folders and what follows them
    let inherited = std::env::var("PATH").unwrap_or_default();
    assert!(
        seen.contains(&format!("/gitext/first:/gitext/second:{inherited}")),
        "{seen}"
    );
}

#[cfg(unix)]
#[test]
fn path_is_exactly_as_inherited_without_a_prepend() {
    let seen = path_seen_by_git(Vec::new());
    assert!(seen.ends_with(&std::env::var("PATH").unwrap_or_default()));
    assert!(!seen.contains("/gitext/first"));
}

#[test]
fn git_always_runs_unlocalized_and_without_prompts_or_an_editor() {
    // `!` aliases show the environment git received
    let show = |name: &str, extra_env: Vec<(OsString, OsString)>| {
        // (the alias must not be named like a built-in: `git show` would win)
        let arg = format!("alias.showenv=!printenv {name}");
        let mut req = request(&["-c", &arg, "showenv"], std::env::temp_dir());
        req.env = extra_env;
        text(&runner().run(&req, &CancelToken::new()).unwrap().stdout)
            .trim()
            .to_owned()
    };
    assert_eq!(
        show("LC_ALL", vec![("LC_ALL".into(), "de_DE.UTF-8".into())]),
        "C",
        "a caller cannot localize reads"
    );
    assert_eq!(show("GIT_TERMINAL_PROMPT", vec![]), "0");
    assert_eq!(show("GIT_EDITOR", vec![]), "true");
    assert_eq!(
        show("GIT_EDITOR", vec![("GIT_EDITOR".into(), "my-editor".into())]),
        "my-editor"
    );
    // A caller's own variable reaches git, and the request wins over the inherited environment
    assert_eq!(
        show(
            "GITEXT_TEST_VAR",
            vec![("GITEXT_TEST_VAR".into(), "from-request".into())]
        ),
        "from-request"
    );
}

#[test]
fn git_missing_is_a_spawn_error_not_a_panic() {
    let runner = StdGitRunner::new("/definitely/not/git", "none", Vec::new());
    let result = runner.run(
        &request(&["--version"], std::env::temp_dir()),
        &CancelToken::new(),
    );
    assert!(matches!(result, Err(GitRunError::Spawn(_))), "{result:?}");
}

#[test]
fn non_utf8_output_arrives_as_the_exact_bytes() {
    // The alias writes bytes 0xFF 0xFE (never valid UTF-8) to stderr and 0xE9 to stdout
    let out = runner()
        .run(
            &request(
                &["-c", "alias.raw=!printf '\\377\\376' 1>&2; printf '\\351'", "raw"],
                std::env::temp_dir(),
            ),
            &CancelToken::new(),
        )
        .unwrap();
    assert_eq!(out.stderr, [0xff, 0xfe]);
    assert_eq!(out.stdout, [0xe9]);
}

#[test]
fn large_output_and_large_input_do_not_deadlock() {
    let dir = tempfile::tempdir().unwrap();
    // 5 MB in: `hash-object` reads it all; the digest proves every byte arrived
    let payload = vec![b'x'; 5 * 1024 * 1024];
    let hashed = runner()
        .run(
            &GitRequest {
                stdin: Some(Arc::from(payload.as_slice())),
                ..request(&["hash-object", "--stdin"], dir.path().to_path_buf())
            },
            &CancelToken::new(),
        )
        .unwrap();
    assert_eq!(text(&hashed.stdout).trim().len(), 40);
    // 3 MB out through the alias shell, on stdout
    let big = runner()
        .run(
            &request(
                &["-c", "alias.big=!head -c 3000000 /dev/zero", "big"],
                dir.path().to_path_buf(),
            ),
            &CancelToken::new(),
        )
        .unwrap();
    assert_eq!(big.stdout.len(), 3_000_000);
}

#[test]
fn stream_delivers_chunks_in_order_while_the_process_lives() {
    let mut chunks = 0;
    let mut total = 0;
    let status = runner()
        .stream(
            &request(
                &["-c", "alias.big=!head -c 1000000 /dev/zero", "big"],
                std::env::temp_dir(),
            ),
            &CancelToken::new(),
            &mut |chunk| {
                if let GitChunk::Stdout(bytes) = chunk {
                    chunks += 1;
                    total += bytes.len();
                }
            },
        )
        .unwrap();
    assert_eq!(status.code, 0);
    assert_eq!(total, 1_000_000);
    assert!(
        chunks > 1,
        "output should arrive in pieces, not one blob ({chunks})"
    );
}

/// Whether a process whose command line contains `needle` is running (`ps`, portable across Linux and macOS).
fn process_running(needle: &str) -> bool {
    let out = Command::new("ps").args(["-A", "-o", "args="]).output().unwrap();
    text(&out.stdout).lines().any(|line| line.contains(needle))
}

#[cfg(unix)]
#[test]
fn cancel_kills_git_and_the_processes_it_started() {
    // A sleep length made from this test process's id lets `ps` tell this run's grandchild from any other `sleep`
    // (including one a broken earlier build left behind)
    let marker = &format!("sleep 9{}", std::process::id());
    let cancel = CancelToken::new();
    let started = Instant::now();
    let cancel_later = cancel.clone();
    let canceller = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        cancel_later.cancel();
    });
    // git -> sh (alias) -> sleep: the sleep is a grandchild of git
    let result = runner().run(
        &request(
            &["-c", &format!("alias.hang=!{marker}"), "hang"],
            std::env::temp_dir(),
        ),
        &cancel,
    );
    canceller.join().unwrap();
    assert_eq!(result, Err(GitRunError::Cancelled));
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "cancel must return promptly, took {:?}",
        started.elapsed()
    );
    // Give the kernel a moment to reap, then no process of ours may be left
    let deadline = Instant::now() + Duration::from_secs(5);
    while process_running(marker.as_str()) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    let leftovers = Command::new("ps")
        .args(["-A", "-o", "pid,ppid,pgid,stat,args"])
        .output()
        .unwrap();
    assert!(
        !process_running(marker.as_str()),
        "the grandchild survived the cancel:\n{}",
        text(&leftovers.stdout)
            .lines()
            .filter(|l| l.contains(marker))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[cfg(unix)]
#[test]
fn cancel_while_streaming_stops_the_stream_and_keeps_the_chunks_already_delivered() {
    let cancel = CancelToken::new();
    let inner = cancel.clone();
    let mut received = 0;
    // `yes` never ends; the sink cancels after the first chunk. Its argument makes it recognisable in `ps`
    let marker = format!("yes 9{}", std::process::id());
    let result = runner().stream(
        &request(
            &["-c", &format!("alias.forever=!{marker}"), "forever"],
            std::env::temp_dir(),
        ),
        &cancel,
        &mut |chunk| {
            if let GitChunk::Stdout(bytes) = chunk {
                received += bytes.len();
                inner.cancel();
            }
        },
    );
    assert_eq!(result, Err(GitRunError::Cancelled));
    assert!(received > 0);
    let deadline = Instant::now() + Duration::from_secs(5);
    while process_running(&marker) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        !process_running(&marker),
        "the endless writer survived the cancel"
    );
}
