# Git Extensions → Electron Migration: Research Report

- **Source project:** `docs/researchs/gitextension_origin_windows/` (upstream Git Extensions, HEAD `a4d51838f5`)
- **Target project:** `gitextension/`, a single Electron codebase that runs on **macOS and Windows** (Linux comes almost free)
- **Date:** 2026-09-24
- **Scope:** repository structure, architecture and development conventions, a complete functional and UI inventory, platform-dependency analysis, the proposed Electron architecture, a C# → TypeScript mapping, and a phased migration plan.

---

## 1. Executive summary

Git Extensions is a mature **WinForms / C# 14 / .NET 10** desktop GUI for Git. It has about **200k lines of C#**: ~143k in the UI layer and ~26k in the git engine. It also has a native C++ Explorer shell extension, 20 plugins, and 30+ translations.

The key fact for migration is that **Git Extensions does not reimplement git.** It builds command lines, spawns the real `git` executable, and parses machine-readable output (`-z`, `--porcelain=2`, custom `--pretty=format`). The whole engine is a *process wrapper + parsers + models*, and that ports cleanly to Node.js (`child_process.spawn`) in Electron's main process. Most of the parsing logic can be translated almost line by line.

What does not port directly is the **Windows-only UI tech**:

- WinForms controls and the Designer files
- the `ICSharpCode.TextEditor` diff viewer
- ConEmu (embedded console)
- Win32 P/Invoke
- the Windows API Code Pack (taskbar and jump lists)
- the Windows Credential Manager
- the registry
- the COM shell extension
- the WiX installer

Each of these has a well-known Electron or web equivalent (see §7).

**Recommendation:**

- Build the new app as **Electron + TypeScript + React (Vite)**.
- Put a **git engine package in the main process / a utility process**. It should mirror `GitCommands` + `GitExtensions.Extensibility`.
- Expose a typed IPC bridge through `preload`.
- Build the renderer in React. Use a **canvas-rendered, virtualized revision graph**, **Monaco** for diff and blame, and **xterm.js + node-pty** for the console.
- Reuse the existing **theme CSS files, `AppColor` names, XLIFF translations, and settings keys**, so behavior and look stay recognizably "Git Extensions".
- Migrate in phases: *core engine + browse window → commit → remote ops → the rest of the dialogs → settings/plugins/scripts → OS integration*.

---

## 2. Source project at a glance

| Metric | Value |
|---|---|
| Language / runtime | C# 14, .NET 10 (`global.json` → SDK 10.0) |
| UI toolkit | WinForms (`Application.SetHighDpiMode(SystemAware)`) |
| Solution | `GitExtensions.slnx` |
| Minimum git | 2.43.0 (`GitVersion.LastSupportedVersion`), recommended 2.53.0 |
| Git access | Spawns `git.exe` (no libgit2; LibGit2Sharp is listed in packages but unused in code) |
| DI | `System.ComponentModel.Design.ServiceContainer` |
| Threading | `Microsoft.VisualStudio.Threading` (`JoinableTaskFactory`) |
| Plugins | MEF (`Microsoft.VisualStudio.Composition`) |
| Rx | `System.Reactive` (used for streaming revisions) |
| Tests | NUnit + NSubstitute + AwesomeAssertions + Verify (~3,400 tests) |
| Installer | WiX 3 (`setup/installer/Setup.wixproj`) + portable zip |
| Translations | XLIFF (`.xlf`), Transifex, ~30 languages |
| Themes | CSS files (`invariant.css`, `light+.css`, `dark.css`, `dark+.css`) |

### 2.1 Size by project (non-generated `.cs`)

| Project | Files | Lines | Role |
|---|---:|---:|---|
| `src/app/GitUI` | 764 | 142,951 | All WinForms UI |
| `src/app/GitCommands` | 201 | 25,592 | Git engine, settings, parsers |
| `src/app/GitExtensions.Extensibility` | 114 | 6,161 | Public contracts and models (plugin API) |
| `src/app/GitExtUtils` | 66 | 4,651 | Utilities, theming model, ThreadHelper |
| `src/app/BugReporter` | 18 | 2,138 | Crash-report UI |
| `src/app/ResourceManager` | 29 | 1,946 | Translation infra, form base classes, hotkey model |
| `src/app/GitExtensions` | 3 | 401 | `Program.Main` bootstrap |
| `src/plugins/*` | ~150 | ~17,800 | 20 optional plugins |
| `src/native/*` | C++ | — | Explorer shell extension, SSH askpass |
| `externals/*` | submodules | — | ICSharpCode.TextEditor, ConEmu-inside, Git.hub, NetSpell |

### 2.2 Test coverage by project (number of `[Test]` / `[TestCase]`)

| Test project | Tests |
|---|---:|
| GitCommands.Tests | 1,590 |
| GitUI.Tests | 1,313 |
| UI.IntegrationTests | 243 |
| GitExtensions.Extensibility.Tests | 90 |
| GitExtUtils.Tests | 83 |
| ResourceManager.Tests | 71 |
| BugReporter.Tests | 12 |

> 💡 **Migration asset:** the GitCommands tests contain recorded git output and expected parse results. Port them as **fixtures for the TypeScript parsers**. They are the fastest way to prove parity.

---

## 3. Repository structure

```
gitextension_origin_windows/
├── GitExtensions.slnx              # solution
├── Directory.Build.props/.targets  # shared MSBuild config
├── Directory.Packages.props        # central NuGet versions
├── GitExtensions.settings          # sample/default app settings (XML)
├── global.json                     # .NET SDK 10
├── update-loc.cmd                  # regenerate English.xlf (TranslationApp)
├── .github/
│   ├── copilot-instructions.md     # coding rules (very useful spec)
│   ├── copilot-docs/               # layered architecture docs L0–L3 (DAG docs)
│   ├── skills/, agents/            # AI agent helpers
│   └── workflows/                  # CI: app-build, app-release, labelers, cla…
├── eng/                            # rulesets, StyleCop, vs-threading lists, publish targets
├── externals/                      # git submodules
│   ├── ICSharpCode.TextEditor/     # diff/file editor control
│   ├── conemu-inside/              # embedded terminal (ConEmu)
│   ├── Git.hub/                    # GitHub API client
│   └── NetSpell.SpellChecker/      # spell checker for commit msg
├── setup/
│   ├── installer/                  # WiX MSI (registers shell ext)
│   ├── TranslationApp/             # reflection-based xlf generator
│   ├── transifex/                  # translation sync
│   └── assets/                     # logo, privacy policy, telemetry script
├── src/
│   ├── app/
│   │   ├── GitExtensions/          # EXE: Program.cs, DI wiring, manifest
│   │   ├── GitUI/                  # UI (see §3.1)
│   │   ├── GitCommands/            # engine (see §3.2)
│   │   ├── GitExtensions.Extensibility/  # contracts: IGitModule, IExecutable, ArgumentBuilder, models, plugin API
│   │   ├── GitExtUtils/            # helpers, theming model (AppColor/Theme), ThreadHelper
│   │   ├── ResourceManager/        # TranslationString, form base, hotkey model
│   │   ├── BugReporter/            # crash reporting
│   │   └── GitExtensions.Analyzers.CSharp/  # custom Roslyn analyzers
│   ├── plugins/                    # 20 plugins + GitUIPluginInterfaces
│   └── native/
│       ├── GitExtensionsShellEx/   # C++ COM Explorer context menu
│       └── GitExtSshAskPass/       # native SSH_ASKPASS helper
└── tests/                          # mirrors src/
```

### 3.1 `GitUI` layout

| Folder | Files | Contents |
|---|---:|---|
| `CommandsDialogs/` | 181 | Every operation dialog (FormBrowse, FormCommit, FormPush…), Settings dialog + pages, Browse sub-dialogs, Dashboard, RepoHosting, Worktree, Submodules |
| `UserControls/` | 132 | RevisionGrid (graph, columns), FileStatusList, BlameControl, CommitDiff, BranchSelector, PatchGrid, OutputHistory, etc. |
| `LeftPanel/` | 45 | `RepoObjectsTree`: branches, remotes, tags, stashes, submodules, worktrees |
| `Interops/` | 36 | Win32 P/Invoke (user32, gdi32, kernel32, uxtheme, wininet), CsWin32 |
| `Editor/` | 33 | FileViewer (ICSharpCode-based), diff highlighting services, find/replace, go-to-line, git-grep |
| `ConsoleEmulation/` | 22 | ConEmu, Mintty, and plain-text console emulators |
| `Avatars/` | 20 | Gravatar, GitHub, custom URL, initials, file/memory caches |
| `ScriptsEngine/` | 17 | User scripts, token parser, prompts |
| `Theming/` | 13 | ThemeLoader (CSS), ThemeRepository, WinForms control theming hooks |
| `SettingControlBindings/` | 10 | Binding settings to controls |
| `Shells/` | 8 | bash / cmd / PowerShell / pwsh descriptors |
| `Infrastructure/Telemetry` | 8 | App Insights telemetry |
| `SpellChecker/` | 6 | Commit message spell-check (NetSpell) |
| `Plugin/` | 3 | `PluginRegistry` host |
| `Hotkey/` | 2 | HotkeySettingsManager |
| `Themes/` | — | `invariant.css`, `light+.css`, `dark.css`, `dark+.css` |
| `Translation/` | — | `*.xlf` + `*.Plugins.xlf` per language |
| `Resources/` | 502 files | Icons, backgrounds, help images |

### 3.2 `GitCommands` layout

| Folder / file | Contents |
|---|---|
| `Git/GitModule.cs` (4,137 lines) | Per-repository facade; implements `IGitModule` (~138 members) |
| `Git/Commands*.cs` | Static `Commands` factory building structured `IGitCommand`/`ArgumentString` |
| `Git/Executable.cs`, `ExecutableExtensions.cs` | Process spawning, encoding, `ExecutionResult` |
| `Git/CommandCache.cs` | Cache for read-only command output |
| `Git/GetAllChangedFilesOutputParser.cs` | `git status --porcelain=2 -z` parser |
| `Git/GitTreeParser.cs`, `DetachedHeadParser.cs` | ls-tree / HEAD parsers |
| `RevisionReader.cs` | `git log -z --pretty=format:…` streaming parser |
| `Git/Gpg/` | GPG signature status of commits and tags |
| `Git/AheadBehindDataProvider.cs` | ahead/behind counts |
| `Git/GitBranchNameNormaliser.cs` | branch-name normalization rules |
| `Settings/` | `AppSettings` (~316 props), git-config layers, caches |
| `DiffMergeTools/` | Presets for 19 diff/merge tools |
| `Remotes/` | Remote parsing (GitHub, Azure DevOps), remote manager |
| `Submodules/` | Background submodule status provider |
| `UserRepositoryHistory/` | Recent/favorite repos (XML) |
| `ExternalLinks/` | Configurable revision links (issue trackers) |
| `Patches/` | Patch parse/processing |
| `CommitMessageManager`, `CommitTemplateManager` | Commit message persistence and templates |
| `AsyncLoader.cs` | Background-load + UI-callback helper |

---

## 4. Architecture

### 4.1 Layers (strict one-way dependency)

```
GitExtensions.Extensibility  ← contracts (IGitModule, IExecutable, IGitCommand, ArgumentBuilder, models, plugin API)
        ▲
GitCommands                  ← engine (GitModule, Executable, Commands, parsers, Settings) — no WinForms dependency
        ▲
GitUI                        ← WinForms (FormBrowse, dialogs, RevisionGrid, GitUICommands)
        ▲
GitExtensions (exe)          ← bootstrap + DI
```

The plugins depend only on `Extensibility` and `GitUIPluginInterfaces`. The native shell extension runs in a separate process and launches the exe with a verb.

**Why this matters for Electron:** the split already matches Electron's process model.

- `Extensibility` + `GitCommands` → **main / utility process** (Node.js)
- `GitUI` → **renderer** (React)
- `GitUICommands` → the **IPC service layer** in between

### 4.2 Typical action flow

```
User acts in Form
  → GitUICommands.StartXxxDialog / StartCommandLineProcessDialog
    → Commands.Xxx(...) builds IGitCommand { Arguments, AccessesRemote, ChangesRepoState }
      → GitModule / Executable spawns git (cwd = WorkingDir)
        → output parsed → models (GitRevision, GitRef, GitItemStatus…)
          → UI updates; RepoChangedNotifier.Notify() → all views refresh
```

- `AccessesRemote = true` → use `FormRemoteProcess`. It handles credentials, SSH, PuTTY, and progress.
- `ChangesRepoState = true` → fire the global repo-changed refresh.
- Two command patterns coexist:
  - **Structured (preferred):** `IGitCommand` run through `StartCommandLineProcessDialog`.
  - **Legacy:** an `ArgumentString` passed to `FormProcess.ShowDialog`. Commit, create branch, merge, pull, push, and clone still use this pattern.

### 4.3 Git execution pipeline

| Layer | Type | Notes |
|---|---|---|
| Contract | `IExecutable` / `IProcess` | `WorkingDir`, `Command`, `PrefixArguments`, `Start()` |
| Impl | `Executable` | Deferred git path, `ProcessStartInfo`, env, logging |
| Helpers | `ExecutableExtensions` | `GetOutput`, `RunCommand`, `ExecuteAsync` → `ExecutionResult` |
| Result | `ExecutionResult` | stdout, stderr, exit code, `ThrowIfErrorExit()` |
| Cache | `CommandCache` | Caches read-only output |
| Runner | `GitCommandRunner`, `GitExecutor(Provider)` | DI-provided git executable |
| Log | `FormGitCommandLog` | Shows every git command run, with timing |

**Encoding:** UTF-8 without BOM by default. There is a per-repo `CommitEncoding` and ANSI escape stripping. Paths are converted between Windows and git (POSIX) style with `GetPathForGitExecution` / `GetWindowsPath`.

### 4.4 Parsing & domain model

| Model | Produced by | Git command |
|---|---|---|
| `GitRevision` | `RevisionReader` (streaming, Rx `IObservable`) | `git log -z --pretty=format:"%H%T%P%n%at%n%ct%n%aN%n%aE%n%cN%n%cE%n{%gD%n}%B{%n Νоtеʂ:%n%N}"` with `--topo-order`/`--author-date-order` |
| Stashes | `RevisionReader.GetStashes` | `git stash list` |
| `GitItemStatus` | `GetAllChangedFilesOutputParser` | `git status --porcelain=2 -z` (optionally `--no-optional-locks`) |
| `GitItem` | `GitTreeParser` | `git ls-tree` / `ls-files --stage` |
| `GitRef` | `GitModule` regex (`RefRegex`) | `git for-each-ref` / `show-ref` |
| `ObjectId` | — | 20-byte readonly struct SHA-1 |
| `RevisionGraphRow` | `RevisionGraph` (UI) | lane layout computed from parents |

The grid shows two **artificial revisions**, *WorkTree* and *Index*, above the real commits.

Note the Unicode look-alike marker `Νоtеʂ:` used to split git notes. Keep that exact byte string in the TypeScript port.

### 4.5 Threading model

- UI thread only for controls. Background work goes through `ThreadHelper.JoinableTaskFactory` / `SwitchToMainThreadAsync`.
- `AsyncLoader` handles background load + UI callback with debounce and cancellation.
- `CancellationTokenSequence` cancels a previous grid load before a new one starts.
- `GitStatusMonitor` uses **FileSystemWatcher** on the worktree and the `.git` dir, a timer, a minimum interval of 30s, and a periodic interval of 5 min (60s on WSL). It drives the "N changes" badge on the Commit button.
- In Electron, most of this goes away. Git runs async in Node, and the renderer stays responsive by design. Cancellation becomes `AbortController` + `child.kill()`.

### 4.6 DI & services

Each layer has a `ServiceContainerRegistry.RegisterServices(container)` (GitExtUtils, GitCommands, GitUI). `GitUICommands` is the service hub passed to forms and carries the current `IGitModule`. In Electron, this becomes a small composition root in main (plain constructors, or `tsyringe`/`inversify` if you want).

### 4.7 Startup sequence (`Program.Main`)

1. Hook global exceptions → `BugReportInvoker`.
2. Visual styles, HighDPI SystemAware.
3. Register DI services.
4. `ThemeModule.Load()` (CSS theme + WinForms theming hooks).
5. Parse command-line args.
6. `ManagedExtensibility.Initialise(UserPluginsPath)` (MEF).
7. `AppSettings.LoadSettings()`.
8. First-run: choose a translation and ask for telemetry permission.
9. `CheckSettings`: validate git path, HOME, SSH, and so on (the `ChecklistSettingsPage`).
10. `GitUICommands.RunCommand(args)`: either the verb dialog or `FormBrowse`.

### 4.8 UI composition

Base-class chain: `GitExtensionsFormBase` (translation, theming, hotkeys) → `GitExtensionsForm` (window position memory) → `GitModuleForm` (Module/UICommands) → dialogs. Panels use `GitModuleControl`. Standard dialog chrome comes from `GitExtensionsDialog`.

`FormBrowse` is a `sealed partial` class split into:

- `FormBrowse.cs` (3,156 lines)
- `Designer` (1,602 lines)
- `InitRevisionGrid`
- `InitMenusAndToolbars`
- `InitCommitDetails`
- `UpdateTargets`

---

## 5. Development conventions (how the project is developed)

| Area | Convention |
|---|---|
| Build | `dotnet build`; native via `src/native/build.proj` (needs VC++/ATL); CI in `.github/workflows/app-build.yml`, releases in `app-release.yml` |
| Style | StyleCop + `.editorconfig`, **CRLF**, file-scoped namespaces, `is null`, no `var` for primitives, local functions at the end after `return`, raw string literals |
| Analyzers | vs-threading rules (`eng/vs-threading.*.txt`), BannedSymbols, custom `GitExtensions.Analyzers.CSharp` |
| Git calls | **Always** through `IGitModule`; arguments **always** via `ArgumentBuilder` (collection-initializer with conditional items); quote user values (`.Quote()`, `.QuoteNE()`) |
| Parsing | Always `-z` / `--porcelain`; parsing stays in parser classes |
| UI naming | `lbl`, `btn`, `txt`, `cbx`, `chk`, `rb`, `gbx`, `tlpnl`, `flpnl`, `lnk` prefixes (`.github/ui_design_guidelines.md`) |
| Translations | `TranslationString` fields; `update-loc.cmd` regenerates `English.xlf`; CI fails if it is stale; other languages come from Transifex |
| Plugin API | Changes in `GitExtensions.Extensibility` bump the plugin interface version (called out in commit messages) |
| Tests | NUnit, NSubstitute, AwesomeAssertions, Verify snapshots; names like `Method_should_do_x` |
| Commits | Conventional Commits |
| Docs | `.github/copilot-docs` L0–L3 layered docs (primer → conceptual → platform → flows) |

**Recommended equivalents for the Electron project:**

| Area | Recommendation |
|---|---|
| Linting and formatting | ESLint + Prettier (LF endings) |
| Type checking | TypeScript `strict` |
| Tests | Vitest for engine and parsers; Playwright for Electron end-to-end |
| Commit rules | Conventional Commits + commitlint |
| Translations | i18next + an extraction script (the counterpart of `update-loc.cmd`) |
| Git calls | A lint rule banning direct `child_process` use outside `packages/git-core`. This mirrors the "never spawn git ad hoc" rule. |

---

## 6. Complete functional inventory

This is the parity checklist for the new app.

### 6.1 Main window (`FormBrowse`)

**Layout:** menu bar → toolbars → a left panel (`RepoObjectsTree`) | revision grid | commit-info panel. The commit-info panel can sit **below, left, or right** of the graph (`CommitInfoPosition`). Tabs below the grid: **Commit**, **File tree**, **Diff**, **GPG**. There is also an optional console tab (ConEmu) and an output-history panel.

**Toolbars:**

- **Standard:**
  - Working-directory split button (recent/favorite repos)
  - Branch selector
  - Stash split button (Stash, Stash staged, Stash pop, Manage stashes, Create a stash…)
  - **Commit** button with a live change count
  - **Pull** split button (Pull-merge, Pull-rebase, Fetch, Fetch all, Fetch and prune all, Open pull dialog, Set default Pull action)
  - **Push**
  - Refresh
  - File Explorer
  - Git bash / console
  - Settings
- **Filters:** branch filter, revision text filter (message/author/committer/hash/diff contents), path filter, "show first parent", "show reflog", and similar.
- **Scripts:** user scripts marked `ShowInUserMenuBar`.

**Menus:**

| Menu | Items |
|---|---|
| **Start** | Create new repository, Open…, Favorite repositories, Recent repositories, Clone repository…, Exit |
| **Dashboard** | Close (go to Dashboard), Refresh |
| **Repository** | Refresh, File Explorer, Remote repositories…, Manage submodules…, Update all submodules, Synchronize all submodules, Manage worktrees…, Edit .gitignore, Edit .git/info/exclude, Edit .gitattributes, Edit .mailmap, Sparse Working Copy, Git maintenance → (Compress git database, Recover lost objects…, Delete index.lock, Edit .git/config), Repository settings…, Close repo |
| **Commands** | Commit…, Undo last commit…, Pull/Fetch…, Push…, Manage stashes…, Reset changes…, Clean working directory…, Create branch…, Delete branch…, Checkout branch…, Merge branches…, Rebase…, Solve merge conflicts…, Create tag…, Delete tag…, Cherry pick…, Archive revision…, Checkout revision…, Bisect…, Show reflog…, Format patch…, Apply patch…, View patch file… |
| **(Repository hosts)** | Fork/Clone repository…, View pull requests…, Create pull requests…, Add upstream remote |
| **Plugins** | Plugin list, Plugins settings… |
| **Tools** | Git bash, Git GUI, GitK, PuTTY (Start authentication agent, Generate or import key), Git command log, Settings… (configurable) |
| **Help** | User manual, Changelog, Translate, Donate, Report an issue, Check for updates, Telemetry opt-in, About |

**Revision grid context menu:**

- Checkout branch, Merge into current, Rebase current branch on (selected / interactively / advanced options)
- Reset current branch to here, Reset another branch to here
- Create branch here, Push branch, Rename branch, Delete branch
- Create tag here, Delete tag
- Checkout this commit, Revert, Cherry pick, Archive
- **Advanced:** Create fixup/squash/amend commit, Edit commit, Reword commit
- **Compare:** Compare to branch, with current branch, Select as BASE, Compare to BASE, to working directory, selected commits, open with difftool
- Copy (hash, message, author, date, etc.)
- **Navigate / Select in left panel**
- View build report in browser, View pull request in browser
- Run script
- Stash items (Apply, Pop, Drop)
- **Bisect:** Mark good, Mark bad, Skip, Stop
- Show / hide columns

**Revision grid features:**

- Columns: graph, avatar, message (with ref labels), author, date, commit id, build status, notes
- Multi-line commit indicator
- Lane coloring (8 colors plus non-relative)
- Highlight authored / hover-related revisions
- Artificial WorkTree and Index rows
- Quick search (type-to-find), Go to commit (`FormGoToCommit`)
- Advanced filter dialog (`FormRevisionFilter`)
- Sort order (git default / author date / topo)
- Show merge commits, first-parent, reflog, stashes, remote branches, superproject refs, and notes
- Keyboard navigation (parent/child/branch)
- Infinite streaming load

**Left panel (`RepoObjectsTree`):**

- Nodes: Local branches (with path folders and ahead/behind), Remotes → remote branches, Tags, Stashes, Submodules (with status), Worktrees
- Search and filter
- Context actions per node type: checkout, merge, rebase, create branch, delete, rename, push, fetch/prune a remote, manage remotes, and so on
- Multi-select
- Filter the grid by selected branches
- Configurable sort and visibility of sections

**Commit info panel (`CommitInfo`):** author/committer and dates, parents and children links, contained in branches/tags, `git describe`, a clickable message with external links (issue trackers), GPG status, and an avatar.

**Dashboard (no repo open):**

- Recent repositories list with categories, pinning, and remote-derived names
- Start actions: create, open, clone, clone GitHub
- Themed background
- `FormRecentReposSettings`

### 6.2 Commit dialog (`FormCommit`, 2,960 lines)

- Unstaged and Staged `FileStatusList` controls with stage/unstage/reset per file, per hunk, and per line. Also *Stage in superproject*.
- Selection filter and grouping (flat / tree / by status). Git grep inside changed files.
- Diff viewer with **line/hunk staging**.
- Commit message editor:
  - spell checker
  - auto-complete (file names, symbols; see `AutoCompletion/`)
  - commit templates (`FormCommitTemplateSettings`)
  - "Show only my messages" history
  - word-wrap rules (`WordWrapper`)
  - line/column indicator
- Options: Amend, Reset author, Sign-off, **GPG sign** (key id), **No verify**, Author override, allow empty, Generate submodule change list.
- Actions: Commit, **Commit & Push**, Reset all changes, Reset unstaged, Reset soft, Stash staged, Create branch.
- Behavior toggles: close after commit, close when all committed, refresh on focus, select staged on entering the message editor.
- Guards: unresolved merge conflicts, empty message, detached HEAD prompt.
- Script hooks: `BeforeCommit` (can cancel) and `AfterCommit`.
- Plugins for the commit form (`IGitPluginForCommit`).

### 6.3 All dialogs (full list)

**Repository**

- Init (`FormInit`), Clone (`FormClone`: depth, single branch, submodules, bare/central), Open directory
- Remotes (`FormRemotes`: add/edit/rename/remove, PuTTY key, default push/pull behavior, colors)
- Submodules (`FormSubmodules`, `FormAddSubmodule`, `FormMergeSubmodule`)
- Worktrees (`FormCreateWorktree`, `FormManageWorktree`)
- Sparse working copy (`FormSparseWorkingCopy`)
- Edit .gitignore (`FormGitIgnore`, `FormAddToGitIgnore`), .gitattributes (`FormGitAttributes`), .mailmap (`FormMailMap`)
- Cleanup (`FormCleanupRepository`: `git clean` modes)
- Verify database / recover lost objects (`FormVerify`)

**Branches, tags, history**

- Create/Rename/Delete branch, Delete remote branch, Checkout branch (local-changes action, new-branch create/reset, tracking), Checkout revision
- Create/Delete tag (lightweight / annotated / signed)
- Merge (no-ff, squash, no-commit, log messages)
- Rebase (onto, interactive, autosquash, preserve merges, continue/skip/abort/edit-todo)
- Cherry-pick, Revert
- Reset current/another branch (soft/mixed/hard/keep/merge), Reset changes
- Bisect (`FormBisect`), Reflog (`FormReflog`)
- Compare to branch (`FormCompareToBranch`), Diff between revisions (`FormDiff`, merge-base aware), `FormCommitDiff`, `FormChooseCommit`, `FormSelectMultipleBranches`
- File history (`FormFileHistory`), including follow renames and a Blame tab
- Blame (`FormBlame`, `BlameControl`, author margin)
- Archive (`FormArchive`: zip/tar, subpath)

**Remote**

- Pull (`FormPull`: merge/rebase/fetch-only, auto-stash, prune, tags, remote branch)
- Push (`FormPush`: single/all/tags/multi-branch grid, force-with-lease, set upstream, recurse submodules)
- `FormRemoteProcess` (credential/SSH/PuTTY handling), `FormPuttyError`

**Stash / conflicts / patches**

- Stash (`FormStash`: save with keep-index / untracked / selected files, apply, pop, drop, preview)
- Resolve conflicts (`FormResolveConflicts` + `MergeConflictHandler`: mergetool, choose ours/theirs/base, binary, 2-way/3-way, `git add`/`rm`)
- Format patch (`FormFormatPatch`: to files or email), Apply patch (`FormApplyPatch`: mailbox/diff, 3-way), View patch (`FormViewPatch`, `PatchGrid`)

**Repo hosting (GitHub plugin via `IRepositoryHostPlugin`)**

- Fork and clone (`ForkAndCloneForm`), View pull requests (`ViewPullRequestsForm`, with PR diff and comments), Create pull request (`CreatePullRequestForm`)

**Helpers / misc**

- `FormProcess` / `FormStatus`: streaming command output with progress and taskbar progress
- `FormEditor` / `FormEdit`: internal file editor
- `FindAndReplaceForm`, `FormGoToLine`, `FormFindInCommitFilesGitGrep`
- `FormQuickItemSelector`, `FormGitCommandLog`, `FormChangeLog`, `FormUpdates` (update check), `FormAbout`, `FormContributors`, `FormDonate`, `FormCommandlineHelp`
- `FormBuildServerCredentials`, Scripts `SimplePrompt` / `FormFilePrompt`
- `FormFixHome` (HOME env), `FormChooseTranslation`, `FormAvailableEncodings`

### 6.4 Settings dialog (`FormSettings`) pages

| Group | Pages |
|---|---|
| Checklist | `ChecklistSettingsPage`: validates git path/version, HOME, username/email, diff/merge tool, SSH client, shell extension |
| Git Extensions | General, Appearance, Appearance-Fonts, Colors, Revision graph/Browse repository (`FormBrowseRepoSettingsPage`), Commit dialog, Diff viewer, Blame viewer, Sorting, Confirmations, Console style, Detailed, Advanced, Build server integration, Revision links, Scripts, Hotkeys, Shell extension, SSH (OpenSSH / PuTTY / other) |
| Git | Git paths (`GitSettingsPage`), Git config (user/email, editor, diff/merge tools, line endings `core.autocrlf`, encodings), Git config advanced |
| Plugins | Per-plugin settings pages |
| Repository | Local/effective git config and distributed repo settings |

`AppSettings` has about **316 typed properties** (sections like Appearance, Confirmations, Detailed, Dialogs, RecentRepositories). It is stored as XML in `GitExtensions.settings`, and a portable mode keeps it next to the exe.

### 6.5 Diff / merge tool presets (`GitCommands/DiffMergeTools`)

Araxis, BeyondCompare 3/4, DiffMerge, KDiff3, Meld, P4Merge, SemanticMerge, Sublime Merge (smerge), TortoiseDiff/TortoiseGitIDiff/TortoiseGitMerge, VS Code, VsDiffMerge, WinMerge. There is also support for custom tools and `git difftool --dir-diff`.

On macOS, keep BeyondCompare, KDiff3, Meld, P4Merge, Sublime Merge, VS Code, and DiffMerge. Add **FileMerge/opendiff** and **Kaleidoscope (ksdiff)**. Hide the Windows-only presets.

### 6.6 Built-in diff viewer (`Editor/`)

- View modes: text, diff, combined diff, range-diff, **difftastic**, git grep, blame, image, hex/binary
- Syntax highlighting, line-number margins (old/new), ANSI color rendering
- Ignore whitespace (kinds), context lines ±, show entire file, show non-printable chars
- Word-level diff highlight, continuous scroll between files
- Copy, find/replace, go to line, open in external editor
- Stage/unstage/reset selected lines or hunks
- Encoding selection
- Commit-message and rebase-todo highlighting strategies

### 6.7 Plugins (`src/plugins`)

| Plugin | Function |
|---|---|
| AutoCompileSubmodules | Build solution files in submodules after update |
| BackgroundFetch | Periodic `git fetch` in the background |
| CreateLocalBranches | Create local tracking branches for all remotes |
| DeleteUnusedBranches | Find and delete merged/obsolete branches |
| FindLargeFiles | Scan history for large blobs |
| GitHub3 | GitHub repo host: fork, PRs, OAuth token (via Git.hub) |
| Gource | Launch the Gource visualization |
| ProxySwitcher | Toggle git http.proxy |
| ReleaseNotesGenerator | Generate release notes from a commit range |
| Statistics / GitStatistics | Commit statistics per author and language (pie charts) |
| Statistics / GitImpact | Impact graph (lines by author over time) |
| BuildServer: AppVeyor, AzureDevOps, GitHubActions, GitLab, Jenkins, TeamCity | Show CI build status per commit in the grid; open the build report |

Plugin contract (`IGitPlugin`): `Id`, `Name`, `Description`, `Icon`, `GetSettings()`, `Register(IGitUICommands)`, `Unregister`, `Execute(GitUIEventArgs) → bool refresh`. There are also specialized interfaces: `IRepositoryHostPlugin`, `IGitPluginForCommit`, and the build-server adapters. Users can load their own plugins from `UserPlugins`, and there is an optional external Plugin Manager.

### 6.8 Scripts engine

- User-defined commands with a command, arguments, an icon, a hotkey, and a "run in console / as git / as PowerShell" choice. They can be shown in the menu bar or the grid context menu.
- Events: `BeforeCommit`, `AfterCommit`, `BeforePull`, `AfterPull`, `BeforePush`, `AfterPush`, `BeforeCheckout`, `AfterCheckout`, `BeforeMerge`, `AfterMerge`, `BeforeFetch`, `AfterFetch`, `ShowInUserMenuBar`. `Before*` scripts can cancel the operation.
- Tokens (`ScriptOptionsParser`):
  - **Selected revision** (`s…`): `{sHash}`, `{sHashes}`, `{sTag}`, `{sBranch}`, `{sLocalBranch}`, `{sRemoteBranch}`, `{sRemoteBranchName}`, `{sRemote}`, `{sRemoteUrl}`, `{sRemotePathFromUrl}`, `{sSubject}`, `{sMessage}`, `{sAuthor}`, `{sCommitter}`, `{sAuthorDate}`, `{sCommitDate}`
  - **Current checkout** (`c…`): `{cHash}`, `{cTag}`, `{cBranch}`, `{cLocalBranch}`, `{cRemoteBranch}`, `{cRemoteBranchName}`, `{cDefaultRemote}`, `{cDefaultRemoteUrl}`, `{cDefaultRemotePathFromUrl}`, `{cSubject}`, `{cMessage}`, `{cAuthor}`, `{cCommitter}`, `{cAuthorDate}`, `{cCommitDate}`
  - **Other**: `{WorkingDir}`, `{RepoName}`, `{UserInput:label=default}`, `{UserFiles}`, `{plugin.name}`

### 6.9 Hotkeys

- `HotkeySettingsManager` groups `HotkeyCommand` entries (a name plus `Keys`) per form: Browse, RevisionGrid, Commit, FileViewer, Blame, Scripts, and others.
- Users can edit them on the Settings → Hotkeys page, with uniqueness checks.
- For Electron, map `Ctrl` ↔ `Cmd` on macOS (`CommandOrControl`).

### 6.10 Theming

- The `AppColor` enum has 56 named colors. They cover panel/editor/line-number backgrounds, selection, highlights, 8 graph branch colors, branch/remote/tag labels, diff section, and a full ANSI palette (normal/bold × fore/back).
- Themes are **CSS files** (for example `.GraphBranch1 { color: #db5b93; }`) with a `.colorblind` variant class.
- Built-in themes: `invariant` (system), `light+`, `dark`, `dark+`. Users can add their own.
- ➜ **Directly reusable in Electron** as CSS custom properties (`--app-graph-branch-1` and so on).

### 6.11 Other cross-cutting features

- **Avatars:** Gravatar, GitHub, custom URL template, and generated initials, with a fallback chain and memory + disk caches.
- **External links / revision links:** regex-based links from commit messages or remotes to issue trackers and web UIs (GitHub, Azure DevOps parsers).
- **GPG:** commit and tag signature verification display.
- **Ahead/behind** badges and **submodule status** (dirty/ahead/behind) computed in the background.
- **Console emulation:** embedded ConEmu terminal tab, Mintty, or plain text. Shells: bash, cmd, PowerShell, pwsh.
- **Output history panel:** a log of executed git commands and their output.
- **Git command log** window and **CommandCache**.
- **Recent/favorite repositories** with categories and path-shortening strategies.
- **Update checker** (GitHub releases), **Changelog**, **Donate**, **Telemetry** (App Insights, opt-in), **BugReporter** (crash dialog that creates a GitHub issue).
- **Spell checker** (NetSpell dictionaries) for commit messages.
- **Auto-completion** in the commit message (file names and code symbols from changed files).
- **Translations:** ~30 languages, `*.xlf` + `*.Plugins.xlf`, SmartFormat pluralization.
- **Windows integration:** taskbar progress, thumbnail toolbar buttons, **jump lists** (recent repos), Explorer shell context menu, `SSH_ASKPASS` native helper, PuTTY/Pageant/plink support, and Visual Studio integration (external repo).

### 6.12 Command-line verbs (`GitExtensions.exe <verb> [args]`)

`about`, `add`/`addfiles`, `apply`/`applypatch [file]`, `blame <file>`, `blamehistory`, `branch`, `browse [path] [--pathFilter=] [-filter] [-commit=]`, `checkout`/`checkoutbranch`, `checkoutrevision`, `cherry`, `cleanup`, `clone [path]`, `commit [--quiet]`, `difftool <file>`, `filehistory <file> [rev]`, `fileeditor <file>`, `formatpatch`, `gitignore`, `init [path]`, `merge [--branch]`, `mergeconflicts`/`mergetool [--quiet]`, `openrepo [path]`, `pull [--rebase|--merge|--fetch] [--quiet] [--remotebranch]`, `push [--quiet]`, `rebase [--branch]`, `remotes`, `revert`/`reset`, `searchfile`, `settings`, `stash`, `synchronize`, `tag`, `viewdiff`, `viewpatch [file]`, `uninstall`.

➜ Keep these verbs in Electron (`process.argv` in main plus `app.requestSingleInstanceLock` / `second-instance`). They make shell integration and editor integration work on both OSes.

---

## 7. Platform-dependency analysis (Windows-only → cross-platform)

| Windows-only piece (where) | Purpose | Electron / cross-platform replacement |
|---|---|---|
| WinForms + `*.Designer.cs` (all of GitUI) | UI | React components + CSS; design tokens from the theme CSS |
| `ICSharpCode.TextEditor` (externals, `Editor/`) | Diff/file viewer, blame | **Monaco Editor** (DiffEditor + decorations) or **CodeMirror 6** (lighter, `@codemirror/merge`); custom gutters for staging lines |
| ConEmu (`ConsoleEmulation/ConEmu`), Mintty | Embedded terminal | **xterm.js + node-pty** |
| `Shells/` (cmd, PowerShell, bash) | Shell choice | Per-OS list: zsh/bash/fish on macOS; pwsh/cmd/Git Bash on Windows |
| Win32 P/Invoke (`Interops/`, CsWin32: user32, gdi32, uxtheme, kernel32 Job Objects, wininet) | Window embedding, custom painting, dark scrollbars, process tree kill, connectivity | Not needed. Use `tree-kill` / `child.kill()` for process trees and `navigator.onLine` / `net.isOnline()` for connectivity |
| Windows API Code Pack (`TaskbarProgress`, `WindowsJumpListManager`, `WindowsThumbnailToolbarButton`) | Taskbar progress, jump list | `win.setProgressBar()` (both OSes: Dock/taskbar), `app.setJumpList()` (Win), `app.dock.setMenu()` + `app.addRecentDocument()` (macOS) |
| Registry (`AppSettings`, `ShellExtensionManager`, `CheckSettingsLogic`, `SshSettingsPage`, `VsDiffMerge`, `DpiUtil`, `WebBrowserEmulationMode`) | Locate git/tools, shell ext registration | PATH probing + well-known install paths per OS; `where`/`which`; keep a Windows-only registry probe through `winreg`/`reg query` when needed |
| `AdysTech.CredentialManager` (`CredentialsManager`) | Store build-server/GitHub tokens | Electron **`safeStorage`** + encrypted file, or `keytar` (macOS Keychain / Windows Credential Manager) |
| `GitExtensionsShellEx` (C++ COM) | Explorer context menu | **Windows:** registry verbs written by the NSIS/MSIX installer (`HKCU\Software\Classes\Directory\shell\GitExtensions\…`) that call the app with a CLI verb. **macOS:** a Finder **Quick Action / Services** entry (Automator workflow or a small Finder Sync extension) that calls `gitext browse <path>` |
| `GitExtSshAskPass` (native) | SSH passphrase prompt | Ship a tiny Node/Electron askpass script (`SSH_ASKPASS` + `SSH_ASKPASS_REQUIRE=force`, `GIT_ASKPASS`) that talks to the running app over IPC or a local socket and shows a renderer prompt |
| PuTTY / plink / Pageant | Windows SSH | Keep as an **optional Windows-only** mode; default to OpenSSH everywhere (macOS Keychain + ssh-agent) |
| `FileSystemWatcher` | Status monitor | `@parcel/watcher` (native, fast, recursive on macOS FSEvents / Windows ReadDirectoryChangesW) or `chokidar` |
| WiX MSI installer | Install | **electron-builder**: NSIS/MSIX (Win), DMG + notarized `.app` (macOS); auto-update through `electron-updater` |
| App Insights telemetry | Telemetry | Optional; any opt-in analytics or none |
| NetSpell dictionaries | Spell check | Chromium's built-in spellchecker (`session.setSpellCheckerLanguages`) — free in Electron |
| `WebBrowserControl` (IE emulation) | HTML help pages | Native in Chromium |
| Path conversions (`GetWindowsPath`, Cygwin/WSL copy-path) | Windows paths | Node `path` + a small `toGitPath()`; keep WSL/Cygwin copy-path only on Windows |
| `core.autocrlf` defaults, CRLF assumptions | Line endings | Per-OS defaults in the Checklist page (`true` on Windows, `input` on macOS) |
| MEF plugin loading (.NET DLLs) | Plugins | A JS/TS plugin API (see §8.6). Existing .NET plugins **cannot** be loaded; built-ins must be rewritten |

---

## 8. Proposed Electron target architecture

### 8.1 Tech stack

| Concern | Choice | Rationale |
|---|---|---|
| Shell | **Electron** (latest stable), `contextIsolation: true`, `sandbox: true`, `nodeIntegration: false` | Security; one codebase for macOS and Windows |
| Build | **electron-vite** (or Vite + electron-forge) | Fast HMR for main, preload, and renderer |
| Language | **TypeScript strict** everywhere | Mirrors C# type safety; shared model types |
| UI | **React 19** + a state store (**Zustand** or Redux Toolkit) + **TanStack Query** for engine calls | Mature; matches a dialog-heavy app |
| Components | Radix UI / shadcn-style primitives, or Fluent UI React v9 | Accessible menus, dialogs, splitters, context menus |
| Layout | `react-resizable-panels` or `allotment` | Splitters like WinForms `SplitContainer` |
| Revision grid | **Custom virtualized canvas** (TanStack Virtual for rows + Canvas 2D for lanes) | 100k+ commits with smooth scrolling; ports `RevisionGraph` lane logic |
| Diff / editor | **Monaco** (DiffEditor + gutters) *or* CodeMirror 6 | Syntax highlighting, large files, decorations for line staging |
| Terminal | **xterm.js + node-pty** | Replaces ConEmu/Mintty |
| File watch | **@parcel/watcher** | Replaces FileSystemWatcher |
| Settings | JSON (`electron-store` or custom) + JSON schema; import from `GitExtensions.settings` XML | Keep the key names of `AppSettings` |
| Secrets | `safeStorage` / `keytar` | Replaces Credential Manager |
| i18n | **i18next**; convert `*.xlf` with a script | Reuses ~30 existing translations |
| Tests | **Vitest** (engine and parsers, ported fixtures), **Playwright for Electron** (E2E) | Mirrors NUnit + UI.IntegrationTests |
| Packaging | **electron-builder** + `electron-updater`; macOS notarization, Windows code signing | Replaces WiX |
| Monorepo | **pnpm workspaces** (or npm workspaces) | Clean separation, like the .NET projects |

### 8.2 Process model

```
┌──────────────────────── Main process (Node) ─────────────────────────┐
│ app lifecycle, windows, menus (native macOS menu bar!), CLI verbs,   │
│ single-instance, auto-update, OS integration (dock/taskbar/jumplist) │
│                                                                      │
│  services/                                                           │
│   ├─ RepoSessionManager  (one GitModule per open repo/submodule)     │
│   ├─ SettingsService      (AppSettings + git config)                 │
│   ├─ WatcherService       (@parcel/watcher → status monitor)         │
│   ├─ PluginHost           (utility process, see 8.6)                 │
│   ├─ ScriptsService, HotkeyService, ThemeService, AvatarService      │
│   └─ AskPassServer        (local IPC for SSH/GIT askpass prompts)    │
│                                                                      │
│  packages/git-core  ← port of Extensibility + GitCommands            │
│   (Executable → child_process.spawn, ArgumentBuilder, Commands,      │
│    parsers, models, CommandCache)                                    │
└───────────────▲──────────────────────────────────────────────────────┘
                │ typed IPC (ipcMain.handle / MessagePort streams)
┌───────────────┴──────── Preload (contextBridge) ─────────────────────┐
│ window.gitext = { repo, commands, settings, events, terminal, … }    │
└───────────────▲──────────────────────────────────────────────────────┘
                │
┌───────────────┴──────── Renderer (React) ────────────────────────────┐
│ Browse window: LeftPanel | RevisionGrid | CommitInfo/Diff/Tree tabs  │
│ Dialogs (as modal routes or child windows), Settings, Dashboard      │
└──────────────────────────────────────────────────────────────────────┘
```

- **Long-running reads** such as `git log` over big repos run in a `utilityProcess`, or at least stream in chunks. Revisions go to the renderer through a `MessagePort` in batches (the equivalent of the Rx `IObservable` in `RevisionReader`).
- **Remote operations** (fetch/pull/push/clone) stream stdout/stderr progress to a renderer "process dialog", which replaces `FormProcess`/`FormRemoteProcess`. They are cancellable.
- **Repo-changed events** replace `RepoChangedNotifier`: the main process broadcasts `repo:changed` and the renderer invalidates its queries.

### 8.3 Proposed monorepo layout for `gitextension/`

```
gitextension/
├── docs/researchs/                  ← this report
├── package.json / pnpm-workspace.yaml
├── apps/
│   └── desktop/                     # Electron app
│       ├── src/main/                # main process: windows, menus, IPC handlers, services, CLI verbs
│       ├── src/preload/             # contextBridge API (typed)
│       ├── src/renderer/            # React app
│       │   ├── app/                 # shell, routing, providers, theming
│       │   ├── features/
│       │   │   ├── browse/          # FormBrowse equivalent
│       │   │   ├── revision-grid/   # graph + columns
│       │   │   ├── left-panel/      # RepoObjectsTree
│       │   │   ├── commit-info/
│       │   │   ├── diff-viewer/     # Monaco-based FileViewer
│       │   │   ├── commit/          # FormCommit
│       │   │   ├── dialogs/         # push, pull, merge, rebase, stash, … (one folder each)
│       │   │   ├── settings/        # pages
│       │   │   ├── dashboard/
│       │   │   └── terminal/
│       │   └── components/          # shared UI (FileStatusList, BranchSelector, ProcessDialog…)
│       └── electron-builder.yml
├── packages/
│   ├── git-core/                    # ≈ GitExtensions.Extensibility + GitCommands (pure TS, no Electron)
│   │   ├── exec/                    # Executable, ExecutionResult, CommandCache, encoding
│   │   ├── args/                    # ArgumentBuilder, quoting
│   │   ├── commands/                # Commands factory (IGitCommand w/ accessesRemote/changesRepoState)
│   │   ├── parsers/                 # RevisionReader, status porcelain v2, ls-tree, refs, blame, diff
│   │   ├── models/                  # ObjectId, GitRevision, GitRef, GitItemStatus, …
│   │   ├── module/                  # GitModule (IGitModule)
│   │   ├── settings/                # AppSettings schema, git-config layering
│   │   └── tools/                   # diff/merge tool presets per OS
│   ├── graph/                       # lane layout (port of RevisionGraph/*), pure TS, testable
│   ├── ipc-contract/                # shared channel names + request/response types (zod)
│   ├── plugin-api/                  # public plugin SDK (≈ IGitPlugin)
│   ├── i18n/                        # converted xlf → json, tooling
│   └── themes/                      # invariant/light+/dark/dark+ as CSS variables
├── plugins/                         # rewritten built-in plugins (TS)
└── tests/
    ├── fixtures/                    # ported git-output fixtures from GitCommands.Tests
    └── e2e/                         # Playwright-Electron
```

### 8.4 IPC contract (sketch)

```ts
// packages/ipc-contract
interface GitCommand { args: string[]; accessesRemote: boolean; changesRepoState: boolean }

interface RepoApi {
  open(path: string): Promise<RepoInfo>;               // → RepoSessionManager
  getRefs(repoId: string): Promise<GitRef[]>;
  streamRevisions(repoId: string, filter: RevisionFilter): MessagePort; // batches of GitRevision
  getStatus(repoId: string): Promise<GitItemStatus[]>;
  getDiff(repoId: string, req: DiffRequest): Promise<DiffResult>;
  run(repoId: string, cmd: GitCommand): ProcessHandle; // streamed output, cancel(), exitCode
  stage/unstage/resetLines(...);                       // patch-based partial staging
}
events: 'repo:changed', 'repo:status', 'process:output', 'askpass:prompt'
```

Rules carried over from the original:

- Only `git-core` spawns git. All args go through `ArgumentBuilder`.
- Prefer `-z` / porcelain output.
- Every mutating command declares `changesRepoState`.

### 8.5 Rendering the revision graph

- Port `RevisionGraph`, `Lane*`, `LaneInfoProvider`, `RevisionGraphSegment`, and `BranchFinder` from `GitUI/UserControls/RevisionGrid/Graph` into `packages/graph` as pure TypeScript with unit tests.
- Render only visible rows (virtualized). Draw lanes on a `<canvas>` per viewport, and render labels and columns as DOM, or draw everything on canvas for maximum speed.
- Keep the column providers as React column definitions: Graph, Avatar, Message+refs, Author, Date, CommitId, BuildStatus, Notes.
- Colors come from the `--graph-branch-1..8` CSS variables mapped from `AppColor`.

### 8.6 Plugin system

- Define `@gitext/plugin-api` with the same concepts as `IGitPlugin`: `id`, `name`, `description`, `icon`, `settings` (a schema), `register(ctx)`, `execute(ctx) → {refresh}`. Also define `RepositoryHostPlugin` and `BuildServerAdapter`.
- Run plugins in a **utilityProcess** (isolated from the renderer). The context gives them a restricted `git-core` facade, UI contributions (menu items, grid columns, settings pages as JSON-schema forms), and events.
- Load plugins from `plugins/` (built-in) and a `UserPlugins` folder (npm-style packages).
- Rewrite the built-ins in TypeScript, in priority order: GitHub (or a generic forge: GitHub/GitLab/Azure), BuildServer adapters (GitHub Actions, GitLab, Azure DevOps, Jenkins, TeamCity, AppVeyor), BackgroundFetch, DeleteUnusedBranches, FindLargeFiles, CreateLocalBranches, Statistics (charts), ReleaseNotesGenerator, ProxySwitcher, Gource (launcher), AutoCompileSubmodules (Windows/VS-specific, low priority).

### 8.7 Cross-platform UX notes

- Use the **native macOS menu bar** (app menu with About/Settings/Quit per Apple HIG). Windows keeps the in-window menu, with `titleBarStyle` or `titleBarOverlay` if you want a custom title bar.
- Map hotkeys with `CommandOrControl`. Swap Ctrl-based defaults to Cmd on macOS, and avoid conflicts with macOS system shortcuts.
- Dialogs: modal overlay in the renderer for most. Use separate `BrowserWindow`s for File History, Blame, Commit (optional), and Settings, because the original opens them as independent windows.
- Follow the OS dark mode with `nativeTheme.shouldUseDarkColors` and map it to `light+` / `dark+`.
- Paths: never assume `\`. Show native paths and pass POSIX paths to git.
- Git discovery:
  - **macOS:** `/usr/bin/git` (Xcode CLT), `/opt/homebrew/bin/git`, `/usr/local/bin/git`
  - **Windows:** `Program Files\Git\cmd\git.exe`, then the registry and PATH

  Check version ≥ 2.43.

---

## 9. C# → TypeScript mapping

| Original (C#) | New (TS/Electron) |
|---|---|
| `GitExtensions.Extensibility` (contracts, models, `ArgumentBuilder`) | `packages/git-core/{models,args}` + `packages/plugin-api` |
| `IExecutable` / `Executable` / `ExecutableExtensions` / `ExecutionResult` | `git-core/exec` (spawn, `getOutput`, `runCommand`, `execute`, streaming) |
| `Commands` (+ `.Arguments`, `.GitCommand`, `.RebaseOptions`) | `git-core/commands` (one function per op, returns `GitCommand`) |
| `GitModule` / `IGitModule` | `git-core/module/GitModule.ts` (same method names, async) |
| `RevisionReader`, `GetAllChangedFilesOutputParser`, `GitTreeParser`, `GitBlameParser`, `PatchProcessor` | `git-core/parsers/*` |
| `CommandCache` | LRU cache in `git-core/exec` |
| `AppSettings`, `SettingsPath`, `DistributedSettings`, git-config layers | `git-core/settings` + main `SettingsService` |
| `GitUICommands` (+ `Start*Dialog`) | Renderer `useCommands()` hooks + main IPC handlers; dialog opener service |
| `RepoChangedNotifier` | `repo:changed` event + query invalidation |
| `FormProcess` / `FormRemoteProcess` / `FormStatus` | `<ProcessDialog>` streaming component + askpass bridge |
| `FormBrowse` (+ partials) | `features/browse` (Layout, Toolbar, Menus, CommitDetails) |
| `RevisionGridControl` + `Graph/*` + `Columns/*` | `features/revision-grid` + `packages/graph` |
| `RepoObjectsTree` + nodes | `features/left-panel` (virtualized tree) |
| `FileStatusList` | `components/FileStatusList` (flat/tree/grouped, virtualized) |
| `FileViewer` / `Editor/Diff/*` | `features/diff-viewer` (Monaco + highlight services) |
| `BlameControl` | `features/blame` (Monaco + author gutter) |
| `FormCommit` | `features/commit` |
| Settings dialog + pages + `SettingControlBindings` | `features/settings` (schema-driven forms) |
| `ScriptsEngine` | main `ScriptsService` + token parser (port `ScriptOptionsParser` incl. tests) |
| `HotkeySettingsManager` | `HotkeyService` + renderer keybinding registry |
| `ThemeLoader` / `AppColor` / theme CSS | `packages/themes` (CSS variables) + ThemeService |
| `TranslationString` / `.xlf` / `update-loc.cmd` | i18next JSON + `scripts/extract-i18n` + `scripts/import-xlf` |
| `PluginRegistry` / MEF | `PluginHost` (utilityProcess) |
| `AvatarService` + providers | main `AvatarService` (fetch + disk cache in `userData`) |
| `ConsoleEmulation` / `Shells` | `features/terminal` (xterm.js) + node-pty in main |
| `GitStatusMonitor` | `WatcherService` (@parcel/watcher + debounce, same intervals) |
| `BugReporter` / Telemetry | `crashReporter` + an optional "report issue" dialog |
| `GitExtensionsShellEx` / installer | Installer-registered context verbs (Win) + Finder Quick Action (macOS) → CLI verbs |
| `ThreadHelper` / `AsyncLoader` / `CancellationTokenSequence` | async/await + `AbortController`; "latest request wins" helper |

---

## 10. Migration plan (phased)

### Phase 0: Foundations (1–2 weeks)

- Set up the monorepo (pnpm), electron-vite, TypeScript strict, ESLint/Prettier, Vitest, Playwright, electron-builder (unsigned dev builds for macOS and Windows), and CI on `macos-latest` + `windows-latest`.
- Build the `ipc-contract`, the preload bridge, and the theme CSS variables from `invariant.css`, `light+.css`, and `dark+.css`.

### Phase 1: `git-core` engine (2–4 weeks)

- Executable/spawn, encoding (UTF-8, `iconv-lite` for commit encodings), `ArgumentBuilder`, `Commands`, `GitModule` read APIs, and the parsers (log, status v2, refs, ls-tree, diff, blame, stash, worktree, submodule status, ahead/behind, GPG).
- **Port fixtures from `tests/app/UnitTests/GitCommands.Tests`** as Vitest tests.
- Git discovery, version check, and the Checklist logic.

### Phase 2: Browse window MVP (3–5 weeks)

- Dashboard (recent repos), open repo, the RevisionGrid (streaming, graph lanes, columns, artificial WorkTree/Index rows, quick search, filters), the left panel (branches/remotes/tags/stashes/submodules/worktrees), the commit info panel, the File tree tab, and the Diff tab (Monaco).
- Watcher-driven status badge. Repo-changed refresh.

### Phase 3: Commit & local operations (3–4 weeks)

- `FormCommit` parity: staging by file, hunk, and line; message editor with templates, history, spellcheck, and auto-complete; amend, sign-off, GPG, no-verify; Commit & Push.
- Create/rename/delete branch, checkout (local-changes handling, auto-stash), tags, stash dialog, reset dialogs, cherry-pick, revert, clean.

### Phase 4: Remote operations & credentials (2–3 weeks)

- Process dialog with streaming progress. Pull (merge/rebase/fetch, auto-stash), push (force-with-lease, multi-branch, tags), clone, remotes dialog.
- Askpass bridge (SSH/HTTPS), credential helper integration (`git-credential-manager` on Windows, `osxkeychain` on macOS), and optional PuTTY on Windows.

### Phase 5: Advanced history operations (3–4 weeks)

- Merge, rebase (interactive todo editor with the rebase-todo highlighter; continue/skip/abort), conflict resolution (mergetool presets per OS, ours/theirs, binary), bisect, reflog, file history + blame windows, compare/diff dialogs, range-diff, format/apply/view patch, archive, submodules, worktrees, sparse checkout, `.gitignore`/`.gitattributes`/`.mailmap` editors, verify/recover lost objects.

### Phase 6: Settings, hotkeys, scripts, themes, i18n (2–3 weeks)

- All settings pages (schema-driven), import of the existing `GitExtensions.settings` XML, hotkeys editor (Cmd/Ctrl aware), scripts engine with events and tokens, theme selector + user themes (CSS), and XLIFF → i18next import for all languages.

### Phase 7: Plugins & integrations (3–5 weeks)

- Plugin host + SDK. Rewrite GitHub/forge (PRs, fork), build-server adapters, BackgroundFetch, and the remaining plugins.
- Avatars, external links, the embedded terminal (xterm.js), and the output history / git command log.

### Phase 8: OS integration & release (2 weeks)

- CLI verbs + single instance. Windows Explorer context verbs through the installer. macOS Finder Quick Action.
- Dock/taskbar progress, jump list and dock menu.
- Auto-update, code signing and notarization, crash reporting, and an opt-in telemetry decision.

**MVP cut (Phases 0–4):** browse, commit, branch, stash, pull, push, clone on both OSes. That covers roughly 80% of daily usage.

---

## 11. Risks & mitigations

| Risk | Mitigation |
|---|---|
| Revision-grid performance on huge repos (Linux kernel scale) | Streaming parser in a utility process, virtualized canvas rendering, incremental lane layout, benchmarks in CI |
| Diff viewer parity (line staging, combined diff, difftastic, encodings) | Monaco decorations + custom gutter; build patches for partial staging with `git apply --cached` (port `PatchProcessor`/`PatchManager` logic) |
| Encodings (non-UTF-8 commit encodings, file encodings) | Read raw `Buffer`s, decode with `iconv-lite` according to `i18n.commitEncoding` / `i18n.logOutputEncoding` |
| Large scope (~200k LOC) | Phase strictly; treat `.github/copilot-docs/L3-flows` as the spec for each flow; port tests first |
| Credentials / SSH prompts across OSes | Askpass bridge + defer to system credential helpers; test on both OSes in CI |
| Plugin ecosystem breakage (.NET plugins unusable) | Publish a TS plugin SDK early; rewrite the built-ins; document migration |
| Windows-specific workflows (PuTTY, WSL paths, VS integration) | Keep them as Windows-only optional modules behind a `process.platform` check |
| Electron security | contextIsolation + sandbox, no remote content in privileged windows, validated IPC (zod), CSP |
| macOS signing and notarization | Set up Apple Developer ID early in Phase 0 |

---

## 12. Reusable assets from the original repo

1. **Theme CSS** (`src/app/GitUI/Themes/*.css`), converted to CSS variables almost 1:1.
2. **Translations** (`src/app/GitUI/Translation/*.xlf`, `*.Plugins.xlf`), converted to i18next JSON with a script.
3. **Icons** (`src/app/GitUI/Resources/Icons`, ~500 files), reusable after a license check (the project is GPL-3.0; see `LICENSE.md`).
4. **Git-output test fixtures** from `tests/app/UnitTests/GitCommands.Tests`.
5. **Flow specs** in `.github/copilot-docs/L3-flows/*.md`: commit, push, pull, merge, rebase, stash, checkout, clone, conflicts, submodules, diff/blame, file history, revision grid.
6. **Settings key names** in `AppSettings.cs` and `GitExtensions.settings`, for a settings import and migration path.
7. **Diff/merge tool command-line presets** in `GitCommands/DiffMergeTools/*.cs`.
8. **Log format strings and notes marker** in `RevisionReader.cs`.

> ⚖️ **License:** Git Extensions is **GPL-3.0**. A port that copies or translates its code, icons, or translations is a derivative work and must also be GPL-3.0 compatible. If the new project needs a different license, do a clean-room re-implementation from the behavior specs only, and do not reuse assets.

---

## Appendix A: `IGitModule` public surface (~138 members)

AddInteractiveAsync, AddRemote, ApplyPatch, AssumeUnchangedFiles, BatchUnstageFiles, Blame, CheckBranchFormat, CheckoutFiles, DeleteTag, EditNotes, ExistsMergeCommit, FetchCmd, FormatBranchName, FormatPatch, GetAllBranchesWhichContainGivenCommit, GetAllChangedFiles, GetAllChangedFilesWithSubmodulesStatus, GetAllTagsWhichContainGivenCommit, GetCombinedDiffContent, GetCombinedDiffFileList, GetCommitCount, GetConflictAsync, GetConflictsAsync, GetCurrentChangesAsync, GetCurrentCheckout, GetCurrentRemote, GetCurrentSubmoduleLocalPath, GetCustomDiffMergeTools, GetDescribe, GetDiffFiles, GetDiffFilesWithSubmodulesStatus, GetDiffFilesWithUntracked, GetEffectiveSetting(s), GetFileBlobHash, GetFileContentsAsync, GetFileStreamAsync, GetFileText, GetFullTree, GetGrepFileAsync, GetGrepFilesStatus, GetIgnoredFiles, GetIndexFilesWithSubmodulesStatus, GetLocalSettings, GetLocalTrackingBranchName, GetMergeBase, GetMergedBranches(Async), GetMergedRemoteBranches, GetParentRevisions, GetParents, GetPathForGitExecution, GetPreviousCommitMessages, GetPuttyKeyFileForRemote, GetRangeDiffAsync, GetRebaseDir, GetRefs, GetRemoteBranch(es), GetRemoteColors, GetRemoteNames, GetRemoteServerRefs, GetRemotesAsync, GetRevision, GetSelectedBranch, GetSetting(s), GetSingleDifftoolAsync, GetStashDiffFiles, GetStashes, GetStatusText, GetSubmodule*, GetSubmodulesConfigFile, GetSubmodulesInfo, GetSubmodulesLocalPaths, GetTagMessage, GetTopModule, GetTree, GetTreeFiles, GetWindowsPath, GetWorkTreeFiles, GetWorktrees, GitStatus, HandleConflictSelectSide, HandleConflictsSaveSide, HasSubmodules, InTheMiddleOfAction/Bisect/ConflictedMerge/Merge/Patch/Rebase, InvalidateGitSettings, IsBareRepository, IsDetachedHead, IsDirtyDir, IsMerge, IsRunningGitProcess, IsSubmodule, IsValidGitWorkingDir, OpenFilesWithDifftool, OpenWithDifftool(DirDiff), ParseRefs, PullCmd, ReEncodeCommitMessage, ReEncodeStringFromLossless, RemoveConfigSection, RemoveRemote, RenameRemote, Reset, ResetAllChanges, ResetChanges, ResetInteractiveAsync, ResetRemoteColors, ResolveGitInternalPath, RevParse, RunGitK, RunGui, RunMergeTool, SaveBlobAs(Async), SetSetting, ShowObject, SkipWorktreeFiles, StageFile(s), StopTrackingFile, TryResolvePartialCommitId, UnlockIndex, UnsetSetting, UnstageFile(s).

## Appendix B: `Commands` factory operations

Abort, AbortMerge, AbortRebase, AddSubmodule, ApplyDiffPatch, ApplyMailboxPatch, Branch, Checkout, CheckoutBranch, CherryPick, Clean, CleanSubmodules, Clone, Commit, ContinueBisect, ContinueMerge, ContinueRebase, CreateOrphan, CreateTag, DeleteBranch, DeleteRemoteBranches, EditTodoRebase, GetAllChangedFiles, GetCurrentChanges, GetGitSettings, GetRefs, GetSelectedBranch, MergeBranch, MergedBranches, Push, PushAll, PushMultiple, PushTag, Rebase, Remove, RemoveConfigSection, RenameBranch, Reset, Resolved, Revert, SetGitSetting, Skip, SkipRebase, StartBisect, StashSave, StopBisect, SubmoduleSync, SubmoduleUpdate, UpdateRef.

## Appendix C: `GitUICommands` dialog entry points

StartAddFilesDialog, StartAddToGitIgnoreDialog, StartAmendCommitDialog, StartApplyPatchDialog, StartArchiveDialog, StartBrowseDialog, StartCheckoutBranch, StartCheckoutRemoteBranch, StartCheckoutRevisionDialog, StartCherryPickDialog, StartCleanupRepositoryDialog, StartCloneDialog, StartCommandLineProcessDialog, StartCommitDialog, StartCompareRevisionsDialog, StartCreateBranchDialog, StartCreateTagDialog, StartDeleteBranchDialog, StartDeleteRemoteBranchDialog, StartDeleteTagDialog, StartEditGitAttributesDialog, StartEditGitIgnoreDialog, StartFileEditorDialog, StartFixupCommitDialog, StartFormCommitDiff, StartFormatPatchDialog, StartGeneralSettingsDialog, StartGitCommandProcessDialog, StartInitializeDialog, StartInteractiveRebase, StartMailMapDialog, StartMergeBranchDialog, StartPluginSettingsDialog, StartPullDialog, StartPullDialogAndPullImmediately, StartPushDialog, StartRebase, StartRebaseDialog, StartRebaseDialogWithAdvOptions, StartRemotesDialog, StartRenameDialog, StartRepoSettingsDialog, StartResetChangesDialog, StartResetCurrentBranchDialog, StartResolveConflictsDialog, StartRevertCommitDialog, StartSettingsDialog, StartSparseWorkingCopyDialog, StartSquashCommitDialog, StartStashDialog, StartSubmodulesDialog, StartSyncSubmodulesDialog, StartTheContinueRebaseDialog, StartUpdateSubmoduleDialog, StartUpdateSubmodulesDialog, StartVerifyDatabaseDialog, StartViewPatchDialog.

These map one-to-one to **renderer dialog routes** in the new app.

## Appendix D: `AppColor` theme tokens

PanelBackground, EditorBackground, LineNumberBackground, AuthoredHighlight, Selection, HighlightAllOccurences, InactiveSelectionHighlight, GraphBranch1–8, GraphNonRelativeBranch, Branch, RemoteBranch, Tag, OtherTag, DiffSection, AnsiTerminal{Black,Red,Green,Yellow,Blue,Magenta,Cyan,White}{Fore,Back}{Normal,Bold}.

## Appendix E: Key source files to read while porting

| Topic | File |
|---|---|
| Bootstrap | `src/app/GitExtensions/Program.cs` |
| CLI verbs, dialog hub | `src/app/GitUI/GitUICommands.cs` (2,146 lines) |
| Repo facade | `src/app/GitCommands/Git/GitModule.cs` (4,137 lines) |
| Commands | `src/app/GitCommands/Git/Commands.cs`, `Commands.Arguments.cs` |
| Log parsing | `src/app/GitCommands/RevisionReader.cs` |
| Status parsing | `src/app/GitCommands/Git/GetAllChangedFilesOutputParser.cs` |
| Graph | `src/app/GitUI/UserControls/RevisionGrid/Graph/*` |
| Grid control | `src/app/GitUI/UserControls/RevisionGrid/RevisionGridControl.cs` (3,600 lines) |
| Main window | `src/app/GitUI/CommandsDialogs/FormBrowse*.cs` |
| Commit | `src/app/GitUI/CommandsDialogs/FormCommit.cs` |
| Status monitor | `src/app/GitUI/CommandsDialogs/BrowseDialog/GitStatusMonitor.cs` |
| Settings | `src/app/GitCommands/Settings/AppSettings.cs` |
| Themes | `src/app/GitUI/Themes/*.css`, `src/app/GitExtUtils/GitUI/Theming/AppColor.cs` |
| Scripts | `src/app/GitUI/ScriptsEngine/*` |
| Plugins | `src/app/GitExtensions.Extensibility/Plugins/IGitPlugin.cs`, `src/app/GitUI/Plugin/PluginRegistry.cs` |
| Architecture docs | `.github/copilot-docs/` (L0 primer → L1 → L2 → L3 flows) |
