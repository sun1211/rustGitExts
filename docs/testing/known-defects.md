# Defects found by the end-to-end suites

Writing a test that drives a control the way a person does finds the places where the control does not
work. This page lists every such defect found while the component and flow suites were written: the ones
that were **fixed** (with the test that now guards them), and the ones that are **still open**.

## Open defects: tests that are expected to fail (`it.fails`)

**None at the moment.** Every defect the suites found has been fixed and its test is a plain `it`.

The mechanism stays for the next one: write the test for the **correct** behavior as `it.fails(...)` with a
`KNOWN DEFECT (docs/testing/known-defects.md #N)` comment and add a row here. It passes while the defect
exists; the day the defect is fixed it fails with *"Expect test to fail"*, and you change it to `it` and
move the row to the table below.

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
| **Opening a missing folder, or a folder that is not a git repository**, opened an empty window ("(no branch)", no commits). | `main/service-map.ts` `openRepository` checks the folder exists and that `git rev-parse --git-dir` (through core's `revParse`) succeeds; the Dashboard shows the error inline, other entry points show an alert. | e2e `dashboard.test.ts` (vanished folder, not a repository) |
| **Inputs in `FormRow` had no accessible name.** | `ui-dom/controls.tsx`: the row is a `<label>`, so its caption names the field. | e2e `app-dialogs.test.ts` ("every input has an accessible name") |
| **"Select in left panel"** only copied the ref names. | The browse context gained `selectInLeftPanel` / `leftPanelRequest`; the tree opens the section, remote and folders and selects the nodes. | e2e `revision-grid.test.ts` |
| **Notes were never read back** (commit info, Add notes… opened empty, saving overwrote the old note). | Core `GitModule.getRevision` reads `git notes show` (`commands.notesShow`); the commit info shows a *Notes* block. | unit `git/module.test.ts`; e2e `lower-pane.test.ts` |
| **Dense tree "never checks".** | Not a product bug: the option is **on by default**, so the test's one click turned it off. The test now asserts the default and the toggle. | e2e `lower-pane.test.ts` |
| **Alt+↓ / Alt+↑ (next / previous hunk)** had no handler. | `FileViewer` registers the FileViewer-scope hotkeys and scrolls the neighbouring hunk to the top (only the viewer under the pointer or with focus reacts). | e2e `hotkeys-defaults.test.ts` |
| **Ctrl+Enter in the commit dialog opened a second commit dialog.** | The dialog resolves the Commit-scope keymap itself and stops the key (`stopPropagation`) so the Browse handler never sees it. | e2e `hotkeys-defaults.test.ts` |
| **`amendCommit` (Ctrl+Shift+Enter)** did nothing. | Same handler: commits with `amend` forced, keeping the last message when the box is empty, after the usual confirmation. | e2e `hotkeys-defaults.test.ts` |
| **A patch that stopped half-way in `git am`** showed no banner. | `GitModule.getState` reports `applying-mailbox` while `git am --show-current-patch` succeeds (`commands.amInProgress`). | unit `git/module.test.ts`; e2e `misc-components.test.ts` |
| **Commit dialog ▸ "Solve merge conflicts"** only showed a toast. | The button opens the conflict resolver. | e2e `tools-dialogs.test.ts` |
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
