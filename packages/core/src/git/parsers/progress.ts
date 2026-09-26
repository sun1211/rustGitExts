/**
 * Parses git's human-readable transfer-progress lines from stderr during fetch/pull/push/clone
 * (architect §7.6, convention §7.1 regex-comment rule). Original: progress parsing in
 * `FormRemoteProcess`.
 */

export interface GitProgress {
  readonly stage: string;
  readonly percent: number;
  readonly current: number | undefined;
  readonly total: number | undefined;
}

// Matches "Receiving objects:  42% (21/50)" / "Compressing objects: 100% (5/5), done." →
// stage name, percent, and the optional "(current/total)" counts.
const PROGRESS_LINE_PATTERN = /^([A-Za-z][A-Za-z ]*?):\s+(\d{1,3})%(?:\s+\((\d+)\/(\d+)\))?/;

/** Parses one stderr line; returns `undefined` when the line isn't a recognized progress line. */
export function parseGitProgressLine(line: string): GitProgress | undefined {
  const match = PROGRESS_LINE_PATTERN.exec(line.trim());
  if (match === null) {
    return undefined;
  }
  const [, stage, percentText, currentText, totalText] = match;
  if (stage === undefined || percentText === undefined) {
    return undefined;
  }
  return {
    stage,
    percent: Number.parseInt(percentText, 10),
    current: currentText === undefined ? undefined : Number.parseInt(currentText, 10),
    total: totalText === undefined ? undefined : Number.parseInt(totalText, 10),
  };
}

/**
 * Git redraws one progress line in place by ending it with `\r` instead of `\n`
 * ("Writing objects:  10% (1/10)\rWriting objects:  20% (2/10)\r…"). Kept as raw text, that reads as
 * hundreds of near-identical lines; this keeps only the last redraw of each line, which is what a
 * terminal would show. A trailing `\r` (line still being redrawn) keeps its last complete segment.
 */
export function condenseProgressOutput(text: string): string {
  return text
    .split("\n")
    .map((line) => {
      const segments = line.split("\r").filter((segment) => segment.length > 0);
      return segments[segments.length - 1] ?? "";
    })
    .join("\n");
}

/** The most recent progress line in `text` (already-redrawn or not), or `undefined` when git has not printed one yet. */
export function findLatestProgress(text: string): GitProgress | undefined {
  const lines = condenseProgressOutput(text).split("\n");
  for (let index = lines.length - 1; index >= 0; index -= 1) {
    const progress = parseGitProgressLine(lines[index] ?? "");
    if (progress !== undefined) {
      return progress;
    }
  }
  return undefined;
}
