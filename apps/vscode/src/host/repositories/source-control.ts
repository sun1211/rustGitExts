/**
 * Repositories VS Code's own Source Control view lists, read from the built-in `vscode.git` extension, so
 * the repo dropdown shows every repository Source Control does (the folder scan alone misses ones outside
 * its depth/time budget or outside the workspace folders).
 */
import * as vscode from "vscode";
import { basename } from "node:path";
import type { DiscoveredRepository } from "./discovery.js";

interface GitApiRepository {
  readonly rootUri: vscode.Uri;
}

interface GitApi {
  readonly repositories: readonly GitApiRepository[];
  readonly onDidOpenRepository: vscode.Event<GitApiRepository>;
  readonly onDidCloseRepository: vscode.Event<GitApiRepository>;
  openRepository(root: vscode.Uri): Promise<GitApiRepository | null>;
}

interface GitExtensionExports {
  getAPI(version: 1): GitApi;
}

async function getGitApi(): Promise<GitApi | undefined> {
  const extension = vscode.extensions.getExtension<GitExtensionExports>("vscode.git");
  if (extension === undefined) {
    return undefined;
  }
  try {
    // The git extension may be disabled by the user: then Source Control has nothing to mirror
    const exports = extension.isActive ? extension.exports : await extension.activate();
    return exports.getAPI(1);
  } catch {
    return undefined;
  }
}

/** Repositories currently open in Source Control (empty when the git extension is unavailable). */
export async function listSourceControlRepositories(): Promise<readonly DiscoveredRepository[]> {
  const api = await getGitApi();
  if (api === undefined) {
    return [];
  }
  return api.repositories.map((repository) => ({
    path: repository.rootUri.fsPath,
    name: basename(repository.rootUri.fsPath),
  }));
}

/**
 * The most repositories GitExt opens in Source Control in one session. VS Code's own Git watches each one it has
 * open and runs `git status` on it at start-up and after every change, so opening dozens makes VS Code itself slow.
 */
export const SOURCE_CONTROL_OPEN_LIMIT = 10;

export interface SourceControlOpenPlan {
  /** What to open now, in order. */
  readonly toOpen: readonly string[];
  /** Candidates left out because the limit was reached. */
  readonly skipped: number;
}

/**
 * Chooses which of `candidates` to open in Source Control. `preferred` (the active repository, then the ones the
 * user opened by hand) come first, then the rest in the order given (the list is sorted by name). Paths already
 * opened earlier in this session are not opened again, and they count against `limit`.
 */
export function planSourceControlOpens(
  candidates: readonly string[],
  preferred: readonly string[],
  alreadyOpened: ReadonlySet<string>,
  limit: number = SOURCE_CONTROL_OPEN_LIMIT,
): SourceControlOpenPlan {
  const fresh = candidates.filter((path) => !alreadyOpened.has(path));
  const freshSet = new Set(fresh);
  const preferredFresh = [...new Set(preferred)].filter((path) => freshSet.has(path));
  const preferredSet = new Set(preferredFresh);
  const ordered = [...preferredFresh, ...fresh.filter((path) => !preferredSet.has(path))];
  const room = Math.max(0, limit - alreadyOpened.size);
  return { toOpen: ordered.slice(0, room), skipped: Math.max(0, ordered.length - room) };
}

/** Opens repositories in Source Control (VS Code's git only auto-detects a shallow set, so nested ones are missing). */
export async function openInSourceControl(paths: readonly string[]): Promise<void> {
  const api = await getGitApi();
  if (api === undefined) {
    return;
  }
  const open = new Set(api.repositories.map((repository) => repository.rootUri.fsPath));
  for (const path of paths) {
    if (open.has(path)) {
      continue;
    }
    try {
      await api.openRepository(vscode.Uri.file(path));
    } catch {
      // One repository failing to open must not stop the rest
    }
  }
}

/** Calls `onChange` whenever Source Control opens or closes a repository. */
export async function watchSourceControlRepositories(onChange: () => void): Promise<vscode.Disposable> {
  const api = await getGitApi();
  if (api === undefined) {
    return new vscode.Disposable(() => undefined);
  }
  return vscode.Disposable.from(api.onDidOpenRepository(onChange), api.onDidCloseRepository(onChange));
}
