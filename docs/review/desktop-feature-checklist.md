# Desktop feature checklist (trace · test · verify)

How to run and write the automated tests: [`../testing/`](../testing/README.md).

Use this to review `apps/desktop` (and the shared code behind it) without missing anything. It is
built from the code as of 2026-09-25, not from memory: menus from `browse/menus.ts`, toolbars from
`browse/toolbars.tsx`, context menus from `revision-grid/grid-context-menu.ts`,
`left-panel/repo-objects-tree.tsx`, `file-status/`, `diff/diff-tab.tsx`, dialogs from
`renderer/dialogs/*`, settings from `packages/core/src/features/settings/registry.ts`, hotkeys from
`features/hotkeys/keymap.ts`.

Related: [`../plan/01-master-parity/phase-6-ui-migration-gap-analysis.md`](../plan/01-master-parity/phase-6-ui-migration-gap-analysis.md)
(per-surface status vs the original), [`../plan/01-master-parity/original-ui-layout-reference.md`](../plan/01-master-parity/original-ui-layout-reference.md)
(expected layout), [`../convention.md`](../convention.md) (rules).

## How to use

1. Copy this file to a dated review, e.g. `docs/review/2026-10-02-review.md`, and tick boxes there.
   Keep this file as the clean template; **update it in the same PR that adds or removes a feature**.
2. Run the automated gates first (§0). Then walk the manual sections against a real repo (§26).
3. Tags on an item:
   - **`E2E:name`**: driven by `apps/desktop/e2e/name.test.ts` (a green run covers it; still eyeball it once).
   - **`UNIT`**: covered by unit tests in `packages/*/test`.
   - **`GAP`**: known missing or partial; do not expect it to work (see the gap analysis).
   - No tag: manual only. These are the ones most likely to be missed.
4. For each dialog use the **dialog rules** in §1 (they apply to every dialog, so they are not repeated).
5. Any bug found: add a test in the matching e2e/unit suite, then tick the box.

Legend: `[ ]` not checked · `[x]` verified · `[~]` partly · `[-]` not applicable.

---

## 0. Automated gates (run first)

- [ ] `pnpm i` succeeds (Node 22 per `.nvmrc`; Node 24 warns but works)
- [ ] `pnpm check`: boundaries + typecheck + lint + tests, all 24 tasks green
- [ ] `pnpm lint:render`: no inline conditions in JSX (`?:`, `&&`, `||`, `??`, IIFE) anywhere in `*.tsx`
- [ ] `pnpm boundaries`: no dependency violations, no cycles (`core ← protocol/react ← ui-dom ← apps/*`)
- [ ] `pnpm --filter @gitext/core test`: 380+ tests
- [ ] `pnpm --filter @gitext/ui-dom test`: menu-model, tree-view, dialog, popover, native-menu-host, tool-strip
- [ ] `pnpm --filter @gitext/desktop test`: icon coverage, text filter, packaging config
- [ ] `pnpm --filter @gitext/desktop build` then e2e (needs a display; `xvfb-run` on Linux):
      `pnpm --filter @gitext/desktop test:e2e` (or `npx vitest run --config vitest.e2e.config.ts` in
      `apps/desktop`): 15 files, 115 tests on macOS (the macOS-only files skip elsewhere)
- [ ] macOS extras: `pnpm --filter @gitext/desktop test:visual` (screenshot baselines, run alone) and, after
      `pnpm --filter @gitext/desktop dist:mac:dir`, `e2e/packaged-app.test.ts` (packaged app)
- [ ] Failures leave `apps/desktop/test-results/*.png`: open them before debugging
- [ ] Rules spot check (CLAUDE.md): no git argv built in apps; `undefined` not `null`; no default
      exports; `.js` import extensions; comments on non-trivial logic; no credentials in logs

## 1. Rules that apply to every dialog

- [ ] Opens centered, modal (dims and blocks the window behind), title and icon match the original
- [ ] Escape closes it; with two dialogs stacked, only the topmost closes `UNIT`
- [ ] Enter submits when the dialog has a primary action; focus starts in the first field
- [ ] OK is disabled while required input is missing or data (branches, remotes) has not loaded
- [ ] While running: buttons disabled, spinner shown; no double submit
- [ ] Failure keeps the dialog open with the git error inline (`dialog-error`), input preserved
- [ ] A merge/rebase/cherry-pick that stops on conflicts closes the dialog, shows the banner and
      a notice (not an error box) `E2E:history-operations`
- [ ] Success closes it and the main window refreshes (grid, left panel, badges, status)
- [ ] Resizable dialogs keep a sensible minimum; persisted sizes/splitters restore (§25)
- [ ] Every input has an accessible name (`aria-label`/label); tab order is logical
- [ ] Mnemonics (`&`) are stripped from captions; `&&` shows a literal `&`  `UNIT`
- [ ] Works in light and dark theme; no clipped text at 1280×720
- [ ] Destructive actions (delete, discard, drop, force, abort) ask for confirmation, and the
      confirmation can be disabled only via Settings → Confirmations

## 2. App shell

- [ ] Launch with no repo shows the Dashboard (§20); launch with a repo argument opens it
- [ ] `open last working directory on startup` setting honored
- [ ] CLI verbs parse: `browse commit push pull fetch clone settings` + path `UNIT`
- [ ] Single-instance lock: a second launch forwards its verb/path to the running window
- [ ] Native menu (main) and in-window menu strip both work; macOS app-menu variant
- [ ] Window title reflects the repo path and current branch
- [ ] Reload of the renderer restores the open repository (bridge state)
- [ ] Security baseline: contextIsolation on, sandboxed preload, only `send`/`onMessage` exposed;
      CSP forbids inline/remote scripts and `data:` images; `openExternal` only allows
      `http(s)`/`mailto` (a crafted commit message must not launch a file)
- [ ] Toast notifications appear, stack, auto-dismiss; error toasts stay readable
- [ ] Repo-changed events refresh views (edit a file outside the app, watcher updates the badge)
- [ ] Window focus refreshes status

## 3. Menu strip (browse window)

Check each entry: label, icon, shortcut text, enabled/disabled state, action, and that the
in-progress-operation gating disables it when it must (`canStartNewOperation`). This section
describes the **classic** menu strip (Windows, Linux, macOS Classic); on macOS with the Native style
the same commands live in the native menu bar, regrouped: see §28.1.

### 3.1 Start
- [ ] Create new repository… (§16 init) · Open… `Ctrl+O` · Favorite repositories (or “(none)”)
- [ ] Recent repositories (or “(none)”) + Clear list · Clone repository… · Exit `Ctrl+Q`

### 3.2 Dashboard
- [ ] Goes back to the Dashboard without closing the app

### 3.3 Repository
- [ ] Refresh `F5` · File Explorer `Ctrl+Shift+O`
- [ ] Remote repositories… (§8.4) · Manage submodules… · Update all submodules · Synchronize all submodules
- [ ] Manage worktrees… · Edit .gitignore · Edit .git/info/exclude · Edit .gitattributes · Edit .mailmap
- [ ] Sparse Working Copy
- [ ] Git maintenance ▸ Compress git database · Recover lost objects… · Delete index.lock · Edit local .git/config
- [ ] Repository settings… (opens Settings on the repository scope)
- [ ] Close (go to Dashboard)

### 3.4 Commands
- [ ] Commit… `Ctrl+Space` · Undo last commit… (soft reset, confirms) · Pull/Fetch… `Ctrl+Down` · Push… `Ctrl+Up`
- [ ] Manage stashes… · Reset changes… · Clean working directory… · Add files…
- [ ] Create branch… · Delete branch… · Checkout branch… `Ctrl+.` · Merge branches… · Rebase… · Solve merge conflicts…
- [ ] Create tag… · Delete tag…
- [ ] Cherry pick… · Archive revision… · Checkout revision… · Bisect… · Show reflog…
- [ ] Format patch… · Apply patch… · View patch file…
- [ ] Items that take a revision pre-fill the selected commit

### 3.5 Navigate
- [ ] Go to current revision `Ctrl+Shift+C` · Go to commit… `Ctrl+G` · parent · child
- [ ] Go to merge base (enabled only with exactly 2 commits selected)
- [ ] Find in list… `Ctrl+F` opens the find bar

### 3.6 View
- [ ] Show all branches / current branch only / filtered branches (radio behavior, checked state)
- [ ] Show reflog · Show only first parent
- [ ] Column toggles: revision graph (on by default), author name, date, commit ID, author avatars (persist after restart) `E2E:browse`
- [ ] Show left panel · Show lower pane · Commit info position (below / left / right)
- [ ] Git command log `F12`

### 3.7 Plugins
- [ ] Menu present but empty `GAP` (P6-12)

### 3.8 Tools
- [ ] Git bash (opens the system terminal `GAP`: no embedded console) · Git command log · Settings…

### 3.9 Help
- [ ] User manual · Changelog · Translate · Donate · Report an issue · Check for updates · About

## 4. Toolbars

### 4.1 Main toolbar
- [ ] Refresh `F5` · toggle left panel · toggle split view layout · commit-info position menu
- [ ] Working directory / repo button: shows repo name; menu (Open…, Close…, recent list, Configure this menu…)
- [ ] Current branch button + Checkout branch… / Create branch… menu
- [ ] Pull split button: default action, Pull… (dialog), Pull – merge, Pull – rebase, Fetch,
      Fetch all, Fetch and prune all `E2E:remote` (Fetch)
- [ ] Push button (badge ↑ahead / ↓behind counts) `E2E:remote`
- [ ] Commit button (changed-file count in parentheses) opens the commit dialog
- [ ] Stash split button: Stash changes, Stash staged, Stash pop, Manage stashes…, Create a stash…
- [ ] File Explorer · Git bash · Settings
- [ ] Disabled states while an operation is in progress

### 4.2 Filter toolbar
- [ ] Branch filter text box + Filter text box with “what to filter by” (message / committer / author / diff contains)
- [ ] Which branches to show (all / current / filtered) · Show reflog · Show only first parent
- [ ] Advanced filter… (§9.1) · Reset path filter · Reset revision filters

### 4.3 Scripts toolbar
- [ ] Appears when scripts with a toolbar entry exist; clicking runs the script

## 5. Left panel (repo objects tree)

- [ ] Roots: Branches, Remotes, Worktrees, Tags, Submodules, Stashes; Branches and Remotes start expanded
- [ ] Twisty toggles without selecting; “Collapse all” button; search box filters
- [ ] Branch names containing `/` group into folders (start collapsed)
- [ ] Current branch is bold; ahead/behind shown
- [ ] Double-click a local branch checks it out `E2E:branches-tags`
- [ ] **Branch menu**: Checkout · Merge into current… · Rebase current on… · Reset current to here… ·
      Create branch… · Rename… `E2E:branches-tags` · Delete… · Push… · Filter for selected · Copy to clipboard
- [ ] **Remote menu**: Fetch all branches · Prune all branches · Open remote URL in browser · Manage remotes…
- [ ] **Remote branch menu**: Fetch & checkout… · Merge into current… · Delete remote branch… `E2E:remote` · Filter · Copy
- [ ] **Tag menu**: Checkout (detached HEAD)… · Create branch… · Delete tag… · Copy
- [ ] **Stash menu**: Apply · Pop · Drop… (confirms)
- [ ] **Stashes root menu**: Stash changes · Stash staged changes · Manage stashes…
- [ ] **Submodule menu**: Open this repository · Update · Synchronize · Manage submodules… ; root: Update all / Synchronize all
- [ ] **Worktree menu**: Open this worktree · Show in folder · Copy path · Manage worktrees…
- [ ] **Branches root**: Delete branches…
- [ ] Data refreshes after any ref change (refs are read uncached, no stale branches)

## 6. Revision grid

- [ ] Columns: graph, Message, Avatar (optional), Author Name, Date, Commit ID; resizable, hideable, widths persist
- [ ] Graph lanes/merges render (canvas); diagonals/straightening per Detailed settings
- [ ] Active branch highlighted: the checked-out commit, its ancestors and everything merged or rebased into it keep lane colors; other branches' lines, dots and row text are dimmed (`Colors ▸ Draw non relatives graph/text gray`, both on by default) `E2E:graph-highlight`
- [ ] Highlight follows checkout (switching branch flips which commits are dimmed); a shared base commit stays highlighted `E2E:graph-highlight`
- [ ] Every branch line has its own color from the original's seven `GraphBranch` slots (`GraphBranch8` is unused); neighboring lanes never share a color; the colors come from the active theme `E2E:graph-highlight` (see [`../color-schema.md`](../color-schema.md))
- [ ] Nodes: a commit with a branch or tag is a square, others circles; the checked-out commit has the 2px outline `E2E:graph-highlight`
- [ ] Ref labels: local branch / remote branch / tag / other in the theme's Branch / RemoteBranch / Tag / OtherTag colors; "Fill git ref labels" tints them; the checked-out branch is bold with a filled arrow `E2E:graph-highlight`
- [ ] Per-remote label color (Remotes dialog ▸ Color / Reset, stored as `remote.<name>.color`) `E2E:remote`
- [ ] Row backgrounds: alternate rows, authored-by-me rows (`user.email`), inactive selection `E2E:graph-highlight`
- [ ] Colors page: themes System / Light / Light+ / Dark / Dark+ and the Colorblind variation change the palette live `E2E:settings-dashboard`
- [ ] Ref labels: local (green), remote (red), tag (blue), current bold; “Fill git ref labels” setting
- [ ] Artificial rows: “Current working directory (n files)” and “Commit index” with file counts
- [ ] Virtual scrolling stays smooth on a large history; “limit commits” setting honored
- [ ] Single, ctrl/cmd, and shift multi-select; selection drives the lower pane
- [ ] Quick search (type in grid / find bar) with timeout setting
- [ ] Double-click a commit → Diff tab; double-click the artificial row → commit dialog
- [ ] Filters apply live (branches, text, path, advanced) `E2E:browse`
- [ ] Alternate background, multicolor, non-relatives gray, highlight authored revisions
- [ ] Relative/absolute date format setting
- [ ] Bisect in progress: rows show good/bad markers, banner appears

### 6.1 Grid context menu
- [ ] Copy to clipboard ▸ hash, short hash, message (first line / full), author, date
- [ ] Push branch… · Merge into current branch… · Reset current branch to here… · Reset another branch to here…
- [ ] Create new branch here… · Create new tag here… · Checkout this commit…
- [ ] Revert this commit… `E2E:history-operations` · Cherry pick this commit… · Archive this commit…
- [ ] Advanced ▸ fixup / squash / amend commit · Rebase current branch on this commit…
- [ ] Navigate ▸ parent / child / current revision / go to commit… · Select in left panel
- [ ] View ▸ File history of selected path… · Find in this commit's files…
- [ ] Compare ▸ selected commits (2 selected) / to branch… / with current branch / to working directory
- [ ] Bisect items appear only while bisecting: good / bad / skip / stop `E2E:history-operations`
- [ ] Artificial rows: Reset changes… and Commit…
- [ ] Items hidden when they do not apply (detached HEAD, multiple selection, no branch on row)

## 7. Lower pane

### 7.1 Commit tab (commit info)
- [ ] Avatar, Author (mail link), Date / Author date + Committer + Commit date when different
- [ ] Commit hash, Children and Parents as links that jump the grid
- [ ] Full message; refs block: contained in branches / tags (capped at 10 with “show all”), describe
- [ ] Revision links from Settings → Revision links (message + branch names), open in browser `E2E:settings-dashboard`
- [ ] Context menu: Copy commit info · Copy link · Show all branches/tags · Add notes… (§14)
- [ ] Artificial rows show a summary with the file count

### 7.2 Diff tab
- [ ] File list (§7.4) + diff viewer (§7.5) for the selected commit / range / working tree / index
- [ ] Two commits selected → diff A→B `E2E:browse`
- [ ] Merge commit: per-parent diffs setting (“show file differences for all parents”)
- [ ] Context menu on files: Stage selected · Unstage selected · Reset file(s)… · Copy path(s) ·
      Show in folder · Open working directory file · File history · Blame · Add file to .gitignore ·
      Assume unchanged · Skip worktree · Stop tracking this file (each hidden when it does not apply)

### 7.3 File tree tab
- [ ] Lazy tree of the commit's files; expand/collapse; “…” loading; Copy path · File history · Blame
- [ ] Selecting a file shows its content; binary and large files handled

### 7.4 File status list (used by Diff, commit dialog, stash, compare)
- [ ] Flat and tree modes; “Group files” and “Dense tree” toggles
- [ ] Status icons (added/modified/deleted/renamed/copied/conflict/untracked/submodule)
- [ ] Filter box; counts; multi-select; keyboard navigation; context menu
- [ ] Renames show old → new; submodule entries labeled

### 7.5 Diff / file viewer
- [ ] Unified diff colors, hunk headers, line numbers, word wrap, whitespace handling, context lines
- [ ] Context-lines choice persists when “Remember” settings are on `E2E:settings-dashboard`
- [ ] Show entire file · syntax highlighting · nonprinting characters · diff appearance options
- [ ] Next/previous hunk (`Alt+↓/↑`) · Stage/unstage hunk and selected lines (partial staging)
- [ ] Image files preview `GAP` (verify) · submodule diff · large-file guard
- [ ] Go to line `GAP`

### 7.6 Banners
- [ ] Merge / rebase / interactive rebase / cherry-pick / revert / am banner with correct text and
      step counters; unresolved conflicts add the warning tone
- [ ] Buttons per state: Resolve… · Continue (disabled while conflicts remain) · Skip · Abort (confirms) `E2E:history-operations`
- [ ] Bisect banner: Good · Bad · Skip · Stop bisect `E2E:history-operations`
- [ ] Banner disappears when the operation finishes or is aborted; other commands gated meanwhile

## 8. Remote operations

### 8.1 Pull dialog
- [ ] Remote select (default remote preselected) or URL · Branch · merge / rebase / fetch-only radio
- [ ] Auto stash · Tag options (follow tagopt / no tags / all tags) · Prune (and tags)
- [ ] Manage remotes… · Progress in the process window `E2E:remote`
- [ ] Merge conflict during pull hands over to the banner

### 8.2 Fetch (toolbar / left panel / Pull split menu)
- [ ] Fetch, fetch all, fetch and prune all `E2E:remote` (fetch)

### 8.3 Push dialog
- [ ] Push to remote or URL · Branch to push → remote branch · options: track, force-with-lease, force
- [ ] Push tags tab: single tag or all, force `E2E:remote`
- [ ] Push multiple branches tab: per-row push / force / delete; Select all / tracked / none
- [ ] New-branch confirmation, tracking-reference prompt, force-push confirmation (per Confirmations settings)
- [ ] Rejected push (non-fast-forward) shows git's message; nothing is lost

### 8.4 Remotes dialog
- [ ] Add (name + URL), edit URL, rename, separate push URL, delete (confirms), prune `E2E:remote`
- [ ] A second save after add updates instead of re-adding
- [ ] “Default pull behavior (fetch && merge)” tab: per-branch remote and merge-with; saves to config

### 8.5 Clone dialog
- [ ] From URL/path · To directory · Subdirectory (target preview) · repository type (personal / bare)
- [ ] Initialize all submodules · Download full history (unchecked = shallow) · Browse
- [ ] Opens the new clone when done `E2E:remote`

### 8.6 Delete remote branch
- [ ] Multi-select remote branches · delete from remote · optionally delete local tracking branch `E2E:remote`
- [ ] OK stays disabled until remotes load

### 8.7 Credentials (askpass)
- [ ] Username prompt (plain) then password prompt (masked); answers reach git `E2E:credentials`
- [ ] Cancel aborts the operation and leaves refs untouched `E2E:credentials`
- [ ] “Remember” checkbox; nothing logged or shown in the command log
- [ ] SSH passphrase prompt uses the same dialog · PuTTY/Pageant `GAP`

## 9. Branch, tag, merge, reset dialogs

### 9.1 Advanced filter (revision filter)
- [ ] Since / until · author · committer · message · diff contains · limit · path · branches · current-only · hide merges

### 9.2 Create branch
- [ ] Name (normalized: spaces → `_` when auto-normalize is on) · start point picker + commit summary
- [ ] Checkout after create · “Create local branch with custom name” variants `E2E:branches-tags`

### 9.3 Checkout branch
- [ ] Local / remote source · remote branch → local tracking (custom name / detached)
- [ ] Local changes: don't change / merge / stash / reset (with confirmation) `E2E:branches-tags`

### 9.4 Rename / Delete branch
- [ ] Rename validates the name `E2E:branches-tags` · Delete lists multiple; unmerged warning; force

### 9.5 Create / Delete tag
- [ ] Lightweight / annotated · message · sign with default or specific GPG · force
- [ ] Delete tag also from selected remotes `E2E:branches-tags`

### 9.6 Checkout revision
- [ ] Commit picker; Force (reset local changes); detached HEAD notice

### 9.7 Merge
- [ ] Branch selector (local/remote) · fast-forward vs always create merge commit · Do not commit
- [ ] Advanced: strategy · squash · allow unrelated histories · message · add log messages (count)
- [ ] Conflicts → banner; **Continue** commits the merge; **Abort** restores `E2E:history-operations`

### 9.8 Reset
- [ ] Reset current branch: soft / mixed / hard with warnings `E2E:branches-tags`
- [ ] Reset another branch to a commit · Reset changes (paths, optionally delete new files) `E2E:branches-tags`

### 9.9 Go to commit / quick selectors / pickers
- [ ] Go to commit: expression, tag, branch tabs · Compare to branch · Choose a commit list · quick select filter

## 10. Commit dialog

- [ ] Unstaged and staged lists (tree/flat), counts, filter, multi-select `E2E:commit`
- [ ] Stage / Unstage selected and all; stage by drag or button; “Stage all” respects filter
- [ ] Line/hunk staging in the embedded diff viewer `E2E:commit`
- [ ] Message editor: history menu of earlier messages `E2E:commit` · templates (+ Edit templates…) · second-line-empty rule
- [ ] Amend commit (loads the previous message; confirmation setting) `E2E:commit`
- [ ] Commit · Commit && push · Stash staged changes · Reset all changes · Reset author · Reset soft
- [ ] Options: close after each commit · close when all committed · sign-off · no verify
- [ ] GPG: default / none / default key / specific key id
- [ ] Set author… (name/email override) and the resulting author on the commit
- [ ] Merge in progress: “Solve merge conflicts” shortcut and default merge message
- [ ] Ignore / assume-unchanged / add to .gitignore from the file context menu
- [ ] Empty commit and “no staged changes” guards; pre-commit hook output shown on failure
- [ ] Commit button count in the main toolbar updates afterwards
- [ ] Splitter positions persist (`commit.*` keys)

## 11. Stash

- [ ] Stashes tab: choose stash, per-file list, diff preview, message `E2E:history-operations`
- [ ] Apply selected (keeps stash) · Pop · Drop (confirms)
- [ ] Stash changes tab: message, keep index, include untracked, stash all or selected files `E2E:history-operations`
- [ ] Toolbar / menu quick actions: Stash, Stash staged, Stash pop, Manage stashes
- [ ] Conflicts on apply/pop handled (banner or notice)

## 12. Rebase, cherry-pick, revert, conflicts

- [ ] Rebase dialog: current branch, onto (local/remote), Show options
- [ ] Options: interactive · preserve merges · autosquash · auto stash · ignore date · update dependent refs
- [ ] Interactive todo editor: pick / reword / edit / squash / fixup / drop, reorder ↑↓, reword text `E2E:history-operations` (drop)
- [ ] Reword produces the new message; edit stops for amend; squash/fixup fold correctly
- [ ] Rebase in progress: Continue / Skip / Abort from the banner; Edit todo `GAP`
- [ ] Cherry pick: commit picker, auto-commit, add reference, merge-commit parent picker `E2E:history-operations`
- [ ] Revert: auto-commit, parent picker `E2E:history-operations`
- [ ] Resolve conflicts dialog: list, ours / theirs / mark solved / delete file / edit manually / mergetool / rescan `E2E:history-operations`
- [ ] Manual edit saves and marks resolved; finishing all conflicts enables Continue
- [ ] Built-in 3-way merge view `GAP`
- [ ] Create fixup / squash / amend commits from the grid, then autosquash rebase

## 13. Bisect, reflog, history, blame, compare, grep

- [ ] Bisect dialog: Start · Mark good / bad · Skip · Stop; reaches the culprit commit `E2E:history-operations`
- [ ] Reflog dialog: ref select, grid of entries, context menu (copy, revert, cherry-pick, create branch, reset) `E2E:history-operations`
- [ ] File history: commits touching a file, detect/follow renames, Commit / Diff / View / Blame tabs `E2E:file-history-blame`
- [ ] Blame: per-line commit, previous-revision navigation, show author/date/line numbers/original path `E2E:file-history-blame`
- [ ] Compare dialog: two revisions, swap, compare to merge base, file list + diff `E2E:browse`
- [ ] Grep dialog: pattern, ignore case, results by file/line, jump to file `E2E:grep`

## 14. Patches, notes, archive, verify

- [ ] Format patch: directory, commit list, output files `E2E:patches`
- [ ] Apply patch: file, ignore whitespace, sign-off; conflicts/`am` banner (Continue / Skip / Abort) `E2E:patches` (successful apply only — the mid-`am` conflict/banner path is still a gap)
- [ ] View patch file: file list + diff without applying `E2E:patches`
- [ ] Edit notes (`git notes`) saved and shown in commit info
- [ ] Archive revision: revision, zip/tar, paths-only, changed-files-between mode
- [ ] Recover lost objects: list dangling commits/blobs, options (unreachable, full check…), recover as branch/tag, remove dangling

## 15. Repository tools

- [ ] Submodules dialog: list with status, add (remote, local path, branch), sync, update, pull, remove `E2E:submodules` (Pull specifically is still a gap — its button has no test id)
- [ ] Worktrees: list, create (existing branch or new branch, directory), open, delete, prune `E2E:repo-tools`
- [ ] Sparse working copy: enable, cone mode, rules, disable `E2E:repo-tools`
- [ ] Cleanup: modes (all / non-ignored / ignored), directories, include/exclude paths, Preview then Cleanup with confirmation `E2E:repo-tools`
- [ ] Add files: filter, force, dry-run preview, add `E2E:repo-tools`
- [ ] Edit .gitignore / exclude / .gitattributes / .mailmap / .git/config: load, save, “Add default ignores”, help pane `E2E:repo-tools`
- [ ] Add to .gitignore dialog: pattern, live preview of matching files
- [ ] Compress database (gc) · Delete index.lock · Undo last commit

## 16. Init / open / recent

- [ ] Create new repository: directory, personal vs central (bare, shared) `GAP`(no e2e)
- [ ] Open repository dialog: browse directories, go up, parent, opens on Enter
- [ ] Recent repositories settings: shortening strategy, hide/sort top, anchors, remove
- [ ] Opening a non-repository path shows a clear error

## 17. Process window and command log

- [ ] Process window shows live output, status “Running / Done / Failed”, closes on OK `E2E:remote`
- [ ] “Close Process dialog when process succeeds” setting honored
- [ ] Command log (`F12`): every git command in order, word wrap, copy, clear; **no credentials** in entries
- [ ] Long-running operation can be cancelled where supported

## 18. Settings dialog

- [ ] Opens from Tools → Settings and repository settings; page tree with search `E2E:settings-dashboard`
- [ ] Twisties collapse/expand parent pages `E2E:settings-dashboard`; search auto-expands all
- [ ] OK saves and closes · Apply saves and stays · Cancel discards edits `E2E:settings-dashboard`
- [ ] Instant-save pages show the note that Cancel does not revert them
- [ ] Git pages show the settings-source strip: effective / local / global / system; system is read-only
- [ ] Clearing a git value unsets the key; unsetting an absent key is not an error
- [ ] Persistence across app restart for every app setting below (spot-check at least one per page)
- [ ] Disabled-by-dependency controls (`enabledBy`) enable/disable correctly

Pages (each: renders, every control edits and persists, defaults match the original):

- [ ] **Git Extensions** (root/intro)
- [ ] **General**: Performance (changed-file counts, submodule/stash/ahead-behind status, commit limit,
      close process dialog, histogram diff, autostash untracked, follow renames…) · Behaviour (open last
      working dir, update submodules, default Pull action, quick-search timeout) · Telemetry
- [ ] **Appearance**: General (date format, dashboard branch names, DPI, truncate, font size) ·
      Author images (grid/info avatars, cache days, provider, fallback style; providers `GAP`) · Language `GAP`(no catalog)
- [ ] **Sorting** · **Colors** (graph options + theme select system/light/dark, applied live `E2E:settings-dashboard`) ·
      **Fonts** · **Console style**
- [ ] **Revision links**: list, name, category, enabled, search in, search/nested patterns, URL template, templates menu
- [ ] **Build server integration** (settings only; adapters `GAP`)
- [ ] **Scripts**: add / edit / delete / run, event, enabled, confirm, background `E2E:settings-dashboard`
- [ ] **Hotkeys**: scope list, command list, record, apply, reset (§19)
- [ ] **Shell extension** (Windows only; hidden elsewhere)
- [ ] **Advanced**: Checkout · General · Commit · Updates
      → **Confirmations** (20 toggles: commits, branches, stash, rebase/conflicts, submodules, worktrees)
      → **Detailed**: Revision graph · Push window · Merge window
        → **Browse repository window** · **Commit dialog** (behaviour + extra buttons) ·
          **Diff viewer** (context lines `E2E:settings-dashboard`, whitespace, wrap, remember-*, coloring) · **Blame viewer**
- [ ] **SSH** (client, Pageant)
- [ ] **Git**: Paths · Config (user name/email, editors, merge/diff tools, line endings…) · Advanced
- [ ] **Plugins** (intro only `GAP`)
- [ ] **Checklist page** (git, user, credential helper, ssh checks); “show at startup” persists; first-run wizard `GAP`
- [ ] Import from Git Extensions settings XML `GAP`

## 19. Hotkeys

Default map (`mod` = Cmd on macOS, Ctrl elsewhere). Verify each fires, and that it does **not** fire
while typing in a text field unless it is a function key or explicitly allowed (Commit's ⌘⏎). The
macOS defaults differ (⌥⌘↓/↑ for Pull/Push, ⌘R Refresh, ⇧⌘G Go to commit …): see
`docs/plan/02-mac-native/menu-spec.md` §5. Go to current revision (Ctrl+Shift+H) and Checkout
revision (Ctrl+Shift+K) moved off Ctrl+Shift+C / Ctrl+Shift+O, which Cherry pick / File Explorer use `E2E:hotkeys`.

- [ ] **Browse**: `F5` refresh · `mod+Shift+F` fetch · `mod+↓` pull · `mod+↑` push · `mod+.` checkout branch ·
      `mod+G` go to commit · `mod+Shift+C` go to current revision · `mod+F` find · `F12` command log ·
      `mod+O` open · `mod+Shift+O` file explorer · `mod+Shift+S` stash · `mod+Enter` commit ·
      `mod+Shift+T` tools · `mod+,` settings
- [ ] **RevisionGrid**: `mod+Shift+C` cherry pick · `mod+Shift+R` revert · `mod+Shift+O` checkout revision
- [ ] **Commit**: `mod+Enter` commit · `mod+Shift+Enter` amend
- [ ] **FileViewer**: `Alt+↓` next hunk · `Alt+↑` previous hunk
- [ ] Rebinding in Settings → Hotkeys takes effect immediately and persists; Reset restores defaults
- [ ] Conflicting bindings within a scope are flagged; scopes dispatch only in their window `GAP`(browse only)
- [ ] Shortcut text in menus matches the current binding

## 20. Dashboard

- [ ] Shown when no repo is open; menu strip (Start / Tools / Help) and side links (Create, Open, Clone, Contribute…)
- [ ] Recent repositories grouped: Pinned, user categories (alphabetical), Recent `E2E:settings-dashboard`
- [ ] Search box filters `E2E:settings-dashboard` · click opens the repo `E2E:settings-dashboard`
- [ ] Repo card: name, path, current branch (when the setting is on)
- [ ] Context menu: Open · Show in folder · pin/unpin `E2E:settings-dashboard` · set/remove category · Remove from list
- [ ] Categories: Add new…, rename, delete; collapse/expand a group
- [ ] Clear all recent repositories (confirms)
- [ ] Missing repo path shows an error (`dashboard-error`) instead of crashing
- [ ] Help: Changelog · Donate · About dialogs

## 21. Misc dialogs

- [ ] About (version, links) · Changelog · Donate · Check for updates (respects RC setting)
- [ ] Contributors `GAP` · Command-line help `GAP` · Encodings picker `GAP` · Go to line `GAP`
- [ ] Prompt / Alert / Confirm primitives: keyboard, danger styling

## 22. Core (`@gitext/core`) behavior to re-verify when touching it

- [ ] All git runs through `core/git/commands` + a runner; none in apps
- [ ] Parsers with fixtures: refs, branch tracking, status, log, reflog, tree, config, submodule, worktree, grep, fsck, progress, credential `UNIT`
- [ ] Services: repository-info, staging, commit, branch, checkout, stash, remote, merge-rebase, reset-clean,
      repo-tools, repo-config, repo-history, revision, scripts, settings, hotkey, workspace, status-monitor `UNIT`
- [ ] Never lose work: auto-stash, force-with-lease (never bare `--force` by default), confirmations, abort paths
- [ ] Commands cache never serves stale refs after a ref change
- [ ] Settings schema: defaults, migration, unknown keys preserved in `values`
- [ ] Interactive rebase uses `sequence.editor` with a todo file; `GIT_EDITOR=true` in the runner env
- [ ] Repo history: pin, categories, rename category, anchors `UNIT`
- [ ] External links (revision links): invalid regex skipped, `{0}` and capture groups `UNIT`
- [ ] Cross-platform: paths, line endings, no Node/DOM/Electron imports in core

## 23. Main process / IPC

- [ ] `service-map.ts` implements every `DesktopServices` method; unknown method returns an error, not a hang
- [ ] Logging runner wrapper records commands with credentials redacted
- [ ] Listener fan-out in preload: no leak after many reloads
- [ ] `openExternal`, `openPath`, `pickDirectory`, `quitApplication`, clipboard work
- [ ] Watcher (repo-changed) debounces and stops on repo close

## 24. Theming and visuals

- [ ] Light, dark, system theme; `body[data-theme]` set; contrast readable
- [ ] Icons load for every menu/toolbar/tree entry (no missing image; CSP-safe `assetsInlineLimit: 0`)
- [ ] Colorblind option; fonts and size settings applied
- [ ] Layout at 1280×720 and small windows: no overlap (e.g. checkboxes each on their own line, hints under fields)
- [ ] HiDPI rendering of graph and icons

## 25. Persistence (survive restart)

- [ ] Layout: left panel visible / width, lower pane height, split view, info width/position, selected tab
- [ ] Grid column visibility and widths · commit dialog splitters · stash/compare/view-patch splitters
- [ ] Blame/command-log/format-patch preferences · checklist-at-startup
- [ ] Recent/favorites/categories · settings (app values + typed fields) · scripts · hotkeys · revision-link rules

## 26. Manual pass against a real repository

Do this once per release with a repo that has: many commits and merges, several branches and tags,
a remote, submodules, a worktree, large and binary files, renames, stashes, and untracked files.

- [ ] Open, browse, filter, search; check graph correctness against `git log --graph`
- [ ] Commit a change end to end (stage lines, message, sign-off), then amend it
- [ ] Branch → commit → merge (fast-forward and no-ff) → push → delete branch (local and remote)
- [ ] Force a conflict in merge, rebase, cherry-pick and stash pop; resolve each; continue and abort each
- [ ] Interactive rebase: reorder, squash, reword, drop
- [ ] Clone, fetch, pull (merge and rebase), push with credentials over HTTPS and SSH
- [ ] Compare two commits, file history and blame on a renamed file
- [ ] Submodule add / update / sync; worktree create / open / delete
- [ ] Cleanup preview vs real; reset hard with the confirmation cancelled and then confirmed
- [ ] Restart the app: everything in §25 restored
- [ ] Repeat the core flows on Windows, macOS and Linux (paths with spaces, non-ASCII, long paths)

## 27. Not built (do not report as bugs; track in the gap analysis)

Embedded console (xterm.js + node-pty) · plugins and plugin API · GitHub forge / pull requests ·
CI build-status adapters · built-in plugins (statistics, impact, Gource…) · external tools menu ·
Gravatar/custom avatar providers · i18n catalog and language switch · first-run wizard ·
`GitExtensions.settings` import · built-in 3-way merge view · go-to-line · encodings picker ·
contributors and command-line-help dialogs · PuTTY error dialog · Windows shell extension ·
signed installers and auto-update · web / agent / mobile apps.

## 28. macOS (native skin): the Mac application

Run this section on a Mac, on the packaged build for the items marked 📦, in light **and** dark,
and once with **Interface style = Classic** (Settings ▸ Appearance ▸ General, restart) to confirm the
old layout still works. Tags as above (`E2E:native-menu`, `E2E:native-ui`, …).

### 28.1 Menu bar (native) `E2E:native-menu`
- [ ] Top level: GitExt · File · Edit · View · Repository · Changes · Branch · Remote · History · Window · Help, and **no** menu strip inside the window (browse window and Dashboard)
- [ ] GitExt: About GitExt (panel shows name, version, credits), Check for Updates… (📦 only when a feed is configured), **Settings… ⌘,**, Services, Hide ⌘H, Hide Others ⌥⌘H, Quit ⌘Q
- [ ] File: New Repository… ⌘N · Open Repository… ⌘O (sheet folder picker) · Open Recent (lists repositories, Clear Menu) · Favorites · Clone… ⌥⌘N · Close Repository ⌘W
- [ ] Edit: Undo/Redo/Cut/Copy/Paste/Select All work in text fields; Find in List… ⌘F; Filter Commits… ⌥⌘F; Copy ▸ hash/short/message/author/date; the system adds Start Dictation and Emoji & Symbols
- [ ] View: branch modes (radio), Reflog, First Parent, Columns ▸ (check marks), Show/Hide Sidebar ⌥⌘S and Details ⌥⌘J (label flips), Details Position, zoom ⌘0 ⌘+ ⌘-, Enter Full Screen ⌃⌘F; Reload and Developer Tools **only in dev builds** 📦
- [ ] Repository: Refresh ⌘R, Remote Repositories…, Submodules ▸, Worktrees…, Sparse Checkout…, Edit ▸ files, Maintenance ▸, Show in Finder ⌥⌘R, Open in Terminal ⌥⌘T, Show Command Log ⌥⌘L, Repository Settings…
- [ ] Changes: Commit… ⌥⌘C, Undo Last Commit…, Stash ▸ (⇧⌘S), Reset Changes…, Clean…, Add Files…, Patches ▸, Resolve Conflicts…
- [ ] Branch: New Branch… ⇧⌘B, Checkout Branch… ⌥⌘B, Delete…, Merge into Current… ⌥⌘M, Rebase…, Cherry Pick… ⇧⌘C, Revert… ⇧⌘R, Tags, Checkout Revision… ⇧⌘K, Archive…, **In Progress ▸** Resolve / Continue / Skip / Abort (labels name the operation)
- [ ] Remote: Fetch ⇧⌘F, Fetch All, Fetch and Prune All, Pull… ⌥⌘↓, Pull (Merge/Rebase), Push… ⌥⌘↑, Manage Remotes…
- [ ] History: Go to Current Revision ⇧⌘H, Go to Commit… ⇧⌘G, Parent ⌘[ / Child ⌘], Merge Base, Compare ▸, File History…, Blame…, Find in Commit Files…, Reflog…, Bisect ▸, Advanced Filter…, Reset Filters
- [ ] Window: Minimize ⌘M, Zoom, Show Dashboard ⇧⌘D, Bring All to Front, window list; Help: search field, User Manual, Keyboard Shortcuts…, Changelog, Translate, Donate, Report an Issue…
- [ ] Repository items are **disabled** (not hidden) on the Dashboard; File ▸ Open/New/Clone stay enabled
- [ ] State: Undo Last Commit off during a merge/rebase; In Progress items enabled only in the matching state; Bisect items by state; Compare/Go to Merge Base by selection count `E2E:native-menu`
- [ ] Accelerators follow the keymap: rebinding in Settings ▸ Hotkeys updates the menu without restart `E2E:native-menu`
- [ ] Real key presses: every shortcut above fires exactly once (also with focus in the sidebar and the grid); none steals ⌘C/⌘V/⌘Z/⌘A or ⌘↑/↓ in text fields
- [ ] ⌘. cancels a sheet or panel; Esc too `E2E:native-ui`
- [ ] Menu bar behaves in full screen (auto-hide) and with VoiceOver / ⌃F2

### 28.2 Window and layout
- [ ] Traffic lights sit in the toolbar, aligned; the window drags by the empty toolbar area, every toolbar control still clicks `E2E:native-ui` (computed regions)
- [ ] Toolbar (52 px, [design](../design/mac-refresh/window-light.html)): sidebar toggle, repository and branch pills (ahead pill on the branch), refresh, **Fetch ▾** (its menu keeps the Pull dialog and both pull modes), Push (ahead count), Commit (count, accent), Stash ▾, Show in Finder, Open in Terminal, a Filter… field `E2E:mac-design`
- [ ] Filter bar (34 px): “Branches: All ▾” pill, commit filter, “N commits”, one funnel button (filter by, reflog, first parent, advanced filter) `E2E:mac-design`
- [ ] Full screen removes the traffic-light inset; inactive window shows gray selection
- [ ] Sidebar is a translucent source list: the repository's own row, section headers with chevrons (BRANCHES, REMOTES…), the checked-out branch tinted with a dot, selection follows window focus 📦
- [ ] Reduced transparency → solid sidebar; Reduced motion → no sheet animation; Increase contrast readable
- [ ] Window position, size and full-screen state come back after a restart `E2E:session-restore`
- [ ] Window title reads `repo — branch` (Window menu, Mission Control); edited dot while there are changes; Dashboard title `GitExt` `E2E:native-ui`
- [ ] Dashboard: welcome layout, repository list with sections, drag a folder onto it
- [ ] Details pane tabs look segmented; splitters are hairlines with a wider grab area

### 28.3 Look
- [ ] Colors follow light/dark and the accent color live (System Settings ▸ Appearance) `E2E:native-ui` (theme)
- [ ] Theme setting Dark/Light forces the appearance for menus, scrollbars and the window; System follows macOS
- [ ] Icons are monochrome template icons that follow text color, selection and dark mode; nothing renders blank
- [ ] System font 13 px, SF Mono for diff/blame/log; sentence-case labels; no `&` mnemonics anywhere
- [ ] Buttons, text fields, checkboxes, tabs, tables, banners, tooltips look native; the default button is accent-filled
- [ ] Screenshot baselines match (`test:visual`): browse light/dark, sheet, diff

### 28.4 Native menus, sheets and pickers
- [ ] Every right-click menu (grid, sidebar, file lists, commit info, dashboard, toolbar drop-downs) is a native menu with the same items, ✓ marks and submenus `E2E:native-ui`
- [ ] Alerts are native sheets. **Confirmations are the design's sheet in the page** (tinted badge, question, consequence, Cancel left of the action): a destructive one starts with Cancel focused so Enter cancels, and “Don't ask again” exists only for a merged branch `E2E:native-ui` `E2E:mac-design`
- [ ] Small forms are sheets under the toolbar (Cancel left of the default button, no ×); big tools (Settings, Commit, Rebase, Stash, History…) are titled panels `E2E:native-ui`
- [ ] Folder pickers are sheets, can create folders, start in `~/Developer` when it exists
- [ ] Branch popover (toolbar): search, current branch checked, New Branch…, Checkout… `E2E:native-ui`
- [ ] Space on a selected file opens Quick Look (working tree and committed files); “Quick Look” in the file menu `E2E:native-ui`
- [ ] Drag a changed file out of the list to the Desktop copies it; drag a folder onto the window/Dashboard opens it `E2E:native-ui`

### 28.4a Design refresh ([`docs/design/mac-refresh`](../design/mac-refresh/README.md), coverage in [`COVERAGE.md`](../design/mac-refresh/COVERAGE.md))
- [ ] Controls: buttons 26 px (primary, danger, flat, icon, small), fields 24 px with the focus ring and the red error state, custom checkboxes and radios, segmented control, underline tabs in dialogs, badges, banners with icons, dark tooltips after ~0.5 s, progress bar and spinner
- [ ] Graph: circles only, a merge/HEAD node larger with a halo, the uncommitted row a dashed circle, rows 28 px, header 26 px; ref pills (HEAD with an arrow, tags with a tag glyph) `E2E:mac-design`
- [ ] Details pane: avatar, author link and time, hash and parent chips, message card (subject semibold), “Contained in” pills
- [ ] Diff tab: changed-file list with `+7 −2` and an M/A/D pill per file, “N files changed” summary `E2E:mac-design`; diff toolbar (context, Unified | Split, whitespace, wrap, Stage all); file header with a stage checkbox; “⋯ N unchanged lines” between hunks; “Discard hunk” asks first `E2E:mac-design`
- [ ] Sheets: form rows stack (caption above the field); “Create from” shows the commit as a card with **Choose…** `E2E:mac-design`; the progress sheet shows a live bar and log, **Stop** ends a push at once `E2E:mac-design`
- [ ] Icons are the design's (docs/design/mac-refresh icons); Colors and Dashboard/Settings/Blame/History have no dedicated design and only inherit the controls
- [ ] Screenshot baselines (`test:visual`): browse light/dark, create-branch sheet, confirmation sheet, branch popover, diff light/dark

### 28.5 macOS integration
- [ ] Dock: menu lists recent repositories + New/Open/Clone; badge shows changed files when Settings ▸ Appearance ▸ Dock badge is on `E2E:native-ui`; bounce and notification when a fetch/push/clone finishes in the background (Notifications setting)
- [ ] Quit (⌘Q) during a running operation asks first
- [ ] Open Recent and the Dock menu match the app's recent list; Clear Menu clears both
- [ ] Finder ▸ Open With ▸ GitExt, dropping a folder on the Dock icon, `open -a GitExt <dir>`, `open "gitext://open?path=<dir>"` (cold start and running) 📦; bad input is refused with a notice `E2E:native-ui`
- [ ] Open in Terminal uses Settings ▸ Browse ▸ Terminal application (Terminal, iTerm, Warp…); paths with spaces work
- [ ] Credentials: first fetch asks, `osxkeychain` stores, no second prompt, a rejected password is erased; secret never in the command log `E2E:credential-helper`
- [ ] Optional Finder Quick Action ([`docs/release/finder-quick-action.md`](../release/finder-quick-action.md))

### 28.6 Packaged app 📦
- [ ] Name, icon and About panel say GitExt; `Info.plist` has document types, `gitext` scheme, minimum macOS 12 `E2E:packaged-app`
- [ ] No Reload/Developer Tools in the menu `E2E:packaged-app`
- [ ] Universal (arm64 + x64) DMG opens and runs on both architectures
- [ ] Signed and notarized: `codesign --verify --deep --strict`, `spctl --assess`, `xcrun stapler validate` pass on a clean Mac ([`docs/release/mac-signing.md`](../release/mac-signing.md))
- [ ] Update check against a feed finds a newer version `E2E:packaged-app`; download → restart → new version on a signed build; hidden when no feed is configured

### 28.7 Accessibility
- [ ] VoiceOver: [`macos-accessibility-script.md`](macos-accessibility-script.md) completed with no blockers
- [ ] Full Keyboard Access reaches every toolbar, sidebar, grid and dialog control
- [ ] Icon-only toolbar buttons have accessible names `UNIT` (tool-strip)

## Review sign-off

| Field | Value |
|---|---|
| Reviewer | |
| Date | |
| Commit / build | |
| Platforms tested | |
| Sections skipped and why | |
| Bugs filed (with links) | |
