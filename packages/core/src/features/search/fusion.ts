/**
 * Weighted reciprocal rank fusion (ADR 0019): `score(d) = Σ weight_s / (k + rank_s(d))`, `rank` 1-based.
 * Ranks share one scale by construction, so BM25 (unbounded) and cosine (clustered) need no
 * normalisation. It is a union: a commit one signal found still competes, which is the whole point of
 * running a second retriever (an intersection would only keep what both already agree on).
 */
import type { SearchSignal, SearchSignalDetail } from "../../domain/models/search.js";
import { SEARCH_RRF_K } from "./limits.js";

/** One retriever's ranked output. */
export interface FusionInput {
  readonly signal: SearchSignal;
  readonly weight: number;
  /** Candidates best first. `score` is the retriever's raw score, kept only to explain the result. */
  readonly ranked: readonly { readonly id: string; readonly score: number }[];
}

export interface FusedItem {
  readonly id: string;
  readonly score: number;
  readonly signals: Readonly<Partial<Record<SearchSignal, SearchSignalDetail>>>;
}

/**
 * Fuses the signals into one list, best first. A tie in the fused score goes to the item the
 * earlier-listed signal ranked higher (callers list the most explainable signal first), then to the
 * smaller id, so two runs over the same input are identical and a tie at the cutoff never changes
 * which items appear.
 *
 * Why not just the id: rank (1, 2) in two signals and rank (2, 1) fuse to exactly the same score, and
 * with an id tie-break an unrelated commit could beat the one whose rare identifier the keyword
 * signal ranked first.
 */
export function fuseSignals(inputs: readonly FusionInput[], k: number = SEARCH_RRF_K): FusedItem[] {
  const accumulated = new Map<string, { score: number; signals: Partial<Record<SearchSignal, SearchSignalDetail>> }>();
  for (const input of inputs) {
    input.ranked.forEach((candidate, position) => {
      const rank = position + 1;
      const contribution = input.weight / (k + rank);
      const entry = accumulated.get(candidate.id) ?? { score: 0, signals: {} };
      // The same id twice in one signal must not count twice: its first (best) rank wins
      if (entry.signals[input.signal] !== undefined) {
        return;
      }
      entry.score += contribution;
      entry.signals[input.signal] = { rank, score: candidate.score, contribution };
      accumulated.set(candidate.id, entry);
    });
  }
  const items: FusedItem[] = [...accumulated].map(([id, entry]) => ({ id, score: entry.score, signals: entry.signals }));
  items.sort((a, b) => {
    if (b.score !== a.score) {
      return b.score - a.score;
    }
    // Same fused score: the first signal (in the caller's order) that ranked the two differently decides
    for (const input of inputs) {
      const rankA = a.signals[input.signal]?.rank ?? Number.POSITIVE_INFINITY;
      const rankB = b.signals[input.signal]?.rank ?? Number.POSITIVE_INFINITY;
      if (rankA !== rankB) {
        return rankA < rankB ? -1 : 1;
      }
    }
    return a.id < b.id ? -1 : a.id > b.id ? 1 : 0;
  });
  return items;
}
