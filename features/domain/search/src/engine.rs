//! The search index and the hybrid search over it (ADR 0019). Ported: $SRC packages/core/src/services/search-service.ts.
//!
//! One query runs up to three retrievers over an in-memory index of the repository's recent commits and fuses their
//! rankings: `exact` (a typed SHA prefix or a ref name), `lexical` (BM25 over subject, message and author, with prefix
//! expansion) and `semantic` (cosine similarity of embeddings, opt-in per request). The index is built lazily on the
//! first search and kept fresh incrementally: a history change only reads the commits it added.
//!
//! The engine never runs git itself: it asks a [`History`] (the real one runs `git rev-list` / `git log`; tests can
//! count what was asked), so every rule here is testable without a process.
//!
//! DEVIATIONS (for review): (1) synchronous: it runs on a job thread and polls a cancel callback between batches, there
//! is no event loop to yield to (`SEARCH_YIELD_EVERY` only paces the cancel check); (2) the embedding provider is the
//! built-in offline one (`HashingEmbeddingProvider`), no provider trait until a second provider exists; (3) the
//! "newer search started" rule of `$SRC` (`latestSignal`) is the kernel's keyed job, the engine only reports a cancel.

use std::collections::{HashMap, HashSet};

use gx_git_model::{
    try_parse_object_id, GitRef, GitRevision, RefKind, SearchHit, SearchIndexStatus, SearchNotice,
    SearchNoticeKind, SearchRequest, SearchResponse, SearchScope, SearchSignal, SearchSnippet,
};
use gx_search::{
    contains_literal, cut_snippet, embedding_text_of, fuse_signals_default, highlight_ranges, needles_of,
    parse_search_query, remove_stop_words, term_frequencies, to_search_doc, tokenize, Bm25Index, FusedItem,
    FusionInput, HashingEmbeddingProvider, LiteralOptions, ParsedQuery, RankedCandidate, SearchDoc,
    VectorIndex, WeightedTerm, SEARCH_BATCH_SIZE, SEARCH_CANDIDATE_LIMIT, SEARCH_COMPACT_HOLE_RATIO,
    SEARCH_DEFAULT_RESULTS, SEARCH_EXACT_WEIGHT, SEARCH_INCREMENTAL_CHUNK, SEARCH_INCREMENTAL_MAX_MISSING,
    SEARCH_INDEX_WINDOW, SEARCH_MAX_RESULTS, SEARCH_SHA_MAX_MATCHES, SEARCH_SHA_MIN_LENGTH,
    SEARCH_SHA_SHORT_MIN_LENGTH,
};

/// Weight of a prefix expansion relative to the word as typed: `ret` -> `retry` counts, but less than `ret` itself.
const PREFIX_TERM_WEIGHT: f64 = 0.4;

/// Why a search or an index refresh stopped before an answer.
#[derive(Debug, PartialEq, Eq)]
pub enum Stop {
    /// A newer search took over (or the app is closing): no answer is wanted.
    Cancelled,
    /// Git could not be read.
    Failed(String),
}

/// What the engine needs from the repository.
pub trait History {
    /// Commit ids of the scope (`--all` or `HEAD`), newest first, at most `max`, optionally limited to `paths`.
    /// An unborn branch or an empty repository is "no commits", not an error.
    fn live_ids(&self, all_branches: bool, max: usize, paths: &[String]) -> Result<Vec<String>, String>;
    /// The newest `max` commits of the scope, in batches; `sink` returns `false` to stop (cancelled).
    fn read_window(
        &self,
        all_branches: bool,
        max: usize,
        sink: &mut dyn FnMut(Vec<GitRevision>) -> bool,
    ) -> Result<(), String>;
    /// Exactly these commits (`--no-walk`), not their ancestors.
    fn read_ids(&self, ids: &[String], sink: &mut dyn FnMut(Vec<GitRevision>) -> bool) -> Result<(), String>;
    /// Every branch, remote branch and tag.
    fn refs(&self) -> Result<Vec<GitRef>, String>;
}

/// The index of one scope: documents, their BM25 postings and (once asked for) their vectors.
struct ScopeIndex {
    /// ordinal -> document; `None` where a commit left the history. Ordinals are not reused until compaction.
    docs: Vec<Option<SearchDoc>>,
    ordinal_by_id: HashMap<String, u32>,
    bm25: Bm25Index,
    vectors: Option<VectorIndex>,
    vector_model_id: Option<String>,
    /// The `generation` this index reflects.
    built_generation: u64,
    /// The history is longer than the window.
    is_truncated: bool,
}

impl ScopeIndex {
    fn new() -> Self {
        Self {
            docs: Vec::new(),
            ordinal_by_id: HashMap::new(),
            bm25: Bm25Index::new(),
            vectors: None,
            vector_model_id: None,
            built_generation: u64::MAX,
            is_truncated: false,
        }
    }

    fn doc(&self, ordinal: u32) -> Option<&SearchDoc> {
        self.docs.get(ordinal as usize).and_then(Option::as_ref)
    }

    fn id_of(&self, ordinal: u32) -> String {
        self.doc(ordinal)
            .map(|d| d.id.as_str().to_owned())
            .unwrap_or_default()
    }

    /// Adds each commit the index does not hold yet.
    fn add_batch(&mut self, batch: &[GitRevision]) {
        for revision in batch {
            // 1. A commit reachable twice (two refs) is one document.
            if self.ordinal_by_id.contains_key(revision.object_id.as_str()) {
                continue;
            }
            // 2. The artificial working-tree rows are not commits.
            let Some(doc) = to_search_doc(revision) else {
                continue;
            };
            let ordinal = u32::try_from(self.docs.len()).unwrap_or(u32::MAX);
            self.ordinal_by_id.insert(doc.id.as_str().to_owned(), ordinal);
            self.bm25.add(ordinal, &term_frequencies(&doc));
            self.docs.push(Some(doc));
        }
    }

    fn remove_doc(&mut self, id: &str, ordinal: u32) {
        if let Some(slot) = self.docs.get_mut(ordinal as usize) {
            *slot = None;
        }
        self.ordinal_by_id.remove(id);
        self.bm25.remove(ordinal);
        if let Some(vectors) = self.vectors.as_mut() {
            vectors.remove(ordinal);
        }
    }

    /// More than a quarter of the ordinals are holes.
    fn should_compact(&self) -> bool {
        let holes = self.docs.len() - self.ordinal_by_id.len();
        !self.docs.is_empty() && holes as f64 / self.docs.len() as f64 > SEARCH_COMPACT_HOLE_RATIO
    }

    /// A new index holding only the live documents, renumbered from 0 (BM25 rebuilt from the documents' own text, no
    /// git read; vectors moved). Results cannot change: BM25 statistics depend only on live documents.
    fn compact(self) -> Self {
        let mut compacted = Self::new();
        compacted.vector_model_id = self.vector_model_id.clone();
        compacted.vectors = self.vectors.as_ref().map(|v| VectorIndex::new(v.dimensions()));
        for (old, slot) in self.docs.iter().enumerate() {
            let Some(doc) = slot else { continue };
            let ordinal = u32::try_from(compacted.docs.len()).unwrap_or(u32::MAX);
            compacted
                .ordinal_by_id
                .insert(doc.id.as_str().to_owned(), ordinal);
            compacted.bm25.add(ordinal, &term_frequencies(doc));
            if let (Some(vector), Some(target)) = (
                self.vectors
                    .as_ref()
                    .and_then(|v| v.get(u32::try_from(old).unwrap_or(u32::MAX))),
                compacted.vectors.as_mut(),
            ) {
                // A vector of another size cannot exist here (same provider), so a failed set only drops it.
                let _ = target.set(ordinal, vector.to_vec());
            }
            compacted.docs.push(Some(doc.clone()));
        }
        compacted
    }
}

/// Everything one repository session knows about searching.
pub struct SearchEngine {
    window: usize,
    indexes: [Option<ScopeIndex>; 2],
    /// Bumped on every history/refs change; an index built at an older generation is refreshed before use.
    generation: u64,
    refs_cache: Option<(u64, Vec<GitRef>)>,
    seen_changes: u64,
    seen_releases: u64,
}

fn slot(scope: SearchScope) -> usize {
    match scope {
        SearchScope::CurrentBranch => 0,
        SearchScope::AllBranches => 1,
    }
}

impl Default for SearchEngine {
    fn default() -> Self {
        Self::new(SEARCH_INDEX_WINDOW as usize)
    }
}

impl SearchEngine {
    /// An engine indexing at most `window` commits per scope (tests use a tiny window).
    pub fn new(window: usize) -> Self {
        Self {
            window,
            indexes: [None, None],
            generation: 0,
            refs_cache: None,
            seen_changes: 0,
            seen_releases: 0,
        }
    }

    /// Commits or refs may have changed: the next search refreshes the index. Working-tree, index and config changes
    /// never change the commit list, so the caller does not call this for them.
    pub fn note_history_change(&mut self) {
        self.generation += 1;
        self.refs_cache = None;
    }

    /// Drops the index and the cached refs but stays usable: the next search builds again, lazily (a tab in the
    /// background gives its memory back).
    pub fn release_index(&mut self) {
        self.indexes = [None, None];
        self.refs_cache = None;
        self.generation += 1;
    }

    /// Applies what happened while no search ran: history changes and index releases (two monotonic counters the
    /// caller owns; the engine remembers how far it has applied them).
    pub fn sync(&mut self, changes: u64, releases: u64) {
        if releases > self.seen_releases {
            self.seen_releases = releases;
            self.release_index();
        }
        if changes > self.seen_changes {
            self.seen_changes = changes;
            self.note_history_change();
        }
    }

    /// How many commits the index of `scope` holds (diagnostics, tests).
    pub fn indexed(&self, scope: SearchScope) -> usize {
        self.indexes[slot(scope)]
            .as_ref()
            .map_or(0, |i| i.ordinal_by_id.len())
    }

    /// The number of ordinals (live + holes) of `scope`'s index (tests of compaction).
    pub fn ordinals(&self, scope: SearchScope) -> usize {
        self.indexes[slot(scope)].as_ref().map_or(0, |i| i.docs.len())
    }

    fn status_of(&self, scope: SearchScope) -> SearchIndexStatus {
        let window_limit = u32::try_from(self.window).unwrap_or(u32::MAX);
        let Some(index) = self.indexes[slot(scope)].as_ref() else {
            return SearchIndexStatus {
                indexed_commits: 0,
                window_limit,
                is_window_truncated: false,
                semantic_model_id: None,
                semantic_coverage: 0.0,
            };
        };
        let indexed = index.ordinal_by_id.len();
        let coverage = match (&index.vectors, indexed) {
            (Some(vectors), n) if n > 0 => (vectors.size() as f64 / n as f64).min(1.0),
            _ => 0.0,
        };
        SearchIndexStatus {
            indexed_commits: u32::try_from(indexed).unwrap_or(u32::MAX),
            window_limit,
            is_window_truncated: index.is_truncated,
            semantic_model_id: index.vector_model_id.clone(),
            semantic_coverage: coverage,
        }
    }

    /// Searches the commits of `request.scope`.
    pub fn search(
        &mut self,
        request: &SearchRequest,
        history: &dyn History,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<SearchResponse, Stop> {
        // 1. Parse the text and clamp the page size to the named limits.
        let parsed = parse_search_query(&request.query);
        let mut notices: Vec<SearchNotice> = parsed.notices.clone();
        let limit = request
            .limit
            .unwrap_or(SEARCH_DEFAULT_RESULTS)
            .clamp(1, SEARCH_MAX_RESULTS) as usize;
        let options = LiteralOptions {
            match_case: request.match_case,
            whole_word: request.whole_word,
        };
        let scope = request.scope;
        // 2. Nothing to look for and nothing to filter by: answer without touching git or the index.
        if parsed.has_no_text && !parsed.has_filters {
            return Ok(SearchResponse {
                hits: Vec::new(),
                pool_size: 0,
                status: self.status_of(scope),
                notices,
            });
        }
        // 3. The index of this scope, refreshed when the repository changed since it was built.
        self.ensure_index(scope, history, cancelled)?;
        // 4. Semantic vectors exist only once semantic search is first used (opt-in), then stay current.
        let mut semantic_failed = false;
        if request.semantic {
            semantic_failed = self.ensure_vectors(scope, cancelled)?.is_err();
        }
        // 5. The filter every signal applies before ranking: the path operator is git's answer.
        let path_ids = if parsed.filters.paths.is_empty() {
            None
        } else {
            let ids = history
                .live_ids(
                    scope == SearchScope::AllBranches,
                    self.window,
                    &parsed.filters.paths,
                )
                .map_err(Stop::Failed)?;
            Some(
                ids.into_iter()
                    .filter(|id| try_parse_object_id(id).is_some())
                    .collect::<HashSet<_>>(),
            )
        };
        if cancelled() {
            return Err(Stop::Cancelled);
        }
        let window_limit = self.window;
        let generation = self.generation;
        let Some(index) = self.indexes[slot(scope)].as_ref() else {
            return Err(Stop::Failed("the index vanished".into()));
        };
        let accepts = |ordinal: u32| accepts_doc(index, &parsed, path_ids.as_ref(), options, ordinal);
        // 6. A query of only operators lists the newest commits that pass them; there is no ranking to fuse.
        if parsed.has_no_text {
            let (hits, total) = list_filtered(index, &accepts, limit);
            let status = self.status_of(scope);
            return Ok(SearchResponse {
                hits,
                pool_size: u32::try_from(total).unwrap_or(u32::MAX),
                status,
                notices: with_window_notice(index, notices),
            });
        }
        // 7. The signals, each over the same accepted set and the same fixed candidate pool.
        let tie_break = |ordinal: u32| index.id_of(ordinal);
        let mut inputs: Vec<FusionInput> = Vec::new();
        let exact = exact_candidates(
            index,
            &parsed,
            &accepts,
            history,
            &mut self.refs_cache,
            generation,
        )?;
        if !exact.is_empty() {
            inputs.push(FusionInput {
                signal: SearchSignal::Exact,
                weight: SEARCH_EXACT_WEIGHT,
                ranked: exact,
            });
        }
        let lexical = lexical_candidates(index, &parsed, request, options, &accepts, &tie_break);
        if !lexical.is_empty() {
            inputs.push(FusionInput {
                signal: SearchSignal::Lexical,
                weight: 1.0,
                ranked: lexical,
            });
        }
        if request.semantic {
            let semantic = if semantic_failed {
                Vec::new()
            } else {
                semantic_candidates(index, &parsed, &accepts, &tie_break)
            };
            if semantic_failed {
                notices.push(SearchNotice {
                    kind: SearchNoticeKind::SemanticUnavailable,
                    detail: None,
                });
            }
            if !semantic.is_empty() {
                inputs.push(FusionInput {
                    signal: SearchSignal::Semantic,
                    weight: 1.0,
                    ranked: semantic,
                });
            }
        }
        if cancelled() {
            return Err(Stop::Cancelled);
        }
        // 8. Fuse by rank (a union, ties by id) and turn the top of the list into hits.
        let fused = fuse_signals_default(&inputs);
        let needles = highlight_needles(&parsed);
        let hits: Vec<SearchHit> = fused
            .iter()
            .take(limit)
            .filter_map(|item| to_hit(index, item, &needles, options))
            .collect();
        let _ = window_limit;
        let status = self.status_of(scope);
        Ok(SearchResponse {
            hits,
            pool_size: u32::try_from(fused.len()).unwrap_or(u32::MAX),
            status,
            notices: with_window_notice(index, notices),
        })
    }

    /// The scope's index, built or refreshed first when missing or older than the last repository change.
    fn ensure_index(
        &mut self,
        scope: SearchScope,
        history: &dyn History,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), Stop> {
        let fresh = self.indexes[slot(scope)]
            .as_ref()
            .is_some_and(|i| i.built_generation == self.generation);
        if fresh {
            return Ok(());
        }
        self.refresh(scope, history, cancelled)
    }

    /// Brings the scope's index up to date with the repository.
    fn refresh(
        &mut self,
        scope: SearchScope,
        history: &dyn History,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), Stop> {
        // 1. Generation first: a change that lands while we read must leave the index marked stale.
        let generation = self.generation;
        let all = scope == SearchScope::AllBranches;
        let mut previous = self.indexes[slot(scope)].take();
        // 2. The ids the index must hold now: one cheap `rev-list`, one commit past the window to detect truncation.
        let live = history.live_ids(all, self.window + 1, &[]).map_err(Stop::Failed);
        let live: Vec<String> = match live {
            Ok(ids) => ids
                .into_iter()
                .filter(|id| try_parse_object_id(id).is_some())
                .collect(),
            Err(stop) => {
                self.indexes[slot(scope)] = previous;
                return Err(stop);
            }
        };
        let is_truncated = live.len() > self.window;
        let live_ids: Vec<String> = live.into_iter().take(self.window).collect();
        let live_set: HashSet<&str> = live_ids.iter().map(String::as_str).collect();
        // 3. Few new commits: read just those. First build, or a big change (a pull): stream the whole window afresh.
        let missing: Vec<String> = match &previous {
            None => live_ids.clone(),
            Some(p) => live_ids
                .iter()
                .filter(|id| !p.ordinal_by_id.contains_key(id.as_str()))
                .cloned()
                .collect(),
        };
        let mut sink_stopped = false;
        // A fresh build starts a new index; an incremental one extends the previous index in place.
        let is_fresh_build =
            !live_ids.is_empty() && (previous.is_none() || missing.len() > SEARCH_INCREMENTAL_MAX_MISSING);
        let mut index;
        if live_ids.is_empty() {
            // Nothing to read: an unborn branch or an empty repository. Step 4 clears whatever an earlier build held.
            index = previous.take().unwrap_or_else(ScopeIndex::new);
        } else if previous.is_none() || missing.len() > SEARCH_INCREMENTAL_MAX_MISSING {
            index = ScopeIndex::new();
            let mut feed = |batch: Vec<GitRevision>| {
                index.add_batch(&batch);
                let go = !cancelled();
                sink_stopped |= !go;
                go
            };
            let result = history.read_window(all, self.window, &mut feed);
            if let Err(error) = result {
                self.indexes[slot(scope)] = previous;
                return Err(Stop::Failed(error));
            }
        } else {
            index = previous.take().unwrap_or_else(ScopeIndex::new);
            for chunk in missing.chunks(SEARCH_INCREMENTAL_CHUNK) {
                let mut feed = |batch: Vec<GitRevision>| {
                    index.add_batch(&batch);
                    let go = !cancelled();
                    sink_stopped |= !go;
                    go
                };
                if let Err(error) = history.read_ids(chunk, &mut feed) {
                    self.indexes[slot(scope)] = Some(index);
                    return Err(Stop::Failed(error));
                }
                if sink_stopped {
                    break;
                }
            }
        }
        // 4. A cancelled fresh build is dropped (the old index, if any, stays); a cancelled extension keeps what it
        //    added but stays stale (older generation), so the next search finishes the job.
        if sink_stopped {
            self.indexes[slot(scope)] = if is_fresh_build { previous } else { Some(index) };
            return Err(Stop::Cancelled);
        }
        // 5. Commits that left the history (a rebase, a deleted branch) leave the index too.
        let gone: Vec<(String, u32)> = index
            .ordinal_by_id
            .iter()
            .filter(|(id, _)| !live_set.contains(id.as_str()))
            .map(|(id, ordinal)| (id.clone(), *ordinal))
            .collect();
        for (id, ordinal) in gone {
            index.remove_doc(&id, ordinal);
        }
        // 6. Many holes (a long session with rebases): renumber the live documents.
        if index.should_compact() {
            index = index.compact();
        }
        index.is_truncated = is_truncated;
        index.built_generation = generation;
        self.indexes[slot(scope)] = Some(index);
        Ok(())
    }

    /// Embeds every indexed commit that has no vector yet, `SEARCH_BATCH_SIZE` at a time. The inner result is
    /// "the provider failed" (the search goes on without the semantic signal).
    fn ensure_vectors(
        &mut self,
        scope: SearchScope,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Result<(), ()>, Stop> {
        let provider = HashingEmbeddingProvider;
        let Some(index) = self.indexes[slot(scope)].as_mut() else {
            return Ok(Err(()));
        };
        // 1. Vectors of another model (or dimension) are meaningless next to this provider's query vector.
        if index.vectors.is_none() || index.vector_model_id.as_deref() != Some(HashingEmbeddingProvider::ID) {
            index.vectors = Some(VectorIndex::new(HashingEmbeddingProvider::DIMENSIONS));
            index.vector_model_id = Some(HashingEmbeddingProvider::ID.to_owned());
        }
        let pending: Vec<u32> = (0..index.docs.len())
            .filter_map(|o| u32::try_from(o).ok())
            .filter(|o| index.doc(*o).is_some() && !index.vectors.as_ref().is_some_and(|v| v.has(*o)))
            .collect();
        for ordinals in pending.chunks(SEARCH_BATCH_SIZE) {
            if cancelled() {
                return Err(Stop::Cancelled);
            }
            let texts: Vec<&str> = ordinals
                .iter()
                .map(|o| index.doc(*o).map_or("", embedding_text_of))
                .collect();
            let embedded = provider.embed(&texts);
            // A provider that returns fewer vectors than texts would misalign every later commit.
            if embedded.len() != ordinals.len() {
                return Ok(Err(()));
            }
            for (ordinal, vector) in ordinals.iter().zip(embedded) {
                if let Some(vectors) = index.vectors.as_mut() {
                    if vectors.set(*ordinal, vector).is_err() {
                        return Ok(Err(()));
                    }
                }
            }
        }
        Ok(Ok(()))
    }
}

/// Case-insensitive substring match of `value` against a person's name or e-mail.
fn matches_person(name: Option<&str>, email: Option<&str>, value: &str) -> bool {
    let needle = value.to_lowercase();
    name.unwrap_or("").to_lowercase().contains(&needle)
        || email.unwrap_or("").to_lowercase().contains(&needle)
}

/// The predicate "may this document appear at all": the operators, the quoted phrases and the exclusions.
fn accepts_doc(
    index: &ScopeIndex,
    parsed: &ParsedQuery,
    path_ids: Option<&HashSet<String>>,
    options: LiteralOptions,
    ordinal: u32,
) -> bool {
    let Some(doc) = index.doc(ordinal) else {
        return false;
    };
    let filters = &parsed.filters;
    // Path operator: git's answer.
    if path_ids.is_some_and(|ids| !ids.contains(doc.id.as_str())) {
        return false;
    }
    // Date operators bound the author time.
    if filters.since_unix.is_some_and(|since| doc.unix_time < since) {
        return false;
    }
    if filters.until_unix.is_some_and(|until| doc.unix_time > until) {
        return false;
    }
    // Person operators: every value must match name or e-mail, ignoring case.
    if !filters
        .authors
        .iter()
        .all(|v| matches_person(doc.author.as_deref(), doc.author_email.as_deref(), v))
    {
        return false;
    }
    if !filters
        .committers
        .iter()
        .all(|v| matches_person(doc.committer.as_deref(), doc.committer_email.as_deref(), v))
    {
        return false;
    }
    // A quoted phrase is required, literally, under the Match case / Whole word toggles.
    if !parsed
        .phrases
        .iter()
        .all(|p| contains_literal(&doc.haystack, p, options))
    {
        return false;
    }
    // An exclusion drops the commit from every signal, so the other one cannot bring it back.
    !parsed
        .exclusions
        .iter()
        .any(|e| contains_literal(&doc.haystack, e, options))
}

/// The newest accepted commits, for a query that has operators but no words.
fn list_filtered(index: &ScopeIndex, accepts: &dyn Fn(u32) -> bool, limit: usize) -> (Vec<SearchHit>, usize) {
    let mut accepted: Vec<&SearchDoc> = (0..index.docs.len())
        .filter_map(|o| u32::try_from(o).ok())
        .filter(|o| accepts(*o))
        .filter_map(|o| index.doc(o))
        .collect();
    // Newest first; the id keeps the order stable among commits made in the same second.
    accepted.sort_by(|a, b| {
        b.unix_time
            .cmp(&a.unix_time)
            .then_with(|| a.id.as_str().cmp(b.id.as_str()))
    });
    let hits = accepted
        .iter()
        .take(limit)
        .map(|doc| SearchHit {
            object_id: doc.id.clone(),
            subject: doc.subject.clone(),
            author: doc.author.clone(),
            unix_time: doc.unix_time,
            score: 0.0,
            matched_by: Vec::new(),
            signals: Default::default(),
            subject_ranges: Vec::new(),
            snippet: None,
        })
        .collect();
    (hits, accepted.len())
}

/// A typed SHA prefix or ref name, resolved to the commits it names (a deterministic hit, not a ranking).
fn exact_candidates(
    index: &ScopeIndex,
    parsed: &ParsedQuery,
    accepts: &dyn Fn(u32) -> bool,
    history: &dyn History,
    refs_cache: &mut Option<(u64, Vec<GitRef>)>,
    generation: u64,
) -> Result<Vec<RankedCandidate>, Stop> {
    let mut found: HashSet<String> = HashSet::new();
    let is_only_word = parsed.words.len() == 1 && parsed.phrases.is_empty();
    for word in &parsed.words {
        // 1. A hex word is a SHA prefix: 7+ characters always, 4-6 only when it is the whole query.
        let lower = word.to_lowercase();
        let is_hex = !lower.is_empty() && lower.chars().all(|c| c.is_ascii_hexdigit());
        let minimum = if is_only_word {
            SEARCH_SHA_SHORT_MIN_LENGTH
        } else {
            SEARCH_SHA_MIN_LENGTH
        };
        if is_hex && lower.len() >= minimum && lower.len() <= 64 {
            let matches: Vec<(&String, &u32)> = index
                .ordinal_by_id
                .iter()
                .filter(|(id, _)| id.starts_with(&lower))
                .collect();
            // Too many commits share the prefix: it is a word that happens to be hex, not a lookup.
            if matches.len() <= SEARCH_SHA_MAX_MATCHES {
                for (id, ordinal) in matches {
                    if accepts(*ordinal) {
                        found.insert(id.clone());
                    }
                }
            }
        }
        // 2. A ref name is looked up as typed: git ref names are case-sensitive.
        if let Some(target) = resolve_ref(history, refs_cache, generation, word) {
            if index.ordinal_by_id.get(&target).is_some_and(|o| accepts(*o)) {
                found.insert(target);
            }
        }
    }
    // By id, not by locale: the same order on every machine and every run.
    let mut ids: Vec<String> = found.into_iter().collect();
    ids.sort();
    Ok(ids
        .into_iter()
        .map(|id| RankedCandidate { id, score: 1.0 })
        .collect())
}

/// The commit a branch, remote branch or tag called `name` points to (a tag's peeled commit), or `None`.
fn resolve_ref(
    history: &dyn History,
    cache: &mut Option<(u64, Vec<GitRef>)>,
    generation: u64,
    name: &str,
) -> Option<String> {
    // Refs are cached until the next repository change: this runs for every word of every keystroke.
    if cache.as_ref().is_none_or(|(g, _)| *g != generation) {
        // Ref names only feed the exact signal; failing to list them must not fail the search itself.
        *cache = Some((generation, history.refs().unwrap_or_default()));
    }
    let refs = &cache.as_ref()?.1;
    let mut target: Option<String> = None;
    for r in refs {
        if r.name != name || !matches!(r.kind, RefKind::Head | RefKind::Remote | RefKind::Tag) {
            continue;
        }
        // An annotated tag lists its tag object and, as a second entry, the commit it points at: prefer the commit.
        if target.is_none() || r.is_dereference {
            target = Some(r.object_id.as_str().to_owned());
        }
    }
    target
}

/// BM25 over the query's words (OR), with prefix expansion, then the literal check the toggles ask for.
fn lexical_candidates(
    index: &ScopeIndex,
    parsed: &ParsedQuery,
    request: &SearchRequest,
    options: LiteralOptions,
    accepts: &dyn Fn(u32) -> bool,
    tie_break: &dyn Fn(u32) -> String,
) -> Vec<RankedCandidate> {
    let terms = lexical_terms(index, parsed, request.whole_word);
    if terms.is_empty() {
        return Vec::new();
    }
    // Match case / Whole word turn "shares an index term" into "contains the word as typed".
    let needs_literal = options.match_case || options.whole_word;
    // Function words ("the", "after") are not looked for: every commit would "match" them.
    let mut needles: Vec<String> = remove_stop_words(&parsed.words)
        .iter()
        .flat_map(|w| needles_of(w))
        .collect();
    needles.extend(parsed.phrases.iter().cloned());
    let accepted = |ordinal: u32| {
        if !accepts(ordinal) {
            return false;
        }
        !needs_literal
            || index.doc(ordinal).is_some_and(|doc| {
                needles
                    .iter()
                    .any(|n| contains_literal(&doc.haystack, n, options))
            })
    };
    index
        .bm25
        .search(&terms, SEARCH_CANDIDATE_LIMIT, &accepted, tie_break)
        .into_iter()
        .filter_map(|hit| {
            index.doc(hit.ordinal).map(|d| RankedCandidate {
                id: d.id.as_str().to_owned(),
                score: hit.score,
            })
        })
        .collect()
}

/// The weighted index terms of the query: each word's terms, plus (unless "whole word") what a prefix may expand to.
fn lexical_terms(index: &ScopeIndex, parsed: &ParsedQuery, whole_word: bool) -> Vec<WeightedTerm> {
    let mut weights: Vec<(String, f64)> = Vec::new();
    let mut put = |term: String, weight: f64| match weights.iter_mut().find(|(t, _)| *t == term) {
        Some((_, w)) => *w = w.max(weight),
        None => weights.push((term, weight)),
    };
    let texts: Vec<String> = remove_stop_words(&parsed.words)
        .into_iter()
        .chain(parsed.phrases.iter().cloned())
        .collect();
    for text in texts {
        let tokens = tokenize(&text);
        for token in &tokens {
            put(token.clone(), 1.0);
        }
        // Only the word as typed is expanded: its identifier parts would pull in the whole vocabulary.
        if let (false, Some(typed)) = (whole_word, tokens.first()) {
            for expansion in index.bm25.expand_prefix(typed) {
                put(expansion, PREFIX_TERM_WEIGHT);
            }
        }
    }
    weights
        .into_iter()
        .map(|(term, weight)| WeightedTerm { term, weight })
        .collect()
}

/// Cosine similarity of the query's vector to the commits' vectors.
fn semantic_candidates(
    index: &ScopeIndex,
    parsed: &ParsedQuery,
    accepts: &dyn Fn(u32) -> bool,
    tie_break: &dyn Fn(u32) -> String,
) -> Vec<RankedCandidate> {
    let query_text = parsed
        .words
        .iter()
        .chain(parsed.phrases.iter())
        .cloned()
        .collect::<Vec<_>>()
        .join(" ");
    let Some(query) = HashingEmbeddingProvider
        .embed(&[query_text.as_str()])
        .into_iter()
        .next()
    else {
        return Vec::new();
    };
    let Some(vectors) = index.vectors.as_ref() else {
        return Vec::new();
    };
    vectors
        .nearest(
            &query,
            SEARCH_CANDIDATE_LIMIT,
            HashingEmbeddingProvider::MIN_SIMILARITY,
            accepts,
            tie_break,
        )
        .into_iter()
        .filter_map(|hit| {
            index.doc(hit.ordinal).map(|d| RankedCandidate {
                id: d.id.as_str().to_owned(),
                score: hit.score,
            })
        })
        .collect()
}

/// The strings highlighted in a result: the words (and their identifier parts) and the phrases, as typed.
fn highlight_needles(parsed: &ParsedQuery) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for n in remove_stop_words(&parsed.words)
        .iter()
        .flat_map(|w| needles_of(w))
        .chain(parsed.phrases.iter().cloned())
    {
        if !seen.contains(&n) {
            seen.push(n);
        }
    }
    seen
}

fn to_hit(
    index: &ScopeIndex,
    item: &FusedItem,
    needles: &[String],
    options: LiteralOptions,
) -> Option<SearchHit> {
    // The commit left the history between ranking and now.
    let doc = index.ordinal_by_id.get(&item.id).and_then(|o| index.doc(*o))?;
    let subject_ranges = highlight_ranges(&doc.subject, needles, options);
    // Signals ordered by what they added: the first one is "why this is here".
    let mut by_contribution: Vec<_> = item.signals.iter().collect();
    by_contribution.sort_by(|a, b| {
        b.1.contribution
            .partial_cmp(&a.1.contribution)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let matched_by = by_contribution.into_iter().map(|(signal, _)| *signal).collect();
    let snippet = if subject_ranges.is_empty() {
        body_snippet(doc, needles, options)
    } else {
        None
    };
    Some(SearchHit {
        object_id: doc.id.clone(),
        subject: doc.subject.clone(),
        author: doc.author.clone(),
        unix_time: doc.unix_time,
        score: item.score,
        matched_by,
        signals: item.signals.clone(),
        subject_ranges,
        snippet,
    })
}

/// The first body line holding a match, cut to a readable window; `None` when only the subject could match.
fn body_snippet(doc: &SearchDoc, needles: &[String], options: LiteralOptions) -> Option<SearchSnippet> {
    // Line 0 is the subject, already shown as the row's title.
    for line in doc.message.split('\n').skip(1) {
        // Ranges are computed on the trimmed line, so they index the text the snippet really holds.
        let trimmed = line.trim_start();
        let ranges = highlight_ranges(trimmed, needles, options);
        if !ranges.is_empty() {
            let cut = cut_snippet(trimmed, &ranges);
            return Some(SearchSnippet {
                text: cut.text,
                ranges: cut.ranges,
            });
        }
    }
    None
}

fn with_window_notice(index: &ScopeIndex, mut notices: Vec<SearchNotice>) -> Vec<SearchNotice> {
    if index.is_truncated {
        notices.push(SearchNotice {
            kind: SearchNoticeKind::WindowTruncated,
            detail: None,
        });
    }
    notices
}
