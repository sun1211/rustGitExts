# Phase R1: Quick wins

**Goal:** the small, independent fixes with the best gain for the effort. Every card here changes one
place, needs no new architecture, and can merge in any order once R0-02 has recorded the baseline.

**Gate:**

- R0 `cmdlog` scenario: no command-log entry holds more than `MAX_OUTPUT_CHARS` (+ the truncation
  marker) at any time, and main heap after loading 20k rows drops by at least the size of the log
  output that was held (the baseline records it).
- R0 `open` scenario launched from Finder on macOS: the probe reports the resolved (non-shim) binary,
  and the mean `git-start → git-end` time of `rev-parse` is ≤ 6 ms.
- R0 `bg-tab` scenario: zero git processes in the active repository caused by writes in the
  background repository.
- R0-03 `discover-multi`: zero `git.openRepository` calls with the default settings (decision D1);
  `save-panel-closed`: ≤ 4 git processes per save (status + the 3 of repo state); `save-panel-hidden`: 0 webview-originated processes.
- `pnpm check`, desktop e2e (same failures as `main` only) and VS Code unit suites pass.

**Waves:** **A (all parallel):** R1-01 … R1-07.

---

### R1-01 · Command log: cap the capture, not just the stored text
- **Lane:** DESK · **Size:** S · **Agent fit:** any
- **Depends on:** R0-02 (baseline taken) · decision D2 · **Unblocks:** — · **Parallel-safe with:** every R1 card
- **Read first:** review B3; `apps/desktop/src/main/command-log.ts`; `packages/core/src/log/redact.ts` (`redactUrlsInText`); the VS Code counterpart `apps/vscode/src/host/composition/command-log.ts` (keeps no stdout; for comparison only, not changed).
- **Creates / modifies:** `apps/desktop/src/main/command-log.ts`; `apps/desktop/test/command-log.test.ts` (new). **Hot files touched:** none.
- **Steps:**
  1. **`OutputCapture` class:** in `command-log.ts`, add a small class with one instance per stream. It
     has its own `TextDecoder` and appends decoded text only while the kept length is under
     `CAPTURE_LIMIT`, which is `MAX_OUTPUT_CHARS + REDACT_MARGIN`. `REDACT_MARGIN` is 512: enough for
     a URL with userinfo that crosses the cut, so the redaction still sees it whole. It counts the
     characters it dropped. Once over the limit, it stops decoding chunks; it only adds
     `chunk.length` to a dropped-bytes counter.
  2. **`LoggingGitRunner.run`:** use one `OutputCapture` for stdout and one for stderr. This fixes the
     shared-decoder bug. The tee still yields every chunk unchanged to the caller.
  3. **`CommandLog.finish`:** redact the kept text first, then truncate it to `MAX_OUTPUT_CHARS`. When
     anything was dropped, append `\n… (output truncated)`. The message stays the same as today.
  4. **Comments:** add a short comment at each guard: why the margin exists, and why we stop
     decoding instead of just slicing at the end.
  5. **`finish`:** also replace `findIndex` over all entries with a `Map<id, index>`. This is
     optional, but cheap.
- **Acceptance:**
  - [ ] Test: a 50 MB stdout stream (generated chunks) keeps at most `CAPTURE_LIMIT` characters during the run (inspect through a test hook) and stores `MAX_OUTPUT_CHARS` + marker after `finish`.
  - [ ] Test: a URL `https://user:secret@host/x` that starts 100 characters before the cut is redacted in the stored text (no `secret`).
  - [ ] Test: a 3-byte UTF-8 character split across two stdout chunks, with stderr chunks arriving in between, decodes correctly in both streams.
  - [ ] Test: the caller of `run()` still receives every byte (compare checksums).
  - [ ] R0 `cmdlog` A/B table in the PR shows the heap drop; the command-log window shows the same text as before for small outputs (e2e `misc-components` / command-log tests unchanged).
- **Verify:** `pnpm --filter @gitext/desktop test -- command-log`; `pnpm --filter @gitext/desktop perf -- --scenario cmdlog`.
- **Out of scope:** keeping stdout only for failed commands (decision D2 alternative; a separate card if chosen).

### R1-02 · Command-log views: incremental polling, paused while hidden
- **Lane:** DESK · **Size:** S · **Agent fit:** any
- **Depends on:** R0-02 · **Unblocks:** — · **Parallel-safe with:** every R1 card (merge after R1-01 if both touch `command-log.ts`: rebase, don't hand-merge)
- **Read first:** review B4; `apps/desktop/src/renderer/dialogs/misc-dialogs.tsx:18-35`; `apps/desktop/src/renderer/utility/command-log-page.tsx:20-60`; `apps/desktop/src/main/service-map.ts` `getCommandLog`; `apps/desktop/src/main/utility-ipc.ts:35`.
- **Creates / modifies:**
  - `apps/desktop/src/main/command-log.ts` (`listChanges`);
  - `apps/desktop/src/main/service-map.ts` and `utility-ipc.ts` (new method);
  - `apps/desktop/src/renderer/services.ts` and the utility services typing;
  - `misc-dialogs.tsx`, `command-log-page.tsx`;
  - a shared merge helper `apps/desktop/src/renderer/utility/command-log-merge.ts` (new);
  - tests.
- **Steps:**
  1. **Why a revision counter:** entries change after they are added. `finish` replaces a running
     entry with its duration and output, so asking for "ids after N" alone would miss updates. So
     `CommandLog` gets a `revision` counter that `start`, `finish` and `clear` bump. Each entry
     records the `revision` of its last change.
  2. **`listChanges(sinceRevision)`:** returns `{ revision, cleared: boolean, entries }`.
     - `entries` are those changed after `sinceRevision`.
     - `cleared` is true when a `clear` happened after `sinceRevision`; the caller then replaces its
       whole list.
     - Keep `list()` for compatibility.
  3. **Expose it** through `service-map.ts` (`getCommandLogChanges`) and `utility-ipc.ts`
     (`gitext:utility:getCommandLogChanges`). Validate the argument: a non-negative integer, or
     undefined → 0.
  4. **`mergeCommandLog(current, changes)` (pure, tested):**
     - Replace entries by id, append new ones, and keep at most `MAX_ENTRIES`.
     - On `cleared`, start from the changed entries.
     - Return the same array when nothing changed, so React skips the render.
  5. **Both views** (dialog and utility page):
     - keep the last revision in a ref;
     - call the new method;
     - merge;
     - skip the 1 s tick while `document.hidden`;
     - poll once immediately on `visibilitychange` → visible.
- **Acceptance:**
  - [ ] Unit tests for `listChanges` (start/finish/clear sequences) and `mergeCommandLog` (update in place, append, cap, cleared, unchanged → same reference).
  - [ ] Test: with no new git activity, a poll returns `entries: []` and the view does not re-render (render counter or `===` check).
  - [ ] IPC bytes per poll with the log full: from O(all entries) to O(changed entries) (R0 probe `ipc` records, PR table).
  - [ ] Existing command-log e2e tests pass unchanged.
- **Verify:** `pnpm --filter @gitext/desktop test -- command-log`; `pnpm --filter @gitext/desktop test:e2e -- command-log`.
- **Out of scope:** push-based updates (an event per command): polling every second is fine once the payload is small.

### R1-03 · Spawn the real git binary, not a launcher
- **Lane:** NODE · **Size:** S · **Agent fit:** local-mac
- **Depends on:** R0-02 · **Unblocks:** — · **Parallel-safe with:** every R1 card
- **Read first:** review A1 (with its measurements); `packages/node/src/git-discovery.ts`; `packages/node/src/node-git-runner.ts`; both callers: `apps/desktop/src/main/create-services.ts:40`, `apps/vscode/src/host/composition/create-services.ts:85`.
- **Creates / modifies:** `packages/node/src/git-discovery.ts`; `packages/node/test/git-discovery.test.ts` (new); `packages/node/src/index.ts` (export the new helper only if a caller needs it). **Hot files touched:** none.
- **Steps:**
  1. **`resolveDirectGit(found, platform, run)`.** After `discoverGit` has found a working git (path
     plus version string), call this new function. It:
     1. runs `<found.path> --exec-path` once and reads the directory it prints;
     2. takes the candidate `<exec-path>/git`, or `git.exe` on win32;
     3. checks the candidate is executable (`access X_OK`);
     4. runs `<candidate> --version` and `<candidate> --exec-path`;
     5. accepts the candidate **only if** both outputs are identical to the launcher's (same version,
        same exec path).
     If any step fails, it keeps the original path.
  2. **Why the checks matter:** this is the same binary, not another git, so behavior cannot change.
     The `--exec-path` check makes sure the direct binary finds the same helpers (`git-remote-https`,
     credential helpers). Write that as a comment on the guard.
  3. **Windows:** off by default. The `cmd\git.exe` launcher also adds `mingw64\bin` and `usr\bin` to
     `PATH`, which ssh and helpers need. Behind an env flag `GITEXT_DIRECT_GIT=1`, prepend those two
     folders (taken from the exec-path's ancestors) to the env `PATH` that `NodeGitRunner` passes.
     Measure on Windows before turning it on by default; that is a follow-up card, not this one.
  4. **Return value:** `DiscoveredGit` gets an optional `launcherPath` with the original path, so the
     About dialog and diagnostics can still show what was found on `PATH`.
  5. **Callers:** both `create-services.ts` files keep calling `discoverGit()`. The resolution happens
     inside it, so neither app changes, and both benefit.
- **Acceptance:**
  - [ ] Unit tests with an injected `run` function: accepts a matching candidate; rejects a different version, a different exec path, a missing file, a failing `--exec-path`; win32 disabled by default.
  - [ ] Integration test (skipped when not darwin): from a process with `PATH=/usr/bin:/bin`, `discoverGit()` returns a path that is not `/usr/bin/git` and reports the same `--version`.
  - [ ] R0 `open` scenario from Finder: the A/B table shows the mean spawn time and total git time drop (target ≤ 6 ms mean `rev-parse`).
  - [ ] Desktop e2e (credentials, remote fetch/push tests) pass: helpers are still found.
- **Verify:** `pnpm --filter @gitext/node test -- git-discovery`; `pnpm --filter @gitext/desktop test:e2e -- credentials remote`.
- **Out of scope:** choosing a *different* git (for example Homebrew over Apple's). That changes the git version and is a product decision.

### R1-04 · `repoChanged` only reloads the repository it is about
- **Lane:** PROTO-APP · **Size:** S · **Agent fit:** any
- **Depends on:** R0-02 · **Unblocks:** R5-01 · **Parallel-safe with:** every R1 card
- **Read first:** review B2; `packages/react/src/context.tsx` (`GitExtClient`); `packages/react/src/hooks.ts:33-110`; `apps/desktop/src/main/index.ts:373` (payload `{ repoId, reason }`); `apps/desktop/src/renderer/services.ts` (`desktopClient`); `apps/desktop/src/renderer/App.tsx` (`repoPath` state); `service-map.ts:380` (`getCurrentRepoPath` returns `session.workingDir`, the same string as `repoId`).
- **Creates / modifies:** `packages/react/src/context.tsx`; `packages/react/src/hooks.ts`; `packages/react/test/hooks.test.tsx`; `apps/desktop/src/renderer/services.ts`; `apps/desktop/src/renderer/App.tsx`.
- **Steps:**
  1. **`GitExtClient`:** add an optional member, `currentRepoId?: () => string | undefined`. Clients
     that don't set it (the VS Code webview, tests) keep today's behavior.
  2. **`useRepoQuery` and `useSettings`:** add a guard before every reload. When the payload has a
     string `repoId` and `client.currentRepoId?.()` returns a different string, ignore the event. When
     either side is undefined, reload as today. Comment the guard: background repository tabs keep
     their watchers, and their events must not reload the visible one.
  3. **`desktopClient`:** implement `currentRepoId` from a module-level variable, with a setter
     `setCurrentRepoId(path)` exported from `services.ts`. `AppShell` calls it in an effect whenever
     `repoPath` changes (`undefined` on the Dashboard).
     - **Why a module variable:** dialogs render through `AppUiProvider`, outside `BrowseWindow`, so a
       React context below `AppShell` would not cover them.
  4. **Payload check:** confirm in a test that the `repoId` main publishes and the path the renderer
     holds are the same string for a path with a trailing separator and a symlinked path. If they
     differ, normalize both sides with one helper (`normalizeRepoId`: drop a trailing separator) used
     in main and the renderer. Do not resolve symlinks (no `fs` in the renderer).
- **Acceptance:**
  - [ ] Hook tests: an event for another `repoId` does not call `load`; an event for the current one does; an event without `repoId` does; a client without `currentRepoId` reloads on every event.
  - [ ] R0 `bg-tab` A/B: zero git processes in the active repository caused by background writes.
  - [ ] e2e `auto-refresh`, `session-restore` and repository-tab tests pass.
- **Verify:** `pnpm --filter @gitext/react test`; `pnpm --filter @gitext/desktop perf -- --scenario bg-tab`.
- **Out of scope:** pausing background sessions' watchers (R5-01).

### R1-05 · VS Code: don't open every found repository in Source Control by default
- **Lane:** VSC · **Size:** S · **Agent fit:** any
- **Depends on:** R0-03 · decision D1 · **Unblocks:** — · **Parallel-safe with:** every R1 card
- **Read first:** review F1; `apps/vscode/package.json:1220`; `apps/vscode/src/host/extension-host.ts:322-366` (`discover`); `apps/vscode/src/host/repositories/source-control.ts`.
- **Creates / modifies:** `apps/vscode/package.json` (setting default and description); `apps/vscode/src/host/extension-host.ts`; `apps/vscode/src/host/repositories/source-control.ts`; `apps/vscode/CHANGELOG.md`; `apps/vscode/README.md` (settings table); tests.
- **Steps:**
  1. **Default:** set `gitext.showAllRepositoriesInSourceControl` to `false` (D1). In the description,
     say that VS Code's Git then watches each opened repository and runs `git status` on it.
  2. **Cap:** when the setting is on, open at most `SOURCE_CONTROL_OPEN_LIMIT = 10` repositories.
     Prefer the active one, then the remembered ones, then sorted by name. Write one output-channel
     line naming how many were skipped and the setting that controls it.
  3. **No repeats:** keep a `Set` of paths already opened in Source Control during this session, so a
     re-run of `discover()` (on a workspace folder change) opens only new repositories.
  4. **CHANGELOG:** add an "Unreleased" entry that explains the new default.
- **Acceptance:**
  - [ ] Unit test (fake `vscode.commands`): default settings → no `git.openRepository` call; setting on with 30 repositories → 10 calls and one output line; a second `discover()` → 0 new calls.
  - [ ] R0-03 `discover-multi` A/B in the PR.
- **Verify:** `pnpm --filter @gitext/vscode test -- extension`; `pnpm --filter @gitext/vscode perf -- --scenario discover-multi`.
- **Out of scope:** removing the setting.

### R1-06 · VS Code status bar: a save refreshes only what a save can change
- **Lane:** VSC · **Size:** S · **Agent fit:** any
- **Depends on:** R0-03 · **Unblocks:** — · **Parallel-safe with:** every R1 card
- **Read first:** review F2; `apps/vscode/src/host/extension-host.ts:170-182,440-480` (`scheduleState`, `computeState`, `publishState`); `apps/vscode/src/host/services/browse-state.ts:37-78`.
- **Creates / modifies:** `apps/vscode/src/host/services/browse-state.ts`; `apps/vscode/src/host/extension-host.ts`; `apps/vscode/test/unit/host-pure.test.ts` (or a new `browse-state.test.ts`).
- **Steps:**
  1. **Two parts of the state:**

     | Part | Fields | When it is read |
     |---|---|---|
     | `RefState` | branch, tracking (ahead/behind, upstream), stash count | only on history changes |
     | `WorkState` | status counts and conflicts, repository state | on every change |

     The repository state stays in `WorkState`: a conflicted `git merge` started in a terminal
     changes only the index and `MERGE_HEAD`, which arrive as a `worktree` event until R2-02. Write
     that as a comment. (R2-04 later skips it on a clean repository, once `MERGE_HEAD` and the other
     markers raise their own event.)
  2. **`computeBrowseState(input, previous)`:** takes the previous model and a `scope` of
     `"work" | "all"`. With `"work"`, it reuses `previous`'s `RefState` fields and runs only status and
     state: 4 processes (repo state is `cat-file`, `bisect log` and `am --show-current-patch`), from ~7.
  3. **`ExtensionHost`:** accumulate the scope over the debounce window. Any history change
     (`reason !== "worktree"`) makes it `"all"`. Active-repository changes, busy changes and the
     first publish are always `"all"`.
- **Acceptance:**
  - [ ] Unit test: a `worktree` change runs exactly status and state (counting runner: 4 processes); a `watcher` change runs all five calls; a `worktree` then a `watcher` within the debounce runs all five once.
  - [ ] R0-03 `save-panel-closed`: ≤ 4 git processes per save (from ~7).
  - [ ] Status bar texts unchanged for the existing unit tests.
- **Verify:** `pnpm --filter @gitext/vscode test -- browse-state host-pure`; `pnpm --filter @gitext/vscode perf -- --scenario save-panel-closed`.
- **Out of scope:** reading state from VS Code's built-in Git API (needs its own decision: it couples GitExt to another extension).

### R1-07 · VS Code: a hidden Browse panel doesn't reload
- **Lane:** VSC · **Size:** S · **Agent fit:** any
- **Depends on:** R0-03 · **Unblocks:** — · **Parallel-safe with:** every R1 card
- **Read first:** review F4; `apps/vscode/src/host/webviews/browse-panel.ts:60-110`; `apps/vscode/src/shared/service-contract.ts:397-404` (`HOST_EVENTS`, `RepoChangedPayload.historyChanged`); `apps/vscode/src/webview/browse/hooks.ts:48-62` (`useRepoChangeCounter`).
- **Creates / modifies:** `apps/vscode/src/host/webviews/browse-panel.ts`; a pure gate `apps/vscode/src/host/webviews/event-gate.ts` (new); `apps/vscode/test/unit/event-gate.test.ts` (new).
- **Steps:**
  1. **`createEventGate(isVisible)` (pure):** returns `offer(event)` and `flush()`.
     - **While hidden:** `repoChanged` events are merged into one held event; its `historyChanged` is
       the OR of the held ones. `stateChanged` keeps only the latest payload.
     - **Always delivered at once:** `browseRequest` (the user asked for it).
     - **While visible:** everything passes through.
  2. **`attach`:** route `deps.events.subscribe` through the gate. On `onDidChangeViewState` with
     `visible === true`, call `flush()`. Comment why: `retainContextWhenHidden` keeps the page alive,
     so without the gate every event made it fetch revisions for a panel nobody sees.
- **Acceptance:**
  - [ ] Unit tests: hidden + 3 `repoChanged` (one with history) → 0 delivered, then `flush` → 1 delivered with `historyChanged: true`; `stateChanged` latest-only; `browseRequest` passes while hidden; visible → pass-through.
  - [ ] R0-03 `save-panel-hidden`: 0 webview-originated git processes.
- **Verify:** `pnpm --filter @gitext/vscode test -- event-gate`.
- **Out of scope:** dropping `retainContextWhenHidden` (it keeps scroll and selection; a UX decision).
