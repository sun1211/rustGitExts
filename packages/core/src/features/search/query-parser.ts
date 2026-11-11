/**
 * Parses what a user typed into the search box (ADR 0019):
 *
 *     retry logic author:ana path:src/net "exponential backoff" -wip since:2026-01-01
 *
 * Words and quoted phrases are what is looked for, `-word` / `-"a phrase"` are exclusions, and
 * `field:value` operators narrow the history. Text that merely contains a colon (`fix: crash`) is
 * ordinary text: only the known fields, written without a space after the colon, are operators.
 */
import { SEARCH_MAX_QUERY_LENGTH, SEARCH_MAX_QUERY_TERMS } from "./limits.js";
import type { SearchNotice } from "../../domain/models/search.js";

/** The narrowing operators of the query language. */
export interface ParsedFilters {
  /** Every value must match the author's name or e-mail (case-insensitive substring). */
  readonly authors: readonly string[];
  readonly committers: readonly string[];
  /** Repository-relative paths; git itself decides which commits touch them. */
  readonly paths: readonly string[];
  /** Author time lower bound (inclusive), Unix seconds. */
  readonly sinceUnix: number | undefined;
  /** Author time upper bound (inclusive, through the end of that day), Unix seconds. */
  readonly untilUnix: number | undefined;
}

export interface ParsedQuery {
  /** Single words to look for, as typed (letter case kept for the "match case" check). */
  readonly words: readonly string[];
  /** Quoted phrases; each one must appear literally in a result. */
  readonly phrases: readonly string[];
  /** `-word`s and `-"phrase"`s: a result containing one is dropped by every signal. */
  readonly exclusions: readonly string[];
  readonly filters: ParsedFilters;
  readonly notices: readonly SearchNotice[];
  /** `true` when the text part (words and phrases) is empty and only operators / exclusions were given. */
  readonly hasNoText: boolean;
  /** `true` when at least one narrowing operator was given. */
  readonly hasFilters: boolean;
}

const FILTER_KEYS = new Set(["author", "committer", "path", "since", "until", "after", "before"]);

/** One whitespace-separated unit of the query, with whether it was quoted. */
interface Chunk {
  readonly text: string;
  readonly isQuoted: boolean;
  readonly isNegated: boolean;
  /** The operator name when the chunk was `key:value` (value in `text`). */
  readonly key: string | undefined;
}

/** Cuts the raw text into chunks, honouring double quotes (`"a b"`, `-"a b"`, `author:"Ana Maria"`). */
function splitChunks(raw: string): Chunk[] {
  const chunks: Chunk[] = [];
  let index = 0;
  while (index < raw.length) {
    // Skip the whitespace between chunks
    if (/\s/.test(raw.charAt(index))) {
      index += 1;
      continue;
    }
    // 1. A leading `-` negates the chunk, but only when something follows it
    let isNegated = false;
    if (raw.charAt(index) === "-" && index + 1 < raw.length && !/\s/.test(raw.charAt(index + 1))) {
      isNegated = true;
      index += 1;
    }
    // 2. `key:` directly followed by a value makes an operator when `key` is a known field
    let key: string | undefined;
    const keyMatch = /^([a-z]+):(?=\S)/i.exec(raw.slice(index));
    const candidate = keyMatch?.[1]?.toLowerCase();
    if (keyMatch !== null && candidate !== undefined && FILTER_KEYS.has(candidate) && !isNegated) {
      key = candidate;
      index += keyMatch[0].length;
    }
    // 3. The value is a quoted run (up to the closing quote, or the end) or a run of non-space characters
    if (raw.charAt(index) === '"') {
      const close = raw.indexOf('"', index + 1);
      const end = close === -1 ? raw.length : close;
      chunks.push({ text: raw.slice(index + 1, end), isQuoted: true, isNegated, key });
      index = close === -1 ? raw.length : close + 1;
      continue;
    }
    let end = index;
    while (end < raw.length && !/\s/.test(raw.charAt(end))) {
      end += 1;
    }
    chunks.push({ text: raw.slice(index, end), isQuoted: false, isNegated, key });
    index = end;
  }
  return chunks;
}

/** `YYYY-MM-DD` as local midnight Unix seconds, or `undefined` for anything else (including `2026-02-31`). */
function parseDayStart(text: string): number | undefined {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(text);
  if (match === null) {
    return undefined;
  }
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const date = new Date(year, month - 1, day);
  // `new Date(2026, 1, 31)` rolls over to March: a date that does not round-trip is not a date
  if (date.getFullYear() !== year || date.getMonth() !== month - 1 || date.getDate() !== day) {
    return undefined;
  }
  return Math.floor(date.getTime() / 1000);
}

/** A `path:` value that stays inside the repository (no `..` segment, not absolute). */
function isRepositoryRelativePath(path: string): boolean {
  if (path.startsWith("/") || path.startsWith("\\") || /^[a-z]:/i.test(path)) {
    return false;
  }
  return !path.split(/[\\/]+/).includes("..");
}

const SECONDS_PER_DAY = 86_400;

/** Turns the raw query into words, phrases, exclusions and filters, with a notice for every part that had to be dropped. */
export function parseSearchQuery(raw: string): ParsedQuery {
  const notices: SearchNotice[] = [];
  // 1. Bound the input before any work is done on it
  let text = raw;
  if (text.length > SEARCH_MAX_QUERY_LENGTH) {
    text = text.slice(0, SEARCH_MAX_QUERY_LENGTH);
    notices.push({ kind: "query-truncated" });
  }

  const words: string[] = [];
  const phrases: string[] = [];
  const exclusions: string[] = [];
  const authors: string[] = [];
  const committers: string[] = [];
  const paths: string[] = [];
  let sinceUnix: number | undefined;
  let untilUnix: number | undefined;
  let hasFilters = false;

  // 2. Sort every chunk into its bucket
  for (const chunk of splitChunks(text)) {
    const value = chunk.text.trim();
    if (value.length === 0) {
      continue;
    }
    if (chunk.key !== undefined) {
      const key = chunk.key;
      if (key === "author") {
        authors.push(value);
        hasFilters = true;
      } else if (key === "committer") {
        committers.push(value);
        hasFilters = true;
      } else if (key === "path") {
        // A path that escapes the repository is dropped rather than handed to git
        if (isRepositoryRelativePath(value)) {
          paths.push(value);
          hasFilters = true;
        } else {
          notices.push({ kind: "invalid-path", detail: value });
        }
      } else {
        // since/after and until/before: a day, inclusive on both ends
        const start = parseDayStart(value);
        if (start === undefined) {
          notices.push({ kind: "invalid-date", detail: `${key}:${value}` });
        } else if (key === "since" || key === "after") {
          sinceUnix = start;
          hasFilters = true;
        } else {
          // "until:2026-01-31" includes the 31st, so the bound is the last second of that day
          untilUnix = start + SECONDS_PER_DAY - 1;
          hasFilters = true;
        }
      }
      continue;
    }
    if (chunk.isNegated) {
      exclusions.push(value);
    } else if (chunk.isQuoted) {
      phrases.push(value);
    } else {
      words.push(value);
    }
  }

  // 3. Cap how many words are searched for: the words and phrases share one budget
  const budget = SEARCH_MAX_QUERY_TERMS;
  if (words.length + phrases.length > budget) {
    const keptPhrases = phrases.slice(0, budget);
    const keptWords = words.slice(0, Math.max(0, budget - keptPhrases.length));
    words.length = 0;
    words.push(...keptWords);
    phrases.length = 0;
    phrases.push(...keptPhrases);
    notices.push({ kind: "terms-dropped" });
  }

  const hasNoText = words.length === 0 && phrases.length === 0;
  // 4. Only exclusions: nothing to look for (they are never inverted into "everything else")
  if (hasNoText && !hasFilters && exclusions.length > 0) {
    notices.push({ kind: "exclusions-only" });
  }
  return {
    words,
    phrases,
    exclusions,
    filters: { authors, committers, paths, sinceUnix, untilUnix },
    notices,
    hasNoText,
    hasFilters,
  };
}
