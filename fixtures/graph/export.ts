/**
 * Exports `$SRC` graph results for seeded random histories to `fixtures/graph/cases.json` (P2-01).
 * Run from `packages/core` in a `$SRC` checkout:  pnpm exec vite-node ../../fixtures/graph/export.ts
 * Each case = the commits (id, parents, refs), the options, and what the real `$SRC` graph code produced: the full
 * layout, the spans, the highlight, and every step of an incremental layout + decorations over growing prefixes.
 * The Rust differential test replays the same inputs and compares the JSON.
 */
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { IncrementalGraphLayout, layoutRevisionGraph } from "../../packages/core/src/features/graph/layout.js";
import { computeGraphSpans } from "../../packages/core/src/features/graph/spans.js";
import { computeGraphHighlight, computeRelatives } from "../../packages/core/src/features/graph/relatives.js";
import { IncrementalGraphDecorations } from "../../packages/core/src/features/graph/decorations.js";

const here = dirname(fileURLToPath(import.meta.url));

/** mulberry32: a small seeded generator, so the fixture is the same on every run. */
function prng(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

interface Commit {
  readonly objectId: string;
  readonly parentIds: readonly string[];
  readonly refs: readonly { readonly kind: string; readonly name: string }[];
}

const BRANCH_NAMES = ["main", "master", "develop", "feature/login", "release/1.0", "hotfix/x", "fix/y", "chore/z", "refactor/q", "docs/w", "topic", "origin/main"];

/** A history in `git log` order (children before parents) of `size` commits with merges, forks and loose ends. */
function history(random: () => number, size: number, mergeRate: number): Commit[] {
  const ids = Array.from({ length: size }, (_, index) => (index + 1).toString(16).padStart(8, "0").repeat(5));
  const commits: Commit[] = [];
  for (let index = 0; index < size; index += 1) {
    const parents: string[] = [];
    // Parents come later in the list (older); sometimes none (a root), sometimes a parent beyond the loaded page.
    const count = random() < 0.08 ? 0 : random() < mergeRate ? (random() < 0.2 ? 3 : 2) : 1;
    for (let p = 0; p < count; p += 1) {
      const later = index + 1 + Math.floor(random() * Math.min(6, Math.max(1, size - index - 1)));
      const target = later < size ? ids[later] : `ffffffff${(index + 100).toString(16).padStart(2, "0")}`.padEnd(40, "0");
      if (target !== undefined && !parents.includes(target)) {
        parents.push(target);
      }
    }
    const refs = random() < 0.25 ? [{ kind: random() < 0.2 ? "tag" : random() < 0.7 ? "head" : "remote", name: BRANCH_NAMES[Math.floor(random() * BRANCH_NAMES.length)] as string }] : [];
    commits.push({ objectId: ids[index] as string, parentIds: parents, refs });
  }
  return commits;
}

const asRevisions = (commits: readonly Commit[]) => commits as unknown as Parameters<typeof layoutRevisionGraph>[0];

/** A plain-data copy (drops class instances / undefined) so JSON round trips compare equal. */
const plain = <T>(value: T): T => JSON.parse(JSON.stringify(value)) as T;

const cases: unknown[] = [];
for (let seed = 1; seed <= 70; seed += 1) {
  const random = prng(seed * 7919);
  const size = seed <= 5 ? [0, 1, 2, 3, 5][seed - 1] as number : 2 + Math.floor(random() * 38);
  const commits = history(random, size, [0.1, 0.25, 0.5][seed % 3] as number);
  const pickId = (): string | undefined => (commits.length === 0 || random() < 0.15 ? undefined : commits[Math.floor(random() * commits.length)]?.objectId);
  const priorityId = random() < 0.6 ? pickId() : undefined;
  const headId = random() < 0.7 ? pickId() : undefined;
  const gapRow = commits.length > 0 && random() < 0.4 ? Math.floor(random() * commits.length) : undefined;
  const gap = gapRow === undefined ? undefined : { beforeRow: gapRow, rows: 1 + Math.floor(random() * 3), lane: Math.floor(random() * 3) };
  const maxLanesPerRow = random() < 0.2 ? 1 : 2;
  const revisions = asRevisions(commits);

  // Full computation
  const rows = layoutRevisionGraph(revisions, 7, { priorityId });
  const spans = computeGraphSpans(rows, { gap, maxLanesPerRow });
  const relatives = computeRelatives(revisions, headId as never);
  const highlight = computeGraphHighlight(revisions, rows, relatives, spans);

  // Incremental: growing prefixes through the incremental layout and decorations
  const cuts = [...new Set([Math.ceil(size / 2), size].filter((cut) => cut > 0))];
  const layout = new IncrementalGraphLayout(7);
  const decorations = new IncrementalGraphDecorations(maxLanesPerRow);
  const steps = cuts.map((cut) => {
    const prefix = commits.slice(0, cut);
    const stepRows = layout.layout(asRevisions(prefix), { priorityId });
    const result = decorations.update({ commits: prefix as never, layout: stepRows, headId: headId as never, highlight: headId !== undefined, gap });
    return {
      cut,
      rows: plain(stepRows),
      spans: plain(result.spans),
      highlights: plain(result.highlights ?? null),
      laneCount: result.laneCount,
      indexOf: prefix.map((commit) => result.indexOf(commit.objectId) ?? null),
    };
  });
  cases.push({ seed, commits, priorityId: priorityId ?? null, headId: headId ?? null, gap: gap ?? null, maxLanesPerRow, rows: plain(rows), spans: plain(spans), relatives: relatives === undefined ? null : [...relatives].sort(), highlight: plain(highlight), steps });
}
writeFileSync(join(here, "cases.json"), `${JSON.stringify(cases)}\n`);
console.log(`wrote ${cases.length} cases`);
