/**
 * Parses `git diff --name-status -z` and `--numstat -z` output. Original:
 * `GetAllChangedFilesOutputParser` (diff-mode), `ArtificialCommitChangeCount`.
 */
import { computeItemStatusPath, type GitItemStatus } from "../../domain/models/status.js";

function splitTokens(text: string): readonly string[] {
  const tokens = text.split("\0");
  if (tokens.length > 0 && tokens[tokens.length - 1] === "") {
    tokens.pop();
  }
  return tokens;
}

/**
 * `--name-status -z` emits one status-code token, then one path token (two for a rename/copy:
 * new path then old path — the *reverse* order of status porcelain v2's rename record).
 */
export function parseDiffNameStatus(text: string): readonly GitItemStatus[] {
  const tokens = splitTokens(text);
  const results: GitItemStatus[] = [];
  for (let i = 0; i < tokens.length; i += 1) {
    const code = tokens[i] ?? "";
    const letter = code[0];
    if (letter === undefined) {
      continue;
    }
    if (letter === "R" || letter === "C") {
      const oldName = tokens[(i += 1)];
      const name = tokens[(i += 1)];
      if (name === undefined) {
        break;
      }
      results.push(buildEntry(name, letter, oldName, code.slice(1)));
      continue;
    }
    const name = tokens[(i += 1)];
    if (name === undefined) {
      break;
    }
    results.push(buildEntry(name, letter, undefined, undefined));
  }
  return results;
}

function buildEntry(name: string, letter: string, oldName: string | undefined, similarity: string | undefined): GitItemStatus {
  return {
    name,
    oldName,
    path: computeItemStatusPath(name),
    errorMessage: undefined,
    treeId: undefined,
    renameCopyPercentage: similarity,
    staged: "none",
    isTracked: true,
    isDeleted: letter === "D",
    isChanged: letter === "M" || letter === "T",
    isNew: letter === "A",
    isIgnored: false,
    isRenamed: letter === "R",
    isCopied: letter === "C",
    isUnmerged: letter === "U",
    isAssumeUnchanged: false,
    isSkipWorktree: false,
    isSubmodule: false,
    isDirty: false,
    isStatusOnly: false,
    isRangeDiff: false,
  };
}

/** One `--numstat` row: added/removed line counts (either can be `undefined` for a binary file). */
export interface DiffNumstatEntry {
  readonly path: string;
  readonly oldPath: string | undefined;
  readonly added: number | undefined;
  readonly removed: number | undefined;
}

/**
 * `--numstat -z`: `<added>\t<removed>\t<path>` per file, NUL-terminated; binary files use `-`.
 * A rename or copy (`-M`/`-C`) is the same record with an *empty* path, followed by the old and the
 * new path as two more NUL-terminated tokens.
 */
export function parseDiffNumstat(text: string): readonly DiffNumstatEntry[] {
  const tokens = splitTokens(text);
  const results: DiffNumstatEntry[] = [];
  for (let index = 0; index < tokens.length; index += 1) {
    const token = tokens[index] ?? "";
    const [added, removed, ...pathParts] = token.split("\t");
    // Not a numstat record at all (a stray token): nothing to read from it
    if (removed === undefined) {
      continue;
    }
    const counts = {
      added: added === "-" ? undefined : Number.parseInt(added ?? "0", 10),
      removed: removed === "-" ? undefined : Number.parseInt(removed, 10),
    };
    const path = pathParts.join("\t");
    if (path.length === 0) {
      // Rename/copy: the next two tokens are "old path" and "new path"; the entry is keyed by the new one
      const oldPath = tokens[index + 1];
      const newPath = tokens[index + 2];
      index += 2;
      if (newPath === undefined) {
        break;
      }
      results.push({ path: newPath, oldPath, ...counts });
      continue;
    }
    results.push({ path, oldPath: undefined, ...counts });
  }
  return results;
}
