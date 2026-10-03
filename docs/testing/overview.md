# How the automation works

## Layers

| Layer | Tool | Where | Needs a display? | Tests |
|---|---|---|---|---|
| Pure logic (git parsers, services, menu model, keymaps, rules) | Vitest | `packages/core/test` | no | ~600 |
| Shared UI components | Vitest + Testing Library (jsdom) | `packages/ui-dom/test` | no | ~28 |
| Desktop-only logic (icon coverage, packaging config) | Vitest | `apps/desktop/test` | no | ~10 |
| The app end to end | Vitest + Playwright (`_electron`) | `apps/desktop/e2e` | **yes** | 651 (582 on Linux) |
| Screenshot baselines (macOS skin) | Vitest + pixelmatch | `apps/desktop/e2e/visual` | **yes** | 4 |
| Architecture and style rules | tsc, ESLint, dependency-cruiser | whole repo | no | n/a |
| Test-id coverage audit | Node script | `apps/desktop/scripts/check-e2e-coverage.mjs` | no | every UI test id |

Counts are as of the last full run; the exact numbers are printed by each command.

## How an end-to-end test works

```
vitest (Node)  ──launch──►  Electron  (dist/main/index.mjs, the BUILT app)
     │                          │  main process: git, files, native menu, Dock, updater
     │  Playwright drives       │
     ├────────────────────────► renderer page (React UI): click, type, read text
     │                          │
     └── app.evaluate(...) ───► runs a function INSIDE the main process (native menu, dialogs, window)
```

- **`launchApp()`** starts a fresh app with an empty, temporary `--user-data-dir`, so every suite
  begins from a clean state (no recent repositories, default settings).
- **Real repositories.** `makeRepo()` creates a temp folder with `git init`; `commitFile()` and `git()`
  build history with real git. Remotes are real bare repositories on disk, or a local smart-HTTP
  server (`support/git-http-server.ts`) that demands a password.
- **The app is driven through the UI** (clicks by `data-testid`), and the outcome is **checked with git
  itself** (`git log`, `git status`…) or with what the page shows. That is why the tests catch real
  breakage instead of only checking that a button exists.
- **`callBridge()`** calls the app's own service methods directly (for setup that has no UI worth
  testing, e.g. `openRepository`, `updateSettings`).
- **OS calls are stubbed and recorded.** The browser, the file manager and the native file pickers cannot
  be watched by Playwright, so `support/ui.ts` replaces `shell.openExternal / openPath / showItemInFolder`
  (`stubShell`, `shellCalls`) and `dialog.showOpenDialog / showSaveDialog` (`stubFileDialogs`) in the main
  process with recorders.
- **Native things** (the macOS menu bar, native context menus, message sheets, Dock badge) cannot be
  clicked by Playwright. The tests read them from the main process with `app.evaluate` and stub the
  ones that would block (`stubContextMenus`, `stubMessageSheets`).

## Two interface styles

The app has a **Classic** layout (Windows-style: in-window menu strip, DOM dialogs; used on Windows and
Linux and by macOS users who choose it) and a **Native** macOS layout.

- `launchApp()` starts in **Classic** by default on every OS (`GITEXT_INTERFACE_STYLE=classic`), so
  the bulk of the suites test the same UI everywhere.
- A suite that tests the native layout on purpose starts with `launchApp({ GITEXT_INTERFACE_STYLE: "native" })`
  and is wrapped in `describe.skipIf(process.platform !== "darwin")` (`native-toolbar`, `native-dashboard`,
  `native-windows`, `native-diff`, `native-menu`, `native-ui`, `mac-design`, `mac-components`).
- **Run everything in the native layout:** `GITEXT_E2E_LAYOUT=native pnpm --filter @gitext/desktop test:e2e` starts
  every shared suite in the native layout. Run the whole suite twice (classic, then native) on a Mac.
- Shared suites reach layout-specific UI through the helpers in `e2e/support/layout.ts` (re-exported by `ui.ts`):
  `chooseMenu` / `chooseMenuId` (menu strip or the native menu item running the same command),
  `popupItem` / `popupIds` / `popupCheckedIds` (a DOM menu entry or the stubbed native context menu's item, by the entry's
  stable id), `expectAheadBadge` / `expectBehindBadge` / `expectCommitBadge`, `checkoutBranchFromToolbar`,
  `switchToRecentRepository`, `stashFromToolbar`, `openRepositoryViaDialog`, `textFilterInput`, `openFindBar`, and
  `deleteBranchPrompt` (dialog vs confirmation sheet).
- A test that only makes sense in one layout is marked `skipIf(isNativeLayout)` with a comment naming the native
  counterpart (the classic menu strip, toolbars, group captions on the Dashboard, the DOM About/Command log dialogs).

## Environment variables the app understands (for tests)

| Variable | Effect |
|---|---|
| `GITEXT_INTERFACE_STYLE=classic\|native` | Forces the interface style regardless of the setting |
| `GITEXT_NO_QUIT_PROMPT=1` | Quitting never asks "an operation is still running" (the harness sets it so `app.close()` cannot hang) |
| `GITEXT_UPDATE_FEED=<url>` | Points the auto-updater at a generic feed (used by the packaged-app test) |
| `GITEXT_DEV_SERVER_URL` | Loads the renderer from the Vite dev server (`pnpm dev`) instead of the built files |

The harness also passes `--use-mock-keychain` so tests never touch your real Keychain.

## What the tests deliberately do not cover

- Anything that needs a person's eyes on **native chrome**: the real rendered menu bar, traffic-light
  position, vibrancy, Dock, real notifications, and real key presses that go through a native menu
  accelerator (Playwright key events do not trigger native accelerators; the tests assert the
  accelerator strings instead).
- Signing, notarization and installing an update on a signed build.
- Windows/Linux-specific behavior beyond what the Classic suites exercise (CI runs Linux; Windows is
  not in the matrix yet).

Those are the manual items in [`release-verification.md`](release-verification.md).
