import type { ObjectId } from "../primitives.js";
import type { RelativePath } from "../primitives.js";

/** One side of a 3-way merge conflict, from an index stage 1/2/3 entry. */
export interface ConflictedFile {
  readonly objectId: ObjectId;
  /** Octal file mode string, e.g. `"100644"`. */
  readonly mode: string;
}

/**
 * One unresolved conflict (Original: conflict listing in `MergeConflictHandler`).
 * `base` is the common ancestor (stage 1); `local`/`remote` are the two sides being merged
 * (stage 2/3). Any side can be missing (e.g. add/add or delete/modify conflicts).
 */
export interface Conflict {
  readonly filename: RelativePath;
  readonly base: ConflictedFile | undefined;
  readonly local: ConflictedFile | undefined;
  readonly remote: ConflictedFile | undefined;
}

export function hasConflictBase(conflict: Conflict): boolean {
  return conflict.base !== undefined;
}
