# 5. How everything is connected

Dependency direction (CLAUDE.md rule 4): `core ← protocol / react ← ui-dom ← apps/*`. `core` never imports
React, DOM, Node built-ins or Electron. The Node-only parts live in `@gitext/node`; the UI talks to core
**only through a typed RPC surface**.

## 5.1 Packages

| Package | Role |
|---------|------|
| `@gitext/core` | git commands, parsers, `GitModule`, services, graph layout, settings, rules — platform-free |
| `@gitext/node` | `NodeGitRunner`, askpass bridge, file watchers, `child_process` launcher, key-value store, git discovery |
| `@gitext/protocol` | `Transport`, `RpcMessage`, `serveServices`, `createRemoteServices`, `publishEvent`, in-process pair |
| `@gitext/react` | `GitExtProvider`, `useRepoQuery`, `useRevisions`, `useStatus`, `useRefs`, `useOperation`, … |
| `@gitext/ui-dom` | `VirtualGrid`, menus, dialogs, tree view, split panes (DOM components) |
| `apps/desktop` | Electron: `main/` (composition root, service map, watcher), `preload/`, `renderer/` |
| `apps/vscode` | extension `host/` (Node) + `webview/` (browser) |

## 5.2 The wire protocol (`packages/protocol/src`)

Three frame types, JSON-RPC-shaped (`transport.ts`):

```ts
RpcRequest  { kind: "request",  id, method, params[] }
RpcResponse { kind: "response", id, result? | error?: { message } }
RpcEvent    { kind: "event",    name, payload }          // host → UI push
Transport   { send(msg); onMessage(listener) → unsubscribe }
```

- **Client** `createRemoteServices<T>(transport)` returns a `Proxy`: any property access is a function that
  allocates `req-N`, stores `{resolve, reject}` in a `pending` map, sends a request and returns the
  promise. `subscribeToEvents(transport, listener)` listens for `event` frames.
- **Server** `serveServices(serviceMap, transport)` dispatches a request to `serviceMap[method](...params)`,
  `await`s it and replies. Unknown method → error response. An exception → `{ error: { message } }` (only
  the message crosses the wire).
- **Hard rule kept:** no raw argv, shell or arbitrary file access ever crosses the wire. A frame names a
  *service method*, never a command to run. (Per-method zod validation is noted as future work; VS Code
  adds hand-written validation, see 5.5.)
- `createInProcessTransportPair()` wires two transports together with `queueMicrotask` delivery (async on
  purpose so nothing relies on synchronous timing a real transport never gives) — for tests and for
  mobile/web apps that run core in-process.

Transports in use:

| App | Transport | Files |
|-----|-----------|-------|
| Desktop | Electron IPC, channel `gitext:message`, via `contextBridge` (`window.gitextBridge`) | `main/ipc-transport.ts`, `preload/index.ts`, `renderer/services.ts` |
| VS Code | `webview.postMessage` / `onDidReceiveMessage` | `shared/post-message-transport.ts` (`isRpcMessage` filters foreign messages) |
| Future web | WebSocket (architect §6) | not built |

## 5.3 Desktop, request path (history example)

1. `BrowseWindow` keeps `filter` and `limit` (`PAGE_SIZE = 1000`) in state, builds a `RevisionFilter`
   (`toRevisionFilter`) and calls `useRevisions(filter)`.
2. `useRevisions` (`packages/react/src/hooks.ts`) calls
   `client.services.getRevisions(filter, { base: { token, count } })`, where `base` is the last page it
   holds.
3. `renderer/services.ts` → `createRemoteServices(rendererTransport)` → `window.gitextBridge.send(msg)` →
   preload `ipcRenderer.send("gitext:message", msg)`.
4. Main: `createMainTransport` (`ipcMain.on`) → `serveServices(createServiceMap(...))` →
   `service-map.ts#getRevisions` → `requireSession(services).revisions.getRevisions(filter, undefined,
   incremental)`.
5. `RevisionService` (chapter 5.6) returns `{ revisions, graph, headId, token, reused }`.
6. Reply travels back as an `RpcResponse`; the pending promise resolves; `mergeRevisionPage` concatenates
   the reused prefix with the new rows; `useRepoQuery` stores it; React re-renders.

The preload's **single** `ipcRenderer.on` fans messages out to JS subscribers inside the renderer
(`rendererListeners`). Subscribing each hook on the bridge made every call cross the isolation boundary and
deep-copy the message — a 1–17 MB page was cloned once per data hook (dozens), which dominated renderer CPU.

Security posture of the bridge: `contextIsolation`, sandbox, no `nodeIntegration`; the preload exposes only
`send`, `onMessage`, `startDrag` and a small `invoke`-based utility surface for the About/Changelog/
Command-log windows.

## 5.4 `useRepoQuery` — the refresh engine

Every data hook is `useRepoQuery(load, deps, options)`:

- Runs `load()` on mount and when `deps` change; "latest request wins" via a `requestId` ref — a response
  from a superseded call is dropped.
- Subscribes to the `repoChanged` event and reloads. Policy:
  - `ignoreWorktreeChanges` (history, refs): skip events whose `reason === "worktree"`. An editor save must
    not re-read the whole history.
  - Explicit events (`operation`, `manual`, `focus`) reload **immediately** and cancel any pending
    watcher reload.
  - `watcher` events are **coalesced**: the first reloads at once, further ones within
    `REPO_CHANGED_COALESCE_MS = 250` produce a single trailing reload (the watcher emits bursts, often after
    the operation's own event).
- `useStatus`, `useRefs`, `useRepoState`, `useSettings` (also reloads on `settingsChanged`) are built the
  same way. `useOperation` wraps a mutating call with `isRunning`/`error`.

## 5.5 VS Code path

`host/webviews/browse-panel.ts`: creates the webview panel, wraps `postMessage` as a `Transport` and calls
`serveServices(this.deps.services, transport)`. `retainContextWhenHidden: true` keeps scroll and selection.
`localResourceRoots` is restricted to `dist/webview`.

The typed API is `VsCodeServices` (`shared/service-contract.ts`); the host implements it in
`host/services/browse-services.ts` on the active `RepositorySession`. Differences from desktop:

- **Untrusted input.** The webview is not trusted: `toRevisionFilter` rejects branch words starting with
  `-`, unsafe paths and bad dates; `locateRevision` validates an object id and caps `searchLimit` at 50 000;
  `toPageBase` validates `{token, count}` as unknown data (JSON turns `undefined` into `null`);
  `isAllowedWebviewCommand` whitelists commands.
- **Writes are commands.** Reads go straight to core services, but every write is a `gitext.*` VS Code
  command run by the command layer (`workbench/`), so the webview cannot reach git.
- **Refs are joined in the host** (`groupRefsByCommit` → `GridRefModel`), and `refsKeyOf(refs,
  currentBranch)` is stored with the page token: if refs changed since the page the webview holds, the base
  is dropped and the page is sent whole — because core compares commits and lanes, which do not include
  the refs the host joins in, and the webview would otherwise keep stale badges on reused rows.
- Events: `HOST_EVENTS.stateChanged | repoChanged | browseRequest`. `repoChanged` carries
  `{ historyChanged: reason !== "worktree" }`.

## 5.6 `RevisionService.getRevisions` in order

`services/revision-service.ts`

1. `buildLogOptionsFromFilter(filter)` → `{ maxCount, ...baseOptions }`; `baseKey = JSON.stringify(baseOptions)`.
2. Start `resolveHead()` (`rev-parse --verify --quiet HEAD^{commit}`) in parallel with the log read.
3. Engine **can stream** (`openRevisionStream` defined, CLI engine) and `maxCount` is set → `readStreamed`:
   `openQuery(baseKey)` returns the existing `StreamedQuery` (moved to MRU) or starts a new stream (LRU
   cap 3). `take(maxCount)` reads only rows not yet read (`while rows.length < count && !exhausted`).
   If a repo event closed the stream mid-read (`this.streamed.get(baseKey) !== query`) it retries up to 3
   times so a caller never receives a page truncated by an unrelated refresh.
4. Engine cannot stream: either reuse the cache (same or smaller page → no git at all), fetch only the new
   tail with `skip`, or read it all.
5. **Latest request wins** (`latestSignal`): if a newer call started, return `undefined` and the caller shows
   nothing (the newer answer lands).
6. `query.layout.layout(revisions, { priorityId: headId })` — `IncrementalGraphLayout` (chapter 3.6) lays
   out only the rows added.
7. `previewBodies` → trimmed copies (one per revision, `WeakMap`).
8. If the caller opted in (`IncrementalPageOptions`), `toIncrementalPage`.

### Incremental pages

`toIncrementalPage(page, base)` assigns a token (`<time>-<random>-<n>`; the prefix guarantees a token from
another repository's service or an older process can never name one of ours) and remembers the page as
`lastSent`. If `base.token` equals the last sent token, `countSameLeadingRows` compares row by row —
`isSameData` is structural equality of plain data — up to `min(base.count, previous.length)` and the reply
contains only rows after `reused`. A new commit on top shifts every row (so `reused` is 0 and the page is
sent whole); a "load more" or a refresh with no history change reuses everything. Before this, each page
sent the whole history: tens of MB to serialize at 50k rows (reply sizes: VS Code 128 MB → 12 MB for 20k).

## 5.7 What triggers a refresh

```
 git changes (own operation, editor, terminal)
        │
        ├─ own operation ──► OperationService.execute ──► RepoChangedBus.notify(reason "operation")
        │
        └─ external ───────► watchRepoForChanges(session)         desktop/main + vscode/host
              • working tree: NativeFileWatcher (fs.watch recursive; FSEvents/ReadDirectoryChangesW/inotify)
                    ignores .git, node_modules; batches 50 ms; drops events in the first 250 ms (FSEvents replay)
                    → notify "worktree"
              • .git metadata: poll every 2 s:  HEAD, packed-refs, logs/HEAD, directory listings of
                    refs/heads, refs/tags, refs/remotes  → changed ⇒ "watcher" (history may differ)
              • .git/index mtime changed alone ⇒ "worktree" (stage/unstage; history identical)
              • all debounced 400 ms; within a burst "watcher" outranks "worktree"
        │
        ▼
 session.bus.onChanged ──► (a) RevisionService: reason ≠ worktree ⇒ drop cache + close log streams
                           (b) main: publishEvent("repoChanged", { repoId, reason }) ─► renderer
                                  └► useRepoQuery reloads (rules in 5.4)
```

Other triggers: window focus (passive `refresh`, no network), the Refresh command (`refreshAndFocusHead`:
fetch, then refresh, then jump to HEAD; offline it still refreshes local data and shows a toast), settings
changes (`settingsChanged`).

`resolveGitDir` handles linked worktrees and submodules, where `.git` is a *file* containing
`gitdir: <path>`; without it every stat silently missed and external commits were never seen there.

## 5.8 "Load more", "jump to HEAD", find

- **Load more:** `VirtualGrid` reports the visible range; when `last >= rows.length - 60` and `hasMore`
  (page full), `browse.loadMore()` does `setLimit(limit + 1000)`. The new `filter` has a new `maxCount`,
  `JSON.stringify(filter)` changes, `useRevisions` re-queries; the service reads only the delta from the open
  stream and the reply carries only new rows.
- **Jump to HEAD:** after opening, HEAD may be deeper than the first 1000 rows. `locateRevision` →
  `RevisionService.locate` runs `git rev-list --topo-order` (ids only, up to `limit + 5*1000`) and returns
  the index; the window then sets `limit` to the next whole page that contains it. It gives up if HEAD is
  filtered out or too deep (`isHeadLookupDone`), then selects the newest commit instead.
- **Find (Ctrl/Cmd+F):** client-side scan of loaded rows (subject, author, id); it does not call git.

## 5.9 Sessions and composition

`WorkspaceService.openRepository(dir)` builds one `RepositorySession` per working directory (a map; reopening
returns the same one) with: `RepoChangedBus`, `OperationService`, `RevisionService`, `RefsService`,
`StatusMonitorService`, `CommitService`, `StagingService`, `BranchService`/`TagService`,
`CheckoutService`, `StashService`, `ResetService`/`CleanService`, `RemoteService`, `MergeService`,
`RebaseService`, `CherryPickService`, `RevertService`, `ConflictService`, `ApplyMailboxService`,
`BisectService`, `SubmoduleService`, `WorktreeService`, `SparseCheckoutService`, `ArchiveService`,
`PatchService`, `MaintenanceService`, `CredentialService`, `ExternalToolsService`, `ConfigService`,
`NotesService`, `RepositoryInfoService`. The desktop composition root (`main/create-services.ts`) builds the
adapters (`NodeGitRunner` inside `LoggingGitRunner`, key-value stores in `userData`, iconv codec), and
`main/index.ts` wires events: forwards `repoChanged` and `operationProgress`, starts the watcher and
`ensureCommitGraph`, and tears watchers down when a tab closes.

Multi-repo: sessions of backgrounded tabs keep running (their watchers and bus forwarding stay on), so
switching back shows external changes already reflected.
