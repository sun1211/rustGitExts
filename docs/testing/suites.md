# Which suite covers what

All e2e files are in `apps/desktop/e2e/`. "Classic" suites run the same on every OS; "macOS" suites
skip elsewhere. The feature names match [`../review/desktop-feature-checklist.md`](../review/desktop-feature-checklist.md),
where covered items carry an `E2E:<suite>` tag.

| Suite (file) | Tests | Style | Covers |
|---|---|---|---|
| `browse.test.ts` | 14 | classic | Open a repo, revision grid and graph, selection, commit info, Diff and File-tree tabs, compare two commits, filters and quick search, left-panel tree, menus, revision graph on by default and its View toggle |
| `graph-highlight.test.ts` | 6 | classic | Graph colors: checked-out branch highlighted and others dimmed (dot and row text), flips on checkout; per-branch lane colors from the original palette; square/circle nodes and HEAD outline; ref-label colors by kind; authored-row and alternate-row backgrounds |
| `commit.test.ts` | 7 | classic | Commit dialog: stage/unstage, line and hunk staging, amend, message history, commit and push |
| `branches-tags.test.ts` | 9 | classic | Create/rename/delete branch, checkout, tags, merge, reset (soft/mixed/hard), discard |
| `remote.test.ts` | 8 | classic | Remotes manager (incl. per-remote label color), fetch (Pull split button), pull dialog, push dialog (branch and tags), delete remote branch, clone |
| `credentials.test.ts` | 2 | classic | Askpass bridge: username then masked password prompt, cancel path (local HTTP remote with Basic auth) |
| `credential-helper.test.ts` | 4 | classic | Git credential helper protocol (stand-in for `osxkeychain`): prompt only when empty, store, erase on rejection, no secret in the command log |
| `history-operations.test.ts` | 8 | classic | Stash, cherry-pick, revert, merge conflict + banner + resolver, abort, interactive rebase (drop), bisect, reflog |
| `file-history-blame.test.ts` | 5 | classic | File history dialog (rename-follow toggle, Commit/Diff/View/Blame tabs, grid navigation), standalone Blame dialog (previous-revision navigation, author/date gutter toggles) |
| `patches.test.ts` | 5 | classic | Format patch (single commit, multiple commits, validation), Apply patch (to a fresh clone, verified with `git log`), View patch file (multi-file patch, read-only) |
| `grep.test.ts` | 4 | classic | git-grep dialog: pattern match, ignore-case toggle, no-match path, scoped to the revision it was opened from |
| `submodules.test.ts` | 4 | classic | Submodules dialog: add from a local path, details pane, synchronize + update, remove (working tree and `.gitmodules` entry) |
| `repo-tools.test.ts` | 5 | classic | `.gitignore` editor, Add files, Cleanup (preview and delete), worktrees, sparse checkout |
| `settings-dashboard.test.ts` | 14 | classic | Settings tree/search/persistence/cancel, theme (incl. dark+/light+ and Colorblind), scripts, hotkeys page, revision links, Dashboard (recent, filter, pin, reopen) |
| `hotkeys.test.ts` | 4 | classic | Shortcuts outside a text field, not inside one, function keys, rebinding |
| `interface-style.test.ts` | 4 | classic | Classic layout on macOS: menu strip, minimal native menu, floating dialogs |
| `session-restore.test.ts` | 3 | classic | Reopen last repository (setting), Dashboard when off, window size/position restored |
| `ui-components.test.ts` | 4 | classic | `@gitext/ui-dom` primitives not already covered incidentally by the suites above: `SplitContainer`'s keyboard-resizable, ARIA-oriented separators (left panel and lower pane), `ListBox` arrow-key navigation in the Choose-a-commit dialog, `TabControl` arrow-key navigation of the lower tabs. Most other primitives (buttons, checkboxes, radios, text/number fields, banners, popovers, the grid, the tree, the tool strip) are exercised by the feature suites; see `packages/ui-dom/test/` for isolated unit coverage (all states, incl. disabled/invalid) of every control |
| `native-menu.test.ts` | 15 | macOS | Native menu bar structure, accelerators, enabled/checked state per app state, clicks run commands, recents |
| `mac-design.test.ts` | 11 | macOS | The design refresh: Fetch split button and Commit count, filter bar, circles-only graph, per-file `+/−` counts and status pills with the summary, diff header and “unchanged lines” gaps, header checkbox and Stage all, discard hunk (asks first, Cancel focused), delete branch (merged offers “don't ask again”, unmerged never), push progress sheet with Stop, revision card with Choose…, dark tooltip |
| `native-ui.test.ts` | 18 | macOS | Skin attributes, system colors, theme, toolbar as title bar, window title/edited, Dock badge, native context menus, sheets and panels, the confirmation sheet, branch popover, Quick Look, open-file, drop, drag-out |
| `packaged-app.test.ts` | 4 | macOS, needs `dist:mac:dir` | Packaged app identity, no developer menu items, update check against a local feed |
| `visual/mac-visual.test.ts` | 4 | macOS, own command | Screenshot baselines: browse light/dark, sheet, diff |

## Known gaps (no e2e test yet)

Also listed as `GAP` in the checklist; add tests for these first when you touch them.

- Archive, Verify / Recover lost objects
- Init repository dialog, Recent-repositories settings
- About, Changelog, Donate dialogs
- Add-to-.gitignore pattern preview
- Most individual controls of the Settings pages (only a few keys are exercised)
- Notes editor, notes in commit info
- Real notifications, real Keychain (manual)
- Within the four suites added for File history/Blame/Patches/Grep/Submodules: the mid-`am` conflict
  banner path for Apply patch (only the successful-apply path is covered), and the Submodules
  dialog's Pull button (no test id yet to select it by)

## Not automatable (manual, see the checklist)

Real menu bar rendering, traffic lights, vibrancy, Dock, real key presses through native accelerators,
VoiceOver, signing and notarization, installing an update on a signed build, multi-display and
full-screen behavior, and Windows.

## Data-testid map (how tests find things)

The UI exposes stable `data-testid` attributes; use them instead of text or CSS classes.

| Pattern | Example |
|---|---|
| Menu strip (classic) | `menu-repository`, then entries by `[data-menu-id='…']` inside `.ui-menu-popup` |
| Toolbar | `toolbar-commit`, `toolbar-pull`, `toolbar-pull-menu` (the ▾), `toolbar-branch`, `toolbar-text-filter` |
| Grid rows | `row-commit` (with `data-object-id`), `row-worktree`, `row-index` |
| Lower pane | `tab-diff`, `tab-tree`, `tab-commit`; `diff-file-list`, `commit-info` |
| Left panel | `left-panel`, `repo-tree` with `[data-node-id='branch:main']`, `remote:origin`, `tag:v1` |
| Dialogs | `<name>-dialog`, e.g. `create-branch-dialog`, `push-dialog`, `settings-dialog`, `process-dialog` |
| Dialog buttons | `dialog-ok`, `dialog-cancel`, `dialog-error` (inline error text) |
| Confirmations (classic) | `confirm-dialog` (then `dialog-ok`) |
| Process window | `process-dialog`, `process-status` (text “Done” when finished) |
| Banners | `repo-state-banner`, `banner-continue`, `banner-abort`, `banner-resolve`, `bisect-banner` |
| Settings | `settings-tree` (`[data-node-id='diffviewer']`), `settings-page`, `setting-<key>` (quote keys with dots), `settings-ok/cancel/apply` |
| Dashboard | `dashboard`, `dashboard-repo`, `dashboard-search`, `dashboard-list` |

To find a test id: search the source (`grep -rn 'testId="my-thing"' apps/desktop/src packages/ui-dom/src`)
or run the app in development (`pnpm dev`, macOS: View ▸ Toggle Developer Tools) and inspect the element.
Without DevTools, `console.log(await page.locator("body").innerHTML())` inside a test prints what the page contains.
