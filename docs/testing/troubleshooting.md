# Troubleshooting the tests

| Symptom | Cause | Fix |
|---|---|---|
| My change has no effect in the e2e tests | The tests run `dist/`, not your sources (and packages are consumed from their `dist/` too) | `pnpm --filter @gitext/desktop build` (and `pnpm build` in the package you edited, e.g. `@gitext/core`, `@gitext/ui-dom`) |
| Tests hang, then “Hook timed out in 30000ms” or `page.evaluate` never returns | A leftover Electron from an earlier run, or the app is blocked (a modal, or the main process is stuck) | `pkill -f "dist/main/index.mjs"`, rerun. If it recurs, run the failing file alone; sample the main process with `sample <pid> 2` (macOS) to see what it is blocked on |
| The whole app freezes right after a credential prompt or a fetch on macOS | A **Keychain access dialog** (a sync call in the main process). The harness passes `--use-mock-keychain`; a hand-rolled launch must too | Launch with `--use-mock-keychain`; never point tests at your real keychain |
| `Cannot find module …` when launching the packaged app | The packaged app did not include a dependency | Bundle it in the main bundle (`apps/desktop/build.config.mjs`) rather than shipping it as a separate module; rebuild with `dist:mac:dir` |
| Wrong commit selected, or a selection that "moves" | The grid keeps selection by row position; a refresh inserted a row | `selectRow` / `selectRows` from `support/ui.ts`; click `.grid-subject`, not the row centre (a ref pill there jumps to the ref) |
| Click on a tree row or menu entry does nothing | The row re-rendered under the pointer | Retry the click (loop or `{ force: true }`), as `openFileMenu` / `showDiffOf` in `lower-pane.test.ts` do |
| A banner or button cannot be clicked after fetch/pull/push | The process window is still on top | `waitProcessDone(page)` first |
| `pkill -f "pattern"` kills your own shell (exit 143) | The pattern also matches the shell's command line | Use a bracket: `pkill -f "[d]ist/main/index.mjs"` |
| `check:e2e-coverage` fails | A new UI test id has no e2e test, or an allow-list entry is stale | Add a test; or allow-list with a reason; remove stale entries |
| An `it.fails` test reports "Expect test to fail" | The defect was fixed | Change it to `it`, delete the row in `known-defects.md` |
| Timeouts only when everything runs together | Too many Electron apps at once on a slow machine | The config caps at 3 (`maxForks`); lower it in `vitest.e2e.config.ts`, or run files individually. Do not simply raise timeouts |
| A test passes alone but fails after another test in the same file | Tests in a file share one app and run in order; the previous test left a dialog open or a repository mid-operation | End every test clean: close what you opened (`Escape`), abort merges, wait for `state: "detached"` |
| `strict mode violation: locator resolved to 2 elements` | The same dialog/element was opened twice (e.g. triggered by a key **and** a menu click) | Trigger it once; in native mode Playwright keys do not fire native accelerators |
| Native-menu test: enabled state is wrong right after an action | The menu is rebuilt ~50-100 ms after app state changes | Use `expect.poll(...)` (see `native-menu.test.ts`), never a one-shot assertion |
| Escape does not close a dialog | Something else swallowed the key (a component listening on `document` with `stopPropagation`) | Check components mounted while closed; regression test: `packages/ui-dom/test/popover.test.tsx` |
| Right-click test finds no context menu on macOS native | The stub was not installed, or the menu is DOM (Classic) | `await stubContextMenus(app)` before the right-click; in Classic use `.ui-menu-popup [data-menu-id=…]` |
| Confirmation dialog not found on macOS native | It is a native sheet, not DOM | `stubMessageSheets(app, "confirm")` and assert with `recordedSheets(app)` |
| `expect(...).toBeEnabled is not a function` (or other Playwright matcher) | Vitest's `expect`, not Playwright's | Use `locator.waitFor()`, `expect.poll()`, or a locator such as `[data-testid=x]:not([disabled])` |
| Visual test fails by 2-3 % right after an OS update | Fonts/system colors changed; baselines are per kernel major | Re-record on the new OS (`UPDATE_SNAPSHOTS=1`) and commit them under the new `mac-darwin<N>` folder |
| Visual test differs only in selection color or the repo name | Window focus / random temp folder name | Already pinned in `mac-visual.test.ts` (fixed folder name, pinned selection); keep new shots equally deterministic; run the suite alone |
| Git identity errors in CI (“Please tell me who you are”) | No global identity | CI sets one; locally `git config --global user.name/email` (test repos set their own) |
| `git-http-backend` not found | The HTTP-remote suites need git's CGI helper | It ships with git (`git --exec-path`); on Linux install `git` from your distribution, not a stripped build |
| Everything is red after pulling changes | New dependencies or generated files | `pnpm install`, `pnpm check` (builds packages), rebuild the desktop app |
| Screenshot on failure is empty/missing | The page hung so it could not capture | Look at the terminal output; run the file alone with `-t` on the failing test; add `console.log(await page.locator("body").innerText())` |

## Debugging a single test

1. Run just that file: `npx vitest run --config vitest.e2e.config.ts e2e/<file>.test.ts` (from `apps/desktop`).
2. Read `apps/desktop/test-results/<test name>.png` (written on failure).
3. Print state: `console.log(await page.locator("body").innerText())`, `console.log(git(repo, "status", "--short"))`.
4. Catch renderer errors: `page.on("pageerror", (e) => console.log(e.message))` and
   `page.on("console", (m) => console.log(m.type(), m.text()))` right after `launchApp()`. A minified React error
   such as `#185` means “maximum update depth exceeded”: a render loop (e.g. an effect whose cleanup and setup keep flipping shared state).
5. Slow it down: `await page.waitForTimeout(2000)` before the failing step (only while debugging).
6. Inspect the main process: `await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows().map((w) => w.getTitle()))`.
