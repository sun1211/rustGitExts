# Plan 3: GitExt for Visual Studio Code (`apps/vscode`)

> Part of the plan set in [`../README.md`](../README.md). Protocol, card format and hot-file rules:
> [`../01-master-parity/AGENT_PROTOCOL.md`](../01-master-parity/AGENT_PROTOCOL.md),
> [`../01-master-parity/README.md`](../01-master-parity/README.md) §5–§6.
> Card ids are `V<phase>-<nn>`. Handoff notes go to [`handoffs/`](handoffs/README.md).

## 1. Why

GitExt already has its functionality in `@gitext/core`: about 25 services per repository session,
the command catalog, parsers, graph layout, patches, settings, scripts and hotkeys. The desktop app
(`apps/desktop`) is one shell around that core. Many users live inside VS Code and want Git Extensions
there: the revision graph, the left-panel repository objects, the full commit dialog, safe
pull/push/rebase flows and the repository tools, without switching windows.

A VS Code extension is **another app shell**, the same way web and mobile are in the master plan:

- The VS Code **extension host is a Node process**, so it can run `@gitext/core` with the existing
  `@gitext/node` adapters (`NodeGitRunner`, `discoverGit`, `iconvTextCodec`, file system, watchers),
  exactly like the Electron main process does.
- The VS Code **webview** is a sandboxed browser page, so it can run React, `@gitext/react` and the
  `@gitext/ui-dom` primitives, and talk to the host through `@gitext/protocol` over a new
  `postMessage` transport, exactly like the Electron renderer talks to main over IPC.
- Everything VS Code already does natively (source control view, diff editor, merge editor, quick
  picks, terminal, keybindings, secrets) is **used** instead of re-implemented in the DOM.

## 2. Goal and non-goals

**Goal.** A VS Code extension, `apps/vscode`, that gives every user-facing feature of the desktop app
(the parity inventory is [`feature-map.md`](feature-map.md)) inside VS Code. Each feature uses either a
native VS Code surface or a GitExt webview, and every git action goes through `@gitext/core`.

**Non-goals.**

- **No change to any other platform or to shared logic** (§3, the isolation contract). Desktop, the
  mac-native work, and the planned web, mobile and agent apps behave exactly as before. This plan
  adds files. It does not edit the files of other apps or packages.
- No re-implementation of git logic in the extension. argv comes only from `@gitext/core/git`
  (CLAUDE.md rule 2). The extension composes core services the same way `apps/desktop/src/main` does.
- No replacement of VS Code's built-in Git extension. GitExt coexists with it (decision D2).
- No VS Code for the Web (vscode.dev / github.dev) in this plan. It has no `git` binary and would need the
  isogit engine (master plan Phase 9). Tracked in §9.
- No Windows Explorer shell extension, no PuTTY, no auto-updater, no native menu bar. VS Code owns
  those concerns (Marketplace updates, its own menus).
- The ~16k lines of desktop renderer dialogs are not consolidated into `@gitext/ui-dom` here. That would
  change desktop and is master-plan work (§9). This plan **ports** the UI it needs into `apps/vscode`.

## 3. Isolation contract (non-negotiable for every V-card)

The owner asked that this plan must not affect other platforms or their logic. Every card obeys:

| # | Rule |
|---|---|
| I1 | **New code lives only in `apps/vscode/**`**. The only other files a V-card may touch: `docs/plan/03-vscode/**`, the new files `docs/review/vscode-feature-checklist.md`, `docs/adr/0018-vscode-extension.md`, `.github/workflows/vscode.yml` and `.github/workflows/vscode-release.yml`, and an **appended row** in `docs/plan/README.md`, `docs/adr/README.md` and the `docs/architect.md` §1 platform table. |
| I2 | **Never edit** `apps/desktop/**`, `packages/*/src/**`, `packages/*/package.json`, or any existing test. The extension consumes packages only through their **public exports**, as they exist today. |
| I3 | **Shared repo infra is append-only:** root `package.json` (new `vscode:*` scripts), `.dependency-cruiser.cjs` (new rules scoped to `^apps/vscode`), `eslint` configs (only if a glob must include `apps/vscode`), `pnpm-lock.yaml` (regenerated). `pnpm-workspace.yaml` already includes `apps/*`; `turbo.json` needs no change. No existing rule, script or setting is modified or removed. |
| I4 | **A missing core capability is not worked around in the app.** If the extension needs new git behaviour (new argv, parser or guard), the card stops and files a **master-plan card** (`01-master-parity`) for an *additive* core export (new function, no signature or behaviour change, own tests). The V-card depends on it. Non-git glue (VS Code API mapping, URI codecs, view models) stays in the app. |
| I5 | **A desktop helper the extension also needs is ported, not imported** (`apps-never-import-apps`). The ported file carries a header `// Ported from apps/desktop/src/<path> @ <commit>; keep behaviour in step.` and gets its own tests. Desktop is not refactored to share it. |
| I6 | **Platform adapters with different needs are wrapped, not changed.** For example `NodeGitRunner`'s askpass helper runs `node` from `PATH`, which VS Code users may not have. The extension wraps the runner (V1-03) instead of editing `@gitext/node`. |
| I7 | **Guard in CI:** `apps/vscode/scripts/check-isolation.mjs` (V0-03) fails a branch named `task/V*` if its diff against `main` touches a forbidden path. Every phase gate re-runs the desktop unit and e2e suites unchanged. |

## 4. Guiding principles

| # | Principle |
|---|---|
| G1 | **Native first.** Use VS Code's own surfaces wherever they fit: SCM view, TreeViews, diff editor, merge editor, QuickPick, InputBox, notifications/progress, OutputChannel, terminal, status bar, keybindings, SecretStorage. Use a webview only where VS Code has no equivalent: the revision grid and graph, rich multi-field dialogs, settings pages, the interactive rebase grid, and Blame. |
| G2 | **Same core, same safety.** Auto-stash, force-with-lease, confirmations and abort paths come from core services; the extension shows them with VS Code modals (`showWarningMessage({ modal: true })`), and never bypasses them (CLAUDE.md rule 3). |
| G3 | **One host, many views.** One `ExtensionHost` composition root owns `WorkspaceService` and every `RepositorySession`; tree views, SCM, status bar, and all webviews read from it. Webviews never hold git state, only view state. |
| G4 | **Commands are the API.** Every action is a `gitext.*` command (palette, menus, keybindings, webview buttons and context menus all call commands), so the same action behaves the same everywhere and is testable from the integration harness. |
| G5 | **Multi-root and nested repos.** Every git repository in the workspace folders (and opened submodules/worktrees) gets its own session; the user picks the *active* repository (status bar + view title), mirroring desktop's "one module = one repo" rule. |
| G6 | **Remote-friendly.** `extensionKind: ["workspace"]`: in Remote-SSH, WSL and Dev Containers the extension runs next to the repository and uses that machine's `git`. Webview assets are loaded via `asWebviewUri`, so they work remotely too. |
| G7 | **House rules unchanged.** No inline conditions in JSX (convention §8), inline comments on non-trivial logic (§7.1), `undefined` not `null`, no `enum`, no default exports (except the `activate`/`deactivate` entry, which VS Code requires as named exports anyway), explicit `.js` imports, no secrets or repository content in logs (§13). |

## 5. Target architecture

```
VS Code window
┌───────────────────────────────────────────────────────────────────────────────────────────────┐
│ Activity bar: GitExt container                       Editor area                               │
│ ┌─────────────────────────────┐ ┌──────────────────────────────────────────────────────────┐ │
│ │ REPOSITORIES (tree)         │ │ "GitExt: Browse" webview panel (revision grid + graph,    │ │
│ │ BRANCHES / REMOTES / TAGS / │ │   filter bar, commit info, changed files, file tree)      │ │
│ │ STASHES / SUBMODULES /      │ │ Native diff editor  gitext://<repo>/<path>?ref=…          │ │
│ │ WORKTREES (TreeViews)       │ │ Dialog webview panels (commit, push, pull, clone, rebase…)│ │
│ │ COMMIT DETAILS (webview vw) │ │ Settings webview · Blame webview · Rebase todo editor     │ │
│ └─────────────────────────────┘ └──────────────────────────────────────────────────────────┘ │
│ SCM view: "GitExt" provider (Staged / Changes / Merge conflicts groups, input box, commit)     │
│ Status bar: repo · branch ↑↓ · operation in progress (Continue / Abort)                         │
└───────────────────────────────────────────────────────────────────────────────────────────────┘
        ▲ vscode API                                   ▲ postMessage (RpcMessage frames)
┌───────┴──────────────────────────────────────────────┴────────────────────────────────────────┐
│ Extension host (Node)  apps/vscode/src/host                                                    │
│  extension.ts  activate() → createExtensionHost(context)                                       │
│  composition/  adapters (@gitext/node + VS Code: SecretStorage, Memento, FileSystemWatcher,   │
│                askpass-via-Electron, terminal launcher, credential prompter, notifier)         │
│  repositories/ discovery (workspace folders, nested repos), active repo, RepositorySession map │
│  services/     service-map (protocol methods → core services), operation runner (progress,     │
│                output channel, cancel → AbortSignal, confirmations), command log               │
│  workbench/    commands, tree providers, SCM provider, content provider (gitext:), quick picks,│
│                status bar, context keys, file decorations, blame decorations, URI handler      │
│  webviews/     panel manager, CSP/html builder, PostMessageTransport, theme bridge             │
└──────────────────────────────────────────┬─────────────────────────────────────────────────────┘
                                           │ public exports only
          @gitext/core (services, git, features, engines) · @gitext/node · @gitext/protocol
                                           │
                                      system git ≥ 2.43
```

### 5.1 Package layout

```
apps/vscode/
├── package.json            ← extension manifest (contributes: commands, views, menus, keybindings, configuration)
├── esbuild.mjs             ← two bundles: host (node, cjs, external "vscode") and webview (browser, esm)
├── tsconfig.json  vitest.config.ts  .vscodeignore  README.md  CHANGELOG.md  LICENSE (GPL-3.0)
├── scripts/                ← check-isolation.mjs, gen-keybindings.mjs, gen-contributions-check.mjs
├── src/
│   ├── extension.ts        ← activate / deactivate only
│   ├── host/               ← Node side (may import vscode, node:*, @gitext/core, @gitext/node, @gitext/protocol)
│   ├── shared/             ← types + pure helpers used by both sides (no vscode, no node, no DOM)
│   └── webview/            ← React side (may import react, @gitext/react, @gitext/ui-dom, @gitext/tokens, @gitext/i18n)
└── test/
    ├── unit/               ← vitest; host logic with a `vscode` module fake; shared helpers
    ├── webview/            ← vitest + jsdom + Testing Library; webview screens over a fake transport
    ├── integration/        ← @vscode/test-cli (Mocha inside VS Code's extension host); real VS Code + fixture repos
    └── e2e/                ← Playwright `_electron` drives the real VS Code window (see Q6); `test/README.md` explains the four layers
```

Boundary rules added to `.dependency-cruiser.cjs` (V0-03, append-only):
`apps/vscode/src/webview` must not import `vscode`, `node:*` or `src/host`; `src/shared` must not import
`vscode`, `node:*`, React or `src/host`/`src/webview`; `src/host` must not import `src/webview` or React.

### 5.2 Key mechanisms

- **Transport.** `PostMessageTransport` implements `@gitext/protocol`'s `Transport` twice: host side over
  `webview.postMessage` / `onDidReceiveMessage`, webview side over `acquireVsCodeApi().postMessage` /
  `window.addEventListener("message")`. `serveServices` and `createRemoteServices` from `@gitext/protocol`
  are reused unchanged. Each panel has its own transport, and events are multicast by the host.
- **Service map.** `host/services/service-map.ts` is the VS Code counterpart of
  `apps/desktop/src/main/service-map.ts` (ported per I5, without the Electron-only methods). The webview's
  typed client contract lives in `src/shared/service-contract.ts`.
- **Native diff.** A `TextDocumentContentProvider` for the `gitext:` scheme serves file content at a ref,
  for the index (`:0`) and for conflict stages (`:1`/`:2`/`:3`), via core (`show`/`cat-file`
  commands). `vscode.diff(left, right, title)` opens it. Working-tree files use the real `file:` URI so
  they stay editable.
- **Line and hunk staging** from the diff editor: selected ranges → core `features/patches` →
  `StagingService` (`apply --cached`), like the desktop file viewer.
- **Operations.** Every mutating call runs through `OperationRunner`, which wraps it in
  `window.withProgress` (cancellable → `AbortSignal`). It streams output to the "GitExt" `LogOutputChannel`,
  shows core's confirmation requests as modal messages, and on success fires `repoChanged`, which refreshes
  the trees, SCM, status bar and open webviews.
- **Credentials.** A wrapping `GitRunner` (V1-03) replaces the askpass helper with one that runs VS Code's
  own Node (`process.execPath` + `ELECTRON_RUN_AS_NODE=1`). Prompts go to `showInputBox({ password })`, and
  remembered answers go to `context.secrets` (the `SecureStore` adapter).
- **Theme.** Webviews map `@gitext/tokens` roles onto `--vscode-*` CSS variables (`theme-bridge.css`).
  Graph lane colors keep GitExt's palette but adapt to light, dark and high contrast via
  `body.vscode-light|dark|high-contrast`.
- **Settings.** Core's `SettingsService` stays the source of truth for the ~316 GitExt settings (stored
  under `context.globalStorageUri`; the `GitExtensions.settings` import appears once core provides it,
  which is a master-plan gap). `contributes.configuration`
  holds only extension-host behaviour (views, decorations, auto-fetch, SCM provider on/off). Nothing is
  mirrored in two places.

Detailed contribution ids (commands, views, menus, context keys, settings) are in
[`contributions-spec.md`](contributions-spec.md).

## 6. Phases

| Phase | Goal | Gate (all required) | Cards |
|---|---|---|---|
| [**V0** Foundations](phase-v0-foundations.md) | ADR, scaffold, isolation guard, build, transport, test harnesses, spike | Extension activates in a dev host, opens a webview that calls `getRepoState` over the transport; unit + integration harness green; isolation check green; desktop suites unchanged | 7 |
| [**V1** Host engine](phase-v1-host-engine.md) | Composition root, adapters, repo discovery, service map, refresh, operation runner, credentials, command log | Integration tests: open a multi-root workspace, sessions created, fetch with a credential prompt answered through an InputBox, operation cancel works, no secret in logs | 8 |
| [**V2** Native workbench](phase-v2-native-workbench.md) | GitExt view container and trees, SCM provider, diff provider, line staging, status bar, quick picks, welcome/recents, URI handler | Daily loop entirely native: see changes → stage lines → commit → push → switch branch; integration tests per view | 10 |
| [**V3** Browse webview](phase-v3-browse-webview.md) | Webview infra + revision grid/graph, filters, commit info, changed files, file tree, find/go-to, grid context menu, blame, file history | Browse of a 100k-commit repo scrolls smoothly; every grid context-menu item reaches its command; webview tests green | 10 |
| [**V4** Operations & dialogs](phase-v4-operations-dialogs.md) | Commit dialog, remote ops, branch/tag/checkout/reset/merge, rebase + interactive todo, cherry-pick/revert, conflicts, stash, bisect/reflog/compare/grep, patches/notes/archive, submodules/worktrees/sparse, repo tools, in-progress banners | Every `feature-map.md` row assigned to a V4 card is reachable; integration tests for each flow against fixture repos | 13 |
| [**V5** Settings & integration](phase-v5-settings-integration.md) | Settings webview, VS Code configuration, keybindings, scripts, external tools/terminal, i18n, avatars, environment checklist, URI/CLI verbs | Every `feature-map.md` row assigned to a V5 card is reachable; keybinding generator test; settings round-trip test | 8 |
| [**V6** Packaging & QA](phase-v6-packaging-qa.md) | VSIX, CI, E2E, perf, a11y, remote dev, parity checklist, docs, publish | `vsce package` clean; CI green on win/mac/linux; checklist ticked; remote pass; Marketplace pre-release live | 8 |

Total: **64 cards.** Status board: [`STATUS.md`](STATUS.md).

Order: V0 first. V1 next (V1-01..03 unblock everything). After V1, **V2 and V3 run in parallel**. V4 needs
V2-03 (diff), V2-06 (pickers) and V3-01 (webview infra). V5 needs V1 and V3-01. V6 starts early with CI
(V6-02 after V0) and closes last.

```
V0-* ─► V1-01 ─► V1-02 ─┬─► V2-* (native)    ─┐
          V1-03 (askpass)┤                    ├─► V4-* (operations, dialogs) ─┐
          V1-04..08 ─────┴─► V3-* (webviews)  ─┘                              ├─► V6-* (QA, release)
                              V3-01 ──────────────► V5-* (settings, keys…) ───┘
```

## 7. Decisions and open questions

| # | Decision / question | Recommendation | Owner |
|---|---|---|---|
| D1 | UI approach | **Native first, webviews for what VS Code lacks** (G1) | decided in this plan |
| D2 | Built-in `vscode.git` | **Coexist.** GitExt registers its own SCM provider and view container. Setting `gitext.scm.enabled` (default `true`) lets users hide GitExt's SCM provider. We never disable `vscode.git` | decided (confirm) |
| D3 | Settings source of truth | Core `SettingsService` for GitExt settings, VS Code configuration only for extension-host behaviour (§5.2) | decided (confirm) |
| D4 | Sharing desktop renderer code | Port into `apps/vscode` (I5); consolidation into `ui-dom` is future master-plan work | decided by isolation rule |
| Q1 | Minimum VS Code version | `^1.101.0` (Electron 35, Node 22, matching the repo's `node >=22`); V0-02 spike confirms which Node the host reports, and lowers it if core runs on Node 20 | owner |
| Q2 | Extension id / publisher | `gitext.gitext` with display name **GitExt**; Marketplace publisher account and Open VSX namespace are human tasks (V6-08) | owner |
| Q3 | License | GPL-3.0, same as the repo (architect §2.2); Marketplace allows it. Confirm | owner |
| Q4 | Default keybindings | Few defaults that do not clash with VS Code (`contributions-spec.md` §5): everything else is unbound but available in Keyboard Shortcuts | owner |
| Q5 | Telemetry | None in v1 (respect `vscode.env.isTelemetryEnabled` if ever added) | owner |
| Q6 | Webview E2E tool | ~~`wdio-vscode-service`~~ **Playwright `_electron`** (the owner pointed V6-03 at the ViewDocs extension's suite, which uses it): the real window is driven through the page, plus a file-based control channel for what Playwright cannot reach. Host behaviour is covered by `@vscode/test-cli` integration tests, screens by webview component tests | decided |

## 8. Risks

| # | Risk | Mitigation |
|---|---|---|
| R1 | Askpass helper needs `node` on PATH (`@gitext/node` writes `#!/usr/bin/env node`) | V1-03 wraps the runner and uses `process.execPath` + `ELECTRON_RUN_AS_NODE=1` (what `vscode.git` does), without touching `@gitext/node` |
| R2 | Drift between desktop and ported VS Code UI/service-map | Port header with source commit (I5); `feature-map.md` lists every ported file; a periodic "drift sweep" card in V6; future consolidation (§9) |
| R3 | Core ESM + Node 22 targets vs extension host runtime | esbuild bundles to CJS for the host; V0-02 spike runs the core unit sample inside the extension host; Q1 sets `engines.vscode` |
| R4 | Webview performance for 100k+ commits (canvas grid, message volume) | Batched revision streaming (core already batches), virtualized grid (`ui-dom` `VirtualGrid`), transfer only visible windows + graph rows; perf card V6-04 |
| R5 | Confusion with the built-in Git extension (two SCM providers, two sets of decorations) | D2 setting; GitExt file decorations default off while `vscode.git` is enabled; clear naming ("GitExt") in every surface |
| R6 | VS Code API limits (no custom SCM input actions beyond menus, webview focus/keyboard quirks, no native 3-way merge API for custom providers) | Spikes inside cards (V2-04, V4-08); fall back to webview dialogs or external mergetool through core |
| R7 | Remote (SSH/WSL/containers) differences: paths, line endings, git version | `extensionKind: workspace`; integration run in a Dev Container in CI (V6-06); paths always through core `toGitPath` helpers |
| R8 | An isolation slip changes desktop behaviour | I7 CI guard; desktop unit + e2e re-run in each gate |
| R9 | Missing core features block a V-card (I4) | Feature map marks every row's core dependency; gaps filed early as master-plan cards (V0-01 lists known ones) |

## 9. Future work (not in this plan)

- **VS Code for the Web** via `IsoGitRepository` (needs master plan Phase 9: OPFS/isogit engine, CORS proxy).
- **Consolidate shared UI** (dialogs, grid, settings) into `@gitext/ui-dom` so desktop, web and VS Code
  render the same components. This changes desktop, so it belongs in the master plan.
- **Forge / CI / PR integration** once `features/forge` and `features/ci` exist in core.
- **Plugin API** (`@gitext/plugin-api`) contributions inside VS Code.
- **Agent mode:** connect the extension to a remote GitExt Agent (master plan Phase 7) instead of local git.

## 10. Definition of done for the whole plan

- [ ] Every card `done`; [`STATUS.md`](STATUS.md) current
- [ ] Every row of [`feature-map.md`](feature-map.md) is ✅ (or explicitly `n/a in VS Code` with a reason)
- [ ] [`../../review/vscode-feature-checklist.md`](../../review/vscode-feature-checklist.md) fully ticked on Windows, macOS, Linux, and in one Remote (SSH or Dev Container) session
- [ ] `pnpm check`, `pnpm boundaries`, `pnpm lint:render` green; `pnpm --filter @gitext/vscode test`, `test:integration` green in CI on three OSes
- [ ] **Isolation:** `git diff main…release-branch -- apps/desktop packages/*/src packages/*/package.json` is empty except for master-plan cards approved under I4; desktop unit + e2e suites unchanged and green
- [ ] VSIX installs in a clean VS Code with no Node on PATH, and fetch over HTTPS with a credential prompt works
- [ ] Docs: `apps/vscode/README.md` (Marketplace page), CHANGELOG, architect platform row, plan README row

## 11. Files in this folder

| File | Purpose |
|---|---|
| `README.md` (this) | Why, isolation contract, principles, architecture, phases, decisions, risks |
| [`feature-map.md`](feature-map.md) | Every desktop feature → VS Code surface → card → core dependency |
| [`contributions-spec.md`](contributions-spec.md) | Command ids, view ids, menus, context keys, settings, default keybindings |
| `phase-v0…v6-*.md` | Task cards |
| [`STATUS.md`](STATUS.md) | Status board (generated) |
| [`handoffs/`](handoffs/README.md) | Handoff notes per card |
