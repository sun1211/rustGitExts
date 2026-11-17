# Architecture: GitExt (Git Extensions, cross-platform)

This document explains how the GitExt monorepo is built and why. It covers platforms, packages, the git engine, data, runtime flows, compatibility contracts, security, and the decisions behind them.

It describes a rebuild of **Git Extensions** (WinForms/.NET, Windows-only) with two aims:

- Move **all functionality into one platform-neutral `packages/core`**.
- Build **desktop (Windows, macOS), web, and mobile (iOS, Android)** as separate apps that use core directly.

| Document | Answers |
|---|---|
| `architect.md` (this) | How the system fits together and why |
| `researchs/gitextensions-electron-migration-research.md` | What the original app does: full inventory, structure, platform dependencies |
| `convention.md` [to write] | Repo-wide code rules (boundaries, git-call rules, testing) |
| `roadmap.md` [to write] | Phases and gates per platform |
| `desktop/README.md`, `web/README.md`, `mobile/README.md`, `server/README.md` [to write] | Platform-specific detail |

**Status:** Phase 0 (design). No platform is implemented yet. **Desktop is the first app to build**, because it is the only platform that reaches full parity with the original app.

**Markers:**

- **Contract**: fixed by the original Git Extensions (file formats, settings keys, CLI verbs, git output formats). Change only through an ADR.
- **Proposed**: the intended design. A spike or ADR confirms it.

**Original references:** `docs/researchs/gitextension_origin_windows/`, upstream Git Extensions HEAD **`a4d51838f5`**. Line numbers drift, so search by type or member name.

---

## 1. Platforms

| Platform | App | UI tech | Where git runs | Parity target | Status |
|---|---|---|---|---|---|
| Desktop (Windows, macOS; Linux free) | `apps/desktop` | Electron renderer (React DOM) | Electron **main** process → system `git` | **Full** (every feature of the original) | **First** |
| Web | `apps/web` | React DOM SPA / PWA | **GitExt Agent** (`apps/server`) → system `git`; or in-browser engine (reduced) | Full with agent; reduced without | Second |
| Mobile (iOS, Android) | `apps/mobile` | React Native (native views) | In-process JS engine (reduced), or **GitExt Agent** over the network (full) | Core daily workflow; full with agent | Third |
| Agent / server | `apps/server` | none (headless Node) | Node → system `git` | Full (it *is* the full engine) | With web |
| VS Code extension | `apps/vscode` | Native VS Code surfaces + React webviews (revision grid) | Extension host (Node) → system `git`, through `@gitext/core` | Core daily workflow first, then parity per `docs/plan/03-vscode` | In progress |

**The central problem:** Git Extensions drives the real `git` executable. That works on desktop and on a server. It **does not work in a browser or on iOS/Android**, where no `git` binary can be spawned. The architecture answers this in two ways:

1. Core never spawns anything. It builds `git` argv and parses output. A **`GitRunner`** interface (§4.4) supplies execution, and each platform provides an implementation.
2. Where no runner exists, a second engine that implements the same **`GitRepository`** interface (an in-process JS git engine) covers a subset. What each engine supports is **data (capability tables)**, not `if (platform)` branches in shared code.

---

## 2. Goals and drivers

### 2.1 Quality attributes (priority order)

| # | Attribute | Meaning | Mechanisms |
|---|---|---|---|
| 1 | **Repository safety** | The app never loses user work (uncommitted changes, stashes, mid-rebase state) | Structured commands with `changesRepoState`; guard rules ported from the original flows (auto-stash, force-with-lease, delete-branch worktree checks); operation state machines; confirmation policies in core |
| 2 | **Functional parity** | Every feature of the original exists somewhere, and on desktop it all exists | Migration map (§13); ported test fixtures; capability tables per platform |
| 3 | **Reuse across platforms** | Apps compose core. They never reimplement git logic | `packages/core` owns *all* non-UI logic; interfaces + contract suites; boundary CI |
| 4 | **Responsiveness at scale** | 100k+ commit repos scroll smoothly; the UI never blocks on git | Streaming log parser; incremental graph layout; virtualization; workers; cancellation (`AbortSignal`) |
| 5 | **Security** | Credentials stay in OS stores. Remote execution is never an open shell | Askpass bridge; `SecureStore`; agent speaks typed service RPC, never raw argv; path sandboxing (§10) |
| 6 | **Compatibility** | Existing Git Extensions users keep settings, themes, scripts, hotkeys, recent repos, and translations | Importers for `GitExtensions.settings`, theme CSS, and `.xlf` (§9) |
| 7 | **Native feel per platform** | macOS menu bar, Cmd shortcuts, Windows Explorer verbs, touch UI on mobile | Platform shells own chrome, menus, gestures; core supplies keymaps and command metadata |

### 2.2 Constraints

- The **system `git` is the reference implementation**, minimum **2.43.0** (Contract, `GitVersion.LastSupportedVersion`); recommended 2.53.0. Core parses only machine-readable output (`-z`, `--porcelain=2`, fixed `--pretty=format`).
- `packages/core` must run on **Node (Electron main, agent), browsers / Web Workers, and Hermes (React Native)**. It compiles with `"lib": ["ES2022"]` and **no DOM or Node types**.
- **No user accounts** and no cloud backend are required. The agent is self-hosted (localhost, LAN, or a user-run server).
- **License:** the original is GPL-3.0. Porting its code, icons, or translations makes this project a derivative work, so GitExt is **GPL-3.0** unless an ADR chooses a clean-room path (research §12).

---

## 3. System context

### 3.1 Target

```mermaid
flowchart LR
  user([User])
  subgraph Monorepo["gitextension monorepo"]
    subgraph Apps
      d["apps/desktop<br/>(Electron: Win, macOS)"]
      w["apps/web<br/>(React SPA / PWA)"]
      m["apps/mobile<br/>(React Native)"]
      s["apps/server<br/>(GitExt Agent, Node)"]
    end
    subgraph Packages
      core["@gitext/core"]
      proto["@gitext/protocol"]
      uidom["@gitext/ui-dom"]
      react["@gitext/react"]
      tokens["@gitext/tokens"]
      i18n["@gitext/i18n"]
      papi["@gitext/plugin-api"]
    end
  end
  subgraph External
    git[["system git ≥ 2.43"]]
    forge["GitHub / GitLab / Azure DevOps APIs"]
    ci["CI servers<br/>(Actions, GitLab, Azure, Jenkins, TeamCity, AppVeyor)"]
    avatar["Gravatar / GitHub avatars"]
    remotes["git remotes (HTTPS / SSH)"]
  end
  user --> d & w & m
  d -- "main process" --> git
  s --> git
  w -- "WebSocket RPC" --> s
  m -- "WebSocket RPC (optional)" --> s
  d -. "embedded agent for mobile pairing (optional)" .-> m
  git --> remotes
  core --> forge & ci & avatar
```

### 3.2 Package dependency graph

```mermaid
flowchart TB
  d["apps/desktop"] --> uidom & core & proto & react & tokens & i18n
  w["apps/web"] --> uidom & core & proto & react & tokens & i18n
  m["apps/mobile"] --> core & proto & react & tokens & i18n
  s["apps/server"] --> core & proto
  uidom["@gitext/ui-dom"] --> react --> core
  proto["@gitext/protocol"] --> core
  papi["@gitext/plugin-api"] --> core
  plugins["plugins/*"] --> papi
```

| External system | Data sent | Offline behaviour |
|---|---|---|
| Git remotes | Git objects over HTTPS/SSH (user action or background fetch) | Local operations still work |
| Forge APIs (GitHub, GitLab, Azure DevOps) | Repo slug, PR data, OAuth/PAT token | Unavailable |
| CI servers | Commit SHAs, API tokens | Build-status column is empty |
| Avatar providers | Email hash (Gravatar) or username | Initials fallback + disk cache |
| Update check (GitHub releases) | App version | Skipped |

---

## 4. Packages

### 4.1 Responsibilities and dependencies

| Package | Layer | Contains | Depends on |
|---|---|---|---|
| **`@gitext/core`** | Domain + engine + application | **All non-UI functionality of Git Extensions:** models, argument building, the command catalog, output parsers, `GitModule` (repository engine), graph lane layout, patch/partial-staging builder, settings schema + importers, scripts engine, hotkey keymaps, theme model, external links, forge/CI adapters (HTTP-based), plugin host contracts, services, vanilla stores, wiring, interfaces, errors, log facade, `testing/` contract suites | Approved pure-JS libs only (`zustand/vanilla`, `iconv-lite`-compatible codec *behind an interface*, `fast-xml-parser`, `zod`) |
| `@gitext/protocol` | Transport contract | RPC schema for the service API (desktop IPC and agent WebSocket share it), event channels, streaming frames, `createRemoteServices(transport)` client proxy, `serveServices(services, transport)` host | `@gitext/core` (types), `zod` |
| `@gitext/react` | UI bindings | Hooks over core stores/services (`useRepo`, `useRevisions`, `useStatus`, `useOperation`), shared by all React apps | `core`, React |
| `@gitext/ui-dom` | UI components (DOM) | Browse window, revision grid (canvas), left panel, diff viewer (Monaco), commit dialog, all dialogs, settings pages. **Shared by desktop renderer and web** | `react`, `tokens`, `i18n`, Monaco, TanStack Virtual |
| `@gitext/tokens` | Design data | `AppColor` tokens (56), built-in themes `invariant`, `light+`, `dark`, `dark+`, colorblind variants, spacing/type scale | — |
| `@gitext/i18n` | Content data | Catalogs converted from the original `.xlf` (~30 languages, app + plugins), pluralization rules | — |
| `@gitext/plugin-api` | Public SDK | Plugin contract (the counterpart of `IGitPlugin`, `IRepositoryHostPlugin`, `IGitPluginForCommit`, build-server adapters), contribution points | `core` (types only) |

**Why one `core` and not `core` + `app` (as in markdown_viewer):** the goal is that *all* functionality lives in `packages/core` and every app consumes it directly. Core is still **layered internally** (§4.2), and CI enforces those layers the same way it would enforce separate packages. If core grows too large, the `services/` and `stores/` layers can split into `@gitext/app` without moving any code between layers (ADR 0002).

`@gitext/ui-dom` is shared because the desktop renderer and the web app are both React DOM and show the same screens. Each app still **owns its shell**: navigation, window chrome, menus, adapters, and composition root. Mobile has its own native UI (ADR 0006).

### 4.2 `@gitext/core` internal layers

```
packages/core/src/
├── domain/      ← pure: models, value objects, rules. No I/O, no interfaces called.
├── git/         ← pure: args, commands, parsers, GitModule logic over GitRunner
├── engines/     ← GitRepository implementations (cli over GitRunner; isogit over FileSystem)
├── features/    ← pure feature logic: graph, patches, scripts, settings, themes, links, forge, ci…
├── services/    ← application services (orchestration, events, policies)
├── stores/      ← zustand/vanilla stores (metadata only) + wiring
├── interfaces/  ← capability contracts implemented by apps (§4.4)
├── errors/, log/
└── testing/     ← contract suites + fixtures loader (dev-only subpath)
```

Allowed imports go downward only: `stores → services → features/engines → git → domain`. `interfaces` may be imported from anywhere. Nothing imports `testing` outside tests. CI enforces this with dependency-cruiser (`convention.md`).

### 4.3 `@gitext/core` modules

| Layer / module | Contents | Ported from (original) |
|---|---|---|
| `domain/models` | `ObjectId` (validated 40/64-hex, `sha1`/`sha256` object formats), `GitRevision` (incl. artificial `WorkTree`/`Index` ids), `GitRef` (local/remote/tag/stash/head/notes), `GitItemStatus` (flags), `GitItem`, `Remote`, `Submodule(+Status)`, `Worktree`, `Stash`, `BlameLine`, `Conflict`, `GpgInfo`, `AheadBehind`, `RepoState` (merge/rebase/bisect/cherry-pick/revert/am in progress) | `GitExtensions.Extensibility/Git/*`, `GitCommands/Git/*` |
| `domain/rules` | Branch-name normalization and validation, ref-name rules, detached-head detection, repo-state gating ("can commit?", "can checkout?") | `GitBranchNameNormaliser`, `DetachedHeadParser`, `InTheMiddleOf*` |
| `git/args` | `ArgumentBuilder` (conditional items, one-of), quoting, path conversion (`toGitPath`, native display paths, WSL/Cygwin copy-path helpers) | `ArgumentBuilder`, `GitArgumentBuilder`, `PathUtil` |
| `git/commands` | **Command catalog:** one function per operation returning `GitCommand { argv, accessesRemote, changesRepoState, kind }`. See Appendix B | `Commands.cs`, `Commands.Arguments.cs`, `Commands.RebaseOptions.cs` |
| `git/parsers` | Log (`-z` + the Contract format string incl. the `Νоtеʂ:` notes marker), status porcelain v2, `for-each-ref`, `ls-tree`/`ls-files --stage`, blame `--porcelain`, diff/numstat/dirstat, range-diff, worktree list, submodule status, stash list, reflog, remote `-v`, `git describe`, GPG status, git version, progress lines ("Receiving objects: 42%") | `RevisionReader`, `GetAllChangedFilesOutputParser`, `GitTreeParser`, `GitBlameParser`, `GitVersion`, … |
| `git/module` | **`GitModule`**: the port of `GitModule.cs` (IGitModule, ~138 members, Appendix A), built only on `GitRunner` + `TextCodec`. It includes `CommandCache` (read-only output cache) and encoding handling (`i18n.commitEncoding`, `i18n.logOutputEncoding`, lossless re-encode) | `GitModule.cs`, `ExecutableExtensions`, `CommandCache`, `SystemEncodingReader` |
| `engines/cli` | `CliGitRepository implements GitRepository`, a thin adapter from `GitModule` to the engine interface. **Full capability** | — |
| `engines/isogit` | `IsoGitRepository implements GitRepository` over `isomorphic-git` + `FileSystem` + `HttpClient`. **Reduced capability** (§4.5). Separate subpath `@gitext/core/engines/isogit` so desktop/server never bundle it | new |
| `features/graph` | Lane assignment, segments, lane sharing, branch finder, colour slot assignment, incremental append; outputs `GraphRow[]` for any renderer (canvas, Skia) | `RevisionGrid/Graph/*` |
| `features/revision-filter` | Filter model (branches, path, author/committer/message/diff text, date range, first-parent, reflog, show merges/stashes/notes, sort order) → log argv | `FilterInfo`, `FormRevisionFilter`, `RevisionReader.BuildArguments` |
| `features/patches` | Hunk/line selection → patch text for `git apply --cached` / `--reverse` (stage, unstage, reset lines); patch file parsing for view/apply | `PatchManager`, `PatchProcessor`, `PatchGrid` |
| `features/diff` | Diff line model, line-number analyzer, word-level highlight ranges, combined-diff, ANSI escape → spans, difftastic/grep/range-diff highlight models | `Editor/Diff/*` |
| `features/commit-message` | Message persistence (`.git/COMMITMESSAGE`, `MERGE_MSG`), templates, previous-messages history, word-wrap rules, fixup/squash/amend prefixes, auto-complete candidates (file names, identifiers from diff) | `CommitMessageManager`, `CommitTemplateManager`, `WordWrapper`, `AutoCompletion/*` |
| `features/conflicts` | Conflict listing (stages 1/2/3), side choice rules, binary handling, mergetool invocation model | `MergeConflictHandler`, `FormResolveConflicts` logic |
| `features/rebase-todo` | Interactive rebase todo parse, edit, and serialize; highlighting tokens | `RebaseTodoHighlightingStrategy`, `EditTodoRebase` |
| `features/settings` | **AppSettings schema** (~316 typed keys, same names; Contract), defaults, validation, `GitExtensions.settings` XML importer/exporter, git-config layering (system/global/local/worktree, effective values), per-repo distributed settings | `AppSettings*.cs`, `DistributedSettings`, `EffectiveGitConfigSettings` |
| `features/checklist` | Environment checks: git found/version, `user.name`/`email`, HOME, diff/merge tool configured, SSH client, credential helper, `core.autocrlf` per OS | `ChecklistSettingsPage`, `CheckSettingsLogic` |
| `features/tools` | Diff/merge tool presets (**per-OS data**), custom tools from git config, difftool/mergetool argv | `DiffMergeTools/*` |
| `features/scripts` | Script definitions (Contract, from the settings XML), events, token parser (`{sHash}`, `{cBranch}`, `{UserInput:…}`…, Appendix D), execution plan | `ScriptsEngine/*` |
| `features/hotkeys` | Command ids per scope (Browse, RevisionGrid, Commit, FileViewer, Blame, Scripts…), default keymaps **per OS** (`Mod` = Cmd/Ctrl), user overrides, uniqueness | `Hotkey/*`, `HotkeyCommand` |
| `features/themes` | Theme model over `@gitext/tokens`; CSS theme parser/serializer (Contract format `.GraphBranch1 { color: … }`, `.colorblind`) | `ThemeLoader`, `ThemePersistence`, `AppColor*` |
| `features/repo-history` | Recent/favorite repositories, categories, path-shortening strategies, XML import | `UserRepositoryHistory/*` |
| `features/external-links` | Revision link definitions (regex over message/remote → URL), built-in GitHub/Azure DevOps remote parsers | `ExternalLinks/*`, `Remotes/*` |
| `features/avatars` | Provider chain (Gravatar, GitHub, custom URL template, initials), cache policy | `Avatars/*` |
| `features/forge` | Repository-host adapters over `HttpClient`: GitHub (fork, PRs, create PR, comments), GitLab, Azure DevOps | `GitHub3` plugin, `Git.hub`, `RepoHosting/*` |
| `features/ci` | Build-status adapters: GitHub Actions, GitLab, Azure DevOps, Jenkins, TeamCity, AppVeyor | `BuildServerIntegration/*` |
| `features/analysis` | Plugin logic that needs no UI: find large files, delete unused branches, create local tracking branches, release notes generator, statistics/impact aggregation | corresponding plugins |
| `features/cli-verbs` | Command-line verb parser (Contract, Appendix C) → `AppIntent` | `GitUICommands.RunCommand` |
| `services/*` | See §4.6 | `GitUICommands`, form logic |
| `stores/*` | `createSessionStore`, `createRefsStore`, `createStatusStore`, `createOperationsStore`, `createRepoListStore`, `createSettingsStore`; `wiring/connectStores(services, stores)` | — |
| `interfaces` | Capability contracts (§4.4) | `IExecutable`, `IProcess`, … |
| `errors`, `log` | Typed errors (`GitError` with exit code + stderr, `ConflictError`, `AuthError`, `NotARepoError`, `UnsupportedByEngineError`, `CancelledError`), `describeError`, log facade with never-log list | `GitException`, `ExecutionResult` |
| `testing` | Contract suites: `GitRunner`, `GitRepository` (capability-aware), `FileSystem`, `FileWatcher`, `SecureStore`, `KeyValueStore`; fixture loader | `GitCommands.Tests` fixtures |

### 4.4 Capability interfaces (**Proposed**)

```ts
// ---- execution -------------------------------------------------------------
export interface GitRunner {
  readonly info: { readonly gitVersion: string; readonly platform: "win32" | "darwin" | "linux" }
  run(req: GitRunRequest, signal?: AbortSignal): GitProcess
}
export interface GitRunRequest {
  readonly argv: readonly string[]            // built only by git/commands + ArgumentBuilder
  readonly cwd: string                        // repo working dir (native path)
  readonly env?: Readonly<Record<string, string>>
  readonly stdin?: Uint8Array
  readonly interactive?: InteractiveHooks     // askpass / editor callbacks (§7.6)
}
export interface GitProcess {
  readonly stdout: AsyncIterable<Uint8Array>  // raw bytes; decoding is core's job
  readonly stderr: AsyncIterable<Uint8Array>
  readonly exit: Promise<{ readonly code: number }>
  kill(): void
}
export interface TextCodec {                  // Hermes lacks full TextDecoder → injected
  decode(bytes: Uint8Array, encoding: string): string
  encode(text: string, encoding: string): Uint8Array
}

// ---- repository engine (implemented in core: cli + isogit) -----------------
export interface GitRepository {
  readonly capabilities: EngineCapabilities   // data, see §4.5
  readonly workingDir: string
  getState(): Promise<RepoState>
  readRevisions(filter: RevisionFilter, signal?: AbortSignal): AsyncIterable<readonly GitRevision[]>  // batches
  getRefs(opts?: RefQuery): Promise<readonly GitRef[]>
  getStatus(opts?: StatusQuery): Promise<readonly GitItemStatus[]>
  getDiff(req: DiffRequest): Promise<DiffResult>
  getBlame(req: BlameRequest, signal?: AbortSignal): Promise<readonly BlameLine[]>
  execute(cmd: GitCommand, sink?: OperationSink, signal?: AbortSignal): Promise<OperationResult>
  // …typed members mirroring IGitModule (Appendix A); unsupported ones throw UnsupportedByEngineError
}

// ---- platform services -----------------------------------------------------
export interface FileSystem {                  // repo files (.gitignore, .mailmap, COMMITMESSAGE, themes, …)
  readFile(path: string): Promise<Uint8Array>; writeFile(path: string, data: Uint8Array): Promise<void>
  stat(path: string): Promise<FileStat | undefined>; readdir(path: string): Promise<readonly string[]>
  mkdir(path: string): Promise<void>; rm(path: string, opts?: { recursive?: boolean }): Promise<void>
}
export interface FileWatcher { watch(root: string, opts: WatchOptions, listener: (e: FsEvent[]) => void): Unsubscribe }
export interface KeyValueStore { get(key: string): string | undefined; set(key: string, value: string): void; delete(key: string): void }
export interface SecureStore { get(key: string): Promise<string | undefined>; set(key: string, value: string): Promise<void>; delete(key: string): Promise<void> }
export interface HttpClient { request<T>(req: HttpRequest, signal?: AbortSignal): Promise<HttpResponse<T>> }   // NetworkError | OfflineError | HttpError
export interface ProcessLauncher {             // external tools: difftool, mergetool, editor, gitk, git gui, terminal, file manager, browser
  readonly supports: ReadonlySet<LaunchKind>
  launch(req: LaunchRequest): Promise<LaunchResult>
}
export interface PtyProvider { spawn(req: PtyRequest): PtySession }              // embedded console (desktop, agent)
export interface CredentialPrompter {          // answers askpass / credential / host-key prompts
  prompt(req: CredentialPromptRequest): Promise<CredentialPromptResponse | undefined>
}
export interface Notifier { notify(n: AppNotification): void }                    // toasts / OS notifications
export interface Clock { now(): number }
export interface LogSink { write(entry: LogEntry): void }
export interface PluginSandbox { load(manifest: PluginManifest): Promise<PluginHandle> }
```

**Adapter matrix:**

| Interface | Desktop (Electron main) | Agent (`apps/server`) | Web (browser) | Mobile (RN) |
|---|---|---|---|---|
| `GitRunner` | `NodeGitRunner` (`child_process.spawn`, tree-kill) | `NodeGitRunner` | — (engine runs on agent) | — (engine runs on agent) |
| `GitRepository` | `CliGitRepository` | `CliGitRepository` | via agent, **or** `IsoGitRepository` | `IsoGitRepository` (local), **or** via agent |
| `TextCodec` | `iconv-lite` | `iconv-lite` | `TextDecoder` + `iconv-lite` fallback | `iconv-lite` (pure JS) |
| `FileSystem` | Node `fs` | Node `fs` (sandboxed roots) | OPFS / `lightning-fs` (IndexedDB) | `react-native-fs` / `@dr.pogodin/react-native-fs` |
| `FileWatcher` | `@parcel/watcher` | `@parcel/watcher` → events over RPC | agent events; polling in isogit mode | AppState-foreground refresh + polling |
| `KeyValueStore` | `electron-store` (JSON in `userData`) | JSON file | `localStorage` | MMKV |
| `SecureStore` | `safeStorage` / keytar (Keychain, Credential Manager) | OS keychain or encrypted file | non-extractable Web Crypto key + IndexedDB | Keychain / Keystore |
| `HttpClient` | `fetch` (Node) | `fetch` | `fetch` (+ CORS proxy for isogit remotes) | `fetch` |
| `ProcessLauncher` | `shell.openPath`, spawn tools, per-OS terminal | spawn (only allowed tools) | browser tabs only | `Linking` only |
| `PtyProvider` | `node-pty` | `node-pty` (streamed) | xterm.js ↔ agent | — |
| `CredentialPrompter` | renderer dialog via IPC | forwards to the connected client | in-app dialog | native dialog |
| `Notifier` | Electron `Notification` + dock/taskbar badge | forwards to client | in-app toast | in-app toast / local notification |
| `PluginSandbox` | `utilityProcess` | `worker_threads` | Web Worker | not supported in v1 |

Every adapter runs the matching `@gitext/core/testing` contract suite.

### 4.5 Engine capabilities (**Proposed**; confirmed by spike S2)

Capability differences are data (ADR 0004). The UI reads `capabilities` and hides or disables features. It never branches on platform.

```ts
export type EngineFeature =
  | "log" | "status" | "diff" | "blame" | "commit" | "amend" | "stage-lines"
  | "branch" | "tag" | "checkout" | "merge" | "rebase" | "rebase-interactive" | "cherry-pick" | "revert"
  | "reset" | "stash" | "clean" | "fetch" | "pull" | "push" | "clone" | "remotes-ssh" | "remotes-https"
  | "submodules" | "worktrees" | "sparse-checkout" | "bisect" | "reflog" | "notes" | "gpg-sign" | "gpg-verify"
  | "format-patch" | "apply-patch" | "archive" | "gc" | "fsck" | "lfs" | "hooks" | "external-tools" | "console"
export type EngineCapabilities = Readonly<Record<EngineFeature, "full" | "partial" | "none">>
```

| Feature group | `CliGitRepository` (desktop, agent) | `IsoGitRepository` (web offline, mobile local) |
|---|---|---|
| log, refs, status, diff, commit, branch, tag, checkout, fetch/pull/push/clone over HTTPS | full | full / partial (merge-only pull; no hooks) |
| stash | full | partial (verify isomorphic-git `stash` API in S2) |
| merge | full | partial (simple merges; conflicts are listed but not 3-way-editable) |
| rebase, interactive rebase, cherry-pick, revert, bisect | full | none |
| blame, reflog, notes | full | blame: partial (computed in JS, slow); reflog/notes: none |
| submodules, worktrees, sparse-checkout, LFS | full | none |
| SSH remotes, GPG sign/verify, hooks | full (system ssh/gpg) | none |
| external diff/merge tools, embedded console, Explorer/Finder integration | desktop only | none |

**Mobile full-parity path:** connect to a GitExt Agent (the user's desktop app with the embedded agent, or `apps/server`). A native **libgit2** Turbo Module is a future option (ADR pending, §15.2).

### 4.6 Services (`@gitext/core/services`)

Services are the counterpart of `GitUICommands` plus the orchestration code in the original forms. Every app, and the agent, uses the same services.

| Service | Owns | Dependencies |
|---|---|---|
| `WorkspaceService` | Open/close repos, `RepositorySession` per repo **and per submodule** (one module = one repo, Contract rule), superproject/top-module navigation, recent/favorites | `GitRepository` factory, `KeyValueStore` |
| `RepoChangedBus` | `repoChanged(repoId, reason)`: fired after every `changesRepoState` operation, watcher event, or focus refresh; drives store invalidation | — |
| `OperationService` | **Every mutating/remote command**: queue, progress parsing, streamed output (the process-dialog model), cancel, result, command log, `Before*`/`After*` script hooks, repoChanged | `GitRepository`, `ScriptsService` |
| `RevisionService` | Streaming history per filter, graph build (`features/graph`), artificial WorkTree/Index rows, stashes, notes, quick search, go-to-commit, "latest request wins" cancellation | `GitRepository` |
| `StatusMonitorService` | Working-tree change count + state; watcher debounce; **Contract timings:** min interval 30 s, periodic 5 min (60 s on WSL), interactive delay | `FileWatcher`, `GitRepository`, `Clock` |
| `RefsService` | Branches (with path folders), remotes, tags, stashes, submodules, worktrees; ahead/behind; left-panel tree model | `GitRepository` |
| `CommitService` | Commit guards (conflicts, empty message, detached HEAD), options (amend, sign-off, GPG, no-verify, author, reset author, allow empty), message manager/templates, commit-and-push, fixup/squash/amend commits | `OperationService`, `FileSystem` |
| `StagingService` | Stage/unstage/reset by file, hunk, line; assume-unchanged, skip-worktree, stop tracking; add to `.gitignore` | `GitRepository`, `features/patches` |
| `BranchService` / `TagService` | Create (incl. orphan)/rename/delete (worktree + current-branch guards, merged vs force), remote delete; tags lightweight/annotated/signed | `OperationService` |
| `CheckoutService` | Branch/revision/remote-branch checkout, local-changes action (merge/reset/stash/dont-change) with auto-stash + pop, new-branch create/reset, tracking | `OperationService` |
| `MergeService` / `RebaseService` / `CherryPickService` / `RevertService` | Options plus **state machines** (in progress → conflict → continue/skip/abort/edit-todo); interactive todo | `OperationService`, `features/rebase-todo` |
| `ConflictService` | Conflict list, choose ours/theirs/base, mergetool launch, mark resolved, commit prompt when all are resolved | `GitRepository`, `ProcessLauncher` |
| `ResetService` / `CleanService` | Reset current/other branch (soft/mixed/hard/keep/merge), reset changes, `git clean` modes (dry-run preview first) | `OperationService` |
| `StashService` | Save (keep index, untracked, selected files, staged only), apply, pop, drop (confirm), preview | `OperationService` |
| `RemoteService` | Fetch (all, prune, tags), pull (merge/rebase/fetch-only, auto-stash), push (single/all/tags/multi, **force-with-lease** by default), clone (depth, single-branch, submodules, bare), remote CRUD, default pull action, upstream remote | `OperationService`, `CredentialService` |
| `CredentialService` | Askpass bridge, credential-helper detection, token vault for forges/CI, SSH key hints (PuTTY only as a Windows option) | `CredentialPrompter`, `SecureStore` |
| `SubmoduleService` / `WorktreeService` / `SparseService` | Submodule add/init/update/sync/status (background provider); worktree create/manage/prune; sparse-checkout patterns | `OperationService` |
| `HistoryToolsService` | Bisect (start/good/bad/skip/stop), reflog, file history (follow renames), blame, compare (branch vs merge-base, two revisions, vs working dir, range-diff), grep | `GitRepository` |
| `PatchService` / `ArchiveService` | Format-patch (files/email), apply patch (mailbox/diff, 3-way), view patch; archive zip/tar with subpath | `OperationService`, `FileSystem` |
| `MaintenanceService` | gc/compress, fsck + recover lost objects, delete `index.lock`, edit `.git/config`, `.gitignore`/`.git/info/exclude`/`.gitattributes`/`.mailmap` editors | `GitRepository`, `FileSystem` |
| `SettingsService` | App settings (schema-validated), git config layers, per-repo settings, import from the original app, `Saved` event | `KeyValueStore`, `GitRepository` |
| `ScriptsService` / `HotkeyService` / `ThemeService` | User scripts (run, hotkeys, menu contributions); keymaps; active theme and user themes | `ProcessLauncher`, `KeyValueStore`, `FileSystem` |
| `AvatarService` / `ExternalLinksService` / `GpgService` | Avatar resolve + cache; revision links; signature info | `HttpClient`, `FileSystem`, `GitRepository` |
| `ForgeService` / `BuildStatusService` | PRs, forks, create PR; CI status per commit (grid column, report links) | `HttpClient`, `SecureStore` |
| `ToolsService` | External difftool/mergetool/editor/gitk/git-gui/terminal/file-manager launches, checklist | `ProcessLauncher` |
| `ConsoleService` | Embedded terminal sessions per repo (bash/zsh/pwsh/cmd per OS) | `PtyProvider` |
| `PluginHost` | Load, register, and unregister plugins; contribution points (menu items, grid columns, settings pages as JSON schema, commit-form hooks, repo hosts, CI adapters); isolate failures (the counterpart of `FailedPluginWrapper`) | `PluginSandbox` |
| `AppService` | Boot, CLI verb → `AppIntent`, update check, telemetry opt-in (default **off**), crash-report hook | all |

Rules:

- Services expose intention-named methods and `on<Event>(listener): Unsubscribe`. They never import stores or UI.
- Stores hold **metadata only**: current repo, refs, status counts, operation list, settings snapshot. Large data (revisions, diffs, blame) is fetched per view through hooks, with caching (React Query on React apps).
- `wiring/connectStores(services, stores)` is written once and reused by every app **and** by the agent (which forwards store deltas to clients).

---

## 5. Data architecture

### 5.1 Domain model

```mermaid
erDiagram
  WORKSPACE ||--o{ REPOSITORY_SESSION : "open repos (tabs/windows)"
  REPOSITORY_SESSION ||--o{ REPOSITORY_SESSION : "submodule sessions"
  REPOSITORY_SESSION ||--|| REPO_STATE : has
  REPOSITORY_SESSION ||--o{ REF : lists
  REPOSITORY_SESSION ||--o{ OPERATION : runs
  REF }o--|| REVISION : "points to"
  REVISION ||--o{ REVISION : "parents"
  REVISION ||--o{ FILE_CHANGE : "diff vs parent"
  REPOSITORY_SESSION ||--o{ FILE_STATUS : "worktree + index"
  APP_SETTINGS ||--o{ SCRIPT : defines
  APP_SETTINGS ||--o{ HOTKEY_OVERRIDE : defines
  REPO_HISTORY ||--o{ RECENT_REPO : lists
```

- **The git repository is the only source of truth for repo data.** GitExt stores no commits, refs, or status. It only caches them.
- App-owned data: settings, scripts, hotkeys, themes, recent/favorite repos, avatar cache, forge/CI tokens, and plugin settings.

### 5.2 Persistence by platform

| Concern | Desktop | Agent | Web | Mobile |
|---|---|---|---|---|
| App settings (incl. scripts, hotkeys) | `userData/settings.json` (+ portable mode next to the executable, Contract with the original's portable mode) | `~/.gitext/settings.json` | agent's settings, or `localStorage` in isogit mode | MMKV |
| Recent/favorite repos | `userData/repositories.json` | agent file | agent / `localStorage` | MMKV |
| Secrets (forge/CI tokens, HTTPS creds for isogit) | OS keychain via `safeStorage` | OS keychain / encrypted file | Web Crypto-wrapped in IndexedDB | Keychain / Keystore |
| Avatar & forge caches | `userData/cache/` | `~/.gitext/cache/` | Cache Storage | caches dir |
| Repositories on disk | user folders | configured roots only | OPFS / IndexedDB (isogit) | app documents dir (isogit) |
| User themes / plugins | `userData/themes`, `userData/plugins` | agent dirs | agent-provided | bundled only |

### 5.3 Settings schema (**Contract** keys)

Core defines one zod schema, generated from `AppSettings.cs`. It keeps the **original key names and paths** (`SettingsPath`: `Appearance`, `Confirmations`, `Detailed`, `Dialogs`, `RecentRepositories`, …). Two consequences:

- A user's `GitExtensions.settings` XML can be imported losslessly: unknown keys are preserved, and Windows-only keys are kept but inert on macOS.
- Git config values are **never copied** into app settings. They are always read live through `git config` layering (`GetEffectiveSetting`).

---

## 6. Platform architectures

### 6.1 Desktop (`apps/desktop`): Electron, first and full

```mermaid
flowchart LR
  subgraph Main["Electron main (Node): composition root"]
    boot["bootstrap/create-services.ts"]
    svc["@gitext/core services + stores + wiring"]
    ad["adapters: NodeGitRunner · fs · @parcel/watcher · safeStorage · node-pty · ProcessLauncher · Notifier"]
    host["@gitext/protocol serveServices(ipcTransport)"]
    agent["optional embedded Agent (WebSocket) for mobile pairing"]
    os["OS integration: menus · CLI verbs · single instance · dock/taskbar progress · jump list · auto-update"]
    boot --> svc --> ad
    svc --> host & agent
  end
  subgraph Util["utilityProcess"]
    plug["PluginHost sandbox"]
    logp["heavy log parsing (optional)"]
  end
  subgraph Pre["preload (contextBridge)"]
    bridge["window.gitext = createRemoteServices(ipc)"]
  end
  subgraph Ren["Renderer (React DOM, sandboxed)"]
    ui["@gitext/ui-dom screens"]
    hooks["@gitext/react hooks"]
    worker["Web Worker: graph layout"]
  end
  host <--> bridge <--> hooks --> ui
  ui --> worker
  svc <--> Util
```

- **The renderer never imports Node, `git`, or native modules.** It sees the service API only through `window.gitext`: the same proxy the web app gets over WebSocket (ADR 0003).
- **Windows:** Explorer context verbs are registered by the installer (NSIS/MSIX, HKCU `Directory\shell`, `Directory\Background\shell`) → `GitExt.exe <verb> <path>`. Taskbar progress uses `win.setProgressBar`. Recent repos go in the jump list (`app.setJumpList`). PuTTY/plink is an optional SSH mode.
- **macOS:** native app menu (About, Settings…, Services, Quit per HIG); a Finder **Quick Action** calling `gitext browse <path>`; the Dock menu and Dock progress; `open-file`/`open-url` handling; notarized DMG.
- **Git discovery:**
  - macOS: `/opt/homebrew/bin/git`, `/usr/local/bin/git`, `/usr/bin/git` (Xcode CLT prompt handled)
  - Windows: `%ProgramFiles%\Git\cmd\git.exe`, the registry `GitForWindows` key, then PATH
- **Windows** (Electron `BrowserWindow`): the browse window per repo; separate windows for File History, Blame, Settings, and optionally Commit (matching the original's independent forms). All other dialogs are in-window modals.

#### Platform skins (macOS)

The renderer is one React app with two skins, chosen by `data-skin` on `<html>` (`mac` on macOS with
the Native interface style, `classic` everywhere else). Menus are one declarative spec rendered
natively on macOS and in the window elsewhere; the macOS look is CSS plus a few injected behaviors
(sheets, native context menus, template icons). Windows and Linux are unchanged. Design and decisions:
[ADR 0017](adr/0017-platform-skins-and-native-menu.md); plan: [`plan/02-mac-native`](plan/02-mac-native/README.md).

### 6.2 Agent (`apps/server`): the headless full engine

- It is a Node process that runs **the same composition as desktop main**, minus OS integration. It serves `@gitext/protocol` over **WebSocket (JSON-RPC 2.0 + binary stream frames)**.
- Modes:
  - `gitext serve --local`: 127.0.0.1, random port, one-time token. Used by the web app on the same machine.
  - `--lan`: TLS with a self-signed certificate, pinned during QR pairing. Used by mobile.
  - `--server`: behind a reverse proxy, with token/OIDC auth, for self-hosted teams.
- **Repository roots are explicit.** The agent only opens repos under configured roots (path sandbox).
- **It exposes typed service calls, never raw argv** (ADR 0007). A client cannot run arbitrary git or shell commands. Scripts and external tools run only if the agent owner enables them.
- The desktop app can **embed the agent** ("Allow mobile devices to connect"), so one install serves the phone.

### 6.3 Web (`apps/web`)

| Mode | Engine | Parity | Notes |
|---|---|---|---|
| **Agent mode** (default) | services on the agent, proxied | Full except OS integration and external tools on the client machine | Same `@gitext/ui-dom` as desktop; PWA install |
| **Browser mode** | `IsoGitRepository` in a Web Worker, OPFS storage | Reduced (§4.5) | HTTPS remotes need a **CORS proxy** (self-hosted `apps/server --cors-proxy` or the forge's CORS support); SSH not possible |
| Forge browse [future] | read-only over forge REST APIs | Browse/PR only | ADR later |

The web app shell owns routing (`/repo/:id/…`), agent connection and pairing UI, and PWA manifest/service worker. Screens come from `@gitext/ui-dom`.

### 6.4 Mobile (`apps/mobile`)

```mermaid
flowchart TB
  subgraph UI["apps/mobile UI (native views)"]
    screens["Screens: Repos · History(graph) · Commit detail · Changes/Stage · Commit · Branches · Stash · Remotes · Settings"]
  end
  subgraph Bind["binding"]
    hooks["@gitext/react hooks"]
    ctx["bootstrap/ServiceContext"]
  end
  subgraph Core["@gitext/core (in Hermes)"]
    svcl["services + stores"]
    iso["IsoGitRepository (local repos)"]
    rem["@gitext/protocol client (agent repos)"]
  end
  subgraph Native["adapters"]
    ad["RN FS · MMKV · Keychain/Keystore · fetch · QR scanner (pairing) · share sheet"]
  end
  screens --> hooks --> ctx --> svcl
  svcl --> iso & rem
  iso --> ad
```

- **Two kinds of repository**, shown side by side in the repo list:
  - **Local:** cloned on the device over HTTPS with a token, using the isogit engine.
  - **Remote:** a repo on a paired agent, with full capability.
- The graph is rendered with `react-native-skia` from `features/graph` rows. Lists use FlashList. The diff is a native text view with core's diff line model.
- Scope for v1: browse, diff, stage/unstage (file and hunk), commit, branch/checkout, stash, fetch/pull/push, clone. Everything else is agent-only and shown as disabled with a "Needs GitExt Agent" hint, driven by the capability data.
- Toolchain: React Native (New Architecture, Hermes). Expo or bare CLI is ADR 0014 (pending), following the team's markdown_viewer and voxclone precedents.

### 6.5 Shared UI (`@gitext/ui-dom`)

| Screen / component | Original | Implementation note |
|---|---|---|
| Browse layout (left panel, grid, commit info below/left/right, tabs Commit/File tree/Diff/GPG/Console) | `FormBrowse` | `react-resizable-panels`; layout persisted to settings (`CommitInfoPosition`) |
| Revision grid | `RevisionGridControl`, `RevisionDataGridView` | TanStack Virtual rows; one **canvas** per viewport for lanes; DOM for ref labels; column providers as column defs |
| Left panel tree | `RepoObjectsTree` | Virtualized tree; context actions from core command metadata |
| Diff / file viewer / blame | `FileViewer`, `BlameControl` (ICSharpCode.TextEditor) | **Monaco** (DiffEditor + gutters for line staging, blame margin) |
| Commit dialog | `FormCommit` | Staged/unstaged `FileStatusList`, Monaco message editor with Chromium spellcheck and completion provider |
| Process dialog | `FormProcess`, `FormRemoteProcess`, `FormStatus` | `<OperationPanel>` bound to `OperationService` streams |
| Dialogs (≈85) | `CommandsDialogs/*` | One folder per dialog; logic lives in core services, so dialogs are thin |
| Settings | `FormSettings` + pages | Generated from the core settings schema plus custom pages (hotkeys, scripts, colors) |
| Terminal | ConEmu / Mintty | xterm.js ↔ `ConsoleService` |
| Dashboard | `Dashboard` | Recent/favorite repos, start actions |

---

## 7. Runtime flows

The services are shared across apps. The flows below show desktop; web and mobile-with-agent differ only in transport.

### 7.1 Boot

```mermaid
sequenceDiagram
  participant Main as Electron main
  participant B as create-services
  participant S as core services
  participant R as Renderer
  Main->>B: build adapters (git discovery, fs, watcher, stores)
  B->>S: construct services, stores, connectStores()
  B->>S: AppService.boot()
  S->>S: load settings (import original settings on first run) → checklist (git ≥ 2.43, user.name/email) → plugins (isolated)
  Main->>Main: parse CLI verb / second-instance args → AppIntent
  Main->>R: create window, expose window.gitext
  R->>S: getInitialState() + subscribe(store deltas)
  S-->>R: dashboard or open repo per AppIntent
```

### 7.2 Open repository & stream history

```mermaid
sequenceDiagram
  participant UI as Grid (renderer)
  participant W as Graph worker
  participant RS as RevisionService
  participant G as GitRepository (cli)
  UI->>RS: readRevisions(filter)  [previous stream aborted]
  RS->>G: git log -z --pretty=format:<Contract format> [--topo-order] -- <path>
  loop batches (e.g. 500 revisions)
    G-->>RS: parsed GitRevision[]
    RS-->>UI: batch (ids, parents, refs, subject, author, dates)
    UI->>W: append(batch) → incremental lane layout
    W-->>UI: GraphRow[] for visible range
  end
  RS-->>UI: done (+ stashes, artificial WorkTree/Index rows)
```

- Only compact revision records cross IPC. Message bodies, notes, and diffs are loaded on selection.
- The **graph is laid out on the client** (in a worker), so the agent protocol stays small and every UI (canvas, Skia) renders the same `GraphRow` model.

### 7.3 Status monitor

A watcher event (worktree or `.git`) is debounced, then `git status --porcelain=2 -z [--no-optional-locks]` runs and the status store updates (Commit-button badge, WorkTree/Index rows). Minimum and periodic intervals follow the Contract timings (§4.6). Window focus triggers a refresh; background fetch is a plugin.

### 7.4 Operation (mutating command), e.g. Checkout with auto-stash

```mermaid
sequenceDiagram
  participant UI
  participant CS as CheckoutService
  participant OS as OperationService
  participant SC as ScriptsService
  participant G as GitRepository
  participant Bus as RepoChangedBus
  UI->>CS: checkout(branch, {localChanges: "stash"})
  CS->>SC: run BeforeCheckout (may cancel)
  CS->>OS: execute(Commands.stashSave(...))
  CS->>OS: execute(Commands.checkoutBranch(...))
  OS-->>UI: operation stream (output, progress, cancel)
  CS->>OS: execute(Commands.stashPop())  — conflict → ConflictService
  OS->>Bus: repoChanged (changesRepoState = true)
  CS->>SC: run AfterCheckout
  Bus-->>UI: stores invalidate → grid, left panel, status refresh
```

Every operation from the original L3 flows (commit, push, pull, merge, rebase, stash, clone, conflicts, submodules) follows this shape. The original flow docs (`.github/copilot-docs/L3-flows/*.md`) are the **acceptance spec** for each service.

### 7.5 Commit (with partial staging)

1. The user selects lines. `features/patches` builds a patch, and `git apply --cached` stages it.
2. `CommitService.commit(options)` runs the guards: conflicts, a valid message, and the detached-HEAD prompt as a decision returned to the UI.
3. It persists the message, runs `BeforeCommit` scripts, runs `Commands.commit(...)`, fires `repoChanged`, and runs `AfterCommit`.
4. Optionally it runs `RemoteService.push`.

### 7.6 Remote operation & credentials (askpass bridge)

```mermaid
sequenceDiagram
  participant UI
  participant RS as RemoteService
  participant R as NodeGitRunner
  participant git
  participant AP as gitext-askpass (tiny helper)
  participant CR as CredentialService
  UI->>RS: push(opts)
  RS->>R: run(argv, env{GIT_ASKPASS, SSH_ASKPASS, SSH_ASKPASS_REQUIRE=force, GITEXT_ASKPASS_SOCKET, token})
  R->>git: spawn
  git->>AP: "Password for https://…" / "Enter passphrase…"
  AP->>CR: prompt over local socket (per-operation token)
  CR->>UI: CredentialPrompter.prompt()  (or cached secret)
  UI-->>CR: answer / cancel
  CR-->>AP: answer
  AP-->>git: stdout
  git-->>RS: progress ("Writing objects: 73%") → operation stream
```

- System credential helpers take precedence: `osxkeychain` on macOS, Git Credential Manager on Windows. The bridge covers only what they don't.
- With the agent, the prompt travels to the connected client over the protocol. With isogit, `onAuth` calls `CredentialService` directly.

### 7.7 Conflict resolution

After merge, rebase, pull, cherry-pick, or stash-pop, `RepoState` shows conflicts. `ConflictService` lists them (stage 1/2/3). For each file the user can:

- open the mergetool (desktop),
- open the built-in 3-way view (Monaco), or
- pick ours or theirs.

Each resolution is recorded with `git add` or `git rm`. When none are left, the service offers to continue or commit. Abort is always available (a Contract safety rule).

### 7.8 Mobile pairing

1. On desktop: Settings → "Allow mobile devices", which starts the embedded agent (`--lan`) and shows a QR code containing host, port, cert fingerprint, and a one-time pairing token.
2. Mobile scans it and stores a device token in Keychain/Keystore.
3. After that, remote repos appear in the mobile repo list, and the user can revoke devices on desktop.

---

## 8. Plugins

- **Contract (new):** `@gitext/plugin-api` has `id`, `name`, `description`, `icon`, `settingsSchema`, `activate(ctx)`, `deactivate()`, and `execute(ctx) → { refresh: boolean }` (a counterpart of `IGitPlugin.Execute` returning refresh). Specialized kinds: `repositoryHost`, `buildServer`, `commitForm`.
- **Context:** a restricted core facade (read APIs, `OperationService` for commands, events), UI contributions as **data** (menu items, grid columns, settings pages as JSON schema, panels as sandboxed webviews on DOM platforms only), `HttpClient`, and scoped `SecureStore`.
- **Isolation:** `utilityProcess` on desktop, `worker_threads` on the agent, Web Worker on web. A crashing plugin is disabled and reported (the counterpart of `FailedPluginWrapper`). Mobile: built-in logic only in v1.
- **Built-ins:** the original's plugin *logic* is in `core/features/{forge,ci,analysis}`, so it works on every platform. `plugins/*` wraps that logic with contributions. This covers GitHub, the CI adapters, BackgroundFetch, DeleteUnusedBranches, FindLargeFiles, CreateLocalBranches, Statistics/Impact, ReleaseNotes, ProxySwitcher, Gource (launcher, desktop only), and AutoCompileSubmodules (Windows/VS, low priority).
- The original .NET/MEF plugins **cannot** load. This is documented as a breaking change.

---

## 9. Compatibility contracts

| Contract | Version marker | Core module | Original source | Fixture |
|---|---|---|---|---|
| Minimum git version | 2.43.0 (recommended 2.53.0) | `git/parsers/version` | `GitVersion.cs` | unit test |
| Log format + notes marker | `%H%T%P%n%at%n%ct%n%aN%n%aE%n%cN%n%cE%n{%gD%n}%B{%n Νоtеʂ:%n%N}` with `-z` | `git/parsers/log` | `RevisionReader._fullFormat` | `fixtures/log/` |
| Status format | `status --porcelain=2 -z` | `git/parsers/status` | `GetAllChangedFilesOutputParser` | `fixtures/status/` |
| App settings keys | `GitExtensions.settings` XML, `SettingsPath` tree | `features/settings` | `AppSettings*.cs`, root `GitExtensions.settings` | `fixtures/settings/` |
| Scripts | ScriptInfo XML in settings; events; tokens (App. D) | `features/scripts` | `ScriptsEngine/*` | `fixtures/scripts/` |
| Hotkeys | `HotkeyCommand` XML (names are serialization keys) | `features/hotkeys` | `Hotkey/*` | `fixtures/hotkeys/` |
| Themes | CSS classes per `AppColor` + `.colorblind` | `features/themes`, `@gitext/tokens` | `GitUI/Themes/*.css` | `fixtures/themes/` |
| Translations | XLIFF 1.2 `*.xlf`, `*.Plugins.xlf` | `@gitext/i18n` tooling | `GitUI/Translation/*` | import test |
| Recent repositories | Repository XML serializer | `features/repo-history` | `RepositoryXmlSerialiser` | `fixtures/repo-history/` |
| CLI verbs | verb set + flags (App. C) | `features/cli-verbs` | `GitUICommands.RunCommand` | unit test |
| Revision links | link definitions in settings / `.git/config` | `features/external-links` | `ExternalLinks/*` | `fixtures/links/` |
| Status monitor timings | 30 s min, 5 min periodic, 60 s WSL | `services/status-monitor` | `GitStatusMonitor` | unit test |

**Rules** (`convention.md`): readers accept every version; writers emit the current one; unknown fields are preserved on round-trip; fixtures are exported from the original's test suite (`tests/app/UnitTests/GitCommands.Tests`) and from real git runs.

---

## 10. Security architecture

### 10.1 Trust boundaries

| Boundary | Untrusted input | Controls |
|---|---|---|
| Repository content | File names, commit messages, refs, `.gitmodules`, `.git/config` from clones, hooks | Parse `-z` only; never interpolate into shells; argv arrays only (`ArgumentBuilder`); show hooks-enabled status; `safe.directory` respected |
| User-provided text → git | Branch names, URLs, paths, script tokens | Validation rules in `domain/rules`; `--` separators before paths; refuse option-looking values (`-…`) where a ref or URL is expected |
| Renderer ↔ main (desktop) | Compromised renderer | `contextIsolation`, `sandbox`, no `nodeIntegration`, zod-validated IPC, CSP, no remote content in privileged windows; Monaco loaded locally |
| Client ↔ agent | Network attackers, rogue clients | TLS (LAN/server), pinned cert (pairing), per-device tokens, **typed service API only (no raw argv/shell)**, repository-root sandbox, rate limits, scripts/external tools off by default |
| Plugins | Third-party code | Process isolation, capability-scoped context, scoped secret storage, permission prompt on install |
| Network responses | Forge/CI APIs, avatars | Typed parsing, size caps, timeouts; avatars rendered as images only |
| Crash reports / logs | Leakage | Never log credentials, tokens, remote URLs with userinfo, or file contents; scrub before the crash sink; telemetry opt-in, off by default |

### 10.2 Secrets

| Secret | Where | Lifetime |
|---|---|---|
| Git HTTPS credentials | System credential helper (preferred) or `SecureStore` | Until removed |
| SSH passphrases | ssh-agent / Keychain; askpass answer only in memory | Per prompt |
| Forge / CI tokens | `SecureStore`, scoped per host | Until removed |
| Agent device tokens | `SecureStore` on both ends | Until revoked |
| Askpass socket token | Memory + env of one git process | One operation |

---

## 11. Cross-cutting

- **Performance budgets (Proposed, verified in spikes):**
  - first graph rows < 300 ms on a 100k-commit repo (desktop)
  - 60 fps grid scroll
  - status refresh < 150 ms on a 10k-file worktree
  - memory grows linearly with loaded revisions (compact records)
  - large diffs (> 5 MB) open collapsed or in raw mode
- **Cancellation:** every read API takes `AbortSignal`. `RevisionService`, blame, and diff use "latest request wins" (the counterpart of `CancellationTokenSequence`). Killing a git process kills its process tree.
- **Threading:** desktop main stays light. Heavy parsing moves to a `utilityProcess` if profiling demands it. The renderer lays out the graph in a Web Worker. Mobile's isogit runs on the JS thread in v1, with a worklet or native module as a future option.
- **i18n:** `@gitext/i18n` (i18next, ICU plurals converted from SmartFormat). An extraction check in CI replaces `update-loc.cmd`. RTL-ready layouts.
- **Theming:** `@gitext/tokens` → CSS variables (DOM) / theme object (RN); `system` follows `nativeTheme` / `prefers-color-scheme` / `Appearance`; user CSS themes (desktop, web).
- **Keyboard:** core keymaps use `Mod` (Cmd on macOS, Ctrl elsewhere); menu accelerators come from the same data.
- **Accessibility:** grid and tree expose rows as ARIA grid/tree; full keyboard navigation (parent/child/branch jumps as in the original); focus-visible; screen-reader announcements for operation results.
- **Observability:** log facade (dev console, rotating file on desktop/agent, crash breadcrumbs); a Git Command Log view (the counterpart of `FormGitCommandLog`) shows each command's argv, duration, and exit code, with secrets redacted.

---

## 12. Repository layout, build & delivery

```
gitextension/
├── docs/                     architect.md · convention.md · roadmap.md · researchs/ · adr/
├── apps/
│   ├── desktop/              Electron (electron-vite): src/main · src/preload · src/renderer · build/ (NSIS, MSIX, DMG)
│   ├── web/                  Vite React SPA/PWA
│   ├── mobile/               React Native (ios/, android/)
│   └── server/               GitExt Agent (Node CLI: gitext serve)
├── packages/
│   ├── core/                 @gitext/core (§4.2) + fixtures/
│   ├── protocol/             @gitext/protocol
│   ├── react/                @gitext/react
│   ├── ui-dom/               @gitext/ui-dom
│   ├── tokens/               @gitext/tokens
│   ├── i18n/                 @gitext/i18n (+ scripts/import-xlf)
│   └── plugin-api/           @gitext/plugin-api
├── plugins/                  built-in plugins (thin wrappers over core features)
├── tools/                    import-xlf, import-themes, gen-settings-schema (from AppSettings.cs), fixture exporters
└── package.json / pnpm-workspace.yaml / tsconfig.base.json / turbo.json
```

- **Workspace:** pnpm + Turborepo; ESM everywhere; TypeScript `strict`; relative `.js` imports in packages.
- **CI (Proposed order):**
  1. install → boundary check (dependency-cruiser: layers, "no `child_process`/`fs`/`electron` in core", "no DOM in core") → typecheck → lint
  2. `core` unit + fixture tests on **Node**, then on **Hermes** (compat run) and in a **browser** (Vitest browser mode)
  3. `core` **integration tests against real git** (temp repos) on `ubuntu`, `macos`, `windows` runners, running the `GitRepository` contract suite on the cli engine and, per capabilities, on isogit
  4. adapter contract suites per app
  5. `@gitext/ui-dom` component tests
  6. desktop E2E (Playwright-Electron) on macOS + Windows
  7. web E2E against a spawned agent
  8. mobile unit + Maestro smoke
  9. i18n check
  10. packaging (signed/notarized on release tags)
- **Delivery:**
  - desktop: electron-builder (NSIS/MSIX + DMG) with electron-updater
  - agent: npm package + single-file binaries
  - web: static hosting (PWA)
  - mobile: stores (TestFlight / Play internal first)

---

## 13. Functional migration map (original → core → platforms)

Legend: ✅ full · ◐ reduced · 🅰 via agent · — not applicable

| Original area | Core module / service | Desktop | Web | Mobile |
|---|---|---|---|---|
| Git execution (`Executable`, `GitModule`, `CommandCache`) | `git/module`, `engines/cli` | ✅ | 🅰 / ◐ | 🅰 / ◐ |
| Structured commands (`Commands*`) | `git/commands` | ✅ | 🅰 | 🅰 / ◐ |
| Parsers (log, status, tree, refs, blame, patches) | `git/parsers`, `features/patches` | ✅ | ✅ (parsing runs where engine runs) | ✅ |
| Browse window, dashboard, recent/favorites | `WorkspaceService`, `features/repo-history`, `ui-dom` | ✅ | ✅ | ✅ (native) |
| Revision grid + graph + columns + filters | `RevisionService`, `features/graph`, `features/revision-filter` | ✅ | ✅ | ✅ (Skia) |
| Hybrid commit search (exact id/ref + keyword + semantic; GitExt addition, no original counterpart; ADR 0019) | `SearchService`, `features/search`, `EmbeddingProvider` | ✅ (Smart toggle in the toolbar filter field, Cmd/Ctrl+K) | 🅰 | 🅰 |
| Left panel (branches/remotes/tags/stashes/submodules/worktrees) | `RefsService` | ✅ | ✅ | ✅ (submodules/worktrees 🅰) |
| Commit info (refs, contained-in, describe, links, GPG, avatar) | `RefsService`, `ExternalLinksService`, `GpgService`, `AvatarService` | ✅ | ✅ | ✅ (GPG 🅰) |
| Diff viewer (modes, whitespace, context, word diff, ANSI, difftastic, range-diff, grep) | `features/diff`, `HistoryToolsService` | ✅ | ✅ / ◐ | ◐ |
| Commit dialog (line staging, templates, amend, sign-off, GPG, no-verify, commit & push) | `CommitService`, `StagingService`, `features/commit-message` | ✅ | 🅰 / ◐ | ✅ (GPG 🅰) |
| Branch create/rename/delete, remote delete, tags | `BranchService`, `TagService` | ✅ | ✅ | ✅ |
| Checkout (branch/revision, local-changes action) | `CheckoutService` | ✅ | ✅ | ✅ |
| Merge / rebase / interactive rebase / cherry-pick / revert | `MergeService`, `RebaseService`, … | ✅ | 🅰 | merge ◐, rest 🅰 |
| Conflict resolution (mergetool, ours/theirs) | `ConflictService` | ✅ | 🅰 (built-in 3-way view) | ◐ ours/theirs |
| Reset / clean | `ResetService`, `CleanService` | ✅ | 🅰 / ◐ | ◐ |
| Stash (partial, keep-index, untracked) | `StashService` | ✅ | 🅰 / ◐ | ◐ |
| Pull / fetch / push / clone / remotes | `RemoteService`, `CredentialService` | ✅ | 🅰 / ◐ HTTPS | ✅ HTTPS / 🅰 SSH |
| Submodules / worktrees / sparse checkout | `SubmoduleService`, `WorktreeService`, `SparseService` | ✅ | 🅰 | 🅰 |
| Bisect / reflog / file history / blame / compare | `HistoryToolsService` | ✅ | 🅰 / ◐ | ◐ (blame, file history) / 🅰 |
| Format / apply / view patch, archive | `PatchService`, `ArchiveService` | ✅ | 🅰 | 🅰 |
| Maintenance (gc, recover lost objects, index.lock, config/ignore/attributes/mailmap editors) | `MaintenanceService` | ✅ | 🅰 | 🅰 (editors ◐) |
| Settings dialog (all pages) + checklist | `SettingsService`, `features/checklist` | ✅ | ✅ (agent's) | ◐ (relevant subset) |
| Scripts engine | `ScriptsService` | ✅ | 🅰 (if enabled) | — |
| Hotkeys | `HotkeyService` | ✅ | ✅ | — (gestures) |
| Themes (light+/dark/dark+/user CSS, colorblind) | `ThemeService`, `@gitext/tokens` | ✅ | ✅ | ✅ (built-in) |
| Translations (~30) | `@gitext/i18n` | ✅ | ✅ | ✅ |
| Avatars, revision links | `AvatarService`, `ExternalLinksService` | ✅ | ✅ | ✅ |
| Repo hosting (GitHub fork/PRs) | `ForgeService` | ✅ | ✅ | ✅ |
| Build-server status (6 CI systems) | `BuildStatusService` | ✅ | ✅ | ✅ |
| Plugins (analysis: large files, unused branches, local branches, stats, release notes, proxy) | `features/analysis`, `PluginHost` | ✅ | ✅ / 🅰 | ◐ |
| External diff/merge tools, gitk, git gui, file manager | `ToolsService` | ✅ | — | — |
| Embedded console (ConEmu/Mintty) | `ConsoleService` (node-pty + xterm.js) | ✅ | 🅰 | — |
| Git command log / output history | `OperationService` log | ✅ | ✅ | ✅ |
| CLI verbs | `features/cli-verbs` | ✅ | deep links | deep links |
| Explorer shell extension | — (installer verbs) | ✅ Win / Finder Quick Action macOS | — | — |
| Taskbar progress, jump list | — (desktop shell) | ✅ (Dock equivalents on macOS) | — | — |
| SSH askpass helper, PuTTY | `CredentialService` + helper | ✅ (PuTTY Win only) | 🅰 | 🅰 |
| Spell checker (NetSpell) | platform (Chromium spellcheck / OS) | ✅ | ✅ | ✅ (OS) |
| Update check, changelog, about, donate | `AppService` | ✅ (electron-updater) | ✅ | store updates |
| Bug reporter, telemetry | `log` + crash sink, opt-in | ✅ | ✅ | ✅ |
| Visual Studio integration | out of scope (external repo) | — | — | — |

---

## 14. Architecture decisions

### 14.1 Decided (to be written as ADRs in Phase 0)

| ADR | Decision |
|---|---|
| 0001 | Monorepo with `apps/{desktop,web,mobile,server}` and `packages/*`; pnpm + Turborepo |
| 0002 | **All non-UI functionality lives in `@gitext/core`**, internally layered (`domain → git → engines/features → services → stores`); split `services`/`stores` into `@gitext/app` only if size demands it |
| 0003 | Apps consume services through one typed **service protocol** (`@gitext/protocol`). The desktop renderer (IPC) and web (WebSocket) use the same client proxy; the renderer never touches Node or git |
| 0004 | Platform and engine differences are **data** (`EngineCapabilities`, launcher `supports`), not branches in shared code |
| 0005 | Interfaces + contract test suites for every adapter and both engines |
| 0006 | Shared DOM UI (`@gitext/ui-dom`) for desktop and web; mobile has native UI |
| 0007 | The agent exposes typed service calls only; **never raw git argv or shell** |
| 0008 | System git (≥ 2.43) is the reference engine; parse only `-z`/porcelain/fixed formats; argv only via `ArgumentBuilder` |
| 0009 | Graph lane layout is computed on the client from compact revision records |
| 0010 | Zustand vanilla stores (metadata only) + React Query (views) |
| 0011 | Monaco for diff/editor/blame on DOM platforms; xterm.js + node-pty for the console |
| 0012 | Credentials: system helpers first, askpass bridge second, `SecureStore` for app tokens; PuTTY optional on Windows only |
| 0013 | Settings keep the original key names; import `GitExtensions.settings`, themes, scripts, hotkeys, recent repos |

### 14.2 Pending

| Topic | Decided by |
|---|---|
| Mobile local engine: isomorphic-git vs native libgit2 Turbo Module | Spike S2 (capability + performance on a 50k-commit repo) |
| Mobile toolchain: bare RN CLI vs Expo prebuild | ADR 0014 (team precedent: markdown_viewer = no Expo; voxclone = Expo modules) |
| Web browser mode worth shipping in v1? CORS proxy hosting | Product + spike S3 |
| Agent auth for `--server` mode (token vs OIDC) | Security review |
| Graph rendering: canvas-only vs canvas + DOM labels | Spike S1 (100k commits, 60 fps) |
| Diff editor: Monaco vs CodeMirror 6 (bundle size on web) | Spike S1 |
| Heavy parsing in a `utilityProcess` on desktop | Profiling in Phase 2 |
| License: GPL-3.0 derivative vs clean-room | Owner decision (before Phase 1) |
| Linux as an official desktop target | Roadmap gate |

### 14.3 Spikes (Phase 0)

| Spike | Question | Exit criterion |
|---|---|---|
| S1 | Grid + graph + Monaco performance in Electron | 100k-commit repo: first rows < 300 ms, 60 fps scroll, diff of a 1 MB file < 200 ms |
| S2 | isomorphic-git on Hermes: clone/log/status/commit/push over HTTPS; stash/merge coverage | Working flow on mid-range Android; documented capability table |
| S3 | Agent protocol: streaming log over WebSocket, askpass round trip, pairing | Web client browses and pushes through a local agent |
| S4 | Askpass bridge on macOS + Windows (HTTPS + SSH passphrase) | Push to a protected remote with prompts rendered in the UI |

---

## 15. Risks

| Risk | Impact | Likelihood | Mitigation |
|---|---|---|---|
| Core grows platform assumptions (Node APIs) while desktop is built first | Web/mobile can't reuse core | High | `lib: ES2022`, no Node/DOM types, CI runs core tests on Hermes + browser from day one |
| isomorphic-git too slow or too limited on mobile | Poor local mobile experience | Medium | Agent mode is the full path; libgit2 ADR; capability data keeps the UI honest |
| Revision graph performance on huge repos | Unusable history | Medium | Streaming, client-side incremental layout, canvas, spike S1 |
| Line-staging patch bugs corrupt the index | Data loss | Medium | Port the original patch logic + tests; `git apply --check` before apply; integration tests on real repos |
| Agent exposes a remote-code-execution surface | Security incident | Medium | Typed API only, root sandbox, TLS + pinned pairing, scripts/tools off by default, security review |
| Encoding edge cases (non-UTF-8 commits, file encodings) | Garbled text | Medium | Raw bytes end to end, `TextCodec`, fixtures from the original tests |
| Scope (~200k LOC original) | Delays | High | Phased roadmap; services mirror L3 flows; port tests first; MVP cut (browse, commit, branch, stash, pull, push, clone) |
| Windows/macOS behavioral differences (paths, CRLF, case-insensitive FS, credential helpers) | Platform bugs | Medium | Integration CI on all three OSes; path utilities in core with tests |
| Loss of .NET plugin ecosystem | User friction | Certain | Rewrite built-ins, publish the SDK early, migration notes |
| React version coupling between `ui-dom`, `react`, and RN | Upgrade friction | Medium | Keep `@gitext/react` thin; pin React per app |

---

## 16. Roadmap summary (details in `roadmap.md`)

| Phase | Deliverable | Platforms |
|---|---|---|
| 0 | Monorepo, boundaries, ADRs, spikes S1–S4, fixtures exported from the original | — |
| 1 | `@gitext/core`: domain, args, commands, parsers, `GitModule`, cli engine, settings schema + importer, contract suites | all (tests on Node/Hermes/browser) |
| 2 | Desktop MVP: browse (grid, left panel, commit info, diff), status monitor | desktop |
| 3 | Commit + local operations (staging lines, branches, checkout, stash, reset, tags, cherry-pick, revert, clean) | desktop |
| 4 | Remote operations + askpass bridge (fetch/pull/push/clone/remotes) | desktop |
| 5 | Advanced (merge, rebase, conflicts, bisect, reflog, file history, blame, patches, submodules, worktrees, sparse, maintenance) | desktop |
| 6 | Settings, scripts, hotkeys, themes, i18n import, plugins + forge/CI, console, OS integration, installers | desktop (**parity release**) |
| 7 | Agent (`apps/server`) + web agent mode on `@gitext/ui-dom` | web, agent |
| 8 | Mobile: isogit local repos + agent pairing, native screens | mobile |
| 9 | Web browser mode (isogit + OPFS), extra forges | web |

---

## 17. Glossary

| Term | Meaning |
|---|---|
| Original app | Git Extensions (WinForms/.NET) at `docs/researchs/gitextension_origin_windows/`, HEAD `a4d51838f5` |
| Engine | An implementation of `GitRepository`: **cli** (system git through a `GitRunner`) or **isogit** (in-process JS) |
| GitRunner | Adapter that executes a git argv and streams bytes back (desktop main, agent) |
| Agent | `apps/server`, a headless process running core + the cli engine, serving the service protocol to web/mobile |
| Service protocol | `@gitext/protocol`, the typed RPC shared by desktop IPC and agent WebSocket |
| Capability table | Data describing what an engine or platform supports; the UI hides or disables features from it |
| Operation | A mutating/remote git command run by `OperationService`, with streamed output, progress, cancel, and repo-changed notification |
| Repository session | One opened repo (or submodule) = one `GitModule` instance (Contract rule) |
| Artificial revisions | The WorkTree and Index rows shown above real commits |
| Contract | A format or behaviour fixed by the original app that GitExt must read, write, or reproduce identically |
| Contract suite | Shared tests every adapter or engine must pass |

---

## Appendix A: `GitRepository` members to port (from `IGitModule`)

Refs & revisions: `getRefs`, `parseRefs`, `revParse`, `tryResolvePartialCommitId`, `getRevision`, `getParents`, `getParentRevisions`, `getMergeBase`, `getCommitCount`, `getDescribe`, `getAllBranchesWhichContainGivenCommit`, `getAllTagsWhichContainGivenCommit`, `getMergedBranches`, `getMergedRemoteBranches`, `getSelectedBranch`, `getCurrentCheckout`, `isDetachedHead`, `getTagMessage`, `existsMergeCommit`, `isMerge`.

Status & staging: `getAllChangedFiles(+WithSubmodulesStatus)`, `getIndexFilesWithSubmodulesStatus`, `getWorkTreeFiles`, `getIgnoredFiles`, `stageFile(s)`, `unstageFile(s)`, `batchUnstageFiles`, `addInteractive`, `resetInteractive`, `assumeUnchangedFiles`, `skipWorktreeFiles`, `stopTrackingFile`, `checkoutFiles`, `resetChanges`, `resetAllChanges`, `reset`, `isDirtyDir`, `getStatusText`, `gitStatus`.

Diff & content: `getDiffFiles(+WithSubmodulesStatus, +WithUntracked)`, `getStashDiffFiles`, `getCombinedDiffFileList`, `getCombinedDiffContent`, `getRangeDiff`, `getCurrentChanges`, `getFileText`, `getFileContents`, `getFileStream`, `getFileBlobHash`, `saveBlobAs`, `showObject`, `getTree`, `getTreeFiles`, `getFullTree`, `blame`, `getGrepFile`, `getGrepFilesStatus`.

State: `inTheMiddleOfAction/Bisect/ConflictedMerge/Merge/Patch/Rebase`, `getRebaseDir`, `getConflicts`, `getConflict`, `handleConflictSelectSide`, `handleConflictsSaveSide`, `runMergeTool`, `isRunningGitProcess`, `unlockIndex`, `isValidGitWorkingDir`, `isBareRepository`, `resolveGitInternalPath`.

Remotes: `getRemoteNames`, `getRemotes`, `getRemoteBranch(es)`, `getRemoteServerRefs`, `getCurrentRemote`, `addRemote`, `removeRemote`, `renameRemote`, `getLocalTrackingBranchName`, `fetchCmd`, `pullCmd`, `getRemoteColors`, `resetRemoteColors`, `getPuttyKeyFileForRemote` (Windows option).

Config: `getSetting(s)`, `getEffectiveSetting(s)`, `getLocalSettings`, `setSetting`, `unsetSetting`, `removeConfigSection`, `invalidateGitSettings`, `getCustomDiffMergeTools`.

Submodules & worktrees: `hasSubmodules`, `isSubmodule`, `getSubmodule*`, `getSubmodulesInfo`, `getSubmodulesLocalPaths`, `getSubmoduleFullPath`, `getSubmoduleCurrentStatus`, `getSubmodulesConfigFile`, `getTopModule`, `getCurrentSubmoduleLocalPath`, `getWorktrees`.

Other: `applyPatch`, `formatPatch`, `deleteTag`, `editNotes`, `getPreviousCommitMessages`, `reEncodeCommitMessage`, `reEncodeStringFromLossless`, `checkBranchFormat`, `formatBranchName`, `getPathForGitExecution`, `openWithDifftool(DirDiff)`, `openFilesWithDifftool`, `getSingleDifftool`, `runGitK`, `runGui` (the last five route through `ToolsService` / `ProcessLauncher`).

## Appendix B: command catalog (`git/commands`)

`abort`, `abortMerge`, `abortRebase`, `addSubmodule`, `applyDiffPatch`, `applyMailboxPatch`, `branch`, `checkout`, `checkoutBranch`, `cherryPick`, `clean`, `cleanSubmodules`, `clone`, `commit`, `continueBisect`, `continueMerge`, `continueRebase`, `createOrphan`, `createTag`, `deleteBranch`, `deleteRemoteBranches`, `editTodoRebase`, `fetch`, `getAllChangedFiles`, `getCurrentChanges`, `getRefs`, `mergeBranch`, `mergedBranches`, `pull`, `push`, `pushAll`, `pushMultiple`, `pushTag`, `rebase`, `remove`, `removeConfigSection`, `renameBranch`, `reset`, `resolved`, `revert`, `setGitSetting`, `skip`, `skipRebase`, `startBisect`, `stashSave`, `stashApply`, `stashPop`, `stashDrop`, `stopBisect`, `submoduleSync`, `submoduleUpdate`, `updateRef`, plus worktree, sparse-checkout, archive, gc, fsck, notes, and format-patch commands used by the dialogs. Each carries `accessesRemote` and `changesRepoState` (Contract semantics).

## Appendix C: CLI verbs (Contract)

`about`, `add`/`addfiles`, `apply`/`applypatch [file]`, `blame <file>`, `blamehistory`, `branch`, `browse [path] [--pathFilter=] [-filter] [-commit=]`, `checkout`/`checkoutbranch`, `checkoutrevision`, `cherry`, `cleanup`, `clone [path]`, `commit [--quiet]`, `difftool <file>`, `filehistory <file> [rev]`, `fileeditor <file>`, `formatpatch`, `gitignore`, `init [path]`, `merge [--branch]`, `mergeconflicts`/`mergetool [--quiet]`, `openrepo [path]`, `pull [--rebase|--merge|--fetch] [--quiet] [--remotebranch]`, `push [--quiet]`, `rebase [--branch]`, `remotes`, `revert`/`reset`, `searchfile`, `settings`, `stash`, `synchronize`, `tag`, `viewdiff`, `viewpatch [file]`, `uninstall`.

Desktop maps them from `process.argv` / `second-instance`. Web and mobile map the same verbs to deep links (`gitext://browse?path=…`, `/repo/:id/commit`).

## Appendix D: script tokens & events (Contract)

- **Events:** `BeforeCommit`, `AfterCommit`, `BeforePull`, `AfterPull`, `BeforePush`, `AfterPush`, `BeforeCheckout`, `AfterCheckout`, `BeforeMerge`, `AfterMerge`, `BeforeFetch`, `AfterFetch`, `ShowInUserMenuBar`. `Before*` scripts can cancel.
- **Selected revision:** `{sHash}`, `{sHashes}`, `{sTag}`, `{sBranch}`, `{sLocalBranch}`, `{sRemoteBranch}`, `{sRemoteBranchName}`, `{sRemote}`, `{sRemoteUrl}`, `{sRemotePathFromUrl}`, `{sSubject}`, `{sMessage}`, `{sAuthor}`, `{sCommitter}`, `{sAuthorDate}`, `{sCommitDate}`.
- **Current checkout:** `{cHash}`, `{cTag}`, `{cBranch}`, `{cLocalBranch}`, `{cRemoteBranch}`, `{cRemoteBranchName}`, `{cDefaultRemote}`, `{cDefaultRemoteUrl}`, `{cDefaultRemotePathFromUrl}`, `{cSubject}`, `{cMessage}`, `{cAuthor}`, `{cCommitter}`, `{cAuthorDate}`, `{cCommitDate}`.
- **Other:** `{WorkingDir}`, `{RepoName}`, `{UserInput:label=default}`, `{UserFiles}`, `{plugin.name}`.
