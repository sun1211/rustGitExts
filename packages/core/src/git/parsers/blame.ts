/** Parses `git blame --porcelain` output. Original: `GitBlameParser`. */
import { tryParseObjectId } from "../../domain/primitives.js";
import type { BlameLine } from "../../domain/models/blame.js";

const HEADER_LINE_PATTERN = /^([0-9a-f]{40,64}) (\d+) (\d+)(?: (\d+))?$/;

interface CommitInfo {
  author: string;
  authorMail: string;
  authorTime: number;
  authorTimeZone: string;
  summary: string;
  isBoundary: boolean;
}

/**
 * Porcelain blame output is a sequence of blocks: a header line (`<sha> <origLine> <finalLine>
 * [<numLines>]`), commit metadata lines the first time a commit is seen (`author `, `author-mail
 * `, `author-time `, `author-time-zone ` [sic, actually `author-tz`], `summary `, optionally
 * `boundary`), then a content line prefixed with a tab.
 */
export function parseBlamePorcelain(text: string): readonly BlameLine[] {
  const lines = text.split("\n");
  const commits = new Map<string, CommitInfo>();
  const result: BlameLine[] = [];

  let index = 0;
  while (index < lines.length) {
    const headerLine = lines[index] ?? "";
    const match = HEADER_LINE_PATTERN.exec(headerLine);
    if (match === null) {
      index += 1;
      continue;
    }
    const [, sha, originalLineText, finalLineText] = match;
    const objectId = tryParseObjectId(sha ?? "");
    index += 1;

    let commit = commits.get(sha ?? "");
    if (commit === undefined) {
      commit = { author: "", authorMail: "", authorTime: 0, authorTimeZone: "", summary: "", isBoundary: false };
      commits.set(sha ?? "", commit);
    }

    // Consume metadata lines (present only the first time this commit is seen) until the
    // tab-prefixed content line.
    while (index < lines.length && !(lines[index] ?? "").startsWith("\t")) {
      const metaLine = lines[index] ?? "";
      applyMetaLine(commit, metaLine);
      index += 1;
    }

    const content = (lines[index] ?? "").slice(1);
    index += 1;

    if (objectId !== undefined) {
      result.push({
        objectId,
        originalLineNumber: Number.parseInt(originalLineText ?? "0", 10),
        finalLineNumber: Number.parseInt(finalLineText ?? "0", 10),
        author: commit.author,
        authorMail: commit.authorMail,
        authorTime: commit.authorTime,
        authorTimeZone: commit.authorTimeZone,
        summary: commit.summary,
        isBoundary: commit.isBoundary,
        content,
      });
    }
  }
  return result;
}

function applyMetaLine(commit: CommitInfo, line: string): void {
  if (line === "boundary") {
    commit.isBoundary = true;
    return;
  }
  const spaceIndex = line.indexOf(" ");
  if (spaceIndex === -1) {
    return;
  }
  const key = line.slice(0, spaceIndex);
  const value = line.slice(spaceIndex + 1);
  switch (key) {
    case "author":
      commit.author = value;
      break;
    case "author-mail":
      commit.authorMail = value.replace(/^<|>$/g, "");
      break;
    case "author-time":
      commit.authorTime = Number.parseInt(value, 10) || 0;
      break;
    case "author-tz":
      commit.authorTimeZone = value;
      break;
    case "summary":
      commit.summary = value;
      break;
    default:
      break;
  }
}
