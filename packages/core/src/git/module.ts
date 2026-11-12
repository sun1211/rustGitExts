/**
 * `GitModule`: the repository engine built only on `GitRunner` + `TextCodec` (architect §4.3,
 * Original: `GitModule.cs`). One repository session = one `GitModule` instance (convention §11.3);
 * a submodule gets its own. Ports the subset of `IGitModule` (Appendix A) that
 * `CliGitRepository` needs; the rest is added as later services need it.
 */
import { parseObjectId, tryParseObjectId, toRelativePath, type ObjectId } from "../domain/primitives.js";
import type { GitRevision } from "../domain/models/revision.js";
import type { GitRef } from "../domain/models/refs.js";
import type { GitItemStatus } from "../domain/models/status.js";
import type { Remote, AheadBehind, BranchTracking } from "../domain/models/remote.js";
import type { Stash } from "../domain/models/stash.js";
import type { Submodule, Worktree } from "../domain/models/submodule.js";
import type { BlameLine } from "../domain/models/blame.js";
import type { RepoState } from "../domain/models/repo-state.js";
import type { Conflict, ConflictedFile } from "../domain/models/conflict.js";
import type { GitRunner, InteractiveHooks, TextCodec } from "../interfaces/git-runner.js";
import { GitLogStream, type RevisionStream } from "./log-stream.js";
import { commands, type DiffOptions, type GitCommand, type LogOptions, type RefsFilter, type StatusOptions } from "./commands/index.js";
import { CommandCache, runGit } from "./execution.js";
import {
  parseBlamePorcelain,
  parseBranchTracking,
  parseIgnoredDirectories,
  parseConfigListOutput,
  parseDiffNameStatus,
  parseDiffNumstat,
  type DiffNumstatEntry,
  parseForEachRefOutput,
  parseLogOutput,
  parseLsFilesStageOutput,
  parseLsTreeOutput,
  parseReflogOutput,
  type ReflogEntry,
  parseStashListOutput,
  parseStatusPorcelainV2,
  parseSubmoduleStatusOutput,
  parseGitmodulesUrls,
  parseWorktreeListOutput,
  getLastConfigValue,
  type GitConfigEntry,
  buildCredentialInput,
  parseCredentialOutput,
  type FilledCredential,
  type TreeEntry,
} from "./parsers/index.js";
import type { RelativePath } from "../domain/primitives.js";
import { parseGitVersion, type GitVersion } from "./version.js";
import { ReadSlots, type ReadPriority } from "./read-slots.js";

/** How many read-only git processes one repository runs at the same time (see `GitModule.execute`). */
const MAX_CONCURRENT_READS = 8;

/** Environment for read commands: git takes no optional locks (see `GitModule.execute`). */
const READ_ENV: Readonly<Record<string, string>> = { GIT_OPTIONAL_LOCKS: "0" };

export interface GitModuleDeps {
  readonly runner: GitRunner;
  readonly codec: TextCodec;
  readonly workingDir: string;
  /** `i18n.commitEncoding`/`i18n.logOutputEncoding`; defaults to UTF-8 (convention §7). */
  readonly encoding?: string;
}

/** Builds `GitModule` for one repository working directory (Original: `new GitModule(path)`). */
export class GitModule {
  readonly workingDir: string;
  private readonly runner: GitRunner;
  private readonly codec: TextCodec;
  private readonly encoding: string;
  private readonly cache = new CommandCache();
  private readonly readSlots = new ReadSlots(MAX_CONCURRENT_READS);
  /**
   * The priority a read takes when its caller names none. `normal` for the module itself; the view `background()`
   * returns sets `background`.
   */
  private readonly defaultPriority: ReadPriority = "normal";

  constructor(deps: GitModuleDeps) {
    this.runner = deps.runner;
    this.codec = deps.codec;
    this.workingDir = deps.workingDir;
    this.encoding = deps.encoding ?? "utf-8";
  }

  /**
   * A view of this same module whose reads wait with `background` priority (docs/plan/04-performance R5-03): for work
   * nobody is waiting for (the commit-graph write, the search index). It shares the read slots, the cache and the runner,
   * so the limit of 8 still holds for everything together, but a background read never takes a slot a `normal` read is
   * waiting for, and at most two run at once.
   */
  background(): GitModule {
    const view = Object.create(this) as { defaultPriority: ReadPriority };
    view.defaultPriority = "background";
    return view as unknown as GitModule;
  }

  /** Runs any `GitCommand` (the low-level escape hatch `OperationService` and read helpers below both use). */
  async execute(
    command: GitCommand,
    options: {
      readonly signal?: AbortSignal | undefined;
      readonly acceptExitCodes?: readonly number[] | undefined;
      readonly stdin?: Uint8Array | undefined;
      readonly interactive?: InteractiveHooks | undefined;
      /** Live stderr text (transfer progress), see `RunGitOptions.onStderr`. */
      readonly onStderr?: ((text: string) => void) | undefined;
      /** How a read waits for a slot; only reads wait at all. Default: this module's (`normal`, or `background` for the view). */
      readonly priority?: ReadPriority | undefined;
    } = {},
  ) {
    // Opening a repository fires 30+ read commands at once (history, refs, status, overview probes). Run all at
    // once on a large repository they fight for CPU and disk, so the one the user is waiting for (the history)
    // finishes last; a few at a time they finish sooner and the first rows appear earlier. Only plain reads are
    // limited: a user's own mutation or a network operation never waits behind background reads.
    const isLimited = command.kind === "read";
    // The user's own reads (history page, commit details, diff) are `normal` and overtake queued background work
    const priority = options.priority ?? this.defaultPriority;
    if (isLimited) {
      await this.readSlots.acquire(priority);
    }
    let result;
    try {
      result = await runGit(this.runner, this.codec, command, {
        cwd: this.workingDir,
        encoding: this.encoding,
        signal: options.signal,
        acceptExitCodes: options.acceptExitCodes,
        stdin: options.stdin,
        interactive: options.interactive,
        onStderr: options.onStderr,
        // A read must never take git's "optional" locks (e.g. `submodule status` or `diff` refreshing the index
        // writes `index.lock`): a user's own stash/checkout/commit running at the same moment would fail with
        // "Unable to create index.lock". Same as `git --no-optional-locks`, for every read command
        env: isLimited ? READ_ENV : undefined,
      });
    } finally {
      if (isLimited) {
        this.readSlots.release(priority);
      }
    }
    // Invalidate the read-only cache for any command that can have changed refs/index/worktree.
    if (command.changesRepoState) {
      this.cache.invalidate();
    }
    return result;
  }

  /** Runs a read command and caches its decoded stdout by argv (Original: `CommandCache`). */
  private async runCached(command: GitCommand, options: { readonly acceptExitCodes?: readonly number[] } = {}): Promise<string> {
    const cached = this.cache.get(command.argv, this.workingDir);
    if (cached !== undefined) {
      return cached;
    }
    const result = await this.execute(command, options);
    // Only read commands are ever cached; execute() already invalidates on a mutate command,
    // so it's safe to always store here — a mutate command's own result is simply never reused.
    this.cache.set(command.argv, this.workingDir, result.stdout);
    return result.stdout;
  }

  // ---------------------------------------------------------------------
  // Identity & version
  // ---------------------------------------------------------------------

  async getVersion(): Promise<GitVersion> {
    const result = await this.execute(commands.version());
    return parseGitVersion(result.stdout);
  }

  /** `undefined` when HEAD is detached (Original: GitModule.GetSelectedBranch / IsDetachedHead). */
  async getCurrentBranch(): Promise<string | undefined> {
    const result = await this.execute(commands.revParse(["--abbrev-ref", "HEAD"]), { acceptExitCodes: [128] });
    const branch = result.stdout.trim();
    return branch.length === 0 || branch === "HEAD" ? undefined : branch;
  }

  async isDetachedHead(): Promise<boolean> {
    return (await this.getCurrentBranch()) === undefined;
  }

  // ---------------------------------------------------------------------
  // Repo state (merge/rebase/bisect/cherry-pick/revert in progress)
  // ---------------------------------------------------------------------

  /**
   * Reads mid-operation state via plumbing pseudo-refs, so `GitModule` never needs `FileSystem`
   * access (architect §4.3: "built only on GitRunner + TextCodec"). `git rev-parse --verify -q
   * <REF>` exits 0 only when that ref exists.
   *
   * Known gap: rebase step/total counts and interactive-vs-not require reading files under
   * `.git/rebase-merge/` — not available without a `FileSystem` dependency. `RebaseService`
   * (Phase 5) takes an optional `FileSystem` to fill these in; here they default to 0/false.
   */
  async getState(): Promise<RepoState> {
    // The four in-progress markers answer from one `cat-file --batch-check` (was one spawn each: a state
    // refresh ran 5–7 git processes, ~60 ms apiece on a large repository)
    const [[mergeHead, cherryPickHead, revertHead, rebaseHead], isBisecting] = await Promise.all([
      this.refsExist(["MERGE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD", "REBASE_HEAD"]),
      this.isBisecting(),
    ]);

    if (mergeHead) {
      return { kind: "merging", hasConflicts: await this.hasUnmergedFiles() };
    }
    if (cherryPickHead) {
      return { kind: "cherry-picking", hasConflicts: await this.hasUnmergedFiles() };
    }
    if (revertHead) {
      return { kind: "reverting", hasConflicts: await this.hasUnmergedFiles() };
    }
    if (rebaseHead) {
      return { kind: "rebasing", step: 0, total: 0, hasConflicts: await this.hasUnmergedFiles() };
    }
    if (isBisecting) {
      return { kind: "bisecting" };
    }
    // Checked last: it is the only probe that spawns git only for this purpose, and the states above win when combined
    if (await this.isApplyingMailbox()) {
      return { kind: "applying-mailbox", hasConflicts: await this.hasUnmergedFiles() };
    }
    return { kind: "clean" };
  }

  /** For each of `names` (pseudo-refs like `MERGE_HEAD`), whether it resolves to an object, in order, with one process. */
  private async refsExist(names: readonly string[]): Promise<readonly boolean[]> {
    const result = await this.execute(commands.catFileBatchCheck(), { stdin: new TextEncoder().encode(`${names.join("\n")}\n`), acceptExitCodes: [1, 128] });
    const lines = result.stdout.split("\n");
    // A missing name answers "<name> missing"; anything else is an object line
    return names.map((_name, index) => lines[index] !== undefined && lines[index] !== "" && !lines[index].endsWith(" missing"));
  }

  /** A patch (`git am`) that stopped half-way, e.g. because its hunks do not apply: the UI offers Continue / Skip / Abort. */
  private async isApplyingMailbox(): Promise<boolean> {
    const result = await this.execute(commands.amInProgress(), { acceptExitCodes: [1, 128] });
    return result.exitCode === 0;
  }

  /** `refs/bisect/*` don't exist until the first `good`/`bad` mark, so `bisect log`'s exit code is the only reliable signal right after `bisect start`. */
  private async isBisecting(): Promise<boolean> {
    const result = await this.execute(commands.bisectLog(), { acceptExitCodes: [1] });
    return result.exitCode === 0;
  }

  private async hasUnmergedFiles(): Promise<boolean> {
    const conflicts = await this.getConflictedFilePaths();
    return conflicts.length > 0;
  }

  /** Paths with an unresolved conflict: any index entry at stage 2 or 3 (ours/theirs). */
  async getConflictedFilePaths(): Promise<readonly RelativePath[]> {
    const conflicts = await this.getConflicts();
    return conflicts.map((conflict) => conflict.filename);
  }

  /**
   * Full 3-way conflict detail (Original: `MergeConflictHandler`'s listing) — `base`/`local`/`remote`
   * come from index stage 1/2/3; any side can be `undefined` (e.g. an add/add conflict has no base).
   */
  async getConflicts(): Promise<readonly Conflict[]> {
    const result = await this.execute(commands.lsFilesStage(), {});
    const entries = parseLsFilesStageOutput(result.stdout);
    const byPath = new Map<RelativePath, { base: ConflictedFile | undefined; local: ConflictedFile | undefined; remote: ConflictedFile | undefined }>();
    for (const entry of entries) {
      if (entry.stage === 0) {
        continue; // stage 0 = no conflict on this path
      }
      const sides = byPath.get(entry.path) ?? { base: undefined, local: undefined, remote: undefined };
      const side: ConflictedFile = { objectId: entry.objectId, mode: entry.mode };
      if (entry.stage === 1) {
        sides.base = side;
      } else if (entry.stage === 2) {
        sides.local = side;
      } else if (entry.stage === 3) {
        sides.remote = side;
      }
      byPath.set(entry.path, sides);
    }
    return [...byPath.entries()].map(([filename, sides]) => ({ filename, ...sides }));
  }

  // ---------------------------------------------------------------------
  // Refs & revisions
  // ---------------------------------------------------------------------

  async getRefs(filter: RefsFilter = "all"): Promise<readonly GitRef[]> {
    // Not cached: refs also change through git run outside this app (a terminal commit, another
    // GUI), and a stale ref list would decorate the wrong commits until the next in-app command.
    const result = await this.execute(commands.getRefs(filter));
    return parseForEachRefOutput(result.stdout);
  }

  /** Not yet streaming/batched — `RevisionService` (Phase 1 services) wraps this for the UI. */
  async getRevisions(options: LogOptions = {}): Promise<readonly GitRevision[]> {
    const result = await this.execute(commands.log(options));
    return parseLogOutput(result.stdout);
  }

  /**
   * `git log` for `options` left running and read a page at a time (see `GitLogStream`); `maxCount` and
   * `skip` are ignored, the reader decides how much it pulls. Like any read it takes no optional locks.
   * Not limited by the read slots: between pages it sits idle, blocked on its own output.
   */
  openLogStream(options: LogOptions): RevisionStream {
    // The whole history: the reader pulls as much of it as each page needs
    const command = commands.log(withoutPaging(options));
    const process = this.runner.run({ argv: command.argv, cwd: this.workingDir, env: READ_ENV });
    return new GitLogStream(process, this.codec, this.encoding, command.argv);
  }

  async getRevision(objectId: ObjectId): Promise<GitRevision | undefined> {
    const revisions = await this.getRevisions({ extraArgs: [objectId], maxCount: 1 });
    const revision = revisions[0];
    if (revision === undefined) {
      return undefined;
    }
    // Notes are not part of the log format (most commits have none), so they are read per commit;
    // `git notes show` exits 1 when the commit has no note, which is an empty string, not an error.
    const note = await this.execute(commands.notesShow(objectId), { acceptExitCodes: [1] });
    return { ...revision, notes: note.stdout.trim() };
  }

  async getMergeBase(revisions: readonly string[]): Promise<ObjectId | undefined> {
    const result = await this.execute(commands.mergeBase(revisions), { acceptExitCodes: [1] });
    return tryParseObjectId(result.stdout.trim());
  }

  async getDescribe(revision: string, options: { readonly tags?: boolean; readonly always?: boolean } = {}): Promise<string | undefined> {
    const result = await this.execute(commands.describe(revision, options), { acceptExitCodes: [128] });
    const text = result.stdout.trim();
    return text.length === 0 ? undefined : text;
  }

  /** Every local branch with its upstream and ahead/behind counts, in one `for-each-ref` call. */
  async getBranchTracking(): Promise<readonly BranchTracking[]> {
    const result = await this.execute(commands.branchTracking());
    return parseBranchTracking(result.stdout);
  }

  /** Whole folders that git ignores and that hold nothing tracked (`dist`, `node_modules`, `.venv`), for the file watcher. */
  async getIgnoredDirectories(): Promise<readonly string[]> {
    const result = await this.execute(commands.listIgnoredDirectories());
    return parseIgnoredDirectories(result.stdout);
  }

  /** Branch ref names containing `objectId` (`refs/heads/x`, and `refs/remotes/...` when `includeRemote`). */
  async getBranchesContaining(objectId: string, includeRemote: boolean): Promise<readonly string[]> {
    const result = await this.execute(commands.branchesContaining(objectId, { remote: includeRemote }), { acceptExitCodes: [128] });
    return result.stdout.split("\n").filter((line) => line.length > 0);
  }

  /** Full ref names (heads, remotes, tags) that contain the commit, from one process. */
  async getRefsContaining(objectId: string): Promise<readonly string[]> {
    const result = await this.execute(commands.refsContaining(objectId), { acceptExitCodes: [128] });
    return result.stdout.split("\n").filter((line) => line.length > 0);
  }

  async getTagsContaining(objectId: string): Promise<readonly string[]> {
    const result = await this.execute(commands.tagsContaining(objectId), { acceptExitCodes: [128] });
    return result.stdout.split("\n").filter((line) => line.length > 0);
  }

  async getStashes(): Promise<readonly Stash[]> {
    const result = await this.execute(commands.stashList());
    return parseStashListOutput(result.stdout);
  }

  async getReflog(ref = "HEAD"): Promise<readonly ReflogEntry[]> {
    const result = await this.execute(commands.reflog(ref));
    return parseReflogOutput(result.stdout);
  }

  // ---------------------------------------------------------------------
  // Status & diff
  // ---------------------------------------------------------------------

  async getStatus(options: StatusOptions = {}): Promise<readonly GitItemStatus[]> {
    const result = await this.execute(commands.status(options));
    return parseStatusPorcelainV2(result.stdout);
  }

  async getDiffFiles(options: DiffOptions = {}): Promise<readonly GitItemStatus[]> {
    const result = await this.execute(commands.diffNameStatus(options));
    return parseDiffNameStatus(result.stdout);
  }

  /** Added/removed line counts per changed file (`git diff --numstat`); binary files carry `undefined` counts. */
  async getDiffNumstat(options: DiffOptions = {}): Promise<readonly DiffNumstatEntry[]> {
    const result = await this.execute(commands.diffNumstat(options));
    return parseDiffNumstat(result.stdout);
  }

  async getDiffContent(path: string, options: DiffOptions & { readonly contextLines?: number; readonly noIndex?: boolean } = {}): Promise<string> {
    // `diff --no-index` exits 1 (not 0) when the two sides differ — the norm for this untracked-file
    // case, not an error — so it must be explicitly accepted, unlike every other (indexed) diff form.
    const result = await this.execute(commands.diffFile(path, options), options.noIndex === true ? { acceptExitCodes: [1] } : {});
    return result.stdout;
  }

  /** Raw file content at a revision, e.g. `getFileContent("main", "src/a.ts")`. */
  async getFileContent(revision: string, path: string): Promise<string> {
    const result = await this.execute(commands.showObject(`${revision}:${path}`));
    return result.stdout;
  }

  async getTree(revision: string, options: { readonly recursive?: boolean; readonly path?: string } = {}): Promise<readonly TreeEntry[]> {
    const result = await this.execute(commands.lsTree(revision, options));
    return parseLsTreeOutput(result.stdout);
  }

  async getBlame(path: string, revision?: string): Promise<readonly BlameLine[]> {
    const result = await this.execute(commands.blame(path, revision));
    return parseBlamePorcelain(result.stdout);
  }

  // ---------------------------------------------------------------------
  // Remotes
  // ---------------------------------------------------------------------

  async getRemotes(): Promise<readonly Remote[]> {
    const result = await this.execute(commands.remoteVerbose());
    const byName = new Map<string, { fetchUrl: string | undefined; pushUrl: string | undefined }>();
    for (const line of result.stdout.split("\n")) {
      // "<name>\t<url> (fetch|push)"
      const match = /^(\S+)\t(\S+) \((fetch|push)\)$/.exec(line);
      if (match === null) {
        continue;
      }
      const [, name, url, kind] = match;
      if (name === undefined || url === undefined) {
        continue;
      }
      const entry = byName.get(name) ?? { fetchUrl: undefined, pushUrl: undefined };
      if (kind === "fetch") {
        entry.fetchUrl = url;
      } else {
        entry.pushUrl = url;
      }
      byName.set(name, entry);
    }
    const colors = await this.getRemoteColors();
    return [...byName.entries()].map(([name, urls]) => ({
      name,
      fetchUrl: urls.fetchUrl ?? urls.pushUrl ?? "",
      pushUrl: urls.pushUrl === urls.fetchUrl ? undefined : urls.pushUrl,
      color: colors.get(name),
    }));
  }

  /** `remote.<name>.color` of every remote that has one (the original's `GetRemoteColors`). */
  private async getRemoteColors(): Promise<ReadonlyMap<string, string>> {
    const result = await this.execute(commands.configList("local"), { acceptExitCodes: [1] });
    const colors = new Map<string, string>();
    for (const entry of parseConfigListOutput(result.stdout)) {
      const match = /^remote\.(.+)\.color$/i.exec(entry.key);
      if (match?.[1] !== undefined && entry.value.trim().length > 0) {
        colors.set(match[1], entry.value.trim());
      }
    }
    return colors;
  }

  /** Ahead/behind counts vs the branch's upstream, or `undefined` when it has none. */
  async getAheadBehind(branch: string, upstream: string): Promise<AheadBehind | undefined> {
    const result = await this.execute(commands.revParse([`--left-right`, `--count`, `${upstream}...${branch}`]), {
      acceptExitCodes: [128],
    });
    if (result.exitCode !== 0) {
      return undefined;
    }
    const [behindText, aheadText] = result.stdout.trim().split(/\s+/);
    return { ahead: Number.parseInt(aheadText ?? "0", 10), behind: Number.parseInt(behindText ?? "0", 10) };
  }

  // ---------------------------------------------------------------------
  // Config
  // ---------------------------------------------------------------------

  async getConfigEntries(scope?: "local" | "global" | "system" | "worktree"): Promise<readonly GitConfigEntry[]> {
    const result = await this.execute(commands.configList(scope), { acceptExitCodes: [1] });
    return parseConfigListOutput(result.stdout);
  }

  async getSetting(key: string): Promise<string | undefined> {
    const result = await this.execute(commands.configList(), {});
    return getLastConfigValue(parseConfigListOutput(result.stdout), key);
  }

  /** Same as {@link getSetting} today; kept distinct because effective-setting resolution may
   *  later add worktree-scoped layering that plain local config doesn't (architect §5.3). */
  async getEffectiveSetting(key: string): Promise<string | undefined> {
    return this.getSetting(key);
  }

  // ---------------------------------------------------------------------
  // Credentials (askpass bridge, convention §7.6)
  // ---------------------------------------------------------------------

  /**
   * Resolves a credential for `url` through git's own credential subsystem — any configured
   * credential helper first, falling back to `interactive.onCredentialPrompt` via `GIT_ASKPASS`
   * (wired by the `GitRunner`). This is the exact path `fetch`/`pull`/`push`/`clone` use
   * internally, so it's a faithful (and, unlike a live network op, deterministic and offline-
   * testable) way to exercise the askpass bridge.
   */
  async fillCredential(url: string, interactive?: InteractiveHooks): Promise<FilledCredential> {
    const result = await this.execute(commands.credentialFill(), { stdin: buildCredentialInput(url), interactive });
    return parseCredentialOutput(result.stdout);
  }

  // ---------------------------------------------------------------------
  // Submodules & worktrees
  // ---------------------------------------------------------------------

  async hasSubmodules(): Promise<boolean> {
    const submodules = await this.getSubmodules();
    return submodules.length > 0;
  }

  async getSubmodules(): Promise<readonly Submodule[]> {
    const [statusResult, urlsByPath] = await Promise.all([this.execute(commands.submoduleStatus(), { acceptExitCodes: [1] }), this.getSubmoduleUrls()]);
    const submodules = parseSubmoduleStatusOutput(statusResult.stdout);
    return submodules.map((submodule) => ({ ...submodule, url: urlsByPath.get(toRelativePath(submodule.path)) }));
  }

  // `.gitmodules` may not exist at all (no submodules ever configured) — git then exits non-zero
  // with a "No such file" fatal, which we treat the same as "no URLs known" rather than an error.
  private async getSubmoduleUrls(): Promise<ReadonlyMap<string, string>> {
    try {
      const result = await this.execute(commands.submoduleConfigList(), { acceptExitCodes: [0, 1, 128] });
      return parseGitmodulesUrls(result.stdout);
    } catch {
      return new Map();
    }
  }

  async getWorktrees(): Promise<readonly Worktree[]> {
    const result = await this.execute(commands.worktreeList());
    return parseWorktreeListOutput(result.stdout);
  }

  // ---------------------------------------------------------------------
  // Working-directory validity
  // ---------------------------------------------------------------------

  /** True when `workingDir` is a valid git working directory or bare repository. */
  async isValidGitWorkingDir(): Promise<boolean> {
    const result = await this.execute(commands.revParse(["--git-dir"]), { acceptExitCodes: [128] });
    return result.exitCode === 0;
  }

  async isBareRepository(): Promise<boolean> {
    const result = await this.execute(commands.revParse(["--is-bare-repository"]), { acceptExitCodes: [128] });
    return result.stdout.trim() === "true";
  }
}

/** Convenience re-export so callers building revisions/refs by hand don't need a second import. */
export { parseObjectId };

/** `options` without `maxCount`/`skip`: a streamed log reads the whole history, as far as its reader pulls. */
function withoutPaging(options: LogOptions): LogOptions {
  const whole: { -readonly [K in keyof LogOptions]: LogOptions[K] } = { ...options };
  delete whole.maxCount;
  delete whole.skip;
  return whole;
}
