# Deep review: GitExt desktop vs. the original Git Extensions (2026-09-26)

**Scope:** `apps/desktop` and the shared `packages/*` behind it, measured against the original
WinForms app at `docs/researchs/gitextension_origin_windows` (`$ORIG`, HEAD `a4d51838f5`), the
migration research (`docs/researchs/gitextensions-electron-migration-research.md`) and the UI
study (`docs/researchs/ui-clone-study.md`).

**Branch reviewed:** `claude/kind-einstein-fo6lnl` at `97cd078` (clean tree).

**Method:** I read the code and ran it. I didn't just re-read the existing status docs. Every
claim below comes from a command I ran, a file/line I read, or a reproduction script. Where this
review disagrees with `PROGRESS.md` or `phase-6-ui-migration-gap-analysis.md`, the code wins and
the disagreement is called out.

Related: [`desktop-feature-checklist.md`](desktop-feature-checklist.md) (tick-box template),
[`../plan/01-master-parity/phase-6-ui-migration-gap-analysis.md`](../plan/01-master-parity/phase-6-ui-migration-gap-analysis.md).

---

## 0. Verdict

The desktop app is much further along than a typical port at this stage. The layering is clean
(dependency-cruiser finds 0 violations across 754 modules). The git surface is broad, and
Playwright drives most dialogs end to end against real repositories. It is **not yet at
functional parity**, and a few defects must be fixed before anyone uses it on a real repository:

| # | Severity | Finding | Section |
|---|---|---|---|
| C1 | **Critical (data loss)** | Every push that doesn't name a force mode runs `git push --force-with-lease`, including **Commit & push** | §2.1 |
| C2 | **Critical (correctness + perf)** | Graph layout leaks a lane each time two lanes wait for the same parent. Phantom lines run to the bottom of the graph, and the graph gets wider without limit | §2.2 |
| H1 | High | No automatic refresh. The file watcher exists but is never wired, and there is no refresh on focus. Changes made in an editor or terminal never show until the user presses Refresh | §2.3 |
| H2 | High | The checkout dialog's **"Stash"** local-changes option does nothing. `checkoutRevision` silently drops the chosen option | §2.4 |
| H3 | High | Submodule remote URL is never read (`url: undefined`). This is the one E2E test failing today | §2.5 |
| H4 | High | 133 of the 151 settings in the registry are **inert**. They save, but no code reads them | §2.6 |
| H5 | High | `pnpm lint:render` fails (3 violations of rule 5). CI runs it, so CI is red | §1 |
| H6 | High | History loading is not streamed or incremental. 100k commits produce an **855 MB IPC payload and a 3.7 GB heap**. Every "load more" re-reads everything from row 0 | §4.1 |

**Estimated functional parity** (my judgement, per area; details in §3):

| Area | Parity | Comment |
|---|---|---|
| Git operations exposed by core | ~90% | Almost every original `GitCommands` operation has a builder and a service |
| Browse window, grid, left panel | ~80% | Missing: difftool, BASE compare, reword/edit commit, stash rows, build-status column, auto-refresh |
| Commit dialog | ~75% | Missing: draft persistence, autocomplete, line-length guides, per-repo message history |
| Diff and file viewer | ~50% | No syntax highlighting, image diff, find/go-to-line, difftool, encoding picker, or blame-in-diff |
| Dialogs (100 original `Form*`) | ~80% present | About 15 missing (§3.2) |
| Settings | 100% of pages, **~12% effective** | Pages exist, most toggles do nothing |
| Hotkeys | ~24% | 37 commands in 4 scopes, vs. about 154 in 7 scopes |
| Plugins and integrations | 0% | None of the 13 plugins, 6 CI providers, or GitHub integration |
| i18n | 0% | English only; 1 of 47 renderer files imports `@gitext/i18n` |
| Embedded console | 0% | Opens the system terminal instead |

---

## 1. What I ran (automated gates)

| Gate | Result | Notes |
|---|---|---|
| `pnpm check` (boundaries, typecheck, lint, unit tests) | ✅ exit 0 | 638 unit tests pass: core 542, ui-dom 29, desktop 25, tokens 14, node 11, i18n 7, protocol 5, react 5 |
| `pnpm boundaries` | ✅ | "no dependency violations found (754 modules, 2174 dependencies cruised)" |
| `pnpm lint:render` (rule 5: no inline conditions in JSX) | ❌ **3 errors** | `apps/desktop/src/renderer/browse/file-tree/file-tree-tab.tsx:120`, `apps/desktop/src/renderer/utility/command-log-page.tsx:36` and `:38`. `pnpm check` does **not** include this lint, so it slipped through locally; `.github/workflows/ci.yml` runs it, so CI fails |
| `pnpm build` | ✅ | |
| `pnpm --filter @gitext/desktop test:e2e` (macOS, real Electron) | ❌ **167/168** (21 files) | Failing: `e2e/submodules.test.ts:60` "shows the selected submodule's details". It is a real product bug, not a flaky test (H3) |
| CI matrix | ⚠️ | `ubuntu-latest, macos-14, macos-13`. **No Windows job**, although the original is a Windows app and Windows is a stated desktop target |

Documentation drift: `PROGRESS.md` still says "64 E2E tests" and "`pnpm lint:render` … clean";
neither is true today. The suite now has 168 tests and the lint fails.

---

## 2. Critical and high defects (with evidence)

### 2.1 C1: every default push force-pushes

`packages/core/src/git/commands/remote.ts:112` (`push`), `:125` (`pushAll`) and `:162` (multi-ref
push) all default to `options.force ?? "force-with-lease"`. The unit test codifies this:
`packages/core/test/git/commands/remote.test.ts:15` "defaults to --force-with-lease".

Callers that omit `force`:

- **Commit & push**: `apps/desktop/src/renderer/dialogs/commit-dialog.tsx:406` calls
  `desktopServices.push({ remote, fromBranch })`, so the push after every "Commit & push" runs
  `git push --force-with-lease`.
- Any future `pushAll` caller.

Why it matters: without an explicit expected value, `--force-with-lease` only compares against
the local remote-tracking ref. After any fetch (the left panel, the Pull split button, a future
background fetch), a colleague's commits on the remote can be **silently overwritten**. That is
the case where a normal push would be rejected. The original only forces when the user ticks a
force option. Convention §0.3 means "*when* forcing, use lease". It doesn't mean "always force".

**Fix:** default to `"none"` everywhere, flip the unit test, and add an E2E case: push to a remote
that has moved on, and expect a rejection rather than an overwrite. `confirmations.forcePush` is
also inert today (§2.6), so after the fix the confirmation must come from core policy.

### 2.2 C2: graph lanes leak when branches converge

`packages/core/src/features/graph/layout.ts:57/89`: when a revision arrives, `findOrAllocateLane`
takes the **first** lane waiting for it (`indexOf`). Any **other** lane also waiting for the same
commit is never released. It stays "occupied" for the rest of the history and is drawn as a
pass-through line.

Minimal reproduction (the everyday "merge main into feature" shape), run against the built core:

```
a (parents b, c) → lane 0, laneCount 2
c (parent d)     → lane 1
b (parent d)     → lane 0, passThrough [1]
d (parent e)     → lane 0, passThrough [1]   ← lane 1 still waits for d, which already arrived
e (root)         → lane 0, passThrough [1]   ← phantom line to the end of history
```

On a synthetic 100k-commit repository with a merge every 50 commits, `laneCount` reaches
**2,001**. Rows carry 20 pass-through lanes at row 1,000, 200 at row 10,000, and 2,000 at the
bottom. Visible symptoms: vertical lines that never end, a graph column that keeps getting wider,
and O(rows × leaked lanes) memory (see §4.1).

**Fix:** when a revision takes its lane, find every other lane waiting for the same id. Emit those
lanes as edges that converge into this node, and free them. Add the reproduction above as a unit
test, plus a property test ("after the last row, no lane waits for an id already emitted").
`e2e/graph-highlight.test.ts` didn't catch this because its fixtures never converge.

### 2.3 H1: the UI never refreshes on outside changes

- `PollingFileWatcher` exists in `packages/node/src/polling-file-watcher.ts` and has a unit test,
  but nothing in `apps/desktop` or `packages/core` constructs it.
- `StatusMonitorService` (`packages/core/src/services/status-monitor-service.ts`) only refreshes
  when something calls `refresh()`.
- `repoChanged` is only published by `OperationService` after an operation the app itself ran
  (`packages/core/src/services/operation-service.ts:89`).
- The renderer has no `focus` or `visibilitychange` handler (no hits for either in
  `apps/desktop/src/renderer`).

Result: edit a file in VS Code, or run `git commit` in a terminal, and GitExt keeps showing the
old status, artificial rows and branch positions until the user presses Refresh. The original has
a `FileSystemWatcher` plus an `IndexWatcher` (`$ORIG/src/app/GitUI/UserControls/RevisionGrid/IndexWatcher.cs`).

**Fix:** wire a watcher on `.git/index`, `.git/HEAD`, `.git/refs`, `.git/logs/HEAD` and the
working tree, debounce it, and publish `repoChanged` with a *reason*. Also refresh when the window
gains focus. The watcher can be the polling one now and `@parcel/watcher` later.

### 2.4 H2: the checkout local-changes choices are partly fake

- `apps/desktop/src/renderer/dialogs/branch-dialogs.tsx:177` offers **Stash**. Core's
  `checkoutBranch` (`packages/core/src/git/commands/local-mutations.ts:119-120`) only maps `merge`
  → `--merge` and `reset` → `--force`. `stash` produces no flag and no stash, so the checkout
  either fails, or carries the changes across without any stash being made.
- `apps/desktop/src/main/service-map.ts:665` `checkoutRevision` ignores any local-changes argument.
  All three renderer callers (`revision-dialogs.tsx:29`, `browse/commands.tsx:176`,
  `branch-dialogs.tsx:111`) pass only the revision.

Rule 3 ("auto-stash … lives in core") calls for a `CheckoutService` policy of stash → checkout →
optional pop, with conflict handling. The original has the same flow (`LocalChangesAction.Stash`
plus `confirm.applyStashAfterCheckout`).

### 2.5 H3: submodule URL is never populated (the failing E2E test)

`packages/core/src/git/parsers/submodule.ts:44` always sets `url: undefined`, and `name` is set to
the path. `git submodule status` doesn't print URLs, so nothing ever reads `.gitmodules`. The
Submodules dialog shows an empty **Remote path** (`repo-tools-dialogs.tsx:82`), and the E2E test
asserting it fails. **Fix:** join `git config -f .gitmodules --get-regexp '^submodule\..*\.(path|url|branch)$'`
into the list. The existing config parser already handles that output.

### 2.6 H4: most settings are placebo

The registry (`packages/core/src/features/settings/registry.ts`) declares 151 app-settings
keys across all original pages. I searched every key as `values["key"]` or as a typed path,
outside the registry's own definitions. **133 have no reader.** Some examples a user will
notice:

- `confirmations.resetHard`, `confirmations.forcePush`, `confirmations.dropStash`,
  `confirmations.deleteUnmergedBranch`, `confirmations.cleanUntracked`, `confirmations.push`: only
  `confirmations.amend` is read (`commit-dialog.tsx:216`).
- `diff.contextLines`, `diff.whitespaceMode`, `diff.wordWrap`: the diff viewer uses its own
  `localStorage` key (`"diff.options"`), not these settings.
- `general.maxCommits`, `general.limitCommits`, `general.followRenames`, `general.showAheadBehind`,
  `general.showStashCount`, `sorting.*`, `blame.*`, `fonts.*`, `appearance.locale`,
  `appearance.avatarProvider`, `git.defaultPullAction`, `git.signOffCommits`, `ssh.*`,
  `buildServer.*`, `console.*`, `detailed.*` (graph rendering), and all 23 `confirm.*` keys.

The full list is in Appendix A. A settings dialog where most toggles do nothing is worse than a
smaller one. Either wire the keys, or hide unwired ones behind a "not yet supported" flag in the
registry and have a unit test fail when a visible key has no reader.

### 2.7 H4b: branch-family lane colors are dead code

`RevisionService.getRevisions` lays out the graph from `parseLogOutput` rows, whose `refs` is
always `[]` (`packages/core/src/git/parsers/log.ts`, "Refs are joined from a separate
for-each-ref read"). The join happens later in the renderer (`browse-window.tsx:65`
`groupRefsByObject`). So `classifyTipFamily` in `layout.ts` never sees a ref, and `feature/*`,
`hotfix/*` lanes never get their family color, although the ref badges do
(`ref-labels.tsx:96`). **Fix:** pass refs into `RevisionService` and join them before
`layoutRevisionGraph`.

---

## 3. Functional parity matrix

Legend: ✅ present and E2E-driven (green today) · ☑️ present, unit or manual only · 🟡 partial ·
🐞 present but broken · ❌ missing.

### 3.1 Main window (`FormBrowse`)

| Original feature | Status | Notes |
|---|---|---|
| Menus, toolbars, filter toolbar, split layout, persisted sizes | ✅ | Native macOS menu plus the classic strip; 15 native-menu E2E tests |
| Revision grid: virtualized, graph, ref labels, artificial rows, multi-select, quick search | ✅ / 🐞 | Graph lane leak (C2); family color dead (§2.7) |
| Grid context menu | 🟡 | Present: checkout/branch/tag/merge/rebase/reset/cherry-pick/revert/archive/fixup/squash/amend/navigate/compare/bisect/copy. **Missing:** *Open selected commits with difftool*, *Select as BASE / Compare to BASE*, *Edit commit*, *Reword commit*, *Rebase interactively / with advanced options* (as grid items), *Run script* submenu, *View build report*, *View pull request*, stash-row *Apply/Pop/Drop* |
| Left panel (branches, remotes, tags, stashes, submodules, worktrees) | ✅ | Context menus broadly match `RepoObjectsTree.ContextActions` |
| Commit info (links, refs, describe, notes, revision links) | ✅ | GPG signature info is **missing** (`browse.showGpgInformation` is inert) |
| Avatars | 🟡 | Initials only; Gravatar and custom providers are not implemented |
| Auto refresh (FileSystemWatcher, IndexWatcher) | ❌ | H1 |
| Build-status column and CI integration | ❌ | 6 providers in `$ORIG/src/plugins/BuildServerIntegration` |
| Multiple repositories open at once | ❌ | Single window, single session. A second `gitext <path>` launch **replaces** the open repo (`main/index.ts` `second-instance`), even while a commit dialog with a typed message is open |
| Console tab (ConEmu) | ❌ | Tools ▸ Git bash opens the system terminal |

### 3.2 Dialogs (100 original `Form*`)

Present and E2E-driven: Commit, Create/Checkout/Rename/Delete branch, Delete remote branch,
Create/Delete tag, Checkout revision, Merge, Reset (current/another/changes), Pull, Push, Clone,
Remotes, Process/Remote process, Command log, Credential prompt, Compare, Reflog, Bisect,
Rebase (interactive editor), Cherry-pick, Revert, Stash, Resolve conflicts (without a 3-way view),
Worktrees, Sparse checkout, Cleanup, .gitignore/.gitattributes/.mailmap editors, Add files, File
history, Blame, Apply/Format patch, Grep, Settings, Dashboard.

Present with a bug: **Submodules** (H3). **Checkout branch** (H2).

**Missing:** `FormGoToLine`, `FormAvailableEncodings`, `FormContributors`,
`FormCommandlineHelp`, `FormPuttyError`, `FormBuildServerCredentials`, `FormMergeSubmodule`,
`FormGitStatistics`/`FormImpact` (Statistics plugin), `FormFixHome`, `FormFilePrompt`,
`FormBrowseDiagnosticsReporter`, `FormChooseTranslation` (the setting exists; no catalog),
first-run wizard / `GitRootIntroductionPage` behavior, and the built-in 3-way merge view (P5-03).

### 3.3 Diff and file viewer (`FileViewer` + Scintilla)

| Original | Status |
|---|---|
| Unified diff, line numbers, intra-line highlight, context lines, whitespace modes, entire file | ✅ |
| Line and hunk staging, unstaging and discard | ✅ |
| Side-by-side (split) layout | ✅ (new; the original has none) |
| **Syntax highlighting** | ❌ (no highlighter in the bundle) |
| **Image diff and preview** | ❌ ("Binary file — no text diff") |
| **Find in file / Go to line** | ❌ |
| **Open with difftool** (any diff) | ❌ No `difftool` launch anywhere; `LaunchKind` declares it, nothing uses it |
| Encoding selection per file | ❌ |
| Blame in the diff viewer, show non-printing chars, vertical ruler, continuous scroll | ❌ (the settings exist but are inert) |
| Submodule diff summary, combined diff for merges (`diffAllParents`) | ❌ |
| Large-file guard | 🟡 20,000-line cap in the text viewer; diff text itself is unbounded (§4.2) |

### 3.4 Commit dialog (`FormCommit`)

Present: staged/unstaged lists, line/hunk staging, amend (with confirmation), reset author,
sign-off, `--no-verify`, GPG modes, templates, message history, commit & push (see **C1**),
close-after options, reset soft and reset all.

Missing or partial:
- **The draft message is lost on close.** The original persists it to `COMMIT_EDITMSG` /
  `GitExtensions.bak` and restores it.
- Message history is **global across repositories** and kept in `localStorage`
  (`commit-dialog.tsx:25`). Messages from repo A show up in repo B. The original keeps it per
  repository.
- No autocompletion (`commit.autocomplete` is inert), and no first-line-length or second-line-empty
  guidance (`commit.ensureSecondLineEmpty` is inert).
- Dead code: `const operation = useOperation(async () => undefined); void operation;` (`:75`).

### 3.5 Hotkeys

`packages/core/src/features/hotkeys/commands.ts`: **37 commands in 4 scopes** (Browse,
RevisionGrid, Commit, FileViewer). The original enums count 49 (FormBrowse) + 45
(RevisionGridControl) + 12 (FormCommit) + 20 (FileViewer) + 23 (RevisionDiffControl) + 5
(RepoObjectsTree) ≈ **154 commands in 7 scopes**. The gap analysis already notes that dispatch
is limited to the browse window.

### 3.6 Plugins and integrations (all ❌)

AutoCompileSubmodules, BackgroundFetch, BuildServerIntegration (AppVeyor, Azure DevOps, GitHub
Actions, GitLab, Jenkins, TeamCity), CreateLocalBranches, DeleteUnusedBranches, FindLargeFiles,
GitHub3 (fork/clone/PR), Gource, ProxySwitcher, ReleaseNotesGenerator, Statistics. There is also
no plugin host or API. The Plugins menu is empty.

For a macOS-first product, **BackgroundFetch**, **DeleteUnusedBranches** and **GitHub PRs** are
the ones users will miss first.

### 3.7 i18n

`@gitext/i18n` exists (64 lines, 7 tests), but only 1 of 47 renderer `.tsx` files imports it. All
UI strings are inline English. The original ships about 30 languages.

---

## 4. Performance

### 4.1 History loading (measured)

Synthetic repository: 100,000 commits on `main`, a merge every 50 commits. I ran the built
`@gitext/core` `RevisionService` + `CliGitRepository` + `NodeGitRunner` directly (the same path
`service-map.ts:430` uses):

| `maxCount` | `getRevisions` (log + parse + layout) | layout alone | IPC payload (V8 structured clone) | heap used |
|---|---|---|---|---|
| 1,000 | 470 ms | ~0 ms | 0.7 MB | 12 MB |
| 10,000 | 481 ms | 12 ms | 11.2 MB | 88 MB |
| 100,000 | 2,372 ms | 2,251 ms | **854.8 MB** | **3.7 GB** |

Scrolling to row 20,000 via the grid's "+1,000 rows" paging (`browse-window.tsx:43,178`) costs
**9.8 s in total**, because each step re-runs `git log -n <limit>` and re-lays out the graph from
row 0 (O(n²) across the scroll).

Causes:
1. **No streaming:** `CliGitRepository.readRevisions` (`packages/core/src/engines/cli.ts:89`)
   awaits the entire `git log` output, then yields **one** batch. `runGit` buffers all stdout
   (`git/execution.ts`). The `AsyncIterable` shape exists; the streaming does not. The original
   parses stdout chunk by chunk as git writes it (`$ORIG/src/app/GitCommands/RevisionReader.cs:269`).
2. **The lane leak (C2)** makes each `GraphRow` carry up to 2,000 `passThroughLanes` and
   `passThroughColors`. That is where the 855 MB comes from.
3. **The full body (`%B`) of every commit** is fetched and sent to the renderer, although the grid
   only shows subjects. The original also reads `%B`, but it keeps it in the process that renders.
4. **Refetch everything on every `repoChanged`:** `useRepoQuery` (`packages/react/src/hooks.ts:50`)
   refetches *every* mounted query (revisions, status, refs, repo state, even settings) on every
   event, with no reason filtering. One stage-file click re-reads and re-lays out 1,000+ commits.
5. `RevisionService`'s "latest request wins" compares `AbortSignal`s, but no caller passes one
   (`service-map.ts:432`). Both sides are `undefined`, so a stale result is never dropped and the
   `git log` is never cancelled.

**Recommended design** (it is the architecture already in `architect.md` §7.2):
stream `git log` in batches of about 500 records. Run the graph layout **incrementally**; it is
already written to carry state forward, so persist `lanes`/`laneColors` between batches. Push
batches to the renderer as events. Send subject-only rows and fetch the body on selection. Add
reason-aware invalidation: a stage operation should not reload history.

### 4.2 Other performance risks

- `runGit` has **no output cap**. A diff of a large generated file, or `getFileContent` of a big
  blob, is buffered whole in main, decoded, cloned over IPC, and parsed in the renderer.
  Cap the size and offer "load anyway".
- `VirtualGrid` calls `setScrollTop` on every scroll event, with no `requestAnimationFrame`
  coalescing. Fine at 24–32 px rows, but it re-renders the grid shell per event.
- `computeGraphWidth`, `buildHighlights` and `computeRelatives` run over all loaded rows whenever
  `rows` changes. That is acceptable only once the lane leak is fixed.
- The command log keeps up to 1,000 entries × 40 KB (`main/command-log.ts:21-22`). Bounded, fine.

---

## 5. Architecture and structure

### 5.1 What is good

- **One-way layering holds:** `core ← protocol/react ← ui-dom ← apps/desktop`, enforced by
  dependency-cruiser. Core has no Node, DOM or Electron imports.
- **argv never goes through a shell.** Everything goes through `ArgumentBuilder`; messages go via
  `-F <file>`; credentials go through a real askpass bridge that has been tested against real
  `git credential fill`.
- **Secure Electron defaults:** `contextIsolation`, `sandbox`, no `nodeIntegration`, a strict CSP
  in `renderer/index.html`, and a preload that exposes only a message pipe.
- **Reusable controls** live in `packages/ui-dom`, so web and mobile can reuse them. Menu and
  hotkey models are data in core, with two renderers (native and classic).
- **Test depth is real:** E2E runs against real repositories, a real HTTP remote with Basic auth,
  and a packaged-app smoke test.

### 5.2 Rule 1 and 2 leakage: git logic in the desktop main process

`apps/desktop/src/main/service-map.ts` is 1,022 lines. Besides mapping method names, it contains:

| Line | Logic that belongs in core |
|---|---|
| `:80-89` `repoFilePath` | Resolving `.git` paths via `rev-parse --git-path` (runs a git command directly) |
| `:93-100` `applyOnePatch` | Deciding mailbox (`git am`) vs. plain diff (`git apply`) |
| `:311-320` `deleteIndexLock` | Locating and deleting `index.lock` (a data-safety decision) |
| `:470-487` `rebase` | Materializing the interactive-rebase todo and reword messages into files |
| `:848-860` `applyPatchFile` | Directory-of-patches ordering and apply loop |
| `:120-127` `session_gitVersion` | Running `git version` |

These need to move into core services on top of the `FileSystem` port, so the future agent/web
host doesn't reimplement them. That is exactly the duplication rule 1 exists to prevent.

### 5.3 Rule 3 leakage: safety policy lives in the UI

Confirmations for reset-hard, discard, force push and drop stash are `ui.dialogs.confirm(...)`
calls in the renderer (for example `commit-dialog.tsx` `resetAll`). `ResetService`, `CleanService`
and `StashService` accept destructive calls unconditionally, and the per-action confirmation
settings are inert (§2.6). Rule 3 says core owns these policies and UI cannot bypass them.
Today any caller can bypass them, including a future agent client.

**Suggestion:** a core `SafetyPolicy` that returns `needs-confirmation { reason }` for
destructive operations unless a confirmation token is passed. It reads the `confirmations.*`
settings.

### 5.4 The IPC contract is untyped and duplicated

- Main: `async method(...args: readonly unknown[])` followed by `args as [...]` casts, for 167
  methods. Renderer: a hand-written interface of the same names (`renderer/services.ts`). The
  names match today (I diffed them). The *argument shapes* are only kept in step by comments, and
  some types are duplicated verbatim (`CleanRequest`, `DiffStatRequest`, `DiffTextOptions`,
  `RepoFileName`).
- **No validation.** Acknowledged in `protocol/src/transport.ts` as future zod work.
- **Errors lose their type.** `serveServices` sends only `error.message`, so `GitError`'s
  `exitCode`, `stderr` and category never reach the UI, which then has to string-match.
- **No cancellation and no timeouts.** `createRemoteServices` keeps a pending promise forever if
  a reply never comes, and there is no way to abort a running request from the renderer.

**Suggestion:** one `defineContract({ method: { params: zodSchema, result: zodSchema } })` in
`@gitext/protocol`. Derive both the server map type and the client proxy type from it, and
serialize `GitError` fields. This becomes mandatory before the agent and web phases.

### 5.5 Security notes (low today, blocking for agent and web)

- `readTextFile(path)` (`service-map.ts:834`) reads **any absolute path**. This contradicts the
  protocol's own "no arbitrary file access crosses the wire" note. Restrict it to paths returned by
  `pickOpenFile` in the same session.
- **Option injection through revision fields:** `buildLogOptionsFromFilter` pushes
  `filter.revisions` straight into argv, and the branch-filter text box feeds it
  (`browse-window.tsx` `getRevisionArgs`). Typing `--output=<file>` makes `git log` write that
  file. `-p` breaks the parser. `main dev` becomes one argument instead of two (the original splits
  on whitespace: `$ORIG/src/app/GitUI/UserControls/RevisionGrid/FilterInfo.cs:457`). Split on whitespace, reject leading `-`, and put `--end-of-options` before revisions.
  `--walk-reflogs` is also smuggled in through the "revisions" array; make it a typed flag.
- **Temp files with repository content are never cleaned up:** `writeCommitMessageFile`,
  `writePatchFile` and the rebase todo directory (`service-map.ts:153-166,479-487`) create
  `mkdtemp` folders that are never removed. Commit messages, notes and patches accumulate in
  `$TMPDIR`. Delete them in a `finally`.

### 5.6 State and persistence

Three stores coexist: `SettingsService` (`settings.json` in userData), renderer `localStorage`
(22 `usePersistedState` keys, including the commit message history and the diff options), and
per-feature JSON stores (scripts, hotkeys, repositories). Diff options live in `localStorage`
while identical settings sit unused in the registry (§2.6). Decide one owner per preference.
Anything a future web or agent client needs goes through `SettingsService`.

### 5.7 Robustness

- **No React error boundary** anywhere in the renderer. One render exception blanks the whole
  window.
- Git not found → an error box, then quit (`main/index.ts:190-198`). That is acceptable, but
  offer "Locate git…" and a download link, as the original's checklist does.

---

## 6. UI and user experience

What already works well:
- The mac "native" skin is thorough: a native menu with accelerators taken from the keymap, a
  unified toolbar, a sidebar, sheets for confirmations, Quick Look, a dock badge, notifications,
  window-state restore, and dark mode that follows the system. Visual regression screenshots exist.
- Empty and loading states (Area 14), popovers for branch and repo switching, a segmented lower
  pane, and a split diff (which the original lacks).
- Dangerous actions show a danger-styled confirmation, and quitting during an operation asks first.

What hurts the experience today, ordered by impact:
1. **The data is stale** (H1). This is the first thing a real user notices, and it undermines
   trust in every other view.
2. **Settings that do nothing** (H4). Users toggle something, see no effect, and conclude that the
   app is broken.
3. **One repository at a time.** On macOS, users expect ⌘N / window tabs for a second repository.
   Opening from Finder, the CLI or a drop replaces the current repo without asking. The original
   allowed several instances.
4. **Commit drafts are lost** when the commit window closes, and message history leaks across
   repositories.
5. **The diff viewer is plain text only.** There is no syntax highlighting, image preview, find,
   go-to-line or external difftool. Diff reading is the core activity in a git client.
6. **Hotkey coverage is about 24%.** Keyboard-driven users of the original lose most of their
   shortcuts (grid navigation by branch, file-list stage toggles, diff navigation).
7. **English only.**
8. **Accessibility is partial:** 113 `aria-*`/`role` attributes across the renderer and ui-dom.
   The grid has keyboard navigation, but there is no documented screen-reader pass on Windows
   (`macos-accessibility-script.md` covers macOS only), and the graph SVG is `aria-hidden` without
   a textual equivalent (for example "merge of X into Y" in the row's accessible name).

---

## 7. Recommended plan (ordered)

**Stop-ship (before anyone points it at a real team repository):**
1. C1: push defaults to no force. Add the E2E "rejected non-fast-forward".
2. C2: fix lane convergence. Add a unit test plus a property test. Re-run the 100k benchmark.
3. H2: implement the stash-checkout policy in core; pass `localChanges` through `checkoutRevision`.
4. H5: fix the 3 `lint:render` errors and add `lint:render` to `pnpm check` so local runs match CI.
5. H3: read `.gitmodules` for submodule URL, branch and name. The E2E suite goes back to 168/168.

**Next (trust and daily use):**
6. H1: file watcher plus refresh on focus, with reason-aware `repoChanged` so staging doesn't
   reload history.
7. H6: stream `git log` and lay out the graph incrementally; send subject-only rows.
8. H4: wire or hide every registry key; add a test that fails for visible keys without a reader.
   Start with `confirmations.*`, `diff.*`, `general.maxCommits`, `git.defaultPullAction`,
   `git.signOffCommits`.
9. Move the §5.2 git logic into core; add a core `SafetyPolicy` (§5.3).
10. Typed and validated IPC contract with structured errors, cancellation and timeouts (§5.4).
11. Clean up temp files, harden revision argv and `readTextFile` (§5.5).

**Parity features, in order of user value:**
12. Diff viewer: syntax highlighting, image diff, find/go-to-line, difftool launch.
13. Commit draft persistence, per-repo history, autocomplete and length guides.
14. Multiple windows (one session per window). `WorkspaceService` is currently single-current.
15. Hotkey scopes and commands up to the original's list.
16. Background fetch, delete merged branches, GitHub PRs, build status (the plugin host comes first).
17. i18n catalog extraction; a Windows CI job; update `PROGRESS.md` and the gap analysis to match
    this review.

---

## Appendix A: settings keys with no reader (133)

Found by searching each registry key outside `registry.ts` itself, as `values["<key>"]` or as a
typed path, across `apps/desktop/src`, `packages/core/src` and `packages/ui-dom/src`.

```
advanced.alwaysShowAdvancedOptions advanced.alwaysShowCheckoutDialog advanced.autoNormaliseBranch
advanced.checkoutLocalChanges advanced.commitAndPushForcedWhenAmend advanced.consoleEmulator
advanced.hideHelpImages advanced.normaliseSymbol appearance.autoScale appearance.avatarCacheDays
appearance.avatarInCommitInfo appearance.avatarProvider appearance.customAvatarTemplate
appearance.dictionary appearance.locale appearance.noImageService appearance.showAuthorAvatars
appearance.showRepoBranch appearance.truncatePath blame.authorFirst blame.detectMoveInAllFiles
blame.detectMoveInFile blame.ignoreWhitespace blame.showAvatar blame.showLineNumbers
blame.showOriginalPath blame.showTime browse.blameInDiffViewer browse.defaultShell
browse.fileHistoryInMain browse.outputHistoryAsTab browse.outputHistoryDepth browse.revisionTooltip
browse.showConsoleTab browse.showGitGrep browse.showGpgInformation buildServer.enabled
buildServer.projectId buildServer.showResultPage buildServer.type buildServer.url
colors.multicolorBranches commit.autocomplete commit.ensureSecondLineEmpty commit.previousMessages
commit.rememberAmend commit.showCommitAndPush commit.showErrorsWhenStaging commit.showResetAll
commit.showResetUnstaged commit.writeInWindow confirm.addTrackingRef confirm.applyStashAfterCheckout
confirm.applyStashAfterPull confirm.branchCheckoutFromPanel confirm.commitAfterResolved
confirm.commitWhenNoBranch confirm.fetchAndPrune confirm.rebaseOnSelected confirm.resolveConflicts
confirm.secondAbort confirm.switchWorktree confirm.undoLastCommit confirm.updateSubmodulesOnCheckout
confirmations.cleanUntracked confirmations.deleteUnmergedBranch confirmations.dropStash
confirmations.forcePush confirmations.push confirmations.resetHard console.emulator console.font
console.style detailed.addMergeLogMessages detailed.mergeGraphLanes detailed.mergeLogCount
detailed.remotesFromServer detailed.renderDiagonals detailed.straightenDiagonals diff.contextLines
diff.whitespaceMode diff.wordWrap diffviewer.allDifftools diffviewer.continuousScroll
diffviewer.diffAllParents diffviewer.gitColoring diffviewer.omitUninteresting
diffviewer.rememberAppearance diffviewer.rememberContextLines diffviewer.rememberEntireFile
diffviewer.rememberIgnoreWhitespace diffviewer.rememberNonPrinting
diffviewer.rememberSyntaxHighlighting diffviewer.reverseBackground
diffviewer.submoduleInSeparateWindow diffviewer.verticalRuler fonts.application fonts.code
fonts.commit fonts.eolGlyph fonts.monospace general.checkUncommittedInCheckout
general.cloneDestination general.closeProcessDialog general.followRenames general.followRenamesExact
general.limitCommits general.maxCommits general.quickSearchTimeout general.showAheadBehind
general.showGitCommandLine general.showStashCount general.showStatusForArtificial
general.showStatusInToolbar general.showSubmoduleStatus general.stashUntrackedInAutostash
general.updateSubmodules general.useHistogramDiff git.defaultPullAction git.linuxToolsDir git.path
git.signOffCommits sorting.branchesBy sorting.branchesOrder sorting.prioBranchNames
sorting.prioRemoteNames sorting.revisions ssh.autostartPageant ssh.client ssh.otherPath ssh.pageant
ssh.plink ssh.puttygen
```

A key read indirectly (for example through a computed key name) would be a false positive here.
Spot checks (`interfaceStyleOf`, `dockBadgeModeOf`, `terminalAppOf`) were correctly counted as
read.

## Appendix B: reproduction scripts

Both were run from the repo root against the built `dist/` output of `@gitext/core` and
`@gitext/node`.

**Lane leak** (`layoutRevisionGraph` on 5 commits):

```js
import { layoutRevisionGraph } from "./packages/core/dist/features/index.js";
const rev = (id, parents) => ({ objectId: id.padEnd(40, "0"), parentIds: parents.map((p) => p.padEnd(40, "0")), refs: [] });
const rows = layoutRevisionGraph([rev("a", ["b", "c"]), rev("c", ["d"]), rev("b", ["d"]), rev("d", ["e"]), rev("e", [])]);
// rows for d and e report passThroughLanes [1]: lane 1 never ends
```

**Scale benchmark:** create 100k commits with `git fast-import` (a merge every 50 commits), then
time `new RevisionService(new CliGitRepository({ runner: new NodeGitRunner(...), codec: iconvTextCodec, workingDir }))
.getRevisions({ maxCount })` for 1k, 10k and 100k. Measure the payload with `v8.serialize(page).length`.
