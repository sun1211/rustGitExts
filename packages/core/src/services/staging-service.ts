/**
 * `StagingService` (architect §4.6): stage/unstage by file. Line/hunk-level staging
 * (`features/patches`) is future work — see the migration-map gap noted in the plan.
 */
import { commands } from "../git/commands/index.js";
import type { OperationResult } from "../engines/git-repository.js";
import type { OperationService } from "./operation-service.js";

export class StagingService {
  private readonly operations: OperationService;

  constructor(operations: OperationService) {
    this.operations = operations;
  }

  stageFiles(paths: readonly string[], signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.stageFiles(paths), undefined, signal);
  }

  unstageFiles(paths: readonly string[], signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.unstageFiles(paths), undefined, signal);
  }

  checkoutFiles(paths: readonly string[], signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.checkoutFiles(paths), undefined, signal);
  }

  stopTrackingFile(path: string, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.stopTrackingFile(path), undefined, signal);
  }
}
