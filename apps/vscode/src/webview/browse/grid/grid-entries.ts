/**
 * The pure half of the revision grid: which rows exist (commits plus the two working-tree rows), how the
 * selection moves (click, Ctrl/Cmd, Shift, keys), what each row hands to VS Code's native context menu, and
 * the find-in-list match. Kept free of React so every rule is unit-tested.
 */
import type { GridRowModel } from "../../../shared/service-contract.js";

/** The working-tree rows' ids (never a hex id, so no command mistakes them for a commit). */
export const WORKTREE_ID = "worktree";
export const INDEX_ID = "index";

/** One row of the virtual list: the "Uncommitted changes" row, the "Staged changes" row, or a commit. */
export type GridEntry =
  | { readonly kind: "worktree"; readonly fileCount: number }
  | { readonly kind: "index"; readonly fileCount: number }
  | { readonly kind: "commit"; readonly row: GridRowModel };

export function entryId(entry: GridEntry): string {
  switch (entry.kind) {
    case "worktree":
      return WORKTREE_ID;
    case "index":
      return INDEX_ID;
    case "commit":
      return entry.row.id;
  }
}

/**
 * The commits with the working-tree rows slotted directly above the checked-out commit, wherever it sorts in
 * the list (commits can be date-ordered across branches, so HEAD isn't always first): "Uncommitted changes"
 * for unstaged work, then "Staged changes" for the index, as the desktop's `buildGridRows`. Without HEAD among
 * the loaded rows they go on top. The reflog has neither (its entries are not the checked-out history).
 */
/**
 * Each row's entry, made once: a page that keeps the rows already loaded then keeps their entries too,
 * so the memoized grid rows showing them are not rendered again when a page loads below them.
 */
const commitEntries = new WeakMap<GridRowModel, GridEntry>();

function toCommitEntry(row: GridRowModel): GridEntry {
  let entry = commitEntries.get(row);
  if (entry === undefined) {
    entry = { kind: "commit", row };
    commitEntries.set(row, entry);
  }
  return entry;
}

export function buildEntries(
  rows: readonly GridRowModel[],
  counts: { readonly unstaged: number; readonly staged: number },
  headId: string | undefined,
  showWorkingRows = true,
): readonly GridEntry[] {
  const commits = rows.map(toCommitEntry);
  const working: GridEntry[] = [];
  if (showWorkingRows && counts.unstaged > 0) {
    working.push({ kind: "worktree", fileCount: counts.unstaged });
  }
  if (showWorkingRows && counts.staged > 0) {
    working.push({ kind: "index", fileCount: counts.staged });
  }
  if (working.length === 0) {
    return commits;
  }
  const headIndex = rows.findIndex((row) => row.id === headId);
  const insertAt = Math.max(0, headIndex);
  return [...commits.slice(0, insertAt), ...working, ...commits.slice(insertAt)];
}

// ---- Selection ----

export interface SelectionChange {
  readonly ids: readonly string[];
  /** The row a later Shift+click extends from. */
  readonly anchor: string;
}

/**
 * The selection after a click, as the desktop grid: plain click selects one row, Ctrl/Cmd toggles a row, Shift
 * selects the range from the anchor. The clicked row becomes primary (first), so the details follow it.
 */
export function clickSelection(
  entries: readonly GridEntry[],
  selected: readonly string[],
  anchor: string | undefined,
  clicked: string,
  modifiers: { readonly toggle: boolean; readonly range: boolean },
): SelectionChange {
  if (modifiers.range && anchor !== undefined) {
    const ids = entries.map(entryId);
    const from = ids.indexOf(anchor);
    const to = ids.indexOf(clicked);
    if (from !== -1 && to !== -1) {
      const [low, high] = from < to ? [from, to] : [to, from];
      const range = ids.slice(low, high + 1);
      // The clicked row is primary; the rest keep the grid's order
      return { ids: [clicked, ...range.filter((id) => id !== clicked)], anchor };
    }
  }
  if (modifiers.toggle) {
    if (selected.includes(clicked)) {
      const rest = selected.filter((id) => id !== clicked);
      // The last row cannot be toggled off: something always stays selected
      return rest.length === 0 ? { ids: [clicked], anchor: clicked } : { ids: rest, anchor: clicked };
    }
    return { ids: [clicked, ...selected], anchor: clicked };
  }
  return { ids: [clicked], anchor: clicked };
}

/** Index the arrow/Home/End/Page keys move the selection to; `undefined` for any other key. */
export function keyTarget(key: string, current: number, total: number, page: number): number | undefined {
  if (total === 0) {
    return undefined;
  }
  const last = total - 1;
  switch (key) {
    case "ArrowDown":
      return Math.min(last, current + 1);
    case "ArrowUp":
      return Math.max(0, current - 1);
    case "PageDown":
      return Math.min(last, current + page);
    case "PageUp":
      return Math.max(0, current - page);
    case "Home":
      return 0;
    case "End":
      return last;
    default:
      return undefined;
  }
}

/** Selected commits only (the working-tree rows are not commits), primary first. */
export function selectedCommitIds(selected: readonly string[]): readonly string[] {
  return selected.filter((id) => id !== WORKTREE_ID && id !== INDEX_ID);
}

/**
 * Two selected commits as a range in history order: older → newer, by their position in the grid (newer rows
 * come first). `undefined` unless exactly two commits are selected.
 */
export function selectedRange(
  entries: readonly GridEntry[],
  selected: readonly string[],
): { readonly fromId: string; readonly toId: string } | undefined {
  const commits = selectedCommitIds(selected);
  const [first, second] = commits;
  if (commits.length !== 2 || first === undefined || second === undefined) {
    return undefined;
  }
  const ids = entries.map(entryId);
  return ids.indexOf(first) < ids.indexOf(second)
    ? { fromId: second, toId: first }
    : { fromId: first, toId: second };
}

// ---- Native context menu (`data-vscode-context`) ----

/**
 * What a row hands to VS Code's `webview/context` menu: the section (one commit, several, a working-tree row)
 * plus the flags the manifest's `when` clauses read (contributions-spec §4), and the ids the command gets.
 */
export function contextData(
  entry: GridEntry,
  selected: readonly string[],
  currentBranch: string | undefined,
  headId: string | undefined,
): Record<string, unknown> {
  if (entry.kind !== "commit") {
    return {
      webviewSection: entry.kind === "worktree" ? "grid.artificial" : "grid.index",
      preventDefaultContextMenuItems: true,
    };
  }
  const row = entry.row;
  const commits = selectedCommitIds(selected);
  // Right-clicking inside a multi-selection acts on all of it; anywhere else on that one row
  const isMulti = commits.length > 1 && commits.includes(row.id);
  const locals = row.refs.filter((ref) => ref.kind === "local");
  const remotes = row.refs.filter((ref) => ref.kind === "remote" && !ref.name.endsWith("/HEAD"));
  return {
    webviewSection: isMulti ? "grid.commit.multi" : "grid.commit",
    id: row.id,
    ...(isMulti ? { ids: commits } : {}),
    hasLocalBranch: locals.length > 0,
    hasOtherLocalBranch: locals.some((ref) => ref.name !== currentBranch),
    hasOtherBranch: locals.some((ref) => ref.name !== currentBranch) || remotes.length > 0,
    hasTag: row.refs.some((ref) => ref.kind === "tag"),
    hasRef: row.refs.some((ref) => ref.kind === "local" || ref.kind === "remote" || ref.kind === "tag"),
    isHead: row.id === headId,
    isMerge: row.parentIds.length > 1,
    preventDefaultContextMenuItems: true,
  };
}

// ---- Find in list ----

/** The desktop's find: subject or author contains the text (any case), or the id starts with it. */
export function matchesFind(row: GridRowModel, needle: string): boolean {
  const text = needle.trim().toLowerCase();
  if (text.length === 0) {
    return false;
  }
  return (
    row.subject.toLowerCase().includes(text) ||
    row.author.toLowerCase().includes(text) ||
    row.id.startsWith(text)
  );
}

/** The next matching commit after (`direction` 1) or before (-1) `start`, wrapping around; `undefined` if none. */
export function findNext(
  entries: readonly GridEntry[],
  start: number,
  needle: string,
  direction: 1 | -1,
): number | undefined {
  const count = entries.length;
  for (let step = 1; step <= count; step += 1) {
    const index = (start + direction * step + count * 2) % count;
    const entry = entries[index];
    if (entry?.kind === "commit" && matchesFind(entry.row, needle)) {
      return index;
    }
  }
  return undefined;
}

// ---- Navigation ----

/** Parent, child (a loaded commit having it as a parent) or HEAD of the primary selection, as the desktop. */
export function navigationTarget(
  entries: readonly GridEntry[],
  primary: string | undefined,
  to: "parent" | "child" | "head",
  headId: string | undefined,
): string | undefined {
  if (to === "head") {
    return headId;
  }
  const commits = entries.flatMap((entry) => (entry.kind === "commit" ? [entry.row] : []));
  const row = commits.find((candidate) => candidate.id === primary);
  if (row === undefined) {
    return undefined;
  }
  if (to === "parent") {
    return row.parentIds[0];
  }
  return commits.find((candidate) => candidate.parentIds.includes(row.id))?.id;
}
