# Progress: desktop-parity implementation pass

This records what a single-session, direct-to-`main` implementation pass actually built, how it
maps to the phased plan in this directory, and — just as important — what it deliberately left out.
It is **not** a `STATUS.md` replacement: that board still reflects the card-by-card,
claim/PR/handoff process in `AGENT_PROTOCOL.md`, which this pass did not follow (it was asked to
commit directly to `main`). Rows in `STATUS.md` are left `todo` unless a card's scope was met
essentially as written; most of what follows reorganizes or reduces several cards at once, so
forcing it into individual card rows would overstate precision it doesn't have.

**Commits:** `b89c68a`..`d6d0f7a` on `main` (23 commits). Every commit message has the detailed
rationale for its slice; this file is the map across all of them. This pass was explicitly scoped
"desktop app first, web/mobile/server later" — everything below is `apps/desktop` plus the shared
`packages/*` it depends on; `apps/web`, `apps/mobile`, and `apps/server` do not exist yet.

---

## What exists and works

### `@gitext/core` — deep, tested, and verified against real git

- **`domain`**: `ObjectId`/`RelativePath` primitives, `GitRevision`/`GitRef`/`GitItemStatus`/
  `Remote`/`Submodule`/`Worktree`/`Stash`/`BlameLine`/`Conflict`/`GpgInfo`/`RepoState` models,
  branch-name normalization, detached-HEAD detection, repo-state operation gating.
- **`git`**: `ArgumentBuilder`/`GitArgumentBuilder` (argv **arrays**, never a shell — convention
  §11.1/§11.3), path utilities, `GitVersion` + feature gates, the command catalog (read/
  local-mutation/remote, including `reset`/`clean`/merge/rebase/cherry-pick/revert/bisect/
  submodule/worktree/sparse-checkout/archive/format-patch/gc/fsck/`credential fill`), output
  parsers (log, status porcelain v2, refs, diff, tree, blame, worktree, submodule, config,
  reflog, progress, credential), the execution layer (`runGit`, `CommandCache`, `stdin` and
  `InteractiveHooks` support for the askpass bridge), `GitModule`, and `CliGitRepository`.
- **`engines`**: the `GitRepository` interface + `EngineCapabilities` data, and `CliGitRepository`
  (full capability, including the `interactive` hook threaded through to `execute`/
  `fillCredential`). No `isogit` engine (that's Phase 8/9 scope).
- **`features`**: diff line model, revision graph lane layout, a revision filter → log-args
  builder, patch builder (line/hunk-level partial staging), a settings schema (appearance/theme,
  diff view, git behavior, destructive-action confirmations, locale/date-format — a **reduced**
  ~30-key schema, not the original's ~316; see below), repo history, a scripts engine (event
  hooks + token substitution), a hotkey keymap + resolver, and CLI-verb parsing
  (`browse|commit|push|pull|fetch|clone|settings [path]` for OS shell integration). Themes/
  external-links/forge/ci/analysis are **not implemented**.
- **`services`**: `RepoChangedBus`, `OperationService` (now takes an `interactive` hook per call),
  `RevisionService`, `RefsService`, `StatusMonitorService`, `CommitService`, `StagingService`
  (file-level and line/hunk-level via the patch builder), `BranchService`/`TagService`,
  `CheckoutService`, `StashService` (save/apply/pop/drop), `ResetService`/`CleanService`,
  `RemoteService` (fetch/pull/push/clone, all askpass-aware), `CredentialService` (wraps
  `git credential fill`), `MergeService`/`RebaseService`/`CherryPickService`/`RevertService`/
  `BisectService` (state machines with abort/continue/skip), `RepoToolsService` (submodules,
  worktrees, sparse checkout, archive, format-patch, gc/fsck), `SettingsService`,
  `ScriptsService`, `HotkeyService`, `RepoHistoryService`, `WorkspaceService`. **No separate
  `stores/` (zustand) layer** — service state/events are used directly; architect.md §4.1
  explicitly allows this as a later split.

**360 unit tests** in `packages/core` (`pnpm --filter @gitext/core test`), including
integration-style tests against a real temporary git repository — the `CliGitRepository`/
`GitModule` tests and the `packages/node` `NodeGitRunner` tests (11 tests, including two that
drive a real `git credential fill` through the askpass bridge) spawn real `git`, not just fakes.

### `@gitext/protocol` and `@gitext/react` — a reduced but real version of P1-40/41

A JSON-RPC-shaped `Transport`/`serveServices`/`createRemoteServices<T>`/`publishEvent` (works over
Electron IPC, and an in-process pair used by tests), and hooks (`useRevisions`, `useStatus`,
`useRefs`, `useSettings`, `useOperation`, `useRepoState`) that refetch on a pushed `repoChanged`
event. **Not yet implemented**: per-method zod schema validation (the design in architect.md §4.3
calls for one; this version trusts the caller), and a WebSocket transport (only Electron IPC and
in-process exist).

### `@gitext/node` — covers P2-02, including the askpass bridge

`NodeGitRunner` (now threads `stdin`/`InteractiveHooks` into the spawned process), `discoverGit`,
`iconvTextCodec`, `nodeFileSystem`, `NodeKeyValueStore`, `nodeProcessLauncher`, `nodeClock`, log
sinks, `PollingFileWatcher` (a polling stand-in for `@parcel/watcher`, which needs a native
binary), and the askpass bridge (`askpass-bridge.ts`: a local TCP loopback server + a generated
Node helper script wired as `GIT_ASKPASS`, proven against real `git credential fill`, not just
mocks). **Not implemented**: `NodePtyProvider` (needs `node-pty`).

### `apps/desktop` — a real, working app covering nearly all of desktop parity

Electron app: composition root, Electron-IPC `Transport`, contextIsolated/sandboxed preload, React
renderer, a native app menu (File/Edit/Repository/View/Window, with a macOS app-menu variant),
single-instance locking with CLI-verb dispatch on a second launch, and an `electron-builder`
config (AppImage/nsis/dmg).

**Verified end to end with Playwright driving the real built app against real temporary git
repositories and real local remotes** (`apps/desktop/e2e/*.test.ts` — 12 files, 33 tests):

- `smoke.test.ts` — open a repo, browse a flat commit list, stage/unstage, commit.
- `remote-ops.test.ts` — fetch/pull/push, branch create/checkout, stash save/pop.
- `askpass-credential-bridge.test.ts` — a real `git fetch` against a local Basic-Auth smart-HTTP
  remote, driven entirely through the credential-prompt modal (username, then password).
- `diff-viewer.test.ts` — unified diff rendering for a selected file/commit.
- `graph.test.ts` — revision graph canvas rendering alongside the commit list.
- `line-staging.test.ts` — stage only the checked lines of a hunk, leaving the rest unstaged.
- `merge-conflict.test.ts` — merge banner, conflict list, resolve-and-continue to a completed merge.
- `bisect-reflog-history.test.ts` — bisect start/mark-good/mark-bad to the culprit commit, plus
  reflog/file-history/blame panels.
- `tools-panel.test.ts` — worktree add/remove, sparse checkout, `.gitignore` editing, gc/fsck.
- `danger-zone.test.ts` — reset --hard, clean, and drop-stash, each behind a confirmation dialog
  that can be cancelled without effect or confirmed to actually run.
- `settings-theme.test.ts` — the settings panel, live theme switching, and settings persisting
  across a reload.
- `scripts-hotkeys.test.ts` — a user-defined script that runs and writes a file, and the default
  F5-fetches hotkey firing without the toolbar button.

Cherry-pick/revert/rebase, submodule add/update/sync, archive/format-patch export, and the native
menu/CLI-verb/second-instance paths are wired through the same service layer these tests exercise
but don't each have their own dedicated E2E test — see "Suggested next steps" below.

---

## What's deliberately not built (and why)

These are scope cuts, not oversights. Each is a real, sizeable piece of future work:

| Area | Plan phase | Why deferred |
|---|---|---|
| Full ~316-key settings schema + `GitExtensions.settings` XML import | P1-29/30 | The ~30-key schema covers appearance/diff/confirmations/locale; porting the full Contract schema is its own multi-hour task |
| Full 56-color theme palette + 30-language i18n catalog | P6-06/07 | The theme/i18n *wiring* (CSS custom properties, a locale-aware `t()`) is real; only the exhaustive key/color/language coverage is reduced — documented inline in `features/settings/schema.ts` |
| `@parcel/watcher`, `node-pty` | P2-02 | Native-module dependencies; the polling watcher is a correct if coarser stand-in |
| Per-method zod schema validation on the protocol transport | P1-40 | The transport trusts the caller (both ends are this app's own code); a real multi-client agent/web surface would need it |
| Code signing, notarization, branded app icons | P6-20/21/23 | Needs human-held certificates/Apple-Microsoft credentials and a design asset a container can't produce; `electron-builder.yml` is otherwise real and produces a working unsigned build (verified: packaged and launched in this session) |
| Agent (`apps/server`), web, mobile | P7/P8/P9 | Explicitly sequenced after desktop parity in architect.md §16 — this is the next work |
| Submodule as a git submodule (`P0-01`), GitHub branch protection (`P0-02`) | P0 | Both need the owner's GitHub account/decisions, not code |
| Full `@gitext/core/testing` contract-suite + fixture-export pipeline from the original's C# tests | P0-11, P1-26 | Tests here were written directly against expected git output instead; faithful but not literally fixture-ported |
| Dedicated E2E coverage for cherry-pick/revert/rebase, submodule add/update/sync, archive export, native-menu clicks, and the CLI-verb/second-instance launch path | P5/P6 | These run through the same services `merge-conflict.test.ts`/`tools-panel.test.ts` exercise (and, for CLI verbs, `packages/core`'s `parseCliArgs` unit tests) but aren't each independently driven through the UI yet |

---

## Suggested next steps, in priority order

1. **Web app (`apps/web`)** — per the explicit "desktop first, then web" sequencing this pass
   followed, this is next. `@gitext/protocol`'s transport is IPC-shaped but not IPC-specific;
   a WebSocket transport plus a server-side `GitRepository` (agent process) is the main new work.
2. **Agent (`apps/server`)** — the transport/service layer this pass built was designed to be
   host-agnostic; a real HTTP/WebSocket server hosting `@gitext/core` services is the natural
   next step and likely shares most of its code with the web app's backend.
3. **Mobile (`apps/mobile`)** — architect.md §16 sequences this after web; likely thin-client
   against the same agent server rather than an on-device `isogit` engine.
4. **Fill the desktop scope cuts above** — the full settings/theme/i18n catalogs, code
   signing/icons (needs a human), and the remaining E2E coverage gaps — as time allows, since
   none of them block moving to the next platform.
