# Phase 1: Core engine (`@gitext/core`, `@gitext/protocol`, `@gitext/react`)

**Goal:** all non-UI functionality that Phases 2–4 need lives in core, with ported tests. It includes the service protocol and base hooks, so the desktop app can start immediately. Later phases add their feature modules and services as their own cards (P3+).

**Gate:**
- `pnpm --filter @gitext/core test`, `test:browser`, and `test:hermes` are green.
- `test:integration` (the `git-repository.contract` suite on real git) is green on ubuntu/macOS/Windows.
- Every fixture in `packages/core/fixtures/MANIFEST.md` is consumed by a test.
- Coverage ≥ 85% lines for `domain`, `git`, and `features`.

**Waves (parallel groups):**
- **A** (after P0-06): P1-01, P1-04, P1-05, P1-06, P1-07, P1-08, P1-29, P1-32, P1-33, P1-34
- **B** (after P1-01/05/06): P1-02, P1-03, P1-09, P1-10, P1-11, P1-12, P1-13, P1-14, P1-15, P1-16, P1-17, P1-18, P1-19, P1-27, P1-28, P1-30, P1-31
- **C** (after the parsers and commands they use): P1-20 → P1-21, P1-22, P1-23, P1-24 (parallel) → P1-25 → P1-26
- **D** (after P1-25): P1-35, P1-36 → P1-37, P1-38, P1-39 (parallel) → P1-40 → P1-41, P1-42

**Test-porting rule for every card:** each listed C# test file is ported to the TS test path shown. Test cases keep their data. Snapshot tests use the fixtures from P0-11 (`packages/core/fixtures/**`). Put `// Original: <Class>.<Test>(<case>)` above each ported case.

---

## Domain (lane CORE-D)

### P1-01 · Domain primitives: ObjectId, brands, assertNever, RelativePath
- **Lane:** CORE-D · **Size:** S · **Agent fit:** any
- **Depends on:** P0-06 · **Unblocks:** P1-02, all parsers · **Parallel-safe with:** P1-04..08
- **Read first:** `$ORIG/src/app/GitExtensions.Extensibility/Git/ObjectId.cs`, `RelativePath.cs`; tests `$ORIG/tests/app/UnitTests/GitCommands.Tests/Git/ObjectIdTests.cs`.
- **Creates / modifies:** `packages/core/src/domain/{object-id.ts,relative-path.ts,assert-never.ts,brand.ts,index.ts}`, `packages/core/test/domain/{object-id,relative-path}.test.ts`; **Hot files touched:** `packages/core/package.json` exports (`./domain`).
- **Steps:**
  1. `ObjectId`: a branded string type, lowercase hex, with 40 chars (sha1) or 64 (sha256). Add `parseObjectId`, `isObjectId`, `tryParseObjectIdPrefix(text, start)`, `shortId(id, n=8)`, `ObjectId.workTree` / `ObjectId.index` artificial ids (ported constants `WorkTreeId`/`IndexId`/`CombinedDiffId`), and `isArtificial`.
  2. Equality is string equality. No classes (they're hard to serialize over the protocol).
  3. `RelativePath` is a branded POSIX path relative to the repo root: `toRelativePath`, `join`, `dirname`, `basename`.
  4. `assertNever(x): never` throws `Error("unexpected: " + JSON.stringify(x))`.
- **Acceptance:**
  - [ ] All `ObjectIdTests` cases ported (parse valid/invalid, prefix parse, artificial ids).
  - [ ] sha256 cases added.
- **Verify:** `pnpm --filter @gitext/core test -- domain`

### P1-02 · Domain models
- **Lane:** CORE-D · **Size:** L · **Agent fit:** any
- **Depends on:** P1-01 · **Unblocks:** parsers, GitModule · **Parallel-safe with:** P1-03, P1-09..19
- **Read first:**
  - `$ORIG/src/app/GitExtensions.Extensibility/Git/{GitRevision,GitItemStatus,GitItemStatusConverter,IGitRef,GitStash,GitWorktree,GitSubmoduleStatus,SubmoduleStatus,ConflictData,ConflictedFileData,GitBlame,CommitData,Remote,GitObjectType,ResetMode,UntrackedFilesMode,IgnoreSubmodulesMode,GitPullAction,GitSettingLevel,DiffBranchStatus,RevisionDiffKind,Patch}.cs`
  - `$ORIG/src/app/GitCommands/Git/{GitRef,GitRefName,GitItem,AheadBehindData,GitSubmoduleInfo}.cs`, `Gpg/{CommitStatus,TagStatus,GpgInfo}.cs`
  - tests: `GitCommands.Tests/Git/{GitRefTests,GitRefNameTests,GitStashTests}.cs`, `GitCommands.Tests/GitRevisionTests.cs`
- **Creates / modifies:** `packages/core/src/domain/models/*.ts` (one file per model, kebab-case), `packages/core/src/domain/models/index.ts`, and tests mirroring them.
- **Steps:**
  1. Readonly interfaces, and `as const` unions for all enums (`GitObjectType`, `ResetMode`, `UntrackedFilesMode`, `IgnoreSubmodulesMode`, `GitPullAction`, `SettingLevel`, `RevisionDiffKind`, `DiffBranchStatus`, `CommitSignatureStatus`, `TagSignatureStatus`, `SubmoduleStatusKind`).
  2. `GitRevision`: `id`, `treeId`, `parentIds`, `author`/`authorEmail`/`authorUnixTime`, `committer`/`committerEmail`/`commitUnixTime`, `subject`, `body` (lazy: `bodyLoaded` flag), `hasMultiLineMessage`, `refs`, `notes`, `reflogSelector`, `isArtificial`.
  3. `GitRef`: `completeName`, `name`, `kind` (`local` | `remote` | `tag` | `stash` | `head` | `notes` | `bisect` | `other`), `remote`, `objectId`, `isDereferenced` (`^{}`), `trackedRemote`/`mergeWith` (from config). Port the `GitRefName` helpers: `isRemoteHead`, `getRemoteName`, `getFullBranchName`, `getLocalBranchName`, and the `refs/…` prefix constants.
  4. `GitItemStatus`: path, oldPath, flags (`isTracked`, `isDeleted`, `isChanged`, `isNew`, `isRenamed`, `isCopied`, `isConflict`, `isSubmodule`, `isAssumeUnchanged`, `isSkipWorktree`, `isIgnored`, `isStatusOnly`, `isRangeDiff`), `staged` (`index` | `workTree` | `none` | `unset`), `renameCopyPercentage`, `diffStatus`, `submoduleStatus` (lazy). Port the `GitItemStatusConverter` code-letter mapping as pure functions.
  5. `RepoState`: a discriminated union (`clean` | `merging` | `rebasing{interactive,step,total,onto}` | `cherryPicking` | `reverting` | `bisecting` | `applyingPatch`), plus `hasConflicts`.
  6. The remaining models: `Remote{name,fetchUrls,pushUrls,…}`, `Stash{index,name,message}`, `Worktree{path,head,branch,isBare,isDetached,isLocked,prunable}`, `SubmoduleInfo`, `SubmoduleStatus`, `BlameLine`/`BlameCommit`, `Conflict{path,base,ours,theirs}`, `AheadBehind`, `GpgInfo`, `CommitData`.
- **Acceptance:**
  - [ ] Every model is readonly, with a one-line JSDoc and §7.1 comments on the non-obvious mappings.
  - [ ] GitRef/GitRefName/GitStash/GitRevision tests ported.
  - [ ] The status-letter conversion is tested for every letter.
- **Verify:** `pnpm --filter @gitext/core test -- domain/models`

### P1-03 · Domain rules: branch names, ref format, gating
- **Lane:** CORE-D · **Size:** M · **Agent fit:** any
- **Depends on:** P1-02 · **Unblocks:** P3-07, P3-08 · **Parallel-safe with:** P1-09..19
- **Read first:** `$ORIG/src/app/GitCommands/Git/{GitBranchNameNormaliser,GitBranchNameOptions,DetachedHeadParser}.cs`; tests `GitCommands.Tests/Git/{GitBranchNameNormaliserTest,GitBranchNameOptionsTest,DetachedHeadParserTests}.cs`; `git help check-ref-format` rules.
- **Creates / modifies:** `packages/core/src/domain/rules/{branch-name.ts,ref-format.ts,repo-state-gates.ts,user-value-guards.ts}` + tests.
- **Steps:**
  1. Port `normaliseBranchName(name, options)`, including the replacement-char option and every rule the C# covers.
  2. `validateRefName(name)` implements all `check-ref-format` rules and returns `{ ok } | { ok: false, reason }`.
  3. `repo-state-gates.ts`: `canCommit(state)`, `canCheckout(state)`, `canRebase(state)`, `canMerge(state)`, … as pure functions of `RepoState` + flags. Each rule comment names the original check (`Module.InTheMiddleOfConflictedMerge`).
  4. `user-value-guards.ts`: `assertNotOptionLike(value, what)` rejects `-…` for refs, remotes, and URLs (convention §11.1).
  5. `parseDetachedHead` ported from `DetachedHeadParser`.
- **Acceptance:**
  - [ ] All three C# test classes ported.
  - [ ] Every check-ref-format rule has a test.
- **Verify:** `pnpm --filter @gitext/core test -- domain/rules`

### P1-04 · Errors, log facade, redaction
- **Lane:** CORE-D · **Size:** S · **Agent fit:** any
- **Depends on:** P0-06 · **Unblocks:** everything · **Parallel-safe with:** P1-01, P1-05..08
- **Read first:** convention §10, §13; `$ORIG/src/app/GitCommands/Git/GitException.cs`, `$ORIG/src/app/GitExtensions.Extensibility/{ExecutionResult,ExternalOperationException,UserExternalOperationException}.cs`.
- **Creates / modifies:** `packages/core/src/errors/{errors.ts,describe-error.ts,index.ts}`, `packages/core/src/log/{log.ts,redact.ts,index.ts}` + tests.
- **Steps:**
  1. Define every error class in convention §10 (extending `Error` with `cause`). `GitError` carries `{ argvSummary, exitCode, stderr }`, with argv and stderr passed through `redact` on construction.
  2. `describeError(err) → { key, params }` returns stable i18n keys (`error.git.auth`, …).
  3. The `log` facade: `createLogger(sinks)`, levels, a flat context object with an allow-list type (`LogContext` = the union of the allowed keys only).
  4. `redact(text)` strips URL userinfo (`https://user:tok@` → `https://***@`), `Authorization:` headers, known token patterns (`ghp_`, `glpat-`, `xox`, 40-hex after `token`), and askpass tokens. It has a test per pattern.
- **Acceptance:**
  - [ ] Redaction tests cover ≥ 10 patterns.
  - [ ] A `LogContext` with a disallowed key fails type-check (a type test).
- **Verify:** `pnpm --filter @gitext/core test -- errors log`

### P1-05 · Capability interfaces + test fakes + contract-suite skeletons
- **Lane:** CORE-D · **Size:** M · **Agent fit:** any
- **Depends on:** P0-06 · **Unblocks:** P1-20, all services, all adapters · **Parallel-safe with:** P1-01..04
- **Read first:** architect §4.4 (the full interface sketch); `$ORIG/src/app/GitExtensions.Extensibility/{IExecutable,IProcess}.cs`; `$ORIG/tests/CommonTestUtils/{MockExecutable,MemorySettings,MemorySettingsCache}.cs`.
- **Creates / modifies:**
  - `packages/core/src/interfaces/*.ts`: `git-runner`, `text-codec`, `file-system`, `file-watcher`, `key-value-store`, `secure-store`, `http-client`, `process-launcher`, `pty-provider`, `credential-prompter`, `notifier`, `clock`, `log-sink`, `plugin-sandbox`
  - `packages/core/src/testing/fakes/{fake-git-runner.ts,memory-file-system.ts,memory-key-value-store.ts,memory-secure-store.ts,fake-clock.ts,fake-http-client.ts,fake-credential-prompter.ts}`
  - `packages/core/src/testing/contracts/{file-system,key-value-store,secure-store,file-watcher,git-runner}.contract.ts`
- **Steps:**
  1. Write the interfaces exactly as in architect §4.4. Add `GitRunRequest.interactive?: { askpass?: AskpassHandler; sequenceEditor?: EditorHandler }` for P4/P5.
  2. `FakeGitRunner`: register `(argvMatcher) → { stdout: Uint8Array | string[], stderr, exitCode, delayMs }`. It records calls, fails on an unexpected argv with a clear diff, and supports streaming chunks to test buffer boundaries. This is the counterpart of `MockExecutable`.
  3. Contract suites export `describeFileSystemContract(makeFs)`, … These are runner-agnostic functions using the Hermes-safe assertion subset (P0-07).
- **Acceptance:**
  - [ ] The memory fakes pass their own contract suites.
  - [ ] `FakeGitRunner` has tests for unmatched argv, chunking, and cancellation (`kill` on abort).
- **Verify:** `pnpm --filter @gitext/core test -- interfaces testing`

### P1-06 · ArgumentBuilder + quoting
- **Lane:** CORE-G · **Size:** M · **Agent fit:** any
- **Depends on:** P0-06 · **Unblocks:** P1-09..11 · **Parallel-safe with:** P1-01..05
- **Read first:** `$ORIG/src/app/GitExtensions.Extensibility/{ArgumentBuilder,ArgumentString}.cs`, `$ORIG/src/app/GitExtUtils/GitArgumentBuilder.cs` (search the tree), `$ORIG/src/app/GitCommands/ArgumentBuilderExtensions.cs`; tests `GitExtensions.Extensibility.Tests/ArgumentBuilderTests.cs`, `GitExtUtils.Tests/GitArgumentBuilderTests.cs`, `GitCommands.Tests/ArgumentBuilderExtensionsTests.cs`.
- **Creates / modifies:** `packages/core/src/git/args/{argument-builder.ts,git-argument-builder.ts,extensions.ts,index.ts}` + tests.
- **Steps:**
  1. **Build argv arrays, not a string.** The original builds a quoted command line for Windows `CreateProcess`. GitExt passes arrays to `spawn` without a shell, so quoting helpers become no-ops for argv. Keep `quote()` only for **display** (the command log). Add a §7.1 `// Why:` comment explaining this.
  2. API: `args()` returns a builder with `.add(value)`, `.addIf(cond, value)`, `.addOneOf(cond, a, b)`, `.addAll(values)`, `.addPaths(paths)` (inserts `--` once), `.build(): readonly string[]`. Empty or undefined values are skipped (original semantics).
  3. `gitArgs(command, { globalOptions })` prepends `-c` configs and global options before the subcommand (port `GitArgumentBuilder`'s configuration-item handling, including `core.quotepath=false`).
  4. Port the `ArgumentBuilderExtensions` helpers used by commands: `addUntrackedFiles(mode)`, `addIgnoreSubmodules(mode)`, `addResetMode(mode)`, `addPullAction(action)`, … as argv fragments.
- **Acceptance:**
  - [ ] All three C# test files ported, adapting the expected strings to arrays.
  - [ ] There's a test proving no argument is ever split on spaces.
- **Verify:** `pnpm --filter @gitext/core test -- git/args`

### P1-07 · Path utilities
- **Lane:** CORE-G · **Size:** S · **Agent fit:** any
- **Depends on:** P0-06 · **Parallel-safe with:** P1-06
- **Read first:** `$ORIG/src/app/GitCommands/{PathUtil,FullPathResolver,PathEqualityComparer}.cs`, `GitModule.GetPathForGitExecution/GetWindowsPath`, `$ORIG/src/app/GitUI/CommandsDialogs/Menus/CopyPathsToolStripMenuItem.cs`; tests `GitCommands.Tests/Helpers/PathUtilTest.cs`, `GitCommands.Tests/{FullPathResolverTests,PathEqualityComparerTests}.cs`.
- **Creates / modifies:** `packages/core/src/git/paths/{paths.ts,copy-path-formats.ts}` + tests.
- **Steps:**
  1. Pure string functions that take `platform: "win32" | "darwin" | "linux"` as a parameter (never read from globals): `toGitPath` (`\` → `/`), `toNativePath`, `normalize`, `isSubPath`, `pathEquals(a, b, caseInsensitive)`, `resolveFull(workingDir, rel)`.
  2. Copy-path formats: native, POSIX relative, Cygwin (`/cygdrive/c/…`), and WSL (`/mnt/c/…`).
- **Acceptance:**
  - [ ] All PathUtil/FullPathResolver/PathEqualityComparer cases ported and parameterized by platform.
- **Verify:** `pnpm --filter @gitext/core test -- git/paths`

### P1-08 · GitVersion + feature gates
- **Lane:** CORE-G · **Size:** S · **Agent fit:** any
- **Depends on:** P0-06 · **Parallel-safe with:** P1-06, P1-07
- **Read first:** `$ORIG/src/app/GitCommands/Git/GitVersion.cs` (all static versions, `LastSupportedVersion` 2.43.0, `LastRecommendedVersion` 2.53.0, and the `Supports*` properties).
- **Creates / modifies:** `packages/core/src/git/version/{git-version.ts,index.ts}` + tests, `fixtures/version/*.txt` (`git version 2.43.0.windows.1`, Apple Git, …).
- **Steps:**
  1. `parseGitVersion("git version 2.46.0.windows.1")` returns `{ major, minor, patch, build, raw }`.
  2. Port each `Supports*` flag to `gitFeatures(version)` returning a readonly record.
  3. `checkSupported(version)` returns `ok` | `belowSupported` | `belowRecommended`.
- **Acceptance:**
  - [ ] Parses Windows, Apple, and Homebrew version strings.
  - [ ] Every original feature flag is present.

---

## Commands (lane CORE-G)

Common rules for P1-09..11:

- Each function returns `GitCommand { argv, accessesRemote, changesRepoState, kind, displayName }`.
- The **argv must equal what the original produces**, apart from quoting (compare with the C# test expectations).
- Add a `// Original: Commands.X` tag above each function.
- One test per option combination.

### P1-09 · Command catalog A: read commands
- **Lane:** CORE-G · **Size:** M · **Agent fit:** any
- **Depends on:** P1-06, P1-02 · **Unblocks:** P1-20..24 · **Parallel-safe with:** P1-10, P1-11, the parsers
- **Read first:** `$ORIG/src/app/GitCommands/Git/{Commands.cs,Commands.Arguments.cs,Commands.GitCommand.cs,Commands.Execution.cs}`; `RevisionReader.BuildArguments` / `GetStashes`; `GitModule` methods that build read argv (search `new GitArgumentBuilder(` in GitModule.cs); tests `GitCommands.Tests/Git/{CommandsTests.cs,CommandsTests.GetSelectedBranch.cs}`, `Git/Commands/GitCommandHelpersTest.cs`.
- **Creates / modifies:** `packages/core/src/git/commands/{types.ts,read.ts,index.ts}` + `test/git/commands/read.test.ts`.
- **Steps:**
  1. `types.ts`: `GitCommand`, `CommandKind` (a union like `"log" | "status" | …`), `makeCommand()`.
  2. Read commands:
     - `log(filter options)`, which uses the Contract format + `-z` and `--topo-order`/`--author-date-order` (the filter-to-args part comes from P1-28)
     - `stashList`
     - `status({ untracked, ignoreSubmodules, noLocks })`, which uses `--porcelain=2 -z` (`Commands.GetAllChangedFiles`)
     - `forEachRef`, `showRef`, `lsTree({ recursive, full })`, `lsFilesStage`
     - `diffFiles({ first, second, mergeBase, untracked })`, `diffNameStatus`, `diffPatch({ context, ignoreWhitespace, wordDiff, combined, … })`, `rangeDiff`
     - `blamePorcelain`, `show`, `catFile`, `revParse`, `mergeBase`, `describe`, `revListCount`
     - `configList({ scope, showOrigin })` with `-z`, `configGet`
     - `remoteVerbose`, `worktreeListPorcelain`, `submoduleStatus`, `grep({ -z --null … })`
     - `reflog`, `version`, `getSelectedBranch` (`Commands.GetSelectedBranch`)
  3. All reads: `accessesRemote=false`, `changesRepoState=false`, and `globalOptions` including `--no-optional-locks` for background reads (a param).
- **Acceptance:**
  - [ ] Every original read builder has a TS twin with argv tests.
  - [ ] The `CommandsTests` read cases and `GetSelectedBranch` are ported.

### P1-10 · Command catalog B: local mutations
- **Lane:** CORE-G · **Size:** L · **Agent fit:** any
- **Depends on:** P1-06, P1-02 · **Parallel-safe with:** P1-09, P1-11
- **Read first:** `Commands.cs` / `Commands.Arguments.cs` (`CheckoutBranch`, `Checkout`, `Branch`, `CreateOrphan`, `RenameBranch`, `DeleteBranch`, `CreateTag`, `Reset`, `Clean`, `CleanSubmodules`, `Commit`, `CherryPick`, `Revert`, `MergeBranch`, `AbortMerge`, `ContinueMerge`, `Rebase` + `Commands.RebaseOptions.cs`, `ContinueRebase`, `SkipRebase`, `AbortRebase`, `EditTodoRebase`, `StartBisect`, `ContinueBisect`, `StopBisect`, `StashSave`, `UpdateRef`, `Remove`, `Resolved`, `ApplyDiffPatch`, `ApplyMailboxPatch`, `Abort`, `Skip`, `SetGitSetting`, `RemoveConfigSection`, `MergedBranches`), `ForcePushOptions.cs`, `CheckoutNewBranchMode.cs`, `CleanMode.cs`, `GitCreateTagArgs.cs`, `GitBisectOption.cs`; tests `CommandsTests.cs`, `CommandsTests.CreateTag.cs`, `CommandsTests.DeleteBranch.cs`, `Git/Commands/GitCheckoutBranchCmdTest.cs`, `Git/Tag/GitTagControllerTest.cs`.
- **Creates / modifies:** `packages/core/src/git/commands/{local.ts,rebase-options.ts,stash.ts,bisect.ts}` + tests.
- **Steps:**
  1. Port each function with the same option semantics. `changesRepoState=true` for all of them.
  2. Stash family: `stashSave({ message, keepIndex, includeUntracked, staged, paths })`, `stashApply(ref, { index })`, `stashPop`, `stashDrop`, `stashShow`.
  3. `commit(options)` takes `messageFile` (a path inside `.git`), `amend`, `signOff`, `author`, `noVerify`, `gpgSign`/`gpgKeyId`, `allowEmpty`, `resetAuthor`, `fixup`/`squash` targets.
  4. Tag creation covers lightweight / annotated / signed, with the message via `-F file` (GitCreateTagArgs + the TagOperation extensions).
- **Acceptance:**
  - [ ] Every listed C# test case is ported.
  - [ ] Each command has ≥ 1 test per option.

### P1-11 · Command catalog C: remote + repository commands
- **Lane:** CORE-G · **Size:** M · **Agent fit:** any
- **Depends on:** P1-06 · **Parallel-safe with:** P1-09, P1-10
- **Read first:** `Commands.Arguments.cs` (`Clone`, `Fetch`, `Pull`, `Push`, `PushAll`, `PushTag`, `PushMultiple`, `DeleteRemoteBranches`, `AddSubmodule`, `SubmoduleUpdate`, `SubmoduleSync`), `GitPushAction.cs`, `ForcePushOptions.cs`, `GitModule.FetchCmd/PullCmd/AddRemote/RemoveRemote/RenameRemote`, worktree/sparse calls in `$ORIG/src/app/GitUI/CommandsDialogs/{WorktreeDialog,FormSparseWorkingCopy}.cs`, `FormArchive.cs`, `FormFormatPatch.cs`, `FormVerify.cs` (fsck args), gc args in `FormBrowse` maintenance handlers.
- **Creates / modifies:** `packages/core/src/git/commands/{remote.ts,repository.ts}` + tests.
- **Steps:**
  1. Remote commands set `accessesRemote=true`. Push adds `--progress`, uses `--force-with-lease` when `ForcePushOptions.forceWithLease`, and handles `--set-upstream`, `--recurse-submodules=check|on-demand`, `--tags`, and `--follow-tags`.
  2. Repository commands: `remoteAdd`/`Remove`/`Rename`/`SetUrl`, `worktreeAdd`/`Remove`/`Prune`/`Lock`, `sparseCheckout{Init,Set,Disable}`, `archive({ format, prefix, output, treeish, paths })`, `formatPatch`, `am`, `gc({ aggressive, prune })`, `fsck({ lostFound, unreachable })`, `notesAdd`/`Edit`, `init({ bare, shared })`.
- **Acceptance:**
  - [ ] Push argv matches the original for each `GitPushAction`/`ForcePushOptions` combination.
  - [ ] The clone options are fully covered.

---

## Parsers (lane CORE-G)

Common rules:

- Parsers take `Uint8Array` or decoded `string` (per the card), are pure, and return readonly models.
- Streaming parsers take `AsyncIterable<Uint8Array>` and must handle records split across chunk boundaries (test with 1-byte chunks).

### P1-12 · Log parser (RevisionReader port)
- **Lane:** CORE-G · **Size:** L · **Agent fit:** any
- **Depends on:** P1-02, P0-11 · **Unblocks:** P1-38 · **Parallel-safe with:** P1-13..19
- **Read first:** `$ORIG/src/app/GitCommands/RevisionReader.cs` (all of it: `_fullFormat`, `NotesFormat`, `TryParseRevision`, subject/body split, `GetStashes`, `GetLogFormat`); tests `GitCommands.Tests/RevisionReaderTests.cs` + 12 `RevisionReaderTests.TryParseRevision_test_testName=*.verified.json`, `TestData/RevisionReader/`.
- **Creates / modifies:** `packages/core/src/git/parsers/log.ts`, `packages/core/src/git/log-format.ts` (the Contract format constant + notes marker), `packages/core/test/git/parsers/log.test.ts`.
- **Steps:**
  1. Constants: the exact format `%H%T%P%n%at%n%ct%n%aN%n%aE%n%cN%n%cE%n{reflog}%B{notes}`, `REFLOG_SELECTOR_FORMAT = "%gD%n"`, and `NOTES_PREFIX = "Νоtеʂ:"`. Add a §7.1 comment explaining the Unicode look-alike marker.
  2. `parseLogStream(chunks, { codec, commitEncoding, hasReflog, hasNotes, batchSize=500 })` yields batches. Records are NUL-separated (`-z`). The header is decoded as ASCII; name/email/body use `commitEncoding` via `TextCodec`.
  3. `parseLogRecord` handles: an empty commit, no subject, a subject starting with a newline, a vertical tab, multi-line bodies, notes present/empty, reflog selector present/empty, and path filters.
  4. `hasMultiLineMessage` and `subject` computed exactly as in the original.
  5. `parseStashList`.
- **Acceptance:**
  - [ ] All 12 snapshot cases produce the expected models (converted fixtures).
  - [ ] 1-byte chunking gives identical results.
  - [ ] The ISO-8859-1 scenario from `record-git` decodes correctly.
- **Verify:** `pnpm --filter @gitext/core test -- parsers/log`

### P1-13 · Status porcelain v2 + diff name-status parsers
- **Lane:** CORE-G · **Size:** M · **Agent fit:** any
- **Depends on:** P1-02, P0-11
- **Read first:** `$ORIG/src/app/GitCommands/Git/GetAllChangedFilesOutputParser.cs`, `GitItemStatusConverter.cs`, `$ORIG/src/app/GitCommands/Git/Status.cs`; tests `Git/GetAllChangedFilesOutputParserTest.cs` + ≈ 23 verified JSON files (`TestGetStatusChangedFilesFromString_*`, `GetDiffChangedFilesFromString_*`, `TestGetDefaultStatus`).
- **Creates / modifies:** `packages/core/src/git/parsers/{status-v2.ts,diff-name-status.ts}` + tests.
- **Steps:**
  1. Porcelain v2 `-z`: entry types `1` (ordinary), `2` (rename/copy, with the original path as the next NUL field), `u` (unmerged; all 7 XY conflict kinds), `?` (untracked), `!` (ignored), and `#` headers (`branch.oid`, `branch.head`, `branch.upstream`, `branch.ab`). Headers go into a separate `StatusHeader`.
  2. Map submodule field `S<c><m><u>` to `submoduleStatus` hints.
  3. Diff name-status `-z` parser (`GetDiffChangedFilesFromString`), including the rename percentage and the staged-status semantics per revision kind (work tree vs index).
  4. Spaces in file names are preserved (the original has explicit tests).
- **Acceptance:**
  - [ ] All ≈ 23 cases pass.
  - [ ] The branch headers are parsed.

### P1-14 · Refs + remotes parsers, filtered refs provider
- **Lane:** CORE-G · **Size:** M · **Agent fit:** any
- **Depends on:** P1-02
- **Read first:** the regexes at the top of `GitModule.cs` (`RefRegex`, `ShaRegex`, `RemoteVerboseLineRegex`), `GitModule.GetRefs/ParseRefs/GetRemotesAsync`, `$ORIG/src/app/GitExtensions.Extensibility/{RefsFilter.cs,Git/FilteredGitRefsProvider.cs}`, `$ORIG/src/app/GitCommands/Remotes/*.cs`; tests `Git/FilteredGitRefsProviderTests.cs`, `GitModuleTests_Remotes.cs`, `Remote/{GitHubRemoteParserTests,AzureDevOpsRemoteParserTests,GitHostingRemoteParserTests,ConfigFileRemoteSettingsManagerTests}.cs`.
- **Creates / modifies:** `packages/core/src/git/parsers/{refs.ts,remotes.ts}`, `packages/core/src/features/remotes/{remote-url-parsers.ts,refs-filter.ts}` + tests.
- **Steps:**
  1. Parse `for-each-ref --format` with NUL separators (the format is defined here as a constant) into `GitRef[]`. Handle dereferenced tags (`^{}`) and symbolic HEAD.
  2. Parse `remote -v` into a `Remote[]` map (fetch/push URLs).
  3. Remote URL parsers (GitHub, Azure DevOps, generic hosting) produce `{ host, owner, repo, protocol }` (SSH, HTTPS, `git@`, `ssh://`, Azure `v3`).
  4. `RefsFilter` flags and `filterRefs`.
- **Acceptance:**
  - [ ] The listed tests are ported.
  - [ ] Tag dereference and remote HEAD are covered.

### P1-15 · Tree, ls-files stage, worktree, submodule-status parsers
- **Lane:** CORE-G · **Size:** M · **Agent fit:** any
- **Depends on:** P1-02
- **Read first:** `$ORIG/src/app/GitCommands/Git/{GitTreeParser,SubmoduleHelpers,GitSubmoduleInfo}.cs`, `GitModule.GetWorktrees/GetSubmodulesInfo/GetSubmoduleStatus`, `$ORIG/src/app/GitCommands/Submodules/*`; tests `Git/{GitTreeParserTests,GitModuleWorktreeTests,SubmoduleHelpersTest}.cs`, `Submodules/SubmoduleStatusProviderTests.cs` (pure parts only).
- **Creates / modifies:** `packages/core/src/git/parsers/{tree.ts,worktrees.ts,submodules.ts,gitmodules-file.ts}` + tests.
- **Steps:**
  1. `ls-tree -z` and `ls-files --stage -z` produce `GitItem[]` (mode, type, id, name).
  2. `worktree list --porcelain` produces `Worktree[]`.
  3. `submodule status` and a `.gitmodules` (config format) parser produce `SubmoduleInfo[]`.
  4. `submodule summary` / diff of the submodule commit range produces the status (ahead/behind/dirty) inputs.
- **Acceptance:**
  - [ ] The listed tests are ported, plus the recorded submodule/worktree fixtures.

### P1-16 · Blame, describe, GPG parsers
- **Lane:** CORE-G · **Size:** M · **Agent fit:** any
- **Depends on:** P1-02
- **Read first:** `$ORIG/src/app/GitUI/UserControls/GitBlameParser.cs`, `$ORIG/src/app/GitExtensions.Extensibility/Git/GitBlame.cs`, `$ORIG/src/app/GitCommands/Git/{GitDescribeProvider,Gpg/*}.cs`; tests `Git/{GitBlameCommitTests,GitDescribeProviderTests}.cs`, `Git/Gpg/GitGpgControllerTests.cs`, `TestData/README.blame`, `GitUI.Tests/UserControls/BlameControlTests.cs` (the parse parts).
- **Creates / modifies:** `packages/core/src/git/parsers/{blame.ts,describe.ts,gpg.ts}` + tests.
- **Steps:**
  1. `blame --porcelain` produces `BlameLine[]` with shared `BlameCommit` objects (dedupe by id), `previous`, and filename.
  2. The `describe` output parser.
  3. GPG: parse `%G?`/`%GS`/`%GK` log output and `tag -v` output into `CommitSignatureStatus`/`TagSignatureStatus` + text.
- **Acceptance:**
  - [ ] `README.blame` parses to the expected snapshot.
  - [ ] All GPG status letters are mapped.

### P1-17 · Patch parser and patch builder (partial staging foundation)
- **Lane:** CORE-G · **Size:** L · **Agent fit:** any
- **Depends on:** P1-02, P0-11
- **Read first:** `$ORIG/src/app/GitCommands/Patches/{PatchManager,PatchProcessor}.cs`, `$ORIG/src/app/GitExtensions.Extensibility/Git/Patch.cs`; tests `Patches/{PatchProcessorTest,PatchTest}.cs` + 4 verified JSON + `Patches/testdata`; `Helpers/AutoCrlfExtensionsTests.cs` (+ 9 verified txt).
- **Creates / modifies:** `packages/core/src/features/patches/{parse-patch.ts,build-partial-patch.ts,autocrlf.ts,index.ts}` + tests.
- **Steps:**
  1. `parsePatches(text)` produces `Patch[]` (file headers, rename/copy/mode/binary, hunks with line types and numbers).
  2. `buildPartialPatch({ patch, selectedLines, mode: "stage" | "unstage" | "reset", isIndex })` ports `PatchManager.GetSelectedLinesAsPatch` and its reverse logic, including new/deleted files and "no newline at end of file".
  3. `applyAutoCrlf(text, autocrlf)`, ported from AutoCrlfExtensions.
  4. Encoding: the patch text is decoded/encoded through `TextCodec` with the file encoding (the tests for ASCII, Latin1, and UTF-8 exist in the original).
- **Acceptance:**
  - [ ] All PatchProcessor, Patch, and AutoCrlf cases pass.
  - [ ] Round-trip property test: for random line selections, the built patch applies with `git apply --check --cached` in integration (added to P1-26).

### P1-18 · Diff line model, line numbers, word highlight, ANSI
- **Lane:** CORE-F · **Size:** M · **Agent fit:** any
- **Depends on:** P1-02
- **Read first:** `$ORIG/src/app/GitUI/Editor/Diff/*.cs` (`DiffLineNumAnalyzer`, `DiffLineInfo`, `DiffLinesInfo`, `LinesMatcher`, `DiffHighlightService`, `CombinedDiffHighlightService`, `DifftasticHighlightService`, `GrepHighlightService`, `RangeDiffHighlightService`, `AnsiEscapeUtilities`); tests `GitUI.Tests/Editor/Diff/*.cs` + `Sample.diff`, `SampleCombined.diff`, `SampleDifftastic.diff`, `SampleGitWord.diff`, `diff_added_moved.diff`, `diff_removed_moved.diff`, `gaps.diff`, `AnsiTerminalColors.diff`.
- **Creates / modifies:** `packages/core/src/features/diff/{line-model.ts,line-numbers.ts,lines-matcher.ts,word-highlight.ts,ansi.ts,combined.ts,difftastic.ts,grep.ts,range-diff.ts,index.ts}` + tests.
- **Steps:**
  1. `analyzeDiffLines(text)` produces `DiffLine[]` (`{ type: header | hunk | context | added | removed | …, leftLineNo, rightLineNo }`), ported from DiffLineNumAnalyzer.
  2. `matchLines` + `wordHighlightRanges` (from LinesMatcher/DiffHighlightService) produce ranges for the renderer.
  3. ANSI: `parseAnsi(text)` produces `{ text, spans: { start, end, fg, bg, bold }[] }`, with colours as `AppColor` token names (not RGB).
  4. The combined, difftastic, grep, and range-diff variants.
- **Acceptance:**
  - [ ] All `Editor/Diff` tests ported with their sample files.
  - [ ] The renderer-agnostic output is JSON-serializable.

### P1-19 · Config, progress, reflog, misc parsers
- **Lane:** CORE-G · **Size:** M · **Agent fit:** any
- **Depends on:** P1-02
- **Read first:** `$ORIG/src/app/GitCommands/Config/{ConfigFile,ConfigSection,SettingKeyString}.cs`; tests `Config/ConfigFileTest.cs`, `Settings/ConfigSectionTests.cs`; `FormRemoteProcess`/`FormStatus` progress handling; `FormReflog.cs`.
- **Creates / modifies:** `packages/core/src/git/parsers/{config.ts,config-file.ts,progress.ts,reflog.ts,grep.ts}` + tests.
- **Steps:**
  1. `config --list -z --show-origin --show-scope` produces entries `{ scope, origin, key, value }`.
  2. The `ConfigFile` reader/writer for `.gitmodules`, `.git/config`, and `.gitconfig`, used for editing and for the remotes dialog. Port `ConfigFileTest` (sections, subsections, quoting, escapes, comments preserved on write).
  3. `parseProgress(line)` handles `Counting/Compressing/Receiving/Resolving/Writing objects: 42% (21/50)`, `remote: …`, and `\r` updates. It produces `{ stage, percent, done, total }`.
  4. Reflog and grep (`-z --null`) parsers.
- **Acceptance:**
  - [ ] ConfigFile round-trips byte-identically when unchanged.
  - [ ] ≥ 12 progress line patterns are covered.

---

## Execution + GitModule (lanes CORE-G)

### P1-20 · Execution layer: runGit, decode, cache, env, cancellation
- **Lane:** CORE-G · **Size:** M · **Agent fit:** any
- **Depends on:** P1-05, P1-06, P1-04, P1-08 · **Unblocks:** P1-21..24
- **Read first:** `$ORIG/src/app/GitCommands/Git/{Executable,ExecutableExtensions,CommandCache,GitCommandRunner,GitExecutor,GitExecutorProvider,EnvironmentConfiguration,SystemEncodingReader}.cs`, `$ORIG/src/app/GitExtensions.Extensibility/ExecutionResult.cs`; tests `ExecutableTests.cs`, `Git/{ExecutableExtensionsTests,GitCommandCacheTest,GitExecutorTests,EncodingHelperTest}.cs`, `CommandLogTests.cs`.
- **Creates / modifies:** `packages/core/src/git/exec/{run-git.ts,execution-result.ts,command-cache.ts,git-env.ts,command-log.ts,index.ts}` + tests.
- **Steps:**
  1. `runGit(runner, cmd, { cwd, input, signal, throwOnError, validExitCodes })` returns an `ExecutionResult` with bytes plus decode helpers.
  2. `streamGit(runner, cmd, …)` returns `{ stdout: AsyncIterable<Uint8Array>, done }`, used by the log.
  3. `gitEnv({ forRead, askpass, locale })`:
     - reads: `LC_ALL=C`, `LANGUAGE=`
     - always: `GIT_TERMINAL_PROMPT=0` (unless askpass is set), `GIT_OPTIONAL_LOCKS=0` for background reads
     - no colour: `-c color.ui=never` via globalOptions
  4. `CommandCache`: an LRU keyed by `(cwd, argv)` for **read** commands marked cacheable. `invalidate(cwd)` is called on `changesRepoState`.
  5. `CommandLog`: a ring buffer of `{ argv (redacted), cwd hash, start, durationMs, exitCode }` for the Git Command Log view.
  6. Cancellation: on abort, `process.kill()` and throw `CancelledError`.
- **Acceptance:**
  - [ ] The listed tests are ported (the cache, the executor, the encoding helper).
  - [ ] Abort kills the process (FakeGitRunner asserts kill).
  - [ ] Log entries are redacted.

### P1-21 · GitModule 1: identity, state, refs, revisions
- **Lane:** CORE-G · **Size:** L · **Agent fit:** any
- **Depends on:** P1-20, P1-09, P1-12, P1-14 · **Parallel-safe with:** P1-22, P1-23, P1-24
- **Read first:** `GitModule.cs` members listed in architect Appendix A under "Refs & revisions" and "State"; `$ORIG/src/app/GitCommands/Git/{GitDirectoryResolver,IndexLockManager}.cs`; tests `Git/{GitDirectoryResolverTests,IndexLockManagerTests}.cs`, `GitModuleTests.cs` (these cases), `Git/AheadBehindDataProviderTests.cs`.
- **Creates / modifies:** `packages/core/src/git/module/{git-module.ts,module-identity.ts,module-state.ts,module-refs.ts,ahead-behind.ts}` + tests.
- **Steps:**
  1. `createGitModule({ workingDir, runner, fs, codec, platform, cache, log })`. It resolves `.git` (a file for worktrees/submodules → `gitdir:`), `commondir`, bare repos, and the superproject.
  2. State: detect `MERGE_HEAD`, `rebase-merge/` / `rebase-apply/` (with `msgnum`/`end`/`interactive`), `CHERRY_PICK_HEAD`, `REVERT_HEAD`, `BISECT_LOG`, and `rebase-apply/applying`. This produces `RepoState`. Port the `InTheMiddleOf*` semantics exactly (§7.1 comment per file check).
  3. Refs: `getRefs(filter)`, `getCurrentCheckout`, `getSelectedBranch`, `isDetachedHead`, `revParse`, `tryResolvePartialCommitId`, `getMergeBase`, `getCommitCount`, `getDescribe`, `branchesContaining`, `tagsContaining`, `getMergedBranches`, `getTagMessage`.
  4. Ahead/behind via `for-each-ref --format=%(upstream:track)`, or `rev-list --left-right --count` as a fallback (port AheadBehindDataProvider).
  5. Index lock: `isIndexLocked`, `unlockIndex` (with the original's safety: only when no git process is running, as best effort). This goes through `FileSystem`.
- **Acceptance:**
  - [ ] Every listed member is implemented with unit tests (FakeGitRunner + MemoryFileSystem).
  - [ ] The ported test classes pass.

### P1-22 · GitModule 2: status, diff, content, tree, blame, grep
- **Lane:** CORE-G · **Size:** L · **Agent fit:** any
- **Depends on:** P1-20, P1-09, P1-13, P1-15, P1-16, P1-18 · **Parallel-safe with:** P1-21, P1-23, P1-24
- **Read first:** GitModule members under "Status & staging" (read side) and "Diff & content" in architect Appendix A; `$ORIG/src/app/GitCommands/Git/{RevisionDiffProvider,GitFileStreamGetter}.cs`, `$ORIG/src/app/GitCommands/{DiffListSortService,FileHelper}.cs`; tests `Git/RevisionDiffProviderTest.cs`, `DiffListSortServiceTests.cs`, `Git/GitRevisionTesterTests.cs` (+ 6 verified JSON).
- **Creates / modifies:** `packages/core/src/git/module/{module-status.ts,module-diff.ts,module-content.ts,module-blame.ts,module-grep.ts,revision-diff-args.ts}` + tests.
- **Steps:**
  1. `getStatus`, `getDiffFiles(first, second, { mergeBase, untracked })`, `getStashDiffFiles`, `getCombinedDiffFileList`, `getDiff(file, first, second, options)`, `getRangeDiff`.
  2. `RevisionDiffProvider` argument logic: artificial WorkTree/Index ids → `diff`, `diff --cached`, `diff <commit>`, and so on. This is the core of every diff view; port every case.
  3. Content: `getFileText(rev, path)`, `getFileBytes`, `getBlobHash`, `getTree`, `getFullTree`.
  4. `blame(path, rev, { ignoreWhitespace, detectMoves })` and `grep(rev, pattern, options)`.
  5. Diff list sorting (`DiffListSortService`).
- **Acceptance:**
  - [ ] RevisionDiffProvider/GitRevisionTester tests ported.
  - [ ] Every artificial-revision combination is covered.

### P1-23 · GitModule 3: config, remotes, submodules, worktrees, stashes
- **Lane:** CORE-G · **Size:** M · **Agent fit:** any
- **Depends on:** P1-20, P1-14, P1-15, P1-19
- **Read first:** GitModule "Config", "Remotes", "Submodules & worktrees" members; `$ORIG/src/app/GitCommands/Settings/{GitConfigSettings,EffectiveGitConfigSettings,ConfigFileSettingsCache}.cs`, `$ORIG/src/app/GitCommands/Remotes/ConfigFileRemoteSettingsManager.cs`; tests `Settings/GitConfigSettingsTests.cs`, `Remote/ConfigFileRemoteSettingsManagerTests.cs`, `SubmoduleHelpersTest.cs`.
- **Creates / modifies:** `packages/core/src/git/module/{module-config.ts,module-remotes.ts,module-submodules.ts,module-worktrees.ts}` + tests.
- **Steps:**
  1. Config: `getSetting(key, scope?)`, `getEffectiveSetting`, `getSettings(prefix)`, `setSetting`, `unsetSetting`, `removeConfigSection`. Values are cached per module and invalidated on write. Honour `includeIf`/`include` through git itself (read via `git config`, never by parsing files for effective values).
  2. Remotes: list with URLs, `getCurrentRemote`, `getRemoteBranch(branch)`, `getLocalTrackingBranchName`, the remote colours setting, and the ConfigFileRemoteSettingsManager logic (enable/disable remotes, as the original stores them).
  3. Submodules: list/info/status, `getSubmoduleFullPath`, `getTopModule`, `getSuperproject`, `hasSubmodules`.
  4. Worktrees and stashes list.
- **Acceptance:**
  - [ ] The listed tests are ported.
  - [ ] Config writes invalidate the cache.

### P1-24 · GitModule 4: staging and local mutations helpers
- **Lane:** CORE-G · **Size:** M · **Agent fit:** any
- **Depends on:** P1-20, P1-10, P1-17
- **Read first:** GitModule "Status & staging" (write side): `StageFile(s)`, `UnstageFile(s)`, `BatchUnstageFiles`, `AssumeUnchangedFiles`, `SkipWorktreeFiles`, `StopTrackingFile`, `CheckoutFiles`, `ResetChanges`, `ResetAllChanges`, `Reset`, `ApplyPatch`, `HandleConflictSelectSide`, `HandleConflictsSaveSide`, `EditNotes`, `ReEncodeCommitMessage`, `ReEncodeStringFromLossless`; `BatchArgumentItem.cs` (argv batching for long path lists).
- **Creates / modifies:** `packages/core/src/git/module/{module-staging.ts,module-apply.ts,module-conflicts.ts,module-encoding.ts,batch-args.ts}` + tests.
- **Steps:**
  1. **Batching:** split long path lists into multiple invocations under an argv-length limit. Windows has an 8191-character command-line limit, so use `--pathspec-from-file=- --pathspec-file-nul` with stdin where git ≥ 2.26 (always true for us, since the minimum is 2.43). Add a §7.1 `// Why:` comment.
  2. `applyPatch(patchText, { cached, reverse, check, threeWay })` runs `git apply` with stdin. It always runs `--check` first when requested by staging.
  3. The conflict side helpers (`checkout --ours/--theirs`, `show :1:path`, …).
- **Acceptance:**
  - [ ] Staging a 20k-file list works (FakeGitRunner asserts pathspec-from-file).
  - [ ] Apply-check-first is enforced.

### P1-25 · GitRepository interface + CliGitRepository engine + capabilities
- **Lane:** CORE-G · **Size:** M · **Agent fit:** any
- **Depends on:** P1-21..24 · **Unblocks:** P1-26, P1-35..39
- **Read first:** architect §4.4 (`GitRepository`), §4.5 (capabilities).
- **Creates / modifies:** `packages/core/src/engines/{git-repository.ts,capabilities.ts}`, `packages/core/src/engines/cli/{cli-git-repository.ts,index.ts}` + tests; **Hot files touched:** core `exports` (`./engines`, `./engines/cli`).
- **Steps:**
  1. `GitRepository` is the interface with all Appendix A members as async methods taking `AbortSignal`, plus `capabilities`, `execute(cmd, sink, signal)` for mutations, and `readRevisions(filter)` returning `AsyncIterable` batches.
  2. `EngineFeature` + `EngineCapabilities` types. `CLI_CAPABILITIES` sets every feature to `full` except the desktop-only ones, which are reported by the host (`external-tools`, `console`).
  3. `CliGitRepository` delegates to GitModule. `execute` streams stdout/stderr into an `OperationSink` (`onOutput(chunk, stream)`, `onProgress(p)`) using `parseProgress`.
- **Acceptance:**
  - [ ] Every interface member is implemented.
  - [ ] Unsupported calls throw `UnsupportedByEngineError` (tested via a stub engine).

### P1-26 · Contract suite + real-git integration tests (3 OS)
- **Lane:** QA · **Size:** L · **Agent fit:** local-any (CI covers 3 OSes)
- **Depends on:** P1-25 · **Unblocks:** Phase 1 gate
- **Read first:** `$ORIG/tests/CommonTestUtils/{ReferenceRepository,GitModuleTestHelper,GitModuleTestHelper.Cleanup,SubmoduleTestHelpers}.cs`; plan README §1.1 (item 3).
- **Creates / modifies:** `packages/core/src/testing/contracts/git-repository.contract.ts`, `packages/core/test/support/{node-git-runner.ts,temp-repo.ts,node-fs.ts,iconv-codec.ts}` (dev-only), `packages/core/test/integration/{cli-engine.integration.test.ts,partial-patch.integration.test.ts}`, `packages/core/vitest.integration.config.ts`.
- **Steps:**
  1. `temp-repo.ts` (a port of ReferenceRepository/GitModuleTestHelper) creates isolated repos. It sets `HOME` and `GIT_CONFIG_GLOBAL` to temp files, uses a fixed identity and dates, and has helpers `commit(files)`, `branch`, `merge`, `addSubmodule`, `addWorktree`, `makeConflict`, `stash`.
  2. The contract suite: ~120 behaviour tests over `GitRepository`. Tests declare `needs: EngineFeature[]` and are skipped when the engine's capability is `none`.
  3. Run it against `CliGitRepository` with the Node test runner.
  4. `partial-patch.integration`: for random line selections on recorded diffs, `buildPartialPatch` + `apply --check --cached` succeeds, and the resulting index matches the expectation.
  5. Turn on the `integration.yml` job (P0-08).
- **Acceptance:**
  - [ ] Green on ubuntu, macOS, and Windows in CI.
  - [ ] Path cases include spaces, unicode, and case-only renames (on macOS and Windows, case-insensitive).
- **Verify:** `pnpm --filter @gitext/core test:integration`

---

## Features used by Phases 2–3 (lane CORE-F / DATA)

### P1-27 · Revision graph lane layout (port)
- **Lane:** CORE-F · **Size:** L · **Agent fit:** any
- **Depends on:** P1-01, P1-02 · **Unblocks:** P2-09 · **Parallel-safe with:** everything in wave B
- **Read first:** `$ORIG/src/app/GitUI/UserControls/RevisionGrid/Graph/{RevisionGraph,RevisionGraphRevision,RevisionGraphRow,RevisionGraphSegment,Lane,LaneInfo,LaneInfoProvider,LaneNodeLocator,LaneSharing,BranchFinder,RevisionGraphConfig,RevisionGraphLaneColor}.cs`, `Graph/Rendering/{SegmentLanesInfo,SegmentPointsInfo,DiagonalSegmentInfo}.cs` (geometry only), `Columns/HoverHighlightCalculator.cs`; tests `GitUI.Tests/UserControls/RevisionGrid/Graph/{RevisionGraphTests,RevisionGraphRowTests,LaneInfoProviderTests,LaneNodeLocatorTests,RevisionGraphColumnTests,HoverHighlightCalculatorTests}.cs`; S1 report.
- **Creates / modifies:** `packages/core/src/features/graph/{revision-graph.ts,graph-row.ts,lanes.ts,lane-sharing.ts,branch-finder.ts,lane-colors.ts,segments-geometry.ts,hover-highlight.ts,index.ts}` + tests.
- **Steps:**
  1. Port the algorithm faithfully: incremental `add(revisions)`, `buildRowsUpTo(index)`, lane assignment, lane sharing, straightening, and the "non-relative" (dimmed) lane logic.
  2. Output a serializable `GraphRow { revisionIndex, laneCount, nodeLane, segments: { fromLane, toLane, colorSlot, kind }[] }` for any renderer.
  3. Geometry helpers (`segmentPoints(row, rowHeight, laneWidth)`) so canvas and Skia draw the same thing.
  4. Performance: appending 100k revisions in batches of 500 takes < 1.5 s in Node (benchmark test, skipped in Hermes).
- **Acceptance:**
  - [ ] All six graph test classes ported.
  - [ ] Snapshot tests for the recorded merge/octopus scenarios.
  - [ ] The benchmark passes.

### P1-28 · Revision filter model → log args
- **Lane:** CORE-F · **Size:** M · **Agent fit:** any
- **Depends on:** P1-06, P1-09
- **Read first:** `$ORIG/src/app/GitUI/UserControls/RevisionGrid/{FilterInfo,FormRevisionFilter}.cs`, `RevisionReader.BuildArguments`, `$ORIG/src/app/GitCommands/Settings/AppSettings.RevisionSortOrder.cs`; tests `GitUI.Tests/UserControls/FilterInfoTests.cs`, `FilterToolBarTests.cs` (logic parts).
- **Creates / modifies:** `packages/core/src/features/revision-filter/{filter-info.ts,to-log-args.ts,index.ts}` + tests.
- **Steps:**
  1. A `RevisionFilter` model with all fields: branch filter (current / all / custom list), path filter, message / author / committer / diff-content (`-G`) / SHA, since/until, first-parent, reflog, merges only / no merges, simplify-by-decoration, show stashes, show notes, show remote branches, show tags, show artificial, show superproject refs, and sort order.
  2. `toLogArgs(filter, gitFeatures)` must reproduce the original's argv for each FilterInfo test.
- **Acceptance:**
  - [ ] FilterInfoTests ported (all cases).

### P1-29 · Settings schema (generated) + settings store
- **Lane:** CORE-F · **Size:** L · **Agent fit:** any
- **Depends on:** P0-11 (the `AppSettingsTests` stable-keys fixture) · **Unblocks:** P1-30, all settings usage
- **Read first:** `$ORIG/src/app/GitCommands/Settings/*.cs` (AppSettings.cs + partials, `SettingsPath`, `Setting`, `ISetting`, `RuntimeSetting`, `SettingsSource_T`, `DistributedSettings`, `DetailedSettings`, `BuildServerSettings`, the enums); tests `Settings/{AppSettingsTests,SettingTests,RuntimeSettingTests,DistributedSettingsTests}.cs` + `AppSettingsTests.ISetting_properties_should_have_stable_storage_keys.verified.txt` + ≈ 30 DistributedSettings verified JSON.
- **Creates / modifies:** `tools/gen-settings-schema/` (parses AppSettings*.cs with regex/tree-sitter-c-sharp and emits JSON), `packages/core/src/features/settings/{schema.generated.ts,schema.ts,settings-store.ts,distributed-settings.ts,runtime-setting.ts,index.ts}` + tests.
- **Steps:**
  1. The generator extracts every setting: C# name, storage key/path (`SettingsPath` chain), type, default, and enum values. Emit `schema.generated.ts` as `as const` entries + zod. Keep the **original storage keys** (Contract). The TS property name is camelCase.
  2. Mark platform-specific keys (`windowsOnly: true`): PuTTY, ConEmu, shell extension, and similar.
  3. `createSettingsStore(kv, schema)`: typed `get`/`set`, change events, unknown keys preserved, and a `saved` event.
  4. `DistributedSettings` (repo-distributed `.git/GitExtensions.settings` + global + effective layering), ported with all DistributedSettings snapshot cases.
- **Acceptance:**
  - [ ] The stable-keys snapshot matches the generated key list 1:1.
  - [ ] All Setting/RuntimeSetting/DistributedSettings tests ported.
- **Verify:** `pnpm --filter ./tools/gen-settings-schema run gen && git diff --exit-code packages/core/src/features/settings/schema.generated.ts`

### P1-30 · `GitExtensions.settings` XML import/export
- **Lane:** CORE-F · **Size:** M · **Agent fit:** any
- **Depends on:** P1-29
- **Read first:** `$ORIG/src/app/GitCommands/Settings/{FileSettingsCache,GitExtSettingsCache,SettingsCache}.cs`, `$ORIG/GitExtensions.settings` (a sample), `$ORIG/src/app/GitCommands/XmlSerializableDictionary.cs`; tests `Settings/FileSettingsCacheTests.cs`.
- **Creates / modifies:** `packages/core/src/features/settings/{xml-settings-codec.ts,import-original.ts}` + tests, `fixtures/settings/*.settings`.
- **Steps:**
  1. `decodeGitExtensionsSettings(xml)` produces `Record<storageKey, string>`, preserving unknown keys. `encodeGitExtensionsSettings` is the reverse (byte-stable ordering).
  2. `importOriginalSettings(xml, schema)` produces `{ values, unknown, windowsOnlyIgnored, warnings }`. Nested XML blobs (scripts, hotkeys, revision links, repo history) are extracted for P1-31, P3-14, P3-15, and P6-11.
- **Acceptance:**
  - [ ] The repo's sample `GitExtensions.settings` round-trips.
  - [ ] The import report lists the counts.

### P1-31 · Repository history (recent/favorites) + XML import
- **Lane:** CORE-F · **Size:** M · **Agent fit:** any
- **Depends on:** P1-29
- **Read first:** `$ORIG/src/app/GitCommands/UserRepositoryHistory/**`; tests `UserRepositoryHistory/{LocalRepositoryManagerTests,RemoteRepositoryManagerTests,RepositoryStorageTests,RepositoryXmlSerialiserTests,RecentRepoSplitterTests}.cs` + 3 verified files + `Legacy/`; `$ORIG/src/app/GitCommands/Settings/AppSettings.ShorteningRecentRepoPathStrategy.cs`.
- **Creates / modifies:** `packages/core/src/features/repo-history/{repository.ts,local-repository-manager.ts,remote-repository-manager.ts,xml-serialiser.ts,recent-repo-splitter.ts,path-shortening.ts,index.ts}` + tests.
- **Acceptance:**
  - [ ] All listed tests ported, including the legacy format and the namespace variants.

### P1-32 · Tokens + theme CSS codec
- **Lane:** DATA · **Size:** M · **Agent fit:** any
- **Depends on:** P0-06, P0-01
- **Read first:** `$ORIG/src/app/GitExtUtils/GitUI/Theming/{AppColor,AppColorDefaults,Theme,ThemeId,OtherColors}.cs`, `$ORIG/src/app/GitUI/Theming/{ThemeLoader,ThemePersistence,ThemeCssUrlResolver,ThemePathProvider}.cs`, `$ORIG/src/app/GitUI/Themes/{invariant,light+,dark,dark+}.css` + `README.md`; tests `GitUI.Tests/Theming/{AppColorDefaultsTests,ThemeLoaderTests,ThemePersistenceTests,ThemeFileReaderTests,CssUrlResolverTests}.cs`.
- **Creates / modifies:** `tools/import-themes/`, `packages/tokens/src/{app-colors.ts,themes.generated.ts,spacing.ts,typography.ts,index.ts}`, `packages/core/src/features/themes/{theme-css-codec.ts,theme-model.ts,index.ts}` + tests.
- **Steps:**
  1. `AppColor` becomes an `as const` list of 56 names (camelCase in code, the original CSS class names kept for the codec).
  2. The import tool generates `themes.generated.ts` (4 themes × colours + colorblind overrides + system colours per theme).
  3. `decodeThemeCss(css)` / `encodeThemeCss(theme)` handle `@import` of the base theme (`ThemeCssUrlResolver` semantics), `.colorblind` variants, and comments preserved where possible.
  4. Spacing and typography are initial values (not in the original); document that in the file header.
- **Acceptance:**
  - [ ] The theming tests are ported.
  - [ ] The 4 built-in themes round-trip.

### P1-33 · i18n: XLIFF import → per-feature catalogs
- **Lane:** DATA · **Size:** M · **Agent fit:** any
- **Depends on:** P0-06, P0-01, ADR 0016 (P0-09)
- **Read first:** `$ORIG/src/app/GitUI/Translation/*.xlf` (`English.xlf`, `English.Plugins.xlf`, and 30 languages), `$ORIG/src/app/ResourceManager/{TranslationString,Translate,TranslatedStrings}.cs`, `$ORIG/src/app/GitExtensions.Extensibility/Translations/Xliff/*`.
- **Creates / modifies:** `tools/import-xlf/`, `packages/i18n/catalogs/<lang>/<feature>.json`, `packages/i18n/src/{languages.ts,load.ts,keys.ts,index.ts}`, `packages/i18n/KEYS.md`, `tools/i18n-check/` (the CI check).
- **Steps:**
  1. Map XLIFF `trans-unit` ids (`FormCommit.$this.Text`, `FormCommit._amendCommit.Text`, …) to GitExt keys (`commit.title`, `commit.amendCommit`). Store the map in `packages/i18n/xlf-map.json`, auto-derived where possible (form/control name → feature), so later UI cards can look up the original translation for a new key.
  2. Convert SmartFormat plurals (`{0:second|seconds}`) to ICU (`{count, plural, one {# second} other {# seconds}}`).
  3. Emit one JSON file per feature per language. English is always complete.
  4. `i18n-check`: every key used in code (`t("…")` literal scan) exists in `en`, and it reports missing counts per language.
  5. `xlf-lookup` CLI: `pnpm i18n:lookup "Amend commit"` returns the existing translations. UI cards use it when they add keys.
- **Acceptance:**
  - [ ] All 30+ languages imported.
  - [ ] The plural conversions are tested.
  - [ ] The check runs in CI.

### P1-34 · CLI verbs parser
- **Lane:** CORE-F · **Size:** S · **Agent fit:** any
- **Depends on:** P1-01
- **Read first:** `$ORIG/src/app/GitUI/GitUICommands.cs` `RunCommand` (≈ lines 1560–1700, the whole switch plus the helpers `RunFileHistoryCommand`, `RunCloneCommand`, `Commit`, `RunMergeCommand`, `RunPullCommand`, `RunPushCommand`, `RunRebaseCommand`, `RunBrowseCommand` and their argument parsing), `$ORIG/src/app/GitUI/CommandsDialogs/FormCommandlineHelp.cs`, `$ORIG/src/app/GitExtensions.Extensibility/BrowseArguments.cs`; tests `GitUI.Tests/GitUICommands/*`.
- **Creates / modifies:** `packages/core/src/features/cli-verbs/{parse-cli.ts,app-intent.ts,help.ts,index.ts}` + tests.
- **Steps:**
  1. `parseCli(argv)` produces an `AppIntent` union, one per verb in architect Appendix C, with its flags (`--quiet`, `--rebase`, `--merge`, `--fetch`, `--remotebranch`, `--branch`, `--pathFilter=`, `-filter`, `-commit=`, `--filter-by-revision`).
  2. `cliHelpText()` is generated from the same table.
  3. `intentToDeepLink(intent)` / `deepLinkToIntent(url)` for web and mobile (`gitext://`).
- **Acceptance:**
  - [ ] Every verb is covered, including the aliases (`checkout`/`checkoutbranch`, `apply`/`applypatch`, `mergeconflicts`/`mergetool`, `revert`/`reset`).

---

## Services, protocol, hooks (lanes CORE-S / PROTO)

### P1-35 · Services foundation: RepoChangedBus, events, stores kit
- **Lane:** CORE-S · **Size:** S · **Agent fit:** any
- **Depends on:** P1-05 · **Unblocks:** P1-36..39
- **Read first:** architect §4.6 (rules), §7.4; `$ORIG/src/app/GitCommands/{LockableNotifier}.cs`, `$ORIG/src/app/GitExtensions.Extensibility/ILockableNotifier.cs`.
- **Creates / modifies:** `packages/core/src/services/kit/{emitter.ts,repo-changed-bus.ts,latest-request.ts,debounce.ts,index.ts}`, `packages/core/src/stores/kit/{create-store.ts,index.ts}` (a wrapper over `zustand/vanilla`) + tests; `packages/core/DEPENDENCIES.md` (adds zustand).
- **Steps:**
  1. `createEmitter<Events>()` returns `on(event, listener): Unsubscribe`.
  2. `RepoChangedBus`: `notify(repoId, reason)`, with `lock()`/`unlock()` batching (port LockableNotifier: notifications during a lock coalesce into one).
  3. `latestRequest()`: starting a new request aborts the previous one (the counterpart of `CancellationTokenSequence`). Port `GitUI.Tests/CancellationTokenSequenceTests.cs`.
  4. `debounce(fn, ms, clock)` works with `FakeClock`.
- **Acceptance:**
  - [ ] LockableNotifier and CancellationTokenSequence semantics are ported with tests.

### P1-36 · OperationService (the process-dialog model)
- **Lane:** CORE-S · **Size:** M · **Agent fit:** any
- **Depends on:** P1-25, P1-35 · **Unblocks:** all mutating services
- **Read first:** architect §4.6 (OperationService), §7.4; `$ORIG/src/app/GitUI/HelperDialogs/{FormProcess,FormRemoteProcess,FormStatus}.cs`, `GitUICommands.StartCommandLineProcessDialog` / `StartGitCommandProcessDialog`; `$ORIG/.github/copilot-docs/L2-core-platform/structured-commands.md`.
- **Creates / modifies:** `packages/core/src/services/operations/{operation-service.ts,operation.ts,index.ts}`, `packages/core/src/stores/operations-store.ts` + tests.
- **Steps:**
  1. `execute(repoId, cmd, { title, confirm?, signal })` returns an `Operation` handle `{ id, status, output[], progress, result }`. Operations run in a queue per repo (the original serializes these via modal dialogs). Read operations aren't queued.
  2. Stream stdout/stderr lines, keeping ANSI (for rendering). Parse progress lines (P1-19).
  3. On finish: if `changesRepoState`, invalidate `CommandCache` and then `RepoChangedBus.notify`. Record in `CommandLog`.
  4. Hooks: `before`/`after` callbacks (for scripts, P3-14), where `before` may cancel.
  5. The store holds operation metadata for the UI (list, active, last result).
- **Acceptance:**
  - [ ] Tests cover: success, failure (GitError with redacted stderr), cancel, queue ordering, the cache-invalidation-before-notify order, and a `before` hook cancelling.

### P1-37 · WorkspaceService + RepositorySession
- **Lane:** CORE-S · **Size:** M · **Agent fit:** any
- **Depends on:** P1-25, P1-31, P1-35
- **Read first:** architect §4.6 (WorkspaceService), §5.1; `$ORIG/.github/copilot-docs/L3-flows/browse-flow.md`; `GitUICommands` module switching (`SetWorkingDir`, `SuperprojectModule`), `$ORIG/src/app/GitCommands/AppTitleGenerator.cs`; tests `AppTitleGeneratorTests.cs`, `RepositoryDescriptionProviderTests.cs`.
- **Creates / modifies:** `packages/core/src/services/workspace/{workspace-service.ts,repository-session.ts,repo-id.ts,app-title.ts,index.ts}`, `packages/core/src/stores/session-store.ts` + tests.
- **Steps:**
  1. `open(path)` validates (`isValidGitWorkingDir`; `NotARepoError`), creates a `RepositorySession` (repoId = a hash of the canonical path) with its own GitModule and engine, and adds it to recent repos.
  2. Submodule sessions: `openSubmodule(parentId, path)`, `superproject(id)`.
  3. `close(id)`, `list()`, the `activeRepoId` store, and `appTitle(session)` (a port).
  4. `createEngine` factory injection (cli or isogit, and for remote proxies later).
- **Acceptance:**
  - [ ] Opening a non-repo gives a typed error.
  - [ ] A submodule session has its own module (Contract rule tested).

### P1-38 · RevisionService + RefsService
- **Lane:** CORE-S · **Size:** L · **Agent fit:** any
- **Depends on:** P1-25, P1-27, P1-28, P1-35
- **Read first:** `$ORIG/.github/copilot-docs/L3-flows/revision-grid-flow.md`; `RevisionGridControl.cs` (the loading parts: `PerformRefreshRevisions`, `GetStashes`, artificial revisions, `SetSelectedRevision`), `$ORIG/src/app/GitUI/UserControls/RevisionGrid/QuickSearchProvider.cs`, `$ORIG/src/app/GitUI/LeftPanel/*Tree.cs` (data parts only), `$ORIG/src/app/GitUI/CommandsDialogs/BrowseDialog/FormGoToCommit.cs`.
- **Creates / modifies:** `packages/core/src/services/revisions/{revision-service.ts,artificial-revisions.ts,quick-search.ts,index.ts}`, `packages/core/src/services/refs/{refs-service.ts,left-panel-model.ts,index.ts}`, `packages/core/src/stores/refs-store.ts` + tests.
- **Steps:**
  1. `readRevisions(repoId, filter)` returns an async iterable of batches: `latestRequest` cancellation → engine `readRevisions` → insert the artificial WorkTree/Index rows (with the status counts) → merge the stash revisions if the filter shows them → emit.
  2. Compact records for transport: `{ id, parents, refs (ids), subject, authorName, authorEmailHash, authorTime, commitTime, flags }`. `getRevisionDetails(id)` returns the body, notes, and committer on demand.
  3. `quickSearch(text, from)`; `goToCommit(expr)` resolves via rev-parse or a partial id.
  4. RefsService: `getRefs`, and `getLeftPanelModel(options)` produces the tree nodes (local branches with path folders, remotes, tags, stashes, submodules, worktrees) as data, with sort options (`GitRefsOrder`) and ahead/behind.
- **Acceptance:**
  - [ ] Cancellation of a superseded read is tested.
  - [ ] The artificial rows appear only when the filter allows them.
  - [ ] The left-panel model snapshot matches for the recorded scenarios.

### P1-39 · StatusMonitorService
- **Lane:** CORE-S · **Size:** M · **Agent fit:** any
- **Depends on:** P1-25, P1-35
- **Read first:** `$ORIG/src/app/GitUI/CommandsDialogs/BrowseDialog/{GitStatusMonitor,GitStatusMonitorState,GitWorkingDirectoryStatusEventArgs}.cs`, `$ORIG/src/app/GitUI/UserControls/RevisionGrid/IndexWatcher.cs`.
- **Creates / modifies:** `packages/core/src/services/status/{status-monitor-service.ts,status-timings.ts,index.ts}`, `packages/core/src/stores/status-store.ts` + tests.
- **Steps:**
  1. Port the state machine (`Stopped`/`Running`/`Inactive`, with inactive when the window loses focus) and the timings as named constants (Contract):
     - `MinUpdateInterval` 30 000
     - `PeriodicUpdateInterval` 300 000
     - `PeriodicUpdateIntervalWSL` 60 000
     - `InteractiveUpdateDelay`
     - `FileChangedUpdateDelay`
  2. Watch the worktree and the `.git` dir through `FileWatcher`. Ignore `.git/index.lock` churn and ignored paths. Run `status --porcelain=2 -z --no-optional-locks`, and publish counts + items.
  3. Pause while an operation is running (the original skips while a git command runs).
- **Acceptance:**
  - [ ] Timings are tested with `FakeClock`.
  - [ ] The pause during operations is tested.

### P1-40 · `@gitext/protocol`: schema DSL, client proxy, host, in-process + MessagePort transports
- **Lane:** PROTO · **Size:** L · **Agent fit:** any
- **Depends on:** P1-36..39 (service interfaces), P0-15 (S3 notes, if available)
- **Read first:** architect §4.1 (protocol), §6.1, ADR 0003, 0007; convention §5.2, §14.2.
- **Creates / modifies:** `packages/protocol/src/{define.ts,registry.ts,client.ts,host.ts,transport.ts,frames.ts,version.ts,transports/in-process.ts,transports/message-port.ts,index.ts}`, `packages/protocol/src/services/{workspace,revisions,refs,status,operations}.ts` + tests.
- **Steps:**
  1. `defineService("revisions", { readRevisions: stream(zInput, zBatch), getRevisionDetails: call(zIn, zOut) })`: methods are `call`, `stream`, or `event`. The schemas reuse the core model zod schemas.
  2. `createRemoteServices(transport)` returns typed proxies. It supports `AbortSignal` (a cancel frame) and streams as `AsyncIterable`.
  3. `serveServices(services, transport)` validates every input with zod, maps errors to `{ kind, key, params }` (from `describeError`), and never serializes stacks.
  4. `protocolVersion = 1`, sent in a handshake; the host serves N and N-1.
  5. `InProcessTransport` (for tests and mobile local) and `MessagePortTransport` (for Electron: main ⇄ preload ⇄ renderer).
  6. `registry.ts` (a hot file): `registerAll(host, services)`.
- **Acceptance:**
  - [ ] A round-trip test runs every registered service over both transports.
  - [ ] Invalid input is rejected.
  - [ ] Cancellation propagates to the engine (the FakeGitRunner kill is asserted).

### P1-41 · `@gitext/react`: provider + base hooks
- **Lane:** PROTO · **Size:** M · **Agent fit:** any
- **Depends on:** P1-40
- **Read first:** architect §4.6 (stores rule), ADR 0010; convention §5.3, §8.
- **Creates / modifies:** `packages/react/src/{services-provider.tsx,use-services.ts,use-store.ts,use-repo.ts,use-revisions.ts,use-status.ts,use-operation.ts,use-capabilities.ts,query-client.ts,index.ts}` + tests (Vitest + Testing Library, jsdom).
- **Steps:**
  1. `ServicesProvider({ services, children })`, where `services` is a client proxy or in-process services.
  2. Store deltas: the host publishes store snapshots/patches as events. `useStore(selector)` subscribes via `useSyncExternalStore`.
  3. `useRevisions(repoId, filter)` accumulates batches with incremental state, exposes `rows`, `isLoading`, and `loadedCount`, and restarts when the filter changes.
  4. `useOperation(opId)` streams output; `useCapabilities(repoId)`.
  5. React Query for request/response data (details, diffs), keyed by `repoId`, invalidated on `repoChanged`.
- **Acceptance:**
  - [ ] Hooks are tested with InProcessTransport + fakes.
  - [ ] There's no DOM/RN import (boundaries).
  - [ ] §8-compliant test components.

### P1-42 · Core API docs + migration-map update
- **Lane:** DOCS · **Size:** S · **Agent fit:** any
- **Depends on:** P1-41
- **Creates / modifies:** `packages/core/README.md` (module map and "how to add a command/parser/service" pointing to convention §19), `packages/protocol/README.md`, `packages/react/README.md`, `docs/architect.md` §13 (mark the core rows done), `docs/plan/01-master-parity/handoffs/PHASE-1-SUMMARY.md`.
- **Acceptance:**
  - [ ] The READMEs match the real exports (checked by a script listing the `exports` subpaths).
