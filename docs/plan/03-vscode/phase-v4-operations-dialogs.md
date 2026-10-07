# Phase V4: Operations and dialogs

**Goal:** every git operation of the desktop app is available, through quick native flows for the
common path and a GitExt dialog webview (`gitext.dialog`, routed by `dialogId`) for the full option set.
Safety rules come from core: auto-stash, force-with-lease, confirmations, abort paths.

**Gate:**
- Every `feature-map.md` row assigned to a V4 card is ✅.
- Integration suite covers, against fixture repos: commit with all options, amend, pull merge/rebase,
  push (new branch, rejected non-ff, force-with-lease), clone, remotes CRUD, branch/tag CRUD, merge with
  conflict → resolve → continue, interactive rebase (reorder, squash, reword, drop), cherry-pick and
  revert of a merge commit, stash with options, bisect to culprit, format/apply patch, submodule add/update,
  worktree create/open/delete, clean preview vs run.
- Manual: the desktop checklist §26 flows performed in VS Code on one OS (V6-07 repeats on all three).
- Isolation check and desktop suites green.

**Waves:** **A:** V4-01, V4-02, V4-05, V4-09 · **B:** V4-03, V4-04, V4-06, V4-10 · **C:** V4-07, V4-08, V4-11 · **D:** V4-12, V4-13.

Dialog convention for this phase: every dialog is a React screen under
`apps/vscode/src/webview/dialogs/<name>/`, ported from the matching desktop file (I5). It opens through
`PanelManager.open("gitext.dialog", { dialogId, args })`, beside the active editor, and closes itself on
success. Field layout follows `docs/plan/01-master-parity/original-ui-layout-reference.md`, and styling
comes from the theme bridge. Shared bits (`dialog-kit`, pickers) are ported once in V4-01 into
`apps/vscode/src/webview/dialogs/kit/`.

---

### V4-01 · Commit dialog (full)
- **Lane:** UI + VSC · **Size:** L · **Agent fit:** any
- **Depends on:** V2-04, V3-01 · **Unblocks:** V4-02 (commit & push), V4-08 · **Parallel-safe with:** V4-02, V4-05, V4-09
- **Read first:** `apps/desktop/src/renderer/dialogs/{commit-dialog,commit-templates,dialog-kit}.tsx`; `packages/core/src/services/commit-service.ts`; `packages/core/src/features/commit-message`; checklist §10.
- **Creates / modifies:** `apps/vscode/src/webview/dialogs/{kit,commit}/**`; commands `openCommitDialog`, `commitAmend`, `commitSignOff`, `commitAndPush`; tests.
- **Steps:**
  1. Port dialog-kit and the commit dialog. Unstaged/staged lists, embedded diff of the selected file with line staging (core patches), message editor with history menu and templates (+ edit templates), second-line-empty rule.
  2. Options: amend (loads previous message, confirmation), sign-off, no-verify, GPG (default/none/default key/specific key), author override, reset author, allow empty, commit & push, stash staged, reset all, close after commit / when all committed.
  3. Shares message state with the SCM input box (`.git/COMMITMESSAGE`), so switching between them loses nothing.
  4. Merge in progress: default merge message + "Solve merge conflicts" button (V4-08).
  5. Pre-commit hook failure shows hook output (V1-07 output) and keeps the dialog open.
- **Acceptance:**
  - [ ] Integration per option: amend, sign-off line, `--no-verify` skips a failing hook, author override, GPG with a test key (Linux CI only), commit & push.
  - [ ] Port of desktop commit dialog tests that do not need Electron (list in handoff).
- **Verify:** `pnpm --filter @gitext/vscode test:webview -- commit-dialog`; `test:integration -- commit`.

### V4-02 · Fetch and pull
- **Lane:** VSC + UI · **Size:** M · **Agent fit:** any
- **Depends on:** V1-03, V1-07, V3-01 · **Unblocks:** V4-08 (pull conflicts) · **Parallel-safe with:** V4-01, V4-05, V4-09
- **Read first:** `apps/desktop/src/renderer/dialogs/remote-dialogs.tsx` (pull); `packages/core/src/services/remote-service.ts`; checklist §8.1, §8.2.
- **Creates / modifies:** `apps/vscode/src/host/workbench/remote/{fetch-pull-commands,auto-fetch}.ts`; `apps/vscode/src/webview/dialogs/pull/**`; commands `fetch`, `fetchAll`, `fetchPruneAll`, `pull`, `pullMerge`, `pullRebase`, `openPullDialog`; tests.
- **Steps:**
  1. Quick commands run through V1-07 with core's default pull action setting.
  2. Pull dialog: remote or URL, branch (remote branch suggestions), merge / rebase / fetch-only, auto-stash, tags (follow / none / all), prune (+ tags), "Manage remotes…".
  3. Auto-fetch timer (`gitext.autoFetch.intervalMinutes`), paused when the window is not focused and when an operation runs; never prompts for credentials in the background (no interactive hooks → fail silently into the log).
  4. Conflict during pull → V4-09 in-progress UX, not an error.
- **Acceptance:**
  - [ ] Integration: fetch-only leaves branch; merge fast-forwards; rebase replays; auto-stash carries changes across; pull from URL; prune removes stale remote branch.
  - [ ] Background auto-fetch never shows an InputBox (test).
- **Verify:** `pnpm --filter @gitext/vscode test:integration -- pull`.

### V4-03 · Push dialog
- **Lane:** UI + VSC · **Size:** L · **Agent fit:** any
- **Depends on:** V4-02 · **Unblocks:** — · **Parallel-safe with:** V4-04, V4-06, V4-10
- **Read first:** `apps/desktop/src/renderer/dialogs/remote-dialogs.tsx` (push); `packages/core/src/services/remote-service.ts` (`ForcePushMode`, `PushRef`); checklist §8.3.
- **Creates / modifies:** `apps/vscode/src/webview/dialogs/push/**`; commands `push`, `openPushDialog`; tests.
- **Steps:**
  1. Quick push: current branch to its upstream; no upstream → confirm "publish and track" (core's new-branch confirmation).
  2. Dialog tabs: branch (remote/URL, local → remote branch, track, force-with-lease, force), tags (one/all, force), multiple branches (rows with push/force/delete, select all/tracked/none).
  3. Force confirmations per Confirmations settings; force is always `--force-with-lease` unless the user picks plain force explicitly (core policy).
  4. Rejected push shows git's message with "Pull…" action; nothing lost.
- **Acceptance:**
  - [ ] Integration: new branch with tracking; rejected non-ff + pull + push; force-with-lease refuses when the remote moved; tags push; delete remote branch via multiple-branches tab.
- **Verify:** `pnpm --filter @gitext/vscode test:integration -- push`.

### V4-04 · Clone, remotes manager, delete remote branch
- **Lane:** UI + VSC · **Size:** L · **Agent fit:** any
- **Depends on:** V1-03, V2-10, V3-01 · **Unblocks:** — · **Parallel-safe with:** V4-03, V4-06, V4-10
- **Read first:** `apps/desktop/src/renderer/dialogs/remote-dialogs.tsx` (clone, remotes, delete remote branch); checklist §8.4–§8.6.
- **Creates / modifies:** `apps/vscode/src/webview/dialogs/{clone,remotes}/**`; `apps/vscode/src/host/workbench/remote/remote-commands.ts`; commands `cloneRepository`, `manageRemotes`, `deleteRemoteBranch`, `pruneRemote`, `openRemoteUrl`; tests.
- **Steps:**
  1. Quick clone: URL InputBox (clipboard pre-fill if it looks like a URL) → parent folder → clone with progress → open choice (window / workspace / new window).
  2. Clone dialog for full options: subdirectory preview, bare, submodules, shallow (depth), branch.
  3. Remotes dialog: add, edit URL, rename, separate push URL, delete (confirm), prune, label color (`remote.<name>.color`), default pull behaviour tab (per-branch remote/merge).
  4. Delete remote branch: multi-select QuickPick + "also delete local tracking branch" + confirm.
- **Acceptance:**
  - [ ] Integration: clone shallow with submodules opens result; remote add → second save edits instead of re-adding; delete remote branch + local tracking.
- **Verify:** `pnpm --filter @gitext/vscode test:integration -- clone remotes`.

### V4-05 · Branch and tag operations, checkout dialogs
- **Lane:** VSC + UI · **Size:** M · **Agent fit:** any
- **Depends on:** V2-06, V3-01 · **Unblocks:** — · **Parallel-safe with:** V4-01, V4-02, V4-09
- **Read first:** `apps/desktop/src/renderer/dialogs/{branch-dialogs,tag-dialogs}.tsx`; checklist §9.2–§9.6.
- **Creates / modifies:** `apps/vscode/src/host/workbench/branch/branch-commands.ts`; `apps/vscode/src/webview/dialogs/{tag,checkout}/**`; commands `renameBranch`, `deleteBranch`, `deleteBranches`, `createTag`, `deleteTag`, `checkoutRevision`; tests.
- **Steps:**
  1. Rename (InputBox with validation), delete one/many (multi-select; unmerged warning; force; "don't ask again" only for merged, desktop rule).
  2. Create tag dialog: lightweight/annotated, message, sign (default/specific key), force, push after. Delete tag (+ remotes multi-select).
  3. Checkout branch dialog (full desktop options, beyond the V2-06 quick flow) and checkout revision (picker, force, detached notice).
- **Acceptance:**
  - [ ] Integration: rename validation; delete unmerged requires force confirm; annotated tag object; tag exists → inline error, force moves it; delete tag on remote.
- **Verify:** `pnpm --filter @gitext/vscode test:integration -- branches tags`.

### V4-06 · Merge and reset
- **Lane:** UI + VSC · **Size:** M · **Agent fit:** any
- **Depends on:** V2-06, V3-01 · **Unblocks:** V4-08 · **Parallel-safe with:** V4-03, V4-04, V4-10
- **Read first:** `apps/desktop/src/renderer/dialogs/{branch-dialogs,revision-dialogs}.tsx` (merge, reset); `packages/core/src/services/{merge-rebase-service,reset-clean-service}.ts`; checklist §9.7, §9.8, §3.4.
- **Creates / modifies:** `apps/vscode/src/webview/dialogs/merge/**`; `apps/vscode/src/host/workbench/branch/reset-commands.ts`; commands `merge`, `resetCurrentBranch`, `resetAnotherBranch`, `resetChanges`, `undoLastCommit`; tests.
- **Steps:**
  1. Quick merge (pick ref → modal with ff/no-ff choice); Merge dialog: ff vs always merge commit, no-commit, squash, strategy, allow unrelated, message, add log messages (count).
  2. Reset current branch: pick mode soft/mixed/hard with core warnings (hard = modal, danger wording); reset another branch (not the checked-out one); reset changes (paths, optionally delete new files); undo last commit (soft reset, confirm).
- **Acceptance:**
  - [ ] Integration: no-ff merge commit; squash stages without commit; unrelated refused unless allowed; reset hard cancelled changes nothing, confirmed matches; reflog recovers (V4-11).
- **Verify:** `pnpm --filter @gitext/vscode test:integration -- merge reset`.

### V4-07 · Rebase, interactive todo editor, fixup/squash/amend commits
- **Lane:** UI + VSC · **Size:** L · **Agent fit:** any
- **Depends on:** V4-06, V3-07 · **Unblocks:** — · **Parallel-safe with:** V4-08, V4-11
- **Read first:** `apps/desktop/src/renderer/dialogs/rebase-dialogs.tsx`; `packages/core/src/features/rebase-todo`; core interactive rebase via `sequence.editor` (checklist §22); checklist §12.
- **Creates / modifies:** `apps/vscode/src/webview/dialogs/rebase/**`; `apps/vscode/src/host/workbench/rebase/{rebase-commands,rebase-todo-editor}.ts` (`CustomTextEditorProvider` for `git-rebase-todo`); commands `rebase`, `editRebaseTodo`, `createFixupCommit`, `createSquashCommit`, `createAmendCommit`; tests.
- **Steps:**
  1. Rebase dialog: onto (local/remote/commit), options (interactive, rebase merges, autosquash, autostash, ignore date, update refs), pre-set from git config.
  2. Interactive: todo grid (pick/reword/edit/squash/fixup/drop, reorder ↑↓ and drag, reword text) → core builds the todo; reword/edit stops use VS Code editors for messages (core editor hooks), edit stops hand over to V4-09.
  3. Custom editor for `git-rebase-todo` (priority `option`): when the user runs `git rebase -i` in a terminal with `GIT_SEQUENCE_EDITOR="code --wait"`, they can pick "GitExt Rebase Editor" — same grid, saves the text file.
  4. Fixup/squash/amend commit from grid (core `CommitService`), then offer autosquash rebase.
- **Acceptance:**
  - [ ] Integration: interactive rebase reorder + squash + reword + drop produces the expected history; abort restores.
  - [ ] Custom editor round-trips a todo file with comments untouched.
- **Verify:** `pnpm --filter @gitext/vscode test:integration -- rebase`; `test:webview -- rebase`.

### V4-08 · Conflicts, cherry-pick and revert
- **Lane:** VSC + UI · **Size:** L · **Agent fit:** local-any
- **Depends on:** V2-04, V4-01, V4-06 · **Unblocks:** — · **Parallel-safe with:** V4-07, V4-11
- **Read first:** `apps/desktop/src/renderer/dialogs/revision-dialogs.tsx` (cherry-pick, revert, resolve conflicts); `packages/core/src/services` `ConflictService`, `CherryPickService`, `RevertService`, `ExternalToolsService`; checklist §12; R6.
- **Creates / modifies:** `apps/vscode/src/host/workbench/conflicts/**`; `apps/vscode/src/webview/dialogs/{cherry-pick,revert,resolve}/**`; commands `resolveConflicts`, `acceptOurs`, `acceptTheirs`, `markResolved`, `openMergeEditor`, `runMergetool`, `cherryPick`, `revert`; tests.
- **Steps:**
  1. **Spike** (first commit): open VS Code's merge editor for a conflicted file using `gitext:` stage URIs (`:1/:2/:3`) via the `_open.mergeEditor` command; record whether it is usable from a third-party extension. Fall back to the plain conflict-marker editor (VS Code's inline CodeLens actions) plus GitExt actions.
  2. SCM "Merge Conflicts" group actions: Accept ours / theirs (core), Mark resolved, Delete file (for delete/modify), Open merge editor, Run mergetool (external, core argv), Rescan.
  3. Resolve dialog (webview) for the desktop list view incl. binary conflicts.
  4. Cherry-pick dialog: commits (multi), auto-commit off, add reference (`-x`), merge-commit parent picker. Revert dialog: auto-commit, parent picker.
- **Acceptance:**
  - [ ] Integration: merge conflict → ours/theirs/manual → continue; cherry-pick of a merge commit with parent 1; revert without commit stages the inverse.
  - [ ] Spike result recorded in the handoff (merge editor works / fallback used).
- **Verify:** `pnpm --filter @gitext/vscode test:integration -- conflicts cherry-pick revert`.

### V4-09 · In-progress operation UX (banners, status bar, continue/skip/abort)
- **Lane:** VSC + UI · **Size:** S · **Agent fit:** any
- **Depends on:** V2-07, V3-01 · **Unblocks:** V4-07, V4-08, V4-11, V4-12 · **Parallel-safe with:** V4-01, V4-02, V4-05
- **Read first:** `apps/desktop/src/renderer/browse/banners.tsx`; core `RepoState`; checklist §7.6.
- **Creates / modifies:** `apps/vscode/src/webview/browse/banners/**` (ported); `apps/vscode/src/host/workbench/in-progress.ts`; commands `continueOperation`, `skipOperation`, `abortOperation`; `scm/title` entries when `gitext.repoState != clean`; tests.
- **Steps:**
  1. Banner in Browse (merge / rebase n/m / interactive rebase / cherry-pick / revert / am / bisect), warning tone with conflicts, buttons Resolve / Continue (disabled with conflicts) / Skip / Abort (confirm).
  2. Status bar item (V2-07) and SCM title actions mirror the same commands; a one-time notification when an operation stops for conflicts.
- **Acceptance:**
  - [ ] Each state renders the right banner and actions (webview test per `RepoState`); abort asks first.
- **Verify:** `pnpm --filter @gitext/vscode test:webview -- banners`; `test -- in-progress`.

### V4-10 · Stash
- **Lane:** VSC + UI · **Size:** M · **Agent fit:** any
- **Depends on:** V2-02, V3-01 · **Unblocks:** — · **Parallel-safe with:** V4-03, V4-04, V4-06
- **Read first:** `apps/desktop/src/renderer/dialogs/stash-patch-dialogs.tsx`; `packages/core/src/services/stash-service.ts`; checklist §11.
- **Creates / modifies:** `apps/vscode/src/webview/dialogs/stash/**`; `apps/vscode/src/host/workbench/stash-commands.ts`; commands `stash`, `stashStaged`, `stashSelected`, `stashPop`, `stashApply`, `stashDrop`, `manageStashes`; tests.
- **Steps:**
  1. Quick commands: stash (message InputBox, include untracked toggle), stash staged, stash selected (from SCM multi-selection), pop/apply (QuickPick), drop (confirm).
  2. Manage stashes dialog: list, files, diff preview (native diff on click), apply/pop/drop; Stash changes tab with keep index, untracked, selected files.
  3. Conflicts on apply/pop → V4-09.
- **Acceptance:**
  - [ ] Integration: keep-index keeps staged; selected-files stash only those; drop asks first.
- **Verify:** `pnpm --filter @gitext/vscode test:integration -- stash`.

### V4-11 · History tools: bisect, reflog, compare, grep
- **Lane:** UI + VSC · **Size:** L · **Agent fit:** any
- **Depends on:** V3-06, V3-07, V4-09 · **Unblocks:** — · **Parallel-safe with:** V4-07, V4-08
- **Read first:** `apps/desktop/src/renderer/dialogs/history-dialogs.tsx`; core `BisectService`, reflog/grep parsers; checklist §13.
- **Creates / modifies:** `apps/vscode/src/webview/{compare,reflog,grep}/**`; `apps/vscode/src/host/workbench/bisect-commands.ts`; commands `bisectStart/Good/Bad/Skip/Stop`, `showReflog`, `compare`, `grep`; tests.
- **Steps:**
  1. Bisect: start from grid selection (good/bad) or QuickPick; grid markers; banner (V4-09); culprit notification with "Show commit".
  2. Reflog panel: ref select, entries grid, context actions (copy, create branch, reset, cherry-pick, revert).
  3. Compare panel: two revisions, swap, merge base, to working dir; file list → native diffs.
  4. Grep panel: pattern, revision, ignore case; results by file/line → open `gitext:` file at line.
- **Acceptance:**
  - [ ] Integration: bisect finds the first bad commit; reflog recovers a hard-reset commit; compare A↔B lists files; grep "no matches" state.
- **Verify:** `pnpm --filter @gitext/vscode test:integration -- bisect reflog compare grep`.

### V4-12 · Patches, notes, archive, recover lost objects
- **Lane:** UI + VSC · **Size:** L · **Agent fit:** any
- **Depends on:** V3-05, V4-09 · **Unblocks:** — · **Parallel-safe with:** V4-13
- **Read first:** `apps/desktop/src/renderer/dialogs/{stash-patch-dialogs,notes-dialog,repo-tools-dialogs}.tsx`; `apps/desktop/src/main/service-map.ts` (`applyOnePatch`); checklist §14.
- **Creates / modifies:** `apps/vscode/src/webview/dialogs/{format-patch,apply-patch,view-patch,archive,recover}/**`; commands `formatPatch`, `applyPatch`, `viewPatchFile`, `editNotes`, `archive`, `recoverLostObjects`; tests.
- **Steps:**
  1. Format patch (directory, commit range) → output files listed; apply patch (file(s), ignore whitespace, sign-off; mailbox → `am`, bare diff → apply, ported rule); `am` conflicts → V4-09.
  2. View patch file: file list + native diffs built from the patch (virtual `gitext-patch:` docs) without applying.
  3. Notes: editor opens an untitled document pre-filled; save writes the note (core); shown in Commit Details.
  4. Archive: revision, zip/tar, paths, between commits; save dialog.
  5. Recover lost objects: fsck options, dangling list, recover as branch/tag, remove dangling (confirm).
- **Acceptance:**
  - [ ] Integration: format-patch → apply on another branch reproduces the commit; tar with path filter contains only those files; recover a dropped stash commit as a branch.
- **Verify:** `pnpm --filter @gitext/vscode test:integration -- patches archive recover`.

### V4-13 · Repository tools: submodules, worktrees, sparse, clean, add, repo files, maintenance
- **Lane:** UI + VSC · **Size:** L · **Agent fit:** any
- **Depends on:** V2-02, V2-04, V3-01 · **Unblocks:** — · **Parallel-safe with:** V4-12
- **Read first:** `apps/desktop/src/renderer/dialogs/repo-tools-dialogs.tsx`; core `SubmoduleService`, `WorktreeService`, `SparseCheckoutService`, `CleanService`, `MaintenanceService`, `StagingService`; checklist §15, §7.2.
- **Creates / modifies:** `apps/vscode/src/webview/dialogs/{submodules,worktrees,sparse,clean,add-files,gitignore}/**`; `apps/vscode/src/host/workbench/repo-tools-commands.ts`; commands of `contributions-spec.md` §3 "Repo tools" and working-tree file flags; tests.
- **Steps:**
  1. Submodules dialog (list/status, add with branch, sync, update, pull, remove) + tree actions (V2-02).
  2. Worktrees: create (existing or new branch, folder) → open choice; delete (core guards); prune.
  3. Sparse checkout rules editor (cone mode), disable restores all files.
  4. Clean: modes, directories, include/exclude, **Preview** list then confirm.
  5. Add files (filter, force, dry-run preview); Add to .gitignore with live preview of matching files.
  6. Edit `.gitignore` / `info/exclude` / `.gitattributes` / `.mailmap` / `.git/config`: open the real file (path from `revParse --git-path`), create if missing; "Add default ignores" command inserts the core template.
  7. Assume unchanged / skip worktree / stop tracking (SCM + tree contexts); gc; delete `index.lock` (confirm, only when no git process runs).
- **Acceptance:**
  - [ ] Integration: submodule add + update; worktree create/open/delete; sparse enable/disable; clean preview lists exactly what the run deletes; stop tracking keeps the file on disk.
- **Verify:** `pnpm --filter @gitext/vscode test:integration -- repo-tools`.
