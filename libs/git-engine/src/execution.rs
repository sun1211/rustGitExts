//! The execution layer: runs a `GitCommand` through a `GitRunner` and turns a non-zero exit into a typed error
//! (convention §11.3). Ported: $SRC packages/core/src/git/execution.ts (Original: `ExecutableExtensions`).
//!
//! Deviations: output stays BYTES (parsers decode, see `gx-git-parsers`); there is no `TextCodec` and no
//! `interactive` hooks (the askpass bridge belongs to the platform runner, P2).

use crate::lock;
use gx_contracts::{CancelToken, GitChunk, GitRequest, GitRunError, GitRunner};
use gx_git_commands::GitCommand;
use gx_git_model::GitExtError;
use gx_redact::redact_argv;
use std::borrow::Cow;
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Callback that receives git's stderr text while the command still runs (transfer progress).
pub type StderrSink = Arc<dyn Fn(&str) + Send + Sync>;

/// How one command runs.
#[derive(Clone, Default)]
pub struct RunGitOptions {
    pub cwd: PathBuf,
    pub cancel: CancelToken,
    /// Exit codes besides 0 that are a valid result, not an error (e.g. `diff --exit-code`).
    pub accept_exit_codes: Vec<i32>,
    pub env: Vec<(OsString, OsString)>,
    pub stdin: Option<Arc<[u8]>>,
    /// Called with each piece of stderr as git writes it; the complete stderr is still returned.
    pub on_stderr: Option<StderrSink>,
}

/// Collected output of a finished command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunGitResult {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub exit_code: i32,
}

impl RunGitResult {
    /// Stdout as text (UTF-8, invalid bytes become U+FFFD).
    pub fn stdout_text(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.stdout)
    }

    /// Stderr as text (UTF-8, invalid bytes become U+FFFD).
    pub fn stderr_text(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.stderr)
    }
}

/// Maps a runner failure (not a non-zero exit) to the typed error. A cancel is `Cancelled`, which the UI treats as
/// "no error"; a process that could not start or read has no exit code, so it reports `-1`.
pub(crate) fn runner_error(error: GitRunError, argv: &[String]) -> GitExtError {
    match error {
        GitRunError::Cancelled => GitExtError::Cancelled("The git command was cancelled.".to_string()),
        GitRunError::Spawn(detail) | GitRunError::Io(detail) => GitExtError::Git {
            message: format!("git {} could not run", argv.first().map_or("", String::as_str)),
            exit_code: -1,
            redacted_argv: redact_argv(argv),
            stderr: detail,
        },
    }
}

/// The error for an exit code the caller did not declare acceptable. The argv is redacted: it may hold a URL with
/// a password or an `http.extraHeader` token.
pub(crate) fn exit_error(argv: &[String], exit_code: i32, stderr: &[u8]) -> GitExtError {
    GitExtError::Git {
        message: format!(
            "git {} exited with code {exit_code}",
            argv.first().map_or("", String::as_str)
        ),
        exit_code,
        redacted_argv: redact_argv(argv),
        stderr: String::from_utf8_lossy(stderr).into_owned(),
    }
}

/// Runs `command` and returns its output; an exit code that is neither 0 nor in `accept_exit_codes` is an error.
pub fn run_git(
    runner: &dyn GitRunner,
    command: &GitCommand,
    options: &RunGitOptions,
) -> Result<RunGitResult, GitExtError> {
    let request = GitRequest {
        argv: command.argv.iter().map(OsString::from).collect(),
        cwd: options.cwd.clone(),
        env: options.env.clone(),
        stdin: options.stdin.clone(),
    };
    // 1. With a live stderr callback the output is streamed; otherwise it is collected in one call.
    let (stdout, stderr, exit_code) = match options.on_stderr.as_ref() {
        Some(on_stderr) => {
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            let status = runner
                .stream(&request, &options.cancel, &mut |chunk| match chunk {
                    GitChunk::Stdout(bytes) => stdout.extend(bytes),
                    GitChunk::Stderr(bytes) => {
                        // Progress text is ASCII, so decoding each piece on its own is safe.
                        on_stderr(&String::from_utf8_lossy(&bytes));
                        stderr.extend(bytes);
                    }
                })
                .map_err(|e| runner_error(e, &command.argv))?;
            (stdout, stderr, status.code)
        }
        None => {
            let out = runner
                .run(&request, &options.cancel)
                .map_err(|e| runner_error(e, &command.argv))?;
            (out.stdout, out.stderr, out.status.code)
        }
    };
    // 2. Only 0 and the exit codes the caller declared are a result.
    if exit_code != 0 && !options.accept_exit_codes.contains(&exit_code) {
        return Err(exit_error(&command.argv, exit_code, &stderr));
    }
    Ok(RunGitResult {
        stdout,
        stderr,
        exit_code,
    })
}

/// A cache of read-command output keyed by argv + working directory (Original: `CommandCache`). Only `read`
/// commands may be cached; the module invalidates it after every `changes_repo_state` command.
#[derive(Default)]
pub struct CommandCache {
    entries: Mutex<HashMap<String, Arc<[u8]>>>,
}

impl CommandCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Argv items and cwd joined by NUL, which cannot occur inside an argument.
    fn key(argv: &[String], cwd: &str) -> String {
        format!("{cwd}\0{}", argv.join("\0"))
    }

    pub fn get(&self, argv: &[String], cwd: &str) -> Option<Arc<[u8]>> {
        lock(&self.entries).get(&Self::key(argv, cwd)).cloned()
    }

    pub fn set(&self, argv: &[String], cwd: &str, value: Arc<[u8]>) {
        lock(&self.entries).insert(Self::key(argv, cwd), value);
    }

    /// Called after every `changes_repo_state` command (convention §11.3).
    pub fn invalidate(&self) {
        lock(&self.entries).clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_git_commands::read_command;
    use gx_test_support::{FakeGitRunner, FakeResult};
    use std::sync::Mutex;

    fn cmd(args: &[&str]) -> GitCommand {
        read_command(args.iter().map(|a| (*a).to_string()).collect())
    }

    fn opts() -> RunGitOptions {
        RunGitOptions {
            cwd: PathBuf::from("/repo"),
            ..Default::default()
        }
    }

    // Ported: $SRC test/git/execution.test.ts
    #[test]
    fn engine_execution_returns_stdout_stderr_and_the_exit_code_on_success() {
        let runner = FakeGitRunner::new();
        runner.enqueue(FakeResult::ok("hello\n"));
        let r = run_git(&runner, &cmd(&["status"]), &opts()).expect("ok");
        assert_eq!(
            (r.stdout_text().as_ref(), r.stderr_text().as_ref(), r.exit_code),
            ("hello\n", "", 0)
        );
    }

    #[test]
    fn engine_execution_unaccepted_non_zero_exit_is_a_git_error_with_redacted_argv() {
        let runner = FakeGitRunner::new();
        runner.enqueue(FakeResult::failed(128, "fatal: bad"));
        let err = run_git(&runner, &cmd(&["status"]), &opts()).expect_err("must fail");
        assert_eq!(
            err,
            GitExtError::Git {
                message: "git status exited with code 128".into(),
                exit_code: 128,
                redacted_argv: vec!["status".into()],
                stderr: "fatal: bad".into(),
            }
        );
    }

    #[test]
    fn engine_execution_a_declared_accept_exit_code_is_a_result() {
        let runner = FakeGitRunner::new();
        runner.enqueue(FakeResult::failed(1, ""));
        let o = RunGitOptions {
            accept_exit_codes: vec![1],
            ..opts()
        };
        assert_eq!(
            run_git(&runner, &cmd(&["diff", "--exit-code"]), &o)
                .expect("ok")
                .exit_code,
            1
        );
    }

    #[test]
    fn engine_execution_reports_stderr_live_and_still_returns_it_complete() {
        let runner = FakeGitRunner::new();
        runner.enqueue(FakeResult {
            stderr: b"Writing objects:  62% (186/300)\r".to_vec(),
            ..Default::default()
        });
        let seen = Arc::new(Mutex::new(String::new()));
        let sink = Arc::clone(&seen);
        let o = RunGitOptions {
            on_stderr: Some(Arc::new(move |t| lock(&sink).push_str(t))),
            ..opts()
        };
        let r = run_git(&runner, &cmd(&["push", "--progress"]), &o).expect("ok");
        assert_eq!(lock(&seen).as_str(), "Writing objects:  62% (186/300)\r");
        assert_eq!(r.stderr_text(), "Writing objects:  62% (186/300)\r");
    }

    #[test]
    fn engine_execution_passes_the_built_argv_and_cwd_straight_to_the_runner() {
        let runner = FakeGitRunner::new();
        run_git(&runner, &cmd(&["log", "-z"]), &opts()).expect("ok");
        let calls = runner.calls();
        assert_eq!(runner.argv_calls()[0], ["log", "-z"]);
        assert_eq!(calls[0].cwd, PathBuf::from("/repo"));
    }

    #[test]
    fn engine_execution_cache_returns_none_before_set_and_the_value_after() {
        let cache = CommandCache::new();
        let argv = vec!["status".to_string()];
        assert!(cache.get(&argv, "/repo").is_none());
        cache.set(&argv, "/repo", Arc::from(&b"output"[..]));
        assert_eq!(cache.get(&argv, "/repo").as_deref(), Some(&b"output"[..]));
    }

    #[test]
    fn engine_execution_cache_keys_are_distinct_per_cwd_and_per_argv() {
        let cache = CommandCache::new();
        let status = vec!["status".to_string()];
        let log = vec!["log".to_string()];
        cache.set(&status, "/repo-a", Arc::from(&b"a"[..]));
        cache.set(&status, "/repo-b", Arc::from(&b"b"[..]));
        cache.set(&log, "/repo-a", Arc::from(&b"c"[..]));
        assert_eq!(cache.get(&status, "/repo-a").as_deref(), Some(&b"a"[..]));
        assert_eq!(cache.get(&status, "/repo-b").as_deref(), Some(&b"b"[..]));
        assert_eq!(cache.get(&log, "/repo-a").as_deref(), Some(&b"c"[..]));
    }

    #[test]
    fn engine_execution_cache_invalidate_clears_every_entry() {
        let cache = CommandCache::new();
        let argv = vec!["status".to_string()];
        cache.set(&argv, "/repo", Arc::from(&b"output"[..]));
        cache.invalidate();
        assert!(cache.get(&argv, "/repo").is_none());
    }

    // Edge (P1-09): git exits 128 with CRLF stderr (kept verbatim), a secret in argv is redacted in the error, a
    // cancelled token never reaches git and is `Cancelled`, a runner that cannot start git reports exit -1.
    #[test]
    fn engine_execution_edge_cases() {
        let runner = FakeGitRunner::new();
        runner.enqueue(FakeResult::failed(128, "fatal: x\r\nhint: y\r\n"));
        let err = run_git(&runner, &cmd(&["fetch", "https://u:secret@h/r.git"]), &opts()).expect_err("fails");
        let GitExtError::Git {
            stderr,
            redacted_argv,
            ..
        } = &err
        else {
            panic!("not a git error: {err:?}");
        };
        assert_eq!(stderr, "fatal: x\r\nhint: y\r\n");
        assert!(!redacted_argv.join(" ").contains("secret"), "{redacted_argv:?}");

        let cancelled = RunGitOptions {
            cancel: CancelToken::new(),
            ..opts()
        };
        cancelled.cancel.cancel();
        let err = run_git(&runner, &cmd(&["status"]), &cancelled).expect_err("cancelled");
        assert!(matches!(err, GitExtError::Cancelled(_)), "{err:?}");
        assert_eq!(runner.calls().len(), 1, "the cancelled call never reached git");

        let spawn = runner_error(GitRunError::Spawn("no git".into()), &["status".to_string()]);
        assert!(
            matches!(spawn, GitExtError::Git { exit_code: -1, .. }),
            "{spawn:?}"
        );
    }
}
