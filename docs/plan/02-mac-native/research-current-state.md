# Research: how the desktop app behaves on macOS today

Study of the code at commit `8f1612a` (2026-09-25). Nothing was changed. Native chrome could not be
screen-captured in the study environment (no screen-recording permission), so findings come from the
code plus renderer screenshots. Each finding has a **source** so it can be re-checked, and the card
that fixes it.

## 1. Menus

| # | Finding | Source | Fixed by |
|---|---|---|---|
| F1 | On macOS the user sees **two menu bars**: the native one (App, File, Edit, View, Window) and the in-window strip (`Start Dashboard Repository Commands Navigate View Tools Help`) | `apps/desktop/src/main/menu.ts`, `browse/menus.ts`, `browse-window.tsx:189` (`<MenuStrip>`), `dashboard.tsx:131` | M1-02, M1-04 |
| F2 | The native menu has almost no app commands: only File → *Open Repository…* (`CmdOrCtrl+Shift+O`) plus Edit/View/Window roles | `menu.ts` | M1-02, M1-03 |
| F3 | The native **View** menu ships *Reload* and *Toggle DevTools* in production builds | `menu.ts` (roles `reload`, `toggleDevTools`) | M1-06 |
| F4 | `CmdOrCtrl+Shift+O` on the native File menu **collides** with the File Explorer hotkey (`mod+Shift+O`); the native accelerator wins | `menu.ts`, `features/hotkeys/keymap.ts:44` | M0-05, M1-05 |
| F5 | Menu shortcut labels are hard-coded Windows text: `Ctrl+O`, `Ctrl+Q`, `Ctrl+Space`, `Ctrl+Down`, `Ctrl+.`, `F5`, `F12`; not derived from the keymap and not shown as ⌘⇧… glyphs (only the Hotkeys settings page formats ⌘/⌥) | `browse/menus.ts` (13 `shortcut:` strings), `settings/custom-pages.tsx:296,417` | M0-05, M1-05 |
| F6 | Menu label says `Ctrl+Space` for Commit but the keymap binds `mod+Enter`: label and behavior disagree on every platform. `Ctrl+Space` is also the macOS input-source shortcut | `menus.ts` vs `keymap.ts:46` | M0-05 |
| F7 | Windows wording and structure: *Exit*, *File Explorer*, *Git bash*, *Start*, *Tools*, Settings under Tools, mnemonics (`&Commit`) that have no meaning on Mac | `menus.ts` | M1-03 |
| F8 | Preferences are not in the app menu; the keymap already binds `mod+,` for Settings but no menu shows it | `keymap.ts:48` | M1-03 |
| F9 | The native menu is built once at startup and has no enabled/checked state, so nothing reflects "no repository", "rebase in progress", "2 commits selected" | `menu.ts` | M1-01, M1-02 |
| F10 | `sendCommand`/`menuCommand` exists (used for CLI verbs) but the native menu never uses it | `menu.ts:8`, `index.ts:81,131`, `browse-window.tsx:178` | M1-02 |

## 2. Keyboard

| # | Finding | Source | Fixed by |
|---|---|---|---|
| F11 | Hotkeys with a modifier **fire while typing in text fields**: the guard only ignores plain characters, so ⌘↓ (text-end) in the commit message box triggers *Pull*, ⌘↑ triggers *Push* | `use-hotkeys.ts` (`hasModifier` bypasses `isTypingTarget`), `keymap.ts:36-37` | M0-05 |
| F12 | Default keymap has **scope collisions**: `mod+Shift+C` = Go to current revision (Browse) and Cherry pick (RevisionGrid); `mod+Shift+O` = File Explorer (Browse) and Checkout revision (RevisionGrid) | `keymap.ts:40,44,49,51` | M0-05 |
| F13 | One keymap for all platforms; mac conventions differ (refresh ⌘R, close ⌘W, Go to ⇧⌘G, sidebar ⌥⌘S, `⌘.` means Cancel) | `keymap.ts` | M0-05 |
| F14 | Dialogs: Escape closes, Enter submits; mac also expects ⌘. to cancel, ⌘⏎ for "default-with-multiline", and the default button styled with the accent color | `packages/ui-dom/src/dialog.tsx` | M4-03 |

## 3. Window

| # | Finding | Source | Fixed by |
|---|---|---|---|
| F15 | `BrowserWindow` uses the default frame: no `titleBarStyle`, no traffic-light placement, no unified toolbar, no `vibrancy`, no `backgroundColor`, no `show:false` until ready (white flash on dark) | `main/index.ts:36-45` | M2-01 |
| F16 | No window state restoration (size, position, full-screen) and no proxy icon / represented file | `main/index.ts` | M2-01, M2-03, M5-04 |
| F17 | Toolbars are 28-px Windows strips under the menu strip; they are not part of the title bar | `styles.css`, `ui-dom/styles.css` `.ui-toolstrip` | M2-02 |
| F18 | Left panel is a Windows-style tree with colored icons, not a source list | `left-panel/repo-objects-tree.tsx` | M2-04 |
| F19 | No handling of full-screen (traffic lights disappear; padding must go) or of inactive-window styling | (absent) | M0-02, M2-02 |
| F20 | Closing the last window keeps the app alive on Mac and `activate` recreates it (correct) but the Dock icon has no menu, badge or recent list | `main/index.ts:160-183` | M5-02 |

## 4. Look and feel

| # | Finding | Source | Fixed by |
|---|---|---|---|
| F21 | Fixed palette from `@gitext/tokens` (`#0078d4` accent Windows blue). System accent color, selection colors, `label`/`separator`/`control` colors are not used | `packages/tokens/src/index.ts:68-104` | M3-01, M3-02 |
| F22 | Font stack puts **Segoe UI first** (`-apple-system` is fallback); base size 12 px; mac apps use the system font at 13 px | `renderer/styles.css:9,25` | M3-06 |
| F23 | Theme is applied by injecting CSS variables from a static table; `nativeTheme.themeSource` is not set, so native menus, scrollbars and form controls do not follow the app setting | `renderer/theme.ts` | M3-02 |
| F24 | Controls are Windows-flat: square buttons, group boxes with borders, tab strips, checkbox/radio rows | `packages/ui-dom/src/styles.css` | M3-03 |
| F25 | Icons are the original's colored Windows icons; macOS toolbars/sidebars use monochrome template icons | `renderer/assets`, `renderer/icons.ts` | M3-04 |
| F26 | Some web-view resets exist (`user-select:none` and `cursor:default` on toolbars/grids, `-webkit-font-smoothing: antialiased`); still missing: `overscroll-behavior`, pinch/visual-zoom limits, `-webkit-app-region`, `prefers-reduced-motion/transparency/contrast`, system focus ring color | `renderer/styles.css:25-31,225,390`, `ui-dom/src/styles.css:26,36` | M3-06, M3-07 |

## 4b. Native pieces re-implemented in the DOM

| # | Finding | Source | Fixed by |
|---|---|---|---|
| F27 | Context menus are DOM popups (`MenuPopup`), not native `NSMenu`; no system fonts/animation, no Services, no VoiceOver menu semantics | `ui-dom/src/menu.tsx` | M4-01 |
| F28 | Alert/Confirm/Prompt are in-window modals, not sheets; no "Don't ask again" checkbox mapping | `dialogs/basic-dialogs.tsx`, `app/app-context.tsx` | M4-02 |
| F29 | Dialogs are floating draggable windows with a title bar and ×; on macOS they are sheets attached to the window top, with the primary button rightmost and accent-colored | `ui-dom/src/dialog.tsx` | M4-03 |
| F30 | File pickers are already native (`showOpenDialog`) but not attached to the window as sheets | `main/index.ts:167` | M4-05 |
| F31 | No drag-and-drop of a folder to open, no drag of files out to Finder, no Quick Look | (absent) | M4-06, M4-07 |

## 5. macOS integration

| # | Finding | Source | Fixed by |
|---|---|---|---|
| F32 | No `open-file`/`open-url` handlers (dropping a folder on the Dock icon or "Open With" does nothing); no `CFBundleDocumentTypes`; `gitext://` scheme not registered | `main/index.ts` (grep) | M5-03 |
| F33 | No `app.addRecentDocument`, so File → Open Recent and the Dock menu cannot list repositories; the app keeps its own recents only | (absent) | M5-03 |
| F34 | No Dock menu/badge/bounce, no `Notification` when a long fetch/push finishes in the background | (absent) | M5-02, M5-07 |
| F35 | "Git bash" opens a generic terminal; "File Explorer" wording; no Finder reveal wording, no terminal choice | `menus.ts`, `commands.tsx` | M5-05 |
| F36 | Credentials: askpass prompt works; behavior with Apple's `osxkeychain` helper (store on "Remember", retrieve without prompt, no leak in the command log) is not verified | `credential-prompt-modal.tsx`, `credential-service.ts` | M5-06 |
| F37 | App name in the menu bar/About/Dock in dev shows "Electron"; About panel has no options; `electron-builder.yml` has no icon, no hardened runtime, no notarization | `electron-builder.yml`, `menu.ts` (`role: "about"`) | M5-01, M6-01, M6-02 |
| F38 | No auto-update channel for mac (blocked on signing) | plan P6-22 | M6-03 |

## 6. Accessibility and system settings

| # | Finding | Fixed by |
|---|---|---|
| F39 | No handling of `prefers-reduced-motion`, `prefers-reduced-transparency`, `prefers-contrast` in the app CSS | M3-07, M6-05 |
| F40 | VoiceOver behavior of the custom in-window menu bar/context menus is unverified (a native menu is better) | M4-01, M6-05 |
| F41 | Full Keyboard Access / tabbing through toolbar and sidebar not audited | M6-05 |

## 7. What is already fine (keep)

- Security baseline (context isolation, sandbox, CSP, `openExternal` allow-list).
- `-apple-system` is in the font stack; `--font-mono` already lists `SF Mono`/`Menlo`.
- `mod` in the keymap already means ⌘ on Mac; the hotkey settings page already renders ⌘/⌥.
- `window-all-closed` and `activate` follow Mac conventions; single-instance lock and CLI verbs work.
- Native file/folder open dialog is used.
- Every menu action is already a `BrowseCommands` function, so the command registry (M0-03) is a
  refactor, not a rewrite.

## 8. Reference: current file map (for implementers)

| Concern | Files |
|---|---|
| Native menu | `apps/desktop/src/main/menu.ts`, `main/index.ts` |
| In-window menu data | `apps/desktop/src/renderer/browse/menus.ts`, `dashboard.tsx` |
| Menu rendering | `packages/ui-dom/src/menu.tsx`, `menu-model.ts` |
| Toolbars | `renderer/browse/toolbars.tsx`, `packages/ui-dom/src/tool-strip.tsx` |
| Commands | `renderer/browse/commands.tsx` (`BrowseCommands`) |
| Hotkeys | `packages/core/src/features/hotkeys/*`, `renderer/use-hotkeys.ts`, `settings/custom-pages.tsx` |
| Theme/tokens | `packages/tokens/src/index.ts`, `renderer/theme.ts`, `renderer/styles.css`, `packages/ui-dom/src/styles.css` |
| Dialog shell | `packages/ui-dom/src/dialog.tsx`, `renderer/dialogs/dialog-kit.tsx`, `basic-dialogs.tsx`, `app/app-context.tsx` |
| Window creation | `apps/desktop/src/main/index.ts` |
| Packaging | `apps/desktop/electron-builder.yml`, `build.*.mjs` |
