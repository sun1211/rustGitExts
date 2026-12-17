//! The one way to run git (ARCHITECTURE §7.1). Implemented by `gx-platform` (`StdGitRunner`) and by fakes.
//! Ported: $SRC packages/core/src/interfaces/git-runner.ts (callbacks and async iterators become a sink).

use crate::CancelToken;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

/// What git did not accept to start or finish (spawn failure, cancel). A non-zero exit is NOT an error here.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum GitRunError {
    /// The process could not be started (git missing, cwd missing).
    #[error("cannot start git: {0}")]
    Spawn(String),
    /// The caller cancelled; the process tree was killed. Not a failure for the UI.
    #[error("cancelled")]
    Cancelled,
    /// Reading the process output failed.
    #[error("io error: {0}")]
    Io(String),
}

/// One git call: argv (never a shell line), working directory, extra environment and optional stdin.
#[derive(Clone, Debug, Default)]
pub struct GitRequest {
    /// Built only by `libs/git-commands`; no `git` program name at index 0.
    pub argv: Vec<OsString>,
    pub cwd: PathBuf,
    pub env: Vec<(OsString, OsString)>,
    pub stdin: Option<Arc<[u8]>>,
}

/// The exit code of a finished process (`-1` when killed by a signal).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExitStatus {
    pub code: i32,
}

/// Collected result of [`GitRunner::run`]: raw bytes, decoding is core's job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub status: ExitStatus,
}

/// One streamed piece of process output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GitChunk {
    Stdout(Vec<u8>),
    Stderr(Vec<u8>),
}

/// Facts about the git binary behind a runner (Ported: `GitRunnerInfo`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitRunnerInfo {
    pub git_version: String,
}

/// Sink that receives streamed chunks; return from the call when the process ends.
pub type GitStream<'a> = &'a mut dyn FnMut(GitChunk);

/// Runs git with argv only. Every read takes a [`CancelToken`]; cancelling kills the process tree.
pub trait GitRunner: Send + Sync {
    /// Runs to completion and collects both streams.
    fn run(&self, req: &GitRequest, cancel: &CancelToken) -> Result<GitOutput, GitRunError>;
    /// Runs and streams output chunks into `sink` while the process lives.
    fn stream(
        &self,
        req: &GitRequest,
        cancel: &CancelToken,
        sink: GitStream<'_>,
    ) -> Result<ExitStatus, GitRunError>;
    /// Facts about the git binary.
    fn info(&self) -> GitRunnerInfo;
}
