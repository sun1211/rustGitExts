/**
 * The decisions behind the Smart Search panel, apart from its rendering (convention §8.3): how a hit's
 * highlight ranges become text segments, what the badges and the status line say, and how the keyboard
 * moves through the results. Pure, over the shared contract's types (the webview does not import core).
 * The desktop app has the same helpers over core's types (`browse/search/search-panel.view-logic.ts`);
 * both are unit-tested against the same cases.
 */
import type { RevisionFilterModel, SearchNoticeModel, SearchRangeModel, SearchRequestModel, SearchResponseModel, SearchScopeName, SearchSignalDetailModel, SearchSignalName } from "../../../shared/service-contract.js";

/** A piece of a result's text: highlighted when it is part of a match. */
export interface HighlightSegment {
  readonly text: string;
  readonly isMatch: boolean;
}

/**
 * `text` cut into alternating plain and matched segments along `ranges`. Ranges come from the host, so they
 * are clamped to the text, and out-of-order, touching or overlapping ones are merged rather than trusted.
 */
export function splitHighlight(text: string, ranges: readonly SearchRangeModel[]): readonly HighlightSegment[] {
  // 1. Clamp to the text, drop empty ranges, and order them by position
  const clamped = ranges
    .map((range) => ({ start: Math.max(0, Math.min(text.length, range.start)), end: Math.max(0, Math.min(text.length, range.end)) }))
    .filter((range) => range.end > range.start)
    .sort((a, b) => a.start - b.start);
  // 2. Merge ranges that overlap or touch, so one highlight never splits into two neighbours
  const merged: SearchRangeModel[] = [];
  for (const range of clamped) {
    const last = merged[merged.length - 1];
    if (last !== undefined && range.start <= last.end) {
      merged[merged.length - 1] = { start: last.start, end: Math.max(last.end, range.end) };
    } else {
      merged.push(range);
    }
  }
  // 3. Walk the merged ranges, emitting the plain text before each one and then the match itself
  const segments: HighlightSegment[] = [];
  let cursor = 0;
  for (const range of merged) {
    if (range.start > cursor) {
      segments.push({ text: text.slice(cursor, range.start), isMatch: false });
    }
    segments.push({ text: text.slice(range.start, range.end), isMatch: true });
    cursor = range.end;
  }
  if (cursor < text.length) {
    segments.push({ text: text.slice(cursor), isMatch: false });
  }
  return segments;
}

/** The badge text of a signal: what the user would call it. */
export function getSignalLabel(signal: SearchSignalName): string {
  switch (signal) {
    case "exact":
      return "exact";
    case "lexical":
      return "keyword";
    case "semantic":
      return "semantic";
  }
}

/** The tooltip that explains one signal's part in a hit: where it ranked it and what it added to the score. */
export function getSignalTitle(signal: SearchSignalName, detail: SearchSignalDetailModel | undefined): string {
  const label = getSignalLabel(signal);
  if (detail === undefined) {
    return label;
  }
  const score = signal === "exact" ? "" : `, ${signal === "semantic" ? "similarity" : "score"} ${detail.score.toFixed(2)}`;
  return `${label}: rank ${detail.rank}${score}, adds ${detail.contribution.toFixed(4)}`;
}

/** The first 8 characters of a commit id. */
export function getShortId(objectId: string): string {
  return objectId.slice(0, 8);
}

/** A commit's author date as a short local date (`2026-01-31`), or an empty string when it is unset. */
export function formatHitDate(unixTime: number): string {
  if (!Number.isFinite(unixTime) || unixTime <= 0) {
    return "";
  }
  const date = new Date(unixTime * 1000);
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${date.getFullYear()}-${month}-${day}`;
}

/** A notice as a sentence for the status area. */
export function describeNotice(notice: SearchNoticeModel): string {
  switch (notice.kind) {
    case "query-truncated":
      return "The query was too long and was cut.";
    case "terms-dropped":
      return "Too many words: only the first ones are used.";
    case "exclusions-only":
      return "Add a word to search for: only exclusions were given.";
    case "invalid-date":
      return `Not a date (use YYYY-MM-DD): ${notice.detail ?? ""}`.trim();
    case "invalid-path":
      return `Path ignored (it must stay inside the repository): ${notice.detail ?? ""}`.trim();
    case "semantic-unavailable":
      return "Semantic search is unavailable; showing keyword results only.";
    case "window-truncated":
      return "Only the newest commits are searched.";
  }
}

/** The status line under the box: how many results, what was searched, how much semantic coverage there is. */
export function describeStatus(response: SearchResponseModel): string {
  const count = response.hits.length;
  const results = count === 1 ? "1 result" : `${count} results`;
  const shown = response.poolSize > count ? ` (of ${response.poolSize})` : "";
  const indexed = `${response.status.indexedCommits.toLocaleString("en-US")} commits searched`;
  // Coverage matters only while it is partial: 100% (or never asked for) is not worth a word
  const coverage = response.status.semanticModelId !== undefined && response.status.semanticCoverage < 1 ? `, semantic ${Math.round(response.status.semanticCoverage * 100)}%` : "";
  return `${results}${shown} · ${indexed}${coverage}`;
}

/** The result row the keyboard lands on after moving `delta` rows from `current`, staying inside `count` rows. */
export function moveActiveIndex(current: number, delta: number, count: number): number {
  if (count <= 0) {
    return 0;
  }
  return Math.max(0, Math.min(count - 1, current + delta));
}

/** `true` when the field is in smart mode and has something to look for: the results are listed and the grid is left alone. */
export function isSmartSearchActive(filter: Pick<RevisionFilterModel, "smart" | "text">): boolean {
  return filter.smart && filter.text.trim().length > 0;
}

/**
 * The history Smart Search reads: every branch only while the grid shows every branch. With the current or a
 * named selection the grid holds other commits than "all branches" would find, so a hit could not be revealed.
 */
export function getSmartSearchScope(scope: RevisionFilterModel["scope"]): SearchScopeName {
  if (scope === "all") {
    return "all-branches";
  }
  return "current-branch";
}

/**
 * The request for a field in smart mode: the toggles beside the field, and meaning-based ranking on (that is what
 * "smart" adds). Match case and Whole word ask for literal precision, which a match by meaning cannot give (it
 * would keep listing "Retry…" for a case-sensitive "retry"), so while either is on the search is literal only.
 */
export function buildSmartSearchRequest(filter: Pick<RevisionFilterModel, "text" | "scope" | "matchCase" | "wholeWord">): SearchRequestModel {
  return {
    query: filter.text,
    scope: getSmartSearchScope(filter.scope),
    matchCase: filter.matchCase,
    wholeWord: filter.wholeWord,
    semantic: !filter.matchCase && !filter.wholeWord,
  };
}

/**
 * What the error banner says when the history could not be read. With Regex on and something typed, the usual
 * cause is an expression git cannot compile (an open bracket, say), so the banner says what to check and keeps
 * git's own line as detail; otherwise the message is shown as it is.
 */
export function describeHistoryError(message: string | undefined, filter: Pick<RevisionFilterModel, "regex" | "smart" | "text">): string | undefined {
  // Nothing failed: no banner
  if (message === undefined) {
    return undefined;
  }
  // Regex on and a text that is filtering: the expression is the thing to check
  if (filter.regex && !filter.smart && filter.text.trim().length > 0) {
    return `That regular expression cannot be used. Check it, or turn Regex off. (${message})`;
  }
  return message;
}
