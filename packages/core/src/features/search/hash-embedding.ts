/**
 * The built-in, offline `EmbeddingProvider` (ADR 0019). It needs no model download and sends nothing
 * anywhere. Each text becomes a fixed-size vector from three kinds of features, hashed into buckets:
 *
 *  - its words (exact vocabulary overlap),
 *  - the character trigrams of its words (typos, inflections: `retries` ~ `retry`, `recieve` ~ `receive`),
 *  - the *concepts* of its words from the commit lexicon (`undo` ~ `revert`, `bug` ~ `fix`).
 *
 * This is honest "semantic-lite", not a neural model: it relates words the lexicon knows and words that
 * look alike. A neural provider can be injected into `SearchService` in its place.
 */
import type { EmbeddingProvider } from "../../interfaces/embedding-provider.js";
import { conceptsOf } from "./commit-concepts.js";
import { SEARCH_DOC_TEXT_MAX_CHARS } from "./limits.js";
import { tokenize } from "./tokenizer.js";
import { normalize } from "./vector.js";

/** Names this model and its feature recipe; bump the suffix whenever `embedText` changes. */
export const HASH_EMBEDDING_MODEL_ID = "local:hash-concept-v1";

/** Vector size: 256 buckets keeps 20k commits near 20 MB while hash collisions stay faint noise. */
export const HASH_EMBEDDING_DIMENSIONS = 256;

/**
 * Weight of a whole word, of a concept and of one word's trigrams (shared out among them) in the vector.
 * Why concepts weigh 2: measured on the labelled corpus (`test/fixtures/search`), a concept weight of 1.2
 * left a paraphrase query such as "undo the last change" at rank 7 (one shared concept diluted by the
 * query's other words) and 2 brings it to rank 1. Exact words are the lexical signal's job, so the
 * semantic vector leans on concepts.
 */
const WORD_WEIGHT = 1;
const CONCEPT_WEIGHT = 2;
const TRIGRAM_TOTAL_WEIGHT = 0.6;

/** A hash fragment of a commit id: its trigrams are noise, so it only contributes its whole word. */
const HASH_FRAGMENT_PATTERN = /^[0-9a-f]{7,64}$/;

/** FNV-1a over UTF-16 code units: tiny, fast and identical on every platform (a vector must not depend on the runtime). */
function hashText(text: string): number {
  let hash = 0x811c9dc5;
  for (let index = 0; index < text.length; index += 1) {
    hash ^= text.charCodeAt(index);
    hash = Math.imul(hash, 0x01000193);
  }
  return hash >>> 0;
}

/** Adds `weight` to the bucket of `feature`; a second hash bit picks the sign so collisions average out instead of piling up. */
function addFeature(vector: Float32Array, feature: string, weight: number): void {
  const hash = hashText(feature);
  const bucket = hash % vector.length;
  const sign = (Math.imul(hash, 0x9e3779b1) >>> 31) === 0 ? 1 : -1;
  vector[bucket] = (vector[bucket] ?? 0) + sign * weight;
}

/** The overlapping 3-character windows of `^word$` (the markers make word starts and ends distinct features). */
function trigramsOf(word: string): string[] {
  const padded = `^${word}$`;
  const grams: string[] = [];
  for (let index = 0; index + 3 <= padded.length; index += 1) {
    grams.push(padded.slice(index, index + 3));
  }
  return grams;
}

/** One unit-length vector for `text` (all zeros for text without any word, which then matches nothing). */
export function embedText(text: string): Float32Array {
  const vector = new Float32Array(HASH_EMBEDDING_DIMENSIONS);
  // 1. Repeats count less than the first occurrence: sublinear term frequency
  const counts = new Map<string, number>();
  for (const term of tokenize(text)) {
    counts.set(term, (counts.get(term) ?? 0) + 1);
  }
  for (const [term, count] of counts) {
    const frequency = 1 + Math.log(count);
    // 2. The word itself
    addFeature(vector, `w:${term}`, WORD_WEIGHT * frequency);
    // 3. Its concepts: the semantic part
    for (const concept of conceptsOf(term)) {
      addFeature(vector, `c:${concept}`, CONCEPT_WEIGHT * frequency);
    }
    // 4. Its trigrams, sharing a fixed total so a long word does not outweigh a short one
    if (term.length >= 4 && !HASH_FRAGMENT_PATTERN.test(term)) {
      const grams = trigramsOf(term);
      const weight = (TRIGRAM_TOTAL_WEIGHT * frequency) / Math.sqrt(grams.length);
      for (const gram of grams) {
        addFeature(vector, `g:${gram}`, weight);
      }
    }
  }
  return normalize(vector);
}

/** The built-in provider: synchronous work behind the async interface. */
export class HashingEmbeddingProvider implements EmbeddingProvider {
  readonly id = HASH_EMBEDDING_MODEL_ID;
  readonly dimensions = HASH_EMBEDDING_DIMENSIONS;
  readonly maxInputChars = SEARCH_DOC_TEXT_MAX_CHARS;
  readonly leavesDevice = false;
  /**
   * Unrelated texts score near 0 (sparse signed features), while every relevant hit of the labelled corpus
   * scored at least 0.21. 0.15 only has to cut hash-collision noise: telling "related" from "relevant" is
   * the ranking's job (related-but-wrong commits score 0.5–0.7).
   */
  readonly minSimilarity = 0.15;

  embed(texts: readonly string[], signal?: AbortSignal): Promise<readonly Float32Array[]> {
    // An aborted caller must not pay for the work; the interface promises a rejection, not a throw
    if (signal?.aborted === true) {
      return Promise.reject(signal.reason);
    }
    return Promise.resolve(texts.map((text) => embedText(text.slice(0, this.maxInputChars))));
  }
}
