/**
 * Search requests arrive from a UI process across a trust boundary (Electron IPC, a VS Code webview
 * message), so a host never hands them to `SearchService` as received: this builds a well-formed
 * `SearchRequest` from whatever arrived, with every field coerced and bounded (ADR 0019, "Security").
 */
import type { SearchRequest, SearchResponse } from "../../domain/models/search.js";
import { SEARCH_DEFAULT_RESULTS, SEARCH_INDEX_WINDOW, SEARCH_MAX_QUERY_LENGTH, SEARCH_MAX_RESULTS } from "./limits.js";

/** `value` as a plain record, or an empty one when it is anything else (null, an array, a string…). */
function asRecord(value: unknown): Readonly<Record<string, unknown>> {
  if (typeof value === "object" && value !== null && !Array.isArray(value)) {
    return value as Readonly<Record<string, unknown>>;
  }
  return {};
}

/** A `SearchRequest` made from untrusted `input`: unknown fields are dropped and every value is coerced to its type and bounds. */
export function normalizeSearchRequest(input: unknown): SearchRequest {
  const raw = asRecord(input);
  const query = typeof raw["query"] === "string" ? raw["query"] : "";
  const limit = raw["limit"];
  // A number that is not finite (NaN, Infinity) or not a number at all falls back to the default page size
  const wanted = typeof limit === "number" && Number.isFinite(limit) ? Math.floor(limit) : SEARCH_DEFAULT_RESULTS;
  return {
    // One character past the limit stays, so the parser can still tell the text was cut and say so
    query: query.slice(0, SEARCH_MAX_QUERY_LENGTH + 1),
    scope: raw["scope"] === "all-branches" ? "all-branches" : "current-branch",
    matchCase: raw["matchCase"] === true,
    wholeWord: raw["wholeWord"] === true,
    semantic: raw["semantic"] === true,
    limit: Math.max(1, Math.min(SEARCH_MAX_RESULTS, wanted)),
  };
}

/** The answer for a search that produced nothing (the repository has no session, or a newer search took over). */
export function emptySearchResponse(windowLimit: number = SEARCH_INDEX_WINDOW): SearchResponse {
  return {
    hits: [],
    poolSize: 0,
    status: { indexedCommits: 0, windowLimit, isWindowTruncated: false, semanticModelId: undefined, semanticCoverage: 0 },
    notices: [],
  };
}
