/**
 * The `GitRepository` engine interface (architect §4.4): the one surface every service calls, so
 * services never know whether they're talking to the cli engine or (future) isogit. Implemented
 * in core (`engines/cli`, `engines/isogit`) — this is not a platform capability interface.
 */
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
import type { InteractiveHooks } from "../interfaces/git-runner.js";

/**
 * A feature an engine may fully, partly, or not at all support (architect §4.5). The UI reads
 * `capabilities` and hides/disables features from this data — it never branches on engine/platform.
 */
export type EngineFeature =
  | "log"
  | "status"
  | "diff"
  | "blame"
  | "commit"
  | "amend"
  | "stage-lines"
  | "branch"
  | "tag"
  | "checkout"
  | "merge"
  | "rebase"
  | "rebase-interactive"
  | "cherry-pick"
  | "revert"
  | "reset"
  | "stash"
  | "clean"
  | "fetch"
  | "pull"
  | "push"
  | "clone"
  | "remotes-ssh"
  | "remotes-https"
  | "submodules"
  | "worktrees"
  | "sparse-checkout"
  | "bisect"
  | "reflog"
  | "notes"
  | "gpg-sign"
  | "gpg-verify"
  | "format-patch"
  | "apply-patch"
  | "archive"
  | "gc"
  | "fsck"
  | "lfs"
  | "hooks"
  | "external-tools"
  | "console";

export type EngineCapabilityLevel = "full" | "partial" | "none";
export type EngineCapabilities = Readonly<Record<EngineFeature, EngineCapabilityLevel>>;

export interface DiffRequest extends DiffOptions {
  readonly path: string;
  readonly contextLines?: number;
}
export interface DiffResult {
  readonly patch: string;
}

export interface BlameRequest {
  readonly path: string;
  readonly revision?: string;
}

export interface OperationSink {
  onOutput?(chunk: string): void;
}
export type OperationResultKind = "succeeded" | "failed" | "cancelled";
export interface OperationResult {
  readonly kind: OperationResultKind;
  readonly stdout: string;
  readonly stderr: string;
  readonly exitCode: number;
}

/** The engine surface `services/` calls (architect §4.4). Unsupported members throw `UnsupportedByEngineError`. */
export interface GitRepository {
  readonly capabilities: EngineCapabilities;
  readonly workingDir: string;

  getState(): Promise<RepoState>;
  /** Batches of revisions, newest first (`RevisionService` streams these to the UI). */
  readRevisions(filter: LogOptions, signal?: AbortSignal): AsyncIterable<readonly GitRevision[]>;
  getRefs(query?: RefsFilter): Promise<readonly GitRef[]>;
  getStatus(query?: StatusOptions): Promise<readonly GitItemStatus[]>;
  /** The changed-file list between two revisions (or index/worktree when they're omitted) — the file picker for a diff/commit view. */
  getChangedFiles(request?: DiffOptions): Promise<readonly GitItemStatus[]>;
  getDiff(request: DiffRequest): Promise<DiffResult>;
  getBlame(request: BlameRequest, signal?: AbortSignal): Promise<readonly BlameLine[]>;
  getFileContent(revision: string, path: string): Promise<string>;
  getConflictedFilePaths(): Promise<readonly RelativePath[]>;
  getConflicts(): Promise<readonly Conflict[]>;
  getReflog(ref?: string): Promise<readonly ReflogEntry[]>;
  getSubmodules(): Promise<readonly Submodule[]>;
  getWorktrees(): Promise<readonly Worktree[]>;
  getMergeBase(revisions: readonly string[]): Promise<ObjectId | undefined>;
  /** Resolves a credential for `url` via git's credential subsystem (helper, then `GIT_ASKPASS` through `interactive`) — convention §7.6. */
  fillCredential(url: string, interactive?: InteractiveHooks): Promise<FilledCredential>;

  /** Runs any `GitCommand` — the general escape hatch mutating services use via `OperationService`. `interactive` answers askpass/credential prompts the command may raise (fetch/pull/push/clone). */
  execute(command: GitCommand, sink?: OperationSink, signal?: AbortSignal, interactive?: InteractiveHooks): Promise<OperationResult>;
}
