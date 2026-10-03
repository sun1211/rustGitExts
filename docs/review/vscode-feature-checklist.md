# VS Code extension: feature checklist

Tick-box list for `apps/vscode` (plan `docs/plan/03-vscode`). Automated coverage is named in brackets; items
marked **manual** need a real VS Code window (the automated suites use an in-memory `vscode` stand-in).

## Browse panel (design: "Screen — VS Code extension")

- [x] Single view, no sidebar, full-width grid, message + changed files split at the bottom (visual check against the design in light and dark)
- [x] Toolbar: repo pill, branch pill with ↑ahead, filter field, Fetch (split), Push (count), Commit (count), Refresh, Filter options, Settings [webview tests]
- [x] No sidebar toggle and no commit counter text [webview tests]
- [x] Revision grid columns: graph, message with ref badges, avatar, author, date, id [webview tests]
- [x] "Uncommitted changes" row with file count; hidden when clean [webview tests]
- [x] HEAD badge, branch-family colors, remote and tag badges; checked-out commit in heavier weight
- [x] Graph drawn from core's lane layout (merge curves, pass-through lanes, joins) [graph-geometry tests, webview tests]
- [x] Keyboard: arrows, Home/End, PageUp/PageDown move the selection [webview tests]
- [x] Virtualized rows; next page requested near the end [webview tests]
- [x] COMMIT DETAILS bar with close; closing gives the space to the grid; selecting a row reopens it
- [x] Message pane: avatar, author, date, hash, parents (click selects), message card, Contained in
- [x] CHANGED FILES: List/Tree toggle, +/- counts, status badges, totals footer
- [x] Clicking a file opens VS Code's diff editor; the pane never renders a diff [extension tests]
- [x] Working-tree files open Index ↔ Working Tree with the real, editable file on the right [extension tests]
- [x] Filter by message, author or hash; options: all branches, first parent, hide merges
- [x] Operation strip with Continue / Abort while a merge/rebase/etc. is in progress
- [x] Empty states: git not found, no repository, no commits, history error with Retry
- [x] Selection, files mode, filters and panel height survive hide/reload (view state + serializer)
- [x] Theme follows VS Code (Light, Dark, High Contrast) without reload [theme tests]
- [ ] **manual** Panel restores after "Developer: Reload Window"
- [ ] **manual** Native context menu on a commit row shows the GitExt entries; file rows show Open Changes / Open File
- [ ] **manual** 100k-commit repository scrolls smoothly (perf budget is plan card V6-04)

## Commands and safety

- [x] Fetch, fetch all, fetch all + prune [real-git tests]
- [x] Pull (merge) and pull (rebase with autostash keeping local edits) [real-git tests]
- [x] Push to upstream; publish a new branch after confirmation; force-with-lease only after a modal confirmation [real-git tests]
- [x] Commit with file selection (stages/unstages to match), amend with prefilled message [real-git tests]
- [x] Checkout branch / remote branch (creates a tracking branch) / commit; create branch and tag [real-git tests]
- [x] Cherry-pick and revert with merge-parent choice and confirmation; merge; reset (hard needs a modal confirmation) [real-git tests]
- [x] Continue / abort an operation in progress (abort confirmed; continue refused while conflicts remain) [real-git tests]
- [x] One operation at a time per repository [real-git tests]
- [x] Webview-supplied commit ids must be hex and paths must stay inside the repository (commands, file opening, diffs) [unit tests]
- [x] Progress notification with cancel; failures show the first git error line, URLs redacted
- [x] Credentials: prompt through VS Code, remembered in Secret Storage, cancel fails cleanly, no secret in the log [HTTPS end-to-end test]
- [x] Works without Node on PATH (askpass helper uses VS Code's Node) [askpass tests]
- [ ] **manual** Fetch from a real HTTPS remote with a credential prompt in a VS Code with no Node on PATH

## Workbench

- [x] Status bar: repo (when several) · branch ↑↓, busy label, operation-in-progress item
- [x] Repositories tree: workspace and nested repositories, active marked; selecting opens Browse
- [x] Restricted Mode: nothing runs until the workspace is trusted
- [x] Missing git: clear message and a way to set `gitext.git.path`
- [x] Manifest and registrations agree; palette hides argument-only commands [manifest tests]
- [ ] **manual** Remote-SSH / WSL / Dev Container session (plan card V6-06)

## Isolation

- [x] `node apps/vscode/scripts/check-isolation.mjs origin/main` passes
- [x] No file under `apps/desktop`, `packages/*/src` or `packages/*/package.json` changed
