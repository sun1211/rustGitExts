/**
 * The semantic signal's store: unit-length vectors and an exact (flat) nearest-neighbour scan. A flat
 * scan is a few million multiply-adds for the index window, and unlike an ANN index it can never lose
 * recall silently (ADR 0019, pghybrid's "12% recall with IVFFlat probes=1" lesson).
 */

/** One scored candidate, in the document ordinal the index was fed. */
export interface VectorHit {
  readonly ordinal: number;
  /** Cosine similarity (a dot product, because every stored vector has unit length). */
  readonly score: number;
}

/** Dot product of two equally long vectors. */
export function dot(a: Float32Array, b: Float32Array): number {
  let sum = 0;
  for (let index = 0; index < a.length; index += 1) {
    sum += (a[index] ?? 0) * (b[index] ?? 0);
  }
  return sum;
}

/** Scales `vector` to unit length in place; an all-zero vector stays zero (it matches nothing). */
export function normalize(vector: Float32Array): Float32Array {
  let squares = 0;
  for (const value of vector) {
    squares += value * value;
  }
  const length = Math.sqrt(squares);
  if (length === 0) {
    return vector;
  }
  for (let index = 0; index < vector.length; index += 1) {
    vector[index] = (vector[index] ?? 0) / length;
  }
  return vector;
}

/** Vectors by document ordinal, all of one dimension. */
export class VectorIndex {
  private readonly vectors = new Map<number, Float32Array>();
  readonly dimensions: number;

  constructor(dimensions: number) {
    this.dimensions = dimensions;
  }

  get size(): number {
    return this.vectors.size;
  }

  has(ordinal: number): boolean {
    return this.vectors.has(ordinal);
  }

  /** Stores `vector` for `ordinal`; a vector of another dimension is refused (it would corrupt every dot product). */
  set(ordinal: number, vector: Float32Array): void {
    if (vector.length !== this.dimensions) {
      throw new RangeError(`Expected a ${this.dimensions}-dimensional vector, got ${vector.length}.`);
    }
    this.vectors.set(ordinal, vector);
  }

  /** The vector stored for `ordinal` (for renumbering the index when it is compacted). */
  get(ordinal: number): Float32Array | undefined {
    return this.vectors.get(ordinal);
  }

  remove(ordinal: number): void {
    this.vectors.delete(ordinal);
  }

  /**
   * The `limit` stored vectors most similar to `query` whose similarity is at least `minScore`,
   * best first, ties broken by `tieBreak`. `accepts` filters before ranking, like the lexical signal.
   */
  nearest(query: Float32Array, limit: number, minScore: number, accepts: (ordinal: number) => boolean, tieBreak: (ordinal: number) => string): VectorHit[] {
    // A query of another dimension (a provider was swapped) cannot be compared with these vectors
    if (query.length !== this.dimensions) {
      return [];
    }
    const hits: VectorHit[] = [];
    for (const [ordinal, vector] of this.vectors) {
      if (!accepts(ordinal)) {
        continue;
      }
      const score = dot(query, vector);
      // Below the provider's noise floor, "most similar" would just be the least unrelated
      if (score >= minScore) {
        hits.push({ ordinal, score });
      }
    }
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
