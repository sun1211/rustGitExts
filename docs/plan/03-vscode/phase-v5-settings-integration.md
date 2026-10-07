# Phase V5: Settings, keybindings, scripts and integration

**Goal:** GitExt's own settings, hotkeys, scripts, themes, translations, avatars and environment
checks work inside VS Code, and the extension integrates with VS Code's terminal, OS reveal, URI
handler and walkthroughs.

**Gate:**
- Every `feature-map.md` row assigned to a V5 card is ✅ (rows marked `GAP→master` stay open and listed).
- Settings round-trip test: every page of core's settings registry renders, and every control edits and persists.
- Keybinding generator test: manifest keybindings equal the generator output; no default clashes with
  VS Code's default keymap on any OS.
- Isolation check and desktop suites green.

**Waves:** **A:** V5-01, V5-02, V5-05 · **B:** V5-03, V5-04, V5-06 · **C:** V5-07, V5-08.

---

### V5-01 · Settings webview
- **Lane:** UI + VSC · **Size:** L · **Agent fit:** any
- **Depends on:** V3-01, V1-05 · **Unblocks:** V5-04, V5-06 · **Parallel-safe with:** V5-02, V5-05
- **Read first:** `apps/desktop/src/renderer/settings/{settings-dialog,generic-page,custom-pages}.tsx`; `packages/core/src/features/settings/{schema,registry}.ts`; `packages/core/src/services/{settings-service,repo-config-service}.ts`; checklist §18.
- **Creates / modifies:** `apps/vscode/src/webview/settings/**` (ported); commands `openSettings`, `openRepositorySettings`; tests.
- **Steps:**
  1. Page tree with search (auto-expand), generic pages rendered from core's registry, custom pages ported (revision links, scripts, hotkeys → see V5-03 note, confirmations, colors).
  2. Git config pages with the scope strip (effective/local/global/system; system read-only); clearing a value unsets the key.
  3. OK / Apply / Cancel semantics as desktop, including the instant-save note.
  4. Pages that make no sense in VS Code are hidden by data, not by `if`: the Windows shell extension page, the updates page, and window chrome options. The hidden list lives in `apps/vscode/src/shared/settings-visibility.ts` with a reason for each entry.
  5. Hotkeys page replaced by a link "Open VS Code Keyboard Shortcuts filtered to `gitext.`" (`workbench.action.openGlobalKeybindings` with query).
  6. Import `GitExtensions.settings`: shown only when core exposes the importer (`GAP→master`, I4); otherwise not rendered.
- **Acceptance:**
  - [ ] Webview test "every page renders" over the registry (port of desktop's test).
  - [ ] Round-trip: change one control per page → reload → value persists (integration over a sample).
  - [ ] Repo scope writes to the repo's `.git/config` only.
- **Verify:** `pnpm --filter @gitext/vscode test:webview -- settings`; `test:integration -- settings`.

### V5-02 · VS Code configuration contributions
- **Lane:** VSC · **Size:** S · **Agent fit:** any
- **Depends on:** V1-01 · **Unblocks:** — · **Parallel-safe with:** V5-01, V5-05
- **Read first:** `contributions-spec.md` §6.
- **Creates / modifies:** manifest `contributes.configuration`; `apps/vscode/src/host/config/extension-config.ts` (typed reader + change events); tests.
- **Steps:**
  1. Declare every key of spec §6 with descriptions (localized via `package.nls.json`).
  2. Typed accessor with defaults; `onDidChangeConfiguration` → targeted updates (SCM on/off, decorations, status bar, auto-fetch timer, git path).
- **Acceptance:**
  - [ ] Changing each key at runtime takes effect without reload (integration per key).
- **Verify:** `pnpm --filter @gitext/vscode test:integration -- configuration`.

### V5-03 · Keybindings from core keymaps
- **Lane:** VSC · **Size:** M · **Agent fit:** any
- **Depends on:** V2-08, V3-01 · **Unblocks:** — · **Parallel-safe with:** V5-04, V5-06
- **Read first:** `packages/core/src/features/hotkeys`; `apps/desktop/src/renderer/{use-hotkeys,keymap-store}.ts`; `contributions-spec.md` §5; VS Code default keybindings (Help ▸ Keyboard Shortcuts Reference, all OS).
- **Creates / modifies:** `apps/vscode/scripts/gen-keybindings.mjs` (reads core default keymaps, maps hotkey command ids → `gitext.*` commands, applies the chord/`when` policy, writes `contributes.keybindings`); `apps/vscode/src/shared/hotkey-map.ts`; webview key forwarding completion; tests.
- **Steps:**
  1. Mapping table core `HotkeyCommand` → `gitext.*` command (+ scope → `when`): Browse/RevisionGrid → `gitext.browseFocused`; Commit → `activeWebviewPanelId == 'gitext.dialog'` + dialog id key; FileViewer → native diff (no binding; VS Code's own).
  2. Policy: a key that VS Code binds by default on that OS is moved under the `Ctrl/Cmd+Alt+G` chord or left unbound; recorded in the generated output with a comment.
  3. Webview: on keydown, if the key matches a forwarded binding and focus is not in a text field (desktop text-field rule from core), call the command.
  4. CI check: manifest keybindings equal generator output.
- **Acceptance:**
  - [ ] Generator test: no generated key equals a VS Code default key in the same `when` scope (fixture list of VS Code defaults per OS checked into `test/fixtures`).
  - [ ] Integration: `Ctrl/Cmd+Alt+G P` pushes; `Ctrl/Cmd+G` in a focused Browse panel opens Go to commit; typing in the filter box does not trigger grid keys.
- **Verify:** `pnpm --filter @gitext/vscode test -- keybindings`; `test:integration -- keybindings`.

### V5-04 · Scripts
- **Lane:** VSC + UI · **Size:** M · **Agent fit:** any
- **Depends on:** V1-07, V5-01 · **Unblocks:** — · **Parallel-safe with:** V5-03, V5-06
- **Read first:** `packages/core/src/features/scripts`; `packages/core/src/services/scripts-service.ts`; `apps/desktop/src/renderer/browse/toolbars.tsx` (scripts toolbar); checklist §4.3, §18 Scripts.
- **Creates / modifies:** `apps/vscode/src/host/workbench/scripts-commands.ts`; `apps/vscode/src/webview/browse/scripts-toolbar.tsx`; command `runScript`; tests.
- **Steps:**
  1. `gitext.runScript` QuickPick of enabled scripts; token context from the active selection (Browse selection, SCM selection, active editor file); `{UserInput:…}` tokens → InputBox; confirm when the script asks.
  2. Scripts toolbar in Browse when scripts with "add to toolbar" exist.
  3. Event scripts (`Before*`/`After*`) already run in core `OperationService`; verify they fire with the VS Code runner.
  4. Script output to the GitExt output channel; background scripts do not block.
- **Acceptance:**
  - [ ] Integration: a script using `{sHash}` and `{UserInput:Name}` runs with the selected commit and the typed value; an `AfterCommit` script runs after a commit.
- **Verify:** `pnpm --filter @gitext/vscode test:integration -- scripts`.

### V5-05 · External tools, terminal and OS integration
- **Lane:** VSC · **Size:** S · **Agent fit:** local-any
- **Depends on:** V1-02 · **Unblocks:** — · **Parallel-safe with:** V5-01, V5-02
- **Read first:** `packages/core/src/services/external-tools-service.ts`; `packages/core/src/features/external-tools`; `apps/desktop/src/main/os-integration.ts`; checklist §3.3, §3.8, §7.2.
- **Creates / modifies:** `apps/vscode/src/host/workbench/tools-commands.ts`; commands `openDifftool`, `runMergetool` (shared with V4-08), `openTerminal`, `revealInOS`, `openRemoteUrl` (shared with V4-04); tests.
- **Steps:**
  1. Difftool/mergetool via core argv + `ProcessLauncher`; a missing tool → clear error (desktop behaviour).
  2. "Git bash"/terminal → `window.createTerminal({ name: "GitExt: <repo>", cwd })`, reusing one per repo.
  3. Reveal in OS → `revealFileInOS`; open remote URL → https form of the remote via core, `openExternal` http(s) only.
- **Acceptance:**
  - [ ] Integration: difftool with a fake tool script records its argv; terminal opens in the repo cwd; local-path remote refuses politely.
- **Verify:** `pnpm --filter @gitext/vscode test:integration -- tools`.

### V5-06 · Themes, translations and avatars
- **Lane:** UI + VSC · **Size:** M · **Agent fit:** any
- **Depends on:** V3-01, V5-01 · **Unblocks:** — · **Parallel-safe with:** V5-03, V5-04
- **Read first:** `packages/tokens/src`; `packages/i18n`; `packages/core/src/features/{themes,avatars}`; `apps/desktop/src/renderer/{theme,i18n}.ts`; `docs/color-schema.md`; VS Code `l10n` guide.
- **Creates / modifies:** `apps/vscode/package.nls.json` (+ `package.nls.<lang>.json` for languages that `@gitext/i18n` has); `apps/vscode/l10n/bundle.l10n.json` for host strings via `vscode.l10n.t`; webview i18n from `@gitext/i18n` with VS Code's `env.language`; `apps/vscode/src/webview/avatars/**`; tests.
- **Steps:**
  1. All user-visible host strings through `vscode.l10n.t`; webview strings through `@gitext/i18n` catalogs; language = VS Code display language with English fallback.
  2. Theme: colorblind option and graph colors from core settings applied on top of the VS Code theme bridge; high-contrast check.
  3. Avatars: core provider chain (Gravatar/GitHub/initials) with on-disk cache under `globalStorageUri`; CSP `img-src` allows only the provider hosts + `data:` for initials (document in V3-01 CSP list).
- **Acceptance:**
  - [ ] No hard-coded English in host code (lint script greps `showInformationMessage("` etc. without `l10n.t`).
  - [ ] Avatars off → no network request (test with a fake `HttpClient`).
- **Verify:** `pnpm --filter @gitext/vscode test -- l10n avatars`.

### V5-07 · Environment checklist walkthrough and help commands
- **Lane:** VSC · **Size:** M · **Agent fit:** any
- **Depends on:** V1-04, V5-01 · **Unblocks:** — · **Parallel-safe with:** V5-08
- **Read first:** desktop checklist page (`apps/desktop/src/renderer/settings/custom-pages.tsx`, checklist part); `packages/core/src/git/version.ts`; checklist §18 Checklist page, §3.9.
- **Creates / modifies:** manifest `contributes.walkthroughs` (`gitext.welcome`: install git, set user name/email, credential helper, diff/merge tool, open a repository); `apps/vscode/src/host/workbench/environment-check.ts` (ported checks, I5); commands `checkEnvironment`, `about`, `showChangelog`, `reportIssue`; `media/walkthrough/*.md`; tests.
- **Steps:**
  1. Checks: git found + version (recommended vs minimum), `user.name`/`user.email`, credential helper, merge/diff tool configured, `core.autocrlf` per OS.
  2. Each failing check offers a fix action (InputBox for name/email writes global config via core `ConfigService`).
  3. Walkthrough steps complete via `onCommand`/context keys.
  4. About: version, git version, VS Code/Electron/Node versions (copy button); Changelog opens `CHANGELOG.md`; Report issue opens the repo's issue URL with environment info (no repo content).
- **Acceptance:**
  - [ ] Each check has a passing and failing test case.
  - [ ] Walkthrough marks steps done after the fixes (integration).
- **Verify:** `pnpm --filter @gitext/vscode test -- environment-check`.

### V5-08 · URI handler and CLI verbs
- **Lane:** VSC · **Size:** S · **Agent fit:** any
- **Depends on:** V1-04, V2-10 · **Unblocks:** — · **Parallel-safe with:** V5-07
- **Read first:** `packages/core/src/features/cli-verbs`; `apps/desktop/src/main/cli.ts`; checklist §2.
- **Creates / modifies:** `apps/vscode/src/host/workbench/uri-handler.ts`; README section "Open GitExt from the command line"; tests.
- **Steps:**
  1. `window.registerUriHandler`: `vscode://gitext.gitext/<verb>?path=<repo>` → parse with core `cli-verbs` → `AppIntent` → command (`browse`, `commit`, `push`, `pull`, `fetch`, `clone`, `settings`).
  2. Validate `path` (must exist; ask before opening a repo outside the workspace).
  3. Document shell usage: `code --open-url "vscode://gitext.gitext/browse?path=$PWD"`.
- **Acceptance:**
  - [ ] Unit: each verb maps to the right command; unknown verb → error message, nothing runs.
- **Verify:** `pnpm --filter @gitext/vscode test -- uri-handler`.
