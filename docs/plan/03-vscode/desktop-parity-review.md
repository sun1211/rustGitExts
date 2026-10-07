# Browse webview vs desktop Browse window: parity review

Updated 2026-10-04 after the main-window pass. Compared `apps/desktop/src/renderer/browse/**` (mac skin, the
desktop's look on macOS) with `apps/vscode/src/webview/**`; checked with real repositories (`metamask-mobile`,
6.5k refs; the fixtures) rendered in Chromium under the webview's CSP, and 310 unit/webview tests.

Legend: **=** at parity · **≈** present, deliberately different · **✗** missing · **N** native VS Code by design.

## Revision graph and grid

| Feature | Status | Notes |
|---|---|---|
| Graph drawing, active-branch colors / others gray, spans, HEAD jump | **=** | `graph-cell.tsx` is the desktop file (I5) |
| "Uncommitted changes" and "Staged changes" rows above HEAD | **=** | |
| Selection: click, Ctrl/Cmd toggle, Shift range, Shift+arrows, Ctrl/Cmd+A, keys | **=** | Selection sent to the host for palette commands/keybindings |
| Find in list (Ctrl/Cmd+F, Enter / Shift+Enter, Escape) | **=** | |
| Commit hover card (title, author, date, markdown description, id + refs) | **=** | |
| Columns: Author (avatar), Date, ID resizable and hideable; graph column resizable | **≈** | Graph column defaults to ≤40% of the panel and scrolls sideways (no sideways grid scroll in a webview) |
| Colors settings: non-relatives gray (graph / text), alternate rows, authored highlight; date format | **=** | Read from GitExt's settings (defaults until the Settings webview, V5-01) |
| Skeleton while loading; "No commits match …" + Clear Filter | **=** | |
| Avatar pictures (GitHub / Gravatar) | **≈** | Initials only: the webview makes no network requests |

## Grid context menu (desktop `grid-context-menu.ts`)

All entries are native `webview/context` menus with the desktop's visibility rules (single commit, several,
working-tree rows, bisecting, detached HEAD, branch/tag on the row): Bisect good/bad/skip/stop · Copy ▸ (hash,
short hash, subject, message, author, date, branch/tag name) · Push branch · Checkout branch · Merge into current ·
Rename / Delete branch · Reset current / another branch · Create branch / tag here · Delete tag · Checkout commit ·
Revert · Cherry-pick (several, oldest first) · Archive · Advanced ▸ (fixup / squash / amend commit, rebase onto) ·
Navigate ▸ (parent, child, current, go to commit, merge base) · View ▸ (find in this commit's files) · Compare ▸
(selected, to branch, with current, to working directory) · working rows: Commit, Stash, Reset changes.

**≈** Branch, tag and stash actions ask with QuickPick / InputBox where the desktop opens a dialog (V4 dialogs).
**✗** "Select in left panel" (needs the sidebar trees, V2-02) and "File history" (V3-09; disabled on the desktop too).

## Toolbar and filters

| Feature | Status | Notes |
|---|---|---|
| Repo pill, branch pill with search, New Branch…, Checkout… | **=** | |
| Branch scope (all / current / filtered + branch filter), reflog, first parent in the branch popover | **=** | Default "All branches", as the desktop |
| Filter field with "Filter by" message / author / committer / diff, keeping the graph | **=** | |
| Filter options: reset path, reset all, Advanced filter… (dates, author, committer, message, diff, limit, path, branches, switches) | **=** | |
| Fetch (Pull in its menu), Push, Commit, Stash split (stash, staged, pop, manage, create) | **≈** | No Pull / Push / Commit dialogs yet (V4) |
| Refresh, reveal in file explorer, terminal, command log, settings | **=** | Command log is the GitExt output channel |
| Banners: operation + rebase step, Resolve…, Continue (disabled while conflicts), Skip, Abort; bisect | **=** | Resolve… opens the conflicted file in VS Code |
| Sidebar toggle and repository object trees | **✗ / N** | V2-02 (native trees) |
| Scripts toolbar | **✗** | V5-04 |

## Details area

| Feature | Status | Notes |
|---|---|---|
| Commit tab: author/committer, hash, parent and child chips, message, notes, contained in (Show all), derives from, revision links, context menu | **=** | |
| Changed files list/tree; per-parent diff of a merge; two commits compared | **=** | |
| File context menus (open, open at revision, stage / unstage / discard, .gitignore, assume / skip / stop tracking, copy path) | **=** | |
| Diff tab | **N** | VS Code's diff editor; Compare opens one multi-file diff editor |
| File tree tab | **=** | Lazy, opens files read-only at the revision |
| Commit info position (below / left / right) | **✗** | Classic-skin option; the mac skin has none |

## Core bug found on the way (I4 candidate)

`commands.revListIds` passes no starting revision when the filter has neither `--all` nor `revisions`; `git rev-list`
then fails and `RevisionService.locate` reports "not found". The extension's host passes `HEAD` explicitly
(`toLocateFilter`). The desktop is affected wherever it locates a commit outside "All branches".

## Not verifiable here

Native context menus, keybindings and the multi-diff editor need a real VS Code window: the manifest conformance
tests check every entry names a registered command and is scoped to the Browse webview, and the handlers run
against real git, but the menus themselves are listed in `docs/review/vscode-feature-checklist.md` for a manual pass.
