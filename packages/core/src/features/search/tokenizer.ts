/**
 * Identifier-aware tokenizer shared by the index and the query (ADR 0019). Commit text mixes prose,
 * code identifiers, issue keys, hashes and several languages, so it does not stem and drops no stop words:
 * `retryPolicy`, `retry_policy` and `GX-1234` must all stay findable. The same function runs on both
 * sides, which is what makes a query term able to equal an indexed term.
 */

/** Bump when `tokenize` changes: an index built by another version is thrown away and rebuilt. */
export const TOKENIZER_VERSION = 1;

/** Runs of letters, digits, `_` and `-`; everything else (spaces, punctuation, `/`, `.`) separates words. */
const WORD_PATTERN = /[\p{L}\p{N}_-]+/gu;

/** A hash fragment (7–64 hex chars): kept whole, so splitting a camel-case boundary never cuts a SHA. */
const HEX_RUN_PATTERN = /^[0-9a-f]{7,64}$/i;

/** One character of a script that has no spaces between words (Han, Kana, Hangul). */
const CJK_CHAR_PATTERN = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}]/u;

/** `retryPolicy`: a lower-case letter or digit followed by an upper-case letter marks a new part. */
const LOWER_TO_UPPER_PATTERN = /([\p{Ll}\p{N}])(\p{Lu})/gu;

/** `HTTPServer`: the last capital of an acronym starts the next word. (No lookbehind: Hermes portability.) */
const ACRONYM_END_PATTERN = /(\p{Lu})(\p{Lu}\p{Ll})/gu;

/**
 * The parts of one word, in their original letter case: split on `_` / `-` and on camel-case boundaries.
 * A word with a single part yields an empty list (there is nothing to split).
 */
export function splitIdentifierParts(word: string): string[] {
  // A hash is one unit
  if (HEX_RUN_PATTERN.test(word)) {
    return [];
  }
  // Mark every camel-case boundary with a space, then split on that space and on `_` / `-`
  const marked = word.replace(LOWER_TO_UPPER_PATTERN, "$1 $2").replace(ACRONYM_END_PATTERN, "$1 $2");
  const parts = marked.split(/[\s_-]+/).filter((piece) => piece.length > 0);
  return parts.length > 1 ? parts : [];
}

/** `word` cut into per-character and per-pair tokens when it contains CJK text, otherwise `[word]`. */
function splitCjk(word: string): string[] {
  const chars = [...word];
  // No CJK character: nothing to split
  if (!chars.some((char) => CJK_CHAR_PATTERN.test(char))) {
    return [word];
  }
  const tokens: string[] = [];
  let latin = "";
  const flushLatin = (): void => {
    if (latin.length > 0) {
      tokens.push(latin);
      latin = "";
    }
  };
  for (let index = 0; index < chars.length; index += 1) {
    const char = chars[index] ?? "";
    if (!CJK_CHAR_PATTERN.test(char)) {
      latin += char;
      continue;
    }
    flushLatin();
    // A CJK character is a word by itself, and each neighbouring pair is one too: the usual
    // dictionary-free way to make "検索機能" findable by "検索" and by "機能"
    tokens.push(char);
    const next = chars[index + 1];
    if (next !== undefined && CJK_CHAR_PATTERN.test(next)) {
      tokens.push(char + next);
    }
  }
  flushLatin();
  return tokens;
}

/**
 * The lower-cased index terms of `input`, in reading order and with repeats (the count is the term
 * frequency). A compound word contributes itself and, when it has parts, each part as well.
 */
export function tokenize(input: string): string[] {
  const terms: string[] = [];
  for (const match of input.matchAll(WORD_PATTERN)) {
    const word = match[0];
    // 1. CJK text is cut into characters and pairs; anything else stays one word
    for (const piece of splitCjk(word)) {
      // 2. Hyphens and underscores at the edges (`--force`, `_x`) are punctuation, not part of the word
      const trimmed = piece.replace(/^[_-]+|[_-]+$/g, "");
      if (trimmed.length === 0) {
        continue;
      }
      // 3. The compound itself, so `GX-1234` and `retry_policy` match as written
      terms.push(trimmed.toLowerCase());
      // 4. Its parts, so `retryPolicy` is also found by `retry` or `policy`
      for (const part of splitIdentifierParts(trimmed)) {
        terms.push(part.toLowerCase());
      }
    }
  }
  return terms;
}

/** The distinct terms of `input`, in first-seen order. */
export function uniqueTerms(input: string): string[] {
  return [...new Set(tokenize(input))];
}

/** Term → how many times it occurs, for one text. */
export function countTerms(terms: readonly string[]): Map<string, number> {
  const counts = new Map<string, number>();
  for (const term of terms) {
    counts.set(term, (counts.get(term) ?? 0) + 1);
  }
  return counts;
}
