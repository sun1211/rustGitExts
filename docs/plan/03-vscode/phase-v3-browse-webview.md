# Phase V3: Browse webview and history views

**Goal:** the Git Extensions "Browse" experience inside VS Code: a webview panel with the revision
grid and graph, filters, commit info, changed files and file tree; a Commit Details view in the sidebar;
blame in the editor; file history.

**Gate:**
- Browse of a generated 100k-commit fixture opens within 2 s to first rows and scrolls at 60 fps on the
  reference machine (recorded in V6-04; here: no frame > 50 ms in a 10 s scroll trace).
- Every grid context-menu entry of desktop checklist §6.1 is present (with the same visibility rules)
  and runs its command (parametrized webview + integration test).
- Panels restore after "Developer: Reload Window".
- Webview tests green; isolation check and desktop suites green.

**Waves:** **A:** V3-01 · **B:** V3-02, V3-03, V3-05 · **C:** V3-04, V3-06, V3-07, V3-08 · **D:** V3-09, V3-10.

Porting note (I5): grid, graph cell, ref labels, commit info, file status list and file tree are ported
from `apps/desktop/src/renderer/browse/**` into `apps/vscode/src/webview/**`, with Electron/desktop
services replaced by the `VsCodeServices` client. Generic primitives come from `@gitext/ui-dom` as-is.

---

### V3-01 · Webview infrastructure
- **Lane:** VSC + UI · **Size:** L · **Agent fit:** local-any
- **Depends on:** V0-05, V1-05 · **Unblocks:** all webview cards, V4-*, V5-01 · **Parallel-safe with:** —
- **Read first:** VS Code Webview API guide (CSP, `asWebviewUri`, `getState/setState`, serializers, `webview/context` menus, theming CSS variables); `packages/ui-dom/src/{index.ts,styles.css,skins}`; `packages/tokens/src`; `apps/desktop/src/renderer/{main.tsx,App.tsx,theme.ts,i18n.ts}`.
- **Creates / modifies:**
  - Host: `apps/vscode/src/host/webviews/{panel-manager,html,theme-sync,serializers}.ts`.
  - Webview: `apps/vscode/src/webview/{index.tsx,router.tsx,client.ts,state.ts,theme-bridge.css,i18n.ts,host-commands.ts}`.
  - Tests in `test/webview` and `test/unit`.
- **Steps:**
  1. `PanelManager.open(viewType, { repo, route, title, reveal })`: one panel per (viewType, repo) except dialogs (one per dialog instance); `retainContextWhenHidden` only for Browse (memory trade-off noted).
  2. HTML builder: strict CSP with nonce, `localResourceRoots = [dist/webview, media]`, initial state (`route`, `repo`, `locale`, theme kind) in a `<script type="application/json">`.
  3. Webview runtime: React root → `GitExtProvider` (client from `createRemoteServices` over the V0-05 transport) → router by `route` (`browse`, `fileHistory`, `blame`, `compare`, `dialog/<id>`, `settings`).
  4. Theme bridge: map `@gitext/tokens` roles to `--vscode-*` variables (foreground, editor background, list hover/selection, focus border, input, button, badge, git decoration colors). React to `body` class changes (light/dark/high-contrast) with a MutationObserver. Graph lane palette from tokens, with a high-contrast variant.
  5. View state persistence via `vscode.setState` (scroll position, selection, column widths); restore via `WebviewPanelSerializer`.
  6. `host-commands.ts`: `executeCommand(id, args)` helper so webview buttons and context menus run `gitext.*` commands (G4) — implemented as a protocol method `runCommand` with an allow-list of `gitext.` ids.
  7. Keyboard: forward unhandled key events matching contributed keybindings to the host (V5-03 completes the mapping).
- **Acceptance:**
  - [ ] CSP: no `unsafe-inline`/`unsafe-eval`; a test asserts the generated HTML.
  - [ ] `runCommand` refuses non-`gitext.` ids (test).
  - [ ] Theme switch (Dark+ → Light+ → High Contrast) restyles a sample screen without reload (webview test with class toggles + manual screenshot in PR).
  - [ ] Reload Window restores an open Browse panel on the same repo and route (integration).
- **Verify:** `pnpm --filter @gitext/vscode test -- webviews`; `test:webview -- theme`; `test:integration -- panels`.
- **Out of scope:** concrete screens.
- **Notes:** no inline conditions in JSX (§8) — the `lint:render` rule already covers `**/*.tsx`.

### V3-02 · Revision grid and graph (port)
- **Lane:** UI · **Size:** L · **Agent fit:** any
- **Depends on:** V3-01 · **Unblocks:** V3-04, V3-07, V3-10 · **Parallel-safe with:** V3-03, V3-05
- **Read first:** `apps/desktop/src/renderer/browse/revision-grid/{revision-grid,graph-cell,ref-labels,avatar,commit-hover-card,markdown-line}.tsx`; `packages/ui-dom/src/virtual-grid.tsx`; `packages/core/src/features/graph`; `docs/color-schema.md`; checklist §6.
- **Creates / modifies:** `apps/vscode/src/webview/browse/grid/**` (ported files + I5 headers); `apps/vscode/src/webview/browse/browse-panel.tsx` (layout shell); tests.
- **Steps:**
  1. Port grid + graph canvas cell + ref labels + hover card; replace desktop service calls with the client; colors from the theme bridge.
  2. Columns: graph, message, author, date, commit id, avatar (off by default); resize/hide; artificial rows (working dir, index) with counts.
  3. Selection: single, Ctrl/Cmd, Shift ranges; keyboard (arrows, Home/End, PageUp/Down); selection publishes to the host (`setSelection`) so commands and Commit Details follow it.
  4. Double-click: commit → changed files (V3-06); artificial row → `gitext.openCommitDialog`.
  5. Active-branch highlight and non-relatives gray from settings; authored-by-me tint (`user.email`).
- **Acceptance:**
  - [ ] Webview tests port the desktop grid tests that do not depend on Electron (list them in the handoff).
  - [ ] Graph rendering snapshot (canvas → data URL) for a merge-heavy fixture equals the desktop output for the same `GraphRow[]` (pixel tolerance).
  - [ ] Keyboard and multi-select behaviour tests.
- **Verify:** `pnpm --filter @gitext/vscode test:webview -- grid`.
- **Out of scope:** data streaming (V3-03), context menu (V3-07).

### V3-03 · Revision data path: windowed streaming
- **Lane:** VSC + UI · **Size:** M · **Agent fit:** any
- **Depends on:** V1-05, V1-06, V3-01 · **Unblocks:** V3-02 (data), V3-04 · **Parallel-safe with:** V3-02, V3-05
- **Read first:** `packages/core/src/services/revision-service.ts` (batches, cancellation); `apps/desktop/src/renderer/app/load-burst.ts`; R4.
- **Creates / modifies:** host `apps/vscode/src/host/services/revision-feed.ts`; webview `apps/vscode/src/webview/browse/use-revision-feed.ts`; tests.
- **Steps:**
  1. Host keeps the revision list + graph rows per (panel, filter) and serves windows: `getRevisionWindow(repo, feedId, start, count)`; pushes `revisionsAppended { feedId, total }` events while streaming.
  2. Latest-request-wins: a new filter aborts the previous stream (`AbortSignal`).
  3. Message size cap per window (≤ 500 rows); avatars and full bodies fetched lazily.
  4. On `repoChanged(refs|head|worktree)` refresh keeps selection by object id (desktop "jumps back to HEAD after terminal checkout" behaviour).
- **Acceptance:**
  - [ ] 100k-commit fixture: first window < 2 s; memory in webview < 150 MB after full scroll (measured, recorded).
  - [ ] Changing the filter 10 times quickly leaves exactly one running git log (spy).
  - [ ] Terminal checkout re-selects the new HEAD row (integration).
- **Verify:** `pnpm --filter @gitext/vscode test -- revision-feed`; `test:integration -- browse-refresh`.

### V3-04 · Filter bar and advanced filter
- **Lane:** UI · **Size:** M · **Agent fit:** any
- **Depends on:** V3-02, V3-03 · **Unblocks:** — · **Parallel-safe with:** V3-06, V3-07, V3-08
- **Read first:** `apps/desktop/src/renderer/browse/toolbars.tsx` (filter toolbar); `apps/desktop/src/renderer/dialogs/history-dialogs.tsx` (advanced filter); `packages/core/src/features/revision-filter`; checklist §4.2, §9.1.
- **Creates / modifies:** `apps/vscode/src/webview/browse/filter/**`; command `filterForBranch` host side; tests.
- **Steps:**
  1. Branch filter text box (with suggestions), text filter + "filter by" (message / author / committer / diff contains), branch scope (all / current / filtered), reflog, first parent, reset filters.
  2. Advanced filter popover: since/until, author, committer, message, diff, limit, path, branches, hide merges.
  3. Filter state per panel, persisted in webview state; path filter set by "Open in GitExt Browse" from explorer.
- **Acceptance:**
  - [ ] Each filter produces the same `RevisionFilter` as desktop for the same inputs (table test using core's filter → argv).
  - [ ] Empty result shows the recovery empty state with "Clear filter".
- **Verify:** `pnpm --filter @gitext/vscode test:webview -- filter`.

### V3-05 · Commit details (sidebar view and in-panel pane)
- **Lane:** UI · **Size:** M · **Agent fit:** any
- **Depends on:** V3-01 · **Unblocks:** V4-12 (notes) · **Parallel-safe with:** V3-02, V3-03
- **Read first:** `apps/desktop/src/renderer/browse/commit-info/commit-info.tsx`; `packages/core/src/features/external-links`; checklist §7.1.
- **Creates / modifies:** `apps/vscode/src/webview/commit-info/**`; host `WebviewViewProvider` for `gitext.commitDetails`; tests.
- **Steps:**
  1. Port commit info: avatar, author (mailto), dates (author vs committer when different), hash, parents/children links (select in grid / reveal in Browse), full message with revision links (opened via `openExternal` rules), contained-in branches/tags (capped 10 + show all), describe, notes.
  2. Sidebar view follows the selection of the focused Browse panel (or the commit under the cursor's blame line, V3-08).
  3. Context menu: copy commit info, copy link, show all, add notes.
- **Acceptance:**
  - [ ] Webview tests for: merge commit, committer ≠ author, many branches (cap), revision link click.
  - [ ] Clicking a parent link selects that row in the Browse panel (integration).
- **Verify:** `pnpm --filter @gitext/vscode test:webview -- commit-info`.

### V3-06 · Changed files and file tree at a revision
- **Lane:** UI · **Size:** M · **Agent fit:** any
- **Depends on:** V2-03, V3-02 · **Unblocks:** V4-11 · **Parallel-safe with:** V3-04, V3-07, V3-08
- **Read first:** `apps/desktop/src/renderer/browse/file-status/file-status-list.tsx`; `apps/desktop/src/renderer/browse/file-tree/file-tree-tab.tsx`; checklist §7.2–§7.4.
- **Creates / modifies:** `apps/vscode/src/webview/files/{file-status-list,file-tree}.tsx` (ported); tests.
- **Steps:**
  1. Lower pane tabs **Commit / Diff / File tree** in the Browse panel; Diff tab = file status list (flat/tree, group, dense, filter, counts) for the selection (commit, A→B range, worktree, index).
  2. Clicking a file opens the native diff (V2-03) beside the panel (`ViewColumn.Beside`), preserving focus option.
  3. File tree: lazy tree of the revision; click opens `gitext:` read-only file; context: copy path, file history, blame, open working file, save as.
  4. Working-tree/index file context: stage/unstage/reset (calls SCM commands), assume/skip/stop tracking, add to .gitignore.
- **Acceptance:**
  - [ ] Two selected commits list the A→B files; merge commit offers per-parent diff.
  - [ ] Context-menu visibility rules match desktop (committed file has no Stage/Reset; untracked has Add to .gitignore) — parametrized test.
- **Verify:** `pnpm --filter @gitext/vscode test:webview -- files`.

### V3-07 · Grid context menu, navigation and find
- **Lane:** UI + VSC · **Size:** M · **Agent fit:** any
- **Depends on:** V3-02, V2-08 · **Unblocks:** V4-* entry points · **Parallel-safe with:** V3-04, V3-06, V3-08
- **Read first:** `apps/desktop/src/renderer/browse/revision-grid/grid-context-menu.ts`; `apps/desktop/src/renderer/browse/{browse-command-handlers,commands}.tsx`; checklist §6.1, §3.5; VS Code `webview/context` docs.
- **Creates / modifies:** `apps/vscode/src/webview/browse/context/**` (sets `data-vscode-context` with `webviewSection` + commit ids); manifest `webview/context` menus with `when` per section; host commands `goToCommit`, `goToCurrentRevision`, `goToParent`, `goToChild`, `goToMergeBase`, `findInList`, `selectInTree`; tests.
- **Steps:**
  1. Native webview context menus (VS Code renders them): Copy ▸, Push branch, Merge into current, Reset current/another branch here, Create branch/tag here, Checkout commit, Revert, Cherry-pick, Archive, Advanced ▸ (fixup/squash/amend, rebase onto), Navigate ▸, View ▸ (file history, find in files), Compare ▸, Bisect ▸ (only while bisecting); artificial rows: Reset changes, Commit.
  2. Visibility via `when` on `webviewSection`, `gitext.repoState`, `gitext.isDetached`, and per-row flags passed in `data-vscode-context` (`hasBranch`, `isHead`, `isMerge`).
  3. Find bar in the grid (Ctrl/Cmd+F when `gitext.browseFocused`): by message/author/hash, next/previous, Escape closes; quick search by typing with the timeout setting.
  4. Go to commit QuickPick (expression / branch / tag), selects and reveals the row.
- **Acceptance:**
  - [ ] Parametrized test over desktop's grid menu definition: every entry exists with equivalent visibility for: single commit, commit with branch, multi-selection, detached HEAD, bisecting, artificial row.
  - [ ] Each entry invokes a registered command (conformance test from V2-08 extended).
- **Verify:** `pnpm --filter @gitext/vscode test -- grid-menu`; `test:webview -- find`.
- **Notes:** entries whose dialogs land in V4 are declared now and gated as in V2-02.

### V3-08 · Blame: editor annotations, hover and Blame panel
- **Lane:** VSC + UI · **Size:** L · **Agent fit:** any
- **Depends on:** V1-05, V3-01 · **Unblocks:** V3-09 · **Parallel-safe with:** V3-04, V3-06, V3-07
- **Read first:** `apps/desktop/src/renderer/dialogs/history-dialogs.tsx` (blame); `packages/core` blame parser and `getBlame`; checklist §13; settings "Blame viewer".
- **Creates / modifies:** `apps/vscode/src/host/workbench/blame/{blame-annotations,blame-hover,blame-cache}.ts`; `apps/vscode/src/webview/blame/**`; commands `showBlame`, `toggleBlameAnnotations`, `blamePreviousRevision`; tests.
- **Steps:**
  1. Toggle gutter annotations for the active editor (decoration type per commit, author/date per settings), hover with commit summary and actions (Show commit, Blame previous revision, Open changes).
  2. Optional inline blame of the current line (`gitext.blame.inline`).
  3. Dirty editors: blame against the saved file, with changed lines marked "Not committed yet" (uses `--contents` via a core command; if core lacks it → I4 card).
  4. Blame panel (webview) for the full desktop blame view with previous-revision navigation and original path.
  5. Cache per (file, HEAD) and invalidate on `repoChanged(head)`.
- **Acceptance:**
  - [ ] Integration: annotations match `git blame --porcelain` for a fixture with renames.
  - [ ] Blame previous revision walks back across a rename.
  - [ ] 5k-line file annotates in < 1 s (recorded).
- **Verify:** `pnpm --filter @gitext/vscode test -- blame`; `test:integration -- blame`.

### V3-09 · File history
- **Lane:** UI · **Size:** M · **Agent fit:** any
- **Depends on:** V3-02, V3-08 · **Unblocks:** — · **Parallel-safe with:** V3-10
- **Read first:** `apps/desktop/src/renderer/dialogs/history-dialogs.tsx` (file history); checklist §13.
- **Creates / modifies:** `apps/vscode/src/webview/file-history/**`; command `showFileHistory` (explorer, editor, SCM, grid "View ▸"); tests.
- **Steps:**
  1. Panel with the grid (reuse V3-02 components) filtered to the path, follow renames (setting), tabs Commit / Diff / View / Blame for the selected row.
  2. Diff opens native diff for that file between the row and its parent.
- **Acceptance:**
  - [ ] Renamed file history includes pre-rename commits (integration).
- **Verify:** `pnpm --filter @gitext/vscode test:integration -- file-history`.

### V3-10 · Browse layout and persistence
- **Lane:** UI · **Size:** S · **Agent fit:** any
- **Depends on:** V3-02 · **Unblocks:** — · **Parallel-safe with:** V3-09
- **Read first:** `apps/desktop/src/renderer/browse/layout-state.ts`; `apps/desktop/src/renderer/use-persisted-state.ts`; checklist §3.6, §25.
- **Creates / modifies:** `apps/vscode/src/webview/browse/layout/**`; command `toggleBrowseLayout`; tests.
- **Steps:**
  1. Toggles: lower pane, commit-info position (below/left/right), split layout; column visibility/widths.
  2. Persist per user (host `KeyValueStore`, same keys as desktop where they exist) and per panel (webview state).
- **Acceptance:**
  - [ ] Column widths and commit-info position survive reload (integration).
- **Verify:** `pnpm --filter @gitext/vscode test:webview -- layout`.
- **Notes:** the desktop "left panel" is the GitExt sidebar trees (V2-02); the toggle reveals/focuses that container instead.
