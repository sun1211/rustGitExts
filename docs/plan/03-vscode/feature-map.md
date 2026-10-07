# Feature map: desktop → VS Code

Every user-facing feature of the desktop app (source: [`../../review/desktop-feature-checklist.md`](../../review/desktop-feature-checklist.md),
section numbers in the first column) and where it lives in the extension.

**Surface** legend: **N** = native VS Code UI (SCM, TreeView, QuickPick, InputBox, modal message,
diff/merge editor, status bar, OutputChannel, terminal). **W** = GitExt webview (panel or view).
**C** = command only (palette, menus, keybinding).

**Core** column: the core service the card composes (from `RepositorySession` / `WorkspaceService`).
`GAP→master` means core does not provide it yet. Under isolation rule I4 the row waits for a master-plan
card and is not worked around in the app.

Status starts `todo` for every row; the card owner flips it to ✅ when its acceptance passes.

## A. Shell, repositories, navigation

| # | Desktop feature (checklist §) | VS Code surface | Card | Core |
|---|---|---|---|---|
| A1 | Dashboard: recent / pinned / categories, search, open, remove (§20) | N: **Repositories** view (tree with Pinned / categories / Recent groups) + welcome view + `gitext.openRecent` QuickPick | V2-01 | `RepoHistoryService` |
| A2 | Open repository / folder picker / not-a-repo error (§16) | C + N: `gitext.openRepository` (`showOpenDialog`) → validate via `revParse --git-dir` | V2-10 | `WorkspaceService.probe` |
| A3 | Create new repository: personal / central (bare, shared) (§16) | C + N: `gitext.initRepository` multi-step QuickPick | V2-10 | init command in core |
| A4 | Close repository / back to Dashboard (§3.3) | C: `gitext.closeRepository` (session disposed, views fall back to welcome) | V2-10 | `WorkspaceService` |
| A5 | Multi-repo: one module = one session, submodule / worktree opens as repo (§5) | N: active-repo picker (status bar + view title), auto-discovery in workspace folders | V1-04 | `WorkspaceService` |
| A6 | Refresh `F5`, watcher refresh, focus refresh (§2) | C `gitext.refresh` + automatic | V1-06 | `RepoChangedBus`, `StatusMonitorService` |
| A7 | Window title shows repo + branch (§2) | N: status bar items (title belongs to VS Code) | V2-07 | `RefsService` |
| A8 | Toasts / notifications (§2) | N: `showInformationMessage` / `showErrorMessage` via `Notifier` adapter | V1-02 | — |
| A9 | CLI verbs `browse commit push pull fetch clone settings` (§2) | N: URI handler `vscode://gitext.gitext/<verb>?path=` | V5-08 | `features/cli-verbs` |
| A10 | Single-instance forwarding (§2) | n/a: VS Code owns windows | — | — |
| A11 | Menu strip / native menu / toolbars (§3, §4) | N: command palette + view title menus + editor title + SCM title + context menus (`contributions-spec.md` §3) | V2-08 | `features/app-menu` (ids only) |
| A12 | Navigate: current revision, go to commit, parent, child, merge base, find (§3.5) | W browse panel + C commands | V3-07 | `RevisionService` |
| A13 | Repository / Remote / Commit counts badges (§4.1) | N: SCM count badge, status bar ↑↓ | V2-04, V2-07 | `StatusMonitorService`, `RefsService` |

## B. Working tree and commit

| # | Desktop feature (checklist §) | VS Code surface | Card | Core |
|---|---|---|---|---|
| B1 | Changed-file lists: staged / unstaged / untracked / conflicts (§7.4, §10) | N: SCM provider "GitExt" resource groups | V2-04 | `StagingService`, status parser |
| B2 | Stage / unstage file(s), stage all (§10) | N: SCM inline + context actions | V2-04 | `StagingService` |
| B3 | Reset (discard) file(s), with confirmation (§7.2, §9.8) | N: SCM action + modal confirm | V2-04 | `ResetService` |
| B4 | Line / hunk staging, unstage and reset lines (§7.5, §10) | N: diff editor commands "Stage Selected Ranges" etc. + W in commit dialog | V2-05, V4-01 | `features/patches`, `StagingService` |
| B5 | Commit message box, commit, guards (empty msg, nothing staged, conflicts) (§10) | N: SCM input box + `gitext.commit` | V2-04 | `CommitService` |
| B6 | Full commit dialog: amend, sign-off, no-verify, GPG modes, author override, reset author, templates, message history, commit & push, close options (§10) | W: Commit dialog panel; quick subset via SCM `…` menu (`gitext.commitAmend`, `gitext.commitSignOff`) | V4-01 | `CommitService`, `features/commit-message` |
| B7 | Undo last commit (soft reset, confirms) (§3.4) | C `gitext.undoLastCommit` | V4-06 | `ResetService` |
| B8 | Assume unchanged / skip worktree / stop tracking / add to .gitignore (§7.2) | N: SCM + explorer context menus; .gitignore preview as QuickPick | V4-13 | `StagingService`, repo tools |
| B9 | Add files (filter, force, dry-run) (§15) | C + N: QuickPick with preview | V4-13 | `StagingService` |
| B10 | Clean working directory: modes, preview, confirm (§15) | W: Cleanup dialog (preview list) | V4-13 | `CleanService` |
| B11 | Commit button count in toolbar (§10) | N: SCM badge count | V2-04 | `StatusMonitorService` |

## C. History browsing

| # | Desktop feature (checklist §) | VS Code surface | Card | Core |
|---|---|---|---|---|
| C1 | Revision grid: columns, resize/hide, persistence (§6) | W: Browse panel grid (`ui-dom` `VirtualGrid`) | V3-02, V3-10 | `RevisionService` |
| C2 | Graph lanes, colors, node shapes, active-branch highlight, non-relatives gray (§6) | W: canvas graph cell (ported) | V3-02 | `features/graph` |
| C3 | Ref labels by kind, remote colors, fill setting (§6) | W | V3-02 | `RefsService`, config |
| C4 | Artificial rows (working dir / index) with counts (§6) | W | V3-02 | `RevisionService` |
| C5 | Large history smooth scrolling, limit commits (§6) | W: windowed streaming | V3-03 | `RevisionService` batching |
| C6 | Multi-select, quick search, find bar (§6, §3.5) | W | V3-02, V3-07 | — |
| C7 | Filter toolbar: branch filter, text filter by message/author/committer/diff, branch scope, reflog, first parent (§4.2) | W: filter bar in panel | V3-04 | `features/revision-filter` |
| C8 | Advanced filter dialog (§9.1) | W: popover form | V3-04 | `features/revision-filter` |
| C9 | Grid context menu: copy, branch/tag here, checkout, reset, revert, cherry-pick, archive, advanced, navigate, view, compare, bisect (§6.1) | W: `webview/context` menus with `data-vscode-context` → commands | V3-07 | various services |
| C10 | Commit info: author/committer/dates, parents/children links, contained-in branches/tags, describe, revision links, notes, copy (§7.1) | W: **Commit Details** webview view (sidebar) + in-panel pane | V3-05 | `RepositoryInfoService`, `features/external-links`, `NotesService` |
| C11 | Diff tab: changed files of commit / range / worktree / index, merge-parent diffs (§7.2) | W file list → N native diff editors (`gitext:` URIs) | V3-06, V2-03 | `RevisionService`, diff commands |
| C12 | File tree tab at a revision, file content (§7.3) | W tree → N read-only editor `gitext:` | V3-06 | `ls-tree`, `show` |
| C13 | Diff viewer options: context lines, whitespace, wrap, entire file, next/prev hunk (§7.5) | N: VS Code diff editor settings (`diffEditor.*`) + `gitext.diff.ignoreWhitespace` toggle | V2-03 | diff commands |
| C14 | Image / binary / large-file handling (§7.5) | N: VS Code opens binary/image natively via `gitext:` → temp file for images | V2-03 | `show` |
| C15 | Blame: per-line commit, previous revision, author/date gutter (§13) | N: editor decorations + hover; W: full Blame panel | V3-08 | `getBlame` |
| C16 | File history with rename following, Commit/Diff/View/Blame tabs (§13) | W: File History panel; C from explorer/editor context | V3-09 | `RevisionService` path filter |
| C17 | Compare: two revisions, swap, merge base, to working dir (§13) | W: Compare panel (file list → native diffs) | V4-11 | diff commands |
| C18 | Grep in revision (§13) | W: results list → opens `gitext:` file at line | V4-11 | grep parser |
| C19 | Reflog dialog + actions (§13) | W: Reflog panel | V4-11 | reflog parser |
| C20 | Layout toggles: left panel, lower pane, commit info position, split (§3.6) | W layout state + VS Code view visibility | V3-10 | — |

## D. Branches, tags, checkout, reset, merge

| # | Desktop feature (checklist §) | VS Code surface | Card | Core |
|---|---|---|---|---|
| D1 | Left panel roots: Branches (folders, current bold, ahead/behind), Remotes, Tags, Stashes, Submodules, Worktrees; search, collapse all (§5) | N: one TreeView per root in the GitExt container | V2-02 | `RefsService` |
| D2 | Branch / remote / remote branch / tag / stash / submodule / worktree context menus (§5) | N: `view/item/context` menus | V2-02 | various |
| D3 | Double-click branch checks out; remote branch opens checkout; stash applies; submodule / worktree opens (§5) | N: tree item `command` | V2-02 | `CheckoutService`, `StashService` |
| D4 | Checkout branch: local/remote, tracking name, local changes mode (§9.3) | N: QuickPick + multi-step; W dialog for full options | V2-06, V4-05 | `CheckoutService` (auto-stash) |
| D5 | Create branch: name normalization, start point, checkout after (§9.2) | N: InputBox with validation + ref QuickPick | V2-06 | `BranchService`, `domain/rules` |
| D6 | Rename / delete branch(es), unmerged warning, force (§9.4) | N: InputBox / multi-select QuickPick + modal | V4-05 | `BranchService` |
| D7 | Create / delete tag: lightweight/annotated, GPG, force, delete on remotes (§9.5) | W: Tag dialog; N delete | V4-05 | `TagService` |
| D8 | Checkout revision (detached, force) (§9.6) | N: commit QuickPick + modal | V4-05 | `CheckoutService` |
| D9 | Merge dialog: ff/no-ff, squash, strategy, unrelated, message, log messages, no-commit (§9.7) | W: Merge dialog; quick "Merge into current" command | V4-06 | `MergeService` |
| D10 | Reset current / another branch, soft/mixed/hard, reset changes (§9.8) | N: QuickPick mode + modal warning | V4-06 | `ResetService` |
| D11 | Go to commit / pickers / compare to branch (§9.9) | N: QuickPick (`gitext.goToCommit`) | V3-07 | `revParse` |
| D12 | Delete branches (multi) from Branches root (§5) | N: multi-select QuickPick | V4-05 | `BranchService` |

## E. Remote operations

| # | Desktop feature (checklist §) | VS Code surface | Card | Core |
|---|---|---|---|---|
| E1 | Fetch / fetch all / fetch and prune all (§8.2) | C + N progress | V4-02 | `RemoteService` |
| E2 | Pull: default action, merge / rebase / fetch-only, auto-stash, tags, prune, URL (§8.1) | C quick pulls + W Pull dialog | V4-02 | `RemoteService` |
| E3 | Push: branch→remote branch, track, force-with-lease/force, tags tab, multiple branches tab, confirmations, rejected push (§8.3) | C quick push + W Push dialog | V4-03 | `RemoteService` (force-with-lease) |
| E4 | Remotes manager: add/edit/rename/push URL/delete/prune, default pull behaviour, label color (§8.4) | W: Remotes dialog | V4-04 | `RemoteService`, `ConfigService` |
| E5 | Clone: URL, dir, subdir, bare, submodules, shallow; opens result (§8.5) | N multi-step (quick) + W Clone dialog (full) | V4-04 | `WorkspaceService` clone |
| E6 | Delete remote branch(es) + local tracking (§8.6) | N: multi-select QuickPick + modal | V4-04 | `RemoteService` |
| E7 | Credentials: username/password prompts, cancel, remember, SSH passphrase (§8.7) | N: InputBox (password masked), SecretStorage | V1-03 | `CredentialService`, askpass |
| E8 | Open remote URL in browser (§5) | C `env.openExternal` (http(s) only) | V5-05 | `features/external-links` |
| E9 | Process window: live output, status, cancel, auto-close (§17) | N: `withProgress` (cancellable) + "GitExt" output channel; "Show output" on failure | V1-07 | `OperationService` |

## F. Advanced history and repository tools

| # | Desktop feature (checklist §) | VS Code surface | Card | Core |
|---|---|---|---|---|
| F1 | Rebase dialog + options (interactive, autosquash, autostash, ignore date, update refs) (§12) | W: Rebase dialog | V4-07 | `RebaseService` |
| F2 | Interactive rebase todo editor (pick/reword/edit/squash/fixup/drop, reorder) (§12) | W: todo grid in Rebase dialog; N: Custom Text Editor for `git-rebase-todo` files | V4-07 | `features/rebase-todo` |
| F3 | Fixup / squash / amend commits from grid (§12) | C from grid context | V4-07 | `CommitService` |
| F4 | Cherry-pick (auto-commit, add reference, parent picker) and revert (§12) | N: modal + QuickPick parent; W for options | V4-08 | `CherryPickService`, `RevertService` |
| F5 | Resolve conflicts: list, ours/theirs, mark solved, delete, edit manually, mergetool, rescan (§12) | N: SCM "Merge Conflicts" group + actions; open VS Code merge editor; external mergetool | V4-08 | `ConflictService`, `ExternalToolsService` |
| F6 | Built-in 3-way merge view (desktop `GAP`) | N: VS Code merge editor (spike in V4-08) | V4-08 | conflict stages |
| F7 | In-progress banners: merge / rebase / cherry-pick / revert / am / bisect, Continue/Skip/Abort (§7.6) | W banner in Browse + N status bar item + SCM title actions | V4-09 | `MergeService`, `RebaseService`, … |
| F8 | Stash manager: list, files, diff preview, apply / pop / drop, stash options (keep index, untracked, selected files, staged) (§11) | N quick commands + Stashes tree + W Stash dialog | V4-10 | `StashService` |
| F9 | Bisect: start, good/bad/skip, stop, grid markers (§13) | C + N status bar + W markers | V4-11 | `BisectService` |
| F10 | Format patch / apply patch (am) / view patch file (§14) | W dialogs; N: patch file opens in diff view | V4-12 | `PatchService`, `ApplyMailboxService` |
| F11 | Notes editor (§14) | N: InputBox (multi-line via untitled doc) or W | V4-12 | `NotesService` |
| F12 | Archive revision: zip/tar, paths, between commits (§14) | N: save dialog + QuickPick | V4-12 | `ArchiveService` |
| F13 | Recover lost objects (fsck) (§14) | W: Recover dialog | V4-12 | `MaintenanceService` |
| F14 | Submodules: list/status, add, sync, update, pull, remove (§15) | N tree + W Submodules dialog | V4-13 | `SubmoduleService` |
| F15 | Worktrees: list, create, open, delete, prune (§15) | N tree + N quick flows | V4-13 | `WorktreeService` |
| F16 | Sparse checkout (§15) | W: rules editor dialog | V4-13 | `SparseCheckoutService` |
| F17 | Edit .gitignore / info/exclude / .gitattributes / .mailmap / .git/config (§15) | N: open the real file in an editor (`file:` URI) + "Add default ignores" command | V4-13 | repo file paths (`revParse --git-path`) |
| F18 | gc, delete index.lock (§15) | C + modal | V4-13 | `MaintenanceService` |

## G. Settings, hotkeys, scripts, themes, i18n

| # | Desktop feature (checklist §) | VS Code surface | Card | Core |
|---|---|---|---|---|
| G1 | Settings dialog: page tree, search, OK/Apply/Cancel, all pages (§18) | W: Settings panel (generic pages from core schema) | V5-01 | `SettingsService` |
| G2 | Git config pages with scope strip (effective/local/global/system) (§18) | W | V5-01 | `ConfigService` |
| G3 | Repository settings scope (§3.3) | W: Settings panel opened on repo scope | V5-01 | `ConfigService` |
| G4 | Extension-host behaviour settings (views, decorations, auto-fetch, SCM on/off) | N: VS Code Settings (`gitext.*`) | V5-02 | — |
| G5 | Hotkeys: scopes, defaults per OS, rebind, conflicts (§19) | N: `contributes.keybindings` generated from core keymap; rebinding in VS Code Keyboard Shortcuts | V5-03 | `features/hotkeys` |
| G6 | Scripts: list, run, events, user input, scripts toolbar (§4.3, §18) | C `gitext.runScript` QuickPick + W toolbar + hooks via `OperationService` | V5-04 | `ScriptsService` |
| G7 | Themes: light/dark/colorblind, graph colors (§24) | W theme bridge to VS Code theme + colorblind option | V5-06 | `features/themes`, `@gitext/tokens` |
| G8 | Fonts, date format, sizes (§18 Appearance) | W honours core settings; editor font from VS Code | V5-06 | `SettingsService` |
| G9 | Language / i18n (§18) | N: `vscode.l10n` + `package.nls.*.json`; W `@gitext/i18n` | V5-06 | `@gitext/i18n` |
| G10 | Avatars in grid and commit info (§18) | W | V5-06 | `features/avatars` |
| G11 | Revision links settings (§18) | W settings page | V5-01 | `features/external-links` |
| G12 | Import `GitExtensions.settings` (§18, desktop `GAP`) | W | V5-01 | `GAP→master` |
| G13 | Confirmations (20 toggles) (§18) | W settings; honoured by modals | V5-01, V1-07 | `SettingsService` |

## H. Integration and help

| # | Desktop feature (checklist §) | VS Code surface | Card | Core |
|---|---|---|---|---|
| H1 | Command log `F12`, redacted (§17) | N: "GitExt: Git Commands" LogOutputChannel | V1-08 | log facade |
| H2 | Difftool / mergetool (§7.2, §12) | C via `ProcessLauncher` | V5-05 | `ExternalToolsService` |
| H3 | Git bash / terminal (§3.8) | N: integrated terminal `createTerminal({ cwd })` | V5-05 | — |
| H4 | File Explorer / show in folder (§3.3) | C `revealFileInOS` | V5-05 | — |
| H5 | Open working-dir file, open file at revision (§7.2) | N: `vscode.open` | V2-03 | — |
| H6 | Environment checklist: git, version, user, credential helper, tools (§18) | N: Walkthrough (`contributes.walkthroughs`) + `gitext.checkEnvironment` | V5-07 | `git/version` + `ConfigService`; the desktop checklist page logic is ported (I5) |
| H7 | About / changelog / user manual / report issue (§3.9) | C: open Marketplace page / CHANGELOG / issue URL | V5-07 | — |
| H8 | Check for updates / auto-update (§21) | n/a: Marketplace updates | — | — |
| H9 | Donate / translate links (§3.9) | C: open URL | V5-07 | — |

## I. Not applicable or out of scope

| Item | Why |
|---|---|
| Native menu bar, window chrome, mac skin (plan 02) | VS Code owns window chrome and menus |
| Windows shell extension, PuTTY/Pageant | Windows-only desktop integration; VS Code uses system ssh |
| Auto-updater, signed installers | Marketplace / Open VSX handle distribution |
| Plugins menu / plugin API | Not built in core yet (master plan) |
| Forge (GitHub PRs), CI build status | Not built in core yet (`GAP→master`) |
| Embedded console (xterm/node-pty) | Replaced by the integrated terminal (H3) |
| VS Code for the Web | Needs isogit engine (master plan Phase 9), see README §9 |
