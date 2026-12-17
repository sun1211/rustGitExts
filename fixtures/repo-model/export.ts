/**
 * Exports `$SRC` repo-model results to `fixtures/repo-model/cases.json` (P2-06).
 * Run from `packages/core`:  pnpm exec vite-node ../../fixtures/repo-model/export.ts
 * Sections: ids (normalizeRepoId), targets (folderNameOf / joinFolderPath / name problem / resolveRepositoryTarget),
 * histories (decode/encode + every mutator + getRecentRepos over seeded stored texts), todos (buildRebaseTodo +
 * validateRebaseTodo), same (isSameData over seeded JSON pairs), reasons.
 */
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { isSameData } from "../../packages/core/src/features/data/same-data.js";
import { buildRebaseTodo, validateRebaseTodo, REBASE_ACTIONS } from "../../packages/core/src/features/rebase-todo/todo.js";
import { dependencyOf, isHistoryAffecting, toRepoChangedReason } from "../../packages/core/src/features/repo-changed/reasons.js";
import {
  decodeRepoHistory, encodeRepoHistory, getRecentRepos, recordRepoOpened, removeRepoFromHistory, renameRepoCategory, setRepoCategory, setRepoFavorite,
} from "../../packages/core/src/features/repo-history/history.js";
import { isSameRepoId, normalizeRepoId } from "../../packages/core/src/features/repo-id.js";
import { folderNameOf, getRepositoryNameProblem, joinFolderPath, resolveRepositoryTarget } from "../../packages/core/src/features/repository-target.js";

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
const random = prng(2027);
const int = (n: number): number => Math.floor(random() * n);
const pick = <T>(items: readonly T[]): T => items[int(items.length)] as T;

// Path-like pieces: separators of both kinds, drives, spaces, BOM, NEL, astral, controls, Windows-reserved characters
const PIECES = ["/", "\\", "//", "\\\\", "C:", "c:", "C:\\", "work", "app", "my app", " ", "  ", "\u00a0", "\ufeff", "\u0085", "é", "работа", "😀", ".", "..", "a:b", "a*b", "a?b", "a<b", "q\"b", "a|b", "\u0007", "\u001f", "\r", "\n", "\u180e", "\t", "x.git", ".github", "a.", "CD:"];
function pathLike(): string {
  const count = 1 + int(5);
  let out = "";
  for (let i = 0; i < count; i += 1) out += pick(PIECES);
  return out;
}

const ids = Array.from({ length: 400 }, pathLike).map((value) => ({ value, normalized: normalizeRepoId(value) }));
const idPairs = Array.from({ length: 150 }, () => {
  const a = pathLike();
  const b = random() < 0.5 ? a + pick(["", "/", "\\", "//"]) : pathLike();
  return { a, b, same: isSameRepoId(a, b) };
});

const targets = Array.from({ length: 500 }, () => {
  const location = random() < 0.1 ? "" : pathLike();
  const typed = random() < 0.5 ? undefined : random() < 0.1 ? "" : pathLike();
  return {
    location,
    typedName: typed,
    folderName: folderNameOf(location),
    joined: joinFolderPath(location, typed ?? ""),
    nameProblem: getRepositoryNameProblem(typed ?? location) ?? null,
    target: { ...resolveRepositoryTarget(location, typed), problem: resolveRepositoryTarget(location, typed).problem ?? null },
  };
});

// Stored history texts: valid entries, bad entries, unknown keys, floats, nulls
const TEXTS = ["/a", "/b", "/c", "", "é", "😀 path", "C:\\x"];
const CATS = ["Work", "OSS", "", "é", "Work "];
function storedEntry(): unknown {
  const roll = random();
  const base: Record<string, unknown> = { path: pick(TEXTS), isFavorite: random() < 0.4, lastOpenedAt: random() < 0.2 ? int(1000) + 0.5 : int(20) };
  if (roll < 0.25) base["category"] = pick(CATS);
  if (roll >= 0.25 && roll < 0.35) base["future"] = { nested: [1, "x", null] };
  if (roll >= 0.35 && roll < 0.4) base["category"] = null;
  if (roll >= 0.4 && roll < 0.45) base["category"] = 3;
  if (roll >= 0.45 && roll < 0.5) base["path"] = 5;
  if (roll >= 0.5 && roll < 0.55) base["isFavorite"] = "yes";
  if (roll >= 0.55 && roll < 0.58) base["lastOpenedAt"] = "1";
  if (roll >= 0.58 && roll < 0.6) return pick([null, 1, "x", [], [1]]);
  return base;
}
const storedTexts: (string | null)[] = [null, "", "not json", "{}", "[]", "null", "[1,2,3]", '[{"path":"/a"}]'];
for (let i = 0; i < 120; i += 1) storedTexts.push(JSON.stringify(Array.from({ length: int(8) }, storedEntry)));

const histories = storedTexts.map((text) => {
  const decoded = decodeRepoHistory(text === null ? undefined : text);
  const path = pick(TEXTS);
  const category = random() < 0.3 ? undefined : pick(CATS);
  const now = random() < 0.3 ? 1000 + int(100) + 0.25 : 100 + int(900);
  const from = pick(CATS);
  const to = pick(CATS);
  const limit = int(10);
  const flag = random() < 0.5;
  return {
    text,
    decoded: encodeRepoHistory(decoded),
    path, category: category ?? null, now, from, to, limit, flag,
    recorded: encodeRepoHistory(recordRepoOpened(decoded, path, now)),
    removed: encodeRepoHistory(removeRepoFromHistory(decoded, path)),
    categorised: encodeRepoHistory(setRepoCategory(decoded, path, category)),
    renamed: encodeRepoHistory(renameRepoCategory(decoded, from, to)),
    favorited: encodeRepoHistory(setRepoFavorite(decoded, path, flag)),
    recent: encodeRepoHistory(getRecentRepos(decoded, limit)),
  };
});

const SUBJECTS = ["", "x", "multi\nline", "cr\r\nlf", "\r\n\r\n", "é 😀", "a\rb\n\nc", " lead", "trail "];
const MESSAGE_FILES = ["/tmp/m", "C:\\tmp\\m", "/it's/m", "a'b\\c'd", "", "/tmp/with space/m 1"];
const todos = Array.from({ length: 200 }, () => {
  const entries = Array.from({ length: int(7) }, (_, index) => ({ action: pick(REBASE_ACTIONS), objectId: `id${index}${pick(["", "f0"])}`, subject: pick(SUBJECTS) }));
  const file = pick(MESSAGE_FILES);
  return { entries, file, text: buildRebaseTodo(entries, (index) => `${file}${index}`), problem: validateRebaseTodo(entries) ?? null };
});

function value(depth: number): unknown {
  const roll = random();
  if (depth > 2 || roll < 0.45) return pick([null, true, false, 0, 1, 1.5, -2, "", "a", "é", "1", 1e21]);
  if (roll < 0.7) return Array.from({ length: int(4) }, () => value(depth + 1));
  const record: Record<string, unknown> = {};
  for (let i = int(4); i > 0; i -= 1) record[pick(["a", "b", "c", "é", ""])] = value(depth + 1);
  return record;
}
const same = Array.from({ length: 500 }, () => {
  const a = value(0);
  // Half of the pairs are copies (maybe with one leaf changed), half unrelated
  const roll = random();
  const b = roll < 0.4 ? structuredClone(a) : roll < 0.7 ? [structuredClone(a)].flat() : value(0);
  return { a, b, same: isSameData(a, b) };
});

const reasonInputs: unknown[] = ["operation", "watcher", "worktree", "config", "focus", "manual", "Operation", "", " manual", 3, null, true, ["manual"], { reason: "manual" }];
const reasons = reasonInputs.map((input) => {
  const reason = toRepoChangedReason(input);
  return { input, reason: reason ?? null, dependency: reason === undefined ? null : dependencyOf(reason), history: reason === undefined ? null : isHistoryAffecting(reason) };
});

writeFileSync(join(here, "cases.json"), JSON.stringify({ ids, idPairs, targets, histories, todos, same, reasons }));
console.log(`ids=${ids.length} pairs=${idPairs.length} targets=${targets.length} histories=${histories.length} todos=${todos.length} same=${same.length} reasons=${reasons.length}`);
