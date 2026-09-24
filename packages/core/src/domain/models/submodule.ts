import type { ObjectId } from "../primitives.js";
import type { RelativePath } from "../primitives.js";

/**
 * The status of a submodule as reported by `git submodule status` (Original: `SubmoduleStatus`).
 * - `not-initialized`: listed in `.gitmodules` but `git submodule update --init` hasn't run (`-` prefix)
 * - `different-commit`: checked out at a different commit than the superproject records (`+` prefix)
 * - `merge-conflicts`: has unresolved merge conflicts (`U` prefix)
 * - `up-to-date`: matches the superproject's recorded commit (no prefix)
 */
export type SubmoduleState = "not-initialized" | "up-to-date" | "different-commit" | "merge-conflicts";

/** A submodule entry from `.gitmodules` plus its live status. */
export interface Submodule {
  readonly name: string;
  readonly path: RelativePath;
  readonly url: string | undefined;
  readonly state: SubmoduleState;
  readonly commitId: ObjectId;
  /** The commit the superproject expects, when it differs from `commitId`. */
  readonly expectedCommitId: ObjectId | undefined;
  /** True when the submodule's own working tree has uncommitted changes. */
  readonly isDirty: boolean;
}

/** A `git worktree list` entry (Original: `Worktree`). */
export interface Worktree {
  readonly path: string;
  readonly headObjectId: ObjectId | undefined;
  readonly branch: string | undefined;
  readonly isBare: boolean;
  readonly isDetached: boolean;
  readonly isLocked: boolean;
  readonly lockReason: string | undefined;
  readonly isPrunable: boolean;
  readonly pruneReason: string | undefined;
}
