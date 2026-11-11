/**
 * An in-memory inverted index with Okapi BM25 scoring: the lexical signal of hybrid search (ADR 0019).
 * Query terms are OR-ed (a document matching any of them is a candidate) and ranking provides the
 * precision, so a long natural-language question still finds something instead of nothing.
 */
import { SEARCH_PREFIX_EXPANSION_LIMIT, SEARCH_PREFIX_MIN_LENGTH } from "./limits.js";

/** Standard BM25 parameters: term-frequency saturation and length normalisation. */
const BM25_K1 = 1.2;
const BM25_B = 0.75;

/** A query term and how much it counts: an exact word weighs more than a prefix expansion of it. */
export interface WeightedTerm {
  readonly term: string;
  readonly weight: number;
}

/** One scored candidate, in the document ordinal the index was fed. */
export interface Bm25Hit {
  readonly ordinal: number;
  readonly score: number;
}

/** Inverted index over documents addressed by a dense integer ordinal. */
export class Bm25Index {
  /** term → (ordinal → term frequency). */
  private readonly postings = new Map<string, Map<number, number>>();
  /** ordinal → the terms it contributed, so removing it can clean the postings. */
  private readonly docTerms = new Map<number, readonly string[]>();
  /** ordinal → document length (sum of its term frequencies). */
  private readonly docLengths = new Map<number, number>();
  private totalLength = 0;

  /** Documents currently in the index. */
  get size(): number {
    return this.docLengths.size;
  }

  /** Adds (or replaces) the document `ordinal` with its term frequencies. */
  add(ordinal: number, frequencies: ReadonlyMap<string, number>): void {
    // A re-added ordinal must not leave its old postings behind
    this.remove(ordinal);
    let length = 0;
    for (const [term, frequency] of frequencies) {
      let posting = this.postings.get(term);
      if (posting === undefined) {
        posting = new Map();
        this.postings.set(term, posting);
      }
      posting.set(ordinal, frequency);
      length += frequency;
    }
    this.docTerms.set(ordinal, [...frequencies.keys()]);
    this.docLengths.set(ordinal, length);
    this.totalLength += length;
  }

  /** Drops the document `ordinal`, if present. */
  remove(ordinal: number): void {
    const terms = this.docTerms.get(ordinal);
    if (terms === undefined) {
      return;
    }
    for (const term of terms) {
      const posting = this.postings.get(term);
      posting?.delete(ordinal);
      // An empty posting list would keep a dead word in the vocabulary (and in prefix expansion)
      if (posting?.size === 0) {
        this.postings.delete(term);
      }
    }
    this.totalLength -= this.docLengths.get(ordinal) ?? 0;
    this.docTerms.delete(ordinal);
    this.docLengths.delete(ordinal);
  }

  /** How many documents contain `term`. */
  documentFrequency(term: string): number {
    return this.postings.get(term)?.size ?? 0;
  }

  /**
   * The vocabulary words that start with `prefix` (but are not `prefix` itself), most common first:
   * what a half-typed word may become. Bounded by `SEARCH_PREFIX_EXPANSION_LIMIT`.
   */
  expandPrefix(prefix: string): string[] {
    // Short prefixes match too much of the vocabulary to say anything
    if (prefix.length < SEARCH_PREFIX_MIN_LENGTH) {
      return [];
    }
    const matches: { readonly term: string; readonly frequency: number }[] = [];
    for (const [term, posting] of this.postings) {
      if (term.length > prefix.length && term.startsWith(prefix)) {
        matches.push({ term, frequency: posting.size });
      }
    }
    // Most common first, alphabetical among equals: the same query always expands the same way
    matches.sort((a, b) => b.frequency - a.frequency || (a.term < b.term ? -1 : 1));
    return matches.slice(0, SEARCH_PREFIX_EXPANSION_LIMIT).map((match) => match.term);
  }

  /**
   * Scores every document that holds at least one of `terms` (OR), best first, ties broken by the
   * smaller ordinal's `tieBreak` key. `accepts` is the filter every signal applies *before* ranking,
   * so a filtered-out document never takes a candidate slot.
   */
  search(terms: readonly WeightedTerm[], limit: number, accepts: (ordinal: number) => boolean, tieBreak: (ordinal: number) => string): Bm25Hit[] {
    const documentCount = this.docLengths.size;
    if (documentCount === 0 || terms.length === 0) {
      return [];
    }
    const averageLength = this.totalLength / documentCount || 1;
    const scores = new Map<number, number>();
    for (const { term, weight } of terms) {
      const posting = this.postings.get(term);
      if (posting === undefined) {
        continue;
      }
      // idf = ln(1 + (N - n + 0.5) / (n + 0.5)): rare words count more, and it never goes negative
      const idf = Math.log(1 + (documentCount - posting.size + 0.5) / (posting.size + 0.5));
      for (const [ordinal, frequency] of posting) {
        if (!accepts(ordinal)) {
          continue;
        }
        const length = this.docLengths.get(ordinal) ?? 0;
        const norm = frequency + BM25_K1 * (1 - BM25_B + (BM25_B * length) / averageLength);
        const gain = weight * idf * ((frequency * (BM25_K1 + 1)) / norm);
        scores.set(ordinal, (scores.get(ordinal) ?? 0) + gain);
      }
    }
    const hits: Bm25Hit[] = [...scores].map(([ordinal, score]) => ({ ordinal, score }));
    // Deterministic order: score, then the caller's stable key (the commit id)
    hits.sort((a, b) => {
      if (b.score !== a.score) {
        return b.score - a.score;
      }
      const left = tieBreak(a.ordinal);
      const right = tieBreak(b.ordinal);
      return left < right ? -1 : left > right ? 1 : 0;
    });
    return hits.slice(0, limit);
  }
}
