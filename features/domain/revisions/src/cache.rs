//! What the revisions feature keeps between pages: the open `git log` of each query (with the rows read so far and its
//! graph layout), HEAD's commit, and the hand-over tables between the read job and the layout job.
//! Ported: `$SRC` `revision-service.ts` (`StreamedQuery`, `streamed`, `headCache`).
//!
//! It lives behind `Arc<Mutex<..>>` because a slice must be `Clone` (the kernel keeps a copy while a command runs) and
//! because jobs on other threads read from it. Nothing here is user-visible state: dropping it only costs a re-read.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use gx_git_engine::RevisionStream;
use gx_git_model::{preview_revision_body, GitExtError, GitRevision};
use gx_graph::{GraphCommit, GraphLayoutOptions, GraphRow, IncrementalGraphLayout};

/// How many queries keep their `git log` open at once: the grid's, plus a dialog's or two in between.
pub const MAX_OPEN_QUERIES: usize = 3;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // Plain data that stays consistent between statements: a panic in another thread must not take the tab down.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The rows read so far and their graph.
struct Rows {
    /// Shared with every page that shows them: a bigger page copies pointers, never commits.
    rows: Vec<Arc<GitRevision>>,
    layout: IncrementalGraphLayout,
    people: People,
}

/// The names and mail addresses of the rows read so far, each once.
#[derive(Default)]
struct People(HashSet<Arc<str>>);

impl People {
    /// Puts the texts that are there already in place of the revision's own copies.
    fn share(&mut self, revision: &mut GitRevision) {
        let texts = [
            &mut revision.author,
            &mut revision.author_email,
            &mut revision.committer,
            &mut revision.committer_email,
        ];
        for text in texts.into_iter().flatten() {
            match self.0.get(text) {
                Some(known) => *text = Arc::clone(known),
                None => drop(self.0.insert(Arc::clone(text))),
            }
        }
    }
}

/// One query's history read from a single open `git log`: the rows read so far, and the stream positioned right after
/// them, so a bigger page only reads the rows it adds (git never walks the history again for it).
pub struct Query {
    stream: Arc<dyn RevisionStream>,
    rows: Mutex<Rows>,
    /// A preview query keeps trimmed copies, so the full messages of everything scrolled past never stay in memory.
    preview: bool,
}

impl Query {
    fn new(stream: Box<dyn RevisionStream>, preview: bool) -> Self {
        Self {
            stream: Arc::from(stream),
            rows: Mutex::new(Rows {
                rows: Vec::new(),
                layout: IncrementalGraphLayout::default(),
                people: People::default(),
            }),
            preview,
        }
    }

    /// The first `count` rows of the history (fewer when it is shorter), reading only those not read yet.
    pub fn take(&self, count: usize) -> Result<Vec<Arc<GitRevision>>, GitExtError> {
        let mut state = lock(&self.rows);
        // Reads run one after another: each continues where the previous left the stream.
        while state.rows.len() < count && !self.stream.is_exhausted() {
            let batch = self.stream.read(count - state.rows.len())?;
            // Nothing more came: the history ended, or the stream was closed under us.
            if batch.is_empty() {
                break;
            }
            for mut revision in batch {
                state.people.share(&mut revision);
                state.rows.push(Arc::new(if self.preview {
                    preview_revision_body(&revision)
                } else {
                    revision
                }));
            }
        }
        Ok(state.rows.iter().take(count).cloned().collect())
    }

    /// Lays out `revisions` (a prefix of this query's rows); only the rows a page adds are laid out again.
    pub fn layout(&self, revisions: &[Arc<GitRevision>], head: Option<&str>) -> Vec<Arc<GraphRow>> {
        lock(&self.rows).layout.grow(
            revisions.len(),
            |index| GraphCommit::from_revision(&revisions[index]),
            &GraphLayoutOptions {
                priority_id: head.map(str::to_owned),
            },
        )
    }

    /// True once the whole history was read.
    pub fn is_exhausted(&self) -> bool {
        self.stream.is_exhausted()
    }
}

impl Drop for Query {
    fn drop(&mut self) {
        // A dropped query (evicted, invalidated, or its session closed) must not leave a `git log` running.
        self.stream.close();
    }
}

/// What the read job hands to the layout job.
pub struct Pending {
    pub revisions: Vec<Arc<GitRevision>>,
    pub head: Option<String>,
    pub query: Arc<Query>,
}

/// What the layout job hands back.
pub struct Done {
    pub revisions: Vec<Arc<GitRevision>>,
    pub graph: Vec<Arc<GraphRow>>,
    pub head: Option<String>,
}

#[derive(Default)]
struct Inner {
    /// Open queries by key, least recently used first.
    queries: Vec<(String, Arc<Query>)>,
    pending: HashMap<u64, Pending>,
    done: HashMap<u64, Done>,
}

/// The shared cache of one repository session.
#[derive(Clone, Default)]
pub struct RevisionCache {
    inner: Arc<Mutex<Inner>>,
    /// HEAD's commit, resolved once per change instead of once per page. `Some(None)` is an unborn branch.
    head: Arc<Mutex<Option<Option<String>>>>,
}

impl RevisionCache {
    /// The open query `key`, opening it with `open` when there is none. The most recently used goes last; beyond
    /// [`MAX_OPEN_QUERIES`] the least recently used query's git is stopped.
    pub fn query(
        &self,
        key: &str,
        preview: bool,
        open: impl FnOnce() -> Result<Box<dyn RevisionStream>, GitExtError>,
    ) -> Result<Arc<Query>, GitExtError> {
        let mut inner = lock(&self.inner);
        // 1. Already open: it becomes the most recently used.
        if let Some(position) = inner.queries.iter().position(|(k, _)| k == key) {
            let entry = inner.queries.remove(position);
            let query = Arc::clone(&entry.1);
            inner.queries.push(entry);
            return Ok(query);
        }
        // 2. Open a new one (a failed git leaves nothing to continue from).
        let query = Arc::new(Query::new(open()?, preview));
        inner.queries.push((key.to_owned(), Arc::clone(&query)));
        // 3. Beyond the limit the least recently used is dropped, which stops its git.
        while inner.queries.len() > MAX_OPEN_QUERIES {
            inner.queries.remove(0);
        }
        Ok(query)
    }

    /// True while `query` is still the registered one for `key` (a repository event drops it).
    pub fn is_registered(&self, key: &str, query: &Arc<Query>) -> bool {
        lock(&self.inner)
            .queries
            .iter()
            .any(|(k, q)| k == key && Arc::ptr_eq(q, query))
    }

    /// Forgets one query (its git is stopped when the last holder lets go).
    pub fn drop_query(&self, key: &str) {
        lock(&self.inner).queries.retain(|(k, _)| k != key);
    }

    /// Stops every open `git log` and forgets the rows read, and HEAD.
    pub fn close_all(&self) {
        lock(&self.inner).queries.clear();
        *lock(&self.head) = None;
    }

    /// Stops every open `git log` but keeps what is known about HEAD (a parked tab released its streams only).
    pub fn close_streams(&self) {
        lock(&self.inner).queries.clear();
    }

    /// How many `git log` processes are open.
    pub fn open_queries(&self) -> usize {
        lock(&self.inner).queries.len()
    }

    /// HEAD's commit: from the cache, or `resolve` once. A failed resolution is not remembered. Callers that start
    /// together share one resolution (the second waits on the lock and reads the first's answer).
    pub fn head(
        &self,
        resolve: impl FnOnce() -> Result<Option<String>, GitExtError>,
    ) -> Result<Option<String>, GitExtError> {
        let mut head = lock(&self.head);
        if let Some(known) = head.as_ref() {
            return Ok(known.clone());
        }
        let resolved = resolve()?;
        *head = Some(resolved.clone());
        Ok(resolved)
    }

    /// Forgets HEAD (a history change may have moved it).
    pub fn forget_head(&self) {
        *lock(&self.head) = None;
    }

    /// Parks rows for the layout job.
    pub fn put_pending(&self, seq: u64, pending: Pending) {
        lock(&self.inner).pending.insert(seq, pending);
    }

    /// Takes what the read job parked.
    pub fn take_pending(&self, seq: u64) -> Option<Pending> {
        lock(&self.inner).pending.remove(&seq)
    }

    /// Parks a finished layout for the completion command.
    pub fn put_done(&self, seq: u64, done: Done) {
        lock(&self.inner).done.insert(seq, done);
    }

    /// Takes what the layout job parked.
    pub fn take_done(&self, seq: u64) -> Option<Done> {
        lock(&self.inner).done.remove(&seq)
    }

    /// Forgets hand-overs of requests older than `seq` (they were superseded and will never be taken).
    pub fn forget_older_than(&self, seq: u64) {
        let mut inner = lock(&self.inner);
        inner.pending.retain(|k, _| *k >= seq);
        inner.done.retain(|k, _| *k >= seq);
    }
}

#[cfg(test)]
mod tests {
    // Why: unit tests may unwrap; a failure should abort the test with the error shown.
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// A stream that counts how many times it was closed (dropping a query must close it).
    struct Fake {
        closed: Arc<AtomicUsize>,
    }
    impl RevisionStream for Fake {
        fn read(&self, _count: usize) -> Result<Vec<GitRevision>, GitExtError> {
            Ok(Vec::new())
        }
        fn is_exhausted(&self) -> bool {
            false
        }
        fn close(&self) {
            self.closed.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn open(closed: &Arc<AtomicUsize>) -> Result<Box<dyn RevisionStream>, GitExtError> {
        Ok(Box::new(Fake {
            closed: Arc::clone(closed),
        }))
    }

    #[test]
    fn a_query_that_is_dropped_closes_its_stream() {
        let (cache, closed) = (RevisionCache::default(), Arc::new(AtomicUsize::new(0)));
        cache.query("a", false, || open(&closed)).unwrap();
        assert_eq!(closed.load(Ordering::SeqCst), 0);
        cache.drop_query("a");
        assert_eq!(closed.load(Ordering::SeqCst), 1);
        assert_eq!(cache.open_queries(), 0);
    }

    #[test]
    fn the_same_key_is_opened_once() {
        let (cache, closed) = (RevisionCache::default(), Arc::new(AtomicUsize::new(0)));
        let first = cache.query("a", false, || open(&closed)).unwrap();
        let second = cache.query("a", false, || panic!("must not open twice")).unwrap();
        assert!(Arc::ptr_eq(&first, &second));
        assert!(cache.is_registered("a", &first));
        assert!(!cache.is_registered("b", &first));
    }

    #[test]
    fn beyond_the_limit_the_least_recently_used_query_is_closed() {
        let (cache, closed) = (RevisionCache::default(), Arc::new(AtomicUsize::new(0)));
        for key in ["a", "b", "c"] {
            cache.query(key, false, || open(&closed)).unwrap();
        }
        // "a" is used again, so "b" is now the oldest.
        cache.query("a", false, || panic!("open")).unwrap();
        let d = cache.query("d", false, || open(&closed)).unwrap();
        assert_eq!(closed.load(Ordering::SeqCst), 1);
        assert_eq!(cache.open_queries(), MAX_OPEN_QUERIES);
        // "b" went: it opens again; "a" stayed.
        cache.query("a", false, || panic!("open")).unwrap();
        let reopened = Arc::new(AtomicUsize::new(0));
        cache.query("b", false, || open(&reopened)).unwrap();
        assert!(cache.is_registered("d", &d));
    }

    #[test]
    fn a_failed_open_leaves_nothing_behind() {
        let cache = RevisionCache::default();
        let failed = cache.query("a", false, || Err(GitExtError::Validation("boom".into())));
        assert!(failed.is_err());
        assert_eq!(cache.open_queries(), 0);
    }

    #[test]
    fn close_all_stops_every_stream_and_forgets_head_but_close_streams_keeps_it() {
        let (cache, closed) = (RevisionCache::default(), Arc::new(AtomicUsize::new(0)));
        cache.query("a", false, || open(&closed)).unwrap();
        cache.query("b", false, || open(&closed)).unwrap();
        cache.head(|| Ok(Some("h".into()))).unwrap();
        cache.close_streams();
        assert_eq!(closed.load(Ordering::SeqCst), 2);
        assert_eq!(cache.head(|| panic!("cached")).unwrap().as_deref(), Some("h"));
        cache.query("a", false, || open(&closed)).unwrap();
        cache.close_all();
        assert_eq!(closed.load(Ordering::SeqCst), 3);
        assert_eq!(cache.head(|| Ok(Some("g".into()))).unwrap().as_deref(), Some("g"));
    }

    #[test]
    fn head_is_resolved_once_and_an_unborn_branch_is_remembered_too() {
        let cache = RevisionCache::default();
        assert_eq!(cache.head(|| Ok(None)).unwrap(), None);
        // `Some(None)` is a known answer: no second resolution.
        assert_eq!(cache.head(|| panic!("cached")).unwrap(), None);
        cache.forget_head();
        assert_eq!(cache.head(|| Ok(Some("x".into()))).unwrap().as_deref(), Some("x"));
    }

    #[test]
    fn a_failed_head_resolution_is_not_remembered() {
        let cache = RevisionCache::default();
        assert!(cache
            .head(|| Err(GitExtError::Validation("boom".into())))
            .is_err());
        assert_eq!(
            cache.head(|| Ok(Some("ok".into()))).unwrap().as_deref(),
            Some("ok")
        );
    }

    #[test]
    fn a_clone_of_the_cache_shares_its_queries() {
        let (cache, closed) = (RevisionCache::default(), Arc::new(AtomicUsize::new(0)));
        let copy = cache.clone();
        cache.query("a", false, || open(&closed)).unwrap();
        assert_eq!(copy.open_queries(), 1);
    }

    fn pending(closed: &Arc<AtomicUsize>) -> Pending {
        Pending {
            revisions: Vec::new(),
            head: None,
            query: Arc::new(Query::new(open(closed).unwrap(), false)),
        }
    }

    fn done() -> Done {
        Done {
            revisions: Vec::new(),
            graph: Vec::new(),
            head: None,
        }
    }

    #[test]
    fn hand_over_entries_older_than_the_newest_request_are_forgotten() {
        let (cache, closed) = (RevisionCache::default(), Arc::new(AtomicUsize::new(0)));
        cache.put_pending(1, pending(&closed));
        cache.put_pending(2, pending(&closed));
        cache.put_done(1, done());
        cache.put_done(2, done());
        cache.forget_older_than(2);
        assert!(cache.take_pending(1).is_none());
        assert!(cache.take_done(1).is_none());
        assert!(cache.take_pending(2).is_some());
        assert!(cache.take_done(2).is_some());
        // Taking removes: a result is never applied twice.
        assert!(cache.take_pending(2).is_none());
    }
}
