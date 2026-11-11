# Phase V2: Native workbench

**Goal:** the daily git loop works entirely in native VS Code surfaces: the GitExt view container
(repositories, branches, remotes, tags, stashes, submodules, worktrees), the GitExt SCM provider, native
diffs with line staging, quick picks, status bar, context keys and menus, open/init/close repository.

**Gate:**
- Integration flow on a fixture repo: edit a file → see it in SCM "Changes" → open changes → stage two
  selected lines → commit from the SCM input → push to the fixture remote → checkout another branch from
  the Branches tree → status bar shows the new branch.
- Every tree's context-menu entry (desktop checklist §5) runs its command (parametrized test).
- `contributions-spec.md` conformance test green.
- Isolation check and desktop suites green.

**Waves:** **A:** V2-01, V2-03, V2-06, V2-08 · **B:** V2-02, V2-04, V2-07 · **C:** V2-05, V2-09, V2-10.

---

### V2-01 · GitExt view container, Repositories view and welcome views
- **Lane:** VSC · **Size:** M · **Agent fit:** any
- **Depends on:** V1-02, V1-04 · **Unblocks:** V2-02 · **Parallel-safe with:** V2-03, V2-06, V2-08
- **Read first:** `apps/desktop/src/renderer/dashboard.tsx`; `packages/core/src/features/repo-history`; `packages/core/src/services/repo-history-service.ts`; checklist §20; `contributions-spec.md` §2.
- **Creates / modifies:** manifest `viewsContainers`, `views`, `viewsWelcome`; `apps/vscode/src/host/workbench/views/repositories-tree.ts`; commands `openRecent`, `pinRepository`, `unpinRepository`, `removeRecent`, `setRepositoryCategory`, `clearRecent`, `selectActiveRepository`; tests.
- **Steps:**
  1. Tree groups: **Open** (sessions in this window, active marked), **Pinned**, user **categories**, **Recent**; each item shows name, shortened path (core path-shortening strategy), and current branch when the dashboard setting is on.
  2. Item click: open repo (adds the folder to the workspace only on explicit "Add to Workspace"; default is open session-only, which works for out-of-workspace repos). A missing folder shows a warning icon and "Locate…"/"Remove" actions (desktop `dashboard-error` behaviour).
  3. `gitext.openRecent` QuickPick with the same grouping and search.
  4. Welcome content: no repo → buttons Open / Clone / Init + recent list link.
- **Acceptance:**
  - [ ] Pin/unpin, category set/remove, remove from list, clear all (with confirm) persist across reload (integration).
  - [ ] Missing folder renders as an error item and never throws.
- **Verify:** `pnpm --filter @gitext/vscode test -- repositories-tree`; `test:integration -- repositories`.
- **Out of scope:** clone/init flows (V2-10, V4-04).

### V2-02 · Repository object trees: branches, remotes, tags, stashes, submodules, worktrees
- **Lane:** VSC · **Size:** L · **Agent fit:** any
- **Depends on:** V1-06, V2-01, V2-06 · **Unblocks:** V4-05, V4-10, V4-13 · **Parallel-safe with:** V2-04, V2-07
- **Read first:** `apps/desktop/src/renderer/browse/left-panel/repo-objects-tree.tsx`; `apps/desktop/src/renderer/branch-names.ts`; `packages/core/src/services/refs-service.ts`; checklist §5; `contributions-spec.md` §3 menus, §4 `viewItem`.
- **Creates / modifies:** `apps/vscode/src/host/workbench/views/{branches,remotes,tags,stashes,submodules,worktrees}-tree.ts`, `tree-model.ts` (shared folder grouping, ported); manifest menus; tests.
- **Steps:**
  1. Branches: `/` folders (collapsed), current branch bold via `description` + icon, ahead/behind in description, upstream in tooltip; double-click/primary command = checkout (core `CheckoutService` with local-changes handling via V2-06 flow).
  2. Remotes → remote branches (folders); Tags (folders); Stashes (message, date; click = show stash diff list in a QuickPick → native diff); Submodules (status icon; click opens as repo); Worktrees (path; click opens as repo, "Open in New Window").
  3. Context menus per `viewItem`, mirroring desktop §5 exactly; entries that need dialogs from V4 are declared now and wired as V4 lands (until then they show "coming in V4" only in dev builds; release builds hide them via `when`).
  4. Title actions: refresh, collapse all, filter (`TreeView` find widget is built in; add a "Filter…" InputBox for branch name patterns).
  5. Refresh on `repoChanged` with reason `refs` / `stash` / `submodules` / `worktrees` only; refs read uncached (desktop rule).
- **Acceptance:**
  - [ ] Fixture with `feature/a`, `feature/b`, remote `origin` + 3 branches, 2 tags, 1 stash, 1 submodule, 1 worktree renders the expected tree (snapshot of `TreeItem` labels/contextValues).
  - [ ] Parametrized test: every `viewItem` context entry invokes its command id with the node argument.
  - [ ] Checkout by double-click on a dirty tree follows the local-changes choice (integration).
- **Verify:** `pnpm --filter @gitext/vscode test -- trees`; `test:integration -- trees`.
- **Out of scope:** the dialogs those menus open (V4).
- **Notes:** "Filter for selected" opens/updates the Browse panel filter (V3-04); dev-only until V3 lands.

### V2-03 · `gitext:` content provider and diff commands
- **Lane:** VSC · **Size:** M · **Agent fit:** any
- **Depends on:** V1-05 · **Unblocks:** V2-04, V2-05, V3-06, V4-* · **Parallel-safe with:** V2-01, V2-06, V2-08
- **Read first:** `apps/desktop/src/renderer/browse/diff/{diff-tab,file-viewer}.tsx`; `packages/core/src/git/commands/read.ts` (show, cat-file); checklist §7.2, §7.5.
- **Creates / modifies:** `apps/vscode/src/shared/gitext-uri.ts` (encode/decode `gitext:/<path>?{"repo","ref"}` — `ref` is an object id, `:0` index, `:1/:2/:3` stages, or `EMPTY`); `apps/vscode/src/host/workbench/diff/{content-provider,diff-commands}.ts`; commands `openChanges`, `openFile`, `openFileAtRevision`; tests.
- **Steps:**
  1. Provider returns text decoded with core's codec (respect `i18n.commitEncoding`, file encoding falls back to UTF-8); binary → a short placeholder text with "Open externally" (images: write to a temp file under `globalStorageUri` and open with `vscode.open` so the image preview works).
  2. Large file guard from core settings (desktop limit); above it, show the guard text.
  3. Diff pairs: worktree vs index, index vs HEAD, commit vs first parent (merge commits: choose parent via QuickPick, or all-parents setting), range A→B, rename-aware (old path on the left).
  4. Titles: `file.ts (Index ↔ Working Tree)`, `file.ts (abc1234^ ↔ abc1234)`.
  5. `gitext.diff.ignoreWhitespace` toggle uses VS Code's `diffEditor.ignoreTrimWhitespace` for display; staging always uses exact content.
- **Acceptance:**
  - [ ] URI codec round-trips paths with spaces, `#`, `?`, non-ASCII (property test).
  - [ ] Integration: open changes for modified, added, deleted, renamed and binary files; content matches `git show`.
  - [ ] Latin-1 encoded file shows correctly when the repo config says so.
- **Verify:** `pnpm --filter @gitext/vscode test -- gitext-uri content-provider`; `test:integration -- diff`.
- **Out of scope:** staging from the diff (V2-05).
- **Notes:** working-tree side is always the real `file:` URI so the user can edit in the diff.

### V2-04 · SCM provider "GitExt"
- **Lane:** VSC · **Size:** L · **Agent fit:** any
- **Depends on:** V1-06, V1-07, V2-03 · **Unblocks:** V2-05, V4-01, V4-08 · **Parallel-safe with:** V2-02, V2-07
- **Read first:** VS Code SCM API guide; `apps/desktop/src/renderer/browse/file-status/file-status-list.tsx`; `packages/core/src/services/{staging-service,commit-service,reset-clean-service}.ts`; checklist §7.2, §10.
- **Creates / modifies:** `apps/vscode/src/host/workbench/scm/{scm-provider,resource-groups,input-box,scm-commands}.ts`; manifest menus `scm/*`; tests.
- **Steps:**
  1. One `SourceControl` per session (id `gitext`, label `GitExt`, rootUri = repo). Groups: **Merge Conflicts**, **Staged Changes**, **Changes**, **Untracked** (hide empty). Status letters/colors through `ThemeIcon`/`decorations`; renames show `old → new` in tooltip.
  2. Resource commands: click = open changes (V2-03); inline stage/unstage/discard; context: open file, file history, blame, assume unchanged, skip worktree, stop tracking, add to .gitignore (wired in V4-13), copy path.
  3. Discard asks first (modal, core confirmation rules); untracked delete is explicit ("Delete file").
  4. Input box: placeholder `Message (Ctrl+Enter to commit on "branch")`; `acceptInputCommand` = `gitext.commit` → `CommitService` with core guards; the message is persisted to `.git/COMMITMESSAGE` on change (debounced) like desktop; commit template pre-fills.
  5. `count` = changed files (badge); `scm/title` actions per `contributions-spec.md` §3.
  6. `gitext.scm.enabled=false` disposes providers live.
- **Acceptance:**
  - [ ] Integration: modify/add/delete/rename/conflict fixtures appear in the right groups; stage/unstage/discard work; commit from the input box creates a commit with the message.
  - [ ] Commit with nothing staged and not amending → core's "no changes" message, no git commit run.
  - [ ] Two repos → two providers, each with the right count.
- **Verify:** `pnpm --filter @gitext/vscode test -- scm`; `test:integration -- scm`.
- **Out of scope:** full commit dialog options (V4-01); conflict resolution actions (V4-08).
- **Notes:** coexists with `vscode.git` (D2): titles always say "GitExt".

### V2-05 · Line and hunk staging from the diff editor
- **Lane:** VSC · **Size:** M · **Agent fit:** any
- **Depends on:** V2-03, V2-04 · **Unblocks:** — · **Parallel-safe with:** V2-09, V2-10
- **Read first:** `packages/core/src/features/patches`; `apps/desktop/src/renderer/browse/diff/file-viewer.tsx` (selection → patch); checklist §7.5.
- **Creates / modifies:** `apps/vscode/src/host/workbench/diff/{range-staging,line-change-mapper}.ts`; commands `stageSelectedRanges`, `unstageSelectedRanges`, `revertSelectedRanges`; menus `editor/context` + `editor/title` when `isInDiffEditor && resourceScheme == file` (stage, revert) or `resourceScheme == gitext` (unstage); keybindings none by default; tests.
- **Steps:**
  1. Compute line changes between the two diff sides (map editor selections to hunks/lines, ported mapping helper).
  2. Build a patch via core `features/patches` (stage = `apply --cached`; unstage = reverse against index; revert = reverse against working tree, with confirmation).
  3. Next/previous change uses VS Code's built-in diff navigation (no custom command).
- **Acceptance:**
  - [ ] Unit: selection covering part of a hunk produces the same patch text as desktop for the shared fixtures (port the desktop/core patch fixtures).
  - [ ] Integration: stage 2 of 5 changed lines → index contains exactly those lines.
  - [ ] Revert selected ranges asks first; cancel changes nothing.
- **Verify:** `pnpm --filter @gitext/vscode test -- range-staging`; `test:integration -- range-staging`.
- **Out of scope:** staging inside the commit dialog webview (V4-01).

### V2-06 · Quick-pick library: ref pickers and multi-step input
- **Lane:** VSC · **Size:** M · **Agent fit:** any
- **Depends on:** V1-05 · **Unblocks:** V2-02, V4-* · **Parallel-safe with:** V2-01, V2-03, V2-08
- **Read first:** `apps/desktop/src/renderer/dialogs/pickers.tsx`; `packages/core/src/domain` rules (branch-name normalization); checklist §9.2, §9.3, §9.9.
- **Creates / modifies:** `apps/vscode/src/host/workbench/pick/{ref-picker,commit-picker,multi-step,validators}.ts`; commands `checkoutBranch`, `createBranch`; tests.
- **Steps:**
  1. `pickRef({ kinds, placeholder, allowExpression })`: grouped separators (Local, Remote, Tags), icons, ahead/behind, last commit subject; typing an expression resolves with `rev-parse` (inline error item if it names nothing).
  2. `pickCommit`: recent N commits of the current branch + expression entry.
  3. `MultiStepInput` helper (back button, validation, step counter).
  4. Checkout branch flow: pick ref → if remote, choose tracking name (normalized) or detached → if dirty, choose local-changes mode (Don't change / Merge / Stash / Reset with confirm) → run via V1-07.
  5. Create branch flow: name (live validation + normalization preview per settings) → start point → checkout after (toggle button).
- **Acceptance:**
  - [ ] Unit: name validation table (spaces, `..`, `@{`, leading `-`, lock suffix) matches core rules.
  - [ ] Integration: checkout remote branch creates a tracking branch with a custom name; dirty tree + Stash mode restores changes after checkout.
- **Verify:** `pnpm --filter @gitext/vscode test -- pick`; `test:integration -- checkout`.
- **Out of scope:** the full Checkout dialog webview (V4-05) — the quick flow covers its options.

### V2-07 · Status bar
- **Lane:** VSC · **Size:** S · **Agent fit:** any
- **Depends on:** V1-06 · **Unblocks:** V4-09 · **Parallel-safe with:** V2-02, V2-04
- **Read first:** `apps/desktop/src/renderer/browse/toolbars.tsx` (branch button, push/pull counts); `contributions-spec.md` §4, §6.
- **Creates / modifies:** `apps/vscode/src/host/workbench/status-bar.ts`; tests.
- **Steps:**
  1. Items (left, after VS Code's own): `$(repo) name` (only when >1 repo; click = `selectActiveRepository`), `$(git-branch) branch` (click = `checkoutBranch`; detached shows short hash), `$(sync) ↓n ↑m` (click = pull/push QuickPick), and an operation item `$(warning) Rebasing 2/5` with click → QuickPick Continue/Skip/Abort (wired in V4-09).
  2. Hidden when `gitext.statusBar.enabled=false`.
- **Acceptance:**
  - [ ] Tests for each state: clean, detached, ahead/behind, merging, rebasing with counters.
- **Verify:** `pnpm --filter @gitext/vscode test -- status-bar`.

### V2-08 · Context keys, menu wiring and contributions conformance
- **Lane:** VSC · **Size:** M · **Agent fit:** any
- **Depends on:** V1-04, V1-06 · **Unblocks:** all later menus · **Parallel-safe with:** V2-01, V2-03, V2-06
- **Read first:** `contributions-spec.md` (whole); `packages/core/src/features/app-menu` (enabled-state rules to reuse as data).
- **Creates / modifies:** `apps/vscode/src/host/workbench/{context-keys,command-registry}.ts`; `apps/vscode/scripts/check-contributions.mjs` + test; manifest `commandPalette` hides.
- **Steps:**
  1. `ContextKeys` recomputes from the active session on `repoChanged` and active-repo change (keys of spec §4).
  2. `CommandRegistry.register(id, handler)` wraps every handler: resolve repo argument, check `canStartOperation` where the command mutates, catch and present errors (V1-07). All commands go through it (G4).
  3. `check-contributions.mjs`: every command in the manifest is registered (reads a generated list from a registry export), every id in `contributions-spec.md` §3 exists in the manifest and vice versa, every `when` uses only known keys.
- **Acceptance:**
  - [ ] Conformance test runs in `pnpm --filter @gitext/vscode test` and fails on an unregistered command (fixture).
  - [ ] Context keys table-driven test for clean / merging / rebasing / detached / no repo.
- **Verify:** `pnpm --filter @gitext/vscode test -- contributions context-keys`.
- **Notes:** reuse core `features/app-menu` `when` predicates where they exist (import, not copy).

### V2-09 · File decorations and explorer/editor integration
- **Lane:** VSC · **Size:** S · **Agent fit:** any
- **Depends on:** V2-04 · **Unblocks:** — · **Parallel-safe with:** V2-05, V2-10
- **Read first:** VS Code `FileDecorationProvider`; `contributions-spec.md` §6 `gitext.decorations.enabled`.
- **Creates / modifies:** `apps/vscode/src/host/workbench/decorations.ts`; manifest `explorer/context`, `editor/title/context`; tests.
- **Steps:**
  1. Decorations (status letter + theme color) for changed/untracked/conflicted/ignored files; `auto` = off while `vscode.git` is active (`extensions.getExtension("vscode.git")?.isActive` and `git.enabled`).
  2. Explorer/editor context: File history (V3-09), Blame (V3-08), Open in GitExt Browse (selects the file filter), Add to .gitignore (V4-13).
- **Acceptance:**
  - [ ] `auto` mode: no decorations with built-in git on; decorations on when `git.enabled=false` (integration).
- **Verify:** `pnpm --filter @gitext/vscode test:integration -- decorations`.

### V2-10 · Open, init and close repository
- **Lane:** VSC · **Size:** M · **Agent fit:** any
- **Depends on:** V1-04, V2-01 · **Unblocks:** V4-04 (clone opens result) · **Parallel-safe with:** V2-05, V2-09
- **Read first:** `apps/desktop/src/main/service-map.ts` (`openRepository`, `initRepository`, `assertGitRepository`); `apps/desktop/src/renderer/dialogs/repo-tools-dialogs.tsx` (`InitRepositoryDialog`); `packages/core/src/features/repository-target.ts`; checklist §16.
- **Creates / modifies:** `apps/vscode/src/host/workbench/repo-commands.ts`; commands `openRepository`, `initRepository`, `closeRepository`; tests.
- **Steps:**
  1. Open: folder dialog → validate (core `revParse --git-dir`), clear error for non-repos → session + recents; QuickPick "Open in this window / Add to workspace / Open in new window".
  2. Init: folder (may not exist yet) → Personal or Central (bare, shared) → core init command → open (personal) or notify (central, not opened; desktop behaviour). Re-init over an existing repo is safe and says so. The repository name is detected by core `resolveRepositoryTarget` (shared with the desktop dialog; do not re-implement it): a picked folder is the repository and its name is shown at once (QuickPick title or confirmation); a name typed first makes the picked folder its parent.
  3. Close: dispose session; if it was a workspace folder, offer to remove it from the workspace.
- **Acceptance:**
  - [ ] Integration: init personal in a new folder opens it; init central creates a bare repo and does not open it; opening a non-repo shows the error and changes nothing.
- **Verify:** `pnpm --filter @gitext/vscode test:integration -- repo-commands`.
