//! A `GitRunner` that records every process in the command log (Ported: `LoggingGitRunner`). It wraps the real runner,
//! so the log shows what actually ran; the caller still gets every byte unchanged.

use std::sync::{Arc, Mutex, PoisonError};

use gx_contracts::{
    CancelToken, ExitStatus, GitChunk, GitOutput, GitRequest, GitRunError, GitRunner, GitRunnerInfo,
    GitStream,
};
use gx_platform::Clock;

use crate::capture::{CapturedOutput, OutputCapture};
use crate::log::{CommandLog, CommandLogChanges, CommandLogEntry};

/// A log many threads may write (jobs run git on pool threads) and a view may read.
#[derive(Clone)]
pub struct SharedCommandLog {
    log: Arc<Mutex<CommandLog>>,
    clock: Arc<dyn Clock>,
}

impl SharedCommandLog {
    /// An empty log that stamps times with `clock`.
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            log: Arc::new(Mutex::new(CommandLog::new())),
            clock,
        }
    }

    fn with<T>(&self, f: impl FnOnce(&mut CommandLog) -> T) -> T {
        // A panic in another thread must not make the log unreadable: take the data of a poisoned lock.
        f(&mut self.log.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Entries newer than `after_id`, oldest first.
    pub fn entries(&self, after_id: u64) -> Vec<CommandLogEntry> {
        self.with(|log| log.list(after_id))
    }

    /// What changed since `since_revision`.
    pub fn changes(&self, since_revision: u64) -> CommandLogChanges {
        self.with(|log| log.list_changes(since_revision))
    }

    /// Empties the log.
    pub fn clear(&self) {
        self.with(CommandLog::clear);
    }

    /// Output characters held.
    pub fn stored_output_chars(&self) -> usize {
        self.with(|log| log.stored_output_chars())
    }

    fn start(&self, request: &GitRequest) -> u64 {
        let argv: Vec<String> = request
            .argv
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let cwd = request.cwd.to_string_lossy().into_owned();
        let now = self.clock.now_ms();
        self.with(|log| log.start(&argv, &cwd, now))
    }

    fn finish(&self, id: u64, code: i32, stdout: &CapturedOutput, stderr: &CapturedOutput) {
        let now = self.clock.now_ms();
        self.with(|log| log.finish(id, code, stdout, stderr, now));
    }
}

/// Wraps a runner and records every process.
pub struct LoggingGitRunner {
    inner: Arc<dyn GitRunner>,
    log: SharedCommandLog,
}

impl LoggingGitRunner {
    /// Wraps `inner`; behaviour is otherwise untouched.
    pub fn new(inner: Arc<dyn GitRunner>, log: SharedCommandLog) -> Self {
        Self { inner, log }
    }
}

impl GitRunner for LoggingGitRunner {
    fn run(&self, req: &GitRequest, cancel: &CancelToken) -> Result<GitOutput, GitRunError> {
        let id = self.log.start(req);
        let result = self.inner.run(req, cancel);
        // 1. One capture per stream, each with its own decoder.
        let (mut out, mut err) = (OutputCapture::new(), OutputCapture::new());
        let code = match &result {
            Ok(output) => {
                out.push(&output.stdout);
                err.push(&output.stderr);
                output.status.code
            }
            // 2. A process that could not start or was cancelled is logged with exit code -1 and no output.
            Err(_) => -1,
        };
        self.log.finish(id, code, &out.result(), &err.result());
        result
    }

    fn stream(
        &self,
        req: &GitRequest,
        cancel: &CancelToken,
        sink: GitStream<'_>,
    ) -> Result<ExitStatus, GitRunError> {
        let id = self.log.start(req);
        let (mut out, mut err) = (OutputCapture::new(), OutputCapture::new());
        // Tee: the caller gets every chunk unchanged, the log keeps a bounded decoded copy.
        let result = self.inner.stream(req, cancel, &mut |chunk: GitChunk| {
            match &chunk {
                GitChunk::Stdout(bytes) => out.push(bytes),
                GitChunk::Stderr(bytes) => err.push(bytes),
            }
            sink(chunk);
        });
        let code = result.as_ref().map_or(-1, |status| status.code);
        self.log.finish(id, code, &out.result(), &err.result());
        result
    }

    fn info(&self) -> GitRunnerInfo {
        self.inner.info()
    }
}
