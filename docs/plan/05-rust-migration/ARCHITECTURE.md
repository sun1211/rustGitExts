# Architecture: GitExt (native Rust desktop)

This file describes how the Rust rebuild of GitExt is built and why. It uses the **same method as the ShareX Rust
rebuild** (`shareX_Rust/docs/architect.md`):

- one process;
- a pure Rust core (contracts, libraries, kernel, features) that runs without any UI;
- feature modules that own their state and commands;
- OS access only through platform traits, each with a fake;
- an `egui` UI that draws from state and sends intents;
- unit, integration and E2E tests, with E2E driving the real binary through a control channel.

Where GitExt needs something ShareX does not, §18 records it. The step-by-step work is in
[`stages/README.md`](stages/README.md), and the rules every agent follows are in [`RULES.md`](RULES.md).

| Name | What | Where |
|---|---|---|
| **`$SRC`** | The Electron/TypeScript app being ported, release v1.2.0. Read-only. Its tests hold the expected values | branch `main` @ `89f2a32` (`git show 89f2a32:<path>`; this branch also keeps `apps/desktop` and `packages/` frozen) |
| **`$ORIG`** | Original Git Extensions (C#/WinForms), read-only, cite by `Type.Member` | `docs/researchs/gitextension_origin_windows/` @ `a4d51838f5` |
| Target | One binary `gitext` built from a Cargo workspace on branch `migrate_rust` | macOS (arm64, x64), Windows 10+, Linux (X11; Wayland best-effort) |
| Not ported | `apps/vscode` and the TS packages it imports stay on `main` | — |

**Markers:**

- **Contract** = fixed by `$SRC`: data files, setting keys, command ids, the git log format, test ids, CLI verbs. Change
  one only with the owner's OK.
- **Proposed** = the intended design. A P0 spike confirms it.

---

## 1. Goals and quality attributes

| Priority | Attribute | Meaning for GitExt | Achieved by |
|---|---|---|---|
| 1 | **Never lose user work** | No git action loses changes, commits or stashes without the user agreeing | Safety policies in core features (§12): force-with-lease, auto-stash + pop, confirmations, `apply --check`, atomic writes |
| 2 | **Correctness** | Same argv, same parsed results, same order of git calls as `$SRC` | Argv and parser tests with `$SRC` expected values; operation pipeline (§9.4) |
| 3 | **Privacy** | No credentials, remote URLs with userinfo, file contents or commit messages in logs | Redacting log layer (`libs/redact`), `SecureStore` |
| 4 | **Functional parity** | Everything `$SRC` v1.2 does: 96 app commands, 64 dialogs, 14 settings pages, browse window, dashboard, utility windows, macOS native skin | Migration map (Appendix B); every `$SRC` test ported (§17) |
| 5 | **Responsiveness** | UI never waits on git; first grid rows < 300 ms on a 100k-commit repo; status refresh < 150 ms on 10k files | Git runs in jobs; paged history; latest request wins (§10) |
| 6 | **Low resource use** | ≈ 0 % idle CPU, no memory growth over hours, no Chromium/Node; measured gates for memory, idle CPU, start-up and bundle size (`resource/PLAN.md` §1.2) | One process; repaint only on change; bounded caches; measured on the real release app (RES track) |
| 7 | **Compatibility** | v2 reads v1.2's `settings.json`, `repositories.json`, `scripts.json`, `hotkeys.json`, `window-state.json` in place | Contract codecs that keep unknown keys (§13) |
| 8 | **Testability** | Every behaviour testable without a window; the real app testable end to end | Kernel test harness, fake platform, control channel (§17) |
| 9 | **Portability** | Same behaviour on 3 OSes | OS access only in `crates/platform`; per-OS differences as data |

## 2. Architectural principles

| # | Principle | Consequence for GitExt |
|---|---|---|
| P1 | **Everything is a command** | Each of the 96 `$SRC` `APP_COMMAND_IDS` (`repo.open`, `branch.create`, …), every toolbar button, context-menu item, hotkey, CLI verb and test step runs a command id |
| P2 | **One write path** | Only commands change state. Watcher events, timer ticks, job results, askpass requests and second-instance arguments arrive through the inbox as commands |
| P3 | **Git only through core** | Every git call is a `GitCommand { argv, accesses_remote, changes_repo_state, kind }` built by `libs/git-commands` and run by the `GitRunner` trait. Argv only; never a shell |
| P4 | **Features are independent** | `commit` does not call `revisions`. It emits `RepoChanged{reasons}`, and `revisions` reloads |
| P5 | **No blocking on the UI thread** | Git, disk, network and search run as jobs. The UI draws the last committed state |
| P6 | **Draw from state, never change state while drawing** | Every viewport draws from one read view and pushes intents |
| P7 | **Core has no UI dependency** | Contracts, libraries, kernel and features run headless (tests, CLI verbs) |
| P8 | **Input is hostile** | Git output, settings files, `GitExtensions.settings`, HTTP responses and control messages are parsed as bytes, validated and size-limited |
| P9 | **Parity first** | Build what `$SRC` does. A difference needs an approved row in `stages/README.md` §6 |

## 3. System context

```
                    ┌──────────────────────────────────────┐
 User ─────────────►│               gitext                 │◄── OS: windows, menus (macOS menu bar), keychain,
 (mouse, keyboard)  │     one process, one binary          │    file watching, dock / Finder Quick Action,
                    │                                      │    file associations, system colours
 Second launch /   ►│  (args forwarded to running app)     │
 CLI verb / Finder  │                                      │───► system git ≥ 2.43 (child process, argv only)
                    │  `gitext askpass <token>` mode ──────┼───► git calls the same binary as GIT_ASKPASS
 Test runner ──────►│  control channel (e2e builds only)   │───► difftool, mergetool, editor, terminal, file manager
 (localhost TCP)    └──────────────────────────────────────┘───► avatars (Gravatar/GitHub), update feed (GitHub Releases)
```

There is no GitExt backend and no telemetry.

## 4. Building blocks

```
┌──────────────────────────────── ENTRY POINT (L5) ─────────────────────────────────────────────────┐
│ apps/gitext (binary `gitext`): composition root · CLI verbs · askpass mode · single instance         │
└──────┬─────────────────────────────────────────────────────────────────────────┬────────────────────┘
       │ intents                                                                  │ control (e2e builds)
┌──────▼──────────────────────────────────────┐                     ┌────────────▼───────────┐
│ UI LAYER (L4)  shell · ui-kit · feature UIs  │                     │ crates/control         │
│ (egui viewports: browse windows, utility     │                     └────────────┬───────────┘
│  windows; modals and sheets)                 │                                  │
└──────┬───────────────────────────────────────┘                                  │
       │ intents / read view                                                      │
┌──────▼──────────────────────────────────────────────────────────────────────────▼─────────────────┐
│ KERNEL (L2) dispatcher · registry · store · jobs · inbox · scheduler · event bus · effects ·      │
│             policy · contributions · i18n                                                         │
└──────┬─────────────────────────────────────┬─────────────────────────┬───────────────────────────┘
       │ install / run commands              │ effects                 │ jobs
┌──────▼───────────────────────────────┐ ┌───▼───────────────────┐ ┌───▼─────────────────────────┐
│ FEATURES (L3; UI part L4)            │ │ PLATFORM (L1)         │ │ worker threads              │
│ core: settings, hotkeys, scripts,    │ │ traits + native impls │ │ Io pool (git, disk, http)   │
│  recent, command-log, appearance     │ │ per OS + fakes        │ │ Cpu pool (graph, search)    │
│ domain: workspace, browse, revisions,│ └───────────────────────┘ └─────────────────────────────┘
│  refs, status, files, operations,    │
│  commit, branches, stash, history-   │
│  ops, reset-clean, remote, repo-     │
│  tools, search, external, updates,   │
│  integration                         │
└──────┬───────────────────────────────┘
       │ pure calls
┌──────▼─────────────────────────────────────────────────────────┐  CONTRACTS (L0): ids, Origin, CancelToken,
│ LIBRARIES (L1): git-model, git-commands, git-parsers,          │  AppCommand ids (96), events, shared slice
│ git-engine, graph, revision-filter, diff-model, settings-model,│  types, GitRunner trait, contribution types
│ hotkeys-model, scripts-model, search, menu-model, repo-model,  │
│ links, desktop-model, redact                                   │
└────────────────────────────────────────────────────────────────┘
```

| Block | Responsibility | Must never |
|---|---|---|
| **apps/gitext** | Composition root: logging, data folder, single instance, platform, kernel, features, shell, control channel (e2e build), first frame. Also `gitext askpass` mode and CLI verbs | contain behaviour |
| **Control channel** | Test-only: run commands, inspect state and UI, inject input, take screenshots, drive fakes | exist in release builds |
| **Shell** | Viewport registry (one per browse window + utility windows), frame loop, menu model → menu strip / native macOS menu, hotkey dispatch, modal stack, banners, toasts, progress | change state while drawing |
| **UI kit** | Widgets with test ids and AccessKit roles, tokens (from `@gitext/tokens`), icons, fonts, classic + native skins | know any feature |
| **Feature UI** | A feature's dialogs, panels, settings pages, menu and context-menu contributions | change state directly; run git or I/O |
| **Kernel** | Dispatcher, store, jobs, inbox, scheduler, event bus, effects, policy, contributions | contain git or feature logic |
| **Core features** | Shared behaviour with state: settings, hotkeys, scripts, recent repos, command log, appearance | reference domain features |
| **Domain features** | GitExt behaviour (one per `$SRC` service area) | reference other features |
| **Libraries** | Pure engines: git argv, parsers, graph layout, diff model, filters, search, settings schema, keymaps | depend on kernel, features, UI or platform |
| **Platform** | OS services behind traits, native implementations per OS, fakes that record calls | make product decisions |
| **Contracts** | Shared ids, events, shared slice types, command ids, the `GitRunner` trait | contain logic |

## 5. Dependency rules

### 5.1 Layers

| Level | Crates | May depend on |
|---|---|---|
| L0 | `crates/contracts` (`gx-contracts`) | `serde`, std |
| L1 | `libs/*` (`gx-<name>`), `crates/platform` (`gx-platform`) | L0; libs only the libs of their row in §5.3 |
| L2 | `crates/kernel` (`gx-kernel`) | L0, platform traits |
| L3 | `features/core/*`, `features/domain/*` (behaviour part) | L0, L1, L2 |
| L4 | `crates/ui-kit`, `crates/shell`, feature `ui` modules, `crates/control` | L0–L3, `egui`/`eframe` |
| L5 | `apps/gitext` | everything |
| test | `crates/test-support`, `crates/e2e-client` | anything (dev-dependency only) |

### 5.2 Rules (checked by `cargo xtask layers` in CI)

| Rule | Purpose |
|---|---|
| L0–L3 never depend on `egui`, `eframe`, `winit`, `wgpu`, `muda` | headless core |
| A feature never depends on another feature crate | independence |
| Libraries never depend on kernel, features, platform or UI | pure, unit-testable |
| `std::process`, `notify`, `keyring`, `windows`, `objc2`, `nix`, `#[cfg(target_os)]` and `unsafe` appear only in `crates/platform` and `apps/gitext` | one place for OS code |
| Feature `ui` modules never call the platform except `Dialogs` (pick folder / file) | UI draws and sends intents |

Features interact only through these channels:

- **Command by id**: `ctx.enqueue("revisions.reload", params)`.
- **Event**: `RepoChanged`, `SettingsChanged`, `RepoOpened`, `OperationFinished`.
- **Shared slice**: `OpenRepos`, `SettingsView`, `KeymapView`, `RepoStateView`, `RefsView`.
- **Library call**.

### 5.3 Library graph

| Library | Ports (`$SRC` `packages/core/src/…`) | May depend on |
|---|---|---|
| `git-model` | `domain/**` (models, primitives, rules, platform, app-command data, revision-preview) + `errors/` | — |
| `redact` | `log/redact.ts`, `log/index.ts` | — |
| `git-commands` | `git/args/*`, `git/commands/*` (120 builders), `git/formats.ts`, `git/version.ts` | `git-model` |
| `git-parsers` | `git/parsers/*` (16 parsers) | `git-model` |
| `git-engine` | `git/module.ts`, `execution.ts`, `log-stream.ts`, `read-slots.ts`, `engines/*` (`GitRepository`, `CliGitRepository`) — runs git only through the contracts `GitRunner` trait | `git-model`, `git-commands`, `git-parsers`, `redact` |
| `graph` | `features/graph/*`, pure parts of `services/commit-graph.ts` | `git-model` |
| `revision-filter` | `features/revision-filter/*` | `git-model` |
| `diff-model` | `features/diff/*`, `features/patches/*` | `git-model`, `git-parsers` |
| `settings-model` | `features/settings/*` (schema, registry of 14 pages, `GitExtensions.settings` import) | — |
| `hotkeys-model` | `features/hotkeys/*` (35 commands, 4 scopes, `DEFAULT_HOTKEYS`, `DEFAULT_HOTKEYS_MAC`) | `git-model` |
| `scripts-model` | `features/scripts/*` (tokens, execution plan) | `git-model` |
| `search` | `features/search/*` (BM25, hash embedding, fusion, query parser) | `git-model` |
| `menu-model` | `features/app-menu/*` + `renderer/menu-model.ts` | `git-model`, `hotkeys-model` |
| `repo-model` | `features/{repo-history,repo-changed,data,rebase-todo}`, `repo-id.ts`, `repository-target.ts` | `git-model` |
| `links` | `features/{external-links,avatars}` | `git-model` |
| `desktop-model` | `features/{cli-verbs,external-tools}`, `os-integration.ts`, `updates.ts`, `native-dialogs.ts`, `window-chrome.ts` | `git-model` |

## 6. State model

```
Store
├─ version                         increments on every commit
├─ app slices
│   ├─ settings: SettingsView (shared)          ├─ hotkeys: KeymapView (shared)
│   ├─ recent: RecentRepos (shared)             ├─ scripts: ScriptList
│   ├─ command-log: ring buffer (redacted)      ├─ appearance: theme, skin
│   └─ workspace: OpenRepos (shared: one RepoSession id per browse window), dashboard state
├─ repo sessions (one per open repository; the GitExt counterpart of ShareX "documents")
│   └─ RepoSession {repo_id}
│       ├─ revisions: pages, graph rows, filter, selection, locate target     (bounded: REVISION_PAGE_SIZE)
│       ├─ refs: RefsView (shared)       ├─ status: StatusView, RepoStateView (shared)
│       ├─ files: lower-pane caches by (commit, path)  ├─ search: query, results
│       └─ operations: running + finished operations of this repo
└─ active repo session id (focused window)
```

| Concept | Rule |
|---|---|
| Slice | Owned by one feature; only its commands write it |
| Repo session | Created by `workspace.open`, dropped by `workspace.close`. Every repo-scoped command targets one session |
| Shared slice | Type declared in contracts; anyone reads it, and only the owner writes it |
| View state | Scroll, hover, splitter ratios, column widths, typed text in an open dialog. It lives in the UI layer. Splitter ratios and window bounds are persisted by the shell, as `$SRC` does |
| Large data | Diffs, blobs and file contents are held as `Arc<[u8]>` in caches with a named size limit, and are never copied per frame |

## 7. Interfaces

### 7.1 Rust API skeleton (Proposed; P0-01 makes it compile, later steps may add methods)

```rust
// ── crates/contracts (L0) ─────────────────────────────────────────────────────────────────
#[derive(Clone, Default)] pub struct CancelToken(Arc<AtomicBool>);
pub enum Origin { Ui, Shortcut, Menu, Launch, Watch, Timer, Askpass, Control, Job, Event }
pub struct Message { pub key: String, pub args: Vec<(String, MessageArg)> }   // translated by the UI
/// The one way to run git. Implemented by gx-platform (StdGitRunner) and test fakes.
pub trait GitRunner: Send + Sync {
    fn run(&self, req: &GitRequest, cancel: &CancelToken) -> Result<GitOutput, GitRunError>;       // collected
    fn stream(&self, req: &GitRequest, cancel: &CancelToken, sink: &mut dyn FnMut(GitChunk)) -> Result<ExitStatus, GitRunError>;
}
pub struct GitRequest { pub argv: Vec<OsString>, pub cwd: PathBuf, pub env: Vec<(OsString, OsString)>, pub stdin: Option<Arc<[u8]>> }

// ── crates/kernel (L2), the same shape as ShareX ─────────────────────────────────────────
pub trait Feature: Send + Sync + 'static {
    fn id(&self) -> &'static str;                       // "commit"
    fn kind(&self) -> FeatureKind;                      // Core | Domain
    fn install(&self, ins: &mut Installer) -> Result<(), InstallError>;  // slices, commands, subscriptions, contributions
}
pub trait Command: Send + Sync + 'static {
    const ID: &'static str;                             // "commit.create"
    type Params: DeserializeOwned + Serialize;
    type Output: Serialize;
    fn metadata() -> CommandMeta;                       // label key, icon, menu place, destructive, changes_repo, origins
    fn enabled(_v: &ReadView, _p: &Self::Params) -> Result<(), Message> { Ok(()) }   // RepoState gating lives here
    fn run(ctx: &mut Ctx, p: Self::Params) -> Result<Self::Output, CommandError>;     // no I/O; requests jobs
}
pub struct JobSpec {
    pub pool: Pool,                                     // Io (git, disk, http) | Cpu (graph layout, search)
    pub key: Option<JobKey>,                            // same key cancels the previous job: latest wins
    pub name: &'static str,
    pub run: Box<dyn FnOnce(&JobEnv) -> CommandRequest + Send>,   // returns its completion command
}
pub struct JobEnv<'a> { pub platform: &'a Platform, pub git: &'a dyn GitRunner, pub cancel: &'a CancelToken, pub progress: &'a ProgressCell }
```

### 7.2 Command, dispatcher, jobs, events, effects

These follow ShareX §7.1–§7.8 without change:

- **Commands** are unique and namespaced. The 96 `$SRC` app command ids are kept as-is (Contract), because
  menus, hotkeys and test steps use them.
- **`run`** writes only its own slices, emits events, records effects, requests jobs and enqueues follow-ups. It
  never does I/O.
- **Jobs** run on the Io or Cpu pool. They return a completion command and report progress through an atomic cell.
  A completion that arrives after a newer request with the same key is discarded.
- **Events** are delivered only after a commit, in install order.
- **Effects** (write settings file, open path, launch tool, copy to clipboard) run after the commit.

### 7.3 Feature UI

| Operation | Contract |
|---|---|
| `viewports()` | the windows a feature can show (browse window from `browse`; command log from `command-log`; about/changelog from `updates`) |
| `dialogs()` | the modal dialogs it owns. Each is opened because a slice says so (`CommitState.dialog = Some(..)`) and closed by an intent |
| `panels()` | contributions to the browse window: left panel (`refs`), revision grid (`revisions`), lower-pane tabs (`files`), search panel (`search`) |
| `menu_items()`, `context_menu_items()`, `toolbar_items()` | metadata only; the shell builds menus from `libs/menu-model` |
| `settings_pages()` | pages hosted by the `settings` UI (14 `$SRC` pages: gitext, general, appearance, colors, links, scripts, hotkeys, shell, advanced, confirmations, browse, git, gitconfig, gitadvanced) |

Screen pattern (CLAUDE.md rule 4 in egui form):

```rust
pub fn commit_dialog_vm(view: &ReadView, form: &CommitForm) -> CommitDialogVm { … }   // every decision; unit-tested
pub fn render_commit_dialog(ui: &mut egui::Ui, vm: &CommitDialogVm, out: &mut Intents) { … }  // draws vm only
```

A `render_*` function only draws the view model. An `if`/`match` arm in it only calls another `render_*` function,
or pushes an intent on a click.

### 7.4 Platform traits (`crates/platform`; native per OS + fake)

| Trait | Operations | `$SRC` adapter |
|---|---|---|
| `GitRunner` impl `StdGitRunner` | spawn git with argv, `LC_ALL=C`, stream stdout/stderr bytes, kill the process tree on cancel (process group / Job Object) | `node/node-git-runner.ts` |
| `GitDiscovery` | find git and its version; per-OS search order (Windows: Program Files, registry, PATH) | `node/git-discovery.ts` |
| `AskpassServer` | per-operation token; `GIT_ASKPASS`/`SSH_ASKPASS` = `gitext` exe; local socket; prompts become `remote.credentialRequested` commands through the inbox | `node/askpass-bridge.ts`, `main/credential-bridge.ts` |
| `FileSystem` | read, atomic write (temp + rename), list, stat | `node/node-file-system.ts` |
| `RepoWatcher` | `notify` + debounce + the git-dir rules of `$SRC` (which `.git` paths mean which change reason), ignored folders; events → inbox | `node/{git-dir-watcher,native-file-watcher,polling-file-watcher,ignored-folders}.ts`, `main/repo-watcher.ts` |
| `RepoScanner` | find repositories under a folder, same depth and ignore rules | `node/repository-scanner.ts` |
| `KeyValueStore` | JSON file store, atomic, unknown keys kept | `node/node-key-value-store.ts` |
| `SecureStore` | OS keychain (`keyring`) | `main/electron-secure-store.ts` |
| `TextCodec` | commit and file encodings (`encoding_rs`) | `node/iconv-text-codec.ts` |
| `Launcher` | difftool, mergetool, editor, terminal, open path, reveal in folder, open URL | `node/node-process-launcher.ts`, `main/platform-service.ts` |
| `Dialogs` | pick folder, open file, save file (`rfd`); **UI layer only** | `main/service-map.ts` `pickDirectory`, `pickSaveFile`, `pickOpenFile` |
| `HttpClient` | GET with size cap + timeout (`ureq` + `rustls`): avatars, update feed | Node `fetch`, `main/updater.ts` |
| `SingleInstance` | lock; forward argv to the running app → inbox | `main/index.ts` `requestSingleInstanceLock` |
| `OsIntegration` | dock menu, badge, bounce; Finder Quick Action; file associations; jump list (Windows) | `main/os-integration.ts` |
| `NativeMenu` | macOS menu bar from the menu model (`muda`); clicks → inbox as command ids | `main/{native-menu,menu-controller}.ts` |
| `SystemColors` | macOS accent and system colours | `main/system-colors.ts` |
| `Clock` | now, monotonic; fake clock for status-monitor timings | `node/node-clock-and-log.ts` |
| `Paths` | data folder (§13), temp, executable | Electron `app.getPath` |

## 8. Communication rules

| From \ To | Dispatcher | Store write | Store read | Platform | Another feature |
|---|---|---|---|---|---|
| UI layer | intents | ✗ | read view | `Dialogs` only | ✗ |
| Command | enqueue | own slices | own + shared | via jobs/effects | ✗ (command id only) |
| Event handler | enqueue | ✗ | read view | ✗ | ✗ |
| Job | completion command | ✗ | ✗ (inputs copied at start) | through traits, `GitRunner` | ✗ |
| Platform event source (watcher, askpass, second instance, native menu) | inbox → command | ✗ | ✗ | — | ✗ |
| Control channel | dispatch | ✗ | inspect | fakes | ✗ |
| Library | ✗ | ✗ | ✗ | ✗ (`git-engine` only through `GitRunner`) | ✗ |

## 9. Runtime flows

### 9.1 Start-up

```
apps/gitext main
  1. logging (redacting layer)
  2. `gitext askpass <token>`? → answer the prompt over the socket, exit
  3. parse CLI verbs (libs/desktop-model cli-verbs); SingleInstance: forward to the running app → exit 0
  4. data folder (§13); GitDiscovery → no git ≥ 2.43 → error window as $SRC
  5. build platform (native; e2e build: fakes chosen by GITEXT_E2E_* variables)
  6. build kernel; install core features (settings, hotkeys, scripts, recent, command-log, appearance),
     then domain features
  7. settings/recent/scripts/hotkeys load their v1.2 files (unknown keys kept)
  8. shell: browse viewport with window-state.json bounds; dashboard or session restore (session parking)
  9. (e2e build + env) start the control channel
 10. enqueue launch intents (open path from CLI / Finder / open-file) with origin Launch
 11. first frame
```

### 9.2 Open a repository and show history (the critical path)

```
intent repo.open{path} ─► workspace.open: validate (repository-target rules) → new RepoSession → emit RepoOpened
RepoOpened ─► revisions.reload (job key "revisions/<repo>") ─► Io job: git-engine log stream (Contract format)
          ─► pages of REVISION_PAGE_SIZE → revisions.pageLoaded{req, rows} → graph rows (Cpu job, libs/graph)
          ─► refs.reload, status.reload (jobs, in parallel)
frame       grid draws visible rows only; first rows < 300 ms on 100k commits
```

### 9.3 Repo changed (watcher, focus, timer)

```
RepoWatcher event / window focus / Timer (30 s min, 5 min periodic, 60 s on WSL — Contract timings of $SRC)
  ─► inbox: status.repoTouched{reasons} ─► status job (porcelain v2) ─► emit RepoChanged{reasons}
RepoChanged ─► revisions / refs / files reload only what the reasons require (libs/repo-model repo-changed rules)
```

### 9.4 Operation pipeline (any command with `changes_repo_state` or `accesses_remote`)

```
operations.start{kind, argv-builder input}
  → policy: RepoState gating (merge/rebase in progress), confirmations from settings, safety policies (§12)
  → before-scripts (scripts feature) → Io job: GitRunner.stream → progress cell (libs/git-parsers progress)
  → askpass prompts → AwaitingUser{Credential} (dialog drawn because the slice says so) → remote.answerCredential
  → command-log entry (redacted argv) → after-scripts → emit OperationFinished + RepoChanged
```

This is the same order as `$SRC` `OperationService`. The integration tests in P3 check the order of git calls.

### 9.5 Frame loop and idle

The app wakes up on input, an inbox message, a due timer, a repaint request or a control request. It then runs the
commands, draws every visible viewport from one read view, and goes back to sleep. An idle app draws 0 frames and
uses about 0 % CPU.

## 10. Concurrency model

| Thread | Runs | Never |
|---|---|---|
| UI thread (winit loop) | frame loop, dispatcher, commands, event handlers, drawing, macOS menu callbacks | block on git, disk or network |
| Io pool (fixed threads) | git processes, file reads, HTTP, repo scan | touch the store |
| Cpu pool | graph layout, search ranking, large diff models | touch the store |
| Platform event threads | watcher, askpass socket, single-instance listener | touch the store; they post to the inbox |
| Control server thread (e2e) | accept and forward | touch the store or UI |

The rules are the same as ShareX:

- There is one writer, the dispatcher on the UI thread.
- Jobs get immutable inputs.
- Every result comes back as a command.
- Progress goes through atomic cells.
- L0–L3 use no async runtime.

## 11. Error model

The kinds are the same as ShareX: `Unknown`, `InvalidParams`, `Forbidden`, `NeedsConfirm`, `Disabled(reason)`,
`Failed(key, detail)` and `Internal`. Library errors map to `Failed` in one `describe_error` per feature:

- `GitError { exit_code, stderr_tail (redacted) }`, `NotARepoError`, `CancelledError`, `GitVersionError`
  (all from `$SRC` `errors/`);
- `ParseError`, `StorageError`, `HttpError`.

Cancellation is not an error. A failed git command shows its stderr in the process dialog, as `$SRC` does.

## 12. Policy, safety and security

| Area | Rule (decided in core; the UI can never bypass it) |
|---|---|
| Push that rewrites remote history | `--force-with-lease` by default; plain `--force` only after explicit confirmation |
| Checkout / pull / rebase with local changes | the chosen `LocalChangesAction`; auto-stash is always followed by pop, and conflicts are shown |
| Delete branch | refuse the current branch and branches checked out in a worktree; unmerged needs force + confirmation |
| Reset hard, clean, drop stash, discard | confirmation per the `Confirmations` settings; `clean` shows a dry-run preview first |
| Merge / rebase / cherry-pick / revert in progress | `RepoState` gates other commands (`enabled()`); abort is always offered |
| Hooks | run by default; `--no-verify` only by explicit choice |
| Line staging | `git apply --check` before `git apply --cached`; on failure nothing changes |
| Argv | only from `libs/git-commands`; `--` before paths; option-looking refs, remotes and URLs rejected (`git-model` rules) |
| Files | settings and data writes are atomic, and unknown keys are preserved |
| Secrets | only in `SecureStore` and in the memory of the job that uses them |
| Logs | command log and logs redact argv (`libs/redact`); no file contents, diffs, commit messages, emails or full repo paths |
| Control channel | e2e build only; localhost; per-run token |

## 13. Persistence and compatibility contracts

| Contract | v1.2 file (Electron `userData`) | Owner feature | Library | Fixtures |
|---|---|---|---|---|
| App settings | `settings.json` | `settings` | `settings-model` | `fixtures/data/v1.2/` |
| Recent / favourite repos, categories | `repositories.json` | `recent` | `repo-model` | same |
| Scripts | `scripts.json` | `scripts` | `scripts-model` | same |
| Hotkeys | `hotkeys.json` | `hotkeys` | `hotkeys-model` | same |
| Window bounds | `window-state.json` | shell | — | same |
| Remembered askpass answers | `credentials.json` (encrypted with Electron `safeStorage`) | `remote` | — | not readable by v2: asked again once, then stored in the OS keychain (approved difference candidate) |
| `GitExtensions.settings` import (`$ORIG`) | XML | `settings` | `settings-model` | `fixtures/data/orig/` |
| Git log format, notes marker | Contract (`docs/architect.md` §9) | — | `git-commands`, `git-parsers` | parser fixtures |
| App command ids (96), test ids (`data-testid`), CLI verbs | Contract | — | contracts, `desktop-model` | unit tests |

- **Data folder**: `dirs::config_dir()/GitExt`, the same as Electron `userData` for `productName: GitExt`. That is
  `~/Library/Application Support/GitExt`, `%APPDATA%\GitExt` or `~/.config/GitExt`.
- **App id**: stays `dev.gitext.desktop`.
- **Codec rule** (from ShareX): every Contract object is a `serde` struct with
  `#[serde(flatten)] extra: serde_json::Map`, so unknown keys survive. Round-trip tests run on real v1.2 files.

## 14. Shared features and contribution points

| Point | Mechanism owner | Features contribute | Result |
|---|---|---|---|
| Commands | kernel registry | commands + metadata | menu strip, native menu, toolbars, context menus, hotkeys, CLI verbs, control channel |
| Menus / toolbars / context menus | shell + `menu-model` | metadata (place, icon, group) | one menu model for classic strip and macOS native menu (ADR 0017 of `$SRC`) |
| Browse panels | `browse` feature | left panel, grid, lower-pane tabs, search panel | one browse layout with remembered splitters |
| Settings pages | `settings` UI | page + the keys it edits | the 14-page settings dialog |
| Strings | kernel i18n | keys from `@gitext/i18n` (same keys, English) | missing keys fail CI |
| Banners | shell | merge/rebase in progress, index.lock, update available | one banner area |

## 15. Observability

| Signal | Content |
|---|---|
| Command log window | every git process: redacted argv, duration, exit code, output (`$SRC` `main/command-log.ts`) |
| Dispatcher log | command id, origin, duration, outcome |
| Frame metrics (e2e `app.metrics`) | frames drawn, pending jobs, git processes started/running, sessions, watchers and their fallbacks, textures, grid rows, frame time p95 (threads and RSS are read from outside by `cargo xtask resource`, not by the app) |
| Perf marks | `GITEXT_PERF_LOG` (port of `$SRC` perf-probe): start-up phases, first rows, status refresh. Written by `apps/gitext/src/perf.rs`: a fixed name and the system time in milliseconds per line, no path or value |

Logging uses `tracing` with the redacting layer in front of every sink.

## 16. Performance architecture

| Concern | Answer |
|---|---|
| Huge history | log streamed in pages; graph rows computed per page on the Cpu pool; grid draws visible rows only |
| Large diffs | diff model built off-thread; text view virtualised with cached galleys; named size limit with "show anyway" as `$SRC` |
| Status | porcelain v2 `-z`; debounce watcher events; Contract timings |
| Idle | reactive repaint; no timers unless scheduled; hidden windows never draw |

**Budgets** (asserted in P10; the `$SRC` numbers are measured in P0-07):

| Metric | Rust target |
|---|---|
| First grid rows, 100k-commit repo | < 300 ms (117 ms on 2026-12-25) |
| Status refresh, 10k-file worktree | < 150 ms (212 ms: **missed**) |
| Open 5 MB diff | < 200 ms (41 ms) |
| Idle CPU | ≈ 0 %, 0 frames, ≤ 1 wake-up/s (gates T2a-T2e in `resource/PLAN.md` §1.2) |
| Idle memory | ≤ `$SRC` (NOT VERIFIED until P0-07) **and** the absolute gates T1a-T1e of `resource/PLAN.md` §1.2, measured on the release build |
| Start-up, bundle | gates T3a-T3g and T4a-T4d of `resource/PLAN.md` §1.2; every measured number is in `resource/STATUS.md` "Final measurement" |
| 2 h soak: memory, threads, open files, git processes | flat |

## 17. Test system

### 17.1 Levels

| Level | What it runs | Where | Gate |
|---|---|---|---|
| **Unit** | libraries, view-model functions, kernel mechanisms; no git, no disk | `#[cfg(test)]` / `libs/*/tests` | `cargo xtask ci` |
| **Integration: feature** | a **test kernel** with one feature + its core features, the fake platform and **real git** in a temp repo (`TempRepo` from a recipe). Runs commands and checks the store **and** the real repo (`git log`, `git status`) | `features/**/tests/*.rs` | `cargo xtask ci` on 3 OSes |
| **Integration: platform contract** | one suite per trait, run against the fake **and** the native implementation (real processes, real file watching, real keychain in a test namespace) | `crates/platform/tests/contract/` | `cargo xtask ci` (native part on each OS) |
| **UI component** | `egui_kittest` tests of ui-kit widgets and screen view models/rendering, headless | `crates/ui-kit/tests`, `features/**/tests/ui_*.rs` | `cargo xtask ci` |
| **E2E** | the real `gitext` binary built with `--features e2e`, driven through the control channel with real git, real files and real windows | `apps/gitext/tests/e2e/<suite>.rs` | `cargo xtask e2e` on a desktop machine |
| **Visual** | Rust screenshot vs `$SRC` screenshot of the same screen state | `apps/gitext/tests/e2e/visual_*.rs` | `cargo xtask e2e --suite visual_*` |
| **Perf / soak** | budgets of §16 vs `$SRC` baselines | `apps/gitext/tests/perf/` | `cargo xtask perf` |

### 17.2 Porting `$SRC` tests

| `$SRC` tests | Files / cases | Rust level and home | Phase |
|---|---|---|---|
| `packages/core/test/{domain,git,log,engines}` | 50 / 293 | unit in `libs/git-*`, `redact`; engine contract suite against real git | P1 |
| `packages/core/test/{features,services}` | 51 / 571 | unit in libs; services → feature integration tests (test kernel + real git) | P2, P3 |
| `packages/node/test` | 11 / 120 | platform contract suites | P2 |
| `packages/react/test/hooks.test.tsx` | 1 / 32 | kernel/feature tests of caching, latest-wins, invalidation | P3 |
| `packages/tokens`, `packages/i18n` | 2 / 21 | `ui-kit` tokens, kernel i18n | P4 |
| `packages/ui-dom/test` | 13 / 86 | `ui-kit` kittests | P4 |
| `apps/desktop/test` | 28 / 219 | view-model / shell / feature unit tests, by screen | P4–P10 |
| `apps/desktop/e2e/*.test.ts` | 56 suites / 680 entries | `apps/gitext/tests/e2e/<same_name>.rs`: **same case names, same test ids, same expected values** | P4–P9 |
| `e2e/visual/mac-visual.test.ts` | 7 | visual suite + every screen state exported in P8-01 | P8 |
| `e2e/perf/*.perf.ts` | 12 scenarios | perf suite, now with limits | P10 |
| `packages/protocol/test` (5); Electron-only mechanisms (render counts, React memo cache) | — | not ported; listed in the owning phase | — |

Rules for each ported test:

1. Put `// Ported: <$SRC file> "<case name>"` above it.
2. Take the expected value from `$SRC`, never from the Rust output.
3. Port a weak `$SRC` test as a strong test of what its name says. Known weak tests: `settings-pages` entry 9 and
   `user-flows` entry 10.
4. Break the code once and see the test fail before you count it.
5. No `sleep`, no `#[ignore]` placeholders, no mocked unit under test.

### 17.3 Control channel (`crates/control`, e2e builds only)

Same protocol shape as ShareX §7.13: localhost TCP, one JSON object per line, enabled only when `GITEXT_CONTROL_PORT`
and `GITEXT_CONTROL_TOKEN` are set.

| Method | Purpose |
|---|---|
| `auth` | per-run token |
| `engine.commands`, `engine.execute` | list and run commands (origin `Control`); native menu items are driven this way |
| `state.inspect` | read the store (filter by feature or repo session) |
| `ui.inspect` | AccessKit tree of every viewport: role, label, **id = `$SRC` `data-testid`**, bounds, enabled, value, plus the frame number and a settled flag |
| `ui.clickId`, `ui.rightClickId`, `ui.dblClickId`, `ui.drag`, `ui.key`, `ui.text`, `ui.wheel` | inject input |
| `ui.screenshot`, `ui.resize`, `ui.windows`, `ui.focus` | viewports |
| `ui.window` (read), `ui.setWindow` | the window's frame and content rectangles; move and size it (session restore, P5-06d) |
| `platform.fake.*` | answer folder/file pickers, set the clock, trigger a watcher event, read launcher calls |
| `app.metrics`, `app.quit` | frames, repaints, git processes, RSS; quit |

**Settled** means: no queued intents, no running jobs, no due timers and no pending repaint. Tests wait for
settled, or for a condition on `ui.inspect`. They never sleep.

### 17.4 E2E client and fixtures

- `crates/e2e-client` offers the same helper names as `$SRC` `e2e/support/{harness,ui,layout}.ts`: `launch_app`,
  `open_repo`, `click_menu`, `run_menu_label`, `wait_for`, … This makes a port line by line.
- `crates/test-support` builds fixture repos from recipes (`git init`, commits, branches, tags, remotes, conflicts)
  in a temp folder with `HOME` and `GIT_CONFIG_GLOBAL` isolated. It also ports `e2e/support/git-http-server.ts` for
  the remote suites and provides PNG compare for the visual suites.
- A test checks the **system**, not only the UI: the real repo state, files written in the data folder, and the
  launcher calls recorded by the fakes.
- `apps/gitext/tests/e2e/E2E-REPORT.md` has the same format as `$SRC`'s, with one row per case and its latest
  result (pass/fail, date, machine). It is kept in sync (CLAUDE.md rule 7).

## 18. Build variants and GitExt differences from ShareX

| Variant | Contains | Excludes |
|---|---|---|
| Release `gitext` | kernel, features, UI, native platform | control channel, fakes, test hooks (`cargo xtask ci` checks it) |
| E2E `gitext --features e2e` | release + control channel + fakes chosen by `GITEXT_E2E_*` | — |
| Test kernel | kernel, selected features, fake platform, real git | UI |

| # | Difference from ShareX | Why |
|---|---|---|
| G1 | "Documents" are **repo sessions** (one per open repository / browse window), without undo | GitExt's unit of work is a repository |
| G2 | The `GitRunner` trait lives in contracts so that the pure `git-engine` library can run against a fake or real git | `$SRC` core runs git only through `GitRunner`; it keeps argv/parse tests pure |
| G3 | Extra origins `Menu` (native macOS menu), `Watch` (repo watcher), `Askpass` | git and the OS drive GitExt as well as the user |
| G4 | No separate CLI binary: CLI verbs and askpass are modes of `gitext` | `$SRC` has one Electron binary; `GIT_ASKPASS` must point to one executable |
| G5 | Test ids are `$SRC`'s `data-testid` values, not S-IDs | the 680 E2E entries port 1:1 |

## 19. Stack decisions

| # | Decision | Rejected |
|---|---|---|
| SD1 | `egui`/`eframe` (glow, OpenGL; RD6), multi-viewport, AccessKit; `egui_kittest` for UI tests | Tauri/webview (keeps a browser), iced, Slint |
| SD2 | System git ≥ 2.43 through argv (same formats as `$SRC`) | `gix`/libgit2 (different behaviour; can be a later performance change) |
| SD3 | No async runtime in L0–L3; Io and Cpu pools with `CancelToken` | `tokio` everywhere |
| SD4 | OS glue: `muda` (macOS menu), `rfd`, `notify` + debouncer, `keyring`, `dirs`, `walkdir`, `encoding_rs`, `ureq` + `rustls`, `nix` / `windows` (process trees), `objc2` (macOS integration) | helper processes |
| SD5 | Serialization: `serde`, `serde_json` (`preserve_order`), `quick-xml`; errors `thiserror`; logs `tracing` | — |
| SD6 | Tests: `cargo-nextest`, `pretty_assertions`, `proptest` (parsers), `egui_kittest`, `image` (PNG compare) | — |
| SD7 | Packaging: `cargo-packager` (DMG signed + notarized, MSI/NSIS, AppImage + deb) | electron-builder |

A new crate that is not in this table needs one line of reason in the phase file of the step that adds it.

## 20. Invariants

| # | Invariant |
|---|---|
| I1 | Every store change happens inside a command run by the dispatcher |
| I2 | A failed command leaves state, events, jobs and effects unchanged |
| I3 | Every entry point (UI, shortcut, native menu, launch, watcher, timer, askpass, control, jobs) goes through the same pipeline and policy |
| I4 | No feature references another feature |
| I5 | L0–L3 build and run without any UI crate |
| I6 | No command performs I/O or blocks |
| I7 | No state change during drawing |
| I8 | Git runs only through `GitRunner` with argv built by `libs/git-commands`; never a shell |
| I9 | Every job ends with exactly one completion or a cancellation; outdated completions are discarded |
| I10 | Every persisted file keeps unknown keys and is written atomically |
| I11 | Every user-visible action has a command id and a UI element with the `$SRC` test id |
| I12 | An idle app draws 0 frames |
| I13 | Release builds contain no control channel or fakes |
| I14 | No secret and no repository content appears in logs |
| I15 | No production code wakes the process on a period below 1 s while the app is idle, except the entries of `xtask/resource-allow.toml`, each with a reason (`cargo xtask idle-audit`; enforced when RES-C1 and its fixing cards land) |
| I16 | A closed or parked session returns its memory: the footprint after close is back within the gate of `resource/PLAN.md` T1e (enforced when RES-L4 lands) |

## Appendix A. Project structure

```
gitextension/  (branch migrate_rust)
├─ Cargo.toml  rust-toolchain.toml  clippy.toml  rustfmt.toml  deny.toml  .cargo/config.toml
├─ crates/
│   ├─ contracts/      gx-contracts   ids, Origin, CancelToken, Message, GitRunner, AppCommand ids (96),
│   │                                 events/, shared/ (slice views), contrib/ (menu item, panel, settings page)
│   ├─ platform/       gx-platform    one file per trait (§7.4) · native/{common,macos,windows,linux} · fake/ ·
│   │                                 tests/contract/
│   ├─ kernel/         gx-kernel      dispatcher, registry, store, jobs, inbox, scheduler, events, effects,
│   │                                 policy, contributions, i18n
│   ├─ ui-kit/         gx-ui-kit      widgets (port of packages/ui-dom), tokens, icons, fonts, skins
│   ├─ shell/          gx-shell       viewports, frame loop, menus (strip + native), modal stack, banners, hotkeys
│   ├─ control/        gx-control     control channel (feature e2e)
│   ├─ e2e-client/     gx-e2e-client  [dev] client + helpers named as $SRC e2e/support
│   └─ test-support/   gx-test-support [dev] fixture repo recipes, TempRepo, git http server, PNG compare
├─ libs/               git-model · redact · git-commands · git-parsers · git-engine · graph · revision-filter ·
│                      diff-model · settings-model · hotkeys-model · scripts-model · search · menu-model ·
│                      repo-model · links · desktop-model
├─ features/
│   ├─ catalog/        install order
│   ├─ core/           settings · hotkeys · scripts · recent · command-log · appearance
│   └─ domain/         workspace · browse · revisions · refs · status · files · operations · commit · branches ·
│                      stash · history-ops · reset-clean · remote · repo-tools · search · external · updates ·
│                      integration          (each: src/{lib,commands,jobs}.rs, src/ui/, tests/)
├─ apps/gitext/        gitext binary: main.rs (composition root), askpass.rs, cli.rs, native/{macos,windows,linux}
│   └─ tests/          e2e/<suite>.rs + E2E-REPORT.md · perf/
├─ fixtures/           data/v1.2 (real v1.2 files) · data/orig · repos/ (recipes) · screens/ ($SRC screenshots) ·
│                      perf/ ($SRC baselines)
├─ assets/             fonts · icons (lucide + GitExt icons from $SRC) · app-icon
├─ packaging/          macos · windows · linux
├─ xtask/              ci · layers · e2e · perf · dist
├─ apps/desktop/, packages/   $SRC (TypeScript), frozen on this branch for reading and screenshots; P10-08 removes `apps/desktop` (`packages/` stays: `apps/vscode` uses it)
└─ docs/plan/05-rust-migration/
```

## Appendix B. Mapping from `$SRC` (feature ← `$SRC` service / main / renderer)

| Rust feature | `$SRC` core service(s) | `service-map.ts` methods (main) | `$SRC` UI it owns (`apps/desktop/src/renderer/…`) |
|---|---|---|---|
| core `settings` | `settings-service` | `getSettings`, `updateSettings`, `setConfig`, `unsetConfig`, `getConfigEntries` | `settings/{settings-dialog,generic-page,custom-pages}.tsx` |
| core `hotkeys` | `hotkey-service` | `getKeymap`, `setHotkeyBinding`, `resetHotkeys` | hotkeys page, `use-hotkeys.ts`, `keymap-store.ts` |
| core `scripts` | `scripts-service` | `listScripts`, `addScript`, `updateScript`, `removeScript`, `runScript` | scripts page |
| core `recent` | `repo-history-service` | `getRecentRepos`, `removeRecentRepo`, `setRepoFavorite`, `setRepoCategory`, `renameRepoCategory`, `clearRecentRepos` | `RecentReposSettingsDialog` |
| core `command-log` | — (`main/command-log.ts`) | `getCommandLog`, `getCommandLogChanges`, `clearCommandLog` | `CommandLogDialog`, `utility/command-log-*` |
| core `appearance` | — (`skin.ts`, `theme.ts`, `system-colors.ts`) | `getPlatformInfo` | interface style, light/dark |
| `workspace` | `workspace-service` | `openRepository`, `closeRepository`, `showDashboard`, `getOpenRepos`, `scanRepositories`, `getDashboardInfo`, `getRepoBranches`, `getCurrentRepoPath`, `initRepository` | `dashboard.tsx`, `PickRepositoriesDialog`, `OpenDirectoryDialog`, `InitRepositoryDialog`, session parking |
| `browse` | — | `setMenuContext`, `setWindowInfo`, `runAppCommand`, `showContextMenu`, `showMessageSheet`, `setBusy`, `setAppBadge` | `browse/browse-window.tsx`, `toolbars.tsx`, `banners.tsx`, `commands.tsx`, `more-menu.tsx`, popovers, `layout-state.ts` |
| `revisions` | `revision-service`, `commit-graph` | `getRevisions`, `locateRevision`, `resolveRevision`, `getMergeBase`, `getOverview` | `browse/revision-grid/*`, `GoToCommitDialog`, `QuickSelectorDialog`, `ChooseCommitDialog`, `RevisionFilterDialog` |
| `refs` | `refs-service` | `getRefs` | `browse/left-panel/repo-objects-tree.tsx`, `branch-popover.tsx` |
| `status` | `status-monitor-service`, `repo-changed-bus` | `getStatus`, `getRepoState`, `checkRepoNow` | auto refresh, `repo-watcher.ts`, head jump |
| `files` | `repository-info-service` | `getCommitDetails`, `getCommitFiles`, `getFileDiff`, `getCommitFileDiff`, `getDiffStat`, `getDiffBetween`, `getFilesBetween`, `getTree`, `getFileContent`, `getBlame`, `grep`, `getReflog`, `showObject`, `quickLook*` | `browse/{commit-info,diff,file-tree,file-status}/*`, `BlameDialog`, `FileHistoryDialog`, `GrepDialog`, `ReflogDialog`, `CompareDialog`, `CompareToBranchDialog` |
| `operations` | `operation-service`, `event-bus` | `cancelOperations`, `notifyOperation` | `ProcessDialog`, `ClassicProcessDialog`, `OperationDialog` |
| `commit` | `commit-service`, `staging-service` | `commit`, `commitFixup`, `stageFiles`, `unstageFiles`, `stage/unstage/discardSelectedLines`, `discardChanges`, `assumeUnchanged`, `skipWorktree`, `stopTracking`, `readCommitTemplate` | `CommitDialog`, `CommitTemplatesDialog` |
| `branches` | `checkout-service`, `branch-service` | `checkoutBranch`, `checkoutRevision`, `createBranch`, `renameBranch`, `deleteBranches`, `createTag`, `deleteTags` | branch + tag dialogs (7), `CheckoutRevisionDialog` |
| `stash` | `stash-service` | `stashSave`, `listStashes`, `stashApply`, `stashPop`, `stashDrop` | `StashDialog` |
| `history-ops` | `merge-rebase-service` | merge/rebase/cherry-pick/revert/apply-mailbox abort/continue/skip, `listConflicts`, `resolveConflict`, `startMergetool`, bisect (6) | `MergeBranchDialog`, `RebaseDialog`, `CherryPickDialog`, `RevertDialog`, `ResolveConflictsDialog`, `BisectDialog` |
| `reset-clean` | `reset-clean-service` | `reset`, `resetHard`, `cleanPreview`, `clean`, `cleanWith` | `ResetBranchDialog`, `ResetAnotherBranchDialog`, `ResetChangesDialog`, `CleanupDialog` |
| `remote` | `remote-service`, `credential-service` | `fetch`, `pull`, `push`, `pushAll`, `pushMultiple`, `pushTags`, `deleteRemoteBranches`, `cloneRepository`, `addRemote`, `removeRemote`, `renameRemote`, `setRemoteUrl`, `setRemoteColor`, `pruneRemote`, `answerCredentialPrompt` | `PullDialog`, `PushDialog`, `CloneDialog`, `RemotesDialog`, `DeleteRemoteBranchDialog`, `credential-prompt-modal.tsx` |
| `repo-tools` | `repo-tools-service`, `repo-config-service` | submodules (5), worktrees (4), sparse checkout (4), `createArchive`, `formatPatch`, `applyPatchFile`, `findLostObjects`, `pruneObjects`, `addFiles`, `runGc`, `runFsck`, `readRepoFile`, `writeRepoFile`, `deleteIndexLock`, `editNotes`, `read/writeWorkingFile`, `readTextFile` | `SubmodulesDialog`, `AddSubmoduleDialog`, `WorktreesDialog`, `CreateWorktreeDialog`, `SparseCheckoutDialog`, `ArchiveDialog`, `FormatPatchDialog`, `ApplyPatchDialog`, `ViewPatchDialog`, `VerifyDialog`, `AddFilesDialog`, `AddToGitIgnoreDialog`, `EditRepoFileDialog`, `EditNotesDialog` |
| `search` | `search-service` | `searchCommits` | `browse/search/*` |
| `external` | `external-tools-service` | `startDifftool`, `openTerminal`, `openPath`, `openExternal`, `showInFolder` | avatars, links in commit info, external tools menus |
| `updates` | — (`main/updater.ts`) | `getUpdateStatus`, `checkForUpdates`, `downloadUpdate`, `installUpdate`, `getAppInfo` | `AboutDialog`, `ChangeLogDialog`, `CheckForUpdatesDialog`, `utility/{about,changelog}-*` |
| `integration` | — (`main/{cli,os-integration,index}.ts`) | `rendererReady`, `quitApplication`, `openUtilityWindow` | CLI verbs, open-file, dock menu, Finder Quick Action, drag and drop |
| basic dialogs (shell) | — | — | `AlertDialog`, `ConfirmDialog`, `PromptDialog`, `dialog-kit.tsx` |
