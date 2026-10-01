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

/** One `submodule.<name>.<key>=<value>` line from `git config -f .gitmodules --list -z`. */
const GITMODULES_KEY_PATTERN = /^submodule\.(.+)\.(path|url|branch)$/;

function splitConfigToken(token: string): { readonly key: string; readonly value: string } {
  // `-z` emits "key=value" on one line, or "key\nvalue" when the value itself has embedded
  // newlines (git's own disambiguation rule — never used in practice for path/url, but handled
  // for correctness with the same convention `config.ts`'s parser follows).
  const newlineIndex = token.indexOf("\n");
  if (newlineIndex !== -1) {
    return { key: token.slice(0, newlineIndex), value: token.slice(newlineIndex + 1) };
  }
  const equalsIndex = token.indexOf("=");
  return equalsIndex === -1 ? { key: token, value: "" } : { key: token.slice(0, equalsIndex), value: token.slice(equalsIndex + 1) };
}

/**
 * `.gitmodules` keys a submodule by its *declared name*, but `git submodule status` reports the
 * submodule's checked-out *path* — the two are usually the same, but a `.gitmodules` entry can
 * rename a submodule independently of where it's checked out. This resolves each declared name to
 * its `path=`, then attaches that name's `url=` to the resolved path, so callers can look the
 * remote URL up by the path `git submodule status` already gives them.
 */
export function parseGitmodulesUrls(text: string): ReadonlyMap<string, string> {
  const tokens = text.split("\0").filter((token) => token.length > 0);
  const pathsByName = new Map<string, string>();
  const urlsByName = new Map<string, string>();
  for (const token of tokens) {
    const { key, value } = splitConfigToken(token);
    const match = GITMODULES_KEY_PATTERN.exec(key);
    if (match === null) {
      continue;
    }
    const [, name, field] = match;
    if (name === undefined) {
      continue;
    }
    if (field === "path") {
      pathsByName.set(name, toRelativePath(value));
    } else if (field === "url") {
      urlsByName.set(name, value);
    }
  }
  const urlsByPath = new Map<string, string>();
  for (const [name, path] of pathsByName) {
    const url = urlsByName.get(name);
    if (url !== undefined) {
      urlsByPath.set(path, url);
    }
  }
  return urlsByPath;
}
