/**
 * Finds git repositories under the workspace folders (G5: every repository in the workspace gets its
 * own entry, the user picks the active one). Plain file-system checks, no git process: a folder is a
 * repository when it contains `.git` (a directory, or a pointer file for worktrees and submodules).
 */
import { readdir, stat } from "node:fs/promises";
import { basename, join } from "node:path";

export interface DiscoveryOptions {
  /** Folder levels searched below each root (0 = only the root itself). */
  readonly maxDepth: number;
  readonly ignoredFolders: readonly string[];
}

export interface DiscoveredRepository {
  readonly path: string;
  readonly name: string;
}

async function isRepositoryRoot(folder: string): Promise<boolean> {
  try {
    await stat(join(folder, ".git"));
    return true;
  } catch {
    return false;
  }
}

async function scan(
  folder: string,
  depth: number,
  options: DiscoveryOptions,
  found: Map<string, DiscoveredRepository>,
): Promise<void> {
  if (await isRepositoryRoot(folder)) {
    found.set(folder, { path: folder, name: basename(folder) });
  }
  if (depth >= options.maxDepth) {
    return;
  }
  let entries;
  try {
    entries = await readdir(folder, { withFileTypes: true });
  } catch {
    // Unreadable folder (permissions, removed meanwhile): skip it rather than fail discovery
    return;
  }
  for (const entry of entries) {
    // Never descend into `.git` itself or the user's ignored folders (node_modules...)
    const isSkipped = entry.name === ".git" || options.ignoredFolders.includes(entry.name);
    if (entry.isDirectory() && !isSkipped) {
      await scan(join(folder, entry.name), depth + 1, options, found);
    }
  }
}

/** Repositories under `roots`, de-duplicated by path and sorted by name. */
export async function discoverRepositories(
  roots: readonly string[],
  options: DiscoveryOptions,
): Promise<readonly DiscoveredRepository[]> {
  const found = new Map<string, DiscoveredRepository>();
  for (const root of roots) {
    await scan(root, 0, options, found);
  }
  return [...found.values()].sort((a, b) => a.name.localeCompare(b.name) || a.path.localeCompare(b.path));
}
