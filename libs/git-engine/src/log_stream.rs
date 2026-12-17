//! A `git log` kept open and read a page at a time (`GitModule::open_log_stream`).
//! Ported: $SRC packages/core/src/git/log-stream.ts.
//!
//! Paging with `--skip` starts a new `git log` per page, and with `--topo-order` git must sort the whole history
//! before printing anything, so every "load more" paid for a full walk again. One process per query walks the
//! history once; between pages it blocks writing into a bounded pipe (nobody pulls from it) and costs nothing.
//!
//! Threads (no async runtime, SD3): one worker thread runs `GitRunner::stream` and pushes chunks into a bounded
//! pipe; the reader pulls from the pipe. `read` calls are serialized by the reader lock, so two pages never
//! interleave their rows; `close` touches only the pipe, so it never waits for a read in progress.

use crate::execution::{exit_error, runner_error};
use crate::lock;
use gx_contracts::{CancelToken, GitChunk, GitRequest, GitRunError, GitRunner};
use gx_git_model::{GitExtError, GitRevision};
use gx_git_parsers::parse_log_record;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;

/// How many stdout bytes git may be ahead of the reader before it blocks (the OS pipe buffer in the original).
pub const DEFAULT_PIPE_LIMIT: usize = 256 * 1024;

/// Revisions of one `git log`, read on demand.
pub trait RevisionStream: Send + Sync {
    /// Up to `count` more revisions; fewer only once the history is exhausted (or the stream closed).
    fn read(&self, count: usize) -> Result<Vec<GitRevision>, GitExtError>;
    /// Every revision has been read: further reads return nothing.
    fn is_exhausted(&self) -> bool;
    /// Stops git. A read in progress returns what it has.
    fn close(&self);
}

/// NUL: git's `-z` record terminator.
const RECORD_END: u8 = 0;

/// How the worker ended: git's exit code, or the runner's failure.
type Finish = Result<i32, GitRunError>;

#[derive(Default)]
struct Pipe {
    chunks: VecDeque<Vec<u8>>,
    bytes: usize,
    /// Drained from the start: git must never block on a full stderr pipe while stdout is paused.
    stderr: Vec<u8>,
    finished: Option<Finish>,
    closed: bool,
}

struct Shared {
    pipe: Mutex<Pipe>,
    /// Signalled when a chunk arrives, git finishes, or the stream closes (the reader waits on it).
    data: Condvar,
    /// Signalled when the reader frees room or the stream closes (the worker waits on it).
    space: Condvar,
    limit: usize,
}

/// What `read` keeps between calls.
#[derive(Default)]
struct Reader {
    /// Bytes after the last complete record (a record split across two chunks).
    pending: Vec<u8>,
    /// Parsed, not yet handed out.
    parsed: VecDeque<GitRevision>,
    ended: bool,
}

pub struct GitLogStream {
    shared: Arc<Shared>,
    cancel: CancelToken,
    argv: Vec<String>,
    reader: Mutex<Reader>,
    /// Mirrors of the reader state, so `is_exhausted` never waits for a read in progress.
    ended: AtomicBool,
    buffered: AtomicUsize,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl GitLogStream {
    /// Starts `git` with `request` on a worker thread; `argv` is only used for the error message.
    pub fn start(
        runner: Arc<dyn GitRunner>,
        request: GitRequest,
        argv: Vec<String>,
    ) -> Result<Self, GitExtError> {
        Self::start_with_limit(runner, request, argv, DEFAULT_PIPE_LIMIT)
    }

    /// Same as [`GitLogStream::start`] with an explicit pipe limit (small in tests, to prove git blocks).
    pub fn start_with_limit(
        runner: Arc<dyn GitRunner>,
        request: GitRequest,
        argv: Vec<String>,
        limit: usize,
    ) -> Result<Self, GitExtError> {
        let shared = Arc::new(Shared {
            pipe: Mutex::new(Pipe::default()),
            data: Condvar::new(),
            space: Condvar::new(),
            limit,
        });
        let cancel = CancelToken::new();
        let (w_shared, w_cancel) = (Arc::clone(&shared), cancel.clone());
        // 1. The worker owns the process: it pushes stdout into the pipe, collects stderr, records how git ended.
        let worker = std::thread::Builder::new()
            .name("git-log-stream".to_string())
            .spawn(move || {
                let outcome = runner.stream(&request, &w_cancel, &mut |chunk| match chunk {
                    GitChunk::Stdout(bytes) => push_stdout(&w_shared, bytes),
                    GitChunk::Stderr(bytes) => lock(&w_shared.pipe).stderr.extend(bytes),
                });
                lock(&w_shared.pipe).finished = Some(outcome.map(|status| status.code));
                w_shared.data.notify_all();
            })
            .map_err(|e| GitExtError::Git {
                message: "git log could not run".to_string(),
                exit_code: -1,
                redacted_argv: gx_redact::redact_argv(&argv),
                stderr: e.to_string(),
            })?;
        Ok(Self {
            shared,
            cancel,
            argv,
            reader: Mutex::new(Reader::default()),
            ended: AtomicBool::new(false),
            buffered: AtomicUsize::new(0),
            worker: Mutex::new(Some(worker)),
        })
    }

    fn is_closed(&self) -> bool {
        lock(&self.shared.pipe).closed
    }

    /// Next stdout chunk; `None` once git has finished and the pipe is drained, or the stream is closed.
    fn next_chunk(&self) -> Option<Vec<u8>> {
        let mut pipe = lock(&self.shared.pipe);
        loop {
            // 1. A closed stream reads nothing more.
            if pipe.closed {
                return None;
            }
            if let Some(chunk) = pipe.chunks.pop_front() {
                pipe.bytes -= chunk.len();
                self.shared.space.notify_all();
                return Some(chunk);
            }
            // 2. Drained and git is done: end of history.
            if pipe.finished.is_some() {
                return None;
            }
            pipe = self
                .shared
                .data
                .wait(pipe)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Decodes and parses every complete record in `chunk` (plus the bytes left over from the last one).
    fn consume(reader: &mut Reader, chunk: &[u8]) {
        // 1. No record ends in this chunk: keep it whole for the next.
        let Some(last) = chunk.iter().rposition(|b| *b == RECORD_END) else {
            reader.pending.extend_from_slice(chunk);
            return;
        };
        // 2. Everything up to the last terminator is complete; a record boundary never splits a character.
        let mut complete = std::mem::take(&mut reader.pending);
        complete.extend_from_slice(&chunk[..last]);
        reader.pending.extend_from_slice(&chunk[last + 1..]);
        for record in complete.split(|b| *b == RECORD_END) {
            if let Some(revision) = parse_log_record(record) {
                reader.parsed.push_back(revision);
            }
        }
    }

    /// git finished writing: parse a last unterminated record, and report a failure as `run_git` would.
    fn finish(&self, reader: &mut Reader) -> Result<(), GitExtError> {
        reader.ended = true;
        self.ended.store(true, Ordering::Release);
        if !reader.pending.is_empty() {
            let pending = std::mem::take(&mut reader.pending);
            if let Some(revision) = parse_log_record(&pending) {
                reader.parsed.push_back(revision);
            }
        }
        let (outcome, stderr, closed) = {
            let mut pipe = lock(&self.shared.pipe);
            (
                pipe.finished.take(),
                std::mem::take(&mut pipe.stderr),
                pipe.closed,
            )
        };
        match outcome {
            // Killed by `close()`: not a failure, the caller stopped wanting the rest.
            Some(Ok(0)) | None => Ok(()),
            Some(_) if closed => Ok(()),
            Some(Ok(code)) => Err(exit_error(&self.argv, code, &stderr)),
            Some(Err(error)) => Err(runner_error(error, &self.argv)),
        }
    }
}

/// Worker side: waits for room, then queues the chunk. A closed stream drops output so git can reach its end.
fn push_stdout(shared: &Shared, bytes: Vec<u8>) {
    let mut pipe = lock(&shared.pipe);
    // A single chunk larger than the limit still passes once the pipe is empty.
    while !pipe.closed && pipe.bytes > 0 && pipe.bytes + bytes.len() > shared.limit {
        pipe = shared.space.wait(pipe).unwrap_or_else(PoisonError::into_inner);
    }
    if pipe.closed {
        return;
    }
    pipe.bytes += bytes.len();
    pipe.chunks.push_back(bytes);
    shared.data.notify_all();
}

impl RevisionStream for GitLogStream {
    fn read(&self, count: usize) -> Result<Vec<GitRevision>, GitExtError> {
        // The reader lock serializes reads: a second page starts after the first one returned.
        let mut reader = lock(&self.reader);
        while reader.parsed.len() < count && !reader.ended && !self.is_closed() {
            match self.next_chunk() {
                Some(chunk) => Self::consume(&mut reader, &chunk),
                None => {
                    if self.is_closed() {
                        break;
                    }
                    // A failed finish must not wedge later reads: `ended` is already set, so they return nothing.
                    let result = self.finish(&mut reader);
                    self.buffered.store(reader.parsed.len(), Ordering::Release);
                    result?;
                    break;
                }
            }
        }
        let take = count.min(reader.parsed.len());
        let page: Vec<GitRevision> = reader.parsed.drain(..take).collect();
        self.buffered.store(reader.parsed.len(), Ordering::Release);
        Ok(page)
    }

    fn is_exhausted(&self) -> bool {
        (self.ended.load(Ordering::Acquire) || self.is_closed()) && self.buffered.load(Ordering::Acquire) == 0
    }

    fn close(&self) {
        {
            let mut pipe = lock(&self.shared.pipe);
            if pipe.closed {
                return;
            }
            pipe.closed = true;
        }
        // 1. The runner kills the process tree when it sees the token; 2. wake a worker blocked on a full pipe
        // and a reader blocked on an empty one.
        self.cancel.cancel();
        self.shared.space.notify_all();
        self.shared.data.notify_all();
    }
}

impl Drop for GitLogStream {
    fn drop(&mut self) {
        // A stream dropped without close() must not leave git running.
        self.close();
        if let Some(handle) = lock(&self.worker).take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_contracts::{ExitStatus, GitOutput, GitRunnerInfo, GitStream};
    use std::time::{Duration, Instant};

    /// A `git log -z` record in the Contract format for commit number `n` (40-hex id, parent n-1).
    fn record(n: u64, subject: &str) -> String {
        let id = format!("{n:040x}");
        let parent = if n > 1 {
            format!("{:040x}", n - 1)
        } else {
            String::new()
        };
        let fields = [
            &id,
            &"f".repeat(40),
            &parent,
            "1700000000",
            "1700000000",
            "Ann",
            "ann@example.com",
            "Ann",
            "ann@example.com",
            subject,
        ];
        format!(
            "{}\n\0",
            fields
                .iter()
                .map(|f| f.to_string())
                .collect::<Vec<_>>()
                .join("\n")
        )
    }

    fn history(count: u64) -> Vec<u8> {
        // Multi-byte characters, so some chunk boundaries fall inside one.
        (1..=count)
            .rev()
            .map(|n| record(n, &format!("Commit {n} — résumé 漢字")))
            .collect::<String>()
            .into_bytes()
    }

    /// A runner whose stdout is `bytes` cut into `chunk_size` pieces; it counts the chunks it pushed and records a
    /// cancel (the process kill).
    struct ChunkRunner {
        bytes: Vec<u8>,
        chunk_size: usize,
        exit_code: i32,
        stderr: String,
        pushed: Arc<AtomicUsize>,
        killed: Arc<AtomicBool>,
    }

    impl ChunkRunner {
        fn new(bytes: Vec<u8>, chunk_size: usize) -> Self {
            Self {
                bytes,
                chunk_size,
                exit_code: 0,
                stderr: String::new(),
                pushed: Arc::new(AtomicUsize::new(0)),
                killed: Arc::new(AtomicBool::new(false)),
            }
        }
    }

    impl GitRunner for ChunkRunner {
        fn run(&self, _: &GitRequest, _: &CancelToken) -> Result<GitOutput, GitRunError> {
            Err(GitRunError::Spawn("run is not used by a log stream".into()))
        }
        fn stream(
            &self,
            _: &GitRequest,
            cancel: &CancelToken,
            sink: GitStream<'_>,
        ) -> Result<ExitStatus, GitRunError> {
            if !self.stderr.is_empty() {
                sink(GitChunk::Stderr(self.stderr.clone().into_bytes()));
            }
            for piece in self.bytes.chunks(self.chunk_size) {
                // A kill ends the process: no more output.
                if cancel.is_cancelled() {
                    self.killed.store(true, Ordering::SeqCst);
                    return Err(GitRunError::Cancelled);
                }
                self.pushed.fetch_add(1, Ordering::SeqCst);
                sink(GitChunk::Stdout(piece.to_vec()));
            }
            if cancel.is_cancelled() {
                self.killed.store(true, Ordering::SeqCst);
                return Err(GitRunError::Cancelled);
            }
            Ok(ExitStatus { code: self.exit_code })
        }
        fn info(&self) -> GitRunnerInfo {
            GitRunnerInfo {
                git_version: "2.43.0".into(),
            }
        }
    }

    fn open(runner: ChunkRunner, limit: usize) -> (GitLogStream, Arc<AtomicUsize>, Arc<AtomicBool>) {
        let (pushed, killed) = (Arc::clone(&runner.pushed), Arc::clone(&runner.killed));
        let stream = GitLogStream::start_with_limit(
            Arc::new(runner),
            GitRequest::default(),
            vec!["log".into()],
            limit,
        )
        .expect("worker thread starts");
        (stream, pushed, killed)
    }

    fn numbers(page: &[GitRevision]) -> Vec<String> {
        page.iter()
            .map(|r| r.subject.split(' ').nth(1).unwrap_or_default().to_string())
            .collect()
    }

    fn wait_until(what: &str, condition: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !condition() {
            assert!(Instant::now() < deadline, "timed out waiting for: {what}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    // Ported: $SRC test/git/log-stream.test.ts
    #[test]
    fn engine_log_stream_parses_records_split_across_chunks_anywhere_even_inside_a_multi_byte_character() {
        for chunk_size in [1usize, 7, 64, 1000] {
            let (stream, _, _) = open(ChunkRunner::new(history(30), chunk_size), 4096);
            let page = stream.read(30).expect("read");
            let expected: Vec<String> = (1..=30).rev().map(|n: u64| n.to_string()).collect();
            assert_eq!(numbers(&page), expected, "chunk size {chunk_size}");
            assert_eq!(page[0].subject, "Commit 30 — résumé 漢字");
            let parent = format!("{:040x}", 29);
            assert_eq!(
                page[0].parent_ids.as_ref().map(|p| p[0].as_str().to_string()),
                Some(parent)
            );
        }
    }

    #[test]
    fn engine_log_stream_reads_only_as_far_as_the_page_needs_and_continues_where_it_stopped() {
        let total_chunks = history(100).len().div_ceil(256);
        let (stream, pushed, _) = open(ChunkRunner::new(history(100), 256), 1024);
        let first = stream.read(10).expect("read");
        assert_eq!(
            numbers(&first),
            ["100", "99", "98", "97", "96", "95", "94", "93", "92", "91"]
        );
        // git blocks on the full pipe: it never got through the whole history
        std::thread::sleep(Duration::from_millis(50));
        let after_first = pushed.load(Ordering::SeqCst);
        assert!(
            after_first < total_chunks / 2,
            "pushed {after_first} of {total_chunks} chunks"
        );
        let second = stream.read(10).expect("read");
        assert!(second[0].subject.starts_with("Commit 90 "));
        assert!(!stream.is_exhausted());
    }

    #[test]
    fn engine_log_stream_returns_what_is_left_and_reports_exhaustion_at_the_end_of_the_history() {
        let (stream, _, _) = open(ChunkRunner::new(history(5), 50), 4096);
        assert_eq!(stream.read(3).expect("read").len(), 3);
        assert_eq!(stream.read(10).expect("read").len(), 2);
        assert!(stream.is_exhausted());
        assert!(stream.read(10).expect("read").is_empty());
    }

    #[test]
    fn engine_log_stream_keeps_concurrent_reads_in_order_each_page_continues_after_the_previous_one() {
        let (stream, _, _) = open(ChunkRunner::new(history(20), 30), 4096);
        let stream = Arc::new(stream);
        let (a, b) = (Arc::clone(&stream), Arc::clone(&stream));
        let (ha, hb) = (
            std::thread::spawn(move || a.read(5)),
            std::thread::spawn(move || b.read(5)),
        );
        let mut pages = [
            numbers(&ha.join().expect("thread").expect("read")),
            numbers(&hb.join().expect("thread").expect("read")),
        ];
        // Which thread got the lock first is not defined; the two pages must be consecutive and never interleave.
        pages.sort_by_key(|p| std::cmp::Reverse(p[0].parse::<u64>().unwrap_or(0)));
        assert_eq!(pages[0], ["20", "19", "18", "17", "16"]);
        assert_eq!(pages[1], ["15", "14", "13", "12", "11"]);
    }

    #[test]
    fn engine_log_stream_fails_with_a_git_error_carrying_stderr_when_git_fails() {
        let mut runner = ChunkRunner::new(Vec::new(), 10);
        runner.exit_code = 128;
        runner.stderr = "fatal: your current branch 'main' does not have any commits yet".into();
        let (stream, _, _) = open(runner, 4096);
        let err = stream.read(10).expect_err("must fail");
        let GitExtError::Git {
            exit_code, stderr, ..
        } = err
        else {
            panic!("not a git error");
        };
        assert_eq!(exit_code, 128);
        assert!(stderr.contains("does not have any commits yet"), "{stderr}");
        // A failed read does not wedge the stream: later reads return nothing
        assert!(stream.read(1).expect("read").is_empty());
    }

    #[test]
    fn engine_log_stream_stops_git_on_close_and_a_closed_stream_reads_nothing_and_is_not_a_failure() {
        let (stream, pushed, killed) = open(ChunkRunner::new(history(50), 100), 512);
        stream.read(2).expect("read");
        stream.close();
        wait_until("git saw the kill", || killed.load(Ordering::SeqCst));
        // Only rows already parsed before the close can still come out; git is never read again
        let pulled = pushed.load(Ordering::SeqCst);
        let rest = stream.read(1000).expect("read after close is not an error");
        assert!(rest.is_empty() || rest.len() < 48, "{}", rest.len());
        assert_eq!(pushed.load(Ordering::SeqCst), pulled);
        assert!(stream.is_exhausted());
        assert!(stream.read(10).expect("read").is_empty());
    }

    // Edge (P1-09): close() while a read waits for a blocked git returns what it has instead of hanging.
    #[test]
    fn engine_log_stream_edge_close_wakes_a_read_blocked_on_a_silent_git() {
        struct Silent;
        impl GitRunner for Silent {
            fn run(&self, _: &GitRequest, _: &CancelToken) -> Result<GitOutput, GitRunError> {
                Err(GitRunError::Spawn("unused".into()))
            }
            fn stream(
                &self,
                _: &GitRequest,
                cancel: &CancelToken,
                _: GitStream<'_>,
            ) -> Result<ExitStatus, GitRunError> {
                // Like a process that writes nothing until it is killed.
                while !cancel.is_cancelled() {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(GitRunError::Cancelled)
            }
            fn info(&self) -> GitRunnerInfo {
                GitRunnerInfo {
                    git_version: "2.43.0".into(),
                }
            }
        }
        let stream = Arc::new(
            GitLogStream::start(Arc::new(Silent), GitRequest::default(), vec!["log".into()]).expect("starts"),
        );
        let reader = Arc::clone(&stream);
        let handle = std::thread::spawn(move || reader.read(5));
        std::thread::sleep(Duration::from_millis(30));
        stream.close();
        let page = handle.join().expect("thread").expect("a close is not a failure");
        assert!(page.is_empty());
    }

    // Edge (P1-09): a final record without terminator is parsed; CRLF stderr is kept; dropping the stream stops git.
    #[test]
    fn engine_log_stream_edge_unterminated_last_record_crlf_stderr_and_drop() {
        let mut bytes = history(2);
        bytes.pop(); // the final NUL
        let (stream, _, _) = open(ChunkRunner::new(bytes, 40), 4096);
        assert_eq!(stream.read(10).expect("read").len(), 2);

        let mut runner = ChunkRunner::new(Vec::new(), 10);
        runner.exit_code = 128;
        runner.stderr = "fatal: a\r\nhint: b\r\n".into();
        let (failing, _, _) = open(runner, 4096);
        let GitExtError::Git { stderr, .. } = failing.read(1).expect_err("fails") else {
            panic!("not a git error");
        };
        assert_eq!(stderr, "fatal: a\r\nhint: b\r\n");

        let (dropped, _, killed) = open(ChunkRunner::new(history(50), 100), 256);
        dropped.read(1).expect("read");
        drop(dropped);
        assert!(killed.load(Ordering::SeqCst), "dropping the stream stopped git");
    }
}
