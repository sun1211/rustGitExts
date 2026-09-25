/**
 * Stable ids for every action reachable from a menu bar entry (and, through the hotkey map, from a
 * key press). A command is data — an id plus simple arguments — so it can cross the IPC boundary
 * between the native macOS menu (main process) and the code that runs it (renderer).
 * Naming: `<area>.<verb>`.
 */
export const APP_COMMAND_IDS = [
  // application
  "app.about",
  "app.checkUpdates",
  "app.settings",
  "app.quit",
  "app.commandLog",
  "app.manual",
  "app.changelog",
  "app.translate",
  "app.donate",
  "app.reportIssue",
  "app.shortcuts",
  "window.dashboard",
  // repository lifecycle
  "repo.create",
  "repo.open",
  "repo.openRecent",
  "repo.openFavorite",
  "repo.clearRecent",
  "repo.clone",
  "repo.close",
  // repository
  "repo.refresh",
  "repo.remotes",
  "repo.submodules",
  "repo.submodulesUpdateAll",
  "repo.submodulesSyncAll",
  "repo.worktrees",
  "repo.sparse",
  "repo.editFile",
  "repo.gc",
  "repo.verify",
  "repo.deleteIndexLock",
  "repo.reveal",
  "repo.openTerminal",
  "repo.settings",
  // edit / list
  "list.find",
  "list.focusFilter",
  "commit.copy",
  // view
  "view.branches",
  "view.toggleReflog",
  "view.toggleFirstParent",
  "view.column",
  "view.toggleLeftPanel",
  "view.toggleLowerPane",
  "view.infoPosition",
  // changes
  "changes.commit",
  "changes.undoLastCommit",
  "changes.reset",
  "changes.clean",
  "changes.addFiles",
  "changes.resolveConflicts",
  "stash.save",
  "stash.saveStaged",
  "stash.pop",
  "stash.apply",
  "stash.manage",
  "patch.format",
  "patch.apply",
  "patch.view",
  // branch
  "branch.create",
  "branch.checkout",
  "branch.delete",
  "branch.merge",
  "branch.rebase",
  "branch.cherryPick",
  "branch.revert",
  "branch.checkoutRevision",
  "branch.archive",
  "tag.create",
  "tag.delete",
  "op.resolve",
  "op.continue",
  "op.skip",
  "op.abort",
  // remote
  "remote.fetch",
  "remote.fetchAll",
  "remote.fetchPruneAll",
  "remote.pull",
  "remote.pullMerge",
  "remote.pullRebase",
  "remote.push",
  // history
  "history.goHead",
  "history.goCommit",
  "history.goParent",
  "history.goChild",
  "history.goMergeBase",
  "history.compareSelected",
  "history.compareCurrent",
  "history.compareWorkingDir",
  "history.compareBranch",
  "history.fileHistory",
  "history.blame",
  "history.grep",
  "history.reflog",
  "history.filterDialog",
  "history.resetFilters",
  "bisect.dialog",
  "bisect.start",
  "bisect.good",
  "bisect.bad",
  "bisect.skip",
  "bisect.stop",
] as const;

export type AppCommandId = (typeof APP_COMMAND_IDS)[number];

/** Arguments are plain scalars so a command survives structured cloning over IPC. */
export type AppCommandArg = string | number | boolean;

export interface AppCommand {
  readonly id: AppCommandId;
  readonly args?: readonly AppCommandArg[] | undefined;
}

const ID_SET: ReadonlySet<string> = new Set(APP_COMMAND_IDS);

/** Narrowing guard for ids arriving from outside (IPC payloads): never trust the wire. */
export function isAppCommandId(value: unknown): value is AppCommandId {
  return typeof value === "string" && ID_SET.has(value);
}

/** Validates an untrusted payload into an `AppCommand`, or `undefined` if it is malformed. */
export function toAppCommand(value: unknown): AppCommand | undefined {
  if (typeof value !== "object" || value === null) {
    return undefined;
  }
  const candidate = value as { readonly id?: unknown; readonly args?: unknown };
  if (!isAppCommandId(candidate.id)) {
    return undefined;
  }
  if (candidate.args === undefined) {
    return { id: candidate.id };
  }
  if (!Array.isArray(candidate.args) || !candidate.args.every((arg) => ["string", "number", "boolean"].includes(typeof arg))) {
    return undefined;
  }
  return { id: candidate.id, args: candidate.args as readonly AppCommandArg[] };
}
