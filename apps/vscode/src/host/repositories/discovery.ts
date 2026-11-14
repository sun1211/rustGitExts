/**
 * Finds git repositories under the workspace folders (G5: every repository in the workspace gets its
 * own entry, the user picks the active one). The walk is the shared `@gitext/node` scanner, the same one
 * the desktop app uses; this file fixes what the extension wants from it: nested repositories are listed
 * too (a monorepo of clones), and the work is bounded tighter than a one-off "open folder" because it runs
 * in the background every time the workspace changes.
 */
import { scanRepositories, type RepositoryScanLimit } from "@gitext/node";

export interface DiscoveryOptions {
  /** Folder levels searched below each root (0 = only the root itself). */
  readonly maxDepth: number;
  /** Folder names never searched inside (a repository that carries such a name is still found). */
  readonly ignoredFolders: readonly string[];
  readonly signal?: AbortSignal;
}

/**
 * The settings whose change re-runs discovery (what is listed, or whether the status bar shows it). Each is named in full:
 * VS Code matches a section by whole dotted segments, so `affectsConfiguration("gitext.repositoryScan")` is false for
 * `gitext.repositoryScanMaxDepth` and `gitext.repositoryScanIgnoredFolders` (they are not "inside" a section of that name).
 */
export const REPOSITORY_LIST_SETTINGS = [
  "gitext.statusBar.enabled",
  "gitext.repositoryScanMaxDepth",
  "gitext.repositoryScanIgnoredFolders",
  "gitext.repositoryListSource",
] as const;

/** Whether a configuration change touches a setting in `REPOSITORY_LIST_SETTINGS`. */
export function affectsRepositoryList(event: { affectsConfiguration(section: string): boolean }): boolean {
  return REPOSITORY_LIST_SETTINGS.some((setting) => event.affectsConfiguration(setting));
}

export interface DiscoveredRepository {
  readonly path: string;
  readonly name: string;
}

export interface DiscoveryResult {
  readonly repositories: readonly DiscoveredRepository[];
  /** Set when a limit ended a search early, so the list may be incomplete. */
  readonly truncatedBy: RepositoryScanLimit | undefined;
}

/**
 * Default `gitext.repositoryScanMaxDepth` (kept equal to the manifest's default by a test). Five levels
 * reach `<workspace>/<org>/<team>/<group>/<repo>`; the folder and time budgets below, not the depth,
 * keep a big tree cheap.
 */
export const REPOSITORY_SCAN_DEFAULT_DEPTH = 5;

/** Folders one root may read in the background: a few seconds of reads, so a huge monorepo cannot hold the host busy. */
export const DISCOVERY_MAX_FOLDERS = 20_000;

/** Wall-clock budget of one root's background search. */
export const DISCOVERY_MAX_DURATION_MS = 10_000;

/** Repositories under `roots`, de-duplicated by path and sorted by name, and which limit (if any) cut a search short. */
export async function discoverRepositoriesDetailed(roots: readonly string[], options: DiscoveryOptions): Promise<DiscoveryResult> {
  const found = new Map<string, DiscoveredRepository>();
  let truncatedBy: RepositoryScanLimit | undefined;
  for (const root of roots) {
    const result = await scanRepositories(root, {
      maxDepth: options.maxDepth,
      ignoredFolders: options.ignoredFolders,
      // The workspace folder may itself be a repository holding nested clones, and both are wanted
      descendIntoRepositories: true,
      maxFolders: DISCOVERY_MAX_FOLDERS,
      maxDurationMs: DISCOVERY_MAX_DURATION_MS,
      ...(options.signal === undefined ? {} : { signal: options.signal }),
    });
    for (const repository of result.repositories) {
      found.set(repository.path, repository);
    }
    // Keep the first limit hit: that is the one worth telling the user about
    truncatedBy ??= result.truncatedBy;
  }
  const repositories = [...found.values()].sort((a, b) => a.name.localeCompare(b.name) || a.path.localeCompare(b.path));
  return { repositories, truncatedBy };
}

/** Repositories under `roots`, de-duplicated by path and sorted by name. */
export async function discoverRepositories(roots: readonly string[], options: DiscoveryOptions): Promise<readonly DiscoveredRepository[]> {
  return (await discoverRepositoriesDetailed(roots, options)).repositories;
}
