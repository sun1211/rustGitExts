/**
 * The semantic leg of hybrid search needs vectors, and where they come from is a platform choice: the
 * built-in offline provider (`features/search`), a local model in a worker, or a remote API. Core only
 * knows this interface (ADR 0019).
 */

/** Turns text into fixed-size vectors; every vector it returns must have `dimensions` entries and unit length. */
export interface EmbeddingProvider {
  /** Names the model and its version (`"local:hash-concept-v1"`); a different id makes stored vectors invalid. */
  readonly id: string;
  readonly dimensions: number;
  /** Longest text, in characters, one call may carry; callers cut longer texts first. */
  readonly maxInputChars: number;
  /**
   * `true` when the texts leave this machine (a remote API). Core never uses such a provider on its own:
   * the app that injects it owns the consent UI (ADR 0019, "Privacy").
   */
  readonly leavesDevice: boolean;
  /**
   * The lowest cosine similarity that still counts as "related" for this model. Models differ widely (a
   * neural model scores unrelated texts around 0.6, the built-in hashing one around 0), so each provider
   * says where its noise ends.
   */
  readonly minSimilarity: number;
  /** One unit-length vector per text, in the same order. Rejects with the abort reason when `signal` aborts. */
  embed(texts: readonly string[], signal?: AbortSignal): Promise<readonly Float32Array[]>;
}
