# Phase V1: Host engine

**Goal:** the extension host composes core the same way desktop main does: adapters, repository
sessions for every repo in the workspace, a protocol service map for webviews, a refresh pipeline,
an operation runner with progress, cancellation and confirmations, safe credential prompts, and a
redacted command log.

**Gate:**
- Integration: a multi-root workspace with two repos and a nested repo creates three sessions; the
  active repo follows the active editor; closing a folder disposes its session.
- Integration: fetch from a local HTTP remote that requires auth prompts twice via InputBox (user,
  masked password); cancel leaves refs untouched; works with `node` absent from `PATH`.
- A long operation shows cancellable progress; cancel kills git (`AbortSignal`).
- Command log contains every git command with credentials redacted (test with a URL containing a password).
- Isolation check and desktop suites green.

**Waves:** **A:** V1-01 · **B:** V1-02, V1-03, V1-04 · **C:** V1-05, V1-06, V1-07 · **D:** V1-08.

---

### V1-01 · Composition root: `createExtensionHost(context)`
- **Lane:** VSC · **Size:** M · **Agent fit:** any
- **Depends on:** V0-07 · **Unblocks:** V1-02..V1-08 · **Parallel-safe with:** —
- **Read first:** `apps/desktop/src/main/{create-services,index,command-log}.ts`; architect §6.1; convention §12.
- **Creates / modifies:** `apps/vscode/src/extension.ts` (`activate`, `deactivate`); `apps/vscode/src/host/composition/{create-extension-host,extension-host}.ts`; tests. Removes `hello.ts`.
- **Steps:**
  1. `ExtensionHost` owns: `log`, `settings: SettingsService`, `history: RepoHistoryService`, `scripts`, `hotkeys`, `workspace: WorkspaceService`, `repositories` (V1-04), `operations` (V1-07), `webviews` (V3-01), and a `DisposableStore`.
  2. Construction mirrors `create-services.ts` block by block (ported per I5, header comment); Electron-specific parts replaced by adapter factories from V1-02 (stubs until then).
  3. `activate` is fast: build adapters lazily; `discoverGit` and repo discovery run after activation resolves (don't block the extension host).
  4. Restricted Mode (`workspace.isTrusted === false`): build nothing that runs git; set `gitext.gitFound=false` and show the trust welcome view; re-run on `onDidGrantWorkspaceTrust`.
- **Acceptance:**
  - [ ] Unit test: `createExtensionHost` with fake adapters builds every service; `dispose` disposes each once.
  - [ ] Integration: activation time < 150 ms before discovery (measured, logged at debug level).
  - [ ] Untrusted workspace runs no git process (spy on the runner).
- **Verify:** `pnpm --filter @gitext/vscode test -- composition`; `test:integration -- activation`.
- **Out of scope:** discovery logic (V1-04).
- **Notes:** single composition root; no other file constructs core services.

### V1-02 · VS Code platform adapters
- **Lane:** VSC · **Size:** M · **Agent fit:** any
- **Depends on:** V1-01 · **Unblocks:** V1-03, V1-06, V2-01 · **Parallel-safe with:** V1-03, V1-04
- **Read first:** `packages/core/src/interfaces/platform.ts`; `packages/node/src/*`; `apps/desktop/src/main/electron-secure-store.ts`; `packages/core/src/testing` contract suites.
- **Creates / modifies:** `apps/vscode/src/host/adapters/{secret-store,key-value-store,file-watcher,notifier,log-sink,process-launcher}.ts`; tests running core's contract suites where they exist.
- **Steps:**
  1. `SecretStorageSecureStore` over `context.secrets`.
  2. `MementoKeyValueStore` over `context.globalState` (sync `get` from the memento cache; `set` fire-and-forget with error logging). Per-repo keys namespaced by repo path hash.
  3. `FileWatcher`: `@gitext/node` `NativeFileWatcher` for the working tree (recursive `fs.watch`), plus a `workspace.createFileSystemWatcher` on `.git/{HEAD,index,refs/**,MERGE_HEAD,REBASE_*}` for git-dir changes. Batches events like desktop's watcher (ported debounce from `apps/desktop/src/main/repo-watcher.ts`).
  4. `Notifier` → `window.show{Information,Warning,Error}Message`; `LogSink` → `window.createOutputChannel("GitExt", { log: true })` with core's never-log list honoured.
  5. `ProcessLauncher`: wraps `@gitext/node` `nodeProcessLauncher` for difftool/mergetool; `openExternal` limited to `http`, `https`, `mailto` (desktop rule); `revealInOS` via `revealFileInOS` command.
- **Acceptance:**
  - [ ] `SecureStore` and `KeyValueStore` contract suites from `@gitext/core/testing` pass against the adapters (with the fake memento/secrets).
  - [ ] Watcher test: a file write in a fixture repo produces one batched event within 300 ms; `.git/HEAD` change produces a `refs` reason.
  - [ ] `openExternal("file:///…")` is refused (test).
- **Verify:** `pnpm --filter @gitext/vscode test -- adapters`.
- **Out of scope:** credential prompting (V1-03).
- **Notes:** no adapter logs a path's file content or a secret value.

### V1-03 · Askpass-safe `GitRunner` wrapper and credential prompter
- **Lane:** VSC · **Size:** M · **Agent fit:** local-any
- **Depends on:** V1-01 · **Unblocks:** V4-02, V4-03, V4-04 · **Parallel-safe with:** V1-02, V1-04
- **Read first:** `packages/node/src/{askpass-bridge,node-git-runner}.ts`; `apps/desktop/src/main/credential-bridge.ts`; `packages/core/src/interfaces/git-runner.ts` (`InteractiveHooks`, `GitRunRequest.env`); README R1; how the built-in `vscode.git` sets `GIT_ASKPASS` (uses `process.execPath` with `ELECTRON_RUN_AS_NODE=1`).
- **Creates / modifies:** `apps/vscode/src/host/git/{askpass-runner,askpass-helper,credential-prompter}.ts`; `apps/vscode/src/host/git/askpass-main.cjs` (bundled as a separate esbuild entry → `dist/host/askpass-main.cjs`); tests.
- **Steps:**
  1. `AskpassGitRunner implements GitRunner` wraps a `NodeGitRunner`. For a request with `interactive.onCredentialPrompt`, it starts its **own** one-shot 127.0.0.1 server (same protocol as `@gitext/node`'s bridge, ported per I5) and passes the inner runner a request **without** `interactive`. The env adds `GIT_ASKPASS=<wrapper>`, `SSH_ASKPASS=<wrapper>`, `SSH_ASKPASS_REQUIRE=force`, `GITEXT_ASKPASS_PORT`, `ELECTRON_RUN_AS_NODE=1` and `GITEXT_NODE=process.execPath`.
  2. Wrapper scripts: POSIX `askpass.sh` → `exec "$GITEXT_NODE" "<dist>/askpass-main.cjs" "$@"`; Windows `askpass.cmd` → `"%GITEXT_NODE%" "<dist>\askpass-main.cjs" %*`. They are written once per activation to `context.globalStorageUri`, and the POSIX script is `chmod 0700`.
  3. Verify the inner runner merges `request.env` (V0-02 finding); if it does not, stop and file an I4 master card rather than editing `@gitext/node`.
  4. `CredentialPrompter`: classify the prompt (username / password / passphrase / host key yes-no) with the ported title helper (`apps/desktop/src/renderer/dialogs/credential-prompt-title.ts`). Use `showInputBox({ password, ignoreFocusOut: true, title })` or a modal yes/no for host keys. A "Remember" choice uses a QuickPick item after a successful answer and stores the answer in `SecureStore` under the desktop key scheme.
  5. Port `CredentialBridge`'s logic (check `SecureStore` first; on rejection erase and ask again).
- **Acceptance:**
  - [ ] Integration: authenticated fetch against a local smart-HTTP fixture (served by `git http-backend` behind a tiny Node HTTP server in the test helper) prompts user then password, and succeeds; cancel → operation `failed`, refs unchanged.
  - [ ] Same test passes with `PATH` stripped of any `node` (R1).
  - [ ] No secret in the output channel, command log, or test snapshots (assert by searching the captured logs).
  - [ ] Temp server closed and port released after every command (test counts open handles).
- **Verify:** `pnpm --filter @gitext/vscode test:integration -- credentials`.
- **Out of scope:** OS credential helpers (they keep working since git calls them first).
- **Notes:** GPG passphrase prompts are handled by gpg-agent/pinentry, not askpass; document in README.

### V1-04 · Repository discovery and the active repository
- **Lane:** VSC · **Size:** M · **Agent fit:** any
- **Depends on:** V1-01 · **Unblocks:** V1-05, V2-* · **Parallel-safe with:** V1-02, V1-03
- **Read first:** `packages/core/src/services/workspace-service.ts`; `packages/node/src/git-discovery.ts`; `apps/desktop/src/main/service-map.ts` (`assertGitRepository`, `openRepository`); `contributions-spec.md` §4, §6.
- **Creates / modifies:** `apps/vscode/src/host/repositories/{repository-registry,discovery,active-repository}.ts`; welcome views for "git not found" and Restricted Mode in the manifest; tests.
- **Steps:**
  1. `discoverGit` honouring `gitext.git.path`; below 2.43 → error notification + `gitext.gitFound=false`.
  2. Scan each workspace folder: the folder itself (`rev-parse --show-toplevel` via core), then children up to `gitext.repositoryScanMaxDepth`, skipping ignored folders; react to `onDidChangeWorkspaceFolders`.
  3. Also open a repository on demand (commands, submodule/worktree "open" from trees, files opened from outside the workspace).
  4. `RepositoryRegistry` maps repo root → `RepositorySession`, emits `onDidOpen/onDidClose`. Opened repos are added to `RepoHistoryService` recents (same as desktop).
  5. Active repository: last explicitly selected, else the repo containing the active editor, else the first; persisted per workspace (`workspaceState`); context keys `gitext.hasRepo`, `gitext.repoCount`.
- **Acceptance:**
  - [ ] Integration: multi-root fixture (2 roots + nested repo at depth 1) → 3 sessions; depth 0 → 2.
  - [ ] Removing a workspace folder disposes its sessions (watchers stopped; spy).
  - [ ] Switching editors between repos switches the active repo; explicit selection wins until cleared.
  - [ ] Git missing → welcome view visible; setting `gitext.git.path` recovers without reload.
- **Verify:** `pnpm --filter @gitext/vscode test:integration -- discovery`.
- **Out of scope:** UI for picking (V2-01, V2-07 use `selectActiveRepository`).
- **Notes:** never run git in folders the user did not open (no scanning of parents above a workspace folder, except `--show-toplevel` of the folder itself).

### V1-05 · Service map and shared service contract
- **Lane:** VSC + PROTO-APP · **Size:** L · **Agent fit:** any
- **Depends on:** V0-05, V1-04 · **Unblocks:** V3-*, V4-*, V5-01 · **Parallel-safe with:** V1-06, V1-07
- **Read first:** `apps/desktop/src/main/service-map.ts` (whole); `apps/desktop/src/renderer/services.ts`; `packages/react/src/context.tsx`; `packages/protocol/src/host.ts`.
- **Creates / modifies:** `apps/vscode/src/shared/service-contract.ts` (`VsCodeServices` interface: method names + param/result types, types-only imports from `@gitext/core/*`); `apps/vscode/src/host/services/{service-map,repo-files,patch-files}.ts`; tests.
- **Steps:**
  1. Port `service-map.ts` (I5 header with commit). Drop Electron-only methods (window, menu, updater, `pickDirectory`, `quitApplication`, native sheets). Replace them with host equivalents where a webview needs them: `pickFolder` → `showOpenDialog`, `pickFile`, `saveFile` → `showSaveDialog`, `copyToClipboard` → `env.clipboard`, `openExternal` (V1-02 rules), `confirm` → modal message.
  2. Every repo-scoped method takes `repo: string` first (webviews can show any repo; desktop had one session per window). Resolve through `RepositoryRegistry`; an unknown repo returns an error, not a hang.
  3. Keep file IO async (desktop rule), and confine it to repository-relative paths via `revParse --git-path` for files inside `.git`. Reject paths that escape the repo root (test).
  4. Typecheck guard: the map object satisfies `ServiceMap` *and* `Record<keyof VsCodeServices, …>` so a missing method fails compilation.
- **Acceptance:**
  - [ ] Unit test per method group with a fake session (status, refs, revisions, diff, commit, stash, remote, rebase, repo files).
  - [ ] Path traversal test: `readRepoFile(repo, "../../etc/passwd")` rejected.
  - [ ] Unknown method / unknown repo → error response (test through the transport).
  - [ ] A mapping table in the handoff note: desktop method → VS Code method (or "dropped: reason").
- **Verify:** `pnpm --filter @gitext/vscode test -- service-map`.
- **Out of scope:** UI.
- **Notes:** this file will be the main drift point with desktop (R2); keep the method order identical to desktop to ease diffing.

### V1-06 · Refresh pipeline: repo-changed fan-out
- **Lane:** VSC · **Size:** M · **Agent fit:** any
- **Depends on:** V1-02, V1-04 · **Unblocks:** V2-02, V2-04, V2-07, V3-03 · **Parallel-safe with:** V1-05, V1-07
- **Read first:** `packages/core/src/services/{repo-changed-bus,status-monitor-service}.ts`; `apps/desktop/src/main/repo-watcher.ts`; architect §4.6 (Contract timings).
- **Creates / modifies:** `apps/vscode/src/host/repositories/refresh-coordinator.ts`; tests.
- **Steps:**
  1. Per session: subscribe to `RepoChangedBus` and the watcher; also refresh on `window.onDidChangeWindowState` (focus gained) honouring `StatusMonitorService` minimum interval.
  2. Publish one `repoChanged { repo, reasons }` event per debounce window to: tree providers, SCM provider, status bar, context-key updater, every open webview transport.
  3. Avoid feedback loops: changes caused by our own operations are coalesced with the operation's own `repoChanged`.
- **Acceptance:**
  - [ ] Test: 500 file writes in 1 s → at most 3 refreshes.
  - [ ] Test: focus regain within the minimum interval → no refresh.
  - [ ] `git checkout` in the integrated terminal updates the status bar branch within 1 s (integration).
- **Verify:** `pnpm --filter @gitext/vscode test -- refresh`; `test:integration -- refresh`.
- **Out of scope:** what each view does on refresh.

### V1-07 · Operation runner: progress, cancel, output, confirmations, gating
- **Lane:** VSC · **Size:** M · **Agent fit:** any
- **Depends on:** V1-04 · **Unblocks:** V2-04, V4-* · **Parallel-safe with:** V1-05, V1-06
- **Read first:** `packages/core/src/services/operation-service.ts`; `apps/desktop/src/renderer/dialogs/{process-state,progress-title}.ts`; `apps/desktop/src/renderer/dialogs/confirm-suppression.ts`; settings "Confirmations".
- **Creates / modifies:** `apps/vscode/src/host/operations/{operation-runner,confirmations,error-presenter}.ts`; tests.
- **Steps:**
  1. `run(repo, title, (sink, signal) => service call)`: `window.withProgress({ location: Notification, cancellable: true })`; progress lines from core's progress parser → `report({ message, increment })`; title from the ported `progress-title` helper.
  2. Output streamed to the "GitExt" log channel with a header line `[repo] git <redacted argv>`; on failure show an error with **Show Output** / **Retry** actions (`gitext.outputChannel.showOnError`).
  3. Confirmations: a `confirm(kind, message, detail)` that honours core settings (the 20 Confirmations toggles) and offers "Don't ask again" where desktop does (ported suppression rules); modal by default.
  4. Gating: `gitext.canStartOperation` context key from core; commands refuse to start with a clear message when false.
  5. Map core errors (`GitError`, `ConflictError`, `AuthError`, `NotARepoError`, `CancelledError`) to messages via `describeError`; conflicts hand over to the in-progress UX (V4-09) instead of an error.
- **Acceptance:**
  - [ ] Cancel during a slow fetch (fixture remote with throttling) kills git within 1 s; result `cancelled`; no error toast.
  - [ ] A confirmation with "Don't ask again" persists the setting and is not shown next time (test).
  - [ ] A failing command shows the error with Show Output; output contains git's stderr.
- **Verify:** `pnpm --filter @gitext/vscode test -- operations`; `test:integration -- operations`.
- **Out of scope:** specific operations.

### V1-08 · Command log channel
- **Lane:** VSC · **Size:** S · **Agent fit:** any
- **Depends on:** V1-01, V1-07 · **Unblocks:** — · **Parallel-safe with:** —
- **Read first:** `apps/desktop/src/main/command-log.ts`; convention §13.
- **Creates / modifies:** `apps/vscode/src/host/operations/command-log.ts` (port of `CommandLog` + `LoggingGitRunner`, I5); command `gitext.showCommandLog`; tests.
- **Steps:**
  1. Wrap the runner chain: `LoggingGitRunner(AskpassGitRunner(NodeGitRunner))`.
  2. Write each command (start, duration, exit code, repo) to a dedicated `LogOutputChannel` "GitExt: Git Commands"; credentials and URL passwords redacted by the ported redaction.
  3. `gitext.showCommandLog` reveals the channel.
- **Acceptance:**
  - [ ] A fetch from `https://user:secret@host/repo` logs `https://user:***@host/repo` (test).
  - [ ] Every command run by an integration test appears once in order.
- **Verify:** `pnpm --filter @gitext/vscode test -- command-log`.
- **Out of scope:** a rich command-log webview (desktop's utility page); the channel is the VS Code idiom.
