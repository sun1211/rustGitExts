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

**Renderer rebuild (2026-09-25, second pass).** The first renderer was a tab-based MVP. It was
replaced by a UI that follows the original WinForms layout ([`original-ui-layout-reference.md`](original-ui-layout-reference.md)):
menu strip, standard and filter toolbars, left panel (repo objects tree), revision grid with graph,
lower pane (Commit / Diff / File tree), banners for in-progress operations, ~60 dialogs, a settings
dialog with a page tree, and a dashboard. Reusable controls live in `packages/ui-dom`
(`MenuStrip`, `ToolStrip`, `SplitContainer`, `TabControl`, `TreeView`, `VirtualGrid`, `ListBox`,
`Dialog`, form controls, icons). Per-surface status: [`phase-6-ui-migration-gap-analysis.md`](phase-6-ui-migration-gap-analysis.md).
Core additions made for it: branch tracking (ahead/behind), config entries, grep and fsck parsers,
interactive-rebase todo files, revision links, settings registry, hotkey scopes, repo-history
categories, plus a command log (a logging runner wrapper in main).

**Verified end to end with Playwright driving the real built app against real temporary git
repositories and real local remotes** (`apps/desktop/e2e/*.test.ts`: 8 files, 64 tests; run
`pnpm --filter @gitext/desktop test:e2e`, which needs a display, e.g. `xvfb-run` on Linux). These
replace the first pass's 12 files, which drove the old UI:

- `browse.test.ts` (13): open a repo, revision grid and graph, selection, commit info, diff and
  file tree, compare two commits, filters and quick search, left-panel tree.
- `commit.test.ts` (7): commit dialog: stage/unstage, amend, message history, commit and push.
- `branches-tags.test.ts` (9): create/rename/delete branch, checkout, tags, merge, reset, discard.
- `remote.test.ts` (7): remotes manager, fetch (Pull split button), pull dialog, push dialog
  (branch and tags), delete remote branch, clone from the Start menu.
- `history-operations.test.ts` (8): stash, cherry-pick, revert, merge conflict resolution from the
  banner, abort merge, interactive rebase (drop), bisect, reflog.
- `repo-tools.test.ts` (5): `.gitignore` editor, add files, cleanup, worktrees, sparse checkout.
- `settings-dashboard.test.ts` (13): settings tree/search/persistence/cancel, theme, scripts,
  hotkeys page, revision links in commit info, dashboard recent/filter/pin/reopen.
- `credentials.test.ts` (2): a real `git fetch` against a local Basic-Auth smart-HTTP remote,
  driven through the credential prompt (username, masked password) and its cancel path.

Unit tests: `packages/core` 380, `packages/ui-dom` 15, plus protocol/node/react. `pnpm check`,
`pnpm lint:render` and `pnpm boundaries` are clean.

Submodule, archive, verify, patches, grep, file history, blame and init dialogs are wired through
the same services but do not yet have their own E2E tests.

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
| Dedicated E2E coverage for submodules, archive, verify, patches, grep, file history/blame, init, native-menu clicks, and the CLI-verb/second-instance launch path | P5/P6 | These run through services that are unit-tested (for CLI verbs, `parseCliArgs`) but aren't each independently driven through the UI yet |
| Embedded console (xterm.js + node-pty), plugins, forge, CI, avatars beyond initials, i18n catalog extraction, first-run wizard, built-in 3-way merge view | P6 | See the "Not part of renderer scope" and next-steps sections of the gap analysis |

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
