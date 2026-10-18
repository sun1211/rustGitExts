# 7. Findings, gaps and risks

Things noticed while reading the code. Each item says how it was established. Nothing was changed in the
product code. "Verified" = reproduced or checked mechanically; "From reading" = derived from the code, not
run.

## F1. Branch-family lane colors cannot trigger today (medium) — verified by search

`layoutRevisionGraph` gives a branch tip a fixed family color slot when one of its `revision.refs` is a
local/remote branch named like `feature/*`, `hotfix/*`, … (`colorForBranchTip` → `classifyTipFamily`,
`layout.ts` ≈ lines 495–512). But `parseLogRecord` always sets `refs: []`
(`git/parsers/log.ts:80`), the log format has no `%D`, and a search of `packages/core/src` and `apps/*/src`
finds no code that fills `GitRevision.refs` (the only writes are that `[]`; apps join refs by id *for the
badges* afterwards, after the layout has already run). So in the running apps the graph lanes use the
hash-picked colors only, while the ref **badges** do use families — the two can disagree, although the
header comment promises "every `feature/*` branch reads the same color everywhere (graph and ref badges)".
`isSameRefNames` in the incremental layout compares two empty lists for the same reason.

Fix direction: join refs into the revisions in core (`RevisionService`, from `getRefs`) before layout, and
include that in the incremental-layout equality check (it already compares ref names).

## F2. External ref changes can go unnoticed by the watcher (medium) — from reading

`snapshotGitMetadata` (`apps/desktop/src/main/repo-watcher.ts`, mirrored in the VS Code host) polls every
2 s: mtimes of `HEAD`, `packed-refs`, `logs/HEAD`, and, for `refs/heads`, `refs/tags`, `refs/remotes`, the
**names** returned by one `readdir` (no recursion, no mtimes). The working-tree watcher ignores `.git`.

Consequences:

- A commit on the checked-out branch is seen (it changes `logs/HEAD`).
- `git fetch`/`git pull`/`git push` run in a terminal rewrite files such as
  `refs/remotes/origin/main` — same name, nested directory → **no snapshot change**.
- `git branch -f other <rev>` or a branch update on a non-checked-out branch: file keeps its name → no change.
- A new branch whose name contains `/` (`feature/x`) lands in a sub-directory; the top-level listing shows
  only `feature`, already present.

Partly mitigated by the passive refresh on window focus and by the explicit Refresh (which fetches).
GitExt's own operations always notify (`OperationService`). Not reproduced at runtime.

Fix direction: also include `packed-refs`/ref files' mtimes via a recursive stat of `refs/`, or watch
`.git/refs` with the native watcher.

## F3. Signed tag key id has a leading space (low–medium) — verified

`createTag` (`git/commands/local-mutations.ts`, case `sign-specific-key`) does
`builder.add(`-u ${options.signKeyId ?? ""}`)` — **one argv token** containing a space. With a fake
`gpg.program` that logs its arguments:

```
single token "-u ABCD1234"  →  gpg args: --status-fd=2 -bsau  ABCD1234    (key = " ABCD1234")
two tokens   -u ABCD1234    →  gpg args: --status-fd=2 -bsau ABCD1234
```

Whether real GnuPG tolerates a leading space in a key spec was not tested. The shape is also at odds with
the file's own rule (argv tokens, no string joining). Fix: `builder.add("-u").add(keyId)` (and refuse an
empty id).

## F4. Safety rules documented as "in core" are mostly UI-side (medium) — from reading

`docs/convention.md` §0.3/§11.4: protections "live in core and cannot be bypassed by UI". In the code:

- `BranchService` header: delete-branch safety "is enforced by the caller (desktop UI)"; the doc comment on
  `commands.deleteBranches` says it is "enforced by `BranchService`, not here". Two comments, opposite
  claims; the service does not check.
- `ResetService.reset` (incl. `--hard`), `StashService.drop`, discard (`checkoutFiles`) have no guard in core.
- `canStartNewOperation(state)` exists and is tested, but is called only from the VS Code command layer
  (`apps/vscode/src/host/workbench/command-handlers.ts`); neither core services nor the desktop renderer
  call it. Git itself rejects most overlapping operations, so the effect is an error message rather than
  lost work.
- Push: default is a plain push; `--force-with-lease` is an option the dialog must choose. That matches
  the corrected wording in the code ("when the caller forces, prefer lease") but not the table row "lease by
  default".

Any new app (web, mobile, agent) must re-implement these confirmations. A `SafetyPolicy` in core that
services consult would remove that risk.

## F5. `RevisionService`'s "latest request wins" is inert for current callers (low) — from reading

`getRevisions(filter, signal, incremental)` records `this.latestSignal = signal` and discards a result when
`this.latestSignal !== mySignal`. Desktop's `service-map.ts#getRevisions` and VS Code's `browse-services.ts`
both pass `undefined` as the signal, so `undefined !== undefined` is never true: an older call is never
dropped by the service. The UI still drops stale answers (`requestId` in `useRepoQuery`; the VS Code hook's
own guard), so users do not see wrong data, but the older call keeps doing git/layout work, and its
`lastSent` assignment can replace a newer one (a later call then falls back to a whole page — safe, but
wasted bytes). Fix: pass a per-call `AbortController.signal` from the host, or use a monotonically
increasing request counter inside the service.

## F6. The same logic exists twice, outside core (medium, maintainability) — from reading

Rule 1 says app code must not reimplement non-UI logic. Duplicates found:

| Logic | Desktop | VS Code |
|-------|---------|---------|
| `RevisionFilter` from UI state | `browse-window.tsx#toRevisionFilter` | `host/services/revision-request.ts#toRevisionFilter` ("same mapping as the desktop"; header says "Core gap … plan 03 may not edit core") |
| Refs joined to commits | `groupRefsByObject` | `view-models.ts#groupRefsByCommit` (+ own peel handling) |
| Pseudo "Uncommitted/Staged" rows & counts | `buildGridRows` | `browse-state.ts#countWorkingChanges`, `graph-model.ts` |
| Graph geometry/model for the grid | `revision-grid.tsx` (≈1170 lines) + `graph-cell.tsx` (781) | `graph/graph-model.ts` (515) + `graph/graph-cell.tsx` (782), "a port of the desktop's revision grid" |
| Page paging/jump-to-HEAD | `browse-window.tsx` | `webview/browse/hooks.ts` (`PAGE_SIZE`, `MAX_HEAD_JUMP_PAGES` copied) |
| `EMPTY_TREE_OBJECT_ID` | `service-map.ts` | `browse-services.ts` |

Drift risk is real: e.g. VS Code validates branch filters against option injection; the desktop's
`toRevisionFilter` (`getRevisionArgs`) passes `filter.branchFilter.trim()` straight to `git log` as a
revision argument, so a typed `--output=<file>` would be treated by git as an option. The renderer is
trusted code in a sandboxed Electron window, so this is hardening rather than an exploit, but core's
`buildLogOptionsFromFilter` is the natural place for the check.

## F7. Avatars send commit emails to third parties (note) — from reading

`getAvatarUrlCandidates` builds `avatars.githubusercontent.com/...?email=<email>` and a Gravatar hash URL
for every author shown in the grid. That is a network request carrying author emails. Core only builds the
URLs; whether the UI offers an off switch was not checked (a search of `settings/registry.ts` found no
avatar setting). Worth deciding explicitly against the "repository content never leaves the device except
through remotes" rule (§13).

## F8. Smaller observations

- **Kill reaches only the direct child** (`NodeGitRunner.kill`): a credential helper or ssh subprocess may
  keep running after Stop. Documented in the file; the UI mitigates with `rejectOnAbort`.
- **Rebase progress** (`step`/`total`) is always `0/0` from `GitModule.getState()`; `RebaseService` is
  meant to fill it by reading `.git/rebase-merge`. VS Code's `rebaseStepOf` only shows it when `total > 0`.
- **Layout is a simplified port** of the original: no lane compaction when a gap opens mid-graph; a very
  wide history (≈100 lanes) makes per-row cost O(lanes) (`indexOf`, pass-through scan).
- **`mergeBranch`** with `allowFastForward` undefined adds nothing; there is no `--ff-only` mode although the
  doc line lists it.
- **Date ordering vs graph**: the grid is in topological order, not by date, so a rebased commit with an old
  author date can sit above newer ones; this is intended (graph correctness), but surprises users who sort
  by the Date column mentally.
- **`LC_ALL=C`** is applied to all git runs. A user's `i18n` setting affects only commit/log *encoding*, not
  git's message language, so error text from git (shown in dialogs) is always English.
- **Commit-graph write** runs `git commit-graph write --reachable` on a repository the user only opened for
  reading; it creates a file under `.git/objects/info`. Harmless to history, but it is a write to `.git` on
  open (skipped when `core.commitGraph=false`).

## Overall assessment

The design is coherent and unusually well documented: one argv builder, one runner contract, parsers that
are pure and shared with their commands through `formats.ts`, a layout that is a pure function with an
incremental twin proven equal by tests, and a thin RPC layer that carries only service-method names. The
main risks are not in the graph algorithm but at the edges: the watcher's ref detection (F2), the safety
rules living partly in UI code (F4), and the near-copy of the grid logic in two apps (F6) — each gets more
expensive when the planned web, agent and mobile apps arrive.
