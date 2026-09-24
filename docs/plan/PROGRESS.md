# Progress: first implementation pass

This records what a single-session, direct-to-`main` implementation pass actually built, how it
maps to the phased plan in this directory, and — just as important — what it deliberately left out.
It is **not** a `STATUS.md` replacement: that board still reflects the card-by-card,
claim/PR/handoff process in `AGENT_PROTOCOL.md`, which this pass did not follow (it was asked to
commit directly to `main`). Rows in `STATUS.md` are left `todo` unless a card's scope was met
essentially as written; most of what follows reorganizes or reduces several cards at once, so
forcing it into individual card rows would overstate precision it doesn't have.

**Commits:** `b89c68a`..`f6ced23` on `main` (11 commits). Every commit message has the detailed
rationale for its slice; this file is the map across all of them.

---

## What exists and works

### `@gitext/core` — deep, tested, and verified against real git

- **`domain`**: `ObjectId`/`RelativePath` primitives, `GitRevision`/`GitRef`/`GitItemStatus`/
  `Remote`/`Submodule`/`Worktree`/`Stash`/`BlameLine`/`Conflict`/`GpgInfo`/`RepoState` models,
  branch-name normalization (ported rule-by-rule from `GitBranchNameNormaliser`), detached-HEAD
  detection, repo-state operation gating. Roughly covers plan cards P1-01..05.
- **`git`**: `ArgumentBuilder`/`GitArgumentBuilder` (argv **arrays**, never a shell — a deliberate
  deviation from the original's shell-quoted string, see convention §11.1/§11.3), path utilities,
  `GitVersion` + feature gates, the command catalog (read/local-mutation/remote — covers most but
  not all of Appendix B), output parsers (log, status porcelain v2, refs, diff, tree, blame,
  worktree, submodule, config, reflog, progress), the execution layer (`runGit`, `CommandCache`),
  `GitModule`, and `CliGitRepository`. Roughly covers P1-06..26, minus P1-17 (patch
  parser/builder — not implemented) and the `sha256`/isogit-specific pieces of P1-25.
- **`engines`**: the `GitRepository` interface + `EngineCapabilities` data, and `CliGitRepository`
  (full capability). No `isogit` engine (that's Phase 8/9 scope).
- **`features`**: graph lane layout (a simplified from-scratch port, not the original's full
  lane-sharing/color-slot algorithm), a revision filter → log-args builder, a **reduced**
  app-settings schema (roughly 8 keys, not the original's ~316 — see "What's deliberately not
  built" below), and recent/favorite repository history. Covers a slice of P1-27..33; scripts,
  hotkeys, themes, external-links, forge, ci, analysis, cli-verbs, rebase-todo, and patches are
  **not implemented**.
- **`services`**: `RepoChangedBus`, `OperationService`, `RevisionService`, `RefsService`,
  `StatusMonitorService`, `CommitService`, `StagingService` (file-level only), `BranchService`/
  `TagService`, `CheckoutService`, `StashService`, `ResetService`/`CleanService`, `RemoteService`,
  `SettingsService`, `RepoHistoryService`, `WorkspaceService`. Covers a slice of P1-35..39 plus
  much of Phase 3/4's service-layer cards. **No separate `stores/` (zustand) layer** — service
  state/events are used directly; architect.md §4.1 explicitly allows this as a later split.
  Conflict/Merge/Rebase/CherryPick/Revert services (Phase 5 state machines) are **not built**.

**256 unit tests** in `packages/core`, including integration-style tests against a real temporary
git repository (see `packages/core` — the `CliGitRepository`/`GitModule` tests and the
`packages/node` `NodeGitRunner` tests spawn real `git`, not just fakes).

### `@gitext/protocol` and `@gitext/react` — a reduced but real version of P1-40/41

A JSON-RPC-shaped `Transport`/`serveServices`/`createRemoteServices<T>` (works over Electron IPC,
and an in-process pair used by tests), and hooks (`useRevisions`, `useStatus`, `useRefs`,
`useSettings`, `useOperation`) that refetch on a pushed `repoChanged` event. **Not yet implemented**:
per-method zod schema validation (the design in architect.md §4.3 calls for one; this version
trusts the caller), and a WebSocket transport (only Electron IPC and in-process exist).

### `@gitext/node` — covers P2-02's core, not all of it

`NodeGitRunner`, `discoverGit`, `iconvTextCodec`, `nodeFileSystem`, `NodeKeyValueStore`,
`nodeProcessLauncher`, `nodeClock`, log sinks, and `PollingFileWatcher` (a polling stand-in for
`@parcel/watcher`, which needs a native binary). **Not implemented**: `NodePtyProvider`
(needs `node-pty`), `SecureStore`/`CredentialPrompter` (the askpass bridge).

### `apps/desktop` — a real, working MVP, not full parity

Electron app: composition root, Electron-IPC `Transport`, contextIsolated/sandboxed preload, React
renderer. **Verified end to end with Playwright driving the real built app against real temporary
git repositories and a real local bare remote** (`apps/desktop/e2e/*.test.ts`, 7 tests): open a
repo, browse a flat commit list, see branches/tags, see working-tree status, stage/unstage,
commit, fetch/pull/push, create-and-checkout a branch, checkout by clicking a branch name, stash
and pop.

This is an early slice of Phase 2/3/4, not those phases' gates: no revision graph rendering (the
core `features/graph` layout exists; nothing draws it), no diff viewer, no line/hunk staging, no
dialogs for reset/clean/tag/cherry-pick/revert, no credential-prompt UI, no settings UI, no
themes/i18n, no menus/OS integration, no installers.

---

## What's deliberately not built (and why)

These are scope cuts made explicitly to reach a working end-to-end product in one session, not
oversights. Each is a real, sizeable piece of future work:

| Area | Plan phase | Why deferred |
|---|---|---|
| Full ~316-key settings schema + `GitExtensions.settings` XML import | P1-29/30 | The reduced 8-key schema was enough to prove the settings service pattern; porting the full Contract schema is its own multi-hour task |
| Line/hunk staging (`features/patches`) | P1-17, P3-02 | Needs careful patch-building + `git apply --check` safety logic; file-level staging covers the common case |
| Scripts, hotkeys, themes, i18n, external-links, forge, CI-status, analysis plugins | P1-* / P6-* | Each is a self-contained subsystem; none block the core git workflow |
| Revision graph rendering, Monaco diff viewer, canvas grid | P2-08/09/14 | `features/graph`'s data model exists; only the renderer is missing |
| Conflict/Merge/Rebase/CherryPick/Revert services + UI | P5-* | State machines with real safety-policy complexity; out of scope for a first pass |
| Askpass credential bridge | P4-01 | Needs a helper process + IPC/socket design; `GIT_TERMINAL_PROMPT=0` at least prevents hangs meanwhile |
| `@parcel/watcher`, `node-pty` | P2-02 | Native-module dependencies; the polling watcher is a correct if coarser stand-in |
| Submodules, worktrees UI, sparse checkout | P5-13/14/15 | Core service methods exist (`GitModule.getSubmodules`/`getWorktrees`); no UI |
| Agent (`apps/server`), web, mobile | P7/P8/P9 | Explicitly sequenced after desktop parity in architect.md §16 |
| Installers, code signing, OS integration | P6-20/21/23 | Needs human-held certificates (plan README D8) and per-OS builds this container can't produce |
| Submodule as a git submodule (`P0-01`), GitHub branch protection (`P0-02`) | P0 | Both need the owner's GitHub account/decisions, not code |
| Full `@gitext/core/testing` contract-suite + fixture-export pipeline from the original's C# tests | P0-11, P1-26 | Tests here were written directly against expected git output instead; faithful but not literally fixture-ported |

---

## Suggested next steps, in priority order

1. **Diff viewer + revision graph rendering** — the highest-value UI gap; both have working data
   models already (`getDiff`, `features/graph`).
2. **Line/hunk staging** — the most-used feature the current file-level staging can't do.
3. **Settings/scripts/hotkeys/themes** — needed before this stops looking like a developer tool.
4. **Askpass bridge** — needed for any remote that isn't already cached/agent-authenticated.
5. Then Phase 5 (merge/rebase/conflicts), Phase 6 (parity release), and the platforms after it, in
   the order architect.md §16 lays out.
