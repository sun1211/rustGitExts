# Coverage matrix: every component, every function, every flow

This page answers *"is X tested end to end, and where?"* for everything the desktop app has. Section
numbers (§) are those of [`../review/desktop-feature-checklist.md`](../review/desktop-feature-checklist.md).
All suites are in `apps/desktop/e2e/`; the suite list with test counts is [`suites.md`](suites.md).

Two automatic checks keep this page honest:

- **`pnpm check:e2e-coverage`** fails when a `data-testid` / `testId` in the UI is used by no e2e file and is
  not allow-listed with a reason in `e2e/coverage-allowlist.json` (no display needed; run it in CI and before a PR).
- Every open defect would have an `it.fails` test (none open now), see [`known-defects.md`](known-defects.md).

Legend: **classic** = Windows/Linux layout (runs everywhere); **mac** = macOS-only suites (skipped elsewhere). Shared suites
also run in the native layout with `GITEXT_E2E_LAYOUT=native` (see [`overview.md`](overview.md)).
"Also" lists suites that touch the element incidentally.

## 1. App shell, menus, toolbars

| Element | Suite | Notes |
|---|---|---|
| Menu strip: Start, Dashboard, Repository, Commands, Navigate, View, Tools, Help. Every entry's presence, shortcut text, what it opens or does, enabled/checked state, hiding on the Dashboard, gating during a merge | `menu-strip.test.ts` (classic) | table-driven, one test per command |
| Native menu bar (structure, accelerators, enabled state, clicks, recents) | `native-menu.test.ts` (mac) | |
| Native toolbar: sidebar toggle, repository and branch popovers, filter field and kinds, Fetch split menu, Push/Commit badges, Refresh, Finder, Settings | `native-toolbar.test.ts` (mac) | counterpart of `toolbars.test.ts` |
| About, Changelog and Command log as their own windows | `native-windows.test.ts` (mac) | counterpart of the DOM dialogs in `app-dialogs.test.ts` |
| Native Dashboard: card, rows, search, Pinned rail, missing folder | `native-dashboard.test.ts` (mac) | counterpart of `dashboard.test.ts` |
| Native diff toolbar: layout, context, entire file, whitespace, wrap, Stage all | `native-diff.test.ts` (mac) | counterpart of the classic diff toolbar tests in `lower-pane.test.ts` |
| Every shared suite in the native layout | `GITEXT_E2E_LAYOUT=native` run of all suites (mac) | grid, graph, lower pane, dialogs, settings, flows; classic-chrome tests are skipped there |
| Main toolbar: Refresh, layout toggles, info position, working directory (+ menu, recent settings), branch (+ menu), Pull split (Pull / merge / rebase / Fetch / all / prune), Push (↑↓ badge), Commit (count), Stash split, File Explorer, Git bash, Settings, toolbar context menu, busy indicator | `toolbars.test.ts`, `credentials.test.ts` (busy) | classic |
| Filter toolbar: advanced filter split, reflog, branch scope, branch filter, text filter + kind (message/author/committer/diff), first parent, every field of the Advanced filter dialog, Reset filters | `toolbars.test.ts`, `browse.test.ts` | |
| Scripts toolbar (appears, runs, hide/show) | `toolbars.test.ts` | |
| Recent repositories settings dialog (anchor, remove, options) | `toolbars.test.ts` | |
| Keyboard shortcuts: every default in every scope, rebinding, not firing in text fields | `hotkeys-defaults.test.ts` (classic/Linux+Windows), `hotkeys.test.ts` | mac accelerators: `native-menu.test.ts` |
| Dashboard: start/contribute links, recent list, search, collapse, Pin, categories (add/rename/delete/clear), Remove, Show in folder, open, errors, empty state | `dashboard.test.ts`, `settings-dashboard.test.ts` | |
| Session restore (last repository, window bounds) | `session-restore.test.ts` | |
| Interface style (classic on macOS), native window/skin | `interface-style.test.ts`, `native-ui.test.ts`, `mac-design.test.ts`, `mac-components.test.ts` (unverified) | mac |

## 2. Left panel (`left-panel.test.ts`)

Six roots and default expansion, twisties, folders for `a/b` names, current-branch bold, ahead/behind
badges, refresh after outside ref changes; click jumps the grid; double-click checks out / opens a
remote-branch dialog / applies a stash / opens a worktree or submodule; **every context menu**
(branch, current branch, branches root, remotes root, remote, remote branch, tag, stash, stashes root,
worktree, worktrees root, submodule, submodules root) with each entry run; search; category toggles and
their persistence; collapse all.

## 3. Revision grid (`revision-grid.test.ts`)

Header and cells, ref labels, artificial rows, column resize and persistence, click / Shift / Ctrl /
keyboard selection, find bar, hover card, double-click behavior, ref-label click. **Every entry of the
right-click menu**: which entries appear for which commit (local/remote branch, tag, HEAD's branch,
no refs, several selected, detached HEAD, working-directory and index rows, bisect entries) and what each
one does (copy ▸ 4 texts on the clipboard, checkout, dialogs, fixup/squash/amend commits, compare,
navigate, grep). Also `browse.test.ts`, `graph-highlight.test.ts` (colors, shapes, dimming).

## 4. Lower pane (`lower-pane.test.ts`)

Commit tab (fields, links, committer/author date, context menu, notes, artificial-row summary), Diff tab
(file list grouping, filter regex, every toolbar control, whitespace, stage/unstage/reset/ignore/assume/
skip/stop-tracking/history/blame/copy, add-to-.gitignore preview), File tree tab (lazy listing, content,
menu, history/blame). Also `commit.test.ts` (line and hunk staging), `file-history-blame.test.ts`,
`ui-components.test.ts` (splitters, tabs, list box).

## 5. Dialogs

| Dialog | Suite |
|---|---|
| About, Changelog, Donate, Check for updates, Git command log | `app-dialogs.test.ts` |
| Create new repository, Open repository (folder browser) | `app-dialogs.test.ts`, `dashboard.test.ts` |
| Dialog rules (Escape, Enter, modal, disabled OK, inline error, stacked dialogs, accessible names, mnemonics) | `app-dialogs.test.ts` |
| Commit (lists, line/hunk staging, amend, history, message counter, status strip, stash, reset all, amend extras, templates, Ctrl+Enter) | `commit.test.ts`, `tools-dialogs.test.ts`, `hotkeys-defaults.test.ts` |
| Pull (every option), Push (every tab and option), Clone (every option), Remotes (add/edit/rename/delete, push URL, color, pull behavior) | `remote-dialogs.test.ts`, `remote.test.ts`, `tools-dialogs.test.ts` |
| Credentials prompt (username, masked password, Remember, cancel) and the credential helper | `credentials.test.ts`, `credential-helper.test.ts` (mac) |
| Create / Rename / Delete branch, Checkout branch (local and remote, local-changes choices), Checkout revision, Reset (soft/mixed/hard), Reset another branch, Reset changes | `branches-tags.test.ts`, `revision-dialogs.test.ts`, `misc-components.test.ts` |
| Merge (every option), Rebase (options, interactive todo), Cherry pick, Revert (incl. merge commit parent), Bisect, Reflog | `revision-dialogs.test.ts`, `history-operations.test.ts`, `misc-components.test.ts`, `tools-dialogs.test.ts` |
| Create / Delete tag (kinds, force, push, delete from remote) | `revision-dialogs.test.ts`, `branches-tags.test.ts` |
| Stash (create, keep index, untracked, selected, apply, pop, drop) | `revision-dialogs.test.ts`, `history-operations.test.ts` |
| Compare, Go to commit, Choose a commit, Advanced filter | `revision-dialogs.test.ts`, `tools-dialogs.test.ts`, `misc-components.test.ts`, `toolbars.test.ts` |
| Resolve conflicts (ours, theirs, edit by hand, mark solved) and the banners (merge, rebase, cherry-pick, revert, bisect) | `tools-dialogs.test.ts`, `misc-components.test.ts`, `history-operations.test.ts`, `user-flows.test.ts` |
| Format / Apply / View patch (incl. sign-off, mid-`am`), Grep, File history, Blame | `patches.test.ts`, `tools-dialogs.test.ts`, `misc-components.test.ts`, `grep.test.ts`, `file-history-blame.test.ts` |
| Archive, Recover lost objects, Notes, Add to .gitignore, Add files, Cleanup, .gitignore/exclude/attributes/mailmap/config editor, Worktrees, Sparse checkout, Submodules (+ add with branch) | `tools-dialogs.test.ts`, `lower-pane.test.ts`, `misc-components.test.ts`, `repo-tools.test.ts`, `submodules.test.ts` |
| Settings (every page, every app setting, git scopes, instant-save note, Apply/OK/Cancel, errors) | `settings-pages.test.ts`, `settings-dashboard.test.ts` |
| Process window (status, details toggle, OK), confirm / prompt / alert primitives | used throughout; `tools-dialogs.test.ts`, `dashboard.test.ts`, `app-dialogs.test.ts` |

## 6. Settings pages (`settings-pages.test.ts`)

Every page in the registry renders; **every enabled control of every app page** is edited, saved with
Apply and OK, read back after reopening the dialog and after an app restart; the two git pages write real
`git config --local` values (read-only in the Effective and System scopes, unset on clear); Checklist
page, Colors (theme), Revision links (add/edit/delete), Scripts (events, run, delete), Hotkeys (record,
apply, conflict, clear, reset, menu shows the new key).

## 7. End-to-end flows (`user-flows.test.ts`)

1. Dashboard → clone → feature branch → commit with the dialog → push → amend → force-with-lease → merge → push → tag → push tag → delete branch local and remote.
2. Conflicting merge → banner → resolve → Continue; conflicting rebase → Abort restores the branch.
3. Stash and pop; interactive rebase dropping a commit; hard reset with confirmation; reflog; revert; cherry-pick.
4. Open from the folder dialog → close (confirmation) → reopen from the recent list.

Older flow coverage: `remote.test.ts` (clone/fetch/pull/push), `history-operations.test.ts` (merge/cherry-pick/
revert/rebase/bisect), `auto-refresh.test.ts`, `branch-checkout-external.test.ts`, `head-jump-on-checkout.test.ts`.

## 8. Not covered by an e2e test, and why

| What | Why | Where it is checked |
|---|---|---|
| macOS chrome: real menu bar, traffic lights, vibrancy, Dock, notifications, real key presses through native accelerators | Playwright cannot see or click them | manual, [`release-verification.md`](release-verification.md) §3.2 |
| Signing, notarization, installing an update | needs a signed build | [`release-verification.md`](release-verification.md) §4 |
| Windows behavior | Windows is not in the CI matrix yet | manual |
| Loading skeletons, the startup splash, the "opening…" overlay | on screen for milliseconds | allow-listed in `e2e/coverage-allowlist.json` |
| Features that are not built (embedded console, plugins, forge integration, i18n catalogs, 3-way merge view, go-to-line…) | see checklist §27 | n/a |
| Defects found by the suites | all fixed; a new one gets an `it.fails` test until fixed | [`known-defects.md`](known-defects.md) |
