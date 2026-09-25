# Full UI migration gap analysis: `$ORIG` (GitUI, Windows) → `apps/desktop`

**Purpose:** a file-level map from every original UI surface to its state in `apps/desktop`, so
remaining phase-6 work can be picked up without re-deriving it. Originally produced by inspecting
`docs/researchs/gitextension_origin_windows/src/app/GitUI` (100 `Form*.cs` dialogs, ~110
`UserControls`) against the first, tab-based renderer. **The renderer was then rebuilt to follow
the original's layout** (see [`original-ui-layout-reference.md`](original-ui-layout-reference.md)),
and this document was re-baselined against that rebuild.

For a tick-box review list of every menu, dialog, setting and hotkey, see
[`../review/desktop-feature-checklist.md`](../../review/desktop-feature-checklist.md).

Legend: ✅ done (equivalent behavior exists and is driven by an E2E test in `apps/desktop/e2e/`
unless the notes say otherwise) · 🟡 partial (works, notable original functionality missing) ·
❌ missing.

Where the code lives now:

| Layer | Path |
|---|---|
| Reusable WinForms-style controls (menus, tool strips, split containers, tab control, tree view, virtual grid, list box, dialog shell, form controls, icons) | `packages/ui-dom/src` (unit-tested in `packages/ui-dom/test`) |
| Browse window (menus, toolbars, left panel, revision grid, commit info, diff, file tree, banners, commands) | `apps/desktop/src/renderer/browse/**` |
| Dialogs | `apps/desktop/src/renderer/dialogs/*-dialogs.tsx`, `commit-dialog.tsx` |
| Settings dialog (page tree, generic + custom pages, hotkeys, scripts, links) | `apps/desktop/src/renderer/settings/**`; page registry in `packages/core/src/features/settings/registry.ts` |
| Dashboard | `apps/desktop/src/renderer/dashboard.tsx` |

E2E suites (Playwright driving the built Electron app against real temporary repos and real local
remotes): `browse`, `commit`, `branches-tags`, `remote`, `history-operations`, `repo-tools`,
`settings-dashboard`, `credentials`: **64 tests**.

## 1. Main window / browse

| Original | Current equivalent | Status | Notes |
|---|---|---|---|
| `FormBrowse` (+ menus, toolbars, layout) | `browse/browse-window.tsx`, `menus.ts`, `toolbars.tsx`, `layout-state.ts` | ✅ | Start/Dashboard/Repository/Commands/Navigate/View/Plugins/Tools/Help menus, standard + filter toolbars, left panel / grid / lower pane splits with persisted sizes and commit-info position |
| `FormBrowseMenus`, native menu | `src/main/menu.ts` + in-window `MenuStrip` | ✅ | Plugins menu is present but empty (P6-12) |
| `FormBrowseDiagnosticsReporter`, `FormBrowseUtil` | none | ❌ | internal helpers, low value |
| `FormChooseCommit`, `FormQuickGitRefSelector`, `FormQuickItemSelector`, `FormQuickStringSelector`, `FormGoToCommit` | `dialogs/pickers.tsx` (`CommitPicker`, `QuickSelectorDialog`, `ChooseCommitDialog`), `revision-dialogs.tsx` (`GoToCommitDialog`) | ✅ | |
| `FormGoToLine` | none | ❌ | line jump inside the diff viewer not built |
| `FormRevisionFilter` | `dialogs/misc-dialogs.tsx` (`RevisionFilterDialog`) | ✅ | date/author/committer/message/diff/limit/path/branches/merges |
| `FormSelectMultipleBranches`, `FormCompareToBranch` | `branch-dialogs.tsx` (`MultiBranchSelect`), `revision-dialogs.tsx` | ✅ | |
| `RevisionGrid/*` | `browse/revision-grid/*` on `ui-dom` `VirtualGrid` | ✅ | graph lanes (active branch highlighted, other branches dimmed), ref labels, artificial rows, columns, quick search, multi-select, context menu |
| `FileStatusList*` | `browse/file-status/file-status-list.tsx` | ✅ | tree/flat toggle, grouping, filter, context menu, stage/unstage |
| `BranchSelector`, `RemotesComboboxControl` | `dialogs/pickers.tsx` | ✅ | |
| `CommitPickerSmallControl`, `CommitSummaryUserControl` | `dialogs/pickers.tsx` | ✅ | |
| `CommitInfo` | `browse/commit-info/commit-info.tsx` | ✅ | header links, refs block, describe, notes, revision links from the Revision-links rules |
| `AvatarControl` | `browse/revision-grid/avatar.tsx` | 🟡 | deterministic initials avatar only; the Gravatar/custom providers exist as a setting but are not implemented (P6-10) |
| `GotoUserManualControl`, `HelpImageDisplayUserControl` | Help menu opens the web manual | 🟡 | no in-app help pane |

## 2. Commit / staging

| Original | Current equivalent | Status | Notes |
|---|---|---|---|
| `FormCommit` | `dialogs/commit-dialog.tsx` | ✅ | staged/unstaged lists, amend, author override, GPG toggle, templates, message history, commit & push, reset options, file diff |
| `FileStatusList` line/hunk staging | commit dialog diff viewer | ✅ | |
| `FormCommitTemplateSettings` | `dialogs/commit-templates.tsx` | ✅ | |
| `FormMailMap` | `repo-tools-dialogs.tsx` (`EditRepoFileDialog`) | ✅ | |

## 3. Branches, tags, refs

| Original | Current equivalent | Status | Notes |
|---|---|---|---|
| `FormCreateBranch`, `FormCheckoutBranch`, `FormRenameBranch`, `FormDeleteBranch`, `FormDeleteRemoteBranch` | `dialogs/branch-dialogs.tsx` | ✅ | option sets follow the original (force/track, unmerged warning, delete local tracking branch) |
| `FormCreateTag`, `FormDeleteTag` | `dialogs/tag-dialogs.tsx` | ✅ | annotated/signed/force |
| `FormCheckoutRevision` | `revision-dialogs.tsx` | ✅ | |
| `FormMergeBranch` | `revision-dialogs.tsx` (`MergeBranchDialog`) | ✅ | a merge that stops on conflicts closes the dialog and hands over to the banner + resolver |
| `FormResetChanges`, `FormResetCurrentBranch`, `FormResetAnotherBranch` | `revision-dialogs.tsx` | ✅ | soft/mixed/hard, delete new files |

## 4. Remote operations

| Original | Current equivalent | Status | Notes |
|---|---|---|---|
| `FormPull`, `FormPush`, `FormClone`, `FormRemotes` | `dialogs/remote-dialogs.tsx` | ✅ | merge/rebase/fetch-only, auto-stash, push branch/tags/multiple, force-with-lease, remotes manager + default pull behavior |
| `FormProcess`, `FormRemoteProcess`, `FormStatusOutputLog`, `FormGitCommandLog` | `dialogs/basic-dialogs.tsx` (`ProcessDialog`), `misc-dialogs.tsx` (`CommandLogDialog`) | ✅ | live output window; the command log is fed by a logging runner wrapper in main |
| Askpass credential prompt | `credential-prompt-modal.tsx` | ✅ | username → masked password, cancel path |
| `FormPuttyError`, `FormBuildServerCredentials` | none | ❌ | PuTTY (P4-10) / CI (P6-14) |

## 5. History, diff, blame

| Original | Current equivalent | Status | Notes |
|---|---|---|---|
| `FormDiff` (compare), `FormViewPatch`, `FormCommitDiff` | `history-dialogs.tsx` (`CompareDialog`), `stash-patch-dialogs.tsx` (`ViewPatchDialog`), `browse/diff` | ✅ | compare is E2E-driven; view patch is not |
| `FormFileHistory` | `history-dialogs.tsx` | 🟡 | Commit/Diff/View/Blame tabs; no E2E |
| `FormBlame` | `history-dialogs.tsx` | 🟡 | no E2E |
| `FormReflog` | `history-dialogs.tsx` | ✅ | |
| `FormBisect` | `stash-patch-dialogs.tsx` + banner | ✅ | |
| `FormApplyPatch`, `FormFormatPatch` | `stash-patch-dialogs.tsx` | 🟡 | no E2E |
| `FormFindInCommitFilesGitGrep` | `history-dialogs.tsx` (`GrepDialog`) | 🟡 | no E2E |

## 6. Merge / rebase / cherry-pick / stash

| Original | Current equivalent | Status | Notes |
|---|---|---|---|
| `FormResolveConflicts` | `rebase-dialogs.tsx` (`ResolveConflictsDialog`) | 🟡 | ours/theirs/manual edit/delete/mergetool; no built-in 3-way merge view (P5-03) |
| `FormRebase` | `rebase-dialogs.tsx` (`RebaseDialog`) | ✅ | interactive todo editor (pick/reword/edit/squash/fixup/drop, reorder), autosquash, autostash, update-refs |
| `FormCherryPick`, `FormRevertCommit` | `rebase-dialogs.tsx` | ✅ | merge-commit parent picker |
| `FormStash` | `stash-patch-dialogs.tsx` | ✅ | apply/pop/drop, per-file preview, stash selected files, keep index, untracked |

## 7. Submodules / worktrees / repo tools

| Original | Current equivalent | Status | Notes |
|---|---|---|---|
| `FormSubmodules`, `FormAddSubmodule` | `repo-tools-dialogs.tsx` | 🟡 | manage/add/sync/update/remove; no E2E; no `FormMergeSubmodule` |
| `FormCreateWorktree`, `FormManageWorktree` | `repo-tools-dialogs.tsx` | ✅ | |
| `FormSparseWorkingCopy` | `repo-tools-dialogs.tsx` | ✅ | |
| `FormArchive` | `repo-tools-dialogs.tsx` | 🟡 | no E2E |
| `FormVerify` | `repo-tools-dialogs.tsx` (`VerifyDialog`) | 🟡 | lost-object list + recover as branch; no E2E |
| `FormCleanupRepository` | `repo-tools-dialogs.tsx` | ✅ | preview + confirmed delete, ignored-file modes |
| `FormGitIgnore`, `FormGitAttributes`, `FormAddToGitIgnore` | `repo-tools-dialogs.tsx` | ✅ | `.gitignore` editor is E2E-driven |
| `FormAddFiles` | `repo-tools-dialogs.tsx` via Commands → Add files | ✅ | |
| `FormInit`, `FormOpenDirectory` | `repo-tools-dialogs.tsx`, `dashboard.tsx` | 🟡 | open/recent are E2E-driven; init wizard is not |

## 8. Scripts, hotkeys

| Original | Current equivalent | Status | Notes |
|---|---|---|---|
| Scripts settings page | `settings/custom-pages.tsx` (`ScriptsPage`) | ✅ | add/edit/delete persist; running a script is not E2E-driven |
| Hotkeys settings page | `settings/custom-pages.tsx` (`HotkeysPage`) + `use-hotkeys.ts` | 🟡 | view/record/reset; dispatch is limited to the browse window |

## 9. Settings dialog

| Original | Current equivalent | Status | Notes |
|---|---|---|---|
| `FormSettings` page tree, search, Apply/OK/Cancel, instant-save note | `settings/settings-dialog.tsx` | ✅ | expandable page tree, search, source strip (effective/local/global/system) for git pages |
| Settings pages (~30) | `SETTINGS_PAGES` registry + generic/custom pages | 🟡 | every page exists; not every one of the original's ~316 keys is mapped (see the registry) |
| Colors / theme | `custom-pages.tsx` (`ColorsPage`), `theme.ts` | 🟡 | system/light/dark applied live; not the full 56-color set, no user-theme folder |
| Checklist page | `custom-pages.tsx` (`ChecklistPage`) | 🟡 | no first-run wizard (P6-04) |
| `FormChooseTranslation`, 30-language catalog | `i18n.ts` | 🟡 | language setting persists; UI strings are inline English, catalog extraction pending (P6-09) |
| `FormRecentReposSettings` | `misc-dialogs.tsx` (`RecentReposSettingsDialog`) | 🟡 | no E2E |
| `FormAvailableEncodings` | none | ❌ | |
| `GitExtensions.settings` XML import | none | ❌ | P6-05 |

## 10. About / help / misc dialogs

| Original | Current equivalent | Status |
|---|---|---|
| `FormAbout`, `FormDonate`, `FormChangeLog`, `FormUpdates` | `misc-dialogs.tsx` | 🟡 present, no E2E |
| `FormContributors`, `FormCommandlineHelp` | none | ❌ |
| `FormEdit` / `FormEditor` | `EditRepoFileDialog`, commit-message editors | 🟡 plain text areas, no Monaco (P0-12 spike never landed) |

## 11. Not part of `apps/desktop` renderer scope (tracked separately, all ❌)

Plugin API/PluginHost (P6-12), GitHub forge fork/clone/PR (P6-13), CI build-status adapters ×6
(P6-14), built-in plugins (P6-15), statistics/impact (P6-16), Gource/AutoCompileSubmodules
(P6-17), **embedded console via xterm.js + node-pty (P6-18: "Git bash" in the Tools menu opens
the system terminal instead)**, external tools menu (P6-19), Windows shell extension / OS
integration, signed installers, auto-update (P6-20…23), accessibility/perf hardening (P6-24).

## 12. Cross-cutting

`packages/ui-dom` now exists and holds the reusable controls, so web and mobile can reuse them.
Renderer rules enforced in CI: `pnpm lint:render` (no inline conditions in JSX) and
`pnpm boundaries` (no cycles, one-way dependencies); both are clean.

## Summary counts (desktop-visible surfaces, §1–10)

- **✅ Done and E2E-driven:** the browse window, commit dialog, branch/tag/merge/reset dialogs,
  remotes (pull/push/clone/manage), credentials, rebase/cherry-pick/revert/stash/bisect/reflog,
  conflict resolution, cleanup/worktrees/sparse/gitignore/add-files, settings dialog, dashboard.
- **🟡 Partial:** avatars, in-app help, 3-way merge view, dialogs that work but have no E2E
  (file history, blame, patches, grep, submodules, archive, verify, init, recent-repos settings,
  about/changelog/updates), hotkey scopes, settings key coverage, colors, checklist, i18n, editors.
- **❌ Missing:** go-to-line, encodings, contributors, command-line help, PuTTY error,
  build-server credentials, settings import, plus the whole §11 layer.

## Recommended next steps

1. P6-09 i18n: extract inline strings into the catalog and add the language switch.
2. P6-10 avatars (Gravatar/identicon providers behind a core service) and the P6-04 first-run wizard.
3. P5-03 built-in 3-way merge view; `FormGoToLine`; `FormMergeSubmodule`.
4. E2E for the 🟡 dialogs above that only lack tests.
5. Then §11 (plugins, forge, CI, console, OS integration, signing).
