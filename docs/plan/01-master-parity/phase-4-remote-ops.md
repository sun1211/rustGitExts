# Phase 4: Remote operations & credentials

**Goal:** fetch, pull, push, clone, and remotes management at parity, with a credential flow that works on macOS and Windows: system helpers first, then the askpass bridge. PuTTY is available as a Windows option.

**Gate:**
- E2E passes against (a) a local bare remote (file://), (b) an authenticated HTTP remote (`git http-backend` behind a test server with basic auth), and (c) an SSH remote with a passphrase key (local CI only, marked optional).
- Prompts appear in the UI. Cancelling a prompt aborts cleanly.
- Force pushes use `--force-with-lease` unless explicitly confirmed.

**Waves:**
- **A:** P4-01, P4-02, P4-08 (the ahead/behind UI)
- **B:** P4-03 → P4-04, P4-05, P4-06, P4-07 (parallel)
- **C:** P4-09, P4-10, P4-11

**Read for every card:** `$ORIG/src/app/GitUI/HelperDialogs/FormRemoteProcess.cs` (the remote-process behaviour, PuTTY handling, "host key" and "authentication failed" detection) and `docs/spikes/S4.md`.

---

### P4-01 · Askpass bridge + CredentialService + prompt UI
- **Lane:** NODE + CORE-S + UI · **Size:** L · **Agent fit:** local-mac and local-win
- **Depends on:** P0-13, P2-03, P1-36
- **Read first:** architect §7.6, §10.2; S4 report; `$ORIG/src/native/GitExtSshAskPass/` (behaviour), `$ORIG/src/plugins/GitUIPluginInterfaces/RepositoryHosts/IPasswordHelper.cs`.
- **Creates / modifies:**
  - `packages/node/src/askpass/{askpass-server.ts,askpass-client.cjs,askpass.cmd,install-helper.ts}`
  - `packages/core/src/services/credentials/{credential-service.ts,prompt-classifier.ts,index.ts}`
  - `packages/protocol/src/services/credentials.ts` (host → client prompt events + answers)
  - `packages/ui-dom/src/credentials/{credential-prompt-dialog.tsx,host-key-dialog.tsx}`
  - tests
- **Steps:**
  1. The askpass client is a tiny CommonJS script run by Electron's bundled Node (`ELECTRON_RUN_AS_NODE=1` with `process.execPath`), so it needs no system Node. It connects to `GITEXT_ASKPASS_SOCKET` (Unix socket / named pipe), sends `{ token, prompt }`, and prints the answer. A non-zero exit means cancel.
  2. The askpass server lives in the main process. It generates one token per operation (bound to the operation id), validates it, and forwards the request to `CredentialService`.
  3. `classifyPrompt(text)`: `username` | `password` | `passphrase` | `hostKey` | `otp` | `unknown`, using the S4 patterns. Test every pattern.
  4. `CredentialService.prompt(req)` checks the in-memory per-operation cache, then asks `CredentialPrompter` (the renderer dialog). The "remember" option stores the answer in `SecureStore`, **only** for tokens/passwords of hosts where no system credential helper is configured.
  5. `gitEnv` integration: set `GIT_ASKPASS`, `SSH_ASKPASS`, `SSH_ASKPASS_REQUIRE=force`, `GIT_TERMINAL_PROMPT=0`, plus the socket and token, for commands with `accessesRemote`.
- **Acceptance:**
  - [ ] Push to the HTTP basic-auth remote with the prompt answered in the UI succeeds (E2E).
  - [ ] Cancelling returns `AuthError`/`CancelledError`.
  - [ ] Tokens never reach logs (a redaction test).

### P4-02 · Credential helper detection + SSH checks (checklist items)
- **Lane:** CORE-F · **Size:** S · **Agent fit:** any
- **Depends on:** P1-23
- **Read first:** `$ORIG/src/app/GitUI/CommandsDialogs/SettingsDialog/{CheckSettingsLogic,CommonLogic}.cs`, `Pages/{ChecklistSettingsPage,SshSettingsPage}.cs`, `$ORIG/src/app/GitCommands/{SshPathLocator,Git/GitSshHelpers}.cs`.
- **Creates / modifies:** `packages/core/src/features/checklist/{credential-checks.ts,ssh-checks.ts}` + tests.
- **Steps:**
  1. Detect `credential.helper` (osxkeychain, manager / manager-core, store, cache), `core.sshCommand`, `GIT_SSH`, and the OpenSSH presence and version.
  2. Produce checklist items with fix actions (as data).
- **Acceptance:**
  - [ ] Checklist items for each helper case, with unit tests.

### P4-03 · RemoteService: fetch + toolbar pull split button
- **Lane:** CORE-S + UI · **Size:** M · **Agent fit:** any
- **Depends on:** P4-01, P1-11
- **Read first:** `$ORIG/.github/copilot-docs/L3-flows/pull-flow.md`; `FormBrowse` pull split button handlers (`fetchToolStripMenuItem`, `fetchAllToolStripMenuItem`, `fetchPruneAllToolStripMenuItem`, `setDefaultPullButtonActionToolStripMenuItem`), `AppSettings.DefaultPullAction`.
- **Creates / modifies:** `packages/core/src/services/remote/{remote-service.ts,fetch.ts,index.ts}`, `packages/protocol/src/services/remote.ts`, `packages/ui-dom/src/chrome/pull-split-button.tsx` + tests.
- **Steps:**
  1. `fetch({ remote | all, prune, tags, submodules })` with `BeforeFetch`/`AfterFetch` scripts.
  2. The split button: Pull-merge, Pull-rebase, Fetch, Fetch all, Fetch and prune all, Open pull dialog, and Set default action (persisted). The button runs the default action.
- **Acceptance:**
  - [ ] Fetch progress streams into the operation panel.
  - [ ] The default action persists.

### P4-04 · Pull dialog (merge / rebase / fetch-only, auto-stash)
- **Lane:** CORE-S + UI · **Size:** M · **Agent fit:** any
- **Depends on:** P4-03, P3-10
- **Read first:** `$ORIG/src/app/GitUI/CommandsDialogs/FormPull.cs`, `GitModule.PullCmd`, `GitPullAction.cs`.
- **Creates / modifies:** `packages/core/src/services/remote/pull.ts`, `packages/ui-dom/src/dialogs/pull-dialog.tsx` + tests.
- **Steps:**
  1. Options: remote/url, remote branch, merge/rebase/fetch-only, prune, tags (all/none/auto), auto-stash, and "pull immediately" (the CLI `--quiet` path).
  2. Flow: `BeforePull` → (auto-stash) → fetch + merge/rebase (via `git pull` args, matching the original) → pop → `AfterPull`. Conflicts → the P5 conflict flow (until then, the P3-12 banner).
- **Acceptance:**
  - [ ] Integration: pull with local changes plus auto-stash keeps the changes.

### P4-05 · Push dialog (single / all / tags / multi, force-with-lease)
- **Lane:** CORE-S + UI · **Size:** L · **Agent fit:** any
- **Depends on:** P4-01, P1-11, P3-06
- **Read first:** `$ORIG/.github/copilot-docs/L3-flows/push-flow.md`; `$ORIG/src/app/GitUI/CommandsDialogs/FormPush.cs` (+ Designer: the branch grid, "push all tags", recursive submodules options, the "new branch" upstream prompt), `$ORIG/src/app/GitCommands/Git/{GitPushAction,ForcePushOptions}.cs`.
- **Creates / modifies:** `packages/core/src/services/remote/push.ts`, `packages/ui-dom/src/dialogs/push-dialog.tsx`, `packages/ui-dom/src/dialogs/push-multi-grid.tsx` + tests.
- **Steps:**
  1. Modes: the current branch to a remote branch (create/track), all branches, tags (all/one), and a multi-branch grid (select push/force/delete per ref).
  2. Force policy: `--force-with-lease` by default; plain `--force` requires the confirm dialog (P3-06, kind `forcePush`). Handle rejected non-fast-forward with the original's offer to pull.
  3. Recurse submodules (check / on-demand), set upstream, `BeforePush`/`AfterPush` scripts.
  4. Entry points: the toolbar Push, the grid context menu "Push branch", the left panel, and Commit & Push (P4-09).
- **Acceptance:**
  - [ ] Integration: a rejected push offers pull.
  - [ ] Lease protects against a remote update (a test with two clones).

### P4-06 · Clone dialog
- **Lane:** CORE-S + UI · **Size:** M · **Agent fit:** any
- **Depends on:** P4-01
- **Read first:** `$ORIG/.github/copilot-docs/L3-flows/clone-flow.md`; `$ORIG/src/app/GitUI/CommandsDialogs/FormClone.cs`, `Commands.Clone`.
- **Creates / modifies:** `packages/core/src/services/remote/clone.ts`, `packages/ui-dom/src/dialogs/clone-dialog.tsx` + tests.
- **Steps:**
  1. Source URL (a clipboard pre-fill if it looks like a URL), destination (+ a subfolder derived from the repo name), branch, depth, single-branch, recurse submodules, and bare/central.
  2. Validate the destination (must be empty or missing). Afterwards, open in a new window (optional).
  3. Enable the Dashboard "Clone" and the CLI `clone` verb.
- **Acceptance:**
  - [ ] E2E clone from the file:// remote.
  - [ ] Validation tests.

### P4-07 · Remotes dialog
- **Lane:** CORE-S + UI · **Size:** M · **Agent fit:** any
- **Depends on:** P1-23
- **Read first:** `$ORIG/src/app/GitUI/CommandsDialogs/FormRemotes.cs` (+ `FormRemotesController`), `$ORIG/src/app/GitCommands/Remotes/ConfigFileRemoteSettingsManager.cs`; tests `GitUI.Tests/CommandsDialogs/FormRemotesControllerTests.cs`, `Remote/ConfigFileRemoteSettingsManagerTests.cs`.
- **Creates / modifies:** `packages/core/src/services/remote/remotes-admin.ts`, `packages/ui-dom/src/dialogs/remotes-dialog.tsx` + tests.
- **Steps:**
  1. List, add, edit (fetch/push URL), rename, remove, enable/disable (the original's disabled-remotes feature), and prune.
  2. The default pull behaviour per branch (a tab in the original), and the PuTTY key per remote (Windows option; P4-10).
  3. Remote colours (`GetRemoteColors`) for the grid labels.
- **Acceptance:**
  - [ ] The FormRemotesController tests are ported.

### P4-08 · Ahead/behind + delete remote branch
- **Lane:** UI + CORE-S · **Size:** S · **Agent fit:** any
- **Depends on:** P1-21, P2-12
- **Read first:** `$ORIG/src/app/GitCommands/Git/AheadBehindDataProvider.cs`, `$ORIG/src/app/GitUI/CommandsDialogs/FormDeleteRemoteBranch.cs`.
- **Creates / modifies:** the ahead/behind badges in `packages/ui-dom/src/left-panel/nodes/local-branch-node.tsx` and `chrome/branch-selector.tsx`; `packages/ui-dom/src/dialogs/delete-remote-branch-dialog.tsx`; service methods in `remote-service.ts` + tests.
- **Acceptance:**
  - [ ] Badges refresh after a fetch.
  - [ ] Deleting a remote branch confirms and pushes `:ref`.

### P4-09 · Commit & Push, add upstream remote, push/delete remote tags
- **Lane:** UI + CORE-S · **Size:** S · **Agent fit:** any
- **Depends on:** P4-05, P3-03, P3-09
- **Read first:** `FormCommit` "Commit & push" handling; `FormBrowse._addUpstreamRemoteToolStripMenuItem`.
- **Creates / modifies:** `commit-service.ts` (commitAndPush), `commit-actions.tsx`, `push-dialog.tsx` (the tag bits), menu flags flipped for these items.
- **Acceptance:**
  - [ ] E2E commit & push to the file:// remote.

### P4-10 · PuTTY support (Windows only, optional)
- **Lane:** NODE + CORE-F · **Size:** M · **Agent fit:** local-win
- **Depends on:** P4-01, P4-07
- **Read first:** `$ORIG/src/app/GitUI/{FormPuttyError,BrowseForPrivateKey}.cs`, `FormRemoteProcess.cs` (PuTTY paths), `Pages/SshSettingsPage.cs`, `GitModule.GetPuttyKeyFileForRemote`, `AppSettings` Plink/Pageant/Puttygen paths.
- **Creates / modifies:** `packages/core/src/features/ssh/putty.ts` (the pure plan: env `GIT_SSH=plink`, `GIT_SSH_VARIANT=plink`, key per remote), `packages/node/src/putty/pageant.ts` (start Pageant with the key), a settings page section (P6-03 hooks).
- **Acceptance:**
  - [ ] When the SSH client setting is PuTTY on Windows, a push through plink with Pageant succeeds (manual test documented).
  - [ ] Hidden on macOS via capability data.

### P4-11 · Phase-4 E2E + test remotes infrastructure
- **Lane:** QA · **Size:** M · **Agent fit:** local-mac and local-win
- **Depends on:** P4-03..09
- **Creates / modifies:** `apps/desktop/e2e/support/{http-git-server.ts (git http-backend + basic auth),bare-remote.ts,ssh-server.md}`, `apps/desktop/e2e/{fetch-pull.spec.ts,push.spec.ts,clone.spec.ts,remotes.spec.ts,credentials.spec.ts}`, `docs/plan/01-master-parity/handoffs/PHASE-4-SUMMARY.md`, architect §13 rows.
- **Acceptance:**
  - [ ] The gate scenarios are green on macOS + Windows CI (the SSH scenario runs locally and is documented).
