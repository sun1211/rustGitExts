# 1. The git execution layer

How a request such as "show me the history" or "commit this" becomes a `git` process, and how its output
comes back. All code is in `packages/core/src` unless stated. `@gitext/core` imports no Node built-ins;
the one piece that really spawns processes is `packages/node/src/node-git-runner.ts`.

## 1.1 Layers

```
 services/*            RevisionService, CommitService, RemoteService …    (what the UI calls)
    │ uses
 engines/git-repository.ts   interface GitRepository  (cli engine today, isogit planned)
    │ implemented by
 engines/cli.ts        CliGitRepository  — thin adapter
    │ owns
 git/module.ts         GitModule         — "one repo = one module": reads, parsing, concurrency
    │ builds argv with
 git/commands/*.ts     read.ts, local-mutations.ts, remote.ts   → GitCommand objects
 git/args/argument-builder.ts   ArgumentBuilder, GitArgumentBuilder
    │ executes with
 git/execution.ts      runGit(): spawn, decode, error mapping, CommandCache
    │ through the capability interface
 interfaces/git-runner.ts      GitRunner, GitProcess, TextCodec
    │ implemented in the app layer by
 packages/node/src/node-git-runner.ts   NodeGitRunner (child_process.spawn)
```

Rule from `CLAUDE.md`: only `core/git/commands` + a runner may produce or spawn git. No app or UI builds
argv.

## 1.2 Building a command: `ArgumentBuilder` and `GitCommand`

`git/args/argument-builder.ts`

- `ArgumentBuilder` collects **tokens in an array**; there is no string joining and no shell quoting.
  This is a deliberate deviation from the original C# app, which joined tokens into one command line.
  - `add(token)` ignores `undefined` and blank tokens.
  - `addWhen(cond, token)`, `addOneOf(cond, a, b)`, `addAll`, `addRange` cover conditional flags.
  - `addPaths(paths)` always emits `--` first, so a path can never be read as a revision or option.
- `GitArgumentBuilder(command, { gitOptions, configItems })` emits, in this order:
  global options → `-c key=value` pairs → the command name → its arguments.
  It validates the command name (`/^[a-z0-9_.-]+$/`) and config keys (`section.name`) and throws on
  anything else. This is why `--no-optional-locks` (a *global* option) is passed as `gitOptions`.

`git/commands/types.ts` wraps every argv in a `GitCommand`:

| Field | Meaning | Used by |
|-------|---------|---------|
| `argv` | The finished token array | the runner |
| `accessesRemote` | Talks to a remote (needs credentials, shows progress) | `OperationService`, UI |
| `changesRepoState` | May change refs, index or working tree | cache invalidation, `repoChanged` event |
| `kind` | `"read"` \| `"mutate"` \| `"remote"`, derived from the two flags | the read-slot limiter |

Constructors: `readCommand`, `mutateCommand`, `remoteCommand`. Every command in the catalog
(`read.ts`, `local-mutations.ts`, `remote.ts`) returns one of these, so the flags can never be forgotten.

## 1.3 The runner contract

`interfaces/git-runner.ts`

```ts
interface GitRunner  { info; run(request: GitRunRequest, signal?): GitProcess }
interface GitProcess { stdout: AsyncIterable<Uint8Array>; stderr: AsyncIterable<Uint8Array>;
                       exit: Promise<{code}>; kill(): void }
interface TextCodec  { decode(bytes, encoding): string; encode(text, encoding): Uint8Array }
```

- The runner returns **raw bytes**. Decoding is core's job (`TextCodec`), so the repo's configured
  `i18n.commitEncoding` can be honoured. `TextCodec` is injected because some runtimes (Hermes) have no
  full `TextDecoder`. Desktop uses an iconv-based codec (`packages/node/src/iconv-text-codec.ts`).
- `InteractiveHooks.onCredentialPrompt` is how a command that may prompt (fetch/pull/push/clone) gets its
  username/password answered (see 1.7).

## 1.4 The real runner: `NodeGitRunner`

`packages/node/src/node-git-runner.ts`

- `spawn(gitPath, argv, { cwd, env, signal })` — **no shell**, so there is no quoting or injection class.
- Environment applied to every process:
  - `LC_ALL=C`, `LANGUAGE=` — output is never localized, so parsers can rely on fixed English/porcelain text.
  - `GIT_TERMINAL_PROMPT=0` — git never blocks on a terminal prompt nobody can answer.
  - `GIT_EDITOR=true` unless the caller supplied one — merge/revert/reword accept git's default message
    instead of hanging on `vi`.
- `stdin` bytes (when given) are written and the pipe closed; otherwise stdin is closed at once.
- `kill()` kills only the immediate child (a known limitation, commented in the file).
- `discoverGit()` (`packages/node/src/git-discovery.ts`) finds the executable and its version at startup;
  `create-services.ts` throws a clear error when git is missing (docs state git ≥ 2.43).
- Desktop wraps the runner in `LoggingGitRunner` (`apps/desktop/src/main/command-log.ts`), so the Git
  Command Log window shows exactly what ran, with redaction (1.8).

## 1.5 Running a command: `runGit`

`git/execution.ts`

1. `runner.run({ argv, cwd, env, stdin, interactive }, signal)`.
2. Reads stdout and stderr **concurrently** (`Promise.all`) so neither pipe can fill and stall git.
3. `onStderr` (optional) is called per chunk while the process runs — this is how `fetch`/`push`
   progress ("Writing objects: 62%") reaches the UI live.
4. Waits for exit, decodes both streams with the repo encoding.
5. A non-zero exit code throws `GitError { exitCode, redactedArgv, stderr }` **unless** the caller listed
   it in `acceptExitCodes`. This is used all over `GitModule`, because for git some non-zero exits are
   answers, not failures:

   | Command | Accepted code | Meaning |
   |---------|---------------|---------|
   | `rev-parse --abbrev-ref HEAD` | 128 | no commits yet (unborn branch) |
   | `merge-base` | 1 | no common ancestor |
   | `notes show` | 1 | commit has no note |
   | `bisect log` | 1 | not bisecting |
   | `am --show-current-patch=diff` | 1, 128 | no `git am` in progress |
   | `diff --no-index` | 1 | files differ (the normal case) |
   | `git grep` | 1 | no match |
   | `config -f .gitmodules` | 0, 1, 128 | no `.gitmodules` |

`CommandCache` (same file) is a `Map` keyed by `cwd + NUL + argv.join(NUL)`; `GitModule.runCached` fills
it for read commands and `GitModule.execute` clears it after **any** command with `changesRepoState`.

## 1.6 `GitModule`: concurrency, locks, state

`git/module.ts` — one instance per repository working directory (a submodule gets its own).

**Read slots.** Opening a repository fires 30+ reads at once (history, refs, status, overview probes).
`ReadSlots` is a FIFO semaphore (`MAX_CONCURRENT_READS = 8`). Only `kind === "read"` commands wait; a
user's own mutation or a network operation never queues behind background reads. The comment records the
reason: run all at once on a big repository they fight for CPU/disk and the history, which the user is
waiting for, finishes *last*.

**No optional locks.** Reads run with `GIT_OPTIONAL_LOCKS=0` (same as `git --no-optional-locks`), so a
background `status`/`diff` cannot hold `index.lock` and make the user's own commit fail with
"Unable to create index.lock". `commands.status` additionally accepts `noOptionalLocks` and puts the flag
*before* the subcommand because it is a global option.

**Streamed log.** `openLogStream()` starts `git log` without `--max-count`/`--skip` and returns a
`GitLogStream` (chapter 2). It deliberately bypasses the read slots: between pages it sits idle, blocked
on its own stdout pipe.

**Repository state without file access.** `getState()` decides clean / merging / cherry-picking /
reverting / rebasing / bisecting / applying-mailbox using **plumbing only**, so `GitModule` needs no
filesystem dependency:

- `git cat-file --batch-check` with `MERGE_HEAD`, `CHERRY_PICK_HEAD`, `REVERT_HEAD`, `REBASE_HEAD` on
  stdin — one process answers all four (it used to be one spawn each, ~60 ms apiece on a large repo).
  A line ending in ` missing` means the pseudo-ref does not exist.
- `git bisect log` exit code (refs/bisect/* do not exist until the first mark).
- `git am --show-current-patch=diff` exit code.
- If a state has conflicts, `ls-files --stage -z` is parsed: any entry at stage 1/2/3 is a conflict
  (base / ours / theirs).

Known gap noted in code: rebase step/total counts live in `.git/rebase-merge/` and default to 0 here.

**Other reads** exposed as methods: refs, branch tracking, ahead/behind (`rev-parse --left-right --count
upstream...branch`), `branch --contains`, `for-each-ref --contains`, `describe`, stash list, reflog,
status, diff (`--name-status -M -z`, `--numstat -M -z`, per-file patch), blame (`--porcelain`), `ls-tree`,
`show <rev>:<path>`, config (`--list -z --show-origin`), remotes (`remote -v` + `remote.<n>.color`),
submodules, worktrees, `rev-parse --git-dir` / `--is-bare-repository`.

## 1.7 Credentials: the askpass bridge

`packages/node/src/askpass-bridge.ts`, `apps/desktop/src/main/credential-bridge.ts`

When a command passes `interactive.onCredentialPrompt`:

1. A one-shot TCP server starts on `127.0.0.1:<random port>`.
2. A tiny Node helper script is written to a temp dir (`.cmd` wrapper on Windows).
3. `GIT_ASKPASS` and `GITEXT_ASKPASS_PORT` are set in the child's environment.
4. Git runs the helper once per prompt; the helper sends the prompt text to the server and prints the
   answer on stdout. If the user cancels, the server closes with no data and the helper exits 1, which
   git reports as a normal auth failure — it never hangs.
5. In desktop, `CredentialBridge.prompt()` first checks the `SecureStore` for a remembered answer, else
   publishes a `credentialPrompt` event to the renderer's modal and waits for `answerCredentialPrompt`.
6. Temp files and the server are removed on process exit.

The bridge is skipped entirely when no hook is given, to avoid the temp-file/server cost on every command.

## 1.8 What is redacted

`log/redact.ts`: `redactArgv` strips `user:pass@` from URLs and replaces values of
`--token=/--password=/--auth=` flags; `redactUrlsInText` does the same inside command output (which
echoes remote URLs). `GitError` carries only `redactedArgv`. The `LogContext` type is an allow-list
(repo id, command kind, exit code, duration …); commit messages, author emails, diffs and credentials are
not allowed in logs (convention §13).

## 1.9 Operations: how a mutation runs

Reads go through `GitRepository`; **all mutating and remote commands go through `OperationService`**
(`services/operation-service.ts`):

1. Creates an `AbortController` per command and tracks it in a `Set`, so "Stop" (`cancelRunning()`)
   aborts everything in flight. A caller's own signal is chained to it.
2. Calls `repository.execute(command, sink, signal, interactive)`.
3. `CliGitRepository.execute` returns `OperationResult { kind: succeeded | failed | cancelled, stdout,
   stderr, exitCode }`. A cancelled command is **not** an error; `rejectOnAbort` settles as soon as the
   signal fires, even if a child process (hook, ssh helper) still holds the pipes.
4. If `command.changesRepoState` and the result succeeded, `RepoChangedBus.notify(repoId, "operation")`
   fires. `notifyOnFailure` extends that to a failed merge/rebase/cherry-pick/revert/am: git exits
   non-zero for a normal conflict, yet the repo *did* change (MERGE_HEAD, dirty index) and the UI must
   refetch to show the conflict panel.
5. Progress text emitted during the run is re-published as `OperationProgressEvent`.

The bus is what makes the UI refresh — see chapter 5.

## 1.10 Commit-graph file (a speed-up)

`services/commit-graph.ts`, `commands.writeCommitGraph()` (`git commit-graph write --reachable
--no-progress`). `git log --topo-order` must sort the whole history before printing a line unless the
commit-graph file exists. `ensureCommitGraph` writes it in the background when it is missing or older
than 24 h, unless the user set `core.commitGraph=false`. It is flagged as a *read* (adds only a cache
file; no refs or history change), so it fires no repo-changed event. Reported effect: ~15× faster on a
70k-commit repo. Both desktop and VS Code call it.
