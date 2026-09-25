# Plan 2: macOS-native refinement of the desktop app

> Part of the plan set in [`../README.md`](../README.md). Protocol, card format and hot-file rules:
> [`../01-master-parity/AGENT_PROTOCOL.md`](../01-master-parity/AGENT_PROTOCOL.md),
> [`../01-master-parity/README.md`](../01-master-parity/README.md) §5–§6.

## 1. Why

The desktop UI reproduces the original **Windows** Git Extensions layout: an in-window menu strip
(`Start Dashboard Repository Commands Navigate View Tools Help`), Segoe-style controls, colored
Windows icons, in-window DOM context menus and dialogs. It works on macOS, but it does not feel like
a Mac app, and a Mac user notices immediately. The main gaps are listed with evidence in
[`research-current-state.md`](research-current-state.md). In short:

1. **Two menu bars** (a native one with five items and the in-window strip), Windows wording
   (`Exit`, `File Explorer`, `Git bash`), shortcuts shown as `Ctrl+…`, and Settings under Tools.
2. **Window chrome** is the default frame, and the app has no unified title bar, no sidebar, no
   full-screen handling, no proxy icon, no remembered window state.
3. **Look**: fixed Windows palette and Segoe metrics, colored Windows icons, Windows-style tabs and
   group boxes, no system accent color, no vibrancy, no native dark-mode plumbing.
4. **Native pieces are re-implemented in the DOM**: context menus, confirm/alert dialogs, sheets.
5. **Missing macOS integration**: Dock menu and badge, Open Recent, `open-file` (drop a folder on the
   Dock icon), Finder actions, Keychain-backed credentials verification, notifications, About panel,
   signed and notarized universal build with auto-update.

## 2. Goal and non-goals

**Goal.** On macOS, GitExt looks and behaves like a first-class Mac application: everything a Mac
user expects from the menu bar, window, keyboard, dialogs, system appearance and OS integration, with
**all** of the existing features still reachable.

**Non-goals.**

- No feature is removed and no git behavior changes. All git logic stays in `@gitext/core`.
- **Windows and Linux are unchanged**: they keep the classic (original-layout) UI. That code path stays
  covered by the existing e2e suites and must not regress.
- No rewrite in SwiftUI/AppKit. This is still Electron + React; "native" is achieved with Electron's
  native APIs (menus, sheets, vibrancy, `nativeTheme`, `systemPreferences`) plus a mac skin for the DOM UI.
- Not targeting Apple's newest design language (macOS 26 "Liquid Glass") in this plan; Electron 33 does
  not render it. Revisit when the Electron upgrade lands (see risk R6).
- Mac App Store distribution is out of scope (sandbox conflicts with running `git`, SSH and arbitrary paths);
  distribution is a signed, notarized DMG plus auto-update.
- Multi-window and native tabs are out of scope for M-phases (single `RepositorySession` today); tracked as future work (§9).

## 3. Guiding principles

| # | Principle |
|---|---|
| G1 | **One definition, two renderers.** Menus, shortcuts and context menus are described once as data and rendered natively on macOS and as the in-window strip / DOM popups elsewhere. No second copy of any menu. |
| G2 | **Platform skin, not a fork.** The DOM UI gets a `mac` skin selected by `data-platform="mac"` on `<html>` (tokens + CSS + a few component variants in `@gitext/ui-dom`). Behavior stays in shared code. |
| G3 | **Ask the OS, don't hard-code it.** System colors, accent color, dark/light, reduced motion/transparency and full-screen state come from Electron (`systemPreferences.getColor`, `nativeTheme`) and update live. |
| G4 | **Native where it is cheap and correct**: menu bar, context menus, message sheets, file pickers, spell check, scrollbars, `<select>` popups, Quick Look. **Skinned DOM where it is not**: complex dialogs (commit, rebase editor, settings). |
| G5 | **Keep the rules.** `core ← protocol/react ← ui-dom ← apps/desktop`; no inline conditions in JSX; `undefined` not `null`; renderer never imports Electron; main never builds git argv. New pure logic (menu model, keymaps) lives in `@gitext/core` and is unit-tested. |
| G6 | **User can opt out.** Setting **Appearance → Interface style: Native (macOS) / Classic**. Default is Native on macOS. Some parts (title bar, native menu) apply after restart. |
| G7 | **Testable without eyes.** Native menu structure, accelerators and enabled states are asserted through `Menu.getApplicationMenu()` in Playwright; renderer looks are covered by screenshot baselines; native-only chrome goes to a manual macOS checklist. |

## 4. Target architecture

```
                 renderer (React)                                   main (Electron)
 ┌──────────────────────────────────────────────┐        ┌─────────────────────────────────────────┐
 │ commands registry  (AppCommandId → function) │◄──────►│ native menu builder (mac)                │
 │ MenuContext snapshot (repo, op state, layout,│ IPC    │   model → Menu.buildFromTemplate         │
 │   selection, filters, recents)               │───────►│   click → "menuCommand" event            │
 │ MenuStrip (win/linux) reads the same model   │        │ context-menu service (popup → chosen id) │
 │ Dialog/Confirm → sheet or DOM per platform   │        │ message-box sheets, file pickers         │
 │ data-platform="mac" skin, system-color vars  │◄───────│ platform service: colors, accent, dark,  │
 │   data-window-state="full-screen|inactive"   │ events │   full-screen, reduced motion/transp.    │
 └──────────────────────────────────────────────┘        │ Dock, recents, open-file, notifications  │
        ▲                                                 └─────────────────────────────────────────┘
        │ pure, tested
 ┌──────┴─────────────────────────────────────────────────────────────────────────────┐
 │ @gitext/core  features/app-menu  (menu spec, `when` rules, model builder)           │
 │               features/hotkeys   (per-platform keymaps, conflict check, glyphs)     │
 │               domain/app-command (AppCommandId union)                               │
 └─────────────────────────────────────────────────────────────────────────────────────┘
```

Key design points:

- **`AppCommandId`** (core): stable ids for every menu/toolbar/context/hotkey action (`repo.refresh`,
  `branch.checkout`, `remote.pull`, …). Today `menus.ts` binds closures directly; the refactor
  (M0-03) turns entries into `{ command, args }` so they can cross the IPC boundary.
- **Menu spec** (core, M0-04): declarative tree with labels, `command`, accelerator reference (from
  the keymap, so rebinding updates menus), and `when` predicates over a **`MenuContext`** (repo
  open? detached HEAD? operation in progress? selection count? layout/filter flags? recents).
  `buildMenuModel(spec, context, platform)` returns a serializable tree. The Windows/Linux `MenuStrip`
  renders the same model, so behavior stays identical.
- **Native menu** (main, M1-02): converts the model to an Electron `Menu`, rebuilding when the renderer
  publishes a new `MenuContext` (debounced ≤ 1 per 50 ms). Clicks send `menuCommand{ command, args }`
  back to the renderer, which runs the registry function (the mechanism exists today for CLI verbs).
- **System colors** (M3-01/02): main reads `systemPreferences.getColor("label" | "control-background" |
  "separator" | "selected-content-background" | …)` plus `getAccentColor()` and pushes CSS custom
  properties; refreshed on `nativeTheme "updated"` and `accent-color-changed`. Fallback hex values are
  used in tests and on other platforms.
- **Native context menus and sheets** (M4): the same `MenuEntry` descriptors used by DOM popups are
  serialized (ids, labels, enabled/checked, submenus, separators); main pops a native menu and returns
  the chosen id; the renderer maps it back to `onSelect`. Confirm/Alert use `dialog.showMessageBox(win, …)`
  (a real sheet).

## 5. Menu bar at a glance

Full spec, shortcut table and original→mac mapping: [`menu-spec.md`](menu-spec.md).

```
GitExt  File  Edit  View  Repository  Changes  Branch  Remote  History  Window  Help
```

- **GitExt**: About, Check for Updates…, **Settings… ⌘,**, Services, Hide, Quit ⌘Q.
- **File**: Open… ⌘O, Open Recent ▸, Favorites ▸, Create New… ⌘N, Clone…, Close Repository ⌘W.
- **Edit**: system Edit roles, Find in List ⌘F, Filter Commits ⌥⌘F.
- **View**: what to show (branches, columns, panels, commit-info position), zoom, Full Screen ⌃⌘F.
- **Repository / Changes / Branch / Remote / History**: the original `Repository`, `Commands`,
  `Navigate` and `Tools` menus regrouped by task, so the long `Commands` menu is split instead of copied.
- **Window / Help**: system roles, Show Dashboard, Command Log; Help has the system search field.

Every entry of the original menus has a home (mapping table in the spec), and repo-only items are
disabled, not hidden, when no repository is open.

## 6. Phases

| Phase | Goal | Gate (all required) | Cards |
|---|---|---|---|
| [**M0** Foundations](phase-m0-foundations.md) | Platform service, command registry, menu spec + model, per-platform keymaps, ADR | Menu model + keymap unit-tested; Windows/Linux `MenuStrip` renders from the model with zero visual change; existing e2e green | 5 |
| [**M1** Native menu & keyboard](phase-m1-native-menu.md) | Native macOS menu bar driven by the model; in-window strip hidden on Mac; mac shortcuts | Native-menu e2e (structure, accelerators, enabled states) green on macOS; no duplicate menus; every original command reachable | 7 |
| [**M2** Window & layout](phase-m2-window-chrome.md) | Unified title bar/toolbar, sidebar source list, mac tabs/splits, Dashboard | Traffic lights aligned, drag region works, full-screen correct, window state restored (manual + screenshot) | 6 |
| [**M3** Visual language](phase-m3-visual-language.md) | System colors, typography, control skins, icon set, grid/graph/diff styling, motion | Screenshot baselines in light and dark for the main screens; live accent/dark switch works | 7 |
| [**M4** Native dialogs & menus](phase-m4-native-dialogs.md) | Native context menus, message sheets, sheet-style dialogs, pickers, drag-drop, Quick Look | Every confirm/alert is a sheet; context menus native; dialog keyboard rules verified | 7 |
| [**M5** macOS integration](phase-m5-os-integration.md) | App identity, Dock, Open Recent/open-file, proxy icon, Finder/Terminal, Keychain, notifications, Services | Manual macOS pass of every item; credentials e2e with `osxkeychain` | 8 |
| [**M6** Packaging & QA](phase-m6-packaging-qa.md) | Universal signed+notarized DMG, auto-update, macOS CI, a11y, visual regression, docs, beta sign-off | `spctl`/`codesign` verify pass; CI green on macOS; VoiceOver + keyboard pass; Win/Linux unchanged | 8 |

Total: **48 cards.** Status board: [`STATUS.md`](STATUS.md).

Order: M0 first (everything depends on it). After M0, **M1, M2 and M3 run in parallel**; M4 needs M0
and parts of M3; M5 is mostly independent (needs M0-02); M6 last (some cards, like CI, can start early).

```
M0-02 ─┬─► M1-*  (menu, shortcuts)
M0-03 ─┤
M0-04 ─┤
M0-05 ─┘
M0-02 ──► M2-*  (window, sidebar)      M0-02, M3-01 ──► M3-* (skin) ──► M4-03 (sheet dialogs)
M0-03, M1-01 ──► M4-01 (native context menus)          M0-02 ──► M5-* (Dock, recents, Finder…)
everything ──► M6-* (packaging, CI, a11y, docs, beta)
```

## 7. Decisions and open questions

| # | Decision / question | Recommendation | Owner |
|---|---|---|---|
| D1 | Menu bar owner on macOS | Native menu replaces the in-window strip (G1) | decided in this plan |
| D2 | Windows/Linux | Unchanged, classic skin | decided |
| D3 | Opt-out setting | `appearance.interfaceStyle: native \| classic` | decided |
| Q1 | Minimum macOS version | **macOS 12 (Monterey)** (Electron 33 runs on 10.15+, but `vibrancy` names, `AccentColor` CSS and support cost favor 12+). Confirm | owner |
| Q2 | Icon set for the mac skin | **Lucide** (ISC) monochrome template icons; SF Symbols are not licensed for use outside Apple-platform apps. Confirm and record in `NOTICE` | owner |
| Q3 | Apple Developer ID + notarization credentials | Needed for M6-02 (human task). Who holds them, and CI secret handling | owner |
| Q4 | Shortcut set | The proposal in `menu-spec.md` §5 avoids clashes with system and text-editing keys; confirm or adjust before M1-05 | owner |
| Q5 | Vibrancy on the sidebar | Yes, with a solid fallback for reduced transparency | owner |
| Q6 | Which terminal "Open in Terminal" targets | Terminal.app by default, setting for iTerm/Warp/Ghostty (`open -a`) | owner |
| Q7 | Multi-window / tabs | Later (§9) | owner |

## 8. Risks

| # | Risk | Mitigation |
|---|---|---|
| R1 | Native menu and renderer state drift (enabled/checked wrong) | One model; `MenuContext` snapshot after every relevant state change; e2e asserts enabled states after opening a repo, starting a rebase, selecting two commits |
| R2 | Accelerators consumed by the native menu inside text fields (e.g. ⌘↓ in the message box) | Choose accelerators that have no text-editing meaning (`menu-spec.md` §5); use `registerAccelerator: false` where the renderer must own the key; conflict test in core |
| R3 | Regressing Windows/Linux while refactoring menus and dialogs | The classic path renders from the same model; existing 64 e2e tests must stay green in CI on all three OSes (gate of M0) |
| R4 | Unified title bar breaks drag/click regions | Explicit `-webkit-app-region` rules, e2e that clicks every toolbar control, manual pass in full-screen and on multiple displays |
| R5 | Vibrancy/transparency reduces legibility or perf | Opt-in per surface, `prefers-reduced-transparency` fallback, measure GPU/CPU on a 100k-commit repo |
| R6 | Electron upgrade changes native behavior (menus, vibrancy, title bar) | Keep mac code behind `PlatformService`; pin Electron; run the native-menu e2e on every upgrade |
| R7 | Notarization/signing blocks release (credentials, entitlements) | Start M6-01/02 early with a test certificate; keep entitlements minimal and documented |
| R8 | Native context menus lose features of the DOM menu (icons, checked, long submenus) | Feature parity table in M4-01; keep DOM popup as fallback when a descriptor cannot be represented |
| R9 | Keyboard accessibility of a native menu vs custom strip | Native menu is better for VoiceOver/⌃F2; verify in M6-05 |

## 9. Future work (not in this plan)

Multi-window (one repo per window) and native tabs (`tabbingIdentifier`); Touch Bar (obsolete);
Shortcuts/AppleScript automation; Spotlight indexing of recent repos; Handoff; Liquid Glass after an
Electron upgrade; widgets. Track them as new cards if wanted.

## 10. Definition of done for the whole plan

- [ ] Every card `done`; STATUS.md current
- [ ] macOS section of [`../../review/desktop-feature-checklist.md`](../../review/desktop-feature-checklist.md) fully ticked on macOS 12, 13, 14 and 15, Intel and Apple Silicon
- [ ] Windows and Linux e2e unchanged and green
- [ ] Signed, notarized, universal DMG passes `spctl -a -vv` and updates from the previous build
- [ ] `pnpm check`, `pnpm lint:render`, `pnpm boundaries` green
- [ ] Docs updated: architect platform section, desktop README, checklist, user-facing shortcut notes

## 11. Files in this folder

| File | Purpose |
|---|---|
| `README.md` (this) | Why, goals, principles, architecture, phases, decisions, risks |
| [`research-current-state.md`](research-current-state.md) | Evidence: what the app does on macOS today and why it feels un-Mac |
| [`menu-spec.md`](menu-spec.md) | The native menu tree, shortcut table, original→mac mapping, enabled-state rules |
| [`design-language.md`](design-language.md) | Mac look: window, toolbar, sidebar, colors, type, controls, icons, dialogs, motion, a11y |
| `phase-m0…m6-*.md` | Task cards |
| [`STATUS.md`](STATUS.md) | Status board |
