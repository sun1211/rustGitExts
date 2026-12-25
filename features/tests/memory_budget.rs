//! RES-L1: what a repository's history costs in memory, and a named limit for everything a session keeps.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg(target_os = "macos")]

use std::sync::atomic::{AtomicUsize, Ordering};

use gx_feature_revisions::RevisionCache;
use gx_git_engine::RevisionStream;
use gx_git_model::{GitExtError, GitRevision};
use gx_graph::{GraphCommit, GraphDecorationsInput, IncrementalGraphDecorations};
use gx_platform::native::alloc_trace::AllocCount;

#[global_allocator]
static ALLOCATOR: AllocCount = AllocCount::new();

/// T1c of the plan (section 1.2): bytes for each commit that is loaded.
const BYTES_PER_COMMIT: usize = 1_000;
const COMMITS: usize = 100_000;
/// Rows of one page of the grid.
const PAGE: usize = 1_000;

/// The id of commit `n`.
fn id(n: usize) -> String {
    format!("{n:040x}")
}

/// A `git log` of `COMMITS` commits in one line, newest first.
struct Log {
    read: AtomicUsize,
}

impl RevisionStream for Log {
    fn read(&self, count: usize) -> Result<Vec<GitRevision>, GitExtError> {
        let from = self.read.fetch_add(count, Ordering::Relaxed);
        let record = |i: usize| {
            let n = COMMITS - i;
            let parent = if n > 1 { id(n - 1) } else { String::new() };
            let person = "A Developer\na.developer@example.com";
            let text = format!(
                "{}\n{}\n{parent}\n{n}\n{n}\n{person}\n{person}\nCommit {n}\n",
                id(n),
                id(n + COMMITS)
            );
            gx_git_parsers::parse_log_record(text.as_bytes()).unwrap()
        };
        Ok((from..(from + count).min(COMMITS)).map(record).collect())
    }
    fn is_exhausted(&self) -> bool {
        self.read.load(Ordering::Relaxed) >= COMMITS
    }
    fn close(&self) {}
}

// Everything the grid keeps of a history that was scrolled from end to end: the commits, their graph and its highlight.
#[test]
fn a_100k_history_stays_under_the_per_commit_budget() {
    let before = ALLOCATOR.live_bytes();
    let cache = RevisionCache::default();
    let log = || {
        Ok(Box::new(Log {
            read: AtomicUsize::new(0),
        }) as Box<dyn RevisionStream>)
    };
    let query = cache.query("grid", true, log).unwrap();
    let head = id(COMMITS);
    let mut highlight = IncrementalGraphDecorations::default();
    let mut page = (Vec::new(), Vec::new());
    for count in (PAGE..=COMMITS).step_by(PAGE) {
        let revisions = query.take(count).unwrap();
        let graph = query.layout(&revisions, Some(&head));
        let input = GraphDecorationsInput {
            commits: &[],
            layout: &graph,
            head_id: Some(&head),
            highlight: true,
            gap: None,
        };
        highlight.update_with(&input, |i| {
            revisions.get(i).map(|r| GraphCommit::from_revision(r))
        });
        page = (revisions, graph);
    }
    assert_eq!((page.0.len(), page.1.len()), (COMMITS, COMMITS));
    assert!(highlight.highlights()[COMMITS - 1].is_relative);
    let used = usize::try_from(ALLOCATOR.live_bytes() - before).unwrap() / COMMITS;
    println!("{used} bytes per commit");
    assert!(used <= BYTES_PER_COMMIT, "{used} bytes per commit");
}

// What a session keeps besides the history has a limit with a name, and the limit is no larger than agreed.
#[test]
fn every_session_cache_has_a_named_limit() {
    let limits = [
        (
            "open `git log` queries",
            gx_feature_revisions::MAX_OPEN_QUERIES,
            3,
        ),
        (
            "repositories whose commit graph was looked at",
            gx_feature_revisions::MAX_TRACKED_GRAPH_STATES,
            200,
        ),
        ("finished operations", gx_feature_operations::FINISHED_KEPT, 50),
        ("command log entries", gx_feature_command_log::MAX_ENTRIES, 1_000),
        (
            "command log output, characters",
            gx_feature_command_log::MAX_STORED_OUTPUT_CHARS,
            1_000_000,
        ),
        (
            "file in the viewer, bytes",
            gx_feature_files::SIZE_LIMIT_BYTES,
            8 << 20,
        ),
        ("diff lines", gx_diff_model::MAX_RENDERED_DIFF_LINES, 5_000),
        ("blame lines", gx_screens::blame_dialog::MAX_RENDERED_LINES, 5_000),
        (
            "search result lines",
            gx_screens::grep_dialog::MAX_RENDERED_LINES,
            5_000,
        ),
    ];
    for (what, limit, agreed) in limits {
        assert!((1..=agreed).contains(&limit), "{what}: {limit}, agreed: {agreed}");
    }
}
