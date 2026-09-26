# Status board (mac-native plan)

**2026-09-26:** the design refresh ([`docs/design/mac-refresh`](../../design/mac-refresh/COVERAGE.md)) is built on top of it; what changed is in [`IMPLEMENTATION.md`](IMPLEMENTATION.md) ("Design refresh").

**2026-09-25:** implemented in a single pass. Deviations from the cards, what each test verifies, and what still needs a human are in [`IMPLEMENTATION.md`](IMPLEMENTATION.md).

One row per task card. Change **only your row** (AGENT_PROTOCOL §6). Status values: `todo`, `in-progress`, `blocked`, `in-review`, `done`, `dropped`.

Regenerate after adding/editing cards: `python3 docs/plan/01-master-parity/tools/gen_status.py [plan-folder]` (keeps Status/Owner/PR/Notes).

| Phase | Tasks |
|---|---|
| 0 | 5 |
| 1 | 7 |
| 2 | 6 |
| 3 | 7 |
| 4 | 7 |
| 5 | 8 |
| 6 | 8 |
| **Total** | **48** |

## phase-m0-foundations

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| M0-01 | ADR: platform skins and the native menu (decisions Q1–Q7) | DOCS | S | any | — | done |  |  | docs/adr/0017 |
| M0-02 | Platform service: platform info, appearance and window-state events | DESK + PROTO + UI | M | local-mac | — | done |  |  | platform-service.ts, platform.ts, e2e platform attrs (native-ui) |
| M0-03 | Command registry: stable command ids for every action | CORE-F + UI | L | any | — | done |  |  | scope revised: menus/hotkeys/native menu go through the registry; toolbars and context menus keep closures (see IMPLEMENTATION.md) |
| M0-04 | Menu spec and model in core (one definition, two renderers) | CORE-F + UI | L | any | M0-03 | done |  |  | core features/app-menu; classic strip renders from the model; mapping test |
| M0-05 | Per-platform keymaps, glyph formatting, conflict and text-field rules | CORE-F + UI | M | any | M0-03 | done |  |  | per-platform keymaps, glyphs, reserved keys, text-field rule; e2e hotkeys |

## phase-m1-native-menu

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| M1-01 | Publish `MenuContext` from the renderer to main | UI + PROTO + DESK | M | any | M0-03, M0-04 | done |  |  | menu-context-store.ts, deriveMenuContext |
| M1-02 | Native application menu builder (main process) | DESK | L | local-mac | M0-04, M1-01, M1-03 | done |  |  | native-menu.ts, menu-controller.ts |
| M1-03 | Mac menu content: finalize `MAC_MENU_SPEC` and wording | CORE-F + DOCS | M | any | M0-04 | done |  |  | mac-spec.ts + mapping test |
| M1-04 | Hide the in-window menu strip on macOS | UI | S | local-mac | M0-02, M1-02 | done |  |  | strip hidden on native; interfaceStyle setting; e2e interface-style |
| M1-05 | Accelerators: native menu owns the keys on macOS | DESK + UI | M | local-mac | M0-05, M1-02 | done |  |  | accelerators from keymap; renderer skips keys the native menu owns |
| M1-06 | Dev-only View items, Help search, About panel, app name | DESK | S | local-mac | M1-02 | done |  |  | dev items only in dev, About panel, app name; verified on the packaged app |
| M1-07 | Native menu e2e and checklist | QA | M | local-mac | M1-02, M1-05 | done |  |  | e2e native-menu (14 tests) |

## phase-m2-window-chrome

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| M2-01 | BrowserWindow options and window state persistence (mac) | DESK | M | local-mac | M0-02 | done |  |  | window-chrome.ts, window-state.ts; e2e session-restore |
| M2-02 | Unified toolbar (title bar) with drag region and safe areas | UI | L | local-mac | M0-02, M1-04, M2-01 | done |  |  | unified toolbar CSS + mac toolbar layout; drag regions asserted by computed style |
| M2-03 | Window title, proxy icon and accessibility title | DESK | S | local-mac | M2-02 | done |  |  | title, represented file, edited dot |
| M2-04 | Sidebar source list (left panel, mac skin) | UI | L | local-mac | M0-02, M2-01 | done |  |  | sidebar CSS (vibrancy needs a manual look) |
| M2-05 | Splits, details-pane segmented control, and lower pane layout | UI | M | local-mac | M2-02, M2-04 | done |  |  | segmented tabs and hairline splits as CSS; no separate SegmentedControl component |
| M2-06 | Dashboard in the Mac welcome style | UI | M | local-mac | M0-02, M1-04 | done |  |  | welcome layout CSS |

## phase-m3-visual-language

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| M3-01 | System color provider and mac tokens | DESK + DATA + UI | M | local-mac | M0-02 | done |  |  | system-colors.ts, skins/mac.css, system-colors-probe.md |
| M3-02 | Native appearance: `nativeTheme`, contrast, motion, transparency | DESK + UI | S | local-mac | M0-02, M3-01 | done |  |  | nativeTheme.themeSource; semantic colors only when following the system |
| M3-03 | Control skins for the mac platform (ui-dom) | UI | L | local-mac | M3-01 | done |  |  | skins/mac.css; visual baselines |
| M3-04 | Template icon set and platform icon resolution | UI + DATA | L | any | M0-01 | done |  |  | gen-mac-icons.mjs (130 icons), coverage test |
| M3-05 | Revision grid, graph and diff styling for mac | UI | M | local-mac | M2-05, M3-01, M3-03 | done |  |  | mac-tuned git colors; row metrics unchanged |
| M3-06 | Typography and web-view behavior resets | UI | S | local-mac | M0-02 | done |  |  | spellcheck/autocorrect, overscroll, zoom limits |
| M3-07 | Motion and accessibility media features | UI | S | any | M3-02 | done |  |  | sheet motion + reduced motion; sidebar width transition not implemented |

## phase-m4-native-dialogs

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| M4-01 | Native context menus | DESK + UI | L | local-mac | M0-03, M1-02 | done |  |  | native context menus + toolbar drop-downs; e2e native-ui |
| M4-02 | Native message sheets for Alert and Confirm | DESK + UI | M | local-mac | — | done |  |  | message sheets; e2e native-ui |
| M4-03 | Sheet-style dialogs (ui-dom `Dialog` mac variant) | UI | L | local-mac | M3-01, M3-03, M3-07, M4-02 | done |  |  | sheet/panel presentation, ⌘. cancel; settings list styled in CSS |
| M4-04 | Popovers for small pickers | UI | M | local-mac | M3-03 | done |  |  | Popover component + branch popover |
| M4-05 | Native pickers attached to the window | DESK | S | local-mac | — | done |  |  | sheet pickers, createDirectory, ~/Developer |
| M4-06 | Drag and drop: open folders, drag files out | DESK + UI | M | local-mac | M0-02 | done |  |  | drop to open, drag file out |
| M4-07 | Quick Look | DESK + UI | S | local-mac | M4-01 | done |  |  | Space and menu item |

## phase-m5-os-integration

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| M5-01 | App identity: name, icon, About panel, Info.plist | DESK + human | M | local-mac | M1-06 | done |  |  | icon.icns, About panel, Info.plist; universal build not run locally |
| M5-02 | Dock and app lifecycle | DESK | M | local-mac | M0-02 | done |  |  | Dock menu, badge, bounce, quit guard |
| M5-03 | Open Recent, `open-file` / `open-url`, document types | DESK | M | local-mac | M4-06 | done |  |  | open-file, gitext://, recent documents, document types |
| M5-04 | Window and session restoration | DESK | S | local-mac | M2-01, M2-03 | done |  |  | startWithRecent + window state |
| M5-05 | Finder, Terminal and editor actions (mac wording and behavior) | NODE + DESK + UI | M | local-mac | M0-03 | done |  |  | terminal app setting, Show in Finder |
| M5-06 | Credentials with the macOS Keychain | NODE + CORE-S + QA | M | local-mac | — | done |  |  | helper protocol e2e; safeStorage no longer touched unless something was saved |
| M5-07 | Notifications for background completions | DESK | S | local-mac | M5-02 | done |  |  | notification rules unit-tested; real notification is a manual check |
| M5-08 | Finder integration: Services and Quick Action | DESK + human | M | local-mac | M5-03 | done |  |  | revised: NSServices cannot work in Electron; Open With + URL + documented Quick Action |

## phase-m6-packaging-qa

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| M6-01 | electron-builder mac configuration (universal, hardened runtime, DMG) | DESK | M | local-mac | M5-01 | done |  |  | dist:mac:dir verified (arm64); universal build not run locally |
| M6-02 | Signing and notarization pipeline | INFRA + human | M | human + local-mac | M6-01, decision Q3 | blocked |  |  | workflow + guide written; needs Apple credentials (Q3), never run |
| M6-03 | Auto-update (electron-updater) | DESK + UI | M | local-mac | M6-01, M6-02 | done |  |  | electron-updater against a feed; packaged e2e finds an update |
| M6-04 | macOS CI | INFRA + QA | M | any | M1-07 | in-review |  |  | ci.yml written, not yet run on GitHub |
| M6-05 | Accessibility pass (VoiceOver, keyboard, contrast) | QA | M | local-mac | M3-02, M4-01, M4-03, M5-06 | in-review |  |  | script written, tool-strip names fixed; manual VoiceOver pass pending |
| M6-06 | Visual regression harness | QA | M | any | M3-03 | done |  |  | test:visual with pixelmatch baselines |
| M6-07 | Documentation and checklist updates | DOCS | S | any | M1-07, M4-03, M5-* | done |  |  | checklist §28, ADR 0017, architect note, READMEs |
| M6-08 | Beta, cross-platform regression and sign-off | QA + human | M | human | M6-02, M6-03, M6-04, M6-05, M6-06, M6-07 | blocked |  |  | human beta on macOS 12-15, Intel + Apple Silicon |
