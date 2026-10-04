# VS Code extension: feature checklist

Tick-box list for `apps/vscode` (plan `docs/plan/03-vscode`). Automated coverage is named in brackets; items
marked **manual** need a real VS Code window (the automated suites use an in-memory `vscode` stand-in).

## Browse panel (the desktop's main window, mac skin; full table in `docs/plan/03-vscode/desktop-parity-review.md`)

- [x] Toolbar: repo pill, branch pill (search, New Branch…, Checkout…, scope all/current/filtered + branch filter, reflog, first parent), filter field, Fetch (Pull in menu), Push, Commit, Stash split, Refresh, Reveal, Terminal, Command log, Filter options, Settings [webview tests]
- [x] Graph: desktop drawing; only HEAD's history colored, other branches gray (HEAD loaded by the HEAD jump) [graph-model tests, webview tests, real-repo render]
- [x] "Uncommitted changes" and "Staged changes" rows above HEAD, each with its own files [webview tests]
- [x] Selection: click, Ctrl/Cmd, Shift, Shift+arrows, Ctrl/Cmd+A, keys; find bar (Ctrl/Cmd+F) [webview tests]
- [x] Hover card; columns resizable and hideable (header right-click); graph column resizable, sideways scroll [webview tests]
- [x] Appearance settings: non-relatives gray (graph/text), zebra rows, authored tint, date format [webview tests]
- [x] Filters: message/author/committer/diff keeping the graph, path, advanced filter sheet, reset, Clear Filter empty state [webview + revision-request tests]
- [x] Commit tab: committer, parents/children chips, notes, contained in + Show all, derives from, links; File tree tab; two commits compared; merge per-parent diff [webview tests]
- [x] Grid, file and commit-pane commands run against real git [browse-commands tests]
- [x] Banners: rebase step, Resolve…, Continue disabled while conflicts, Skip, Abort; bisect Good/Bad/Skip/Stop [webview tests]
- [x] Selection, filter, layout (details tab/height, files mode, graph and column widths, hidden columns) persisted [view-state tests]
- [x] Theme follows VS Code; graph colors set through the CSSOM (CSP blocks `<style>`) [theme tests]
- [ ] **manual** Panel restores after "Developer: Reload Window"
- [ ] **manual** Native context menus: commit (single / multi / bisecting / detached), working rows, file rows, commit pane — entries and when-rules
- [ ] **manual** Keybindings while the panel is focused: F5 / Cmd+R, Ctrl/Cmd+G, Ctrl/Cmd+F, Ctrl/Cmd+Shift+C / R
- [ ] **manual** Compare opens one multi-file diff editor; Resolve… opens the conflicted file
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
