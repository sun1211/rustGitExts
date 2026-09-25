# Status board

One row per task card. Change **only your row** (AGENT_PROTOCOL §6). Status values: `todo`, `in-progress`, `blocked`, `in-review`, `done`, `dropped`.

**2026-09-25:** a single-session, direct-to-`main` pass (commits `b89c68a`..`d6d0f7a`) implemented
most of desktop parity (Phases 0-6's desktop-relevant scope) without following the claim/PR/
handoff process below, per an explicit request to commit directly and to complete the desktop app
before starting web/mobile/server. See [`PROGRESS.md`](PROGRESS.md) for what actually exists,
tested and verified against real git — it's organized differently from these cards (several are
merged, reduced, or restructured), so rows below are left `todo` except where a card's scope was
met essentially as written. Read `PROGRESS.md` before picking up work here to avoid redoing it.
For a per-dialog/per-control ✅/🟡/❌ mapping of every original Windows UI surface against the
current `apps/desktop` renderer, see
[`phase-6-ui-migration-gap-analysis.md`](phase-6-ui-migration-gap-analysis.md). For the exact
original layout (containers, docking, sizes, menus/toolbars, grid columns, every settings-page
control) behind each of those, see
[`original-ui-layout-reference.md`](original-ui-layout-reference.md).

**Later on 2026-09-25:** the renderer was rebuilt to follow the original WinForms layout (new
`packages/ui-dom`, ~60 dialogs, settings dialog, dashboard) with 64 E2E tests. That covers most of
P2-04..17, P3-03..13, P3-16, P4-01..09, P5-01..14 and P6-01, P6-02, P6-06, P6-07, P6-11 in
substance, but rows stay `todo` for the reason above. The live ✅/🟡/❌ state is in the gap
analysis. Not built: P6-05, P6-09 (catalog), P6-10 (real providers), P6-12..19, P6-20..25, P5-03.

Regenerate after adding/editing cards: `python3 docs/plan/01-master-parity/tools/gen_status.py` (keeps Status/Owner/PR/Notes).

| Phase | Tasks |
|---|---|
| 0 | 16 |
| 1 | 42 |
| 2 | 21 |
| 3 | 18 |
| 4 | 11 |
| 5 | 20 |
| 6 | 25 |
| 7 | 10 |
| 8 | 13 |
| 9 | 6 |
| **Total** | **182** |

## phase-0-foundations

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| P0-01 | Pin the original as a git submodule | INFRA | S | human | — | todo |  |  |  |
| P0-02 | GitHub repository, protections, templates | INFRA | S | human + local-any | — | todo |  |  |  |
| P0-03 | Workspace scaffold (pnpm, turbo, TS base, editor config) | INFRA | M | any | — | done |  | b89c68a |  |
| P0-04 | ESLint + Prettier, including the §8 "no inline conditions" rule | INFRA | M | any | P0-03 | todo |  |  |  |
| P0-05 | dependency-cruiser boundaries (packages + core layers) | INFRA | S | any | P0-03 | todo |  |  |  |
| P0-06 | Package skeletons with exports, tsconfig, vitest | INFRA | M | any | P0-03 | done |  | b89c68a | node package added later too |
| P0-07 | Core multi-runtime test harness (browser + Hermes) | INFRA | M | local-any | P0-06 | todo |  |  |  |
| P0-08 | CI workflows (GitHub Actions) | INFRA | M | any | P0-04, P0-05, P0-06, P0-07 | todo |  |  |  |
| P0-09 | Docs: index, ADRs 0001–0016, roadmap, CLAUDE.md / AGENTS.md | DOCS | M | any | — | todo |  |  |  |
| P0-10 | Platform README stubs | DOCS | S | any | — | todo |  |  |  |
| P0-11 | Fixture export pipeline from the original + git recorder | DATA | L | local-any | P0-01, P0-06 | todo |  |  |  |
| P0-12 | Spike S1: grid + graph + Monaco performance in Electron | QA | L | local-mac and local-win | P0-03 | todo |  |  |  |
| P0-13 | Spike S4: askpass bridge on macOS + Windows | QA | M | local-mac and local-win | P0-03 | todo |  |  |  |
| P0-14 | Spike S2: isomorphic-git on Hermes (non-blocking) | QA | M | local-any | P0-03 | todo |  |  |  |
| P0-15 | Spike S3: agent protocol streaming (non-blocking, before Phase 7) | QA | M | any | P0-03 | todo |  |  |  |
| P0-16 | Icon and asset import tool | DATA | S | any | P0-01, P0-06 | todo |  |  |  |

## phase-1-core-engine

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| P1-01 | Domain primitives: ObjectId, brands, assertNever, RelativePath | CORE-D | S | any | P0-06 | todo |  |  |  |
| P1-02 | Domain models | CORE-D | L | any | P1-01 | todo |  |  |  |
| P1-03 | Domain rules: branch names, ref format, gating | CORE-D | M | any | P1-02 | todo |  |  |  |
| P1-04 | Errors, log facade, redaction | CORE-D | S | any | P0-06 | todo |  |  |  |
| P1-05 | Capability interfaces + test fakes + contract-suite skeletons | CORE-D | M | any | P0-06 | todo |  |  |  |
| P1-06 | ArgumentBuilder + quoting | CORE-G | M | any | P0-06 | todo |  |  |  |
| P1-07 | Path utilities | CORE-G | S | any | P0-06 | todo |  |  |  |
| P1-08 | GitVersion + feature gates | CORE-G | S | any | P0-06 | todo |  |  |  |
| P1-09 | Command catalog A: read commands | CORE-G | M | any | P1-06, P1-02 | todo |  |  |  |
| P1-10 | Command catalog B: local mutations | CORE-G | L | any | P1-06, P1-02 | todo |  |  |  |
| P1-11 | Command catalog C: remote + repository commands | CORE-G | M | any | P1-06 | todo |  |  |  |
| P1-12 | Log parser (RevisionReader port) | CORE-G | L | any | P1-02, P0-11 | todo |  |  |  |
| P1-13 | Status porcelain v2 + diff name-status parsers | CORE-G | M | any | P1-02, P0-11 | todo |  |  |  |
| P1-14 | Refs + remotes parsers, filtered refs provider | CORE-G | M | any | P1-02 | todo |  |  |  |
| P1-15 | Tree, ls-files stage, worktree, submodule-status parsers | CORE-G | M | any | P1-02 | todo |  |  |  |
| P1-16 | Blame, describe, GPG parsers | CORE-G | M | any | P1-02 | todo |  |  |  |
| P1-17 | Patch parser and patch builder (partial staging foundation) | CORE-G | L | any | P1-02, P0-11 | todo |  |  |  |
| P1-18 | Diff line model, line numbers, word highlight, ANSI | CORE-F | M | any | P1-02 | todo |  |  |  |
| P1-19 | Config, progress, reflog, misc parsers | CORE-G | M | any | P1-02 | todo |  |  |  |
| P1-20 | Execution layer: runGit, decode, cache, env, cancellation | CORE-G | M | any | P1-05, P1-06, P1-04, P1-08 | todo |  |  |  |
| P1-21 | GitModule 1: identity, state, refs, revisions | CORE-G | L | any | P1-20, P1-09, P1-12, P1-14 | todo |  |  |  |
| P1-22 | GitModule 2: status, diff, content, tree, blame, grep | CORE-G | L | any | P1-20, P1-09, P1-13, P1-15, P1-16, P1-18 | todo |  |  |  |
| P1-23 | GitModule 3: config, remotes, submodules, worktrees, stashes | CORE-G | M | any | P1-20, P1-14, P1-15, P1-19 | todo |  |  |  |
| P1-24 | GitModule 4: staging and local mutations helpers | CORE-G | M | any | P1-20, P1-10, P1-17 | todo |  |  |  |
| P1-25 | GitRepository interface + CliGitRepository engine + capabilities | CORE-G | M | any | P1-21..24 | todo |  |  |  |
| P1-26 | Contract suite + real-git integration tests (3 OS) | QA | L | local-any | P1-25 | todo |  |  |  |
| P1-27 | Revision graph lane layout (port) | CORE-F | L | any | P1-01, P1-02 | todo |  |  |  |
| P1-28 | Revision filter model → log args | CORE-F | M | any | P1-06, P1-09 | todo |  |  |  |
| P1-29 | Settings schema (generated) + settings store | CORE-F | L | any | P0-11 | todo |  |  |  |
| P1-30 | `GitExtensions.settings` XML import/export | CORE-F | M | any | P1-29 | todo |  |  |  |
| P1-31 | Repository history (recent/favorites) + XML import | CORE-F | M | any | P1-29 | todo |  |  |  |
| P1-32 | Tokens + theme CSS codec | DATA | M | any | P0-06, P0-01 | todo |  |  |  |
| P1-33 | i18n: XLIFF import → per-feature catalogs | DATA | M | any | P0-06, P0-01, ADR 0016 | todo |  |  |  |
| P1-34 | CLI verbs parser | CORE-F | S | any | P1-01 | todo |  |  |  |
| P1-35 | Services foundation: RepoChangedBus, events, stores kit | CORE-S | S | any | P1-05 | todo |  |  |  |
| P1-36 | OperationService (the process-dialog model) | CORE-S | M | any | P1-25, P1-35 | todo |  |  |  |
| P1-37 | WorkspaceService + RepositorySession | CORE-S | M | any | P1-25, P1-31, P1-35 | todo |  |  |  |
| P1-38 | RevisionService + RefsService | CORE-S | L | any | P1-25, P1-27, P1-28, P1-35 | todo |  |  |  |
| P1-39 | StatusMonitorService | CORE-S | M | any | P1-25, P1-35 | todo |  |  |  |
| P1-40 | `@gitext/protocol`: schema DSL, client proxy, host, in-process + MessagePort transports | PROTO | L | any | P1-36..39, P0-15 | todo |  |  |  |
| P1-41 | `@gitext/react`: provider + base hooks | PROTO | M | any | P1-40 | todo |  |  |  |
| P1-42 | Core API docs + migration-map update | DOCS | S | any | P1-41 | todo |  |  |  |

## phase-2-desktop-browse

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| P2-01 | Desktop app scaffold (electron-vite, security baseline) | DESK | M | local-any | P0-08 | todo |  |  |  |
| P2-02 | `@gitext/node` adapters package (ADR 0015) | NODE | L | local-any | P1-05, P1-26 | todo |  |  |  |
| P2-03 | Composition root, boot, IPC transport, `window.gitext` | DESK | L | local-any | P2-01, P2-02, P1-40 | todo |  |  |  |
| P2-04 | Renderer app shell: providers, theme, i18n, routing, windows | UI | M | any | P2-03, P1-41, P1-32, P1-33 | todo |  |  |  |
| P2-05 | Menus (native macOS menu bar; Windows in-window menu) + command registry | DESK + UI | M | local-mac and local-win | P2-03, P2-04 | todo |  |  |  |
| P2-06 | UI primitives kit | UI | L | any | P2-04, P0-16 | todo |  |  |  |
| P2-07 | Dashboard (no repo open) | UI | M | any | P2-06, P1-37, P1-31 | todo |  |  |  |
| P2-08 | Revision grid: data, virtual rows, columns, selection | UI | L | local-any | P2-06, P1-38, P1-41 | todo |  |  |  |
| P2-09 | Graph renderer (canvas) | UI | L | local-any | P2-08, P1-27 | todo |  |  |  |
| P2-10 | Ref labels, artificial rows, highlighting | UI | M | any | P2-08 | todo |  |  |  |
| P2-11 | Filters toolbar, revision filter dialog, quick search, go-to-commit | UI | M | any | P2-08, P1-28 | todo |  |  |  |
| P2-12 | Left panel (RepoObjectsTree) read-only | UI | L | any | P2-06, P1-38 | todo |  |  |  |
| P2-13 | Commit info panel | UI | M | any | P2-06, P1-38 | todo |  |  |  |
| P2-14 | Diff tab: file list + Monaco diff viewer | UI | L | local-any | P2-06, P1-22, P1-18 | todo |  |  |  |
| P2-15 | File tree tab | UI | M | any | P2-06, P1-22 | todo |  |  |  |
| P2-16 | Live status: watcher → badge, artificial rows, focus refresh | DESK + UI | S | local-any | P2-03, P1-39, P2-10 | todo |  |  |  |
| P2-17 | Git command log window + operation panel (read-only) | UI | S | any | P1-36, P2-06 | todo |  |  |  |
| P2-18 | CLI verbs, single instance, open-from-argv | DESK | S | local-mac and local-win | P2-03, P1-34 | todo |  |  |  |
| P2-19 | Desktop E2E harness + browse scenarios | QA | M | local-mac and local-win | P2-07..15 | todo |  |  |  |
| P2-20 | Performance job | QA | S | local-any | P2-09 | todo |  |  |  |
| P2-21 | Phase-2 docs + migration map update | DOCS | S | any | P2-19 | todo |  |  |  |

## phase-3-commit-local-ops

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| P3-01 | CommitService + commit-message features | CORE-S + CORE-F | L | any | P1-36, P1-10, P1-24 | todo |  |  |  |
| P3-02 | StagingService (file / hunk / line) | CORE-S | M | any | P1-17, P1-24, P1-36 | todo |  |  |  |
| P3-03 | Commit dialog UI | UI | L | local-any | P3-01, P3-02, P3-05, P2-14 | todo |  |  |  |
| P3-04 | Message editor: spell check + auto-completion | UI | M | any | P3-03 | todo |  |  |  |
| P3-05 | Operation panel (FormProcess equivalent) | UI | M | any | P1-36, P2-06, P1-18 | todo |  |  |  |
| P3-06 | Confirmations policy + confirm dialog | CORE-S + UI | S | any | P1-29, P2-06 | todo |  |  |  |
| P3-07 | BranchService + create/rename/delete dialogs | CORE-S + UI | M | any | P1-36, P1-03, P3-06 | todo |  |  |  |
| P3-08 | CheckoutService + checkout branch/revision dialogs | CORE-S + UI | M | any | P1-36, P3-10, P3-06 | todo |  |  |  |
| P3-09 | TagService + create/delete tag dialogs | CORE-S + UI | S | any | P1-36 | todo |  |  |  |
| P3-10 | StashService + stash dialog + toolbar/left-panel stash actions | CORE-S + UI | M | any | P1-36, P1-10 | todo |  |  |  |
| P3-11 | Reset & clean: services + dialogs | CORE-S + UI | M | any | P1-36, P3-06 | todo |  |  |  |
| P3-12 | Cherry-pick + revert: services + dialogs | CORE-S + UI | M | any | P1-36 | todo |  |  |  |
| P3-13 | Grid + left-panel context menus (local actions) | UI | M | any | P3-07..12, P2-12 | todo |  |  |  |
| P3-14 | Scripts engine (core) | CORE-F + CORE-S | M | any | P1-29, P1-30, P1-36 | todo |  |  |  |
| P3-15 | Hotkeys (core keymaps + renderer dispatch) | CORE-F + UI | M | any | P2-05, P1-29 | todo |  |  |  |
| P3-16 | Init repo + .gitignore / info/exclude / .gitattributes / .mailmap editors | CORE-S + UI | M | any | P1-36, P2-06 | todo |  |  |  |
| P3-17 | Phase-3 E2E suite | QA | M | local-mac and local-win | P3-03, P3-07..13 | todo |  |  |  |
| P3-18 | Phase-3 docs + migration map | DOCS | S | any | P3-17 | todo |  |  |  |

## phase-4-remote-ops

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| P4-01 | Askpass bridge + CredentialService + prompt UI | NODE + CORE-S + UI | L | local-mac and local-win | P0-13, P2-03, P1-36 | todo |  |  |  |
| P4-02 | Credential helper detection + SSH checks (checklist items) | CORE-F | S | any | P1-23 | todo |  |  |  |
| P4-03 | RemoteService: fetch + toolbar pull split button | CORE-S + UI | M | any | P4-01, P1-11 | todo |  |  |  |
| P4-04 | Pull dialog (merge / rebase / fetch-only, auto-stash) | CORE-S + UI | M | any | P4-03, P3-10 | todo |  |  |  |
| P4-05 | Push dialog (single / all / tags / multi, force-with-lease) | CORE-S + UI | L | any | P4-01, P1-11, P3-06 | todo |  |  |  |
| P4-06 | Clone dialog | CORE-S + UI | M | any | P4-01 | todo |  |  |  |
| P4-07 | Remotes dialog | CORE-S + UI | M | any | P1-23 | todo |  |  |  |
| P4-08 | Ahead/behind + delete remote branch | UI + CORE-S | S | any | P1-21, P2-12 | todo |  |  |  |
| P4-09 | Commit & Push, add upstream remote, push/delete remote tags | UI + CORE-S | S | any | P4-05, P3-03, P3-09 | todo |  |  |  |
| P4-10 | PuTTY support (Windows only, optional) | NODE + CORE-F | M | local-win | P4-01, P4-07 | todo |  |  |  |
| P4-11 | Phase-4 E2E + test remotes infrastructure | QA | M | local-mac and local-win | P4-03..09 | todo |  |  |  |

## phase-5-advanced-history

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| P5-01 | Repo-state banners + operation gating in UI | UI | S | any | P1-21, P1-03 | todo |  |  |  |
| P5-02 | ConflictService + resolve-conflicts dialog + mergetool presets | CORE-S + CORE-F + UI | L | local-any | P1-24, P3-05, P2-14 | todo |  |  |  |
| P5-03 | Built-in 3-way merge view | UI | M | local-any | P5-02 | todo |  |  |  |
| P5-04 | MergeService + merge dialog | CORE-S + UI | M | any | P5-02, P1-10 | todo |  |  |  |
| P5-05 | RebaseService (state machine) + rebase dialog | CORE-S + UI | L | any | P5-02, P1-10 | todo |  |  |  |
| P5-06 | Interactive rebase todo editor + reword/edit/fixup | CORE-F + NODE + UI | L | local-any | P5-05 | todo |  |  |  |
| P5-07 | Bisect | CORE-S + UI | M | any | P1-10, P5-01 | todo |  |  |  |
| P5-08 | Reflog + verify database / recover lost objects | CORE-S + UI | M | any | P1-19, P1-11 | todo |  |  |  |
| P5-09 | File history window + blame window | CORE-S + UI | L | local-any | P2-08, P2-14, P1-22 | todo |  |  |  |
| P5-10 | Compare dialogs, range-diff, difftool | CORE-S + UI | M | any | P2-14, P5-02 | todo |  |  |  |
| P5-11 | Patches: format, apply, view | CORE-S + UI | M | any | P1-17, P1-11 | todo |  |  |  |
| P5-12 | Archive | CORE-S + UI | S | any | P1-11 | todo |  |  |  |
| P5-13 | Submodules | CORE-S + UI | L | any | P1-23, P1-37 | todo |  |  |  |
| P5-14 | Worktrees | CORE-S + UI | S | any | P1-23, P1-11 | todo |  |  |  |
| P5-15 | Sparse working copy | CORE-S + UI | S | any | P1-11 | todo |  |  |  |
| P5-16 | Maintenance menu + GPG info tab | CORE-S + UI | S | any | P1-11, P1-16, P1-21 | todo |  |  |  |
| P5-17 | Grep in files + advanced diff viewer modes | UI + CORE-S | M | any | P2-14, P1-18 | todo |  |  |  |
| P5-18 | Git notes | CORE-S + UI | S | any | P1-12, P1-11 | todo |  |  |  |
| P5-19 | Phase-5 E2E suite | QA | M | local-mac and local-win | P5-02..14 | todo |  |  |  |
| P5-20 | Phase-5 docs + migration map | DOCS | S | any | P5-19 | todo |  |  |  |

## phase-6-parity-release

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| P6-01 | Settings dialog framework | UI + CORE-S | L | any | P1-29, P1-23, P2-06 | todo |  |  |  |
| P6-02 | Settings pages batch A (Git Extensions group) | UI | L | any | P6-01 | todo |  |  |  |
| P6-03 | Settings pages batch B (Git + integrations) | UI | L | any | P6-01, P4-02, P4-10 | todo |  |  |  |
| P6-04 | Checklist page + first-run wizard | CORE-F + UI | M | any | P4-02, P6-01 | todo |  |  |  |
| P6-05 | Import from Git Extensions wizard | CORE-F + UI | M | local-win | P1-30, P1-31, P3-14, P3-15, P1-32 | todo |  |  |  |
| P6-06 | Scripts UI | UI | M | any | P3-14, P6-01 | todo |  |  |  |
| P6-07 | Hotkeys settings page | UI | S | any | P3-15, P6-01 | todo |  |  |  |
| P6-08 | Themes UI + user themes | UI + DESK | S | any | P1-32, P6-02 | todo |  |  |  |
| P6-09 | i18n completeness + language switch | DATA + UI | M | any | P1-33 | todo |  |  |  |
| P6-10 | Avatars | CORE-S + UI | M | any | P2-08, P2-13 | todo |  |  |  |
| P6-11 | External links (revision links) | CORE-F + UI | M | any | P1-29, P2-13 | todo |  |  |  |
| P6-12 | Plugin API + PluginHost + plugin settings | PLUG + DESK | L | local-any | P1-40, P6-01 | todo |  |  |  |
| P6-13 | Forge: GitHub (fork & clone, pull requests) | CORE-F + PLUG + UI | L | any | P6-12, P4-06 | todo |  |  |  |
| P6-14 | CI build status (6 adapters) + grid column | CORE-F + PLUG + UI | L | any | P6-12, P2-08 | todo |  |  |  |
| P6-15 | Built-in plugins batch | PLUG | L | any | P6-12 | todo |  |  |  |
| P6-16 | Statistics + Impact plugins | PLUG | M | any | P6-12 | todo |  |  |  |
| P6-17 | Gource launcher + AutoCompileSubmodules (low priority) | PLUG | S | any | P6-12 | todo |  |  |  |
| P6-18 | Embedded console (xterm.js + node-pty) | NODE + UI | M | local-mac and local-win | P2-02, P2-04 | todo |  |  |  |
| P6-19 | External tools menu | NODE + UI | S | local-any | P5-02 | todo |  |  |  |
| P6-20 | Windows OS integration + installer | DESK | M | local-win | P2-18 | todo |  |  |  |
| P6-21 | macOS OS integration + DMG | DESK | M | local-mac | P2-18 | todo |  |  |  |
| P6-22 | Auto-update, help menu, about/changelog, report issue | DESK + UI | M | local-any | P2-05 | todo |  |  |  |
| P6-23 | Code signing, notarization, release workflow (human-assisted) | INFRA | M | human + local-mac + local-win | P6-20, P6-21, P6-22 | todo |  |  |  |
| P6-24 | Accessibility, keyboard, performance hardening | QA + UI | M | local-any | most of Phase 6 | todo |  |  |  |
| P6-25 | Parity audit + v1.0 release | QA + DOCS | M | any + human sign-off | everything in Phases 2–6 | todo |  |  |  |

## phase-7-agent-web

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| P7-01 | Agent scaffold + composition (reuse `@gitext/node`) | AGENT | M | any | P2-02, P2-03 | todo |  |  |  |
| P7-02 | WebSocket transport, auth, TLS, handshake | AGENT + PROTO | L | any | P1-40, P0-15 | todo |  |  |  |
| P7-03 | Agent-side forwarding: prompts, watcher events, PTY, operations | AGENT | M | any | P7-02, P4-01, P6-18 | todo |  |  |  |
| P7-04 | Security hardening + review | AGENT + QA | M | any + human review | P7-02, P7-03 | todo |  |  |  |
| P7-05 | Web app scaffold (Vite, PWA, routing, connect screen) | WEB | M | any | P2-04 | todo |  |  |  |
| P7-06 | Web shell integrates `@gitext/ui-dom` with capability-driven features | WEB + UI | M | any | P7-05, P7-02 | todo |  |  |  |
| P7-07 | Desktop embedded agent + device pairing UI | DESK + UI | M | local-any | P7-02 | todo |  |  |  |
| P7-08 | Web E2E against agent | QA | M | any | P7-06 | todo |  |  |  |
| P7-09 | Agent packaging | AGENT + INFRA | S | any | P7-01, P7-02 | todo |  |  |  |
| P7-10 | Phase-7 docs + migration map | DOCS | S | any | P7-08 | todo |  |  |  |

## phase-8-mobile

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| P8-00 | ADR 0014: mobile toolchain + local engine decision | DOCS | S | human + any | P0-14 | todo |  |  |  |
| P8-01 | Mobile app scaffold | MOB | M | local-mac | P8-00 | todo |  |  |  |
| P8-02 | Mobile adapters + on-device contract suites | MOB | M | local-mac | P8-01, P1-05 | todo |  |  |  |
| P8-03 | `IsoGitRepository` engine (core `engines/isogit`) | CORE-G | L | any | P1-25, P1-26, P0-14 | todo |  |  |  |
| P8-04 | Agent client + pairing on mobile | MOB | M | local-mac | P7-02, P8-02 | todo |  |  |  |
| P8-05 | Navigation + repositories screen | MOB | M | any | P8-01, P1-41 | todo |  |  |  |
| P8-06 | History screen (FlashList + Skia graph) | MOB | L | local-any | P8-05, P1-27 | todo |  |  |  |
| P8-07 | Commit detail + diff screen | MOB | M | any | P8-06, P1-18 | todo |  |  |  |
| P8-08 | Changes screen: stage/unstage (file, hunk) + commit | MOB | M | any | P8-07, P3-01, P3-02 | todo |  |  |  |
| P8-09 | Branches, checkout, stash, fetch/pull/push, clone | MOB | L | any | P8-05, P4-*, P3-* | todo |  |  |  |
| P8-10 | Settings subset, themes, i18n | MOB | S | any | P8-05 | todo |  |  |  |
| P8-11 | Maestro E2E + store prep | QA + MOB | M | local-mac + human | P8-05, P8-06, P8-07, P8-08, P8-09 | todo |  |  |  |
| P8-12 | Phase-8 docs + migration map | DOCS | S | any | P8-11 | todo |  |  |  |

## phase-9-web-browser-mode

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| P9-01 | isogit in a Web Worker + OPFS FileSystem adapter | WEB | L | any | P8-03 | todo |  |  |  |
| P9-02 | CORS proxy mode in the agent | AGENT | S | any | P7-01 | todo |  |  |  |
| P9-03 | Browser-mode repo management + capability UI | WEB + UI | M | any | P9-01, P9-02 | todo |  |  |  |
| P9-04 | Web SecureStore + credential prompts | WEB | S | any | P9-01 | todo |  |  |  |
| P9-05 | Browser-mode E2E | QA | M | any | P9-03, P9-04 | todo |  |  |  |
| P9-06 | Forge browse mode (decision only) | DOCS | S | human + any | — | todo |  |  |  |
