# Desktop: loading, busy states and freeze/crash protection

Status: fixed (uncommitted work in the main checkout). Scope: `apps/desktop` (renderer + main), `packages/ui-dom` dialog footer.

## Problem

Across the desktop app, clicks, drops and menu actions ran slow async work without clear feedback:

- Loads without catch → a rejected IPC call left views stuck on "Loading…" forever or silently empty.
- Lists showed their *empty* text ("No stashes.", "No scripts.", "No differences.") while still loading.
- No stale guard → a slow earlier response (previous commit / file / revision) overwrote the current one.
- Buttons calling `desktopServices.*` directly: no spinner, double-click ran the action twice, errors vanished.
- Huge outputs (grep, blame, command log, patches, diffs) rendered whole in one `<pre>`, locking the renderer.
- A render exception blanked the entire window (no error boundary).
- Main process read/wrote user files with sync `fs` (whole patch read to inspect 4000 chars), freezing every window; no crash handlers, no renderer-crash recovery.

## Shared primitives (use these for new code)

| File | Export | Purpose |
|---|---|---|
| `apps/desktop/src/renderer/app/async-ui.tsx` | `useAsyncValue(load, deps, {keepPrevious?, enabled?})` | `{data, isLoading, error, reload}`; request-id stale guard, catches sync throws + rejections. |
| same | `useBusyAction()` | `{isBusy, run(title, action)}`; single-flight (ref), shows in the global busy spinner via `trackRunning`, toasts failures. |
| same | `renderAsync(value, placeholder, content)` | Picks skeleton / error / content without inline JSX conditions (§8). |
| `apps/desktop/src/renderer/app/loading-ui.tsx` | `ListSkeleton`, `LoadingBlock`, `LoadError`, `ErrorBoundary` | Placeholders and a crash boundary. Import from here (not `async-ui`) in modules that must not pull in app services (utility windows, `file-viewer.tsx`, `file-status-list.tsx`). |
| `apps/desktop/src/renderer/app/app-context.tsx` | `trackRunning` (exported), global `unhandledrejection` toast, `ErrorBoundary` per dialog | Safety net + quit-while-running confirmation. |
| `apps/desktop/src/renderer/dialogs/dialog-kit.tsx` | `useDialogOperation` | Now tracked by `trackRunning`. |
| `packages/ui-dom/src/dialog.tsx` | `DialogButtons` | Extra footer buttons sit in a `<fieldset disabled>` while `isBusy`. |

Styles: `.list-skeleton*`, `.loading-block`, `.load-error`, `.dialog-crash` in `renderer/styles.css` and mac variants in `renderer/mac.css`.

## Rules

1. Every load: `useAsyncValue` (or equivalent stale guard + catch). Show a skeleton/spinner while loading, `LoadError` with Retry on failure; never the empty-state text while pending.
2. Every click/drop/menu action that awaits: `ui.operations.run`, `useDialogOperation` or `useBusyAction`. Button shows `loading`, repeat clicks are ignored, failure is visible.
3. Dialogs whose OK depends on loaded data keep OK disabled until it loads (prevents e.g. an interactive rebase with an empty todo, or saving a blank file over a real one).
4. Large text: memoize and cap (diff/blame/grep 5,000 lines, process/log output 200k chars) with a "… N more" note.
5. Fire-and-forget background calls (`setWindowInfo`, badges, links) end in `.catch(...)`.
6. Main process: only `fs/promises` for user/repo/temp files.
7. Don't import `app-context` from modules it renders (e.g. `basic-dialogs.tsx`): creates a cycle (`pnpm boundaries` warns).

## Fixed spots

- **Main process**
  - `service-map.ts` uses async fs throughout. Patch type is detected from only the first 4000 bytes via `readHead`. Dashboard missing-folder checks run in parallel. The index.lock delete is async.
  - `index.ts`:
    - `uncaughtException`/`unhandledRejection` handlers log only the error name.
    - `render-process-gone` reloads the window, stopping after 3 crashes in one minute.
    - `unresponsive` asks the user to Wait or Reload.
  - `repo-watcher.ts` no longer lets polls overlap.
- **Shell and browse**
  - `App.tsx` shows a spinner until the initial repo is known. Opening a repo can't run twice at once and shows an overlay after 300 ms. Close repository catches errors.
  - `dashboard.tsx` has a skeleton and Retry for recents, stale-guarded branch and folder lookups, and busy context-menu actions.
  - `browse-window.tsx` puts error boundaries around the left panel, the grid and the lower tabs (the lower one resets on selection change), and adds a left-panel skeleton.
  - `diff-tab.tsx` and `file-viewer.tsx`: file-list errors now show with Retry instead of loading forever. Diffs are stale-guarded. Stage, unstage and discard run single-flight. Rendering is capped at 5,000 lines.
  - Also fixed: `file-tree-tab.tsx`, `commit-info.tsx`, `file-status-list.tsx`, `toolbars.tsx`, `banners.tsx` (buttons locked while an action runs), `commands.tsx` (direct calls now catch errors and show busy), and the classic grid skeleton.
- **Dialogs**
  - `credential-prompt-modal.tsx` keeps the prompt open on failure.
  - Fixed across these dialog files: `misc-dialogs`, `remote-dialogs`, `rebase-dialogs`, `history-dialogs`, `commit-dialog`, `pickers`, `stash-patch-dialogs`, `branch-dialogs`, `tag-dialogs`, `revision-dialogs`, `repo-tools-dialogs`, `notes-dialog`, `basic-dialogs` (the Stop button spins and shows "Stop failed. Retry").
- **Settings and utility windows**
  - `settings-dialog.tsx` shows an error with Retry instead of being stuck on "Loading…"; OK/Apply spin while saving.
  - `custom-pages.tsx` script and hotkey actions run single-flight.
  - `generic-page.tsx` catches Browse errors.
  - `command-log-page.tsx` shows a skeleton, doesn't let polls pile up, and caps output.
  - `about-page.tsx` handles a failed load.
  - `utility-root.tsx` still renders if reading the platform fails.

## Behaviour changes to know

- Drop stash and Cleanup always ask for confirmation if settings can't be read.
- Very large blame, grep and diff output is truncated in the view (the data itself is unchanged).

## Known gaps

- A failure loading the revision grid still shows the empty state. The error isn't passed through `browse-context.tsx` yet.
- The revision graph layout runs synchronously in main (`revision-service.ts`). It's fast enough today; move it to a worker if huge repos stall.
- The git runner (`packages/node/src/node-git-runner.ts`) has no timeout, and the IPC client has no timeout. The Stop button and cancel are the escape hatch.
- The repo-open overlay uses inline styles.
- None of this has been clicked through in the running Electron app. The only checks are types, lint and unit tests.

## Verify

```
pnpm check          # boundaries + typecheck + lint + tests (core 590, desktop 33, ui-dom 82)
pnpm lint:render    # §8 no inline JSX conditions
```
Manual check: throttle or fail an IPC call (e.g. have `getStashes` throw). The view should show an error with Retry, not a blank view or endless "Loading…". Double-clicking any OK/action button should run the action once.
