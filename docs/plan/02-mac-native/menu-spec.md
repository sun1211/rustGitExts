# Menu specification (macOS)

The native menu bar, its shortcuts and how every original menu entry maps to it. This is the input
for cards M0-04 (menu spec in core), M0-05 (keymap), M1-02/03 (native builder and content).
Shortcuts here are a **proposal** (decision Q4 in the README): validate before M1-05.

Conventions: `⌃` Control · `⌥` Option · `⇧` Shift · `⌘` Command, written in Apple's order
(`⌃⌥⇧⌘`). Command ids are the stable `AppCommandId`s from M0-03. **Bold** = system role
(the OS supplies label/behavior). *Dynamic* = built from data at runtime. Disabled ≠ hidden: with no
repository the repo menus stay visible but disabled.

## 1. Top-level structure

```
GitExt  File  Edit  View  Repository  Changes  Branch  Remote  History  [Plugins]  Window  Help
```

`Plugins` appears only when at least one plugin contributes items (master plan P6-12).

## 2. Menus

### 2.1 GitExt (application menu)

| Item | Command / role | Shortcut | Notes |
|---|---|---|---|
| About GitExt | **about** (with `setAboutPanelOptions`: version, copyright, credits, website) | | M5-01 |
| Check for Updates… | `app.checkUpdates` | | M6-03; hidden in dev builds |
| — | | | |
| Settings… | `app.settings` | ⌘, | moved from Tools; opens the settings dialog |
| — | | | |
| Services | **services** | | |
| — | | | |
| Hide GitExt | **hide** | ⌘H | |
| Hide Others | **hideOthers** | ⌥⌘H | |
| Show All | **unhide** | | |
| — | | | |
| Quit GitExt | `app.quit` (**quit**) | ⌘Q | asks first if an operation is running (M5-02) |

### 2.2 File

| Item | Command | Shortcut | Enabled when |
|---|---|---|---|
| New Repository… | `repo.create` | ⌘N | always |
| Open Repository… | `repo.open` | ⌘O | always |
| Open Recent ▸ | *dynamic* `repo.openRecent(path)` × up to 15, then `—`, **Clear Menu** = `repo.clearRecent` | | list non-empty; also feeds the Dock menu and `addRecentDocument` (M5-03) |
| Favorite Repositories ▸ | *dynamic* `repo.openFavorite(path)`; "(none)" placeholder disabled | | |
| Clone Repository… | `repo.clone` | ⌥⌘N | always |
| — | | | |
| Close Repository | `repo.close` | ⌘W | repo open → back to Dashboard; on the Dashboard closes the window |

### 2.3 Edit

| Item | Command / role | Shortcut | Notes |
|---|---|---|---|
| Undo / Redo | **undo** / **redo** | ⌘Z / ⇧⌘Z | text fields only |
| — | | | |
| Cut / Copy / Paste / Paste and Match Style / Delete / Select All | **roles** | ⌘X ⌘C ⌘V ⌥⇧⌘V (none) ⌘A | |
| — | | | |
| Find in List… | `list.find` | ⌘F | opens the revision grid find bar |
| Filter Commits… | `list.focusFilter` | ⌥⌘F | focuses the filter box in the window toolbar |
| Copy ▸ Commit Hash · Short Hash · Message · Author · Date | `commit.copy(kind)` | | enabled with one commit selected |
| — | | | |
| Start Dictation… / Emoji & Symbols | added by macOS automatically | | do not add manually |

### 2.4 View

| Item | Command | Shortcut | State |
|---|---|---|---|
| Show All Branches / Show Current Branch Only / Show Filtered Branches | `view.branches(all\|current\|filtered)` | | radio group, checked from `filter.branches` |
| Show Reflog | `view.toggleReflog` | | checkbox |
| Show Only First Parent | `view.toggleFirstParent` | | checkbox |
| — | | | |
| Columns ▸ Author · Date · Commit ID · Avatars | `view.column(author\|date\|id\|avatar)` | | checkboxes |
| — | | | |
| Show Sidebar / Hide Sidebar | `view.toggleLeftPanel` | ⌥⌘S | label toggles with state |
| Show Details / Hide Details | `view.toggleLowerPane` | ⌥⌘J | |
| Details Position ▸ Below · Left · Right | `view.infoPosition(bottom\|left\|right)` | | radio |
| — | | | |
| Actual Size / Zoom In / Zoom Out | **resetZoom / zoomIn / zoomOut** | ⌘0 / ⌘+ / ⌘- | web zoom of the window |
| — | | | |
| Enter Full Screen | **togglefullscreen** | ⌃⌘F | label follows state |
| *(dev builds only)* Reload · Toggle Developer Tools | **reload** (⌥⇧⌘R) · **toggleDevTools** (⌥⌘I) | | absent in production (F3) |

### 2.5 Repository

| Item | Command | Shortcut | Notes |
|---|---|---|---|
| Refresh | `repo.refresh` | ⌘R | `F5` keeps working through the renderer hotkey |
| — | | | |
| Remote Repositories… | `repo.remotes` | | |
| Submodules ▸ Manage… · Update All · Synchronize All | `repo.submodules` · `repo.submodulesUpdateAll` · `repo.submodulesSyncAll` | | |
| Worktrees… | `repo.worktrees` | | |
| Sparse Checkout… | `repo.sparse` | | |
| — | | | |
| Edit ▸ .gitignore · .git/info/exclude · .gitattributes · .mailmap · .git/config | `repo.editFile(name)` | | |
| Maintenance ▸ Compress Database · Recover Lost Objects… · Delete index.lock | `repo.gc` · `repo.verify` · `repo.deleteIndexLock` | | |
| — | | | |
| Show in Finder | `repo.reveal` | ⌥⌘R | replaces "File Explorer" (F35) |
| Open in Terminal | `repo.openTerminal` | ⌥⌘T | replaces "Git bash"; terminal chosen in settings (M5-05) |
| Show Command Log | `app.commandLog` | ⌥⌘L | was F12 |
| — | | | |
| Repository Settings… | `repo.settings` | | |

### 2.6 Changes

| Item | Command | Shortcut | Notes |
|---|---|---|---|
| Commit… | `changes.commit` | ⌥⌘C | matches Xcode "Commit…". Inside the commit dialog **⌘⏎ = Commit** |
| Undo Last Commit… | `changes.undoLastCommit` | | disabled while another operation is in progress (as today) |
| — | | | |
| Stash ▸ Stash Changes · Stash Staged Changes · Pop Stash · Apply Stash… · Manage Stashes… | `stash.save` (⇧⌘S) · `stash.saveStaged` · `stash.pop` · `stash.apply` · `stash.manage` | | |
| Reset Changes… | `changes.reset` | | |
| Clean Working Directory… | `changes.clean` | | |
| Add Files… | `changes.addFiles` | | |
| — | | | |
| Patches ▸ Format Patch… · Apply Patch… · View Patch File… | `patch.format` · `patch.apply` · `patch.view` | | |
| Resolve Conflicts… | `changes.resolveConflicts` | | enabled when conflicts exist |

### 2.7 Branch

| Item | Command | Shortcut | Notes |
|---|---|---|---|
| New Branch… | `branch.create` | ⇧⌘B | pre-fills the selected commit |
| Checkout Branch… | `branch.checkout` | ⌥⌘B | was `Ctrl+.`; ⌘. means Cancel on macOS |
| Delete Branch… | `branch.delete` | | |
| — | | | |
| Merge into Current Branch… | `branch.merge` | ⌥⌘M | |
| Rebase… | `branch.rebase` | | |
| Cherry Pick… | `branch.cherryPick` | ⇧⌘C | RevisionGrid scope (no longer clashes: Go to Current Revision moves to ⇧⌘H) |
| Revert Commit… | `branch.revert` | ⇧⌘R | |
| — | | | |
| New Tag… · Delete Tag… | `tag.create` · `tag.delete` | | |
| — | | | |
| Checkout Revision… | `branch.checkoutRevision` | | |
| Archive Revision… | `branch.archive` | | |
| — | | | |
| In Progress ▸ Resolve Conflicts… · Continue · Skip · Abort | `op.resolve` · `op.continue` · `op.skip` · `op.abort` | | each enabled only in the matching repo state (merge, rebase, cherry-pick, revert, am); labels name the operation ("Continue Rebase") |

### 2.8 Remote

| Item | Command | Shortcut | Notes |
|---|---|---|---|
| Fetch | `remote.fetch` | ⇧⌘F | |
| Fetch All · Fetch and Prune All | `remote.fetchAll` · `remote.fetchPruneAll` | | |
| Pull… | `remote.pull` | ⌥⌘↓ | dialog; arrows kept from the original but with ⌥⌘, which has no text-editing meaning |
| Pull (Merge) · Pull (Rebase) | `remote.pullMerge` · `remote.pullRebase` | | quick actions |
| Push… | `remote.push` | ⌥⌘↑ | |
| — | | | |
| Manage Remotes… | `repo.remotes` | | same command as Repository ▸ Remote Repositories… |

### 2.9 History

| Item | Command | Shortcut | Notes |
|---|---|---|---|
| Go to Current Revision | `history.goHead` | ⇧⌘H | "H"ead |
| Go to Commit… | `history.goCommit` | ⇧⌘G | matches Finder "Go to Folder" |
| Go to Parent / Go to Child | `history.goParent` / `history.goChild` | ⌘[ / ⌘] | back/forward feel |
| Go to Merge Base | `history.goMergeBase` | | enabled with exactly 2 commits selected |
| — | | | |
| Compare Selected Commits · Compare with Current Branch · Compare with Working Directory · Compare to Branch… | `history.compare*` | | |
| File History… · Blame… | `history.fileHistory` · `history.blame` | | enabled with a file selected |
| Find in Commit Files… | `history.grep` | | |
| — | | | |
| Show Reflog… | `history.reflog` | | |
| Bisect ▸ Start · Good · Bad · Skip · Stop | `bisect.*` | | state-aware |
| — | | | |
| Advanced Filter… · Reset Filters | `history.filterDialog` · `history.resetFilters` | | |

### 2.10 Window

| Item | Command / role | Shortcut |
|---|---|---|
| Minimize / Zoom | **minimize** / **zoom** | ⌘M / – |
| — | | |
| Show Dashboard | `window.dashboard` | ⇧⌘D |
| — | | |
| Bring All to Front + window list | **front** / **window** | – |

### 2.11 Help

| Item | Command / role | Notes |
|---|---|---|
| Search | **help** (system search field) | searches menu items automatically |
| GitExt User Manual | `help.manual` | |
| Keyboard Shortcuts… | `help.shortcuts` | opens Settings → Hotkeys |
| Changelog · Translate · Donate · Report an Issue… | `help.changelog` · `help.translate` · `help.donate` · `help.reportIssue` | |

## 3. Original → mac mapping (nothing is lost)

| Original menu / toolbar entry | New home |
|---|---|
| Start ▸ Create new repository… / Open… / Favorite / Recent / Clone / Exit | File ▸ New Repository… / Open Repository… / Favorite / Open Recent / Clone… ; Exit → GitExt ▸ Quit |
| Dashboard ▸ Refresh (goes to Dashboard) | Window ▸ Show Dashboard |
| Repository ▸ Refresh | Repository ▸ Refresh |
| Repository ▸ File Explorer | Repository ▸ Show in Finder |
| Repository ▸ Remote repositories… | Repository ▸ Remote Repositories… (+ Remote ▸ Manage Remotes…) |
| Repository ▸ Manage/Update/Sync submodules | Repository ▸ Submodules ▸ … |
| Repository ▸ Manage worktrees / Sparse working copy | Repository ▸ Worktrees… / Sparse Checkout… |
| Repository ▸ Edit .gitignore/exclude/.gitattributes/.mailmap | Repository ▸ Edit ▸ … |
| Repository ▸ Git maintenance ▸ Compress / Recover / Delete index.lock / Edit config | Repository ▸ Maintenance ▸ … ; Edit ▸ .git/config |
| Repository ▸ Repository settings… | Repository ▸ Repository Settings… |
| Repository ▸ Close (go to Dashboard) | File ▸ Close Repository |
| Commands ▸ Commit / Undo last commit | Changes ▸ Commit… / Undo Last Commit… |
| Commands ▸ Pull/Fetch / Push | Remote ▸ Pull… / Push… (+ Fetch items) |
| Commands ▸ Manage stashes / Reset changes / Clean / Add files | Changes ▸ Stash ▸ Manage Stashes… / Reset Changes… / Clean Working Directory… / Add Files… |
| Commands ▸ Create/Delete/Checkout branch | Branch ▸ New Branch… / Delete Branch… / Checkout Branch… |
| Commands ▸ Merge / Rebase / Solve merge conflicts | Branch ▸ Merge… / Rebase… ; Changes ▸ Resolve Conflicts… and Branch ▸ In Progress |
| Commands ▸ Create/Delete tag | Branch ▸ New Tag… / Delete Tag… |
| Commands ▸ Cherry pick / Archive / Checkout revision | Branch ▸ Cherry Pick… / Archive Revision… / Checkout Revision… |
| Commands ▸ Bisect / Show reflog | History ▸ Bisect ▸ … / Show Reflog… |
| Commands ▸ Format/Apply/View patch | Changes ▸ Patches ▸ … |
| Navigate ▸ Go to current revision / commit / parent / child / merge base | History ▸ (same names) |
| Navigate ▸ Find in list | Edit ▸ Find in List… |
| View ▸ All/Current/Filtered branches, Reflog, First parent | View ▸ (same) |
| View ▸ Author/Date/Commit ID/Avatars columns | View ▸ Columns ▸ … |
| View ▸ Left panel / Lower pane / Commit info position | View ▸ Sidebar / Details / Details Position |
| View ▸ Git command log (F12) | Repository ▸ Show Command Log |
| Plugins | Plugins (when present) |
| Tools ▸ Git bash | Repository ▸ Open in Terminal |
| Tools ▸ Git command log | Repository ▸ Show Command Log |
| Tools ▸ Settings… | GitExt ▸ Settings… (⌘,) |
| Help ▸ User manual / Changelog / Translate / Donate / Report an issue / Check for updates / About | Help ▸ (same) ; Check for Updates and About → GitExt menu |
| Toolbar buttons and split-button menus | stay in the window toolbar (M2-02), call the same commands |
| Left-panel, grid, file-list, tree context menus | become native context menus (M4-01), same commands |

## 4. Enabled / checked rules (baseline = today's `menus.ts`)

The current in-window menus already compute these; M1-03 must reproduce them from `MenuContext`.

| Rule | Source today |
|---|---|
| No repository open → every item in Repository, Changes, Branch, Remote, History and the repo-specific View items is disabled; File ▸ Open/New/Clone/Close and GitExt items stay enabled | new (today the strip is only shown in the browse window) |
| `canStartNewOperation(repoState)` false (merge/rebase/… in progress) → Undo Last Commit disabled | `menus.ts` `canOperate` |
| Go to Merge Base needs exactly 2 selected commits | `menus.ts` navigate menu |
| Compare Selected Commits needs 2; Compare to Branch/Current/Working Directory need 1 | `grid-context-menu.ts` |
| Merge into Current / Reset current hidden when HEAD is detached | `grid-context-menu.ts` |
| Bisect items only while bisecting; Start only when not | `banners.tsx`, `grid-context-menu.ts` |
| Continue / Skip / Abort only for the active operation; Continue disabled while conflicts remain | `banners.tsx` |
| Checked state for radio/checkbox items from `filter` and `layout` | `menus.ts` view menu |
| Recent/Favorites lists from `RepoHistoryEntry` | `menus.ts` start menu |

`MenuContext` fields (M1-01): `hasRepo`, `repoState`, `isDetached`, `hasConflicts`, `selectedCount`,
`hasFileSelected`, `isBisecting`, `filter` (branches mode, reflog, firstParent), `layout` (sidebar,
details, position, columns), `recent[]`, `favorites[]`, `canCheckForUpdates`, `platform`.

## 5. Shortcut table (proposal)

Reserved by macOS or by text editing, **never use**: `⌘Space ⌃Space ⌘Tab ⌘\`` ⌃⌘Space ⌘H ⌘M ⌘Q ⌘, (ours: Settings)
`⌘A ⌘C ⌘V ⌘X ⌘Z ⇧⌘Z ⌘← ⌘→ ⌘↑ ⌘↓ ⌥← ⌥→ ⌘⌫ ⌘.` (Cancel in dialogs).
Native menu accelerators fire even when a text field is focused, so accelerators must not have a
text-editing meaning (this is why Pull/Push move from `Ctrl+↓/↑` to `⌥⌘↓/↑`; finding F11).

| Command | Windows/Linux (unchanged) | macOS |
|---|---|---|
| Open repository | Ctrl+O | ⌘O |
| New repository | – | ⌘N |
| Clone | – | ⌥⌘N |
| Close repository | – | ⌘W |
| Refresh | F5 | ⌘R (F5 also works) |
| Settings | Ctrl+, | ⌘, |
| Commit dialog / commit inside dialog | Ctrl+Enter / Ctrl+Enter | ⌥⌘C / ⌘⏎ |
| Stash changes | Ctrl+Shift+S | ⇧⌘S |
| Fetch | Ctrl+Shift+F | ⇧⌘F |
| Pull / Push | Ctrl+↓ / Ctrl+↑ | ⌥⌘↓ / ⌥⌘↑ |
| New branch / Checkout branch | – / Ctrl+. | ⇧⌘B / ⌥⌘B |
| Merge | – | ⌥⌘M |
| Cherry pick / Revert | Ctrl+Shift+C / Ctrl+Shift+R (grid) | ⇧⌘C / ⇧⌘R |
| Go to current revision | Ctrl+Shift+C → **Ctrl+Shift+H** (collision fix, all platforms) | ⇧⌘H |
| Go to commit | Ctrl+G | ⇧⌘G |
| Parent / child | – | ⌘[ / ⌘] |
| Find in list / Filter commits | Ctrl+F / – | ⌘F / ⌥⌘F |
| Sidebar / Details | – | ⌥⌘S / ⌥⌘J |
| Show in Finder (File Explorer) / Terminal | Ctrl+Shift+O (Explorer) / – | ⌥⌘R / ⌥⌘T |
| Command log | F12 | ⌥⌘L |
| Show dashboard | – | ⇧⌘D |
| Full screen / zoom | – | ⌃⌘F / ⌘0 ⌘+ ⌘- |
| Checkout revision (grid) | Ctrl+Shift+O → **Ctrl+Shift+K** (collision fix, all platforms) | ⇧⌘K |

The two "collision fix" rows are the only Windows/Linux shortcut changes in this plan (finding F12); they are bug fixes and ship with M0-05. A core unit test (M0-05) asserts: no two commands share a binding within a scope that can be active
together; no mac binding is in the reserved list; every menu accelerator resolves to a keymap entry.

## 6. Menu ↔ keymap ↔ settings

- Accelerators shown in menus come from the **effective keymap** (defaults + user overrides), so
  rebinding in Settings → Hotkeys updates the menu (`settingsChanged` → rebuild).
- A binding that Electron cannot express as an accelerator (e.g. bare `F5`) keeps working through the
  renderer hotkey hook and is shown in the menu as text only if representable.
- Commands present in the menu are dispatched by the native menu on macOS; the renderer hook skips
  them there to avoid double firing (M1-05).
- Glyph formatting (`⇧⌘G`) is a core helper shared by the menu, tooltips and the Hotkeys page.
