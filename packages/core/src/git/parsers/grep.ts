/**
 * Parses `git grep -n -I -z` output: `<path>\0<line>\0<text>` per match line (the path is prefixed
 * `<revision>:` when a revision was searched). Original: `FormFindInCommitFilesGitGrep` results.
 */
export interface GrepMatch {
  readonly path: string;
  readonly lineNumber: number;
  readonly text: string;
}

export function parseGrepOutput(text: string): readonly GrepMatch[] {
  const matches: GrepMatch[] = [];
  for (const record of text.split("\n")) {
    const [path, line, ...rest] = record.split("\0");
    if (path === undefined || line === undefined || rest.length === 0) {
      continue;
    }
    const lineNumber = Number.parseInt(line, 10);
    if (Number.isNaN(lineNumber)) {
      continue;
    }
    matches.push({ path, lineNumber, text: rest.join("\0") });
  }
  return matches;
}
