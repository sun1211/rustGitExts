# Original Windows UI — full layout reference

**Purpose:** an exhaustive, control-by-control description of every visual surface in the original
Windows app (`docs/researchs/gitextension_origin_windows/src/app/GitUI`), extracted directly from
each Form/UserControl's `.Designer.cs` (which holds the exact `Location`/`Size`/`Dock`/`Anchor`/
`SplitterDistance`/column definitions the WinForms designer generates) plus the paired `.cs`
(behavior) and `.resx` (label/menu text) files. This is a companion to
[`phase-6-ui-migration-gap-analysis.md`](phase-6-ui-migration-gap-analysis.md), which maps each of
these surfaces to its current `apps/desktop` status (✅/🟡/❌). **This document does not judge
status** — it is the layout ground truth to build or verify a faithful port against. No code was
changed to produce it.

**Method:** produced by 10 parallel read-only research passes, each covering a coherent group of
Forms/UserControls (listed in the table of contents below), reading every `.Designer.cs` in scope
line-by-line for literal layout values, not just the parent `.cs` file's behavior.

**How to read each entry:** every Form/UserControl gets a short profile — kind, default size,
root layout container, a region-by-region breakdown (in reading order) with literal Dock/Anchor/
Size/SplitterDistance values where the Designer file states them, toolbar/menu contents in order,
key named controls mapped to their purpose, and any layout-relevant behavior (splitter persistence,
conditional visibility, etc.). Purely non-visual helper/data classes encountered along the way are
still listed, marked "no visual layout", so nothing in scope is silently skipped.

## Table of contents

| Part | Covers |
|---|---|
| [Part 1: Main Shell Window, Menus, Dashboard, Left Panel Tree](#part-1-main-shell-window-menus-dashboard-left-panel-tree) | Main shell window (`FormBrowse`), main menu, toolbars, Dashboard (start page), left-hand repo tree (`RepoObjectsTree` and node types), shared toolbar widgets |
| [Part 2: Revision Graph/Grid, Commit Info Panel, File Status List](#part-2-revision-gradegrid-commit-info-panel-file-status-list) | Revision graph/grid (`RevisionGridControl`), commit-info panel, `FileStatusList` (staged/unstaged/diff file lists), commit summary/picker controls |
| [Part 3: Commit Dialog, Diff/Text Editor, Spell-Check, Autocomplete](#part-3-commit-dialog-difftext-editor-spell-check-autocomplete) | `FormCommit` (the commit dialog), the shared diff/text editor (`FileViewer`), spell-checked message box, autocomplete |
| [Part 4: Branch, Tag, Reset, and Quick-Pick Dialogs](#part-4-branch-tag-reset-and-quick-pick-dialogs) | Branch/tag create-rename-delete dialogs, reset dialogs, compare-to-branch, quick-pick selectors, go-to-commit/line, revision filter |
| [Part 5: Remote Operations, Process/Output Log, Repo Hosting Dialogs](#part-5-remote-operations-processoutput-log-repo-hosting-dialogs) | Pull/Push/Clone/Remotes dialogs, generic process/output-log windows, PuTTY error, repo-hosting (fork/clone, PR list, create PR) |
| [Part 6: History, Diff, Blame, Reflog, Bisect, Patch Dialogs](#part-6-history-diff-blame-reflog-bisect-patch-dialogs) | Diff/patch view windows, file history, blame, reflog, bisect, apply/format patch, git-grep search |
| [Part 7: Merge Conflicts, Rebase, Cherry-pick/Revert, Stash, Submodules, Worktrees, Repo Maintenance](#part-7-merge-conflicts-rebase-cherry-pickrevert-stash-submodules-worktrees-repo-maintenance) | Merge-conflict resolution, rebase, cherry-pick/revert, stash, submodules, worktrees, sparse checkout, archive, verify (fsck), cleanup, gitignore/attributes, add files, init |
| [Part 8: Settings Dialog Framework and All Settings Pages](#part-8-settings-dialog-framework-and-all-settings-pages) | `FormSettings` shell + every settings page (~30 pages across Git Extensions/Git/Plugins/Repository groups), reusable setting-binding controls, hotkey recorder |
| [Part 9: Scripts Prompts, Avatars, Themes, Shells, About/Help Dialogs, Small Widgets](#part-9-scripts-prompts-avatars-themes-shells-abouthelp-dialogs-small-widgets) | Scripts user-input prompts, avatars, themes, shell integration, About/donate/contributors/changelog/updates/command-line-help, generic text-editor host, small composite widgets |
| [Part 10: Embedded Console/Terminal, Output History Panel, Generic Widgets](#part-10-embedded-consoleterminal-output-history-panel-generic-widgets) | Embedded console/terminal emulation (ConEmu/Mintty/plain-text hosting), build-report tab, output-history panel, generic tree/list/grid helper controls |

---

## Part 1: Main Shell Window, Menus, Dashboard, Left Panel Tree

### 1. FormBrowse — Main Application Window

#### FormBrowse (`CommandsDialogs/FormBrowse.cs`, `FormBrowse.Designer.cs`, `FormBrowse.InitCommitDetails.cs`, `FormBrowse.InitMenusAndToolbars.cs`, `FormBrowse.InitRevisionGrid.cs`, `FormBrowse.UpdateTargets.cs`)
- **Kind:** Main window (the single top-level `Form` for the whole application; hosts both the Dashboard and the repo-browsing UI as swappable content).
- **Default size:** `ClientSize = new Size(923, 573)` (`FormBrowse.Designer.cs:1450`). `AutoScaleMode.Dpi`, `AutoScaleDimensions = new SizeF(96F, 96F)` — fully DPI-aware/resizable, no `MinimumSize`/`MaximumSize` set in the designer (resizing is otherwise unrestricted; `FormBorderStyle` left at default `Sizable`).
- **Root layout container:** Two direct children of the Form (`FormBrowse.Designer.cs:1451-1452`):
  1. `mainMenuStrip` (a `MenuStripEx`), added **after** `toolPanel` in the `Controls` collection but docked to `Top` implicitly by Form docking order, `Location = (0,0)`, `Size = (923,24)`.
  2. `toolPanel` — a `ToolStripContainer`, `Dock = Fill`, `Location = (0,24)`, `Size = (923,527)`. This hosts both the toolbar rows (its `TopToolStripPanel`) and the main content (its `ContentPanel`).
  - Inside `toolPanel.ContentPanel` (`Padding = 6`) sits `MainSplitContainer` (a `SplitContainer`, `Dock = Fill`), which is the actual root of the repo-browsing layout.
- **Region-by-region breakdown (top → bottom, then left → right):**
  1. **`mainMenuStrip`** (`MenuStripEx`) — docked to the top of the Form, the classic Windows menu bar (File/Start, Dashboard, Repository, Commands, (Repository hosts), Plugins, Tools, Help). `ClickThrough = true`, `Padding = new Padding(4)`.
  2. **`toolPanel` (`ToolStripContainer`)** — `Dock = Fill`; `LeftToolStripPanelVisible/RightToolStripPanelVisible/BottomToolStripPanelVisible = false` (toolbars only live in the **top** panel).
     - **`toolPanel.TopToolStripPanel`** (`Padding = (4,0,4,0)`) hosts, left-to-right, three toolstrips forced into a fixed order at runtime by `WorkaroundToolbarLocationBug()` (`FormBrowse.InitMenusAndToolbars.cs`): `ToolStripMain`, `ToolStripFilters`, `ToolStripScripts`.
     - **`toolPanel.ContentPanel`** (`Padding = 6`, `Size = (1846,1023)` design-time) contains `MainSplitContainer` (`Dock = Fill`).
  3. **`MainSplitContainer`** (`SplitContainer`, `FixedPanel = Panel1`, `SplitterWidth = 6`, `Size = (923,502)` design-time; at runtime `SplitterDistance = DpiUtil.Scale(260)` is set in the constructor, and it starts `Visible = false` until a repository loads). `Panel1Collapsed` is toggled by the "toggle left panel" button.
     - **Panel1** (`Padding = 1`, `Panel1MinSize = 192`): contains **`LeftSplitContainer`** (`Dock = Fill`).
       - `LeftSplitContainer`: `Orientation = Horizontal`, `FixedPanel = Panel2`, `SplitterWidth = 7`, `Size = (190,480)`, `SplitterDistance = 388`, `BackColor = AppColor.PanelBackground`.
         - **Panel1**: `repoObjectsTree` (`GitUI.LeftPanel.RepoObjectsTree`, `Dock = Fill`, `MinimumSize = (190,0)`) — the branches/tags/remotes/stashes/submodules/worktrees tree (see section 3).
         - **Panel2**: `Panel2Collapsed = true`, `Panel2MinSize = 0` (currently unused/collapsed reserved panel).
     - **Panel2**: contains **`RightSplitContainer`** (`Dock = Fill`).
       - `RightSplitContainer`: `Orientation = Horizontal`, `Size = (650,502)`, `SplitterDistance = 209`, `SplitterWidth = 6`, `Panel2MinSize = 0`.
         - **Panel1**: **`RevisionsSplitContainer`** (`Dock = Fill`, `FixedPanel = Panel2`, `Panel1.Padding = 1`, `Panel2.Padding = 1`, `SplitterDistance = 350`, `SplitterWidth = 6`). This container's orientation/panels are re-plumbed at runtime by `LayoutRevisionInfo()` (see Behavioral notes) depending on `AppSettings.CommitInfoPosition`.
           - **Panel1**: `RevisionGridContainer` (`Panel`, `Dock = Fill`) containing, stacked via `Dock`:
             - `notificationBarGitActionInProgress` (`InteractiveGitActionControl`, `Dock = Top`, `MinimumSize = (0,33)`, initially `Visible = false`)
             - `notificationBarBisectInProgress` (`InteractiveGitActionControl`, `Dock = Top`, `MinimumSize = (0,33)`, initially `Visible = false`)
             - `RevisionGrid` (`RevisionGridControl`, `Dock = Fill`) — the commit graph/grid.
           - **Panel2** (used only for non-"BelowList" commit-info layouts): hosts `RevisionInfo` when `CommitInfoPosition` is Left/Right of list.
         - **Panel2**: `CommitInfoTabControl` (`FullBleedTabControl`, `Dock = Fill`, `Size = (650,287)` design-time), containing 4 `TabPage`s (see below). This whole panel is collapsed (`RevisionsSplitContainer.Panel2Collapsed = true`) when commit info is shown "below" instead, and `RevisionInfo` is re-parented into `CommitInfoTabPage` in that mode.
  - **`CommitInfoTabControl`** tabs, in order: `CommitInfoTabPage` ("Commit", icon `CommitSummary`) → `DiffTabPage` ("Diff", icon `Diff`) → `TreeTabPage` ("File tree", icon `FileTree`) → `GpgInfoTabPage` ("GPG", icon `Key`, removed from the tab strip entirely if `AppSettings.ShowGpgInformation` is false). Each tab page hosts one control docked `Fill`: `RevisionInfo` (`CommitInfo.CommitInfo`), `revisionDiff` (`RevisionDiffControl`), `fileTree` (`RevisionDiffControl`), `revisionGpgInfo1` (`RevisionGpgInfoControl`, `Padding = 6`).
- **Menu bar contents, in order** (`mainMenuStrip.Items`, `FormBrowse.Designer.cs:~1330`):
  1. **`fileToolStripMenuItem`** ("&Start", type `StartToolStripMenuItem` — see section 1a below).
  2. **`dashboardToolStripMenuItem`** ("&Dashboard"): `refreshDashboardToolStripMenuItem` ("&Refresh") → separator.
  3. **`repositoryToolStripMenuItem`** ("&Repository"): `refreshToolStripMenuItem` ("&Refresh") → `fileExplorerToolStripMenuItem` ("File E&xplorer", Ctrl+Shift+O) → sep → `manageRemoteRepositoriesToolStripMenuItem1` ("Remo&te repositories...") → sep → `manageSubmodulesToolStripMenuItem` ("Manage &submodules...") → `updateAllSubmodulesToolStripMenuItem` ("&Update all submodules") → `synchronizeAllSubmodulesToolStripMenuItem` ("Synchronize all su&bmodules") → sep → `manageWorktreeToolStripMenuItem` ("Manage &worktrees...") → sep → `editgitignoreToolStripMenuItem1` ("Edit .git&ignore") → `editgitinfoexcludeToolStripMenuItem` ("Edit .git/info/&exclude") → `editGitAttributesToolStripMenuItem` ("Edit .git&attributes") → `editmailmapToolStripMenuItem` ("Edit .&mailmap") → `menuitemSparse` ("Sparse Wor&king Copy") → sep → `gitMaintenanceToolStripMenuItem` ("&Git maintenance" submenu: `compressGitDatabaseToolStripMenuItem`, `recoverLostObjectsToolStripMenuItem`, `deleteIndexLockToolStripMenuItem`, `editLocalGitConfigToolStripMenuItem`) → `repoSettingsToolStripMenuItem` ("Rep&ository settings...") → sep → `closeToolStripMenuItem` ("&Close (go to Dashboard)").
  4. **`commandsToolStripMenuItem`** ("&Commands"): `commitToolStripMenuItem` ("&Commit...") → `undoLastCommitToolStripMenuItem` ("&Undo last commit...") → `pullToolStripMenuItem` ("Pull&/Fetch...") → `pushToolStripMenuItem` ("&Push...") → sep → `stashToolStripMenuItem` ("Ma&nage stashes...") → `resetToolStripMenuItem` ("&Reset changes...") → `cleanupToolStripMenuItem` ("Clean &working directory...") → sep → `branchToolStripMenuItem` ("Create &branch...") → `deleteBranchToolStripMenuItem` ("De&lete branch...") → `checkoutBranchToolStripMenuItem` ("Chec&kout branch...") → `mergeBranchToolStripMenuItem` ("&Merge branches...") → `rebaseToolStripMenuItem` ("R&ebase...") → `runMergetoolToolStripMenuItem` ("&Solve merge conflicts...") → sep → `tagToolStripMenuItem` ("Create &tag...") → `deleteTagToolStripMenuItem` ("&Delete tag...") → sep → `cherryPickToolStripMenuItem` ("Cherr&y pick...") → `archiveToolStripMenuItem` ("Archi&ve revision...") → `checkoutToolStripMenuItem` ("Check&out revision...") → `bisectToolStripMenuItem` ("B&isect...") → `toolStripMenuItemReflog` ("Show reflo&g...") → sep → `formatPatchToolStripMenuItem` ("&Format patch...") → `applyPatchToolStripMenuItem` ("&Apply patch...") → `patchToolStripMenuItem` ("View patc&h file...").
  5. **`_repositoryHostsToolStripMenuItem`** ("(Repository hosts)", hidden by default — `Visible = false` set in code, shown only when a repo-host plugin is available): `_forkCloneRepositoryToolStripMenuItem` ("&Fork/Clone repository...") → `_viewPullRequestsToolStripMenuItem` ("View &pull requests...") → `_createPullRequestsToolStripMenuItem` ("&Create pull requests...") → `_addUpstreamRemoteToolStripMenuItem` ("&Add upstream remote").
  6. **`pluginsToolStripMenuItem`** ("&Plugins"): `pluginsLoadingToolStripMenuItem` ("Loading...", disabled placeholder) → sep → `pluginSettingsToolStripMenuItem` ("Plugins &settings...").
  7. **`toolsToolStripMenuItem`** ("&Tools", type `ToolsToolStripMenuItem` — see section 1b).
  8. **`helpToolStripMenuItem`** ("&Help", type `HelpToolStripMenuItem` — see section 1c).
  - In addition, `FormBrowseMenus` (see section 1d) dynamically inserts a **"&Navigate"** and **"&View"** menu (built from `RevisionGrid.MenuCommands`) plus per-toolbar "Toolbars" visibility items into a right-click context menu on the toolbar area.
- **Toolbar contents, in order:**
  - **`ToolStripMain`** (`ToolStripEx`, `LayoutStyle = HorizontalStackWithOverflow`, `Size = (479,25)` design-time): `RefreshButton` (reload revisions) → sep → `toggleLeftPanel` (toggle sidebar, `LayoutSidebarLeft`) → `toggleSplitViewLayout` (toggle split view, `LayoutFooter`) → `menuCommitInfoPosition` (`ToolStripSplitButton`, dropdown: `commitInfoBelowMenuItem` / `commitInfoLeftwardMenuItem` / `commitInfoRightwardMenuItem`) → sep → `toolStripButtonLevelUp` (Submodules, `ToolStripSplitButton`) → `toolStripWorktrees` (Worktrees, `ToolStripSplitButton`, hidden unless >1 worktree) → `_NO_TRANSLATE_WorkingDir` (`WorkingDirectoryToolStripSplitButton` — current repo / recent-repos picker) → `branchSelect` (current-branch `ToolStripSplitButton`) → sep → *(dynamically inserted at runtime by `InsertFetchPullShortcuts()`: Fetch, Fetch all, Fetch+prune all, Merge, Rebase, Pull/Fetch dialog buttons cloned from the Pull dropdown)* → `toolStripButtonPull` (`ToolStripSplitButton`, dropdown: `pullToolStripMenuItem1` "Open &pull dialog..." → sep → `mergeToolStripMenuItem` "Pull - &merge" → `rebaseToolStripMenuItem1` "Pull - &rebase" → `fetchToolStripMenuItem` "&Fetch" → `fetchAllToolStripMenuItem` "Fetch &all" → `fetchPruneAllToolStripMenuItem` "F&etch and prune all" → sep → `setDefaultPullButtonActionToolStripMenuItem` "Set &default Pull button action") → `toolStripButtonPush` (`ToolStripPushButton`, shows ahead/behind counts) → `toolStripButtonCommit` (shows dirty-file count) → `toolStripSplitStash` (`ToolStripSplitButton`, dropdown: `stashChangesToolStripMenuItem` "&Stash" → `stashStagedToolStripMenuItem` "S&tash staged" → `stashPopToolStripMenuItem` "Stash &pop" → sep → `manageStashesToolStripMenuItem` "&Manage stashes..." → `createAStashToolStripMenuItem` "&Create a stash...") → sep → `toolStripFileExplorer` (File Explorer) → `userShell` (Git bash / other shells `ToolStripSplitButton`, populated from `IShellProvider`) → `EditSettings` (Settings gear).
  - **`ToolStripFilters`** (`UserControls.FilterToolBar`, type `ToolStripEx`) — see section 5c for full contents (advanced-filter button, reflog toggle, show-branches split button, branch-filter combo + type dropdown, revision text filter + type dropdown, first-parent-only toggle).
  - **`ToolStripScripts`** (`ToolStripEx`) — populated dynamically at runtime with user-defined scripts (empty by default in the designer, `Size = (43,25)`).
- **Key named controls and roles:**
  - `MainSplitContainer` — outer left-panel/right-content splitter.
  - `LeftSplitContainer` — wraps `repoObjectsTree` (Panel2 reserved/collapsed).
  - `RightSplitContainer` — separates revision area (top) from commit-info tabs (bottom), toggled by `toggleSplitViewLayout`.
  - `RevisionsSplitContainer` — separates the revision grid from the commit-info pane when info is docked left/right of the graph.
  - `RevisionGrid` (`RevisionGridControl`) — the commit graph/list.
  - `RevisionInfo` (`CommitInfo.CommitInfo`) — commit metadata panel, `ShowBranchesAsLinks = true`.
  - `fileTree` / `revisionDiff` (`RevisionDiffControl`) — file tree & diff views.
  - `repoObjectsTree` — left sidebar tree (see section 3).
  - `_splitterManager` (`SplitterManager`) — persists split-container positions to settings (see Behavioral notes).
  - `_formBrowseMenus` (`FormBrowseMenus`) — builds dynamic Navigate/View menus and the toolbar-visibility context menu.
  - `_gitStatusMonitor` (`GitStatusMonitor`) — background working-dir status polling used to drive the Commit button badge/state.
- **Behavioral/layout notes:**
  - `toggleLeftPanel_Click` toggles `MainSplitContainer.Panel1Collapsed` and refreshes the left tree when re-shown (`FormBrowse.cs:2815`).
  - `toggleSplitViewLayout_Click` toggles `AppSettings.ShowSplitViewLayout`, which drives `RightSplitContainer.Panel2Collapsed` via `RefreshSplitViewLayout()` (`FormBrowse.cs:2806,2857`).
  - `menuCommitInfoPosition` cycles/select `CommitInfoPosition` (`BelowList`/`LeftwardFromList`/`RightwardFromList`); `LayoutRevisionInfo()` (`FormBrowse.cs:2889`) re-parents `RevisionInfo`/`RevisionGridContainer` between `CommitInfoTabPage` and `RevisionsSplitContainer.Panel1/Panel2`, sets `RevisionsSplitContainer.FixedPanel` and `SplitterDistance` (fixed width `DpiUtil.Scale(490) + scrollbar width` for left/right modes), and collapses/uncollapses `RevisionsSplitContainer.Panel2` accordingly.
  - `_splitterManager` (type `SplitterManager`, constructed with a `SettingsSource`) is bound to `revisionDiff`/`fileTree` via `InitSplitterManager` and persists/restores their internal splitter positions across sessions (`FormBrowse.cs:206,2295-2296`).
  - `LeftSplitContainer.Panel2Collapsed = !AppSettings.OutputHistoryPanelVisible.Value` — the reserved bottom sub-panel of the left column is used for an "Output history" panel toggle, with a compensating `SplitterDistance` nudge when the fixed panel state changes (`FormBrowse.cs:2320-2327`).
  - `WorkaroundToolbarLocationBug()` clears and re-adds toolstrips to `toolPanel.TopToolStripPanel` in reverse order to defeat a WinForms layout-engine ordering bug, with `#if DEBUG` assertions that all 3 toolbars stay on row 0 in the intended left-to-right order (`FormBrowse.InitMenusAndToolbars.cs`).
  - `MainSplitContainer.Visible = false` initially; becomes visible once a repository is loaded, replacing the Dashboard (see section 2).

#### StartToolStripMenuItem — "File/Start" menu (`CommandsDialogs/Menus/StartToolStripMenuItem.cs` + `.Designer.cs`)
- **Kind:** Embedded `ToolStripMenuItem` subclass (custom top-level menu, not a Form).
- **Menu contents, in order:** `initNewRepositoryToolStripMenuItem` ("&Create new repository...") → `openToolStripMenuItem` ("&Open...") → `tsmiFavouriteRepositories` ("&Favorite repositories", populated dynamically on `DropDownOpening` from `IRepositoryHistoryUIService`) → `tsmiRecentRepositories` ("&Recent repositories", populated dynamically; when non-empty appends a separator + `tsmiRecentRepositoriesClear` "Clear list") → sep → `cloneToolStripMenuItem` ("C&lone repository...") → sep → `exitToolStripMenuItem` ("E&xit", Ctrl+Q).
- **Behavioral notes:** Shares repository-history population logic (`IRepositoryHistoryUIService.PopulateFavouriteRepositoriesMenu` / `PopulateRecentRepositoriesMenu`) with `WorkingDirectoryToolStripSplitButton` (toolbar) so both stay in sync; `GitModuleChanged`/`RecentRepositoriesCleared` events bubble to `FormBrowse`.

#### ToolsToolStripMenuItem (`CommandsDialogs/Menus/ToolsToolStripMenuItem.cs`/`.Designer.cs`)
- **Menu contents, in order:** `gitBashToolStripMenuItem` ("Git &bash") → `gitGUIToolStripMenuItem` ("Git &GUI") → `kGitToolStripMenuItem` ("Git&K") → sep → `PuTTYToolStripMenuItem` ("&PuTTY": `startAuthenticationAgentToolStripMenuItem`, `generateOrImportKeyToolStripMenuItem`) → sep → `gitcommandLogToolStripMenuItem` ("Git &command log", F12) → sep → `settingsToolStripMenuItem` ("&Settings...").

#### HelpToolStripMenuItem (`CommandsDialogs/Menus/HelpToolStripMenuItem.cs`/`.Designer.cs`)
- **Menu contents, in order:** `userManualToolStripMenuItem` ("User &manual") → `changelogToolStripMenuItem` ("&Changelog") → sep → `translateToolStripMenuItem` ("&Translate") → sep → `donateToolStripMenuItem` ("&Donate") → `tsmiTelemetryEnabled` (checkable "&Yes, I allow telemetry") → `reportAnIssueToolStripMenuItem` ("&Report an issue") → `checkForUpdatesToolStripMenuItem` ("Check for &updates") → `aboutToolStripMenuItem` ("&About").

#### FormBrowseMenus (`CommandsDialogs/BrowseDialog/FormBrowseMenus.cs`)
- **Kind:** Non-visual helper class (not a Form/UserControl) owned by `FormBrowse`.
- **Role:** Dynamically injects a "&Navigate" and "&View" top-level menu into `mainMenuStrip`, sourced from `RevisionGrid.MenuCommands` (`_navigateMenuCommands`/`_viewMenuCommands`), and builds `_toolStripContextMenu` — a right-click context menu over the toolbar area that lists each toolbar (`ToolStripMain`, `ToolStripFilters`, `ToolStripScripts`) with a checkable "show/hide" item (`RefreshToolbarsMenuItemCheckedState`), exposed via `ShowToolStripContextMenu(Point)` and invoked from `toolPanel.TopToolStripPanel.MouseClick` on right-click (`FormBrowse.InitMenusAndToolbars.cs`).

#### WorkingDirectoryToolStripSplitButton (`CommandsDialogs/Menus/WorkingDirectoryToolStripSplitButton.cs`)
- **Kind:** Custom `ToolStripSplitButton` (no Designer file — built entirely in code).
- **Dropdown contents (rebuilt every time it opens, via `FillDropDown`):** search-filter textbox (`_txtFilter`, placeholder "Search repositories...") → separator → favourites submenu (`_tsmiCategorisedRepos`, only added if non-empty) → recent-repository entries (populated by `IRepositoryHistoryUIService.PopulateRecentRepositoriesMenu`) → separator → `_tsmiOpenLocalRepository` ("&Open...") → `_tsmiCloseRepo` ("Close...") → separator → `_tsmiRecentReposSettings` ("Co&nfigure this menu..." → opens `FormRecentReposSettings`).
- **Behavioral notes:** Left-click opens the dropdown; Ctrl+click on a recent-repo entry opens it in a new instance; right-click starts the "Open repository" dialog directly (`MouseUpHandler`). Button caption/width auto-sizes to the shortest recognizable "pinned" caption or the working-dir path (`RefreshContent`), with `AppSettings.RecentReposComboMinWidth` optionally forcing a fixed minimum width.

### 2. Dashboard — Start Page (shown when no repository is open)

#### Dashboard (`CommandsDialogs/BrowseDialog/DashboardControl/Dashboard.cs` + `.Designer.cs`)
- **Kind:** Embedded `UserControl` (`GitModuleControl` subclass) that is added as a child control of `FormBrowse` in place of `MainSplitContainer` when no repository is loaded (its `Visible` is toggled by `Parent != null` via `dashboard_ParentChanged`).
- **Default size:** `Size = new Size(686, 358)` design-time (auto-resizes via `AutoScroll = true` / `Dock = Fill` when hosted); `Margin = (2,1,2,1)`.
- **Root layout container:** `tableLayoutPanel1` (`TableLayoutPanel`, `Dock = Fill`, 4 columns × 1 row, `AutoSize = true` at runtime).
  - Column styles: 7.14% (spacer) | 213px absolute | 85.71% (fills remaining) | 7.14% (spacer).
  - Row style: single auto row.
- **Region-by-region breakdown:**
  1. Column 0 & 3: empty percentage-sized spacer columns (create left/right margins).
  2. Column 1 (213px fixed): **`pnlLeft`** (`Panel`, `Anchor = Top|Bottom|Left|Right`) — the left rail:
     - `pnlLogo` (`Panel`, `Dock = Top`, `Padding = (20,0,20,14)`, `Size = (213,68)`) containing `pbLogo` (`PictureBox`, `Image = GitExtensionsLogoWide`, `SizeMode = Zoom`).
     - `flpnlStart` (`FlowLayoutPanel`, `Dock = Fill`, `FlowDirection = TopDown`, `Padding = 20`, `WrapContents = false`) — populated at runtime with `LinkLabel`s: "Create new repository", "Open repository", "Clone repository", plus one "Clone {hoster} repository" link per registered `IRepositoryHostPlugin`.
     - `flpnlContribute` (`FlowLayoutPanel`, `Dock = Bottom`, `FlowDirection = TopDown`, `Padding = (20,20,20,30)`, sent to back) — contains `lblContribute` ("Contribute" heading, `Font` 14.25pt) plus dynamically-added links: "Develop", "Donate", "Translate", "Issues".
  3. Column 2 (85.71%, fills remaining width): **`userRepositoriesList`** (`UserRepositoriesList`, `Dock = Fill`, `HeaderHeight = 70`, `Size = (405,358)` design-time) — see next section.
- **Behavioral/layout notes:**
  - `RefreshContent()` selects `DashboardTheme.Dark` or `.Light` based on `Application.IsDarkModeEnabled`, sets `BackgroundImage` to a themed bitmap (`Images.DashboardBackgroundBlue`/`DashboardBackgroundGrey`), and colors every panel/link accordingly (`ApplyTheme`).
  - `InitDashboardLayout()` rebuilds the `flpnlStart`/`flpnlContribute` link lists on every refresh (clearing and re-adding `LinkLabel`s with icon + text), then computes `AutoScrollMinSize` from the summed heights of logo + start links + contribute links so the whole dashboard can vertically scroll if the window is short.
  - `DashboardTheme` (`DashboardControl/DashboardTheme.cs`) defines two static instances (`Light`/`Dark`) with distinct search/background/header/text colors and a themed background image; applied to `userRepositoriesList.MainBackColor/BranchNameColor/FavouriteColor/ForeColor/HeaderColor/HeaderBackColor/HoverColor/SearchBackColor`.
  - On `OnVisibleChanged`, focus is forced to `userRepositoriesList` so its search box gets keyboard focus immediately when the dashboard appears.

#### UserRepositoriesList (`CommandsDialogs/BrowseDialog/DashboardControl/UserRepositoriesList.cs` + `.Designer.cs`)
- **Kind:** Embedded `UserControl`, hosts the "Recent repositories" list on the dashboard.
- **Default size:** `Size = new Size(451, 283)` design-time.
- **Root layout container:** Plain `Controls.Add` stack (no outer TableLayoutPanel at the top level): `pnlHeader` (`Dock = Top`), `pnlBody` (`Dock = Fill`), `menuStripRecentMenu` (`Dock` default/top, `Visible = false` by default).
- **Region-by-region breakdown:**
  1. **`pnlHeader`** (`Panel`, `Dock = Top`, `MinimumSize = (450,0)`, `Padding = (20,0,20,11)`, `Size = (451,73)`) contains `tableLayoutPanel1` (`Dock = Bottom`, single column) with `lblRecentRepositories` ("Recent repositories", `Font` 18pt, `ForeColor = DimGray`, `Dock = Fill`).
  2. **`pnlBody`** (`Panel`, `Dock = Fill`, `Padding = (20,18,20,3)`, `Size = (451,210)`) contains `tableLayoutPanel2` (`Dock = Fill`, 1 column × 2 rows: row0 = 45px absolute for `textBoxSearch`, row1 = remainder for `listView1`):
     - `textBoxSearch` (`TextBox`, `Dock = Fill`) — live-filters the list as the user types (`TextBoxSearch_TextChanged`).
     - `listView1` (`GitUI.UserControls.NativeListView`, `View = Tile`, `TileSize = (350,50)`, `OwnerDraw = true`, `HeaderStyle = None`, `BorderStyle = None`, `Dock = Fill`) — the actual repository list, grouped by `ListViewGroup`s: design-time placeholders `lvgPinned` ("Pinned"), `lvgAllRecent` ("Recent"), `lvgOther` ("Other"); at runtime groups are rebuilt from repository `Category` values (`RefreshContent`/`ShowRecentRepositories`, `UserRepositoriesList.cs:~318-330`) — one group per user-defined category, plus a fixed `_lvgRecentRepositories` group ("Recent repositories") for uncategorized/favourite-less entries. Each list item shows path, branch ref, and category as owner-drawn sub-lines (`listView1_DrawItem`).
  3. **`menuStripRecentMenu`** (`MenuStrip`, hidden by default, `Location = (0,73)`) — houses `mnuTop` → `mnuConfigure` ("Recent repositories &settings").
- **Context menus:**
  - `contextMenuStripRepository` (per repository item): `tsmiOpenFolder` ("Show in folder") → sep → `tsmiCategories` ("Categories" submenu: `tsmiCategoryNone` "(none)", `tsmiCategoryAdd` "Add new...", plus one item per existing category added dynamically) → sep → `tsmiRemoveFromList` ("Remove project from the list") → `tsmiRemoveMissingReposFromList` ("Remove missing projects from the list").
  - `contextMenuStripCategory` (per group header, right-click on a category): `tsmiCategoryRename` ("Rename category") → `tsmiCategoryDelete` ("Delete category") → `tsmiCategoryClear` ("Clear all recent repositories").
- **Behavioral/layout notes:**
  - Uses .NET's collapsible `ListViewGroup`s (rendered natively even though the app doesn't have direct API access to `CollapsedState`) so users can collapse/expand a whole category (`UserRepositoriesList.cs:397-400` comment).
  - Double/one-click activation (`Activation = ItemActivation.OneClick`) opens the selected repository.
  - `HeaderHeight` property is bound to the Dashboard's logo panel height (`pnlLogo.Height`) so the header vertically aligns with the left rail's logo.

#### FormDashboardCategoryTitle (`CommandsDialogs/BrowseDialog/DashboardControl/FormDashboardCategoryTitle.cs` + `.Designer.cs`)
- **Kind:** Modal dialog (small popup) used to create/rename a dashboard repository category.
- **Default size:** `ClientSize = new Size(384, 60)`, `MinimumSize = new Size(400, 80)`, `AutoSizeMode = GrowAndShrink`, `FormBorderStyle = FixedDialog`, `MaximizeBox/MinimizeBox = false`, `StartPosition = CenterParent` — fixed-size, non-resizable dialog.
- **Root layout container:** Two docked children directly on the Form: `tableLayoutPanel1` (`Dock = Top`, 3 columns: label | textbox (100%) | empty) containing `lblCategoryName` ("Category name") and `txtCategoryName`; `flpnlControls` (`FlowLayoutPanel`, `Dock = Bottom`, `FlowDirection = RightToLeft`) containing `btnCancel` then `btnOk` (rendered right-to-left so OK appears rightmost).
- **Behavioral notes:** `AcceptButton = btnOk`, `CancelButton = btnCancel`; validates non-empty and non-duplicate category name against `_existingCategories` before accepting (`OkButton_Click`); when renaming, pre-fills and selects existing text and changes the title to "Rename category".

### 3. RepoObjectsTree — Left-Hand Branches/Tags/Remotes/Stashes/Submodules/Worktrees Tree

#### RepoObjectsTree (`LeftPanel/RepoObjectsTree.cs` + `.Designer.cs` + `.Command.cs` + `.ContextActions.cs` + `.SettingsContextMenu.cs`)
- **Kind:** Embedded `UserControl`, hosted in `FormBrowse.LeftSplitContainer.Panel1` with `Dock = Fill`.
- **Default size:** `Size = new Size(300, 350)` design-time (its host sets `MinimumSize = (190,0)` and stretches it to fill the left column).
- **Root layout container:** `repoTreePanel` — a `TableLayoutPanel`, `Dock = Fill`, 1 column × 3 rows (auto-sized rows, plus an unused 4th `RowStyle` of 20px absolute), containing in row order: `leftPanelToolStrip` → `branchSearchPanel` → `treeMain`.
- **Region-by-region breakdown (top → bottom):**
  1. **`leftPanelToolStrip`** (`ToolStripEx`, `GripStyle = Hidden`, `Size = (300,27)`, `BackColor = SystemColors.Control`) — row 0: `tsbCollapseAll` (collapse-all icon) → `tsbShowBranches` (checkable, `BranchLocalRoot` icon, toggles Branches subtree visibility) → `tsbShowRemotes` (checkable, `BranchRemoteRoot`) → `tsbShowWorktrees` (checkable, `WorkTree`) → `tsbShowTags` (checkable, `TagHorizontal`) → `tsbShowSubmodules` (checkable, `FolderSubmodule`) → `tsbShowStashes` (checkable, `Stash`).
  2. **`branchSearchPanel`** (`TableLayoutPanel`, `AutoSize = true`, `Dock = Fill`, `BackColor = SystemColors.Control`, 5 columns: empty | 100%-fill | empty | empty | empty, `Size = (300,26)`) — row 1: hosts `btnSearch` (flat button with `Preview` icon at column 2, `Location = (274,0)`, `Size = (26,26)`) which opens the branch/tag search UI (`OnBtnSearchClicked`).
  3. **`treeMain`** (`GitUI.UserControls.NativeTreeView`, `Dock = Fill`, `BorderStyle = None`, `FullRowSelect = true`, `ShowNodeToolTips = true`, `PathSeparator = "/"`, `ContextMenuStrip = menuMain`) — row 2, fills remaining vertical space; this is the actual hierarchical tree view.
- **Left panel (tree) structure:** Root nodes are created by `CreateBranches()/CreateRemotes()/CreateWorktrees()/CreateTags()/CreateSubmodules()/CreateStashes()` (`RepoObjectsTree.cs:387-456`) and attached via `AddTree()`, each becoming its own `Tree`-derived class with its own top-level `TreeNode`:
  - **Branches** (`LocalBranchTree`, root icon `BranchLocalRoot`) — local branches, grouped hierarchically by `/` path segments (`BranchPathNode` folder nodes) with leaf `LocalBranchNode`s; supports ahead/behind badges via `IAheadBehindDataProvider`.
  - **Remotes** (`RemoteBranchTree`, root icon `BranchRemoteRoot`) — one `RemoteRepoNode`/`RemoteRepoFolderNode` per configured remote, each containing its remote-tracking `RemoteBranchNode`s (also grouped by `/` via `BranchPathNode`).
  - **Worktrees** (`WorktreeTree`, root icon `WorkTree`) — one `WorktreeNode` per git worktree (icon `WorkTree`; current worktree marked distinctly).
  - **Tags** (`TagTree`, root icon `TagHorizontal`) — `TagNode` leaves (annotated vs lightweight tag icon distinction via `TreeViewNode.ImageKey` set at runtime, `TagNode.cs:57`).
  - **Submodules** (`SubmoduleTree`, root icon `FolderSubmodule`) — `SubmoduleFolderNode`/`SubmoduleNode` hierarchy; icon reflects submodule status detail (`GetSubmoduleItemImage(Info?.Detailed)`, `SubmoduleNode.cs:138`).
  - **Stashes** (`StashTree`, root icon `Stash`) — `StashNode` leaves with an icon variant set at runtime (`StashNode.cs:97`).
  - Root ordering is persisted per-tree via `AppSettings.RepoObjectsTree{Branches,Remotes,Worktrees,Tags,Submodules,Stashes}Index` and can be reordered by the user (`RepoObjectsTree.SettingsContextMenu.cs: GetTreeToPositionIndex/SaveTreeToPositionIndex/ReorderTreeNode`); default order is Branches, Remotes, Worktrees, Tags, Submodules, Stashes.
  - Common base classes: `NodeBase` → `Node` (single node) / `Tree` (root container, itself a `NodeBase`); `BaseBranchLeafNode`, `BaseRevisionNode`, `BaseRefTree`, `BaseRevisionTree` provide shared behavior for ref-like vs revision-like nodes; `Nodes` (`LeftPanel/Nodes.cs`) is the child-node collection type that diffs/recycles `TreeNode`s (`FillTreeViewNode`) instead of rebuilding the whole `TreeView` on refresh.
- **Context menu (`menuMain`, a single shared `ContextMenuStrip` whose item visibility is toggled per selected node type via `contextMenu_Opening`)**, full flat item list in designer order: `copyContextMenuItem` (Copy to clipboard) → `filterForSelectedRefsMenuItem` (&Filter for selected) → sep → **Remotes root actions:** `mnuBtnManageRemotesFromRootNode`, `mnuBtnFetchAllRemotes`, `mnuBtnPruneAllRemotes` → sep → **Per-remote actions:** `mnubtnManageRemotes`, `mnubtnEnableRemote`, `mnubtnEnableRemoteAndFetch`, `mnubtnDisableRemote`, `mnubtnFetchAllBranchesFromARemote`, `mnuBtnPruneAllBranchesFromARemote`, `mnuBtnOpenRemoteUrlInBrowser` → sep → **Submodule actions:** `mnubtnOpenSubmodule`, `mnubtnOpenGESubmodule`, `mnubtnManageSubmodules`, `mnubtnUpdateSubmodule`, `mnubtnSynchronizeSubmodules`, `mnubtnResetSubmodule`, `mnubtnStashSubmodule`, `mnubtnCommitSubmodule` → sep → **Remote-branch actions:** `mnubtnRemoteBranchFetchAndCheckout`, `mnubtnPullFromRemoteBranch`, `mnubtnFetchRebase`, `mnubtnFetchCreateBranch`, `mnubtnFetchOneBranch` → sep → **Branch root actions:** `mnubtnCreateBranch`, `mnubtnDeleteAllBranches` → sep → **Stash root/actions:** `mnubtnStashAllFromRootNode`, `mnubtnStashStagedFromRootNode`, `mnubtnManageStashFromRootNode` → sep → `mnubtnOpenStash`, `mnubtnApplyStash`, `mnubtnPopStash`, `mnubtnDropStash` → sep → **Worktree root/actions:** `mnubtnCreateWorktreeFromRootNode`, `mnubtnPruneWorktreesFromRootNode`, `mnubtnManageWorktreesFromRootNode` → sep → `mnubtnOpenWorktree`, `mnubtnDeleteWorktree` → sep → `mnubtnCopyWorktreePath`, `mnubtnShowWorktreeInFolder` → sep → **Generic tree ops:** `mnubtnCollapse`, `mnubtnExpand` → sep → `mnubtnMoveUp`, `mnubtnMoveDown` (reorder root categories) → sep → `runScriptToolStripMenuItem`.
  - Per-node-type menu-item **generators** (`LeftPanel/ContextMenu/`) build a smaller, ref-specific menu for leaf ref nodes (local/remote branches, tags) using a shared `MenuItemKey` enum (`GitRefCheckout`, `GitRefMerge`, `GitRefRebase`, `GitRefCreateBranch`, `GitRefReset`, `GitRefActionsSeparator`, `Rename`, `Delete`): `LocalBranchMenuItems<TNode>` (adds create-branch/rename for the current branch, delete tooltip about merge requirement), `RemoteBranchMenuItems<TNode>`, `TagMenuItems<TNode>`, orchestrated by `MenuItemsGenerator<TNode>` / `IMenuItemsGenerator<TNode>` / `IMenuItemFactory`; also `GitRefsSortByContextMenuItem` / `GitRefsSortOrderContextMenuItem` for sort options.
- **Key named controls and roles:**
  - `treeMain` (`NativeTreeView`) — the tree view widget.
  - `leftPanelToolStrip` — visibility-toggle toolbar for each subtree category plus "collapse all".
  - `branchSearchPanel` / `btnSearch` — inline search entry point.
  - `_branchesTree`, `_remotesTree`, `_tagTree`, `_stashTree`, `_submoduleTree`, `_worktreeTree` — the six `Tree` root-controller instances.
  - `_rootNodes` (`List<Tree>`) — tracks currently-attached root trees for ordering/selection aggregation.
- **Behavioral/layout notes:**
  - `AddTree()`/`RemoveTree()` manipulate `treeMain.Nodes` directly (clear + re-add sorted by position index) since `TreeNodeCollection` cannot be sorted in place (`RepoObjectsTree.cs:459-483`).
  - Root category order is persisted/restored through `AppSettings` indices and can be changed live via `mnubtnMoveUp`/`mnubtnMoveDown` or drag (see `RepoObjectsTree.SettingsContextMenu.cs`).
  - Search results get a distinct highlight (`SystemColors.Info` background / `InfoText` foreground) via `AddTreeNodeToSearchResult`.
  - Node `Equals`-based diffing (`Nodes.FillTreeViewNode`) allows partial tree refreshes without collapsing/losing selection or expand-state on unrelated nodes.

### 4. FullBleedTabControl / SearchControl / SearchWindow

#### FullBleedTabControl (`CommandsDialogs/FullBleedTabControl.cs`)
- **Kind:** Code-only `TabControl` subclass (no Designer/.resx) used as `CommitInfoTabControl`'s type.
- **Behavioral notes:** Overrides `WndProc` to intercept `TCM_ADJUSTRECT` (`0x1300+40`) and expand the reported client rectangle by (-3,-1,+3,+3) px so tab content bleeds fully to the control's edges, eliminating the default inset border WinForms normally reserves for tab pages.

#### SearchControl<T> (`CommandsDialogs/SearchControl.cs` + `.Designer.cs`)
- **Kind:** Embedded generic `UserControl` — an inline incremental-search box with a results dropdown list, used by things like the branch/tag quick-search from `RepoObjectsTree`'s `btnSearch`.
- **Default size:** `Size = new Size(64, 23)` design-time, `MinimumSize = (64,23)`, `AutoSize = true`/`GrowAndShrink` (grows to fit results), `BackColor = Transparent`.
- **Root layout container:** `tableLayoutPanel1` (`Dock = Fill`, 1 column × 2 rows): row 0 = `txtSearchBox` (`UserControls.TextBoxEx`, `Dock = Fill`) for typed input; row 1 = `listBoxSearchResult` (`ListBox`, `Anchor = Top|Left`, `BorderStyle = FixedSingle`) showing live-filtered matches, opened via double-click (`listBoxSearchResult_DoubleClick`).
- **Behavioral notes:** Uses a background loader (`_backgroundLoader`, cancelled on `Dispose`) to populate results asynchronously as the user types (`txtSearchBox_TextChange`, `KeyDown`/`KeyUp` for navigation).

#### SearchWindow<T> (`CommandsDialogs/SearchWindow.cs` + `.Designer.cs`)
- **Kind:** Borderless popup `Form` (a floating "autocomplete"-style overlay), hosts a `SearchControl<T>`-style search UI.
- **Default size:** `ClientSize = new Size(325, 213)`, `AutoSize = true`/`GrowAndShrink`, `FormBorderStyle = None`, `ControlBox/ShowIcon/ShowInTaskbar = false`, `SizeGripStyle = Hide`, `StartPosition = CenterParent`.
- **Root layout container:** `tableLayoutPanel1` (1 column × 2 rows) containing `lblEnterFileName` ("Enter File Name" header, `BorderStyle = FixedSingle`, `Anchor = Top|Left|Right`).
- **Behavioral/visual notes:** `BackColor = Color.Lime` and `TransparencyKey = Color.Lime` are both set, making the lime-colored background fully transparent at runtime — a classic WinForms trick to render a borderless, arbitrarily-shaped popup window.

### 5. Shared Toolbar / Combo UserControls

#### BranchSelector (`UserControls/BranchSelector.cs` + `.Designer.cs`)
- **Kind:** Embedded `UserControl` — a local/remote branch radio-button + combo-box picker (used in dialogs like checkout/merge, not the main toolbar).
- **Default size:** `Size = new Size(325, 54)`, `AutoSize = true`/`GrowAndShrink`.
- **Root layout container:** `tableLayoutPanel1` (`Dock = Fill`, 3 columns × 2 rows, `AutoSize`).
- **Region-by-region breakdown:** Row 0: `LocalBranch` (`RadioButton`, checked by default) at col 0, `Remotebranch` (`RadioButton`) at col 1. Row 1: `label1` ("Select branch") at col 0, `Branches` (`ComboBox`, `AutoCompleteMode = SuggestAppend`, `Anchor = Left|Right`) at col 1, `lbChanges` (status label, `ForeColor = GrayText`) at col 2.
- **Key named controls:** `LocalBranch`/`Remotebranch` — mode radio buttons (`LocalBranch_CheckedChanged`/`Remotebranch_CheckedChanged` swap the combo's data source between local and remote branches); `Branches` — the branch-name combo; `lbChanges` — displays ahead/behind or diff-count text.

#### BranchComboBox (`UserControls/BranchComboBox.cs` + `.Designer.cs`)
- **Kind:** Embedded `UserControl` — simple branch combo + "select multiple branches" button (used e.g. in filter/log dialogs).
- **Default size:** `Size = new Size(331, 26)`, `Margin = 0`.
- **Layout:** No outer panel — two controls added directly with `Anchor`-based sizing: `branches` (`ComboBox`, `AutoCompleteMode = Suggest`, `Anchor = Top|Bottom|Left|Right`, `Size = (304,23)`) and `selectMultipleBranchesButton` (`Button`, `Image = SelectBranch`, `Anchor = Top|Bottom|Right`, `Size = (23,23)`) docked to the right edge of the combo.

#### RemotesComboboxControl (`UserControls/RemotesComboboxControl.cs` + `.Designer.cs`)
- **Kind:** Embedded `UserControl` — remote-name combo + "select multiple remotes" button.
- **Default size:** `Size = new Size(181, 25)`.
- **Root layout container:** `tableLayoutPanel1` (`Dock = Fill`, 2 columns: 100%-fill | auto-width) containing `comboBoxRemotes` (col 0, `Anchor = Top|Left|Right`) and `buttonSelectMultipleRemotes` (col 1, `Image = SelectBranch`, `Size = (23,25)`).

#### FilterToolBar (`UserControls/FilterToolBar.cs` + `.Designer.cs`)
- **Kind:** Embedded `ToolStripEx` subclass (`internal partial class FilterToolBar`) — the "Filters" row hosted in `FormBrowse.toolPanel.TopToolStripPanel` as `ToolStripFilters`.
- **Default size:** `Size = new Size(339, 25)` design-time, `LayoutStyle = HorizontalStackWithOverflow`, `Dock = None`, `GripEnabled = false`.
- **Toolbar contents, in order:** `tsbtnAdvancedFilter` (`ToolStripSplitButton`, `FunnelPencil` icon; dropdown: `tsmiResetPathFilters` "Reset &path filter" → `tsmiResetAllFilters` "&Reset revision filters" → sep → `tsmiAdvancedFilter` "&Advanced filter") → `tsbShowReflog` (Book icon toggle) → `tssbtnShowBranches` (`ToolStripSplitButton`, `BranchLocal` icon; dropdown: `tsmiShowBranchesAll` "&All branches", `tsmiShowBranchesCurrent` "&Current branch only", `tsmiShowBranchesFiltered` "&Filtered branches") → `toolStripLabel1` ("&Branches:") → `tscboBranchFilter` (`ToolStripComboBox`, `DropDownWidth = 300`) → `tsddbtnBranchFilter` (`ToolStripDropDownButton`, `EditFilter` icon; dropdown: `tsmiBranchLocal` "&Local" (checked), `tsmiBranchRemote` "&Remote", `tsmiBranchTag` "&Tag") → sep (`toolStripSeparator19`) → `tslblRevisionFilter` ("&Filter:") → `tstxtRevisionFilter` (`ToolStripComboBox`, free-text revision filter) → `tsddbtnRevisionFilter` (`ToolStripDropDownButton`, `EditFilter` icon; dropdown: `tsmiCommitFilter` "Commit &message" (checked by default), `tsmiCommitterFilter` "&Committer", `tsmiAuthorFilter` "&Author", `tsmiDiffContainsFilter` "&Diff contains (SLOW)") → `tsmiShowOnlyFirstParent` (`ShowOnlyFirstParent` icon toggle).
- **Behavioral notes:** Bound to the current `IGitModule`/`RevisionGridControl` via `Bind()` (called from `FormBrowse` constructor), so branch/revision filters directly drive `RevisionGrid.CurrentFilter`.

#### MenuStripEx (`UserControls/MenuStripEx.cs`)
- **Kind:** Code-only `MenuStrip` subclass (no Designer file) — the type of `FormBrowse.mainMenuStrip`.
- **Behavioral notes:** Adds a `ClickThrough` property (`Category("Behavior")`, default `false`); when enabled, intercepts `WM_MOUSEACTIVATE` in `WndProc` to convert `MA_ACTIVATEANDEAT` into `MA_ACTIVATE`, letting the very first click on the menu both activate the (inactive) window **and** register as a real click, instead of being "eaten" by window activation.

#### ToolStripEx (`UserControls/ToolStripEx.cs`)
- **Kind:** Code-only `ToolStrip` subclass (no Designer file) — base type for `ToolStripMain`, `ToolStripScripts`, `FilterToolBar`, `leftPanelToolStrip`.
- **Behavioral notes:** Same `ClickThrough` window-activation fix as `MenuStripEx`. Also exposes `DrawBorder` (default `true`) and `GripEnabled` (reflection-accesses the private `Grip` button to enable/disable the drag-grip handle). Suspends/resumes control redraw (`WM_SETREDRAW`) around split-button dropdown open/close to reduce flicker (`SplitButton_DropDownOpening/Closed`).

#### ToolStripPushButton (`CommandsDialogs/ToolStripPushButton.cs`)
- **Kind:** Code-only `ToolStripButton` subclass (no Designer file) — the type of `FormBrowse.toolStripButtonPush` on the main toolbar.
- **Behavioral notes:** `DisplayAheadBehindInformation()` switches between icon-only (`ResetToDefaultState`, `Images.Push`) and icon+text ahead/behind-count display (`Images.Push` vs `Images.Unstage` depending on whether there are commits to integrate), with tooltip text summarizing ahead/behind counts (`_aheadCommitsToPush` / `_behindCommitsTointegrateOrForcePush` translation strings); `ResetBeforeUpdate()` freezes width/text during a data refresh to avoid toolbar reflow/flicker.

### 6. Supporting Dialogs Referenced from the Main Shell

#### FormOpenDirectory (`CommandsDialogs/BrowseDialog/FormOpenDirectory.cs` + `.Designer.cs`)
- **Kind:** Modal dialog — "Open local repository" folder picker, invoked from Start-menu "Open...", the toolbar working-dir button, and the Dashboard's "Open repository" link.
- **Default size:** `ClientSize = new Size(615, 81)`, `AutoSizeMode = GrowAndShrink`, `MaximizeBox/MinimizeBox = false`, `SizeGripStyle = Show`, `StartPosition = CenterParent`.
- **Layout:** No container panel — controls placed by absolute `Location`/`Anchor`: `label1` ("&Directory:") at top-left; `_NO_TRANSLATE_Directory` (`ComboBox`, `AutoCompleteSource = FileSystemDirectories`, `Anchor = Top|Left|Right`) spanning most of the width; `folderGoUpButton` (`NavigateUp` icon) and `folderBrowserButton` ("&Browse...") anchored top-right on row 1; `Load` button ("Open", `RepoOpen` icon) anchored top-right on row 2, set as `AcceptButton`.

#### FormGitCommandLog (`CommandsDialogs/BrowseDialog/FormGitCommandLog.cs` + `.Designer.cs`)
- **Kind:** Non-modal utility window — "Git command log" (Tools menu / F12), shows executed git commands and cached command output.
- **Default size:** `ClientSize = new Size(659, 470)`.
- **Root layout container:** `TabControl` (`FullBleedTabControl`, `Anchor = all sides`, `Size = (659,442)`) with two tabs: "Command log" and "Command cache".
- **Region-by-region breakdown:** Each tab hosts a vertical `SplitContainer` (`Orientation = Horizontal`): "Command log" tab → `splitContainer2` (`FixedPanel = Panel2`, `SplitterDistance = 264`) with `LogItems` (`ListBox`, `ContextMenuStrip = contextMenu`) on top and `LogOutput` (`RichTextBox`) below; "Command cache" tab → `splitContainer1` (`SplitterDistance = 183`) with `CommandCacheItems` (`ListBox`) on top and `commandCacheOutput` (`RichTextBox`) below. Below the tab control, anchored bottom-left: `chkAlwaysOnTop`, `chkWordWrap` (checked by default), `chkCaptureCallStacks` checkboxes.
- **Context menus:** `contextMenu` (log tab): `mnuSaveToFile` (Ctrl+S) → `mnuCopyCommandLine` (Ctrl+C) → `mnuClear` (Ctrl+L). `cmsCache` (cache tab): `tsmiClearCache` (Ctrl+L).

#### GitStatusMonitorState (`CommandsDialogs/BrowseDialog/GitStatusMonitorState.cs`)
- **Kind:** Non-visual `enum` (not a Form/UserControl) describing the working-directory status monitor's lifecycle: `Stopped` (0), `Running`, `Inactive` (timer running, no new commands issued), `Paused` (timer and file-watching both suspended). Drives the main toolbar's `RefreshButton`/`toolStripButtonCommit` badge behavior indirectly via `_gitStatusMonitor` in `FormBrowse`.

#### FormBrowseUtil (`CommandsDialogs/BrowseDialog/FormBrowseUtil.cs`)
- **Kind:** Non-visual static helper class. Provides `FileOrParentDirectoryExists`, `IsFileOrDirectory`, `ShowFileOrParentFolderInFileExplorer`, `ShowFileOrFolderInFileExplorer` — used by the Repository menu's "File Explorer" actions and file-tree/diff context menus to reveal paths in the OS file explorer.

### Gaps / Files Not Present
- `FormBrowseDiagnosticsReporter.cs` (mentioned in scope) does not exist as a separate file in this checkout; `FormBrowseDiagnosticsReporter` is referenced/constructed inline in `FormBrowse.cs` (`_formBrowseDiagnosticsReporter = new FormBrowseDiagnosticsReporter(this);`) but its own source file was not found under `CommandsDialogs/` — likely defined elsewhere or removed/renamed in this version; skipped per instructions.
- `CopyPathsToolStripMenuItem` was inspected only briefly (confirmed dropdown: "Copy relative path(s) - POSIX/native", "Copy full path(s) - native/WSL/Cygwin") — it is used inside the left-panel tree's `copyContextMenuItem`/file-status context menus rather than the main menu bar itself, so full detail was not required for this batch.
- Individual per-node classes (`BasePathNode`, `SubmoduleFolderNode`, `RemoteRepoFolderNode`, `RemoteRepoNode`, interfaces under `LeftPanel/Interfaces/`) were reviewed structurally via grep but not exhaustively quoted; their role is fully captured at the "tree hierarchy" level above (folder-grouping nodes vs. leaf ref/revision nodes).


---

## Part 2: Revision Graph/Grid, Commit Info Panel, File Status List

### RevisionGridControl (`GitUI/UserControls/RevisionGrid/RevisionGridControl.cs` + `.Designer.cs` + `.resx`)

- **Kind:** DataGridView-based commit list with a custom-drawn graph column (composite `UserControl`).
- **Default size / Dock / Anchor:** `RevisionGridControl.Designer.cs:619-624` — control default `Size = new Size(682, 235)`, `AutoScaleMode = AutoScaleMode.Inherit`; single child `_gridView` fills the control (`_gridView.Dock = DockStyle.Fill`, `Location = (0,0)`, `Size = (682, 235)`).
- **Layout structure:** The whole control is just one `RevisionDataGridView` (`_gridView`, a `DataGridView` subclass) docked to fill; there is no separate toolbar/filter bar embedded in this control itself (filtering is a separate `FormRevisionFilter` dialog / `RevisionFilter` bound externally, and the branch/tag search UI lives in `FormQuickGitRefSelector`/`FormQuickItemSelector`). Grid chrome is stripped down for a flat, borderless look:
  - `AllowUserToAddRows/DeleteRows = false`, `BorderStyle = None`, `CellBorderStyle = None`, `ColumnHeadersVisible = false`, `RowHeadersVisible = false`, `SelectionMode = FullRowSelect`, `VirtualMode = true`, `StandardTab = true`, `ReadOnly = true`.
  - `BackgroundColor = SystemColors.Window`, `GridColor = SystemColors.Window` (so no visible gridlines).
  - Row template: `RowTemplate.DefaultCellStyle.SelectionBackColor = SystemColors.Highlight`, `SelectionForeColor = SystemColors.HighlightText`, `Resizable = False`.
  - Default cell style: `Alignment = MiddleLeft`, `BackColor = SystemColors.Window`, `SelectionBackColor = SystemColors.GradientActiveCaption` (used for inactive-focus highlight), `WrapMode = False`.
- **Columns (added in order in `RevisionGridControl.cs:341-350`, via `_gridView.AddColumn(...)`):**
  1. **Graph** (`RevisionGraphColumnProvider`) — no header text (blank), `AutoSizeMode = None`, `Resizable = False`, `MinimumWidth = GraphRenderer.LaneWidth` (16px scaled); width is recalculated dynamically to fit the max number of concurrently visible lanes (`CalculateGraphColumnWidth`, `RevisionGraphColumnProvider.cs:246-252`). Renders the custom commit graph (lanes, nodes, curves) drawn to an off-screen bitmap cache (`GraphCache`/`GraphRenderer`) and blitted per row.
  2. **Message** (`MessageColumnProvider`) — header "Message", `AutoSizeMode = Fill` (the one column that stretches to consume remaining width), initial `Width = 500` scaled, `MinimumWidth = 25`. Renders: super-project refs, branch/tag/remote "pill" labels (rounded-rect capsules with notch/point shapes for nesting a local branch with its tracked remote), stash label, then the commit subject (and optionally body) text, plus a small multiline indicator (3 dots) when the message has multiple lines.
  3. **Notes** (`NotesColumnProvider`) — header "Notes", `AutoSizeMode = None`, `Width = 50`, `MinimumWidth = 25`; shows first line of `git notes` text, visible only if `AppSettings.ShowGitNotesColumn`.
  4. **Avatar** (`AvatarColumnProvider`) — header "Avatar", `AutoSizeMode = None`, `Resizable = False`, `Width = 32` (kept square, `Column.Width = e.CellBounds.Height` at paint time); renders a rounded-corner gravatar/avatar bitmap per author (async-loaded via `IAvatarProvider`, cached, placeholder `Images.User80` while loading). Visible only if `AppSettings.ShowAuthorAvatarColumn`.
  5. **Author Name** (`AuthorNameColumnProvider`) — header "Author Name", `AutoSizeMode = None`, `Width = 130`, `MinimumWidth = 25`; text is bold when the author matches an active author-highlight filter (`AuthorRevisionHighlighting`). Visible only if `AppSettings.ShowAuthorNameColumn`.
  6. **Date** (`DateColumnProvider`) — header "Date", `AutoSizeMode = None`, initial width = 130 scaled (relative-date mode) or measured `"G"`-format width, `MinimumWidth = 25`; shows either author date or commit date (setting-controlled), absolute or "x minutes ago" relative format. Visible only if `AppSettings.ShowDateColumn`.
  7. **Commit ID** (`CommitIdColumnProvider`) — header "Commit ID", `AutoSizeMode = None`, `Resizable = True`, `Width = 60`, `MinimumWidth = 32`, capped at the full SHA-1 width; renders the short hash in a monospace font, dynamically truncated/expanded to fit the resized column width. Visible only if `AppSettings.ShowObjectIdColumn`.
  8. **Build Status** (`BuildStatusColumnProvider`) — header "Build Status", width 150 (text mode) or 16 (icon-only mode); shows a Unicode build-status glyph (`revision.BuildStatus.StatusSymbol`) and/or description text colored by status (green=Success, red=Failure, blue=InProgress, orange=Unstable, gray=Stopped/Unknown), with contrast adapted when the row is selected. Visible only when a CI/build-server integration is configured and enabled.
- **Row/cell rendering notes:**
  - Row height is computed once from font metrics: `_rowHeight = MeasureString("By", normalFont).Height + 9 (scaled)` (`RevisionDataGridView.cs:872-878`).
  - Graph lanes: `GraphRenderer.LaneWidth = 16px` (DPI-scaled); each lane gets a color from `RevisionGraphLaneColor.PresetGraphBrushes`, a themed palette of ≥4 distinct `AppColor.GraphBranch*` colors (falls back to Cyan/Magenta/Yellow/Lime if fewer than 4 configured); "non-relative" branch segments (not connected to the current selection) use `AppColor.GraphNonRelativeBranch`. Selected/current revision node is outlined with a `SystemColors.WindowText` pen (`GraphRenderer.cs:122-124`).
  - Ref/tag/branch "pills" (`MessageColumnProvider` + `RevisionGridRefRenderer`): rounded-rect capsules (5px corner radius, scaled) colored by ref type via `RevisionGridRefRenderer.GetHeadColor`: `AppColor.Tag` (annotated/lightweight tags), `AppColor.Branch` (local branches), `AppColor.RemoteBranch` (remote branches), `AppColor.OtherTag` (stash and everything else). Text color is either the head color itself (filled pill) or darkened 25% toward black (outline-only pill), depending on `AppSettings.FillRefLabels`. Local branches tracking a remote are drawn as two visually-merged capsules with matching notch/point shapes (`NotchLeft`/`NotchRight`/`PointLeft`/`PointRight`) so they look nestled together; ahead/behind counts render as a similar nestled "virtual" ref. A dashed border variant is used for "virtual"/derived labels. Hovered labels get a 1px highlight frame.
  - Selected row uses `SystemColors.Highlight`/`HighlightText`; unfocused-but-selected uses `SystemColors.GradientActiveCaption`.
  - Multiline commit messages show a 3-dot "multiline indicator" glyph at the right edge of the message cell (`MultilineIndicator.cs`) which reserves space and is excluded from the ref/text drawing bounds.
- **Context menu (`mainContextMenu`, items in declared order, `RevisionGridControl.Designer.cs:130-160`):**
  1. Mark revision as bad
  2. Mark revision as good
  3. Skip revision (bisect)
  4. Stop bisect
  5. *(separator)*
  6. Copy to clipboard (`CopyContextMenuItem`, a dynamic submenu with copy-hash/copy-message/etc. entries)
  7. *(separator)*
  8. Apply stash / Pop stash / Drop stash…
  9. *(separator)*
  10. Checkout branch… / Push branch… / Merge into current branch… / Rebase current branch on ▸ (Selected commit / Selected commit interactively… / *(sep)* / Selected commit with advanced options…) / Reset current branch to here…
  11. *(separator)*
  12. Reset changes / Commit / Create new branch here (x)… / Reset another branch to here… / Rename branch… / Delete branch…
  13. *(separator)*
  14. Create new tag here… / Delete tag…
  15. *(separator)*
  16. Checkout this commit… / Revert this commit… / Cherry pick this commit… / Archive this commit…
  17. Advanced ▸ (Edit commit / Reword commit / Create a fixup commit… / Create a squash commit… / Create an amend commit… / *(sep)* / Get help on how to use these features)
  18. *(separator)*
  19. Compare ▸ (Open selected commits with difftool / *(sep)* / Compare to branch… / Compare with current branch / Select as BASE to compare / Compare to BASE / Compare to working directory / Compare selected commits)
  20. *(separator)*
  21. Navigate ▸ / Select in left panel / View ▸ / Run script ▸ / View build report in a browser / View pull request in a browser / Other actions ▸
- **Grouping / tree mode:** Not applicable (flat commit list; grouping concept does not apply to the revision grid).
- **Key named controls:** `_gridView` (the `RevisionDataGridView`), `mainContextMenu` (context menu strip), plus one `ToolStripMenuItem`/`ToolStripSeparator` field per menu entry listed above (e.g. `markRevisionAsBadToolStripMenuItem`, `checkoutBranchToolStripMenuItem`, `rebaseOnToolStripMenuItem`, `compareToolStripMenuItem`, `tsmiOtherActions`, etc.).

---

### RevisionDataGridView (`GitUI/UserControls/RevisionGrid/RevisionDataGridView.cs` + `.BackgroundUpdater.cs`)

- **Kind:** `DataGridView` subclass (no dedicated Designer file; constructed entirely by `RevisionGridControl`'s Designer as `_gridView`).
- **Layout structure:** `VirtualMode = true` — rows are not bound to a `DataTable`; cell values/painting are supplied on demand from the in-memory `RevisionGraph`/`RevisionGraphRow` model via the registered `ColumnProvider`s (`AddColumn`). A `BackgroundUpdater` (partial class) asynchronously builds/updates the visible-row graph cache off the UI thread and marshals results back for repaint.
- **Row/cell rendering notes:** Row height set once via `UpdateRowHeight()` (font-metric based, see above). Provides `VisibleRowRange` tracking so only on-screen rows are graph-rendered/cached (`RenderGraphToCacheAsync`).

---

### RevisionGridRefRenderer / RefLabelShape / RevisionGraphLaneColor (supporting rendering classes)

- **Kind:** Static drawing helpers used by `MessageColumnProvider` and `RevisionGraphColumnProvider` (no visual "control" of their own).
- **Rendering notes:**
  - `RevisionGridRefRenderer.cs`: draws rounded-rect / notched / pointed capsule shapes (`RefLabelCornerRadius = 5px` scaled) for branch/tag/remote labels, with a dashed-border option and a highlight-frame option; `GetHeadColor(IGitRef)` maps ref kind → `AppColor.Tag` / `AppColor.Branch` / `AppColor.RemoteBranch` / `AppColor.OtherTag`.
  - `RevisionGraphLaneColor.cs`: builds the palette of lane brushes from theme colors named `AppColor.GraphBranch1..N` (minimum 4, else hard fallback to Cyan/Magenta/Yellow/Lime), plus a `NonRelativeBrush` for lanes unrelated to the current selection (`AppColor.GraphNonRelativeBranch`).
  - `GraphRenderer.LaneWidth = DpiUtil.Scale(16)` — fixed per-lane pixel width used both for column-width computation and for drawing lane node/segment geometry (`Rendering/GraphRenderer.cs`, `Rendering/SegmentRenderer.cs`).

---

### CommitInfo (`GitUI/CommitInfo/CommitInfo.cs` + `.Designer.cs` + `.resx`)

- **Kind:** Panel-style `GitModuleControl` (not tabbed — a single vertically-stacked panel).
- **Default size / Dock / Anchor:** `CommitInfo.Designer.cs:220-226` — control default `Size = new Size(472, 262)`, `AutoScroll = true`, `BackColor = SystemColors.Window`. Not tabbed: there is exactly one `TableLayoutPanel` (`tableLayout`, 1 column × 3 rows, `GrowStyle = FixedSize`) stacking, top to bottom:
  1. **`commitInfoHeader`** (a `CommitInfoHeader` sub-control, row 0) — `AutoSize = true`, `Margin = (8,8,16,8)`, default `Size = (260, 96)`.
  2. **`pnlCommitMessage`** (`Panel`, row 1) containing `rtbxCommitMessage` (a read-only, borderless `RichTextBox`) — `Anchor = Top|Bottom|Left|Right`, `BackColor` set to a darker-shaded window color at runtime (`SystemColors.Window.MakeDarkerBy(0.04)`), font = `AppSettings.CommitFont`.
  3. **`RevisionInfo`** (row 2, a second read-only borderless `RichTextBox`, `Anchor = Top|Bottom|Left|Right`) — shows tags/branches/links/derived-tag info.
  `tableLayout.Visible` is toggled off entirely when there is no revision selected.
- **Toolbar contents:** None (no toolbar); a shared `commitInfoContextMenuStrip` is attached to both rich text boxes and to the control itself.
- **Row/cell rendering notes:** Both rich text boxes render HTML-like markup via `SetXHTMLText` (an internal rich-text HTML-subset renderer) so that hyperlinks (mailto:, commit/branch/tag links) are clickable (`LinkClicked` handler routes through `ILinkFactory.ExecuteLink`). `rtbxCommitMessage` and `RevisionInfo` heights are recomputed reactively from `ContentsResized` events (throttled 100 ms) to auto-fit content since `AutoScroll` handles overflow.
- **Context menu items (`commitInfoContextMenuStrip`, in order, `CommitInfo.Designer.cs:104-115`):**
  1. Copy link
  2. Copy commit info
  3. *(separator)*
  4. Show local branches containing this commit
  5. Show remote branches containing this commit
  6. Show remote branches only when no local branch contains this commit
  7. Show tags containing this commit
  8. Show messages of annotated tags
  9. Show the most recent tag this commit derives from
  10. *(separator)*
  11. Add notes
- **GPG signature indicator:** **Not present.** Neither `CommitDataHeaderRenderer` (header block) nor `CommitInfo.cs`'s `UpdateRevisionInfo`/`RefsFormatter` construct any GPG/signature-verification UI; there is no signature icon or "Verified"/"Unsigned" badge in this control.
- **Key named controls:** `tableLayout`, `commitInfoHeader` (`CommitInfoHeader`), `pnlCommitMessage`, `rtbxCommitMessage`, `RevisionInfo`, `commitInfoContextMenuStrip` and its `ToolStripMenuItem`/`ToolStripSeparator` fields (`copyLinkToolStripMenuItem`, `copyCommitInfoToolStripMenuItem`, `showContainedInBranchesToolStripMenuItem`, `showContainedInBranchesRemoteToolStripMenuItem`, `showContainedInBranchesRemoteIfNoLocalToolStripMenuItem`, `showContainedInTagsToolStripMenuItem`, `showMessagesOfAnnotatedTagsToolStripMenuItem`, `showTagThisCommitDerivesFromMenuItem`, `addNoteToolStripMenuItem`).

#### CommitInfo content composition (behavior, `CommitInfo.cs`)

- `SetRevisionWithChildren` → `commitInfoHeader.ShowCommitInfo(revision, children)` (header block) then `ReloadCommitInfo` (async, kicks off git calls for tags/branches/links/gitdescribe).
- `UpdateRevisionInfo()` (`CommitInfo.cs:600-650`) concatenates, in order, with blank-line separators, whichever of the following are non-empty: annotated-tag messages → external/related links (`_linksInfo`) → branches containing this commit (`_branchInfo`) → tags containing this commit (`_tagInfo`) → `git describe` result (`_gitDescribeInfo`) — this combined text is what's rendered (as XHTML) into `RevisionInfo`.
- Branch/tag lists are capped at `MaximumDisplayedLinesIfLimited = 12` entries (10 shown + a "[Show all]" link + blank line) via `RefsFormatter` (`GitUI/CommitInfo/RefsFormatter.cs:13-21`), expandable via the "Show local/remote branches…"/"Show tags…" context-menu toggles which set `_showAllBranches`/`_showAllTags` and re-render.

---

### CommitInfoHeader (`GitUI/CommitInfo/CommitInfoHeader.cs` + `.Designer.cs` + `.resx`)

- **Kind:** Composite header panel (`GitModuleControl`), embedded as `commitInfoHeader` inside `CommitInfo`.
- **Default size / Dock / Anchor:** `CommitInfoHeader.Designer.cs:78-88` — `AutoSize = true`, `AutoSizeMode = GrowAndShrink`, default `Size = (260, 96)`, `DoubleBuffered = true`.
- **Layout structure:** A single `TableLayoutPanel` (`tableLayoutPanel1`, 2 columns × 1 row, `Dock = Fill`, auto-sized) containing:
  - **`avatarControl`** (an `AvatarControl`, column 0) — `AutoSize = true`, `Margin = (0,0,8,0)`, default `Size = (96, 96)` — the round avatar/gravatar image for the commit author.
  - **`rtbRevisionHeader`** (column 1, a read-only, borderless, no-scrollbar, no-wordwrap `RichTextBox`) — `Location = (104, 0)`, default `Size = (156, 96)`; this is the text block rendering author/date/hash/parents/children.
- **Row/cell rendering notes:** Header text is produced by `CommitDataHeaderRenderer.Render(commitData, showRevisionsAsLinks)` (`ResourceManager/CommitDataRenders/CommitDataHeaderRenderer.cs:78-131`) as tab-aligned XHTML-subset markup, in this exact line order:
  1. **Author:** label + `mailto:` link showing the author name (linked to author email).
  2. **Date** (or **Author date** if author/commit dates differ) — relative-local formatted date, HTML-encoded.
  3. **Committer** (only shown if committer ≠ author) — linked mailto.
  4. **Commit date** (only shown if dates differ).
  5. **Commit hash** (only shown for non-artificial commits) — the full object id.
  6. **Children** (only if the commit has children) — space-joined short hashes or commit links.
  7. **Parents** (only if the commit has parents) — space-joined short hashes or commit links.
  Font/tab-stops for this rich text come from `IHeaderRenderStyleProvider` (`TabbedHeaderRenderStyleProvider`), and label captions are formatted via `TabbedHeaderLabelFormatter` (fixed-width padded labels, e.g. `"Author:"`, `"Date:"`, `"Committer:"`, `"Commit hash:"`). The avatar is only shown if `AppSettings.ShowAuthorAvatarInCommitInfo`; otherwise `avatarControl.Visible = false`.
  Ctrl+C on the rich text box is intercepted to copy plain text (not RTF); mouse XButton1/XButton2 fire `navigatebackward`/`navigateforward` commands (browser-style back/forward navigation) via `CommandClicked`.
- **Key named controls:** `avatarControl` (`AvatarControl`), `rtbRevisionHeader` (`RichTextBox`), `tableLayoutPanel1` (unnamed field, local variable in `InitializeComponent`).

---

### FileStatusList (`GitUI/UserControls/FileStatusList*.cs` partial-class family + `.Designer.cs` + `.resx`)

- **Kind:** List/tree control (`MultiSelectTreeView`-backed, owner-drawn) wrapped with an integrated filter/search bar and a `ToolStripEx` toolbar.
- **Default size / Dock / Anchor:** `FileStatusList.Designer.cs:1102-1113` — control default `Size = new Size(682, 485)`. Children are added (z-order back-to-front) in this order: `LoadingFiles`, `NoFiles`, `DeleteSearchButton`, `DeleteFilterButton`, `cboFindInCommitFilesGitGrep`, `FileStatusListView`, `cboFilterComboBox`, `lblSplitter`, `Toolbar`.
- **Layout structure (top → bottom, stacked via fixed `Location`/`Dock`, not a `TableLayoutPanel`):**
  1. **`Toolbar`** (`ToolStripEx`) — `Location = (0,0)`, `Size = (682, 25)`, `DrawBorder = false`, `GripStyle = Hidden`, `RenderMode = Professional`, `ClickThrough = true`.
  2. **`cboFindInCommitFilesGitGrep`** (`WatermarkComboBox`, git-grep search box) — `Location = (0, 25)`, `Anchor = Top|Left|Right`, watermark "Find in commit files using git-grep regular expression…"; paired with **`DeleteSearchButton`** (small "×"-style `Label`, `Anchor = Top|Right`, `Location = (646, 25)`, `Image = DeleteText`) at its right edge. Hidden/shown as a group depending on the "Find in commit files" toggle.
  3. **`lblSplitter`** — a 2px-tall `Label` used as a thin divider line, `Dock = Top`, `Location = (0, 25)` region, `Size = (682, 2)`.
  4. **`cboFilterComboBox`** (`WatermarkComboBox`, regex filter box) — `Location = (0, 48)`, `Anchor = Top|Left|Right`, watermark "Filter files using a regular expression…"; paired with **`DeleteFilterButton`** (`Location = (646, 48)`, same style as above).
  5. **`FileStatusListView`** (`MultiSelectTreeView`) — the main list, `Location = (0, 46)`, `Anchor = Top|Bottom|Left|Right`, `Size = (682, 439)`, `BorderStyle = None`, `ShowRootLines = false`, `FullRowSelect = true`, `HideSelection = false`, `DrawMode = TreeViewDrawMode.OwnerDrawText` (fully custom-painted rows via `DrawNode`); has a single (invisible) `columnHeader` ("Files", `Width = 678`) since a `TreeView` doesn't natively need one, present mainly as a Designer artifact/tooltip anchor.
  6. **`NoFiles`** / **`LoadingFiles`** — overlay `Label`s ("no files"/"loading…" placeholder text, `ForeColor = SystemColors.GrayText`) shown instead of the tree when empty/loading.
- **Toolbar contents (`Toolbar`, items in order, `FileStatusList.Designer.cs:582`):**
  1. `btnCollapseGroups` (image-only, "Collapse all groups, otherwise expand the selected group") — hidden by default
  2. *(sepRefresh, hidden)*
  3. `btnRefresh` ("Refresh artificial commit") — hidden by default
  4. *(sepAsTree)*
  5. `btnAsTree` (`ToolStripSplitButton`, "Toggle flat list / tree") with dropdown: Group by file path – tree / Group by file path – flat / Group by file extension – tree / Group by file extension – flat / Group by file status – tree / Group by file status – flat / *(sep)* / Dense tree (checkbox) / Show group nodes in flat list (checkbox)
  6. *(sepGroupBy)*
  7. `btnByPath` (checked by default, group-by-path shortcut button)
  8. `btnByExtension` (group-by-extension shortcut button)
  9. `btnByStatus` (group-by-status shortcut button)
  10. *(sepFilter)*
  11. `btnUnequalChange` ("!" text button, red `ForeColor`, checked by default — "Show files with different changes")
  12. `btnOnlyB` ("B" text button, purple `ForeColor` — "Show files changed in B only")
  13. `btnOnlyA` ("A" text button, olive `ForeColor` — "Show files changed in A only")
  14. `btnSameChange` ("=" text button, green `ForeColor` — "Show files changed equally")
  15. *(sepOptions)*
  16. `btnFindInFilesGitGrep` (`ToolStripSplitButton`, "Toggle 'Find in commit files using git-grep'") with dropdown: Match case / Match whole word / Options ▸ (--basic-regexp / --extended-regexp / --fixed-strings / --perl-regexp) / *(sep)* / Using dialog / Using input box (checked by default) / Using both
  17. *(sepSettings)*
  18. `btnSettings` (`ToolStripDropDownButton`, gear icon) with dropdown: Show ignored files / Show skip-worktree files / Show assumed-unchanged files / Show untracked files (checked by default) / *(sep)* / Edit ignored files / Edit locally ignored files / *(sep)* / Refresh artificial commits on form focus / Show file differences for all parents / *(sep)* / Toolbar ▸
- **Row/cell rendering notes (`FileStatusList_DrawNodeImpl`, `FileStatusList.cs:1710-1760`):**
  - Fully custom-painted via `TreeView.DrawMode = OwnerDrawText`. Background: `SystemBrushes.Highlight` (focused+selected), `_inactiveSelectionHighlightBrush` (`AppColor.InactiveSelectionHighlight`, selected-but-unfocused), or `_backgroundBrush` (`AppColor.PanelBackground`, unselected).
  - Text is split into `(prefix, text, suffix)` via a `PathFormatter` (renaming shows old-name in gray prefix/suffix, new/changed portion highlighted) — e.g. a rename like `oldfolder/file → newfolder/file` draws the unchanged path segments in gray (`SystemColors.GrayText`, or `Color.FromArgb(192,192,192)` when selected+focused in light mode) and the changed segment in normal/highlighted text color.
  - Text color: `SystemColors.HighlightText` (light mode, selected+focused) / `SystemColors.ControlText` (dark mode, selected+focused) / `SystemColors.WindowText` otherwise.
  - There are **no colored status letters (A/M/D/R)** drawn as text glyphns; instead each node's `ImageIndex`/`SelectedImageIndex` points into a shared `ImageList` (`ImageListData`) populated with **file-type icons** (real file extension icons loaded async via an icon provider, e.g. Explorer/shell icons per extension) and, for "group by status" mode, status-representative images (`GetItemImageKey`, e.g. `FileStatusModified`, `FileStatusAdded`, etc. bitmap resources) rather than colored characters.
  - Submodule status appended to filename text via `AppendItemSubmoduleStatus`.
- **Context menu items (`ItemContextMenu`, in order, `FileStatusList.Designer.cs:791`):**
  1. Update submodule / Reset submodule changes / Stash submodule changes / Commit submodule changes
  2. *(sepSubmodule)*
  3. Stage selected / Unstage selected / Reset file(s) to ▸ (Selected / Parent) / Reset chunk of file… (hidden) / Interactive add… (hidden) / Cherry pick changes (hidden)
  4. *(sepGit)*
  5. Open with difftool ▸ (Second/First diff captions / First → Second / Second → Working directory / First → Working directory / *(sep)* / Diff the selected files / Diff with remembered / Remember Second for diff / Remember First for diff)
  6. Open working directory file / Open working directory file with… / Open this revision (temp file) / Open this revision with… (temp file) / Edit working directory file / Open in Visual Studio
  7. Save selected as… / Rename / move / Delete file
  8. *(sepFile)*
  9. Copy path(s) (`CopyPathsToolStripMenuItem`) / Show in folder
  10. *(sepBrowse)*
  11. Show in File tree (hidden) / Filter file in grid (hidden) / File history / Blame / Find file… / Find in commit files using git-grep… (hidden) / Show 'Find in commit files using git-grep' (hidden)
  12. *(sepIgnore)*
  13. Add file to .gitignore / Add file to .git/info/exclude / Skip worktree / Assume unchanged / Stop tracking this file
  14. *(sepScripts)*
  15. Run script ▸
- **Grouping / tree mode (`FileStatusList.GroupBy.cs`, `FileStatusList.cs:378-425`):**
  - Sorting mode is driven by `DiffListSortType`: `FilePath`/`FilePathFlat`, `FileExtension`/`FileExtensionFlat`, `FileStatus`/`FileStatusFlat`. `*Flat` variants render as a single flat list; the non-flat variants build a folder-hierarchy `TreeView` (real nested folder nodes for path grouping) or a single-level group header (for extension/status grouping).
  - "Group by file path" (`btnByPath`/tree menu item): builds real folder-tree nodes from POSIX-relative paths (each path segment becomes a folder `TreeNode` tagged with a `RelativePath`); a "Dense tree" option (`tsmiDenseTree`) merges a folder that contains exactly one child into a single combined node (e.g. `src/app/Foo.cs` instead of three levels).
  - "Group by file extension" / "Group by file status": groups are computed via `IGrouping<GroupKey, GitItemStatus>` (custom `GroupKey` struct wrapping a string), with `GroupKey.From(extension)` for extension grouping and an inverse-status + zero-padded-image-index composite key for status grouping (so groups sort in a fixed, status-severity order); group image/label comes from `GetExtensionImageKey`/`GetItemImageKey`. `tsmiShowGroupNodesInFlatList` optionally still shows the group header rows even in flat mode (if there's more than one group).
  - Diff-only filter toggle buttons (`btnUnequalChange`/`btnOnlyB`/`btnOnlyA`/`btnSameChange`) filter by whether a file's A-side vs B-side content differs, changed only in B, changed only in A, or changed identically in both (used in the "diff two commits" file list scenario).
- **Key named controls:** `Toolbar` (`ToolStripEx`), `FileStatusListView` (`MultiSelectTreeView`), `cboFilterComboBox`/`cboFindInCommitFilesGitGrep` (`WatermarkComboBox`), `DeleteFilterButton`/`DeleteSearchButton` (`Label`s acting as clear buttons), `lblSplitter` (divider), `NoFiles`/`LoadingFiles` (placeholder labels), `ItemContextMenu` (`ContextMenuStrip`), `FilterToolTip` (regex-error tooltip, `ToolTipIcon = Error`, `ToolTipTitle = "RegEx"`).

#### Supporting FileStatusList partial-class files

- **`FileStatusList.ContextMenu.cs`** — wires up `ItemContextMenu_Opening` logic (enable/disable/hide items based on selection: submodule vs regular file, staged vs unstaged, single vs multi-selection, artificial commit context, etc.).
- **`FileStatusList.DelayedExpansion.cs`** — defers auto-expanding large trees to avoid UI stalls; expands nodes incrementally/asynchronously.
- **`FileStatusList.FileIcons.cs`** (viewed above) — lazily loads real file-extension icons off-thread via `_iconProvider.Get(workingDir, fileName)`, batches them into the shared `ImageList`, applies to nodes in chunks (yielding every 100 nodes via `Task.Delay(1)`), then invalidates the tree.
- **`FileStatusList.GitGrepState.cs`** — tracks state for the "find in commit files using git-grep" search mode (options: match case, whole word, basic/extended/fixed/perl regex, dialog vs. input-box vs. both entry UI).
- **`FileStatusList.GroupBy.cs`** — defines the `GroupBy(Func<GitItemStatus,GroupKey> GetGroupKey, Func<...> GetImageKey, Func<...> GetLabel)` record used to drive grouping.
- **`FileStatusList.GroupKey.cs`** — `GroupKey` is a `StrongString<GroupKey>`-based value type wrapping the raw string sort/group key.
- **`FileStatusList.IStatusSorter.cs`** / **`FileStatusList.StatusSorter.cs`** — pluggable comparer strategy for ordering `GitItemStatus` entries within/without groups.
- **`FileStatusList.MissingIcon.cs`** — small holder class (`MissingIcon`) tracking an example filename + affected tree nodes + resolved image index for icons not yet loaded.
- **`FileStatusList.Toolbar.cs`** — toolbar visibility/state logic (e.g. hides diff-only filter buttons when not in a two-revision diff context; toggles "Group by" button checked-state; manages the "Refresh artificial commit" button visibility).
- **`FileStatusList.TreeContextMenu.cs`** — additional context-menu logic specific to tree (folder) nodes (as opposed to leaf file nodes), e.g. "select in left panel"/expand behaviors on folder header rows.

#### Related model/helper types

- **`FileStatusItem.cs`** — the record/class pairing a `GitItemStatus` with its `FirstRevision`/`SecondRevision` `GitRevision` context (used as the `Tag` on tree nodes).
- **`FileStatusItemExtensions.cs`** — LINQ helpers (`FirstRevs`, `FirstIds`, `SecondRevs`, `SecondIds`, `Items`) for bulk-processing selections of `FileStatusItem`.
- **`FileStatusWithDescription.cs`** — pairs a list of `GitItemStatus` with a descriptive label (e.g. per-parent diff group description in multi-parent/merge-commit scenarios) — this is the unit iterated by `UpdateFileStatusListView`.
- **`FileStatusDiffCalculator.cs`** + **`.FileStatusDiffCalculatorInfo.cs`** — computes the diff file-list contents (not UI) between two selected revisions/parents to feed into `FileStatusList`; not a rendering concern.

---

### CommitSummaryUserControl (`GitUI/UserControls/CommitSummaryUserControl.cs` + `.Designer.cs` + `.resx`)

- **Kind:** Small read-only summary panel (used e.g. in dialogs that need to show "which commit is this" at a glance).
- **Default size / Dock / Anchor:** `CommitSummaryUserControl.Designer.cs:170-179` — control `AutoSize = true`, `AutoSizeMode = GrowAndShrink`, `MinimumSize = (440, 160)`, default `Size = (440, 203)`.
- **Layout structure:** A `GroupBox` (`groupBox1`, `Dock = Fill`, `Padding = 16`, `Text = "..."` — set at runtime to the commit's short subject/hash) containing a 2-column `TableLayoutPanel` (`tableLayoutPanel1`, `Dock = Fill`, auto-sized) with 6 rows:
  - Row 0: `labelMessage` (column-span 2, `AutoEllipsis = true`, `MaximumSize = (1000, 50)`) — the commit subject/message.
  - Row 2: `labelAuthorCaption` ("Author:") / `labelAuthor`.
  - Row 3: `labelDateCaption` ("Commit date:") / `labelDate`.
  - Row 4: `labelBranchesCaption` ("Branch(es):") / `labelBranches`.
  - Row 5: `labelTagsCaption` ("Tag(s):") / `labelTags` — `labelTags.BackColor = Color.LightSteelBlue` (the only field with a distinct background, visually calling out tag info).
- **Row/cell rendering notes:** All value labels default to placeholder text `"..."` until populated at runtime; `labelMessage_SizeChanged` and `groupBox1_Resize` handlers dynamically resize the group box to fit wrapped message text.
- **Key named controls:** `groupBox1`, `tableLayoutPanel1`, `labelMessage`, `labelAuthorCaption`/`labelAuthor`, `labelDateCaption`/`labelDate`, `labelBranchesCaption`/`labelBranches`, `labelTagsCaption`/`labelTags`.

---

### CommitPickerSmallControl (`GitUI/UserControls/CommitPickerSmallControl.cs` + `.Designer.cs` + `.resx`)

- **Kind:** Small compound widget (textbox + button + label) for picking a single commit reference, embeddable inline in forms/toolbars.
- **Default size / Dock / Anchor:** `CommitPickerSmallControl.Designer.cs:87-95` — `AutoSize = true`, `AutoSizeMode = GrowAndShrink`, `MinimumSize = (100, 26)`, default `Size = (156, 26)`.
- **Layout structure:** A single-row, 3-column `TableLayoutPanel` (`Dock = Fill`): column 0 (`Percent 100`) = `textBoxCommitHash` (free-text commit hash/ref entry, `Dock = Fill`, `MaxLength = 100`); column 1 = `buttonPickCommit` (`Anchor = Top|Right`, `Image = Images.SelectRevision`, `Size = (25, 24)` — opens a commit-picker dialog on click); column 2 = `lbCommits` (`ForeColor = SystemColors.GrayText`, default text `"="`, `AutoEllipsis = true` — likely shows resolved short-hash/ahead-behind indicator text).
- **Key named controls:** `textBoxCommitHash`, `buttonPickCommit`, `lbCommits`.

---

### PatchGrid (`GitUI/UserControls/PatchGrid.cs` + `.Designer.cs` + `.resx`)

- **Kind:** DataGridView-based grid (bound, not virtual-mode) listing `.patch` files for apply-patch workflows.
- **Default size / Dock / Anchor:** `PatchGrid.Designer.cs:135-141` — control default `Size = new Size(675, 406)`; single child `Patches` (`DataGridView`) `Dock = Fill`, `Location = (0,0)`, `Size = (675, 406)`.
- **Layout structure:** `Patches` is bound via `patchFileBindingSource` (`DataSource = typeof(PatchFile)`), `AutoGenerateColumns = false`, `AutoSizeColumnsMode = Fill`, `BackgroundColor = SystemColors.ControlLight`, `BorderStyle = None`, `ColumnHeadersHeightSizeMode = AutoSize`, `ReadOnly = true`, `RowHeadersVisible = false`, `SelectionMode = FullRowSelect`.
- **Columns (in declared `Columns.AddRange` order, `PatchGrid.Designer.cs:47-54`):**
  1. **Status** (`AutoSizeMode = AllCells`) — patch apply status (e.g. applied/pending/conflict — bound to `PatchFile.Status` via header "Status").
  2. **Action** (`AutoSizeMode = AllCells`, header "Action") — action to take for this patch.
  3. **FileName** (`AutoSizeMode = None`, header "Name") — patch file name.
  4. **Subject** (default fill sizing, header "Subject") — commit subject extracted from the patch.
  5. **Author** (`AutoSizeMode = None`, header "Author").
  6. **Date** (`AutoSizeMode = AllCells`, header "Date").
  7. **CommitHash** (`AutoSizeMode = ColumnHeader`, header "Commit hash").
  All columns: `ReadOnly = true`, `SortMode = NotSortable`.
- **Row/cell rendering notes:** No custom cell painting overrides in the Designer (standard `DataGridView` rendering); `Patches_DoubleClick` handles row activation (likely opens the patch's diff/detail view).
- **Key named controls:** `Patches` (`DataGridView`), `patchFileBindingSource` (`BindingSource`), and one `DataGridViewTextBoxColumn` field per column above (`Action`, `FileName`, `subjectDataGridViewTextBoxColumn`, `authorDataGridViewTextBoxColumn`, `dateDataGridViewTextBoxColumn`, `CommitHash`, `Status`).

---

### InteractiveGitActionControl (`GitUI/UserControls/InteractiveGitActionControl.cs` + `.Designer.cs` + `.resx`)

- **Kind:** Small notification/banner bar (e.g. shown during an in-progress rebase/merge/cherry-pick to offer Resolve/Continue/Abort actions).
- **Default size / Dock / Anchor:** `InteractiveGitActionControl.Designer.cs:118-127` — control default `Size = new Size(424, 34)`, `BackColor = Color.LightSkyBlue` (a distinct info-banner color).
- **Layout structure:** Three docked children:
  - **`IconBox`** (`PictureBox`, `Dock = Left`, `Size = (28, 34)`, `Image = Properties.Resources.information`, `SizeMode = CenterImage`) — an info icon on the far left.
  - **`TextLabel`** (`Label`, `Dock = Fill`, `TextAlign = MiddleLeft`) — the status message text (fills remaining space between the icon and the button bar).
  - **`ButtonContainer`** (`FlowLayoutPanel`, `Dock = Right`, `AutoSize = true`, `WrapContents = false`, `MinimumSize = (0, 33)`) containing, left-to-right: `ResolveButton` ("Resolve…"), `ContinueButton` ("Continue"), `AbortButton` ("Abort"), `MoreButton` ("M&ore…") — each a standard `Button` sized `(75, 23)`.
- **Key named controls:** `TextLabel`, `IconBox` (`PictureBox`), `ButtonContainer` (`FlowLayoutPanel`), `ResolveButton`, `ContinueButton`, `AbortButton`, `MoreButton`.

---

### RepoStateVisualiser (`GitUI/UserControls/RepoStateVisualiser.cs`)

- **Kind:** Non-visual small widget helper (no Designer file — a pure logic class producing `(Image, Brush)` tuples, presumably consumed by a status-bar icon elsewhere).
- **Layout structure:** N/A (not a `Control`; implements `IRepoStateVisualiser.Invoke(IReadOnlyList<GitItemStatus>?) : (Image image, Brush brush)`).
- **Row/cell rendering notes:** Maps repository dirty/clean state to one of 7 preset `(Bitmap, Brush)` pairs based on counts of staged/worktree/untracked/submodule changes:
  - **Clean** — `Images.RepoStateClean` / `Brushes.Lime` (no index or worktree changes).
  - **UntrackedOnly** — `Images.RepoStateUntrackedOnly` / `Brushes.BlueViolet` (worktree changes are all untracked files).
  - **Dirty** — `Images.RepoStateDirty` / `Brushes.LightSalmon` (worktree changes, not all submodules).
  - **DirtySubmodules** — `Images.RepoStateDirtySubmodules` / `Brushes.Orange` (worktree changes are all submodule changes).
  - **Staged** — `Images.RepoStateStaged` / `Brushes.LightSkyBlue` (index changes only, no worktree changes).
  - **Mixed** — `Images.RepoStateMixed` / `Brushes.Yellow` (both index and worktree changes).
  - **Unknown** — `Images.RepoStateUnknown` / `Brushes.Gray` (status list is `null`, e.g. not yet loaded).

---

### WaitSpinner (`GitUI/UserControls/WaitSpinner.cs`)

- **Kind:** Small custom-drawn animated widget (no Designer file — a plain `Control` subclass with fully custom `OnPaint`).
- **Layout structure:** Not composed of child controls; draws directly.
- **Row/cell rendering notes:** Classic "spinner" of `_dotCount = 11` dots arranged in a circle (`_circleRadius = 18px` scaled) around the control's center, each dot `_dotRadius = 8px` scaled, colored `SystemColors.ControlDarkDark` with a fading alpha gradient across the 11 dots (creates the "chasing" effect). A `System.Windows.Forms.Timer` ticks at 30 fps (`Interval = 1000/30`) advancing `_progress` and calling `Invalidate()`. `IsAnimating` (bool property) starts/stops the timer. Uses `SmoothingMode.HighQuality` and `SupportsTransparentBackColor` style so it overlays cleanly on any background.
- **Key named controls:** None (single leaf control, no children).

---

### PictureBoxEx (`GitUI/UserControls/PictureBoxEx.cs`)

- **Kind:** Tiny `PictureBox` subclass, defensive wrapper (no Designer file).
- **Layout structure:** N/A — identical to `PictureBox` visually.
- **Row/cell rendering notes:** Overrides `OnPaint` to catch exceptions from the base painting (e.g. a corrupt/disposed image), clearing to `SystemColors.Window` and raising a `PaintFailed` event instead of crashing/propagating the exception — purely a robustness wrapper, no additional visual layout.
- **Key named controls:** None.


---

## Part 3: Commit Dialog, Diff/Text Editor, Spell-Check, Autocomplete

### 1. FormCommit (`CommandsDialogs/FormCommit.cs` + `.Designer.cs` + `.resx`)

#### FormCommit (`CommandsDialogs/FormCommit.Designer.cs:1-1045`)
- **Kind / Default size / Dock/Anchor**: `sealed partial class FormCommit : GitModuleForm` (a `Form`). `ClientSize = new Size(918, 644)` (`FormCommit.Designer.cs:919`). `MinimumSize = new Size(600, 297)`. `AutoScaleMode = Dpi`. `StartPosition = CenterParent`. `KeyPreview = true`. `CancelButton = Cancel`. Top-level `Controls`: `splitMain` (Dock=Fill) and `commitStatusStrip` (docked bottom implicitly via `StatusStrip`, `Location = (0, 622)`, `Size = (918, 22)`) (`FormCommit.Designer.cs:920-947`).

- **Layout structure (full container tree)**:
  ```
  FormCommit (918x644)
  ├─ splitMain : SplitContainer  (Dock=Fill, BackColor=Control, FixedPanel=Panel1,
  │              Location=(0,0), Size=(918,622), SplitterDistance=397)
  │  ├─ Panel1  (Padding=6,6,0,6)  — LEFT SIDE (unstaged + staged file lists)
  │  │   ├─ splitLeft : SplitContainer (Dock=Fill, Orientation=Horizontal,
  │  │   │              Location=(6,6), Size=(397,622), SplitterDistance=274, SplitterWidth=6)
  │  │   │   ├─ Panel1 (Padding=1) — UNSTAGED
  │  │   │   │   └─ toolStripContainer1 : ToolStripContainer (Dock=Fill, Size=(397,274))
  │  │   │   │       ├─ TopToolStripPanel → toolbarSelectionFilter : ToolStripEx
  │  │   │   │       └─ ContentPanel (Size=(397,249))
  │  │   │   │           ├─ Loading : LoadingControl (Dock=Fill, over the list, initially hidden)
  │  │   │   │           └─ Unstaged : FileStatusList (Dock=Fill, Size=(397,249))
  │  │   │   └─ Panel2 (Padding=1) — STAGED
  │  │   │       ├─ toolbarStaged : ToolStripEx (Location=(0,0), Size=(397,28))
  │  │   │       ├─ LoadingStaged : PictureBox (Dock=Fill, Location=(0,28), Size=(397,314), overlays Staged while loading)
  │  │   │       ├─ Staged : FileStatusList (Dock=Fill, Location=(0,28), Size=(397,314))
  │  │   │       └─ Cancel : Button (Location=(134,167), Size=(129,23)) — hidden/inert control kept in this panel
  │  │   └─ Ok : Button (Location=(334,10), Size=(75,23), Text="Commit") — placed directly in splitMain.Panel1 (legacy/inert; the real action buttons are Commit/CommitAndPush in flowCommitButtons)
  │  └─ Panel2  (Padding=0,6,6,6) — RIGHT SIDE (diff viewer + message + buttons)
  │      └─ splitRight : SplitContainer (Dock=Fill, Orientation=Horizontal, FixedPanel=Panel2,
  │                     Location=(0,6), Size=(517,622), SplitterDistance=426)
  │          ├─ Panel1 (Padding=1) — DIFF VIEWER (top, grows)
  │          │   ├─ SelectedDiff : GitUI.Editor.FileViewer (Dock=Fill, Size=(517,426))
  │          │   └─ SolveMergeconflicts : Button (Location=(14,12), Size=(188,42), bold font, BackColor=OtherColors.MergeConflictsColor, Visible=false by default; FlatStyle=Flat, floats over the top-left of the diff viewer)
  │          └─ Panel2 (Padding=1) — MESSAGE + TOOLBARS + BUTTONS (bottom, fixed)
  │              ├─ tableLayoutPanel1 : TableLayoutPanel (Dock=Fill, 2 cols x 2 rows, Size=(517,192))
  │              │     col0 = auto width, col1 = 100% ; row0 = auto height, row1 = 100%
  │              │   ├─ [0,0] flowCommitButtons : FlowLayoutPanel (RowSpan=2, FlowDirection=TopDown, Size=(171,192))
  │              │   ├─ [1,0] toolbarCommit : ToolStripEx (Location=(177,0), Size=(340,28))
  │              │   └─ [1,1] Message : GitUI.SpellChecker.EditNetSpell (Dock=Fill, Location=(177,28), Size=(340,164))
  │              └─ modifyCommitMessageButton : Button (flat, HotTrack fore color, Location=(185,55), Size≥(149,25)) — floats over the Message editor's top area, only visible for special commit kinds (see notes)
  └─ commitStatusStrip : StatusStrip (Location=(0,622), Size=(918,22))
  ```

- **Toolbar/menu contents in order**:
  - `toolbarSelectionFilter` (ToolStripEx, `Dock=None`, initially `Visible=false`; shown/hidden via `SetVisibilityOfSelectionFilter`): `toolStripLabel1` ("Selection Filter"), `selectionFilter` (ToolStripComboBox).
  - `toolbarStaged` (ToolStripEx, `AutoSize=false`, `GripStyle=Hidden`, all items right-aligned): `toolStageAllItem` (image-only, StageAll), `toolStripSeparator10`, `toolStageItem` ("&Stage", image+text right-aligned), `toolUnstageAllItem` (image-only, UnstageAll), `toolStripSeparator11`, `toolUnstageItem` ("&Unstage").
  - `toolbarCommit` (ToolStripEx, `AutoSize=false`, `Stretch=true`, `GripStyle=Hidden`), items in order:
    1. `commitMessageToolStripMenuItem` (ToolStripDropDownButton, image=WorkingDirChanges, "Commit &message") → dropdown, in order:
       - `toolStripMenuItem1` (separator)
       - `generateListOfChangesInSubmodulesChangesToolStripMenuItem` ("Generate a list of changes in submodules")
       - `ShowOnlyMyMessagesToolStripMenuItem` ("Show only my messages", `CheckOnClick=true`, checked by default)
    2. `tsmiOptions` (ToolStripDropDownButton, alignment=Right, "&Options") → dropdown, in order:
       - `closeDialogAfterEachCommitToolStripMenuItem` ("Close dialog after each commit")
       - `closeDialogAfterAllFilesCommittedToolStripMenuItem` ("Close dialog when all changes are committed")
       - `refreshDialogOnFormFocusToolStripMenuItem` ("Refresh dialog on form focus")
       - `tsmiSelectStagedOnEnterMessage` ("Select staged on entering message editor")
       - `toolStripSeparator2`
       - `signOffToolStripMenuItem` ("Sign-off commit")
       - `toolAuthorLabelItem` (disabled label, "Author: (Format: \"name <mail>\")")
       - `toolAuthor` (ToolStripTextBox, `BorderStyle=FixedSingle`, `Size=(230,23)`)
       - `noVerifyToolStripMenuItem` ("No verify", `CheckOnClick=true`)
       - `toolStripSeparator14`
       - `gpgSignCommitToolStripComboBox` (ToolStripComboBox, `DropDownStyle=DropDownList`, items: "Git default GPG signing", "Do not sign commit", "Sign with default GPG", "Sign with specific GPG"; `MaxDropDownItems=3`)
       - `toolStripGpgKeyTextBox` (ToolStripTextBox, `Visible=false` unless "Sign with specific GPG" selected — toggled at `FormCommit.cs:2486`)
    3. `commitTemplatesToolStripMenuItem` (ToolStripDropDownButton, image=CommitTemplates, "Commit &templates"; dropdown items are built dynamically in `commitTemplatesToolStripMenuItem_DropDownOpening`, `ShowImageMargin=true`, `ShowCheckMargin=false`)
    4. `createBranchToolStripButton` (ToolStripButton, image=BranchCreate, "Create &branch")
  - `commitStatusStrip` (bottom status bar), items in order:
    - `commitAuthorStatus` (spring=true, link style, click opens author dialog)
    - `toolStripProgressBar1` (right-aligned, hidden unless a background op is running)
    - `toolStripStatusBranchIcon` (Branch icon)
    - `branchNameLabel` ("(Branch name)")
    - `remoteNameLabel` ("(Remote name)", link style)
    - `commitStagedCountLabel` ("Staged") / `commitStagedCount` ("0")
    - `commitCursorLineLabel` ("Ln") / `commitCursorLine` ("0")
    - `commitCursorColumnLabel` ("Col") / `commitCursorColumn` ("0")
    - `commitEndPadding` (1px filler)

- **Key named controls and roles**:
  - `Unstaged` / `Staged` : `GitUI.FileStatusList` — the two file lists; `Unstaged` lives inside `toolStripContainer1.ContentPanel` under `toolbarSelectionFilter`; `Staged` lives directly in `splitLeft.Panel2` under `toolbarStaged`.
  - `Loading` (`LoadingControl`, over Unstaged) and `LoadingStaged` (`PictureBox`, over Staged) — spinner overlays shown while (re)scanning; toggled in code (`FormCommit.cs:899-966`, `Loading.Visible=true/false`, `LoadingStaged.Visible=true/false`).
  - `SelectedDiff` : `GitUI.Editor.FileViewer` — the diff viewer for the currently selected unstaged/staged item.
  - `SolveMergeconflicts` : Button shown only `Module.InTheMiddleOfConflictedMerge()` (`FormCommit.cs:927,974`), overlapping the top-left of `SelectedDiff`.
  - `Message` : `GitUI.SpellChecker.EditNetSpell` — the commit message text box (spell-checked, autocomplete-enabled).
  - `modifyCommitMessageButton` : shown only when `CommitKind` is neither `Normal` nor `Amend` (i.e., for fixup/squash/merge commit kinds) — `modifyCommitMessageButton.Visible = _useFormCommitMessage && CommitKind is not (Normal or Amend)` (`FormCommit.cs:187`); disables direct message editing and requires this button to "unlock" it.
  - `StageInSuperproject` : CheckBox, only visible when `Module.SuperprojectModule is not null` (`FormCommit.cs:232`); lives inside `flowCommitButtons`.
  - `commitAuthorStatus`, `branchNameLabel`, `remoteNameLabel` — status-strip clickable labels reflecting current branch/author/remote.

- **Bottom button area (`flowCommitButtons` / `AmendPanel`)**:
  - `flowCommitButtons` : FlowLayoutPanel, `FlowDirection=TopDown`, `WrapContents=false`, `AutoSize=true`, occupies column 0 spanning both TableLayoutPanel rows. Child controls, in `Controls.Add` order (top→bottom):
    1. `Commit` (Button, image=RepoStateClean, "&Commit")
    2. `CommitAndPush` (Button, image=ArrowUp; text set at runtime to "Commit && &push"/"Commit && force &push"; `Visible = AppSettings.ShowCommitAndPush`)
    3. `StageInSuperproject` (CheckBox; `Visible = Module.SuperprojectModule is not null`)
    4. `Amend` (CheckBox, "&Amend commit")
    5. `AmendPanel` (nested FlowLayoutPanel, `TopDown`, `Visible = false` until `Amend.Checked` toggles it — `AmendPanel.Visible = Amend.Checked` at `FormCommit.cs:2742`), containing:
       - `ResetAuthor` (CheckBox, "R&eset author")
       - `ResetSoft` (Button, image=ResetCurrentBranchToHere, "Reset so&ft", tooltip "Perform a soft reset to the previous commit; leaves working directory and index untouched")
    6. `StashStaged` (Button, image=Stash, "Stas&h staged changes"; removed entirely from `flowCommitButtons.Controls` if `!Module.GitVersion.SupportStashStaged`, `FormCommit.cs:284-287`)
    7. `btnResetAllChanges` (Button, image=ResetWorkingDirChanges, "&Reset all changes"; `Visible = AppSettings.ShowResetAllChanges`)
    8. `btnResetUnstagedChanges` (Button, image=ResetWorkingDirChanges, "Reset u&nstaged changes"; `Visible = AppSettings.ShowResetWorkTreeChanges`)
  - `Cancel`/`Ok` buttons in the Designer are legacy dialog-style buttons (`Cancel` in `splitLeft.Panel2`, `Ok` in `splitMain.Panel1`) but the actual primary UI actions used at runtime are `Commit`/`CommitAndPush` inside `flowCommitButtons`; `Cancel.DialogResult = Cancel`.

- **Splitter distances / persistence**: `_splitterManager` (`SplitterManager` keyed under `AppSettingsPath("CommitDialog")`) registers `splitMain`, `splitRight`, `splitLeft` and calls `RestoreSplitters()` right after `InitializeComponent()` (before `PerformLayout()`) so persisted user positions are applied before the first paint (`FormCommit.cs:476-481`, `FormCommit.Designer.cs:1043-1044`). Designer defaults: `splitMain.SplitterDistance=397` (left file-list column width), `splitLeft.SplitterDistance=274` (Unstaged height vs Staged height, `SplitterWidth=6`), `splitRight.SplitterDistance=426` (diff viewer height vs message/buttons height). At runtime `splitRight.Panel2MinSize` is enlarged to fit `flowCommitButtons.PreferredSize.Height` and clamped (`FormCommit.cs:293-295`).

- **Behavioral/layout notes**:
  - `splitMain.FixedPanel = Panel1` (left column keeps fixed width on resize); `splitRight.FixedPanel = Panel2` (bottom message/buttons area keeps fixed height, diff viewer grows/shrinks).
  - `CommitKind` setter also disables/enables `Message`, `commitMessageToolStripMenuItem`, `commitTemplatesToolStripMenuItem` when the message must come from the "modify" button flow (`FormCommit.cs:180-196`).
  - `SetVisibilityOfSelectionFilter` toggles `toolbarSelectionFilter.Visible` based on `AppSettings.CommitDialogSelectionFilter` (`FormCommit.cs:2493`).
  - `gpgSignCommitToolStripComboBox` selection controls visibility of `toolStripGpgKeyTextBox` (only for "Sign with specific GPG", index 2 → `FormCommit.cs:2486`).
  - Context menu: `SelectedDiff.AddContextMenuSeparator()` + a custom entry "Add selection to commit message" is appended to the FileViewer's own context menu (`FormCommit.cs:246-249`).
  - `Message.AddAutoCompleteProvider(...)` wires in `CommitAutoCompleteProvider` and `CommitMessageMetadataProvider` (see §4 Autocompletion) (`FormCommit.cs:220-222`).

---

### 2. CommandsDialogs/CommitDialog/ (helper classes)

#### FormCommitTemplateSettings (`CommandsDialogs/CommitDialog/FormCommitTemplateSettings.Designer.cs` + `.cs` + `.resx`)
- **Kind / Default size / Dock/Anchor**: modal `Form` (opened from `commitTemplatesToolStripMenuItem`). `ClientSize = new Size(698, 361)`, `MinimumSize = new Size(550, 310)` (`FormCommitTemplateSettings.Designer.cs:415-419`).
- **Layout structure**:
  ```
  FormCommitTemplateSettings (698x361)
  ├─ MainPanel (Size=(698,320)) 
  │   └─ ControlsPanel (Location=(0,102), Size=(698,320))
  │       └─ tabControl1 : TabControl (Dock=Fill, Location=(9,9), Size=(680,302))
  │           ├─ tabPage1 "Commit templates" (Location=(4,24), Size=(672,274))
  │           │   └─ tableLayoutPanel5 (Dock=Fill, Location=(3,3), Size=(666,268))
  │           │       ├─ _NO_TRANSLATE_comboBoxCommitTemplates (Anchor=Top|Left|Right, Location=(3,3), Size=(660,23))
  │           │       ├─ labelCommitTemplateName / _NO_TRANSLATE_textBoxCommitTemplateName (Location=(113,32), Size=(550,23))
  │           │       ├─ labelCommitTemplate / _NO_TRANSLATE_textCommitTemplateText (Anchor=all sides, Location=(113,61), Size=(550,204)) — the multi-line template body editor
  │           │       └─ checkBoxRegexEnabled (Anchor=Bottom|Left, Location=(3,258), Size=(96,19))
  │           └─ tabPage2 "Commit validation" (Location=(4,24), Size=(672,274))
  │               └─ tableLayoutPanel3 (Dock=Fill, Location=(3,3), Size=(666,268)) — label/control pairs:
  │                   ├─ labelMaxFirstLineLength / _NO_TRANSLATE_numericMaxFirstLineLength (Location=(377,3), Size=(60,23))
  │                   ├─ labelMaxLineLength / _NO_TRANSLATE_numericMaxLineLength (Location=(377,32), Size=(60,23))
  │                   ├─ labelAutoWrap / checkBoxAutoWrap (Location=(377,65), Size=(15,14))
  │                   ├─ labelRegExCheck / _NO_TRANSLATE_textBoxCommitValidationRegex (Location=(377,89), Size=(286,23))
  │                   ├─ labelUseIndent / checkBoxUseIndent (Location=(377,122), Size=(15,14))
  │                   └─ labelSecondLineEmpty / checkBoxSecondLineEmpty (Location=(377,150), Size=(15,14))
  ├─ buttonOk (Anchor=Top|Right, Location=(529,8), MinimumSize=(75,25))
  └─ buttonCancel (Anchor=Top|Right, Location=(610,8), MinimumSize=(75,25))
  ```
- **Key named controls / roles**: `_NO_TRANSLATE_comboBoxCommitTemplates` picks among saved templates; `_NO_TRANSLATE_textCommitTemplateText` is the large multi-line editable template body; `checkBoxRegexEnabled` toggles whether the template name is matched via regex. Tab 2 defines commit-message validation rules (max subject/line length, auto-wrap, required regex, indent-after-first-line, second-line-must-be-empty) consumed by `WordWrapper`/message validation logic in `FormCommit`.
- **Behavioral notes**: opened via `commitTemplatesToolStripMenuItem_DropDownOpening` on `FormCommit`; settings are persisted through `CommitTemplateManager` (constructed in `FormCommit.cs` as `_commitTemplateManager`).

#### WordWrapper (`CommandsDialogs/CommitDialog/WordWrapper.cs`)
- Not a UI control — a static helper (`public static class WordWrapper`) that wraps a single line of text to a given `lineLimit` by greedily packing words (`WrapSingleLine`/`InternalWrapSingleLine`, `WordWrapper.cs:1-27`). Used to auto-wrap the commit message body according to the "Auto-wrap commit message" setting from `FormCommitTemplateSettings`.

---

### 3. Editor/ (shared diff/text/patch viewer)

#### FileViewer (`Editor/FileViewer.cs` + `.Designer.cs` + `.resx`)
- **Kind / Default size / Dock/Anchor**: `UserControl` (`public partial class FileViewer`), designer default `Size = new Size(757, 518)`, `Margin = Padding(0)` (`Editor/FileViewer.Designer.cs:465-471`). This is the control embedded as `SelectedDiff` in FormCommit and reused across Diff/Blame/FileHistory/Browse views.
- **Layout structure**:
  ```
  FileViewer (757x518)
  ├─ internalFileViewer : FileViewerInternal (Dock=Fill, Location=(0,40) [pre-dock], Size=(757,518))
  ├─ PictureBox : PictureBoxEx (Dock=Fill, BackColor=ControlLightLight, SizeMode=StretchImage, Visible=false) — shown instead of internalFileViewer for image diffs
  ├─ _NO_TRANSLATE_lblShowPreview : LinkLabel (Location=(43,23), AutoSize, Visible=false) — "This file is over 5 MB. Click to show preview"
  └─ fileviewerToolbar : ToolStripEx (Dock=None, Anchor=Top|Right, Location=(458,0), Size=(393,23), LayoutStyle=StackWithOverflow, Visible=false by default)
  ```
  `Controls.Add` order in the Designer is `_NO_TRANSLATE_lblShowPreview`, `internalFileViewer`, `PictureBox`, `fileviewerToolbar` — i.e., the floating toolbar is added last so it paints on top. At runtime the toolbar is repositioned to hover near the top-right corner while the mouse is over the editor: `fileviewerToolbar.Location = new Point(Width - fileviewerToolbar.Width - 40, 0)` on `internalFileViewer.MouseMove`, and it is shown/hidden via `fileviewerToolbar_VisibleChanged`/mouse enter-leave handlers (`FileViewer.cs:149-165`). This produces an auto-hide floating toolbar effect over the top-right of the diff pane rather than a permanently docked strip.
- **Toolbar contents (`fileviewerToolbar`), in order**: `nextChangeButton` (▼ "Next change"), `previousChangeButton` (▲ "Previous change"), `toolStripSeparator3`, `increaseNumberOfLines`, `decreaseNumberOfLines`, `toolStripSeparator4`, `showEntireFileButton`, `showNonPrintChars`, `showSyntaxHighlighting`, `ignoreWhitespaceAtEol`, `ignoreWhiteSpaces`, `ignoreAllWhitespaces`, `encodingToolStripComboBox` (ToolStripComboBox, `DropDownStyle=DropDownList`, populated at runtime from `AppSettings.AvailableEncodings` — `FileViewer.cs:922-925`), `settingsButton` (opens `DiffViewerSettingsPage` via `UICommands.StartSettingsDialog`, `FileViewer.cs:1565-1568`). All items are image-only buttons except the encoding combo. Visibility of most is dynamically recomputed per `ViewMode` in `SetVisibilityDiffContextMenu` (`FileViewer.cs:978-1042`), e.g. next/previous-change buttons and increase/decrease-context-lines buttons only show for partial (diff/grep) views, whitespace-ignore buttons only for modifiable diff views, etc.
- **Context menu (`contextMenu`), full item order** (`FileViewer.Designer.cs:70-95`): `stageSelectedLinesToolStripMenuItem`, `unstageSelectedLinesToolStripMenuItem`, `resetSelectedLinesToolStripMenuItem`, `copyToolStripMenuItem` (Ctrl+C), `copyPatchToolStripMenuItem`, `copyNewVersionToolStripMenuItem`, `copyOldVersionToolStripMenuItem`, `toolStripSeparator1`, `increaseNumberOfLinesToolStripMenuItem`, `decreaseNumberOfLinesToolStripMenuItem`, `showEntireFileToolStripMenuItem`, `showNonprintableCharactersToolStripMenuItem`, `showSyntaxHighlightingToolStripMenuItem`, `ignoreWhitespaceAtEolToolStripMenuItem`, `ignoreWhitespaceChangesToolStripMenuItem`, `ignoreAllWhitespaceChangesToolStripMenuItem`, `diffAppearanceToolStripMenuItem` (submenu: `showPatchToolStripMenuItem`, `showGitWordColoringToolStripMenuItem`, `showDifftasticToolStripMenuItem`), `toolStripSeparator2`, `treatAllFilesAsTextToolStripMenuItem`, `automaticContinuousScrollToolStripMenuItem`, `findToolStripMenuItem` (Ctrl+F semantics via handler), `replaceToolStripMenuItem`, `goToLineToolStripMenuItem`.
- **No unified/side-by-side toggle exists.** There is a `ViewMode` enum (`Editor/ViewMode.cs`) with values `Text, Diff, FixedDiff, Difftastic, RangeDiff, CombinedDiff, Grep, Image`, and a `ViewModeExtension` with helper predicates `IsNormalDiffView`, `IsDiffView`, `IsPartialTextView` (`Editor/ViewModeExtension.cs`). These select which `ITextHighlightService` decorates the single `TextEditorControl` (see below) and which toolbar/menu items are shown — there is no side-by-side (two-pane) diff mode; all diff rendering is unified/inline text with colored margins, or the external "Difftastic" tool output, or an image preview (`PictureBox`).
- **Key named controls and roles**:
  - `internalFileViewer` : `FileViewerInternal` — hosts the actual `ICSharpCode.TextEditor.TextEditorControl`.
  - `PictureBox` : shown instead of `internalFileViewer` for binary/image diffs (`FileViewer.cs:210-211` sets `internalFileViewer.Visible = true` for the "cannot view image" fallback text, otherwise `PictureBox` displays the image).
  - `_NO_TRANSLATE_lblShowPreview` : shown for very large files (>5 MB) instead of loading content immediately; clicking it triggers preview load.
  - `encodingToolStripComboBox` : encoding selector, populated from `AppSettings.AvailableEncodings.Values.Select(e => e.EncodingName)` in `OnRuntimeLoad` (`FileViewer.cs:919-925`), width auto-resized via `ResizeDropDownWidth(minWidth:50, maxWidth:250)`.
- **Behavioral/layout notes**:
  - `Font = AppSettings.FixedWidthFont` is applied to the whole viewer on load (`FileViewer.cs:919-920`).
  - `SetVisibilityDiffContextMenu(ViewMode)` (`FileViewer.cs:978-1042`) is the single source of truth for which menu/toolbar items appear for a given mode — e.g. stage/unstage/reset-selected-lines items only when `SupportLinePatching` and depending on whether the content is from the git index; copy-patch/new/old-version items only for `Patch` diff-appearance; whitespace-ignore items only for modifiable diff views (not `FixedDiff`/`Difftastic`); diff-appearance submenu only for `Diff`/`Difftastic`.
  - `SetGitBlameGutter` (`FileViewer.cs:371-381`) turns on `ShowGutterAvatars` and feeds blame entries into the margin (see `BlameAuthorMargin` below) — used by the Blame view, not by Commit.

#### FileViewerInternal (`Editor/FileViewerInternal.cs` + `.Designer.cs` + `.resx`)
- **Kind / Default size / Dock/Anchor**: `UserControl` wrapping a single child, `Size = new Size(757, 519)`, `Margin = Padding(0)`.
- **Layout structure**: one control only — `TextEditor : ICSharpCode.TextEditor.TextEditorControl` (`Dock = Fill`, `Location=(0,0)`, `Size=(757,519)`, `IsReadOnly=false` by default) (`FileViewerInternal.Designer.cs:30-40`). This is the actual syntax-highlighting host (SharpDevelop/ICSharpCode.TextEditor control), reused for plain text, diffs, patches, blame, and grep results.
- **Line numbers / margins**: rendered via custom `AbstractMargin` subclasses added to the `TextEditorControl`'s `TextArea`:
  - `DiffViewerLineNumberControl` (`Editor/Diff/DiffViewerLineNumberControl.cs:1-181`) — draws either one or two number columns (`_showLeftColumn` flag) side-by-side within a single margin area to show old-file/new-file line numbers for a unified diff; width is computed from `MaxLineNumber` digit count (`Width` getter, lines 26-36); background/foreground colors come from the highlighting strategy's `"LineNumbers"`/`"LineNumberSelected"` color entries.
  - `BlameAuthorMargin` (`Editor/BlameAuthorMargin.cs:1-30+`) — draws per-line author avatar/age-bucket marker in the gutter for the Blame view; `Width = LineHeight + AgeBucketMarkerWidth + 2dpi`; toggled via `IsVisible`.
- **Syntax highlighting host**: `GitHighlightingStrategyBase` and related strategies (`CommitMessageHighlightingStrategy`, `RebaseTodoHighlightingStrategy`) plug into the `TextEditorControl`'s highlighting engine; diff-specific coloring is applied by `ITextHighlightService` implementations under `Editor/Diff/` (`DiffHighlightService`, `CombinedDiffHighlightService`, `PatchHighlightService`, `RangeDiffHighlightService`, `GrepHighlightService`, `DifftasticHighlightService`, `TextHighlightService`) which post-process line segments (`LineSegmentGetter`, `Segment`, `HighlightInfo`, `DiffLineInfo`/`DiffLinesInfo`/`DiffLineType`) to color add/remove/context lines and word-level diffs (`AnsiEscapeUtilities` handles ANSI-colored `git` output, e.g. for Difftastic).
- **Encoding selector**: not part of `FileViewerInternal`; it lives one level up, on `FileViewer.fileviewerToolbar` (`encodingToolStripComboBox`, see above) and is applied to the underlying document/text loader.
- **View mode toggle**: none in `FileViewerInternal`/`TextEditorControl` itself; `ViewMode` (see FileViewer section) is passed into `SetText(...)` and only changes which highlight service + margins + menu items are active, not a two-pane layout.
- **Continuous scroll**: `ContinuousScrollEventManager` (`Editor/ContinuousScrollEventManager.cs`) supports an "automatic continuous scroll" feature toggled via `automaticContinuousScrollToolStripMenuItem`, letting the viewer auto-advance to the next file/diff hunk when scrolling past the end.

#### Supporting editor dialogs
- **FindAndReplaceForm** (`Editor/FindAndReplaceForm.Designer.cs`/`.cs`) — modal Find/Replace dialog invoked from `findToolStripMenuItem`/`replaceToolStripMenuItem`.
- **FormGoToLine** (`Editor/FormGoToLine.Designer.cs`/`.cs`) — small modal dialog invoked from `goToLineToolStripMenuItem`, prompting for a line number and calling `internalFileViewer.GoToLine`.
- **FormFindInCommitFilesGitGrep** (`Editor/FormFindInCommitFilesGitGrep.Designer.cs`/`.cs`) — a `git grep`-across-commit-files search dialog whose results are rendered through the `FileViewer` using `ViewMode.Grep` and `GrepHighlightService`.

---

### 4. SpellChecker/ (EditNetSpell — the commit-message textbox)

#### EditNetSpell (`SpellChecker/EditNetSpell.Designer.cs` + `.cs` + `.resx`)
- **Kind / Default size / Dock/Anchor**: `UserControl`, `Size = new Size(386, 336)`, `Margin = Padding(0)`, `AutoScaleMode = Inherit` (`EditNetSpell.Designer.cs:90-96`). This is the `Message` control in `FormCommit`.
- **Layout structure**:
  ```
  EditNetSpell (386x336)
  ├─ TextBox : RichTextBox (Dock=Fill, BorderStyle=None, AcceptsTab=true, DetectUrls=false,
  │            WordWrap=false, ContextMenuStrip=SpellCheckContextMenu, Size=(386,336))
  └─ AutoComplete : ListBox (BorderStyle=FixedSingle, Sorted=true, Visible=false,
                     Location=(167,243), Size=(120,92) [default — repositioned dynamically])
  ```
  Non-visual components: `SpellCheckContextMenu` (ContextMenuStrip, built dynamically on `Opening`), `SpellCheckTimer` (Interval=250ms, drives background spell-check passes), `AutoCompleteTimer` (Interval=200ms, debounces autocomplete popup refresh while typing), `AutoCompleteToolTip` + `AutoCompleteToolTipTimer` (Interval=2000ms, shows "AutoComplete is not available yet…" hint tooltip while word list is still being built).
- **Context menu / spelling-suggestions behavior**: `SpellCheckContextMenu` starts with only a placeholder separator in the Designer (`EditNetSpell.Designer.cs:29-35`); on every `Opening` event it is fully rebuilt by `SpellCheckContextMenuOpening` (`EditNetSpell.cs:536-579`), in this order:
  1. `AddWordSuggestions(pos)` (`EditNetSpell.cs:330-360`) — if the word under the caret fails `_spelling.TestWord()`, runs `_spelling.Suggest()` (NetSpell) and adds up to `MaxSuggestions = 5` bold-font `ToolStripMenuItem`s, one per suggestion, each replacing the misspelled word when clicked (`SuggestionToolStripItemClick`).
  2. Standard edit items: `Cut`, `Copy`, `Paste`, `Delete`, `Select All`.
  3. Separator.
  4. `AddDictionaries()` — a "Dictionary" submenu listing available spell-check dictionaries plus "None", with a checkmark on the active one; selecting one updates `Settings.Detached().Dictionary`.
  5. Separator.
  6. "Mark ill-formed lines" checkable item (`AppSettings.MarkIllFormedLinesInCommitMsg`).
  7. "Provide auto-completion" checkable item (`AppSettings.ProvideAutocompletion`), toggling `ToggleAutoCompletion()`.
  8. `ContextMenuPopulating` event is raised last, letting `FormCommit` append its own entry ("Add selection to commit message").
  - Misspelled words are also underlined inline in the `RichTextBox` (red squiggle via native RTF/GDI drawing) as a background pass driven by `SpellCheckTimer`, rather than via a separate toolbar.
- **Autocomplete popup layout/behavior** (`EditNetSpell.cs:1014-1121`): `UpdateOrShowAutoComplete(calledByUser)` computes the word at the caret (`GetWordAtCursor`), filters the merged provider word list (see §5) with `AutoCompleteWord.Matches`, and:
  - If the provider list isn't ready yet and the user explicitly invoked autocomplete, shows `AutoCompleteToolTip` near the caret with a "not available yet" message and starts `AutoCompleteToolTipTimer` to auto-hide it.
  - If exactly one match and user-invoked, immediately accepts it (`AcceptAutoComplete`) without showing the list.
  - Otherwise, measures each candidate's rendered text size, computes `height = (count+1) * AutoComplete.ItemHeight` and `width = max word width`, positions the `ListBox` at the text caret's screen position (`GetCursorPosition()`, offset `+2px X`, `+font height Y`), flips to shrink/reposition upward if it would overflow the bottom of `TextBox`, then calls `AutoComplete.SetBounds(...)`, sets `DataSource`, and `Show()`s it — a floating popup list box drawn on top of the text box, not a separate toolbar.
  - Arrow keys / Enter navigate and accept items while `AutoComplete.Visible`; `AutoComplete_Click` also accepts the highlighted item.

#### Supporting spell-checker classes
- `SpellCheckEditControl` (`SpellChecker/SpellCheckEditControl.cs`) — a `NativeWindow` subclass hooking window messages for the underlying rich edit control (used for advanced RTF-level spell-check integration, e.g. custom underline painting).
- `SpellCheckerHelper` (`SpellChecker/SpellCheckerHelper.cs`) — static helpers wiring up the NetSpell dictionary/spelling engine.
- `TextBoxHelper` (`SpellChecker/TextBoxHelper.cs`) — internal static helpers for RichTextBox manipulation (e.g., custom underlines/IME state) used by `EditNetSpell`.
- `WordAtCursorExtractor` (`SpellChecker/WordAtCursorExtractor.cs`) — extracts the current word token under the caret for both spell-check suggestion lookup and autocomplete matching.
- `TextPos` (`SpellChecker/TextPos.cs`) — simple text-position value type used across the above.

---

### 5. AutoCompletion/ (message autocomplete data providers)

These classes supply the *word list* consumed by `EditNetSpell`'s popup (§4); there is no separate visual layout here — the popup UI itself is the `AutoComplete` ListBox inside `EditNetSpell`.

#### IAutoCompleteProvider (`AutoCompletion/IAutoCompleteProvider.cs`)
- Contract: `Task<IEnumerable<AutoCompleteWord>> GetAutoCompleteWordsAsync(CancellationToken)`. `EditNetSpell.AddAutoCompleteProvider(...)` (called from `FormCommit.cs:220-222`) registers one or more implementations; their results are merged (likely lazily combined behind an `AsyncLazy`/`_autoCompleteListTask` in `EditNetSpell.cs`) into the single suggestion pool used by `UpdateOrShowAutoComplete`.

#### AutoCompleteWord (`AutoCompletion/AutoCompleteWord.cs:1-58`)
- Immutable value holding a `Word` plus a precomputed `_camelHumps` string (the concatenation of all upper-case letters in the word, e.g. `"MyClassName"` → `"MCN"`).
- `Matches(typedWord)` returns true if the word starts with the typed text (case-insensitive) **or** the camel-hump abbreviation starts with it — this enables typing `MCN`-style abbreviations to match `MyClassName`.
- Implements `IEquatable<AutoCompleteWord>`/`Equals`/`GetHashCode` based on `Word` for de-duplication when merging multiple providers.

#### CommitAutoCompleteProvider (`AutoCompletion/CommitAutoCompleteProvider.cs`, 174 lines)
- Supplies words scraped from the repository content itself: takes a `Func<GitModule>` accessor and asynchronously scans changed/tracked file names and file contents (identifiers, filenames, paths) to build the candidate word list, so the commit message editor can autocomplete symbol/class/file names relevant to the current change set.

#### CommitMessageMetadataProvider (`AutoCompletion/CommitMessageMetadataProvider.cs:1-19`)
- A lightweight provider supplying autocomplete words derived from commit-message conventions/metadata (e.g. trailer keywords) rather than repository content.

#### AutoCompleteRegexes (`AutoCompletion/AutoCompleteRegexes.cs`, 27 lines)
- Defines the regular expressions used to tokenize source/file content into candidate identifier words for `CommitAutoCompleteProvider` (e.g. splitting camelCase/snake_case identifiers, filtering punctuation).


---

## Part 4: Branch, Tag, Reset, and Quick-Pick Dialogs

### FormCreateBranch (`CommandsDialogs/FormCreateBranch.cs`)

- **Purpose:** Creates a new branch (optionally an orphan branch) at a chosen revision, with an option to check it out immediately.
- **Default size:** `ClientSize = 570x386`, `MinimumSize = 580x425` (set again at runtime to `Width x PreferredMinimumHeight`). `MaximizeBox=false`, `MinimizeBox=false`, `HelpButton=true`. `StartPosition = CenterParent`. Uses the `GitExtensionsDialog` base (MainPanel + ControlsPanel split, `MainPanel.Size=570x354`, `ControlsPanel` docked at `Y=325`, `Size=570x41`).
- **Layout structure:** A 2-column, 6-row `tableLayout` (Dock=Fill, inset 12,12) inside `MainPanel`:
  - Row0: `label1` ("&Branch name") | `BranchNameTextBox` (Dock=Fill)
  - Row1: `lblCreateBranch` ("Create b&ranch at this revision") | `commitPicker` (CommitPickerSmallControl, Dock=Fill)
  - Row2: (col0 empty) | `chkCheckoutAfterCreate` ("Checkout &after create")
  - Row3: `commitSummaryUserControl1` spanning both columns (Dock=Fill, shows selected commit's summary)
  - Row4: `grpOrphan` GroupBox spanning both columns, containing `flowLayoutPanel1` with `chkCreateOrphan` and `chkClearOrphan` side by side
  - `ControlsPanel` (bottom strip) holds `cmdOk` ("&Create branch", anchored top-right, `BranchCreate` icon, image-before-text).
- **Key named controls and roles:**
  - `BranchNameTextBox` – new branch name entry (normalises on Leave if `AppSettings.AutoNormaliseBranchName`).
  - `commitPicker` (`CommitPickerSmallControl`) – picks the base revision; fires `SelectedObjectIdChanged` to refresh the summary control.
  - `commitSummaryUserControl1` – shows summary of the selected revision.
  - `chkCheckoutAfterCreate` – checkbox, default checked.
  - `grpOrphan` (GroupBox "Orphan") containing `chkCreateOrphan` ("Create or&phan") and `chkClearOrphan` ("Clear &working directory and index").
  - `cmdOk` – "Create branch" button, `DialogResult.OK`.
- **Options/checkboxes present:**
  - "Checkout &after create" (`chkCheckoutAfterCreate`, default true).
  - "Create or&phan" (`chkCreateOrphan`) – tooltip: "New branch will have NO parents".
  - "Clear &working directory and index" (`chkClearOrphan`, default true, initially disabled until orphan checked) – tooltip: "Remove files from the working directory and from the index".
- **Validation/behavior notes:** If constructed with a zero/artificial object id on a non-bare repo, `ConfigureForOrphanBranch()` runs: hides `commitPicker`, forces `chkCheckoutAfterCreate` checked+disabled, forces `chkCreateOrphan` checked+disabled, unchecks `chkClearOrphan`, and changes `lblCreateBranch` text to "Creating orphan branch (repository has no commits)" (spanning both columns). Toggling `chkCreateOrphan` disables/enables `commitPicker` and `chkClearOrphan`, and forces checkout-after-create when orphan is selected. On OK: validates a revision is selected (unless orphan), validates branch name is non-empty and passes `Module.CheckBranchFormat`, then runs `git branch`/`CreateOrphan` via `FormProcess`, optionally clears the index/working dir, and updates submodules.

### FormCheckoutBranch (`CommandsDialogs/FormCheckoutBranch.cs`)

- **Purpose:** Checks out an existing local or remote branch, offering how to handle local (uncommitted) changes and how to handle the tracking/local branch when checking out a remote branch.
- **Default size:** `ClientSize = 626x260` (MainPanel `626x219`, ControlsPanel at Y=219 `626x41`). No `MinimumSize` set explicitly in designer. `MaximizeBox=false`, `MinimizeBox=false`, `HelpButton=true`, `StartPosition=CenterParent`.
- **Layout structure:** `tlpnlMain` (1 column, 4 rows, Anchor=Top|Left|Right, inset 12,12, `MainPanel.Padding=14`):
  - Row0: `tlpnlBranches` — a 3-col/2-row table: row0 has `LocalBranch` and `Remotebranch` radio buttons; row1 has `label1` ("&Select branch") | `Branches` ComboBox (autocomplete) | `lbChanges` (grey "-" label, shows change-count hint).
  - Row1: `horLine` (a `Label` styled as `Fixed3D` border acting as a separator line).
  - Row2: `tlpnlRemoteOptions` (2-col table, only relevant/visible when a remote branch is selected — row height set to 0 otherwise via `ApplyLayout()`): `rbResetBranch` ("R&eset local branch with the name:") | `branchName` (ellipsis label showing computed local name); `rbCreateBranchWithCustomName` ("Cr&eate local branch with custom name:") | `txtCustomBranchName`; `rbDontCreate` ("Ch&eckout the commit (in detached head)").
  - Row3: `localChangesGB` GroupBox "Local changes" containing `flpnlLocalOptions` FlowLayoutPanel (non-wrapping) with `rbDontChange` ("Do&n't change"), `rbMerge` ("&Merge"), `rbStash` ("S&tash"), `rbReset` ("&Reset"), `chkSetLocalChangesActionAsDefault` ("Set as &default").
  - `ControlsPanel`: `Ok` button ("&Checkout"), `DialogResult.OK`.
  - `Errors` (`ErrorProvider`) attached to `Branches` combo (icon MiddleLeft) for validation feedback.
- **Key named controls and roles:**
  - `LocalBranch` / `Remotebranch` – radio buttons choosing branch source; toggling repopulates `Branches` and shows/hides `tlpnlRemoteOptions`.
  - `Branches` – ComboBox of branch names (autocomplete suggest-append); validates against known list.
  - `rbResetBranch` / `rbCreateBranchWithCustomName` / `rbDontCreate` – remote-checkout strategy radios.
  - `txtCustomBranchName` – enabled only when `rbCreateBranchWithCustomName` checked; normalises name on Leave.
  - `rbDontChange`/`rbMerge`/`rbStash`/`rbReset` – local-changes handling radios (maps to `LocalChangesAction`).
  - `chkSetLocalChangesActionAsDefault` – persists chosen local-changes action as the app default.
  - `lbChanges` – informational label (grey) updated with change info.
- **Options/checkboxes present:**
  - Local changes group: "Do&n't change", "&Merge", "S&tash", "&Reset" (radio group) + "Set as &default" checkbox.
  - Remote branch group: "R&eset local branch with the name:" / "Cr&eate local branch with custom name:" / "Ch&eckout the commit (in detached head)" (radio group).
- **Validation/behavior notes:** `localChangesGB.Visible = HasUncommittedChanges` — only shown if `Module.IsDirtyDir()` (guarded by `AppSettings.CheckForUncommittedChangesInCheckoutBranch`, otherwise treated as dirty=true/unknown). `ApplyLayout()` dynamically computes absolute row heights and collapses the remote-options row height to 0 unless `Remotebranch.Checked`. `DoDefaultActionOrShow` can skip showing the dialog entirely and perform checkout directly when settings allow (`AlwaysShowCheckoutBranchDlg=false` and no uncommitted changes / default action configured). `Branches_Validating` cross-checks entered text against the known branch list, showing the ErrorProvider icon on invalid entries.

### FormRenameBranch (`CommandsDialogs/FormRenameBranch.cs`)

- **Purpose:** Renames a branch by entering a new name.
- **Default size:** `ClientSize = 484x42`, `MinimumSize = 400x80`. `MaximizeBox=false`, `MinimizeBox=false`, `StartPosition=CenterParent`, `RightToLeft=No`. No HelpButton, no explicit MainPanel/ControlsPanel split (plain `GitExtensionsForm`/simple form, single `tableLayoutPanel1` added directly to `Controls`).
- **Layout structure:** Single-row, 3-column `tableLayoutPanel1` (Dock=Fill): `label1` ("New name", Anchor=Left|Right) | `BranchNameTextBox` (Anchor=Left|Right, 350 wide) | `Ok` button ("Rename", Anchor=Left|Right).
- **Key named controls and roles:**
  - `BranchNameTextBox` – new branch name entry; `Leave` event normalises name via `_branchNameNormaliser` similar to FormCreateBranch.
  - `Ok` – commits the rename (`OkClick`), `AcceptButton`.
- **Options/checkboxes present:** None — single text field + one button.
- **Validation/behavior notes:** All logic lives in a compact single-row layout; no conditional visibility elements observed (only leave-based auto-normalisation of the entered name, matching `AppSettings.AutoNormaliseBranchName`).

### FormDeleteBranch (`CommandsDialogs/FormDeleteBranch.cs`)

- **Purpose:** Deletes one or more local branches (force delete), handling worktree conflicts and unmerged-branch confirmation.
- **Default size:** `ClientSize = 412x91` initially, but `MaximumSize=950x130`, `MinimumSize=420x130` (auto-grows with `Branches` control). `MaximizeBox=false`, `MinimizeBox=false`, `HelpButton=true`, `StartPosition=CenterParent`. MainPanel padding 9, `Size=412x50`; ControlsPanel at Y=50, `Size=412x41`.
- **Layout structure:** `tlpnlMain` (2 col, 2 row, AutoSize, Dock=Fill): `labelSelectBranches` ("Select &branches", Dock=Fill) | `Branches` (`BranchComboBox`, a multi-select dropdown control, Dock=Fill). `ControlsPanel` hosts `Delete` button ("&Delete", Anchor=Top|Right, AcceptButton).
- **Key named controls and roles:**
  - `Branches` (`GitUI.BranchComboBox`) – custom control allowing multi-branch selection (`BranchesToSelect`, `GetSelectedBranches()`, `SetSelectedText()`).
  - `Delete` – triggers `Delete_Click`.
- **Options/checkboxes present:** None visible directly in this dialog (no explicit "force" checkbox) — deletion is always invoked with `force: true` in code (`Commands.DeleteBranch(selectedBranches, force: true)`), but a confirmation dialog is shown for unmerged branches unless `AppSettings.DontConfirmDeleteUnmergedBranch` is set.
- **Validation/behavior notes:**
  - Cannot delete the currently checked-out branch — shows an error MessageBox ("Cannot delete the branch “{0}” which you are currently on.").
  - If any selected branch is unmerged into HEAD (or HEAD is detached / no current branch), shows a suppressible confirmation TaskDialog-style MessageBox ("The selected branch(es) have not been merged into HEAD.\r\nProceed?") with a footnote hint about `reflog`, defaulting to "No".
  - Branches checked out in worktrees are handled specially: branches in the *main* worktree cannot be deleted (shown as a warning MessageBox); branches in *linked* worktrees prompt (via `TaskDialog`) to delete the worktree directory and branch together (Yes/No, default No); stale/deleted worktree entries trigger a `worktree prune` before deletion proceeds.

### FormDeleteRemoteBranch (`CommandsDialogs/FormDeleteRemoteBranch.cs`)

- **Purpose:** Deletes remote branch(es) from a remote repository and optionally their local tracking branches too.
- **Default size:** `ClientSize=403x139` (`AutoSize=true`), `MinimumSize=403x102`. `MaximizeBox=false`, `MinimizeBox=false`, `HelpButton=true`, `StartPosition=CenterParent`. MainPanel `AutoSize`, `Size=403x102`, Padding 9; ControlsPanel at Y=102, `Size=403x41`.
- **Layout structure:** `tlpnlMain` (2 col, 4 row, AutoSize, Dock=Fill):
  - Row0: `labelSelectBranches` ("Select &branches") | `Branches` (`BranchComboBox`, Anchor=Top|Left|Right)
  - Row1: (col0 empty) | `DeleteRemote` checkbox ("Delete branch(es) from &remote repository")
  - Row2: (col0 empty) | `DeleteLocalTrackingBranch` checkbox ("Delete &local tracking branch (if available)")
  - Row3: (col0 empty) | `_NO_TRANSLATE_labelLocalTrackingBranches` (dynamic label listing tracking-branch deletion candidates)
  - `ControlsPanel`: `Delete` button ("&Delete", initially `Enabled=false`), Anchor=Top|Right.
- **Key named controls and roles:**
  - `Branches` – multi-select remote branch picker; `SelectedValueChanged` re-evaluates tracking-branch candidates.
  - `DeleteRemote` – must be checked for Delete button to be enabled (`Delete.Enabled = DeleteRemote.Checked`).
  - `DeleteLocalTrackingBranch` – enabled only if matching local tracking branches exist.
  - `_NO_TRANSLATE_labelLocalTrackingBranches` – free-text label populated at runtime listing up to 8 candidate branches plus "and N more...".
- **Options/checkboxes present:** "Delete branch(es) from &remote repository" (`DeleteRemote`), "Delete &local tracking branch (if available)" (`DeleteLocalTrackingBranch`, disabled when none exist).
- **Validation/behavior notes:** `Delete.Enabled` is gated purely by `DeleteRemote.Checked`; if unmerged remote branches are selected, a Yes/No confirmation MessageBox is shown before deletion (default button = No). After deleting, if `DeleteLocalTrackingBranch.Checked`, it opens `FormDeleteBranch` (`UICommands.StartDeleteBranchDialog`) for the tracking branches. Runs `EnsurePageant` per remote for SSH key handling and fires Before/AfterPush scripts.

### FormCreateTag (`CommandsDialogs/FormCreateTag.cs`)

- **Purpose:** Creates a tag (lightweight or annotated/signed) at a chosen revision, optionally pushing it to a remote.
- **Default size:** `ClientSize=464x245`, `MinimumSize=455x260`. `MaximizeBox=false`, `MinimizeBox=false`, `StartPosition=CenterParent`, `Padding=8`. Plain `GitModuleForm` (no MainPanel/ControlsPanel split — single `tableLayoutPanel2` added to `Controls`).
- **Layout structure:** `tableLayoutPanel2` (2 col, 7 row, Dock=Fill):
  - Row0: `label1` ("Tag name") | `textBoxTagName`
  - Row1: `label3` ("Create tag at this revision") | `commitPickerSmallControl1`
  - Row2: (col0 empty) | `pushTag` checkbox ("Push tag to '{0}'")
  - Row3: (col0 empty) | `annotate` ComboBox (DropDownList: Lightweight/Annotated/Sign default/Sign specific key)
  - Row4: `keyIdLbl` ("Specific Key Id", disabled by default) | `textBoxGpgKey` (disabled by default, MaxLength 16)
  - Row5: `label2` ("Message") | `tagMessage` (`EditNetSpell` rich text box, disabled by default, Anchor all sides, row is `Percent 100`)
  - Row6 (absolute 32): `Ok` button ("Create tag", Anchor=Top|Right, `TagCreate` icon, image-before-text).
  - `ForceTag` checkbox ("Force") is placed with an absolute `Location` (not in the table grid) near the top-right of the annotate row area.
- **Key named controls and roles:**
  - `textBoxTagName` – tag name entry.
  - `commitPickerSmallControl1` – revision picker.
  - `pushTag` – push-to-remote checkbox, label text is a format string filled with the current remote name at load.
  - `annotate` – selects tag kind (lightweight/annotated/sign default GPG/sign specific GPG key); `SelectedIndexChanged` toggles `keyIdLbl`/`textBoxGpgKey`/`tagMessage` enabled state.
  - `textBoxGpgKey` – specific GPG key id (enabled only for "Sign with specific GPG").
  - `tagMessage` – annotation/tag message editor (enabled for annotated/signed tags).
  - `ForceTag` – force-create/overwrite existing tag.
- **Options/checkboxes present:** "Push tag to '{0}'" (`pushTag`), "Force" (`ForceTag`); `annotate` combo offers 4 modes: "Lightweight tag", "Annotated tag", "Sign with default GPG", "Sign with specific GPG".
- **Validation/behavior notes:** `keyIdLbl`/`textBoxGpgKey` are enabled only when "Sign with specific GPG" is chosen; `tagMessage` (and implicitly the message row) is enabled only for annotated/signed tag kinds. Requires a selected revision (else shows "Select 1 revision to create the tag on."). `pushTag` defaults its text/remote to the current remote (falls back to "origin").

### FormDeleteTag (`CommandsDialogs/FormDeleteTag.cs`)

- **Purpose:** Deletes a tag locally, and optionally from selected remote(s).
- **Default size:** `ClientSize=454x172`. `MaximizeBox=false`, `MinimizeBox=false`, `StartPosition=CenterParent`. Plain form, controls added directly (no MainPanel split).
- **Layout structure:** Absolute-positioned controls (no table layout) plus a bottom `flowLayoutPanel1` (Dock=Bottom):
  - `label1` ("Select tag") at (7,15); `Tags` ComboBox (autocomplete) at (126,12); `Ok` button ("Delete") at (369,10), Anchor=Top|Right.
  - `label2` ("This will delete the selected tag from the (local) repository.") at (7,52).
  - `deleteTag` checkbox ("Delete tag also from the following remote(s):") at (10,81).
  - `remotesComboboxControl1` (`RemotesComboboxControl`, single-select) at (10,106), enabled/relevant when `deleteTag` checked.
  - `flowLayoutPanel1` (bottom strip) contains `gotoUserManualControl1` (help-link control) and `label3` ("(includes information about deleting tags which are already pushed)").
- **Key named controls and roles:**
  - `Tags` – tag-name combo box to select which tag to delete.
  - `deleteTag` – gate checkbox enabling remote-deletion.
  - `remotesComboboxControl1` – picks remote(s) to also delete the tag from.
  - `gotoUserManualControl1` – opens documentation manual section "delete-tag"/"tag".
- **Options/checkboxes present:** "Delete tag also from the following remote(s):" (`deleteTag`) — only one checkbox; the actual local delete is implicit/unconditional via the `Ok` ("Delete") button.
- **Validation/behavior notes:** `deleteTag_CheckedChanged` presumably toggles enabled state of `remotesComboboxControl1` (per naming/wiring). The manual-link control conditionally routes to help content about tags that are already pushed.

### FormCheckoutRevision (`CommandsDialogs/FormCheckoutRevision.cs`)

- **Purpose:** Checks out an arbitrary revision (commit/tag/etc.), optionally forcing discard of local changes.
- **Default size:** `ClientSize=481x131`, `MinimumSize=460x125`. `MaximizeBox=false`, `MinimizeBox=false`, `StartPosition=CenterParent`. Uses `MainPanel` (`Size=481x90`) + `ControlsPanel` (Y=90, `Size=481x41`).
- **Layout structure:** `tableLayoutPanel1` (2 col, 3 row, Dock=Fill, inset 12,12):
  - Row0: `label2` ("Checkout this &revision") | `commitPickerSmallControl1` (AutoSize)
  - Row1: (col0 empty) | `Force` checkbox ("&Force (reset local changes)")
  - Row2: percent-100 filler row.
  - `ControlsPanel`: `OkCheckout` button ("&Checkout", Anchor=Right, `Checkout` icon, image-before-text, AcceptButton).
- **Key named controls and roles:**
  - `commitPickerSmallControl1` – revision selector; exposed via `SetRevision(commitHash)`.
  - `Force` – when checked, checkout uses `LocalChangesAction.Reset` instead of default (0).
  - `OkCheckout` – triggers `OkClick`.
- **Options/checkboxes present:** "&Force (reset local changes)" (`Force`) — the only option.
- **Validation/behavior notes:** Requires a selected revision (else error MessageBox "Select 1 revision to checkout."). Runs Before/AfterCheckout scripts via `ScriptsRunner`; updates submodules if the checked-out object differs from the previous HEAD.

### FormMergeBranch (`CommandsDialogs/FormMergeBranch.cs`)

- **Purpose:** Merges a selected branch into the current branch, with fast-forward/merge-commit strategy and advanced merge options (strategy, squash, no-commit, log messages, custom message).
- **Default size:** `ClientSize=772x460` (`AutoSize=true`, `AutoSizeMode=GrowAndShrink`), `MinimumSize=478x380`. `FormBorderStyle=FixedDialog`, `MaximizeBox=false`, `MinimizeBox=false`, `StartPosition=CenterParent`. No HelpButton in designer but there is a `strategyHelp` link.
- **Layout structure:** Root `tableLayoutPanel1` (2 col, 2 row, Dock=Fill):
  - Row0: `helpImageDisplayUserControl1` (left column, spans 2 rows, shows merge diagrams `HelpCommandMerge`/`HelpCommandMergeFastForward`, hover swaps image) | `groupBox1` ("Merge", right column) containing `tableLayoutPanel2`.
  - Row1: `Ok` button ("&Merge", Anchor=Bottom|Right).
  - Inside `groupBox1` → `tableLayoutPanel2` (2 col, 7 row):
    - Row0: `label2` ("Merge branch") | `Branches` (`BranchComboBox`)
    - Row1: `Currentbranch` ("Into current branch") | `currentBranchLabel` (bold, shows actual current branch name, "?" placeholder)
    - Row2: `fastForward` radio ("Keep a single branch line if possible (fast forward)", default checked, spans both cols)
    - Row3: `noFastForward` radio ("Always create a new merge commit", spans both cols)
    - Row4: `noCommit` checkbox ("Do not commit", spans both cols)
    - Row5: `advanced` checkbox ("Show advanced options", spans both cols)
    - Row6: `advancedPanel` (spans both cols, visibility toggled by `advanced.Checked`) — a nested 2-col table:
      - `NonDefaultMergeStrategy` checkbox ("Use non-default merge strategy") | `flowLayoutPanel1` containing `_NO_TRANSLATE_mergeStrategy` combo (resolve/recursive/octopus/ours/subtree, hidden until enabled) and `strategyHelp` LinkLabel (hidden until enabled)
      - `squash` checkbox ("Squash commits", spans both cols)
      - `allowUnrelatedHistories` checkbox ("Allow unrelated histories", spans both cols)
      - `addLogMessages` checkbox ("Add log messages") | `nbMessages` `NumericUpDown` (default 20, enabled only when addLogMessages checked)
      - `addMergeMessage` checkbox ("Specify merge message", spans both cols)
      - `mergeMessage` multiline `TextBox` (spans both cols, enabled only when `addMergeMessage` checked)
- **Key named controls and roles:** `Branches` (branch to merge), `fastForward`/`noFastForward` (radio pair controlling `--ff`/`--no-ff`), `noCommit` (`--no-commit`), `advanced` (show/hide `advancedPanel`), `NonDefaultMergeStrategy` + `_NO_TRANSLATE_mergeStrategy` + `strategyHelp` (custom `-s` strategy and its git-scm help link), `squash` (`--squash`), `allowUnrelatedHistories` (`--allow-unrelated-histories`), `addLogMessages` + `nbMessages` (`--log=N`), `addMergeMessage` + `mergeMessage` (`-m` custom message).
- **Options/checkboxes present:** "Always create a new merge commit" / "Keep a single branch line if possible (fast forward)" (radio pair), "Do not commit", "Show advanced options", and inside advanced: "Use non-default merge strategy", "Squash commits", "Allow unrelated histories", "Add log messages", "Specify merge message".
- **Validation/behavior notes:** `advancedPanel.Visible = advanced.Checked` (toggle handler `advanced_CheckedChanged`). `nbMessages.Enabled = addLogMessages.Checked`. `mergeMessage.Enabled = addMergeMessage.Checked`. `noCommit.Checked` initialised from `AppSettings.DontCommitMerge`; `noFastForward.Checked` initialised from repo's effective `NoFastForwardMerge` setting; `addLogMessages`/`nbMessages` initialised from `DetailedSettings.AddMergeLogMessages`/`MergeLogMessagesCount`; `advanced.Checked` initialised from `AppSettings.AlwaysShowAdvOpt`. `helpImageDisplayUserControl1.Visible = !AppSettings.DontShowHelpImages`.

### FormResetChanges (`CommandsDialogs/FormResetChanges.cs`)

- **Purpose:** Confirms resetting (discarding) uncommitted changes, optionally also deleting new (untracked) files/directories; returns `Cancel`/`Reset`/`ResetAndDelete`.
- **Default size:** `ClientSize=460x121` (`AutoSize=true`). `MinimizeBox=false` (no `MaximizeBox` override, `CancelButton=btnCancel`, `AcceptButton=btnCancel`!). `StartPosition=CenterParent`. `Padding=8,8,0,0`. Plain `GitExtensionsForm`, no MainPanel split.
- **Layout structure:** Controls added directly, mostly `Dock`-based stacking from top:
  - `txtMessage` – borderless, read-only, multiline `TextBox` filling the client area minus bottom docked controls; shows the confirmation text ("Are you sure you want to reset your changes?" by default, replaceable via constructor).
  - `lblDeleteHint` (Dock=Bottom) – "This will delete any uncommitted work."
  - `cbDeleteNewFilesAndDirectories` (Dock=Bottom) – "Also delete &new files and/or directories" checkbox.
  - `flowLayoutPanel1` (Dock=Bottom, FlowDirection=RightToLeft) containing `btnCancel` ("&Cancel", `DialogResult.Cancel`) and `btnReset` ("R&eset").
- **Key named controls and roles:** `txtMessage` (dynamic confirmation text, can auto-resize the form to fit long messages up to 3/4 of the screen), `cbDeleteNewFilesAndDirectories` (delete new/untracked files toggle), `btnReset`/`btnCancel` (result buttons).
- **Options/checkboxes present:** "Also delete &new files and/or directories" (`cbDeleteNewFilesAndDirectories`).
- **Validation/behavior notes:** Checkbox is force-set and disabled in two special cases: if there are **no existing (modified) files** (only new files), it's forced checked+disabled; if there are **no new files** (only existing/modified files), it's forced unchecked+disabled; only enabled for user choice when there's a mix of both. When a custom `confirmationMessage` is supplied, the form dynamically resizes (`txtMessage.PreferredSize`) clamped to 3/4 of the working-area screen size, and toggles scrollbars/word-wrap depending on whether the message contains newlines.

### FormCompareToBranch (`CommandsDialogs/FormCompareToBranch.cs`)

- **Purpose:** Lets the user pick a branch to compare a given commit against (diff/compare tool entry point).
- **Default size:** `ClientSize=434x110` (`AutoSize=true`, `AutoSizeMode=GrowAndShrink`). `MinimizeBox=false`, `MaximizeBox=false` (set in code, not designer), `ShowInTaskbar=false` (code), `SizeGripStyle=Hide`. `StartPosition` not explicitly set in designer (defaults apply since no MainPanel — plain form). 
- **Layout structure:** Two controls added directly to `Controls` (no table layout): `branchSelector` (`BranchSelector` custom control, AutoSize, Margin=8, at (8,8)) and `btnCompare` ("Compare", Anchor=Right, AutoSize, at (358,80)).
- **Key named controls and roles:**
  - `branchSelector` (`UserControls.BranchSelector`) – encapsulated branch-picker control; initialized with `remote:true` and the commit to compare (`CommitToCompare`).
  - `btnCompare` – confirms selection (`AcceptButton`), sets `BranchName` and `DialogResult.OK`.
- **Options/checkboxes present:** None (no checkboxes; branch selection UI is entirely inside `branchSelector`).
- **Validation/behavior notes:** `btnCompare_Click` only proceeds if `branchSelector.SelectedBranchName` is non-blank; otherwise refocuses `branchSelector`. On `Activated`, focus is forced onto `branchSelector`.

### FormSelectMultipleBranches (`HelperDialogs/FormSelectMultipleBranches.cs`, under `GitUI/HelperDialogs`)

- **Purpose:** Presents a checklist of branches for multi-selection (used e.g. by "select multiple branches" pickers).
- **Default size:** `ClientSize=263x252`, `MinimumSize=200x200`. `StartPosition=CenterParent`. No explicit `MaximizeBox`/`MinimizeBox`/`FormBorderStyle` override (defaults to sizable with both boxes).
- **Layout structure:** Absolute positioning, no MainPanel:
  - `selectBranchesLabel` ("Select branches") at (12,9).
  - `Branches` (`CheckedListBox`, Anchor=all sides, `CheckOnClick=true`, `ColumnWidth=250`, switches to `MultiColumn=true` if >350 items) at (12,32), `Size=239x166`.
  - `okButton` ("OK", Anchor=Bottom|Right) at (176,223).
- **Key named controls and roles:** `Branches` – checklist of `IGitRef` items (`DisplayMember=Name`); `SelectBranch(name)` pre-checks a given branch; `GetSelectedBranches()` returns all checked items. `okButton` simply closes the form.
- **Options/checkboxes present:** Each branch row is itself a checkbox item in the `CheckedListBox` (no separate named checkboxes).
- **Validation/behavior notes:** No validation logic beyond closing on OK; multi-column mode auto-enables for very large branch lists (>350) to avoid an overly tall list.

### FormChooseCommit (`HelperDialogs/FormChooseCommit.cs`, under `GitUI/HelperDialogs`)

- **Purpose:** Full revision-grid picker dialog for choosing a single commit (optionally restricted to the current branch, optionally showing artificial/uncommitted entries), with quick parent-navigation links and a "Go to commit" shortcut.
- **Default size:** `ClientSize=1105x515`. No `MinimizeBox`/`MaximizeBox`/`FormBorderStyle` overrides visible (large, resizable dialog by default). `StartPosition=CenterParent`. `AutoScaleDimensions=120F,120F` (larger baseline DPI than most other dialogs in this batch).
- **Layout structure:** `tableLayoutPanel1` (3 col, 2 row, Dock=Fill):
  - Row0 (Percent 100%, spans all 3 cols): `revisionGrid` (`RevisionGridControl`, Anchor=all sides, `DoubleClickDoesNotOpenCommitInfo=true`, `MultiSelect=false`).
  - Row1 (Absolute 41px): col0 = `flowLayoutPanel1` containing `label1` ("Find specific commit:") and `buttonGotoCommit` ("Go to commit..."); col1 = `flowLayoutPanelParents` containing `labelParents` ("Parent(s):"), `linkLabelParent`, `linkLabelParent2` (sha links, visibility toggled per selection); col2 (Absolute 153px) = `btnOK` ("OK", Anchor=Bottom|Right, `AcceptButton`, `DialogResult.OK`).
- **Key named controls and roles:**
  - `revisionGrid` – the main commit list/graph; `SelectionChanged` drives `SelectedRevision` and parent-link visibility; `DoubleClickRevision` accepts the dialog immediately.
  - `buttonGotoCommit` – invokes `revisionGrid.MenuCommands.GotoCommitExecute()` (opens `FormGoToCommit`).
  - `linkLabelParent` / `linkLabelParent2` – clickable links to jump the grid selection to parent commit #1/#2 (`Tag` holds the `ObjectId`); second link only visible for merge commits (2 parents).
  - `btnOK` – confirms selection when exactly one revision is selected.
- **Options/checkboxes present:** None (no checkboxes/radios) — a pure list/grid-picker dialog.
- **Validation/behavior notes:** `labelParents`/`linkLabelParent`/`linkLabelParent2` are only visible when exactly one commit is selected (`singleCommitSelected`); `flowLayoutPanelParents.Visible = SelectedRevision.HasParent`; the second parent link is hidden unless the commit has 2+ parents. Clicking a parent link that isn't visible in the current (filtered) grid shows `MessageBoxes.RevisionFilteredInGrid`.

### FormQuickGitRefSelector (`UserControls/RevisionGrid/FormQuickGitRefSelector.cs`)

- **Purpose:** A borderless popup quick-picker for selecting a git ref (branch/remote/tag) to Rename/Delete/Select, grouped with separator headers per ref type ("local"/"remote"/"tag").
- **Default size:** Base class `FormQuickItemSelector` designer: `ClientSize=279x146` but this is dynamically resized at runtime based on content (see below). `FormBorderStyle=None`, `StartPosition=Manual` (positioned programmatically, e.g. near the invoking control), `DoubleBuffered=true`, `Padding=2,2,2,0`.
- **Layout structure (inherited from `FormQuickItemSelector`):** `lbxRefs` (`ListBox`, top-left at (2,2)) showing formatted ref names, and `flowLayoutPanel1` (Dock=Bottom, FlowDirection=RightToLeft) containing `btnAction` (dynamic caption: "Rename"/"Delete"/"Select", `AcceptButton`, `DialogResult.OK`).
- **Key named controls and roles:** `lbxRefs` (inherited, `DisplayMember=Label`) – lists `ItemData(label, item)` entries: non-selectable separator/header rows (e.g. "local ――――――――――――――――――") followed by selectable ref names grouped as heads, then remotes, then tags. `btnAction` – inherited action button whose text is set per the `QuickAction` (Rename/Delete/Select).
- **Options/checkboxes present:** None — pure list-select popup, no checkboxes.
- **Validation/behavior notes:** `SelectedRef` exposes the chosen `IGitRef` (via base `SelectedItem`). List starts pre-selected at index 1 (skipping the first separator) when items exist. Double-clicking a list item performs the default action (calls `AcceptButton.PerformClick()`). Escape key cancels (handled in base `ProcessCmdKey`). The list/box auto-sizes width to the longest item (capped) and height to at most `MaxVisibleItemsWithoutScroll` (8) items before scrolling; the form itself is resized to fit exactly.

### FormQuickItemSelector (`UserControls/RevisionGrid/FormQuickItemSelector.cs`, base class)

- **Purpose:** Generic borderless popup base class for quick single-item selection from a computed list (parent of `FormQuickGitRefSelector` and `FormQuickStringSelector`).
- **Default size:** Same as above — `ClientSize=279x146` (Designer default), but `Init()` recalculates and sets `Size` based on `lbxRefs.Width/Height` + padding + button flow panel height. `FormBorderStyle=None`, `StartPosition=Manual`.
- **Layout structure:** `lbxRefs` (ListBox) + `flowLayoutPanel1` (Dock=Bottom, RightToLeft) hosting `btnAction`. Identical control tree to `FormQuickGitRefSelector` since that subclass reuses this designer file's `InitializeComponent`.
- **Key named controls and roles:** `lbxRefs` – generic item list (`ItemData.Label`/`ItemData.Item`); `btnAction` – action confirm button, caption supplied via `Init(items, buttonText, selectedIndex)`.
- **Options/checkboxes present:** None.
- **Validation/behavior notes:** If `Init` is called with zero items, the dialog immediately sets `DialogResult.Cancel` and closes without showing. `ProcessCmdKey` intercepts Escape to cancel/close. Double-click on the list performs the accept button's click.

### FormQuickStringSelector (`UserControls/RevisionGrid/FormQuickStringSelector.cs`)

- **Purpose:** Thin subclass of `FormQuickItemSelector` for quick-picking a plain string from a list (alphabetically sorted), exposing `SelectedString`.
- **Default size:** Inherits `FormQuickItemSelector` sizing/behavior entirely (no separate `.Designer.cs`/`.resx` — it has no own designer file; only `FormQuickGitRefSelector`'s designer/resx exist and are shared via the base `InitializeComponent`).
- **Layout structure:** Identical to the base class (`lbxRefs` + `btnAction` in bottom flow panel); no additional controls.
- **Key named controls and roles:** No new controls; `Init(IReadOnlyList<string> strings)` builds `ItemData(s, s)` entries sorted alphabetically and calls base `Init` with button text "Select".
- **Options/checkboxes present:** None.
- **Validation/behavior notes:** Same cancel-on-empty-list and Escape-to-cancel behavior as the base class.

### FormGoToCommit (`CommandsDialogs/BrowseDialog/FormGoToCommit.cs`)

- **Purpose:** Navigates directly to a commit by typed expression (hash/partial hash/rev-parse expression) or by picking a tag/branch from dropdowns.
- **Default size:** `ClientSize=604x302`, `MinimumSize=620x340`. `MaximizeBox=false`, `MinimizeBox=false`, `SizeGripStyle=Hide`, `StartPosition=CenterParent`. Plain form, controls added directly (no MainPanel split).
- **Layout structure:** Absolute positioning:
  - `label1` ("Commit expression:") at (12,17); `textboxCommitExpression` (Anchor=Top|Left|Right) at (155,13), width 360.
  - `goButton` ("Go", Anchor=Top|Right, `AcceptButton`, `DialogResult.OK`) at (521,10).
  - `groupBox1` ("Help", Anchor=Top|Left|Right) at (45,43), containing `label2` (multi-line examples text: complete/partial hash, tag name, branch name) and `linkGitRevParse` ("More see git-rev-parse", opens git-scm docs).
  - `label3` ("Go to tag:") at (12,219); `comboBoxTags` (Anchor=Top|Left|Right, autocomplete, async-loaded) at (155,216).
  - `label4` ("Go to branch:") at (12,261); `comboBoxBranches` (Anchor=Top|Left|Right, autocomplete, async-loaded) at (155,258).
- **Key named controls and roles:**
  - `textboxCommitExpression` – free-form commit expression entry; auto-populated from clipboard on load if it parses to a valid revision.
  - `comboBoxTags` / `comboBoxBranches` – async-loaded (`AsyncLoader`) dropdowns of up to 1000 tags/branches; show "Loading data..." placeholder while populating.
  - `goButton` – confirms and closes with `DialogResult.OK`.
  - `linkGitRevParse` – opens external help link.
- **Options/checkboxes present:** None — three alternative input mechanisms (text expression, tag combo, branch combo), no checkboxes.
- **Validation/behavior notes:** `SetSelectedRevisionByFocusedControl` determines which of the three inputs currently "supplies" the revision based on control focus; selecting a tag/branch via `SelectionChangeCommitted` or pressing Enter in either combo immediately calls `Go()` (closes dialog). `ValidateAndGetSelectedObjectId()` uses `Module.RevParse` and can return a zero id if invalid (caller must handle failure). Async loaders are cancelled on form close.

### FormGoToLine (`Editor/FormGoToLine.cs`, under `GitUI/Editor`)

- **Purpose:** Simple numeric prompt to jump to a specific line number in the diff/file viewer.
- **Default size:** `ClientSize=237x91`. No `MaximizeBox`/`MinimizeBox`/`FormBorderStyle` override visible (defaults apply — normal resizable/min-max-box form since neither is explicitly disabled, but no code shows resizing intent for such a tiny form). `StartPosition=CenterParent`.
- **Layout structure:** Controls added directly (no MainPanel):
  - `lineLabel` ("Line number") at (12,9), AutoEllipsis, AutoSize.
  - `_NO_TRANSLATE_LineNumberUpDown` (`NumericUpDown`, `ImeMode=Off`, Minimum=1, default Value=1) at (15,25), `Size=210x23`.
  - `okBtn` ("OK", `DialogResult.OK`) at (40,56); `cancelBtn` ("Cancel", `DialogResult.Cancel`) at (121,56).
- **Key named controls and roles:** `_NO_TRANSLATE_LineNumberUpDown` – the line number input; `GetLineNumber()` reads its value; `SetMaxLineNumber(max)` sets `Maximum` and appends "(1 - {max}):" to the label text. `okBtn`/`cancelBtn` – standard OK/Cancel.
- **Options/checkboxes present:** None.
- **Validation/behavior notes:** On load, the numeric field's text is fully selected for quick overtype (`Select(0, length)`). The label's range hint text is only added when `SetMaxLineNumber` is called by the caller (not by default).

### FormRevisionFilter (`UserControls/RevisionGrid/FormRevisionFilter.cs`, under `GitUI/UserControls/RevisionGrid`)

- **Purpose:** Configures a rich set of revision-grid filter criteria (date range, author/committer/message/diff-content text, path filter, branch filter, commit limit, and several boolean display toggles like reflog/current-branch-only/merge-commit-hiding/simplify-by-decoration/full-history/simplify-merges).
- **Default size:** `ClientSize=408x527`. `FormBorderStyle=FixedDialog`, `MaximizeBox=false`, `MinimizeBox=false`, `StartPosition=CenterParent`. Uses `MainPanel`(`Size=408x483`)/`ControlsPanel` (Y=483, `Size=408x39`) split.
- **Layout structure:** `tableLayoutPanel1` (Dock=Fill, inset 12,12, `Size=384x459`) — a 3-column grid (label | small checkbox | value control) with one filter criterion per row, in this top-to-bottom order:
  1. `_NO_TRANSLATE_lblSince` ("Since") | `SinceCheck` (tiny 14x14 checkbox) | `Since` (`DateTimePicker`)
  2. `_NO_TRANSLATE_lblUntil` ("Until") | `CheckUntil` | `Until` (`DateTimePicker`)
  3. `_NO_TRANSLATE_lblAuthor` ("Author") | `AuthorCheck` | `Author` (`TextBox`)
  4. `_NO_TRANSLATE_lblCommitter` ("Committer") | `CommitterCheck` | `Committer` (`TextBox`)
  5. `_NO_TRANSLATE_lblMessage` ("Message") | `MessageCheck` | `Message` (`TextBox`)
  6. `_NO_TRANSLATE_lblDiffContent` ("Diff contains") | `DiffContentCheck` | `DiffContent` (`TextBox`)
  7. (no label row) `IgnoreCase` checkbox ("&Ignore case") — applies to the text filters above
  8. `_NO_TRANSLATE_lblLimit` ("Limit") | `CommitsLimitCheck` | `_NO_TRANSLATE_CommitsLimit` (`NumericUpDown`, Dock=Left)
  9. `_NO_TRANSLATE_lblPathFilter` ("Path filter") | `PathFilterCheck` | `PathFilter` (`TextBox`)
  10. `ReflogCheck` ("Show &reflog") — full-width toggle row
  11. `CurrentBranchOnlyCheck` ("Show current branch &only") — full-width
  12. `_NO_TRANSLATE_lblBranches` ("Branches") | `BranchFilterCheck` | `BranchFilter` (`TextBox`)
  13. `OnlyFirstParentCheck` ("Show only &first parent") — full-width
  14. `HideMergeCommitsCheck` ("Hide merge commi&ts") — full-width
  15. `SimplifyByDecorationCheck` ("Simplify b&y decoration") — full-width
  16. `FullHistoryCheck` ("Full &history") — full-width
  17. `SimplifyMergesCheck` ("Simplify mer&ges") — full-width
  - `ControlsPanel`: `Ok` button ("OK").
  - A `toolTip` (`ToolTip` component) is present for contextual hints on some of these controls.
- **Key named controls and roles:** Each `*Check` checkbox (`SinceCheck`, `CheckUntil`, `AuthorCheck`, `CommitterCheck`, `MessageCheck`, `DiffContentCheck`, `CommitsLimitCheck`, `PathFilterCheck`, `BranchFilterCheck`) gates whether its adjacent value control's criterion is actually applied to the filter; the corresponding value control (`Since`/`Until` DateTimePickers, `Author`/`Committer`/`Message`/`DiffContent`/`PathFilter`/`BranchFilter` TextBoxes, `_NO_TRANSLATE_CommitsLimit` NumericUpDown) holds the criterion's value.
- **Options/checkboxes present:** Full list — "Ignore case", "Show reflog", "Show current branch only", "Show only first parent", "Hide merge commits", "Simplify by decoration", "Full history", "Simplify merges", plus the 8 gating checkboxes listed above (Since/Until/Author/Committer/Message/DiffContent/CommitsLimit/PathFilter/BranchFilter enable checks).
- **Validation/behavior notes:** The small 14x14 "enable" checkboxes act as per-field on/off toggles rather than being the filter values themselves — each corresponding text/date/numeric control is presumably only "active" in the resulting filter query when its paired checkbox is checked (typical Git Extensions filter-dialog pattern; exact enable/disable wiring lives in the `.cs` partial not fully reproduced here, but the Designer wiring/structure above is exact).

### FormRecentReposSettings (`CommandsDialogs/BrowseDialog/FormRecentReposSettings.cs`)

- **Purpose:** Settings dialog for the "recent repositories" list — configuring history size, top/recent repo splitting, sorting, path-shortening strategy, and anchoring individual repos to Top/Recent/None via a two-pane list view UI.
- **Default size:** `ClientSize=684x361`, `MinimumSize=700x400`. `MaximizeBox=false`, `MinimizeBox=false`, `StartPosition=CenterParent`. Uses `enablePositionRestore: true`. Controls added directly (no MainPanel/ControlsPanel split); bottom `flpnlControls` (Dock=Bottom, `Size=676x34`) holds `Ok` and `Abort` buttons (Anchor=Left|Right each, "OK"/"Cancel").
- **Layout structure:** Two side-by-side panels:
  - Left: `tableLayoutPanel1` (Dock=Left, `Size=350x327`) containing (in order): `hideTopRepositoriesFromRecentList` checkbox ("Hide top repositories from recent repositories list"), `maxRecentRepositories` label ("Maximum number of top repositories") + `_NO_TRANSLATE_maxRecentRepositories` `NumericUpDown`, `lblRecentRepositoriesHistorySize` label ("Maximum number of recent repositories") + `_NO_TRANSLATE_RecentRepositoriesHistorySize` `NumericUpDown`, `sortTopRepos` checkbox ("Sort top repositories alphabetically"), `sortRecentRepos` checkbox ("Sort recent repositories alphabetically"), `shorteningGB` GroupBox ("Shortening strategy") containing radio buttons `dontShortenRB` ("Do not shorten"), `middleDotRB` ("Replace middle part with dots"), `mostSigDirRB` ("The most significant directory"), `comboMinWidthLabel` ("Combobox minimum width (0 = Autosize)") + `comboMinWidthEdit` `NumericUpDown`, and `comboMinWidthNote` (hint label about column width visualisation).
  - Right: `comboPanel` (Dock=Fill, `Size=326x327`) stacked with `panel2` (Dock=Top) containing `TopLabel` ("Top repositories") over `TopLB` (a `ListView`, Dock=Top, `Size=326x121`, single "Header" column, custom-drawn rows via `listView_DrawItem`), then `panel3` (Dock=Top) containing `label1` ("Recent repositories") over `RecentLB` (`ListView`, Dock=Fill, `Size=326x161`).
  - `contextMenuStrip1` (shared by both list views) with items: "Anchor to top repositories" (`anchorToTopReposToolStripMenuItem`), "Anchor to recent repositories" (`anchorToRecentReposToolStripMenuItem`), "Remove anchor" (`removeAnchorToolStripMenuItem`), "Remove from recent repositories" (`removeRecentToolStripMenuItem`) — enabled/disabled per selected repo's current anchor state.
- **Key named controls and roles:** `TopLB`/`RecentLB` – ListViews of repositories (each row tagged with a `RecentRepoInfo`; bold font + red text used to flag anchored/missing-path entries); double-click on either moves the item to the other list (anchors it); `_NO_TRANSLATE_maxRecentRepositories`, `_NO_TRANSLATE_RecentRepositoriesHistorySize`, `comboMinWidthEdit` – numeric settings; `dontShortenRB`/`middleDotRB`/`mostSigDirRB` – mutually exclusive path-shortening strategy; `Ok`/`Abort` – Save & close / discard & close.
- **Options/checkboxes present:** "Hide top repositories from recent repositories list", "Sort top repositories alphabetically", "Sort recent repositories alphabetically"; radio group "Do not shorten" / "Replace middle part with dots" / "The most significant directory".
- **Validation/behavior notes:** `comboMinWidthEdit_ValueChanged` snaps the value to either 0 or at least `MinComboWidthAllowed` (30) depending on direction of change, to avoid degenerate widths; `SetComboWidth()` auto-sizes columns when the min-width is 0, otherwise fixes both list views' single column to the configured width. List items whose repo path no longer exists on disk are rendered in red. The context menu's items are dynamically enabled based on whether the selected repo(s) are already anchored to that state.


---

## Part 5: Remote Operations, Process/Output Log, Repo Hosting Dialogs

### 1. FormPull (`CommandsDialogs/FormPull.cs` + `.Designer.cs` + `.resx`)

- **Purpose:** Pull/fetch/rebase changes from a remote or URL into the current branch.
- **Class:** `public sealed partial class FormPull : GitExtensionsDialog` (uses the shared `GitExtensionsDialog` base with `MainPanel` + `ControlsPanel` split).
- **Default size / resizable / StartPosition:** `ClientSize = 674x525`; `MinimumSize = 690x564`; `MaximizeBox = false`, `MinimizeBox = false` (fixed, non-maximizable, but has a minimum so it can grow); `StartPosition = FormStartPosition.CenterParent`. `AcceptButton = Pull`.
- **Layout structure (reading order):**
  - `MainPanel` (inherited, padding 9) → `MainLayout` (`TableLayoutPanel`, 2 columns: fixed + 100%, Dock=Fill)
    - Column 0: `PanelLeftImage` (`GitUI.Help.HelpImageDisplayUserControl`) — a vertical illustrative image panel (expand/collapse hover showing "fast forward" scenario graphic), `UniqueIsExpandedSettingsId = "Pull"`.
    - Column 1: `PanelRight` (Dock=Fill) → `PanelRightInner` (`TableLayoutPanel`, 1 column, 8 rows) containing, top to bottom:
      1. `GroupPullFrom` ("Pull from") — GroupBox containing:
         - `PullFromRemote` (RadioButton, checked by default, "&Remote")
         - `_NO_TRANSLATE_Remotes` (ComboBox, autocomplete, remote names)
         - `AddRemote` (Button, "Mana&ge remotes", opens `FormRemotes`)
         - `PullFromUrl` (RadioButton, "&URL")
         - `comboBoxPullSource` (ComboBox, disabled unless URL mode, holds URL/path history)
         - `folderBrowserButton1` (`FolderBrowserButton`, browses local path, tied to `comboBoxPullSource`)
      2. `GroupBranch` ("Branch") — GroupBox containing:
         - `lblLocalBranch` / `localBranch` (TextBox) — local branch to create/reset
         - `lblRemoteBranch` / `Branches` (ComboBox) — remote branch to pull; empty = all branches
      3. `GroupMergeOptions` ("Merge options") — GroupBox → `PanelMergeOptions` (FlowLayoutPanel, TopDown) with 3 mutually-exclusive RadioButtons:
         - `Merge` — "&Merge remote branch into current branch" (Merge icon)
         - `Rebase` — "R&ebase current branch on top of remote branch..." (Rebase icon)
         - `Fetch` — "Do not merge, only &fetch remote changes"
      4. `GroupTagOptions` ("Tag options") — GroupBox → `PanelTagOptions` (FlowLayoutPanel, TopDown) with 3 RadioButtons:
         - `ReachableTags` (default checked) — "Follow &tagopt..."
         - `NoTags` — "Fetch &no tag"
         - `AllTags` — "Fetch &all tags"
      5. `Unshallow` (CheckBox, "Do&wnload full history", hidden unless shallow repo)
      6. `Prune` (CheckBox, "&Prune remote branches")
      7. `PruneTags` (CheckBox, "Prune remote branches an&d tags", enabled only when Prune is checked)
  - `ControlsPanel` (bottom bar, inherited) containing left-to-right: `Mergetool` ("&Solve conflicts"), `Stash` ("Stash &changes"), `AutoStash` (CheckBox "Auto stas&h"), spacer label, `Pull` (primary button, Anchor=Right, ArrowDown icon, `DialogResult.OK`).
- **Key named controls and roles:** `PullFromRemote`/`PullFromUrl` (source mode radios), `_NO_TRANSLATE_Remotes` (remote combo), `comboBoxPullSource`/`folderBrowserButton1` (URL/path), `localBranch`, `Branches` (remote branch combo, populated on `BranchesDropDown`), `Merge`/`Rebase`/`Fetch` (mode radios, mutually exclusive via `CheckedChanged`), `ReachableTags`/`NoTags`/`AllTags` (tag fetch mode), `Prune`/`PruneTags`/`Unshallow` (fetch flags), `Mergetool`/`Stash`/`AutoStash`, `Pull` (submit button; text switches to "Fetch" when `Fetch.Checked`).
- **Behavior/layout notes:** Title bar text is updated at runtime to include the working-dir path (`Text = string.Format(format, PathUtil.GetDisplayPath(Module.WorkingDir))`). `Pull.Text` toggles between "Pull" and "Fetch" translated strings depending on the `Fetch` radio state (`FormPull.cs:948`). The whole right panel uses `AutoSize`/`GrowAndShrink` group boxes stacked vertically, so its height grows/shrinks per the number of visible options (Unshallow only visible for shallow clones).

### 2. FormPush (`CommandsDialogs/FormPush.cs` + `.Designer.cs` + `.resx`)

- **Purpose:** Push local branches/tags to a remote or URL, including multi-branch push and force-push handling.
- **Class:** `public partial class FormPush : GitModuleForm`.
- **Default size / resizable / StartPosition:** `ClientSize = 584x290`; `MinimumSize = 600x329`; `MinimizeBox = false` (MaximizeBox not disabled, so resizing/maximizing is allowed); `StartPosition = CenterParent`. `AcceptButton = Push`.
- **Layout structure (reading order, controls added directly to the form, not via MainPanel):**
  - `groupBox2` ("Push to") — top-left, contains:
    - `PushToRemote` (RadioButton, default checked), `_NO_TRANSLATE_Remotes` (ComboBox, DropDownList), `AddRemote` (Button "&Manage remotes")
    - `PushToUrl` (RadioButton), `PushDestination` (ComboBox, disabled unless URL mode), `folderBrowserButton1` (Browse button)
  - `TabControlTagBranch` (TabControl, Anchor=all sides) with 3 tabs:
    1. **`BranchTab`** ("Push branches") — contains:
       - `tableLayoutPanel1` (3 columns: 50%/auto/50%) with `_NO_TRANSLATE_Branch` (ComboBox, source branch) — `labelTo` ("to") — `RemoteBranch` (ComboBox, destination branch)
       - `labelFrom` ("&Branch to push")
       - `ShowOptions` (LinkLabel, "Show options" — toggles visibility of `PushOptionsPanel`)
       - `PushOptionsPanel` (Panel, initially `Visible=false`, expands to reveal):
         - `flowLayoutPanel1` → `label2` ("Recursive &submodules") + `RecursiveSubmodules` (ComboBox: "None"/"Check"/"On-demand")
         - `ReplaceTrackingReference` (CheckBox, "R&eplace tracking reference")
         - `ForcePushOptionPanel` (FlowLayoutPanel) → `ckForceWithLease` (CheckBox "&Force with lease") + `ForcePushBranches` (CheckBox "F&orce push")
         - `_createPullRequestCB` (CheckBox, "&Create pull request after push")
    2. **`TagTab`** ("Push tags") — `label1` ("&Tag to push") + `TagComboBox` (ComboBox) + `ForcePushTags` (CheckBox "&Force push")
    3. **`MultipleBranchTab`** ("Push multiple branches") — `BranchGrid` (`DataGridView`, Dock=Fill, `AllowUserToAddRows/DeleteRows = false`, `SelectionMode = FullRowSelect`, no row headers) with columns in order:
       - `LocalColumn` ("Local Branch", AutoSizeMode=Fill)
       - `RemoteColumn` ("Remote Branch", AutoSizeMode=Fill)
       - `NewColumn` ("Ahead/Behind", read-only, width 97)
       - `PushColumn` (checkbox, "Push", width 36)
       - `ForceColumn` (checkbox, "Force", width 101)
       - `DeleteColumn` (checkbox, "Delete Remote Branch", width 108)
       - Right-click context menu `menuPushSelection` on the grid with `unselectAllToolStripMenuItem`, `selectTrackedToolStripMenuItem`, `selectAllToolStripMenuItem`.
  - Bottom-of-form buttons (absolute-positioned, not in a panel): `Pull` (bottom-left, "P&ull" — quick pull shortcut), `LoadSSHKey` (bottom-middle, Putty icon, "&Load SSH key"), `Push` (bottom-right, primary, ArrowUp icon, `DialogResult.OK`).
- **Key named controls and roles:** `PushToRemote`/`PushToUrl` (destination mode), `_NO_TRANSLATE_Remotes`/`PushDestination` (remote or URL target), `_NO_TRANSLATE_Branch`/`RemoteBranch` (single-branch mapping), `BranchGrid` (multi-branch mapping with Push/Force/Delete checkbox columns), `TagComboBox`/`ForcePushTags` (tag push), `ckForceWithLease`/`ForcePushBranches` (force-push variants, mutually influencing via `CheckedChanged` handlers), `_createPullRequestCB` (post-push PR creation hook), `LoadSSHKey` (Pageant/Plink key loading).
- **Behavior/layout notes:** `TabControlTagBranch.Selected` event (`TabControlTagBranch_Selected`) likely toggles which push mode is used on submit. `ShowOptions` LinkLabel expands/collapses the advanced `PushOptionsPanel` (progressive disclosure pattern also seen in FormClone-style dialogs). `BranchGrid` supports custom cell painting (`BranchGrid_CellPainting`) presumably to color ahead/behind status.

### 3. FormClone (`CommandsDialogs/FormClone.cs` + `FormClone.RemoteActionResult.cs` + `.Designer.cs` + `.resx`)

- **Purpose:** Clone a remote repository (or local path) into a new working directory, with submodule/history/bare options.
- **Class:** `public partial class FormClone : GitExtensionsDialog`. `FormClone.RemoteActionResult.cs` only adds a private nested `record RemoteActionResult<TResult>` (Result/AuthenticationFail/HostKeyFail) used internally for async clone/SSH-key retry logic — it contributes no UI.
- **Default size / resizable / StartPosition:** `ClientSize = 647x359`; `AutoSize = true`; `MaximizeBox=false`, `MinimizeBox=false`; `MinimumSize = 450x398`, `MaximumSize = 950x398` (height is fixed, width can grow/shrink); `HelpButton = true` (title-bar help "?" button); `ManualSectionAnchorName="clone-repository"` (docs link); `StartPosition = CenterParent`. `AcceptButton = Ok`.
- **Layout structure (reading order):**
  - `MainPanel` (AutoSize) → `tpnlMain` (`TableLayoutPanel`, 1 col, 5 rows, Dock=Fill):
    1. `tableLayoutPanel1` (3 columns: label/percent-100/absolute-100, 4 rows) — the destination-picker grid:
       - Row 0: `repositoryLabel` ("Repository to &clone:") — `_NO_TRANSLATE_From` (ComboBox, URL/path history with autocomplete) — `FromBrowse` (Button, folder-explorer icon, "&Browse")
       - Row 1: `destinationLabel` ("&Destination:") — `_NO_TRANSLATE_To` (ComboBox, autocomplete=FileSystemDirectories) — `ToBrowse` (Button "B&rowse")
       - Row 2: `subdirectoryLabel` ("&Subdirectory to create:") — `_NO_TRANSLATE_NewDirectory` (TextBox)
       - Row 3: `brachLabel` ("Br&anch:") — `_NO_TRANSLATE_Branches` (ComboBox, populated on dropdown via remote ls-remote)
    2. `Info` (Label, BackColor=SystemColors.Info, FixedSingle border) — inline info/warning banner (e.g., directory-exists warnings)
    3. `groupBox1` ("Repository type") — 2 RadioButtons: `PersonalRepository` (default checked, "&Personal repository") and `CentralRepository` ("P&ublic repository, no working directory (--bare)")
    4. `optionsPanel` (FlowLayoutPanel) — two checkboxes side by side: `cbIntializeAllSubmodules` (checked, "Initialize all submodules") and `cbDownloadFullHistory` (checked, "Download full &history" — tooltip explains shallow-clone tradeoffs)
  - `ControlsPanel` (bottom bar): `LoadSSHKey` (Putty icon, "&Load SSH key") and `Ok` (primary, "Clone", Anchor=Right, `DialogResult.OK`).
- **Key named controls and roles:** `_NO_TRANSLATE_From` (source URL/path), `_NO_TRANSLATE_To` + `_NO_TRANSLATE_NewDirectory` (destination path + subfolder name, combined at runtime into full clone target), `_NO_TRANSLATE_Branches` (branch to checkout after clone), `PersonalRepository`/`CentralRepository` (bare vs. working-copy clone), `cbIntializeAllSubmodules`, `cbDownloadFullHistory` (maps to `--depth 1` when unchecked), `LoadSSHKey` (Pageant/Plink key for SSH auth), `Info` (dynamic status/warning label).
- **Behavior/layout notes:** Uses the `RemoteActionResult<T>` record (see above) to funnel clone attempts through retryable operations that track authentication vs. host-key failures, triggering `FormPuttyError`/host-key-cache prompts. The dialog height is fixed (`MaximumSize`/`MinimumSize` height both 398) while width is elastic, so all group boxes/table rows are `AutoSize`+`Anchor=Left|Right` to reflow horizontally only.

### 4. FormRemotes + FormRemotesController (`CommandsDialogs/FormRemotes.cs`, `FormRemotesController.cs` + `.Designer.cs` + `.resx`)

- **Purpose:** Manage remotes (create/edit/delete/enable-disable, PuTTY SSH key, color-coding) and configure default push/pull branch mappings per remote.
- **Class:** `public partial class FormRemotes : GitModuleForm`. `FormRemotesController` is a small `internal sealed class` (no UI) with `RemoteDelete(IList<Repository>, oldUrl)` and `RemoteUpdate(IList<Repository>, oldUrl, newUrl)` helpers that keep the "recent remote URL" history list (`Repository`/`RepositoryHistory`) in sync when a remote is deleted or its URL is renamed — pure data-list maintenance, invoked from the form's save/delete handlers.
- **Default size / resizable / StartPosition:** `ClientSize = 744x361`; `MaximizeBox=false`, `MinimizeBox=false`; `MinimumSize = 950x400` (note: minimum width 950 is larger than the initial client width 744 — the form grows on first show/DPI scaling); `SizeGripStyle = Show`; `StartPosition = CenterParent`.
- **Layout structure (reading order):** Single root `tabControl1` (Dock=Fill) with 2 tabs:
  - **Tab 1 – `tabPage1`** ("Remote repositories") — the master/detail remote editor:
    - `panel1` (Dock=Left, width 350, padding 8) — the **master list**:
      - `Remotes` (`GitUI.UserControls.NativeListView`, `View.Details`, `HeaderStyle=None`, single hidden column, one-click activation, `MultiSelect=false`) — plain list of remote names.
      - `panelButtons` (FlowLayoutPanel, Dock=Right, TopDown) — vertical icon-button toolbar next to the list: `New` (RemoteAdd icon, "Add new remote"), `Delete` (RemoteDelete icon, "Delete the selected remote"), `btnToggleState` (EyeOpened icon, "Enable or disable the selected remote").
    - `pnlManagementContainer` (Dock=Fill, padding 8/4/8/8) — the **detail edit panel**, wrapped in `gbMgtPanel` (GroupBox, header text dynamically set to e.g. "Create New Remote" / remote name) → `flpnlRemoteManagement` (TableLayoutPanel, 1 col, 3 rows):
        1. `pnlMgtDetails` (Dock=Top) → `tblpnlMgtDetails` (TableLayoutPanel, 3 cols × 6 rows):
           - Row 0: `label2` ("&Url") / `Url` (`CaseSensitiveComboBox`, autocomplete) / `folderBrowserButtonUrl`
           - Row 1: `label1` ("&Name") / `RemoteName` (TextBox)
           - Row 2: `lblRemotePrefix` ("Prefix") / `txtRemotePrefix` (TextBox, MaxLength 100)
           - Row 3: `lblRemoteColor` ("Color") / `flpnlRemoteColors` (FlowLayoutPanel: `btnRemoteColor` "Set &color" + `btnRemoteColorReset` "Default color", hidden until a color is set)
           - Row 4: `checkBoxSepPushUrl` ("Sep&arate Push Url", spans 2 cols)
           - Row 5: `labelPushUrl` ("&Push Url") / `comboBoxPushUrl` (CaseSensitiveComboBox) / `folderBrowserButtonPushUrl` — all hidden until `checkBoxSepPushUrl` is checked
        2. `pnlMgtPuttySsh` (Dock=Top, "PuTTY SSH" section header via `lblMgtPuttyPanelHeader` + `lblHeaderLine2` horizontal rule) → `tableLayoutPanel1` (3 cols × 2 rows): `label3` ("Private &key file") / `PuttySshKey` (TextBox) / `SshBrowse` (Button); row 2 spans `flowLayoutPanelSsh` (RightToLeft flow) with `LoadSSHKey` ("&Load SSH key") and `TestConnection` ("&Test connection", Putty icon).
        3. `flowLayoutPanel2` (Dock=Top, RightToLeft) → `Save` (Button, Save icon, "&Save changes").
  - **Tab 2 – `tabPage2`** ("Default pull behavior (fetch & merge)") — `tableLayoutPanel2` (1 col, rows: 100%, auto, absolute-20):
    - `RemoteBranches` (`DataGridView`, Dock=Fill, read-only, `FullRowSelect`, no row headers, `AutoSizeColumnsMode=Fill`) — columns: `BranchName` ("Local branch name"), `RemoteCombo` ("Remote repository"), `MergeWith` ("Default merge with").
    - `panelDetails` (below the grid) — edit panel for the selected row: `label4`/`LocalBranchNameEdit` (TextBox), `label5`/`RemoteRepositoryCombo` (ComboBox), `label6`/`DefaultMergeWithCombo` (ComboBox), and `SaveDefaultPushPull` (Button, Save icon, "&Save changes").
  - Miscellaneous: `colorDialog` (ColorDialog, `AnyColor=true`, `FullOpen=true`) invoked by `btnRemoteColor`; `toolTip1` for the icon buttons.
- **Toolbar/menu/tab contents in order:** Tab order is "Remote repositories" then "Default pull behavior (fetch & merge)". Within tab 1: list toolbar buttons order top-to-bottom is New → Delete → Toggle-enable.
- **Key named controls and roles:** `Remotes` (master list), `New`/`Delete`/`btnToggleState` (list management), `Url`/`RemoteName`/`txtRemotePrefix` (core remote identity), `checkBoxSepPushUrl`/`comboBoxPushUrl` (separate push URL), `btnRemoteColor`/`btnRemoteColorReset` (remote row color-coding used in commit graph/branches), `PuttySshKey`/`SshBrowse`/`LoadSSHKey`/`TestConnection` (PuTTY key management and connectivity test), `Save` (persists remote), `RemoteBranches` grid + `panelDetails` combos (default fetch/merge mapping per local branch), `SaveDefaultPushPull`.
- **Behavior/layout notes:** `FormRemotesController.RemoteDelete/RemoteUpdate` are called by the form's Save/Delete click handlers to keep the persisted repository/remote-URL history (`GitCommands.UserRepositoryHistory.Repository`) consistent after edits — this is pure list bookkeeping, not UI. The detail panel visually reads top-to-bottom as: URL → Name → Prefix → Color → Separate-push-url toggle → Push URL (conditional) → PuTTY SSH block → Save button, i.e., a vertically stacked property sheet rather than a dialog-per-field design.

### 5. FormRemoteProcess (`HelperDialogs/FormRemoteProcess.cs` + `.Designer.cs`, `.resx`)

- **Purpose:** Specialization of `FormProcess` (see §6) used specifically for remote git operations (fetch/pull/push/clone over network), adding PuTTY/Plink-specific error handling (fingerprint-not-registered, missing SSH key, host-key-not-cached) with automatic retry.
- **Class:** `public partial class FormRemoteProcess : FormProcess` (which itself derives from `FormStatus`).
- **Default size / resizable / StartPosition:** Its own `.Designer.cs` only sets `ClientSize = 565x327`, `Name/Text = "FormRemoteProcess"` — it inherits all real layout (buttons, output console, progress bar) from `FormStatus`/`FormProcess`; no additional controls are declared in its own designer file.
- **Layout structure:** Identical to `FormStatus` (see §6) since it adds no visual controls of its own — same console/output panel, progress bar, Ok/Abort/ShowPassword/KeepDialogOpen buttons.
- **Output/log area:** Inherited console emulator control docked in `pnlOutput` (see §6).
- **Behavior/layout notes:** Overrides `BeforeProcessStart`, `HandleOnExit`, and `DataReceived` to intercept Plink/PuTTY output:
  - On `"FATAL ERROR"` + `"authentication"` in output → shows `FormPuttyError.AskForKey` to let the user browse for a private key, then retries the command (`Retry()`).
  - On `"the server's host key is not cached in the registry"` → calls `AskForCacheHostkey` (shows a Yes/No message box via `MessageBoxes.CacheHostkey`) and, if accepted, runs `new Plink().Connect(remoteUrl)` to cache the fingerprint, then retries.
  - On live output containing `"If you trust this host, enter \"y\" to add the key to"` → shows a warning message box (`_fingerprintNotRegistredText`) offering to auto-register the fingerprint via `Plink().Connect()` and reset/retry the console (`Reset()`), or else kill the process.
  - Exposes `SetUrlTryingToConnect(url)` so callers can supply the remote URL used for the above prompts when `Remote` alone isn't resolvable.

### 6. FormProcess (`HelperDialogs/FormProcess.cs` + `.resx`; actual dialog chrome lives in base class `FormStatus.Designer.cs`)

- **Purpose:** Generic "run a git/process command and show console output" dialog — used for the vast majority of long-running git operations app-wide (not just remote ones).
- **Class:** `public partial class FormProcess : FormStatus` (no `FormProcess.Designer.cs` exists — `FormProcess` adds no controls of its own; **all visual layout is defined in `HelperDialogs/FormStatus.Designer.cs`**, which `FormProcess` inherits).
- **Default size / resizable / StartPosition (from `FormStatus`):** `ClientSize = 549x327`; `MinimumSize = 500x200`; `MaximizeBox=false`, `MinimizeBox=false`; `StartPosition = CenterParent`; `AcceptButton = Ok`, `CancelButton = Abort`.
- **Layout structure (top to bottom, from `FormStatus.Designer.cs`):**
  - `MainPanel` (padding 0, Size 549x246) → `pnlOutput` (Panel, Dock=Fill, padding 12) — this is where `FormStatus`'s constructor injects the actual console control: `pnlOutput.Controls.Add(ConsoleCommandRunner.Control); ConsoleCommandRunner.Control.Dock = DockStyle.Fill;` (`FormStatus.cs:43-44`). The `ConsoleCommandRunner` is created via `IConsoleEmulatorsRegistry.CreateCommandController()` and can be a real terminal emulator (ANSI/color) or a plain-text fallback (`IPlainTextConsoleCommandRunner`).
  - `ProgressBar` (Dock=Bottom, directly below the output panel, `Style = Marquee`, height 3px — a thin indeterminate progress strip, not overlaid on the console).
  - `PasswordInput` (custom `PasswordInput` UserControl, Dock=Bottom, padding 8) — hidden by default, shown when the running process appears to be prompting for a password (detected via trailing non-newline output in the plain-text emulator) or toggled by the `ShowPassword` checkbox; wired to `PasswordInput_PasswordEntered` which writes to `ConsoleCommandRunner.WriteCommandProcessInput`.
  - `ControlsPanel` (bottom bar, inherited base): left-to-right `ShowPassword` (CheckBox "Show &password input"), `KeepDialogOpen` (CheckBox "&Keep dialog open" — keeps the dialog visible after the process exits so the user can review output), `Ok` (Button, `AcceptButton`), `Abort` (Button, `CancelButton`, `DialogResult.Cancel`).
- **Toolbar/menu:** None; this is a plain modal dialog with a two-row control strip (checkboxes then buttons, all in `ControlsPanel`).
- **Key named controls and roles:** `ConsoleCommandRunner.Control` (the actual output surface, terminal-emulator or plain-text), `OutputLog` (`FormStatusOutputLog`, internal string accumulator paralleling what's shown on screen, retrievable via `GetOutputString()`), `ProgressBar` (marquee-only, no percentage), `PasswordInput`, `ShowPassword`, `KeepDialogOpen`, `Ok`, `Abort`.
- **Output/log area:** The console-like area is `pnlOutput` (Dock=Fill, occupies nearly the whole client area above the thin `ProgressBar`/`PasswordInput` strip). It is not a literal `RichTextBox` in current code — it hosts a pluggable console-emulator `Control` (ANSI-capable terminal or plain-text emulator) supplied by `IConsoleEmulatorsRegistry`; output text is streamed line-by-line via `ConsoleCommandRunner.CommandOutputReceived` → `DataReceivedCore` → appended to `OutputLog` and, for the plain-text runner, written directly to the emulator (`FormProcess.cs:199-224`). Carriage-return-terminated ("transient progress") lines are shown via `SetProgressAsync` instead of being appended to the permanent log. `Abort` triggers `ProcessAbort`/`KillProcess`, which kills the process and unlocks the git index.
- **Behavior/layout notes:** `Escape` key is intercepted (`ProcessCmdKey`) to close the dialog like Abort/Cancel. The window title is suffixed with the working directory's display path. `FormProcess.ShowDialog(...)` static helpers run the dialog modally and return whether an error occurred, optionally returning the captured output string.

### 7. FormStatusOutputLog (`FormStatusOutputLog.cs`)

- **Purpose:** Not a form/dialog — a plain data-holder class (`public class FormStatusOutputLog`, no UI, no `.Designer.cs`/`.resx`) used by `FormStatus`/`FormProcess` to accumulate the full text of process output so it can be retrieved as a single string later (e.g., for error inspection, "copy output", or Plink/PuTTY error-text scanning).
- **Layout structure:** N/A — it wraps a lock-protected `StringBuilder`.
- **API surface:** `Append(string text)` (normalizes vertical-feed/line-ending characters before appending), `Clear()`, `GetString()`.
- **Cross-reference:** Instantiated as `private protected FormStatusOutputLog OutputLog { get; } = new();` inside `FormStatus` (`FormStatus.cs:99`) and fed from `FormProcess.DataReceivedCore` (`FormProcess.cs:199-224`); consumed via `FormStatus.GetOutputString()` (`FormStatus.cs:106-109`), which `FormProcess.ShowDialog` exposes to callers as the `out string output` parameter, and which `FormRemoteProcess.HandleOnExit` scans for PuTTY error strings.

### 8. FormPuttyError (`FormPuttyError.cs` + `.Designer.cs`, `.resx`)

- **Purpose:** Small modal dialog shown when a git-over-SSH (PuTTY/Plink) command fails due to a missing/invalid private key, offering to browse for and load one, then retry.
- **Class:** `public partial class FormPuttyError : GitExtensionsForm`.
- **Default size / resizable / StartPosition:** `ClientSize = 353x125`; `FormBorderStyle = FormBorderStyle.FixedDialog` (non-resizable dialog chrome, no maximize/minimize per `MaximizeBox=false`/`MinimizeBox=false`); `StartPosition = CenterParent`.
- **Layout structure (absolute-positioned controls, no panels):**
  - `pictureBox1` (top-left, `Properties.Images.Pageant` icon, 32x32, AutoSize) at (23,26).
  - `lblPleaseLoadKey` (bold, dark-gray) — "Please load your SSH private key" — headline, top-right of icon.
  - `lblMustAuthenticate` — "You must authenticate to run this command." — subtext below headline.
  - Bottom button row (all `Anchor = Bottom|Right`, left to right): `Retry` (`DialogResult.Retry`) → `LoadSSHKey` (Putty icon, "Load SSH key") → `Cancel` (`DialogResult.Cancel`).
- **Key named controls and roles:** `LoadSSHKey` (click → browses for a private key via `BrowseForPrivateKey.BrowseAndLoad`; on success sets `KeyPath`, `DialogResult = Retry`, closes), `Retry`/`Cancel` (plain dialog-result buttons, no explicit click handlers needed since `DialogResult` is set declaratively).
- **Behavior/layout notes:** Exposed via the static helper `FormPuttyError.AskForKey(IWin32Window parent, out string? keyPath)` which shows the dialog modally and returns `true` only if the result is `Retry` (i.e., a key was actually loaded) — this is the entry point called from `FormRemoteProcess.HandleOnExit`.

### 9. FormBuildServerCredentials (`HelperDialogs/FormBuildServerCredentials.cs` + `.Designer.cs`, `.resx`)

- **Purpose:** Prompts the user for credentials to a CI/build server (TeamCity/AppVeyor/etc.) when fetching build status, supporting Guest / Username+Password / Bearer-Token auth modes.
- **Class:** `public partial class FormBuildServerCredentials : Form` (plain `Form`, not `GitModuleForm`/`GitExtensionsDialog`).
- **Default size / resizable / StartPosition:** `ClientSize = 580x251`; `MinimumSize = 373x210`; `MaximizeBox=false`, `MinimizeBox=false` (resizable via edges since `FormBorderStyle` isn't fixed, but capped by `MinimumSize`); `StartPosition = CenterParent`. `AcceptButton = buttonOK`, `CancelButton = buttonCancel`.
- **Layout structure (absolute-positioned, top to bottom):**
  - `labelHeader` (top banner, AutoEllipsis, spans width) — "Please enter the credentials for the build server at {0}." (format-substituted with the build-server key in the constructor).
  - Three mutually-exclusive `RadioButton`s stacked vertically: `radioButtonGuestAccess` ("Guest access"), `radioButtonAuthenticatedUser` ("Authenticated user"), `radioButtonBearerToken` ("******"/bearer token — label appears to be a translation placeholder in source).
  - To the right of the radios, an indented 2-column field grid:
    - `label2` ("Username:") / `textBoxUserName`
    - `label3` ("Password:") / `textBoxPassword` (`UseSystemPasswordChar = true`)
    - `label4` ("******" placeholder) / `textBoxBearerToken`
  - Bottom-right buttons: `buttonOK` (`DialogResult.OK`) then `buttonCancel` (`DialogResult.Cancel`) — both `Anchor = Bottom|Right`.
- **Key named controls and roles:** `radioButtonGuestAccess`/`radioButtonAuthenticatedUser`/`radioButtonBearerToken` (auth-mode selector; `CheckedChanged` → `authenticationMethodChanged` → `UpdateUI()`), `textBoxUserName`/`textBoxPassword` (enabled only when Authenticated-user mode is selected), `textBoxBearerToken` (enabled only when Bearer-token mode is selected). `BuildServerCredentials` property (of type `IBuildServerCredentials`) is populated on `buttonOK_Click` and pre-populated in `FormBuildServerCredentials_Load` if already set.
- **Behavior/layout notes:** Field enablement is dynamically toggled by `UpdateUI()` based on which radio is checked (mutually-exclusive credential-entry sections rather than separate tabs/pages). Note the designer bug/quirk: `buttonCancel.Click += buttonOK_Click;` — both OK and Cancel buttons are wired to the same handler (only `DialogResult` differs, since the handler just persists whichever fields are currently populated before `Close()`).

### 10. RepoHosting Dialogs (`CommandsDialogs/RepoHosting/`)

#### 10a. ForkAndCloneForm (`ForkAndCloneForm.cs` + `.Designer.cs`, `.resx`)

- **Purpose:** GitHub-style "fork and/or clone a repository" dialog — browse your own repos or search other users'/repos, fork, then clone locally with protocol/depth/remote-naming options.
- **Class:** `public partial class ForkAndCloneForm : GitExtensionsForm`.
- **Default size / resizable / StartPosition:** `ClientSize = 744x552`; `StartPosition = CenterParent`; no `MinimumSize`/`MaximizeBox` restrictions declared (freely resizable).
- **Layout structure (reading order):** Root `tableLayoutPanel2` (1 col, 3 rows: 100% / auto / auto), Dock=Fill:
  1. **`tabControl`** (Dock=Fill) with 2 tabs:
     - **`myReposPage`** ("My repositories") → `tableLayoutPanel5` (2 cols: 70%/30%):
       - `myReposLV` (`NativeListView`, `View.Details`, non-clickable headers) — columns: `columnHeaderMyReposName` ("Name", 180px), `columnHeaderMyReposIsFork` ("Is fork", centered, 45px), `columnHeaderMyReposForks` ("# Forks", right-aligned, 50px), `columnHeaderMyReposIsPrivate` ("Private", centered, 45px).
       - `helpTextLbl` (right column) — static hint text: "If you want to fork a repository owned by somebody else, go to the Search for repositories tab."
     - **`searchReposPage`** ("Search for repositories") → `tableLayoutPanel1` (1 col, 3 rows):
       - Row 0: `flowLayoutPanel2` — `searchTB` (TextBox) + `searchBtn` ("Search") + `orLbl` ("or") + `getFromUserBtn` ("Get from user")
       - Row 1: `tableLayoutPanel3` (2 cols: 60%/40%):
         - `searchResultsLV` (`NativeListView`) — columns: `columnHeaderSearchName` ("Name"), `columnHeaderSearchOwner` ("Owner"), `columnHeaderSearchIsFork` ("Is fork", centered), `columnHeaderSearchForks` ("# Forks", right-aligned).
         - `tableLayoutPanel4` (right pane, 1 col, 3 rows): `descriptionLbl` ("Description:") / `searchResultItemDescription` (multiline read-only TextBox, Dock=Fill) / `openGitupPageBtn` ("Open github page").
       - Row 2: `forkBtn` ("Fork!")
  2. **`cloneSetupGB`** ("Clone" GroupBox, Dock=Fill) — the clone-configuration section, fields (not in a strict grid, absolute-positioned within the group box):
     - `label1` ("Destination folder:") / `destinationTB` (TextBox) / `browseForCloneToDirbtn` (`FolderBrowserButton`)
     - `createDirectoryLbl` ("Create directory:") / `createDirTB` (TextBox) — subdirectory name to create
     - `label3` ("Add upstream remote as:") / `addUpstreamRemoteAsCB` (ComboBox) — names the upstream remote (fork source) after cloning
     - `ProtocolLabel` ("Protocol:") / `ProtocolDropdownList` (ComboBox, DropDownList — e.g., https/ssh)
     - `cloneInfoText` (Label, spans width) — dynamic info/status text
     - `depthLabel` ("Limit Depth:") / `depthUpDown` (`NumericUpDown`, max 999) — shallow-clone depth
  3. **`flowLayoutPanel1`** (RightToLeft) — `cloneBtn` ("Clone") and `_NO_TRANSLATE_closeBtn` ("Close"), with Clone appearing left-of and Close right-of due to RTL flow direction (visually Close is rightmost).
- **Key named controls and roles:** `myReposLV`/`searchResultsLV` (repo lists, single-select, one drives fork/clone target selection via `SelectedIndexChanged`), `searchTB`/`searchBtn`/`getFromUserBtn` (repo search), `forkBtn` (creates a fork of the selected repo), `destinationTB`+`createDirTB`+`browseForCloneToDirbtn` (clone target path), `addUpstreamRemoteAsCB` (post-clone remote naming), `ProtocolDropdownList` (clone URL scheme), `depthUpDown` (shallow clone), `cloneBtn`/`_NO_TRANSLATE_closeBtn` (submit/cancel).
- **Behavior/layout notes:** Fork-and-clone's **source** fields are the two list views (My repos / Search results) plus the search box; **destination** fields are `destinationTB` (folder) + `createDirTB` (subdirectory) + `addUpstreamRemoteAsCB` (remote name) inside the shared `cloneSetupGB`, which applies regardless of which tab supplied the source repo.

#### 10b. ViewPullRequestsForm (`ViewPullRequestsForm.cs` + `.Designer.cs`, `.resx`)

- **Purpose:** Browse, fetch, and review open pull requests against a hosted repository (GitHub/GitLab/BitBucket via `GitUIPluginInterfaces` repo-hosting plugin), including diff and discussion viewing.
- **Class:** `public partial class ViewPullRequestsForm : GitModuleForm`.
- **Default size / resizable / StartPosition:** `ClientSize = 754x511`; `StartPosition = CenterParent`; no explicit min/max size — freely resizable.
- **Layout structure:** Root `splitContainer2` (Horizontal orientation, i.e., split top/bottom, `SplitterDistance = 146`, Dock=Fill):
  - **Panel1 (top, ~146px)** → `tableLayoutPanel2` (1 col, 2 rows):
    - Row 0: `flowLayoutPanel2` → `_chooseRepo` (Label "Choose repository:") + `_selectHostedRepoCB` (ComboBox, DropDownList — selects which hosted repo/fork to view PRs for)
    - Row 1: `tableLayoutPanel3` (2 cols: 100%/auto):
      - `_pullRequestsList` (`NativeListView`, `View.Details`, `FullRowSelect`) — **PR list columns in order:** `columnHeaderId` ("#"), `columnHeaderHeading` ("Heading"/title), `columnHeaderBy` ("By"/author), `columnHeaderCreated` ("Created"), `columnHeaderBranch` ("Will be fetched to branch"). *(Note: spec asked about title/author/state/updated columns — actual columns present are #, Heading, By, Created, and the local fetch-branch name; there is no explicit "state" column in this list.)*
      - `flowLayoutPanel3` (TopDown, right side) — action buttons: `_fetchBtn` ("Fetch to pr/ branch"), `_addAndFetchBtn` ("Add remote and fetch"), `_closePullRequestBtn` ("Close pull request", bottom-anchored).
  - **Panel2 (bottom, fills remainder)** → `tabControl1` with 2 tabs (the **detail pane**):
    - **`tabPage1`** ("Diffs") → `splitContainer3` (Horizontal, `SplitterDistance=116`):
      - Panel1: `_fileStatusList` (`GitUI.FileStatusList`) — changed-files list for the selected PR.
      - Panel2: `_diffViewer` (`GitUI.Editor.FileViewer`) — diff content for the selected file.
    - **`tabPage2`** ("Comments") → `tableLayoutPanel1` (1 col, 3 rows):
      - `_discussionWB` (`GitUI.UserControls.WebBrowserControl`, Dock=Fill) — renders the PR discussion/comments thread as HTML (built by `DiscussionHtmlCreator.CreateFor(entries)`, which wraps each `IDiscussionEntry`/`ICommitDiscussionEntry` in styled `<div class='entry'>` blocks showing author, created date, and — for commit-linked entries — the commit SHA).
      - `_postCommentText` (`GitUI.SpellChecker.EditNetSpell`, fixed height 80) — new-comment composer with spell-checking.
      - `flowLayoutPanel1` (RightToLeft) — `_postComment` ("Post comment") and `_refreshCommentsBtn` ("Refresh").
- **Key named controls and roles:** `_selectHostedRepoCB` (repo/fork picker), `_pullRequestsList` (master PR list), `_fetchBtn`/`_addAndFetchBtn`/`_closePullRequestBtn` (PR actions), `tabControl1` with `_fileStatusList`+`_diffViewer` (diff tab) and `_discussionWB`+`_postCommentText`+`_postComment`/`_refreshCommentsBtn` (comments tab) — matching the requested "description/diff/comments tabs" pattern, though there is no separate description tab: the PR description likely renders as the first entry inside `_discussionWB`'s HTML via `DiscussionHtmlCreator`.
- **Behavior/layout notes:** `_pullRequestsList.Resize` has a dedicated handler (`_pullRequestsList_Resize`), likely to auto-fit column widths (all PR-list column `Width` values are `-2`, the WinForms "autosize" sentinel). The overall shape is a classic master-detail: thin top strip (repo selector + PR list + action buttons) over a large bottom detail area (tabbed diff/comments).

#### 10c. CreatePullRequestForm (`CreatePullRequestForm.cs` + `.Designer.cs`, `.resx`)

- **Purpose:** Compose and submit a new pull request against a hosted repository, choosing target repo, source ("your") branch, target branch, title and body.
- **Class:** `public partial class CreatePullRequestForm : GitModuleForm`.
- **Default size / resizable / StartPosition:** `ClientSize = 546x323`; `MinimumSize = 552x345`; `StartPosition = CenterParent`; no `MaximizeBox` restriction (resizable, vertical growth mainly benefits the body text box which is anchored top+bottom).
- **Layout structure (absolute-positioned, top to bottom):**
  - `label3` ("Target repository:") / `_pullReqTargetsCB` (ComboBox, DropDownList) — which fork/repo the PR targets.
  - `label4` ("Your branch:") / `_yourBranchesCB` (ComboBox, DropDownList) — the compare/source branch.
  - `label5` ("Target branch:") / `_remoteBranchesCB` (ComboBox, DropDownList) — the base branch on the target repo.
  - `groupBox1` ("Pull request data", Anchor=all sides so it stretches with the form) containing:
    - `label1` ("Title:") / `_titleTB` (TextBox, Anchor=Left|Right)
    - `label2` ("Body:") / `_bodyTB` (`GitUI.SpellChecker.EditNetSpell`, Anchor=all sides — the large body/description editor with spell-check)
  - `_createBtn` ("Create", bottom-right) — submit button.
- **Key named controls and roles:** `_pullReqTargetsCB` (target repository selector — fires `_pullReqTargetsCB_SelectedIndexChanged` to repopulate branch combos), `_yourBranchesCB`/`_remoteBranchesCB` (compare/base branch selectors, both wired to the same `_yourBranchCB_SelectedIndexChanged` handler — likely used to update a computed diff/summary or enable the Create button once both are chosen), `_titleTB` (PR title), `_bodyTB` (PR description, spell-checked rich text), `_createBtn` (submits, `_createBtn_Click`).
- **Behavior/layout notes:** Field layout maps directly to the requested spec: title/description/base-branch/compare-branch, with "Target repository" as an additional top-level selector above the branch pickers (relevant when forking across multiple remotes/owners). The "Pull request data" group box grows with the window since it's the only `Anchor=Top|Bottom|Left|Right` control, giving the body editor most of the extra vertical space on resize.

#### 10d. DiscussionHtmlCreator.cs (support class, no UI)

- **Purpose:** Static helper (`internal static class DiscussionHtmlCreator`) that renders a `List<IDiscussionEntry>` (PR comments/commits) into a single HTML document string for display inside `ViewPullRequestsForm`'s `_discussionWB` `WebBrowserControl`. Not a dialog; included here only because it's part of the RepoHosting UI pipeline (`CreateFor(entries)` builds `<html><body>` with embedded CSS, then one `<div class='entry {commentEntry|commitEntry}'>` per discussion item, each with `created`/`author`/(optional)`commit` spans and a `commentBody` div).

### 11. Build Status Integration (`BuildServerIntegration/BuildServerWatcher.cs`, `CommandsDialogs/BuildReportTabPageExtension.cs`)

These are not dialogs but the two components that surface CI/build status as a **grid column** and a **details-panel tab**, as requested (adapter/polling logic itself is out of scope here).

- **Build-status grid column** (`BuildServerIntegration/BuildServerWatcher.cs:29-159` + `UserControls/RevisionGrid/Columns/BuildStatusColumnProvider.cs`):
  - `BuildServerWatcher` (`public sealed class BuildServerWatcher : IBuildServerWatcher, IDisposable`) owns a `BuildStatusColumnProvider ColumnProvider` and wires it into the commit/revision grid (`RevisionGridControl`/`RevisionDataGridView`). On `LaunchBuildServerInfoFetchOperationAsync`, it reads `AppSettings.ShowBuildStatusIconColumn` / `ShowBuildStatusTextColumn` and sets `ColumnProvider.Column.Visible` and `.Width` (icon-only width = `DpiUtil.Scale(16)`) accordingly (`BuildServerWatcher.cs:76-82`).
  - `BuildStatusColumnProvider` (`UserControls/RevisionGrid/Columns/BuildStatusColumnProvider.cs:12-90`) defines the column itself: a `DataGridViewTextBoxColumn` with `HeaderText = "Build Status"`, default width `TextColumnWidth = 150` (DPI-scaled), shrinkable to icon-only width `IconColumnWidth = 16` when only the status icon (not text label) is enabled. Column visibility additionally requires `BuildServerSettings.IntegrationEnabled`. Cell rendering (`DrawColumnText`) draws an icon plus optional status text, colored per build status (`GetColor(style.ForeColor)`), and supports a hover tooltip (`TryGetToolTip`).
  - When a build-status update arrives for a commit hash, `BuildServerWatcher` locates the row via `_revisionGridView.TryGetRevisionIndex(commitHash)`, updates `revision.BuildStatus`, and calls `_revisionGridView.UpdateCellValue(ColumnProvider.Index, index)` to repaint just that cell if visible (`BuildServerWatcher.cs:314-336`).
  - Credential prompts for the build server are shown via `BuildServerWatcher.GetBuildServerCredentials` → `FormBuildServerCredentials` (see §9), and settings-shortcut navigation opens `BuildServerIntegrationSettingsPage` (`BuildServerWatcher.cs:401-405`).

- **Build-status details tab** (`CommandsDialogs/BuildReportTabPageExtension.cs`):
  - `public class BuildReportTabPageExtension` manages one dynamically-added `TabPage` (`_buildReportTabPage`) inside a host `TabControl` (e.g., the commit-details tab strip). `FillBuildReport(GitRevision? revision)` decides whether to show the tab: it requires `IsBuildResultPageEnabled()` (a per-repo setting, `BuildServerSettings.ShowBuildResultPage`) **and** `revision.BuildStatus?.Url` being non-empty; otherwise the tab is removed from `_tabControl.Controls` if present.
  - Tab content is one of two mutually exclusive controls, chosen in `SetTabPageContent`:
    - If `revision.BuildStatus.ShowInBuildReportTab == true`: an embedded `WebBrowserControl` (`_buildReportWebBrowser`, Dock=Fill) navigates directly to the build-report URL inline in the tab (`LoadReportContent` → `Navigate(url)`).
    - Otherwise: a centered `LinkLabel` (`_openReportLink`, `Dock=Fill`, 16pt font, `TextAlign=MiddleCenter`, cursor changed to `Cursors.Hand`) reading "Open report" that opens the URL in the OS default browser via `OsShellUtil.OpenUrlInDefaultBrowser` when clicked.
  - The tab page favicon: on first successful navigation, `BuildReportWebBrowserOnNavigated` scrapes the page's `<link rel="shortcut icon">` href, downloads the image asynchronously, and adds/updates it in the host `TabControl`'s shared `ImageList`, setting `_buildReportTabPage.ImageIndex` so the tab shows the CI service's favicon.
  - The extension re-subscribes to `GitRevision.PropertyChanged` (`SetSelectedRevision`/`RevisionPropertyChanged`) so that when `BuildStatus` updates asynchronously (pushed from `BuildServerWatcher` above) for the currently-selected revision, `FillBuildReport` is re-invoked automatically to refresh the tab in place.


---

## Part 6: History, Diff, Blame, Reflog, Bisect, Patch Dialogs

---

### FormDiff (`CommandsDialogs/FormDiff.cs` + `.Designer.cs`)

- **Purpose:** Standalone "Diff" window that compares two arbitrary revisions ("BASE" vs "Compare") selected by the caller, allowing the user to change either side afterwards (pick another branch/commit) and swap sides, view the file-level diff list and the text diff, or launch an external directory diff tool.
- **Default size / resizable / StartPosition:** `ClientSize = 1042×685`; standard sizable form (no `FormBorderStyle` override, no `MaximizeBox/MinimizeBox=false`); `StartPosition` not explicitly set in Designer (defaults to `WindowsDefaultLocation`); `AutoScaleMode.Dpi`.
- **Layout structure:**
  - `mainLayoutPanel` (`TableLayoutPanel`, 1 column, 2 rows, `Dock=Fill`)
    - Row 0: `settingsLayoutPanel` (`TableLayoutPanel`, AutoSize, 3 columns [50%, auto, 50%], 2 rows)
      - Row 0, Col 0: `firstCommitGroup` (`GroupBox`, `Text="BASE"`) containing `firstCommitPanel` (`FlowLayoutPanel`) → `lblFirstCommit` (Label, colored background = AnsiTerminalRedBackNormal), `btnAnotherFirstBranch` (Button, `BranchCheckout` icon), `btnAnotherFirstCommit` (Button, `SelectRevision` icon)
      - Row 0, Col 1: `btnSwap` (Button, `Renamed`/swap icon, centered between the two groups)
      - Row 0, Col 2: `secondCommitGroup` (`GroupBox`, `Text="Compare"`) containing `secondCommitPanel` (`FlowLayoutPanel`) → `lblSecondCommit` (Label, colored background = AnsiTerminalGreenBackNormal), `btnAnotherSecondBranch`, `btnAnotherSecondCommit`
      - Row 1 (spans layout): `diffOptionsPanel` (`FlowLayoutPanel`) → `ckCompareToMergeBase` (CheckBox, text `"Compare to merge &base"`, includes short merge-base hash), `btnCompareDirectoriesWithDiffTool` (Button, `"Open diff using &directory diff tool"`)
    - Row 1: `splitContainer1` (`SplitContainer`, horizontal split, `SplitterDistance=345`)
      - Panel1: `DiffFiles` (`GitUI.FileStatusList`) — the changed-files list between the two revisions
      - Panel2: `DiffText` (`GitUI.Editor.FileViewer`, `ShowLineNumbers=false`) — diff viewer for the selected file
  - `diffShowInFileTreeToolStripMenuItem` (a `ToolStripMenuItem`, not on a visible menu bar — added into `FileStatusList`'s own context menu at runtime)
- **Toolbar/menu contents in order:** No top menu/toolbar strip; controls are laid out as buttons/checkboxes described above (BASE group: branch-picker, commit-picker; swap button; Compare group: branch-picker, commit-picker; then the "Compare to merge base" checkbox and "Open diff using directory diff tool" button).
- **Key named controls and roles:**
  - `lblFirstCommit` / `lblSecondCommit` — display strings for the two selected revisions, color-coded (red = BASE, green = Compare) using `AppColor.AnsiTerminalRedBackNormal` / `AnsiTerminalGreenBackNormal`.
  - `btnSwap` — swaps `_firstRevision`/`_secondRevision` (and their display strings), tooltip "Swap BASE and Compare commits".
  - `btnAnotherFirstBranch` / `btnAnotherSecondBranch` — opens `FormCompareToBranch` to re-pick a branch for that side.
  - `btnAnotherFirstCommit` / `btnAnotherSecondCommit` — opens `FormChooseCommit` (with `showArtificial: true`) to re-pick a commit.
  - `ckCompareToMergeBase` — when checked, compares Compare-side against the merge-base of first/second instead of against BASE directly; disabled if no merge-base exists.
  - `btnCompareDirectoriesWithDiffTool` — calls `Module.OpenWithDifftoolDirDiff`; disabled when comparing from the working tree (`ObjectId.WorkTreeId`) due to a `git difftool --dir-diff -R` bug on Windows.
  - `DiffFiles` / `DiffText` — standard `FileStatusList` + `FileViewer` pairing used across the app for diff display.
- **Behavior/layout notes:**
  - `DiffText.TopScrollReached` / `BottomScrollReached` wire into `DiffFiles.SelectPreviousVisibleItem()/SelectNextVisibleItem()` + `DiffText.ScrollToBottom()/ScrollToTop()`, i.e. scrolling past the top/bottom of the current file's diff auto-advances to the previous/next file in the list (keyboard/scroll continuity between panes).
  - `_mergeBase` is computed once at construction (not recalculated after swap) via `Module.GetMergeBase`.
  - `PopulateDiffFiles()` re-runs whenever swap, "compare to merge base" checkbox, or either commit/branch picker changes; re-queries `DiffFiles.SetDiffsAsync`.

---

### FormViewPatch (`CommandsDialogs/FormViewPatch.cs` + `.Designer.cs`)

- **Purpose:** Loads and displays the contents of a stand-alone `.patch` file (not tied to a specific repo history), listing all files changed by the patch and showing the diff of the selected file.
- **Default size / resizable / StartPosition:** `ClientSize = 689×501`; `StartPosition = CenterParent`; standard sizable window, `AutoScaleMode.Dpi`.
- **Layout structure:**
  - `tableLayoutPanel1` (1 column, 2 rows, `Dock=Fill`)
    - Row 0: `tableLayoutPanel2` (3 columns: auto/100%/auto) → `labelPatch` ("Patch"), `PatchFileNameEdit` (TextBox, autocomplete filesystem), `BrowsePatch` (Button, "Browse")
    - Row 1: `splitContainer1` (horizontal split, `FixedPanel=Panel1`, `SplitterDistance=270`)
      - Panel1: `GridChangedFiles` (`DataGridView`, bound to `patchBindingSource` of type `Patch`) — columns `FileNameA` (Filename, fill-sized), `typeDataGridViewTextBoxColumn` (Change), `File` (Type)
      - Panel2: `ChangesList` (`GitUI.Editor.FileViewer`) — shows diff text of the selected patch entry
- **Toolbar/menu contents in order:** No menu/toolbar; just the Patch-path row (label, textbox, Browse button) above the split view.
- **Key named controls and roles:**
  - `PatchFileNameEdit` — path to the `.patch` file; `BrowsePatch_Click` opens an `OpenFileDialog` filtered to `*.patch`.
  - `GridChangedFiles` — read-only, single-select, full-row-select grid of parsed `Patch` objects (`SortablePatchesList` sortable by filename/change-type/file-type).
  - `ChangesList` — on `GridChangedFiles.SelectionChanged`, calls `ChangesList.ViewFixedPatch(patch.FileNameB, patch.Text)` to render that file's diff.
- **Behavior/layout notes:** `LoadPatchFile()` reads the raw file with `GitModule.LosslessEncoding`, uses `PatchProcessor.CreatePatchesFromString` to split it into individual `Patch` records bound to the grid; parsing failures are silently swallowed (empty try/catch).

---

### FormCommitDiff (`HelperDialogs/FormCommitDiff.cs` + `.Designer.cs`, wraps `UserControls/CommitDiff`)

- **Purpose:** Lightweight host form that shows the full diff/summary of a single commit (used from "show commit" style invocations); nearly all logic lives in the reusable `CommitDiff` UserControl.
- **Default size / resizable / StartPosition:** `ClientSize = 717×529`; `MinimumSize = 150×148`; `StartPosition = CenterParent`; resizable, `AutoScaleMode.Dpi`.
- **Layout structure:**
  - `CommitDiff` (UserControl, `Dock=Fill`, anchored all sides), which internally is:
    - `splitContainer1` (horizontal, `FixedPanel=Panel1`, `SplitterDistance=160`)
      - Panel1: `commitInfo` (`GitUI.CommitInfo.CommitInfo`) — commit metadata/message header
      - Panel2: `splitContainer2` (vertical split, `SplitterDistance=238`)
        - Panel1: `DiffFiles` (`GitUI.FileStatusList`)
        - Panel2: `DiffText` (`GitUI.Editor.FileViewer`, AutoSize)
- **Toolbar/menu contents in order:** None; pure split-panel layout.
- **Key named controls and roles:**
  - `commitInfo` — top info panel (author/date/message/tags/branches for the commit); `CommitDiff.SetRevision(objectId, fileToSelect)` populates it plus the file list.
  - `DiffFiles` — list of files changed by the commit; `DiffFiles_SelectedIndexChanged` drives `DiffText`.
  - `DiffText` — diff viewer for selected file.
- **Behavior/layout notes:** `FormCommitDiff.Text` is bound to `CommitDiff.TextChanged` so the window title mirrors the control's computed title (e.g., commit subject). This `CommitDiff` UserControl is the same one embedded as the "Commit" tab inside `FormFileHistory` (see below), so the layouts are visually identical.

---

### FormFileHistory (`CommandsDialogs/FormFileHistory.cs` + `.Designer.cs` + `FormFileHistoryController.cs`)

- **Purpose:** Full file-history browser — shows the commit history (as a revision graph) for a single tracked file, with tabbed views (Commit info+diff, raw Diff, full-file View, Blame) for the selected revision. `FormFileHistoryController` is a small filesystem helper (gets exact on-disk case of a path via Win32 `GetShortPathName`/`GetLongPathName`), not a UI/layout class.
- **Default size / resizable / StartPosition:** `ClientSize = 748×444`; `MinimumSize = 299×198`; `StartPosition = CenterParent`; resizable, `AutoScaleMode.Dpi`.
- **Layout structure:**
  - `ToolStripFilters` (`GitUI.UserControls.FilterToolBar`, `Dock=Top`) — the top toolbar (see below).
  - `splitContainer1` (`Dock=Fill`, horizontal orientation, `SplitterDistance=101`) below the toolbar:
    - Panel1: `RevisionGrid` (`GitUI.RevisionGridControl`) — the revision graph/list for this file's history (top pane), with `ContextMenuStrip = FileHistoryContextMenu`; `Padding=(0,22,0,0)`.
    - Panel2: `tabControl1` (`GitUI.CommandsDialogs.FullBleedTabControl`) — the bottom pane, 4 tabs:
      1. **`CommitInfoTabPage`** ("Commit") — hosts `CommitDiff` (the same `UserControls.CommitDiff` used by `FormCommitDiff`: commit-info header + file list + diff viewer).
      2. **`DiffTab`** ("Diff") — hosts `Diff` (`FileViewer`) showing the raw diff for the file at the selected revision.
      3. **`ViewTab`** ("View") — hosts `View` (`FileViewer`) showing the full file content at that revision.
      4. **`BlameTab`** ("Blame") — hosts `Blame` (`GitUI.Blame.BlameControl`) — full blame view for the file as of the selected revision.
      - Tab removed at runtime for submodules: `tabControl1.RemoveIfExists(BlameTab)`.
- **Toolbar/menu contents in order (`ToolStripFilters`):**
  1. `toolStripSeparator3`
  2. `toolStripSplitLoad` (`ToolStripSplitButton`, icon `ReloadRevisions`, tooltip "Load file history") → dropdown: `loadHistoryOnShowToolStripMenuItem` (checked by default), `loadBlameOnShowToolStripMenuItem` (checked by default)
  3. `ShowFullHistory` (`ToolStripDropDownButton`, icon `FileHistory`, tooltip "Show Full History") → dropdown: `showFullHistoryToolStripMenuItem`, `simplifyMergesToolStripMenuItem`
  4. `toolStripBlameOptions` (`ToolStripDropDownButton`, icon `Blame`, tooltip "Blame options") → dropdown: `blameSettingsToolStripMenuItem` (disabled header), `ignoreWhitespaceToolStripMenuItem`, `detectMoveAndCopyInThisFileToolStripMenuItem`, `detectMoveAndCopyInAllFilesToolStripMenuItem`, separator, `displaySettingsToolStripMenuItem` (disabled header), `displayAuthorFirstToolStripMenuItem`, `showAuthorAvatarToolStripMenuItem`, `showAuthorToolStripMenuItem`, `showAuthorDateToolStripMenuItem`, `showAuthorTimeToolStripMenuItem`, `showLineNumbersToolStripMenuItem`, `showOriginalFilePathToolStripMenuItem`
  5. `gitcommandLogToolStripMenuItem` (`ToolStripButton`, icon `GitCommandLog`, tooltip "Git command log")
  - `FormBrowseMenus` also injects the standard Navigate/View revision-grid menu commands into `FileHistoryContextMenu` at the `toolStripSeparator4` insertion point.
- **`FileHistoryContextMenu`** (right-click on `RevisionGrid`) items in order: `copyToClipboardToolStripMenuItem` (CopyContextMenuItem), separator, `openWithDifftoolToolStripMenuItem` (F3), `diffToolRemoteLocalStripMenuItem` ("Difftool selected < - > local"), `saveAsToolStripMenuItem`, separator, `manipulateCommitToolStripMenuItem` → {`revertCommitToolStripMenuItem`, `cherryPickThisCommitToolStripMenuItem`}, separator, `followFileHistoryToolStripMenuItem` ("Detect and follow renames"), `followFileHistoryRenamesToolStripMenuItem` ("...exact renames and copies only"), separator (then revision-grid Navigate/View commands inserted here).
- **Key named controls and roles:**
  - `RevisionGrid` — the file-history commit list/graph (top pane) — analogous to the main browse revision grid but filtered to a single file's history.
  - `tabControl1` (4 tabs) — described above; `TabControl1SelectedIndexChanged` lazily loads content for the newly active tab (e.g., only loads Blame when the Blame tab is actually selected, respecting `loadBlameOnShowToolStripMenuItem`).
  - `CommitDiff`, `Diff`, `View`, `Blame` — all get `EscapePressed += Close` wired so Esc closes the whole form from any tab.
  - `_formBrowseMenus` — reuses the main browse window's menu-command-set builder to add standard Navigate/View items to this form's context menu.
- **Behavior/layout notes:**
  - FileName path is normalized (`RemoveQuotes().ToPosixPath()`), supporting the “file tree” invocation on Windows.
  - `loadHistoryOnShowToolStripMenuItem` / `loadBlameOnShowToolStripMenuItem` are user toggles that control whether history/blame auto-load when the form is shown (useful to avoid slow `git log --follow` scans on huge files).
  - The Blame tab is removed entirely (not just hidden) when the target path is itself a submodule.
  - `ToolStripFilters.Bind(() => Module, RevisionGrid)` binds a shared branch/path filter bar (same filter toolbar control used in the main browse form) atop the revision grid.

---

### FormBlame (`CommandsDialogs/FormBlame.cs` + `.Designer.cs`)

- **Purpose:** Standalone modal-ish window that is essentially a thin wrapper hosting a single `BlameControl` full-screen, used when blame is invoked directly (not via the File History tabs) for a specific file/revision/line.
- **Default size / resizable / StartPosition:** `ClientSize = 784×762`; `StartPosition = CenterParent`; resizable, `AutoScaleMode.Dpi`.
- **Layout structure:** `blameControl1` (`GitUI.Blame.BlameControl`, `Dock=Fill`) — the entire form is the blame control (see BlameControl details below).
- **Toolbar/menu contents in order:** None on the form itself; all blame commands live in `BlameControl`'s internal context menu.
- **Key named controls and roles:** `blameControl1` — loaded via `LoadBlameAsync(revision, children:null, fileName, revisionGridInfo:null, revisionGridFileUpdate:null, controlToMask:null, Module.FilesEncoding, initialLine)`; `ConfigureRepositoryHostPlugin` wires up e.g. GitHub/GitLab plugin context-menu extensions.
- **Behavior/layout notes:** Window `Text` set to `"Blame ({FileName})"` on Load. `initialLine` lets the caller jump straight to a specific line (e.g., invoked from double-clicking a line in an editor).

---

### BlameControl (`UserControls/BlameControl.cs` + `.Designer.cs` + `.resx`) & GitBlameParser (`UserControls/GitBlameParser.cs`)

- **Purpose:** Core reusable two/three-pane blame viewer: shows per-commit author/date/hash "gutter" text alongside the file's content, synchronized line-by-line, with commit-info header, mouse-hover tooltips, and a rich set of blame-navigation commands (blame previous revision, show changes, copy hash/message).
- **Default size / resizable / StartPosition:** Not a form; UserControl default `Size = 858×740` (design-time), fills its host (`FormBlame`, or the Blame tab of `FormFileHistory`).
- **Layout structure:**
  - `splitContainer1` (horizontal orientation, `FixedPanel=Panel1`, `SplitterDistance=160`)
    - Panel1: `CommitInfo` (`GitUI.CommitInfo.CommitInfo`) — commit metadata header for the currently highlighted/selected blame line's commit. Can be hidden via `HideCommitInfo()` (collapses Panel1 and hides the control).
    - Panel2: `splitContainer2` (vertical orientation, `SplitterDistance=186`)
      - Panel1: `BlameAuthor` (`GitUI.Editor.FileViewer`, read-only, no scrollbars, no line numbers by default) — **left gutter pane**: one synthetic line per source line containing the rendered "author line" text (author name and/or date and/or original file path, per settings) plus an optional avatar image per commit-block; also shows the per-line **age-bucket background color** (see below).
      - Panel2: `BlameFile` (`GitUI.Editor.FileViewer`, read-only) — **right pane**: the actual file content at the blamed revision, line-numbered.
  - `contextMenu` (`ContextMenuStrip`, attached to `BlameAuthor`) items: `blameRevisionToolStripMenuItem` ("Blame &this revision"), `blamePreviousRevisionToolStripMenuItem` ("Blame previous revision" / dynamically retitled "Blame previous **visible** revision" depending on context), `showChangesToolStripMenuItem` ("&Show changes"), separator, `copyToClipboardToolStripMenuItem` → {`commitHashToolStripMenuItem` "Commit &hash", `commitMessageToolStripMenuItem` "Commit &message", `allCommitInfoToolStripMenuItem` "&All commit info"}.
  - `blameTooltip` (`ToolTip`) — shown near the mouse cursor over `BlameAuthor`, rendering `blameCommit.ToString(_gitRevisionSummaryBuilder.BuildSummary)`.
- **Toolbar/menu contents in order:** No toolbar on the control itself (toolbar toggles for author/date/whitespace live one level up, in `FormFileHistory`'s `toolStripBlameOptions` dropdown, which sets `AppSettings.Blame*` flags that this control reads).
- **Key named controls and roles:**
  - `CommitInfo` — updated via `SelectedLineChanged` whenever the user clicks a line in either `BlameAuthor` or `BlameFile`, showing full details of that line's commit (`CommitInfo.Revision` / `SetRevisionWithChildren`).
  - `BlameAuthor` — non-editable synthetic-text view; each visual line corresponds 1:1 to a line of `BlameFile`; blank (repeated) when the same commit spans consecutive lines (`if (line.Commit == lastCommit) gutter.AppendLine(emptyLine)`), so the author/date label is only printed once at the top of each commit-block, GitHub/Blame-style.
  - `BlameFile` — the real file text, `GoToLine` used to scroll to the initially requested line.
- **Behavior/layout notes (color legend, sync scrolling, block highlighting):**
  - **Synchronized scrolling:** `BlameAuthor.VScrollPositionChanged` and `BlameFile.VScrollPositionChanged` mirror each other's `VScrollPosition` via a re-entrancy guard `_changingScrollPosition`; horizontal scroll of `BlameAuthor` is locked to 0 (`BlameAuthor_HScrollPositionChanged` resets `HScrollPosition = 0`) so the gutter never scrolls sideways.
  - **Block highlighting on hover/selection:** `HighlightLinesForCommit(commit)` scans `_blame.Lines` for contiguous runs belonging to the same `GitBlameCommit` and calls `HighlightLines(startLine, endLine, color)` on **both** `BlameAuthor` and `BlameFile`, so hovering a line highlights the full contiguous block for that commit in both panes simultaneously. Highlight color is `_commitHighlightColor` (theme-aware: darker in dark mode, `SystemColors.ControlLight` in light mode) for the block under the mouse, and plain `SystemColors.ControlLight` for the trailing/other detected block.
  - **Age-based color legend:** `AgeBucketGradientColors` is a fixed 7-step Green gradient from ColorBrewer (`#F7FCF5` newest→`#00441B` oldest, adapted for dark mode via `AdaptBackColor()`). `CalculateBlameGutterData` buckets every blamed line by its commit's `AuthorTime` between "now" and an `ArtificialOldBoundary` (`DateTime.Now.AddYears(-3)`, or the oldest commit if older), assigning each line an `AgeBucketIndex`/`AgeBucketColor` — i.e., lines from very old commits are darkest green, most recent are lightest — this powers a heat-map-like "recency" gutter, though the age-bucket coloring is applied only when `AppSettings.BlameShowAuthorAvatar` triggers `CalculateBlameGutterData` (data also carries an optional per-commit `Avatar` image fetched via `AvatarService`).
  - **Toggle-able display fields** (all read from `AppSettings`, set via the `FormFileHistory` "Blame options" dropdown, applied in `BuildAuthorLine`): `BlameShowAuthor`, `BlameShowAuthorDate`, `BlameShowAuthorTime` (adds time-of-day to date format), `BlameShowOriginalFilePath` (appends original filename when renamed), `BlameDisplayAuthorFirst` (author-then-date vs date-then-author ordering), `BlameShowLineNumbers` (`UpdateShowLineNumbers()` toggles `BlameAuthor.ShowLineNumbers`), `BlameShowAuthorAvatar` (fetch & render avatar bitmap per commit block via `AvatarService.DefaultProvider.GetAvatarAsync`), plus (managed at the git-blame-invocation level, not in this control directly) ignore-whitespace / detect-move-copy settings passed as blame flags into `Module.Blame(...)`.
  - **"Blame previous revision"** (`blamePreviousRevisionToolStripMenuItem`) uses `GitBlameParser.GetOriginalLineInPreviousCommit` (`UserControls/GitBlameParser.cs`): it runs `git diff -U0 --diff-algorithm=... [--find-renames] [--find-copies] [--ignore-all-space] <parent> <commit> -- <file>`, parses unified-diff chunk headers with a regex (`@@ -old,-count +new,+count @@`) to map the currently-selected line number back to its line number in the parent commit, then re-invokes blame against that parent/line — allowing "step back through history" navigation one block at a time.
  - `InitSplitterManager` registers both split containers with a shared `NestedSplitterManager` so splitter positions persist/sync with app-wide splitter state.

---

### FormReflog (`CommandsDialogs/FormReflog.cs` + `.Designer.cs`)

- **Purpose:** Browses `git reflog` entries for a chosen ref (HEAD, local branch, or remote branch), allowing the user to create a branch at a reflog entry or hard/soft-reset the current branch to it.
- **Default size / resizable / StartPosition:** `ClientSize = 782×555`; `MinimumSize = 400×200`; `MinimizeBox=false`; `StartPosition = CenterParent`; resizable, `AutoScaleMode.Dpi` (uses `SizeF(120,120)` base — i.e. authored at 125% DPI).
- **Layout structure:**
  - `tableLayoutPanel1` (`Dock=Fill`, 2 columns, 3 rows: auto / 40px absolute / auto)
    - Row 0 (spans both columns): `lblDirtyWorkingDirectory` (red-text warning label, only visible when working dir is dirty: "Warning: you've got changes in your working directory that could be lost if you want to reset the current branch to another commit...")
    - Row 1, Col 0: `branchesPanel` (`FlowLayoutPanel`) → `label2` ("Reference:"), `Branches` (`ComboBox`, DropDownList, autocomplete, populated with `HEAD` + all local branches + all remote branches)
    - Row 1, Col 1: `currentBranchPanel` (`FlowLayoutPanel`) → `label1` ("Display reflog for:"), `linkCurrentBranch` (`LinkLabel`, shows "current branch (name)", hidden when HEAD is detached), `linkHead` (`LinkLabel`, "HEAD")
    - Row 2 (spans both columns): `gridReflog` (`DataGridView`, read-only, single-select, full-row-select, no add/delete/resize rows) — columns: `Sha` ("SHA-1"), `Ref` ("Ref"), `Action` ("Action")
  - `contextMenuStripReflog` (right-click on grid) items: `copySha1ToolStripMenuItem` ("Copy SHA-1"), `createABranchOnThisCommitToolStripMenuItem` ("Create a branch on this commit..."), `resetCurrentBranchOnThisCommitToolStripMenuItem` ("Reset current branch to this commit...", disabled if HEAD is detached).
- **Toolbar/menu contents in order:** No toolbar strip; controls are the reference combo + current-branch/HEAD links described above, positioned above the grid.
- **Key named controls and roles:**
  - `Branches` — select which ref's reflog to view; `Branches_SelectedIndexChanged` runs `git reflog --no-abbrev <ref>` and parses lines with regex `^(?<sha>[^ ]+) (?<ref>[^:]+): (?<action>.+)$` into `RefLine` records, bound to `gridReflog` via a `SortableRefLineList`.
  - `linkCurrentBranch` / `linkHead` — quick-select shortcuts that set `Branches.SelectedItem`/`SelectedIndex`.
  - Row hover highlighting: `gridReflog_MouseMove` manually selects the row under the mouse (custom hover-row behavior via `HitTest`), and `gridReflog_MouseClick` shows the context menu directly at the mouse position (not the default WinForms right-click auto-show).
  - **Actions:** "Create a branch on this commit" opens `FormCreateBranch` preselected at the reflog entry's SHA (`CheckoutAfterCreation=false`, cannot change revision, cannot be orphan). "Reset current branch to this commit" opens `FormResetCurrentBranch` with `ResetType.Soft` if the working dir is dirty (after a Yes/No confirmation dialog) or `ResetType.Hard` if clean.
- **Behavior/layout notes:** `_isDirtyDir` and `_currentBranch`/`_isBranchCheckedOut` (detached-HEAD detection via `DetachedHeadParser.DetachedBranch`) are computed once on `FormReflog_Load`. Grid columns' actual pixel widths are auto-sized (`AutoSizeColumnsMode = AllCellsExceptHeader`); the Designer-time `Width=5` values are placeholders.

---

### FormBisect (`CommandsDialogs/BrowseDialog/FormBisect.cs` + `.Designer.cs`)

- **Purpose:** Small fixed-size control panel that drives an interactive `git bisect` session (start / mark good / mark bad / skip / stop), delegating actual process execution+output display to the shared `FormProcess` console dialog rather than embedding its own log pane.
- **Default size / resizable / StartPosition:** `ClientSize = 248×171`; `AutoSize=true`, `AutoSizeMode=GrowAndShrink`; `FormBorderStyle = FixedDialog`; `MaximizeBox=false`, `MinimizeBox=false`; `StartPosition = CenterParent` — i.e. a small, non-resizable dialog.
- **Layout structure:** No layout panel — five buttons stacked vertically by absolute `Location`/`Anchor` (Top|Left|Right), each 224px wide:
  1. `Start` ("Start bisect") @ y=12
  2. `Bad` ("Mark current revision &bad") @ y=41
  3. `Good` ("Mark current revision &good") @ y=70
  4. `btnSkip` ("&Skip current revision") @ y=101
  5. `Stop` ("Stop bisect", extra bottom margin 12px) @ y=132
- **Toolbar/menu contents in order:** None — the button row *is* the entire UI (per the task's "good/bad/skip button row" — here it's a vertical stack: Start, Bad, Good, Skip, Stop).
- **Bisect state banner / log/output area:** There is **no persistent state banner or embedded log area in `FormBisect` itself.** Instead, every action (`Start_Click`, `Good_Click`, `Bad_Click`, `Stop_Click`, `btnSkip_Click`) invokes `FormProcess.ShowDialog(this, UICommands, arguments: Commands.<Action>(), Module.WorkingDir, input: null, useDialogSettings: ...)`, which pops up the shared git-console output dialog (`FormProcess`) showing the live `git bisect ...` command output/progress (this is where the reader would see "Bisecting: N revisions left to test..." style git output). After `Good`/`Bad`/`Stop`/`Skip`, `FormBisect` immediately calls `Close()` (except `Start`, which stays open and calls `UpdateButtonsState()`).
- **Key named controls and roles:**
  - `Start` — runs `Commands.StartBisect()`; if 2+ revisions were pre-selected in the revision grid, prompts (`_bisectStart` translation string, Yes/No) to auto-bisect the selected range (`ContinueBisect(Good, first)` then `ContinueBisect(Bad, last)`), then closes.
  - `Good` / `Bad` / `btnSkip` — call `ContinueBisect(GitBisectOption.Good/Bad/Skip)`, each running `Commands.ContinueBisect(option)` then closing the form.
  - `Stop` — runs `Commands.StopBisect()` then closes.
  - `UpdateButtonsState()` — toggles `Start.Enabled` vs the other four based on `Module.InTheMiddleOfBisect()`.
- **Behavior/layout notes:** This is a very thin command-dispatch dialog; all real progress/output display is delegated to `FormProcess`, so per the task's requested "log/output area" — it exists only transiently as a separate modal dialog spawned per bisect step, not as an embedded panel within `FormBisect`.

---

### FormApplyPatch (`CommandsDialogs/FormApplyPatch.cs` + `.Designer.cs`)

- **Purpose:** Applies one or more `.patch`/mailbox-format patch files (or a directory of them) to the working tree, handling conflict resolution/skip/abort during a `git am`/patch-apply session.
- **Default size / resizable / StartPosition:** `ClientSize = 711×436`; `MinimumSize = 720×410` (note: slightly larger than `ClientSize`, DPI-scaling artifact); `StartPosition = CenterParent`; resizable; `AcceptButton = Apply`.
- **Layout structure:**
  - `MainLayoutPanel` (`TableLayoutPanel`, `Dock=Fill`, 2 columns [100%, auto], 2 rows [auto, 100%])
    - Row 0, Col 0: `PanelTL` (`Panel`) — patch source selector: `PatchFileMode` (RadioButton, checked by default, "Patch &file") + `PatchFile` (TextBox) + `BrowsePatch` (Button) on one row; `PatchDirMode` (RadioButton, "Patch &directory") + `PatchDir` (TextBox, disabled unless selected) + `BrowseDir` (Button) on the row below.
    - Row 0, Col 1: `PanelTR` (`FlowLayoutPanel`, top-down) → `Apply` (Button, "Apply patch", `DialogResult.OK`), `IgnoreWhitespace` (CheckBox, "&Ignore Wh.spc."), `SignOff` (CheckBox, "Sign-&Off")
    - Row 1, Col 0: `PatchGrid` (`GitUI.PatchGrid`, `Dock=Fill`) — grid/list of the patch file(s) queued to apply (shows progress: current/applied/skipped)
    - Row 1, Col 1: `PanelBR` (`FlowLayoutPanel`, top-down) — action buttons, most only enabled mid-patch-session:
      - `MergeToolPanel` (colored banner Panel) → `Mergetool` (Button, "&Solve conflicts", highlighted with `SystemColors.ControlText` background + `>text<` decoration when active)
      - spacer `panel2`
      - `AddFiles` (Button, "&Add files")
      - spacer `panel3`
      - `ContinuePanel` (colored banner Panel) → `Resolved` (Button, "Conflicts resolved", similarly highlighted when it's the active next step)
      - `Skip` (Button, "S&kip patch")
      - `Abort` (Button, "A&bort patch")
      - `SolveMergeConflicts` (Button, `BackColor = OtherColors.MergeConflictsColor`, text "There are unresolved merge conflicts", only `Visible` during conflicted merges — a big alternate call-to-action banner button)
- **Toolbar/menu contents in order:** No menu/toolbar strip; the "toolbar" role is played by the button panels described above.
- **Key named controls and roles:**
  - `PatchFileMode` / `PatchDirMode` — mutually exclusive radio buttons switching between single-file vs directory-of-patches mode; toggling re-runs `EnableButtons()` which flips `Enabled`/`ReadOnly` on the corresponding text box + browse button.
  - `Apply` — dispatches either `Commands.ApplyDiffPatch` (if the file looks like a raw `git diff -p` / `Index:` style patch, sniffed via `IsDiffFile`) or `Commands.ApplyMailboxPatch` (`git am`-style, honoring `IgnoreWhitespace`/`SignOff`) through `FormProcess.ShowDialog`; directory mode streams via `Module.ApplyPatch`.
  - `Mergetool` — calls `UICommands.StartResolveConflictsDialog`; visually emphasized (`>text<`, dark banner) and becomes the form's `AcceptButton` whenever `Module.InTheMiddleOfConflictedMerge()`.
  - `Resolved` — runs `Commands.Resolved()` (i.e., `git am --continue`-equivalent workflow) to proceed past a resolved conflict; emphasized similarly and becomes `AcceptButton` when `Module.InTheMiddleOfPatch()` and not conflicted.
  - `Skip` / `Abort` — run `Commands.Skip()` / `Commands.Abort()`.
  - `PatchGrid` — a `PatchGrid` custom control tracking `PatchFile` objects, including a static `Skipped` list shared across `Apply`/`Skip` clicks so skipped patches stay flagged.
- **Behavior/layout notes:** `EnableButtons()` is the central state machine, called after every action and on load, branching UI enablement into two modes: **"idle" (not mid-patch)** — patch source selectable, only `Apply` active — vs **"mid-patch"** — source locked, `AddFiles`/`Resolved`/`Mergetool`/`Skip`/`Abort` active depending on whether a merge conflict is specifically active. Banner panels (`ContinuePanel`, `MergeToolPanel`) change `BackColor` to visually flag which action is currently expected next.

---

### FormFormatPatch (`CommandsDialogs/FormFormatPatch.cs` + `.Designer.cs`)

- **Purpose:** Generates one or more `git format-patch` files from selected revision(s) in a revision grid, saving them to a chosen output directory.
- **Default size / resizable / StartPosition:** `ClientSize = 1030×665`; `MinimumSize = 558×395`; `MaximizeBox=false`, `MinimizeBox=false`; `StartPosition = CenterParent`; still resizable (no `FixedDialog`), `AutoScaleMode.Dpi` (authored at 125% DPI, `SizeF(120,120)`).
- **Layout structure:**
  - `tableLayoutPanelForm` (`Dock=Fill`, 2 columns [100%, auto], 3 rows [auto, 100%, auto])
    - Row 0 (spans both cols): `tableLayoutPanelSaveTo` (3 columns [auto, 100%, auto]) → `lblPatches` ("Patch:"), `OutputPath` (TextBox, anchored L/R, autocomplete directories), `Browse` (Button, "Browse", anchored top/right)
    - Row 1 (spans both cols): `RevisionGrid` (`GitUI.RevisionGridControl`, `Dock=Fill`) — the full commit graph/list to pick revision(s) from
    - Row 2, Col 0: `flowLayoutPanelBranch` (`FlowLayoutPanel`) → `SelectedBranch` (Label, e.g. "Current branch: main"), `CurrentBranch` (Label, empty at design time)
    - Row 2, Col 1: `FormatPatch` (Button, "Create patch(es)", anchored bottom/right)
- **Toolbar/menu contents in order:** No toolbar strip; the Patch-output row (label/textbox/Browse) sits above the revision grid, and the branch-label/FormatPatch-button row sits below it.
- **Key named controls and roles:**
  - `OutputPath` — target directory for generated patches; persisted to `AppSettings.LastFormatPatchDir` on text change (only if it's an existing directory).
  - `Browse` — `OsShellUtil.PickFolder` folder picker.
  - `RevisionGrid` — `ShowUncommittedChangesIfPossible = false` (no working-dir/index rows since patches need real commits); on Load, `RevisionGrid.Load()` populates it and `SelectedBranch.Text` shows `"Current branch: <name>"`.
  - `FormatPatch` — reads `RevisionGrid.GetSelectedRevisions(SortDirection.Descending)`; behavior branches on selection count:
    - 0 selected → error message ("You need to select at least one revision").
    - 1 selected → single-commit patch: `rev1` = first parent (or empty for root commit), `rev2` = the commit itself.
    - 2 selected → range patch between the two (parent of the older → the newer).
    - 3+ selected → generates one numbered patch file per revision in the selection (each against its own first parent), building a combined result string.
    - On completion shows a result message box (success paths/list, or a failure message if `Module.FormatPatch` returned empty).
- **Behavior/layout notes:** No embedded diff viewer in this form — the revision grid itself is the primary content; the only outputs are the generated files on disk plus the summary MessageBox.

---

### FormFindInCommitFilesGitGrep (`Editor/FormFindInCommitFilesGitGrep.cs` + `.Designer.cs`)

- **Purpose:** A small, borderless-position "Find" dialog (styled like a Find/Replace box) that searches file contents within a commit using `git grep`, driving an external results panel via callback delegates rather than showing results itself.
- **Default size / resizable / StartPosition:** `ClientSize = 425×144`; `FormBorderStyle = FixedDialog`; `MaximizeBox=false`, `MinimizeBox=false`; `StartPosition = Manual` (positioned programmatically, likely near the invoking control since `enablePositionRestore: false` is passed to the base `GitExtensionsDialog`); `HelpButton = true`; not resizable. Base class is `GitExtensionsDialog` (shared with `FindAndReplaceForm`), contributing standard `MainPanel` / `ControlsPanel` regions.
- **Layout structure:**
  - `MainPanel` (inherited region, `Padding=9`, `Size=425×103`)
    - `label1` ("Fi&nd what:") @ (12,9)
    - `cboFindInCommitFilesGitGrep` (`WatermarkComboBox`, watermark "git-grep regular expression...", anchored L/R) @ (90,6)
    - `lblOptions` ("&Options:") @ (12,35)
    - `txtOptions` (TextBox, anchored L/R, extra git-grep CLI args) @ (90,32)
    - `chkMatchCase` ("Match &case") @ (90,58)
    - `chkMatchWholeWord` ("Match &whole word") @ (90,81)
  - `ControlsPanel` (inherited region, positioned below `MainPanel` at y=50, `Size=425×41`)
    - `chkShowSearchBox` ("&Show 'Find in commit files using git-grep'", anchored, acts as a persistent visibility toggle for an external filter box) @ (89,8)
    - `btnSearch` (Button, "&Find", `DialogResult.Cancel` — i.e., doesn't literally close-with-OK; instead search is triggered manually and then handled via `FormClosing`) @ (337,8), anchored bottom/right
- **Toolbar/menu contents in order:** None — this is a compact fixed dialog with the fields listed above (no menu strip).
- **Key named controls and roles:**
  - `cboFindInCommitFilesGitGrep` — the git-grep regex/expression input, with a persisted MRU dropdown (`SetSearchItems`).
  - `txtOptions` — free-form extra CLI options appended to the `git grep` invocation, persisted to `AppSettings.GitGrepUserArguments`.
  - `chkMatchCase` — inverted onto `AppSettings.GitGrepIgnoreCase` (`Value = !Checked`).
  - `chkMatchWholeWord` — persisted to `AppSettings.GitGrepMatchWholeWord`.
  - `chkShowSearchBox` — persisted to `AppSettings.ShowFindInCommitFilesGitGrep`; when toggled (after initial load, guarded by `_hasLoaded`), invokes `FindInCommitFilesGitGrepToggle` callback so the host (e.g., a diff/blame viewer) shows/hides an inline "find in commit files" filter bar.
  - `btnSearch` — invokes `FilesGitGrepLocator?.Invoke(GitGrepExpressionText)` — the actual search execution is delegated entirely to the caller via this `Action<string>` delegate; this form has no results grid/list of its own.
- **Behavior/layout notes:**
  - `ProcessCmdKey` intercepts Escape to `Close()` the dialog directly (bypassing normal focus/selection-clear semantics).
  - `FormClosing` calls `FilesGitGrepLocator?.Invoke("")` (clearing the external search) if the expression is empty or the "show search box" checkbox is unchecked — i.e., closing the dialog without an active/visible search resets the caller's filtered state.
  - `ShowInTaskbar = false` and non-resizable `FixedDialog` styling mark this as a lightweight, tool-window-style popup rather than a full application window.


---

## Part 7: Merge Conflicts, Rebase, Cherry-pick/Revert, Stash, Submodules, Worktrees, Repo Maintenance

### 1. FormResolveConflicts (`CommandsDialogs/FormResolveConflicts.cs` + `.Designer.cs`) / MergeConflictHandler (`CommandsDialogs/MergeConflictHandler.cs`)

**Purpose:** Central dialog for resolving unresolved `git merge`/`rebase`/`cherry-pick`/`patch-apply` conflicts — lists conflicted files, offers per-file "choose local/remote/base", external mergetool launch, and rescans/aborts the in-progress operation.

**Default size / resizable / StartPosition:** `ClientSize = 619×392`; `MinimumSize = 450×299` (resizable, no `FormBorderStyle` override ⇒ sizable); `StartPosition = CenterParent`. `AcceptButton = merge`.

**Layout structure (top→bottom / left→right):**
- Root `tableLayoutPanel4` (Dock=Fill, 2 cols × 3 rows: row0=100% fill, row1=auto, row2=Absolute 30):
  - **[0,0] `tableLayoutPanel5`** (Dock=Fill, 1 col, 4 rows: auto/100%/auto/Absolute 20) — the main conflict list panel:
    - Row0: `label1` "Unresolved merge conflicts"
    - Row1 (100% fill): **`ConflictedFiles`** `DataGridView` (Dock=Fill, `AutoSizeColumnsMode=Fill`, `SelectionMode=FullRowSelect`, `ReadOnly=true`, `RowHeadersVisible=false`) bound via `gitItemBindingSource` (type `GitItem`). Columns: `FileName` (Fill-sized, "Filename") and hidden `authorDataGridViewTextBoxColumn1` ("Author", `Visible=false`). Context menu = `ConflictedFilesContextMenu`.
    - Row2: `tableLayoutPanel3` (3 cols: auto/100%/auto) — status/merge strip: `pictureBox1` (Information icon, `BackgroundImageLayout=None`), `conflictDescription` label ("Select file", changes to describe conflict e.g. deleted-locally/modified-remotely), `merge` Button ("Merge", image `SelectBranch`, `ContextMenuStrip=ConflictedFilesContextMenu`).
    - Row3 (Absolute 20): reserved/spacer row.
  - **[1,0] `flowLayoutPanel1`** (Dock=Fill, `FlowDirection=TopDown`, `AutoSize`) — right-hand action button stack: `openMergeToolBtn` ("Open in <mergetool>"), `startMergetool` ("Start mergetool"), `Rescan` ("Rescan merge conflicts"), `Reset` ("&Reset" = Abort), `progressBar` (initially `Visible=false`, shown during long operations).
  - **[0,1] `tableLayoutPanel1`** (spans both columns, 2 cols × 3 rows) — Base/Local/Remote filename display: `labelLocalCurrent`/`localFileName`, `labelBase`/`baseFileName`, `labelRemoteIncoming`/`remoteFileName` (each starts as "...").
  - **[0,2] `gotoUserManualControl1`** — bottom-left "Go to manual" link (`ManualSectionAnchorName="handle-merge-conflicts"`).

**Toolbar/menu contents (in order) — `ConflictedFilesContextMenu` (right-click on grid row / merge button):**
1. `OpenMergetool` — "Open in mergetool"
2. `customMergetool` — "Open in &mergetool" (custom scripted mergetool, e.g. kdiff3/diffmerge/smerge/tortoisemerge specific 2-way merge handling via `Use2WayMerge`)
3. `ContextMarkAsSolved` — "Mark conflict as solved"
4. separator
5. `ContextChooseLocal` (Ctrl+1) — text varies: "Choose local/current (ours)" for merge vs "(theirs)" for rebase
6. `ContextChooseRemote` (Ctrl+2) — "Choose remote/incoming (theirs)"/"(ours)" symmetrically
7. `ContextChooseBase` (Ctrl+3) — "Choose base"
8. separator
9. `ContextOpenLocalWith` / `ContextOpenRemoteWith` / `ContextOpenBaseWith` — "Open … with"
10. separator
11. `ContextSaveLocalAs` / `ContextSaveRemoteAs` / `ContextSaveBaseAs`
12. separator
13. `openToolStripMenuItem` "Open", `openWithToolStripMenuItem` "Open With", `openFolderToolStripMenuItem` "Show in folder" (icon `BrowseFileExplorer`)
14. separator
15. `fileHistoryToolStripMenuItem` "File history"

**Key named controls and roles:**
- `ConflictedFiles` (DataGridView, the conflicted-files grid — filename + hidden author column; per-row action is via context menu/buttons, not inline cell buttons)
- `openMergeToolBtn` / `startMergetool` — open external merge tool for selected file
- `Rescan` — re-runs `git status`-style rescan of conflicts (calls `Module` to refresh conflict list)
- `Reset` — "Abort"-equivalent; triggers `ShowAbortMessage()` → confirms via `MessageBoxes.Show` (Yes/No) then a second suppressible confirmation (`AppSettings.DontConfirmSecondAbortConfirmation`) before deleting/reset
- `merge` — the "Continue merge"-style action button (mnemonic-labelled "Merge"); it is also `AcceptButton`
- `progressBar` — shown/hidden via `StartProgressBarWithMaxValue`/`StopAndHideProgressBar`/`IncrementProgressBarValue` during batch operations (e.g., resolving many files)
- `MergeConflictHandler.HandleMergeConflicts()` (static helper, not a form) — entry point invoked by the main app after an operation completes; if `Module.InTheMiddleOfConflictedMerge()`, shows `MessageBoxes.ConfirmResolveMergeConflicts` then opens `FormResolveConflicts` via `commands.StartResolveConflictsDialog(owner, offerCommit)`; afterwards checks `InTheMiddleOfPatch()` (offers `StartApplyPatchDialog`) or `InTheMiddleOfRebase()` (offers `StartTheContinueRebaseDialog`).

**Behavior/layout notes:**
- No literal "Continue merge"/"Abort" buttons exist by that name; `merge` (AcceptButton) plays the "continue" role once all conflicts are solved (offers a commit dialog via `MessageBoxes.ConfirmSuppressible` when `_offerCommit` and not mid-patch/mid-rebase), and `Reset` plays the "Abort" role.
- Each conflicted file does **not** have inline per-row buttons in the grid; all "keep base/local/remote" and "mark resolved" actions are exposed via the context menu (also reachable by keyboard shortcuts Ctrl+1/2/3) and the side-panel buttons.
- Binary files use a special `BinaryFilesChooseLocalBaseRemote` flow (choose local/base/remote via a small prompt, since mergetool diff view doesn't apply to binaries).
- `_offerCommit` constructor flag (`FormResolveConflicts(IGitUICommands commands, bool offerCommit = true)`) toggles whether resolving the last conflict auto-prompts to open the commit dialog.
- Labels for "local"/"remote" dynamically swap ours/theirs semantics depending on whether the operation is a merge or a rebase (`_inTheMiddleOfRebase`).

---

### 2. FormRebase (`CommandsDialogs/FormRebase.cs` + `.Designer.cs`)

**Purpose:** Configure and run `git rebase` (regular or interactive), and manage an in-progress rebase (continue/skip/abort, add files, commit, edit todo, solve conflicts).

**Default size / resizable / StartPosition:** `ClientSize = 1034×461` (`MainPanel` 1034×420 + `ControlsPanel` 1034×41); `MinimumSize = 1050×500`; `StartPosition = CenterParent`; uses the shared `GitExtensionsDialog` base (`MainPanel`/`ControlsPanel` split with a fixed bottom command bar). `AcceptButton = btnRebase`.

**Layout structure:**
- `MainPanel` (top region) contains `MainLayout` `TableLayoutPanel` (2 cols: auto / 100%, + Absolute 20 spacer col):
  - **Col0: `PanelLeftImage`** (`Help.HelpImageDisplayUserControl`) — big illustrative diagram (`Image1 = HelpCommandRebase`), togglable via `AppSettings.DontShowHelpImages`, with hover-alternate-image support (`IsOnHoverShowImage2`).
  - **Col1: `PanelMiddle`** `TableLayoutPanel` (1 col, 9 rows), top→bottom:
    1. `lblRebase` — "Rebase current branch on top of another branch"
    2. `PanelCurrentBranch` (FlowLayoutPanel) — `lblCurrent` "Current branch:" + `Currentbranch` (value label)
    3. `rebasePanel` (FlowLayoutPanel) — `label2` "&Rebase on", `cboBranches` (branch combo, autocomplete), `llblShowOptions` LinkLabel "Show options" (toggles the options panels' visibility)
    4. `flpnlOptionsPanelTop` (FlowLayoutPanel, wraps) — checkboxes: `chkInteractive` "&Interactive Rebase", `chkPreserveMerges` "&Preserve Merges", `chkAutosquash` "Autos&quash" (enabled only with interactive), `chkStash` "A&uto stash" (enabled only with interactive), `chkIgnoreDate` "Ignore &date" (tooltip explains it sets author date = commit date), `chkCommitterDateIsAuthorDate` "Co&mmitter date is author date", `checkBoxUpdateRefs` "Update dependent r&efs"
    5. `flpnlOptionsPanelBottom` (FlowLayoutPanel) — `chkSpecificRange` "Specific ra&nge", `lblRangeFrom` "&From (exc.)", `txtFrom` (disabled unless range checked), `btnChooseFromRevision` (opens revision picker), `lblRangeTo` "&To", `cboTo` (branch/revision combo)
    6. (Absolute 8px spacer row)
    7. `lblCommitsToReapply` — "Commits to re-apply:"
    8. (100% fill row) **`PatchGrid`** (custom `PatchGrid` UserControl, `IsManagingRebase = true`) — the commit list being replayed (see below)
    9. `tlpnlSecondaryControls` (2-col 50/50 TableLayoutPanel): left `flowLayoutPanel1` = `btnAddFiles` "&Add files", `btnCommit` "C&ommit...", `btnEditTodo` "&Edit todo..."; right `flowLayoutPanel2` (RightToLeft flow) = `btnSkip` "S&kip currently applying commit"
    10. (Absolute 20px spacer row)
- `ControlsPanel` (bottom bar, standard GitExtensionsDialog region): `btnAbort` "A&bort", `btnContinueRebase` "&Continue rebase", `MergeToolPanel` (a highlighted panel containing `btnSolveConflicts` "&Solve conflicts", shown only mid-conflict), `btnRebase` "Rebase" (image `Rebase`, click → `OkClick`).
- Floating overlay: `btnSolveMergeconflicts` — a salmon-colored (`Color.Salmon`), flat-styled banner button anchored bottom-left, text "There are unresolved merge conflicts", `Visible=false` by default, shown when conflicts are detected; clicking it opens the mergetool/solve-conflicts flow (`SolveMergeConflictsClick`).

**Interactive rebase UI — exact behavior:** There is **no custom in-app pick/squash/edit/drop/reorder todo-list editor grid**. `chkInteractive` merely passes `--interactive` (plus `--autosquash`/`--autostash` options) to the underlying `git rebase` command. The "**&Edit todo...**" button (`btnEditTodo`, `EditTodoClick`) invokes `Commands.EditTodoRebase()` and runs it through `FormProcess.ShowDialog(...)` — i.e., it launches `git rebase --edit-todo`, which opens the user's configured **external** text editor (GIT_SEQUENCE_EDITOR) to hand-edit the todo list; GitUI does not render its own pick/squash/edit/drop rows. After the external editor closes, `PatchGrid.Initialize()` re-reads state, and if the rebase is no longer in progress the form closes.

**`PatchGrid` control (`UserControls/PatchGrid.cs/.Designer.cs`)** — reused by FormRebase to show "commits to reapply": a `DataGridView` (`Patches`, Dock=Fill, `AutoSizeColumnsMode=Fill`, `BackgroundColor=ControlLight`, `BorderStyle=None`, bound to `patchFileBindingSource` of type `PatchFile`) with columns in order: `Status`, `Action`, `FileName` ("Name"), `subjectDataGridViewTextBoxColumn` ("Subject"), `authorDataGridViewTextBoxColumn` ("Author"), `dateDataGridViewTextBoxColumn` ("Date"), `CommitHash` ("Commit hash"). Double-click a row (`Patches_DoubleClick`) shows patch details. `SetSkipped()` marks skipped-commit rows. This is a **read-only progress/status list**, not an editable reorder grid.

**Key named controls and roles:**
- `btnContinueRebase` (labelled "&Continue rebase") — resumes rebase after conflicts resolved (`ResolvedClick`)
- `btnAbort` — aborts the rebase (`AbortClick`)
- `btnSkip` — skips the currently-applying commit (`SkipClick`)
- `btnSolveConflicts` (inside `MergeToolPanel`) — opens mergetool (`MergetoolClick`)
- `btnAddFiles` — opens `FormAddFiles` to stage untracked files mid-rebase-conflict
- `btnCommit` — opens commit dialog mid-rebase
- Conflict banner: `btnSolveMergeconflicts` (salmon banner)

**Behavior/layout notes:**
- `PanelLeftImage` illustration adapts to theme via `.AdaptLightness()`.
- Options panels (`flpnlOptionsPanelTop`/`Bottom`) start collapsed/hidden unless `AppSettings.AlwaysShowAdvOpt`; `llblShowOptions` link toggles visibility.
- `chkAutosquash`/`chkStash` are disabled unless `chkInteractive` is checked (`chkInteractive_CheckedChanged`).
- Mnemonic map is explicitly documented in a `#region Mnemonics` comment block (A=Add files, B=Abort, C=Continue, D=Ignore date, E=Update refs, F=From, I=Interactive, K=Skip, M=Committer date, N=Specific range, O=Commit, P=Preserve Merges, Q=Autosquash, R=Rebase on, S=Solve conflicts, T=To, U=Auto stash).

---

### 3. FormCherryPick (`CommandsDialogs/FormCherryPick.cs` + `.Designer.cs`)

**Purpose:** Cherry-pick a single (or a merge) commit onto the current branch.

**Default size / resizable / StartPosition:** `ClientSize=614×413`; `MinimumSize=630×370`; `MaximizeBox=false`, `MinimizeBox=false`, `SizeGripStyle.Hide`, `HelpButton=true`; `StartPosition=CenterParent`; `AcceptButton=btnPick`, `CancelButton=btnAbort`.

**Layout structure:** `MainPanel` (auto-size) → `tlPnlMain` `TableLayoutPanel` (1 col, 7 rows), top→bottom:
1. `lblBranchInfo` — "Cherry pick this commit:"
2. `commitSummaryUserControl1` (`CommitSummaryUserControl`, min size 440×160) — shows the target commit's summary/message/author/date
3. `chooseRevPanel` (FlowLayoutPanel, RightToLeft) — `lblAnotherRev` "C&hoose another revision:" + `btnChooseRevision` (image `SelectRevision`, opens revision-picker)
4. `lblParents` — "This commit is a merge, select &parent:" (only relevant/visible for merge commits)
5. `lvParentsList` (100% fill row) — `NativeListView` (Details view, `FullRowSelect`, `MultiSelect=false`) with columns: "No." (43px), "Message" (291px), "Author" (120px), "Date" (80px) — lists parent commits of a merge so the user can choose which parent to diff against
6. `cbxAutoCommit` — "&Automatically create a commit"
7. `cbxAddReference` — "A&dd commit reference to commit message" (adds "(cherry picked from commit …)" trailer)

`ControlsPanel` (bottom bar): `btnPick` "&Cherry pick", `btnAbort` "A&bort".

**Key named controls and roles:** `btnChooseRevision` opens a revision-grid chooser dialog to cherry-pick an arbitrary commit instead of the one passed in; `lvParentsList` only meaningful/enabled when `Revision` is a merge commit (`_isMerge`-style logic mirrors `FormRevertCommit`).

**Behavior/layout notes:** `ManualSectionAnchorName = "cherry-pick-commit"` (help link target). Column widths are DPI-scaled at runtime.

---

### 4. FormRevertCommit (`CommandsDialogs/FormRevertCommit.cs` + `.Designer.cs`)

**Purpose:** Revert a single commit (`git revert`), with parent selection for merge commits.

**Default size / resizable / StartPosition:** `ClientSize=614×352`; `MinimumSize=630×362`; `MaximizeBox/MinimizeBox=false`; `SizeGripStyle.Hide`; `StartPosition=CenterParent`; `AcceptButton=Revert`, `CancelButton=btnAbort`.

**Layout structure:** Nearly identical to FormCherryPick minus the "choose another revision" panel: `tlPnlMain` (1 col, 5 rows):
1. `BranchInfo` — "Revert this commit:"
2. `commitSummaryUserControl1`
3. `ParentsLabel` — "This commit is a merge, select &parent:"
4. `lvParentsList` (100% fill) — same 4-column (No./Message/Author/Date) `NativeListView` as cherry-pick, for choosing which parent to diff a merge commit against when reverting
5. `AutoCommit` — "&Automatically create a commit"

`ControlsPanel`: `Revert` "&Revert this commit", `btnAbort` "A&bort".

**Behavior/layout notes:** Class exposes public `GitRevision Revision` property set via constructor; no "Add reference" checkbox (unlike cherry-pick) since revert commit messages already reference the reverted SHA by convention.

---

### 5. FormStash (`CommandsDialogs/FormStash.cs` + `.Designer.cs`)

**Purpose:** Full-featured stash manager — list existing stashes, view diff of a selected stash, stash current changes (all or selected files), apply/pop, drop.

**Default size / resizable / StartPosition:** `ClientSize=1416×1040` (large default, scaled via `AutoScaleDimensions=192×192` = 200% DPI baseline); `MinimumSize=1254×885`; resizable; `StartPosition=CenterParent`; `CancelButton=null` (Esc handled manually via `View.EscapePressed`).

**Layout structure:** Root `splitContainer1` (Dock=Fill, `FixedPanel=Panel1`, `SplitterDistance=280`, `SplitterWidth=5`):
- **Panel1 (left, fixed width 280, min 170)** → `tableLayoutPanel2` (1 col, 5 rows):
  1. `toolStrip1` (`ToolStripEx`, no border/grip) — `showToolStripLabel` "S&how:" + `Stashes` (`ToolStripComboBox`, DropDownList, width 200, lists existing stashes: message/date/branch identified stash entries)
  2. (100% fill) `panel1` containing overlapping `Stashed` (`FileStatusList`, `GroupByRevision=true` — the changed-files list for the currently selected stash) and `Loading` (`LoadingControl`, animated spinner, `Visible=false` until a long op runs)
  3. `StashMessage` (RichTextBox, read-only, `BackColor=SystemColors.Info`, borderless) — shows the stash's message text
  4. `messageLabel` — "&Message:" caption
  5. `tableLayoutPanel1` (2×5 grid) — action buttons stacked (each spans both columns except the two checkboxes):
     - Row0: `StashKeepIndex` "&Keep index" (col0) + `chkIncludeUntrackedFiles` "&Include untracked files" (col1) — the two stash-mode checkboxes
     - Row1: `Stash` "S&tash all changes" (button, big 50px-tall)
     - Row2: `StashSelectedFiles` "Stash &selected changes"
     - Row3: `Clear` "&Drop Selected Stash"
     - Row4: `Apply` "&Apply Selected Stash"
- **Panel2 (right, fill)** → `View` (`GitUI.Editor.FileViewer`, Dock=Fill) — diff preview pane for the selected stashed file/stash.

**Toolbar contents:** `toolStrip1` = [`showToolStripLabel` "Show:"] [`Stashes` combo].

**Key named controls and roles:**
- `Stashes` (ToolStripComboBox) — stash selector (message shown as item text; date/branch metadata read from `GitStash` model, `gitStashBindingSource`)
- `Stashed` (FileStatusList) — file list for the selected stash
- `View` (FileViewer) — diff preview pane
- `StashKeepIndex` / `chkIncludeUntrackedFiles` — the two well-known stash checkboxes ("keep index" / "include untracked")
- `Stash` — stash all changes (`StashClick` → `UICommands.StashSave(..., includeUntracked, keepIndex, msg)`)
- `StashSelectedFiles` — stash only files selected in `Stashed` list
- `Apply` — apply selected stash (`ApplyClick`, i.e. pop/apply semantics per app settings)
- `Clear` — drop the selected stash (`ClearClick`)
- `StashMessage` — read-only display of the stash's original message (editable box for typing a new stash's message when about to create one)

**Behavior/layout notes:** `AppSettings.StashKeepIndex`/`AppSettings.IncludeUntrackedFilesInManualStash` persist checkbox state across sessions (loaded on `FormStashLoad`, saved on `FormStashFormClosing`). `splitContainer1_SplitterMoved` and `FormStash_Resize` persist/apply splitter position. No explicit "Pop" button distinct from "Apply" — Apply's underlying command determines apply-vs-pop behavior.

---

### 6. FormMergeSubmodule (`CommandsDialogs/FormMergeSubmodule.cs` + `.Designer.cs`)

**Purpose:** Resolve a conflicted submodule reference (base/local/remote commit SHA mismatch) during a merge/rebase.

**Default size / resizable / StartPosition:** `ClientSize=595×254`; `FormBorderStyle=FixedDialog`; `MaximizeBox/MinimizeBox=false` (fixed, non-resizable); `StartPosition=CenterParent`; `AcceptButton=btOpenSubmodule`.

**Layout structure:** Flat `Controls.Add(...)` list (no table layout), absolute positioning:
- `label2` — "There is a conflict on the submodule:" (top-left)
- `lbSubmodule` — submodule path/name (top-right, set from constructor `filename` param)
- `label1`/`tbBase` — "Base:" + read-only textbox showing base object id (or "deleted")
- `label3`/`tbLocal` — "Local:" + read-only textbox
- `label4`/`tbRemote` — "Remote:" + read-only textbox
- `label5`/`tbCurrent` + `btRefresh` (image `ReloadRevisions`) — "Current:" checkout SHA of the submodule, with a refresh button beside it
- Bottom button row: `btOpenSubmodule` ("Open submodule", image `FolderSubmodule`), `btCheckoutBranch` ("Checkout Branch"), `btStageCurrent` ("Stage Current")

**Key named controls and roles:** `tbBase`/`tbLocal`/`tbRemote`/`tbCurrent` populated from `Module.GetConflictAsync(filename)` (`ConflictData` with `Base`/`Local`/`Remote` `ObjectId`s) and `Module.GetSubmodule(filename).GetCurrentCheckout()`. `btCheckoutBranch.Enabled` only when both base and remote object ids are non-zero. `btStageCurrent` runs `git add` on the submodule path to mark the conflict resolved with the current checkout.

---

### 7. FormSubmodules (`CommandsDialogs/FormSubmodules.cs` + `.Designer.cs`) + SubmodulesDialog/

#### FormSubmodules
**Purpose:** Manage repository submodules — list, view details, add/update/synchronize/remove/pull.

**Default size / resizable / StartPosition:** `ClientSize=782×372`; `MinimumSize=710×350`; resizable; `StartPosition=CenterParent`.

**Layout structure:** `splitContainer1` (Dock=Fill, `FixedPanel=Panel1`, `SplitterDistance=222`, `SplitterWidth=5`):
- **Panel1 (left, fixed 222px)** → `tableLayoutPanel2` (1 col, 2 rows):
  - Row0 (100% fill): **`Submodules`** `DataGridView` (`BorderStyle=None`, `MultiSelect=false`, `AutoGenerateColumns=false`, bound to `gitSubmoduleBindingSource` of type `GitCommands.GitSubmoduleInfo`) — columns: `nameDataGridViewTextBoxColumn` ("Name", Fill-sized), `Status` ("Status")
  - Row1: `AddSubmodule` button ("Add submodule")
- **Panel2 (right)** → `tableLayoutPanel3` (1 col, 2 rows):
  - Row0 (100% fill): `groupBox1` "Details" containing `tableLayoutPanel1` (2-col label/value grid, 7 rows): `label1`/`SubModuleName`, `label2`/`SubModuleRemotePath`, `label3`/`SubModuleLocalPath`, `label4`/`SubModuleCommit`, `label5`/`tableLayoutPanel4` (containing `SubModuleBranch` textbox + `flowLayoutPanel2`→`Pull` button, image `Pull`), `label6`/`SubModuleStatus`. All text fields are read-only `TextBox`es data-bound (`DataBindings.Add("Text", gitSubmoduleBindingSource, "<Field>")`) to the selected submodule's `Name`/`RemotePath`/`LocalPath`/`CurrentCommitId`/`Branch`/`Status`.
  - Row1: `flowLayoutPanel1` (RightToLeft) — `RemoveSubmodule` "Remove", `UpdateSubmodule` "Update" (image `SubmodulesUpdate`), `SynchronizeSubmodule` "Synchronize" (image `SubmodulesSync`)

**Toolbar contents (in visual right-to-left flow order, so left-to-right on screen):** Synchronize, Update, Remove.

**Key named controls and roles:** `Submodules` grid = the submodule list (path/status via Name+Status columns; url/branch/commit shown in the details pane on selection, not as grid columns). `Pull` button (small icon button next to branch field) pulls the submodule's tracked branch.

**Behavior/layout notes:** Selecting a row in `Submodules` updates the "Details" group box via the binding source's current item.

#### SubmodulesDialog/FormAddSubmodule.Designer.cs
**Purpose:** Add a new submodule (`git submodule add`).

**Default size / resizable:** `ClientSize=492×131`; `MaximizeBox/MinimizeBox=false`; `StartPosition=CenterParent`.

**Layout structure:** Flat absolute layout: `label1` "Path to submodule" + `Directory` (ComboBox, autocomplete) + `Browse` button (top row); `label2` "Local path" + `LocalPath` textbox; `label3` "Branch" + `Branch` combo (populated on `BranchDropDown`); `chkForce` "Force" checkbox; `Add` button (bottom-right).

**Key named controls:** `Directory` (remote URL/path to submodule repo), `LocalPath` (target folder inside working copy), `Branch` (branch to track), `chkForce` (force add even if path exists/ignored), `Add`/`Browse` buttons.

---

### 8. WorktreeDialog/ (FormCreateWorktree, FormManageWorktree)

#### FormCreateWorktree
**Purpose:** Create a new `git worktree` (checkout existing branch or create new branch into a new working directory).

**Default size / resizable / StartPosition:** `ClientSize=608×208`; `MaximizeBox/MinimizeBox=false`; `StartPosition=CenterParent`; `AcceptButton=btnCreateWorktree`. Uses `GitExtensionsDialog` base (`MainPanel`/`ControlsPanel`).

**Layout structure:** `MainPanel` → `tlpnlMain` (3 cols: auto/100%/auto, 2 rows):
- Row0 (spans 3 cols): `gbxWhatToCheckout` GroupBox "What to checkout:" containing `tlpnlCheckout` (2-col TableLayoutPanel, 2 rows):
  - Row0: `rbCheckoutExistingBranch` "Checkout an &existing branch:" (radio, checked by default) + `cbxBranches` (branch combo, DropDownList, autocomplete)
  - Row1: `rbCreateNewBranch` "Create a &new branch:\n(from current commit)" (radio) + `txtNewBranchName` (textbox)
- Row1: `lblNewWorktreeFolder` "New worktree &directory:" + `txtWorktreeDirectory` (textbox, autocomplete=FileSystemDirectories) + `btnBrowseWorktreeDir` (`FolderBrowserButton`, bound to `txtWorktreeDirectory`)

`ControlsPanel`: `btnCreateWorktree` "&Create the new worktree" (`DialogResult=OK`).

**Key named controls and roles:** Radio buttons are mutually exclusive drivers of `UpdateWorktreePathAndValidateWorktreeOptions` (auto-fills/validates the worktree directory path based on branch name chosen/typed); `txtWorktreeDirectory_TextChanged` and `txtNewBranchName_Leave` further refine path suggestions.

#### FormManageWorktree
**Purpose:** List, open, delete, and prune existing worktrees; launch FormCreateWorktree.

**Default size / resizable / StartPosition:** `ClientSize=697×361`; `MinimumSize=710×200`; `MaximizeBox/MinimizeBox=false`; `StartPosition=CenterParent`; `AcceptButton=buttonOpenSelectedWorktree`.

**Layout structure:** `MainPanel` → `tableLayoutPanel1` (1 col, 2 rows: 100%/auto):
- Row0 (fill): **`Worktrees`** `DataGridView` (`BorderStyle=Fixed3D`, `BackgroundColor=ControlLight`, `MultiSelect=false`, `AutoSizeColumnsMode=Fill`) — columns: `Path`, `Type`, `Branch`, `Sha1` ("SHA-1", Fill-sized) — the worktree list grid (path, type [main/linked], branch, commit SHA).
- Row1: `flowLayoutPanel1` (RightToLeft) — `buttonOpenSelectedWorktree` "&Open selected" (image `BrowseFileExplorer`), `buttonDeleteSelectedWorktree` "&Delete selected" (image `DeleteFile`)

`ControlsPanel`: `buttonCreateNewWorktree` "&Create..." (image `FileStatusAdded`) — opens `FormCreateWorktree`.
Floating overlay button: `buttonPruneWorktrees` "&Prune deleted worktrees" (anchored bottom-left, outside the two panels).

**Key named controls and roles:** `Worktrees` grid rows respond to double-click (`WorktreesOnCellDoubleClick` → open) and `KeyDown` (Delete key likely triggers delete). `Worktrees_SelectionChanged` enables/disables open/delete buttons based on selection (e.g., disallow deleting the main worktree).

---

### 9. FormSparseWorkingCopy (`CommandsDialogs/FormSparseWorkingCopy.cs`) + FormSparseWorkingCopyViewModel (`.FormSparseWorkingCopyViewModel.cs`)

**Purpose:** Enable/disable Git's sparse-checkout feature and edit the `.git/info/sparse-checkout` pass-filter rules directly.

**No `.Designer.cs`** — the UI is built entirely in code (`CreateView`, `CreateViewHeader`, `CreateViewOnOff`, `CreateViewRules`, `CreateViewFooter`), constructed at runtime from a `FormSparseWorkingCopyViewModel` (`GitModuleForm`/reactive-style `PropertyChanged` binding pattern, not WinForms designer/ReactiveUI proper — plain C# event-based binding).

**Default size / resizable / StartPosition:** `MinimumSize = 800×600`; `AutoScaleMode=Dpi`; `StartPosition=CenterParent`; no explicit `ClientSize` (auto-sized from content).

**Layout structure (top→bottom), built as one outer `TableLayoutPanel` (Dock=Fill, AutoSize, 4 auto rows + 1×100% row):**
1. `panelHeader` (`CreateViewHeader`) — bold title Label "Sparse Working Copy" + descriptive body label ("Need only a small part of a large repository? …")
2. Separator (2px `Control`, `ControlDark`)
3. `panelOnOff` (`CreateViewOnOff`) — one of two mutually-exclusive states, toggled via `sparse.PropertyChanged`:
   - **Disabled state**: `panelWhenDisabled` (SystemColors.Info background) — hint label "Git Sparse feature has not been enabled for this repository." + `btnEnable` "&Enable" button (sets `sparse.IsSparseCheckoutEnabled = true`, tooltip explains it sets `core.sparseCheckout=true`), plus a separator shown only while disabled
   - **Enabled state**: `labelWhenEnabled` (LinkLabel) — "Git Sparse feature is currently enabled. Disable for this repository" (link portion clickable, sets `IsSparseCheckoutEnabled = false`)
4. `panelRules` (`CreateViewRules`) — visible only when enabled: two instructional labels ("Specify the pass-filter rules…" + gitignore-format explanation) + a `FileViewer` editor (`IsReadOnly=false`) bound to the contents of `.git/info/sparse-checkout`, loaded via `editor.ViewFileAsync(sparseFile.FullName)`, changes tracked via `TextChanged` → `sparse.RulesText`
5. Separator
6. `panelFooter` (`CreateViewFooter`) — `check` CheckBox "Refresh working copy using the current settings and rules" (bound to `sparse.IsRefreshWorkingCopyOnSave`) + `btnSave` "&Save" (`DialogResult=OK`, `AcceptButton`) + `btnCancel` "Cancel" (`DialogResult=Cancel`, `CancelButton`)

**Key behaviors:** `Ctrl+Enter` commits (since the embedded editor consumes plain Enter). On close: if `DialogResult==OK`, always calls `sparse.SaveChanges()`; if canceling/closing with unsaved changes, prompts Yes/No/Cancel via `MessageBoxes.Show`. Disabling sparse checkout while rules are non-empty triggers a confirmation (`ComfirmAdjustingRulesOnDeactRequested` event) asking whether to adjust the filter to allow full working copy restoration.

**FormSparseWorkingCopyViewModel** (`.cs`, no UI) exposes: `IsSparseCheckoutEnabled`, `RulesText`, `IsRefreshWorkingCopyOnSave`, `SaveChanges()`, `IsWithUnsavedChanges()`, `GetPathToSparseCheckoutFile()`, `SetRulesTextAsOnDisk()`, constants `SettingCoreSparseCheckout` and `RefreshWorkingCopyCommandName`, and the `ComfirmAdjustingRulesOnDeactRequested` event.

---

### 10. FormArchive (`CommandsDialogs/FormArchive.cs` + `.Designer.cs`)

**Purpose:** Export (`git archive`) a revision (optionally filtered by changed-paths-between-two-revisions or explicit path list) to a zip/tar file.

**Default size / resizable / StartPosition:** `ClientSize=594×571`; `MinimumSize=610×609`; `StartPosition=CenterParent`.

**Layout structure:** Root `tableLayoutPanel4` (2 cols: 100%/auto, 4 rows):
- Row0: `label1` — "This revision will be archived:" (spans col0)
- Row1: `commitSummaryUserControl1` (col0, the revision picker's target — the **revision picker**) + `flowLayoutPanel1` (col1, TopDown) = `label2` "Choose another\nrevision:" + `btnChooseRevision` (image `SelectRevision`, opens revision-grid chooser)
- Row2 (spans both cols): `groupBox2` "Filter files" containing:
  - `checkBoxPathFilter` "Archive specific paths only" + `textBoxPaths` (multiline, one path per line) — explicit **path-filter** list (plain textbox, not a tree control)
  - `checkboxRevisionFilter` "Take the files that have changed from the revision above to this one and archive only those" + `lblChooseDiffRevision` "Choose revision to compare with first:" + `btnDiffChooseRevision` (revision picker for the diff-from revision) + `gbDiffRevision` GroupBox showing the chosen diff revision's `labelMessage`/`labelAuthor`/`labelAuthorCaption`/`labelDateCaption` summary
- Row3: `groupBox1` "Archive format" (col0) containing `tableLayoutPanel2` (2×50% cols) with `_NO_TRANSLATE_radioButtonFormatZip` "zip" (checked by default) / `_NO_TRANSLATE_radioButtonFormatTar` "tar" — the **format dropdown is actually two radio buttons**, not a ComboBox; `buttonArchiveRevision` "Save as..." (col1, image `SaveAs`) — the **output-path picker** (opens a save-file dialog on click, `Save_Click`)

**Key named controls and roles:** `commitSummaryUserControl1` = primary "revision to archive" display; `btnChooseRevision`/`btnDiffChooseRevision` = revision pickers (open `FormGoToCommit`/revision-grid style choosers); `textBoxPaths` = flat multi-line path filter (there is **no tree control** for path filtering — contrary to a tree-based UI, it's a plain newline-delimited textbox); `checkboxRevisionFilter` enables diffing between two revisions to archive only changed files.

**Behavior/layout notes:** `Save_Click` validates a revision is selected (`MessageBoxes.Show(_noRevisionSelected...)` if not) before prompting for the output file location and format.

---

### 11. FormVerify (`CommandsDialogs/FormVerify.cs` + `.Designer.cs`) + FormVerify.LostObject.cs + FormVerify.SortableLostObjectsList.cs

**Purpose:** Run `git fsck` and manage "lost and found" objects — dangling/unreachable/missing commits, blobs, trees, tags — with recovery actions (restore as branch/tag, save to disk, remove all dangling objects).

**Default size / resizable / StartPosition:** `ClientSize=859×575`; `MinimizeBox=false` (implicitly resizable, no MaximizeBox restriction noted); `StartPosition=CenterParent`; `CancelButton=btnCloseDialog`.

**Layout structure (Controls added Bottom-to-Top-to-Fill z-order): `panel2` (Dock=Top), `splitContainer1` (fills remaining, `Location=(0,134)` anchored all sides), `panel1` (Dock=Bottom):**
- **`panel2`** (Dock=Top, options area, height 138): `flowLayoutPanel1` (Dock=Left, padding 5) containing `label2` (long instructional resource-string text) + `label1` "Double-click on a row for quick view"; plus checkboxes on the right: `ShowCommitsAndTags` "Show commits and annotated tags" (checked by default), `NoReflogs` "Do not consider commits that are referenced only by an entry in a reflog to be reachable." (checked by default), `Unreachable` "Print out objects that exist but that aren't readable from any of the reference nodes.", `FullCheck` "Check not just objects in GIT_OBJECT_DIRECTORY…", `ShowOtherObjects` "Show blobs and trees" (tooltip: "To recover contents of files once staged but mistakenly deleted") — these map directly to `git fsck` flags (`--unreachable`, `--full`, `--no-reflogs`, `--dangling` object-type filters).
- **`splitContainer1`** (`SplitterDistance=700`):
  - **Panel1**: **`Warnings`** `DataGridView` (`AllowUserToOrderColumns=true`, `AutoSizeRowsMode=AllCells`, `MultiSelect=false`, `RowTemplate.ContextMenuStrip = mnuLostObjects`) — the lost-objects grid. Columns in order: `columnIsLostObjectSelected` (checkbox, unheaderred, 20px), `columnDate` ("Date"), `columnType` ("Type"), `columnSubject` ("Subject", Fill-sized, word-wrap), `columnAuthor` ("Author"), `columnHash` ("Hash"), `columnParent` ("Parent(s) hashs").
  - **Panel2**: `fileViewer` (`Editor.FileViewer`, Dock=Fill) — the **preview pane** for the selected lost object's content/commit diff.
- **`panel1`** (Dock=Bottom, height 61) — action buttons: `Remove` "Remove all dangling objects", `DeleteAllLostAndFoundTags` "Delete all LOST_AND_FOUND tags", `btnRestoreSelectedObjects` "Recover selected objects", `SaveObjects` "Save objects to .git/lost-found", `btnCloseDialog` "Cancel" (`DialogResult=Cancel`).

**Context menu `mnuLostObjects` (right-click a grid row), in order:**
1. `mnuLostObjectView` "View" (image `ViewFile`)
2. `mnuLostObjectsCreateTag` "Create tag" (Ctrl+T, image `TagCreate`) — the **"restore as tag"** action
3. `mnuLostObjectsCreateBranch` "Create branch" (Ctrl+B, image `BranchCreate`) — the **"restore as branch"** action
4. `copyHashToolStripMenuItem` "Copy object hash" (image `CopyToClipboard`)
5. `copyParentHashToolStripMenuItem` "Copy parent hash"
6. `saveAsToolStripMenuItem` "Save as..." (Ctrl+S, image `SaveAs`)

**LostObject model (`FormVerify.LostObject.cs`)**: nested `LostObjectType` enum {Commit, Blob, Tree, Tag, Other}; `LostObject` class parses `git fsck` raw output lines via `RawDataRegex` (`^(dangling|missing|unreachable) (commit|blob|tree|tag) <sha>...`), then enriches commits/tags via `git show --pretty=format:"%aN\u001F%s\u001F%ct\u001F%P"` (`LogRegex`) or `git cat-file -p` for tags (`TagRegex`), exposing `ObjectType`, `ObjectId`, `Parent`.

`FormVerify.SortableLostObjectsList.cs` (18 lines) — a small sortable wrapper/list type supporting the grid's `AllowUserToOrderColumns`/sorting of `LostObject` rows.

**Behavior/layout notes:** `columnIsLostObjectSelected` checkbox column drives which rows `btnRestoreSelectedObjects`/`SaveObjects` act on (multi-select-by-checkbox pattern rather than grid row multi-select, since `MultiSelect=false`).

---

### 12. FormCleanupRepository (`CommandsDialogs/FormCleanupRepository.cs` + `.Designer.cs`)

**Purpose:** `git clean` UI — remove untracked (and optionally ignored) files/directories, with include/exclude path filters and a dry-run preview.

**Default size / resizable / StartPosition:** `ClientSize=542×727`; `MinimumSize=558×738`; `MaximizeBox/MinimizeBox=false`; `CancelButton=_NO_TRANSLATE_Close`; `StartPosition=CenterParent`.

**Layout structure (flat absolute `Controls.Add` list, top→bottom by Y position):**
1. **`groupBox1`** "Remove untracked files from working directory" — the git-clean options group, containing 3 mutually-exclusive radio buttons: `RemoveAll` "Remove all untracked files" (checked by default), `RemoveNonIgnored` "Remove only non-ignored untracked files", `RemoveIgnored` "Remove only ignored untracked files"
2. `RemoveDirectories` — "Remove untracked directories" (checked by default; maps to `-d`)
3. `CleanSubmodules` — "Clean submodules recursively"
4. `checkBoxIncludePathFilter` "Affect the following directory path(s) only:" + `textBoxIncludePaths` (multiline) + `AddInclusivePath` "Add a path..." button + `labelPathHintInclude` "(one path per line)"
5. `checkBoxExcludePathFilter` "Exclude the following file path(s):" + `textBoxExcludePaths` (multiline) + `AddExclusivePath` "Add a path..." button + `labelPathHintExclude` "(one path per line)"
6. `label1` "Log:" + `PreviewOutput` (multiline, both-scrollbars, `WordWrap=false`) — **the file-to-be-removed preview list** (plain-text console-style output of `git clean -n`, not a structured list/tree)
7. Bottom-anchored button row: `Preview` "Preview" (image `Preview`, `dryRun=true`), `Cleanup` "Cleanup" (`dryRun=false`, confirms via `MessageBoxes.Show` Yes/No before running), `_NO_TRANSLATE_Close` "Close" (`DialogResult=OK`)

**Key named controls and roles:** `RemoveAll`/`RemoveNonIgnored`/`RemoveIgnored` = the "remove directories / ignored-only / dry-run"-style options group (note: dry-run is a separate `Preview` button, not a checkbox in this group). `CleanUp(bool dryRun)` (private method) builds the `git clean` argument string from all these controls' states and either executes it or dumps command output into `PreviewOutput`.

**Behavior/layout notes:** `checkBoxPathFilter_CheckedChanged`/`checkBoxExcludePathFilter_CheckedChanged` enable/disable their respective textboxes+"Add a path..." buttons. `AddIncludePath_Click`/`AddExcludePath_Click` open a folder-browse dialog and append the chosen path as a new line.

---

### 13. GitIgnoreDialog/ + FormGitIgnore + FormGitAttributes + FormAddToGitIgnore

#### GitIgnoreDialog/ (model layer, no UI)
- `IGitIgnoreDialogModel.cs` (11 lines) — interface abstraction for reading/writing an ignore-file's raw text (implemented by two concrete models below), enabling `FormGitIgnore` to work against either the repo-wide `.gitignore` or the local (non-shared) `.git/info/exclude`.
- `GitIgnoreModel.cs` (45 lines) — implementation targeting `.gitignore` at the repo root (load/save via `Module`, add-default-patterns, add-pattern-from-file-selection helpers).
- `GitLocalExcludeModel.cs` (46 lines) — parallel implementation targeting `.git/info/exclude` (the local, non-committed ignore rules file).

#### FormGitIgnore (`CommandsDialogs/FormGitIgnore.cs` + `.Designer.cs`)
**Purpose:** Edit `.gitignore` (or local exclude, via the model abstraction) as raw text, with helper links and default-pattern/pattern-adder buttons.

**Default size / resizable / StartPosition:** `ClientSize=634×623`; `MinimumSize=650×498`; `Padding=4`; `StartPosition=CenterParent`; `CancelButton=btnCancel`.

**Layout structure:** `splitContainer1` (Dock=Fill, `FixedPanel=Panel2`, `SplitterDistance=352`, both panels `MinSize=250`):
- **Panel1**: `_NO_TRANSLATE_GitIgnoreEdit` (`Editor.FileViewer`, editable, `BorderStyle=None`) — the raw-text editor for the ignore file (Dock=Fill) + `flowLayoutPanel2` (Dock=Bottom) = `AddDefault` "Add default ignores" + `AddPattern` "Add pattern"
- **Panel2**: `label1` (a read-only multiline `TextBox` acting as a help/reference panel, long resource-string content) (Dock=Fill) + `panel1` (Dock=Bottom, RightToLeft flow) = `lnkGitIgnorePatterns` "Example ignore patterns" (LinkLabel) + `lnkGitIgnoreGenerate` "Generate a custom ignore file for git" (LinkLabel, links to gitignore.io-style generator)
- Bottom (outside splitter): `flowLayoutPanel1` (Dock=Bottom, RightToLeft) — `Save` "Save" (`DialogResult=OK`, image `Save`) + `btnCancel` "Cancel" (`DialogResult=Cancel`)

**Key named controls:** `_NO_TRANSLATE_GitIgnoreEdit` is the primary editable surface; `label1` is a static reference/help textbox (not editable content, despite being a TextBox control); the two LinkLabels open external help/generator URLs.

#### FormGitAttributes (`CommandsDialogs/FormGitAttributes.cs` + `.Designer.cs`)
**Purpose:** Edit `.gitattributes` as raw text.
**Default size:** `ClientSize=634×474`; `StartPosition=CenterParent`.
**Layout:** `splitContainer1` (`SplitterDistance=381`): Panel1 = `_NO_TRANSLATE_GitAttributesText` (`Editor.FileViewer`, editable, anchored all sides); Panel2 = `label1` (static help text, resource string) + `Save` button (bottom-right).

#### FormAddToGitIgnore (`CommandsDialogs/FormAddToGitIgnore.cs` + `.Designer.cs`)
**Purpose:** Compose a new `.gitignore` pattern from a right-click "add to .gitignore" action, with a live preview of matched files.
**Default size:** `ClientSize=599×341`; `MinimizeBox=false`; `StartPosition=CenterParent`; `AcceptButton=AddToIgnore`, `CancelButton=btnCancel`.
**Layout (top→bottom, Dock-stacked):**
- `groupFilePattern` (Dock=Top) "Enter a file pattern to ignore:" containing `FilePattern` (multiline textbox, `WordWrap=false`) — the user edits/adds pattern lines here; `TextChanged` re-runs the match preview via `_ignoredFilesLoader` (an async debounced loader, disposed in `Dispose`)
- `groupBox1` (Dock=Fill) "Preview" containing: `panel3`→`_NO_TRANSLATE_Preview` (ListBox, Dock=Fill, lists currently-matching file paths), `panel2`→`_NO_TRANSLATE_filesWillBeIgnored` (label, "(matched files count)"-style summary, Dock=Right, Dock=Bottom overall), `noMatchPanel` (centered overlay panel with `pictureBox1` warning icon `Unmerged` + `label2` "No existing files match that pattern.", `Visible=false` unless the pattern matches nothing)
- `panel1` (Dock=Bottom) — `AddToIgnore` "Ignore" button + `btnCancel` "Cancel"

**Key named controls:** `FilePattern` (editable pattern text), `_NO_TRANSLATE_Preview` (matched-files list), `noMatchPanel` (empty-state indicator), `_ignoredFilesLoader` (background matcher).

---

### 14. FormAddFiles (`CommandsDialogs/FormAddFiles.cs` + `.Designer.cs`)

**Purpose:** Add untracked files matching a filter pattern to the git index (`git add <filter>`), optionally forced.

**Default size / resizable / StartPosition:** `ClientSize=552×73` (very compact utility dialog); `FormBorderStyle=SizableToolWindow`; `MaximumSize=10000×120`, `MinimumSize=570×120` (constrained height, resizable width only, tool-window chrome); `StartPosition=CenterParent`.

**Layout structure:** Flat absolute layout, single row + row2:
- `label1` "Filter" + `Filter` (TextBox, default text ".") — the glob/path filter for files to add
- `ShowFiles` button ("Show files") — previews matching files
- `AddFiles` button ("Add files") — performs the add
- `force` (CheckBox, "Force") — second row, forces adding ignored files too

**Behavior/layout notes:** No grid/list is present in this dialog itself; "Show files" likely opens a message box or separate listing (not shown in Designer — handled in `.cs`). This is a lightweight command-bar style dialog, not a full file browser.

---

### 15. FormInit (`CommandsDialogs/FormInit.cs` + `.Designer.cs`)

**Purpose:** `git init` — create a new repository at a chosen directory, personal (working dir) or central (bare/shared).

**Default size / resizable / StartPosition:** `ClientSize=542×174` (`AutoSize=true`, grows with content); `FormBorderStyle=FixedDialog`; `MaximizeBox/MinimizeBox=false`; `HelpButton=true`; `StartPosition=CenterParent`; `AcceptButton=Init`. Uses `GitExtensionsDialog` base.

**Layout structure:** `MainPanel` → `tpnlMain` (1 col, 2 rows):
- Row0: `tableLayoutPanel1` (3 cols: auto/100%/Absolute120) — `label1` "Directory" + `_NO_TRANSLATE_Directory` (ComboBox, autocomplete=FileSystemDirectories) + `Browse` (`FolderBrowserButton`, bound to the directory combo)
- Row1: `groupBox1` "Repository type" (auto-sized, max height 88) — `Personal` "Personal repository" (RadioButton, checked by default) and `Central` "Central repository, no working directory (--bare --shared=all)" (RadioButton)

`ControlsPanel`: `Init` "Create" button.

**Behavior/layout notes:** `ManualSectionAnchorName="create-new-repository"`. Choosing `Central` maps to `git init --bare --shared=all`.

---

### 16. FormOpenDirectory (`CommandsDialogs/BrowseDialog/FormOpenDirectory.cs` + `.Designer.cs`)

**Purpose:** Prompt for / browse to a local directory to open as a Git repository (used by the "Open repository" flow).

**Default size / resizable / StartPosition:** `ClientSize=615×81`; `AutoSizeMode=GrowAndShrink`; `MaximizeBox/MinimizeBox=false`; `SizeGripStyle=Show`; `StartPosition=CenterParent`; `AcceptButton=Load`.

**Layout structure:** Flat absolute layout, two rows:
- Row0: `label1` "&Directory:" + `_NO_TRANSLATE_Directory` (ComboBox, autocomplete=FileSystemDirectories, recent-directories list) + `folderBrowserButton` "&Browse..." (image `BrowseFileExplorer`)
- Row1: `folderGoUpButton` (image `NavigateUp`, tooltip "Go to parent directory...") + `Load` "Open" (image `RepoOpen`)

**Key named controls:** `_NO_TRANSLATE_Directory` (path input/history combo), `folderGoUpButton` (navigate to parent dir without a full browse dialog), `folderBrowserButton` (native folder-browse dialog), `Load` (confirms and opens the repo). `toolTip1` provides the go-up button's hint.

---

### 17. FormMailMap (`CommandsDialogs/FormMailMap.cs` + `.Designer.cs`)

**Purpose:** Edit the repository's `.mailmap` file (author-identity remapping) as raw text — structurally identical to `FormGitAttributes`.

**Default size / resizable / StartPosition:** `ClientSize=634×474`; `StartPosition=CenterParent`.

**Layout structure:** `splitContainer1` (`SplitterDistance=381`):
- Panel1: `_NO_TRANSLATE_MailMapText` (`Editor.FileViewer`, editable, anchored all sides) — the `.mailmap` text editor
- Panel2: `label1` (static help/reference text, resource string explaining `.mailmap` syntax) + `Save` button (bottom-right, `SaveClick`)

**Behavior/layout notes:** `FormMailMapLoad` loads file contents into the editor; `FormMailMapFormClosing` prompts to save if dirty (mirrors `FormGitAttributes`' closing behavior). Both `FormGitAttributes` and `FormMailMap` are essentially the same two-pane "raw-text-editor + help-panel + Save" template reused for different dotfiles.


---

## Part 8: Settings Dialog Framework and All Settings Pages

### FormSettings (`CommandsDialogs/FormSettings.cs` + `.Designer.cs` + `.resx`)

- **Location in page tree:** N/A — this is the dialog shell itself (`Form`, `Text = "Settings"`, `StartPosition = CenterParent`, `ClientSize = 958×646`, `MinimumSize = 966×785`, `MaximizeBox=false`, `MinimizeBox=false`, `SizeGripStyle.Show`).
- **Purpose:** Top-level modal settings window that hosts a page tree on the left and the currently selected settings page's control on the right, with a bottom button bar.
- **Layout:** A single `tableLayoutPanel3` (`Dock=Fill`, `Padding=8`, 2 columns × 4 rows) is the only direct child of the form:
  - Column 0 = 200px fixed (tree/search); Column 1 = remaining % (page content).
  - Row 0 = 40px fixed (reserved, empty), Row 1 = 100% (main content), Rows 2–3 auto (button bar).
  - Cell (0,0) row-spanned over rows 0–1: `settingsTreeView` (`SettingsTreeViewUserControl`, `Dock=Fill`, `MinimumSize=100×220`).
  - Cell (1,0) row-spanned over rows 0–1: `panelCurrentSettingsPage` (a plain `Panel`, `Dock=Fill`) — the active `ISettingsPage.GuiControl` is added here and docked to fill whenever the tree selection changes.
  - Cell (1,2): `flowLayoutPanel4` (`Dock=Right`, `FlowDirection=RightToLeft`, `WrapContents=false`) containing, in right-to-left visual order (so left-to-right on screen it is *Discard, Cancel, Apply, OK* is reversed — actual right-to-left flow places `buttonApply` first added then displayed rightmost... concretely the flow order added is: `buttonApply`, `buttonDiscard`, `buttonCancel`, `buttonOk`, `labelInstantSaveNotice`, which with RightToLeft flow renders on screen, left-to-right, as: **labelInstantSaveNotice, OK, Cancel, Discard, Apply**).
- **Every control on the page:**
  - `settingsTreeView` — the `SettingsTreeViewUserControl` (search box + `NativeTreeView`), see below.
  - `panelCurrentSettingsPage` — dynamic host panel for the selected page's control.
  - `buttonOk` — "OK" button; commits `Save()` then closes.
  - `buttonCancel` — "Cancel" button; just closes (does **not** revert already-saved instant pages).
  - `buttonApply` — "Apply" button; calls `Save()` without closing.
  - `buttonDiscard` — "Discard" button; **only visible in `DEBUG` builds** (`buttonDiscard.Visible = true` under `#if DEBUG`); reloads settings from disk, discarding in-memory edits.
  - `labelInstantSaveNotice` — warning label, text: *"Changes on the selected page will be saved instantly. \r\nTherefore the Cancel button does NOT revert any changes made."* Visibility toggled per-page based on `ISettingsPage.IsInstantSavePage`.
  - Non-visual/legacy leftover designer artifacts not used in current layout: `directorySearcher1/2` (`DirectoryServices.DirectorySearcher`), `label10` + `pictureBox2` (an unused "you need to set the correct path to git.cmd…" error banner with `Images.StatusBadgeError`), `repositoryBindingSource`, `scriptInfoBindingSource`, `helpProvider1` — these exist in the designer but are not attached to the visible tree/panel in the current `InitializeComponent()`.
- **Page-tree control:** `SettingsTreeViewUserControl` (`GitUI.CommandsDialogs.SettingsDialog.SettingsTreeViewUserControl`), left-docked with `MinimumSize=100×220` and column width fixed at 200px in the parent grid.
  - **Search box:** `textBoxFind` (plain `TextBox`, `Dock=Top`, placeholder text = translated "Type to find" string). Typing filters/highlights nodes whose title or `GetSearchKeywords()` (all descendant control `.Text` values) match (AND-combined space-separated keywords); pressing Enter cycles through matches. Highlighted nodes get `SystemColors.Highlight` background / `HighlightText` foreground.
  - **Tree:** `treeView1` (`GitUI.UserControls.NativeTreeView`, `Dock=Fill`, `FullRowSelect=true`, `HideSelection=false`, `HotTracking=true`) with a 16×16 `ImageList` (DPI-scaled) holding per-node icons (a `Blank` placeholder image is always index 0). Selecting a node with no `GuiControl` (i.e., a pure "group" node) auto-expands to and selects its first child instead. `AfterSelect` fires `SettingsPageSelected`.
- **Bottom button bar:** OK / Cancel / Apply all exist; **Apply exists** (separate from OK) and does not close the dialog. A hidden-in-release "Discard" button also exists (`DEBUG` only) to reload settings without closing.
- **Tree population (built in code, not the designer)** — `FormSettings.OnRuntimeLoad()` builds the page tree in this exact order:
  1. **"Git Extensions"** group (root, icon `GitExtensionsLogo16`) → **Checklist** page set `asRoot: true` on this group node (so clicking the group itself shows Checklist).
     - General
     - Appearance (group) → Sorting, Colors, Fonts, Console style
     - Revision links
     - Build server integration
     - Scripts
     - Hotkeys
     - Shell extension *(added only if `OperatingSystem.IsWindows()`)*
     - Advanced (group) → Confirmations
     - Detailed (group) → Browse repository window, Commit dialog, Diff viewer, Blame viewer
     - SSH
  2. **"Git"** group (root, icon `GitLogo16`) → GitRootIntroductionPage set `asRoot: true`.
     - Paths (`GitSettingsPage`)
     - Config (`GitConfigSettingsPage`)
     - Advanced (`GitConfigAdvancedSettingsPage`)
  3. **"Plugins"** group (root, icon `Plugin`) → `PluginRootIntroductionPage` set `asRoot: true`, followed by one dynamically-generated page per loaded plugin that `HasSettings`, alphabetically ordered by title, titled `"Plugin: " + <plugin title>` in the window's title bar when selected.
- **Notes:** On `Shown`, `LoadSettings()` runs for all pages, then the tree navigates to the last-selected page type (static, process-lifetime) or an explicitly requested `SettingsPageReference`. On `FormClosing`, `DialogResult` is only set to `OK` if a save actually succeeded at least once (`_saved` flag) — otherwise it stays `None`/whatever Cancel set. Save failures show a `TaskDialog` with the exception message (caption "Failed to save all settings").

---

### Supporting Infrastructure Classes (not visible pages themselves)

- **`SettingsPageBase`** (`SettingsPageBase.cs`/`.Designer.cs`) — abstract base `TranslatedControl` for all settings pages implementing `ISettingsPage`. Its designer only adds a `ToolTip` component (`toolTip1`); no visual layout of its own. Provides `LoadSettings/SaveSettings` → `SettingsToPage/PageToSettings` template methods, a `_controlBindings` list driving generic bindings, `GetSearchKeywords()` (walks all descendant controls' `.Text`), and the static factory `Create<T>()` used by `FormSettings` to instantiate + DPI-scale + hotkey-wire each page.
- **`SettingsPageWithHeader`** — wraps a page inside a **`SettingsPageHeader`** control lazily created via `GuiControl`. This is the class that ~20 of the 30 pages derive from (directly or via `DistributedSettingsPage`/`GitConfigBaseSettingsPage`).
- **`SettingsPageHeader`** (`.cs`/`.Designer.cs`/`.resx`) — the "Settings source:" strip shown above almost every settings page body:
  - `HeaderPanel` (`Dock=Top`, auto-size) containing a `flowLayoutPanel1` with `label1` ("Settings source:") followed by a `tableLayoutPanel1` of 9 columns holding, left→right: `EffectiveRB` ("Effective") → `arrowLocal` ("<<") → `LocalRB` ("Local for current repository") → `arrowDistributed` ("<<") → `DistributedRB` ("Distributed with current repository") → `arrowGlobal` ("<<") → `GlobalRB` ("Global for all repositories") → `arrowSystem` ("<<") → `SystemRB` ("System"). A `linePanel` (dark divider bar) sits below the radio row.
  - Below the header: `settingsPagePanel` (`Dock=Fill`) hosts the actual page control (`page.Dock=Fill`).
  - Radio visibility is dynamically pruned in `ConfigureHeader()`: if the page isn't opened against a real repo (`canSaveInsideRepo=false`) or isn't `ILocalSettingsPage`, **only Global is shown** (all others hidden, row height collapsed to 0). Otherwise `Effective` is checked & read-only by default; `Local`/`Global` become editable; `Distributed` only shows if the page implements `IDistributedSettingsPage`; `System` only shows if it implements `IGitConfigSettingsPage`. Switching radio buttons calls `Set…Settings()` on the page and toggles the panel's `Enabled` (i.e. read-only for "Effective"/"System" views vs. editable for "Local"/"Distributed"/"Global").
- **`DistributedSettingsPage`** — `SettingsPageWithHeader` subclass adding `SetLocalSettings/SetDistributedSettings/SetEffectiveSettings/SetGlobalSettings` against `DistributedSettingsSet` (repo-distributed `.gitextensions` settings file). Bases: `BuildServerIntegrationSettingsPage`, `DetailedSettingsPage`, `RevisionLinksSettingsPage`, and (indirectly) `AutoLayoutSettingsPage`/`PluginSettingsPage`.
- **`GitConfigBaseSettingsPage`** — `SettingsPageWithHeader` subclass adding `SetSystemSettings()` against `GitConfigSettingsSet` (actual `git config` local/global/system/effective values). Bases: `GitConfigSettingsPage`, `GitConfigAdvancedSettingsPage`.
- **`AutoLayoutSettingsPage`** — `DistributedSettingsPage` subclass that auto-builds a 3-column `TableLayoutPanel` (label | control | —) row-by-row via `AddSettingControl`/`AddSettingsLayout`, used for plugin settings pages where fields are unknown at compile time.
- **`GroupSettingsPage`** (`SettingsGroupPages.cs`) — the three non-visual "root" pages (`GitExtensionsSettingsGroup`, `GitSettingsGroup`, `PluginsSettingsGroup`) with `GuiControl = null`; selecting them in the tree auto-redirects to their first child (or their designated `asRoot` page).
- **`SettingsPageReference` / `SettingsPageReferenceByType` / `SettingsPageReferenceByPlugin`** (`SettingsPageReference.cs`) — identity keys used to navigate (`GotoPage`) directly to a page/plugin from elsewhere in the app.
- **`ISettingsPage` / `ISettingsPageHost`** — the contract implemented by every page and by `FormSettings` (host) respectively; `ISettingsPageHost` also exposes `CheckSettingsLogic`, `SaveAll()`, `LoadAll()` (used by Checklist/GitSettingsPage to force a full reload after external actions).
- **`CheckSettingsLogic.cs` / `CommonLogic.cs`** — non-UI helper classes: `CheckSettingsLogic` performs the validations rendered by `ChecklistSettingsPage` (git found, version, ssh, user name/email, diff/merge tool, translation config, shell extension, GCM detection); `CommonLogic` wraps `DistributedSettingsSet`/`GitConfigSettingsSet` access, encoding lists, editor lists, and file pickers shared by multiple pages.
- **`GitConfigSettingsSet.cs` / `DistributedSettingsSet.cs` / `DistributedSettingsPage.cs` (partial, non-UI)** — the underlying local/global/system/distributed/effective `SettingsSource` containers referenced by the header radio buttons above.
- **`EditorHelper.cs`** — supplies candidate text-editor commands to `GitConfigSettingsPage`'s "Editor" combo.
- **`ShellExtension/ShellExtensionManager.cs`** — registry-based install/uninstall logic used by `ShellExtensionSettingsPage`.
- **`RevisionLinks/*.cs`** — non-UI extractor classes (`GitHubExternalLinkDefinitionExtractor`, `AzureDevopsExternalLinkDefinitionExtractor`, `CloudProviderExternalLinkDefinitionExtractorFactory`, `CloudProviderKind`) used by the "Add" split-button on `RevisionLinksSettingsPage` to auto-populate a link definition from the current remote URL.
- **`Pages/ColorsSettings/ColorsSettingsPageController.cs` / `IColorsSettingsPage.cs`** — MVP-style controller/interface driving theme enumeration, load/apply, and error dialogs for `ColorsSettingsPage`.

#### Supporting dialogs launched from settings pages (not tree nodes)

#### FormAvailableEncodings (`CommandsDialogs/SettingsDialog/FormAvailableEncodings.cs`)
- **Purpose:** Modal picker to choose which text encodings appear in the "Files content encoding" dropdown on `GitConfigSettingsPage` (opened via its "Configure" button).
- **Layout:** One `tableLayoutPanel1`, 3 columns: col 0 = `ListIncludedEncodings` (list box, "Selected:"), col 1 = a small `tableLayoutPanel2` with `ToRight` (">") / `ToLeft` ("<") transfer buttons stacked vertically, col 2 = `ListAvailableEncodings` (list box, "Available:"); a bottom-right `tableLayoutPanel3` with `ButtonCancel` / `ButtonOk`.

#### FormFixHome (`CommandsDialogs/SettingsDialog/Pages/FormFixHome.cs`)
- **Purpose:** Modal dialog (launched from `GitSettingsPage`'s "Change HOME" button, and auto-invoked via `CheckHomePath()` on save) to resolve where Git's `HOME` environment variable should point.
- **Layout:** `groupBox8` ("Environment") containing 3 stacked radio buttons plus a browse row: `defaultHome` ("&Use default for HOME"), `userprofileHome` ("&Set HOME to USERPROFILE"), `otherHome` ("&Other") + `otherHomeDir` (TextBox) + `otherHomeBrowse` (a `FolderBrowserButton`); `label51` (resource-string explanation) below; a `flowLayoutPanel1` with `ok` ("OK") button at the bottom.

#### FormChooseTranslation (`CommandsDialogs/SettingsDialog/Pages/FormChooseTranslation.cs`)
- **Purpose:** Modal language picker invoked from `ChecklistSettingsPage`'s "translationConfig" repair button.
- **Layout:** `label1` ("Choose your language"), `label2` ("You can change the language at any time in the settings dialog"), and `lvTranslations` (a `NativeListView` of available translation files).

#### SimpleHelpDisplayDialog (`CommandsDialog/SettingsDialog/SimpleHelpDisplayDialog.cs`)
- **Purpose:** Generic modal read-only text viewer (single multiline `textBox1`) used to show help/log text from various settings pages.

---

### Git Extensions Group

#### ChecklistSettingsPage (`Pages/ChecklistSettingsPage.cs`)
- **Location in page tree:** Git Extensions (root page, shown when the "Git Extensions" group node itself is selected). Title: **"Checklist"**.
- **Purpose:** Live diagnostic checklist validating that Git/GitExtensions is correctly configured, each row togglable with a one-click "Repair" action.
- **Layout:** One `groupBox1` containing a `tableLayoutPanel1` (2 columns: status-button | fix-button, 12 rows) plus a `flowLayoutPanel1` footer.
- **Every control on the page (top→bottom):**
  - `label11` — intro text: *"The checklist below validates the basic settings needed for Git Extensions to work…"*
  - Row: `GitFound` (status button) / `GitFound_Fix` ("Repair") — is `git` command found & version supported.
  - Row: `UserNameSet` / `UserNameSet_Fix` ("Repair") — global user.name/user.email configured.
  - Row: `MergeTool` / `MergeTool_Fix` ("Repair") — a merge tool is configured.
  - Row: `DiffTool` / `DiffTool_Fix` ("Repair") — a diff tool is configured.
  - Row: `ShellExtensionsRegistered` / `ShellExtensionsRegistered_Fix` ("Repair") — Windows shell extension registered *(Windows-only row, hidden entirely on non-Windows)*.
  - Row: `GitBinFound` / `GitBinFound_Fix` ("Repair") — Linux tools (`sh`) path resolvable.
  - Row: `GitExtensionsInstall` / `GitExtensionsInstall_Fix` ("Repair") — install-dir registry key correct *(Windows-only)*.
  - Row: `SshConfig` / `SshConfig_Fix` ("Repair") — SSH client configured/found.
  - Row: `translationConfig` / `translationConfig_Fix` ("Repair") — translation language configured (opens `FormChooseTranslation`).
  - Row: `GcmDetected` / `GcmDetectedFix` ("Repair") — obsolete `git-credential-winstore.exe` detected.
  - Row: `CheckAtStartup` (checkbox) — "Check settings at startup (disables automatically if all settings are correct)".
  - Footer: `Rescan` button — "Save and rescan".
- **Notes:** `IsInstantSavePage = true` — this is the only page where the flag is explicitly overridden. Status rows are colored/rendered via `RenderSettingSet`/`RenderSettingUnset` helpers with tooltips explaining each state. `ShellExtensionsRegistered` and `GitExtensionsInstall` checks and visibility are conditional on `OperatingSystem.IsWindows()`.

#### GeneralSettingsPage (`Pages/GeneralSettingsPage.cs`)
- **Location in page tree:** Git Extensions → **General**.
- **Purpose:** Core behavioral toggles (pull action defaults, submodules, status display, clone destination, telemetry).
- **Layout:** `SettingsPageWithHeader` (has the Effective/Local/Global source strip, no Distributed/System). Body = `tlpnlMain` (1-col, 3 rows) stacking 3 `GroupBox`es: **Performance**, **Behaviour**, **Telemetry**.
- **Every control (top→bottom):**
  - *Performance* group (`tlpnlPerformance`): `chkShowGitStatusInToolbar` ("Show number of changed files on commit button"), `chkShowGitStatusForArtificialCommits` ("Show number of changed files for artificial commits"), `chkShowSubmoduleStatusInBrowse` ("Show submodule status in browse menu"), `chkShowStashCountInBrowseWindow` ("Show stash count on status bar in browse window"), `chkShowAheadBehindDataInBrowseWindow` ("Show ahead and behind information on status bar in browse window"), `chkCheckForUncommittedChangesInCheckoutBranch` ("Check for uncommitted changes in checkout branch dialog"), `lblCommitsLimit` (checkbox, "Limit number of commits to be loaded") + `_NO_TRANSLATE_MaxCommits` (NumericUpDown, enabled only when checked).
  - *Behaviour* group (`tlpnlBehaviour`): `chkCloseProcessDialog` ("Close Process dialog when process succeeds"), `chkShowGitCommandLine` ("Show console window when executing git process"), `chkUseHistogramDiffAlgorithm` ("Use histogram diff algorithm"), `chkStashUntrackedFiles` ("Include untracked files in autostash"), `chkFollowRenamesInFileHistory` ("Follow renames in file history") + `chkFollowRenamesInFileHistoryExact` ("Follow exact renames and copies only"), `chkStartWithRecentWorkingDir` ("Open last working directory on startup"), `chkUpdateModules` (3-state checkbox, "Update submodules on checkout"), `lblDefaultCloneDestination` + `cbDefaultCloneDestination` (ComboBox, historic paths) + `btnDefaultDestinationBrowse` ("Browse"), `lblDefaultPullAction` + `cboDefaultPullAction` (ComboBox: Open pull dialog / Pull-merge / Pull-rebase / Fetch / Fetch all / Fetch and prune all), `lblQuickSearchTimeout` ("Revision grid quick search timeout [ms]") + `RevisionGridQuickSearchTimeout` (NumericUpDown).
  - *Telemetry* group (`tlpnlTelemetry`): `chkTelemetry` ("Yes, I allow telemetry!"), `llblTelemetryPrivacyLink` (LinkLabel, "Why and what is captured?").
- **Notes:** 1st-column widths of the three tables are aligned at runtime (`AdjustWidthToSize`). `chkShowSubmoduleStatusInBrowse` is only enabled if either status-in-toolbar or status-for-artificial-commits is checked.

#### AppearanceSettingsPage (`Pages/AppearanceSettingsPage.cs`)
- **Location in page tree:** Git Extensions → Appearance (root of the Appearance sub-group; own body shown when "Appearance" node itself is clicked).
- **Purpose:** General UI look/feel, language, spelling dictionary, and author-avatar options.
- **Layout:** `tlpnlMain` (1 col, 3 rows): **&General**, **&Author images**, **&Language** group boxes.
- **Every control:**
  - *&General* (`tlpnlGeneral`): `chkShowRelativeDate` ("Show relative date instead of full date"), `chkShowRepoCurrentBranch` ("Show current branch names in the dashboard and the recent repositories dropdown menu"), `chkShowCurrentBranchInVisualStudio` ("Show current branch in Visual Studio"), `chkEnableAutoScale` ("Auto scale user interface when high DPI is used"), `truncateLongFilenames` (label, "Truncate long filenames") + `truncatePathMethod` (ComboBox: None/Compact/TrimStart/FileNameOnly).
  - *&Author images* (`tlpnlAuthor`): `ShowAuthorAvatarInCommitGraph` ("Show author's avatar column in the commit graph"), `ShowAuthorAvatarInCommitInfo` ("Show author's avatar in the commit info view"), `lblCacheDays` ("Cache images (days)") + `_NO_TRANSLATE_DaysToCacheImages` (NumericUpDown), `lblAvatarProvider` + `AvatarProvider` (ComboBox, enum-driven) + `avatarProviderHelp` (info PictureBox → opens user manual), `lblNoImageService` ("Fallback generated avatar style") + `_NO_TRANSLATE_NoImageService` (ComboBox) + `pictureAvatarHelp` (info icon), `lblCustomAvatarTemplate` + `txtCustomAvatarTemplate` (TextBox, only visible when provider = Custom), `ClearImageCache` (button).
  - *&Language* (`tlpnlLanguage`): `lblLanguage` ("Language (restart required)") + `Language` (ComboBox, "English" + all `Translator.GetAllTranslations()`) + `helpTranslate` (LinkLabel, "Help translate"), `lblSpellingDictionary` ("Dictionary for spelling checker") + `Dictionary` (ComboBox, dynamically populated `.dic` files) + `downloadDictionary` (LinkLabel, "Download dictionary").
- **Notes:** Language change text explicitly flagged "(restart required)". Column widths cross-aligned between the three tables at runtime.

#### SortingSettingsPage (`Pages/SortingSettingsPage.cs`)
- **Location in page tree:** Git Extensions → Appearance → **Sorting**.
- **Purpose:** Revision/branch ordering preferences.
- **Layout:** One group box **"Sorting"** (`gbGeneral`) → `tlpnlGeneral` (3 cols: label | control | help-icon, 5 rows).
- **Every control:** `lblRevisionsSortBy` + `_NO_TRANSLATE_cmbRevisionsSortBy` (ComboBox, enum `RevisionSortOrder`) + `RevisionSortOrderHelp` (info icon, tooltip warns of rendering delay); `lblBranchesSortBy` + `_NO_TRANSLATE_cmbBranchesSortBy` (ComboBox, `GitRefsSortBy`); `lblBranchesOrder` + `_NO_TRANSLATE_cmbBranchesOrder` (ComboBox, `GitRefsSortOrder`); `lblPrioBranchNames` + `txtPrioBranchNames` (TextBox, regex) + `PrioBranchNamesHelp` (info icon); `lblPrioRemoteNames` + `txtPrioRemoteNames` (TextBox, regex) + `PrioRemoteNamesHelp` (info icon).
- **Notes:** All 3 help icons open specific anchors in the online user manual.

#### ColorsSettingsPage (`Pages/ColorsSettings/ColorsSettingsPage.cs`)
- **Location in page tree:** Git Extensions → Appearance → **Colors**.
- **Purpose:** Revision-graph coloring toggles and theme selection.
- **Layout:** `tlpnlMain` (1 col, rows for) **Revision graph** group and **Theme** group.
- **Every control:**
  - *Revision graph* (`tlpnlRevisionGraph`): `MulticolorBranches` ("Multicolor branches"), `chkDrawAlternateBackColor` ("Draw alternate background"), `DrawNonRelativesGray` ("Draw non relatives graph gray"), `DrawNonRelativesTextGray` ("Draw non relatives text gray"), `chkHighlightAuthored` ("Highlight authored revisions"), `chkFillRefLabels` ("Fill git ref labels").
  - *Theme* (`tableLayoutPanel1`): `lblRestartNeeded` ("Restart required to apply changes", conditionally visible), `_NO_TRANSLATE_cbSelectTheme` (ComboBox of available theme ids) + `sbOpenThemeFolder` (a `SplitButton`, "Open theme folder", with a `ContextMenuStrip` offering `tsmiApplicationFolder`/`tsmiUserFolder`), `chkColorblind` ("Colorblind" variation), `chkUseSystemVisualStyle` ("Use system-defined visual style (looks bad with dark colors)").
- **Notes:** Uses `SettingsPageWithHeader` — Effective/Local/Global scoping applies. Theme load failures show an error `MessageBox` with a link to the wiki Dark-Mode page and fall back to `ThemeId.DefaultLight`.

#### AppearanceFontsSettingsPage (`Pages/AppearanceFontsSettingsPage.cs`)
- **Location in page tree:** Git Extensions → Appearance → **Fonts**.
- **Purpose:** Pick the 4 fonts used across the app.
- **Layout:** One group box **"Fonts (restart required)"** (`gbFonts`) → `tableLayoutPanel1` (3 cols, 4 rows).
- **Every control:** row per font — label (`label26` "Application font", `label56` "Code font", `label34` "Commit font", `label36` "Monospace font") + a "font name" change-button (`applicationFontChangeButton`, `diffFontChangeButton`, `commitFontChangeButton`, `monospaceFontChangeButton`, each opening its own `FontDialog`); plus `ShowEolMarkerAsGlyph` checkbox ("Show end-of-line markers as glyph instead of \"\\r\\n\" etc.") in the 3rd column of the "Code font" row.
- **Notes:** Group box title explicitly says "(restart required)".

#### ConsoleStyleSettingsPage (`Pages/ConsoleStyleSettingsPage.cs`)
- **Location in page tree:** Git Extensions → Appearance → **Console style**.
- **Purpose:** Choose the console-emulator engine, its color theme, and font used for embedded terminal panes.
- **Layout:** One group box **"Console settings (restart required)"** (`groupBoxConsoleSettings`) with directly-added children (no intermediate table): `lblConsoleEmulator` + `cboConsoleEmulator` (ComboBox of `IConsoleEmulator` implementations), `label1` ("Console style") + `_NO_TRANSLATE_cboStyle` (ComboBox of themes for the selected emulator, "Default" + emulator-provided themes), `lblFontName` + `consoleFontChangeButton` ("font name" button opening `consoleFontDialog`) + `consoleFontResetButton` (visible only when a custom font is set).
- **Notes:** Title says "(restart required)". Style dropdown repopulates and is disabled if the selected emulator has zero themes.

#### RevisionLinksSettingsPage (`Pages/RevisionLinksSettingsPage.cs`)
- **Location in page tree:** Git Extensions → **Revision links**.
- **Purpose:** Configure regex-based "revision links" (e.g. issue trackers) shown as clickable text in commit messages, grouped by category.
- **Layout:** A `SplitContainer` (`splitContainer1`) with:
  - **Panel1** (left): `CategoriesLabel` ("Categories"), a `tableLayoutPanel1` hosting a `ToolStripEx` toolbar `toolStripManageCategories` with `Add` (`ToolStripSplitButton`, dropdown of quick templates via `LoadTemplatesInMenu`) and `Remove` (`ToolStripButton`), and `_NO_TRANSLATE_Categories` (a `ListBox` of category names).
  - **Panel2** (right): `LinksGrid` (a `DataGridView` with columns `CaptionCol`/`URICol` — the list of link definitions in the selected category), `panel1` with `label6` ("Links"), and `detailPanel` showing the currently selected link's editor:
    - `label1` ("Name") + `_NO_TRANSLATE_Name` (TextBox) + `EnabledChx` ("Enabled") + `gotoUserManualControl1` (help link), all in `flowLayoutPanel2`.
    - **Remote data** group (`remoteGrp`): `lblUseRemotes` ("Use remotes") + `_NO_TRANSLATE_UseRemotes` (TextBox); `lblRemoteSearchIn` ("Search in") + `flowLayoutPanel1` with `chxURL` ("URL") / `chxPushURL` ("Push URL"); `lblSearchRemotePattern` ("Search pattern") + `_NO_TRANSLATE_RemotePatern` (TextBox); `chkOnlyFirstRemote` ("Only use the first match").
    - **Revision data** group (`revisionDataGrp`): `label5` ("Search in") + `flowLayoutPanel3` with `MessageChx` ("Message") / `LocalBranchChx` ("Local branch name") / `RemoteBranchChx` ("Remote branch name"); `label2` ("Search pattern") + `_NO_TRANSLATE_SearchPatternEdit` (TextBox); `nestedPatternLab` ("Nested pattern") + `_NO_TRANSLATE_NestedPatternEdit` (TextBox).
- **Notes:** `DistributedSettingsPage`-based, so it carries the Effective/Local/Distributed/Global header. The "Add" split-button dropdown can auto-extract a link definition from the repo's GitHub/Azure DevOps remote URL via the `RevisionLinks/*ExternalLinkDefinitionExtractor` classes.

#### BuildServerIntegrationSettingsPage (`Pages/BuildServerIntegrationSettingsPage.cs`)
- **Location in page tree:** Git Extensions → **Build server integration**.
- **Purpose:** Enable/configure CI build-status display for the current repository.
- **Layout:** `tableLayoutPanel1` (1 col-ish grid, 4 rows): `labelBuildServerSettingsInfo`, `checkBoxEnableBuildServerIntegration` + `checkBoxShowBuildResultPage` (same row), `labelBuildServerType` + `BuildServerType` (ComboBox, "None" + discovered `IBuildServerAdapter` types), and `buildServerSettingsPanel` (a `Panel` that dynamically hosts the selected build-server-type's own `IBuildServerSettingsUserControl`, e.g. AppVeyor/Jenkins/TeamCity specific fields).
- **Notes:** `DistributedSettingsPage`-based (Effective/Local/Distributed/Global header). Build server type list is populated asynchronously via MEF (`ManagedExtensibility.GetExports`); controls are disabled until that completes. `checkBoxEnableBuildServerIntegration`/`checkBoxShowBuildResultPage` support tri-state (`Indeterminate` = unset).

#### ScriptsSettingsPage (`Pages/ScriptsSettingsPage.cs`)
- **Location in page tree:** Git Extensions → **Scripts**.
- **Purpose:** Manage user-defined scripts (custom commands bound to menu items/events/hotkeys).
- **Layout:** `tableLayoutPanel1` (2 rows): row 0 = `panel2` containing `lvScripts` (a `NativeListView`, columns `chdrNames`/`chdrEvents`/`chdrCommand` = "Name"/"Event"/"Command") plus `panelButtons` (a `FlowLayoutPanel` of `btnAdd`, `btnDelete`, `btnMoveUp`, `btnMoveDown`, `btnArgumentsHelp` ("?")); row 2 = `propertyGrid1` (a `PropertyGrid` editing the selected script's full property set — name, command, arguments, event hook, icon, hotkey, etc., via `ScriptInfoProxy`).
- **Notes:** `SettingsPageWithHeader`-based. Uses a `PropertyGrid` rather than bespoke fields, so individual script property labels come from `ScriptInfoProxy`'s `[DisplayName]`/`[Category]` attributes (not itemized in the Designer file).

#### HotkeysSettingsPage (`Pages/HotkeysSettingsPage.cs`)
- **Location in page tree:** Git Extensions → **Hotkeys**.
- **Purpose:** Host for the hotkey-editor user control.
- **Layout:** The entire page body is a single embedded control `controlHotkeys` (`ControlHotkeys`, filling the page). See the dedicated `ControlHotkeys` write-up under the Hotkey section below.
- **Notes:** `SettingsPageWithHeader`-based (has the source-selection strip), but `ControlHotkeys` itself always edits the merged live hotkey settings via `IHotkeySettingsManager` regardless of header selection.

#### ShellExtensionSettingsPage (`Pages/ShellExtensionSettingsPage.cs`)
- **Location in page tree:** Git Extensions → **Shell extension** — *only added to the tree when `OperatingSystem.IsWindows()` is true (Windows-only page).*
- **Purpose:** Configure Windows Explorer right-click context-menu integration.
- **Layout:** `tlpnlMain` (1 col, 2 rows): **Windows Explorer integration** group, **Cascaded context menu** group.
  - *Windows Explorer integration* (`flpnlExplorerIntegration`): `RegisterButton` ("&Enable shell extension"), `UnregisterButton` ("&Disable shell extension") — mutually exclusive enabled state based on registration status.
  - *Cascaded context menu* (`tlpnlCascadingMenu`): `cbAlwaysShowAllCommands` ("Always show all commands"); `lblMenuEntries` ("Configuration of items in the context menu") + `_NO_TRANSLATE_chlMenuEntries` (a tri-state `CheckedListBox`: Checked=top-level item, Indeterminate=cascaded sub-item, Unchecked=hidden) + `menuHelp` (info PictureBox with tooltip explaining the 3 states) + `label1` ("Context menu preview:") + `panel1` hosting `labelPreview` (live-rendered text preview of the resulting menu, or "(no items)").
- **Notes:** Entire page is Windows-only by tree construction. `UpdateRegistrationStatus()` enables/disables the Explorer-integration group based on whether the shell-extension DLL files exist (`ShellExtensionManager.FilesExist()`); the Register button is disabled once already registered.

#### AdvancedSettingsPage (`Pages/AdvancedSettingsPage.cs`)
- **Location in page tree:** Git Extensions → **Advanced** (root of the Advanced sub-group).
- **Purpose:** Miscellaneous advanced/update/checkout/commit toggles.
- **Layout:** `tableLayoutPanel2` (1 col, 4 rows): **Checkout**, **General**, **Commit**, **Updates** group boxes.
- **Every control:**
  - *Checkout* (`tableLayoutPanel3`): `chkAlwaysShowCheckoutDlg` ("Always show checkout dialog"), `chkUseLocalChangesAction` (unlabeled in the parse but bound to "use default checkout branch action").
  - *General* (`tableLayoutPanel1`): `chkDontSHowHelpImages` ("Don't show help images"), `chkAlwaysShowAdvOpt` ("Always show advanced options"), `chkConsoleEmulator` ("Use Console Emulator for console output in command dialogs" — a `SettingsCheckBox`), nested `tableLayoutPanel4`: `chkAutoNormaliseBranchName` ("Auto normalise branch name" — `SettingsCheckBox`) + `label1` ("Symbol to use:") + `cboAutoNormaliseSymbol` (ComboBox: `_`, `-`, "(none)", enabled only when the checkbox is checked).
  - *Commit* (`tableLayoutPanel5`): `chkCommitAndPushForcedWhenAmend` (bound but not directly labeled in this snippet — "Commit and push (forced) when amend").
  - *Updates* (`tableLayoutPanel6`): `chkCheckForUpdates` ("Check for updates weekly"), `chkCheckForRCVersions` ("Check for release candidate versions" — a `SettingsCheckBox`).
- **Notes:** Mixes plain `CheckBox` and custom `GitUI.UserControls.Settings.SettingsCheckBox` (tri-state-aware checkbox variant used throughout newer pages).

#### ConfirmationsSettingsPage (`Pages/ConfirmationsSettingsPage.cs`)
- **Location in page tree:** Git Extensions → Advanced → **Confirmations**.
- **Purpose:** One long list of "ask before doing X" confirmation toggles, grouped by section headers.
- **Layout:** `tlpnlMain` → group box **"Confirm actions"** (`gbConfirmations`) → `tlpnlConfirmations`, a single-column table with in-line bold section-header labels interspersed among checkboxes (28 rows).
- **Every control (top→bottom, section headers in bold as `Label`s, all others `CheckBox`):**
  - **"Commits:"** (`lblGroupCommits`) → `chkAmend` ("Amend last commit"), `chkUndoLastCommitConfirmation` ("Undo last commit"), `chkCommitIfNoBranch` ("Commit when no branch is currently checked out (headless state)"), `chkRebaseOnTopOfSelectedCommit` ("Rebase on top of selected commit").
  - **"Branches:"** (`lblGroupBranches`) → `chkFetchAndPruneAllConfirmation` ("Fetch and prune branches"), `chkPushNewBranch` ("Push a new branch for the remote"), `chkAddTrackingRef` ("Add a tracking reference for newly pushed branch"), `chkBranchDeleteUnmerged` ("Delete unmerged branches"), `chkBranchCheckoutConfirmation` ("Checkout branch using left panel").
  - **"Stash:"** (`lblGroupStashes`) → `chkAutoPopStashAfterCheckout` ("Apply stashed changes after successful checkout (else stash will be popped automatically)"), `chkAutoPopStashAfterPull` ("Apply stashed changes after successful pull (else stash will be popped automatically)"), `chkConfirmStashDrop` ("Drop stash").
  - **"Rebase / conflict resolution:"** (`lblGroupConflictResolution`) → `chkResolveConflicts` ("Resolve conflicts"), `chkCommitAfterConflictsResolved` ("Commit changes after conflicts have been resolved"), `chkSecondAbortConfirmation` ("Confirm for the second time to abort a merge").
  - **"Submodules:"** (`lblGroupSubmodules`) → `chkUpdateModules` ("Update submodules on checkout").
  - **"Worktrees:"** (`lblGroupWorktrees`) → `chkSwitchWorktree` ("Switch worktree").
- **Notes:** Purely a flat checkbox list under bold section labels; no group boxes per section (all inside the single "Confirm actions" outer group box).

#### DetailedSettingsPage (`Pages/DetailedSettingsPage.cs`)
- **Location in page tree:** Git Extensions → **Detailed** (root of the Detailed sub-group).
- **Purpose:** Revision-graph rendering tweaks, merge-window log verbosity, push-window remote-branch fetching.
- **Layout:** `tableLayoutPanel2` (1 col, 3 rows): **Revision graph**, **Push window**, **Merge window** group boxes.
- **Every control:**
  - *Revision graph* (`tlpnlRevisionGraph`): `chkMergeGraphLanesHavingCommonParent` ("Merge graph lanes having common parent"), `chkRenderGraphWithDiagonals` ("Render graph with diagonals"), `chkStraightenGraphDiagonals` ("Straighten graph diagonals") — this entire group box is only `Enabled` when the current settings scope is `SettingLevel.Global`.
  - *Push window* (`tableLayoutPanel1`): `chkRemotesFromServer` ("Get remote branches directly from the remote").
  - *Merge window* (`tableLayoutPanel4` → `flowLayoutPanel1`): `addLogMessages` (checkbox, "Add log messages") + `nbMessages` (a numeric-style `TextBox`, count of log messages, enabled/bound via a `NumberSettingTextBoxBinding`).
- **Notes:** `DistributedSettingsPage`-based. Three of its bindings (`chkRemotesFromServer`, `addLogMessages`, `nbMessages`) are wired manually via `SettingControlBindingsProvider.CreateControlBinding(...)` rather than the generic per-control loop, because they map to `DetailedSettings.*` typed settings objects.

#### FormBrowseRepoSettingsPage (`Pages/FormBrowseRepoSettingsPage.cs`)
- **Location in page tree:** Git Extensions → Detailed → **Browse repository window**.
- **Purpose:** Toggle various panes/behaviors of the main Browse window.
- **Layout:** `tlpnlMain` (1 col, 2 rows): **General** group, **Tabs (restart required)** group.
- **Every control:**
  - *General* (`tlpnlGeneral`): `lblDefaultShell` ("Default shell") + `cboTerminal` (ComboBox of `IShellDescriptor`s — warns via `MessageBoxes.ShellNotFound` and reverts selection if the chosen shell's executable is missing), `chkUseBrowseForFileHistory` ("Show file history in the main window"), `chkUseDiffViewerForBlame` ("Show blame in diff viewer"), `chkShowFindInCommitFilesGitGrep` ("Show 'Find in commit files using git-grep'"), `chkShowRevisionGridTooltip` ("Show revision tooltips (restart required)").
  - *Tabs (restart required)* (`tlpnlTabs`): `chkShowConsoleTab` ("Show the Console tab"), `chkShowGpgInformation` ("Show GPG information"), `chkShowOutputHistoryAsTab` ("Show output history as tab (otherwise as panel)") + `lblOutputHistoryDepth` ("Output history depth (0 to disable):") + `_NO_TRANSLATE_OutputHistoryDepth` (NumericUpDown, clamped to min/max).
- **Notes:** "Tabs" group box title itself says "(restart required)"; `chkShowRevisionGridTooltip` label individually also says "(restart required)". `chkShowOutputHistoryAsTab`'s tooltip embeds the live hotkey for "focus output history" (looked up via `IHotkeySettingsManager`).

#### CommitDialogSettingsPage (`Pages/CommitDialogSettingsPage.cs`)
- **Location in page tree:** Git Extensions → Detailed → **Commit dialog**.
- **Purpose:** Commit-dialog UX preferences.
- **Layout:** One group box **"Behaviour"** (`groupBoxBehaviour`) → `tableLayoutPanelBehaviour` (8 rows), with a nested group box **"Show additional buttons in commit button area"** (`grpAdditionalButtons` → `flowLayoutPanel1`) embedded as one of the rows.
- **Every control:** `chkAutocomplete` ("Provide auto-completion in commit dialog"), `chkShowErrorsWhenStagingFiles` ("Show errors when staging files"), `chkEnsureCommitMessageSecondLineEmpty` ("Ensure the second line of commit message is empty"), `chkWriteCommitMessageInCommitWindow` (bound, no visible label text captured — write commit msg directly in window), `lblCommitDialogNumberOfPreviousMessages` ("Number of previous messages in commit dialog") + `_NO_TRANSLATE_CommitDialogNumberOfPreviousMessages` (NumericUpDown), `cbRememberAmendCommitState` ("Remember 'Amend commit' checkbox on commit form close"), `grpAdditionalButtons` containing `chkShowCommitAndPush` ("Commit && Push"), `chkShowResetWorkTreeChanges` ("Reset Unstaged Changes"), `chkShowResetAllChanges` ("Reset All Changes").

#### DiffViewerSettingsPage (`Pages/DiffViewerSettingsPage.cs`)
- **Location in page tree:** Git Extensions → Detailed → **Diff viewer**.
- **Purpose:** Diff-view preference persistence and coloring options.
- **Layout:** `tlpnlMain` (1 col, 2 rows): **General** group, **Diff coloring** group.
- **Every control:**
  - *General* (`tlpnlGeneral`): `btnSaveCurrentViewSettingsAsDefault` ("Save current view settings as default"), `chkRememberIgnoreWhiteSpacePreference` ("Remember the 'Ignore whitespaces' preference"), `chkRememberShowNonPrintingCharsPreference` ("Remember the 'Show nonprinting characters' preference"), `chkRememberShowEntireFilePreference` ("Remember the 'Show entire file' preference"), `chkRememberDiffAppearancePreference` ("Remember the 'Diff appearance' preference" — a `SettingsCheckBox`), `chkRememberNumberOfContextLines` ("Remember the 'Number of context lines' preference"), `chkRememberShowSyntaxHighlightingInDiff` ("Remember the 'Show syntax highlighting' preference"), `chkOmitUninterestingDiff` ("Omit uninteresting changes from combined diff"), `chkContScrollToNextFileOnlyWithAlt` ("Enable automatic continuous scroll (without ALT button)"), `chkOpenSubmoduleDiffInSeparateWindow` ("Open Submodule Diff in separate window"), `chkShowDiffForAllParents` ("Show file differences for all parents in browse dialog" — `SettingsCheckBox`), `chkShowAllCustomDiffTools` ("Show all available difftools" — `SettingsCheckBox`), `label1` ("Vertical ruler position [chars]") + `VerticalRulerPosition` (NumericUpDown).
  - *Diff coloring* (`tlpnlDiffColoring`): `chkUseGitColoring` ("Git coloring" — `SettingsCheckBox`), `chkUseGEThemeGitColoring` ("Reverse background color" — `SettingsCheckBox`).

#### BlameViewerSettingsPage (`Pages/BlameViewerSettingsPage.cs`)
- **Location in page tree:** Git Extensions → Detailed → **Blame viewer**.
- **Purpose:** Blame-view detection/display options.
- **Layout:** Two group boxes stacked (not inside a shared `tlpnlMain` wrapper): **Blame settings** and **Display result settings**, each with a horizontal `TableLayoutPanel` (single row, many columns).
- **Every control:**
  - *Blame settings* (`tableLayoutPanelBlameSettings`): `cbIgnoreWhitespace` ("Ignore whitespace"), `cbDetectMoveAndCopyInThisFile` ("Detect moved or copied lines within blamed file" — `SettingsCheckBox`, tooltip warns of possible line-number inaccuracy when blaming previous revisions), `cbDetectMoveAndCopyInAllFiles` ("Detect moved or copied lines from all files in same commit" — same tooltip).
  - *Display result settings* (`tableLayoutPanelDisplayResult`): `cbDisplayAuthorFirst` ("Display author first"), `cbShowAuthor` ("Show author"), `cbShowAuthorDate` ("Show author date"), `cbShowAuthorTime` ("Show author time"), `cbShowLineNumbers` ("Show line numbers"), `cbShowOriginalFilePath` ("Show original file path"), `cbShowAuthorAvatar` ("Show author avatar").

#### SshSettingsPage (`Pages/SshSettingsPage.cs`)
- **Location in page tree:** Git Extensions → **SSH**.
- **Purpose:** Configure which SSH client Git Extensions uses.
- **Layout:** Two group boxes: **"Specify which ssh client to use"** (`groupBox1` → `tableLayoutPanel2`) and **"Configure PuTTY"** (`groupBox2` → `tableLayoutPanel3`, visible only when Putty selected).
- **Every control:**
  - *Client choice*: `OpenSSH` (radio, "OpenSSH"), `Putty` (radio, "PuTTY"), `Other` (radio, "Other ssh client") + `OtherSsh` (TextBox) + `OtherSshBrowse` ("Browse"); `label18` (resource-string explanation).
  - *PuTTY config* (only meaningful when `Putty` checked): `label15` ("Path to plink") + `PlinkPath` (TextBox) + `PlinkBrowse` ("Browse"); `label16` ("Path to puttygen") + `PuttygenPath` (TextBox) + `PuttygenBrowse` ("Browse"); `label17` ("Path to pageant") + `PageantPath` (TextBox) + `PageantBrowse` ("Browse"); `AutostartPageant` (checkbox, no separate label text beyond its own "Autostart Pageant"-style caption).
- **Notes:** `AutoFindPuttyPaths()` auto-detects `plink.exe`/`puttygen.exe`/`pageant.exe` in common PuTTY/TortoiseGit/TortoiseSVN install locations (**Windows-only** logic — `AutoFindPuttyPaths()` returns `false` immediately if not `OperatingSystem.IsWindows()`), plus a registry lookup for PuTTY's old uninstaller key. Enabling of the whole PuTTY fields group is driven by `EnableSshOptions()`.

---

### Git Group

#### GitRootIntroductionPage (`Pages/GitRootIntroductionPage.cs`)
- **Location in page tree:** Git (root page, shown when the "Git" group node itself is selected). Title: **"Git Settings"**.
- **Purpose:** Static placeholder/intro text.
- **Layout:** Single `label1` — *"Select one of the subnodes to view or edit the Git settings"*.
- **Notes:** Plain `SettingsPageBase` (no header strip; not a global/local/distributed settings page).

#### GitSettingsPage (`Pages/GitSettingsPage.cs`)
- **Location in page tree:** Git → **Paths**.
- **Purpose:** Locate the `git` executable, Linux tools directory, and show/change the `HOME` environment variable.
- **Layout:** `tlpnlMain` (1 col, 2 rows): **Paths** group, **Environment** group.
- **Every control:**
  - *Paths* (`tlpnlGitPaths`): `label50` ("Set the correct paths to Git for Windows. (WSL Git will automatically be used for WSL repositories.)"), `lblGitCommand` ("Command used to run git (git.cmd or git.exe)") + `GitPath` (TextBox) + `BrowseGitPath` ("Browse"), `lblShPath` ("Path to linux tools (sh). Leave empty when it is in the path.") + `LinuxToolsDir` (TextBox) + `BrowseLinuxToolsDir` ("Browse"), `downloadGitForWindows` (LinkLabel, "Download Git").
  - *Environment* (`tlpnlEnvironment`): `lblGlobalConfigPath` (resource-string, shows path to the global git config), `homeIsSetToLabel` ("HOME is set to: {0}" — dynamically formatted, shows either `%GIT_CONFIG_GLOBAL%` or `%HOME%`), `ChangeHomeButton` ("Change HOME" — opens `FormFixHome`).
- **Notes:** Live-validates `GitPath`/`LinuxToolsDir` text as the user types (`CheckSettingsLogic.SolveGitCommand`/`SolveLinuxToolsDir`) so the Checklist page reflects changes immediately. `ChangeHomeButton` forces a full `SaveAll()`/show `FormFixHome`/`LoadAll()` round-trip.

#### GitConfigSettingsPage (`Pages/GitConfigSettingsPage.cs`)
- **Location in page tree:** Git → **Config**.
- **Purpose:** Edit core `git config` values (user identity, editor, diff/merge tool, line endings, encoding, credential helper).
- **Layout:** Single `tableLayoutPanelGitConfig` (3 cols: label | control | browse/suggest button, 13 rows), plus a nested group box **"Line endings"** as one of the rows.
- **Every control (top→bottom):**
  - `label3` ("User name") + `GlobalUserName` (TextBox) + `InvalidGitPathGlobal` (a `Panel` with `pictureBox1` + `label9` error banner, visible only when git.cmd can't be found).
  - `label4` ("User email") + `GlobalUserEmail` (TextBox).
  - `lblCredentialHelper` ("Credential helper") + `cbxCredentialHelper` (ComboBox, populated from discovered `git-credential-*` executables plus `store`/`cache`/`oauth`; visible/enabled only when the underlying config exposes a single value).
  - `label6` ("Editor") + `GlobalEditor` (ComboBox, editor candidates from `EditorHelper`).
  - `lblMergeTool` ("Mergetool") + `_NO_TRANSLATE_cboMergeTool` (ComboBox, registered merge tools) ; `lblMergeToolPath` ("Path to mergetool") + `txtMergeToolPath` (TextBox) + `btnMergeToolBrowse` ("Browse"); `lblMergeToolCommand` ("Mergetool command") + `txtMergeToolCommand` (TextBox) + `btnMergeToolCommandSuggest` ("Suggest").
  - `lblDiffTool` ("Difftool") + `_NO_TRANSLATE_cboDiffTool` (ComboBox); `lblDiffToolPath` ("Path to difftool") + `txtDiffToolPath` (TextBox) + `btnDiffToolBrowse` ("Browse"); `lblDiffToolCommand` ("Difftool command") + `txtDiffToolCommand` (TextBox) + `btnDiffToolCommandSuggest` ("Suggest").
  - `lblCommitTemplatePath` ("Path to commit template") + `txtCommitTemplatePath` (TextBox) + `btnCommitTemplateBrowse` ("Browse").
  - `groupBoxLineEndings` ("Line endings") → `flowLayoutPanelLineEndings` with 4 radios: `globalAutoCrlfTrue`, `globalAutoCrlfInput`, `globalAutoCrlfFalse` ("Checkout as-is, commit as-is (\"core.autocrlf\" is set to \"false\")"), `globalAutoCrlfNotSet` ("Not set").
  - `label60` ("Files content encoding") + `Global_FilesEncoding` (ComboBox) + `ConfigureEncoding` ("Configure" — opens `FormAvailableEncodings`).
- **Notes:** `GitConfigBaseSettingsPage`-based — carries the full Effective/Local/Global/**System** header (not Distributed). Merge/diff tool path & command fields start disabled until a tool is selected. Commands are WSL-path-adapted (`AdaptCommandIfWsl`) when the working dir is a WSL path. Credential helper fields are hidden entirely if the settings source can't expose multi-value config reads.

#### GitConfigAdvancedSettingsPage (`Pages/GitConfigAdvancedSettingsPage.cs`)
- **Location in page tree:** Git → **Advanced**.
- **Purpose:** Toggle boolean `git config` keys directly (rebase/merge/rerere behavior).
- **Layout:** No intermediate table/group box captured in the designer beyond a flat set of `CheckBox`es directly on the page (positions set individually, not table-driven based on parse output).
- **Every control:** `checkBoxPullRebase` ("Rebase local branch when pulling (instead of merge)" `[pull.rebase]`), `checkBoxFetchPrune` ("Prune remote branches during fetch" `[fetch.prune]`), `checkboxMergeAutoStash` ("Automatically stash before doing a merge" `[merge.autostash]`), `checkBoxRebaseAutostash` ("Automatically stash before doing a rebase" `[rebase.autostash]`), `checkBoxRebaseAutosquash` ("Automatically squash commits when doing an interactive rebase" `[rebase.autosquash]`), `checkBoxUpdateRefs` ("Rebase also dependent branches" `[rebase.updaterefs]` — only visible if `GitVersion.Current.SupportUpdateRefs`), `checkBoxReReReEnabled` ("Reuse recorded resolution of conflicted merges" `[rerere.enabled]`), `checkBoxReReReAutoUpdate` ("Automatically apply recorded resolution of conflicted merges" `[rerere.autoupdate]`).
- **Notes:** Each checkbox's displayed text is suffixed at runtime with its literal git config key in brackets, e.g. "…(instead of merge) [pull.rebase]". All checkboxes are tri-state (`CheckState.Indeterminate` = key present but non-boolean value). `GitConfigBaseSettingsPage`-based (full Effective/Local/Global/System header). `checkBoxUpdateRefs` visibility is conditional on the detected git version supporting `--update-refs`.

---

### Plugins Group

#### PluginRootIntroductionPage (`Plugins/PluginRootIntroductionPage.cs`)
- **Location in page tree:** Plugins (root page, shown when the "Plugins" group node itself is selected). Title: **"Plugins Settings"**.
- **Purpose:** Static intro placeholder (mirrors `GitRootIntroductionPage`).
- **Layout:** Single `label1` (text not captured in resx snippet, analogous instructional text).
- **Notes:** Plain `SettingsPageBase`.

#### PluginSettingsPage (`Plugins/PluginSettingsPage.cs`)
- **Location in page tree:** Plugins → one dynamically-created node per loaded `IGitPlugin` with `HasSettings == true` (title = plugin name; window title bar shows `"Plugin: " + name`).
- **Purpose:** Generic auto-generated settings surface for third-party/built-in plugins whose settings schema is only known at runtime.
- **Layout:** `tableLayoutPanel1` with `labelNoSettings` ("There are no settings available for this plugin.") at (0,0), shown only if the plugin has no settings; otherwise an `AutoLayoutSettingsPage`-generated `TableLayoutPanel` (label | control per setting) is inserted at (0,1) via `CreateSettingsLayout()`.
- **Every control:** Fully dynamic — one row per `ISetting` the plugin exposes (`GetSettings()`), each rendered via `SettingControlBindingsProvider.CreateControlBinding(setting)` (so the concrete control type is whatever binding matches the setting's runtime type — CheckBox/TextBox/ComboBox/CredentialsControl/etc., see `SettingControlBindings` below).
- **Notes:** `AutoLayoutSettingsPage`-based (→ `DistributedSettingsPage`, so it inherits the Effective/Local/Distributed/Global header). `PageReference` is overridden to key off the plugin's own type (`SettingsPageReferenceByType(_gitPlugin.GetType())`) rather than `PluginSettingsPage`'s type, since one class instance serves many different plugins.

---

### SettingControlBindings (`GitUI/SettingControlBindings/`)

This directory contains no visible "pages" — it is the generic glue that maps a strongly-typed `ISetting<T>` (from `GitExtensions.Extensibility.Settings`) to a concrete WinForms control and back, used by `AutoLayoutSettingsPage`/`PluginSettingsPage` and by a few manually-wired bindings elsewhere (e.g. `DetailedSettingsPage`, `StringComboBoxAdapter` in `SettingsPageBase`). Each binding is a small class implementing `LoadSetting(SettingsSource, TControl)` / `SaveSetting(SettingsSource, TControl)`; layout for each is a single control (no composite panel) unless noted:

- **`BoolSettingControlBinding`** (`BoolSetting` ↔ `CheckBox`): creates a **tri-state** `CheckBox` (`ThreeState = true`). `Checked`/`Indeterminate` map to true/false/null via `SetNullableChecked`/`GetNullableChecked` extension helpers.
- **`ChoiceSettingControlBinding`** (`ChoiceSetting` ↔ `ComboBox`): creates a `ComboBox` with `DropDownStyle = DropDownList`, pre-populated with `Setting.Values`. If the stored value isn't one of the known choices, falls back to setting `.Text` directly with `SelectedIndex = -1`.
- **`CredentialsSettingControlBinding`** (`CredentialsSetting` ↔ `CredentialsControl`): a **composite mini-layout** — the bound control is `GitExtensions.Extensibility.Settings.UserControls.CredentialsControl`, itself a `mainTableLayoutPanel` (4 columns, 1 row): `userNameLabel` ("User name") + `userNameTextBox` (TextBox) + `passwordLabel` ("API token/Password") + `passwordTextBox` (TextBox, presumably password-masked). Disabled entirely (`Enabled=false`, cleared) for setting levels other than Global/Local/Effective (i.e. not usable for System/Distributed scopes).
- **`PasswordSettingControlBinding`** (`PasswordSetting` ↔ `TextBox`): creates a `TextBox` with `PasswordChar = '●'` (U+25CF). Uses a shared sentinel string `"<empty string>"` (from `StringSettingControlBinding.EmptyStringValue`) to let the user explicitly enter an empty (vs. unset) value, with a placeholder-text hint.
- **`StringSettingControlBinding`** (`StringSetting` ↔ `TextBox`): plain single/multi-line `TextBox`. Same `<empty string>` sentinel trick as the password binding; for multiline controls, normalizes `\n`↔`\r\n` line endings on load. Trims whitespace on save.
- **`NumberSettingNumericUpDownBinding`** (`NumberSetting<int>` ↔ `NumericUpDown`): creates a `NumericUpDown` with `Minimum=0, Maximum=int.MaxValue`; shows a tooltip with `NumberSettingControlBinding.PlaceholderText` and clears the text box (`ResetText()`) when the underlying value is unset at a non-Effective level.
- **`NumberSettingTextBoxBinding<T>`** (`NumberSetting<T>` ↔ `TextBox`, used for `float`/`double`/`long`, or `int` when no `NumericUpDown` is provided): plain `TextBox` with live validation — `TextChanged` recolors the box red (`OtherColors.BrightRed` background, contrasting foreground) when the typed text fails `NumberSetting<T>.TryConvertFromString`.
- **`PseudoSettingControlBinding`** (`PseudoSetting` ↔ any `Control`): a no-op load/save binding — the control is fully custom (created via `Setting.TextBoxCreator()`), used for settings that manage their own persistence outside the standard get/set path (e.g. composite/derived UI elements).
- **`NumberSettingControlBinding`** (static helper class, not a binding itself): just holds the shared `PlaceholderText` string shown across all number-setting controls when a value is null.
- **`SettingControlBindingsProvider`** (static factory): the single entry point (`CreateControlBinding(ISetting)`) that pattern-matches the runtime setting type to the correct binding class above (or calls the setting's own `CreateControlBinding()` override first, allowing a setting to supply a fully custom binding, e.g. for plugin-defined setting types).

---

### Hotkey (`GitUI/Hotkey/` + the hotkey-editor UI in `CommandsDialogs/SettingsDialog/Pages/`)

- **`HotkeySettings.cs`** — plain XML-serializable data class: `Name` (target form/context name, e.g. "Scripts", "Browse", form command sets) + `Commands` (array of `HotkeyCommand`, each pairing a command id/name with `Keys KeyData`). Not a UI class.
- **`HotkeySettingsManager.cs`** — non-UI manager (`IHotkeySettingsManager`) that loads/saves/merges `HotkeySettings` collections per form/context, generates default mappings, and checks key uniqueness (`IsUniqueKey`). Consumed by both `ControlHotkeys` (the editor grid) and `TextboxHotkey` (the single-hotkey capture box) via dependency injection (`serviceProvider.GetRequiredService<IHotkeySettingsManager>()`), resolved by walking up to the nearest ancestor `SettingsPageBase`.
- **`TextboxHotkey`** (`CommandsDialogs/SettingsDialog/Pages/TextboxHotkey.cs`) — **the reusable hotkey-recorder control**: a subclassed `TextBox` (no separate `.Designer.cs`; it's a code-only custom control) that overrides `ProcessCmdKey` to intercept and "swallow" all keystrokes (so the OS/other controls never see them) while ignoring bare modifier-only presses. On any real key combo, it sets `KeyData`, which updates its own displayed `Text` to the human-readable key combo string (via `Keys.ToText()`) and turns the text **red** if that key combo is already bound elsewhere (`IsUniqueKey` check) — i.e. mini-layout is simply "a single-line TextBox that captures all key-down input via `ProcessCmdKey`, displays the combo as text, and self-colors red on conflict." No separate Clear button is part of this control itself (Clear lives on the parent `ControlHotkeys`).
- **`ControlHotkeys`** (`Pages/ControlHotkeys.cs` + `.Designer.cs` + `.resx`) — **the full hotkey-editor UserControl**, embedded whole as the body of `HotkeysSettingsPage`. Uses absolute (non-table) positioning:
  - **`cmbSettings`** (`ListBox`, top-left, `Location (6,27)` `Size 232×433`) — list of hotkey *contexts* (`HotkeySettings.Name`, e.g. per-form command sets), populated from `HotkeySettingsManager.LoadSettings()`.
  - **`bResetToDefaults`** (Button, below the list, "Reset all Hotkeys to defaults") — replaces all settings with `HotkeySettingsManager.CreateDefaultSettings()`.
  - **`lHotkeyableItems`** (Label, "Hotkeyable Items", top of the right column).
  - **`listMappings`** (a `NativeListView`, `Location (244,27)` `Size 542×433`, 2 columns `columnCommand`/`columnKey` = "Command"/"Key") — every hotkey-bindable command in the selected context, with its currently assigned key combo.
  - Bottom row: **`lHotkey`** (Label, "Hotkey") + **`txtHotkey`** (the `TextboxHotkey` recorder described above, default text "None") + **`bApply`** (Button, "Apply" — commits the recorded `txtHotkey.KeyData` onto the selected command and refreshes the list) + **`bClear`** (Button, "Clear" — sets the selected command's key to `Keys.None`).
  - **Mini-layout summary:** two side-by-side list boxes (contexts → commands) above a single hotkey-recorder row (label + `TextboxHotkey` + Apply + Clear buttons), plus a "Reset all Hotkeys to defaults" button under the context list.
  - **Notes:** `SaveSettings()`/`ReloadSettings()` are called directly by `HotkeysSettingsPage.PageToSettings()`/`SettingsToPage()`. Column `columnKey`'s width auto-resizes to fill remaining space on control resize (`listMappings_Resize`). Selecting a row in `listMappings` loads that command's current key into `txtHotkey`; clicking Apply/Clear mutates the in-memory `HotkeyCommand.KeyData` and immediately refreshes the list view (not saved to disk until the page itself saves).


---

## Part 9: Scripts Prompts, Avatars, Themes, Shells, About/Help Dialogs, Small Widgets

### 1. ScriptsEngine — user-input prompt dialogs

The `ScriptsEngine` directory is mostly non-UI logic (`ScriptsManager`, `ScriptInfo`, `ScriptOptionsParser`, `PowerShellHelper`, `SplitButton`, etc.). It contains exactly two dialogs that are shown when a user script requests input from the user (via script option placeholders such as `{UserInput}` / `{UserFiles}`):

#### SimplePrompt (`GitUI/ScriptsEngine/SimplePrompt.cs` + `.Designer.cs`)
- **Purpose:** A minimal generic "enter a value" prompt used by `SimplePromptCreator` (`GitUI/ScriptsEngine/SimplePromptCreator.cs:1-14`) when a script placeholder needs a free-text value. Implements `IUserInputPrompt`.
- **Default size / resizable / StartPosition:** `ClientSize = 334×76` (`SimplePrompt.Designer.cs:73`). No `FormBorderStyle`/`StartPosition` is set in the designer (defaults to `Sizable` / `WindowsDefaultLocation`); `AcceptButton = btnOk`. Not marked non-resizable, no explicit min/max size.
- **Layout structure:** Plain `Form` (not `GitExtensionsForm`) with absolutely positioned controls, no container panel:
  - `labelInput` — `AutoSize`, `Location (10,5)`, text `"Please specify your input:"` (dynamically replaced with `"{label}:"` if a label is supplied).
  - `txtUserInput` — `Anchor = Top|Left|Right`, `Location (12,21)`, `Size (310,23)`.
  - `btnOk` — `Anchor = Bottom|Right`, `Location (247,50)`, `Size (75,23)`, `DialogResult = OK`, text `"&OK"`.
- **Key named controls:** `labelInput` (Label), `txtUserInput` (TextBox), `btnOk` (Button).
- **Behavior/layout notes:** Constructor (`SimplePrompt.cs:6-20`) sets window `Text` to the supplied title (if any), pre-fills `txtUserInput` with `defaultValue`, and updates `labelInput.Text` to `"{label}:"` if a label was passed. On `Shown`, focus moves to `txtUserInput` (`SimplePrompt_Shown`). Pressing Escape with no text selected sets `DialogResult = Cancel`; if there is a selection, Escape only clears the selection instead of closing (`txtUserInput_KeyPress`, lines 33-46). `UserInput` property exposes the entered text via `IUserInputPrompt`.

#### FormFilePrompt (`GitUI/ScriptsEngine/FormFilePrompt.cs` + `.Designer.cs`)
- **Purpose:** Prompt used by `FilePromptCreator` (`GitUI/ScriptsEngine/FilePromptCreator.cs:1-11`) for script placeholders that need one or more file paths (e.g. `{UserFiles}`). Implements `IUserInputPrompt`, derived from `GitExtensionsForm`.
- **Default size / resizable / StartPosition:** `ClientSize = 549×78` (`FormFilePrompt.Designer.cs:123`). `MaximizeBox = false`, `MinimizeBox = false`, `SizeGripStyle = Show` — so it is resizable only via the size-grip (drag from corner), not via maximize. On `OnRuntimeLoad` the code DPI-scales min/max sizes: `MaximumSize = 800×116`, `MinimumSize = 450×116` (`FormFilePrompt.cs:20-24`). No explicit `StartPosition` override in designer (inherits `GitExtensionsForm` default, typically `CenterParent`/restore-position logic from base class).
- **Layout structure:** Single `tableLayoutPanel1` (`Dock = Fill`, `Padding (8)` on the form, `AutoSize`), 3 columns × 2 rows:
  - Row 0: `lblSelectFiles` (col 0, `Dock=Fill`, "Select file(s)"), `txtFilePath` (col 1, `Anchor=Left|Right`, `Size 334×21`), `btnBrowse` (col 2, `Dock=Fill`, `MinimumSize 100×25`, image = `BrowseFileExplorer`, text "Browse...").
  - Row 1: `btnOk` (col 2, `Dock=Fill`, `MinimumSize 100×25`, text "&OK").
  - Column styles: col0 auto, col1 `Percent 100%` (stretches), col2 auto.
- **Key named controls:** `lblSelectFiles` (Label), `txtFilePath` (TextBox), `btnBrowse` (Button, opens `OpenFileDialog` with `Multiselect=true`), `btnOk` (Button, `AcceptButton`), `tableLayoutPanel1`.
- **Behavior/layout notes:** `btnBrowse_Click` opens a multi-select `OpenFileDialog`; selected file names are quoted and joined with spaces into `txtFilePath.Text` (`FormFilePrompt.cs:29-42`). `btnOk_Click` sets `UserInput` to the text box content, `DialogResult = OK` if non-empty else `Cancel`, then closes. On load, focus goes to `txtFilePath`. Icon is loaded from resx (`$this.Icon`). Translated via `Translator.Translate` (localizable).

Both dialogs are simple, single-purpose blocking modal prompts, no tabs, no icons besides the browse-button glyph and (for FormFilePrompt) the window icon.

### 2. Themes — pure data, no UI

`GitUI/Themes/` contains **only CSS files and a README** (`dark.css`, `dark+.css`, `light+.css`, `invariant.css`, `README.md`) — **no `.cs`/`.Designer.cs`/`.resx` files exist in this directory at all**. There is no theme-preview control, no theme picker dialog, and no code in this folder.

- `README.md` (`GitUI/Themes/README.md:1-70`) documents that:
  - Git Extensions supports only partial theme customization (application-specific colors), not full theming; **system colors cannot be changed**.
  - Themes are `.css` files consumed at runtime; `invariant.css` is the default/light theme, `dark.css`/`dark+.css`/`light+.css` are the built-in variants.
  - Installed builds look in `{App install}\Themes` plus `%AppData%\GitExtensions\GitExtensions\Themes` for user themes; Portable builds only use the install directory.
  - Theme selection surfaces as a dropdown entry in the **Color Settings page** elsewhere in the app (outside this directory, e.g. `ColorSettings` settings page) — not inside `Themes/` itself.
  - Colorblind variants are expressed as CSS class suffixes (`.colorblind`) inside the same theme file rather than as separate theme files/UI.

**Conclusion:** `Themes/` is exclusively a data/documentation directory (theme CSS repository); there is no theme-preview widget, no `.Designer.cs` form, and no `.resx` resource file to describe visually.

### 3. Avatars + AvatarControl — avatar image control

#### Directory overview (`GitUI/Avatars/`)
Pure logic/service classes, no UI: `IAvatarProvider`, `AvatarService` (provider chain composition root), `HotSwapAvatarProvider`, `StaticImageAvatarProvider`, `GithubAvatarProvider`, `GravatarProvider`, `CustomAvatarProvider` (+ `.UriTemplateData.cs`, `.UriTemplateResolver.cs`), `InitialsAvatarProvider` (initials-fallback image generator), `ChainedAvatarProvider`, `SafetynetAvatarProvider`, `AvatarMemoryCache`, `FileSystemAvatarCache`, `AvatarDownloader` (+ `IAvatarDownloader`), `MultiCacheCleaner` (+ `IAvatarCacheCleaner`), `TemplateFormatter`, `HexString`. None of these define a Form/Control/resx — the only actual UI widget is `AvatarControl` in `UserControls/`.

`AvatarService.cs:1-114` shows the provider chain that feeds the control:
- Main chain (default): `GithubAvatarProvider` → falls back to `GravatarProvider`.
- Fallback-of-fallback: `InitialsAvatarProvider` (drawn locally) unless the configured `AvatarFallbackType` is Gravatar-compatible, in which case a second `GravatarProvider` fallback request is used instead.
- The whole chain is wrapped in `AvatarMemoryCache` → `FileSystemAvatarCache` → `SafetynetAvatarProvider` (catches exceptions and falls back to a static `User80` image) via `HotSwapAvatarProvider` so the active provider can be swapped live when settings change.

#### AvatarControl (`GitUI/UserControls/AvatarControl.cs` + `.Designer.cs` + `.resx`)
- **Purpose:** Displays the avatar image (of a commit author/committer) as a `sealed partial class AvatarControl : GitExtensionsControl`, with a right-click context menu to change avatar provider / clear cache / choose fallback style / open gravatar.com registration.
- **Default size / resizable:** Not a dialog — a `UserControl`. Base `Size = 96×96` (`AvatarControl.Designer.cs:88`, matches `_avatarImage.Size = 96×96`). Actual runtime size is recomputed from `AppSettings.AuthorImageSizeInCommitInfo` (DPI-scaled) in `UpdateAvatarAsync` (`AvatarControl.cs:118-124`) — both the control and its inner `PictureBox` are resized to a square of that setting's value, so the control is always shown as a **square** image, not clipped to a circle.
- **Layout structure:** Single child control filling the whole control area:
  - `_avatarImage` (`PictureBox`), `Location (0,0)`, `Margin (0)`, `Size 96×96` (default), `SizeMode = PictureBoxSizeMode.Zoom` (scales image to fit, preserving aspect via zoom, not stretch), `ContextMenuStrip = contextMenuStrip`, default `Image = Properties.Images.User80` (a placeholder "person" bitmap) shown until an avatar is actually loaded.
  - `contextMenuStrip` (`ContextMenuStrip`, `Size 252×184`), items:
    - `clearImagecacheToolStripMenuItem` — "Clear image cache" (icon `CleanupRepo`)
    - `avatarProviderToolStripMenuItem` — "Avatar provider" submenu, dynamically populated with one checkable item per `AvatarProvider` enum value (checked = current `AppSettings.AvatarProvider`)
    - `fallbackAvatarStyleToolStripMenuItem` — "Fallback generated avatar style" submenu, one checkable item per `AvatarFallbackType` enum value
    - `toolStripSeparator1`
    - `registerGravatarToolStripMenuItem` — "Register at gravatar.com" (opens browser)
- **Key named controls and roles:** `_avatarImage` (image surface), `contextMenuStrip` + its 5 items (settings/actions menu), no explicit named "initials label" — initials rendering happens by drawing text onto a bitmap in `InitialsAvatarProvider`, not via a WinForms `Label`.
- **Behavior/layout notes:**
  - **Shape:** Square (PictureBox, `SizeMode=Zoom`); there is no region clipping/`GraphicsPath` ellipse code anywhere in `AvatarControl` or the providers — avatars are **not circular**.
  - **Size:** Driven by `AppSettings.AuthorImageSizeInCommitInfo`, DPI-scaled (`DpiUtil.Scale`), applied to both `Size` and `_avatarImage.Size` simultaneously (`AvatarControl.cs:118-124`).
  - **Loading placeholder:** `LoadImage(email, name)` immediately shows `Images.User80` if the email is empty (`AvatarControl.cs:97-103`); while the async lookup (`UpdateAvatarAsync`) is in flight, the previous image (or `User80` placeholder) remains visible — there's no separate spinner/progress placeholder control, just the static fallback bitmap held until the real image resolves or a `CancellationToken` invalidates a stale request.
  - **Fallback-to-initials rendering:** Implemented entirely in `InitialsAvatarProvider.cs` (not a WinForms control) — `DrawText` (`InitialsAvatarProvider.cs:170-196`) creates a `Bitmap` sized to the requested avatar size, fills the background with a deterministic color chosen from `AppSettings.AvatarAuthorInitialsPalette` (hashed from the email), computes a contrasting foreground brush via `GetContrastColor(luminanceThreshold)`, then measures and centers 1–2 uppercase initial letters (computed by `GetInitialsAndColorIndex`/`GetInitialsFromNames`) using `Graphics.DrawString`. If no name/email can produce a letter, `"?"` is drawn instead. This bitmap is returned like any other avatar image and displayed in the same square `PictureBox`.
  - Right-click menu selections call back into `AppSettings.AvatarProvider` / `AppSettings.AvatarFallbackType` and trigger `ClearCache()`, which clears both memory and file caches and re-triggers `UpdateAvatarAsync`.
  - `AvatarControl.resx` only carries designer metadata (e.g. `contextMenuStrip.TrayLocation`), no localizable strings of note beyond menu text already in the Designer file.

### 4. Shells — menu-only feature, no picker dialog

`GitUI/Shells/` defines shell discovery/execution abstractions only; **there is no dialog/form for choosing a shell** — shell selection is exposed purely through toolbar/menu UI elsewhere (in `FormBrowse`).

- `IShellDescriptor.cs` / `ShellDescriptor.cs` — abstract descriptor exposing `Name`, `Icon`, `ExecutableName/Path/CommandLine`, `HasExecutable`, and `GetChangeDirCommand(path)`.
- `IShellProvider.cs` / `ShellProvider.cs` — `ShellProvider.GetShells()` returns a fixed array `[BashShell, CmdShell, PwshShell, PowerShellShell]` (`ShellProvider.cs:8`); `GetShell(name)` looks one up by name (defaulting to Bash); `GetShellCommandLine` resolves the actual command line or falls back to ConEmu's default console.
- `BashShell.cs`, `CmdShell.cs`, `PowerShellShell.cs`, `PwshShell.cs` — each sets `Name`, `Icon` (from `Properties.Images`, e.g. `GitForWindows`, `cmd`, `powershell`, `pwsh`), and resolves `ExecutablePath`/`ExecutableCommandLine` via `PathUtil.TryFindShellPath`. Each implements `GetChangeDirCommand` with shell-appropriate syntax (`cd /D` for cmd, POSIX `cd` for bash, `cd` for the PowerShell variants).

**How it surfaces in the UI (no dialog):** `FormBrowse.InitMenusAndToolbars.cs:230-273` (`FillUserShells`) populates a toolbar **split-button/dropdown** (`userShell`) by iterating `_shellProvider.GetShells()`, adding one `ToolStripMenuItem` per available shell (skipping shells whose executable isn't found), each carrying the shell's icon and name and a `Tag` referencing its `IShellDescriptor`; clicking the default (first-listed/last-configured) button icon launches that shell directly, while the dropdown arrow lets the user pick a different installed shell from the menu. `ToolsToolStripMenuItem.cs:31` similarly wires a dedicated "Git Bash" menu item to `GetShell(BashShell.ShellName)`. **There is no separate modal "choose your terminal" form/dialog** — the feature is entirely menu/toolbar driven.

### 5. CommandsDialogs/AboutBoxDialog — About dialog

Note: the folder `CommandsDialogs/AboutBoxDialog/` contains only `FormContributors.cs` (no `.Designer.cs`/`.resx` — it builds its UI entirely in code). The actual "About" dialog itself is `FormAbout`, located directly under `CommandsDialogs/` (not in the `AboutBoxDialog` subfolder), and is described here as part of the same "About" feature set.

#### FormAbout (`GitUI/CommandsDialogs/FormAbout.cs` + `.Designer.cs`)
- **Purpose:** The main "About Git Extensions" dialog — shows logo, product name/description, copyright, rotating contributor thank-you credits, environment info, donation badge, and icon-attribution link.
- **Default size / resizable / StartPosition:** `ClientSize = 601×318` (`FormAbout.Designer.cs:214`). `FormBorderStyle = FixedDialog`, `MaximizeBox = false`, `MinimizeBox = false` (not resizable). `ShowIcon = false`. `StartPosition = CenterParent`. `Text = " "` (blank title, real product name shown inside as a label).
- **Layout structure:**
  - Root: two `Dock`ed children directly on the form —
    - `flowLayoutPanel1` (`Dock = Left`, `FlowDirection = TopDown`, `Size 157×318`) containing, top to bottom:
      - `logoPictureBox` (`PictureBox`, `Image = GitExtensionsLogo256`, `Size 128×128`, `SizeMode = Zoom`, `Margin (12)`) — **the logo, placed top-left**.
      - `label2` — "Git Extensions is open source. Get involved!" (`MaximumSize 133×0`, centered, wraps).
      - `pictureDonate` (`PictureBox`, `BackgroundImage = DonateBadge`, `Size 145×32`, `Cursor = Hand`) — donate badge/button, opens `FormDonate.DonationUrl` in browser on click.
    - `panel1` (`Dock = Fill`) containing `tableLayoutPanel1` (`Dock=Fill`, 1 column, 9 rows, `Padding(12,24,12,12)`), rows top→bottom:
      1. `_NO_TRANSLATE_labelProductName` (`LinkLabel`, bold 12pt Tahoma, "Git Extensions", clickable → opens GitHub repo URL) — **version/product text is here** (constructor sets its text to `AppSettings.ApplicationName`, which typically includes version).
      2. `_NO_TRANSLATE_labelProductDescription` (bold 8.25pt, "Visual Studio and Shell Explorer Extensions for Git").
      3. (8px spacer row)
      4. `_NO_TRANSLATE_labelCopyright` — "Proudly presented by Git Extensions team".
      5. `_NO_TRANSLATE_ThanksTo` (`LinkLabel`, clickable) — rotating "Thanks to over N contributors: {name}" text, cycles every second via `thanksTimer` (`Interval=1000`); clicking opens `FormContributors` dialog.
      6. `linkLabelIcons` (`LinkLabel`) — "Some icons by Yusuke Kamiyamane (CCA3)", opens attribution URL.
      7. `environmentInfo` (custom `EnvironmentInfo` control, `Dock=Fill`) — displays runtime/environment diagnostics with its own copy-to-clipboard tooltip button.
      8. (8px spacer row)
      9. `label1` (gray, `ForeColor = GrayText`) — GPL-style disclaimer text ("distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY...").
- **Key named controls and roles:** `logoPictureBox` (logo), `_NO_TRANSLATE_labelProductName` (product/version link), `_NO_TRANSLATE_labelProductDescription`, `_NO_TRANSLATE_labelCopyright`, `_NO_TRANSLATE_ThanksTo` (contributors link/animator), `linkLabelIcons`, `environmentInfo` (`EnvironmentInfo` control), `pictureDonate` (donate image button), `label2`, `label1`, `thanksTimer` (Timer), `toolTip`.
- **Behavior/layout notes:** **No explicit OK/Close button** — the dialog is closed via the system close (X) button/`FormBorderStyle.FixedDialog` chrome only. Random contributor name cycles once per second from a combined list built from `Resources.Team/Coders/Translators/Designers`. Clicking the product-name link opens the GitHub repo; clicking "Thanks to..." opens the `FormContributors` sub-dialog; clicking the donate badge or icon-attribution link opens external URLs via `OsShellUtil.OpenUrlInDefaultBrowser`.

#### FormContributors (`GitUI/CommandsDialogs/AboutBoxDialog/FormContributors.cs`)
- **Purpose:** Lists full contributor names across three categories (Developers/Team+Contributors, Translators, Designers), opened by clicking "Thanks to..." in `FormAbout`.
- **Default size / resizable / StartPosition:** Built entirely in code (no Designer.cs). `ClientSize = 624×442`, `FormBorderStyle = FixedDialog`, `MaximizeBox = false`, `MinimizeBox = false`, `StartPosition = CenterParent`, `Text = "The application would not be possible without..."`.
- **Layout structure:** A single `FullBleedTabControl` (`Dock=Fill`) with 3 `TabPage`s ("Developers", "Translators", "Designers"), each containing one read-only, multiline `TextBox` (`Dock=Fill`, `BorderStyle=None`, `ScrollBars=Vertical`, `TabStop=false`) filled with newline-flattened contributor name lists from resource strings (`Resources.Team`, `Resources.Coders`, `Resources.Translators`, `Resources.Designers`).
- **Key named controls:** Anonymous local variables only (`tabControl`, per-tab `textBoxes[i]`), no persistent designer fields.
- **Behavior/layout notes:** No OK/Cancel button — closed via system close button; purely a scrollable, tabbed read-only credits viewer.

### 6. FormChangeLog, FormUpdates, FormCommandlineHelp, FormEdit, FormEditor, FormDonate, FormContributors

(`FormContributors` already covered in §5; `FormDonate` actually lives at `GitUI/CommandsDialogs/BrowseDialog/FormDonate.cs`, not directly under `CommandsDialogs/`.)

#### FormChangeLog (`GitUI/CommandsDialogs/BrowseDialog/FormChangeLog.cs` + `.Designer.cs`)
- **Purpose:** Displays the bundled changelog text.
- **Default size / resizable / StartPosition:** `ClientSize = 849×411` (`FormChangeLog.Designer.cs:56`). No `FormBorderStyle`/`MaximizeBox` restriction set → default resizable sizable form. `StartPosition = CenterParent`. Base constructor called with `enablePositionRestore: true` (remembers window position/size between sessions via `GitExtensionsForm`).
- **Layout structure:** Single control, `ChangeLog` (`RichTextBox`, `Dock=Fill`, `ReadOnly=true`, `WordWrap=false`), filling the entire client area.
- **Key named controls:** `ChangeLog` (RichTextBox).
- **Behavior/layout notes:** On `Load`, sets `ChangeLog.Text = Resources.ChangeLog` (embedded resource string). No buttons at all — closed via system close button.

#### FormUpdates (`GitUI/CommandsDialogs/BrowseDialog/FormUpdates.cs` + `.Designer.cs`)
- **Purpose:** Checks GitHub for a newer Git Extensions release and offers to download/launch the installer, or shows direct-download/changelog links (portable builds).
- **Default size / resizable / StartPosition:** `ClientSize = 462×135` (`FormUpdates.Designer.cs:169`). `FormBorderStyle = FixedToolWindow`, `MaximizeBox=false`, `MinimizeBox=false` (small non-resizable tool window). `StartPosition = CenterParent`. Derives from `GitExtensionsDialog` (which itself provides `MainPanel`/`ControlsPanel` regions — see below), constructed with `enablePositionRestore: false`.
- **Layout structure:** Uses the `GitExtensionsDialog` base layout: a `MainPanel` (content area, `Size 462×103`) plus base-class `ControlsPanel` (bottom button strip) into which `linkDirectDownload` and `btnUpdateNow` are injected. Inside `MainPanel` sits `tlpnlContent` (`TableLayoutPanel`, `Dock=Fill`, 1 column, 6 rows):
  1. `UpdateLabel` (status text, e.g. "Searching for updates" / "There is a new version {0}...").
  2. `progressBar1` (`Style` toggled between `Marquee` while searching and `Continuous`; hidden once search completes).
  3. (8px spacer)
  4. `linkRequiredDotNetRuntime` (`SettingsLinkLabel`, hidden unless a newer .NET Desktop Runtime is required, shows an info icon + clickable link).
  5. (implicit)
  6. `linkChangeLog` (`Dock=Bottom` link, "Show release notes and change &log", hidden until update found).
  - Button row (via `ControlsPanel`): `btnUpdateNow` ("&Update Now", hidden until an installed/non-portable update is found) and `linkDirectDownload` ("&Direct Download", shown for portable installs).
- **Key named controls:** `UpdateLabel`, `progressBar1`, `linkChangeLog`, `linkDirectDownload`, `btnUpdateNow`, `linkRequiredDotNetRuntime`, `tlpnlContent`.
- **Behavior/layout notes:** `SearchForUpdatesAndShow` kicks off an async GitHub API check (`SearchForUpdates`/`CheckForNewerVersion`); on completion (`Done()`) it updates the label/progress bar and reveals either "no updates" text or the update-available links/button, optionally showing a required-.NET-runtime link. `btnUpdateNow_Click` downloads the MSI via `WebClient` and launches `msiexec.exe`, then closes the app. Alt+L / Alt+D keyboard mnemonics trigger changelog/direct-download links even though they're `LinkLabel`s (handled via `ProcessCmdKey` override since label mnemonics don't naturally route like button mnemonics).

#### FormCommandlineHelp (`GitUI/CommandsDialogs/FormCommandlineHelp.cs` + `.Designer.cs`)
- **Purpose:** Static reference screen listing supported `gitex`/`gitex.cmd` commandline arguments.
- **Default size / resizable / StartPosition:** `ClientSize = 394×662`, `MaximizeBox=false`, `MinimumSize = 410×700` (resizable, but only larger — a minimum floor is enforced; no maximize). `StartPosition = CenterParent`. `Text = "Commandline usage"`.
- **Layout structure:** `flowLayoutPanel1` (`Dock=Fill`, `FlowDirection=TopDown`, `AutoSize`, `WrapContents=false`) containing, top to bottom:
  - `label1` — intro text ("Supported commandline arguments for gitex.cmd / gitex...").
  - `_NO_TRANSLATE_commands` — a large `Label` whose text is loaded from a resx string resource (`resources.GetString("_NO_TRANSLATE_commands.Text")`) containing the full formatted commandline argument reference.
- **Key named controls:** `label1`, `_NO_TRANSLATE_commands`, `flowLayoutPanel1`.
- **Behavior/layout notes:** No interactive controls beyond the window itself and scrolling via resize — purely a static, read-only reference panel; no OK button (closed via system close).

#### FormEditor (`GitUI/CommandsDialogs/FormEditor.cs` + `.Designer.cs`) — generic "edit a text file" host
- **Purpose:** Generic dialog host for viewing/editing an arbitrary text file on disk (e.g. editing hook scripts), reusing the shared syntax-aware `FileViewer` component from `GitUI/Editor`.
- **Default size / resizable / StartPosition:** `ClientSize = 659×543` (`FormEditor.Designer.cs:105`). No border-style/maximize restrictions set → standard resizable sizable form (default `StartPosition`/border from `GitModuleForm` base). `Text = "Editor"` (overwritten to the file name once a file is opened).
- **Layout structure:** `tableLayoutPanel1` (`Dock=Fill`, 1 column `Percent 100%`, 3 rows: `Absolute 25px` / auto / `Percent 100%`):
  1. `toolStrip1` (`ToolStripEx`, `ClickThrough=true`, `DrawBorder=false`) containing a single `toolStripSaveButton` (image-only Save button, tooltip "Save", enabled only when there are unsaved changes).
  2. `panelMessage` (`BackColor` set at runtime to `OtherColors.PanelMessageWarningColor`, initially `Visible=false`, shown only when `showWarning=true` is passed to the constructor) containing a `flowLayoutPanel1` with a warning icon (`label1`, image=`Properties.Images.Warning`) and `labelWarning` text: *"Here be dragons! Changing this file by hand can be harmful and might break something. If you are not sure just close this window."*
  3. **`fileViewer`** (`GitUI.Editor.FileViewer`, `Dock=Fill`) — **the reused syntax-aware editor component from `GitUI/Editor`**, occupying the entire remaining client area below the toolbar/warning banner.
- **Key named controls and roles:** `fileViewer` (the `FileViewer` editor surface — text area equivalent), `toolStripSaveButton` (Save action), `panelMessage`/`labelWarning` (optional warning banner), `tableLayoutPanel1`.
- **Behavior/layout notes:** Constructor (`FormEditor.cs:20-38`) opens the given `fileName` into `fileViewer` via `ViewFileAsync`, tracks `HasChanges` (enables/disables the Save button) via `fileViewer.TextChanged`/`TextLoaded` events, and can open the file read-only. `FormEditor_FormClosing` prompts **Yes/No/Cancel** "Do you want to save changes?" if there are unsaved edits, saving via `Module.FilesEncoding` and preserving the original BOM/preamble; Ctrl+S also triggers save, Escape closes the form (`ProcessCmdKey` override). There is no explicit Cancel button in the UI — saving/closing is fully driven by the toolbar Save button + the closing-confirmation message box, plus keyboard shortcuts.

#### FormEdit (`GitUI/HelperDialogs/FormEdit.cs` + `.Designer.cs`) — simpler generic viewer/editor
- **Purpose:** A simpler counterpart to `FormEditor` used to view/edit in-memory text (not necessarily backed by a file save workflow) — takes text + optional filename directly rather than loading from disk with save-to-disk logic.
- **Default size / resizable / StartPosition:** `ClientSize = 733×571`, `StartPosition = CenterParent`, `Text = "View"`. No border/maximize restriction set (default sizable).
- **Layout structure:** A single control, `Viewer` (`GitUI.Editor.FileViewer`, `Dock=Fill`, `Margin (3,2,3,2)`), filling the entire form — **again reusing the same `FileViewer` component from `GitUI/Editor`**.
- **Key named controls:** `Viewer` (FileViewer).
- **Behavior/layout notes:** Constructor calls `Viewer.ViewTextAsync(filename, text)` and sets `Viewer.IsReadOnly = false` by default; an `IsReadOnly` property proxies through to `Viewer.IsReadOnly`. No toolbar, no Save button, no warning banner — a bare, undecorated text viewer/editor surface.

#### FormDonate (`GitUI/CommandsDialogs/BrowseDialog/FormDonate.cs` + `.Designer.cs`)
- **Purpose:** Small standalone donation-appeal dialog (also reachable independently of `FormAbout`'s inline donate badge).
- **Default size / resizable / StartPosition:** `ClientSize = 508×266`, `AutoSize=true`/`AutoSizeMode=GrowAndShrink` (grows to fit content), `Padding(16)` on the form itself, `StartPosition = CenterParent`, `Text = "Donate"`. No border-style restriction set explicitly (relies on default from `GitExtensionsForm`).
- **Layout structure:** `tableLayoutPanel` (`Dock=Fill`, `AutoSize`, 1 column, 3 rows: auto / `Absolute 80px` / `Percent 100%`):
  1. `lblText` (`Dock=Fill`) — the donation appeal paragraph (set at runtime with `MaximumSize.Width` fixed and `Height=0` to force auto text wrapping).
  2. `pbxDonate` (`PictureBox`, `Dock=Fill`, `BackgroundImage=DonateBadge`, `BackgroundImageLayout=Zoom`, `Cursor=Hand`, `MinimumSize 90×35`) — clickable donate badge image, opens `DonationUrl` (`https://opencollective.com/gitextensions`) in the browser.
- **Key named controls:** `lblText`, `pbxDonate`, `tableLayoutPanel`.
- **Behavior/layout notes:** No OK/Close button — closed via system close button; single click target is the donate badge image.

### 7. GotoUserManualControl & HelpImageDisplayUserControl

#### GotoUserManualControl (`GitUI/UserControls/GotoUserManualControl.cs` + `.Designer.cs` + `.resx`)
- **Purpose:** A small inline "Help" link+icon widget embedded in various settings/feature panels, linking to a specific user-manual section/anchor.
- **Layout structure:** `flowLayoutPanel1` (`Dock=Fill`, default LeftToRight flow) containing:
  - `pictureBoxHelpIcon` (`PictureBox`, `Anchor=Left`, `Size 16×16`, `SizeMode=AutoSize`, `Image=GotoManual`) — help/question-mark icon.
  - `linkLabelHelp` (`LinkLabel`, `Anchor=Left`, `AutoSize`, text "Help").
  - Control itself: `AutoSize=true`, `MinimumSize = 70×20`, `Size = 70×20` — a tiny fixed-footprint composite control meant to sit next to other settings.
- **Key named controls:** `pictureBoxHelpIcon`, `linkLabelHelp`, `toolTip1` (shared tooltip for both icon and link, showing "Read more about this feature at {url}").
- **Behavior/layout notes:** `ManualSectionAnchorName` and `ManualSectionSubfolder` properties compute the target URL via `UserManual.UserManual.UrlFor(...)`; clicking the link (or hovering, via tooltip) opens that URL in the default browser (`OsShellUtil.OpenUrlInDefaultBrowser`). Tooltip text updates lazily once the control has loaded and both properties are set (guarded by `_isLoaded` to avoid firing during `InitializeComponent`).

#### HelpImageDisplayUserControl (`GitUI/UserControls/HelpImageDisplayUserControl.cs` + `.Designer.cs` + `.resx`, namespace `GitUI.Help`)
- **Purpose:** An expandable/collapsible inline help-image panel — shows a "Show help" button when collapsed, and an explanatory image (optionally swapping to a second image on hover) plus a "Hide help" link when expanded. Used to embed contextual illustrations (e.g. diagrams of fast-forward vs. merge) next to settings/dialog controls.
- **Layout structure:** `tableLayoutPanel1` (`Dock=Fill`, 1 column, 3 rows: auto / `Absolute 20px` / `Percent 100%` / `Absolute 20px` — 4 row styles defined for a 3-row grid), containing:
  - `flowLayoutPanel1` (row 0, `Anchor=all sides`, `AutoSize`) with `linkLabelShowHelp` (hidden by default, text "Show\r\nhelp"), `buttonShowHelp` (visible by default when collapsed — `AutoSize`, image = `Information` icon, `Size 26×26`, no text, only icon), `linkLabelHide` ("Hide help", hidden until expanded).
  - `labelHoverText` (row 1, `Anchor=all sides`, `AutoSize`) — optional caption shown only when `IsOnHoverShowImage2 = true` and control is expanded.
  - `pictureBox1` (row 2, `Dock=Fill`, `BackColor=Window`, `SizeMode=AutoSize`, hidden until expanded) — displays `Image1` normally, swaps to `Image2` on `MouseEnter`/reverts on `MouseLeave` if hover-swap mode is enabled.
  - Control: `AutoSizeMode=GrowAndShrink`, `MinimumSize = 50×150`.
- **Key named controls:** `buttonShowHelp` (expand trigger, icon button — chosen over a link because it has constant width across languages, per code comment), `linkLabelShowHelp` (alternate expand trigger, currently unused/hidden), `linkLabelHide` (collapse trigger), `pictureBox1` (help image), `labelHoverText` (hover caption), `tableLayoutPanel1`, `flowLayoutPanel1`.
- **Behavior/layout notes:** `IsExpanded` toggles visibility of the button vs. (hide-link + image + hover caption) and triggers `UpdateControlSize()`, which computes the control's pixel size from the max of `Image1`/`Image2` dimensions plus fixed padding for the link row, persisting the expanded/collapsed state per-instance in `AppSettings` keyed by `UniqueIsExpandedSettingsId` (`"HelpIsExpanded" + id`). When expanding/collapsing, it actively resizes not just itself but also compensates the **parent form's** `Size`/`MinimumSize` so the form grows/shrinks in step with the control (special-cased logic in `UpdateControlSize`, `HelpImageDisplayUserControl.cs:180-212`).

### 8. Small reusable inline widgets

#### WatermarkComboBox (`GitUI/UserControls/WatermarkComboBox.cs`) — no Designer/resx (plain code-only `ComboBox` subclass)
- **Description:** A `[ToolboxItem(true)]` sealed `ComboBox` subclass adding built-in placeholder/watermark text. When empty and unfocused, it displays the `Watermark` string in italic font + `SystemColors.GrayText` foreground (swapped back to the original font/color on focus or when real text is present). No child controls — behavior is achieved purely by intercepting `OnEnter`/`OnLeave`/`OnTextChanged`/`OnCreateControl` and swapping `Font`/`ForeColor`/`base.Text` under an event-suppression flag (`_suppressEvents`) so watermark toggling doesn't fire spurious `TextChanged` events to consumers. Exposed `Text` getter returns `""` whenever the watermark is currently showing (so callers never see the placeholder string as real input).

#### PasswordInput (`GitUI/UserControls/PasswordInput.cs` + `.Designer.cs`) — composite widget
- **Layout:** `TableLayoutPanel` (`Dock=Top`, `AutoSize`, 3 columns: `Percent 100%` / auto / auto), row 0:
  - `Password` (`TextBox`, `Dock=Fill`, `MinimumSize 100×23`, `UseSystemPasswordChar=true`, `AllowDrop=true`) — the masked text entry, stretches to fill available width.
  - `ShowPassword` (`Button`, fixed `Size 25×25`, icon-only, image = `EyeClosed`/`EyeOpened` toggling on click) — reveals/hides the typed password by flipping `UseSystemPasswordChar`.
  - `SendInput` (`Button`, `AutoSize`, text "Send input") — raises `PasswordEntered` event with the current text and clears the box.
- **Behavior notes:** Supports drag-and-drop of text onto the password box (computing the correct caret drop position via a workaround for a `GetCharIndexFromPosition` bug). While focused, temporarily overrides the parent form's `AcceptButton` to `SendInput` so pressing Enter submits the password, restoring the original `AcceptButton` on blur.

#### CaseSensitiveComboBox (`GitUI/UserControls/CaseSensitiveComboBox.cs`) — no Designer/resx
- **Description:** A `ComboBox` subclass that fixes the built-in `AutoCompleteMode.SuggestAppend` behavior to be case-sensitive/exact-match aware (`FindStringExactCase`), overriding `OnValidating`/`OnTextChanged` to control when autocomplete selection/highlighting is applied, so the widget's visible appearance is identical to a stock combo box — the modification is purely behavioral (matching/selection logic), not visual layout.

#### FolderBrowserButton (`GitUI/UserControls/FolderBrowserButton.cs` + `.Designer.cs`) — composite widget
- **Layout:** Single `buttonBrowse` (`Button`, `Dock=Fill`, `AutoSize`, `MinimumSize 100×25`, image = `BrowseFileExplorer`, `ImageAlign=MiddleLeft`, text "&Browse..."), filling the entire control (`FolderBrowserButton` itself defaults to `Size 100×25`). In effect it's a **single Browse... button whose entire surface is the control** (no separate textbox lives inside this control — it is meant to sit next to an external `PathShowingControl`, typically a TextBox elsewhere in the parent form).
- **Behavior notes:** `PathShowingControl` property references an external control (e.g. a sibling TextBox) whose `.Text` is used both as the pre-selected folder (getter) and as the destination for the user-chosen path (setter) when `buttonBrowse_Click` invokes `ShowFolderBrowserDialogWithPreselectedPath`, which resolves the current path via `DirectoryInfo` (falling back to the raw string if that throws) and opens the OS folder picker via `OsShellUtil.PickFolder`.


---

## Part 10: Embedded Console/Terminal, Output History Panel, Generic Widgets

### 1. ConsoleEmulation/

#### Overview: hosting model

The embedded console is **not** a plain-text scrollback buffer by default — Git Extensions supports two distinct native-terminal-hosting strategies (ConEmu and Mintty), selectable at runtime, plus a plain-text fallback (RichTextBox) used when console emulation is disabled or unsupported. Everything is abstracted behind `IConsoleEmulator` / `IConsoleCommandRunner` / `IConsoleShellRunner`, chosen by `ConsoleEmulatorsRegistry`.

#### IConsoleEmulatorsRegistry / ConsoleEmulatorsRegistry (`ConsoleEmulation/IConsoleEmulatorsRegistry.cs`, `ConsoleEmulatorsRegistry.cs`)
- **Kind:** helper/factory class, no UI itself.
- **Layout structure:** N/A.
- **Behavior notes:** Central factory that decides, based on `AppSettings`-backed `ISetting<bool> useConsoleEmulation` and `ISetting<string> consoleEmulatorName`, which concrete emulator (`ConEmuConsoleEmulator`, `MinttyConsoleEmulator`) or the `PlainTextConsoleCommandRunner` fallback to instantiate. `CreateCommandController()` builds the panel embedded in command-progress dialogs; `CreateShellRunner()` builds the interactive terminal tab in the repository browser (returns `null` if no shell-capable emulator is available/enabled). Resolves theme/font settings via `ResolveSettings`.

#### IConsoleEmulator / IConsoleCommandRunner / IConsoleShellRunner (interfaces)
- **Kind:** pure interfaces — no visual layout, define the contract implemented by ConEmu/Mintty/PlainText backends.
- `IConsoleEmulator` (`IConsoleEmulator.cs`): `Name`, `DisplayName`, `IsSupportedInCurrentEnvironment`, `AvailableThemes`, `DefaultTheme`, factory methods `CreateCommandRunner`/`CreateShellRunner`.
- `IConsoleCommandRunner` (`IConsoleCommandRunner.cs`): exposes `Control Control` (the WinForms control to dock into a host panel), `StartCommand`, `WriteCommandProcessInput`, `KillCommandProcess`, `ResetConsole`, and output/exit/termination events.
- `IConsoleShellRunner` (`IConsoleShellRunner.cs`): exposes `Control Control` for the terminal tab, `StartShell`, `ChangeWorkingDirectory`, `FocusTerminal`, `IsShellRunning`.
- `ConsoleEmulatorSettings` (`ConsoleEmulatorSettings.cs`): a `record(Theme, Font)` — pure data, no UI.
- `ConsoleOutputEventArgs` / `ConsoleProcessExitEventArgs` (`ConsoleOutputEventArgs.cs`, `ConsoleProcessExitEventArgs.cs`): plain `EventArgs` payload classes (output text line / process exit code) — no visual layout, support the runners above.

#### ConEmu backend — embedded native console window (ConEmu-style hosting)

##### ConEmuConsoleEmulator (`ConsoleEmulation/ConEmu/ConEmuConsoleEmulator.cs`)
- **Kind:** emulator descriptor/factory, no UI.
- **Behavior notes:** `Name = "conemu"`, Windows-only (`IsSupportedInCurrentEnvironment => OperatingSystem.IsWindows()`). Exposes a large hard-coded list of ~26 ConEmu color-scheme names as `AvailableThemes` (`<Solarized>`, `<Monokai>`, `<xterm>`, `<Tomorrow Night>`, etc.). Falls back to `<Tomorrow Night>` (dark) or `<Tomorrow>` (light) based on `Application.IsDarkModeEnabled` when no theme is configured. Default font `Consolas 12pt`.

##### ConEmuConsoleCommandRunner (`ConsoleEmulation/ConEmu/ConEmuConsoleCommandRunner.cs`)
- **Kind:** embedded terminal — hosts a **native ConEmu console window** inside the WinForms tree (true ConEmu-style hosting via the `ConEmu.WinForms` NuGet package's `ConEmuControl`).
- **Layout structure:** `ConEmuConsoleCommandRunner : ContainerControl` → single child `Panel _panel { Dock = DockStyle.Fill, BorderStyle = None }` → inside that, a `ConEmuControl _terminal { Dock = DockStyle.Fill, IsStatusbarVisible = false }` is created fresh on each `ResetConsole()` call (old terminal control is removed/disposed and a new one added). No toolbar and no tab strip in this control — it's a single-shot command runner meant to be embedded as the "console output" pane of a command-progress dialog (e.g. push/pull/commit progress forms), not a multi-tab terminal.
- **Key named controls/roles:** `_panel` (fill container), `_terminal` (`ConEmuControl`, the actual embedded terminal surface).
- **Behavior notes:** `StartCommand` builds a `ConEmuStartInfo` with `ConsoleProcessCommandLine`, echoes the command line into the console, wires `AnsiStreamChunkReceivedEventSink` through `ConsoleCommandLineOutputProcessor` (a nested partial class that filters out the echoed command line and de-chunks ANSI output into line events fired as `CommandOutputReceived`). Writes `"Done"` to the console on process exit. `KillCommandProcess` sends Ctrl+C (`SendControlCAsync`) to the running ConEmu session. `WriteConsoleOutput`/`WriteCommandProcessInput` write directly into the ConEmu session's I/O streams (`WriteOutputTextAsync`/`WriteInputTextAsync`).

##### ConEmuConsoleShellRunner (`ConsoleEmulation/ConEmu/ConEmuConsoleShellRunner.cs`)
- **Kind:** embedded terminal — interactive shell tab hosted in a native ConEmu window, used by the repository browser's terminal tab.
- **Layout structure:** wraps a single persistent `ConEmuControl _conEmu { Dock = DockStyle.Fill, IsStatusbarVisible = false }` exposed as `Control`. No toolbar/tab strip of its own — the tab strip (if any) lives in the parent form hosting this control (e.g. the browse window's terminal tab page), not in this class.
- **Behavior notes:** `StartShell(workDir)` launches the configured shell (`AppSettings.ConEmuTerminal`) via `IShellProvider`; if already running it just calls `FocusTerminal()`. `ChangeWorkingDirectory` sends shell-specific `cd`-equivalent keystrokes through ConEmu "GuiMacro" key-injection (special-cased for Bash: Ctrl+A/Ctrl+K to clear line first). Shows a `MessageBoxes.ShowError` in DEBUG builds if ConEmu is missing.

#### Mintty backend — native mintty.exe window reparented into the panel

##### MinttyConsoleEmulator (`ConsoleEmulation/Mintty/MinttyConsoleEmulator.cs`)
- **Kind:** emulator descriptor/factory, no UI.
- **Behavior notes:** `Name = "mintty"`. `IsSupportedInCurrentEnvironment` requires locating both `usr\bin\mintty.exe` and `bash.exe` via `PathUtil.TryFindShellPath` (i.e., only available when Git-for-Windows' Git Bash/MSYS2 environment is present). `AvailableThemes` are discovered dynamically by enumerating files under `<mintty-dir>\..\share\mintty\themes`. Preferred default theme is `"monokai-dimmed"` if present.

##### MinttyControl (`ConsoleEmulation/Mintty/MinttyControl.cs`)
- **Kind:** embedded terminal — genuine **native window embedding**: launches `mintty.exe` as a separate hidden-window process (`--window hide`), waits for its window handle via `NativeMethods.FindMinttyWindowForProcess`, strips its window chrome (`WS_CAPTION`/`WS_THICKFRAME`/`WS_BORDER` removed, `WS_CHILD` added, extended styles cleaned to `WS_EX_TOOLWINDOW`), then `SetParent`s the mintty HWND directly into this `Panel`'s HWND and resizes it with `SetWindowPos`. This is conceptually identical to ConEmu-style hosting but implemented by hand against a real OS-level console emulator rather than a wrapper library.
- **Layout structure:** `MinttyControl : Panel`. Sets `ControlStyles.Selectable = true` so it can receive focus and forward it to the embedded mintty HWND (`OnGotFocus` calls `NativeMethods.FocusWindowWithAttachedInput`). `OnResize` posts an async `SetWindowPos` to keep the embedded native window filling the panel. No toolbar/tab strip — one `MinttyControl` = one embedded shell surface.
- **Key named controls/roles:** the panel itself (native window's parent); `_runningSession` (`MinttySession`, tracks the mintty process + window handle).
- **Behavior notes / fallback UI:** If embedding the native window fails (`ShowEmbedFailure`), the class builds a small fallback UI **in code** (no Designer/resx): a `TableLayoutPanel { Dock = Fill, RowCount = 2 }` with an `errorLabel` (`Label { Dock = Fill, TextAlign = MiddleCenter, ForeColor = GrayText }` showing the exception message) stacked above a `showButton` (`Button { Text = "Show mintty window externally", AutoSize, Anchor = None }`) that unhides mintty's real top-level window via `ShowWindow(SW_SHOWNORMAL)` so the user can still see the running command. Job-object handling (`NativeMethods.CreateKillOnCloseJob`) ensures the mintty child process (and any git process it spawns) is killed when the control is disposed.

##### MinttyCommandRunner (`ConsoleEmulation/Mintty/MinttyCommandRunner.cs`)
- **Kind:** embedded terminal — command-progress runner analogous to `ConEmuConsoleCommandRunner` but backed by Mintty.
- **Layout structure:** `_panel = new Panel { Dock = DockStyle.Fill, BorderStyle = None }`, with a `MinttyControl _terminal { Dock = DockStyle.Fill }` created/replaced on each `ResetConsole()`. No toolbar/tab strip.
- **Behavior notes:** Strips ANSI escape codes from output lines via a `GeneratedRegex` before raising `CommandOutputReceived`. Wires `MinttyStartInfo` callbacks (`ProcessExitedCallback`, `ConsoleClosedCallback`, `AnsiOutputLineCallback`) that marshal back onto the UI thread via `Control.InvokeAndForget`.

##### MinttyShellRunner (`ConsoleEmulation/Mintty/MinttyShellRunner.cs`)
- **Kind:** embedded terminal — interactive shell tab counterpart to `ConEmuConsoleShellRunner`.
- **Layout structure:** wraps one `MinttyControl _control { Dock = DockStyle.Fill }` as `Control`.
- **Behavior notes:** `ChangeWorkingDirectory` sends a literal `cd "<posix-path>"` command string via `SendConsoleInput` (Win32 `WM_CHAR`/`WM_KEYDOWN` posts into the mintty HWND) prefixed with `\x1\xb` (clear-line control sequence). `StartShell` delegates to `MinttyControl.StartInteractiveShell`.

##### MinttySession / MinttyConsoleRuntime / MinttyStartInfo / NativeMethods (`MinttySession.cs`, `MinttyConsoleRuntime.cs`, `MinttyStartInfo.cs`, `NativeMethods.cs`)
- **Kind:** no visual layout — pure process/session/state and P/Invoke helper classes supporting `MinttyControl` above.
- `MinttySession`: tracks the spawned process, window handle, exit state, `Kill()`.
- `MinttyConsoleRuntime`: builds the bash bootstrap command line / `CommandLaunchParams` (env vars, command string) used to run one-shot commands inside mintty.
- `MinttyStartInfo`: plain data holder (`ConsoleProcessCommandLine`, `StartupDirectory`, `EnvironmentVariables`, exit/closed/output callbacks, `ProcessOperation`).
- `NativeMethods`: Win32 interop wrappers (`FindMinttyWindowForProcess`, `FocusWindowWithAttachedInput`, `IsWindowResponsive`, `CreateKillOnCloseJob`, `EnumerateProcessWindows`, message constants).

#### PlainText backend — scrollback-buffer fallback (no native terminal)

##### PlainTextConsoleCommandRunner (`ConsoleEmulation/PlainText/PlainTextConsoleCommandRunner.cs`)
- **Kind:** output panel — **not** an embedded terminal; a simple read-only scrollback text buffer used when console emulation is disabled/unsupported.
- **Layout structure:** `PlainTextConsoleCommandRunner : ContainerControl` containing a single `RichTextBox _editbox { Dock = DockStyle.Fill, BorderStyle = FixedSingle, ReadOnly = true, Font = AppSettings.MonospaceFont, BackColor = theme-aware (EditorBackground in dark mode / SystemColors.Info in light) }`. No toolbar, no tabs — output is appended as plain text and auto-scrolled to the caret (`ScrollToCaret()`).
- **Key named controls/roles:** `_editbox` (the only visible control). `ProcessOutputThrottle` (nested class) batches process output through a `System.Windows.Forms.Timer` (1 ms then 100 ms interval) to avoid flooding the UI thread with per-line updates.
- **Behavior notes:** Spawns the target process directly (`Process` with `RedirectStandardOutput/Error/Input = true`), forwards stdout/stderr lines as `CommandOutputReceived`, appends echoed command line + `"Done"` marker text to the box. Clicking a hyperlink in the output (`editbox_LinkClicked`) opens it via `OsShellUtil.OpenUrlInDefaultBrowser`. `ConsoleHostTerminated` event exists only to satisfy the interface (never fires — editbox output has no independent "host").

##### PlainTextConsoleEmulatorsRegistry / IPlainTextConsoleCommandRunner (`PlainTextConsoleEmulatorsRegistry.cs`, `IPlainTextConsoleCommandRunner.cs`)
- **Kind:** no visual layout — singleton registry (`AvailableConsoleEmulators` always empty; `CreateShellRunner()` returns `null`, meaning plain-text mode never offers an interactive shell tab) and a marker interface adding `WriteOutputText(string)` to `IConsoleCommandRunner`.

**Summary of hosting model:** Git Extensions embeds a *real* native terminal (ConEmu wrapper library, or a hand-reparented mintty.exe window) as its primary "console emulation" experience — this is genuine ConEmu-style hosting, not a custom-drawn terminal. Both backends dock a single terminal surface (`Fill`) into a plain `Panel` with **no toolbar and no tab strip** of their own; any "new tab"/multiple-shells UI, if present, is owned by whatever parent hosts `IConsoleShellRunner.Control` (outside this folder) — this folder only provides one terminal surface per runner instance. When no embedded terminal is available/enabled, the plain-text `RichTextBox` scrollback buffer is used instead, again with no toolbar/tabs.

---

### 2. BuildServerIntegration / CommandsDialogs helpers

#### BuildServerWatcher (`BuildServerIntegration/BuildServerWatcher.cs`)
- **Kind:** helper/service class — no visual layout of its own.
- **Behavior notes:** Polls the configured CI/build server adapter (via Rx `IObservable<BuildInfo>` pipelines with `ShortPollInterval`=10s/`LongPollInterval`=120s) and pushes results into the revision grid through `BuildStatusColumnProvider ColumnProvider` (`BuildServerWatcher.cs:44,54`), which owns an actual `DataGridView` column (`ColumnProvider.Column.Visible`/`.Width`, `BuildServerWatcher.cs:78-83`) shown/hidden per `AppSettings.ShowBuildStatusIconColumn`/`ShowBuildStatusTextColumn`, with icon-only width scaled via `DpiUtil.Scale(16)`. `GetBuildServerCredentials` reads/writes DPAPI-protected isolated-storage credentials (guest/basic/bearer). No Designer/resx — pure logic feeding the `RevisionGridControl`/`RevisionDataGridView` columns described elsewhere.

#### BuildReportTabPageExtension (`CommandsDialogs/BuildReportTabPageExtension.cs`)
- **Kind:** dynamic tab-page injector for a host `TabControl` (e.g. the commit-info/revision-details tab strip) — adds/removes a "Build report" tab on the fly.
- **Layout structure:** Owns a `TabPage? _buildReportTabPage` (created lazily via `CreateBuildReportTabPage`, `Padding(3)`, `Text = caption`, `UseVisualStyleBackColor = true`) added to/removed from the passed-in `_tabControl.Controls`. Inside the tab page, exactly one of two contents is shown at a time:
  - a `WebBrowserControl _buildReportWebBrowser { Dock = DockStyle.Fill }` (embeds the CI server's HTML report inline), or
  - a `LinkLabel _openReportLink { AutoSize = false, TextAlign = MiddleCenter, Dock = DockStyle.Fill, Font = 16pt }` reading "Open report" (when the CI provider disallows in-tab embedding — `revision.BuildStatus.ShowInBuildReportTab == false`), which opens the URL in the default browser on click.
- **Key named controls/roles:** `_buildReportTabPage`, `_buildReportWebBrowser`, `_openReportLink`, exposed publicly as `Control` (for focusing).
- **Behavior notes:** Downloads and caches the report page's favicon (`DetermineFavIconUrl`/`DownloadRemoteImageFileAsync`) and assigns it as the tab page's 16×16 `ImageIndex` in the host `TabControl.ImageList`, invalidating the tab strip to repaint. Tab is added/removed dynamically as the selected revision's `BuildStatus` changes (`FillBuildReport`, `RevisionPropertyChanged`).

#### DataGridViewCheckBoxHeaderCell (`CommandsDialogs/DataGridViewCheckBoxHeaderCell.cs`)
- **Kind:** generic widget — custom `DataGridViewColumnHeaderCell` that renders a tri-state checkbox glyph in a column header (a "select all / select none / mixed" header checkbox), attached via `AttachTo(DataGridViewCheckBoxColumn)`.
- **Layout structure:** No independent container — it paints directly into the owning `DataGridView`'s header cell bounds. `Paint()` computes `_checkBoxArea` centered in `cellBounds` using `CheckBoxRenderer.GetGlyphSize`/`DrawCheckBox`.
- **Behavior notes:** Tracks aggregate check state of the whole `DataGridViewCheckBoxColumn` (`CheckState.Checked/Unchecked/Indeterminate`) by scanning `Cells`. `OnMouseClick` inside `_checkBoxArea` toggles all rows' checkbox cells at once (bulk check/uncheck), guarding against `CurrentCellDirtyStateChanged` reentrancy via `_selfChanging`.

#### EnvironmentInfo (`CommandsDialogs/EnvironmentInfo.cs` + `.Designer.cs` + `.resx`)
- **Kind:** generic widget — small "about/diagnostics" `UserControl` used e.g. in the About dialog to show environment details with a copy button.
- **Layout structure:** `EnvironmentInfo : UserControl`, `AutoSize = true`, `AutoSizeMode = GrowAndShrink`. Root `Controls` (top to bottom): `lblSeparatorTop` (`Label { BorderStyle = Fixed3D, Dock = Top, Size(165,2) }`) → `tableLayoutPanel1` (`Dock = Fill`, `AutoSize`, 2 columns [`Percent 100`, auto], 1 row, `Padding(0,8,0,8)`) → `lblSeparatorBottom` (`Label { BorderStyle = Fixed3D, Dock = Bottom, Size(165,2) }`). Inside `tableLayoutPanel1`: column 0 = `environmentIssueInfo` (`Label { AutoSize, Dock = Fill }`, multi-line text listing GitExtensions/Git/OS/.NET versions); column 1 = `copyButton` (`Button { Anchor = Top|Right, Size(25,26), Image = Properties.Images.CopyToClipboard }`).
- **Key named controls/roles:** `environmentIssueInfo` (Label showing version info text), `copyButton` (icon-only copy button), `ToolTip? ToolTip` (settable externally via `SetCopyButtonTooltip`).
- **Behavior notes:** `copyButton_Click` calls `UserEnvironmentInformation.CopyInformation()` to put the environment text on the clipboard; in designer/unit-test mode it seeds fake version data via `UserEnvironmentInformation.Initialise`.

---

### 3. UserControls — TreeView/ListView infrastructure

#### MultiSelectTreeView (`UserControls/MultiSelectTreeView.cs`)
- **Kind:** generic widget — `TreeView` subclass (of `NativeTreeView`) adding Explorer-style multi-selection (Ctrl/Shift-click, Shift range-select) which stock WinForms `TreeView` doesn't support natively.
- **Layout structure:** No new container; it is a drop-in `TreeView` replacement used wherever the app needs a multi-select tree (e.g. commit file trees). Renders selection highlighting itself via `Invalidate()` calls rather than delegating to the base single-selection model.
- **Key named controls/roles:** exposes `FocusedNode`, new `SelectedNode` (setter only — enforces single-selection semantics when set externally), `SelectedNodes` (`IReadOnlySet<TreeNode>`), `SetSelectedNodes`, event `SelectedNodesChanged`.
- **Behavior notes:** Overrides `OnMouseDown`/`OnMouseUp`/`OnAfterSelect`/`OnBeforeSelect` to implement: click = single select, Ctrl+click = toggle in set, Shift+click = range select from `_multiselectionStartNode`, clicking a "root icon" (when `ShowRootLines == false`) expands/collapses instead of selecting. New `BeginUpdate`/`EndUpdate` wrap `SuspendLayout`/`ResumeLayout` around the base update-suspend counter.

#### NativeTreeView (`UserControls/NativeTreeView.cs`)
- **Kind:** generic widget — base `TreeView` subclass providing double-buffering and OS look/feel + shift-mousewheel horizontal scroll.
- **Layout structure:** N/A (behavioral subclass only).
- **Behavior notes:** `DoubleBuffered = true` in the constructor. `CreateHandle` applies Explorer visual-style theming (`SetWindowTheme(Handle, "explorer", null)`) when not in dark mode. `WndProc` intercepts `WM_MOUSEWHEEL` with Shift held and `WM_MOUSEHWHEEL` to scroll the tree horizontally via synthetic `WM_HSCROLL` messages.

#### NativeTreeViewDoubleClickDecorator (`UserControls/NativeTreeViewDoubleClickDecorator.cs`)
- **Kind:** no visual layout — behavioral decorator attached to an existing `NativeTreeView` instance.
- **Behavior notes:** Detects genuine double-clicks (within 200 ms) on a tree node body (excluding the plus/minus glyph, via `TreeViewHitTestLocations.PlusMinus`) and raises `BeforeDoubleClickExpandCollapse` so callers can cancel the default expand/collapse behavior on double-click (e.g. to instead open/diff the item).

#### NativeTreeViewExplorerNavigationDecorator (`UserControls/NativeTreeViewExplorerNavigationDecorator.cs`)
- **Kind:** no visual layout — behavioral decorator.
- **Behavior notes:** Implements Explorer-style keyboard navigation semantics: arrow keys move the highlight without firing a "real" selection (`AfterSelect` suppressed for 500 ms after an arrow key), while Space/Enter or a mouse click forces a genuine `AfterSelect`. Wraps `KeyDown`/`PreviewKeyDown`/`AfterSelect`/`NodeMouseClick` of the wrapped `NativeTreeView`.

#### TreeViewExtensions (`UserControls/TreeViewExtensions.cs`)
- **Kind:** no visual layout — static extension-method helper library for `TreeView`/`TreeNode`.
- **Behavior notes:** `EnsureVerticallyVisible` (scrolls a node into view then resets horizontal scroll to 0 via `ScrollLeftMost`), `ExpandTopDownTo` (expands all ancestors of a node top-down), `GetExpandedNodesState`/`RestoreExpandedNodesState` (persist/restore expand state keyed by `Name`-based full path rather than `Text`, so renaming a node's display text doesn't lose its expand state), `GetFullNamePath`/`GetNodeFromPath`, `Items()` (flatten a tree/subtree into an `IEnumerable<TreeNode>`), `ItemTags<T>`/`SelectedItemTags<T>` (pull typed `Tag` payloads off nodes).

#### NativeListView (`UserControls/NativeListView.cs`)
- **Kind:** generic widget — base `ListView` subclass paralleling `NativeTreeView`.
- **Behavior notes:** `DoubleBuffered = true`; applies Explorer visual-style theming in `CreateHandle` (skipped in dark mode); raises a custom `Scroll` event (`ScrollEventHandler`) synthesized from `WM_VSCROLL`/`WM_MOUSEWHEEL`/`WM_KEYDOWN` (arrow/page/home/end keys) so callers can react to scrolling without a native scrollbar event. Exposes static `BeginCreateHandle`/`EndCreateHandle` events for hooking handle creation app-wide.

#### ListViewGroupHitInfo (`UserControls/ListViewGroupHitInfo.cs`)
- **Kind:** no visual layout — plain data class (`Group`, `IsCollapseButton`, `Location`) describing a hit-test result against a `ListViewGroup`'s header/collapse-button, supports custom group-header click handling (probably paired with `NativeListView`/group hit-testing elsewhere).

#### ListViewGroupMouseEventArgs (`UserControls/ListViewGroupMouseEventArgs.cs`)
- **Kind:** no visual layout — `MouseEventArgs` subclass carrying a `ListViewGroupHitInfo` and a `Handled` flag; event payload for group-header mouse interactions (e.g. click-to-collapse group headers) — supports `NativeListView`/`ListViewGroupHitInfo` above.

---

### 4. OutputHistoryControl — git command output history panel

The "git command output history" widget is a **single reusable control** (`OutputHistoryControl`) that can be hosted in two different layouts by two different controller classes: as a **collapsible bottom split-panel** (`OutputHistoryPanelController`) or as a **tab page** inside an existing tab strip (`OutputHistoryTabController`). Both share the common wiring in `OutputHistoryControllerBase`.

#### OutputHistoryControl (`UserControls/OutputHistoryControl.cs` + `.Designer.cs` + `.resx`)
- **Kind:** output panel — read-only scrollback view of aggregated git command output history.
- **Layout structure:** `OutputHistoryControl : GitExtensionsControl`. Single child control `TextBox` (a `RichTextBox`) with `Anchor = Top|Bottom|Left|Right` (fills by anchor rather than Dock), `ReadOnly = true`, `WordWrap = false`, `Margin = 0`, default designer `Size(200,100)` (resized by whichever controller hosts it). Font set at runtime to `AppSettings.FixedWidthFont`.
- **Toolbar contents:** No toolbar strip; instead a **right-click context menu** (`TextBoxContextMenuStrip`, a `ContextMenuStrip`) with two items: `tsmiCopy` ("&Copy", shortcut Ctrl+C) and `tsmiClear` ("C&lear").
- **Key named controls/roles:** `TextBox` (internal `RichTextBox`), `TextBoxContextMenuStrip`, `tsmiCopy`, `tsmiClear` (all `internal` so controller classes can wire click handlers).
- **Behavior notes:** Purely presentational; all history-fetching/update logic lives in the controller classes below.

#### OutputHistoryControllerBase (`UserControls/OutputHistoryControllerBase.cs`)
- **Kind:** no visual layout of its own — abstract base wiring shared by the panel/tab controllers.
- **Behavior notes:** Subscribes to `IOutputHistoryProvider.HistoryChanged` and repaints `_textBox.Text` with the full accumulated history string (scrolling to the end on each update). Wires `tsmiClear.Click` → `_outputHistoryProvider.ClearHistory()`, `tsmiCopy.Click` → copy selection-or-all text to clipboard, and `LinkClicked` → open URL in default browser. Declares abstract `FocusAndToggleIfPanel()` for subclasses to implement "show/focus me" behavior appropriate to their layout.

#### OutputHistoryPanelController (`UserControls/OutputHistoryPanelController.cs`)
- **Kind:** output panel — implements the **dockable bottom panel** variant: a single `OutputHistoryControl` overlaid at the bottom of a `SplitContainer`-based layout (not itself a `SplitContainer.Panel2` child, but a free-floating control positioned via `SetBounds` to visually sit over/within the split layout, matching the width of the vertical split's right column).
- **Layout structure:** Coordinates three existing `SplitContainer`s from the host form (`_verticalSplitContainer1`, `_verticalSplitContainer2`, `_horizontalSplitContainer`) plus a `parent` container. The control is added to `parent.Controls` at z-index 0 and manually positioned (`_outputHistoryControl.SetBounds(margin, parent.Height - height - offset - margin, width, height)`) to track `_verticalSplitContainer1.Panel2`'s height/width, with `margin = 6`, symmetric `offset = 1` padding. A `Timer` (`Interval = 25`, debounced via `Invalidated`/`VisibleChanged`/`SplitterMoved` handlers) re-syncs the bounds whenever the surrounding split containers resize or become visible.
- **Toolbar contents:** none beyond the shared context menu inherited from `OutputHistoryControl`.
- **Behavior notes:** Visibility toggled by `AppSettings.OutputHistoryPanelVisible`; `FocusAndToggleIfPanel()` flips this setting, collapses/expands `_verticalSplitContainer1.Panel2Collapsed`, and (when shown) sets keyboard focus into the text box (`_textBox.FindForm().ActiveControl = _textBox`). If the output-history feature is disabled (`!outputHistoryProvider.Enabled`), both split containers' Panel2 are permanently collapsed and the control is never added.

#### OutputHistoryTabController (`UserControls/OutputHistoryTabController.cs`)
- **Kind:** output panel — implements the **tab-per-history** variant: adds a dedicated `TabPage` named `"OutputHistoryTab"` to an existing `TabControl`, containing one `OutputHistoryControl` docked `Fill`.
- **Layout structure:** `_tabPage = new TabPage { Text = tabCaption, Name = "OutputHistoryTab" }`; `outputHistoryControl.Dock = DockStyle.Fill`; added via `parent.TabPages.Add(_tabPage)`. Tab icon set via `_tabPage.ImageKey = nameof(Images.GitCommandLog)`.
- **Behavior notes:** `FocusAndToggleIfPanel()` selects this tab (`((TabControl)_tabPage.Parent).SelectedTab = _tabPage`) and focuses the embedded control. If the feature is disabled, `_tabPage` is never created and the method returns `false`.

**Answering the framing question:** it is **not** literally "a list of past commands each with tabs" — it is a single continuously-appended scrollback transcript of all git command output (`IOutputHistoryProvider.History`), presented either as a collapsible bottom overlay panel synced to the main window's split-container geometry, or as one tab page in a pre-existing tab strip, depending on which controller the host form instantiates.

---

### 5. Generic widgets and helper classes

#### TextBoxEx (`UserControls/TextBoxEx.cs`)
- **Kind:** generic widget — `TextBox` subclass with a custom-drawn colored border reacting to hover/focus state (used where a `FixedSingle`-bordered textbox needs Explorer/VS-style focus coloring instead of the flat OS border).
- **Layout structure:** No container change — single control, `OptimizedDoubleBuffer` style set.
- **Key named controls/roles:** exposes `BorderDefaultColor` (default `WindowFrame`), `BorderHoveredColor` (default `Highlight`), `BorderFocusedColor` (default `HotTrack`).
- **Behavior notes:** Intercepts `WM_NCPAINT`/`WM_PAINT` to draw a custom border in the color matching current state (focused > hovered > default) using `ControlPaint.DrawBorder` on a `GetWindowDC` device context; tracks hover via `WM_NCMOUSEHOVER`/`WM_MOUSEHOVER`/`WM_MOUSELEAVE`. Only active when `BorderStyle == FixedSingle`.

#### TextBoxSilencer (`UserControls/TextBoxSilencer.cs`)
- **Kind:** no visual layout — behavioral attachment to a `RichTextBox` (not a control itself).
- **Behavior notes:** Suppresses the Windows "invalid input" ding sound that plays when pressing navigation keys (Home/End/Arrow/PageUp/PageDown) at a buffer boundary where the caret can't actually move further, by setting `KeyEventArgs.Handled = true` in those specific boundary cases.

#### AccessibleDataGridViewTextBoxCell (`UserControls/AccessibleDataGridViewTextBoxCell.cs`)
- **Kind:** generic widget (accessibility helper) — `DataGridViewTextBoxCell` subclass.
- **Behavior notes:** Overrides `CreateAccessibilityInstance` to return an accessible object whose `Name` is forced to empty string, suppressing the redundant screen-reader announcement of "Message Row nnn" since row/column are already exposed via other accessibility properties. No visual change — purely for assistive technology.

#### EnterEventArgs (`UserControls/EnterEventArgs.cs`)
- **Kind:** no visual layout — plain `EventArgs` subclass carrying a single `bool ByMouse` flag, used by controls to distinguish keyboard-driven vs. mouse-driven "enter/activate" events.

#### TextEventArgs (`UserControls/TextEventArgs.cs`)
- **Kind:** no visual layout — plain `EventArgs` subclass wrapping a non-null `string Text` payload, a generic text-carrying event args used by various controls.

#### PathFormatter (`UserControls/PathFormatter.cs`)
- **Kind:** helper/rendering-support class — no visual layout of its own, but drives how file paths are drawn (e.g. in the file-status/diff list) with progressive truncation.
- **Behavior notes:** Given a `Graphics`+`Font`, computes `(prefix, text, suffix)` triples for rendering a path (optionally with an "old name" for renames, shown suffixed as `" (oldName)"`). Truncation strategy depends on `AppSettings.TruncatePathMethod`: `FileNameOnly` (show only the base filename), `None` (no truncation), `Compact` (uses Win32 `PathCompactPathEx` via P/Invoke on Windows to elide a middle segment with `...`), `TrimStart` (prefix with `...` and trim from the start), and a `BinarySearch`-driven default that finds the maximum untruncated length fitting `maxWidth`. Provides `MeasureString`/`DrawString` wrappers around `TextRenderer` using a fixed `FilePathStringFormat` (`NoClipping | NoPrefix | VerticalCenter | TextBoxControl`).

#### PatchFile (`UserControls/PatchFile.cs`)
- **Kind:** no visual layout — plain data/model class (`[DebuggerDisplay]`) representing one patch/mailbox-format file in a patch-apply workflow (`FullName`, `Action`, `Name`, `ObjectId`, `Author`, `Subject`, `Date`, `IsNext`, `IsSkipped`, `IsApplied`), with a computed `Status` string ("Skipped"/"Applied"/"Applying..."/""). Supports whatever list/grid UI displays the patch queue (not itself defined in this batch).

#### SortDiffListContextMenuItem (`UserControls/SortDiffListContextMenuItem.cs`)
- **Kind:** generic widget — a `ToolStripMenuItem` subclass that is itself a drop-down submenu (context-menu item with children), used to let the user choose the diff-file-list sort/group mode.
- **Layout structure:** Root item shows `Image = Images.SortBy`, `Text = "Sort/Group by"` (`TranslatedStrings.SortGroupBy`); its `DropDownItems` contains 6 child `ToolStripMenuItem`s, one per `DiffListSortType` value: "File &path - tree", "&File path - flat", "File &extension - tree", "File e&xtension - flat", "File &status - tree", "File s&tatus - flat" — each tagged with its corresponding `DiffListSortType` enum value.
- **Behavior notes:** `DropDownOpening` re-queries `_sortService.DiffListSorting` and checks (`Checked = true`) the currently active sort item (radio-style, mutually exclusive). Clicking any child item sets `_sortService.DiffListSorting` to that item's `Tag`. Exposes an internal `TestAccessor` to force a requery in unit tests.


---

