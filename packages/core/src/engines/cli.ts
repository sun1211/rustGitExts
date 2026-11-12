/**
 * `CliGitRepository`: a thin adapter from `GitModule` to the `GitRepository` engine interface
 * (architect §4.3 `engines/cli`). Full capability — it drives the real system `git`.
 */
import { GitError } from "../errors/index.js";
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
import type { GitCommand } from "../git/commands/types.js";
import type { DiffOptions, LogOptions, RefsFilter, StatusOptions } from "../git/commands/index.js";
import { GitModule, type GitModuleDeps } from "../git/module.js";
import type { BlameRequest, DiffRequest, DiffResult, EngineCapabilities, GitRepository, OperationResult, OperationSink } from "./git-repository.js";
import type { InteractiveHooks } from "../interfaces/git-runner.js";
import type { RevisionStream } from "../git/log-stream.js";

/** The cli engine supports every feature — it is the system `git` binary itself (architect §4.5). */
const FULL_CAPABILITIES: EngineCapabilities = {
  log: "full",
  status: "full",
  diff: "full",
  blame: "full",
  commit: "full",
  amend: "full",
  "stage-lines": "full",
  branch: "full",
  tag: "full",
  checkout: "full",
  merge: "full",
  rebase: "full",
  "rebase-interactive": "full",
  "cherry-pick": "full",
  revert: "full",
  reset: "full",
  stash: "full",
  clean: "full",
  fetch: "full",
  pull: "full",
  push: "full",
  clone: "full",
  "remotes-ssh": "full",
  "remotes-https": "full",
  submodules: "full",
  worktrees: "full",
  "sparse-checkout": "full",
  bisect: "full",
  reflog: "full",
  notes: "full",
  "gpg-sign": "full",
  "gpg-verify": "full",
  "format-patch": "full",
  "apply-patch": "full",
  archive: "full",
  gc: "full",
  fsck: "full",
  lfs: "full",
  hooks: "full",
  "external-tools": "full",
  console: "full",
};

export class CliGitRepository implements GitRepository {
  readonly capabilities = FULL_CAPABILITIES;
  readonly workingDir: string;
  private readonly module: GitModule;

  constructor(deps: GitModuleDeps) {
    this.workingDir = deps.workingDir;
    this.module = new GitModule(deps);
  }

  background(): GitRepository {
    // The same repository, its reads at background priority: `module.background()` shares the slots and the cache
    const view = Object.create(this) as { module: GitModule };
    view.module = this.module.background();
    return view as unknown as GitRepository;
  }

  getState(): Promise<RepoState> {
    return this.module.getState();
  }

  /**
   * Yields the whole result as one batch. `RevisionService` (Phase 1 services) is responsible for
   * requesting bounded windows via `LogOptions.maxCount` and issuing follow-up reads — the engine
   * itself doesn't paginate.
   */
  async *readRevisions(filter: LogOptions, signal?: AbortSignal): AsyncIterable<readonly GitRevision[]> {
    signal?.throwIfAborted();
    const revisions = await this.module.getRevisions(filter);
    signal?.throwIfAborted();
    yield revisions;
  }

  openRevisionStream(filter: LogOptions): RevisionStream {
    return this.module.openLogStream(filter);
  }

  getRefs(query?: RefsFilter): Promise<readonly GitRef[]> {
    return this.module.getRefs(query);
  }

  getStatus(query?: StatusOptions): Promise<readonly GitItemStatus[]> {
    return this.module.getStatus(query);
  }

  getChangedFiles(request?: DiffOptions): Promise<readonly GitItemStatus[]> {
    return this.module.getDiffFiles(request ?? {});
  }

  getDiffStat(request?: DiffOptions): Promise<readonly DiffNumstatEntry[]> {
    return this.module.getDiffNumstat(request ?? {});
  }

  async getDiff(request: DiffRequest): Promise<DiffResult> {
    const patch = await this.module.getDiffContent(request.path, request);
    return { patch };
  }

  async getBlame(request: BlameRequest): Promise<readonly BlameLine[]> {
    return this.module.getBlame(request.path, request.revision);
  }

  getFileContent(revision: string, path: string): Promise<string> {
    return this.module.getFileContent(revision, path);
  }

  getConflictedFilePaths(): Promise<readonly RelativePath[]> {
    return this.module.getConflictedFilePaths();
  }

  getConflicts(): Promise<readonly Conflict[]> {
    return this.module.getConflicts();
  }

  getReflog(ref?: string): Promise<readonly ReflogEntry[]> {
    return this.module.getReflog(ref);
  }

  getSubmodules(): Promise<readonly Submodule[]> {
    return this.module.getSubmodules();
  }

  getWorktrees(): Promise<readonly Worktree[]> {
    return this.module.getWorktrees();
  }

  getMergeBase(revisions: readonly string[]): Promise<ObjectId | undefined> {
    return this.module.getMergeBase(revisions);
  }

  getCurrentBranch(): Promise<string | undefined> {
    return this.module.getCurrentBranch();
  }

  getRevision(objectId: ObjectId): Promise<GitRevision | undefined> {
    return this.module.getRevision(objectId);
  }

  getRemotes(): Promise<readonly Remote[]> {
    return this.module.getRemotes();
  }

  getStashes(): Promise<readonly Stash[]> {
    return this.module.getStashes();
  }

  getBranchTracking(): Promise<readonly BranchTracking[]> {
    return this.module.getBranchTracking();
  }

  getIgnoredDirectories(): Promise<readonly string[]> {
    return this.module.getIgnoredDirectories();
  }

  getAheadBehind(branch: string, upstream: string): Promise<AheadBehind | undefined> {
    return this.module.getAheadBehind(branch, upstream);
  }

  getBranchesContaining(objectId: string, includeRemote: boolean): Promise<readonly string[]> {
    return this.module.getBranchesContaining(objectId, includeRemote);
  }

  getRefsContaining(objectId: string): Promise<readonly string[]> {
    return this.module.getRefsContaining(objectId);
  }

  getTagsContaining(objectId: string): Promise<readonly string[]> {
    return this.module.getTagsContaining(objectId);
  }

  getDescribe(revision: string, options?: { readonly tags?: boolean; readonly always?: boolean }): Promise<string | undefined> {
    return this.module.getDescribe(revision, options);
  }

  getTree(revision: string, options?: { readonly recursive?: boolean; readonly path?: string }): Promise<readonly TreeEntry[]> {
    return this.module.getTree(revision, options);
  }

  getConfigEntries(scope?: "local" | "global" | "system" | "worktree"): Promise<readonly GitConfigEntry[]> {
    return this.module.getConfigEntries(scope);
  }

  fillCredential(url: string, interactive?: InteractiveHooks): Promise<FilledCredential> {
    return this.module.fillCredential(url, interactive);
  }

  async execute(command: GitCommand, sink?: OperationSink, signal?: AbortSignal, interactive?: InteractiveHooks): Promise<OperationResult> {
    try {
      const result = await rejectOnAbort(this.module.execute(command, { signal, interactive, onStderr: sink?.onProgress }), signal);
      sink?.onOutput?.(result.stdout);
      return { kind: "succeeded", stdout: result.stdout, stderr: result.stderr, exitCode: result.exitCode };
    } catch (error) {
      // Cancellation surfaces as "no error" to the UI (convention §10); the caller checks `kind`.
      if (signal?.aborted === true) {
        return { kind: "cancelled", stdout: "", stderr: "", exitCode: -1 };
      }
      if (error instanceof GitError) {
        return { kind: "failed", stdout: "", stderr: error.stderr, exitCode: error.exitCode };
      }
      throw error;
    }
  }
}

/**
 * Settles as soon as `signal` aborts, without waiting for `promise`. Killing `git push` closes its own
 * pipes, but a child it started (a hook, an ssh helper) can hold them open for a while, and "Stop"
 * must not look like it did nothing in the meantime. The abandoned promise's outcome is ignored.
 */
function rejectOnAbort<T>(promise: Promise<T>, signal: AbortSignal | undefined): Promise<T> {
  if (signal === undefined) {
    return promise;
  }
  return new Promise<T>((resolve, reject) => {
    const onAbort = (): void => reject(new Error("aborted"));
    if (signal.aborted) {
      onAbort();
    }
    signal.addEventListener("abort", onAbort);
    promise.then(resolve, reject).finally(() => signal.removeEventListener("abort", onAbort));
  });
}
