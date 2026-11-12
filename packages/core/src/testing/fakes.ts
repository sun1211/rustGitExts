/**
 * In-memory fakes for core's platform interfaces, used by service unit tests (convention §15).
 * Dev-only: this module is never imported outside `test/` (enforced by dependency-cruiser).
 */
import type { Clock, GitProcess, GitProcessExit, GitRunner, GitRunRequest, InteractiveHooks, KeyValueStore } from "../interfaces/index.js";
import type { ObjectId, RelativePath } from "../domain/primitives.js";
import type { GitRevision } from "../domain/models/revision.js";
import type { GitRef } from "../domain/models/refs.js";
import type { GitItemStatus } from "../domain/models/status.js";
import type { RepoState } from "../domain/models/repo-state.js";
import type { BlameLine } from "../domain/models/blame.js";
import type { Conflict } from "../domain/models/conflict.js";
import type { ReflogEntry } from "../git/parsers/reflog.js";
import type { FilledCredential } from "../git/parsers/credential.js";
import type { Submodule, Worktree } from "../domain/models/submodule.js";
import type { AheadBehind, BranchTracking, Remote } from "../domain/models/remote.js";
import type { Stash } from "../domain/models/stash.js";
import type { DiffNumstatEntry, GitConfigEntry, TreeEntry } from "../git/parsers/index.js";
import type {
  BlameRequest,
  DiffRequest,
  DiffResult,
  EngineCapabilities,
  GitRepository,
  OperationResult,
  OperationSink,
} from "../engines/git-repository.js";
import type { GitCommand } from "../git/commands/types.js";
import type { DiffOptions, LogOptions, RefsFilter, StatusOptions } from "../git/commands/index.js";

/** A scripted git process result: fixed stdout/stderr bytes and an exit code. */
export interface FakeGitRunResult {
  readonly stdout: Uint8Array;
  readonly stderr: Uint8Array;
  readonly exitCode: number;
}

function toAsyncIterable(bytes: Uint8Array): AsyncIterable<Uint8Array> {
  return {
    async *[Symbol.asyncIterator]() {
      if (bytes.length > 0) {
        yield bytes;
      }
    },
  };
}

/**
 * A `GitRunner` that replays scripted results instead of spawning a process (Original intent:
 * `FakeGitRunner` mentioned in convention §15, "replaying recorded output").
 */
export class FakeGitRunner implements GitRunner {
  readonly info = { gitVersion: "2.53.0", platform: "linux" as const };
  readonly calls: GitRunRequest[] = [];
  private readonly results: FakeGitRunResult[];
  private nextIndex = 0;

  constructor(results: readonly FakeGitRunResult[] = []) {
    this.results = [...results];
  }

  /** Queues the next result(s) to hand back, in call order. */
  enqueue(...results: readonly FakeGitRunResult[]): void {
    this.results.push(...results);
  }

  run(request: GitRunRequest): GitProcess {
    this.calls.push(request);
    const result = this.results[this.nextIndex] ?? { stdout: new Uint8Array(), stderr: new Uint8Array(), exitCode: 0 };
    this.nextIndex += 1;
    const exit: Promise<GitProcessExit> = Promise.resolve({ code: result.exitCode });
    return {
      stdout: toAsyncIterable(result.stdout),
      stderr: toAsyncIterable(result.stderr),
      exit,
      kill: () => undefined,
    };
  }
}

/** An in-memory `KeyValueStore` for settings/history tests. */
export class FakeKeyValueStore implements KeyValueStore {
  private readonly data = new Map<string, string>();
  get(key: string): string | undefined {
    return this.data.get(key);
  }
  set(key: string, value: string): void {
    this.data.set(key, value);
  }
  delete(key: string): void {
    this.data.delete(key);
  }
}

/** A `Clock` with a settable, monotonically-advanceable time, for deterministic service tests. */
export class FakeClock implements Clock {
  private currentMs: number;
  constructor(startMs = 0) {
    this.currentMs = startMs;
  }
  now(): number {
    return this.currentMs;
  }
  advance(ms: number): void {
    this.currentMs += ms;
  }
}

const FULL_CAPABILITIES: EngineCapabilities = new Proxy({} as EngineCapabilities, { get: () => "full" });

/**
 * A `GitRepository` fake for service unit tests: scripted return values per method, plus a log of
 * every `execute()` call so tests can assert which `GitCommand` a service issued.
 */
export class FakeGitRepository implements GitRepository {
  readonly capabilities = FULL_CAPABILITIES;
  readonly workingDir: string;
  readonly executedCommands: GitCommand[] = [];

  state: RepoState = { kind: "clean" };
  revisionBatches: readonly (readonly GitRevision[])[] = [];
  refs: readonly GitRef[] = [];
  status: readonly GitItemStatus[] = [];
  diffResult: DiffResult = { patch: "" };
  blameLines: readonly BlameLine[] = [];
  fileContent = "";
  conflictedPaths: readonly RelativePath[] = [];
  conflicts: readonly Conflict[] = [];
  reflogEntries: readonly ReflogEntry[] = [];
  submodules: readonly Submodule[] = [];
  worktrees: readonly Worktree[] = [];
  mergeBaseResult: ObjectId | undefined;
  filledCredential: FilledCredential = {};
  /** Every `interactive` hook passed to `execute()`/`fillCredential()`, for asserting a service threaded it through. */
  readonly interactiveHooks: (InteractiveHooks | undefined)[] = [];
  /** The result `execute()` returns for every call, unless `executeResults` has more entries queued. */
  defaultExecuteResult: OperationResult = { kind: "succeeded", stdout: "", stderr: "", exitCode: 0 };
  executeResults: OperationResult[] = [];
  /** Stderr text `execute()` reports to the sink's `onProgress` before it settles (git's live progress). */
  progressChunks: string[] = [];
  /** When set, `execute()` waits on it, and settles as `cancelled` if its signal aborts first (a command that takes a while). */
  executeGate: Promise<void> | undefined;

  constructor(workingDir = "/repo") {
    this.workingDir = workingDir;
  }

  getState(): Promise<RepoState> {
    return Promise.resolve(this.state);
  }

  /** Every `LogOptions` a caller passed to `readRevisions()`, so tests can assert `skip`/`maxCount`. */
  readonly readRevisionCalls: LogOptions[] = [];

  /** Applies `skip`/`maxCount` over the flattened `revisionBatches`, mimicking `git log --skip`. */
  async *readRevisions(filter: LogOptions, signal?: AbortSignal): AsyncIterable<readonly GitRevision[]> {
    this.readRevisionCalls.push(filter);
    signal?.throwIfAborted();
    const all = this.revisionBatches.flat();
    const skip = filter.skip ?? 0;
    const end = filter.maxCount === undefined ? undefined : skip + filter.maxCount;
    yield all.slice(skip, end);
  }

  getRefs(_query?: RefsFilter): Promise<readonly GitRef[]> {
    return Promise.resolve(this.refs);
  }

  getStatus(_query?: StatusOptions): Promise<readonly GitItemStatus[]> {
    return Promise.resolve(this.status);
  }

  getChangedFiles(_request?: DiffOptions): Promise<readonly GitItemStatus[]> {
    return Promise.resolve(this.status);
  }

  getDiffStat(_request?: DiffOptions): Promise<readonly DiffNumstatEntry[]> {
    return Promise.resolve([]);
  }

  getDiff(_request: DiffRequest): Promise<DiffResult> {
    return Promise.resolve(this.diffResult);
  }

  getBlame(_request: BlameRequest): Promise<readonly BlameLine[]> {
    return Promise.resolve(this.blameLines);
  }

  getFileContent(_revision: string, _path: string): Promise<string> {
    return Promise.resolve(this.fileContent);
  }

  getConflictedFilePaths(): Promise<readonly RelativePath[]> {
    return Promise.resolve(this.conflictedPaths);
  }

  getConflicts(): Promise<readonly Conflict[]> {
    return Promise.resolve(this.conflicts);
  }

  getReflog(_ref?: string): Promise<readonly ReflogEntry[]> {
    return Promise.resolve(this.reflogEntries);
  }

  getSubmodules(): Promise<readonly Submodule[]> {
    return Promise.resolve(this.submodules);
  }

  getWorktrees(): Promise<readonly Worktree[]> {
    return Promise.resolve(this.worktrees);
  }

  getMergeBase(_revisions: readonly string[]): Promise<ObjectId | undefined> {
    return Promise.resolve(this.mergeBaseResult);
  }

  currentBranch: string | undefined = "main";
  revisionById = new Map<ObjectId, GitRevision>();
  remotes: readonly Remote[] = [];
  stashes: readonly Stash[] = [];
  branchTracking: readonly BranchTracking[] = [];
  branchesContaining: readonly string[] = [];
  tagsContaining: readonly string[] = [];
  describeResult: string | undefined;
  treeEntries: readonly TreeEntry[] = [];
  configEntries: readonly GitConfigEntry[] = [];

  getCurrentBranch(): Promise<string | undefined> {
    return Promise.resolve(this.currentBranch);
  }

  getRevision(objectId: ObjectId): Promise<GitRevision | undefined> {
    return Promise.resolve(this.revisionById.get(objectId));
  }

  getRemotes(): Promise<readonly Remote[]> {
    return Promise.resolve(this.remotes);
  }

  getStashes(): Promise<readonly Stash[]> {
    return Promise.resolve(this.stashes);
  }

  getBranchTracking(): Promise<readonly BranchTracking[]> {
    return Promise.resolve(this.branchTracking);
  }

  background(): GitRepository {
    return this;
  }

  ignoredDirectories: readonly string[] = [];
  getIgnoredDirectories(): Promise<readonly string[]> {
    return Promise.resolve(this.ignoredDirectories);
  }

  getAheadBehind(_branch: string, _upstream: string): Promise<AheadBehind | undefined> {
    return Promise.resolve(undefined);
  }

  getBranchesContaining(_objectId: string, _includeRemote: boolean): Promise<readonly string[]> {
    return Promise.resolve(this.branchesContaining);
  }

  getRefsContaining(_objectId: string): Promise<readonly string[]> {
    return Promise.resolve([...this.branchesContaining, ...this.tagsContaining.map((tag) => `refs/tags/${tag}`)]);
  }

  getTagsContaining(_objectId: string): Promise<readonly string[]> {
    return Promise.resolve(this.tagsContaining);
  }

  getDescribe(_revision: string): Promise<string | undefined> {
    return Promise.resolve(this.describeResult);
  }

  getTree(_revision: string): Promise<readonly TreeEntry[]> {
    return Promise.resolve(this.treeEntries);
  }

  getConfigEntries(_scope?: "local" | "global" | "system" | "worktree"): Promise<readonly GitConfigEntry[]> {
    return Promise.resolve(this.configEntries);
  }

  fillCredential(_url: string, interactive?: InteractiveHooks): Promise<FilledCredential> {
    this.interactiveHooks.push(interactive);
    return Promise.resolve(this.filledCredential);
  }

  async execute(command: GitCommand, sink?: OperationSink, signal?: AbortSignal, interactive?: InteractiveHooks): Promise<OperationResult> {
    this.executedCommands.push(command);
    this.interactiveHooks.push(interactive);
    for (const chunk of this.progressChunks) {
      sink?.onProgress?.(chunk);
    }
    if (this.executeGate !== undefined) {
      const aborted = new Promise<"aborted">((resolve) => signal?.addEventListener("abort", () => resolve("aborted")));
      const outcome = await Promise.race([this.executeGate.then(() => "done" as const), aborted]);
      if (outcome === "aborted") {
        return { kind: "cancelled", stdout: "", stderr: "", exitCode: -1 };
      }
    }
    return this.executeResults.shift() ?? this.defaultExecuteResult;
  }
}
