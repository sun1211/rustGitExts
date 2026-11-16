# Contributions spec (`apps/vscode/package.json` → `contributes`)

The single reference for ids the extension exposes. Cards add entries here **and** in the manifest in
the same PR. V2-08 adds a test that fails when the manifest and this file disagree, or when a declared
command has no handler. Everything is namespaced `gitext.` so it never collides with the built-in Git
extension (`git.*`) or others.

## 1. Extension identity

| Field | Value |
|---|---|
| `name` / `publisher` | `gitext` / `gitext` (Q2: confirm publisher) |
| `displayName` | GitExt |
| `engines.vscode` | `^1.101.0` (Q1, confirmed by V0-02) |
| `extensionKind` | `["workspace"]` |
| `main` | `./dist/host/extension.cjs` |
| `activationEvents` | `workspaceContains:**/.git` is **not** used (too broad, slow). Activation is `onStartupFinished` plus implicit activation from contributed views and commands |
| `capabilities.untrustedWorkspaces` | `{ "supported": "limited", "description": "GitExt runs git only in trusted workspaces." }` — git hooks and config can execute code, so in Restricted Mode the extension shows a welcome view and runs nothing |
| `capabilities.virtualWorkspaces` | `false` (needs a real file system and `git`) |

## 2. Views

| Container | View id | Type | Shown when | Card |
|---|---|---|---|---|
| Source Control (the built-in `scm` container; GitExt adds **no** activity-bar icon of its own) | `gitext.repositories` ("GitExt Repositories") | tree | always | V2-01 |
| | `gitext.branches` | tree | `gitext.hasRepo` | V2-02 |
| | `gitext.remotes` | tree | `gitext.hasRepo` | V2-02 |
| | `gitext.tags` | tree | `gitext.hasRepo` | V2-02 |
| | `gitext.stashes` | tree | `gitext.hasRepo` | V2-02 |
| | `gitext.submodules` | tree | `gitext.hasSubmodules` | V2-02 |
| | `gitext.worktrees` | tree | `gitext.hasWorktrees` | V2-02 |
| | `gitext.commitDetails` | webview view | `gitext.hasRepo` | V3-05 |
| SCM | source control id `gitext` | SCM provider | `config.gitext.scm.enabled` | V2-04 |

**Welcome views** (`viewsWelcome`): no git found → "Install git / set `gitext.git.path`" (V1-04);
Restricted Mode → "Trust this workspace" (V1-04); no repository → Open / Clone / Init buttons +
Recent (V2-01).

**Webview panels** (`viewType`): `gitext.browse`, `gitext.fileHistory`, `gitext.blame`,
`gitext.compare`, `gitext.dialog` (one type for all dialogs, routed by `dialogId`), `gitext.settings`.
**Custom editor:** `gitext.rebaseTodo` for the file pattern `**/git-rebase-todo` (V4-07, priority `option`).
All panels register a `WebviewPanelSerializer` so they come back after a window reload (V3-01).

## 3. Commands

Naming: `gitext.<verb><Object>`. Titles use category "GitExt" (palette shows `GitExt: Fetch`).
Every command takes optional arguments `{ repo?: string; ... }`; without them, it uses the active repo
and asks for anything missing through QuickPick. `enablement` uses the context keys of §4.

| Group | Commands | Card |
|---|---|---|
| Repositories | `openRepository`, `openRecent`, `initRepository`, `cloneRepository`, `closeRepository`, `selectActiveRepository`, `refresh`, `pinRepository`, `unpinRepository`, `removeRecent`, `setRepositoryCategory`, `clearRecent` | V2-01, V2-10, V4-04 |
| Browse | `browse` (open panel), `goToCommit`, `goToCurrentRevision`, `goToParent`, `goToChild`, `goToMergeBase`, `findInList`, `selectInTree`, `toggleBrowseLayout`, `showFileHistory`, `showBlame`, `toggleBlameAnnotations`, `blamePreviousRevision`, `compare`, `grep`, `showReflog` | V3-*, V4-11 |
| Working tree | `stage`, `stageAll`, `unstage`, `unstageAll`, `discard`, `discardAll`, `stageSelectedRanges`, `unstageSelectedRanges`, `revertSelectedRanges`, `openChanges`, `openFile`, `openFileAtRevision`, `addToGitignore`, `assumeUnchanged`, `skipWorktree`, `stopTracking`, `addFiles`, `clean` | V2-04, V2-05, V4-13 |
| Commit | `commit`, `commitAmend`, `commitSignOff`, `commitAndPush`, `openCommitDialog`, `undoLastCommit`, `createFixupCommit`, `createSquashCommit`, `createAmendCommit` | V2-04, V4-01, V4-06, V4-07 |
| Branches & tags | `checkoutBranch`, `checkoutRevision`, `createBranch`, `renameBranch`, `deleteBranch`, `deleteBranches`, `createTag`, `deleteTag`, `merge`, `rebase`, `resetCurrentBranch`, `resetAnotherBranch`, `resetChanges`, `cherryPick`, `revert`, `filterForBranch` | V2-06, V4-05..08 |
| Remote | `fetch`, `fetchAll`, `fetchPruneAll`, `pull`, `pullMerge`, `pullRebase`, `openPullDialog`, `push`, `openPushDialog`, `manageRemotes`, `deleteRemoteBranch`, `openRemoteUrl`, `pruneRemote` | V4-02..04 |
| In progress | `continueOperation`, `skipOperation`, `abortOperation`, `resolveConflicts`, `acceptOurs`, `acceptTheirs`, `markResolved`, `openMergeEditor`, `runMergetool`, `editRebaseTodo` | V4-07..09 |
| Stash | `stash`, `stashStaged`, `stashSelected`, `stashPop`, `stashApply`, `stashDrop`, `manageStashes` | V4-10 |
| History tools | `bisectStart`, `bisectGood`, `bisectBad`, `bisectSkip`, `bisectStop`, `formatPatch`, `applyPatch`, `viewPatchFile`, `editNotes`, `archive`, `recoverLostObjects` | V4-11, V4-12 |
| Repo tools | `manageSubmodules`, `updateSubmodules`, `syncSubmodules`, `manageWorktrees`, `createWorktree`, `openWorktree`, `sparseCheckout`, `editGitignore`, `editInfoExclude`, `editGitattributes`, `editMailmap`, `editGitConfig`, `compressDatabase`, `deleteIndexLock` | V4-13 |
| Settings & tools | `openSettings`, `openRepositorySettings`, `runScript`, `openDifftool`, `openTerminal`, `revealInOS`, `checkEnvironment`, `showCommandLog`, `showOutput`, `about`, `showChangelog`, `reportIssue` | V1-08, V5-* |

**Added by the Browse main window (V3-02/04/05/06/07):** `copyShortHash`, `copyCommitMessage`, `copyCommitAuthor`,
`copyCommitDate`, `copyRefName`, `copyCommitInfo`, `checkoutBranchAt`, `mergeInto`, `pushBranch`, `createStash`,
`compareSelected`, `compareToBranch`, `compareWithCurrent`, `compareToWorkingDirectory`, `copyFilePath`,
`copyFullFilePath`. The grid menu's submenus are `gitext.grid.copy`, `.advanced`, `.navigate`, `.view`, `.compare`.

### Menus (where commands appear)

| Menu location | Content | Card |
|---|---|---|
| `scm/title` (when `scmProvider == gitext`) | Commit, Refresh, Pull, Push, Fetch, `…` submenu: Commit dialog, Amend, Stash ▸, Branch ▸, Remote ▸, In progress ▸ | V2-04 |
| `scm/resourceGroup/context`, `scm/resourceState/context` | stage/unstage/discard all, per-file actions incl. assume/skip/stop tracking, add to .gitignore, history, blame | V2-04 |
| `view/title` of each tree | refresh, collapse all, create (branch/tag/stash/worktree), filter | V2-02 |
| `view/item/context` | per node kind, mirrors desktop §5 menus; `viewItem` values in §4 | V2-02 |
| `editor/title`, `editor/title/context`, `editor/context` | Open changes, File history, Blame toggle, Stage selected ranges (in diff editor for working-tree files) | V2-05, V3-08 |
| `explorer/context` | File history, Blame, Open in GitExt Browse, Add to .gitignore | V2-09 |
| `webview/context` | Grid, file list and commit-info context menus (`webviewSection` values from `data-vscode-context`) | V3-07 |
| `commandPalette` | Hide argument-only commands (`when: false`) and repo-only commands without `gitext.hasRepo` | V2-08 |
| `statusBar` items | Not a menu; see V2-07 | V2-07 |

## 4. Context keys

| Key | Type | Meaning |
|---|---|---|
| `gitext.gitFound` | bool | `discoverGit` succeeded and version ≥ 2.43 |
| `gitext.hasRepo` | bool | an active repository exists |
| `gitext.repoCount` | number | sessions open |
| `gitext.repoState` | string | `clean`, `merging`, `rebasing`, `rebasing-interactive`, `cherry-picking`, `reverting`, `applying`, `bisecting` |
| `gitext.hasConflicts` | bool | unmerged entries exist |
| `gitext.isDetached` | bool | detached HEAD |
| `gitext.canStartOperation` | bool | core `canStartNewOperation` (no operation running, no blocking state) |
| `gitext.hasStash`, `gitext.hasSubmodules`, `gitext.hasWorktrees`, `gitext.hasRemotes` | bool | populate view visibility |
| `gitext.browseFocused` | bool | a Browse panel is active (for keybindings) |
| `gitext.blameActive` | bool | blame annotations on in the active editor |
| `viewItem` values | string | `branch`, `branch.current`, `branch.folder`, `remote`, `remoteBranch`, `tag`, `stash`, `submodule`, `worktree`, `worktree.current`, `repo.recent`, `repo.pinned`, `repo.category` |
| `webviewSection` values | string | `grid.commit`, `grid.commit.multi`, `grid.artificial` (Uncommitted changes), `grid.index` (Staged changes), `files.worktree`, `files.index`, `files.commit`, `files.range` (two commits compared), `files.tree` (File tree tab), `commitInfo` |
| Grid row keys (in `data-vscode-context`) | bool | `hasLocalBranch`, `hasOtherLocalBranch`, `hasOtherBranch`, `hasTag`, `hasRef`, `isHead`, `isMerge`; file rows: `isUntracked`, `isDeleted` |

## 5. Default keybindings (V5-03)

Generated from core's default keymap (`features/hotkeys`) and filtered: keys VS Code already uses
by default are **not** bound. Users bind the rest in Keyboard Shortcuts. Proposed defaults, to confirm
under Q4 (V5-03 verifies against VS Code's default keybindings for each OS):

| Command | Win/Linux | macOS | `when` |
|---|---|---|---|
| `gitext.browse` | `Ctrl+Alt+G B` | `Cmd+Alt+G B` | — |
| `gitext.openCommitDialog` | `Ctrl+Alt+G C` | `Cmd+Alt+G C` | `gitext.hasRepo` |
| `gitext.pull` | `Ctrl+Alt+G L` | `Cmd+Alt+G L` | `gitext.hasRepo` |
| `gitext.push` | `Ctrl+Alt+G P` | `Cmd+Alt+G P` | `gitext.hasRepo` |
| `gitext.fetch` | `Ctrl+Alt+G F` | `Cmd+Alt+G F` | `gitext.hasRepo` |
| `gitext.checkoutBranch` | `Ctrl+Alt+G .` | `Cmd+Alt+G .` | `gitext.hasRepo` |
| `gitext.stash` | `Ctrl+Alt+G S` | `Cmd+Alt+G S` | `gitext.hasRepo` |
| `gitext.showCommandLog` | `Ctrl+Alt+G F12` | `Cmd+Alt+G F12` | — |
| `gitext.refresh` | `F5` | `Cmd+R` | `gitext.browseFocused` |
| `gitext.goToCommit` | `Ctrl+G` | `Cmd+G` | `gitext.browseFocused` |
| `gitext.findInList` | `Ctrl+F` | `Cmd+F` | `gitext.browseFocused` |
| `gitext.cherryPick` / `gitext.revert` | `Ctrl+Shift+C` / `Ctrl+Shift+R` | `Cmd+Shift+C` / `Cmd+Shift+R` | `gitext.browseFocused` |

Keys scoped to `gitext.browseFocused` mirror desktop's Browse/RevisionGrid scopes. Inside the webview,
keys are forwarded to the host as `executeCommand`, so the same binding works whether focus is in the
grid or on the panel tab.

## 6. Configuration (`gitext.*`, VS Code Settings UI)

Only behaviour of the extension host. GitExt's own settings stay in core (`gitext.openSettings`, D3).

| Key | Type / default | Meaning | Card |
|---|---|---|---|
| `gitext.git.path` | string / `""` | Explicit git executable (else `discoverGit`) | V1-04 |
| `gitext.repositoryScanMaxDepth` | number / `1` | Nested repo discovery depth under each workspace folder | V1-04 |
| `gitext.repositoryScanIgnoredFolders` | string[] / `["node_modules"]` | Skipped during discovery | V1-04 |
| `gitext.scm.enabled` | bool / `true` | Register the GitExt SCM provider (D2) | V2-04 |
| `gitext.decorations.enabled` | `"auto" \| "on" \| "off"` / `"auto"` | File decorations; `auto` = off while `vscode.git` is enabled | V2-09 |
| `gitext.blame.inline` | bool / `false` | Inline blame of the current line | V3-08 |
| `gitext.autoFetch.intervalMinutes` | number / `0` | Background fetch (0 = off) | V4-02 |
| `gitext.outputChannel.showOnError` | bool / `true` | Reveal output when an operation fails | V1-07 |
| `gitext.browse.openOnStartup` | bool / `false` | Open the Browse panel when a repo is discovered | V3-01 |
| `gitext.statusBar.enabled` | bool / `true` | Show the GitExt status bar items | V2-07 |
