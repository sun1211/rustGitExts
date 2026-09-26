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
import { EventBus, type Unsubscribe } from "./event-bus.js";

/** A piece of live stderr text (git's transfer progress) from a command that is still running. */
export interface OperationProgressEvent {
  readonly repoId: string;
  readonly text: string;
}

export interface OperationServiceDeps {
  readonly repository: GitRepository;
  readonly bus: RepoChangedBus;
  readonly repoId: string;
}

export class OperationService {
  private readonly repository: GitRepository;
  private readonly bus: RepoChangedBus;
  private readonly repoId: string;
  private readonly progress = new EventBus<OperationProgressEvent>();
  /** One controller per command in flight, so "Stop" in the process window can abort them. */
  private readonly running = new Set<AbortController>();

  constructor(deps: OperationServiceDeps) {
    this.repository = deps.repository;
    this.bus = deps.bus;
    this.repoId = deps.repoId;
  }

  /** Live progress text of every running command (fetch/pull/push/clone print theirs as they go). */
  onProgress(listener: (event: OperationProgressEvent) => void): Unsubscribe {
    return this.progress.subscribe(listener);
  }

  /** Aborts every command in flight; each settles as `cancelled`. Returns how many were running. */
  cancelRunning(): number {
    const controllers = [...this.running];
    for (const controller of controllers) {
      controller.abort();
    }
    return controllers.length;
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
    // The caller's signal and "Stop" both cancel the same command
    const controller = new AbortController();
    const onCallerAbort = (): void => controller.abort();
    signal?.addEventListener("abort", onCallerAbort);
    if (signal?.aborted === true) {
      controller.abort();
    }
    this.running.add(controller);
    const relaySink: OperationSink = {
      ...sink,
      onProgress: (text) => {
        sink?.onProgress?.(text);
        this.progress.emit({ repoId: this.repoId, text });
      },
    };
    let result: OperationResult;
    try {
      result = await this.repository.execute(command, relaySink, controller.signal, options.interactive);
    } finally {
      this.running.delete(controller);
      signal?.removeEventListener("abort", onCallerAbort);
    }
    const shouldNotify = command.changesRepoState && (result.kind === "succeeded" || (result.kind === "failed" && options.notifyOnFailure === true));
    if (shouldNotify) {
      this.bus.notify(this.repoId, "operation");
    }
    return result;
  }
}
