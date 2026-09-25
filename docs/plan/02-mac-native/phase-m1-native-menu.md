# Phase M1: Native macOS menu bar and shortcuts

**Goal:** on macOS the menu bar at the top of the screen is the app's menu (structure in
`menu-spec.md`), driven by the M0 model, with correct enabled/checked state, real accelerators and no
in-window menu strip. Windows/Linux keep the strip.

**Gate:**
- macOS e2e `native-menu.test.ts` green (structure, accelerators, enabled states across app states).
- No duplicate menus; every original command reachable (mapping test from `menu-spec.md` §3).
- Manual: menu bar behaves in full screen (auto-hide), with VoiceOver, and while a dialog is open.

**Waves:** **A:** M1-01, M1-03 (parallel) · **B:** M1-02 (needs both) · **C:** M1-04, M1-05, M1-06 · **D:** M1-07.

Depends on M0 (all five cards).

---

### M1-01 · Publish `MenuContext` from the renderer to main
- **Lane:** UI + PROTO + DESK · **Size:** M · **Agent fit:** any
- **Depends on:** M0-03, M0-04 · **Unblocks:** M1-02 · **Parallel-safe with:** M1-03
- **Read first:** `menu-spec.md` §4; `renderer/browse/{browse-window,browse-context,layout-state}.tsx`; `packages/protocol` (request + event conventions); `main/service-map.ts`.
- **Creates / modifies:**
  - `packages/core/src/features/app-menu/context.ts`: `deriveMenuContext(browseState, layoutState, recents, appState)` (pure, unit-tested).
  - `renderer/app/use-menu-context.ts`: computes the context in the browse window **and** the dashboard (no repo), and calls `setMenuContext(ctx)` when it changes (deep-equal check; debounced 50 ms; last write wins).
  - `renderer/services.ts` + `service-map.ts`: `setMenuContext(ctx)`; main stores the latest context.
- **Steps:**
  1. Derive `hasRepo, repoState, isDetached, hasConflicts, selectedCount, hasFileSelected, isBisecting, filter, layout, recent, favorites`.
  2. Send on repo open/close, selection change, repo-state change, filter/layout change, recents change, settings change.
  3. On window close/dashboard, send `hasRepo:false`.
- **Acceptance:**
  - [ ] `deriveMenuContext` table-driven tests for every state in `menu-spec.md` §4.
  - [ ] At most one IPC call per 50 ms burst; no call when the context is unchanged (test with a spy).
- **Verify:** `pnpm --filter @gitext/core test -- menu-context`; e2e reads the stored context through a test-only service method.
- **Out of scope:** building the menu.
- **Notes:** do not send the whole browse state; only the small serializable context (privacy and cost).

### M1-02 · Native application menu builder (main process)
- **Lane:** DESK · **Size:** L · **Agent fit:** local-mac
- **Depends on:** M0-04, M1-01, M1-03 · **Unblocks:** M1-04, M1-05, M1-07 · **Parallel-safe with:** —
- **Read first:** `apps/desktop/src/main/{menu,index}.ts`; Electron `Menu`, `MenuItem`, `role`s, `registerAccelerator`, `sublabel`; `menu-spec.md`.
- **Creates / modifies:**
  - `apps/desktop/src/main/native-menu.ts`: `buildNativeMenu(model, actions): Menu`. Converts `MenuModelNode` → `MenuItemConstructorOptions`: `role` items use the OS labels; others use `label`, `enabled`, `checked` (`type: "checkbox"|"radio"` from the node), `accelerator` (via `toElectronAccelerator`), `submenu`; `click` → `sendCommand({ id, args })`.
  - `menu.ts`: keeps `buildAppMenu` only for non-mac (returns `null`); on mac delegates to `native-menu.ts` with `MAC_MENU_SPEC`.
  - Rebuild on: new `MenuContext` (M1-01), keymap change (`settingsChanged`), recents change, window focus regain. Use `Menu.setApplicationMenu` once per change; avoid rebuilding while a menu is open (queue and apply on the next tick).
  - `menuCommand` event payload extends to `{ command: AppCommandId, args? }` (was hotkey command only); renderer `browse-window.tsx` subscription calls `registry.run`.
- **Steps:**
  1. Implement conversion with exhaustive handling of node kinds; unknown role → error in dev, skipped in prod (tested).
  2. Dynamic submenus (Open Recent, Favorites) come already expanded in the model.
  3. Menu-open safety: rebuilding can flicker or close an open menu; coalesce and skip while `menu-will-show` is active (Electron has no direct event: track via a short debounce and `app.on("browser-window-focus")`).
  4. Send commands to the focused window only; ignore if no window (e.g., all windows closed on mac: File ▸ Open still works and creates a window).
- **Acceptance:**
  - [ ] `Menu.getApplicationMenu()` reflects `menu-spec.md` for: no repo, repo open, rebase in progress, bisecting, two commits selected.
  - [ ] Clicking each item runs the same command as its in-window counterpart (parametrized e2e over the mapping table).
  - [ ] Labels of role items are localized by macOS (not overridden).
- **Verify:** e2e `native-menu.test.ts` (macOS runner): `app.evaluate(({Menu}) => …)` walks and clicks items.
- **Out of scope:** hiding the strip (M1-04); shortcuts beyond what the model already carries (M1-05).
- **Notes:** mac-only file; keep it under 300 lines by leaving mapping logic in core.

### M1-03 · Mac menu content: finalize `MAC_MENU_SPEC` and wording
- **Lane:** CORE-F + DOCS · **Size:** M · **Agent fit:** any
- **Depends on:** M0-04 · **Unblocks:** M1-02 (content) · **Parallel-safe with:** M1-01
- **Read first:** `menu-spec.md` (whole); `../01-master-parity/phase-6-ui-migration-gap-analysis.md`; `../../review/desktop-feature-checklist.md` §3.
- **Creates / modifies:** `packages/core/src/features/app-menu/mac-spec.ts`; tests; `menu-spec.md` (record any change made while implementing).
- **Steps:**
  1. Encode every table of `menu-spec.md` §2 as data; dynamic Open Recent / Favorites; "In Progress" submenu with operation-named labels (`Continue Rebase`).
  2. Write the **mapping test** from §3: every original menu/toolbar/context command id appears in some mac menu or is explicitly listed as toolbar/context-only.
  3. Wording review: macOS style (sentence case, `…` only when a dialog follows; no mnemonics; `Show in Finder`, `Open in Terminal`, `Quit GitExt`).
  4. Plugin menu placeholder (rendered only when plugin items exist).
- **Acceptance:**
  - [ ] Mapping test green; no orphan command ids either way.
  - [ ] No label contains `&` mnemonics or Windows terms (`Exit`, `Explorer`, `bash`), asserted by test.
- **Verify:** `pnpm --filter @gitext/core test -- mac-spec`.
- **Out of scope:** Electron code.
- **Notes:** if the owner changes shortcut decisions (Q4), edit only this card's data and M0-05's keymap.

### M1-04 · Hide the in-window menu strip on macOS
- **Lane:** UI · **Size:** S · **Agent fit:** local-mac
- **Depends on:** M0-02, M1-02 · **Unblocks:** M2-02 · **Parallel-safe with:** M1-05, M1-06
- **Read first:** `renderer/browse/browse-window.tsx`, `renderer/dashboard.tsx`, `packages/ui-dom/src/menu.tsx`.
- **Creates / modifies:** `browse-window.tsx`, `dashboard.tsx`: render `<MenuStrip>` through a helper `renderMenuStrip(platform, interfaceStyle, menus)` that returns `undefined` on native mac; setting `appearance.interfaceStyle` (`native|classic`) added to the settings registry (default `native` on mac, `classic` elsewhere; ignored off-mac); when `classic` on mac, the strip shows **and** the native menu falls back to the minimal system menu (App/Edit/Window roles).
- **Steps:**
  1. Add the setting to `registry.ts` (page Appearance ▸ General) with `enabledBy` none and a "restart required" note if the title bar style changes (M2-01).
  2. Read it in main (menu) and renderer (strip).
  3. Update Playwright helpers: `chooseMenu()` must use the native menu on mac (`app.evaluate` click by path) and the strip elsewhere; existing tests keep working through the helper.
- **Acceptance:**
  - [ ] macOS/native: no in-window strip on browse window or dashboard; the vertical space is reclaimed.
  - [ ] macOS/classic and Windows/Linux: strip present exactly as before.
  - [ ] All 64 e2e tests pass on macOS via the updated helper.
- **Verify:** e2e on macOS and Linux.
- **Out of scope:** toolbar relayout (M2-02).
- **Notes:** e2e helper change is in `apps/desktop/e2e/support/harness.ts` (QA lane; coordinate).

### M1-05 · Accelerators: native menu owns the keys on macOS
- **Lane:** DESK + UI · **Size:** M · **Agent fit:** local-mac
- **Depends on:** M0-05, M1-02 · **Unblocks:** M1-07 · **Parallel-safe with:** M1-04
- **Read first:** `menu-spec.md` §5–§6; `renderer/use-hotkeys.ts`; Electron accelerator docs (`CommandOrControl`, `registerAccelerator`).
- **Creates / modifies:** `native-menu.ts` (accelerators from the effective keymap), `use-hotkeys.ts` (on mac skip commands that have a native accelerator; keep F-keys and non-menu commands), keymap change → menu rebuild.
- **Steps:**
  1. Resolve every menu item's accelerator from the effective keymap (M0-05 formatter); items with no binding show none.
  2. For bindings Electron cannot express, keep them in the renderer only.
  3. Guard against double firing: a key handled by the native menu must not reach the renderer hook (`registerAccelerator` default) and the hook must ignore it if it does.
  4. Text fields: verify ⌘C/⌘V/⌘Z/⌘A still edit text (roles), and that none of our accelerators steal editing keys (test through the reserved-key list).
- **Acceptance:**
  - [ ] Every shortcut in `menu-spec.md` §5 (mac column) triggers its command from grid, sidebar and dashboard focus (e2e presses the real keys).
  - [ ] Rebinding in Settings → Hotkeys changes the menu accelerator without restart.
  - [ ] No double execution (spy counts one call per key press).
- **Verify:** e2e `hotkeys.test.ts` (mac variant using `page.keyboard.press("Meta+…")`).
- **Out of scope:** new shortcut proposals.
- **Notes:** Playwright's keyboard events do not trigger native menu accelerators; use `menuItem.click()` in the native-menu test and unit-test accelerator strings; keep one manual checklist row for real key presses.

### M1-06 · Dev-only View items, Help search, About panel, app name
- **Lane:** DESK · **Size:** S · **Agent fit:** local-mac
- **Depends on:** M1-02 · **Unblocks:** M5-01 · **Parallel-safe with:** M1-04
- **Read first:** `main/index.ts`; Electron `app.setName`, `app.setAboutPanelOptions`, menu role `help`.
- **Creates / modifies:** `native-menu.ts` (Reload/Toggle DevTools only when `!app.isPackaged`), `main/index.ts` (`app.setName("GitExt")` before ready; about panel: name, version, copyright, website, credits from `NOTICE`), Help menu `role: "help"` search field.
- **Acceptance:**
  - [ ] Packaged build has no Reload/DevTools menu items (test builds the packaged app dir and inspects the menu).
  - [ ] Menu bar app name, About, Dock tooltip read "GitExt" in dev and packaged.
  - [ ] Help search finds menu items by typing.
- **Verify:** e2e + manual.
- **Out of scope:** icon (M5-01).

### M1-07 · Native menu e2e and checklist
- **Lane:** QA · **Size:** M · **Agent fit:** local-mac
- **Depends on:** M1-02, M1-05 · **Unblocks:** M6-04 · **Parallel-safe with:** —
- **Read first:** `apps/desktop/e2e/support/harness.ts`; `../../review/desktop-feature-checklist.md`.
- **Creates / modifies:** `apps/desktop/e2e/native-menu.test.ts` (skips on non-mac), harness helpers (`nativeMenu(app)` → tree; `clickNativeMenu(app, ["Branch","New Branch…"])`), checklist §3 gains a macOS block.
- **Steps:**
  1. Structure test: top-level titles and order equal `menu-spec.md` §1; every item's label/accelerator equals the spec.
  2. State tests: no repo (repo menus disabled), repo (enabled), merge conflict (Continue disabled until resolved), rebase (Skip/Abort enabled), bisect (bisect items), two selected (Go to Merge Base + Compare enabled), recents present.
  3. Click tests: File ▸ Open Recent opens a repo; Branch ▸ New Branch… opens the dialog; Repository ▸ Refresh runs; each in-progress command hits git.
  4. Regression: Windows/Linux `chooseMenu` path untouched.
- **Acceptance:**
  - [ ] Test green on macOS CI (M6-04) and locally; skipped elsewhere with a clear message.
  - [ ] Checklist updated.
- **Verify:** `npx vitest run --config vitest.e2e.config.ts e2e/native-menu.test.ts` on macOS.
- **Out of scope:** visual checks of the real menu bar (manual).
