/**
 * Line/hunk-level patch building (architect §4.3 `features/patches`): builds a unified diff
 * containing only the caller-selected added/removed lines from a `ParsedDiff`, suitable for
 * `git apply --cached` (stage) or `git apply --cached --reverse` (unstage). Original: `PatchManager`,
 * `PatchProcessor`.
 *
 * Algorithm (the same one `git add -p`/`git reset -p` use internally): a selected removed line
 * stays removed; an unselected removed line is converted to context (its content is kept, since
 * we're not removing it in this patch); a selected added line stays added; an unselected added
 * line is dropped entirely. Hunks left with no real change (after that conversion) are dropped.
 */
import type { DiffHunk, DiffLine, ParsedDiff } from "../diff/diff-line-model.js";

/** Identifies one line by its hunk and position within that hunk — stable as long as the diff itself doesn't change. */
export type LineSelector = (hunkIndex: number, lineIndex: number) => boolean;

function formatDiffLine(line: DiffLine): string {
  switch (line.kind) {
    case "context":
      return ` ${line.content}`;
    case "added":
      return `+${line.content}`;
    case "removed":
      return `-${line.content}`;
    case "no-newline":
    default:
      return `\\ ${line.content}`;
  }
}

interface RebuiltHunk {
  readonly header: string;
  readonly lines: readonly DiffLine[];
  /** True when the hunk still contains a real add/remove after the selection filter. */
  readonly hasChange: boolean;
}

/**
 * Rebuilds one hunk keeping only the selected add/remove lines, converting unselected removed
 * lines to context and dropping unselected added lines, and recomputing the `@@ ... @@` counts.
 */
function rebuildHunk(hunk: DiffHunk, hunkIndex: number, isSelected: LineSelector): RebuiltHunk {
  const lines: DiffLine[] = [];
  let oldLine = hunk.oldStart;
  let newLine = hunk.newStart;
  let oldCount = 0;
  let newCount = 0;
  let hasChange = false;

  hunk.lines.forEach((line, lineIndex) => {
    if (line.kind === "no-newline") {
      lines.push(line);
      return;
    }
    if (line.kind === "context") {
      lines.push({ ...line, oldLineNumber: oldLine, newLineNumber: newLine });
      oldLine += 1;
      newLine += 1;
      oldCount += 1;
      newCount += 1;
      return;
    }
    if (line.kind === "removed") {
      if (isSelected(hunkIndex, lineIndex)) {
        lines.push({ ...line, oldLineNumber: oldLine, newLineNumber: undefined });
        oldLine += 1;
        oldCount += 1;
        hasChange = true;
      } else {
        // Not selected for removal → keep the line's content as unchanged context.
        lines.push({ kind: "context", content: line.content, oldLineNumber: oldLine, newLineNumber: newLine });
        oldLine += 1;
        newLine += 1;
        oldCount += 1;
        newCount += 1;
      }
      return;
    }
    // line.kind === "added"
    if (isSelected(hunkIndex, lineIndex)) {
      lines.push({ ...line, oldLineNumber: undefined, newLineNumber: newLine });
      newLine += 1;
      newCount += 1;
      hasChange = true;
    }
    // Not selected → drop entirely; nothing to push, no counter to advance.
  });

  const header = `@@ -${hunk.oldStart},${oldCount} +${hunk.newStart},${newCount} @@`;
  return { header, lines, hasChange };
}

export interface BuildPartialPatchOptions {
  readonly path: string;
}

/**
 * Builds a unified diff patch containing only the selected lines, or `undefined` when nothing was
 * selected (nothing to stage/unstage). The caller applies it with `git apply --check` first, then
 * `git apply --cached` (or `--cached --reverse` to unstage) — convention §11.4's line-staging
 * safety rule.
 */
export function buildPartialPatch(diff: ParsedDiff, options: BuildPartialPatchOptions, isSelected: LineSelector): string | undefined {
  const rebuiltHunks = diff.hunks.map((hunk, index) => rebuildHunk(hunk, index, isSelected)).filter((h) => h.hasChange);
  if (rebuiltHunks.length === 0) {
    return undefined;
  }

  const oldPath = diff.oldPath ?? diff.newPath ?? options.path;
  const newPath = diff.newPath ?? diff.oldPath ?? options.path;
  const headerLines = [`diff --git a/${oldPath} b/${newPath}`];
  if (diff.oldPath === undefined) {
    headerLines.push("new file mode 100644", "--- /dev/null");
  } else {
    headerLines.push(`--- a/${oldPath}`);
  }
  headerLines.push(`+++ b/${newPath}`);

  const hunkText = rebuiltHunks.map((hunk) => [hunk.header, ...hunk.lines.map(formatDiffLine)].join("\n"));
  return [...headerLines, ...hunkText].join("\n") + "\n";
}
