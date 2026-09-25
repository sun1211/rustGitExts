# Phase 3: Commit & local operations

**Goal:** the daily local workflow at parity with the original:

- commit dialog with file/hunk/line staging
- branch create/rename/delete, checkout (with local-changes handling), tags, stash, reset, clean, cherry-pick, revert
- init repo and the ignore/attributes/mailmap editors
- the revision-grid and left-panel context menus
- core scripts engine (commit hooks) and hotkeys

**Gate:**
- Service tests cover every convention §11.4 safety policy.
- E2E (macOS + Windows) passes: commit with line staging; amend; branch create/rename/delete (incl. the worktree guard); checkout with each `LocalChangesAction`; stash save/apply/pop/drop; reset soft/mixed/hard with confirmation; cherry-pick; revert; tag create/delete.

**Waves:**
- **A:** P3-01, P3-02, P3-05, P3-06, P3-14, P3-15
- **B:** P3-03 (needs 01, 02, 05), P3-07, P3-08, P3-09, P3-10, P3-11, P3-12, P3-16
- **C:** P3-04, P3-13 (needs 07–12), P3-17, P3-18

**Service card rule:**

- Add `// Spec: <L3 flow doc>` at the top of the service file.
- Number the steps (`// 1.`, `// 2.`) per convention §7.1.
- Every guard and policy gets a unit test named after the rule.

---

### P3-01 · CommitService + commit-message features
- **Lane:** CORE-S + CORE-F · **Size:** L · **Agent fit:** any
- **Depends on:** P1-36, P1-10, P1-24
- **Read first:** `$ORIG/.github/copilot-docs/L3-flows/commit-flow.md`; `$ORIG/src/app/GitUI/CommandsDialogs/FormCommit.cs` (`CheckForStagedAndCommit`, `DoCommit`, amend handling, the author/reset-author logic, the detached-HEAD prompt, "close dialog after commit" rules), `$ORIG/src/app/GitCommands/{CommitMessageManager,CommitTemplateManager,CommitTemplateItem,CommitMessageType}.cs`, `$ORIG/src/app/GitUI/CommandsDialogs/CommitDialog/WordWrapper.cs`, `GitModule.GetPreviousCommitMessages`; tests `CommitMessageManagerTests.cs`, `CommitTemplateManagerTests.cs`, `GitUI.Tests/CommandsDialogs/FormCommitTests.cs` (logic parts).
- **Creates / modifies:** `packages/core/src/features/commit-message/{message-manager.ts,templates.ts,word-wrap.ts,previous-messages.ts,fixup-squash.ts,index.ts}`, `packages/core/src/services/commit/{commit-service.ts,commit-guards.ts,index.ts}` + tests; `packages/protocol/src/services/commit.ts`; **Hot files touched:** `registry.ts`, `create-services.ts`.
- **Steps:**
  1. Message manager: read/write `.git/COMMITMESSAGE` (the original's file name), `MERGE_MSG`/`SQUASH_MSG` precedence, amend-message load, and encoding via `i18n.commitEncoding`. Port CommitMessageManagerTests.
  2. Templates: user templates (from settings) plus `commit.template` from git config (port CommitTemplateManagerTests).
  3. Word wrap: the subject-length and body-wrap rules from settings (`CommitValidationMaxCntCharsFirstLine`, …).
  4. `commit(options)`:
     - guards: conflicts, message validity, the detached-HEAD decision (returned as `{ kind: "needsDecision", decision: "detachedHead" }` for the UI to answer)
     - persist the message
     - `BeforeCommit` scripts (P3-14 hook)
     - `commands.commit`
     - `AfterCommit` scripts
     - return the result
  5. Fixup/squash/amend commit creation (`--fixup=`, `--squash=`, `amend!`), used by the grid context menu.
- **Acceptance:**
  - [ ] Every guard has a named test.
  - [ ] The ported tests pass.
  - [ ] The protocol round trip works.

### P3-02 · StagingService (file / hunk / line)
- **Lane:** CORE-S · **Size:** M · **Agent fit:** any
- **Depends on:** P1-17, P1-24, P1-36
- **Read first:** `FormCommit.cs` (stage/unstage/reset selected lines, `StageSelectedLines`, `ResetSelectedLines`), `$ORIG/src/app/GitCommands/Patches/PatchManager.cs`, GitModule staging members; the P1-17 integration test.
- **Creates / modifies:** `packages/core/src/services/staging/{staging-service.ts,index.ts}` + tests; `packages/protocol/src/services/staging.ts`.
- **Steps:**
  1. `stageFiles(paths)`, `unstageFiles(paths)`, `resetFiles(paths)` (confirm policy), `stageAll`, `unstageAll`, `stageHunk`, `stageLines`, `unstageLines`, `resetLines`, `assumeUnchanged`, `skipWorktree`, `stopTracking`, and `addToGitignore` (delegates to P3-16).
  2. Line operations: `buildPartialPatch` → `apply --check` → `apply --cached` (or `--reverse` for the worktree). If the check fails, throw `ValidationError("patch does not apply")` and leave the index unchanged. Add §7.1 comments.
  3. Each mutation calls `RepoChangedBus.notify(reason: "staging")`, throttled.
- **Acceptance:**
  - [ ] Integration tests stage and unstage random line selections on real repos.
  - [ ] A failed check leaves the index hash unchanged.

### P3-03 · Commit dialog UI
- **Lane:** UI · **Size:** L · **Agent fit:** local-any
- **Depends on:** P3-01, P3-02, P3-05, P2-14
- **Read first:** `FormCommit.cs` + `FormCommit.Designer.cs` (the layout and all options; the research §6.2 list), `$ORIG/src/app/GitUI/CommandsDialogs/CommitDialog/*`, `$ORIG/src/app/GitUI/UserControls/CommitSummaryUserControl.cs`; settings keys in the `CommitDialog` group.
- **Creates / modifies:** `packages/ui-dom/src/commit/{commit-dialog.tsx,unstaged-list.tsx,staged-list.tsx,staging-diff.tsx,line-staging-gutter.ts,message-editor.tsx,commit-options-menu.tsx,author-override.tsx,commit-actions.tsx,detached-head-prompt.tsx,commit-view-logic.ts}` + tests; a desktop window kind `commit` (optional separate window, per setting).
- **Steps:**
  1. Layout: Unstaged list | Staged list (vertical split), with the diff on the right and the message editor at the bottom right (matching the original arrangement), and resizable panes persisted.
  2. List actions: stage/unstage buttons and context menus, Stage-in-superproject (submodule), selection filter, and "show untracked/ignored".
  3. The diff has a line-staging gutter: select lines, then Stage lines / Unstage lines / Reset lines (confirm).
  4. The message editor (Monaco, plaintext + commit-message highlighting from `CommitMessageHighlightingStrategy`) shows a line/column indicator and applies the subject/body wrap rules.
  5. Options menu: Amend, Reset author, Sign-off, GPG sign (+ key), No verify, Author override, "Close after commit", "Close when all committed", "Refresh on focus", "Select staged on entering message", and "Show only my messages".
  6. Actions: Commit, Commit & Push (push arrives in P4; hidden via the phase flag), Reset all / Reset unstaged / Reset soft, Stash staged, Create branch.
  7. All decisions go through `commit-view-logic.ts` helpers (§8). Examples: `isCommitDisabled(state)`, `getCommitButtonLabel(options)`, `renderConflictBanner(state)`.
- **Acceptance:**
  - [ ] E2E: stage 2 lines of a 3-line change, commit, and verify the committed diff.
  - [ ] Amend loads the previous message.
  - [ ] The detached-HEAD prompt appears.

### P3-04 · Message editor: spell check + auto-completion
- **Lane:** UI · **Size:** M · **Agent fit:** any
- **Depends on:** P3-03
- **Read first:** `$ORIG/src/app/GitUI/AutoCompletion/*.cs` (`CommitAutoCompleteProvider`, the regex config per language), `$ORIG/src/app/GitUI/SpellChecker/*.cs`; tests `GitUI.Tests/AutoCompletion/*`, `GitUI.Tests/SpellChecker/*`.
- **Creates / modifies:** `packages/core/src/features/commit-message/auto-complete.ts` (pure: extract candidate words from the changed files' diffs + file names using the original's per-extension regexes), `packages/ui-dom/src/commit/{completion-provider.ts,spellcheck.ts}` + tests; desktop: `session.setSpellCheckerLanguages` from settings.
- **Acceptance:**
  - [ ] The auto-complete tests are ported.
  - [ ] Chromium spellcheck marks misspellings, with a context-menu suggestion.

### P3-05 · Operation panel (FormProcess equivalent)
- **Lane:** UI · **Size:** M · **Agent fit:** any
- **Depends on:** P1-36, P2-06, P1-18 (ANSI)
- **Read first:** `$ORIG/src/app/GitUI/HelperDialogs/{FormProcess,FormStatus,FormRemoteProcess}.cs`, `$ORIG/src/app/GitUI/UserControls/InteractiveGitActionControl.cs`, `$ORIG/src/app/GitUI/ConsoleEmulation/PlainText/*`; tests `InteractiveGitActionControlTests.cs`, `ConsoleEmulatorOutputControllerFixture.cs`.
- **Creates / modifies:** `packages/ui-dom/src/operations/{operation-dialog.tsx,operation-output.tsx,progress-bar.tsx,operation-result.tsx}` + tests; desktop: taskbar/Dock progress (`win.setProgressBar`) wired from the operations store.
- **Steps:**
  1. A modal or docked panel (per the `Dialogs` setting) showing the command line (redacted), streamed ANSI-coloured output, a progress bar, and Cancel/Close.
  2. Result: success auto-closes if the setting says so; failure keeps it open with the error summary (`describeError`) plus the raw output.
  3. "Keep dialog open" checkbox (the original setting).
- **Acceptance:**
  - [ ] Cancelling kills git (E2E with a slow fake).
  - [ ] ANSI colours render from the tokens.

### P3-06 · Confirmations policy + confirm dialog
- **Lane:** CORE-S + UI · **Size:** S · **Agent fit:** any
- **Depends on:** P1-29, P2-06
- **Read first:** `$ORIG/src/app/GitUI/CommandsDialogs/SettingsDialog/Pages/ConfirmationsSettingsPage.cs` (every confirmation key), `AppSettings` `Confirmations` group, `$ORIG/src/app/ResourceManager/TranslatedStrings.cs` (the confirmation texts).
- **Creates / modifies:** `packages/core/src/services/confirmations/{confirmation-policy.ts,index.ts}` (the `ConfirmationKind` union → setting key → default), `packages/ui-dom/src/primitives/confirm-dialog.tsx` (extended with "Don't ask again", which writes the setting) + tests.
- **Acceptance:**
  - [ ] Every original confirmation key is mapped.
  - [ ] "Don't ask again" persists.

### P3-07 · BranchService + create/rename/delete dialogs
- **Lane:** CORE-S + UI · **Size:** M · **Agent fit:** any
- **Depends on:** P1-36, P1-03, P3-06
- **Read first:** `$ORIG/.github/copilot-docs/L3-flows/branch-management-flow.md`; `$ORIG/src/app/GitUI/CommandsDialogs/{FormCreateBranch,FormRenameBranch,FormDeleteBranch}.cs`; tests `GitUI.Tests/CommandsDialogs/FormDeleteBranchTests.cs`, `CommandsTests.DeleteBranch.cs`.
- **Creates / modifies:** `packages/core/src/services/branches/{branch-service.ts,index.ts}`, `packages/protocol/src/services/branches.ts`, `packages/ui-dom/src/dialogs/{create-branch-dialog.tsx,rename-branch-dialog.tsx,delete-branch-dialog.tsx}` + tests; **Hot files touched:** `dialogs/registry.ts`, `registry.ts`, `create-services.ts`.
- **Steps:**
  1. Create: from a revision, checkout after create (optional), orphan (+ clear worktree option), name normalization (`AutoNormaliseBranchName`), and revert on failure (the original behaviour).
  2. Rename: normalization, and moving the upstream config.
  3. Delete: refuse the current branch and branches checked out in worktrees (list them); merged vs unmerged detection (`branch --merged`) needs force + a confirm; `worktree prune` afterwards if needed; multi-select delete.
- **Acceptance:**
  - [ ] The FormDeleteBranch/DeleteBranch tests are ported to service tests.
  - [ ] E2E create → rename → delete.

### P3-08 · CheckoutService + checkout branch/revision dialogs
- **Lane:** CORE-S + UI · **Size:** M · **Agent fit:** any
- **Depends on:** P1-36, P3-10 (the stash service API only; it can stub), P3-06
- **Read first:** `$ORIG/.github/copilot-docs/L3-flows/checkout-flow.md`; `$ORIG/src/app/GitUI/CommandsDialogs/{FormCheckoutBranch,FormCheckoutRevision}.cs`, `$ORIG/src/app/GitCommands/Settings/AppSettings.LocalChangesAction.cs`, `CheckoutNewBranchMode.cs`; tests `GitCheckoutBranchCmdTest.cs`.
- **Creates / modifies:** `packages/core/src/services/checkout/{checkout-service.ts,index.ts}`, `packages/ui-dom/src/dialogs/{checkout-branch-dialog.tsx,checkout-revision-dialog.tsx}` + tests.
- **Steps:**
  1. `checkoutBranch({ branch, remote?, localChanges, newBranch?: { mode: "create" | "reset", name, track } })`: `BeforeCheckout` scripts → (if stash) stash save → checkout → (if stash) pop with conflict surfacing → `AfterCheckout`.
  2. Remote branch: suggest a local name, and track.
  3. `checkoutRevision(id)` (detached) with a warning.
  4. Remember the last `LocalChangesAction` (setting).
- **Acceptance:**
  - [ ] Each `LocalChangesAction` is tested against a real repo (integration).
  - [ ] A pop conflict surfaces as a `ConflictError` with the stash kept.

### P3-09 · TagService + create/delete tag dialogs
- **Lane:** CORE-S + UI · **Size:** S · **Agent fit:** any
- **Depends on:** P1-36
- **Read first:** `$ORIG/src/app/GitUI/CommandsDialogs/{FormCreateTag,FormDeleteTag}.cs`, `$ORIG/src/app/GitCommands/Git/{GitCreateTagArgs,Tag/*}.cs`, `Extensions/TagOperationExtensions.cs`; tests `CommandsTests.CreateTag.cs`, `Git/Tag/GitTagControllerTest.cs`.
- **Creates / modifies:** `packages/core/src/services/tags/*`, `packages/ui-dom/src/dialogs/{create-tag-dialog.tsx,delete-tag-dialog.tsx}` + tests.
- **Acceptance:**
  - [ ] Lightweight, annotated, and signed (GPG key option).
  - [ ] "Push tag" and "delete remote tag" are marked P4 (hidden flag).

### P3-10 · StashService + stash dialog + toolbar/left-panel stash actions
- **Lane:** CORE-S + UI · **Size:** M · **Agent fit:** any
- **Depends on:** P1-36, P1-10
- **Read first:** `$ORIG/.github/copilot-docs/L3-flows/stash-flow.md`; `$ORIG/src/app/GitUI/CommandsDialogs/FormStash.cs`, `GitUICommands.StashSave/StashApply/StashDrop/StashPop`; tests `Git/GitStashTests.cs`.
- **Creates / modifies:** `packages/core/src/services/stash/*`, `packages/ui-dom/src/dialogs/stash-dialog.tsx`, `packages/ui-dom/src/chrome/stash-split-button.tsx` + tests.
- **Steps:**
  1. Save: message, keep index, include untracked, staged only, and selected files.
  2. Apply (with the `--index` option), pop, and drop (confirm).
  3. The dialog lists "current working directory changes" as the first item, then the stashes, each with a file list and diff preview.
  4. Toolbar split button: Stash, Stash staged, Stash pop, Manage stashes, Create a stash. Left-panel stash node actions.
- **Acceptance:**
  - [ ] E2E stash flow.
  - [ ] Drop needs confirmation (unless disabled).

### P3-11 · Reset & clean: services + dialogs
- **Lane:** CORE-S + UI · **Size:** M · **Agent fit:** any
- **Depends on:** P1-36, P3-06
- **Read first:** `$ORIG/src/app/GitUI/HelperDialogs/{FormResetCurrentBranch,FormResetAnotherBranch}.cs`, `$ORIG/src/app/GitUI/CommandsDialogs/{FormResetChanges,FormCleanupRepository}.cs`, `CleanMode.cs`, `GitModule.ResetAllChanges`.
- **Creates / modifies:** `packages/core/src/services/{reset,clean}/*`, `packages/ui-dom/src/dialogs/{reset-current-branch-dialog.tsx,reset-another-branch-dialog.tsx,reset-changes-dialog.tsx,cleanup-dialog.tsx}` + tests.
- **Steps:**
  1. Reset current branch: soft, mixed, hard, keep, merge. Hard needs confirmation and shows the files that will be lost.
  2. Reset another branch (`update-ref`, with the fast-forward check).
  3. Reset changes: all, or unstaged only; include untracked (`clean`).
  4. Cleanup: modes (untracked only / ignored only / all), directories, and paths. **Always** a dry run first (`clean -n`) with a preview list; then confirm.
- **Acceptance:**
  - [ ] The cleanup preview equals the actual deletions (integration).

### P3-12 · Cherry-pick + revert: services + dialogs
- **Lane:** CORE-S + UI · **Size:** M · **Agent fit:** any
- **Depends on:** P1-36
- **Read first:** `$ORIG/src/app/GitUI/CommandsDialogs/{FormCherryPick,FormRevertCommit}.cs`.
- **Creates / modifies:** `packages/core/src/services/{cherry-pick,revert}/*`, `packages/ui-dom/src/dialogs/{cherry-pick-dialog.tsx,revert-dialog.tsx}` + tests.
- **Steps:**
  1. Options: `-x` (append the source), no-commit, the mainline parent for merges (a parent picker), and auto-commit.
  2. Conflicts: until P5-02, show a banner "Conflicts — resolve then continue" with Continue/Abort via the commands (P5 upgrades the UX).
- **Acceptance:**
  - [ ] Mainline selection for merge commits.
  - [ ] Abort restores the state (integration).

### P3-13 · Grid + left-panel context menus (local actions)
- **Lane:** UI · **Size:** M · **Agent fit:** any
- **Depends on:** P3-07..12, P2-12
- **Read first:** `$ORIG/src/app/GitUI/UserControls/RevisionGrid/{RevisionGridControl.Designer.cs (context menu items),RevisionGridMenuCommands.cs,CopyContextMenuItem.cs}`, `$ORIG/src/app/GitUI/LeftPanel/{RepoObjectsTree.ContextActions,ContextMenu/*}.cs`; the research §6.1 grid context menu list; tests `GitUI.Tests/LeftPanel/GitRefMenuItemsTest.cs`, `UI.IntegrationTests/.../CopyContextMenuItemTests.cs`.
- **Creates / modifies:** `packages/core/src/features/app-commands/{revision-actions.ts,ref-actions.ts}` (pure: which actions apply to a selection, from RepoState, the selection count, ref kinds, and capabilities), `packages/ui-dom/src/revision-grid/context-menu.tsx`, `packages/ui-dom/src/left-panel/context-menus.tsx`, `packages/ui-dom/src/revision-grid/copy-menu.tsx` + tests.
- **Steps:**
  1. Encode every menu item (research §6.1). Items from later phases use the `availableInPhase` flag.
  2. The copy submenu: hash, short hash, message, subject, author, date, and branch names (port CopyContextMenuItem formats).
- **Acceptance:**
  - [ ] Action-availability unit tests for the selection kinds (single/multi/artificial/stash/merge).
  - [ ] The GitRefMenuItems tests are ported.

### P3-14 · Scripts engine (core)
- **Lane:** CORE-F + CORE-S · **Size:** M · **Agent fit:** any
- **Depends on:** P1-29, P1-30, P1-36
- **Read first:** `$ORIG/src/app/GitUI/ScriptsEngine/*.cs` (`ScriptEvent`, `ScriptInfo`, `ScriptsManager`, `ScriptsManager.ScriptRunner`, `ScriptOptionsParser`, the prompts); tests `GitUI.Tests/Script/{ScriptOptionsParserTests,ScriptsManagerScriptRunnerTests}.cs`.
- **Creates / modifies:** `packages/core/src/features/scripts/{script-info.ts,script-event.ts,token-parser.ts,xml-codec.ts,index.ts}`, `packages/core/src/services/scripts/{scripts-service.ts,index.ts}` + tests.
- **Steps:**
  1. ScriptInfo model + the XML codec (from the original settings blob; Contract).
  2. Token parser: every token in architect Appendix D, with the exact semantics (quoting, lists for `{sHashes}`, `{UserInput:label=default}` → prompt requests, `{UserFiles}` → file-pick requests). Returns `{ command, args, prompts[] }`, so prompting is handled by the UI.
  3. The runner: kinds (executable, git, shell/PowerShell per OS), run via `ProcessLauncher` or `OperationService`. `runEvent(event)` returns `false` to cancel if any `Before*` script fails or asks to cancel.
  4. Hook into `OperationService.before/after` for Commit, Pull, Push, Checkout, Merge, and Fetch (the services pass their event).
- **Acceptance:**
  - [ ] The ScriptOptionsParser/ScriptRunner tests are ported.
  - [ ] Cancel semantics are tested.

### P3-15 · Hotkeys (core keymaps + renderer dispatch)
- **Lane:** CORE-F + UI · **Size:** M · **Agent fit:** any
- **Depends on:** P2-05, P1-29
- **Read first:** `$ORIG/src/app/GitUI/Hotkey/{HotkeySettingsManager,HotkeySettings}.cs`, `$ORIG/src/app/ResourceManager/Hotkey/HotkeyCommand.cs`, and each form's `Command` enum + `ProcessCmdKey` handling (search `enum Command` in FormBrowse, RevisionGridControl, FormCommit, FileViewer, BlameControl, RepoObjectsTree); tests `GitUI.Tests/Hotkey/HotkeySettingsManagerTests.cs`.
- **Creates / modifies:** `packages/core/src/features/hotkeys/{scopes.ts,defaults.ts,keymap.ts,xml-codec.ts,index.ts}`, `packages/ui-dom/src/chrome/hotkeys.ts` (a scope stack + dispatcher), `apps/desktop/src/main/menus/*` (accelerators from the keymap) + tests; **Hot files touched:** `defaults.ts` (sectioned per scope).
- **Steps:**
  1. Scopes and command names are kept from the original (Contract: the serialization keys).
  2. Defaults per OS: map the original Windows defaults; on macOS, `Ctrl` → `Cmd` except where it conflicts with system shortcuts (document each exception in a comment).
  3. Keymap with user overrides, `isUniqueKey` per scope, and the XML import of the original hotkey settings.
- **Acceptance:**
  - [ ] HotkeySettingsManager tests are ported.
  - [ ] Every original command name exists.

### P3-16 · Init repo + .gitignore / info/exclude / .gitattributes / .mailmap editors
- **Lane:** CORE-S + UI · **Size:** M · **Agent fit:** any
- **Depends on:** P1-36, P2-06
- **Read first:** `$ORIG/src/app/GitUI/CommandsDialogs/{FormInit,FormGitIgnore,FormAddToGitIgnore,FormGitAttributes,FormMailMap}.cs`, `$ORIG/src/app/GitUI/CommandsDialogs/GitIgnoreDialog/*`.
- **Creates / modifies:** `packages/core/src/services/repo-files/{repo-files-service.ts,gitignore-templates.ts,index.ts}`, `packages/ui-dom/src/dialogs/{init-dialog.tsx,repo-file-editor-dialog.tsx,add-to-gitignore-dialog.tsx}` + tests.
- **Steps:**
  1. Init: bare/shared options, then open the new repo.
  2. The editors use Monaco with syntax modes. Save through `FileSystem`, preserving line endings. The .gitignore editor offers "add default ignores" (the original's default list).
  3. Add to .gitignore: pattern suggestions (file, extension, folder), a preview of the matching files, and a target (.gitignore / info/exclude).
- **Acceptance:**
  - [ ] E2E init → open.
  - [ ] Add-to-gitignore preview matches `git check-ignore`.

### P3-17 · Phase-3 E2E suite
- **Lane:** QA · **Size:** M · **Agent fit:** local-mac and local-win
- **Depends on:** P3-03, P3-07..13
- **Creates / modifies:** `apps/desktop/e2e/{commit.spec.ts,branch.spec.ts,checkout.spec.ts,stash.spec.ts,reset.spec.ts,cherry-pick-revert.spec.ts,tags.spec.ts}`.
- **Acceptance:**
  - [ ] The gate scenarios are green on both OSes.

### P3-18 · Phase-3 docs + migration map
- **Lane:** DOCS · **Size:** S · **Agent fit:** any
- **Depends on:** P3-17
- **Creates / modifies:** `docs/architect.md` §13 rows, `docs/plan/01-master-parity/handoffs/PHASE-3-SUMMARY.md`.
