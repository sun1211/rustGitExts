# 6. Git functionality catalog

What the product can do with git, grouped by area, with the core function that builds the argv, the
service that runs it, and notable behaviour. Reads are in `git/commands/read.ts`, local mutations in
`local-mutations.ts`, network commands in `remote.ts`. All run through `GitCommand` (chapter 1), so each
carries `changesRepoState` / `accessesRemote` flags.

Legend: **R** read, **M** local mutation (fires `repoChanged`), **N** network (credentials + progress).

## 6.1 History and inspection

| Function | git | Kind | Notes |
|----------|-----|------|-------|
| Commit list | `log -z --pretty=format:… --topo-order` | R | streamed; chapter 2 |
| Commit ids / position | `rev-list --topo-order` | R | `locate`, jump to HEAD |
| One commit + notes | `log --max-count=1 <id>`, `notes show` | R | full body |
| Describe | `describe [--tags]` | R | "described as" in the details panel |
| Branches/tags containing a commit | `for-each-ref --contains` | R | one process |
| Merge base | `merge-base` | R | exit 1 = none |
| Refs | `for-each-ref` with peeled tag ids | R | not cached |
| Ahead / behind | `for-each-ref … %(upstream:track,nobracket)`, `rev-parse --left-right --count` | R | toolbar badges |
| Reflog | `reflog show -z --format=%H %gd: %gs` | R | full hash (default output abbreviates) |
| Stash list | `stash list -z --pretty=format:%gd%n…` | R | parsed like commits |
| Blame | `blame --porcelain [<rev>] -- <path>` | R | `parseBlamePorcelain` |
| File history | `log --follow -- <one path>` | R | needs exactly one path |
| File at revision | `show <rev>:<path>`; tree `ls-tree -z [-r]` | R | file-tree tab |
| Object content | `cat-file -p <id>` | R | |
| Text search | `grep -n -I -z [-i] <pattern> [rev]` | R | exit 1 = no match |
| Remotes | `remote -v` + `config remote.<n>.color` | R | per-remote label color |
| Submodules | `submodule status --recursive` + `.gitmodules` urls | R | |
| Worktrees | `worktree list --porcelain -z` | R | |
| Config | `config --list -z --show-origin [--scope]` | R | layered view |
| Repo validity | `rev-parse --git-dir`, `--is-bare-repository` | R | |
| Version | `--version` | R | min 2.43 |

## 6.2 Working tree, index and diff

| Function | git | Kind |
|----------|-----|------|
| Status | `status --porcelain=2 -z --untracked-files=all` | R |
| Diff file list | `diff --name-status -M -z [--cached] [a] [b]` | R |
| Line counts | `diff --numstat -M -z` | R |
| One-file patch | `diff [-U<n>] [-w|-b|--ignore-space-at-eol] [--cached] a b -- <path>` | R |
| Untracked file diff | `diff --no-index /dev/null <path>` (exit 1 accepted) | R |
| Stage / unstage | `add -- <paths>`, `restore --staged -- <paths>` | M |
| Stage / unstage lines | a patch built by the UI → temp file → `apply [--cached] [--reverse]` | M |
| Discard changes | `checkout [<rev>] -- <paths>` | M |
| Stop tracking | `rm --cached -- <path>` | M |
| assume-unchanged / skip-worktree | `update-index --[no-]assume-unchanged / --[no-]skip-worktree` | M |
| Difftool | `difftool --no-prompt [--cached] [revs] [-- path]` (with `-c` overrides) | R-flagged |

## 6.3 Commit

`commands.commit(options)` — `git commit [--amend] [--no-verify] [--signoff] [--author=…] [--[no-]gpg-sign[=key]]
[--allow-empty] [--reset-author] -F <file>`.

- **The message is always passed with `-F <file>`, never `-m`** — avoids argument-length and quoting issues.
  Desktop's `service-map.ts#commit` writes the message to a temp `COMMIT_EDITMSG` (`mkdtemp`) and passes its
  path (`core` has no filesystem).
- `--no-verify` only if the user chose it (hooks run by default). `--reset-author` only with `--amend`.
- `CommitService.commit` guards: (1) `canCommit(state)` — refuse while there are unresolved conflicts;
  (2) refuse an empty (whitespace-only) message unless `allowEmptyMessage`; then (3) run through
  `OperationService` (fires `repoChanged`).
- Fixup / squash / reword-fixup: `commit --fixup=<rev>`, `--squash=<rev>`, `--fixup=amend:<rev>` with
  `--no-edit` (later folded by `rebase --autosquash`).
- Author identity comes from git config (`user.name`/`user.email`); `--author` overrides per commit.

## 6.4 Branches, tags, checkout

| Function | git |
|----------|-----|
| Create branch | `branch [-f] <name> <start>` or `checkout -b <name> <start>` |
| Orphan branch | `checkout --orphan` |
| Rename / delete | `branch -m`, `branch --delete [--force] [--remotes] <names>` |
| Checkout branch | `checkout [--merge|--force] [-b|-B <new>] [--track] <name>` |
| Checkout revision (detached) | `checkout [--merge|--force] <rev>` |
| Create tag | `tag [-f] [-a | -s | -u <key>] <name> <id>` |
| Delete tag | `tag -d <names>` |

**Local-changes action** (`LocalChangesAction`: `dont-change | merge | reset | stash`):
`merge` → `--merge`, `reset` → `--force`, and `stash` is implemented in `CheckoutService.withStash`
because git has no such flag: if the tree is dirty → `stash push`; checkout; `stash pop`. If the pop
conflicts, **git keeps the stash entry**, nothing is lost, and the pop's failure becomes the operation's
result so the UI shows a conflict to resolve. A clean tree skips the stash.

## 6.5 Merge, rebase, cherry-pick, revert, bisect, conflicts

| Function | git |
|----------|-----|
| Merge | `merge [--no-ff] [--squash] [--no-commit] [-s <strategy>] [--allow-unrelated-histories] [--log=n] [-F file] <branch>`; abort/continue |
| Rebase | `rebase [--ignore-date] [-i --autosquash] [--rebase-merges] [--update-refs] [--autostash] [--onto …]`; continue/skip/abort/edit-todo |
| Interactive rebase editor | the arranged todo list is a temp file; git is told `-c sequence.editor=cp '<file>'` so the user's list replaces git's own (path single-quote-escaped for git's shell splitting) |
| Cherry-pick | `cherry-pick [--no-commit] [-x] [-m <n>] <id>`; abort |
| Revert | `revert [--no-commit] [-m <n>] <id>`; abort |
| `git am` | apply mailbox patch; continue/skip/abort |
| Bisect | `bisect start|good|bad|skip|reset` |
| Conflict listing | `ls-files --stage -z` → stage 1/2/3 = base/ours/theirs |
| Resolve | `mergetool`, take ours/theirs, `add`/`rm` per path |

`RepoState` (`clean | merging | rebasing | rebasing-interactive | cherry-picking | reverting | bisecting |
applying-mailbox`, each with `hasConflicts`) is detected by `GitModule.getState()` (chapter 1). A merge/
rebase/cherry-pick/revert that exits non-zero because of conflicts still fires `repoChanged`
(`notifyOnFailure`), so the conflict panel appears.

## 6.6 Remote operations

| Function | git | Notes |
|----------|-----|-------|
| Fetch | `fetch [--all] [--prune] [--prune-tags] [--tags|--no-tags] [--unshallow] --progress [remote [branch]]` | |
| Pull | `pull [--rebase|--no-rebase] [--autostash] … --progress <remote> [branch]`; "fetch only" strategy maps to `fetch` | |
| Push | `push [--force-with-lease|--force] [-u] --progress <remote> <from>[:<to>]` | |
| Push several | `push --progress <remote> <ref> <ref> …`; per-ref force; delete = `:refs/heads/<name>` | a `refs/…` name is not given another `refs/heads/` |
| Push all / tags | `push -u --all`, `push --tags`, `push <remote> tag <name>` | |
| Delete remote branch | `push <remote> :refs/heads/<name>` | |
| Clone | `clone -v [--bare] [--recurse-submodules] [--depth N] [--[no-]single-branch] [--no-checkout] [--branch B] <from> <to>` | runs in a throwaway engine in the target's parent |
| Remote CRUD | `remote add|remove|rename|set-url`, `remote prune` | local config edits |

All network commands take `--progress`, so git prints transfer progress even though stderr is a pipe; that
stderr stream is forwarded live (`onProgress`). They run with the askpass bridge when a hook is provided
(chapter 1.7).

## 6.7 Stash, reset, clean

- Stash: `stash push [-u] [-k] [-S] [-m msg] [-- files]`, apply, pop, drop, list.
- Reset: `reset --soft|--mixed|--hard|--keep|--merge [<commit>] [-- <path>]`.
- Clean: `clean [-d] [-x|-X] [--dry-run | -f] [-e <pattern>] -- <paths>`. **Defaults to a dry run**
  (`dryRun !== false` → `--dry-run`): the destructive form requires an explicit `dryRun: false`.

## 6.8 Repository tools

Submodules (`add`, `update --init --recursive [--remote]`, `deinit -f` + `rm -f`, `sync`), worktrees
(`add [-b]`, `remove [--force]`, `prune`), sparse checkout (`init`/`set`/`disable`/`list`), patches
(`format-patch`, `apply`/`apply --check`, `am`), `archive`, `gc`, `fsck`, `prune`, `init`, notes
(`notes add -f -F <file>`), config get/set/unset/remove-section, hooks, external tools and user scripts
(`ScriptsService` runs through `ProcessLauncher`), repo files (`.gitignore`, `.gitattributes`, `.mailmap`,
`info/exclude`, `config`) edited as plain files by the desktop main process.

## 6.9 Safety rules: where each one actually lives

Convention §11.4 says these are "in core, never bypassed by UI". What the code does:

| Rule | Enforced in code? |
|------|-------------------|
| Reads never take optional locks | **Yes**, `GitModule.execute` (`GIT_OPTIONAL_LOCKS=0`) |
| Commit refused with unresolved conflicts / empty message | **Yes**, `CommitService` |
| Auto-stash then pop; stash kept on conflict | **Yes**, `CheckoutService.withStash` |
| Push never forces unless asked; lease preferred | **Partly**: default is `none`; the type has `force-with-lease`; the push dialog decides the mode (`remote-dialogs.tsx`: `force ? "force" : forceWithLease ? "force-with-lease" : "none"`) |
| Clean previews first | **Partly**: command defaults to dry run; callers must do the preview-then-run |
| Delete branch: refuse current / worktree branch; unmerged needs force | **No**: `BranchService` states the caller (UI) enforces it |
| Reset hard / drop stash / discard need confirmation | **No** in services; confirmations are UI (`Confirmations` settings) |
| `RepoState` gates new operations | **Rule exists** (`canStartNewOperation`), used by the VS Code command layer; not by core services or the desktop renderer (git itself still refuses most) |
| Abort always available | **Yes** as a rule (`canAbortOperation` = state ≠ clean) and a command per operation |
| `--no-verify` only by user choice | **Yes**, off by default |
| Secrets not logged | **Yes**: `redactArgv`, `redactUrlsInText`, `GitError.redactedArgv` |
