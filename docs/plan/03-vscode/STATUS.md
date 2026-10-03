# Status board

One row per task card. Change **only your row** (AGENT_PROTOCOL §6). Status values: `todo`, `in-progress`, `blocked`, `in-review`, `done`, `dropped`.

Regenerate after adding/editing cards: `python3 docs/plan/01-master-parity/tools/gen_status.py [plan-folder]` (keeps Status/Owner/PR/Notes).

| Phase | Tasks |
|---|---|
| 0 | 7 |
| 1 | 8 |
| 2 | 10 |
| 3 | 10 |
| 4 | 13 |
| 5 | 8 |
| 6 | 8 |
| **Total** | **64** |

## phase-v0-foundations

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| V0-01 | ADR 0018: VS Code extension shell and isolation contract | DOCS | S | any | — | in-review | claude-cloud |  | ADR 0018 written (Proposed); owner to accept |
| V0-02 | Spike: core and `@gitext/node` inside the extension host | VSC | M | local-any | — | in-review | claude-cloud |  | No separate spike: the production host runs core in Node 22 (bundle activates, tests green). Real Extension Development Host run still to do |
| V0-03 | Scaffold `apps/vscode`, boundary rules and isolation guard | INFRA | M | any | V0-02 | in-review | claude-cloud |  | apps/vscode scaffold, boundary rules, isolation guard (+ tests). No LICENSE file yet (Q3) |
| V0-04 | Build: esbuild host and webview bundles, dev launch | INFRA | M | local-any | V0-02, V0-03 | in-review | claude-cloud |  | esbuild host (cjs) + webview (iife) bundles, F5 launch config, VSIX builds. F5 not yet exercised in a real VS Code |
| V0-05 | `PostMessageTransport` for host and webview | PROTO-APP | S | any | V0-03 | in-review | claude-cloud |  | shared PostMessageTransport used by host and webview; round-trip tested |
| V0-06 | Test harnesses: `vscode` fake, webview tests, integration runner, fixture repos | QA | M | local-any | V0-03 | in-progress | claude-cloud |  | Done: vscode fake, jsdom webview tests, real-git fixtures. Missing: @vscode/test-cli integration runner |
| V0-07 | Vertical slice: "hello repo" webview | VSC + UI | S | local-any | V0-04, V0-05, V0-06 | in-review | claude-cloud |  | Superseded by the full Browse panel |

## phase-v1-host-engine

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| V1-01 | Composition root: `createExtensionHost(context)` | VSC | M | any | V0-07 | in-review | claude-cloud |  | ExtensionHost composition root |
| V1-02 | VS Code platform adapters | VSC | M | any | V1-01 | in-progress | claude-cloud |  | SecretStorage, Memento, output channel used; settings/history stores use @gitext/node stores under globalStorage |
| V1-03 | Askpass-safe `GitRunner` wrapper and credential prompter | VSC | M | local-any | V1-01 | in-review | claude-cloud |  | AskpassSafeGitRunner + CredentialPrompter; end-to-end HTTPS prompt test, no Node on PATH needed |
| V1-04 | Repository discovery and the active repository | VSC | M | any | V1-01 | in-review | claude-cloud |  | Workspace/nested discovery, active repo, welcome views, Restricted Mode wait. Submodule/worktree discovery not yet |
| V1-05 | Service map and shared service contract | VSC + PROTO-APP | L | any | V0-05, V1-04 | in-progress | claude-cloud |  | Typed VsCodeServices contract for Browse; full service map not ported |
| V1-06 | Refresh pipeline: repo-changed fan-out | VSC | M | any | V1-02, V1-04 | in-progress | claude-cloud |  | Registry fan-out with debounce to status bar, tree, webview; no per-view refresh policy yet |
| V1-07 | Operation runner: progress, cancel, output, confirmations, gating | VSC | M | any | V1-04 | in-review | claude-cloud |  | OperationRunner: progress, cancel, one op per repo, redacted errors |
| V1-08 | Command log channel | VSC | S | any | V1-01, V1-07 | in-review | claude-cloud |  | Command log to the GitExt output channel (redacted); gitext.showOutput |

## phase-v2-native-workbench

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| V2-01 | GitExt view container, Repositories view and welcome views | VSC | M | any | V1-02, V1-04 | in-progress | claude-cloud |  | GitExt view container, Repositories tree, welcome views; no recents or categories |
| V2-02 | Repository object trees: branches, remotes, tags, stashes, submodules, worktrees | VSC | L | any | V1-06, V2-01, V2-06 | todo |  |  |  |
| V2-03 | `gitext:` content provider and diff commands | VSC | M | any | V1-05 | in-review | claude-cloud |  | gitext: content provider (revision, index, empty) + diff planning |
| V2-04 | SCM provider "GitExt" | VSC | L | any | V1-06, V1-07, V2-03 | todo |  |  |  |
| V2-05 | Line and hunk staging from the diff editor | VSC | M | any | V2-03, V2-04 | todo |  |  |  |
| V2-06 | Quick-pick library: ref pickers and multi-step input | VSC | M | any | V1-05 | in-progress | claude-cloud |  | CommandUi pick/pickMany/askText/confirm over QuickPick/InputBox; no shared ref-picker library yet |
| V2-07 | Status bar | VSC | S | any | V1-06 | in-review | claude-cloud |  | Branch item with ahead/behind + busy label; operation-in-progress item |
| V2-08 | Context keys, menu wiring and contributions conformance | VSC | M | any | V1-04, V1-06 | in-progress | claude-cloud |  | Manifest-vs-registration conformance test; context keys hasRepo/repoCount/repoState/gitFound/isDetached/browseFocused |
| V2-09 | File decorations and explorer/editor integration | VSC | S | any | V2-04 | todo |  |  |  |
| V2-10 | Open, init and close repository | VSC | M | any | V1-04, V2-01 | in-progress | claude-cloud |  | Open repository done; init and close not |

## phase-v3-browse-webview

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| V3-01 | Webview infrastructure | VSC + UI | L | local-any | V0-05, V1-05 | in-review | claude-cloud |  | Strict-CSP html, theme bridge (design tokens), state persistence, serializer, runCommand allow-list |
| V3-02 | Revision grid and graph (port) | UI | L | any | V3-01 | in-progress | claude-cloud |  | Grid + graph built to the design (virtualized); desktop snapshot-parity and multi-select not done |
| V3-03 | Revision data path: windowed streaming | VSC + UI | M | any | V1-05, V1-06, V3-01 | in-progress | claude-cloud |  | Paged loading with latest-request-wins; not windowed streaming |
| V3-04 | Filter bar and advanced filter | UI | M | any | V3-02, V3-03 | in-progress | claude-cloud |  | Filter field (message/author/hash) + options menu; advanced filter popover not done |
| V3-05 | Commit details (sidebar view and in-panel pane) | UI | M | any | V3-01 | in-progress | claude-cloud |  | In-panel commit pane done; sidebar Commit Details view not |
| V3-06 | Changed files and file tree at a revision | UI | M | any | V2-03, V3-02 | in-progress | claude-cloud |  | Changed files List/Tree for commits and working tree, opens native diff; file-tree tab and stage actions not |
| V3-07 | Grid context menu, navigation and find | UI + VSC | M | any | V3-02, V2-08 | in-progress | claude-cloud |  | Native webview context menu with core actions; find bar, go-to commands not |
| V3-08 | Blame: editor annotations, hover and Blame panel | VSC + UI | L | any | V1-05, V3-01 | todo |  |  |  |
| V3-09 | File history | UI | M | any | V3-02, V3-08 | todo |  |  |  |
| V3-10 | Browse layout and persistence | UI | S | any | V3-02 | in-progress | claude-cloud |  | Details height/open and files mode persisted; column widths not |

## phase-v4-operations-dialogs

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| V4-01 | Commit dialog (full) | UI + VSC | L | any | V2-04, V3-01 | in-progress | claude-cloud |  | Commit via file pick + message input (amend supported); full commit dialog not |
| V4-02 | Fetch and pull | VSC + UI | M | any | V1-03, V1-07, V3-01 | in-progress | claude-cloud |  | Fetch, fetch all, prune, pull merge/rebase (autostash) as commands; no dialogs |
| V4-03 | Push dialog | UI + VSC | L | any | V4-02 | in-progress | claude-cloud |  | Push to upstream, publish new branch, force-with-lease with confirmation; no push dialog |
| V4-04 | Clone, remotes manager, delete remote branch | UI + VSC | L | any | V1-03, V2-10, V3-01 | todo |  |  |  |
| V4-05 | Branch and tag operations, checkout dialogs | VSC + UI | M | any | V2-06, V3-01 | in-progress | claude-cloud |  | Checkout branch/remote branch/commit, create branch/tag via commands |
| V4-06 | Merge and reset | UI + VSC | M | any | V2-06, V3-01 | in-progress | claude-cloud |  | Merge and reset (hard confirmed) via commands |
| V4-07 | Rebase, interactive todo editor, fixup/squash/amend commits | UI + VSC | L | any | V4-06, V3-07 | todo |  |  |  |
| V4-08 | Conflicts, cherry-pick and revert | VSC + UI | L | local-any | V2-04, V4-01, V4-06 | in-progress | claude-cloud |  | Cherry-pick and revert (merge-parent choice); conflict UI not |
| V4-09 | In-progress operation UX (banners, status bar, continue/skip/abort) | VSC + UI | S | any | V2-07, V3-01 | in-progress | claude-cloud |  | Operation strip (Continue/Abort) in Browse, status bar item, continue/abort commands (abort confirmed) |
| V4-10 | Stash | VSC + UI | M | any | V2-02, V3-01 | todo |  |  |  |
| V4-11 | History tools: bisect, reflog, compare, grep | UI + VSC | L | any | V3-06, V3-07, V4-09 | todo |  |  |  |
| V4-12 | Patches, notes, archive, recover lost objects | UI + VSC | L | any | V3-05, V4-09 | todo |  |  |  |
| V4-13 | Repository tools: submodules, worktrees, sparse, clean, add, repo files, maintenance | UI + VSC | L | any | V2-02, V2-04, V3-01 | todo |  |  |  |

## phase-v5-settings-integration

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| V5-01 | Settings webview | UI + VSC | L | any | V3-01, V1-05 | todo |  |  |  |
| V5-02 | VS Code configuration contributions | VSC | S | any | V1-01 | in-review | claude-cloud |  | Configuration contributions for the implemented behaviour |
| V5-03 | Keybindings from core keymaps | VSC | M | any | V2-08, V3-01 | in-progress | claude-cloud |  | Default keybindings from contributions-spec §5 (subset); generator not |
| V5-04 | Scripts | VSC + UI | M | any | V1-07, V5-01 | todo |  |  |  |
| V5-05 | External tools, terminal and OS integration | VSC | S | local-any | V1-02 | todo |  |  |  |
| V5-06 | Themes, translations and avatars | UI + VSC | M | any | V3-01, V5-01 | todo |  |  |  |
| V5-07 | Environment checklist walkthrough and help commands | VSC | M | any | V1-04, V5-01 | todo |  |  |  |
| V5-08 | URI handler and CLI verbs | VSC | S | any | V1-04, V2-10 | todo |  |  |  |

## phase-v6-packaging-qa

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| V6-01 | VSIX packaging | INFRA | M | local-any | V0-04 | in-progress | claude-cloud |  | VSIX builds (pnpm vscode:package); needs LICENSE, final publisher |
| V6-02 | CI workflow for the extension | INFRA | M | any | V0-03, V0-06 | in-progress | claude-cloud |  | .github/workflows/vscode.yml: isolation, test (ubuntu, macOS), package; Windows not yet |
| V6-03 | Webview E2E smoke suite | QA | L | local-any | V3-02, V4-01, V6-01 | todo |  |  |  |
| V6-04 | Performance budgets | QA | M | local-any | V3-03, V3-08 | todo |  |  |  |
| V6-05 | Accessibility and keyboard | QA + UI | M | local-any | V3-*, V4-* | todo |  |  |  |
| V6-06 | Remote development pass | QA | M | local-any | V6-01 | todo |  |  |  |
| V6-07 | Parity checklist and drift sweep | QA + DOCS | M | any | V4-*, V5-*, V6-03 | todo |  |  |  |
| V6-08 | Docs and release | DOCS + human | M | human | V6-01, V6-04, V6-05, V6-06, V6-07 | todo |  |  |  |
