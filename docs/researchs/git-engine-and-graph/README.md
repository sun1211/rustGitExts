# GitExt deep dive: how git is run, how commits are read, how the graph is drawn

> Research report, 2026-10-18. Source of truth is the code at `main` (`19913ae`). Every claim below was
> read from the files named next to it. Nothing here is taken from the design docs without being
> checked against the code. Paths are relative to the repository root.

## What this report answers

1. How does GitExt **run git** and check a commit, its author, committer, dates, parents and refs?
2. How are the **lines of the git graph** computed and **drawn in the browser** (Chromium)?
3. How are the pieces **connected** (core ↔ main process ↔ renderer / VS Code webview)?
4. What are the **main git functions** the product offers, and which safety rules guard them?

## Reading order

| # | File | Topic |
|---|------|-------|
| 1 | [01-git-execution-layer.md](01-git-execution-layer.md) | `ArgumentBuilder`, `GitCommand`, `GitRunner`, `GitModule`, concurrency, locks, redaction |
| 2 | [02-commits-authors-refs.md](02-commits-authors-refs.md) | The `git log` record format, parsing author/committer/dates/parents, refs, status, filters, avatars |
| 3 | [03-graph-layout-algorithm.md](03-graph-layout-algorithm.md) | `layoutRevisionGraph`: lanes, merges, colors, the active-branch spine, with a worked example |
| 4 | [04-graph-rendering-in-browser.md](04-graph-rendering-in-browser.md) | Spans, highlights, the SVG `GraphCell`, virtual scrolling, the uncommitted rows |
| 5 | [05-connection-and-data-flow.md](05-connection-and-data-flow.md) | Protocol, Electron IPC, VS Code `postMessage`, React hooks, events, file watching, incremental pages |
| 6 | [06-git-functionality-catalog.md](06-git-functionality-catalog.md) | Every git function by area, plus the safety rules |
| 7 | [07-findings-and-gaps.md](07-findings-and-gaps.md) | Things I noticed that look wrong, unfinished or risky |

## One-page picture

```
 UI (React, runs in Chromium)                 "browser" side
 ┌─────────────────────────────────────────────────────────────────────────┐
 │ BrowseWindow ─ useRevisions() ─► client.services.getRevisions(filter)    │
 │ RevisionGrid ─ VirtualGrid ─► GraphCell (one <svg> per visible row)      │
 │ IncrementalGraphDecorations (spans + "relatives" highlight, in renderer) │
 └───────────────▲─────────────────────────────────────────────────────────┘
                 │ RpcMessage {request|response|event}   @gitext/protocol
                 │ Electron: contextBridge + ipcRenderer   (desktop)
                 │ webview.postMessage                     (VS Code)
 ┌───────────────┴─────────────────────────────────────────────────────────┐
 │ Main process / extension host (Node)                                    │
 │ serveServices(service-map)  ─►  RepositorySession                       │
 │      RevisionService ── StreamedQuery ── IncrementalGraphLayout          │
 │      RefsService, CommitService, RemoteService, … (all via OperationService)│
 │                          │                                              │
 │               GitRepository (CliGitRepository) ─► GitModule             │
 │                          │  commands.* build argv (ArgumentBuilder)     │
 │                          ▼                                              │
 │               NodeGitRunner: spawn("git", argv)  — never a shell        │
 └─────────────────────────────────────────────────────────────────────────┘
                                   │ stdout bytes (NUL-terminated records)
                                   ▼
                              system `git` binary
```

## Key facts in six lines

- **No standalone web app exists yet.** `apps/` holds only `desktop` (Electron) and `vscode`. "In the
  browser" means the Chromium renderer of the Electron app and the VS Code webview. Both draw the same
  graph with the same core functions. A future web app would reuse the protocol over WebSocket.
- **Git is only ever run through core.** Argv comes from `core/git/commands` (built by `ArgumentBuilder`),
  is spawned as an **argv array without a shell**, and its stdout is parsed by pure functions.
- **A commit is read with one fixed format**: `%H %T %P %at %ct %aN %aE %cN %cE %B`, records ended by
  NUL (`-z`). Refs are *not* in that format; they come from a separate `for-each-ref` and are joined by
  object id.
- **The graph is computed in core, drawn in the UI.** `layoutRevisionGraph` turns commits (children
  before parents) into `GraphRow`s (lane, parent lanes, pass-through lanes, color slots). The UI only
  draws them as SVG paths.
- **History is streamed, not paged with `--skip`.** One `git log` stays open per query; each "load more"
  reads only the new rows, lays out only the new rows, and sends only the changed rows over IPC.
- **Safety lives in core**: read commands take no optional locks, pushes never force unless asked
  (`--force-with-lease` preferred), checkout can auto-stash, abort is always available, secrets are
  redacted from argv and logs.
