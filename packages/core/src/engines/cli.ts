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
import type { GitCommand } from "../git/commands/types.js";
import type { DiffOptions, LogOptions, RefsFilter, StatusOptions } from "../git/commands/index.js";
import { GitModule, type GitModuleDeps } from "../git/module.js";
import type { BlameRequest, DiffRequest, DiffResult, EngineCapabilities, GitRepository, OperationResult, OperationSink } from "./git-repository.js";
import type { InteractiveHooks } from "../interfaces/git-runner.js";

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

  getRefs(query?: RefsFilter): Promise<readonly GitRef[]> {
    return this.module.getRefs(query);
  }

  getStatus(query?: StatusOptions): Promise<readonly GitItemStatus[]> {
    return this.module.getStatus(query);
  }

  getChangedFiles(request?: DiffOptions): Promise<readonly GitItemStatus[]> {
    return this.module.getDiffFiles(request ?? {});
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

  fillCredential(url: string, interactive?: InteractiveHooks): Promise<FilledCredential> {
    return this.module.fillCredential(url, interactive);
  }

  async execute(command: GitCommand, sink?: OperationSink, signal?: AbortSignal, interactive?: InteractiveHooks): Promise<OperationResult> {
    try {
      const result = await this.module.execute(command, { signal, interactive });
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
