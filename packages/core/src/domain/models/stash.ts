import type { ObjectId } from "../primitives.js";

/** A `git stash list` entry (Original: represented as a `GitRevision` with `ReflogSelector` set). */
export interface Stash {
  readonly index: number;
  /** e.g. `"stash@{0}"`. */
  readonly reflogSelector: string;
  readonly message: string;
  readonly objectId: ObjectId;
}
