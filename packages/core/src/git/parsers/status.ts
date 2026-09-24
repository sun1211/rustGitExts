/**
 * Parses `git status --porcelain=2 -z` output (convention §11.2 — the only status format core
 * parses). Original: `GetAllChangedFilesOutputParser`.
 *
 * Porcelain v2 records are separated by NUL. A rename/copy record consumes a **second** NUL token
 * (the original path) right after it — everything else is a single token.
 */
import { tryParseObjectId } from "../../domain/primitives.js";
import { computeItemStatusPath, type GitItemStatus, type StagedStatus } from "../../domain/models/status.js";

function splitTokens(text: string): readonly string[] {
  const tokens = text.split("\0");
  if (tokens.length > 0 && tokens[tokens.length - 1] === "") {
    tokens.pop();
  }
  return tokens;
}

interface CharFlags {
  readonly isNew: boolean;
  readonly isDeleted: boolean;
  readonly isChanged: boolean;
  readonly isRenamed: boolean;
  readonly isCopied: boolean;
}

const UNMODIFIED_FLAGS: CharFlags = { isNew: false, isDeleted: false, isChanged: false, isRenamed: false, isCopied: false };

/** Maps one porcelain v2 status-code character (X or Y) to the flags it sets. */
function mapStatusChar(code: string): CharFlags {
  switch (code) {
    case "M":
    case "T":
      return { ...UNMODIFIED_FLAGS, isChanged: true };
    case "A":
      return { ...UNMODIFIED_FLAGS, isNew: true };
    case "D":
      return { ...UNMODIFIED_FLAGS, isDeleted: true };
    case "R":
      return { ...UNMODIFIED_FLAGS, isRenamed: true };
    case "C":
      return { ...UNMODIFIED_FLAGS, isCopied: true };
    case ".":
    default:
      return UNMODIFIED_FLAGS;
  }
}

function makeStatus(name: string, staged: StagedStatus, flags: CharFlags, extra: Partial<GitItemStatus> = {}): GitItemStatus {
  return {
    name,
    oldName: undefined,
    path: computeItemStatusPath(name),
    errorMessage: undefined,
    treeId: undefined,
    renameCopyPercentage: undefined,
    staged,
    isTracked: true,
    isDeleted: flags.isDeleted,
    isChanged: flags.isChanged,
    isNew: flags.isNew,
    isIgnored: false,
    isRenamed: flags.isRenamed,
    isCopied: flags.isCopied,
    isUnmerged: false,
    isAssumeUnchanged: false,
    isSkipWorktree: false,
    isSubmodule: false,
    isDirty: false,
    isStatusOnly: false,
    isRangeDiff: false,
    ...extra,
  };
}

/** `sub` is 4 chars: `N...` (not a submodule) or `S<C><M><U>` (commit/modified/untracked changed). */
function parseSubmoduleFlags(sub: string): { readonly isSubmodule: boolean; readonly isDirty: boolean } {
  const isSubmodule = sub.startsWith("S");
  return { isSubmodule, isDirty: isSubmodule && sub.slice(1) !== "..." };
}

/**
 * Splits the first `count` space-separated fields off the front of `line`, returning each field
 * plus whatever remains (a path, which may itself contain spaces — so this stops splitting after
 * exactly `count` fields rather than using a blanket `split(" ")`).
 */
function splitLeadingFields(line: string, count: number): { readonly fields: readonly string[]; readonly rest: string } {
  const fields: string[] = [];
  let rest = line;
  for (let i = 0; i < count; i += 1) {
    const spaceIndex = rest.indexOf(" ");
    if (spaceIndex === -1) {
      break;
    }
    fields.push(rest.slice(0, spaceIndex));
    rest = rest.slice(spaceIndex + 1);
  }
  return { fields, rest };
}

/**
 * Splits an ordinary (`1`) or rename/copy (`2`) record's leading fields from its trailing path(s).
 * Format: `<kind> XY sub mH mI mW hH hI [Xscore] <path>`.
 */
function splitOrdinaryFields(line: string): { readonly parts: readonly string[]; readonly path: string } {
  // Exactly 8 space-separated fields precede the path for kind "1"; kind "2" has 9 (the extra
  // rename/copy score field).
  const fieldCount = line.startsWith("2 ") ? 9 : 8;
  const { fields, rest } = splitLeadingFields(line, fieldCount);
  return { parts: fields, path: rest };
}

function parseOrdinaryRecord(line: string, origPath: string | undefined): readonly GitItemStatus[] {
  const { parts, path } = splitOrdinaryFields(line);
  // parts = [kind, XY, sub, mH, mI, mW, hH, hI, (Xscore for kind "2")] — hH is index 6, score is 8.
  const [, xy, sub, , , , hH, , score] = parts;
  const x = xy?.[0] ?? ".";
  const y = xy?.[1] ?? ".";
  const { isSubmodule, isDirty } = parseSubmoduleFlags(sub ?? "N...");
  const treeId = tryParseObjectId(hH ?? "");
  // Score is "<letter><percent>" (e.g. "R100"); the percent is what the UI shows.
  const renameCopyPercentage = score !== undefined ? score.slice(1) : undefined;
  const results: GitItemStatus[] = [];
  // Index (staged) side: only emitted when the index differs from HEAD.
  if (x !== "." && x !== " ") {
    results.push(
      makeStatus(path, "index", mapStatusChar(x), {
        oldName: origPath,
        isSubmodule,
        isDirty,
        treeId,
        renameCopyPercentage,
      }),
    );
  }
  // Worktree (unstaged) side: only emitted when the worktree differs from the index.
  if (y !== "." && y !== " ") {
    results.push(
      makeStatus(path, "work-tree", mapStatusChar(y), {
        oldName: origPath,
        isSubmodule,
        isDirty,
        renameCopyPercentage,
      }),
    );
  }
  return results;
}

/** Format: `u XY sub m1 m2 m3 mW h1 h2 h3 <path>` — 10 leading fields, then the path. */
function parseUnmergedRecord(line: string): GitItemStatus {
  const { rest: path } = splitLeadingFields(line, 10);
  return makeStatus(path, "unset", UNMODIFIED_FLAGS, { isUnmerged: true });
}

/** Parses `-z`-terminated `git status --porcelain=2` output into changed-file entries. */
export function parseStatusPorcelainV2(text: string): readonly GitItemStatus[] {
  const tokens = splitTokens(text);
  const results: GitItemStatus[] = [];
  for (let i = 0; i < tokens.length; i += 1) {
    const token = tokens[i] ?? "";
    const kind = token[0];
    switch (kind) {
      case "1":
        results.push(...parseOrdinaryRecord(token, undefined));
        break;
      case "2": {
        // A rename/copy record's original path is the NEXT NUL-separated token.
        i += 1;
        const origPath = tokens[i];
        results.push(...parseOrdinaryRecord(token, origPath));
        break;
      }
      case "u":
        results.push(parseUnmergedRecord(token));
        break;
      case "?":
        results.push(makeStatus(token.slice(2), "work-tree", { ...UNMODIFIED_FLAGS, isNew: true }, { isTracked: false }));
        break;
      case "!":
        results.push(makeStatus(token.slice(2), "none", UNMODIFIED_FLAGS, { isTracked: false, isIgnored: true }));
        break;
      default:
        // Blank or unrecognized token (e.g. a trailing "# branch.*" header line if one slips
        // through) — nothing to add.
        break;
    }
  }
  return results;
}
