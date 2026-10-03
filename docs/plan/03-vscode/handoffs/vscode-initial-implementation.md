# Handoff: initial VS Code extension implementation

**Agent:** claude-cloud · **Branch:** `feat/vs_code_ext` · **Cards touched:** see `STATUS.md` (rows marked `in-review` or `in-progress` with notes).

## What exists

`apps/vscode` (package `gitext`, extension id `gitext.gitext`):

- **Host** (`src/host`): `ExtensionHost` composition root; `create-services` (core + node runner stack: logging → askpass-safe → node); `RepositoryRegistry` (discovery, active repo, session, watcher, fan-out); `OperationRunner`; `GitExtCommands` (all git actions, vscode-free, driven by `CommandUi`); VS Code bindings (`register-commands`, `vscode-ui`, `status-bar`, `repositories-view`, `content-provider`, `file-opener`); `BrowsePanelManager` + `html` (strict CSP).
- **Shared** (`src/shared`): the typed `VsCodeServices` contract, `PostMessageTransport`, date/initials/file-tree/graph-geometry helpers.
- **Webview** (`src/webview`): React screen built from the design's own classes (`design.css` generated from `docs/design/design-system.html`); toolbar, virtualized revision grid + graph, commit details split, changed files List/Tree.
- **Tests** (`test`, 200+): pure helpers, real-git fixtures through core (browse services, every command, in-progress operations, HTTPS credential flow end to end), activation against an in-memory `vscode`, jsdom webview tests over the real protocol transport.

## Design fidelity

Rendered the built webview in Chromium next to the design card (light, dark, Tree mode, uncommitted selection). Differences accepted: avatar colors derive from the author's e-mail (the design hard-codes two); the checked-out commit's subject is bold (as in the design's HEAD row).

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
