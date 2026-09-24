/** Core primitives shared by every domain model: object ids, paths, and exhaustiveness checks. */

// ---------------------------------------------------------------------------
// ObjectId
// ---------------------------------------------------------------------------

/**
 * A validated git object id: 40 lowercase hex chars (SHA-1) or 64 (SHA-256, architect §4.3).
 * Branded so a plain `string` can never be passed where an `ObjectId` is required.
 */
export type ObjectId = string & { readonly __objectId: unique symbol };

const SHA1_HEX_LENGTH = 40;
const SHA256_HEX_LENGTH = 64;
const HEX_PATTERN = /^[0-9a-f]+$/;

function unsafeObjectId(hex: string): ObjectId {
  return hex as ObjectId;
}

/** Artificial id for uncommitted working-tree changes (Original: ObjectId.WorkTreeId, 40 × "1"). */
export const WORK_TREE_ID: ObjectId = unsafeObjectId("1".repeat(SHA1_HEX_LENGTH));
/** Artificial id for staged (index) changes (Original: ObjectId.IndexId, 40 × "2"). */
export const INDEX_ID: ObjectId = unsafeObjectId("2".repeat(SHA1_HEX_LENGTH));
/** Artificial id for a merge commit's combined diff (Original: ObjectId.CombinedDiffId, 40 × "3"). */
export const COMBINED_DIFF_ID: ObjectId = unsafeObjectId("3".repeat(SHA1_HEX_LENGTH));
/** The all-zero id: unset, empty, or a failed parse — never pass it to a git command. */
export const ZERO_OBJECT_ID: ObjectId = unsafeObjectId("0".repeat(SHA1_HEX_LENGTH));

const ARTIFICIAL_IDS: ReadonlySet<ObjectId> = new Set([WORK_TREE_ID, INDEX_ID, COMBINED_DIFF_ID]);

/** True when `s` is exactly 40 or 64 lowercase hex characters. */
export function isValidObjectIdHex(s: string): boolean {
  return (s.length === SHA1_HEX_LENGTH || s.length === SHA256_HEX_LENGTH) && HEX_PATTERN.test(s);
}

/**
 * True when `s` is a valid *partial* object id (a prefix a user might type or git might report
 * as an abbreviated hash), at least `minLength` characters and no more than a full hash.
 */
export function isValidPartialObjectIdHex(s: string, minLength: number): boolean {
  return s.length >= minLength && s.length <= SHA256_HEX_LENGTH && HEX_PATTERN.test(s);
}

/**
 * Parses an `ObjectId` from a string, case-insensitively.
 * Deviation from the original `ObjectId.Parse` (which rejects uppercase): git itself accepts
 * mixed-case hex on the command line, so we normalize instead of rejecting.
 */
export function tryParseObjectId(s: string | undefined): ObjectId | undefined {
  if (s === undefined) {
    return undefined;
  }
  const lower = s.toLowerCase();
  return isValidObjectIdHex(lower) ? unsafeObjectId(lower) : undefined;
}

/** Like {@link tryParseObjectId}, but throws when `s` is not a valid object id. */
export function parseObjectId(s: string): ObjectId {
  const id = tryParseObjectId(s);
  if (id === undefined) {
    throw new Error(`Unable to parse object ID "${s}".`);
  }
  return id;
}

/** True for the all-zero id (unset / not yet populated). */
export function isZeroObjectId(id: ObjectId): boolean {
  return id === ZERO_OBJECT_ID;
}

/** True for one of the three GitExt-internal sentinel ids (WorkTree/Index/CombinedDiff). */
export function isArtificialObjectId(id: ObjectId): boolean {
  return ARTIFICIAL_IDS.has(id);
}

/** True when the id does not represent a real git object at all. */
export function isZeroOrArtificialObjectId(id: ObjectId): boolean {
  return isZeroObjectId(id) || isArtificialObjectId(id);
}

/** Returns the first `length` (default 8) hex characters, for display. */
export function toShortObjectId(id: ObjectId, length = 8): string {
  if (length < 1) {
    throw new RangeError("length must be at least 1");
  }
  if (length > id.length) {
    throw new RangeError(`length must be at most ${id.length}`);
  }
  return id.slice(0, length);
}

// ---------------------------------------------------------------------------
// RelativePath
// ---------------------------------------------------------------------------

/**
 * A repository-relative path in git's own form: forward slashes, no leading slash, no drive
 * letter. Distinct from a platform display path, which apps convert to/from at the boundary.
 */
export type RelativePath = string & { readonly __relativePath: unique symbol };

/** Normalizes a path (backslashes → forward slashes, strips a leading slash) into a `RelativePath`. */
export function toRelativePath(path: string): RelativePath {
  const normalized = path.replaceAll("\\", "/").replace(/^\/+/, "");
  return normalized as RelativePath;
}

/** The empty relative path (repository root). */
export const REPO_ROOT_PATH: RelativePath = toRelativePath("");

// ---------------------------------------------------------------------------
// Exhaustiveness
// ---------------------------------------------------------------------------

/** Compile-time exhaustiveness check for discriminated unions (convention §7). */
export function assertNever(value: never): never {
  throw new Error(`Unexpected value: ${JSON.stringify(value)}`);
}
