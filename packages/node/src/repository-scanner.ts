/**
 * Finds the git repositories below a folder: what "Open" does when the chosen folder is not a repository
 * itself but a parent of many (`~/work` holding `<client>/<repo>` clones). Plain file-system reads, no git
 * process: a folder is a repository when it contains `.git` (a directory, or a pointer file for worktrees
 * and submodules). Shared by the desktop app and the VS Code extension host, so both find the same set.
 *
 * The walk is breadth-first, so when a limit cuts it short the repositories that survive are the shallow
 * ones, and it reads several folders at once, so a deep tree is a matter of seconds instead of minutes.
 * Every limit is named, and the result says which one (if any) ended the walk, so a caller can tell the
 * user "not everything was listed" instead of silently showing a partial answer.
 */
import { readdir, realpath, stat } from "node:fs/promises";
import { basename, join } from "node:path";

export interface FoundRepository {
  readonly path: string;
  readonly name: string;
}

/** What ended a scan early: too many repositories, too many folders read, or the time budget. */
export type RepositoryScanLimit = "results" | "folders" | "time";

export interface RepositoryScanResult {
  /** Sorted by name, then path. */
  readonly repositories: readonly FoundRepository[];
  /** Set when a limit stopped the walk before it had seen every folder: the list may be incomplete. */
  readonly truncatedBy: RepositoryScanLimit | undefined;
  /** How many folders were read (the cost of the scan). */
  readonly foldersVisited: number;
}

export interface RepositoryScanOptions {
  /** Folder levels searched below the root (`0` = only the root itself). */
  readonly maxDepth?: number;
  readonly maxResults?: number;
  /** Most folders read in total; bounds the work on a huge tree (a whole home directory). */
  readonly maxFolders?: number;
  readonly maxDurationMs?: number;
  /** Folder names never searched inside; defaults to `DEFAULT_IGNORED_FOLDERS`. A repository with such a name is still found. */
  readonly ignoredFolders?: readonly string[];
  /** `true`: a repository's own sub-folders are searched too (nested repositories of a monorepo). Default: no. */
  readonly descendIntoRepositories?: boolean;
  /** Follow symbolic links to folders (cycles and repeats are detected). Default: yes. */
  readonly followSymlinks?: boolean;
  /** Folders read at the same time. */
  readonly concurrency?: number;
  readonly signal?: AbortSignal;
  /** Clock for the time budget (tests inject one). */
  readonly now?: () => number;
}

/** Deep enough for `~/work/<org>/<team>/<group>/<repo>`; the folder and time budgets bound the cost, not the depth. */
export const SCAN_DEFAULT_MAX_DEPTH = 10;

/** More repositories than anyone opens from one folder: past this the list is cut and the caller says so. */
export const SCAN_DEFAULT_MAX_RESULTS = 1_000;

/** Folders read before a scan gives up: a few seconds of reads, never a whole disk. */
export const SCAN_DEFAULT_MAX_FOLDERS = 30_000;

/** Wall-clock budget of one scan. */
export const SCAN_DEFAULT_MAX_DURATION_MS = 15_000;

/** Folders read in parallel: enough to hide disk latency, few enough not to exhaust file handles. */
export const SCAN_DEFAULT_CONCURRENCY = 16;

/**
 * Dependency, build-output and cache folders: they hold copies of repositories (or none) and are the
 * biggest folders on a developer machine, so they are never searched inside.
 */
export const DEFAULT_IGNORED_FOLDERS: readonly string[] = [
  "node_modules",
  "bower_components",
  "dist",
  "build",
  "target",
  "vendor",
  ".cache",
  ".npm",
  ".pnpm-store",
  ".yarn",
  ".gradle",
  ".m2",
  ".cargo",
  ".rustup",
  ".venv",
  "venv",
  "__pycache__",
  ".Trash",
];

/** A folder waiting to be read, with where it really is on disk (for symlink cycle detection). */
interface PendingFolder {
  readonly path: string;
  readonly realPath: string;
  readonly depth: number;
}

/** What reading one folder found: whether it is a repository, and its sub-folders to search next. */
interface FolderListing {
  readonly isRepository: boolean;
  readonly children: readonly ChildFolder[];
}

interface ChildFolder {
  readonly name: string;
  readonly path: string;
  /** Where the child really is: `<parent real>/<name>`, or the resolved target of a symlink. */
  readonly realPath: string;
  readonly isIgnored: boolean;
}

/** `true` when `folder/.git` exists (a directory, or the pointer file of a worktree or submodule). */
async function hasGitEntry(folder: string): Promise<boolean> {
  try {
    await stat(join(folder, ".git"));
    return true;
  } catch {
    return false;
  }
}

/**
 * Reads one folder: it is a repository when its listing holds `.git` (no extra `stat`), and every
 * sub-folder (real or a followed symlink) becomes a child to search. Unreadable folders list as empty.
 */
async function listFolder(folder: PendingFolder, followSymlinks: boolean, ignored: ReadonlySet<string>): Promise<FolderListing> {
  let entries;
  try {
    entries = await readdir(folder.path, { withFileTypes: true });
  } catch {
    // Unreadable folder (permissions, removed meanwhile): skip it rather than fail the whole scan
    return { isRepository: false, children: [] };
  }
  const isRepository = entries.some((entry) => entry.name === ".git");
  const children: ChildFolder[] = [];
  // Sorted, so the walk (and what survives a limit) does not depend on the file system's own order
  const sorted = [...entries].sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
  for (const entry of sorted) {
    // `.git` is the repository's own data, never a folder to search
    if (entry.name === ".git") {
      continue;
    }
    const path = join(folder.path, entry.name);
    let realPath = join(folder.realPath, entry.name);
    if (entry.isSymbolicLink()) {
      if (!followSymlinks) {
        continue;
      }
      // A link counts only when it points at a folder; broken links and links to files are skipped
      try {
        if (!(await stat(path)).isDirectory()) {
          continue;
        }
        realPath = await realpath(path);
      } catch {
        continue;
      }
    } else if (!entry.isDirectory()) {
      continue;
    }
    children.push({ name: entry.name, path, realPath, isIgnored: ignored.has(entry.name) });
  }
  return { isRepository, children };
}

/** Compares two found repositories: by name, then by path, so the order is the same on every machine. */
function compareRepositories(a: FoundRepository, b: FoundRepository): number {
  const byName = a.name.localeCompare(b.name);
  return byName === 0 ? a.path.localeCompare(b.path) : byName;
}

/**
 * The git repositories under `root` (the root itself included when it is one), breadth-first and within
 * the options' limits. A root that does not exist or cannot be read yields an empty result.
 */
export async function scanRepositories(root: string, options: RepositoryScanOptions = {}): Promise<RepositoryScanResult> {
  const maxDepth = options.maxDepth ?? SCAN_DEFAULT_MAX_DEPTH;
  const maxResults = options.maxResults ?? SCAN_DEFAULT_MAX_RESULTS;
  const maxFolders = options.maxFolders ?? SCAN_DEFAULT_MAX_FOLDERS;
  const maxDurationMs = options.maxDurationMs ?? SCAN_DEFAULT_MAX_DURATION_MS;
  const ignored: ReadonlySet<string> = new Set(options.ignoredFolders ?? DEFAULT_IGNORED_FOLDERS);
  const descendIntoRepositories = options.descendIntoRepositories ?? false;
  const followSymlinks = options.followSymlinks ?? true;
  const concurrency = Math.max(1, Math.floor(options.concurrency ?? SCAN_DEFAULT_CONCURRENCY));
  const now = options.now ?? Date.now;
  const startedAt = now();

  const found: FoundRepository[] = [];
  // Real paths already queued: stops symlink loops and lists a folder reached by two routes once
  const seen = new Set<string>();
  let foldersVisited = 0;
  let truncatedBy: RepositoryScanLimit | undefined;

  let rootReal = root;
  try {
    rootReal = await realpath(root);
  } catch {
    // A missing or unreadable root has nothing to list; `listFolder` returns an empty listing for it
  }
  seen.add(rootReal);
  let wave: PendingFolder[] = [{ path: root, realPath: rootReal, depth: 0 }];

  while (wave.length > 0 && truncatedBy === undefined) {
    options.signal?.throwIfAborted();
    const next: PendingFolder[] = [];
    // 1. Read the wave's folders `concurrency` at a time; the listings come back in queue order
    for (let start = 0; start < wave.length && truncatedBy === undefined; start += concurrency) {
      const batch = wave.slice(start, start + concurrency);
      const listings = await Promise.all(batch.map((folder) => listFolder(folder, followSymlinks, ignored)));
      foldersVisited += batch.length;
      // 2. Merge them one by one in order, so the result does not depend on which read finished first
      for (let index = 0; index < batch.length; index += 1) {
        const folder = batch[index];
        const listing = listings[index];
        if (folder === undefined || listing === undefined) {
          continue;
        }
        if (listing.isRepository) {
          found.push({ path: folder.path, name: basename(folder.path) });
          // One more than allowed proves the list is cut; exactly `maxResults` and nothing left is complete
          if (found.length > maxResults) {
            truncatedBy = "results";
            break;
          }
        }
        // A repository is not searched further unless the caller wants its nested repositories
        if ((listing.isRepository && !descendIntoRepositories) || folder.depth >= maxDepth) {
          continue;
        }
        for (const child of listing.children) {
          if (seen.has(child.realPath)) {
            continue;
          }
          seen.add(child.realPath);
          if (child.isIgnored) {
            // An ignored name is never searched inside, but a repository that carries it is still a repository
            if (await hasGitEntry(child.path)) {
              found.push({ path: child.path, name: child.name });
            }
            continue;
          }
          next.push({ path: child.path, realPath: child.realPath, depth: folder.depth + 1 });
        }
      }
      // 3. Budgets: the cost of what was read so far, checked between batches so the walk stays responsive
      if (truncatedBy === undefined && foldersVisited >= maxFolders && (next.length > 0 || start + concurrency < wave.length)) {
        truncatedBy = "folders";
      } else if (truncatedBy === undefined && now() - startedAt >= maxDurationMs && (next.length > 0 || start + concurrency < wave.length)) {
        truncatedBy = "time";
      }
    }
    wave = next;
  }

  // Drop the extras in discovery (breadth-first) order, before sorting, so the shallow repositories are the ones kept.
  // This also covers a repository with an ignored name, which is added outside the check inside the loop.
  if (found.length > maxResults) {
    found.length = maxResults;
    truncatedBy ??= "results";
  }
  found.sort(compareRepositories);
  return { repositories: found, truncatedBy, foldersVisited };
}
