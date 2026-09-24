import type { ObjectId } from "../primitives.js";

/** One line of `git blame --porcelain` output (Original: `GitBlameLine`/`GitBlameParser`). */
export interface BlameLine {
  readonly objectId: ObjectId;
  readonly originalLineNumber: number;
  readonly finalLineNumber: number;
  readonly author: string;
  readonly authorMail: string;
  /** Unix seconds. */
  readonly authorTime: number;
  readonly authorTimeZone: string;
  readonly summary: string;
  /** True for the synthetic boundary commit `git blame` reports past a shallow clone's root. */
  readonly isBoundary: boolean;
  readonly content: string;
}
