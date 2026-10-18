# 2. Reading commits, authors, dates, parents and refs

How GitExt "checks" a commit: which git command it runs, the exact output format, how the text is parsed
into a `GitRevision`, and where author, committer, dates, parents and decorations come from.

## 2.1 The `git log` command

`packages/core/src/git/commands/read.ts` → `log(options)`. The real argv for "all branches, topo order"
(captured by running the function against a test repository):

```
git -c core.quotepath=false log \
    --pretty=format:%H%n%T%n%P%n%at%n%ct%n%aN%n%aE%n%cN%n%cE%n%B \
    -z --topo-order --all
```

| Piece | Why |
|-------|-----|
| `-c core.quotepath=false` | non-ASCII file names are not escaped in diffs |
| `--pretty=format:` + fixed format | one stable machine format (below) |
| `-z` | records end with **NUL**, not newline, because commit bodies contain newlines |
| `--topo-order` | children always before parents — **required by the graph layout** |
| `--all` / revisions | from the filter (2.6) |
| no `--max-count`/`--skip` on the streamed path | the stream decides how much to read (2.4) |

`LC_ALL=C` and no color come from the runner (chapter 1), so output never varies by locale.

`--topo-order` is only left out for `--walk-reflogs` (git refuses the combination); the reflog is already
a linear newest-first list, and the grid then draws no graph.

## 2.2 The record format (`git/formats.ts`)

```
LOG_RECORD_FORMAT = %H %T %P %at %ct %aN %aE %cN %cE  (joined with %n)  then %n %B
```

| Line | Placeholder | Becomes |
|------|-------------|---------|
| 1 | `%H` | `objectId` (full hash) |
| 2 | `%T` | `treeId` |
| 3 | `%P` | `parentIds` (space separated; empty line = root commit) |
| 4 | `%at` | `authorUnixTime` (**author** date, unix seconds) |
| 5 | `%ct` | `commitUnixTime` (**committer** date) |
| 6 | `%aN` | `author` name — `%aN` (capital N) **honours `.mailmap`** |
| 7 | `%aE` | `authorEmail` — `%aE`, also mailmap-aware |
| 8 | `%cN` | `committer` name |
| 9 | `%cE` | `committerEmail` |
| 10… | `%B` | raw body: subject on line 10, the rest of the message after it |

`LOG_RECORD_HEADER_FIELD_COUNT = 9` is the number of header lines before the body. The commands and the
parsers share these constants, "so the two can never drift apart".

What is **deliberately not** in the format:

- **Refs (`%D`)** — decorated names are not a stable machine format. They come from a separate
  `for-each-ref` and are joined by id (2.5).
- **Notes** — most commits have none. `getRevision(id)` runs `git notes show <id>` only when one commit
  is opened (exit code 1 = no note = `""`).

Stashes use `STASH_RECORD_FORMAT = "%gd%n" + LOG_RECORD_FORMAT` (`git stash list -z`), so a stash parses
like a commit with a `stash@{N}` selector in front.

## 2.3 Parsing: `parseLogRecord` (`git/parsers/log.ts`)

Pure functions; they receive **already decoded text**.

1. Split on NUL into records (a trailing empty piece is dropped).
2. `record.split("\n")`; fewer than 9 lines → truncated/malformed → record skipped (`undefined`).
3. `tryParseObjectId(line 0)` — must be 40 or 64 lowercase hex chars, else the record is skipped.
   Parents: empty string → `[]`, else `split(" ")` with `parseObjectId` (throws on a bad id).
4. Numbers: `Number.parseInt(x, 10) || 0`. **A date of `0` means "unset"** (the original app used a
   `DateTime.MaxValue` sentinel; GitExt uses `0` and `getAuthorDate()` returns `undefined` for it).
5. Empty author/committer strings become `undefined`.
6. Body: the lines after the header. `%B` ends with a blank line git adds; exactly one trailing blank is
   trimmed. `subject = bodyLines[0]`. `hasMultiLineMessage = bodyLines.length > 1`; the full `body` string
   is stored **only** when the message has more than one line (memory optimization taken from the
   original; `getRevisionBody()` falls back to the subject).
7. `refs: []`, `notes: undefined`, `isAutostash: false` — filled later or left empty.

### The resulting `GitRevision` (`domain/models/revision.ts`)

```
objectId, refs[], parentIds[]|undefined, treeId,
author, authorEmail, authorUnixTime, committer, committerEmail, commitUnixTime,
subject, body|undefined, hasMultiLineMessage, isBodyTruncated?, notes, isAutostash, reflogSelector
```

Author and committer are kept **separately** with their own date — a rebased or cherry-picked commit
shows the original author date in the grid (`authorUnixTime`) while `commitUnixTime` is when it was
applied. The grid's Date column uses `authorUnixTime`; the commit-details panel shows both.

Artificial rows use sentinel ids (`primitives.ts`): `WORK_TREE_ID` = 40×`1`, `INDEX_ID` = 40×`2`,
`COMBINED_DIFF_ID` = 40×`3`, `ZERO_OBJECT_ID` = 40×`0` (never passed to git).

### Body previews

A page of 6000 rows used to be ~17 MB, 11 MB of it full messages. `previewRevisionBody` cuts each body to
8 lines / 800 characters and flags `isBodyTruncated`. `RevisionService` does this per row **once** (a
`WeakMap`), so a row sent twice is the same object (this makes later comparison instant, 5.6). The full
message is fetched only for the selected commit.

## 2.4 Streaming: `GitLogStream` (`git/log-stream.ts`)

Paging with `--skip` starts a new `git log` for every page, and with `--topo-order` git must sort the
whole history before printing anything, so each "load more" paid for a full walk again (≈80 ms at 20k
commits, ≈0.9 s at 200k, whatever the page size). Instead:

- `GitModule.openLogStream(options)` spawns **one** `git log` with no paging flags and wraps its process.
- `read(count)` pulls bytes from stdout until `count` records are parsed. Between pages nothing reads, the
  pipe fills and git blocks — costing nothing until the next page.
- **Chunk boundaries:** `consume()` finds the last NUL in a chunk, decodes everything up to it in one
  piece (a multi-byte character can only be split *inside* a record, never at a record boundary) and keeps
  the tail in `pending`.
- **Queue:** reads run one after another so two pages never interleave.
- **stderr** is drained from the start so git can never block on a full stderr pipe.
- On EOF it parses a last unterminated record, awaits `exit`, and throws `GitError` unless exit is 0 or
  the stream was closed by us (`kill()` is not a failure).
- `close()` kills git and ends the iterator.

`RevisionService` keeps up to `MAX_OPEN_QUERIES = 3` open streams (LRU), keyed by the filter minus
`maxCount`. Any repo event except `worktree` closes all of them (the history may have changed).

Measured effect (`docs/review/2026-10-15-history-paging-graph-performance-review.md`): desktop paging to
50k rows 36.0 s → 2.4 s; last page 1,789 ms → 46 ms.

## 2.5 Refs: where branch/tag labels come from

`commands.getRefs()` → `git for-each-ref --format=<REF_FORMAT> refs/heads/ refs/remotes/ refs/tags/`

```
REF_FORMAT = %(if)%(*objectname)%(then)%(*objectname)%(else)%(objectname)%(end) <TAB> %(refname)
```

For an **annotated tag**, `%(objectname)` is the tag object, not the commit. `%(*objectname)` is the
peeled commit id, so the format prefers it. The result is "the id a history grid decorates".

`parseForEachRefOutput` → `createGitRef(objectId, completeName, remote)`:

| `completeName` prefix | `kind` |
|-----------------------|--------|
| `refs/heads/` | `head` |
| `refs/remotes/<remote>/…` | `remote` (remote name = first path segment) |
| `refs/tags/` | `tag` |
| `refs/stash` | `stash` |
| `refs/bisect/good` / `bad` / other | `bisect-good` / `bisect-bad` / `bisect` |

`name` is the short display name; `isDereference` marks a `^{}` entry. The join happens **in the app
layer**, by object id:

- Desktop `browse-window.tsx` → `groupRefsByObject(refs)` → `Map<objectId, GitRef[]>`, skipping
  dereference entries.
- VS Code `host/services/view-models.ts` → `groupRefsByCommit(refs)`: also handles peeled tags
  explicitly, then `toGridRefs` orders them: checked-out branch first (carries the HEAD badge), then
  locals, remotes, tags, stashes; hides `origin/HEAD` and `^{}`.

Because refs are read separately from the log, **the log stream does not need re-reading when only a ref
moves**, and the ref read is always fresh (`getRefs` is not cached: "refs also change through git run
outside this app").

`findHeadObjectId(refs, currentBranch)` finds the checked-out commit from the ref list. The page's own
`rev-parse --verify --quiet HEAD^{commit}` (`RevisionService.resolveHead`) is preferred because it is
correct on a **detached HEAD**, where no branch ref names the commit.

Branch **family** (`features/graph/branch-family.ts`): `main|master`, `develop|dev`, `feature/`,
`release/`, `hotfix/`, `bugfix|fix/`, `chore/`, `refactor/`, `docs/` — used for badge and (intended) lane
color; see finding F1 in chapter 7.

## 2.6 Filters → `git log` arguments

`features/revision-filter/filter.ts`: `buildLogOptionsFromFilter(filter)`:

| Filter field | git argument |
|--------------|--------------|
| `revisions[]` | passed as-is (branches, `a..b`, `--walk-reflogs`) |
| `allBranches` | `--all` |
| `author` / `committer` | `--author=…` / `--committer=…` |
| `messagePattern` | `--grep=…` |
| `diffContainsPattern` | `-G…` (pickaxe on the diff) |
| `since` / `until` | `--since=` / `--until=` (ISO 8601) |
| `showMerges: false` | `--no-merges` |
| `firstParentOnly` | `--first-parent` |
| `paths[]` | `-- <paths>` (always after `--`) |
| `follow` (one path only) | `--follow` |
| `maxCount` | not part of the stream key; the page asks for it |

**Searching by author** therefore means `git log --author=<regex>`: git does the matching (on name and
email, case-sensitive by default) and the app just re-reads the history. The grid's own quick-find
(`findNext` in `revision-grid.tsx`) is a separate client-side scan over loaded rows (subject, author, id).

The desktop mapping is `toRevisionFilter` in `browse-window.tsx`; the VS Code twin is
`host/services/revision-request.ts`, which also validates untrusted webview input: a branch word starting
with `-` is refused (it would become a `git log` option such as `--output=…`), a path must stay inside
the repository, dates must be `YYYY-MM-DD`.

`locate(filter, id, searchLimit)` uses `git rev-list` (ids only; with a commit-graph ~10× cheaper than
`log`) to find a commit's position, so the "jump to HEAD" loads the right number of rows in one read.
VS Code caps the search at 50 000.

## 2.7 Commit details (the panel under the grid)

`services/repository-info-service.ts` → `getCommitDetails(objectId)` runs three reads in parallel:

- `getRevision` — `log --max-count=1 <id>` + `notes show` (full body and notes),
- `describe --tags <id>`,
- `getRefsContaining` — **one** `for-each-ref --contains <id>` over heads, remotes and tags (it replaced
  `branch -a --contains` + `tag --contains`, two history walks, the slowest part of selecting a commit).

Result: local branches, remote branches (without `*/HEAD`), tags. Changed files for a commit come from
`diff --name-status -M -z` + `diff --numstat -M -z` against the first parent (`<id>^`), falling back to the
**empty tree** (`4b825dc6…`) for a root commit; a merge can be diffed against any chosen parent.

## 2.8 Author identity and avatars

`features/avatars/avatar-sources.ts` — pure functions, no network inside core. For a commit email the UI
tries, in order, until an `<img>` loads:

1. GitHub noreply address (`<id>+<login>@users.noreply.github.com` or legacy `<login>@…`) → the account's
   avatar URL.
2. Otherwise GitHub's email lookup `avatars.githubusercontent.com/u/e?email=…` (a 420 px result is GitHub's
   generated identicon and is rejected: `isGithubIdenticon`).
3. Gravatar: `md5(lowercase(trim(email)))` with `d=404`, so a missing Gravatar is detectable. MD5 is
   hand-implemented (`md5.ts`) because Web Crypto has no MD5 and core may not import Node.
4. Initials avatar when everything fails or there is no email.

Because the commit email is sent to GitHub/Gravatar as an image URL, avatars are an outbound request that
leaks emails; the code has no opt-out in core (UI settings not reviewed here).

## 2.9 Working-tree status (the two "uncommitted" rows)

`commands.status()` → `git status --porcelain=2 -z --untracked-files=all` (with
`--no-optional-locks` for background reads). `parseStatusPorcelainV2`:

- Records are NUL-separated; a **rename/copy record (`2`) is followed by a second NUL token** carrying
  the original path.
- `1`/`2` records: `XY` staged/worktree codes. `X≠.` emits an entry with `staged: "index"`; `Y≠.` emits a
  second one with `staged: "work-tree"` — **a file changed in both places yields two entries**.
- Flags per code: `M|T` changed, `A` new, `D` deleted, `R` renamed, `C` copied. Rename percentage from
  `R100`. Submodule field `S<c><m><u>` → `isSubmodule`, `isDirty`.
- `u` unmerged; `?` untracked; `!` ignored.
- Paths contain spaces, so only a fixed number of leading fields (8, or 9 for renames, 10 for unmerged)
  are split off and the rest is the path.

The grid shows "Uncommitted changes" for entries with `staged !== "index"` and "Staged changes" for
`staged === "index"`; counts are entries, so a file in both places counts in both rows. They are inserted
directly above the HEAD commit (chapter 4).

`StatusMonitorService` throttles refreshes to a 30 s minimum unless forced; the desktop's `getStatus`
forces one.
