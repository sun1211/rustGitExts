/** Parses `git worktree list --porcelain -z` output. Original: worktree parsing in `GitModule`. */
import { tryParseObjectId } from "../../domain/primitives.js";
import type { Worktree } from "../../domain/models/submodule.js";

interface MutableWorktree {
  path: string;
  headObjectId: string | undefined;
  branch: string | undefined;
  isBare: boolean;
  isDetached: boolean;
  isLocked: boolean;
  lockReason: string | undefined;
  isPrunable: boolean;
  pruneReason: string | undefined;
}

function newWorktree(): MutableWorktree {
  return {
    path: "",
    headObjectId: undefined,
    branch: undefined,
    isBare: false,
    isDetached: false,
    isLocked: false,
    lockReason: undefined,
    isPrunable: false,
    pruneReason: undefined,
  };
}

function finish(w: MutableWorktree): Worktree {
  return {
    path: w.path,
    headObjectId: tryParseObjectId(w.headObjectId),
    branch: w.branch,
    isBare: w.isBare,
    isDetached: w.isDetached,
    isLocked: w.isLocked,
    lockReason: w.lockReason,
    isPrunable: w.isPrunable,
    pruneReason: w.pruneReason,
  };
}

const BRANCH_REF_PREFIX = "refs/heads/";

/** Porcelain records are blank-line separated (with `-z`, records are separated by two NULs; we normalize both). */
export function parseWorktreeListOutput(text: string): readonly Worktree[] {
  const normalized = text.replaceAll("\0", "\n");
  const worktrees: Worktree[] = [];
  let current: MutableWorktree | undefined;

  function flush(): void {
    if (current !== undefined && current.path.length > 0) {
      worktrees.push(finish(current));
    }
    current = undefined;
  }

  for (const rawLine of normalized.split("\n")) {
    const line = rawLine;
    if (line.length === 0) {
      flush();
      continue;
    }
    if (current === undefined) {
      current = newWorktree();
    }
    const spaceIndex = line.indexOf(" ");
    const key = spaceIndex === -1 ? line : line.slice(0, spaceIndex);
    const value = spaceIndex === -1 ? "" : line.slice(spaceIndex + 1);
    switch (key) {
      case "worktree":
        current.path = value;
        break;
      case "HEAD":
        current.headObjectId = value;
        break;
      case "branch":
        current.branch = value.startsWith(BRANCH_REF_PREFIX) ? value.slice(BRANCH_REF_PREFIX.length) : value;
        break;
      case "bare":
        current.isBare = true;
        break;
      case "detached":
        current.isDetached = true;
        break;
      case "locked":
        current.isLocked = true;
        current.lockReason = value.length > 0 ? value : undefined;
        break;
      case "prunable":
        current.isPrunable = true;
        current.pruneReason = value.length > 0 ? value : undefined;
        break;
      default:
        break;
    }
  }
  flush();
  return worktrees;
}
