# Phase R6 (optional): Core outside the Electron main thread

**Start only if the owner accepts R6-01 (decision D7)**, based on R5-07's measured main-thread time.

**Goal:** the Electron main process routes input, owns windows, menus and OS integration, and does
nothing else. Everything else runs in an Electron `utilityProcess`, and the renderer talks to it
directly over a `MessagePort`: every git process, parse, layout, comparison, search index and
watcher. A long git parse can then never delay a key press or a menu.

**Gate:**

- R0 every scenario: main event-loop p99 ≤ 5 ms and max ≤ 30 ms (from R5-07's numbers).
- Killing the utility process (`kill -9`) shows a notice. The process restarts and re-opens the
  repository tabs, and the renderer resubscribes, with no window reload.
- Credential prompts (askpass), confirmations, auto-stash and abort paths behave exactly as before.
  The full desktop e2e suite shows the same failures as `main` only.
- Boundaries: `core` still imports no Electron and no Node APIs. The utility entry composes core
  through `@gitext/node`, like main does today.

**Waves:** R6-01 → R6-02 → R6-03 → R6-04 (strictly in order).

---

### R6-01 · ADR 0020: core in a utility process
- **Lane:** DOCS · **Size:** S · **Agent fit:** human
- **Depends on:** R5-07 · decision D7 · **Unblocks:** R6-02 · **Parallel-safe with:** —
- **Read first:** review X1; R5-07 results (remaining main-thread time); `docs/architect.md` §6.1 (composition root); ADR 0015 (shared runner), ADR 0017 (platform skins); Electron docs `utilityProcess`, `MessageChannelMain`, `webContents.postMessage` with transferable ports.
- **Creates / modifies:** `docs/adr/0020-core-utility-process.md` (new); `docs/adr/README.md` (row).
- **Steps:**
  1. **Context:** use R5-07's numbers: what main still spends per scenario.
  2. **Decision text:**
     - **Process layout:** main, a utility process that hosts the composition root, and the
       renderer.
     - **Which service methods move:** everything backed by `RepositorySession` and the app
       services.
     - **Which stay in main,** because they need Electron: dialogs, `shell`, `BrowserWindow`, menus,
       Dock, the updater, `safeStorage`-backed secure store, and the credential prompt UI bridge.
     - **Ports:** how ports are handed out.
     - **Restart policy.**
  3. **Consequences:**
     - memory: one more process, about 30–50 MB;
     - start-up: the utility process starts in parallel with the window;
     - debugging;
     - e2e harness changes.
  4. **Alternatives considered:** Node `worker_threads` in main (shares the main process's memory
     limit and crashes with it), and keeping only parsing in a worker (does not fix `spawn` time).
- **Acceptance:**
  - [ ] ADR merged with status Accepted by the owner, or Rejected (then R6-02..04 → `dropped`).
- **Verify:** owner review.
- **Out of scope:** code.

### R6-02 · Utility-process host for core
- **Lane:** DESK · **Size:** L · **Agent fit:** local-mac
- **Depends on:** R6-01 · **Unblocks:** R6-03 · **Parallel-safe with:** —
- **Read first:** ADR 0020; `apps/desktop/src/main/{create-services,service-map,index,ipc-transport,credential-bridge,command-log}.ts`; `packages/protocol/src/{transport,host,client}.ts`.
- **Creates / modifies:**
  - `apps/desktop/src/core-host/index.ts` (new utility-process entry);
  - `apps/desktop/src/core-host/port-transport.ts` (new: protocol `Transport` over `MessagePortMain` / `parentPort`);
  - `apps/desktop/build.config.mjs` (second entry);
  - `apps/desktop/electron-builder.yml` (only if the new file is not covered by `dist/**/*`);
  - `apps/desktop/src/main/service-map.ts`, split into `core-service-map.ts` (moves to the utility process) and `electron-service-map.ts` (stays);
  - `apps/desktop/src/main/index.ts`;
  - tests.
- **Steps:**
  1. **Split the service map:** every method that only uses `services.*` moves to
     `core-service-map.ts`. Methods that touch Electron stay. Methods that do both (for example
     `openPath` after resolving a session path) become two steps: the utility process answers the
     path, and main performs the action.
  2. **Utility entry:** `core-host/index.ts` builds the services (moved from `create-services.ts`),
     the watchers (R2-03), the commit-graph scheduling (R4-01), session parking (R5-01) and the probe
     (R0-01). It serves `core-service-map` over `port-transport`.
  3. **Main** starts it with `utilityProcess.fork`, passing `userData` and the env. In this card,
     main **relays** renderer requests for core methods over its existing IPC, so the renderer does
     not change yet. R6-03 removes the hop.
  4. **Credential prompts:** askpass requests from git (in the utility process) go to main's
     `CredentialBridge` over the port. Main shows the prompt and answers back. Secrets never pass
     through logs (rule 7).
  5. **Crash handling:** on `exit`, main shows a notice and restarts the utility process (at most 3
     times per minute, like the renderer crash rule in `main/index.ts:159-176`). It then re-opens the
     session list it last knew of.
- **Acceptance:**
  - [ ] Full desktop e2e: same failures as `main` only.
  - [ ] Test: kill the utility process during idle → it restarts and the grid reloads.
  - [ ] R0: main event-loop p99 A/B on `open`, `save` and `arrow`.
- **Verify:** `pnpm --filter @gitext/desktop build && pnpm --filter @gitext/desktop test:e2e`.
- **Out of scope:** removing the main hop (R6-03).

### R6-03 · Renderer talks to the utility process directly
- **Lane:** DESK · **Size:** M · **Agent fit:** local-mac
- **Depends on:** R6-02 · **Unblocks:** R6-04 · **Parallel-safe with:** —
- **Read first:** `apps/desktop/src/preload/index.ts`; `apps/desktop/src/renderer/services.ts` (`subscribeRenderer`, the single bridge subscription from the 10-02 review P1); Electron `MessageChannelMain`, `webContents.postMessage(channel, msg, [port])`.
- **Creates / modifies:** `apps/desktop/src/main/index.ts` (create a channel per renderer load; one end to the utility process, one to the preload); `apps/desktop/src/preload/index.ts` (receive the port, expose `postMessage` and `onMessage` over `contextBridge`); `apps/desktop/src/renderer/services.ts` (route core methods to the port, Electron methods to IPC); tests.
- **Steps:**
  1. **Ports:** on `did-finish-load` (and on every reload), main creates a `MessageChannelMain`. It
     sends `port1` to the utility process with the window id, and `port2` to the preload.
  2. **Preload:** it exposes the port the same way the IPC bridge is exposed today, as one
     subscription that crosses `contextBridge` once per message (keep the P1 rule).
  3. **Renderer routing:** `services.ts` routes each method by a static set of core method names
     (generated from `core-service-map`'s keys in a build step, or a shared list with a test that
     the two match).
  4. **Events:** `repoChanged` and `operationProgress` come from the utility process over the port.
     Main-only events (`menuCommand`, `platformChanged`, …) stay on IPC.
- **Acceptance:**
  - [ ] Test: the shared method list equals `core-service-map`'s keys.
  - [ ] R0 `ipc` records: the core methods' traffic no longer goes through main.
  - [ ] Full desktop e2e: same failures as `main` only.
- **Verify:** `pnpm --filter @gitext/desktop test:e2e`.
- **Out of scope:** utility windows (command log page): they can keep going through main.

### R6-04 · Hardening: restart, shutdown, diagnostics
- **Lane:** DESK · **Size:** M · **Agent fit:** local-mac
- **Depends on:** R6-03 · **Unblocks:** — · **Parallel-safe with:** —
- **Read first:** ADR 0020 (restart policy); `apps/desktop/src/main/index.ts` (`before-quit` busy prompt).
- **Creates / modifies:** `apps/desktop/src/main/index.ts`; `apps/desktop/src/core-host/index.ts`; the About / diagnostics page (show the utility process PID and uptime); tests.
- **Steps:**
  1. **Quit:** `before-quit` asks the utility process whether an operation is running (replacing
     `isBusy`, which the renderer sets today). On quit, the utility process gets 2 s to stop its git
     processes (kill the open log streams) before it is terminated.
  2. **Restart:** after a utility restart, every renderer gets a new port (R6-03 step 1) and a
     `repoChanged` with reason `manual`, so all queries reload.
  3. **Diagnostics:** the About page shows "Core process: PID, uptime, restarts".
- **Acceptance:**
  - [ ] e2e: quit while a fetch runs shows the existing prompt; quit while idle leaves no `git` process behind (`ps`).
  - [ ] Test: restart → renderer resubscribes and reloads without a window reload.
- **Verify:** `pnpm --filter @gitext/desktop test:e2e -- user-flows packaged-app`.
- **Out of scope:** VS Code (its extension host is already a separate process from the VS Code UI).
