/**
 * Exports `$SRC` diff-model results to `fixtures/diff/cases.json` (P2-02).
 * Run from `packages/core`:  pnpm exec vite-node ../../fixtures/diff/export.ts
 * Each case = a unified diff text (seeded random: headers, hunks, markers, CRLF, unicode, junk), what
 * `parseUnifiedDiff` + `countDiffChanges` produced, and for several line selections what `buildPartialPatch` produced.
 * Left out on purpose: content lines that look like file headers (`--- x` / `+++ y` inside a hunk), where the Rust port
 * deliberately differs from `$SRC` (see libs/diff-model unit test `..._header_lookalike_content`).
 */
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { countDiffChanges, parseUnifiedDiff } from "../../packages/core/src/features/diff/diff-line-model.js";
import { buildPartialPatch } from "../../packages/core/src/features/patches/patch-builder.js";

const here = dirname(fileURLToPath(import.meta.url));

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
const random = prng(1217);
const int = (n: number): number => Math.floor(random() * n);
const pick = <T>(items: readonly T[]): T => items[int(items.length)] as T;

// Never starts with `-- ` or `++ ` (those would read as file headers); the rest is as nasty as it gets.
const CONTENT = ["", "line", "  indented", "\ttab", "a\r", "\r", "über café", "😀", "x = 1;", "# heading", "@@ -1 +1 @@", "\\ not a marker?", "diff --git a/x b/x", "Binary", "- dash", "+ plus", "trailing space ", "{", "--", "++"];
const PATHS = ["file.txt", "src/main.rs", "dir with space/a b.txt", "ünï/cödé.md", "a/b/c", "x", "a/"];

function hunkText(): { lines: string[]; oldCount: number; newCount: number } {
  const lines: string[] = [];
  let oldCount = 0;
  let newCount = 0;
  const total = 1 + int(8);
  for (let i = 0; i < total; i += 1) {
    const roll = random();
    if (roll < 0.35) {
      lines.push(` ${pick(CONTENT)}`);
      oldCount += 1;
      newCount += 1;
    } else if (roll < 0.65) {
      lines.push(`-${pick(CONTENT)}`);
      oldCount += 1;
    } else if (roll < 0.95) {
      lines.push(`+${pick(CONTENT)}`);
      newCount += 1;
    } else {
      lines.push("\\ No newline at end of file");
    }
    // A bare empty context line (some git versions trim the trailing space)
    if (random() < 0.05) {
      lines.push("");
      oldCount += 1;
      newCount += 1;
    }
  }
  return { lines, oldCount, newCount };
}

function makeDiff(): string {
  const kind = int(10);
  if (kind === 0) return pick(["", "\n", "junk\nmore junk", "Binary files a/x and b/x differ\n", "GIT binary patch\nliteral 0\n"]);
  const path = pick(PATHS);
  const out: string[] = [];
  if (random() < 0.7) out.push(`diff --git a/${path} b/${path}`, "index 1234567..89abcde 100644");
  const isNew = kind === 1;
  const isDeleted = kind === 2;
  if (kind !== 3) {
    out.push(isNew ? "--- /dev/null" : `--- a/${path}`);
    out.push(isDeleted ? "+++ /dev/null" : `+++ b/${path}`);
  }
  let oldStart = 1 + int(20);
  let newStart = oldStart;
  const hunks = random() < 0.1 ? 0 : 1 + int(4);
  for (let h = 0; h < hunks; h += 1) {
    const { lines, oldCount, newCount } = hunkText();
    // Counts: usually exact (with ",1" omitted like git does), sometimes wrong (the parser must still cope)
    const wrong = random() < 0.15 ? 1 + int(3) : 0;
    const oc = oldCount + wrong;
    const nc = newCount;
    const oldPart = oc === 1 ? `${oldStart}` : `${oldStart},${oc}`;
    const newPart = nc === 1 ? `${newStart}` : `${newStart},${nc}`;
    out.push(`@@ -${oldPart} +${newPart} @@${random() < 0.3 ? " function name()" : ""}`, ...lines);
    oldStart += oldCount + int(10);
    newStart += newCount + int(10);
  }
  return out.join("\n") + (random() < 0.8 ? "\n" : "");
}

const cases = Array.from({ length: 400 }, () => {
  const text = makeDiff();
  const diff = parseUnifiedDiff(text);
  const selections = [
    () => true,
    () => false,
    () => random() < 0.5,
    () => random() < 0.5,
    () => random() < 0.2,
    () => random() < 0.8,
  ].map((make) => {
    // Decide the selection up front so it can be exported as data
    const chosen: string[] = [];
    diff.hunks.forEach((hunk, h) => hunk.lines.forEach((_, l) => (make() ? chosen.push(`${h}:${l}`) : undefined)));
    const set = new Set(chosen);
    // Rust fixes one $SRC defect: a `\ No newline` marker after an added line the selection drops is left behind and git
    // then refuses the patch. Such selections are not part of the equality check (real git checks them instead).
    const dropsMarker = diff.hunks.some((hunk, h) => hunk.lines.some((line, l) => line.kind === "added" && !set.has(`${h}:${l}`) && hunk.lines[l + 1]?.kind === "no-newline"));
    if (dropsMarker) return undefined;
    const patch = buildPartialPatch(diff, { path: "fallback/path.txt" }, (h, l) => set.has(`${h}:${l}`));
    return { selected: chosen, patch: patch ?? null };
  }).filter((selection) => selection !== undefined);
  return { text, parsed: JSON.parse(JSON.stringify(diff)) as unknown, counts: countDiffChanges(diff), selections };
});

writeFileSync(join(here, "cases.json"), JSON.stringify({ cases }));
console.log(`cases=${cases.length} withPatch=${cases.filter((c) => c.selections.some((s) => s.patch !== null)).length}`);
