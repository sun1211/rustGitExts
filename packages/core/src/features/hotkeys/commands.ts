/** Hotkey-able command ids, grouped by scope (architect §4.3 `features/hotkeys`). Reduced from the original's full per-form command list to what the desktop UI wires today. */

export const HOTKEY_SCOPES = ["Browse", "RevisionGrid", "Commit", "FileViewer"] as const;
export type HotkeyScope = (typeof HOTKEY_SCOPES)[number];

export const BROWSE_COMMANDS = [
  "refresh",
  "fetch",
  "pull",
  "push",
  "stash",
  "popStash",
  "commit",
  "openTools",
  "openSettings",
  "checkoutBranch",
  "goToCommit",
  "goToCurrentRevision",
  "findInList",
  "commandLog",
  "openRepository",
  "fileExplorer",
  // Menu-bar commands (macOS accelerators live here so rebinding updates the native menu).
  "newRepository",
  "cloneRepository",
  "closeRepository",
  "showDashboard",
  "filterCommits",
  "toggleSidebar",
  "toggleDetails",
  "openTerminal",
  "newBranch",
  "mergeBranch",
  "goToParent",
  "goToChild",
] as const;
export const REVISION_GRID_COMMANDS = ["cherryPick", "revertCommit", "checkoutRevision"] as const;
export const COMMIT_COMMANDS = ["commitCurrent", "amendCommit"] as const;
export const FILE_VIEWER_COMMANDS = ["nextHunk", "previousHunk"] as const;

export type BrowseCommand = (typeof BROWSE_COMMANDS)[number];
export type RevisionGridCommand = (typeof REVISION_GRID_COMMANDS)[number];
export type CommitCommand = (typeof COMMIT_COMMANDS)[number];
export type FileViewerCommand = (typeof FILE_VIEWER_COMMANDS)[number];
export type HotkeyCommand = BrowseCommand | RevisionGridCommand | CommitCommand | FileViewerCommand;

export const COMMANDS_BY_SCOPE: Readonly<Record<HotkeyScope, readonly HotkeyCommand[]>> = {
  Browse: BROWSE_COMMANDS,
  RevisionGrid: REVISION_GRID_COMMANDS,
  Commit: COMMIT_COMMANDS,
  FileViewer: FILE_VIEWER_COMMANDS,
};
