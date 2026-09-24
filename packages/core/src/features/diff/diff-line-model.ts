/**
 * Diff line model (architect §4.3 `features/diff`): parses unified diff text (`git diff` output)
 * into hunks of typed lines with old/new line numbers, so any renderer can draw it without
 * re-parsing. Original: `Editor/Diff/*`.
 *
 * Deviation from architect's original plan (Monaco `DiffEditor`): the desktop app renders this
 * model directly instead of embedding Monaco, to avoid Monaco's worker/CSP complexity under
 * Electron's sandboxed renderer. The parsed model is renderer-agnostic either way.
 */

export type DiffLineKind = "context" | "added" | "removed" | "no-newline";

export interface DiffLine {
  readonly kind: DiffLineKind;
  /** The line's text, with the leading `+`/`-`/` ` marker already stripped. */
  readonly content: string;
  readonly oldLineNumber: number | undefined;
  readonly newLineNumber: number | undefined;
}

export interface DiffHunk {
  readonly header: string;
  readonly oldStart: number;
  readonly oldCount: number;
  readonly newStart: number;
  readonly newCount: number;
  readonly lines: readonly DiffLine[];
}

export interface ParsedDiff {
  readonly oldPath: string | undefined;
  readonly newPath: string | undefined;
  readonly isBinary: boolean;
  readonly hunks: readonly DiffHunk[];
}

// "@@ -oldStart[,oldCount] +newStart[,newCount] @@ optional section heading"; a missing count
// means 1 (git omits ",1" for single-line hunks).
const HUNK_HEADER_PATTERN = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/;
const OLD_PATH_PATTERN = /^--- (?:a\/)?(.+)$/;
const NEW_PATH_PATTERN = /^\+\+\+ (?:b\/)?(.+)$/;

interface MutableHunk {
  header: string;
  oldStart: number;
  oldCount: number;
  newStart: number;
  newCount: number;
  lines: DiffLine[];
  oldLine: number;
  newLine: number;
}

function finishHunk(hunk: MutableHunk): DiffHunk {
  return {
    header: hunk.header,
    oldStart: hunk.oldStart,
    oldCount: hunk.oldCount,
    newStart: hunk.newStart,
    newCount: hunk.newCount,
    lines: hunk.lines,
  };
}

function pathFromHeader(line: string, pattern: RegExp): string | undefined {
  const match = pattern.exec(line);
  const path = match?.[1];
  // git prints "/dev/null" for the missing side of an add/delete diff — not a real path.
  return path === undefined || path === "/dev/null" ? undefined : path;
}

/** Parses `git diff`/`git diff --cached` unified output for a single file into hunks of typed lines. */
export function parseUnifiedDiff(text: string): ParsedDiff {
  // A trailing newline in the source produces one empty final element from split("\n"); drop it
  // so it isn't mistaken for a blank context line.
  const lines = text.endsWith("\n") ? text.slice(0, -1).split("\n") : text.split("\n");

  let oldPath: string | undefined;
  let newPath: string | undefined;
  let isBinary = false;
  const hunks: DiffHunk[] = [];
  let current: MutableHunk | undefined;

  for (const line of lines) {
    if (line.startsWith("Binary files ") || line.startsWith("GIT binary patch")) {
      isBinary = true;
      continue;
    }
    if (line.startsWith("--- ")) {
      oldPath = pathFromHeader(line, OLD_PATH_PATTERN);
      continue;
    }
    if (line.startsWith("+++ ")) {
      newPath = pathFromHeader(line, NEW_PATH_PATTERN);
      continue;
    }
    const hunkMatch = HUNK_HEADER_PATTERN.exec(line);
    if (hunkMatch !== null) {
      if (current !== undefined) {
        hunks.push(finishHunk(current));
      }
      const oldStart = Number(hunkMatch[1]);
      const oldCount = hunkMatch[2] !== undefined ? Number(hunkMatch[2]) : 1;
      const newStart = Number(hunkMatch[3]);
      const newCount = hunkMatch[4] !== undefined ? Number(hunkMatch[4]) : 1;
      current = { header: line, oldStart, oldCount, newStart, newCount, lines: [], oldLine: oldStart, newLine: newStart };
      continue;
    }
    // Lines before the first hunk (diff --git, index, mode changes, ---/+++ already handled
    // above) carry no line-number data core cares about — skip until a hunk starts.
    if (current === undefined) {
      continue;
    }
    if (line.startsWith("\\")) {
      // "\ No newline at end of file" — a marker line, not real content.
      current.lines.push({ kind: "no-newline", content: line.slice(1).trim(), oldLineNumber: undefined, newLineNumber: undefined });
      continue;
    }
    if (line.startsWith("+")) {
      current.lines.push({ kind: "added", content: line.slice(1), oldLineNumber: undefined, newLineNumber: current.newLine });
      current.newLine += 1;
      continue;
    }
    if (line.startsWith("-")) {
      current.lines.push({ kind: "removed", content: line.slice(1), oldLineNumber: current.oldLine, newLineNumber: undefined });
      current.oldLine += 1;
      continue;
    }
    // A context line normally starts with a single space; treat a bare empty line (some git
    // versions trim the trailing space on blank context lines) the same way.
    current.lines.push({ kind: "context", content: line.startsWith(" ") ? line.slice(1) : line, oldLineNumber: current.oldLine, newLineNumber: current.newLine });
    current.oldLine += 1;
    current.newLine += 1;
  }
  if (current !== undefined) {
    hunks.push(finishHunk(current));
  }

  return { oldPath, newPath, isBinary, hunks };
}

/** Counts added/removed lines across every hunk — for a compact "+N -M" summary badge. */
export function countDiffChanges(diff: ParsedDiff): { readonly added: number; readonly removed: number } {
  let added = 0;
  let removed = 0;
  for (const hunk of diff.hunks) {
    for (const line of hunk.lines) {
      if (line.kind === "added") {
        added += 1;
      } else if (line.kind === "removed") {
        removed += 1;
      }
    }
  }
  return { added, removed };
}
