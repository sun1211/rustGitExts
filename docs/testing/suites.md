# Which suite covers what

All e2e files are in `apps/desktop/e2e/`. "Classic" suites run the same on every OS; "macOS" suites
skip elsewhere. Feature-by-feature and component-by-component coverage is in
[`coverage-matrix.md`](coverage-matrix.md); the tick-list to run and sign off is
[`verification-checklist.md`](verification-checklist.md).

Totals at the last full run (Linux, 4 parallel Electron apps): **653 tests in 40 files**, of which 582 run
on Linux and 69 are macOS-only (skipped). Plus ~600 core, ~30 ui-dom and ~10 desktop unit tests
([`overview.md`](overview.md)). The numbers are printed by each command.

## The e2e suites

| Suite (file) | Tests | Style | Covers |
|---|---|---|---|
| `menu-strip.test.ts` | 77 | classic | **Every menu entry** of the classic strip: what each menu lists, shortcut text, what each command opens or does (table-driven), Dashboard hiding, View toggles and check marks, Navigate by selection, gating during a merge |
| `toolbars.test.ts` | 39 | classic | Main toolbar (every button, split menu, badge), repository/branch menus, Pull/Fetch/prune/rebase from the toolbar, Stash split, toolbar context menu, recent-repositories settings, the filter toolbar (every control and every field of the Advanced filter dialog), scripts toolbar |
| `dashboard.test.ts` | 21 | classic | Start and contribute links, grouped recent list, search, collapse, Pin, categories (add/rename/delete/clear), remove, Show in folder, open, empty state, Prompt primitive |
| `app-dialogs.test.ts` | 37 | classic | About, Changelog, Donate, Check for updates, Git command log (select, wrap, clear, growth, secret redaction), Create new repository (location, detected or typed name, preview), Open repository, and the rules every dialog follows (Escape, Enter, modal, inline errors, stacked dialogs) |
| `left-panel.test.ts` | 37 | classic | The six roots, folders, badges, click/double-click, **every context menu of every node type**, search, category toggles, refresh after outside changes |
| `revision-grid.test.ts` | 50 | classic | Header/cells, ref labels, artificial rows, column resize, every selection gesture, find bar, hover card, double-click, **every entry of the grid context menu** for each kind of commit |
| `lower-pane.test.ts` | 31 | classic | Commit tab (info, links, notes, committer), Diff tab (grouping, filter, toolbar, whitespace, file menu, stage/unstage/ignore/assume/skip/stop-tracking), File tree tab |
| `remote-dialogs.test.ts` | 29 | classic | Pull (merge/rebase/fetch-only, auto stash, URL, prune, tag options, conflict), Push (branch rename, tracking, force-with-lease with confirmation, tags, multiple branches, URL), Clone (shallow, bare, branch, sub-directory) |
| `revision-dialogs.test.ts` | 29 | classic | Merge options, Tags (kinds, force, push, delete from remote), Checkout revision/branch, Reset another branch, Stash dialog, Cherry pick/Revert options, Rebase options and interactive fixup, Compare |
| `tools-dialogs.test.ts` | 28 | classic | Go to commit, commit-dialog extras and templates, conflict editing (edit/ours/theirs), Archive, Recover lost objects, Remotes (push URL, pull behavior), Apply patch sign-off, worktrees, submodules with branch, sparse disable, reflog, process details |
| `misc-components.test.ts` | 9 | classic | Checkout-after-create, commit picker dialog, revert of a merge commit, rebase options panel, cleanup directories, add-files preview, half-applied patch, mark-as-solved, blame cap |
| `settings-pages.test.ts` | 48 | classic | **Every page and every app setting** edited, saved, re-read, and re-read after restart; git pages write real `git config --local`; Checklist, Colors, Revision links, Scripts, Hotkeys pages |
| `hotkeys-defaults.test.ts` | 22 | classic (not macOS) | Every default shortcut in every scope, and the text-field rule |
| `user-flows.test.ts` | 12 | classic | Whole journeys: clone → branch → commit → push → amend → force push → merge → tag → delete; conflict merge/rebase; history editing and recovery; open/close/reopen |
| `browse.test.ts` | 14 | classic | Open a repo, revision grid and graph, selection, commit info, Diff and File-tree tabs, compare two commits, filters and quick search, left-panel tree, menus, graph toggle |
| `graph-highlight.test.ts` | 6 | classic | Graph colors: checked-out branch highlighted, others dimmed, lane colors, node shapes, ref-label colors, row backgrounds |
| `commit.test.ts` | 8 | classic | Commit dialog: stage/unstage, line and hunk staging, amend, message history, commit and push |
| `branches-tags.test.ts` | 10 | classic | Create/rename/delete branch, checkout, tags, merge, reset (soft/mixed/hard), discard |
| `remote.test.ts` | 8 | classic | Remotes manager (incl. per-remote color), fetch, pull dialog, push dialog, delete remote branch, clone |
| `credentials.test.ts` | 3 | classic | Askpass bridge: username then masked password, cancel, Remember box and the toolbar's busy state |
| `credential-helper.test.ts` | 4 | macOS | Git credential helper protocol (stand-in for `osxkeychain`) |
| `history-operations.test.ts` | 8 | classic | Stash, cherry-pick, revert, merge conflict + banner + resolver, abort, interactive rebase (drop), bisect, reflog |
| `file-history-blame.test.ts` | 5 | classic | File history dialog, Blame dialog (previous revision, gutters) |
| `patches.test.ts` | 5 | classic | Format patch, Apply patch, View patch file |
| `grep.test.ts` | 4 | classic | git-grep dialog |
| `submodules.test.ts` | 4 | classic | Submodules dialog: add, details, sync + update, remove |
| `repo-tools.test.ts` | 5 | classic | `.gitignore` editor, Add files, Cleanup, worktrees, sparse checkout |
| `settings-dashboard.test.ts` | 14 | classic | Settings tree/search/persistence/cancel, theme, scripts, hotkeys page, revision links, Dashboard recent/filter/pin/reopen |
| `hotkeys.test.ts` | 4 | classic | Shortcuts outside a text field, not inside one, function keys, rebinding |
| `interface-style.test.ts` | 4 | classic | Classic layout on macOS: menu strip, minimal native menu, floating dialogs |
| `session-restore.test.ts` | 3 | classic | Reopen last repository, Dashboard when off, window size/position restored |
| `ui-components.test.ts` | 4 | classic | `SplitContainer`, `ListBox`, `TabControl` keyboard behavior (other primitives are exercised by the feature suites and unit-tested in `packages/ui-dom/test`) |
| `auto-refresh.test.ts`, `branch-checkout-external.test.ts`, `head-jump-on-checkout.test.ts` | 1 + 1 + 2 | classic | The window follows changes made outside the app (file edits, external checkout, grid jumps to the new HEAD) |
| `native-menu.test.ts` | 15 | macOS | Native menu bar structure, accelerators, enabled/checked state, clicks, recents |
| `mac-design.test.ts` | 25 | macOS | The design refresh: toolbar, filter bar, graph, file list counts, diff header, confirmation and progress sheets, tooltip |
| `native-ui.test.ts` | 18 | macOS | Skin attributes, system colors, theme, window title, Dock badge, native context menus, sheets, popover, Quick Look, open-file, drag |
| `mac-components.test.ts` | 6 | macOS | Repository popover, sidebar repo rows, More menu, Dashboard missing-folder row. **Not yet executed** (written on Linux), see [`known-defects.md`](known-defects.md) |
| `packaged-app.test.ts` | 4 | macOS, needs `dist:mac:dir` | Packaged app identity, no developer menu items, update check against a local feed |
| `visual/mac-visual.test.ts` | 4 | macOS, own command | Screenshot baselines: browse light/dark, sheet, diff |

## Automatic audits (no display needed)

| Command | What it checks |
|---|---|
| `pnpm check:e2e-coverage` | Every static `data-testid`/`testId` in the UI is used by an e2e file or allow-listed (with a reason) in `e2e/coverage-allowlist.json`; stale allow-list entries fail too |
| `pnpm lint:render` | No inline conditions in JSX (convention §8) |
| `pnpm boundaries` | Dependency direction (`core ← protocol/react ← ui-dom ← apps`) |

## Open defects and expected failures

No test is written with `it.fails` today (every defect found is fixed). The pattern: a test written with `it.fails`: they assert the **correct** behavior of a feature that is broken
today. They count as passing while the defect exists and turn red when it is fixed (then make them plain
`it`). The list, with the fixed defects, is in [`known-defects.md`](known-defects.md).

## Not automatable (manual, see the checklist)

Real menu bar rendering, traffic lights, vibrancy, Dock, real key presses through native accelerators,
VoiceOver, signing and notarization, installing an update on a signed build, multi-display and
full-screen behavior, real notifications and Keychain, and Windows.

## Data-testid map (how tests find things)

The UI exposes stable `data-testid` attributes; use them instead of text or CSS classes.

| Pattern | Example |
|---|---|
| Menu strip (classic) | `menu-repository`, then entries by `[data-menu-id='…']` inside `.ui-menu-popup` (`chooseMenuId` in `support/ui.ts`) |
| Toolbar | `toolbar-commit`, `toolbar-pull`, `toolbar-pull-menu` (the ▾), `toolbar-branch`, `toolbar-advanced-filter`; scope with `[data-testid=toolbars]` (the left panel has its own `toolbar-…` ids) |
| Grid rows | `row-commit` (with `data-object-id`; click its `.grid-subject`, not the cell), `row-worktree`, `row-index` |
| Lower pane | `tab-diff`, `tab-tree`, `tab-commit`; `diff-file-list`, `commit-info`, `file-viewer` |
| Left panel | `left-panel`, `repo-tree` with `[data-node-id='branch:main']`, `remote:origin`, `tag:v1`, `root:tags` |
| Dialogs | `<name>-dialog`, e.g. `create-branch-dialog`, `push-dialog`, `settings-dialog`, `process-dialog` |
| Dialog buttons | `dialog-ok`, `dialog-cancel`, `dialog-error` (inline error text) |
| Confirmations (classic) | `confirm-dialog` (then `dialog-ok`; `answerConfirm` in `support/ui.ts`) |
| Process window | `process-dialog`, `process-status` (text “Done” when finished), `process-details-toggle` |
| Banners | `repo-state-banner`, `banner-continue`, `banner-abort`, `banner-resolve`, `bisect-banner` |
| Settings | `settings-tree` (`[data-node-id='diffviewer']`), `settings-page`, `setting-<key>` (quote keys with dots or colons), `settings-ok/cancel/apply` |
| Dashboard | `dashboard`, `dashboard-repo`, `dashboard-search`, `dashboard-list` |

To find a test id: search the source (`grep -rn 'testId="my-thing"' apps/desktop/src packages/ui-dom/src`)
or run the app in development (`pnpm dev`, macOS: View ▸ Toggle Developer Tools) and inspect the element.
Without DevTools, `console.log(await page.locator("body").innerHTML())` inside a test prints what the page contains.
