# Phase M2: Window chrome and layout (unified toolbar, sidebar, splits, dashboard)

**Goal:** the window looks like a Mac window: traffic lights in a unified toolbar, a translucent
sidebar source list, segmented control for the details pane, thin splitters, full-screen handling,
remembered window state, and a Dashboard in the Mac welcome-window style.

**Gate:**
- Manual + screenshot baselines on macOS 12–15: traffic lights aligned, drag region works, every toolbar control clickable, full-screen and inactive states correct, window state restored after restart.
- Windows/Linux layout unchanged (existing e2e + screenshots).

**Waves:** **A:** M2-01 · **B:** M2-02, M2-04, M2-06 · **C:** M2-03, M2-05.

Depends on M0-02 (platform attributes) and M1-04 (no in-window menu strip). Visual tokens come from
M3-01; until it lands use fallback values.

---

### M2-01 · BrowserWindow options and window state persistence (mac)
- **Lane:** DESK · **Size:** M · **Agent fit:** local-mac
- **Depends on:** M0-02 · **Unblocks:** M2-02 · **Parallel-safe with:** M2-04
- **Read first:** `apps/desktop/src/main/index.ts`; Electron `BrowserWindow` (`titleBarStyle`, `trafficLightPosition`, `vibrancy`, `visualEffectState`, `backgroundColor`, `show`, `fullscreenable`), `screen`.
- **Creates / modifies:**
  - `main/window-options.ts`: `getWindowOptions(platform, interfaceStyle, savedState)` (pure, unit-tested): mac/native → `titleBarStyle: "hiddenInset"`, `trafficLightPosition: {x:16,y:18}`, `vibrancy: "sidebar"`, `visualEffectState: "followWindow"`, `backgroundColor: "#00000000"`, `minWidth: 900`, `minHeight: 560`, `show: false`, `titleBarOverlay` off; classic/other → today's options.
  - `main/window-state.ts`: load/save `{ x, y, width, height, isMaximized, isFullScreen }` in `userData`, validate against `screen.getAllDisplays()` (off-screen guard), debounced save on `resize/move/close`.
  - Show the window on `ready-to-show` (avoids the white flash).
- **Steps:**
  1. Options builder + tests for the option matrix (mac native, mac classic, windows, linux).
  2. State persistence with display-change safety (external monitor unplugged).
  3. Full-screen restore: enter full screen after show if saved.
  4. Interface-style change needs a restart; show a restart prompt in Settings (sheet, M4-02 when available).
- **Acceptance:**
  - [ ] Traffic lights appear inside the toolbar area; no native title bar text.
  - [ ] Position/size/full-screen restored after restart; a saved position on a missing display falls back to the primary display.
  - [ ] No white flash on dark mode start.
- **Verify:** unit tests for the builders; e2e reads `BrowserWindow.getBounds()` across two launches with the same `--user-data-dir`.
- **Out of scope:** toolbar content (M2-02).
- **Notes:** vibrancy needs the renderer background transparent only over the sidebar; everything else opaque (M2-04).

### M2-02 · Unified toolbar (title bar) with drag region and safe areas
- **Lane:** UI · **Size:** L · **Agent fit:** local-mac
- **Depends on:** M0-02, M1-04, M2-01 · **Unblocks:** M2-03, M2-05 · **Parallel-safe with:** M2-04
- **Read first:** `design-language.md` §1–§2; `renderer/browse/toolbars.tsx`, `packages/ui-dom/src/tool-strip.tsx`, `renderer/styles.css` (toolbar rules).
- **Creates / modifies:**
  - `packages/ui-dom/src/toolbar.tsx`: `Toolbar` with `leading | center | trailing` zones; `ToolStripMacVariant` (icon-only, tooltips, split buttons with popup, badges).
  - `renderer/browse/toolbars.tsx`: on mac renders the unified layout (design-language §2); classic keeps today's rows.
  - CSS: 52-px row, `-webkit-app-region: drag` on the row, `no-drag` on every interactive child (and on the popups), `padding-left: 78px` for traffic lights via `--safe-area-leading` set to 0 in full screen (`[data-window-state=full-screen]`).
  - Repository and branch popup buttons (name ▾) with the existing menus (recents, Open…, Close; branches, New…, Checkout…).
  - Second row: filter bar (branches mode, text filter, path, advanced) as today's filter toolbar but slimmer.
- **Steps:**
  1. Build `Toolbar` + tests for each state (empty, narrow with overflow `»`, full screen, inactive).
  2. Map every current toolbar item (design-language §2 table); nothing removed.
  3. Double-click on an empty toolbar area zooms the window (native behavior of the drag region; verify).
  4. Keyboard: toolbar is a roving-tabindex toolbar; ⌥⌘F focuses the filter field (`list.focusFilter`).
- **Acceptance:**
  - [ ] Every control of the previous toolbars exists and works (e2e drives them via testids).
  - [ ] Dragging the window by the empty toolbar works; clicking any control does not start a drag.
  - [ ] Full screen removes the 78-px inset (screenshot compare).
- **Verify:** unit/component tests; e2e `toolbar.test.ts`; manual drag/full-screen.
- **Out of scope:** icons and colors (M3).
- **Notes:** hot files: `toolbars.tsx`, `tool-strip.tsx`.

### M2-03 · Window title, proxy icon and accessibility title
- **Lane:** DESK · **Size:** S · **Agent fit:** local-mac
- **Depends on:** M2-02 · **Unblocks:** M5-04 · **Parallel-safe with:** M2-05
- **Read first:** Electron `setRepresentedFilename`, `setDocumentEdited`, `setTitle`.
- **Creates / modifies:** `main/window-title.ts` and a `windowTitleChanged` request from the renderer with `{ repoName, branch, path, hasChanges }`.
- **Steps:**
  1. `win.setTitle("repo — branch")`: not drawn with `hiddenInset`, but used by the Window menu, Mission Control, Exposé and VoiceOver.
  2. `win.setRepresentedFilename(repoPath)`: lets the OS associate the window with the folder (Window menu, Spotlight/Recents integration); cleared on the Dashboard.
  3. `win.setDocumentEdited(hasChanges)`: shows the "edited" dot in the close button while the working tree has changes.
- **Acceptance:**
  - [ ] Window menu lists "repo — branch"; the close button shows the edited dot while the working tree has changes.
  - [ ] Dashboard: title "GitExt", no represented file.
- **Verify:** e2e reads `win.getTitle()`; manual for the dot.
- **Out of scope:** multiple windows.

### M2-04 · Sidebar source list (left panel, mac skin)
- **Lane:** UI · **Size:** L · **Agent fit:** local-mac
- **Depends on:** M0-02, M2-01 · **Unblocks:** M2-05 · **Parallel-safe with:** M2-02
- **Read first:** `design-language.md` §1, §3, §5; `renderer/browse/left-panel/repo-objects-tree.tsx`; `packages/ui-dom/src/tree-view.tsx`.
- **Creates / modifies:** `TreeView` mac variant (`variant="sidebar"`) in ui-dom: section headers (Branches, Remotes, Worktrees, Tags, Submodules, Stashes) as small-caps gray group labels with hover disclosure, 24-px rows, 16-px template icons, selection color per window state, no lines/twisty boxes (disclosure chevrons), search field styled as a sidebar filter at the bottom or top; `repo-objects-tree.tsx` chooses the variant by platform; the six filter buttons row becomes a segmented "scope" control or is folded into the search field menu.
- **Steps:**
  1. Variant with tests for expanded/collapsed/selected/inactive/loading/empty.
  2. Vibrancy: sidebar container background transparent, everything else opaque; `prefers-reduced-transparency` → solid `--c-window`.
  3. Keep drag & drop and context menus (M4-01 makes them native).
  4. Sidebar toggle ⌥⌘S animates width (M3-07).
- **Acceptance:**
  - [ ] All node kinds and actions from the checklist §5 work unchanged.
  - [ ] Inactive window shows gray selection; reduced transparency shows solid background.
  - [ ] Classic/Windows unchanged.
- **Verify:** component tests; `browse.test.ts` left-panel cases; screenshots.
- **Out of scope:** new sidebar features.

### M2-05 · Splits, details-pane segmented control, and lower pane layout
- **Lane:** UI · **Size:** M · **Agent fit:** local-mac
- **Depends on:** M2-02, M2-04 · **Unblocks:** M3-05 · **Parallel-safe with:** M2-03
- **Read first:** `packages/ui-dom/src/{split-container,tab-control}.tsx`; `renderer/browse/browse-window.tsx`.
- **Creates / modifies:** `SegmentedControl` (ui-dom, `role=tablist`, arrows/Home/End, disabled items) and a `TabControl` mac variant that renders segmented tabs; `SplitContainer` mac skin (1-px divider, 9-px hit area, `col-resize`/`row-resize`); details pane header shows the segmented control (Commit · Diff · File tree) with the commit info position menu in View.
- **Steps:** implement, replace in browse window and in dialogs with tabs (Push, Pull, Stash, Remotes, Settings pages that use tabs) on mac; keep API compatible.
- **Acceptance:**
  - [ ] Keyboard and pointer behavior identical to the classic tabs (component tests).
  - [ ] Splitter positions still persist (`layout.*` keys).
- **Verify:** component tests; e2e `browse.test.ts`.
- **Out of scope:** settings dialog sidebar layout (M4-03).

### M2-06 · Dashboard in the Mac welcome style
- **Lane:** UI · **Size:** M · **Agent fit:** local-mac
- **Depends on:** M0-02, M1-04 · **Unblocks:** — · **Parallel-safe with:** M2-02
- **Read first:** `renderer/dashboard.tsx`; `design-language.md` §1, §4; checklist §20.
- **Creates / modifies:** dashboard mac layout: left column app icon + name + version + primary actions (New Repository…, Open…, Clone…) as large buttons; right column recent repositories as a source-list-style list (name, path, branch, pinned/category sections); drag a folder onto it to open (M4-06); no in-window menu strip; keep search, context menu, categories, pin, clear.
- **Acceptance:**
  - [ ] Every dashboard behavior in checklist §20 still works.
  - [ ] Empty state (no recents) shows the three actions and helper text.
- **Verify:** `settings-dashboard.test.ts` dashboard cases green; screenshot baseline.
- **Out of scope:** new dashboard features.
