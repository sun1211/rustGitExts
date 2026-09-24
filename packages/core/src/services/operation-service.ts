/**
 * `OperationService` (architect §4.6): runs every mutating/remote command through the engine,
 * fires `repoChanged` when it succeeds and `changesRepoState` is true, and gives callers a single
 * place to add streamed output / progress / cancel later (Original: the process-dialog model,
 * `FormProcess`/`FormRemoteProcess`).
 */
import type { GitCommand } from "../git/commands/types.js";
import type { GitRepository, OperationResult, OperationSink } from "../engines/git-repository.js";
import type { RepoChangedBus } from "./repo-changed-bus.js";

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

  /** Runs `command`; fires `repoChanged` only on a successful, state-changing command. */
  async execute(command: GitCommand, sink?: OperationSink, signal?: AbortSignal): Promise<OperationResult> {
    const result = await this.repository.execute(command, sink, signal);
    // A cancelled or failed command never touched the repo in a way worth invalidating stores for
    // (a failed command may have partially run, but callers re-read status explicitly if needed).
    if (result.kind === "succeeded" && command.changesRepoState) {
      this.bus.notify(this.repoId, "operation");
    }
    return result;
  }
}
