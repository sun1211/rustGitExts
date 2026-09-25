# Phase 2: Desktop app + browse window (read-only)

**Goal:** a secure Electron app on macOS and Windows that opens repositories and shows everything the original's browse window shows for reading:

- dashboard
- revision grid with graph, refs, and filters
- left panel
- commit info
- diff tab and file tree tab
- live status badge
- git command log
- CLI verbs for opening repos

**Gate:**
- `pnpm --filter @gitext/desktop e2e` is green on macOS + Windows for: open repo → history visible → select commit → info + diff visible → filter by path → file tree shows a blob.
- The perf job (P2-20) meets the S1 budgets.
- `pnpm lint:render` and `pnpm boundaries` are green.

**Waves:**
- **A:** P2-01, P2-02, P2-06
- **B:** P2-03 → P2-04, P2-05
- **C (parallel UI):** P2-07, P2-08, P2-12, P2-13, P2-14, P2-15, P2-17
- **D:** P2-09, P2-10, P2-11 (on top of P2-08), P2-16, P2-18
- **E:** P2-19, P2-20, P2-21

**UI card rule:** every UI card must:

- follow convention §8 (render helpers) and §7.1 (inline comments)
- take data only from `@gitext/react` hooks
- use colours from tokens and strings via `t()`, adding keys to `packages/i18n/catalogs/en/<feature>.json`, and running `pnpm i18n:lookup` to copy existing translations
- ship component tests for every visual state (empty, loading, error, data)

---

### P2-01 · Desktop app scaffold (electron-vite, security baseline)
- **Lane:** DESK · **Size:** M · **Agent fit:** local-any
- **Depends on:** P0-08 · **Unblocks:** everything in Phase 2
- **Read first:** architect §6.1, §10.1 (renderer ↔ main); S1 report; convention §5.
- **Creates / modifies:**
  - `apps/desktop/{package.json,electron.vite.config.ts,tsconfig.*.json,electron-builder.yml}`
  - `apps/desktop/src/main/{entry.ts,windows.ts,security.ts}`, `apps/desktop/src/preload/entry.ts`
  - `apps/desktop/src/renderer/{index.html,entry.tsx}`
  - `apps/desktop/e2e/playwright.config.ts`
  - `docs/desktop/convention.md` (the first version: folder layout, allowed default exports = entry files, IPC rules, window rules)
- **Steps:**
  1. `BrowserWindow` defaults: `contextIsolation: true`, `sandbox: true`, `nodeIntegration: false`, `webSecurity: true`. Block `will-navigate` and `setWindowOpenHandler` to external URLs (they open in the OS browser via `shell.openExternal` after validation). CSP meta allows `'self'` + Monaco workers.
  2. Single instance lock (`app.requestSingleInstanceLock`); a `second-instance` handler stub.
  3. electron-builder dev config: appId `org.gitext.desktop`, mac `dmg` (universal), win `nsis` (x64 + arm64), unsigned.
  4. Scripts: `dev`, `build`, `dist:mac`, `dist:win`, `e2e`.
- **Acceptance:**
  - [ ] `pnpm --filter @gitext/desktop dev` opens an empty window on macOS + Windows.
  - [ ] The security checklist test (a Playwright check of `webPreferences`) passes.
- **Verify:** `pnpm --filter @gitext/desktop build && pnpm --filter @gitext/desktop e2e -- security`

### P2-02 · `@gitext/node` adapters package (ADR 0015)
- **Lane:** NODE · **Size:** L · **Agent fit:** local-any (tests run on 3 OSes in CI)
- **Depends on:** P1-05, P1-26 · **Unblocks:** P2-03, P7-01
- **Read first:** architect §4.4 adapter matrix, §6.1 (git discovery); `$ORIG/src/app/GitCommands/{EnvironmentPathsProvider,SshPathLocator}.cs`, `$ORIG/src/app/GitUI/CommandsDialogs/SettingsDialog/{CheckSettingsLogic,CommonLogic}.cs` (git path detection), `$ORIG/src/app/GitCommands/Git/Executable.cs` (process start details); tests `EnvironmentPathsProviderTests.cs`, `SshPathLocatorTest.cs`.
- **Creates / modifies:** `packages/node/{package.json,tsconfig.json,src/…,test/…}`:
  - `node-git-runner.ts`: `spawn(git, argv, { cwd, env, windowsHide: true, shell: false })`, kills the tree on abort (`tree-kill`)
  - `git-discovery.ts`: macOS order `/opt/homebrew/bin/git`, `/usr/local/bin/git`, `/usr/bin/git` (detect the Xcode CLT stub: `xcode-select -p` fails → report `needsXcodeTools`); Windows order `%ProgramFiles%\Git\cmd\git.exe`, `%LOCALAPPDATA%\Programs\Git\cmd\git.exe`, registry `HKLM\SOFTWARE\GitForWindows InstallPath` (via `reg query`), then PATH (`where git`); Linux via PATH
  - `iconv-text-codec.ts`: iconv-lite
  - `node-file-system.ts`
  - `parcel-file-watcher.ts`: @parcel/watcher, with an ignore list
  - `node-process-launcher.ts` (stub; filled in P5/P6), `node-pty-provider.ts` (stub; P6-18)
  - `file-log-sink.ts`: rotating 5 × 5 MB files
  - `index.ts`
- **Steps:**
  1. Move `packages/core/test/support/node-git-runner.ts` logic here (keep the test copy until P1-26's tests import from `@gitext/node` as a devDependency; then delete the copy).
  2. Every adapter runs its core contract suite (`describeFileSystemContract(() => new NodeFileSystem(tmp))`, …).
  3. The GitRunner contract: argv with spaces, unicode, and quotes arrives intact; stdin works; abort kills a `git log` on a big repo within 500 ms; stderr is captured.
- **Acceptance:**
  - [ ] All contract suites green on ubuntu/macOS/Windows.
  - [ ] Git discovery is unit-tested with a fake fs/env per OS.
- **Verify:** `pnpm --filter @gitext/node test && pnpm --filter @gitext/node test:integration`

### P2-03 · Composition root, boot, IPC transport, `window.gitext`
- **Lane:** DESK · **Size:** L · **Agent fit:** local-any
- **Depends on:** P2-01, P2-02, P1-40
- **Read first:** architect §6.1, §7.1 (boot sequence); `$ORIG/src/app/GitExtensions/Program.cs` (the whole startup: exception hooks, settings load, CheckSettings, RunCommand); voxclone `packages/desktop/src/main/voice-service.ts` (for the composition-root shape, if available locally).
- **Creates / modifies:**
  - `apps/desktop/src/main/bootstrap/{create-services.ts,boot.ts,capabilities.ts}`
  - `apps/desktop/src/main/ipc/{ipc-transport.ts,serve.ts}`
  - `apps/desktop/src/preload/{bridge.ts,entry.ts}`
  - `apps/desktop/src/renderer/services/connect.ts`

  **Hot files touched:** `create-services.ts` (created here, with marked sections).
- **Steps:**
  1. `create-services.ts` builds the adapters from `@gitext/node`, electron-store `KeyValueStore`, and `safeStorage` `SecureStore` (P2-02 doesn't cover Electron-specific adapters; implement those two here under `apps/desktop/src/main/adapters/` with contract suites). Then it builds the core services (Workspace, Revision, Refs, Status, Operations, Settings) and the stores, and calls `connectStores`.
  2. `boot()`:
     - load settings
     - discover git and check the version (`checkSupported`)
     - if git is missing or too old, the renderer shows a blocking "Git not found / too old" screen with a download link (convention §10: typed error → `describeError`)
     - parse argv intents (P2-18)
  3. IPC: one `MessagePortMain` per window. `serveServices(services, ipcTransport)`. Preload exposes **only** `window.gitext.connect(): Promise<MessagePort>` via `contextBridge`; the renderer builds `createRemoteServices`.
  4. Main-process error hooks: `process.on('uncaughtException')` logs to the file sink and shows a "Report issue" dialog (D9).
- **Acceptance:**
  - [ ] The renderer can call `workspace.open(path)` and receive a store delta.
  - [ ] `window.gitext` has exactly one function.
  - [ ] Missing git shows the blocking screen (E2E with PATH emptied).

### P2-04 · Renderer app shell: providers, theme, i18n, routing, windows
- **Lane:** UI · **Size:** M · **Agent fit:** any
- **Depends on:** P2-03, P1-41, P1-32, P1-33
- **Read first:** architect §6.5; convention §8, §16; `$ORIG/src/app/GitUI/{GitExtensionsForm,GitModuleForm,GitExtensionsDialog}.cs` (the behaviour to reproduce: window position memory, dialog chrome).
- **Creates / modifies:**
  - `packages/ui-dom/src/app/{app-root.tsx,theme-provider.tsx,i18n-provider.tsx,error-boundary.tsx,routes.ts,window-kind.ts}`
  - `packages/ui-dom/src/styles/{reset.css,tokens.css.ts}` (tokens → CSS variables)
  - `apps/desktop/src/renderer/entry.tsx` (mounts `AppRoot` with the services)

  **Hot files touched:** `routes.ts` (created).
- **Steps:**
  1. Theme: generate CSS variables from `@gitext/tokens` for the active theme. `system` follows `prefers-color-scheme`. `data-colorblind` toggles the variants.
  2. i18n: i18next with the ICU plugin, loading the per-feature catalogs lazily by route.
  3. Window kinds: `browse` (main), `fileHistory`, `blame`, `settings`, `commit` (optional). The main process opens a window with `?kind=…&repo=…`. Window position/size memory is stored in settings (port the `WindowPositionManager` semantics; see `GitUI.Tests/WindowPositionManagerTests.cs`).
  4. The error boundary shows a translated message plus "Copy details".
- **Acceptance:**
  - [ ] Theme switching live-updates.
  - [ ] Language switching works.
  - [ ] Window bounds persist across restarts.

### P2-05 · Menus (native macOS menu bar; Windows in-window menu) + command registry
- **Lane:** DESK + UI · **Size:** M · **Agent fit:** local-mac and local-win
- **Depends on:** P2-03, P2-04
- **Read first:** `$ORIG/src/app/GitUI/CommandsDialogs/FormBrowse.Designer.cs` (menu structure; see the research §6.1 menu table), `FormBrowse.InitMenusAndToolbars.cs`, `$ORIG/src/app/GitUI/CommandsDialogs/Menus/*.cs`; architect §6.1, §11 (keyboard).
- **Creates / modifies:** `packages/core/src/features/app-commands/{command-ids.ts,menu-model.ts,index.ts}` (pure: ids, labels as i18n keys, groups, enablement predicates from `RepoState`/capabilities), `apps/desktop/src/main/menus/{mac-menu.ts,win-menu.ts}`, `packages/ui-dom/src/chrome/menu-bar.tsx` (Windows in-window), `packages/ui-dom/src/chrome/command-dispatch.ts`.
- **Steps:**
  1. Encode the menus from research §6.1 (Start, Dashboard, Repository, Commands, Repository hosts, Plugins, Tools, Help) as data. Items whose features arrive in later phases are **present but hidden** by an `availableInPhase` flag, which the parity audit flips.
  2. macOS: the app menu (About, Settings… ⌘,, Services, Hide, Quit), then the File/Repository/Commands/… menus. Accelerators come from the hotkey defaults (P3-15 fills them; until then, only the standard ones).
  3. Windows: a renderer menu bar component, with accessibility (Alt mnemonics from the original `&` markers).
  4. Command dispatch: a menu click → `commandId` → the renderer handler registry (`registerCommand(id, handler)`).
- **Acceptance:**
  - [ ] The menu structure matches research §6.1 (a snapshot test of the menu model).
  - [ ] Enablement updates when the repo state changes.

### P2-06 · UI primitives kit
- **Lane:** UI · **Size:** L · **Agent fit:** any
- **Depends on:** P2-04 (can start against Storybook-like test harness before), P0-16
- **Read first:** architect §6.5; S1 report; convention §8; `$ORIG/src/app/GitUI/UserControls/{ToolStripEx,MenuStripEx,NativeTreeView,MultiSelectTreeView,WaitSpinner,WatermarkComboBox,FolderBrowserButton}.cs` (the behaviour only).
- **Creates / modifies:** `packages/ui-dom/src/primitives/{split-pane.tsx,toolbar.tsx,split-button.tsx,context-menu.tsx,dialog.tsx,confirm-dialog.tsx,virtual-list.tsx,virtual-tree.tsx,tabs.tsx,icon.tsx,spinner.tsx,combo-box.tsx,text-field.tsx,checkbox.tsx,radio-group.tsx,tooltip.tsx,toast.tsx,kbd.tsx,index.ts}` + tests; `packages/ui-dom/DEPENDENCIES.md` (Radix primitives, TanStack Virtual, react-resizable-panels).
- **Steps:**
  1. Accessible primitives (Radix under the hood). All colours come from CSS variables.
  2. `Dialog` reproduces the `GitExtensionsDialog` chrome: title, content, a button row with the primary action on the platform-correct side (macOS: right-most primary; Windows: OK/Cancel order), Esc/Enter handling, and remembered size.
  3. `VirtualTree` supports multi-select, keyboard navigation, type-ahead, and lazy children.
  4. Every primitive has a test per state and follows §8.
- **Acceptance:**
  - [ ] Keyboard and ARIA checks pass (axe in tests).
  - [ ] `pnpm lint:render` passes.

### P2-07 · Dashboard (no repo open)
- **Lane:** UI · **Size:** M · **Agent fit:** any
- **Depends on:** P2-06, P1-37, P1-31
- **Read first:** `$ORIG/src/app/GitUI/CommandsDialogs/BrowseDialog/DashboardControl/{Dashboard,UserRepositoriesList,UserRepositoriesListController,DashboardTheme}.cs`, `FormRecentReposSettings.cs`, `FormOpenDirectory.cs`; tests `GitUI.Tests/CommandsDialogs/FormOpenDirectoryTests.cs`, `RepositoryHistoryUIServiceTests.cs`.
- **Creates / modifies:** `packages/ui-dom/src/dashboard/{dashboard.tsx,repository-list.tsx,start-actions.tsx,recent-repos-settings-dialog.tsx}`, `packages/core/src/services/workspace/repo-history-service.ts` (add/remove/pin/category/rename) + tests.
- **Steps:**
  1. Recent and favorite lists with categories, pinning, remove, "open in new window", and path shortening per setting.
  2. Start actions: Open… (native folder dialog via a `dialogs.pickFolder` capability exposed by main), Clone (disabled until P4-06), Create new repository (disabled until P3-16). The disabled state comes from `availableInPhase` data, via §8 helpers.
  3. Drag-and-drop a folder to open it.
- **Acceptance:**
  - [ ] E2E: open via the dialog, the repo appears in the recents, and a restart keeps it.

### P2-08 · Revision grid: data, virtual rows, columns, selection
- **Lane:** UI · **Size:** L · **Agent fit:** local-any
- **Depends on:** P2-06, P1-38, P1-41
- **Read first:** `$ORIG/src/app/GitUI/UserControls/RevisionGrid/{RevisionGridControl,RevisionDataGridView}.cs`, `Columns/{ColumnProvider,MessageColumnProvider,AuthorNameColumnProvider,DateColumnProvider,CommitIdColumnProvider,MultilineIndicator}.cs`, `RevisionGridMenuCommands.cs` (keyboard navigation); `$ORIG/.github/copilot-docs/L3-flows/revision-grid-flow.md`; S1 report.
- **Creates / modifies:** `packages/ui-dom/src/revision-grid/{revision-grid.tsx,grid-row.tsx,columns/*.tsx,use-grid-selection.ts,grid-keyboard.ts,column-settings.ts}` + tests.
- **Steps:**
  1. `useRevisions` streams into a row store. TanStack Virtual renders visible rows only, with a fixed row height (from settings) and a sticky header with resizable, reorderable, hideable columns (persisted).
  2. Columns: graph placeholder (P2-09), message (subject + multiline indicator), author, date (relative/absolute per setting), commit id (short/full), plus avatar/build/notes placeholders for later phases.
  3. Selection: single, multi (Ctrl/Cmd, Shift), and "select as BASE". Keyboard: up/down, page, home/end, parent/child jumps, next/previous branch (port the RevisionGridMenuCommands navigation).
  4. Loading indicator with the loaded count; an empty-repo state.
- **Acceptance:**
  - [ ] 100k rows scroll at 60 fps (perf job).
  - [ ] Keyboard navigation tests per command.

### P2-09 · Graph renderer (canvas)
- **Lane:** UI · **Size:** L · **Agent fit:** local-any
- **Depends on:** P2-08, P1-27
- **Read first:** `$ORIG/src/app/GitUI/UserControls/RevisionGrid/Graph/Rendering/{GraphRenderer,SegmentRenderer,GraphCache,Context}.cs`, `Columns/RevisionGraphColumnProvider.cs`, `Graph/RevisionGraphLaneColor.cs`; S1 report (canvas decision).
- **Creates / modifies:** `packages/ui-dom/src/revision-grid/graph/{graph-canvas.tsx,draw-row.ts,graph-worker.ts,lane-palette.ts}` + tests (pixel snapshot tests for the recorded scenarios using `@vitest/browser` screenshot compare).
- **Steps:**
  1. A Web Worker runs `features/graph` incrementally on batches and returns `GraphRow`s for the requested range.
  2. One canvas per viewport slice, redrawn on scroll, using `segmentPoints` geometry, lane colours from tokens (`graphBranch1..8`, `graphNonRelativeBranch`), node shapes (commit, merge, artificial), and DPI-aware drawing.
  3. Graph settings: lane width, row height, and "straighten lanes" ported from `RevisionGraphConfig`.
- **Acceptance:**
  - [ ] Screenshot tests match for linear, merge, octopus, and non-relative scenarios.
  - [ ] No jank at 100k rows.

### P2-10 · Ref labels, artificial rows, highlighting
- **Lane:** UI · **Size:** M · **Agent fit:** any
- **Depends on:** P2-08
- **Read first:** `$ORIG/src/app/GitUI/UserControls/RevisionGrid/{RevisionGridRefRenderer,RefLabelHitInfo,NestledVirtualRef}.cs` (in Columns), `Columns/HoverHighlightCalculator.cs`, `$ORIG/src/app/GitUI/UserControls/RevisionGrid/*Highlight*`; tests `GitUI.Tests/UserControls/AuthorRevisionHighlightingTests.cs`, `RevisionGrid/GitRefListsForRevisionTests.cs`.
- **Creates / modifies:** `packages/ui-dom/src/revision-grid/{ref-labels.tsx,artificial-row.tsx,highlight.ts}` + tests.
- **Steps:**
  1. Label styles per ref kind (branch, remote, tag, other tag, stash, HEAD, superproject) with the token colours. Overflow collapses into "+N".
  2. The WorkTree/Index rows show change counts from the status store.
  3. Author highlighting (same author as selected, with the `AuthoredHighlight` colour) and hover highlighting of related lanes.
- **Acceptance:**
  - [ ] Snapshot per ref kind.
  - [ ] The artificial rows update when the status changes.

### P2-11 · Filters toolbar, revision filter dialog, quick search, go-to-commit
- **Lane:** UI · **Size:** M · **Agent fit:** any
- **Depends on:** P2-08, P1-28
- **Read first:** `$ORIG/src/app/GitUI/UserControls/{FilterToolBar}.cs`, `RevisionGrid/{FormRevisionFilter,FilterInfo,QuickSearchProvider}.cs`, `BrowseDialog/FormGoToCommit.cs`; tests `FilterToolBarTests.cs`, `UI.IntegrationTests/UserControls/RevisionGrid/FormRevisionFilterTests.cs`.
- **Creates / modifies:** `packages/ui-dom/src/revision-grid/filters/{filter-toolbar.tsx,revision-filter-dialog.tsx,quick-search.tsx,go-to-commit-dialog.tsx}` + tests.
- **Acceptance:**
  - [ ] Each filter option changes the log argv (asserted through a fake service).
  - [ ] Quick search jumps to the next match.
  - [ ] Go-to-commit accepts a sha, a ref, or `HEAD~3`.

### P2-12 · Left panel (RepoObjectsTree) read-only
- **Lane:** UI · **Size:** L · **Agent fit:** any
- **Depends on:** P2-06, P1-38
- **Read first:** `$ORIG/src/app/GitUI/LeftPanel/*.cs` (`RepoObjectsTree*.cs`, `*Tree.cs`, `*Node.cs`, `Trees and nodes.cd`); tests `GitUI.Tests/LeftPanel/{SubmoduleFolderNodeTests,WorktreeTreeTests,GitRefMenuItemsTest}.cs`.
- **Creates / modifies:** `packages/ui-dom/src/left-panel/{left-panel.tsx,nodes/*.tsx,left-panel-search.tsx,section-settings-menu.tsx}` + tests.
- **Steps:**
  1. Render `getLeftPanelModel` sections with `VirtualTree`: local branches (path folders, ahead/behind badge, current-branch bold), remotes → branches, tags, stashes, submodules (status icon), worktrees.
  2. Search/filter, collapse state persisted, and the section visibility and sort settings menu (`RepoObjectsTree.SettingsContextMenu`).
  3. Selecting a node selects the revision in the grid. The "filter grid by selected branches" toggle.
  4. Context menus are **wired in P3-13**. Here, only the "Copy name" and "Select in grid" items.
- **Acceptance:**
  - [ ] Snapshot per section.
  - [ ] Selection sync works both ways (grid ⇄ tree).

### P2-13 · Commit info panel
- **Lane:** UI · **Size:** M · **Agent fit:** any
- **Depends on:** P2-06, P1-38
- **Read first:** `$ORIG/src/app/GitUI/CommitInfo/{CommitInfo,CommitInfoHeader,RefsFormatter}.cs`, `$ORIG/src/app/ResourceManager/` (`CommitDataRenders` + `ResourceManager.Tests/CommitDataRenders`), `$ORIG/src/app/GitCommands/{CommitDataManager,GitRevisionInfoProvider}.cs`; tests `CommitDataManagerTest.cs`, `GitRevisionInfoProviderTests.cs`, `GitUI.Tests/UserControls/CommitInfo/*`.
- **Creates / modifies:** `packages/core/src/features/commit-info/{commit-data.ts,render-model.ts,index.ts}` (pure: header fields, message linkification input, "contained in branches/tags" lists with limits), `packages/ui-dom/src/commit-info/{commit-info-panel.tsx,commit-header.tsx,commit-message.tsx,contained-in.tsx}` + tests.
- **Steps:**
  1. Header: author/committer (a differing committer is shown separately), dates, id (copy), parents and children (clickable).
  2. Message with the linkified issue refs (external links arrive in P6-11; for now, URLs only).
  3. Contained in branches/tags (lazy, on demand) and `git describe`.
  4. Position setting: below, left, or right of the grid (`CommitInfoPosition`) via the split panes.
- **Acceptance:**
  - [ ] The ported CommitData render tests pass as core tests.
  - [ ] The panel position setting works.

### P2-14 · Diff tab: file list + Monaco diff viewer
- **Lane:** UI · **Size:** L · **Agent fit:** local-any
- **Depends on:** P2-06, P1-22, P1-18
- **Read first:** `$ORIG/src/app/GitUI/UserControls/{FileStatusList*.cs,FileStatusItem,FileStatusDiffCalculator,SortDiffListContextMenuItem}.cs`, `$ORIG/src/app/GitUI/Editor/{FileViewer,FileViewerInternal,ViewMode}.cs`, `$ORIG/src/app/GitUI/CommandsDialogs/RevisionDiffController*.cs`; tests `FileStatusListSorterTests.cs`, `FileStatusDiffCalculatorTests.cs`, `CommandsDialogs/RevisionDiffControllerTests.cs`; S1 (the Monaco decision).
- **Creates / modifies:** `packages/core/src/services/diff/{diff-service.ts,index.ts}` (wraps GitModule diff reads + options), `packages/ui-dom/src/file-status-list/{file-status-list.tsx,group-by.ts,file-icons.ts}`, `packages/ui-dom/src/diff-viewer/{diff-viewer.tsx,monaco-setup.ts,diff-options-toolbar.tsx,binary-view.tsx,image-view.tsx}` + tests.
- **Steps:**
  1. FileStatusList (read-only here): flat, tree, and grouped-by-status modes; icons by status; sort options; filter box; multi-select. Multiple parents give one group per parent (`FileStatusDiffCalculator` semantics).
  2. DiffService: `getDiff(repoId, { first, second, path, options })`, with options for ignore whitespace (kinds), context lines ±, show entire file, and treat as text.
  3. Diff viewer: Monaco DiffEditor, side-by-side or inline, read-only. Language detection by extension. Old/new line-number gutters from `features/diff`. Encoding selector.
  4. Binary: a "binary file" notice + size; images get a before/after preview.
- **Acceptance:**
  - [ ] RevisionDiffController and FileStatusList sorter tests ported.
  - [ ] A 1 MB diff opens within budget.

### P2-15 · File tree tab
- **Lane:** UI · **Size:** M · **Agent fit:** any
- **Depends on:** P2-06, P1-22
- **Read first:** `$ORIG/src/app/GitUI/CommandsDialogs/RevisionFileTreeControl*.cs` (search the name), `$ORIG/src/app/GitUI/CommandsDialogs/BrowseDialog/GitFileTreeComparer.cs`, `RememberFileContextMenuController.cs`; tests `CommandsDialogs/RememberFileContextMenuControllerTests.cs`.
- **Creates / modifies:** `packages/ui-dom/src/file-tree/{file-tree-tab.tsx,blob-view.tsx}` + tests.
- **Steps:**
  1. A tree of the selected revision (lazy `ls-tree`), sorted with GitFileTreeComparer rules.
  2. A blob viewer (Monaco read-only), "save as…" (main dialog), and "copy path" formats (P1-07).
  3. The "remember file" + "diff with remembered file" actions.
- **Acceptance:**
  - [ ] The tree order matches GitFileTreeComparer tests.
  - [ ] Save-as writes the exact bytes.

### P2-16 · Live status: watcher → badge, artificial rows, focus refresh
- **Lane:** DESK + UI · **Size:** S · **Agent fit:** local-any
- **Depends on:** P2-03, P1-39, P2-10
- **Read first:** `GitStatusMonitor.cs`; `$ORIG/src/app/GitUI/CommandsDialogs/FormBrowse.cs` (commit button badge text).
- **Creates / modifies:** `apps/desktop/src/main/bootstrap/create-services.ts` (a section wiring the StatusMonitor to window focus/blur), `packages/ui-dom/src/chrome/commit-button.tsx` (badge; the commit dialog opens in P3) + tests.
- **Acceptance:**
  - [ ] E2E: touching a file updates the badge within the interactive delay.
  - [ ] Blur pauses and focus resumes.

### P2-17 · Git command log window + operation panel (read-only)
- **Lane:** UI · **Size:** S · **Agent fit:** any
- **Depends on:** P1-36, P2-06
- **Read first:** `$ORIG/src/app/GitUI/CommandsDialogs/BrowseDialog/FormGitCommandLog.cs`, `$ORIG/src/app/GitUI/UserControls/OutputHistory*.cs`; tests `CommandLogTests.cs`.
- **Creates / modifies:** `packages/ui-dom/src/command-log/{command-log-window.tsx,output-history-panel.tsx}` + tests.
- **Acceptance:**
  - [ ] Shows argv (redacted), duration, exit code, and a filter.
  - [ ] Copying a row copies the redacted command.

### P2-18 · CLI verbs, single instance, open-from-argv
- **Lane:** DESK · **Size:** S · **Agent fit:** local-mac and local-win
- **Depends on:** P2-03, P1-34
- **Read first:** `GitUICommands.RunCommand`; architect Appendix C.
- **Creates / modifies:** `apps/desktop/src/main/cli/{handle-argv.ts,open-intent.ts}`, `bin` launcher notes in `docs/desktop/README.md`.
- **Steps:**
  1. First instance: `parseCli(process.argv)` → intent → open the window. Later instances: the `second-instance` event with argv → route to the existing window or a new one.
  2. Phase-2 verbs: `browse [path] [--pathFilter] [-commit]`, `openrepo`, `about`, and `settings` (it opens the stub). Other verbs show a "not available yet" toast (driven by `availableInPhase` data).
  3. macOS `open-file` for dropping a folder onto the Dock icon.
- **Acceptance:**
  - [ ] E2E: `GitExt browse <repo> -commit=<sha>` opens with that commit selected.

### P2-19 · Desktop E2E harness + browse scenarios
- **Lane:** QA · **Size:** M · **Agent fit:** local-mac and local-win
- **Depends on:** P2-07..15
- **Read first:** `$ORIG/tests/app/IntegrationTests/UI.IntegrationTests/**` (scenario ideas), the L3 browse-flow.
- **Creates / modifies:** `apps/desktop/e2e/{fixtures/repos.ts,helpers/app.ts,browse.spec.ts,dashboard.spec.ts,filters.spec.ts}`, and a `.github/workflows/desktop-e2e.yml` matrix (macOS, Windows).
- **Acceptance:**
  - [ ] The gate scenarios are green in CI on both OSes.
  - [ ] There are screenshots on failure.

### P2-20 · Performance job
- **Lane:** QA · **Size:** S · **Agent fit:** local-any
- **Depends on:** P2-09
- **Creates / modifies:** `apps/desktop/e2e/perf/{make-big-repo.ts,grid-perf.spec.ts}`, a weekly workflow `perf.yml`.
- **Acceptance:**
  - [ ] It reports first-rows ms, scroll fps, and memory.
  - [ ] It fails when a value is > 20% over the S1 budget.

### P2-21 · Phase-2 docs + migration map update
- **Lane:** DOCS · **Size:** S · **Agent fit:** any
- **Depends on:** P2-19
- **Creates / modifies:** `docs/desktop/README.md` (how to run/debug), `docs/architect.md` §13 rows (browse, grid, left panel, commit info, diff read), `docs/plan/01-master-parity/handoffs/PHASE-2-SUMMARY.md`.
