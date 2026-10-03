# Writing tests

Rule of thumb: **a new feature ships with (1) unit tests for its logic in the package that owns it and
(2) an end-to-end test that drives it through the UI and checks the result with git.** Then tick the
matching line in the [checklist](../review/desktop-feature-checklist.md) and tag it `E2E:<suite>`.

## Where does a test go?

| You changed… | Put the test in… | Style |
|---|---|---|
| A git command, parser or service | `packages/core/test/...` (mirror the `src` path) | Vitest; use the fakes in `packages/core/src/testing` |
| Menu content, shortcuts, keymaps, window/OS rules | `packages/core/test/features/...` | pure functions: table-driven tests |
| A shared control (`Dialog`, `TreeView`, `Popover`…) | `packages/ui-dom/test/*.test.tsx` | Testing Library |
| Desktop-only logic that needs no window | `apps/desktop/test/*.test.ts` | Vitest |
| Anything a user does in a window | `apps/desktop/e2e/<area>.test.ts` | Playwright via the harness (below) |
| How the macOS skin looks | `apps/desktop/e2e/visual/` | screenshot baseline |

If logic can be tested without a window, test it without a window: it is faster and pinpoints the bug.

## The harness (`apps/desktop/e2e/support/harness.ts`)

| Function | Use |
|---|---|
| `launchApp(env?, userDataDir?)` → `{ app, page }` | Start the built app (classic layout by default). Pass a `userDataDir` to restart with the same state |
| `makeRepo(prefix?, fixedName?)` | New temp repo on `main`, with a test identity. Returns the path |
| `commitFile(dir, path, content, message)` | Write a file and commit it. Returns the commit id |
| `write(dir, path, content)` | Write a file without committing (an uncommitted change) |
| `git(dir, ...args)` | Run real git in `dir`; returns trimmed stdout. Use it to **check results** |
| `openRepo(page, dir)` | Open a repository in the running app and wait for the browse window |
| `callBridge(page, method, params)` | Call an app service directly (`updateSettings`, `getSettings`, `setHotkeyBinding`, `getCommandLog`…). Method names are in `apps/desktop/src/renderer/services.ts` |
| `chooseMenu(page, "commands", "Create branch")` | Classic menu strip: click a top menu, then entries by visible text |
| `dialog(page, testId)` | Locator for `[data-testid=…]` |
| `captureOnFailure(() => page)` | Call once in the `describe`: saves `test-results/<test>.png` when a test fails |
| `readNativeMenu(app)`, `findNativeItem(menu, ...labels)`, `clickNativeMenu(app, ...labels)` | macOS native menu bar |
| `stubContextMenus(app)`, `contextMenuLabels(app)`, `chooseContextMenu(app, ...labels)` | macOS native context menus (right-click) |
| `stubMessageSheets(app, "confirm" \| "cancel")`, `recordedSheets(app)` | macOS native confirm/alert sheets |
| `startGitHttpServer(root, user, password)` (`support/git-http-server.ts`) | A local remote that requires a password |
| `expectScreenshot(page, name)` (`support/visual.ts`) | Screenshot baseline comparison |

Playwright's own API is used for everything else: `page.locator(...)`, `.click()`, `.fill()`,
`.waitFor()`, `page.keyboard.press(...)`, `expect.poll(...)` (from Vitest).

## Template: a classic-layout suite

```ts
/**
 * Describe the area in one sentence: what a user does, and what is verified with git.
 */
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import type { ElectronApplication, Page } from "playwright";
import { captureOnFailure, chooseMenu, commitFile, git, launchApp, makeRepo, openRepo } from "./support/harness.js";

describe("my feature (E2E)", () => {
  let app: ElectronApplication;
  let page: Page;
  captureOnFailure(() => page);          // screenshot on failure
  let repo: string;

  beforeAll(async () => {
    repo = makeRepo();                    // real git repository
    commitFile(repo, "a.txt", "one\n", "First");
    commitFile(repo, "a.txt", "one\ntwo\n", "Second");
    ({ app, page } = await launchApp());  // classic layout, empty user data
    await openRepo(page, repo);
  }, 60_000);

  afterAll(async () => {
    await app.close();
  });

  const dlg = (id: string) => page.locator(`[data-testid=${id}]`);

  it("creates a branch from the Commands menu", async () => {
    await chooseMenu(page, "commands", "Create branch");
    await dlg("create-branch-dialog").waitFor();
    await page.locator("[data-testid=branch-name]").fill("feature/x");
    await page.locator("[data-testid=dialog-ok]").click();
    await dlg("create-branch-dialog").waitFor({ state: "detached" });

    // Verify with git, not with the UI: the UI can be wrong, the repository cannot
    expect(git(repo, "branch", "--show-current")).toBe("feature/x");
  });
});
```

## Template: a native macOS suite

```ts
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import type { ElectronApplication, Page } from "playwright";
import { captureOnFailure, clickNativeMenu, commitFile, findNativeItem, launchApp, makeRepo, openRepo, readNativeMenu } from "./support/harness.js";

describe.skipIf(process.platform !== "darwin")("my native feature (E2E)", () => {
  let app: ElectronApplication;
  let page: Page;
  captureOnFailure(() => page);

  beforeAll(async () => {
    const repo = makeRepo();
    commitFile(repo, "a.txt", "one\n", "First");
    ({ app, page } = await launchApp({ GITEXT_INTERFACE_STYLE: "native" }));
    await openRepo(page, repo);
  }, 60_000);

  afterAll(async () => {
    await app.close();
  });

  it("enables the item and runs its command", async () => {
    // The native menu is rebuilt a moment after app state changes: poll instead of asserting once
    await expect
      .poll(async () => findNativeItem(await readNativeMenu(app), "Branch", "New Branch…")?.enabled, { timeout: 8000 })
      .toBe(true);
    await clickNativeMenu(app, "Branch", "New Branch…");
    await page.locator("[data-testid=create-branch-dialog]").waitFor();
  });
});
```

## Patterns that keep tests reliable

1. **Wait for the state, not for time.** Use `locator.waitFor()`, `expect.poll(() => …)`, or
   `page.waitForFunction(…)`. Avoid `waitForTimeout` except to let a debounce (≈50 ms native menu rebuild) pass.
2. **Assert with git.** After a UI action, check `git(repo, "log", …)`, `git(repo, "status", "--porcelain")`, files on disk.
   Poll it: `await expect.poll(() => git(repo, "branch", "--show-current"), { timeout: 8000 }).toBe("x")`.
3. **Wait for dialogs to close.** `await dlg("x-dialog").waitFor({ state: "detached" })` before the next step; a dialog left open
   blocks the next click and makes the rest of the suite fail in confusing ways. Close what you open (`Escape`).
4. **Long operations open the process window.** Fetch/pull/push/clone show `process-dialog`; wait until `process-status`
   contains “Done”, then click its OK (see `waitProcessDone` in `remote.test.ts`).
5. **Data-loading dialogs.** A control can be present but disabled until data arrives (remote names, branches). Wait for the
   enabled state: `page.locator("[data-testid=dialog-ok]:not([disabled])").waitFor()`.
6. **One suite = one app, tests in order.** State carries from test to test; write each test to leave the app clean (no open dialog,
   no half-finished merge) or `git merge --abort` etc. in the test.
7. **Don't share global state between files.** Files run in parallel (3 at a time): each `makeRepo()` and each user-data dir is unique.
8. **Never touch the real Keychain or your real settings.** The harness uses a temp user-data dir and `--use-mock-keychain`.
9. **Confirmations differ per layout.** Classic: click `[data-testid=confirm-dialog] [data-testid=dialog-ok]`. Native macOS:
   `stubMessageSheets(app, "confirm")` first, then check `recordedSheets(app)`.
10. **Keep tests independent of dates and machine.** Relative dates change (“5 seconds ago”); for screenshots set fixed
    `GIT_AUTHOR_DATE`/`GIT_COMMITTER_DATE` and `dateFormat: "iso"` (see `visual/mac-visual.test.ts`).

11. **Click a commit row's `.grid-subject`**, not the row centre: the centre can hit a ref-label pill and jump to that ref.
12. **Grid selection is by row position** and can move when the list refreshes (a new stash or commit). Use `selectRow` / `selectRows` /
    `subjectOf` from `support/ui.ts`, which retry and verify the selection.
13. **Re-rendering trees and menus**: tree rows re-render under the pointer, so retry the click (`{ force: true }` or a short loop)
    instead of adding sleeps. Menus: disabled = class `ui-menu-row-disabled`, checked = `aria-checked`.
14. **Playwright `getByLabel` needs `{ exact: true }`** when one label is a prefix of another. Tabs are `role=tab`; toolbar ids are
    `toolbar-<id>` (scope with `[data-testid=toolbars]`: the left panel reuses some ids).
15. **Stub the OS, don't drive it**: `stubShell`/`shellCalls` (browser, file manager) and `stubFileDialogs` (native pickers).
16. **Flaky under parallel load?** Add a retry loop in the helper first; a per-`describe` `{ retry: 2 }` is the last resort and must be
    documented (see the lower-pane suite).

## Helpers in `support/ui.ts`

| Helper | Use |
|---|---|
| `waitProcessDone(page)` | wait for the process window to say Done and close it |
| `answerConfirm(page, "ok" \| "cancel")` | answer the classic confirm dialog |
| `closeAllDialogs(page)` | Escape until no dialog is open (end of a test) |
| `openMenuLabels`, `menuEntryState`, `chooseMenuId` | read and click classic menus by `data-menu-id` |
| `stubShell`, `shellCalls`, `stubFileDialogs` | record `openExternal/openPath/showItemInFolder`; answer native pickers |
| `toastTexts` | read the toasts |
| `subjectOf`, `selectRow`, `selectRows`, `selectedGridRows` | revision-grid selection |

## Open defects: `it.fails` and the known-defects workflow

When a control does not work and the fix is out of scope, write the test for the **correct** behavior with `it.fails(...)`, put
`KNOWN DEFECT (docs/testing/known-defects.md #N)` in a comment above it, and add row N to [`known-defects.md`](known-defects.md).
When the bug is fixed the test goes red with "Expect test to fail": change it to `it`, delete the row. Never use `it.skip` for a bug.

## The coverage audit

`pnpm check:e2e-coverage` fails on a new UI test id that no e2e test uses. Add a test (preferred). Only when the element cannot
be observed (a loading skeleton, dead UI) add it to `e2e/coverage-allowlist.json` with a reason. Then add the row to
[`coverage-matrix.md`](coverage-matrix.md) and the suite to [`suites.md`](suites.md) and [`verification-checklist.md`](verification-checklist.md).

## Adding a `data-testid` to the UI

Give every control a test can need a stable id, next to the element:

```tsx
<Button label="Push" testId="toolbar-push" onClick={…} />      // ui-dom controls take `testId`
<div data-testid="my-panel">…</div>                             // plain elements
```

Naming: `<area>-<thing>` in kebab-case; dialogs are `<name>-dialog`; repeated rows share an id and are
narrowed with `.filter({ hasText: … })`. Do not put user data in an id.
Remember the repository rule: no inline conditions in JSX (`pnpm lint:render`).

## Adding a unit test in core (example)

```ts
// packages/core/test/features/os-integration.test.ts
import { describe, expect, it } from "vitest";
import { dockBadgeText } from "../../src/features/os-integration.js";

describe("dockBadgeText", () => {
  it("shows the chosen count, capped", () => {
    expect(dockBadgeText("changes", { changedFiles: 5000, ahead: 0 })).toBe("999+");
  });
});
```

Table-driven tests (`it.each`) are preferred for rules with many cases (menus, keymaps, parsers).

## Adding a new menu item / command (checklist for the author)

1. Add the id to `packages/core/src/domain/app-command.ts`.
2. Add the item to `WINDOWS_MENU_SPEC` and `MAC_MENU_SPEC` (`packages/core/src/features/app-menu/`).
   The mapping test fails until every classic command also exists on macOS.
3. Register the handler in `apps/desktop/src/renderer/browse/browse-command-handlers.ts` (repository commands)
   or `app-commands.tsx` (no repository needed). A test asserts every id has a handler-free-safe path; run `pnpm check`.
4. If it needs a shortcut: add a `HotkeyCommand` in `hotkeys/commands.ts`, its binding to **both** default keymaps,
   and `hotkeyToAppCommand` in `hotkey-map.ts`. The conflict and reserved-key tests guard the choice.
5. Add e2e: classic (`chooseMenu`) and, if it is on macOS, native (`clickNativeMenu`); tick the checklist.

## Adding a new icon

Use an existing icon name, or add a new one and map it in `apps/desktop/scripts/gen-mac-icons.mjs`, run
`node scripts/gen-mac-icons.mjs`, and commit the generated SVG. `test/mac-icons.test.ts` fails if a used
icon has neither a mapping nor an entry in its "keep classic" list.

## Adding a visual baseline

Add a step to `e2e/visual/mac-visual.test.ts` ending in `await expectScreenshot(page, "my-screen")`,
run `UPDATE_SNAPSHOTS=1 pnpm --filter @gitext/desktop test:visual`, look at the new PNG in
`e2e/visual/__screenshots__/mac-darwin<N>/`, and commit it. Run the suite three times to be sure it is stable.

## Race patterns that caused flakes (and the fix)

- **Refresh after the row is there.** F5 returns the selection to HEAD once its reload lands, as it should for a user. A test that presses F5 and then clicks a row can have the click undone by the late jump. Refresh only while the thing you wait for is missing, then click once.
- **Reading data on the first frame.** Dialogs load their lists when they open (`reset-another-branch` options, the staged list). Poll with `expect.poll`, never read once.
- **`git status` from the test.** The `git()` helper runs with `GIT_OPTIONAL_LOCKS=0` so a polling `status` cannot hold `index.lock` while the app runs its own stash/checkout/commit, and it retries a mutation that meets the app's lock. Use the helper, not `execFileSync`.
- **Menus built from refs.** A context menu is built from the refs loaded so far; if an earlier step created a ref, reopen the menu until the entry appears.
