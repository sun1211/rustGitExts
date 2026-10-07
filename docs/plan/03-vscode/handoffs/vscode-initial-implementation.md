# Handoff: initial VS Code extension implementation

**Agent:** claude-cloud · **Branch:** `feat/vs_code_ext` · **Cards touched:** see `STATUS.md` (rows marked `in-review` or `in-progress` with notes).

## What exists

`apps/vscode` (package `gitext`, extension id `gitext.gitext`):

- **Host** (`src/host`): `ExtensionHost` composition root; `create-services` (core + node runner stack: logging → askpass-safe → node); `RepositoryRegistry` (discovery, active repo, session, watcher, fan-out); `OperationRunner`; `GitExtCommands` (all git actions, vscode-free, driven by `CommandUi`); VS Code bindings (`register-commands`, `vscode-ui`, `status-bar`, `repositories-view`, `content-provider`, `file-opener`); `BrowsePanelManager` + `html` (strict CSP).
- **Shared** (`src/shared`): the typed `VsCodeServices` contract, `PostMessageTransport`, date/initials/file-tree/graph-geometry helpers.
- **Webview** (`src/webview`): React screen built from the design's own classes (`design.css` generated from `docs/design/design-system.html`); toolbar, virtualized revision grid + graph, commit details split, changed files List/Tree.
- **Tests** (`test`, 216): pure helpers, real-git fixtures through core (browse services, every command, in-progress operations, HTTPS credential flow end to end), activation against an in-memory `vscode`, jsdom webview tests over the real protocol transport.

## Design fidelity

The first pass followed the design card; it drifted from the desktop's Browse window. Revised to match the **desktop** (the reference users compare against):

- **Graph:** `webview/browse/graph/graph-cell.tsx` is the desktop's `graph-cell.tsx` unchanged (mac geometry: 18px lanes, round nodes, squares for commits carrying a ref, haloed HEAD). `graph-model.ts` is a port of the desktop grid's highlight, span, bridge and uncommitted-row logic over the webview's row type. With "All branches", only HEAD and its ancestors keep their lane colors; every other branch's lines, nodes and row text are gray (`computeRelatives` / `computeGraphHighlight`). Tested against real git in `test/unit/graph-model.test.ts`.
- **Uncommitted row** sits directly above the checked-out commit (not always on top), connected to HEAD as in the desktop.
- **Colors:** `theme.ts` writes the graph and branch-family variables from `@gitext/tokens` for the VS Code theme kind, the same source the desktop uses.
- **Avatars and dates:** initials and lane-colour hashing and the relative date format ("3 hours ago") are the desktop's rules. Avatar pictures (GitHub/Gravatar) are not fetched: the webview makes no network requests.
- Plain-weight HEAD subject, as in the desktop.

- **HEAD jump** (desktop `browse-window.tsx`): with "All branches" HEAD often sorts below the first page; nothing can be dimmed without it, so every branch stayed colored. The feed now locates HEAD (`locateRevision` → core `revisions.locate`), loads down to it in one read (1000-row pages, ≤5 extra), and opens on HEAD's row. Graph colors are set through the CSSOM because the webview CSP drops injected `<style>` blocks.
- **Graph column** resizable (persisted), sideways graph scroll with edge fades; default capped to 40% of the panel.
- Full gap list: `docs/plan/03-vscode/desktop-parity-review.md`.

- **Main window pass (V3-02/04/05/06/07/10, parts of V4):** see `docs/plan/03-vscode/desktop-parity-review.md`. New host modules: `services/revision-request.ts` (the desktop's filter mapping, input validation), `workbench/browse-commands.ts` (grid / toolbar / pane / file commands behind a `WorkbenchActions` port, tested against real git). Webview: `grid/*` (entries, selection, context data, find, hover card, header), `Banners.tsx`, `AdvancedFilterSheet.tsx`, `FileTree.tsx`. Commands reach the grid through the `browseRequest` host event (reveal, navigate, find, filter).

Contract change: rows carry core's `GraphRow` and `parentIds`; `GraphRowModel`, `maxLanes` and `shared/graph-geometry.ts` are gone. The webview reaches core only through `src/shared/graph-core.ts`, a narrow allow-list of pure graph functions (the `vscode-webview-is-browser-only` rule still blocks every other core import). This copy of the desktop's drawing code is a candidate to hoist into `@gitext/ui-dom` later (needs a card: plan 03 may not edit `packages/*`).

## Verification run

- `pnpm --filter ./apps/vscode typecheck lint test` green; `pnpm lint:render`, `pnpm boundaries` green.
- `pnpm vscode:package` builds `gitext.vsix` (316 KB). The minified `dist/host/extension.cjs` was activated in plain Node 22 against a stand-in `vscode` (30 commands, repo found, status bar text correct).
- **Not run:** a real VS Code (downloads are blocked in this environment). F5 / Extension Development Host, `Reload Window` restore, native webview context menus and the Remote scenarios are listed as **manual** in `docs/review/vscode-feature-checklist.md`.

## Isolation

Output of `node apps/vscode/scripts/check-isolation.mjs origin/feat/vs_code_ext` is recorded in the PR. Shared infra touched (append-only): root `package.json` (4 `vscode:*` scripts), `.dependency-cruiser.cjs` (3 rules scoped to `^apps/vscode`), `pnpm-lock.yaml`. No I4 card was needed.

## Ported files (I5)

| File                                    | Source                                                                   | Commit                                                      |
| --------------------------------------- | ------------------------------------------------------------------------ | ----------------------------------------------------------- |
| `src/host/composition/command-log.ts`   | `apps/desktop/src/main/command-log.ts`                                   | `91672f7` (logs to an output channel; stdout is never read) |
| `src/host/repositories/repo-watcher.ts` | `apps/desktop/src/main/repo-watcher.ts`                                  | `91672f7` (unchanged)                                       |
| `src/host/services/browse-services.ts`  | `apps/desktop/src/main/service-map.ts` (commit-file and diff-stat logic) | `91672f7`                                                   |

## Gaps and follow-ups

- **Core gaps (I4 candidates):** case-insensitive message filtering (`--regexp-ignore-case`); blame against unsaved contents; `GitExtensions.settings` import. Listed in ADR 0018.
- **Not built (cards still `todo`):** SCM provider, line/hunk staging, repository object trees (branches/remotes/tags/stashes), blame, file history, stash, rebase/interactive todo, conflict UI, bisect/reflog/compare/grep, patches/notes/archive, submodules/worktrees/sparse, repo tools, settings webview, scripts, i18n/avatars, walkthrough, URI handler, E2E, perf budgets, a11y pass, remote pass.
- **Partial:** commit is a QuickPick + InputBox flow (no commit dialog); push/pull have no dialogs; filter has no advanced popover; Commit Details sidebar view not built.
- **LICENSE** file is absent (Q3 open); `vsce package` uses `--skip-license`.
- `pnpm --filter @gitext/vscode` from the plan does not match the package name `gitext` (the manifest name must be the extension name); use `--filter ./apps/vscode` or the root `vscode:*` scripts.
