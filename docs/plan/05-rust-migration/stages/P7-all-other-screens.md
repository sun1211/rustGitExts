# P7 · All other screens and features (macOS, classic skin)

**Goal:** after this phase the Rust app does everything `$SRC` v1.2 does, in the classic skin on macOS:

- all 64 dialogs are built;
- the 14 settings pages, hotkeys and scripts work;
- the command log, about/changelog/update and smart search work;
- avatars, links and external tools work;
- CLI verbs, single instance, open-file and drag and drop work;
- interface style and idle behaviour match.

Every remaining classic E2E suite is green.

**Read first:** P5's "Recipe for every UI step" and P6's "Splitting a `$SRC` suite across steps". `$SRC` UI paths are
under `apps/desktop/src/renderer/`, and E2E files are under `apps/desktop/e2e/`.

## Dialog list of this phase (48 of the 64; P6 built 16)

| `$SRC` component(s) | File | Rust feature `ui` | Step |
|---|---|---|---|
| `MergeBranchDialog`, `RebaseDialog`, `CherryPickDialog`, `RevertDialog`, `ResolveConflictsDialog` | `revision-dialogs.tsx`, `rebase-dialogs.tsx` | `history-ops` | P7-01 |
| `ResetBranchDialog`, `ResetAnotherBranchDialog`, `ResetChangesDialog`, `CleanupDialog` | `revision-dialogs.tsx`, `repo-tools-dialogs.tsx` | `reset-clean` | P7-02 |
| `GoToCommitDialog`, `CompareToBranchDialog`, `QuickSelectorDialog`, `ChooseCommitDialog`, `RevisionFilterDialog`, `CompareDialog` | `revision-dialogs.tsx`, `pickers.tsx`, `misc-dialogs.tsx`, `history-dialogs.tsx` | `revisions`, `files` | P7-03 |
| `FileHistoryDialog`, `BlameDialog`, `GrepDialog`, `ReflogDialog` | `history-dialogs.tsx` | `files` | P7-04 |
| `FormatPatchDialog`, `ApplyPatchDialog`, `ViewPatchDialog`, `BisectDialog`, `EditNotesDialog`, `VerifyDialog`, `ArchiveDialog` | `stash-patch-dialogs.tsx`, `notes-dialog.tsx`, `repo-tools-dialogs.tsx` | `repo-tools`, `history-ops` | P7-05 |
| `SubmodulesDialog`, `AddSubmoduleDialog`, `WorktreesDialog`, `CreateWorktreeDialog`, `SparseCheckoutDialog` | `repo-tools-dialogs.tsx` | `repo-tools` | P7-06 |
| `AddFilesDialog`, `AddToGitIgnoreDialog`, `EditRepoFileDialog`, `InitRepositoryDialog`, `OpenDirectoryDialog` | `repo-tools-dialogs.tsx` | `repo-tools`, `workspace` | P7-07 |
| `SettingsDialog`, `RecentReposSettingsDialog` | `settings/settings-dialog.tsx`, `misc-dialogs.tsx` | `settings`, `recent` | P7-08 |
| `CommandLogDialog` | `misc-dialogs.tsx` | `command-log` | P7-11 |
| `AboutDialog`, `ChangeLogDialog`, `CheckForUpdatesDialog` | `misc-dialogs.tsx` | `updates` | P7-12 |
| `PickRepositoriesDialog` (P5-06) and the 16 of P6 | — | — | done earlier |

## Steps

| Step | Do | Port from (`$SRC`) | Tests (port) | Done when |
|---|---|---|---|---|
| P7-01 | Merge (no-ff, squash, message, strategy), rebase (onto, interactive todo editor: pick/reword/edit/squash/fixup/drop, autosquash), cherry-pick (+ `-x`, mainline), revert; conflicts resolver (list, ours/theirs, edit by hand with markers, mark resolved, mergetool); merge/rebase banners with Continue/Abort/Skip | `dialogs/{revision-dialogs,rebase-dialogs}.tsx`, `browse/banners.tsx` | E2E `history-operations` 8; `revision-dialogs` › "Merge", › "Cherry pick and Revert", › "Rebase options"; `tools-dialogs` › "Resolve merge conflicts: editing by hand" (3), "the Rebase dialog names the current branch", › "Commit dialog during a merge" (from P6-03); `user-flows` cases 6, 7, 9, 11 | `cargo xtask e2e --suite history_operations --suite revision_dialogs --suite tools_dialogs --suite user_flows --filter <the blocks above>` → all pass 3× |
| P7-02 | Reset current branch (soft/mixed/hard, confirmation per settings), reset another branch, reset changes (files), cleanup (dry-run preview, options, confirm) | `dialogs/{revision-dialogs,repo-tools-dialogs}.tsx` | E2E `revision-dialogs` › "Reset another branch" + reset cases of › "dialog options"; `app-dialogs` "with two dialogs stacked, Escape closes only the top one (cleanup ▸ confirm)"; `user-flows` case 10 (ported strong: the reflog really recovers the commit) | `… --suite revision_dialogs --filter reset_another_branch …`; `user_flows` 12/12 3× |
| P7-03 | Go to commit (expression, tags/branches lists, error), checkout revision (P6-04), compare to branch, quick selector, choose commit (picker), revision filter dialog, compare dialog (two revisions, file list, diff) | `dialogs/{revision-dialogs,pickers,misc-dialogs,history-dialogs}.tsx` | E2E `tools-dialogs` › "Go to commit" (3); `revision-dialogs` › "Compare dialog" + the remaining › "dialog options" cases | `… --suite tools_dialogs --filter go_to_commit`; `revision_dialogs` all cases pass |
| P7-04 | File history (follow renames, grid + diff), blame (line → commit, blame previous revision), grep (pattern, options, results → file), reflog (ref box, entries, actions) | `dialogs/history-dialogs.tsx` (657 lines) | E2E `file-history-blame` 5, `grep` 4; `tools-dialogs` reflog case | `cargo xtask e2e --suite file_history_blame --suite grep` → 9/9 + the reflog case |
| P7-05 | Format patch (range, output folder), apply patch (file/folder, sign off, ignore whitespace, 3-way), view patch, bisect (start/good/bad/skip/stop banner), edit notes, verify / recover lost objects (list dangling, preview, recover as branches, prune with confirm), archive (zip/tar, path filter, cancel) | `dialogs/{stash-patch-dialogs,notes-dialog,repo-tools-dialogs}.tsx` | E2E `patches` 5; `tools-dialogs` › "Archive" (3), › "Recover lost objects" (4), › "Apply patch options" (1) | `cargo xtask e2e --suite patches --suite tools_dialogs --filter archive --filter recover_lost_objects --filter apply_patch_options` → all pass |
| P7-06 | Submodules (list, details, update all, sync all, add with branch, remove), worktrees (list, create from existing branch, open, remove, prune), sparse checkout (init, set patterns, disable restores every file) | `dialogs/repo-tools-dialogs.tsx` | E2E `submodules` 4; `tools-dialogs` › "Worktrees, submodules, sparse checkout, reflog and the process window" (the worktree, submodule and sparse cases) | `cargo xtask e2e --suite submodules --suite tools_dialogs --filter worktrees_submodules` → pass |
| P7-07 | Add files (pattern, force), add to .gitignore (pattern preview), edit repo file (`.gitignore`, `.git/info/exclude`, `.mailmap`, `.gitattributes`), init / create new repository (personal/central, name from location, invalid names), open directory (go up, recent suggestions, Enter opens), gc, delete index.lock banner action | `dialogs/repo-tools-dialogs.tsx` (1,200 lines) | E2E `repo-tools` 5; `app-dialogs` › "Create new repository" (10 cases) + the open-directory cases (6) | `cargo xtask e2e --suite repo_tools --suite app_dialogs --filter create_new_repository --filter open_directory` → pass |
| P7-08 | Settings dialog: navigation tree of the 14 pages, generic pages rendered from `settings-model` registry data only (43 control kinds, `enabledBy`, per-OS pages), custom pages (gitext, links, scripts, hotkeys, shell), git config pages per scope, search, help links, instant save vs OK/Cancel; the visible effects of settings; recent repos settings dialog | `settings/{settings-dialog,generic-page,custom-pages}.tsx`, `dialogs/misc-dialogs.tsx` (`RecentReposSettingsDialog`) | E2E `settings-pages` 18 (entry 9 is weak in `$SRC`: port strong), `settings-effects` 11, `settings-help` 2, `settings-dashboard` (the settings cases) | `cargo xtask e2e --suite settings_pages --suite settings_effects --suite settings_help --suite settings_dashboard` → all pass |
| P7-09 | Hotkeys page (list by scope, record chord, conflicts, reset) and dispatch of every hotkey in its scope, with the macOS and the other-OS default keymaps | `settings/custom-pages.tsx` (hotkeys), `use-hotkeys.ts`, `keymap-store.ts` | E2E `hotkeys` 4, `hotkeys-defaults` 12 | `cargo xtask e2e --suite hotkeys --suite hotkeys_defaults` → 16/16 |
| P7-10 | Scripts page (add/edit/remove, events, tokens, icon, "ask for confirmation", run in background) and running scripts from the menu, toolbar and events (`BeforeCommit` failing blocks the commit) | `settings/custom-pages.tsx` (scripts); `features/scripts` | the script cases of `settings-pages`, `toolbars`, `tools-dialogs` (listed in E2E-REPORT); `$SRC` has no `scripts` suite → write suite `scripts` with 3 cases whose expected values come from running `$SRC`: run from menu with `{sHash}`, before-commit script blocks the commit, cancel a running script | `cargo xtask e2e --suite scripts` → pass + the listed cases |
| P7-11 | Command log: dialog (F12) and utility window 640×420, non-modal; entries with command, working dir, exit code, output; word wrap; copy; live growth; clear; secrets redacted | `dialogs/misc-dialogs.tsx` (`CommandLogDialog`), `utility/{command-log-page,command-log-feed,command-log-merge,utility-root}.tsx/ts` | E2E `app-dialogs` command-log cases (8); unit `command-log-merge` **8** | `cargo xtask e2e --suite app_dialogs --filter command_log` → 8/8 |
| P7-12 | About (versions: app, git, platform; Electron/Chromium/Node rows become the matching Rust rows, an approved difference), changelog, check for updates (not configured / available / up to date, mock feed via `GITEXT_UPDATE_FEED`), misc and ui components gaps | `dialogs/misc-dialogs.tsx`, `utility/{about-page,changelog-page,changelog-data}.tsx/ts` | E2E `app-dialogs` first 3 cases; `misc-components` 9; `ui-components` 4 | `cargo xtask e2e --suite app_dialogs --filter application_dialogs --suite misc_components --suite ui_components` → pass |
| P7-13 | Smart search panel: query field with chords, filter toggles, results, jump to commit, embeddings on/off | `browse/search/{smart-search,search-panel,search-panel.view-logic,filter-toggles,use-search-chord}.tsx/ts` | E2E `smart-search` 19; unit `search-panel-view-logic` **22** | `cargo xtask e2e --suite smart_search` → 19/19 |
| P7-14 | Avatars (Gravatar/GitHub through `HttpClient`, cache, request count), external links in commit info, external refs, external tools (difftool/mergetool/editor/terminal presets, launch argv) | `browse/revision-grid/{avatar,avatar-cache}.tsx/ts`, `browse/commit-info/commit-info.tsx` | E2E `avatar-requests` 1, `external-refs` 3, `external-tools` 9; unit `avatar-cache` **10** | `cargo xtask e2e --suite avatar_requests --suite external_refs --suite external_tools` → 13/13 |
| P7-15 | CLI verbs (`gitext <verb> <path>` as `$SRC` `cli.ts`), second instance forwards args and opens the repo in the running app, `open-file` / Finder drop, drag paths into the window, start-drag of a file out of the file list | `apps/desktop/src/main/{cli,index}.ts` (`open-file`, `gitext:drop-paths`, `gitext:start-drag`), `features/cli-verbs` | `$SRC` has no suite → write binary E2E `cli_and_instance`: each verb opens the right window; a second launch adds a window instead of a process; open-file opens the repo | `cargo xtask e2e --suite cli_and_instance` → pass |
| P7-16 | Interface style switch (`classic`/`native`, `GITEXT_INTERFACE_STYLE`), idle release (`GITEXT_IDLE_RELEASE_MS`: drop caches and watchers of idle sessions), process and frame counts (git processes per action as `$SRC`; React render counts → frame/repaint counts) | `skin.ts`, `app/load-burst.ts`, `perf-marks.ts` | E2E `interface-style` 3, `idle-release` 2, `perf-counts` 3, `render-counts` 3 (as frame counts: approved difference candidate); unit `load-burst` **2** | `cargo xtask e2e --suite interface_style --suite idle_release --suite perf_counts --suite render_counts` → pass |

## Phase done result

- [ ] 64/64 dialogs and 14/14 settings pages built. The master checks the list against
  `grep -oh "function [A-Z][A-Za-z]*Dialog(" -r apps/desktop/src/renderer | sort -u` (64).
- [ ] Every classic E2E suite of `$SRC` (all 56 except the 8 native/mac suites and `packaged-app`) fully ported and
  green 3× on `mac-primary`. E2E-REPORT has no "not yet ported" row owned by P5–P7.
- [ ] Unit: `command-log-merge` 8, `search-panel-view-logic` 22, `avatar-cache` 10, `load-burst` 2 ported.
