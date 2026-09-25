/**
 * `OperationService` (architect §4.6): runs every mutating/remote command through the engine,
 * fires `repoChanged` when it succeeds and `changesRepoState` is true, and gives callers a single
 * place to add streamed output / progress / cancel later (Original: the process-dialog model,
 * `FormProcess`/`FormRemoteProcess`).
 */
import type { GitCommand } from "../git/commands/types.js";
import type { GitRepository, OperationResult, OperationSink } from "../engines/git-repository.js";
import type { RepoChangedBus } from "./repo-changed-bus.js";
import type { InteractiveHooks } from "../interfaces/git-runner.js";

export interface OperationServiceDeps {
  readonly repository: GitRepository;
  readonly bus: RepoChangedBus;
  readonly repoId: string;
}

export class OperationService {
  private readonly repository: GitRepository;
  private readonly bus: RepoChangedBus;
  private readonly repoId: string;

  constructor(deps: OperationServiceDeps) {
    this.repository = deps.repository;
    this.bus = deps.bus;
    this.repoId = deps.repoId;
  }

  /**
   * Runs `command`; fires `repoChanged` on a successful, state-changing command, and also on a
   * *failed* one when `notifyOnFailure` is set. That's for merge/rebase/cherry-pick/revert/am:
   * git exits non-zero for an ordinary conflict too, but the repo genuinely changed (MERGE_HEAD,
   * a dirty index) and the conflict-resolution UI needs the stores to refetch and show it.
   */
  async execute(
    command: GitCommand,
    sink?: OperationSink,
    signal?: AbortSignal,
    options: { readonly notifyOnFailure?: boolean; readonly interactive?: InteractiveHooks } = {},
  ): Promise<OperationResult> {
    const result = await this.repository.execute(command, sink, signal, options.interactive);
    const shouldNotify = command.changesRepoState && (result.kind === "succeeded" || (result.kind === "failed" && options.notifyOnFailure === true));
    if (shouldNotify) {
      this.bus.notify(this.repoId, "operation");
    }
    return result;
  }
}
