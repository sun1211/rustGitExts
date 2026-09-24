import type { ObjectId } from "../primitives.js";

/** The kind of a ref, determined from its `refs/...` prefix (Original: GitRefType). */
export type RefKind = "head" | "remote" | "tag" | "stash" | "bisect" | "bisect-good" | "bisect-bad" | "other";

const REFS_HEADS_PREFIX = "refs/heads/";
const REFS_REMOTES_PREFIX = "refs/remotes/";
const REFS_TAGS_PREFIX = "refs/tags/";
const REFS_STASH_PREFIX = "refs/stash";
const REFS_BISECT_GOOD_PREFIX = "refs/bisect/good";
const REFS_BISECT_BAD_PREFIX = "refs/bisect/bad";
const REFS_BISECT_PREFIX = "refs/bisect/";
const TAG_DEREFERENCE_SUFFIX = "^{}";

/**
 * A single git ref (branch, remote branch, tag, stash, or bisect marker).
 * Original: `GitRef` (GitCommands). `mergeWith`/`trackingRemote` are read live from git config by
 * `RefsService`, not stored here — they aren't part of the ref itself.
 */
export interface GitRef {
  readonly objectId: ObjectId;
  readonly completeName: string;
  readonly name: string;
  readonly kind: RefKind;
  /** The remote name this ref belongs to, for `kind === "remote"`; `""` otherwise. */
  readonly remote: string;
  /** True for a tag's peeled (`^{}`) dereference entry from `for-each-ref`/`show-ref`. */
  readonly isDereference: boolean;
}

/** Classifies a ref by its `refs/...` prefix (Original: GitRef.DetermineType). */
export function determineRefKind(completeName: string): RefKind {
  if (completeName.startsWith(REFS_HEADS_PREFIX)) {
    return "head";
  }
  if (completeName.startsWith(REFS_TAGS_PREFIX)) {
    return "tag";
  }
  if (completeName.startsWith(REFS_REMOTES_PREFIX)) {
    return "remote";
  }
  if (completeName.startsWith(REFS_STASH_PREFIX)) {
    return "stash";
  }
  if (completeName.startsWith(REFS_BISECT_GOOD_PREFIX)) {
    return "bisect-good";
  }
  if (completeName.startsWith(REFS_BISECT_BAD_PREFIX)) {
    return "bisect-bad";
  }
  if (completeName.startsWith(REFS_BISECT_PREFIX)) {
    return "bisect";
  }
  return "other";
}

/** Strips the `refs/heads|remotes|tags/` prefix (and a tag's `^{}` suffix) to get the display name. */
export function parseRefName(completeName: string): string {
  const kind = determineRefKind(completeName);
  const isDereference = kind === "tag" && completeName.endsWith(TAG_DEREFERENCE_SUFFIX);
  return parseRefNameForKind(completeName, kind, isDereference);
}

function parseRefNameForKind(completeName: string, kind: RefKind, isDereference: boolean): string {
  let name: string;
  switch (kind) {
    case "head":
      name = completeName.slice(REFS_HEADS_PREFIX.length);
      break;
    case "remote":
      name = completeName.slice(REFS_REMOTES_PREFIX.length);
      break;
    case "tag":
      // A dereferenced tag entry (`refs/tags/v1^{}`) points at the same tag name.
      name = completeName.slice(
        REFS_TAGS_PREFIX.length,
        completeName.length - (isDereference ? TAG_DEREFERENCE_SUFFIX.length : 0),
      );
      break;
    default: {
      const afterRefs = completeName.indexOf("refs/");
      name = afterRefs === -1 ? "" : completeName.slice(afterRefs + "refs/".length);
    }
  }
  // Nothing after the prefix (a malformed or bare "refs/heads/" entry) → fall back to the full name.
  return name.length === 0 ? completeName : name;
}

/**
 * For a remote branch, strips the leading `<remote>/` from `name` to get the local-looking name
 * (`origin/main` → `main`). Returns `name` unchanged for local refs (Original: GitRef.ComputeLocalName).
 */
export function computeLocalRefName(isRemote: boolean, remote: string, name: string): string {
  if (!isRemote || remote.length === 0 || name.length <= remote.length) {
    return name;
  }
  if (name[remote.length] !== "/" || !name.startsWith(remote)) {
    return name;
  }
  return name.slice(remote.length + 1);
}

/** Builds a `GitRef` from a `for-each-ref` record (objectId + complete ref name). */
export function createGitRef(objectId: ObjectId, completeName: string, remote = ""): GitRef {
  const kind = determineRefKind(completeName);
  const isDereference = completeName.endsWith(TAG_DEREFERENCE_SUFFIX);
  return {
    objectId,
    completeName,
    name: parseRefNameForKind(completeName, kind, isDereference && kind === "tag"),
    kind,
    remote,
    isDereference,
  };
}

export function isHeadRef(ref: GitRef): boolean {
  return ref.kind === "head";
}
export function isRemoteRef(ref: GitRef): boolean {
  return ref.kind === "remote";
}
export function isTagRef(ref: GitRef): boolean {
  return ref.kind === "tag";
}
export function isStashRef(ref: GitRef): boolean {
  return ref.kind === "stash";
}

/** The ref's `LocalName` (Original: GitRef.LocalName — lazily computed from remote + name). */
export function getLocalRefName(ref: GitRef): string {
  return computeLocalRefName(isRemoteRef(ref), ref.remote, ref.name);
}

/** Every ref `name` that is shared by two or more refs in the list (ambiguous for lookup by name). */
export function getAmbiguousRefNames(refs: readonly GitRef[]): ReadonlySet<string> {
  const seen = new Set<string>();
  const ambiguous = new Set<string>();
  for (const ref of refs) {
    if (seen.has(ref.name)) {
      ambiguous.add(ref.name);
    }
    seen.add(ref.name);
  }
  return ambiguous;
}
