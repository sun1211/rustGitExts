# Phase M5: macOS integration (identity, Dock, recents, Finder, Keychain, notifications, Services)

**Goal:** GitExt behaves like an installed Mac app: proper name and icon, Dock menu and badge, Open
Recent everywhere, opening folders from Finder/Dock, Finder and Terminal actions, Keychain-backed
credentials, notifications, and Finder Services.

**Gate:** manual macOS pass of every card's acceptance list on a packaged build (M6-01), plus e2e
where automatable (recents, open-file, credentials with `osxkeychain`).

**Waves:** **A:** M5-01, M5-06 · **B:** M5-02, M5-03, M5-05 · **C:** M5-04, M5-07, M5-08.

Depends on M0-02; several cards need a packaged app (`app.isPackaged`, Info.plist) so they use the
M6-01 build configuration in dev packaging (`pnpm dist:mac --dir`).

---

### M5-01 · App identity: name, icon, About panel, Info.plist
- **Lane:** DESK + human (icon asset) · **Size:** M · **Agent fit:** local-mac
- **Depends on:** M1-06 · **Unblocks:** M6-01 · **Parallel-safe with:** M5-06
- **Read first:** `electron-builder.yml`, `main/index.ts`; Apple HIG app icon guidelines; `NOTICE`.
- **Creates / modifies:** `apps/desktop/build/icon.icns` (all sizes 16–1024, @1x/@2x; from a 1024 master, human-supplied), `productName: GitExt`, `appId` (from ADR), `electron-builder.yml` `mac.extendInfo` (`NSHumanReadableCopyright`, `LSMinimumSystemVersion` from Q1, `NSRequiresAquaSystemAppearance: false`, `NSSupportsAutomaticGraphicsSwitching: true`, `LSApplicationCategoryType`), About panel content from `NOTICE`/version.
- **Acceptance:**
  - [ ] Dock, Cmd-Tab, menu bar, About and Finder show "GitExt" and the icon.
  - [ ] Info.plist keys present (`plutil -p` in a test script over the packaged app).
- **Verify:** packaged-app script; manual.
- **Out of scope:** installer background (M6-01).
- **Notes:** the icon design is a human/design task; ship a placeholder generated from the existing logo until then.

### M5-02 · Dock and app lifecycle
- **Lane:** DESK · **Size:** M · **Agent fit:** local-mac
- **Depends on:** M0-02 · **Unblocks:** — · **Parallel-safe with:** M5-03
- **Read first:** `main/index.ts` lifecycle handlers (`window-all-closed`, `activate`), Electron `app.dock` (`setMenu`, `setBadge`, `bounce`), `before-quit`.
- **Creates / modifies:** `main/dock.ts`: Dock menu (recent repositories top 10, New Repository…, Open…, Clone…); badge with the changed-file count of the open repository when setting `appearance.dockBadge` is on (off/changes/ahead-behind; default off); `app.dock.bounce("informational")` when a background operation finishes while the app is inactive; `before-quit`: if an operation is running, ask (sheet) whether to wait or quit; `activate` reopens a window (already true) and re-creates the last repo.
- **Acceptance:**
  - [ ] Dock menu shows recents and works with no window open.
  - [ ] Badge updates with the working tree (debounced) and clears on close/Dashboard.
  - [ ] ⌘Q during a fetch asks first; ⌘W on the last repo returns to the Dashboard, then closes the window (app stays running).
- **Verify:** unit tests for badge text; e2e for quit-with-operation using a slow fake remote; manual Dock.
- **Out of scope:** notifications (M5-07).

### M5-03 · Open Recent, `open-file` / `open-url`, document types
- **Lane:** DESK · **Size:** M · **Agent fit:** local-mac
- **Depends on:** M4-06 (drop) · **Unblocks:** M5-08 · **Parallel-safe with:** M5-02
- **Read first:** Electron `app.addRecentDocument`, `clearRecentDocuments`, events `open-file`, `open-url`; `apps/desktop/src/main/{index,service-map}.ts` (recents, CLI verbs, `parseElectronArgv`).
- **Creates / modifies:**
  - `addRecentDocument(path)` whenever a repo is opened; `clearRecentDocuments()` with File ▸ Open Recent ▸ Clear Menu; keep the app's own recents (pinned/categories) as the source of truth and mirror to the OS.
  - `app.on("open-file")` registered **before** `ready`; queue the path until the window exists (`did-finish-load`), then open the repo; `open-url` handles `gitext://open?path=…&verb=…` (validated: absolute path only, existing directory, verbs from `CLI_VERBS`).
  - `electron-builder.yml`: `mac.extendInfo.CFBundleDocumentTypes` (folders: `public.folder`, role Viewer) and `CFBundleURLTypes` (`gitext`).
  - Security: never execute anything from the URL beyond opening a path with a known verb.
- **Acceptance:**
  - [ ] Dropping a folder on the Dock icon, "Open With ▸ GitExt", `open -a GitExt <path>` and `open gitext://open?path=…` all open the repo (cold start and while running).
  - [ ] Bad input (relative path, nonexistent, unknown verb) is rejected with a notice; no crash.
  - [ ] Open Recent and Dock menu reflect the list; Clear Menu clears both lists.
- **Verify:** unit tests for URL/path validation; e2e launches with `open-file` simulated through `app.emit("open-file", …)`; manual for Finder.
- **Out of scope:** Finder Services (M5-08).

### M5-04 · Window and session restoration
- **Lane:** DESK · **Size:** S · **Agent fit:** local-mac
- **Depends on:** M2-01, M2-03 · **Unblocks:** — · **Parallel-safe with:** M5-07
- **Read first:** setting `general.openLastWorkingDirectory`, `window-state.ts` (M2-01).
- **Creates / modifies:** on launch reopen the last repository (respecting the setting), restore selected commit/branch filter/lower-pane tab from persisted layout state, restore full screen; skip restoration when launched with a path argument.
- **Acceptance:**
  - [ ] Quit and relaunch returns to the same repo, filter, layout and window frame; a missing repo path falls back to the Dashboard with a notice.
- **Verify:** e2e relaunch with the same `--user-data-dir`.

### M5-05 · Finder, Terminal and editor actions (mac wording and behavior)
- **Lane:** NODE + DESK + UI · **Size:** M · **Agent fit:** local-mac
- **Depends on:** M0-03 · **Unblocks:** — · **Parallel-safe with:** M5-02, M5-03
- **Read first:** `commands.tsx` (`openInFileExplorer`, `openTerminal`, `openPath`), `service-map.ts` (`openPath`, `showItemInFolder`), settings registry (`browse.defaultShell`, `console` page).
- **Creates / modifies:**
  - `main/terminal.ts`: `openInTerminal(path, app)` using `open -a <App> <path>` (Terminal, iTerm, Warp, Ghostty, custom app path); setting **Tools ▸ Terminal app** (Appearance/General or Browse page) with a picker of installed apps (`mdfind kMDItemKind == "Application"` or a fixed list + custom).
  - "Show in Finder" (`shell.showItemInFolder`) in menus, file lists and sidebar context menus; "Open in default app" (`shell.openPath`) for working-tree files.
  - Rename UI strings on mac (menu spec).
- **Acceptance:**
  - [ ] Open in Terminal opens the chosen app at the repo path (verified by an integration test that uses a stub app via `open -a` with a temp `.app`, or manual).
  - [ ] Paths with spaces and non-ASCII characters work; nothing is executed through a shell string (argv array only).
- **Verify:** unit tests for the argv builder; manual.
- **Out of scope:** an embedded terminal (master plan P6-18).

### M5-06 · Credentials with the macOS Keychain
- **Lane:** NODE + CORE-S + QA · **Size:** M · **Agent fit:** local-mac
- **Depends on:** — · **Unblocks:** M6-05 · **Parallel-safe with:** M5-01
- **Read first:** `packages/core/src/services/credential-service.ts`, `packages/node` askpass bridge, `renderer/credential-prompt-modal.tsx`; git docs `gitcredentials`, `credential-osxkeychain`; `apps/desktop/e2e/credentials.test.ts`.
- **Creates / modifies:** verification + fixes: with `credential.helper=osxkeychain` git itself reads/stores; the askpass prompt appears only when the helper has nothing; the "Remember" checkbox stores through `git credential approve` (helper) not by writing files; failures (`reject`) on wrong password erase the entry (`git credential reject`); nothing secret in logs, the command log or crash reports; SSH: document `AddKeysToAgent`/`UseKeychain` and that the app passes `SSH_AUTH_SOCK`; e2e uses a temporary keychain (`security create-keychain`) or a fake helper script implementing the helper protocol.
- **Steps:**
  1. Write the e2e first with a fake helper (`credential.helper=!f() {…}; f`) to assert the protocol calls (`get`, `store`, `erase`).
  2. Test real `osxkeychain` manually and record steps in the checklist.
  3. Redaction test: grep the command log and console output for the secret.
- **Acceptance:**
  - [ ] First fetch prompts; with Remember it never prompts again; wrong password is erased and re-prompts.
  - [ ] Secret never appears in logs (test).
- **Verify:** `npx vitest run --config vitest.e2e.config.ts e2e/credentials.test.ts` (extended); manual Keychain Access check.
- **Out of scope:** Touch ID gating, passkeys.

### M5-07 · Notifications for background completions
- **Lane:** DESK · **Size:** S · **Agent fit:** local-mac
- **Depends on:** M5-02 · **Unblocks:** — · **Parallel-safe with:** M5-04
- **Read first:** Electron `Notification`, operations service (`ui.operations.run`), settings registry.
- **Creates / modifies:** setting `appearance.notifications` (`never|inactive|always`, default `inactive`); when a fetch/pull/push/clone finishes (success or failure) while the app is not focused, post a notification with the operation and repo name (no file names, no commit messages, no URLs with credentials); clicking focuses the window on the relevant repo.
- **Acceptance:**
  - [ ] Notification appears only when unfocused (setting respected); no sensitive content; click brings the window front.
- **Verify:** unit test for the payload builder (redaction); manual.

### M5-08 · Finder integration: Services and Quick Action
- **Lane:** DESK + human (signing) · **Size:** M · **Agent fit:** local-mac
- **Depends on:** M5-03 · **Unblocks:** — · **Parallel-safe with:** M5-04
- **Read first:** Apple docs on `NSServices`; `../01-master-parity/phase-6-parity-release.md` OS-integration cards (P6-20..23); `electron-builder.yml` `extendInfo`.
- **Creates / modifies:** `NSServices` entry "Open in GitExt" for file-system items (folders); handled through the same `open-file` path; optional Automator Quick Action bundle shipped in `build/` that runs `open -a GitExt "$@"` (documented, not required).
- **Acceptance:**
  - [ ] Right-click a folder in Finder ▸ Services ▸ Open in GitExt opens it (after first launch/registration).
  - [ ] Nothing runs with untrusted strings beyond a validated path.
- **Verify:** manual on a packaged build.
- **Out of scope:** a Finder Sync extension (needs a separate signed extension target; not planned).
