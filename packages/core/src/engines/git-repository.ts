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
import type { AheadBehind, BranchTracking, Remote } from "../domain/models/remote.js";
import type { Stash } from "../domain/models/stash.js";
import type { DiffNumstatEntry, GitConfigEntry, TreeEntry } from "../git/parsers/index.js";
import type { GitCommand } from "../git/commands/types.js";
import type { DiffOptions, LogOptions, RefsFilter, StatusOptions } from "../git/commands/index.js";
import type { InteractiveHooks } from "../interfaces/git-runner.js";
import type { RevisionStream } from "../git/log-stream.js";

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
  /** Untracked file: diff it against git's `/dev/null` instead of the index (see `commands.diffFile`). */
  readonly noIndex?: boolean;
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
  /** Live stderr text while the command runs: git's transfer progress ("Writing objects:  62% (186/300)"). */
  onProgress?(text: string): void;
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
  /**
   * The whole history `filter` describes (`maxCount`/`skip` ignored) as one open stream, read a page at
   * a time. Optional: an engine without it is paged with `readRevisions` and `skip` instead.
   */
  openRevisionStream?(filter: LogOptions): RevisionStream;
  getRefs(query?: RefsFilter): Promise<readonly GitRef[]>;
  getStatus(query?: StatusOptions): Promise<readonly GitItemStatus[]>;
  /** The changed-file list between two revisions (or index/worktree when they're omitted) — the file picker for a diff/commit view. */
  getChangedFiles(request?: DiffOptions): Promise<readonly GitItemStatus[]>;
  /** Added/removed line counts per changed file for the same selection `getChangedFiles` lists (untracked files have no diff, so none). */
  getDiffStat(request?: DiffOptions): Promise<readonly DiffNumstatEntry[]>;
  getDiff(request: DiffRequest): Promise<DiffResult>;
  getBlame(request: BlameRequest, signal?: AbortSignal): Promise<readonly BlameLine[]>;
  getFileContent(revision: string, path: string): Promise<string>;
  getConflictedFilePaths(): Promise<readonly RelativePath[]>;
  getConflicts(): Promise<readonly Conflict[]>;
  getReflog(ref?: string): Promise<readonly ReflogEntry[]>;
  getSubmodules(): Promise<readonly Submodule[]>;
  getWorktrees(): Promise<readonly Worktree[]>;
  getMergeBase(revisions: readonly string[]): Promise<ObjectId | undefined>;
  /** The checked-out branch's short name, or `undefined` on a detached HEAD. */
  getCurrentBranch(): Promise<string | undefined>;
  /** One commit with its full body and notes (the commit-info panel), or `undefined` if it doesn't exist. */
  getRevision(objectId: ObjectId): Promise<GitRevision | undefined>;
  getRemotes(): Promise<readonly Remote[]>;
  getStashes(): Promise<readonly Stash[]>;
  /**
   * The same repository with every read it runs waiting at background priority (docs/plan/04-performance R5-03): for
   * work nobody is waiting for. The user's own reads (the history page, commit details, a diff) overtake it in the queue
   * and at most two background reads run at once. An engine without a read queue returns itself.
   */
  background(): GitRepository;
  getBranchTracking(): Promise<readonly BranchTracking[]>;
  /** Folders git ignores that hold nothing tracked, as relative paths (see `parseIgnoredDirectories`). */
  getIgnoredDirectories(): Promise<readonly string[]>;
  getAheadBehind(branch: string, upstream: string): Promise<AheadBehind | undefined>;
  getBranchesContaining(objectId: string, includeRemote: boolean): Promise<readonly string[]>;
  getTagsContaining(objectId: string): Promise<readonly string[]>;
  /** Full names of the branches, remote-tracking branches and tags containing the commit (one git process). */
  getRefsContaining(objectId: string): Promise<readonly string[]>;
  getDescribe(revision: string, options?: { readonly tags?: boolean; readonly always?: boolean }): Promise<string | undefined>;
  /** Files and folders at `revision` (one level, or the whole tree when `recursive`). */
  getTree(revision: string, options?: { readonly recursive?: boolean; readonly path?: string }): Promise<readonly TreeEntry[]>;
  /** Layered `git config --list` entries, optionally restricted to one scope. */
  getConfigEntries(scope?: "local" | "global" | "system" | "worktree"): Promise<readonly GitConfigEntry[]>;
  /** Resolves a credential for `url` via git's credential subsystem (helper, then `GIT_ASKPASS` through `interactive`) — convention §7.6. */
  fillCredential(url: string, interactive?: InteractiveHooks): Promise<FilledCredential>;

  /** Runs any `GitCommand` — the general escape hatch mutating services use via `OperationService`. `interactive` answers askpass/credential prompts the command may raise (fetch/pull/push/clone). */
  execute(command: GitCommand, sink?: OperationSink, signal?: AbortSignal, interactive?: InteractiveHooks): Promise<OperationResult>;
}
