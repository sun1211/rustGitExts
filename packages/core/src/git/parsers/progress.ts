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
