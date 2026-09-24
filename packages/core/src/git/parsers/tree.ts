/** Parses `git ls-tree -z` output. Original: `GitTreeParser`. */
import { tryParseObjectId, type ObjectId } from "../../domain/primitives.js";
import { toRelativePath, type RelativePath } from "../../domain/primitives.js";

export type TreeEntryKind = "blob" | "tree" | "commit";

export interface TreeEntry {
  readonly mode: string;
  readonly kind: TreeEntryKind;
  readonly objectId: ObjectId;
  readonly path: RelativePath;
}

function parseKind(kind: string): TreeEntryKind {
  if (kind === "tree" || kind === "commit") {
    return kind;
  }
  return "blob";
}

/** One `ls-tree -z` line: `<mode> <type> <objectId>\t<path>`, NUL-terminated. */
export function parseLsTreeOutput(text: string): readonly TreeEntry[] {
  const entries: TreeEntry[] = [];
  const tokens = text.split("\0");
  if (tokens.length > 0 && tokens[tokens.length - 1] === "") {
    tokens.pop();
  }
  for (const token of tokens) {
    const tabIndex = token.indexOf("\t");
    if (tabIndex === -1) {
      continue;
    }
    const header = token.slice(0, tabIndex);
    const path = token.slice(tabIndex + 1);
    const [mode, kind, objectIdText] = header.split(" ");
    const objectId = tryParseObjectId(objectIdText ?? "");
    if (mode === undefined || kind === undefined || objectId === undefined) {
      continue;
    }
    entries.push({ mode, kind: parseKind(kind), objectId, path: toRelativePath(path) });
  }
  return entries;
}

/** One `ls-files --stage -z` entry: `<mode> <objectId> <stage>\t<path>`, for conflict listing. */
export interface StagedFileEntry {
  readonly mode: string;
  readonly objectId: ObjectId;
  readonly stage: number;
  readonly path: RelativePath;
}

export function parseLsFilesStageOutput(text: string): readonly StagedFileEntry[] {
  const entries: StagedFileEntry[] = [];
  const tokens = text.split("\0");
  if (tokens.length > 0 && tokens[tokens.length - 1] === "") {
    tokens.pop();
  }
  for (const token of tokens) {
    const tabIndex = token.indexOf("\t");
    if (tabIndex === -1) {
      continue;
    }
    const header = token.slice(0, tabIndex);
    const path = token.slice(tabIndex + 1);
    const [mode, objectIdText, stageText] = header.split(" ");
    const objectId = tryParseObjectId(objectIdText ?? "");
    if (mode === undefined || objectId === undefined) {
      continue;
    }
    entries.push({ mode, objectId, stage: Number.parseInt(stageText ?? "0", 10), path: toRelativePath(path) });
  }
  return entries;
}
