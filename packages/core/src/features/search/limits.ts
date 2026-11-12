/**
 * Named limits of the search pipeline (convention §11.6): a repository is unbounded input, so every
 * number that bounds memory, work or output has a name here and a test.
 */

/** The most commits one scope indexes: the newest ones. 20k keeps the index near 20 MB and its build under a second. */
export const SEARCH_INDEX_WINDOW = 20_000;

/** Candidates each signal proposes before fusion. Fixed per query, so one query always yields one pool. */
export const SEARCH_CANDIDATE_LIMIT = 200;

/** The most hits one search returns. */
export const SEARCH_MAX_RESULTS = 200;

/** Hits returned when the request names no `limit`. */
export const SEARCH_DEFAULT_RESULTS = 50;

/** Longest query text taken into account; the rest is cut (pghybrid: unbounded OR-terms hit stack limits). */
export const SEARCH_MAX_QUERY_LENGTH = 500;

/** Most words (after splitting identifiers) one query searches for. */
export const SEARCH_MAX_QUERY_TERMS = 32;

/** Most characters of a commit message that are indexed: a pasted log or patch must not bloat the index. */
export const SEARCH_DOC_TEXT_MAX_CHARS = 4_000;

/** Commits read, indexed and embedded per batch: one batch is a bounded slice of work between two `await`s. */
export const SEARCH_BATCH_SIZE = 500;

/** Most vocabulary words one prefix (`ret` → `retry`, `retries`) expands into. */
export const SEARCH_PREFIX_EXPANSION_LIMIT = 40;

/** A prefix shorter than this is not expanded: `the` would pull in `theme`, `them`, `there`… (noise for natural-language queries). */
export const SEARCH_PREFIX_MIN_LENGTH = 4;

/** Reciprocal-rank-fusion constant from Cormack, Clarke and Buettcher (2009). */
export const SEARCH_RRF_K = 60;

/** More new commits than this since the last build: reading them one by one costs more than a fresh streamed read. */
export const SEARCH_INCREMENTAL_MAX_MISSING = 1_500;

/** Commit ids per `git log --no-walk` call of an incremental update (keeps the argv short on every OS). */
export const SEARCH_INCREMENTAL_CHUNK = 200;

/** Longest line of a result snippet, in characters. */
export const SEARCH_SNIPPET_MAX_CHARS = 160;

/** Fusion weight of the exact signal: a typed SHA or ref name must beat any keyword/semantic ordering. */
export const SEARCH_EXACT_WEIGHT = 4;

/** Shortest SHA prefix that always counts as an exact lookup (git abbreviates to 7). */
export const SEARCH_SHA_MIN_LENGTH = 7;

/** A shorter hex word (4–6) is an exact lookup only when it is the whole query, so "cafe" in a sentence stays a word. */
export const SEARCH_SHA_SHORT_MIN_LENGTH = 4;

/** At most this many commits answer one SHA prefix; more means the prefix is ambiguous and it is ignored. */
export const SEARCH_SHA_MAX_MATCHES = 5;

/**
 * The share of an index's ordinals that may be holes (commits that left the history: a rebase, a deleted branch) before
 * the index is rebuilt from its live documents. Ordinals are never reused, so without this a session open for weeks, with
 * many rebases, grows the document array and the BM25 postings without bound.
 */
export const SEARCH_COMPACT_HOLE_RATIO = 0.25;

/**
 * Documents indexed (or embedded, or renumbered) between two yields to the event loop. The index is built on the
 * Electron main thread, which also routes input: one uninterrupted pass over 20,000 commits would hold it for the whole
 * build, so the work is cut into slices this size.
 */
export const SEARCH_YIELD_EVERY = 100;
