/**
 * Literal text matching behind the "Match case" and "Whole word" toggles, and behind highlighting
 * (ADR 0019). Plain string scans, deliberately not regular expressions: the needle comes from a user,
 * and a regex built from it could be made to run for minutes in the Electron main process.
 */
import type { TextRange } from "../../domain/models/search.js";
import { SEARCH_SNIPPET_MAX_CHARS } from "./limits.js";
import { splitIdentifierParts } from "./tokenizer.js";

/** How a needle is compared with the text. */
export interface LiteralOptions {
  readonly matchCase: boolean;
  readonly wholeWord: boolean;
}

/** A character that continues a word: letters, digits and `_` (the same set a code identifier uses). */
const WORD_CHAR_PATTERN = /[\p{L}\p{N}_]/u;

function isWordCharAt(text: string, index: number): boolean {
  // Past either end there is no character, hence no word continuing
  if (index < 0 || index >= text.length) {
    return false;
  }
  // A surrogate pair (an astral letter) is read as one code point
  const point = text.codePointAt(index);
  return point !== undefined && WORD_CHAR_PATTERN.test(String.fromCodePoint(point));
}

/** Folds both sides to the same case unless the comparison is case-sensitive. */
function fold(text: string, options: LiteralOptions): string {
  return options.matchCase ? text : text.toLowerCase();
}

/**
 * Every place `needle` occurs in `text`, as ranges into `text`. With `wholeWord`, an occurrence only
 * counts when no word character touches it on either side.
 */
export function findLiteralRanges(text: string, needle: string, options: LiteralOptions): TextRange[] {
  const ranges: TextRange[] = [];
  if (needle.length === 0) {
    return ranges;
  }
  const haystack = fold(text, options);
  const target = fold(needle, options);
  // `toLowerCase` can change a string's length (e.g. "İ"); then offsets into the folded text would lie
  if (haystack.length !== text.length || target.length !== needle.length) {
    return findLiteralRangesSlow(text, needle, options);
  }
  let from = 0;
  while (from <= haystack.length - target.length) {
    const at = haystack.indexOf(target, from);
    if (at === -1) {
      break;
    }
    const end = at + target.length;
    // Whole word: reject an occurrence that is a piece of a longer word
    if (!options.wholeWord || (!isWordCharAt(text, at - 1) && !isWordCharAt(text, end))) {
      ranges.push({ start: at, end });
    }
    from = at + 1;
  }
  return ranges;
}

/** Fallback for texts whose case folding changes their length: compares window by window, no shared offsets. */
function findLiteralRangesSlow(text: string, needle: string, options: LiteralOptions): TextRange[] {
  const ranges: TextRange[] = [];
  const target = fold(needle, options);
  for (let start = 0; start + needle.length <= text.length; start += 1) {
    const window = fold(text.slice(start, start + needle.length), options);
    const end = start + needle.length;
    if (window === target && (!options.wholeWord || (!isWordCharAt(text, start - 1) && !isWordCharAt(text, end)))) {
      ranges.push({ start, end });
    }
  }
  return ranges;
}

/** `true` when `needle` occurs in `text` under `options`. */
export function containsLiteral(text: string, needle: string, options: LiteralOptions): boolean {
  if (needle.length === 0) {
    return false;
  }
  // The common case needs no ranges at all: one indexOf
  if (!options.wholeWord && options.matchCase) {
    return text.includes(needle);
  }
  if (!options.wholeWord) {
    return text.toLowerCase().includes(needle.toLowerCase());
  }
  return findLiteralRanges(text, needle, options).length > 0;
}

/**
 * The strings a query word is looked up by in a text: the word itself plus the parts of an identifier
 * (`retryPolicy` → `retryPolicy`, `retry`, `Policy`), in the case the user typed them.
 */
export function needlesOf(word: string): string[] {
  const needles = [word];
  for (const part of splitIdentifierParts(word)) {
    // Single letters ("a" of `a_b`) match everywhere and would highlight half the line
    if (part.length >= 2) {
      needles.push(part);
    }
  }
  return needles;
}

/** Sorts ranges and merges the ones that touch or overlap, so a highlight never nests. */
export function mergeRanges(ranges: readonly TextRange[]): TextRange[] {
  const sorted = [...ranges].sort((a, b) => a.start - b.start || a.end - b.end);
  const merged: TextRange[] = [];
  for (const range of sorted) {
    const last = merged[merged.length - 1];
    if (last !== undefined && range.start <= last.end) {
      merged[merged.length - 1] = { start: last.start, end: Math.max(last.end, range.end) };
    } else {
      merged.push(range);
    }
  }
  return merged;
}

/** The merged ranges of every needle in `text`. */
export function highlightRanges(text: string, needles: readonly string[], options: LiteralOptions): TextRange[] {
  const all: TextRange[] = [];
  for (const needle of needles) {
    all.push(...findLiteralRanges(text, needle, options));
  }
  return mergeRanges(all);
}

/** A window of `line` around its first match, at most `SEARCH_SNIPPET_MAX_CHARS` long, with `…` where it was cut. */
export function cutSnippet(line: string, ranges: readonly TextRange[]): { readonly text: string; readonly ranges: TextRange[] } {
  const first = ranges[0];
  // The line already fits: keep it whole
  if (line.length <= SEARCH_SNIPPET_MAX_CHARS || first === undefined) {
    return { text: line.slice(0, SEARCH_SNIPPET_MAX_CHARS), ranges: ranges.filter((range) => range.end <= SEARCH_SNIPPET_MAX_CHARS).map((range) => ({ ...range })) };
  }
  // Centre the window on the first match, but never start before the line or run past its end
  const lead = Math.floor(SEARCH_SNIPPET_MAX_CHARS / 3);
  const start = Math.max(0, Math.min(first.start - lead, line.length - SEARCH_SNIPPET_MAX_CHARS));
  const end = Math.min(line.length, start + SEARCH_SNIPPET_MAX_CHARS);
  const prefix = start > 0 ? "…" : "";
  const suffix = end < line.length ? "…" : "";
  const shift = prefix.length - start;
  const kept = ranges
    .filter((range) => range.start >= start && range.end <= end)
    .map((range) => ({ start: range.start + shift, end: range.end + shift }));
  return { text: `${prefix}${line.slice(start, end)}${suffix}`, ranges: kept };
}
