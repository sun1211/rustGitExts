# Phase V0: Foundations

**Goal:** an `apps/vscode` package that builds, activates in an Extension Development Host, runs
`@gitext/core` against a real repository, and shows one webview talking to the host over
`@gitext/protocol`. Also the test harnesses and the isolation guard every later card relies on.

**Gate:**
- `pnpm --filter @gitext/vscode build test test:integration` green on the local OS.
- The "hello repo" slice (V0-07) shows the branch and repo state of a fixture repo in a webview.
- `node apps/vscode/scripts/check-isolation.mjs` green; `pnpm boundaries` green with the new rules.
- Desktop unit + e2e suites unchanged and green (`pnpm --filter @gitext/desktop test`, `pnpm test:e2e`).

**Waves:** **A:** V0-01, V0-02 · **B:** V0-03 · **C:** V0-04, V0-05, V0-06 · **D:** V0-07.

---

### V0-01 · ADR 0018: VS Code extension shell and isolation contract
- **Lane:** DOCS · **Size:** S · **Agent fit:** any
- **Depends on:** — · **Unblocks:** all V-cards · **Parallel-safe with:** V0-02
- **Read first:** `README.md` (this plan) §2–§5, §7; `docs/architect.md` §1, §4.4, §6; `docs/adr/0017-platform-skins-and-native-menu.md` (format).
- **Creates / modifies:** `docs/adr/0018-vscode-extension.md`; `docs/adr/README.md` (append one row); `docs/plan/README.md` (plan table row is already present — verify only); **Hot files touched:** none.
- **Steps:**
  1. Record context (why another shell), decision (native-first + webviews; coexistence D2; settings D3; port-not-share D4), the isolation contract I1–I7 verbatim, and consequences (duplicated renderer code, drift risk R2).
  2. List known core gaps that block rows of `feature-map.md` (`GAP→master`: settings XML import; forge/CI; plugin API) and file them as master-plan cards or link existing ones.
  3. Status `Proposed`; owner flips to `accepted`.
- **Acceptance:**
  - [ ] ADR exists with decisions D1–D4, I1–I7 and the gap list with card links.
  - [ ] Owner approval recorded (status `accepted`, date).
- **Verify:** `pnpm format:check docs/adr/0018-vscode-extension.md`.
- **Out of scope:** any code.
- **Notes:** questions Q1–Q6 may stay open in the ADR; each names the card that resolves it.

### V0-02 · Spike: core and `@gitext/node` inside the extension host
- **Lane:** VSC · **Size:** M · **Agent fit:** local-any
- **Depends on:** — · **Unblocks:** V0-03, V0-04 · **Parallel-safe with:** V0-01
- **Read first:** `packages/core/package.json` (exports), `packages/node/src/{node-git-runner,askpass-bridge,git-discovery}.ts`, `apps/desktop/src/main/create-services.ts`, `apps/desktop/build.main.mjs`; VS Code docs "Bundling extensions" and "Extension host".
- **Creates / modifies:** `apps/vscode/spike/` (throwaway: minimal `package.json`, `extension.ts`, `esbuild.mjs`); `docs/plan/03-vscode/handoffs/V0-02.md` with findings. **Hot files touched:** none (spike folder is deleted in V0-03).
- **Steps:**
  1. Bundle a minimal extension with esbuild (`platform: node`, `format: cjs`, `external: ["vscode"]`, `target` = host Node) that imports `@gitext/core/services`, `@gitext/core/engines`, `@gitext/node`.
  2. In `activate`, `discoverGit()`, build `NodeGitRunner` + `CliGitRepository`, open the workspace repo with `WorkspaceService`, log `getState()` and the first 100 revisions to an OutputChannel.
  3. Record: `process.versions.node` of the host for VS Code stable/insiders; bundle size; activation time; whether any ESM-only dependency (e.g. `zod`) breaks CJS output; whether `fs.watch` recursive works on Linux in the host.
  4. Try a fetch that needs credentials and confirm R1 (askpass helper fails when `node` is not on `PATH`): run the dev host with a `PATH` without node.
  5. Recommend `engines.vscode` (Q1) and the esbuild settings.
- **Acceptance:**
  - [ ] Handoff note lists Node version, bundle size, activation time, the `engines.vscode` value, and the R1 result.
  - [ ] The spike opened a repository and printed revisions through core (screenshot or output in the note).
- **Verify:** manual run in Extension Development Host (F5), output captured in the handoff note.
- **Out of scope:** production structure, tests.
- **Notes:** if core cannot run on the host's Node, stop and raise it (would need a master-plan change, I4).

### V0-03 · Scaffold `apps/vscode`, boundary rules and isolation guard
- **Lane:** INFRA · **Size:** M · **Agent fit:** any
- **Depends on:** V0-02 · **Unblocks:** V0-04, V0-05, V0-06 · **Parallel-safe with:** —
- **Read first:** `docs/convention.md` §3, §5.8, §6; `.dependency-cruiser.cjs`; `apps/desktop/{package.json,tsconfig.json,vitest.config.ts}`; README §3, §5.1 (this plan).
- **Creates / modifies:**
  - `apps/vscode/{package.json,tsconfig.json,vitest.config.ts,.vscodeignore,README.md,CHANGELOG.md,LICENSE}`; `apps/vscode/src/{extension.ts,host/index.ts,shared/index.ts,webview/index.tsx}` stubs; `apps/vscode/media/gitext.svg`.
  - `apps/vscode/scripts/check-isolation.mjs`: compares `git diff --name-only origin/main...HEAD`; fails on any path outside the I1 allow-list or the I3 append-only list. For I3 files, fails when a line is removed or changed rather than added (an append-only check on the diff hunks).
  - `.dependency-cruiser.cjs` (append three rules from README §5.1 + `vscode-only-in-host`: only `^apps/vscode/src/(host|extension)` may import `vscode`).
  - root `package.json` (append scripts `vscode:build`, `vscode:dev`, `vscode:test`, `vscode:package`). **Hot files touched:** root `package.json`, `.dependency-cruiser.cjs`, `pnpm-lock.yaml`.
  - Delete `apps/vscode/spike/`.
- **Steps:**
  1. Package `@gitext/vscode` (`private: true`) with `dependencies` on `@gitext/core`, `@gitext/node`, `@gitext/protocol`, `@gitext/react`, `@gitext/ui-dom`, `@gitext/tokens`, `@gitext/i18n`, `react`, `react-dom` (same versions as desktop), `devDependencies` `@types/vscode` (pinned to Q1), `@vscode/vsce`, `esbuild`, `@vscode/test-cli`, `@vscode/test-electron`.
  2. Manifest skeleton with fields of `contributions-spec.md` §1 and one command `gitext.about`.
  3. Scripts `build`, `typecheck`, `lint`, `test`, `test:integration` so `pnpm check` (turbo) picks the package up with no turbo change.
  4. Isolation script + unit test for it (fake diff inputs).
- **Acceptance:**
  - [ ] `pnpm i && pnpm check` green, including `@gitext/vscode` typecheck/lint/test.
  - [ ] `pnpm boundaries` fails on a deliberate `import "vscode"` inside `src/webview` (test fixture, then removed) and passes otherwise.
  - [ ] `check-isolation.mjs` test: passes for an `apps/vscode`-only diff; fails for a change in `packages/core/src`, for an edited line in `.dependency-cruiser.cjs`, and for any `apps/desktop` path.
  - [ ] `git diff --stat main -- apps/desktop packages` empty.
- **Verify:** `pnpm --filter @gitext/vscode test`; `pnpm boundaries`; `node apps/vscode/scripts/check-isolation.mjs`.
- **Out of scope:** bundling (V0-04), transport (V0-05).
- **Notes:** the `.vscodeignore` must exclude `src/`, `test/`, `node_modules/` (bundled), maps in release.

### V0-04 · Build: esbuild host and webview bundles, dev launch
- **Lane:** INFRA · **Size:** M · **Agent fit:** local-any
- **Depends on:** V0-02, V0-03 · **Unblocks:** V0-07 · **Parallel-safe with:** V0-05, V0-06
- **Read first:** V0-02 handoff; `apps/desktop/{build.main.mjs,vite.config.ts}`; VS Code "Webview" CSP guidance.
- **Creates / modifies:** `apps/vscode/esbuild.mjs`; `apps/vscode/.vscode/{launch.json,tasks.json}` (inside the app folder, so the root `.vscode` is untouched); `apps/vscode/package.json` scripts. **Hot files touched:** none.
- **Steps:**
  1. Host bundle: `src/extension.ts` → `dist/host/extension.cjs` (`platform: node`, `format: cjs`, `external: ["vscode"]`, sourcemaps in dev).
  2. Webview bundle: `src/webview/index.tsx` → `dist/webview/main.js` + `main.css` (`platform: browser`, `format: esm`, CSS from `@gitext/ui-dom/styles.css` and app CSS, assets copied with hashed names; no inline scripts, so CSP stays strict).
  3. `--watch` mode for both; `vscode:dev` launches an Extension Development Host with `apps/vscode/test/fixtures/workspace` opened.
  4. Size budget printout (host < 2 MB, webview < 3 MB unminified), recorded in the handoff.
- **Acceptance:**
  - [ ] `pnpm --filter @gitext/vscode build` produces both bundles; `dist/` contains no `node_modules` references for workspace packages.
  - [ ] F5 from `apps/vscode` starts the dev host, and `GitExt: About` runs.
  - [ ] Watch rebuilds on change in under 2 s.
- **Verify:** `pnpm --filter @gitext/vscode build && ls -la apps/vscode/dist/**`.
- **Out of scope:** packaging a VSIX (V6-01).
- **Notes:** `@gitext/*` packages are consumed from their `dist` (built by `turbo ^build`), never from `src`.

### V0-05 · `PostMessageTransport` for host and webview
- **Lane:** PROTO-APP · **Size:** S · **Agent fit:** any
- **Depends on:** V0-03 · **Unblocks:** V0-07, V1-05, V3-01 · **Parallel-safe with:** V0-04, V0-06
- **Read first:** `packages/protocol/src/{transport,host,client,in-process}.ts`; `apps/desktop/src/main/ipc-transport.ts`; `apps/desktop/src/preload/index.ts`.
- **Creates / modifies:** `apps/vscode/src/host/webviews/post-message-transport.ts` (`createHostTransport(webview: vscode.Webview): Transport & Disposable`); `apps/vscode/src/webview/transport.ts` (`createWebviewTransport(api: VsCodeApi): Transport`); `apps/vscode/src/shared/messages.ts` (frame guard: `isRpcMessage`); tests.
- **Steps:**
  1. Host: `webview.postMessage(message)`; `webview.onDidReceiveMessage` → validate with `isRpcMessage` (drop anything else; webview content is untrusted) → listeners.
  2. Webview: `acquireVsCodeApi()` is called once (VS Code throws on a second call) and kept in a module singleton.
  3. Dispose: removing listeners and rejecting pending requests with `CancelledError` when the panel closes (wrap `createRemoteServices` pending map through the transport's close event).
- **Acceptance:**
  - [ ] Round-trip test: `serveServices` on a fake host transport + `createRemoteServices` on a fake webview transport resolves a call and delivers an event.
  - [ ] Malformed frames are ignored and logged at debug level without payload content (§13).
  - [ ] Closing the panel rejects in-flight calls (test).
- **Verify:** `pnpm --filter @gitext/vscode test -- post-message-transport`.
- **Out of scope:** the service map (V1-05).
- **Notes:** no change to `@gitext/protocol` (I2); if its client lacks a close/reject hook, wrap it inside the app.

### V0-06 · Test harnesses: `vscode` fake, webview tests, integration runner, fixture repos
- **Lane:** QA · **Size:** M · **Agent fit:** local-any
- **Depends on:** V0-03 · **Unblocks:** every card's tests · **Parallel-safe with:** V0-04, V0-05
- **Read first:** `docs/convention.md` §15; `apps/desktop/{vitest.config.ts,e2e/}` (fixture repo helpers); `packages/core/src/testing`; `@vscode/test-cli` docs.
- **Creates / modifies:**
  - `apps/vscode/test/unit/fakes/vscode.ts` (minimal fake of the `vscode` API surface used by the host: `EventEmitter`, `Uri`, `TreeItem`, `window`, `commands`, `workspace` stubs) and vitest alias `vscode → fakes/vscode.ts`.
  - `apps/vscode/test/webview/setup.ts` (jsdom, Testing Library, fake `acquireVsCodeApi`, fake transport that answers from a scripted service map).
  - `apps/vscode/.vscode-test.mjs` + `test/integration/{index.ts,helpers/fixture-repo.ts}`: creates temp repos via **core commands run through `NodeGitRunner`** (convention: no hand-built argv), opens them as the workspace, waits for activation.
  - `package.json` scripts `test:webview`, `test:integration`.
- **Steps:**
  1. Fixture builder API: `createFixtureRepo({ commits, branches, tags, remotes, stashes, conflicts })` returning the path; cleaned after each suite.
  2. One sample test per harness.
  3. Linux runs under `xvfb-run` (documented in the README of `test/`).
- **Acceptance:**
  - [ ] `pnpm --filter @gitext/vscode test`, `test:webview`, `test:integration` each run one green sample.
  - [ ] The integration sample launches VS Code stable, activates the extension, and finds the fixture repo.
- **Verify:** the three commands above.
- **Out of scope:** WebdriverIO E2E (V6-03).
- **Notes:** the `vscode` fake grows with the cards; each card adds only what it uses.

### V0-07 · Vertical slice: "hello repo" webview
- **Lane:** VSC + UI · **Size:** S · **Agent fit:** local-any
- **Depends on:** V0-04, V0-05, V0-06 · **Unblocks:** V1-01 · **Parallel-safe with:** —
- **Read first:** V0-02 handoff; `packages/react/src/context.tsx`.
- **Creates / modifies:** `apps/vscode/src/host/hello.ts` (temporary command `gitext.hello`), `apps/vscode/src/webview/hello-view.tsx`; an integration test. Removed again in V1-01.
- **Steps:**
  1. Command opens a webview panel with CSP (`default-src 'none'; script-src 'nonce-…'; style-src ${webview.cspSource}`), loads the webview bundle, connects the transport, calls `getRepoState` and `getRefs`, renders the branch name and state through a `render*` helper (§8).
  2. Integration test opens the panel on a fixture repo and asserts the host answered (through a test-only command that returns the last served call).
- **Acceptance:**
  - [ ] The panel shows the fixture's current branch; the integration test is green.
  - [ ] No console CSP violations (checked in the webview developer tools; noted in the PR).
- **Verify:** `pnpm --filter @gitext/vscode test:integration -- hello`.
- **Out of scope:** real UI.
- **Notes:** proves the full chain host ↔ webview ↔ core before investing in V1–V3.
