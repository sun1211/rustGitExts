/**
 * Keeps git's commit-graph file (`objects/info/commit-graph`) present and fresh for an open
 * repository, in the background. History is read with `git log --topo-order`, which without that
 * file must load and sort every commit before printing the first one: ~0.8 s per page on a
 * 70k-commit repository versus ~0.05 s with it. Many clones never get the file (it is written by
 * `git gc`/`git maintenance`, which may never have run), so the app writes it. Shared by every host
 * that reads history (desktop main, the VS Code extension host); they pass their file system in.
 */
import { commands } from "../git/commands/index.js";
import type { FileSystem } from "../interfaces/platform.js";
import type { RepositorySession } from "./workspace-service.js";

/** Rewritten once older than this: commits added since are still read correctly, just without the speed-up. */
const MAX_AGE_MS = 24 * 60 * 60 * 1000;

/** One write per repository at a time (reopening a tab must not start a second one). */
const inFlight = new Set<string>();

/** Writes the commit-graph when it is missing or stale. Never throws: it is only an optimization. */
export async function ensureCommitGraph(session: RepositorySession, fileSystem: Pick<FileSystem, "stat">, now: () => number = Date.now): Promise<void> {
  if (inFlight.has(session.repoId)) {
    return;
  }
  inFlight.add(session.repoId);
  try {
    // The user switched the feature off (`core.commitGraph=false`): git would ignore the file anyway
    const entries = await session.info.getConfigEntries();
    const setting = [...entries].reverse().find((entry) => entry.key === "core.commitgraph")?.value;
    if (setting === "false") {
      return;
    }
    // `--git-path` resolves linked worktrees and `GIT_OBJECT_DIRECTORY`; it may answer relative to the working dir
    const located = await session.repository.execute(commands.revParse(["--git-path", "objects/info/commit-graph"]));
    if (located.kind !== "succeeded") {
      return;
    }
    const path = resolveFrom(session.workingDir, located.stdout.trim());
    const info = await fileSystem.stat(path).catch(() => undefined);
    // A split graph (`commit-graphs/commit-graph-chain`, from `git maintenance`) counts as present too
    const chain = info === undefined ? await fileSystem.stat(`${parentOf(path)}/commit-graphs/commit-graph-chain`).catch(() => undefined) : undefined;
    const existing = info ?? chain;
    if (existing !== undefined && now() - existing.mtimeMs < MAX_AGE_MS) {
      return;
    }
    await session.repository.execute(commands.writeCommitGraph());
  } catch {
    // Optimization only: a failure (read-only repository, old git) leaves everything working as before
  } finally {
    inFlight.delete(session.repoId);
  }
}

/** `path` as git printed it, made absolute against `base` when it is relative (POSIX or Windows forms). */
function resolveFrom(base: string, path: string): string {
  const isAbsolute = path.startsWith("/") || path.startsWith("\\\\") || /^[A-Za-z]:[\\/]/.test(path);
  return isAbsolute ? path : `${base}/${path}`;
}

/** The folder holding `path` (either separator). */
function parentOf(path: string): string {
  const cut = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return cut <= 0 ? path : path.slice(0, cut);
}
