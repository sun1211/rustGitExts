//! Named limits of the search pipeline (convention §11.6): a repository is unbounded input, so every number that
//! bounds memory, work or output has a name here and a test. Ported: $SRC `features/search/limits.ts`.

/// The most commits one scope indexes: the newest ones.
pub const SEARCH_INDEX_WINDOW: u32 = 20_000;
/// Candidates each signal proposes before fusion.
pub const SEARCH_CANDIDATE_LIMIT: usize = 200;
/// The most hits one search returns.
pub const SEARCH_MAX_RESULTS: u32 = 200;
/// Hits returned when the request names no `limit`.
pub const SEARCH_DEFAULT_RESULTS: u32 = 50;
/// Longest query text taken into account (UTF-16 units); the rest is cut.
pub const SEARCH_MAX_QUERY_LENGTH: usize = 500;
/// Most words (after splitting identifiers) one query searches for.
pub const SEARCH_MAX_QUERY_TERMS: usize = 32;
/// Most characters (UTF-16 units) of a commit message that are indexed.
pub const SEARCH_DOC_TEXT_MAX_CHARS: usize = 4_000;
/// Commits read, indexed and embedded per batch.
pub const SEARCH_BATCH_SIZE: usize = 500;
/// Most vocabulary words one prefix expands into.
pub const SEARCH_PREFIX_EXPANSION_LIMIT: usize = 40;
/// A prefix shorter than this is not expanded.
pub const SEARCH_PREFIX_MIN_LENGTH: usize = 4;
/// Reciprocal-rank-fusion constant from Cormack, Clarke and Buettcher (2009).
pub const SEARCH_RRF_K: f64 = 60.0;
/// More new commits than this since the last build: a fresh streamed read is cheaper.
pub const SEARCH_INCREMENTAL_MAX_MISSING: usize = 1_500;
/// Commit ids per `git log --no-walk` call of an incremental update.
pub const SEARCH_INCREMENTAL_CHUNK: usize = 200;
/// Longest line of a result snippet, in UTF-16 units.
pub const SEARCH_SNIPPET_MAX_CHARS: usize = 160;
/// Fusion weight of the exact signal.
pub const SEARCH_EXACT_WEIGHT: f64 = 4.0;
/// Shortest SHA prefix that always counts as an exact lookup.
pub const SEARCH_SHA_MIN_LENGTH: usize = 7;
/// A shorter hex word (4-6) is an exact lookup only when it is the whole query.
pub const SEARCH_SHA_SHORT_MIN_LENGTH: usize = 4;
/// At most this many commits answer one SHA prefix; more means the prefix is ambiguous and it is ignored.
pub const SEARCH_SHA_MAX_MATCHES: usize = 5;
/// The share of an index's ordinals that may be holes before the index is rebuilt from its live documents.
pub const SEARCH_COMPACT_HOLE_RATIO: f64 = 0.25;
/// Documents indexed (or embedded, or renumbered) between two yields.
pub const SEARCH_YIELD_EVERY: usize = 100;
