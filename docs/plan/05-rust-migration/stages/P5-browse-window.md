# P5 · Browse window (macOS, classic skin)

**Goal:** the main window of `$SRC` works in the Rust app. Each part listed below passes the `$SRC` E2E cases of its
area:

- menu strip, toolbars and banners;
- revision grid with graph;
- left panel tree;
- lower pane (commit info, diff, file tree, file list, file viewer);
- auto refresh;
- dashboard.

**Read first:** `../ARCHITECTURE.md` §7.3 (screen pattern), §9.2–§9.3 (open + refresh flows), §14 (browse panels),
§16 (performance); `../RULES.md` §2.1 rule 4.

```
┌ GitExt — repo ───────────────────────────────────────────────────────────────────────────────┐
│ menu strip  (P5-01)                                                                           │
│ toolbar: branch ▾ · fetch/pull/push · commit · stash · search · filter        (P5-01)          │
│ banner: merge in progress / index.lock / update                                (P5-01)          │
├──────────────┬────────────────────────────────────────────────────────────────────────────────┤
│ left panel   │ revision grid: graph │ subject + ref labels │ author │ date │ hash   (P5-02)       │
│ branches     │                                                                                │
│ remotes      ├────────────────────────────────────────────────────────────────────────────────┤
│ tags, stashes│ lower pane tabs: Commit · Diff · File tree       (P5-04)                         │
│ submodules   │  file status list │ diff / file viewer                                          │
│   (P5-03)    │                                                                                │
└──────────────┴────────────────────────────────────────────────────────────────────────────────┘
 auto refresh / focus refresh / head jump (P5-05)          dashboard when no repo is open (P5-06)
```

**Recipe for every UI step:**

1. **TESTER** ports the step's E2E suites to `apps/gitext/tests/e2e/<suite>.rs` with the same case names, the same
   test ids and the same expected values. It also ports the step's `apps/desktop/test` files as view-model unit tests.
   It updates the E2E-REPORT rows. A case that needs a screen from a later step stays "not yet ported" in E2E-REPORT,
   with the owner step written next to it. The step's Result note lists these cases. They are never `#[ignore]`.
2. **IMPLEMENTER** builds each screen in its feature's `ui` module as `*_vm(&ReadView, &ViewState) -> Vm` (tested)
   + `render_*(ui, &Vm, &mut Intents)`, from ui-kit widgets with the `$SRC` test ids. Behaviour comes from the
   commands of P3, never from UI code.
3. **VERIFIER** runs the suites with `--repeat 3`, red-checks ≥ 5 cases per suite (e.g. remove a menu item, swap
   a column), and checks one screenshot against `$SRC` by eye. The full visual check happens in P8.

## Steps

| Step | Do | Port from (`$SRC` `apps/desktop/src/renderer/…`) | Rust target | Tests (port) | Done when |
|---|---|---|---|---|---|
| P5-01 | Browse frame: window layout with remembered splitters (`layout-state.ts`), menu strip from the menu model (all `$SRC` menus and items, with the right enabled rules), toolbars (`toolbars.tsx`: branch popover, repo popover, fetch/pull/push split buttons, commit, stash, search, filter toggles, more menu), banners (`banners.tsx`), command handlers (`browse/commands.tsx`, `browse-command-handlers.ts`), browse context (selection, focused panel) | `browse/{browse-window,toolbars,banners,commands,browse-command-handlers,browse-context*,layout-state,more-menu,repo-popover,branch-popover}.tsx/ts`, `menu-model.ts`, `app-commands.tsx` | `features/domain/browse/src/ui/` | E2E `browse` 13, `menu-strip` 36, `toolbars` 39 = **88**; unit `browse-context-split` 9, `text-filter` 2, `to-revision-filter` 7 = **18** | `cargo xtask e2e --suite browse --suite menu_strip --suite toolbars --repeat 3` → every ported case passes 3/3; the deferred cases are listed in E2E-REPORT with their owner step |
| P5-02 | Revision grid (from spike B): virtual rows, graph cell painter (lanes, merge dots, highlight of the selected branch family), columns from `grid-cells.tsx`, ref labels, markdown subject line, relative dates with a minute ticker, hover card, context menu (`grid-context-menu.ts`), keyboard navigation, long history paging, viewport limit | `browse/revision-grid/{revision-grid,graph-cell,grid-cells,ref-labels,markdown-line,commit-hover-card,grid-context-menu,minute-ticker,graph-stability,use-minute-clock}.tsx/ts`, `browse/viewport-limit.ts` | `features/domain/revisions/src/ui/` | E2E `revision-grid` 33, `graph-highlight` 6, `long-history` 5 = **44**; unit `markdown-line` 6, `minute-ticker` 4, `viewport-limit` 4 = **14**; `graph-cell-props-cache` 9 = not ported (React memo, README §6 candidate) | `cargo xtask e2e --suite revision_grid --suite graph_highlight --suite long_history --repeat 3` → pass; `long_history` first rows < 300 ms (P0-03 repo) |
| P5-03 | Left panel: repo objects tree (local branches with ahead/behind, remotes, tags, stashes, submodules, worktrees), filter, context menus per node kind, double-click actions, keyboard | `browse/left-panel/repo-objects-tree.tsx` (683 lines) | `features/domain/refs/src/ui/` | E2E `left-panel` **36** | `cargo xtask e2e --suite left_panel --repeat 3` → pass |
| P5-04 | Lower pane: commit info (header, parents, children, refs, links, avatar, message as markdown), Diff tab (file status list + diff viewer from spike C: unified/split, word highlight, context lines, whitespace options), File tree tab (tree + file viewer, blame entry point), file status list (status names and icons, multi-select, context menu), file viewer split | `browse/{commit-info/commit-info,diff/diff-tab,diff/file-viewer,diff/text-viewer,file-tree/file-tree-tab,file-status/file-status-list,file-status/status-name,selected-file}.tsx/ts` | `features/domain/files/src/ui/` | E2E `lower-pane` **29**; unit `file-viewer-split` **8** | `cargo xtask e2e --suite lower_pane --repeat 3` → pass; 5 MB diff opens < 200 ms |
| P5-05 | Refresh: status badge and grid update after an outside change (watcher), focus refresh (`focus-check.ts`), fetch + focus behaviour, head jump on checkout with its guard (`head-jump-guard.ts`), artificial working-dir/index rows | `browse/{focus-check,head-jump-guard}.ts`; `apps/desktop/src/main/repo-watcher.ts` (already a feature in P3-03) | `features/domain/{status,revisions}/src/ui/` | E2E `auto-refresh` 1, `refresh-fetch-and-focus` 2, `head-jump-on-checkout` 3 = **6**; unit `focus-check` 2, `head-jump-guard` 7 = **9** | `cargo xtask e2e --suite auto_refresh --suite refresh_fetch_and_focus --suite head_jump_on_checkout --repeat 3` → pass |
| P5-06 | Dashboard: recent + favourite repos with categories, open/clone/init entry points, open parent folder, pick repositories (scan) dialog, session restore on start; `RecentReposSettingsDialog` is in P7-08 | `dashboard.tsx` (537 lines), `dialogs/pick-repositories-dialog.tsx`, `pick-repositories.view-logic.ts`, `OpenDirectoryDialog` | `features/domain/workspace/src/ui/`, `features/core/recent/src/ui/` | E2E `dashboard` 10, `open-parent-folder` 5, `session-restore` 3, `settings-dashboard` (dashboard cases, split by case in E2E-REPORT); unit `pick-repositories-view-logic` **10** | `cargo xtask e2e --suite dashboard --suite open_parent_folder --suite session_restore --repeat 3` → pass; the dashboard cases of `settings_dashboard` pass |

## Phase done result

- [ ] 15 browse-area suites ported, every ported case green 3× on `mac-primary`: browse, menu-strip, toolbars,
  revision-grid, graph-highlight, long-history, left-panel, lower-pane, auto-refresh, refresh-fetch-and-focus,
  head-jump-on-checkout, dashboard, open-parent-folder, session-restore, and the dashboard part of
  settings-dashboard.
- [ ] Desktop unit files of these screens ported: 18 + 14 + 8 + 9 + 10 = **59**.
- [ ] Every deferred case is listed in E2E-REPORT with its owner step. No `#[ignore]`.
