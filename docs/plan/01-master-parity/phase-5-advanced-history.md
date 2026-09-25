# Phase 5: Advanced history & repository features

**Goal:** everything left of the original's history and repository tooling:

- repo-state banners and gating
- conflict resolution (mergetool + built-in), merge, rebase (+ interactive), bisect, reflog, recover lost objects
- file history, blame, compare/diff dialogs, range-diff, difftool
- format/apply/view patch, archive
- submodules, worktrees, sparse checkout
- maintenance, grep, advanced diff modes, notes

**Gate:**
- Each original L3 flow (merge, rebase, conflict-resolution, submodule, file-history, diff-blame) has a service test and an E2E scenario, green on macOS + Windows.

**Waves:**
- **A:** P5-01, P5-02 (core part), P5-09, P5-10, P5-11, P5-12, P5-14, P5-15, P5-16, P5-17, P5-18
- **B:** P5-02 (UI part), P5-03, P5-04, P5-05, P5-07, P5-08, P5-13
- **C:** P5-06, P5-19, P5-20

---

### P5-01 · Repo-state banners + operation gating in UI
- **Lane:** UI · **Size:** S · **Agent fit:** any
- **Depends on:** P1-21, P1-03
- **Read first:** `$ORIG/src/app/GitUI/UserControls/RepoStateVisualiser.cs`, `FormBrowse` warnings for merge/rebase/bisect state; tests `GitUI.Tests/UserControls/RepoStateVisualiserTests.cs`.
- **Creates / modifies:** `packages/ui-dom/src/chrome/repo-state-banner.tsx` (with a `renderRepoStateBanner(state)` switch, as in convention §8.2), menu/toolbar enablement via `repo-state-gates`.
- **Acceptance:**
  - [ ] A banner per state with the correct actions (Continue/Skip/Abort/Resolve).
  - [ ] RepoStateVisualiser tests are ported.

### P5-02 · ConflictService + resolve-conflicts dialog + mergetool presets
- **Lane:** CORE-S + CORE-F + UI · **Size:** L · **Agent fit:** local-any
- **Depends on:** P1-24, P3-05, P2-14
- **Read first:** `$ORIG/.github/copilot-docs/L3-flows/conflict-resolution-flow.md`; `$ORIG/src/app/GitUI/CommandsDialogs/{FormResolveConflicts,MergeConflictHandler}.cs`, `GitModule.GetConflicts/RunMergeTool/HandleConflictSelectSide`, `$ORIG/src/app/GitCommands/DiffMergeTools/*.cs` (all 19 presets + `DiffMergeToolConfigurationManager`, `RegisteredDiffMergeTools`), `$ORIG/src/app/GitCommands/{CustomDiffMergeTool,CustomDiffMergeToolCache}.cs`; tests `DiffMergeTools/{DiffMergeToolConfigurationManagerTests,RegisteredDiffMergeToolsTests}.cs`, `CustomDiffMergeToolCacheTests.cs`.
- **Creates / modifies:**
  - `packages/core/src/features/tools/{diff-merge-presets.ts (per OS: win32/darwin/linux paths + args),tool-config.ts,index.ts}`
  - `packages/core/src/features/conflicts/{conflict-model.ts,index.ts}`, `packages/core/src/services/conflicts/{conflict-service.ts,index.ts}`
  - `packages/node/src/node-process-launcher.ts` (the mergetool/difftool launch implementation)
  - `packages/ui-dom/src/dialogs/resolve-conflicts-dialog.tsx`
  - tests
- **Steps:**
  1. Presets as data. macOS adds FileMerge (`opendiff`), Kaleidoscope (`ksdiff`), and Sublime Merge / VS Code / BC4 / P4Merge / KDiff3 / Meld / DiffMerge with their mac paths. Windows-only tools (TortoiseGit*, WinMerge, Araxis Windows path, VsDiffMerge) carry `platforms: ["win32"]`.
  2. `listConflicts()` returns the stage 1/2/3 ids, binary flags, and "deleted by us/them" kinds.
  3. Per-file actions: open the mergetool (`git mergetool --tool=<t> -- <path>`, or the custom cmd with `$BASE`/`$LOCAL`/`$REMOTE`/`$MERGED` from config), choose ours/theirs/base, open the built-in 3-way view (P5-03), and mark resolved (`add`/`rm`).
  4. When all are resolved, offer Continue (merge/rebase/cherry-pick/revert per state) or Commit.
  5. `MergeConflictHandler` behaviour: after any operation that ends in conflicts, automatically offer this dialog (hooked into OperationService results).
- **Acceptance:**
  - [ ] The DiffMergeTools tests are ported.
  - [ ] E2E: a merge with a conflict → choose theirs → continue → commit.

### P5-03 · Built-in 3-way merge view
- **Lane:** UI · **Size:** M · **Agent fit:** local-any
- **Depends on:** P5-02
- **Read first:** S1 report (Monaco); the original has no built-in 3-way merge (it's new), so read `FormResolveConflicts` for the context it shows.
- **Creates / modifies:** `packages/ui-dom/src/merge-view/{merge-view.tsx,conflict-markers.ts}` (parses `<<<<<<<`/`|||||||`/`=======`/`>>>>>>>` with diff3 style) + tests.
- **Acceptance:**
  - [ ] Accept ours/theirs/both per hunk.
  - [ ] Saving writes the file and marks it resolved on request.

### P5-04 · MergeService + merge dialog
- **Lane:** CORE-S + UI · **Size:** M · **Agent fit:** any
- **Depends on:** P5-02 (the conflict path), P1-10
- **Read first:** `$ORIG/.github/copilot-docs/L3-flows/merge-flow.md`; `$ORIG/src/app/GitUI/CommandsDialogs/FormMergeBranch.cs`.
- **Creates / modifies:** `packages/core/src/services/merge/*`, `packages/ui-dom/src/dialogs/merge-dialog.tsx` + tests.
- **Steps:**
  1. Options: no-ff / ff-only / default, squash, no-commit, add log messages (count), strategy (`-s`) + options (`-X`), and a custom message.
  2. `BeforeMerge`/`AfterMerge` scripts. Conflicts → P5-02. Abort and continue.
- **Acceptance:**
  - [ ] Integration per option.
  - [ ] E2E merge with conflict.

### P5-05 · RebaseService (state machine) + rebase dialog
- **Lane:** CORE-S + UI · **Size:** L · **Agent fit:** any
- **Depends on:** P5-02, P1-10
- **Read first:** `$ORIG/.github/copilot-docs/L3-flows/rebase-flow.md`; `$ORIG/src/app/GitUI/CommandsDialogs/FormRebase.cs`, `Commands.RebaseOptions.cs`, `GitModule.GetRebaseDir/InTheMiddleOfRebase`.
- **Creates / modifies:** `packages/core/src/services/rebase/{rebase-service.ts,rebase-state.ts,index.ts}`, `packages/ui-dom/src/dialogs/rebase-dialog.tsx` + tests.
- **Steps:**
  1. Options: onto, from/to range (the "specific range" option), interactive, autosquash, autostash, preserve/rebase merges, ignore date, committer-date-is-author-date, and update-refs.
  2. The state machine reads `rebase-merge/` and `rebase-apply/` (current step, total, stopped commit, conflicted files) and exposes `continue`, `skip`, `abort`, and `editTodo`.
  3. Entry points: the menu, the grid context menu "Rebase current branch on" (selected / interactively / advanced options), the CLI `rebase`, and the banner actions.
- **Acceptance:**
  - [ ] Every state transition is tested on real repos (integration).

### P5-06 · Interactive rebase todo editor + reword/edit/fixup
- **Lane:** CORE-F + NODE + UI · **Size:** L · **Agent fit:** local-any
- **Depends on:** P5-05
- **Read first:** `$ORIG/src/app/GitUI/Editor/RebaseTodoHighlightingStrategy.cs`, `Commands.EditTodoRebase`, `FormBrowse` "Edit commit" / "Reword commit" handlers, `CommitService` fixup/squash (P3-01).
- **Creates / modifies:**
  - `packages/core/src/features/rebase-todo/{todo-parser.ts,todo-serializer.ts,todo-model.ts,index.ts}`
  - `packages/node/src/editor-bridge/{sequence-editor.cjs,editor-server.ts}` (a `GIT_SEQUENCE_EDITOR` and `GIT_EDITOR` bridge like askpass: git calls the script, and the script asks the app over the socket for the edited content)
  - `packages/ui-dom/src/rebase-todo/rebase-todo-editor.tsx`
  - tests
- **Steps:**
  1. Todo model: pick/reword/edit/squash/fixup (`-C`/`-c`)/exec/break/drop/label/reset/merge/update-ref lines, and comments preserved.
  2. The UI is a reorderable list (drag, keyboard), with an action dropdown per line and a raw-text mode (Monaco with the todo highlighting).
  3. Reword: the editor bridge supplies the new message. Edit: stop at the commit, and the banner shows "Amend then Continue".
- **Acceptance:**
  - [ ] Integration: reorder + squash + reword on a real repo gives the expected history.

### P5-07 · Bisect
- **Lane:** CORE-S + UI · **Size:** M · **Agent fit:** any
- **Depends on:** P1-10, P5-01
- **Read first:** `$ORIG/src/app/GitUI/CommandsDialogs/BrowseDialog/FormBisect.cs`, the grid bisect context-menu items, `GitBisectOption.cs`.
- **Creates / modifies:** `packages/core/src/services/bisect/*`, `packages/ui-dom/src/dialogs/bisect-dialog.tsx`, bisect items in the grid context menu + tests.
- **Acceptance:**
  - [ ] Integration: find a seeded bad commit in ≤ log2(n)+1 steps.
  - [ ] Bisect refs are shown in the grid.

### P5-08 · Reflog + verify database / recover lost objects
- **Lane:** CORE-S + UI · **Size:** M · **Agent fit:** any
- **Depends on:** P1-19, P1-11
- **Read first:** `$ORIG/src/app/GitUI/CommandsDialogs/{FormReflog,FormVerify}.cs` (the lost-objects grid, "save as branch/tag", options).
- **Creates / modifies:** `packages/core/src/services/recovery/{reflog.ts,lost-objects.ts,index.ts}`, `packages/ui-dom/src/dialogs/{reflog-dialog.tsx,verify-dialog.tsx}` + tests.
- **Acceptance:**
  - [ ] Integration: a dropped stash is found as a lost commit and restored as a branch.

### P5-09 · File history window + blame window
- **Lane:** CORE-S + UI · **Size:** L · **Agent fit:** local-any
- **Depends on:** P2-08, P2-14, P1-22
- **Read first:** `$ORIG/.github/copilot-docs/L3-flows/{file-history-flow,diff-blame-flow}.md`; `$ORIG/src/app/GitUI/CommandsDialogs/{FormFileHistory,FormFileHistoryController,FormBlame}.cs`, `$ORIG/src/app/GitUI/UserControls/BlameControl.cs`, `$ORIG/src/app/GitUI/Editor/BlameAuthorMargin.cs`, `BlameViewerSettingsPage.cs`; tests `CommandsDialogs/FormFileHistoryControllerTests.cs`, `UserControls/BlameControlTests.cs`.
- **Creates / modifies:** `packages/core/src/services/history/{file-history.ts,blame.ts,index.ts}`, `packages/ui-dom/src/file-history/{file-history-window.tsx,blame-view.tsx,blame-gutter.ts}` + tests; the desktop window kinds `fileHistory` and `blame`; the CLI verbs `filehistory`, `blame`, `blamehistory`.
- **Steps:**
  1. File history reuses the grid with a path filter + `--follow` (a setting). Tabs: Diff, View, Blame. A submodule path shows its recorded commits.
  2. Blame: a Monaco read-only view with an author/date/sha gutter (colour by age per setting), click to select the commit, "blame previous revision", and an ignore-whitespace/moves option.
- **Acceptance:**
  - [ ] The FormFileHistoryController and BlameControl tests are ported.
  - [ ] E2E: open history of a renamed file and see pre-rename commits.

### P5-10 · Compare dialogs, range-diff, difftool
- **Lane:** CORE-S + UI · **Size:** M · **Agent fit:** any
- **Depends on:** P2-14, P5-02 (launcher)
- **Read first:** `$ORIG/src/app/GitUI/CommandsDialogs/{FormDiff,FormCompareToBranch}.cs`, `$ORIG/src/app/GitUI/HelperDialogs/{FormCommitDiff,FormChooseCommit,FormSelectMultipleBranches}.cs`, `GitModule.OpenWithDifftool/OpenWithDifftoolDirDiff/GetRangeDiffAsync`, `$ORIG/src/app/GitUI/CommandsDialogs/RevisionDiffContextMenuController.cs`; tests `RevisionDiffContextMenuControllerTests.cs`.
- **Creates / modifies:** `packages/ui-dom/src/dialogs/{compare-dialog.tsx,compare-to-branch-dialog.tsx,choose-commit-dialog.tsx,select-branches-dialog.tsx}`, diff-view context menu (open with difftool, dir-diff, copy, blame, history) + tests.
- **Steps:**
  1. Compare two revisions (merge-base mode for branches), to the working dir, and "Select as BASE / Compare to BASE" from the grid.
  2. Range-diff view (the P1-18 model).
  3. Open with difftool (single file / dir-diff), using the configured tool.
- **Acceptance:**
  - [ ] The RevisionDiffContextMenuController tests are ported.
  - [ ] Merge-base semantics are tested.

### P5-11 · Patches: format, apply, view
- **Lane:** CORE-S + UI · **Size:** M · **Agent fit:** any
- **Depends on:** P1-17, P1-11
- **Read first:** `$ORIG/src/app/GitUI/CommandsDialogs/{FormFormatPatch,FormApplyPatch,FormViewPatch}.cs`, `$ORIG/src/app/GitUI/UserControls/{PatchGrid,PatchFile}.cs`.
- **Creates / modifies:** `packages/core/src/services/patches/*`, `packages/ui-dom/src/dialogs/{format-patch-dialog.tsx,apply-patch-dialog.tsx,view-patch-dialog.tsx}` + tests.
- **Steps:**
  1. Format patch: a range, to a folder, and the email options. The original sends mail via SMTP; GitExt instead generates `.eml` files and opens the mail client (`mailto:`), because SMTP isn't available cross-platform. This is a documented reduction; confirm it with the owner in the PR.
  2. Apply: a mailbox (`am`) or a diff (`apply`), 3-way, ignore whitespace, sign-off. Continue/skip/abort for `am` (`InTheMiddleOfPatch`).
  3. View a patch file with the patch list and diff.
- **Acceptance:**
  - [ ] Integration: format → apply round trip.

### P5-12 · Archive
- **Lane:** CORE-S + UI · **Size:** S · **Agent fit:** any
- **Depends on:** P1-11
- **Read first:** `$ORIG/src/app/GitUI/CommandsDialogs/FormArchive.cs`.
- **Creates / modifies:** `packages/core/src/services/archive/*`, `packages/ui-dom/src/dialogs/archive-dialog.tsx` + tests.
- **Acceptance:**
  - [ ] zip/tar(.gz), with a subpath and a diff-only option (files changed between two revisions, as in the original).

### P5-13 · Submodules
- **Lane:** CORE-S + UI · **Size:** L · **Agent fit:** any
- **Depends on:** P1-23, P1-37
- **Read first:** `$ORIG/.github/copilot-docs/L3-flows/submodule-flow.md`; `$ORIG/src/app/GitUI/CommandsDialogs/{FormSubmodules,SubmodulesDialog/FormAddSubmodule,FormMergeSubmodule}.cs`, `$ORIG/src/app/GitCommands/Submodules/SubmoduleStatusProvider.cs`, `SubmoduleHelpers.cs`; tests `CommandsDialogs/FormAddSubmoduleTests.cs`, `Submodules/SubmoduleStatusProviderTests.cs`, `LeftPanel/SubmoduleFolderNodeTests.cs`.
- **Creates / modifies:** `packages/core/src/services/submodules/{submodule-service.ts,submodule-status-provider.ts,index.ts}`, `packages/ui-dom/src/dialogs/{submodules-dialog.tsx,add-submodule-dialog.tsx,merge-submodule-dialog.tsx}`, left-panel submodule actions + tests.
- **Steps:**
  1. A background status provider (ahead/behind/dirty per submodule, recursive), throttled and cancelled on repo switch.
  2. Actions: add (URL, path, branch, force), update (init, recursive), sync, open as repo (a new window or switch; the superproject link is kept), "Update all" / "Synchronize all" menu items, and resetting a submodule to its recorded commit.
  3. Submodule-aware diffs: a summary of the submodule commit range ("Generate a list of changes in submodules" for the commit message).
  4. Merge-submodule conflicts (FormMergeSubmodule): choose the local/remote commit.
- **Acceptance:**
  - [ ] The listed tests are ported.
  - [ ] E2E: add submodule → commit → update.

### P5-14 · Worktrees
- **Lane:** CORE-S + UI · **Size:** S · **Agent fit:** any
- **Depends on:** P1-23, P1-11
- **Read first:** `$ORIG/src/app/GitUI/CommandsDialogs/WorktreeDialog/{FormCreateWorktree,FormManageWorktree}.cs`; tests `Git/GitModuleWorktreeTests.cs`, `LeftPanel/WorktreeTreeTests.cs`.
- **Creates / modifies:** `packages/core/src/services/worktrees/*`, `packages/ui-dom/src/dialogs/{create-worktree-dialog.tsx,manage-worktrees-dialog.tsx}` + tests.
- **Acceptance:**
  - [ ] Create (new/existing branch, open after), open, remove, prune, lock/unlock.

### P5-15 · Sparse working copy
- **Lane:** CORE-S + UI · **Size:** S · **Agent fit:** any
- **Depends on:** P1-11
- **Read first:** `$ORIG/src/app/GitUI/CommandsDialogs/FormSparseWorkingCopy*.cs`.
- **Creates / modifies:** `packages/core/src/services/sparse/*`, `packages/ui-dom/src/dialogs/sparse-dialog.tsx` + tests.
- **Acceptance:**
  - [ ] Enable/disable, edit patterns (cone and non-cone), refresh the working copy.

### P5-16 · Maintenance menu + GPG info tab
- **Lane:** CORE-S + UI · **Size:** S · **Agent fit:** any
- **Depends on:** P1-11, P1-16, P1-21
- **Read first:** `FormBrowse` Git maintenance handlers (compress, recover, delete index.lock, edit .git/config), `$ORIG/src/app/GitUI/CommandsDialogs/RevisionGpgInfoControl*.cs` (search), `$ORIG/src/app/GitCommands/Git/Gpg/GitGpgController.cs`; tests `CommandsDialogs/RevisionGpgInfoControlTests.cs`, `IndexLockManagerTests.cs`.
- **Creates / modifies:** `packages/core/src/services/maintenance/*`, `packages/core/src/services/gpg/*`, `packages/ui-dom/src/commit-info/gpg-tab.tsx`, menu wiring + tests.
- **Acceptance:**
  - [ ] gc runs with progress.
  - [ ] Delete index.lock is guarded (no running git).
  - [ ] The GPG tab shows the commit and tag signature status.

### P5-17 · Grep in files + advanced diff viewer modes
- **Lane:** UI + CORE-S · **Size:** M · **Agent fit:** any
- **Depends on:** P2-14, P1-18
- **Read first:** `$ORIG/src/app/GitUI/Editor/{FormFindInCommitFilesGitGrep,FindAndReplaceForm,FormGoToLine,ContinuousScrollEventManager,ViewMode,ViewModeExtension}.cs`, `$ORIG/src/app/GitUI/UserControls/FileStatusList.GitGrepState.cs`, the `DiffViewerSettingsPage` options; tests `Editor/{FileViewerTests,FileViewerTextTests,FindAndReplaceFormTests}.cs`.
- **Creates / modifies:** `packages/ui-dom/src/diff-viewer/{modes.ts,combined-diff-view.tsx,difftastic-view.tsx,word-diff.ts,ansi-view.tsx,find-bar.tsx,go-to-line.tsx}`, `packages/ui-dom/src/dialogs/grep-dialog.tsx` + tests.
- **Steps:**
  1. Modes: combined diff (merge commits), difftastic (if installed; detect it), git word-diff, ANSI rendering, show entire file, non-printable chars, and continuous scroll to the next/previous file.
  2. Find/replace (in editors), go to line, and grep across a commit's files (`git grep`) feeding the file list.
- **Acceptance:**
  - [ ] The FileViewer tests are ported (logic parts).
  - [ ] Each mode has a snapshot test.

### P5-18 · Git notes
- **Lane:** CORE-S + UI · **Size:** S · **Agent fit:** any
- **Depends on:** P1-12, P1-11
- **Read first:** `GitModule.EditNotes`, `Columns/NotesColumnProvider.cs`, the commit info notes rendering.
- **Creates / modifies:** a notes grid column, a commit-info notes section, and an "Edit notes" action/dialog + tests.
- **Acceptance:**
  - [ ] Add/edit notes; the grid column appears when the setting is on.

### P5-19 · Phase-5 E2E suite
- **Lane:** QA · **Size:** M · **Agent fit:** local-mac and local-win
- **Depends on:** P5-02..14
- **Creates / modifies:** `apps/desktop/e2e/{merge.spec.ts,rebase.spec.ts,interactive-rebase.spec.ts,conflicts.spec.ts,bisect.spec.ts,file-history.spec.ts,blame.spec.ts,submodules.spec.ts,worktrees.spec.ts,patches.spec.ts}`.
- **Acceptance:**
  - [ ] The gate scenarios are green.

### P5-20 · Phase-5 docs + migration map
- **Lane:** DOCS · **Size:** S · **Agent fit:** any
- **Depends on:** P5-19
- **Creates / modifies:** architect §13 rows, `docs/plan/01-master-parity/handoffs/PHASE-5-SUMMARY.md`.
