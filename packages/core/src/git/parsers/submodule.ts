/** Parses `git submodule status --recursive` output. Original: submodule status parsing in `GitModule`. */
import { parseObjectId } from "../../domain/primitives.js";
import { toRelativePath } from "../../domain/primitives.js";
import type { Submodule, SubmoduleState } from "../../domain/models/submodule.js";

// One status line: "<prefix><commit> <path> (<describe>)", prefix is '-', '+', 'U', or a space.
const STATUS_LINE_PATTERN = /^([-+U ])([0-9a-f]{40,64}) (\S+)(?: \((.+)\))?$/;

function stateFromPrefix(prefix: string): SubmoduleState {
  switch (prefix) {
    case "-":
      return "not-initialized";
    case "+":
      return "different-commit";
    case "U":
      return "merge-conflicts";
    default:
      return "up-to-date";
  }
}

/**
 * Each line describes one submodule. The leading character (space/`-`/`+`/`U`) is meaningful
 * (it's the status prefix), so only a trailing `\r` is stripped — never leading whitespace.
 */
export function parseSubmoduleStatusOutput(text: string): readonly Submodule[] {
  const results: Submodule[] = [];
  for (const rawLine of text.split("\n")) {
    const line = rawLine.replace(/\r$/, "");
    if (line.trim().length === 0) {
      continue;
    }
    const match = STATUS_LINE_PATTERN.exec(line);
    if (match === null) {
      continue;
    }
    const [, prefix, commit, path] = match;
    if (commit === undefined || path === undefined) {
      continue;
    }
    results.push({
      name: path,
      path: toRelativePath(path),
      url: undefined,
      state: stateFromPrefix(prefix ?? " "),
      commitId: parseObjectId(commit),
      expectedCommitId: undefined,
      isDirty: prefix === "+",
    });
  }
  return results;
}
