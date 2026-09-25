# Status board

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
| M0-01 | ADR: platform skins and the native menu (decisions Q1–Q7) | DOCS | S | any | — | todo |  |  |  |
| M0-02 | Platform service: platform info, appearance and window-state events | DESK + PROTO + UI | M | local-mac | — | todo |  |  |  |
| M0-03 | Command registry: stable command ids for every action | CORE-F + UI | L | any | — | todo |  |  |  |
| M0-04 | Menu spec and model in core (one definition, two renderers) | CORE-F + UI | L | any | M0-03 | todo |  |  |  |
| M0-05 | Per-platform keymaps, glyph formatting, conflict and text-field rules | CORE-F + UI | M | any | M0-03 | todo |  |  |  |

## phase-m1-native-menu

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| M1-01 | Publish `MenuContext` from the renderer to main | UI + PROTO + DESK | M | any | M0-03, M0-04 | todo |  |  |  |
| M1-02 | Native application menu builder (main process) | DESK | L | local-mac | M0-04, M1-01, M1-03 | todo |  |  |  |
| M1-03 | Mac menu content: finalize `MAC_MENU_SPEC` and wording | CORE-F + DOCS | M | any | M0-04 | todo |  |  |  |
| M1-04 | Hide the in-window menu strip on macOS | UI | S | local-mac | M0-02, M1-02 | todo |  |  |  |
| M1-05 | Accelerators: native menu owns the keys on macOS | DESK + UI | M | local-mac | M0-05, M1-02 | todo |  |  |  |
| M1-06 | Dev-only View items, Help search, About panel, app name | DESK | S | local-mac | M1-02 | todo |  |  |  |
| M1-07 | Native menu e2e and checklist | QA | M | local-mac | M1-02, M1-05 | todo |  |  |  |

## phase-m2-window-chrome

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| M2-01 | BrowserWindow options and window state persistence (mac) | DESK | M | local-mac | M0-02 | todo |  |  |  |
| M2-02 | Unified toolbar (title bar) with drag region and safe areas | UI | L | local-mac | M0-02, M1-04, M2-01 | todo |  |  |  |
| M2-03 | Window title, proxy icon and accessibility title | DESK | S | local-mac | M2-02 | todo |  |  |  |
| M2-04 | Sidebar source list (left panel, mac skin) | UI | L | local-mac | M0-02, M2-01 | todo |  |  |  |
| M2-05 | Splits, details-pane segmented control, and lower pane layout | UI | M | local-mac | M2-02, M2-04 | todo |  |  |  |
| M2-06 | Dashboard in the Mac welcome style | UI | M | local-mac | M0-02, M1-04 | todo |  |  |  |

## phase-m3-visual-language

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| M3-01 | System color provider and mac tokens | DESK + DATA + UI | M | local-mac | M0-02 | todo |  |  |  |
| M3-02 | Native appearance: `nativeTheme`, contrast, motion, transparency | DESK + UI | S | local-mac | M0-02, M3-01 | todo |  |  |  |
| M3-03 | Control skins for the mac platform (ui-dom) | UI | L | local-mac | M3-01 | todo |  |  |  |
| M3-04 | Template icon set and platform icon resolution | UI + DATA | L | any | M0-01 | todo |  |  |  |
| M3-05 | Revision grid, graph and diff styling for mac | UI | M | local-mac | M2-05, M3-01, M3-03 | todo |  |  |  |
| M3-06 | Typography and web-view behavior resets | UI | S | local-mac | M0-02 | todo |  |  |  |
| M3-07 | Motion and accessibility media features | UI | S | any | M3-02 | todo |  |  |  |

## phase-m4-native-dialogs

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| M4-01 | Native context menus | DESK + UI | L | local-mac | M0-03, M1-02 | todo |  |  |  |
| M4-02 | Native message sheets for Alert and Confirm | DESK + UI | M | local-mac | — | todo |  |  |  |
| M4-03 | Sheet-style dialogs (ui-dom `Dialog` mac variant) | UI | L | local-mac | M3-01, M3-03, M3-07, M4-02 | todo |  |  |  |
| M4-04 | Popovers for small pickers | UI | M | local-mac | M3-03 | todo |  |  |  |
| M4-05 | Native pickers attached to the window | DESK | S | local-mac | — | todo |  |  |  |
| M4-06 | Drag and drop: open folders, drag files out | DESK + UI | M | local-mac | M0-02 | todo |  |  |  |
| M4-07 | Quick Look | DESK + UI | S | local-mac | M4-01 | todo |  |  |  |

## phase-m5-os-integration

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| M5-01 | App identity: name, icon, About panel, Info.plist | DESK + human | M | local-mac | M1-06 | todo |  |  |  |
| M5-02 | Dock and app lifecycle | DESK | M | local-mac | M0-02 | todo |  |  |  |
| M5-03 | Open Recent, `open-file` / `open-url`, document types | DESK | M | local-mac | M4-06 | todo |  |  |  |
| M5-04 | Window and session restoration | DESK | S | local-mac | M2-01, M2-03 | todo |  |  |  |
| M5-05 | Finder, Terminal and editor actions (mac wording and behavior) | NODE + DESK + UI | M | local-mac | M0-03 | todo |  |  |  |
| M5-06 | Credentials with the macOS Keychain | NODE + CORE-S + QA | M | local-mac | — | todo |  |  |  |
| M5-07 | Notifications for background completions | DESK | S | local-mac | M5-02 | todo |  |  |  |
| M5-08 | Finder integration: Services and Quick Action | DESK + human | M | local-mac | M5-03 | todo |  |  |  |

## phase-m6-packaging-qa

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| M6-01 | electron-builder mac configuration (universal, hardened runtime, DMG) | DESK | M | local-mac | M5-01 | todo |  |  |  |
| M6-02 | Signing and notarization pipeline | INFRA + human | M | human + local-mac | M6-01, decision Q3 | todo |  |  |  |
| M6-03 | Auto-update (electron-updater) | DESK + UI | M | local-mac | M6-01, M6-02 | todo |  |  |  |
| M6-04 | macOS CI | INFRA + QA | M | any | M1-07 | todo |  |  |  |
| M6-05 | Accessibility pass (VoiceOver, keyboard, contrast) | QA | M | local-mac | M3-02, M4-01, M4-03, M5-06 | todo |  |  |  |
| M6-06 | Visual regression harness | QA | M | any | M3-03 | todo |  |  |  |
| M6-07 | Documentation and checklist updates | DOCS | S | any | M1-07, M4-03, M5-* | todo |  |  |  |
| M6-08 | Beta, cross-platform regression and sign-off | QA + human | M | human | M6-02, M6-03, M6-04, M6-05, M6-06, M6-07 | todo |  |  |  |
