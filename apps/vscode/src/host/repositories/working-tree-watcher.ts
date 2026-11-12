/**
 * The working-tree half of a repository watcher in the extension host (docs/plan/04-performance R5-06, finding F3).
 *
 * VS Code already runs one file watcher, out of process, for every workspace folder, and it honors the user's
 * `files.watcherExclude`. GitExt used to add its own recursive `fs.watch` inside the extension host (shared by every
 * extension) for the same tree. For a repository inside a workspace folder this now asks VS Code's watcher instead:
 * `createFileSystemWatcher(new RelativePattern(root, "**\/*"))` shares it.
 *
 * A repository outside every workspace folder (one opened by hand) keeps `NativeFileWatcher`: VS Code would start a
 * separate recursive watcher for it anyway.
 *
 * Both deliver the same thing: batches of paths relative to the repository root, with the git dir, `node_modules` and
 * the folders git ignores already left out.
 */
import * as vscode from "vscode";
import { isUnderIgnoredPath, NativeFileWatcher } from "@gitext/node";
import type { WatchOptions } from "@gitext/core/interfaces";

/** Changes arriving within this window are reported as one batch (a checkout touches thousands of files). */
const BATCH_MS = 50;
/** Events this soon after starting are dropped, like `NativeFileWatcher` does: the start-up state is read when the repository opens. */
const SETTLE_MS = 250;

export type WorkingTreeListener = (relativePaths: readonly string[]) => void;

/** What `watchWorkingTree` needs from the system, injectable for tests. */
export interface WorkingTreeWatchDeps {
  readonly nativeWatch?: (root: string, options: WatchOptions, listener: WorkingTreeListener) => () => void;
}

/** `path` relative to `root`, with `/` separators, or `undefined` when it is not inside it. */
export function relativeTo(root: string, path: string): string | undefined {
  const normalizedRoot = root.replaceAll("\\", "/").replace(/\/+$/, "");
  const normalizedPath = path.replaceAll("\\", "/");
  if (normalizedPath === normalizedRoot || !normalizedPath.startsWith(`${normalizedRoot}/`)) {
    return undefined;
  }
  return normalizedPath.slice(normalizedRoot.length + 1);
}

/** True for paths inside the git dir or `node_modules`: VS Code reports some of them, and none concerns the working tree. */
export function isNoise(relativePath: string): boolean {
  return relativePath.split("/").some((segment) => segment === ".git" || segment === "node_modules");
}

export function watchWorkingTree(workingDir: string, options: WatchOptions, listener: WorkingTreeListener, deps: WorkingTreeWatchDeps = {}): () => void {
  const root = vscode.Uri.file(workingDir);
  if (vscode.workspace.getWorkspaceFolder(root) === undefined) {
    const nativeWatch =
      deps.nativeWatch ?? ((nativeRoot, nativeOptions, onBatch) => new NativeFileWatcher().watch(nativeRoot, nativeOptions, (events) => onBatch(events.map((event) => event.path))));
    return nativeWatch(workingDir, options, listener);
  }

  const startedAt = Date.now();
  let pending: string[] = [];
  let timer: ReturnType<typeof setTimeout> | undefined;
  const flush = (): void => {
    timer = undefined;
    const batch = pending;
    pending = [];
    if (batch.length > 0) {
      listener(batch);
    }
  };
  const onEvent = (uri: vscode.Uri): void => {
    if (Date.now() - startedAt < SETTLE_MS) {
      return;
    }
    const relative = relativeTo(workingDir, uri.fsPath);
    if (relative === undefined || isNoise(relative)) {
      return;
    }
    // Folders git ignores (a build's `dist/`): read on every event, as the list is filled in after start-up
    if (isUnderIgnoredPath(relative, options.ignorePaths ?? [])) {
      return;
    }
    pending.push(relative);
    timer ??= setTimeout(flush, BATCH_MS);
  };
  const watcher = vscode.workspace.createFileSystemWatcher(new vscode.RelativePattern(root, "**/*"));
  const subscriptions = [watcher.onDidCreate(onEvent), watcher.onDidChange(onEvent), watcher.onDidDelete(onEvent)];
  return () => {
    clearTimeout(timer);
    for (const subscription of subscriptions) {
      subscription.dispose();
    }
    watcher.dispose();
  };
}
