# Phase M4: Native dialogs, context menus and system interactions

**Goal:** things that are native on a Mac are native: context menus, message sheets, file pickers,
Quick Look, drag and drop; the remaining DOM dialogs behave like sheets.

**Gate:**
- Every confirm/alert in the app is a native sheet on macOS (checklist §1 rule + a source scan test: no `ConfirmDialog` rendering on mac).
- Every context menu in the app is native on macOS (source scan: `useContextMenu` uses the native path).
- Dialog keyboard rules (Esc, ⌘., ⏎, ⌘⏎, button order) verified by component tests and the checklist.

**Waves:** **A:** M4-01, M4-02, M4-05 · **B:** M4-03 · **C:** M4-04, M4-06, M4-07.

Depends on M0-03/M0-04 (command model), M1-02 for main-side patterns, M3-01/03/07 for sheet styling.

---

### M4-01 · Native context menus
- **Lane:** DESK + UI · **Size:** L · **Agent fit:** local-mac
- **Depends on:** M0-03, M1-02 · **Unblocks:** M6-05 · **Parallel-safe with:** M4-02
- **Read first:** `packages/ui-dom/src/menu.tsx` (`useContextMenu`), `menu-model.ts`; call sites: `revision-grid/grid-context-menu.ts`, `left-panel/repo-objects-tree.tsx`, `file-status-list.tsx`, `diff-tab.tsx`, `file-tree-tab.tsx`, `commit-info.tsx`, dashboard, split-button menus; Electron `Menu.popup`.
- **Creates / modifies:**
  - `main/context-menu.ts`: `showContextMenu(descriptors, position)` → `Promise<string | undefined>` (chosen item id); builds a native menu from a serializable tree: `id, label, enabled, checked (checkbox|radio), submenu, separator, sublabel?, accelerator?`; resolves `undefined` on dismiss.
  - `ui-dom`: `useContextMenu` on mac converts `MenuEntry` → descriptors (keeps a map `id → onSelect`), calls the host through a `ContextMenuHost` interface injected by the app (`setContextMenuHost`), and runs the callback for the chosen id. Entries that cannot be represented (custom React content) fall back to the DOM popup (R8), logged in dev.
  - Split-button dropdowns (toolbar Pull/Stash…) use the same path anchored under the button.
  - Icons: optional template images (small PNG/SVG→NativeImage) added later; not required.
- **Steps:**
  1. Descriptor conversion + tests (nesting, separators, disabled, checked, hidden items normalized as in `normalizeMenu`).
  2. Host in main + preload/`services.ts` method `showContextMenu`; keep payload small (no closures).
  3. Migrate every call site (mostly automatic through `useContextMenu`).
  4. Parity table: for each existing menu, verify each item appears and behaves (checklist §5, §6.1, §7).
- **Acceptance:**
  - [ ] All context menus native on mac; unchanged on Windows/Linux.
  - [ ] Right-click, ⌃-click, and two-finger tap all open them; Esc dismisses; item click runs the same command.
  - [ ] Parity table complete; fallback used only where documented.
- **Verify:** unit tests for conversion; e2e on macOS uses `app.evaluate` to intercept `Menu.popup` (test hook) and choose ids; existing right-click tests adapted through a helper.
- **Out of scope:** icons in native menus.
- **Notes:** hot files: `menu.tsx`, `harness.ts` (helper `contextMenuChoose`).

### M4-02 · Native message sheets for Alert and Confirm
- **Lane:** DESK + UI · **Size:** M · **Agent fit:** local-mac
- **Depends on:** — (M0-02 for platform) · **Unblocks:** M2-01 (restart prompt), M4-03 · **Parallel-safe with:** M4-01
- **Read first:** `renderer/app/app-context.tsx` (`dialogs.confirm/alert/prompt`), `dialogs/basic-dialogs.tsx`, all `ui.dialogs.confirm` call sites (grep), Electron `dialog.showMessageBox(win, …)` (`type`, `buttons`, `defaultId`, `cancelId`, `checkboxLabel`).
- **Creates / modifies:** `main/message-sheet.ts` (`showMessageSheet(options) → { response, checkboxChecked }`), `services.ts`, `app-context.tsx` (confirm/alert choose the sheet on mac), option mapping: `danger` → `type: "warning"`, default button = the safe one, destructive button label as given, `cancelId` = Cancel, "Do not ask again" ↔ `checkboxLabel` writing the Confirmations setting through a callback.
- **Steps:**
  1. Options builder (pure, tested): button order for macOS (primary rightmost = last in array on mac), never default on destructive.
  2. Attach to the focused window (`BrowserWindow.fromWebContents(sender)`) so it is a sheet.
  3. Keep `Prompt` (text input) as the in-window sheet from M4-03.
- **Acceptance:**
  - [ ] Confirm/alert show as sheets; Enter chooses the default, Esc/⌘. cancel; VoiceOver reads message and buttons.
  - [ ] Destructive confirmations default to Cancel; "Do not ask again" persists the corresponding confirmation setting.
  - [ ] Windows/Linux unchanged.
- **Verify:** unit tests for the options builder; e2e stubs `dialog.showMessageBox` via `app.evaluate` to answer, asserting the option object; existing tests use a helper `answerConfirm(true|false)` that works for both modes.
- **Out of scope:** in-window sheet styling.

### M4-03 · Sheet-style dialogs (ui-dom `Dialog` mac variant)
- **Lane:** UI · **Size:** L · **Agent fit:** local-mac
- **Depends on:** M3-01, M3-03, M3-07, M4-02 · **Unblocks:** M6-05 · **Parallel-safe with:** M4-04
- **Read first:** `design-language.md` §7; `packages/ui-dom/src/dialog.tsx`, `renderer/dialogs/dialog-kit.tsx`; `Dialog` call sites (all `dialogs/*`), settings dialog.
- **Creates / modifies:**
  - `Dialog` gets `presentation: "sheet" | "panel" | "window"` (default by platform: mac → `sheet` for forms/prompts, `panel` for large tools; others → today's floating dialog). Sheet: attached at the top of the window, slide-down animation, dimmed backdrop, no title bar or ×, title rendered as bold heading, size by content, stacks queue (one sheet at a time; later ones wait).
  - Footer button order and styling: `DialogButtons` mac layout (Cancel left of primary; primary accent-filled and default; destructive style only in confirmation).
  - Keys: Esc and ⌘. cancel; ⏎ default; ⌘⏎ submits multi-line forms.
  - Settings dialog on mac: sidebar list of pages (uses M2-04 sidebar variant) + content; OK/Apply/Cancel footer.
  - Per-dialog presentation table in the card notes (which dialogs are sheets vs panels), default = sheet for anything narrower than 640 px and without a splitter.
- **Steps:**
  1. Implement variant + component tests for: open/close, Esc/⌘./⏎, focus trap and restore, stacking, reduced motion.
  2. Apply the presentation table across dialogs; verify nothing depended on dragging the title bar.
  3. Screenshot baselines for 6 representative dialogs.
- **Acceptance:**
  - [ ] Sheets never overflow the window; long forms scroll inside.
  - [ ] Keyboard rules pass; focus returns to the invoking control.
  - [ ] All e2e dialogs still work (selectors unchanged).
  - [ ] Classic/Windows unchanged.
- **Verify:** `pnpm --filter @gitext/ui-dom test -- dialog`; full e2e.
- **Out of scope:** new dialogs.
- **Notes:** hot file: `dialog.tsx`.

### M4-04 · Popovers for small pickers
- **Lane:** UI · **Size:** M · **Agent fit:** local-mac
- **Depends on:** M3-03 · **Unblocks:** — · **Parallel-safe with:** M4-03
- **Read first:** current branch/commit pickers (`dialogs/pickers.tsx`), toolbar branch popup, commit-info position menu.
- **Creates / modifies:** `Popover` in ui-dom (anchored, arrow, outside-click/Esc dismiss, focus management, flips at edges); use it for the toolbar repository/branch pickers (list with search), filter field options, and column chooser; menus stay menus.
- **Acceptance:**
  - [ ] Popover positions correctly near all window edges; keyboard navigable; dismissal restores focus.
  - [ ] Branch picker popover supports search, keyboard selection, and "New Branch…".
- **Verify:** component tests; e2e toolbar tests.
- **Out of scope:** replacing dialogs that need commit/branch pickers inside forms.

### M4-05 · Native pickers attached to the window
- **Lane:** DESK · **Size:** S · **Agent fit:** local-mac
- **Depends on:** — · **Unblocks:** — · **Parallel-safe with:** M4-01
- **Read first:** `main/index.ts` (`handleOpenRepositoryFromMenu`), `service-map.ts` `pickDirectory`.
- **Creates / modifies:** all `showOpenDialog`/`showSaveDialog` calls pass the focused window (sheet on mac), `properties: ["openDirectory","createDirectory"]` where a directory is created (clone target, archive, format patch), `defaultPath` = last used or `~/Developer` if present, message text for clarity.
- **Acceptance:**
  - [ ] Pickers appear as sheets; canceling returns `undefined` without side effects.
- **Verify:** unit test for path selection helper; manual.

### M4-06 · Drag and drop: open folders, drag files out
- **Lane:** DESK + UI · **Size:** M · **Agent fit:** local-mac
- **Depends on:** M0-02 · **Unblocks:** M5-03 · **Parallel-safe with:** M4-07
- **Read first:** Electron `webContents.startDrag`, `will-navigate` handling; `main/index.ts` (navigation blocking); renderer dashboard/window.
- **Creates / modifies:** window-level drop target: dropping a folder opens it as a repository (or shows "not a git repository" with an Init offer); dropping files onto the commit dialog stages them; dragging a file from a file list starts an OS drag of the working-tree path (`startDrag`) for staged/unstaged files.
- **Steps:** ensure the drop does not navigate the window (prevent default and validate that it is a directory); resolve real paths; ignore multiple items except folders; security: only accept `file://` paths from the OS drop, never URLs.
- **Acceptance:**
  - [ ] Drop of a repo folder on the window/dashboard opens it; non-repo folder gives the init prompt; dropping a URL does nothing.
  - [ ] Dragging a changed file to Finder/Desktop copies the working-tree file.
- **Verify:** e2e with `page.dispatchEvent("drop", dataTransfer)` for the open case; manual for the outbound drag.
- **Out of scope:** Dock-icon drops (M5-03).

### M4-07 · Quick Look
- **Lane:** DESK + UI · **Size:** S · **Agent fit:** local-mac
- **Depends on:** M4-01 (menu wiring) · **Unblocks:** — · **Parallel-safe with:** M4-06
- **Read first:** Electron `BrowserWindow.previewFile(path, displayName)` / `closeFilePreview`.
- **Creates / modifies:** Space on a selected working-tree file in the file lists/tree previews it; for committed files export the blob to a temp path (deleted afterwards) then preview; menu item "Quick Look" in file context menus.
- **Acceptance:**
  - [ ] Space opens the Quick Look panel for text, image, PDF; Space/Esc closes; temp files removed.
  - [ ] Not offered on other platforms.
- **Verify:** manual + unit test for the temp path lifecycle helper.
