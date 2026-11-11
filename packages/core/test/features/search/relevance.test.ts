/**
 * The evaluation gate of ADR 0019: on a labelled query set, hybrid search must win or tie lexical-only
 * and semantic-only on Recall@10, MRR and nDCG@10. If it does not, the pipeline has a bug (a wrong
 * weight, a filter applied after fusion, an intersection instead of a union), not "an unlucky corpus".
 *
 * The per-signal rankings come from the `signals` each hit carries, so all three systems are measured
 * from one real `SearchService` run, with the same index and the same candidate pool.
 */
import { describe, expect, it } from "vitest";
import { SearchService } from "../../../src/services/search-service.js";
import { FakeHistoryRepository } from "../../../src/testing/index.js";
import type { SearchHit, SearchSignal } from "../../../src/domain/models/search.js";
import { SEARCH_CORPUS, SEARCH_QUERIES, type LabelledQuery, type SearchQueryKind } from "../../fixtures/search/commits.js";

interface Metrics {
  readonly recallAt10: number;
  readonly mrr: number;
  readonly ndcgAt10: number;
}

/** Subjects in the order `system` ranks them: hybrid by fused order, a single signal by that signal's own rank. */
function ranking(hits: readonly SearchHit[], system: "hybrid" | SearchSignal): string[] {
  if (system === "hybrid") {
    return hits.map((hit) => hit.subject);
  }
  return hits
    .filter((hit) => hit.signals[system] !== undefined)
    .sort((a, b) => (a.signals[system]?.rank ?? 0) - (b.signals[system]?.rank ?? 0))
    .map((hit) => hit.subject);
}

/** Metrics for queries that each have exactly one relevant commit. */
function measure(rankings: readonly { readonly ranked: readonly string[]; readonly expected: string }[]): Metrics {
  let recall = 0;
  let reciprocal = 0;
  let ndcg = 0;
  for (const { ranked, expected } of rankings) {
    const position = ranked.indexOf(expected) + 1;
    if (position > 0 && position <= 10) {
      recall += 1;
      // One relevant item: DCG = 1 / log2(rank + 1) and the ideal DCG is 1
      ndcg += 1 / Math.log2(position + 1);
    }
    if (position > 0) {
      reciprocal += 1 / position;
    }
  }
  const count = rankings.length;
  return { recallAt10: recall / count, mrr: reciprocal / count, ndcgAt10: ndcg / count };
}

async function evaluate(queries: readonly LabelledQuery[]): Promise<Record<"hybrid" | SearchSignal, Metrics>> {
  const repository = new FakeHistoryRepository();
  repository.setCommits(SEARCH_CORPUS);
  const service = new SearchService(repository);
  const runs: { readonly hits: readonly SearchHit[]; readonly expected: string }[] = [];
  for (const labelled of queries) {
    // A full pool, so every signal's whole ranking is visible
    const response = await service.search({ query: labelled.query, scope: "current-branch", matchCase: false, wholeWord: false, semantic: true, limit: 200 });
    runs.push({ hits: response?.hits ?? [], expected: labelled.expectedSubject });
  }
  const systems = ["hybrid", "lexical", "semantic", "exact"] as const;
  const result = {} as Record<"hybrid" | SearchSignal, Metrics>;
  for (const system of systems) {
    result[system] = measure(runs.map((run) => ({ ranked: ranking(run.hits, system), expected: run.expected })));
  }
  return result;
}

describe("hybrid search relevance (labelled query set)", () => {
  it("wins or ties lexical-only and semantic-only on every metric", async () => {
    const metrics = await evaluate(SEARCH_QUERIES);
    const hybrid = metrics.hybrid;
    for (const other of [metrics.lexical, metrics.semantic]) {
      expect(hybrid.recallAt10).toBeGreaterThanOrEqual(other.recallAt10);
      expect(hybrid.mrr).toBeGreaterThanOrEqual(other.mrr);
      expect(hybrid.ndcgAt10).toBeGreaterThanOrEqual(other.ndcgAt10);
    }
  });

  it("is strictly better than lexical-only: the semantic signal earns its place", async () => {
    const metrics = await evaluate(SEARCH_QUERIES);
    // Paraphrase queries share no word with their answer, so keywords alone cannot reach them
    expect(metrics.hybrid.recallAt10).toBeGreaterThan(metrics.lexical.recallAt10);
    expect(metrics.hybrid.mrr).toBeGreaterThan(metrics.lexical.mrr);
  });

  it("is strictly better than semantic-only: the keyword signal earns its place", async () => {
    const metrics = await evaluate(SEARCH_QUERIES);
    expect(metrics.hybrid.mrr).toBeGreaterThan(metrics.semantic.mrr);
  });

  it("finds the expected commit within the first ten for every query", async () => {
    const metrics = await evaluate(SEARCH_QUERIES);
    expect(metrics.hybrid.recallAt10).toBe(1);
  });

  it("puts the expected commit first for most queries (MRR floor)", async () => {
    const metrics = await evaluate(SEARCH_QUERIES);
    // A regression guard rather than a target: tune weights against the Explain data, never lower this
    expect(metrics.hybrid.mrr).toBeGreaterThanOrEqual(0.85);
  });

  it.each<SearchQueryKind>(["identifier", "paraphrase", "mixed"])("does not lose %s queries to the other signal", async (kind) => {
    const subset = SEARCH_QUERIES.filter((query) => query.kind === kind);
    const metrics = await evaluate(subset);
    expect(metrics.hybrid.recallAt10).toBe(1);
    expect(metrics.hybrid.mrr).toBeGreaterThanOrEqual(Math.max(metrics.lexical.mrr, metrics.semantic.mrr) - 0.2);
  });
});
