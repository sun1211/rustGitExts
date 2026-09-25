# Phase 6: Parity release (v1.0)

**Goal:** everything else the original has, so the desktop app reaches full parity and ships **v1.0.0**:

- the settings dialog (all pages) and the checklist/first-run
- import from Git Extensions
- scripts, hotkeys, themes, and language UIs
- avatars and revision links
- the plugin system with the built-in plugins, forge (GitHub), and CI build status
- the embedded console and external tools
- OS integration (Windows + macOS), installers, auto-update, and signing

**Gate:**
- The parity audit (P6-25) marks every item in research §6 as `done` or `out-of-scope (D9)`.
- Signed and notarized installers (P6-23) for Windows x64/arm64 and macOS universal.
- Auto-update verified from v0.9 to v1.0.
- Full E2E green.

**Waves:**
- **A:** P6-01, P6-04, P6-05, P6-10, P6-11, P6-12, P6-18, P6-19, P6-20, P6-21
- **B:** P6-02, P6-03 (need 01), P6-06, P6-07, P6-08, P6-09, P6-13, P6-14 (need 12)
- **C:** P6-15, P6-16, P6-17 (need 12), P6-22, P6-24
- **D:** P6-23 (human), P6-25 (audit)

---

### P6-01 · Settings dialog framework
- **Lane:** UI + CORE-S · **Size:** L · **Agent fit:** any
- **Depends on:** P1-29, P1-23, P2-06
- **Read first:** `$ORIG/src/app/GitUI/CommandsDialogs/FormSettings.cs`, `SettingsDialog/{SettingsPageBase,RepoDistSettingsPage,ConfigFileSettingsPage,SettingsPageReference}*.cs` (search the tree), `$ORIG/src/app/GitUI/SettingControlBindings/*`, `$ORIG/src/app/GitUI/UserControls/Settings/*`; tests `GitUI.Tests/SettingControlBindings/*`, `GitUI.Tests/CommandsDialogs/SettingsDialog/*`.
- **Creates / modifies:** `packages/core/src/services/settings/{settings-service.ts,page-model.ts,scopes.ts,index.ts}`, `packages/protocol/src/services/settings.ts`, `packages/ui-dom/src/settings/{settings-window.tsx,page-tree.tsx,settings-search.tsx,schema-form.tsx,controls/*.tsx,scope-switcher.tsx}` + tests; a desktop window kind `settings`.
- **Steps:**
  1. The page tree matches the original's structure (Checklist; Git Extensions → pages; Git → pages; Plugins → per plugin; Repository → local/distributed/effective).
  2. `schema-form` renders the controls from schema metadata (bool, enum, number, string, path picker, font, colour, list). Custom pages plug in by id.
  3. Scopes: for distributed settings, choose between effective, local repo, distributed repo (`.git/GitExtensions.settings`), and global, as the original did. Git config pages: global / local / system (read-only).
  4. OK/Cancel/Apply semantics with validation. The `Saved` event triggers app-wide refresh.
- **Acceptance:**
  - [ ] The binding tests are ported.
  - [ ] Search finds settings by label and key.

### P6-02 · Settings pages batch A (Git Extensions group)
- **Lane:** UI · **Size:** L · **Agent fit:** any (split per page if needed: P6-02a…l)
- **Depends on:** P6-01
- **Read first:** `$ORIG/src/app/GitUI/CommandsDialogs/SettingsDialog/Pages/{GeneralSettingsPage,AppearanceSettingsPage,AppearanceFontsSettingsPage,ColorsSettings/*,FormBrowseRepoSettingsPage,CommitDialogSettingsPage,DiffViewerSettingsPage,BlameViewerSettingsPage,SortingSettingsPage,ConfirmationsSettingsPage,DetailedSettingsPage,AdvancedSettingsPage}.cs` (+ Designers for labels, grouping, and the order).
- **Creates / modifies:** `packages/ui-dom/src/settings/pages/{general,appearance,fonts,colors,browse-repo,commit-dialog,diff-viewer,blame-viewer,sorting,confirmations,detailed,advanced}.tsx` + tests; i18n `settings/*.json`.
- **Acceptance:**
  - [ ] Every control from the original pages exists (a checklist in the PR: original control → new field). Windows-only options are hidden on macOS via the schema `windowsOnly`.

### P6-03 · Settings pages batch B (Git + integrations)
- **Lane:** UI · **Size:** L · **Agent fit:** any (split per page)
- **Depends on:** P6-01, P4-02, P4-10
- **Read first:** `Pages/{GitSettingsPage,GitConfigSettingsPage,GitConfigSettingsPageController,GitConfigAdvancedSettingsPage,SshSettingsPage,RevisionLinksSettingsPage,BuildServerIntegrationSettingsPage,ShellExtensionSettingsPage,ConsoleStyleSettingsPage,GitRootIntroductionPage,FormFixHome,FormChooseTranslation}.cs`, `SettingsDialog/FormAvailableEncodings.cs`.
- **Creates / modifies:** `packages/ui-dom/src/settings/pages/{git-paths,git-config,git-config-advanced,ssh,revision-links,build-server,shell-integration,console-style,encodings}.tsx` + tests.
- **Notes:** the "Shell extension" page becomes "OS integration": the Windows Explorer verbs toggle (P6-20) and the macOS Quick Action install (P6-21). The "Fix HOME" logic applies on Windows only.
- **Acceptance:**
  - [ ] Every original control is mapped or listed as removed, with the reason.

### P6-04 · Checklist page + first-run wizard
- **Lane:** CORE-F + UI · **Size:** M · **Agent fit:** any
- **Depends on:** P4-02, P6-01
- **Read first:** `Pages/ChecklistSettingsPage.cs`, `CheckSettingsLogic.cs`, `Program.cs` (the first-run translation + telemetry prompts, `CheckSettings`).
- **Creates / modifies:** `packages/core/src/features/checklist/{checklist.ts,index.ts}` (aggregates the git version, user.name/email, merge/diff tool, credential helper, SSH, autocrlf per OS, and HOME on Windows), `packages/ui-dom/src/settings/pages/checklist.tsx`, `packages/ui-dom/src/first-run/first-run-wizard.tsx` + tests.
- **Steps:**
  1. First run: language → import from Git Extensions (P6-05, if found) → identity check → theme. **No telemetry prompt** (D9).
  2. Each checklist item has a status, an explanation, and a fix button that opens the right page or runs a git config set.
- **Acceptance:**
  - [ ] Each check is unit-tested.
  - [ ] The wizard can be skipped and resumed.

### P6-05 · Import from Git Extensions wizard
- **Lane:** CORE-F + UI · **Size:** M · **Agent fit:** local-win (+ fixture tests anywhere)
- **Depends on:** P1-30, P1-31, P3-14, P3-15, P1-32
- **Read first:** `$ORIG/src/app/GitCommands/Settings/AppSettings.cs` (`ApplicationDataPath`, `IsPortable`, the settings file locations), the user themes folder in `ThemePathProvider.cs`.
- **Creates / modifies:** `packages/core/src/features/import/{locate-original.ts,import-plan.ts,apply-import.ts,index.ts}`, `packages/ui-dom/src/import/import-wizard.tsx` + tests.
- **Steps:**
  1. Locate: Windows `%APPDATA%\GitExtensions\GitExtensions\GitExtensions.settings`, portable installs (user-picked folder), and user themes; macOS/Linux let the user pick the file (for users who copy it over).
  2. The plan shows what will be imported: settings (count; unknown/Windows-only kept), scripts, hotkeys, revision links, recent/favorite repos (paths missing on this machine are flagged), and themes.
  3. Apply is transactional: snapshot the current settings, write everything, and roll back on error.
- **Acceptance:**
  - [ ] A fixture import of the sample settings gives the expected counts.
  - [ ] Rollback is tested.

### P6-06 · Scripts UI
- **Lane:** UI · **Size:** M · **Agent fit:** any
- **Depends on:** P3-14, P6-01
- **Read first:** `Pages/ScriptsSettingsPage*.cs`, `$ORIG/src/app/GitUI/ScriptsEngine/{SimplePrompt,FormFilePrompt}.cs`, `ToolStripScripts` in FormBrowse.
- **Creates / modifies:** `packages/ui-dom/src/settings/pages/scripts.tsx`, `packages/ui-dom/src/scripts/{scripts-toolbar.tsx,user-input-prompt.tsx,file-prompt.tsx,run-script-menu.tsx}` + tests.
- **Acceptance:**
  - [ ] Create/edit/reorder scripts, set an event, icon, and hotkey.
  - [ ] Scripts appear in the toolbar and in the grid "Run script" menu.
  - [ ] Prompts work.

### P6-07 · Hotkeys settings page
- **Lane:** UI · **Size:** S · **Agent fit:** any
- **Depends on:** P3-15, P6-01
- **Read first:** `Pages/{HotkeysSettingsPage,ControlHotkeys,TextboxHotkey}.cs`.
- **Creates / modifies:** `packages/ui-dom/src/settings/pages/hotkeys.tsx`, `packages/ui-dom/src/settings/controls/hotkey-recorder.tsx` + tests.
- **Acceptance:**
  - [ ] Record a key, detect conflicts within a scope, reset to the defaults (per OS).

### P6-08 · Themes UI + user themes
- **Lane:** UI + DESK · **Size:** S · **Agent fit:** any
- **Depends on:** P1-32, P6-02 (colors page)
- **Read first:** `Pages/ColorsSettings/*`, `ThemeRepository.cs`, `$ORIG/src/app/GitUI/Themes/README.md`.
- **Creates / modifies:** a theme selector, user themes folder support (`userData/themes/*.css` watched), the colorblind toggle, and "Follow OS" + tests.
- **Acceptance:**
  - [ ] Dropping an original user theme CSS into the folder makes it selectable and applies correctly.

### P6-09 · i18n completeness + language switch
- **Lane:** DATA + UI · **Size:** M · **Agent fit:** any
- **Depends on:** P1-33
- **Creates / modifies:** runtime language switching (no restart), a missing-key report in CI per language, RTL layout checks (if any RTL language is included), the language page (FormChooseTranslation equivalent, with flags from the original `.gif`s).
- **Acceptance:**
  - [ ] `i18n-check` reports 0 missing English keys.
  - [ ] Switching to German/Japanese updates the open windows.

### P6-10 · Avatars
- **Lane:** CORE-S + UI · **Size:** M · **Agent fit:** any
- **Depends on:** P2-08, P2-13
- **Read first:** `$ORIG/src/app/GitUI/Avatars/*.cs` (every provider + cache); tests `GitUI.Tests/Avatars/*`.
- **Creates / modifies:** `packages/core/src/features/avatars/{providers.ts,uri-template.ts,chain.ts,index.ts}`, `packages/core/src/services/avatars/{avatar-service.ts,index.ts}` (the memory LRU + the `FileSystem` disk cache with expiry), `packages/ui-dom/src/avatars/avatar.tsx`, a grid avatar column + tests.
- **Acceptance:**
  - [ ] The avatar tests are ported (template resolution, the fallback chain, cache cleanup).
  - [ ] Works offline with initials.

### P6-11 · External links (revision links)
- **Lane:** CORE-F + UI · **Size:** M · **Agent fit:** any
- **Depends on:** P1-29, P2-13
- **Read first:** `$ORIG/src/app/GitCommands/ExternalLinks/*.cs`; tests `ExternalLinks/{ConfiguredLinkDefinitionsProviderTests,ExternalLinkRevisionParserTests,ExternalLinksManagerIntegrationTests,ExternalLinksStorageIntegrationTests}.cs` + `Can_save_settings.verified.xml`, `ResourceManager.Tests/LinkFactoryTests.cs`.
- **Creates / modifies:** `packages/core/src/features/external-links/*`, the linkified commit message in the commit-info panel, and the revision-links settings page logic + tests.
- **Acceptance:**
  - [ ] All the listed tests are ported.
  - [ ] The XML storage round-trips.

### P6-12 · Plugin API + PluginHost + plugin settings
- **Lane:** PLUG + DESK · **Size:** L · **Agent fit:** local-any
- **Depends on:** P1-40, P6-01
- **Read first:** architect §8; `$ORIG/src/app/GitExtensions.Extensibility/Plugins/*.cs`, `$ORIG/src/plugins/GitUIPluginInterfaces/*.cs`, `$ORIG/src/app/GitUI/Plugin/{PluginRegistry,FailedPluginWrapper,GitPluginSettingsContainer}.cs` (search), `$ORIG/eng/Download-PluginManager.ps1` (context for the external plugin manager); tests `tests/plugins/UnitTests/GitUIPluginInterfaces.Tests/*`.
- **Creates / modifies:**
  - `packages/plugin-api/src/{plugin.ts,context.ts,contributions.ts,manifest.ts,index.ts}`
  - `packages/core/src/services/plugins/{plugin-host.ts,contribution-registry.ts,index.ts}`
  - `apps/desktop/src/main/plugins/{utility-sandbox.ts,loader.ts}` (runs plugins in `utilityProcess`, with an RPC over MessagePort using `@gitext/protocol` framing)
  - `packages/ui-dom/src/plugins/{plugins-menu.tsx,plugin-settings-page.tsx,plugin-manager.tsx}`
  - `docs/plugins/README.md` (the SDK guide)
  - `plugins/README.md`
- **Steps:**
  1. Manifest: `package.json` `gitext` field (`id`, `name`, `kind`, `activationEvents`, `contributes`, `permissions`: `http:<hosts>`, `secrets`, `git:read`, `git:write`).
  2. Context API: a restricted repo facade (reads + `execute` via OperationService), events (repoChanged, postCommit…), `http` (host-limited), a scoped secure store, and settings.
  3. Contribution points: menu items (the Plugins menu, grid context), grid columns (the build status), settings pages (JSON schema), commit-form hooks, repository hosts, build-server adapters.
  4. Failure isolation: a crash disables the plugin, shows a toast, and logs it (the FailedPluginWrapper counterpart).
  5. User plugins folder (`userData/plugins`) and an install from a `.tgz` with a permission prompt.
- **Acceptance:**
  - [ ] A sample plugin (`plugins/sample-hello`) loads, adds a menu item, reads the current branch, and crashes safely when told to.

### P6-13 · Forge: GitHub (fork & clone, pull requests)
- **Lane:** CORE-F + PLUG + UI · **Size:** L · **Agent fit:** any
- **Depends on:** P6-12, P4-06
- **Read first:** `$ORIG/src/plugins/GitHub3/*.cs`, `$ORIG/externals/Git.hub/` (API usage), `$ORIG/src/app/GitUI/CommandsDialogs/RepoHosting/{ForkAndCloneForm,ViewPullRequestsForm,CreatePullRequestForm}.cs`, `$ORIG/src/app/GitExtensions.Extensibility/Plugins/{IRepositoryHostPlugin,IHostedRemote,IHostedRepository,IPullRequestInformation}.cs`.
- **Creates / modifies:** `packages/core/src/features/forge/{forge.ts,github/github-api.ts,github/github-forge.ts,index.ts}`, `plugins/github/` (the wrapper + settings: a token via SecureStore, or the device-flow OAuth), `packages/ui-dom/src/forge/{fork-clone-dialog.tsx,pull-requests-window.tsx,create-pull-request-dialog.tsx}` + tests (FakeHttpClient with recorded API responses).
- **Steps:**
  1. Forge interface: `detect(remotes)`, `listPullRequests`, `getPullRequest` (diff, discussion), `createPullRequest`, `fork`, `listMyRepos`, `searchRepos`.
  2. The GitHub REST implementation (a small typed client; no Octokit dependency unless approved in DEPENDENCIES.md).
  3. The "(Repository hosts)" menu enabled by detection; "Add upstream remote" from fork parent info.
- **Acceptance:**
  - [ ] Recorded-response tests for each API call.
  - [ ] Manual test against a real repo documented in the PR.

### P6-14 · CI build status (6 adapters) + grid column
- **Lane:** CORE-F + PLUG + UI · **Size:** L · **Agent fit:** any (split per adapter: P6-14a…f)
- **Depends on:** P6-12, P2-08
- **Read first:** `$ORIG/src/plugins/BuildServerIntegration/*/*.cs` (AppVeyorAdapter, AzureDevOpsAdapter + ApiClient + AutoDetector, GitHubActionsAdapter + AutoDetector, GitlabAdapter, JenkinsAdapter, TeamCityAdapter), `$ORIG/src/app/GitUI/BuildServerIntegration/BuildServerWatcher.cs`, `$ORIG/src/plugins/GitUIPluginInterfaces/BuildServerIntegration/IBuildServerAutoDetector.cs`, `$ORIG/src/app/GitExtensions.Extensibility/BuildServerIntegration/{BuildInfo,BuildStatus}.cs`, `Columns/BuildStatusColumnProvider.cs`; tests `tests/plugins/UnitTests/BuildServerIntegration/*`.
- **Creates / modifies:** `packages/core/src/features/ci/{build-info.ts,watcher.ts,adapters/{appveyor,azure-devops,github-actions,gitlab,jenkins,teamcity}.ts,auto-detect.ts,index.ts}`, `plugins/build-status/`, a grid build column + tooltip + "View build report" + tests.
- **Acceptance:**
  - [ ] Each adapter's original tests are ported.
  - [ ] Auto-detect works for GitHub Actions and Azure DevOps.
  - [ ] Statuses are cached and refresh on fetch.

### P6-15 · Built-in plugins batch
- **Lane:** PLUG · **Size:** L · **Agent fit:** any (split: P6-15a…f)
- **Depends on:** P6-12
- **Read first:** `$ORIG/src/plugins/{BackgroundFetch,DeleteUnusedBranches,FindLargeFiles,CreateLocalBranches,ProxySwitcher,ReleaseNotesGenerator}/*.cs`; tests `tests/plugins/UnitTests/{DeleteUnusedBranches.Tests,FindLargeFiles.Tests,ReleaseNotesGenerator.Tests}/*`.
- **Creates / modifies:** `packages/core/src/features/analysis/{unused-branches.ts,large-files.ts,local-tracking-branches.ts,release-notes.ts,proxy.ts}` (the pure logic) + `plugins/{background-fetch,delete-unused-branches,find-large-files,create-local-branches,proxy-switcher,release-notes}/` (UI + registration) + tests.
- **Acceptance:**
  - [ ] Each plugin matches its original options.
  - [ ] Its ported tests pass.

### P6-16 · Statistics + Impact plugins
- **Lane:** PLUG · **Size:** M · **Agent fit:** any
- **Depends on:** P6-12
- **Read first:** `$ORIG/src/plugins/Statistics/{GitStatistics,GitImpact}/*.cs`.
- **Creates / modifies:** `packages/core/src/features/analysis/{statistics.ts,impact.ts,line-counter.ts}`, `plugins/{statistics,impact}/` (charts; the charting library is approved in DEPENDENCIES) + tests.
- **Acceptance:**
  - [ ] The numbers match the original for a fixture repo (a hand-verified table in the PR).

### P6-17 · Gource launcher + AutoCompileSubmodules (low priority)
- **Lane:** PLUG · **Size:** S · **Agent fit:** any
- **Depends on:** P6-12
- **Read first:** `$ORIG/src/plugins/{Gource,AutoCompileSubmodules}/*.cs`.
- **Acceptance:**
  - [ ] Gource: locate or download, then launch with the options.
  - [ ] AutoCompile: the Windows-only capability, running the configured build command after a submodule update.

### P6-18 · Embedded console (xterm.js + node-pty)
- **Lane:** NODE + UI · **Size:** M · **Agent fit:** local-mac and local-win
- **Depends on:** P2-02, P2-04
- **Read first:** `$ORIG/src/app/GitUI/ConsoleEmulation/**`, `$ORIG/src/app/GitUI/Shells/*.cs`, `Pages/ConsoleStyleSettingsPage.cs`; tests `GitUI.Tests/{ConsoleEmulation,Shells}/*`.
- **Creates / modifies:** `packages/node/src/node-pty-provider.ts`, `packages/core/src/services/console/{console-service.ts,shells.ts,index.ts}` (shell descriptors per OS: zsh/bash/fish on macOS; pwsh/powershell/cmd/Git Bash on Windows), `packages/ui-dom/src/console/console-tab.tsx` + tests.
- **Acceptance:**
  - [ ] A console tab in the browse window at the repo root, using the selected shell and the font/theme from the settings.
  - [ ] The Shells tests are ported.

### P6-19 · External tools menu
- **Lane:** NODE + UI · **Size:** S · **Agent fit:** local-any
- **Depends on:** P5-02 (launcher)
- **Read first:** `$ORIG/src/app/GitUI/CommandsDialogs/Menus/ToolsToolStripMenuItem.cs`, `GitModule.RunGitK/RunGui`, `$ORIG/src/app/GitCommands/Git/OsShellUtil.cs`; tests `Git/OsShellUtilTests.cs`.
- **Creates / modifies:** Tools menu items: open terminal (the OS default or the configured one), Git GUI, gitk, open in file manager (Finder/Explorer), open in editor (`core.editor`/VS Code), and "configure this menu" + tests.
- **Acceptance:**
  - [ ] Each item works on macOS and Windows or is hidden via capability data.

### P6-20 · Windows OS integration + installer
- **Lane:** DESK · **Size:** M · **Agent fit:** local-win
- **Depends on:** P2-18
- **Read first:** `$ORIG/src/native/GitExtensionsShellEx/{ShellEx.cpp,GitExtensionsShellEx.h}` (the verb list `GitExCommands`), `$ORIG/setup/installer/*.wx*`, `$ORIG/src/app/GitUI/{WindowsJumpListManager,TaskbarProgress,WindowsThumbnailToolbarButton}.cs`.
- **Creates / modifies:** `apps/desktop/build/win/{installer.nsh (HKCU Directory\shell and Directory\Background\shell verbs: Browse, Commit, Pull, Push, Clone here, Settings; cascading submenu),uninstall.nsh}`, `apps/desktop/src/main/os/win/{jump-list.ts,thumbnail-toolbar.ts}`, the OS-integration settings toggle.
- **Acceptance:**
  - [ ] Right-click a folder → GitExt → Browse opens the repo.
  - [ ] Recent repos appear in the jump list.
  - [ ] Uninstall removes the verbs.

### P6-21 · macOS OS integration + DMG
- **Lane:** DESK · **Size:** M · **Agent fit:** local-mac
- **Depends on:** P2-18
- **Creates / modifies:** `apps/desktop/build/mac/{GitExt Browse.workflow (Finder Quick Action calling the CLI),entitlements.plist,dmg-background.png}`, `apps/desktop/src/main/os/mac/{dock-menu.ts,recent-documents.ts}`, a `gitext` CLI shim install (`/usr/local/bin/gitext`, optional, from the settings).
- **Acceptance:**
  - [ ] The Finder Quick Action opens the repo.
  - [ ] The Dock menu lists recent repos.
  - [ ] The `gitext browse .` shim works.

### P6-22 · Auto-update, help menu, about/changelog, report issue
- **Lane:** DESK + UI · **Size:** M · **Agent fit:** local-any
- **Depends on:** P2-05
- **Read first:** `$ORIG/src/app/GitUI/CommandsDialogs/{FormAbout,AboutBoxDialog/FormContributors}.cs`, `BrowseDialog/{FormUpdates,FormChangeLog,FormDonate,ReleaseVersion,ReleaseType}.cs`, `Menus/HelpToolStripMenuItem.cs`, `$ORIG/src/app/BugReporter/**` (the "report issue" content, for the prefilled GitHub issue: environment info without personal data), `$ORIG/src/app/GitUI/UserEnvironmentInformation.cs` (search); tests `GitUI.Tests/UserEnvironmentInformationTests.cs`, `BugReporter.Tests/*`.
- **Creates / modifies:** `apps/desktop/src/main/update/{updater.ts,channels.ts}` (electron-updater over GitHub Releases; stable/beta channels), `packages/ui-dom/src/help/{about-dialog.tsx,changelog-window.tsx,update-dialog.tsx,report-issue.ts}`, the contributors list (ported from the original `contributors.txt` plus GitExt contributors) + tests.
- **Acceptance:**
  - [ ] An update from a test release feed works (staging).
  - [ ] "Report issue" opens a prefilled GitHub issue with redacted environment info.

### P6-23 · Code signing, notarization, release workflow (human-assisted)
- **Lane:** INFRA · **Size:** M · **Agent fit:** human + local-mac + local-win
- **Depends on:** P6-20, P6-21, P6-22
- **Steps:**
  1. The owner obtains an Apple Developer ID and a Windows code-signing certificate (EV or Azure Trusted Signing), and adds them as GitHub secrets.
  2. `.github/workflows/release.yml`: on a tag `v*`, build mac (universal, hardened runtime, notarize with `notarytool`, staple) and win (x64, arm64, signed NSIS), upload to GitHub Releases (draft), and generate the update feeds.
  3. Signing checks in CI (`codesign --verify`, `spctl -a`, `signtool verify`).
- **Acceptance:**
  - [ ] A tagged pre-release produces installers that open without Gatekeeper/SmartScreen warnings (SmartScreen reputation may take time; document this).

### P6-24 · Accessibility, keyboard, performance hardening
- **Lane:** QA + UI · **Size:** M · **Agent fit:** local-any
- **Depends on:** most of Phase 6
- **Creates / modifies:** an axe scan over all dialogs in E2E, keyboard-only walkthrough scripts, a memory-leak check (open/close 20 repos), and startup-time measurement (a cold start < 2 s target on a mid machine).
- **Acceptance:**
  - [ ] No critical axe violations.
  - [ ] Every dialog is operable by keyboard.
  - [ ] There are no leaks above 50 MB after 20 cycles.

### P6-25 · Parity audit + v1.0 release
- **Lane:** QA + DOCS · **Size:** M · **Agent fit:** any + human sign-off
- **Depends on:** everything in Phases 2–6
- **Read first:** research §6 (the complete inventory), architect §13, research Appendix C (the `Start*Dialog` list) and §6.12 (the CLI verbs).
- **Creates / modifies:** `docs/plan/01-master-parity/PARITY_AUDIT.md`, a table with every inventory item → status (`done`/`out-of-scope D9`/`gap → card`) → evidence (E2E spec / screenshot); all `availableInPhase` flags removed; `CHANGELOG.md`; the tag `v1.0.0`.
- **Acceptance:**
  - [ ] 0 gaps, or the owner has approved deferring each remaining gap with a card in Phase 7+.
