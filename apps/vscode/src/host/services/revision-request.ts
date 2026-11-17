/**
 * The grid's filter (`RevisionRequest`, from the webview) as core's `RevisionFilter`: the same mapping as the
 * desktop's `toRevisionFilter` (apps/desktop/src/renderer/browse/browse-window.tsx), so both apps read the same
 * history for the same inputs. Pure, so the table test can compare it field by field.
 *
 * Everything here comes from the webview, which is not trusted: a branch filter becomes revision arguments of
 * `git log`, so a word that git would read as an option (`--output=…`) is refused, and a path filter must stay
 * inside the repository.
 */
import { buildTextPattern, type RevisionFilter } from "@gitext/core/features";
import { isSafeRelativePath, type RevisionRequest } from "../../shared/service-contract.js";

/** Thrown for filter input that must not reach git; the grid shows the message. */
export class InvalidFilterError extends Error {
  override readonly name = "InvalidFilterError";
}

/** Branch filter words as revision arguments: names or expressions (`main`, `a..b`), never an option. */
export function parseBranchFilter(text: string): readonly string[] {
  const words = text
    .trim()
    .split(/\s+/)
    .filter((word) => word.length > 0);
  for (const word of words) {
    // A leading dash would make git read the word as an option of `git log`
    if (word.startsWith("-")) {
      throw new InvalidFilterError(`"${word}" is not a branch name.`);
    }
  }
  return words;
}

/** `YYYY-MM-DD` as a `Date` (start of that day, local time); anything else is refused. */
function parseDay(text: string | undefined, field: string): Date | undefined {
  if (text === undefined || text.trim().length === 0) {
    return undefined;
  }
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(text.trim());
  const date =
    match === null ? undefined : new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
  if (date === undefined || Number.isNaN(date.getTime())) {
    throw new InvalidFilterError(`${field} must be a date like 2026-01-31.`);
  }
  return date;
}

function nonEmpty(text: string | undefined): string | undefined {
  const trimmed = text?.trim() ?? "";
  return trimmed.length > 0 ? trimmed : undefined;
}

/** The revisions `git log` walks: the reflog, the filtered branches, or (empty) HEAD / `--all`. */
function revisionArgs(request: RevisionRequest): readonly string[] {
  if (request.reflog) {
    return ["--walk-reflogs"];
  }
  if (request.scope === "filtered") {
    return parseBranchFilter(request.branchFilter);
  }
  return [];
}

/** The field's text as a filter: nothing in smart mode (the text then searches, it does not narrow the grid). */
function filterText(request: RevisionRequest): string {
  // `=== true`: the request comes from the webview, so a flag is only on when it really is the boolean `true`
  if (request.smart === true) {
    return "";
  }
  return request.text.trim();
}

export function toRevisionFilter(request: RevisionRequest): RevisionFilter {
  const text = filterText(request);
  const matchCase = request.matchCase === true;
  // The Match case / Whole word / Regex toggles, as the pattern and the two global flags git needs for them
  const pattern = buildTextPattern(text, { matchCase, wholeWord: request.wholeWord === true, regex: request.regex === true });
  const path = request.pathFilter.trim();
  // The path is passed after `--`, but it still must not point outside the repository
  if (path.length > 0 && !isSafeRelativePath(path)) {
    throw new InvalidFilterError(`"${path}" is not a path inside the repository.`);
  }
  const advanced = request.advanced;
  const revisions = revisionArgs(request);
  const since = parseDay(advanced.since, "Since");
  const until = parseDay(advanced.until, "Until");
  const author = nonEmpty(advanced.author);
  const committer = nonEmpty(advanced.committer);
  const message = nonEmpty(advanced.message);
  const diff = nonEmpty(advanced.diff);
  // The advanced limit narrows the history itself; the page size only says how much of it is read now
  const limit = advanced.limit !== undefined && advanced.limit > 0 ? Math.floor(advanced.limit) : undefined;
  return {
    ...(revisions.length > 0 ? { revisions } : {}),
    // "All branches" means nothing while the reflog is shown (desktop: `branches === "all" && !showReflog`)
    allBranches: request.scope === "all" && !request.reflog,
    firstParentOnly: request.firstParentOnly,
    maxCount: limit === undefined ? request.maxCount : Math.min(limit, request.maxCount),
    // The grid shows subjects and a hover preview; the full message is read for the selected commit only
    previewBodies: true,
    ...(path.length > 0 ? { paths: [path] } : {}),
    // The toolbar text matches one field at a time, as the desktop's "Filter by"
    // The flags are global to the walk, so the advanced filter's own patterns (applied below, and winning over the
    // field) are read under them too: case-insensitive and extended, like the original app's `--regexp-ignore-case`
    ...(pattern.length > 0 ? { extendedRegexp: true, ignoreCase: !matchCase } : {}),
    ...(pattern.length > 0 && request.textKind === "message" ? { messagePattern: pattern } : {}),
    ...(pattern.length > 0 && request.textKind === "author" ? { author: pattern } : {}),
    ...(pattern.length > 0 && request.textKind === "committer" ? { committer: pattern } : {}),
    ...(pattern.length > 0 && request.textKind === "diff" ? { diffContainsPattern: pattern } : {}),
    // The advanced filter is applied on top (desktop: `...filter.advanced` last, so it wins over the text)
    ...(since === undefined ? {} : { since }),
    ...(until === undefined ? {} : { until }),
    ...(author === undefined ? {} : { author }),
    ...(committer === undefined ? {} : { committer }),
    ...(message === undefined ? {} : { messagePattern: message }),
    ...(diff === undefined ? {} : { diffContainsPattern: diff }),
    ...(advanced.hideMerges === true ? { showMerges: false } : {}),
  };
}

/**
 * The same history for `git rev-list` (core `revisions.locate`): unlike `git log`, rev-list prints its usage and
 * fails without a starting revision, so HEAD (what `git log` walks by default) is named explicitly.
 * Core gap: `revListIds` should add it itself (plan 03 may not edit core).
 */
export function toLocateFilter(request: RevisionRequest): RevisionFilter {
  const filter = toRevisionFilter(request);
  if (filter.allBranches === true || (filter.revisions?.length ?? 0) > 0) {
    return filter;
  }
  return { ...filter, revisions: ["HEAD"] };
}

/** The advanced limit, when set: the history has no more rows than this, however far the grid pages. */
export function historyLimit(request: RevisionRequest): number | undefined {
  const limit = request.advanced.limit;
  return limit !== undefined && limit > 0 ? Math.floor(limit) : undefined;
}
