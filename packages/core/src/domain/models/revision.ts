import type { ObjectId } from "../primitives.js";
import { isArtificialObjectId } from "../primitives.js";
import type { GitRef } from "./refs.js";

/**
 * A single revision (commit, or an artificial WorkTree/Index/stash row).
 * Original: `GitRevision` (GitUIPluginInterfaces).
 */
export interface GitRevision {
  readonly objectId: ObjectId;
  readonly refs: readonly GitRef[];
  /** `undefined` when parents have not been read yet (distinct from an empty array = no parents). */
  readonly parentIds: readonly ObjectId[] | undefined;
  readonly treeId: ObjectId | undefined;
  readonly author: string | undefined;
  readonly authorEmail: string | undefined;
  /** Unix seconds; 0 means "not set" (Original: AuthorUnixTime → DateTime.MaxValue sentinel). */
  readonly authorUnixTime: number;
  readonly committer: string | undefined;
  readonly committerEmail: string | undefined;
  readonly commitUnixTime: number;
  readonly subject: string;
  /** Full message excluding notes. `undefined` when not loaded and the message is multi-line. */
  readonly body: string | undefined;
  readonly hasMultiLineMessage: boolean;
  /**
   * `body` holds only the first lines of the message (a list page trimmed by `previewRevisionBody`);
   * read the commit itself for the full text. Absent/false = `body` is complete (or not loaded).
   */
  readonly isBodyTruncated?: boolean;
  /** `undefined` = not loaded yet; `""` = loaded and empty (Original: GitRevision.Notes). */
  readonly notes: string | undefined;
  readonly isAutostash: boolean;
  /** Set for stash entries, e.g. `"stash@{0}"` (Original: ReflogSelector). */
  readonly reflogSelector: string | undefined;
}

const SHA1_HASH_PATTERN = /^[a-f\d]{40}$/;

/** True when `id` is one of the 40-char-hex full SHA-1 forms git accepts (not necessarily valid ObjectId brand). */
export function isFullSha1Hash(id: string): boolean {
  return SHA1_HASH_PATTERN.test(id);
}

/** True for the WorkTree/Index/CombinedDiff synthetic rows shown above real commits. */
export function isArtificialRevision(revision: GitRevision): boolean {
  return isArtificialObjectId(revision.objectId);
}

/** True for a stash entry (Original: GitRevision.IsStash — reflogSelector is set). */
export function isStashRevision(revision: GitRevision): boolean {
  return revision.reflogSelector !== undefined;
}

/** True when the revision has at least one parent (Original: GitRevision.HasParent). */
export function hasParent(revision: GitRevision): boolean {
  return (revision.parentIds?.length ?? 0) > 0;
}

/** The first parent id, or `undefined` for a root commit / not-yet-loaded parents. */
export function getFirstParentId(revision: GitRevision): ObjectId | undefined {
  return revision.parentIds?.[0];
}

/**
 * The body text to show: the stored body, or the subject when the message is a single line
 * (Original: GitRevision.Body getter — bodies aren't stored for every revision to save memory).
 */
export function getRevisionBody(revision: GitRevision): string | undefined {
  if (revision.body !== undefined) {
    return revision.body;
  }
  return revision.hasMultiLineMessage ? undefined : revision.subject;
}

/** Lines and characters a list page keeps of each message: enough for the grid's hover preview. */
export const BODY_PREVIEW_MAX_LINES = 8;
export const BODY_PREVIEW_MAX_CHARS = 800;

/**
 * `revision` with its body cut to a short preview (flagged `isBodyTruncated` when anything was cut).
 * A history page carries thousands of revisions and their full messages were most of its size
 * (11 of 17 MB for 6000 rows of a large repository), all of it sent to the renderer on every load;
 * views that need the whole message read that one commit when asked (see `isBodyTruncated`).
 */
export function previewRevisionBody(revision: GitRevision): GitRevision {
  const body = revision.body;
  if (body === undefined) {
    return revision;
  }
  // Cut at the line limit first, then at the character limit, whichever is shorter
  let end = 0;
  for (let line = 0; line < BODY_PREVIEW_MAX_LINES && end !== -1; line += 1) {
    end = body.indexOf("\n", line === 0 ? 0 : end + 1);
  }
  const lineCut = end === -1 ? body.length : end;
  const cut = Math.min(lineCut, BODY_PREVIEW_MAX_CHARS);
  if (cut >= body.length) {
    return revision;
  }
  return { ...revision, body: body.slice(0, cut), isBodyTruncated: true };
}

/**
 * The author date as a `Date`, or `undefined` when unset.
 * Deviation from the original (`DateTime.MaxValue` sentinel): `undefined` is the convention (§7).
 */
export function getAuthorDate(revision: GitRevision): Date | undefined {
  return revision.authorUnixTime === 0 ? undefined : new Date(revision.authorUnixTime * 1000);
}

/** The commit date as a `Date`, or `undefined` when unset. */
export function getCommitDate(revision: GitRevision): Date | undefined {
  return revision.commitUnixTime === 0 ? undefined : new Date(revision.commitUnixTime * 1000);
}
