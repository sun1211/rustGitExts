/**
 * Exports `$SRC` revision-filter results to `fixtures/revision-filter/cases.json` (P2-02).
 * Run from `packages/core`:  pnpm exec vite-node ../../fixtures/revision-filter/export.ts
 * `filters`: seeded random RevisionFilters (dates as epoch ms) and the LogOptions `$SRC` built;
 * `patterns`: texts x all 8 toggle combinations and the pattern `$SRC` built.
 */
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { buildLogOptionsFromFilter } from "../../packages/core/src/features/revision-filter/filter.js";
import { buildTextPattern, isDefaultTextMatch } from "../../packages/core/src/features/revision-filter/text-pattern.js";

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

const random = prng(20261217);
const pick = <T>(items: readonly T[]): T => items[Math.floor(random() * items.length)] as T;
const maybe = <T>(make: () => T): T | undefined => (random() < 0.5 ? make() : undefined);

const WORDS = ["", "main", "feature/x", "main..dev", "--walk-reflogs", "v1.0", "Ünï cödé", "a b", "x|y", "fix(core): a.b", "^start", "end$"];
// Epoch ms: 1970, before 1970, a leap day, year 9999 end, beyond 9999 and before year 0 (signed six-digit years in JS)
const TIMES = [0, -1, 951782400123, 1735689599999, 253402300799999, 253402300800000, -62198755200000, -62167219200000, -62167219200001, 1e12, 8.64e15, -8.64e15, 1234567890123];

const filters = Array.from({ length: 300 }, () => {
  const filter: Record<string, unknown> = {};
  const set = (key: string, value: unknown): void => {
    if (value !== undefined) filter[key] = value;
  };
  set("revisions", maybe(() => Array.from({ length: Math.floor(random() * 4) }, () => pick(WORDS))));
  set("allBranches", maybe(() => random() < 0.5));
  set("paths", maybe(() => Array.from({ length: Math.floor(random() * 3) }, () => pick(WORDS))));
  set("follow", maybe(() => random() < 0.5));
  set("author", maybe(() => pick(WORDS)));
  set("committer", maybe(() => pick(WORDS)));
  set("messagePattern", maybe(() => pick(WORDS)));
  set("diffContainsPattern", maybe(() => pick(WORDS)));
  set("ignoreCase", maybe(() => random() < 0.5));
  set("extendedRegexp", maybe(() => random() < 0.5));
  set("sinceMs", maybe(() => pick(TIMES)));
  set("untilMs", maybe(() => pick(TIMES)));
  set("firstParentOnly", maybe(() => random() < 0.5));
  set("showMerges", maybe(() => random() < 0.5));
  set("maxCount", maybe(() => Math.floor(random() * 2000)));
  const real: Record<string, unknown> = { ...filter };
  delete real.sinceMs;
  delete real.untilMs;
  if (filter.sinceMs !== undefined) real.since = new Date(filter.sinceMs as number);
  if (filter.untilMs !== undefined) real.until = new Date(filter.untilMs as number);
  return { filter, options: JSON.parse(JSON.stringify(buildLogOptionsFromFilter(real))) as unknown };
});

const TEXTS = ["", "fix", "fix(core): a.b", "^fix|^feat", "a|b", "über-café", "x\\y", "[z]{1}", "😀 smile", " lead and trail ", "$^", "(", "a.b*c+d?e"];
const patterns = TEXTS.flatMap((text) =>
  [0, 1, 2, 3, 4, 5, 6, 7].map((bits) => {
    const options = { matchCase: (bits & 1) !== 0, wholeWord: (bits & 2) !== 0, regex: (bits & 4) !== 0 };
    return { text, options, pattern: buildTextPattern(text, options), isDefault: isDefaultTextMatch(options) };
  }),
);

writeFileSync(join(here, "cases.json"), JSON.stringify({ filters, patterns }));
console.log(`filters=${filters.length} patterns=${patterns.length}`);
