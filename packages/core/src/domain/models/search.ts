/**
 * Hybrid commit search models (ADR 0019): the request a UI sends, the hits it gets back, and the data
 * that explains why each hit ranked where it did. Plain data only, so it crosses IPC / webview
 * messaging unchanged.
 */
import type { ObjectId } from "../primitives.js";

/** One retriever of the hybrid pipeline: a deterministic id/ref hit, BM25 keywords, or embedding similarity. */
export type SearchSignal = "exact" | "lexical" | "semantic";

/** Which history is searched: what `HEAD` reaches, or every branch, tag and remote-tracking ref. */
export type SearchScope = "current-branch" | "all-branches";

/** What a UI asks for; every flag has a fixed meaning in `SearchService` (see ADR 0019). */
export interface SearchRequest {
  /** Raw query text, with the operators `author:` `committer:` `path:` `since:` `until:`, `"phrases"` and `-exclusions`. */
  readonly query: string;
  readonly scope: SearchScope;
  /** A keyword only counts as a literal match when its letter case is identical (the "Aa" toggle). */
  readonly matchCase: boolean;
  /** A keyword only counts as a literal match as a whole word, never inside a longer word (the "ab" toggle). */
  readonly wholeWord: boolean;
  /** Also rank commits by meaning (embedding similarity), not only by shared words. */
  readonly semantic: boolean;
  /** How many hits to return; clamped to `SEARCH_MAX_RESULTS`. */
  readonly limit?: number;
}

/** A span of text, as UTF-16 offsets (`end` exclusive): what a UI wraps in a highlight element. */
export interface TextRange {
  readonly start: number;
  readonly end: number;
}

/** A line of the message that matched, cut to a readable window, with the matches inside it. */
export interface SearchSnippet {
  readonly text: string;
  readonly ranges: readonly TextRange[];
}

/** How one signal saw a hit: its place in that signal's own ranking, its raw score and what it added to the fused score. */
export interface SearchSignalDetail {
  /** 1-based position among the candidates of this signal. */
  readonly rank: number;
  /** Raw retriever score: BM25 for `lexical`, cosine similarity for `semantic`, `1` for `exact`. */
  readonly score: number;
  /** The reciprocal-rank-fusion share this signal gave the hit: `weight / (k + rank)`. */
  readonly contribution: number;
}

/** One commit found by a search. */
export interface SearchHit {
  readonly objectId: ObjectId;
  readonly subject: string;
  readonly author: string | undefined;
  /** Author time, Unix seconds. */
  readonly unixTime: number;
  /** The fused score; `0` for a filter-only query, which has no ranking signal. */
  readonly score: number;
  /** The signals that found the commit, best contributor first; empty for a filter-only query. */
  readonly matchedBy: readonly SearchSignal[];
  /** Per-signal rank, score and contribution (the "explain" data). */
  readonly signals: Readonly<Partial<Record<SearchSignal, SearchSignalDetail>>>;
  /** Where the query's words sit in `subject`. */
  readonly subjectRanges: readonly TextRange[];
  /** The best matching message line when the subject itself holds no match. */
  readonly snippet: SearchSnippet | undefined;
}

/** Something about the query the UI should tell the user instead of silently ignoring. */
export type SearchNoticeKind =
  /** The text was longer than the limit and was cut. */
  | "query-truncated"
  /** More words than the limit; the first ones are used. */
  | "terms-dropped"
  /** Only `-exclusions` were given: there is nothing to look for, so nothing is returned. */
  | "exclusions-only"
  /** A `since:` / `until:` value is not a date (`YYYY-MM-DD`) and was ignored. */
  | "invalid-date"
  /** A `path:` value points outside the repository and was ignored. */
  | "invalid-path"
  /** Semantic search was asked for, but there is no embedding provider or it failed. */
  | "semantic-unavailable"
  /** The repository has more commits than the index window; the oldest are not searched. */
  | "window-truncated";

export interface SearchNotice {
  readonly kind: SearchNoticeKind;
  /** The offending operator or value, when there is one (never repository content). */
  readonly detail?: string;
}

/** What the index covers right now; shown in the UI so a missing result can be explained. */
export interface SearchIndexStatus {
  readonly indexedCommits: number;
  /** The most commits one scope indexes (`SEARCH_INDEX_WINDOW`). */
  readonly windowLimit: number;
  /** The history is longer than the window: its oldest commits are not searchable. */
  readonly isWindowTruncated: boolean;
  /** Id of the embedding model whose vectors exist, or `undefined` when none were computed yet. */
  readonly semanticModelId: string | undefined;
  /** Share of the indexed commits that have a vector, `0`..`1`. */
  readonly semanticCoverage: number;
}

export interface SearchResponse {
  readonly hits: readonly SearchHit[];
  /** Distinct commits any signal proposed (before `limit` cut the list). */
  readonly poolSize: number;
  readonly status: SearchIndexStatus;
  readonly notices: readonly SearchNotice[];
}
