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

/** Calls `onChange` whenever Source Control opens or closes a repository. */
export async function watchSourceControlRepositories(onChange: () => void): Promise<vscode.Disposable> {
  const api = await getGitApi();
  if (api === undefined) {
    return new vscode.Disposable(() => undefined);
  }
  return vscode.Disposable.from(api.onDidOpenRepository(onChange), api.onDidCloseRepository(onChange));
}
