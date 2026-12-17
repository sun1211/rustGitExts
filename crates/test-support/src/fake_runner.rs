//! `FakeGitRunner`: replays scripted results and records every request (Ported: fakes.ts `FakeGitRunner`).

use gx_contracts::{
    CancelToken, ExitStatus, GitChunk, GitOutput, GitRequest, GitRunError, GitRunner, GitRunnerInfo,
    GitStream,
};
use std::collections::VecDeque;
use std::sync::Mutex;

/// A scripted git result: fixed stdout / stderr bytes and an exit code.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FakeResult {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub exit_code: i32,
}

impl FakeResult {
    /// A successful result with the given stdout.
    pub fn ok(stdout: &str) -> Self {
        Self {
            stdout: stdout.as_bytes().to_vec(),
            ..Self::default()
        }
    }

    /// A failing result with stderr text and an exit code.
    pub fn failed(exit_code: i32, stderr: &str) -> Self {
        Self {
            stderr: stderr.as_bytes().to_vec(),
            exit_code,
            ..Self::default()
        }
    }
}

/// Replays scripted results in call order; an empty queue answers exit 0 with no output.
#[derive(Default)]
pub struct FakeGitRunner {
    queue: Mutex<VecDeque<FakeResult>>,
    calls: Mutex<Vec<GitRequest>>,
}

impl FakeGitRunner {
    /// A runner with no scripted results.
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues the next result to hand back, in call order.
    pub fn enqueue(&self, result: FakeResult) {
        if let Ok(mut q) = self.queue.lock() {
            q.push_back(result);
        }
    }

    /// Every request seen so far, in order.
    pub fn calls(&self) -> Vec<GitRequest> {
        self.calls.lock().map(|c| c.clone()).unwrap_or_default()
    }

    /// The argv of every request as lossy strings, for readable assertions.
    pub fn argv_calls(&self) -> Vec<Vec<String>> {
        self.calls()
            .iter()
            .map(|r| r.argv.iter().map(|a| a.to_string_lossy().into_owned()).collect())
            .collect()
    }

    // Why: both entry points share the record-then-pop step.
    fn next(&self, req: &GitRequest, cancel: &CancelToken) -> Result<FakeResult, GitRunError> {
        // 1. A cancelled token never reaches "git".
        if cancel.is_cancelled() {
            return Err(GitRunError::Cancelled);
        }
        // 2. Record the request, then pop the next scripted result (default: empty success).
        if let Ok(mut c) = self.calls.lock() {
            c.push(req.clone());
        }
        Ok(self
            .queue
            .lock()
            .ok()
            .and_then(|mut q| q.pop_front())
            .unwrap_or_default())
    }
}

impl GitRunner for FakeGitRunner {
    fn run(&self, req: &GitRequest, cancel: &CancelToken) -> Result<GitOutput, GitRunError> {
        let r = self.next(req, cancel)?;
        Ok(GitOutput {
            stdout: r.stdout,
            stderr: r.stderr,
            status: ExitStatus { code: r.exit_code },
        })
    }

    fn stream(
        &self,
        req: &GitRequest,
        cancel: &CancelToken,
        sink: GitStream<'_>,
    ) -> Result<ExitStatus, GitRunError> {
        let r = self.next(req, cancel)?;
        // Why: empty streams emit no chunk, like the TS fake.
        if !r.stdout.is_empty() {
            sink(GitChunk::Stdout(r.stdout));
        }
        if !r.stderr.is_empty() {
            sink(GitChunk::Stderr(r.stderr));
        }
        Ok(ExitStatus { code: r.exit_code })
    }

    fn info(&self) -> GitRunnerInfo {
        GitRunnerInfo {
            git_version: "2.53.0".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(args: &[&str]) -> GitRequest {
        GitRequest {
            argv: args.iter().map(Into::into).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn replays_in_order_and_records_argv() {
        let fake = FakeGitRunner::new();
        fake.enqueue(FakeResult::ok("one"));
        fake.enqueue(FakeResult::failed(128, "fatal"));
        let c = CancelToken::new();
        assert_eq!(fake.run(&req(&["status"]), &c).unwrap().stdout, b"one");
        let second = fake.run(&req(&["log"]), &c).unwrap();
        assert_eq!((second.status.code, second.stderr), (128, b"fatal".to_vec()));
        assert_eq!(fake.argv_calls(), vec![vec!["status"], vec!["log"]]);
    }

    // Edge: empty queue answers success; a cancelled token is not recorded and returns Cancelled.
    #[test]
    fn empty_queue_and_cancel() {
        let fake = FakeGitRunner::new();
        let c = CancelToken::new();
        assert_eq!(fake.run(&req(&["x"]), &c).unwrap().status.code, 0);
        c.cancel();
        assert_eq!(fake.run(&req(&["y"]), &c), Err(GitRunError::Cancelled));
        assert_eq!(fake.calls().len(), 1);
    }

    #[test]
    fn stream_emits_non_empty_chunks_only() {
        let fake = FakeGitRunner::new();
        fake.enqueue(FakeResult {
            stdout: b"out".to_vec(),
            stderr: vec![],
            exit_code: 0,
        });
        let mut got = Vec::new();
        let status = fake
            .stream(&req(&["log"]), &CancelToken::new(), &mut |ch| got.push(ch))
            .unwrap();
        assert_eq!(got, vec![GitChunk::Stdout(b"out".to_vec())]);
        assert_eq!(status.code, 0);
    }
}
