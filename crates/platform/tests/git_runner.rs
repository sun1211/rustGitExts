//! Contract tests of the git runner, run against the REAL system git: ported from `$SRC`
//! `packages/node/test/node-git-runner.test.ts` (the askpass cases belong to P2-10) plus the edge cases the plan asks
//! for: a cancel ends the child AND its grandchildren, git missing, non-UTF-8 output.
// Test code asserts with unwrap/expect/panic: a failure must stop the test with a message.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
#[cfg(unix)]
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

#[cfg(unix)]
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

#[cfg(unix)]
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

/// What ignores the polite stop is still ended: a grandchild that ignores SIGTERM does not outlive the cancel.
#[cfg(unix)]
#[test]
fn cancel_still_ends_a_process_that_ignores_the_polite_stop() {
    let marker = &format!("sleep 8{}", std::process::id());
    let cancel = CancelToken::new();
    let cancel_later = cancel.clone();
    let canceller = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        cancel_later.cancel();
    });
    // git -> sh (alias, TERM ignored and inherited) -> sleep
    let result = runner().run(
        &request(
            &["-c", &format!("alias.hang=!trap '' TERM; {marker}"), "hang"],
            std::env::temp_dir(),
        ),
        &cancel,
    );
    canceller.join().unwrap();
    assert_eq!(result, Err(GitRunError::Cancelled));
    let deadline = Instant::now() + Duration::from_secs(5);
    while process_running(marker.as_str()) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        !process_running(marker.as_str()),
        "a process that ignores SIGTERM survived the cancel"
    );
}

/// Spec (the original stops git with `child.kill()`, which is SIGTERM): git gets the chance to clean up before it is ended. A clone that
/// is stopped while it waits for the server leaves no half-made folder behind (a SIGKILL leaves `<target>/.git`, and a second clone into
/// that folder would be refused with "already exists and is not an empty directory").
#[cfg(unix)]
#[test]
fn cancel_lets_git_remove_the_folder_a_half_made_clone_started() {
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;
    // 1. A server that accepts the connection and never answers: git creates the folder, connects and waits.
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (stop, accepted) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicUsize::new(0)));
    let (flag, count) = (Arc::clone(&stop), Arc::clone(&accepted));
    let server = std::thread::spawn(move || {
        let mut held = Vec::new();
        while !flag.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _)) => {
                    held.push(stream);
                    count.fetch_add(1, Ordering::SeqCst);
                }
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("half");
    // 2. Cancel once git has connected.
    let cancel = CancelToken::new();
    let cancel_later = cancel.clone();
    let seen = Arc::clone(&accepted);
    let canceller = std::thread::spawn(move || {
        while seen.load(Ordering::SeqCst) == 0 {
            std::thread::sleep(Duration::from_millis(20));
        }
        cancel_later.cancel();
    });
    let result = runner().run(
        &request(
            &[
                "clone",
                &format!("http://127.0.0.1:{port}/r.git"),
                target.to_str().unwrap(),
            ],
            dir.path().to_path_buf(),
        ),
        &cancel,
    );
    canceller.join().unwrap();
    stop.store(true, Ordering::SeqCst);
    server.join().unwrap();
    assert_eq!(result, Err(GitRunError::Cancelled));
    // 3. Git removed what it had started.
    assert!(
        !target.exists(),
        "a stopped clone left {target:?}: {:?}",
        std::fs::read_dir(&target).map(|d| d.flatten().map(|e| e.file_name()).collect::<Vec<_>>())
    );
}

// Contract (`log_stream.rs`: "to prove git blocks"): a history read is paused by not taking its output, so what git writes while nobody
// takes it must not pile up in the app.
#[cfg(unix)]
#[test]
fn a_sink_that_does_not_return_makes_git_wait() {
    let dir = tempfile::tempdir().unwrap();
    let done = dir.path().join("done");
    let alias = format!(
        "alias.big=!head -c 4000000 /dev/zero && touch '{}'",
        done.display()
    );
    let (mut total, mut finished_early) = (0, None);
    runner()
        .stream(
            &request(&["-c", &alias, "big"], dir.path().to_path_buf()),
            &CancelToken::new(),
            &mut |chunk| {
                // Long enough for `head` to write 4 MB if anything took it.
                if finished_early.is_none() {
                    std::thread::sleep(Duration::from_millis(500));
                    finished_early = Some(done.exists());
                }
                if let GitChunk::Stdout(bytes) = chunk {
                    total += bytes.len();
                }
            },
        )
        .unwrap();
    assert_eq!(finished_early, Some(false));
    assert_eq!(total, 4_000_000);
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
