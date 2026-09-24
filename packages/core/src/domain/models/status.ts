import type { ObjectId } from "../primitives.js";
import type { RelativePath } from "../primitives.js";
import { toRelativePath } from "../primitives.js";

/**
 * Whether a changed file can be staged (worktree→index), is already staged, or the status doesn't
 * apply (a normal, already-committed diff). Original: `StagedStatus` enum → `as const` union (§7).
 */
export type StagedStatus = "unset" | "none" | "work-tree" | "index" | "unknown";

/** A single changed/tracked file entry from status or diff output. Original: `GitItemStatus`. */
export interface GitItemStatus {
  readonly name: string;
  readonly oldName: string | undefined;
  readonly path: RelativePath;
  readonly errorMessage: string | undefined;
  readonly treeId: ObjectId | undefined;
  readonly renameCopyPercentage: string | undefined;
  readonly staged: StagedStatus;
  readonly isTracked: boolean;
  readonly isDeleted: boolean;
  /** For files: the content changed. For submodules: the pointed-at commit changed. */
  readonly isChanged: boolean;
  readonly isNew: boolean;
  readonly isIgnored: boolean;
  readonly isRenamed: boolean;
  readonly isCopied: boolean;
  readonly isUnmerged: boolean;
  readonly isAssumeUnchanged: boolean;
  readonly isSkipWorktree: boolean;
  readonly isSubmodule: boolean;
  /** Submodule has its own uncommitted changes (parsed from status porcelain v2 when available). */
  readonly isDirty: boolean;
  /** Not a real git item — a marker row (e.g. "nothing changed") rather than parsed status. */
  readonly isStatusOnly: boolean;
  /** Computed by `git range-diff`, not native git status. */
  readonly isRangeDiff: boolean;
}

/**
 * Computes the parent-directory `RelativePath` for a status entry's `name`
 * (Original: GitItemStatus.Name setter → GetPathEndIndex).
 */
export function computeItemStatusPath(name: string): RelativePath {
  if (name.length === 0) {
    return toRelativePath("");
  }
  // A trailing "/" (directory entries) doesn't count as the split point; look one char earlier.
  const lastIndex = name.length - 1;
  const startIndex = name[lastIndex] === "/" ? lastIndex - 1 : lastIndex;
  const slashIndex = name.lastIndexOf("/", startIndex);
  return toRelativePath(slashIndex >= 0 ? name.slice(0, slashIndex) : "");
}

/** True when the item was added in this (artificial or real) commit. */
export function isItemAdded(status: GitItemStatus): boolean {
  return status.isNew || status.isCopied;
}

/** True when the item is yet to be committed (belongs to WorkTree or Index). */
export function isItemUncommitted(status: GitItemStatus): boolean {
  return status.staged === "work-tree" || status.staged === "index";
}

/** True when the item is both newly added and not yet committed. */
export function isItemUncommittedAdded(status: GitItemStatus): boolean {
  return isItemUncommitted(status) && isItemAdded(status);
}

/**
 * Returns a copy of `status` as if the two sides of the diff were swapped
 * (Original: GitItemStatus.InvertStatus).
 */
export function invertItemStatus(status: GitItemStatus): GitItemStatus {
  const invertedName = status.isRenamed ? (status.oldName ?? "") : status.name;
  return {
    ...status,
    name: invertedName,
    oldName: status.isRenamed ? status.name : status.oldName,
    path: computeItemStatusPath(invertedName),
    isNew: status.isDeleted,
    isDeleted: status.isNew,
  };
}

/** Orders two entries by `name`, then `oldName` (Original: GitItemStatus.CompareName). */
export function compareItemStatusName(a: GitItemStatus, b: GitItemStatus): number {
  const byName = a.name.localeCompare(b.name);
  if (byName !== 0) {
    return byName;
  }
  return (a.oldName ?? "").localeCompare(b.oldName ?? "");
}
