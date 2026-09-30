# Defects found by the end-to-end suites

Writing a test that drives a control the way a person does finds the places where the control does not
work. This page lists every such defect found while the component and flow suites were written: the ones
that were **fixed** (with the test that now guards them), and the ones that are **still open**.

## Open defects: tests that are expected to fail (`it.fails`)

An open defect has a test written for the **correct** behavior and marked `it.fails(...)`. While the
defect exists the test "passes" (the failure is expected). The day someone fixes the defect, that test
starts failing with *"Expect test to fail"*: change `it.fails` to `it`, delete the row below, and the
fix is now guarded. Search the suites for `KNOWN DEFECT (docs/testing/known-defects.md #N)`.

| # | Defect | Test that will turn red when it is fixed | Checklist |
|---|---|---|---|
| 1 | **Opening a folder that does not exist, or that is not a git repository, opens an empty browse window** ("(no branch)", no commits) instead of showing an error. `WorkspaceService.openRepository` never validates the folder. | `dashboard.test.ts`: "a repository whose folder is gone shows an error…" and "Open repository with a folder that is not a repository shows an alert…" | §16, §20 |
| 2 | **Inputs in `FormRow` have no accessible name** unless the caller passes `ariaLabel` (e.g. Create branch's *name* and *start point*): the caption is a plain `<span>`, not a `<label>`. Screen readers announce an unnamed field. | `app-dialogs.test.ts`: "every input has an accessible name" | §1 |
| 3 | **"Select in left panel"** (grid context menu) only copies the ref names to the clipboard; it does not select the node in the left panel. | `revision-grid.test.ts`: "Select in left panel selects the ref's node…" | §6.1 |
| 4 | **Notes are never read back.** The commit info does not show a commit's note, and *Add notes…* opens empty, so saving overwrites an existing note blindly. | `lower-pane.test.ts`: "a saved note is shown in the commit info and pre-fills the editor" | §7.1, §14 |
| 5 | **Diff tab ▸ Group files ▸ Dense tree** never gets its check mark and changes nothing: the option cannot be turned on. | `lower-pane.test.ts`: "Dense tree turns on…" | §7.4 |
| 6 | **Alt+↓ / Alt+↑ (next / previous hunk)** are in the keymap and on the Hotkeys page, but nothing handles them. | `hotkeys-defaults.test.ts`: "Alt+↓ and Alt+↑ move between hunks of the diff" | §19 |
| 7 | **Ctrl+Enter inside the commit dialog opens a second commit dialog** (it is bound in both the Browse and the Commit scope and both fire). | `hotkeys-defaults.test.ts`: "Ctrl+Enter inside the commit dialog does not open a second commit dialog" | §19 |
| 8 | **`amendCommit` (Ctrl+Shift+Enter)** has no handler: nothing happens. | `hotkeys-defaults.test.ts`: "Ctrl+Shift+Enter amends the last commit…" | §10, §19 |
| 9 | **A patch that stops half-way in `git am`** (hunks do not apply) leaves `.git/rebase-apply` but the window shows no banner, so the UI offers no Continue / Skip / Abort. | `misc-components.test.ts`: "Apply patch that stops half-way shows the banner…" | §14 |
| 10 | **Commit dialog ▸ "Solve merge conflicts"** (shown during a conflicted merge) only pops a toast saying "Use Commands → Solve merge conflicts…" instead of opening the resolver. | `tools-dialogs.test.ts`: "the commit dialog's Solve merge conflicts button opens the resolver" | §10 |

## Fixed while writing the tests

Each fix is small and has a unit test in `packages/core/test` where the logic is in core, plus the
end-to-end test that found it.

| Defect | Fix | Guarded by |
|---|---|---|
| **Show reflog** emptied the revision grid: core added `--topo-order`, which git refuses together with `--walk-reflogs` (`fatal: cannot combine --walk-reflogs with history-limiting options`). | `features/revision-filter/filter.ts` leaves `--topo-order` out for a reflog walk. | unit `revision-filter/filter.test.ts`; e2e `toolbars.test.ts` (reflog button), `menu-strip.test.ts` |
| **The Git command log showed remote URLs with their password** in the *output* of `git remote -v` / `git config --list` (the command line was redacted, the captured stdout/stderr was not). | `redactUrlsInText` in `core/log/redact.ts`, applied by `main/command-log.ts` to stdout and stderr. | unit `test/log/redact.test.ts`; e2e `app-dialogs.test.ts` ("never records a secret") |
| **Show in folder / Open on an absolute path** (a worktree, from the left panel) revealed `<repo>/<absolute path>` because the main process used `path.join` where `path.resolve` was needed. | `main/service-map.ts` `showInFolder` and `openPath` use `resolve`. | e2e `left-panel.test.ts` ("a worktree offers … Show in folder") |
| **The File tree tab's context menu never appeared** (the component created the menu but never rendered it). | `file-tree-tab.tsx` renders `menu.element`. | e2e `lower-pane.test.ts` ("the file's context menu offers Copy path, File history and Blame") |
| **Delete tag also from the remote** did nothing on the remote: it ran `git push origin :refs/heads/refs/tags/<tag>`. | `git/commands/remote.ts` `pushMultiple` uses a fully qualified `refs/…` name as given. | unit `git/commands/remote.test.ts`; e2e `revision-dialogs.test.ts` ("Delete tag also from the remote") |
| Stale test: *Repository ▸ Close* now asks for confirmation; `settings-dashboard.test.ts` never answered it, so four Dashboard tests failed on a clean checkout. | Test answers the confirmation. | `settings-dashboard.test.ts` |

## Observed, not asserted (needs a product decision)

These behave oddly but it is not obvious what "right" is, so no test pins them. Decide, then add a test.

- **Left panel search** leaves the *Remotes* root and every remote visible when nothing matches (branches, tags and stashes do disappear), so "Nothing to show." never appears in a repository with a remote.
- **Clearing the branch filter** (toolbar) leaves the branch scope on "filtered", which hides other branches until *Reset revision filters* is used.
- **Compare ▸ to working directory** runs the same comparison as *with current branch* (`HEAD`), not a comparison with the working tree; **View ▸ File history of the selected path…** in the grid menu is always disabled.
- **Clear all recent repositories** (Dashboard group menu) clears at once; the checklist says it confirms.
- **The grid keeps its selection by row position**, so a refresh that inserts a row (a new stash or commit) can move the selection to another commit. The suites work around it (`selectRow` in `support/ui.ts`).
- **Right-clicking a file row that is not selected** in the Diff tab's file list can open the menu for the previous selection; select the row first (what the suites do).
- **A new commit template does not appear** in a commit dialog that is already open (each dialog reads the template store once).
- **An empty repository** shows "(no branch)" in the toolbar instead of the unborn branch name.
- **`Stash selected changes`**: `git stash show` lists a staged new file that was *not* stashed; the working tree is right (the test checks `git status`).
- **Quick selector dialog** (`quick-selector-*`) is defined but no command opens it (dead UI).

## Unverified suites

`e2e/mac-components.test.ts` (repository popover, sidebar repo rows, More menu, the Dashboard's missing
folder row) only runs on macOS. It was written against the same harness as `mac-design.test.ts` but was
**not executed** where it was authored (Linux). Run it on a Mac before relying on it and fix any selector
that differs.
