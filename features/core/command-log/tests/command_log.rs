//! P3-02 command-log tests. Ported: `$SRC` `apps/desktop/test/command-log.test.ts` (20 cases, each tagged
//! `// Ported:`), plus cases written from the spec (quoting, error runs, the clear command, concurrency).
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::ffi::OsString;
use std::sync::Arc;

use gx_contracts::{
    CancelToken, ExitStatus, GitChunk, GitOutput, GitRequest, GitRunError, GitRunner, GitRunnerInfo,
    GitStream,
};
use gx_feature_command_log::{
    to_since_revision, CapturedOutput, CommandLog, CommandLogFeature, LoggingGitRunner, OutputCapture,
    SharedCommandLog, CAPTURE_LIMIT, MAX_OUTPUT_CHARS, MAX_STORED_OUTPUT_CHARS, OUTPUT_DROPPED_MARKER,
    REDACT_MARGIN,
};
use gx_test_support::{FakeClock, TestKernel};
use serde_json::{json, Value};

const MARKER: &str = "\n… (output truncated)";

fn argv(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| (*a).to_owned()).collect()
}

/// Starts an entry for `git log` in `/repo`.
fn start(log: &mut CommandLog) -> u64 {
    log.start(&argv(&["log"]), "/repo", 1000)
}

fn captured(text: &str) -> CapturedOutput {
    let mut capture = OutputCapture::new();
    capture.push(text.as_bytes());
    capture.result()
}

fn none() -> CapturedOutput {
    OutputCapture::new().result()
}

// ---------------- OutputCapture ----------------

// Ported: command-log.test.ts "never holds more than CAPTURE_LIMIT characters, however much is written"
#[test]
fn capture_never_holds_more_than_the_limit_however_much_is_written() {
    let mut capture = OutputCapture::new();
    let chunk = vec![b'x'; 64 * 1024];
    for _ in 0..800 {
        capture.push(&chunk);
        assert!(capture.kept_length() <= CAPTURE_LIMIT);
    }
    let result = capture.result();
    assert_eq!(result.text.chars().count(), CAPTURE_LIMIT);
    assert!(result.was_truncated);
}

// Ported: command-log.test.ts "does not decode chunks past the limit"
#[test]
fn capture_does_not_decode_chunks_past_the_limit() {
    let mut capture = OutputCapture::new();
    capture.push("a".repeat(CAPTURE_LIMIT).as_bytes());
    let before = capture.decoded_chunks();
    assert_eq!(before, 1, "the chunk that reached the limit was decoded");
    for _ in 0..100 {
        capture.push("y".repeat(1000).as_bytes());
    }
    assert_eq!(capture.decoded_chunks(), before);
    assert!(capture.result().was_truncated);
}

// Ported: command-log.test.ts "keeps a small output whole and untruncated"
#[test]
fn capture_keeps_a_small_output_whole_and_untruncated() {
    let mut capture = OutputCapture::new();
    capture.push(b"hello\n");
    assert_eq!(
        capture.result(),
        CapturedOutput {
            text: "hello\n".into(),
            was_truncated: false
        }
    );
}

// Ported: command-log.test.ts "decodes a multi-byte character split across two chunks"
#[test]
fn capture_decodes_a_multi_byte_character_split_across_two_chunks() {
    let bytes = "€".as_bytes();
    let mut capture = OutputCapture::new();
    capture.push(&bytes[..1]);
    capture.push(&bytes[1..]);
    assert_eq!(capture.result().text, "€");
}

#[test]
fn capture_replaces_an_invalid_byte_and_a_cut_off_character_at_the_end() {
    let mut capture = OutputCapture::new();
    capture.push(&[b'a', 0xFF, b'b', 0xE2, 0x82]);
    // 0xFF is never valid -> U+FFFD; the two bytes of an unfinished euro sign at the very end -> one U+FFFD.
    assert_eq!(capture.result().text, "a\u{FFFD}b\u{FFFD}");
}

// ---------------- CommandLog.finish ----------------

// Ported: command-log.test.ts "stores MAX_OUTPUT_CHARS plus the marker for an output that was far longer"
#[test]
fn finish_stores_the_limit_plus_the_marker_for_a_far_longer_output() {
    let mut log = CommandLog::new();
    let id = start(&mut log);
    log.finish(id, 0, &captured(&"z".repeat(50_000)), &none(), 1500);
    let entry = &log.list(0)[0];
    assert_eq!(
        &*entry.stdout,
        format!("{}{MARKER}", "z".repeat(MAX_OUTPUT_CHARS))
    );
    assert_eq!(&*entry.stderr, "");
    assert_eq!(entry.exit_code, Some(0));
    assert_eq!(entry.duration_ms, Some(500));
}

// Ported: command-log.test.ts "redacts a URL whose password starts 100 characters before the cut"
#[test]
fn finish_redacts_a_url_whose_password_starts_100_characters_before_the_cut() {
    let url = "https://user:secret-password@example.com/org/repo.git";
    let text = format!("{}{url}{}", "a".repeat(MAX_OUTPUT_CHARS - 100), "b".repeat(5000));
    let mut log = CommandLog::new();
    let id = start(&mut log);
    log.finish(id, 0, &captured(&text), &none(), 1000);
    let stored = log.list(0)[0].stdout.to_string();
    assert!(!stored.contains("secret-password"));
    assert!(stored.contains("https://***@example.com"));
    assert!(stored.ends_with(MARKER));
}

// Ported: command-log.test.ts "drops a URL left unfinished at the cut when its userinfo is longer than the margin"
#[test]
fn finish_drops_a_url_left_unfinished_at_the_cut_when_its_userinfo_is_longer_than_the_margin() {
    let long_secret = "S3CR3T".repeat(300);
    let text = format!(
        "{}https://user:{long_secret}@example.com/x",
        "a".repeat(MAX_OUTPUT_CHARS - 100)
    );
    assert!(REDACT_MARGIN < long_secret.len());
    let mut log = CommandLog::new();
    let id = start(&mut log);
    log.finish(id, 0, &captured(&text), &none(), 1000);
    let stored = log.list(0)[0].stdout.to_string();
    assert!(!stored.contains("S3CR3T"));
    assert!(!stored.contains("user:"));
}

#[test]
fn finish_drops_only_the_unfinished_url_when_a_separator_precedes_it() {
    // A space ends the word, so the scheme starts right after it and the text before stays.
    let text = format!(
        "{} https://user:{}@example.com/x",
        "a".repeat(MAX_OUTPUT_CHARS - 100),
        "S3CR3T".repeat(300)
    );
    let mut log = CommandLog::new();
    let id = start(&mut log);
    log.finish(id, 0, &captured(&text), &none(), 1000);
    let stored = log.list(0)[0].stdout.to_string();
    assert_eq!(stored, format!("{} {MARKER}", "a".repeat(MAX_OUTPUT_CHARS - 100)));
    assert!(!stored.contains("https"));
    assert!(stored.ends_with(MARKER));
}

// Ported: command-log.test.ts "still redacts a short output exactly as before"
#[test]
fn finish_still_redacts_a_short_output() {
    let mut log = CommandLog::new();
    let id = start(&mut log);
    log.finish(
        id,
        0,
        &captured("origin\thttps://me:pw@host/r.git (fetch)\n"),
        &none(),
        1000,
    );
    assert_eq!(
        &*log.list(0)[0].stdout,
        "origin\thttps://***@host/r.git (fetch)\n"
    );
}

// Ported: command-log.test.ts "finds an entry by id after the oldest ones were dropped"
#[test]
fn finish_finds_an_entry_by_id_after_the_oldest_ones_were_dropped() {
    let mut log = CommandLog::new();
    let ids: Vec<u64> = (0..1050).map(|_| start(&mut log)).collect();
    let last = *ids.last().unwrap();
    log.finish(last, 7, &none(), &none(), 1000);
    assert_eq!(log.list(last - 1)[0].exit_code, Some(7));
    // An entry that was dropped is ignored, not mistaken for another.
    log.finish(ids[0], 9, &none(), &none(), 1000);
    assert!(!log.list(0).iter().any(|e| e.exit_code == Some(9)));
    assert_eq!(log.list(0).len(), 1000);
}

#[test]
fn finish_of_an_id_that_never_existed_or_was_cleared_changes_nothing() {
    let mut log = CommandLog::new();
    let a = start(&mut log);
    log.clear();
    let revision = log.list_changes(0).revision;
    log.finish(a, 0, &captured("x"), &none(), 1000);
    log.finish(999, 0, &captured("x"), &none(), 1000);
    assert_eq!(log.list_changes(0).revision, revision);
    assert!(log.list(0).is_empty());
}

// ---------------- the command line shown ----------------

#[test]
fn command_is_redacted_quoted_and_prefixed_with_git() {
    let mut log = CommandLog::new();
    log.start(
        &argv(&[
            "-c",
            "user.name=A B",
            "clone",
            "https://me:pw@host/r.git",
            "",
            "it's",
            "plain",
            "say \"hi\"",
            "--token=abc",
        ]),
        "/r",
        1,
    );
    assert_eq!(
        &*log.list(0)[0].command,
        r#"git -c "user.name=A B" clone https://***@host/r.git "" "it's" plain "say \"hi\"" --token=***"#
    );
    assert_eq!(&*log.list(0)[0].working_dir, "/r");
    assert_eq!(log.list(0)[0].started_at, 1);
    assert_eq!(log.list(0)[0].exit_code, None);
    assert_eq!(log.list(0)[0].duration_ms, None);
}

// ---------------- output budget ----------------

// Ported: command-log.test.ts "keeps at most MAX_STORED_OUTPUT_CHARS of output over all entries, dropping the oldest entries' output first"
#[test]
fn budget_keeps_at_most_the_stored_limit_dropping_the_oldest_output_first() {
    let mut log = CommandLog::new();
    for _ in 0..200 {
        let id = start(&mut log);
        log.finish(
            id,
            0,
            &captured(&"o".repeat(MAX_OUTPUT_CHARS)),
            &captured(&"e".repeat(5000)),
            1000,
        );
    }
    let entries = log.list(0);
    // 1. All 200 entries stay, only their output is bounded.
    assert_eq!(entries.len(), 200);
    assert!(log.stored_output_chars() <= MAX_STORED_OUTPUT_CHARS);
    let held: usize = entries
        .iter()
        .map(|e| {
            if &*e.stdout == OUTPUT_DROPPED_MARKER {
                0
            } else {
                e.stdout.chars().count() + e.stderr.chars().count()
            }
        })
        .sum();
    assert_eq!(held, log.stored_output_chars());
    // 2. The newest keep their output, the oldest show the marker and keep command and exit code.
    assert_eq!(&*entries[199].stdout, "o".repeat(MAX_OUTPUT_CHARS));
    assert_eq!(&*entries[0].stdout, OUTPUT_DROPPED_MARKER);
    assert_eq!(&*entries[0].stderr, "");
    assert_eq!(entries[0].exit_code, Some(0));
    assert_eq!(&*entries[0].command, "git log");
}

// Ported: command-log.test.ts "a long-running command that finishes after newer ones is trimmed like any other, and clear() resets the count"
#[test]
fn budget_trims_a_long_running_command_like_any_other_and_clear_resets_the_count() {
    let mut log = CommandLog::new();
    let stream = start(&mut log);
    for _ in 0..60 {
        let id = start(&mut log);
        log.finish(id, 0, &captured(&"x".repeat(MAX_OUTPUT_CHARS)), &none(), 1000);
    }
    log.finish(stream, 0, &captured(&"s".repeat(MAX_OUTPUT_CHARS)), &none(), 1000);
    assert!(log.stored_output_chars() <= MAX_STORED_OUTPUT_CHARS);
    assert_eq!(&*log.list(0)[0].stdout, OUTPUT_DROPPED_MARKER);
    log.clear();
    assert_eq!(log.stored_output_chars(), 0);
}

// Ported: command-log.test.ts "an entry pushed out by the 1,000-entry cap takes its output out of the count"
#[test]
fn budget_an_entry_pushed_out_by_the_entry_cap_leaves_the_count() {
    let mut log = CommandLog::new();
    for _ in 0..1001 {
        let id = start(&mut log);
        log.finish(id, 0, &captured("abc"), &none(), 1000);
    }
    assert_eq!(log.list(0).len(), 1000);
    assert_eq!(log.stored_output_chars(), 3000);
}

// ---------------- LoggingGitRunner ----------------

/// A runner whose process emits exactly these chunks (stdout chunk i, then stderr chunk i).
struct Scripted {
    stdout: Vec<Vec<u8>>,
    stderr: Vec<Vec<u8>>,
    code: i32,
    fail: Option<GitRunError>,
}

impl GitRunner for Scripted {
    fn run(&self, _req: &GitRequest, _cancel: &CancelToken) -> Result<GitOutput, GitRunError> {
        if let Some(error) = &self.fail {
            return Err(match error {
                GitRunError::Cancelled => GitRunError::Cancelled,
                other => GitRunError::Spawn(other.to_string()),
            });
        }
        Ok(GitOutput {
            stdout: self.stdout.concat(),
            stderr: self.stderr.concat(),
            status: ExitStatus { code: self.code },
        })
    }

    fn stream(
        &self,
        _req: &GitRequest,
        _cancel: &CancelToken,
        sink: GitStream<'_>,
    ) -> Result<ExitStatus, GitRunError> {
        if let Some(GitRunError::Cancelled) = &self.fail {
            return Err(GitRunError::Cancelled);
        }
        let longest = self.stdout.len().max(self.stderr.len());
        for i in 0..longest {
            if let Some(chunk) = self.stdout.get(i) {
                sink(GitChunk::Stdout(chunk.clone()));
            }
            if let Some(chunk) = self.stderr.get(i) {
                sink(GitChunk::Stderr(chunk.clone()));
            }
        }
        Ok(ExitStatus { code: self.code })
    }

    fn info(&self) -> GitRunnerInfo {
        GitRunnerInfo {
            git_version: "2.47.1".into(),
        }
    }
}

fn request() -> GitRequest {
    GitRequest {
        argv: vec![OsString::from("log")],
        cwd: "/repo".into(),
        env: Vec::new(),
        stdin: None,
    }
}

fn shared() -> SharedCommandLog {
    SharedCommandLog::new(Arc::new(FakeClock::new(5000)))
}

// Ported: command-log.test.ts "hands the caller every byte, unchanged, while logging a bounded copy"
#[test]
fn runner_hands_the_caller_every_byte_unchanged_while_logging_a_bounded_copy() {
    let big = vec![b'q'; 64 * 1024];
    let inner = Scripted {
        stdout: vec![big.clone(); 40],
        stderr: Vec::new(),
        code: 0,
        fail: None,
    };
    let log = shared();
    let runner = LoggingGitRunner::new(Arc::new(inner), log.clone());
    let mut seen: Vec<u8> = Vec::new();
    let status = runner
        .stream(&request(), &CancelToken::new(), &mut |chunk| {
            if let GitChunk::Stdout(bytes) = chunk {
                seen.extend_from_slice(&bytes);
            }
        })
        .unwrap();
    assert_eq!(status.code, 0);
    assert_eq!(seen.len(), 40 * 64 * 1024);
    assert!(seen.iter().all(|b| *b == b'q'));
    assert_eq!(
        &*log.entries(0)[0].stdout,
        format!("{}{MARKER}", "q".repeat(MAX_OUTPUT_CHARS))
    );
}

// Ported: command-log.test.ts "decodes a split multi-byte character on both streams even when their chunks interleave"
#[test]
fn runner_decodes_a_split_character_on_both_streams_even_when_chunks_interleave() {
    let euro = "€".as_bytes();
    let accent = "é".as_bytes();
    let inner = Scripted {
        stdout: vec![euro[..2].to_vec(), euro[2..].to_vec()],
        stderr: vec![accent[..1].to_vec(), accent[1..].to_vec()],
        code: 0,
        fail: None,
    };
    let log = shared();
    let runner = LoggingGitRunner::new(Arc::new(inner), log.clone());
    runner
        .stream(&request(), &CancelToken::new(), &mut |_| {})
        .unwrap();
    let entry = &log.entries(0)[0];
    // With one decoder shared by both streams, the stderr bytes would have corrupted the stdout character.
    assert_eq!(&*entry.stdout, "€");
    assert_eq!(&*entry.stderr, "é");
}

#[test]
fn runner_run_logs_the_collected_output_and_exit_code_and_returns_it_unchanged() {
    let inner = Scripted {
        stdout: vec![b"out".to_vec()],
        stderr: vec![b"err".to_vec()],
        code: 3,
        fail: None,
    };
    let log = shared();
    let runner = LoggingGitRunner::new(Arc::new(inner), log.clone());
    let output = runner.run(&request(), &CancelToken::new()).unwrap();
    assert_eq!(
        (
            output.stdout.as_slice(),
            output.stderr.as_slice(),
            output.status.code
        ),
        (&b"out"[..], &b"err"[..], 3)
    );
    let entry = &log.entries(0)[0];
    assert_eq!(
        (&*entry.stdout, &*entry.stderr, entry.exit_code),
        ("out", "err", Some(3))
    );
    assert_eq!(entry.started_at, 5000);
    assert_eq!(runner.info().git_version, "2.47.1");
}

#[test]
fn runner_logs_a_process_that_could_not_run_with_exit_code_minus_one_and_passes_the_error_on() {
    let inner = Scripted {
        stdout: Vec::new(),
        stderr: Vec::new(),
        code: 0,
        fail: Some(GitRunError::Cancelled),
    };
    let log = shared();
    let runner = LoggingGitRunner::new(Arc::new(inner), log.clone());
    assert_eq!(
        runner.run(&request(), &CancelToken::new()).unwrap_err(),
        GitRunError::Cancelled
    );
    assert_eq!(
        runner
            .stream(&request(), &CancelToken::new(), &mut |_| {})
            .unwrap_err(),
        GitRunError::Cancelled
    );
    let entries = log.entries(0);
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().all(|e| e.exit_code == Some(-1)));
}

#[test]
fn runner_many_threads_log_without_losing_or_mixing_entries() {
    let log = shared();
    let handles: Vec<_> = (0..8)
        .map(|n| {
            let log = log.clone();
            std::thread::spawn(move || {
                let inner = Scripted {
                    stdout: vec![format!("t{n}").into_bytes()],
                    stderr: Vec::new(),
                    code: n,
                    fail: None,
                };
                let runner = LoggingGitRunner::new(Arc::new(inner), log);
                for _ in 0..25 {
                    runner.run(&request(), &CancelToken::new()).unwrap();
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    let entries = log.entries(0);
    assert_eq!(entries.len(), 200);
    // Every entry's output and exit code belong together.
    assert!(entries
        .iter()
        .all(|e| *e.stdout == format!("t{}", e.exit_code.unwrap())));
    let mut ids: Vec<u64> = entries.iter().map(|e| e.id).collect();
    ids.dedup();
    assert_eq!(ids.len(), 200);
}

// ---------------- CommandLog.listChanges ----------------

// Ported: command-log.test.ts "returns everything, then nothing while nothing runs"
#[test]
fn changes_return_everything_then_nothing_while_nothing_runs() {
    let mut log = CommandLog::new();
    let a = start(&mut log);
    let first = log.list_changes(0);
    assert_eq!(first.entries.iter().map(|e| e.id).collect::<Vec<_>>(), vec![a]);
    assert!(!first.cleared);
    let second = log.list_changes(first.revision);
    assert!(second.entries.is_empty());
    assert_eq!(second.revision, first.revision);
}

// Ported: command-log.test.ts "reports an entry again when it finishes, because it changed after it was added"
#[test]
fn changes_report_an_entry_again_when_it_finishes() {
    let mut log = CommandLog::new();
    let a = start(&mut log);
    let seen = log.list_changes(0);
    log.finish(a, 0, &none(), &none(), 1000);
    let changes = log.list_changes(seen.revision);
    assert_eq!(changes.entries.len(), 1);
    assert_eq!(
        (changes.entries[0].id, changes.entries[0].exit_code),
        (a, Some(0))
    );
}

// Ported: command-log.test.ts "returns only the entries that changed after the revision"
#[test]
fn changes_return_only_the_entries_that_changed_after_the_revision() {
    let mut log = CommandLog::new();
    let a = start(&mut log);
    log.finish(a, 0, &none(), &none(), 1000);
    let seen = log.list_changes(0);
    let b = start(&mut log);
    assert_eq!(
        log.list_changes(seen.revision)
            .entries
            .iter()
            .map(|e| e.id)
            .collect::<Vec<_>>(),
        vec![b]
    );
}

// Ported: command-log.test.ts "says the log was cleared to a view that holds a revision from before the clear"
#[test]
fn changes_say_the_log_was_cleared_to_a_view_from_before_the_clear() {
    let mut log = CommandLog::new();
    start(&mut log);
    let seen = log.list_changes(0);
    log.clear();
    let c = start(&mut log);
    let changes = log.list_changes(seen.revision);
    assert!(changes.cleared);
    assert_eq!(changes.entries.iter().map(|e| e.id).collect::<Vec<_>>(), vec![c]);
    // A view that already saw the clear is not told again.
    assert!(!log.list_changes(changes.revision).cleared);
}

// Ported: command-log.test.ts "keeps list() as it was"
#[test]
fn list_after_an_id_returns_the_newer_entries() {
    let mut log = CommandLog::new();
    let a = start(&mut log);
    let b = start(&mut log);
    assert_eq!(log.list(a).iter().map(|e| e.id).collect::<Vec<_>>(), vec![b]);
}

// Ported: command-log.test.ts "accepts a non-negative integer and maps anything else to 0"
#[test]
fn since_revision_accepts_a_non_negative_integer_and_maps_anything_else_to_zero() {
    assert_eq!(to_since_revision(&json!(7)), 7);
    assert_eq!(to_since_revision(&json!(0)), 0);
    for bad in [
        Value::Null,
        json!(-1),
        json!(1.5),
        json!("3"),
        json!({}),
        json!([]),
    ] {
        assert_eq!(to_since_revision(&bad), 0, "{bad}");
    }
}

// ---------------- the feature ----------------

#[test]
fn the_clear_command_empties_the_log_through_the_kernel() {
    let log = shared();
    let mut k = TestKernel::builder()
        .feature(CommandLogFeature)
        .service(log.clone())
        .build()
        .unwrap();
    let runner = LoggingGitRunner::new(
        Arc::new(Scripted {
            stdout: vec![b"x".to_vec()],
            stderr: Vec::new(),
            code: 0,
            fail: None,
        }),
        log.clone(),
    );
    runner.run(&request(), &CancelToken::new()).unwrap();
    assert_eq!(log.entries(0).len(), 1);
    k.run("commandLog.clear", Value::Null).unwrap();
    assert!(log.entries(0).is_empty());
    assert!(log.changes(0).cleared);
}

#[test]
fn the_clear_command_is_available_from_the_ui_and_has_a_catalogue_label() {
    let k = TestKernel::builder()
        .feature(CommandLogFeature)
        .service(shared())
        .build()
        .unwrap();
    assert!(k.kernel.command_meta("commandLog.clear").is_some());
    assert_eq!(
        k.kernel.i18n().lookup("commandLog.title"),
        Some("Git command log")
    );
}

// T1e: a thousand entries of the same few commands must not hold a thousand copies.
#[test]
fn the_same_command_with_the_same_answer_is_in_memory_once() {
    let mut log = CommandLog::new();
    for _ in 0..2 {
        let id = start(&mut log);
        log.finish(id, 0, &captured("same answer"), &none(), 1500);
    }
    let entries = log.list(0);
    let (a, b) = (&entries[0], &entries[1]);
    for (first, second) in [
        (&a.command, &b.command),
        (&a.working_dir, &b.working_dir),
        (&a.stdout, &b.stdout),
    ] {
        assert!(std::sync::Arc::ptr_eq(first, second), "two copies of {first:?}");
    }
}
