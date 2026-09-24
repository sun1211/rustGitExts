/** `ResetService` / `CleanService` (architect §4.6): reset and clean, both destructive (convention §11.4). */
import { commands, type CleanMode, type ResetMode } from "../git/commands/index.js";
import type { OperationResult } from "../engines/git-repository.js";
import type { OperationService } from "./operation-service.js";

export class ResetService {
  private readonly operations: OperationService;
  constructor(operations: OperationService) {
    this.operations = operations;
  }
  reset(mode: ResetMode, options: { readonly commit?: string; readonly path?: string } = {}, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.reset(mode, options), undefined, signal);
  }
}

export class CleanService {
  private readonly operations: OperationService;
  constructor(operations: OperationService) {
    this.operations = operations;
  }
  /** Callers should call this once with `dryRun: true` for a preview before the real run (convention §11.4). */
  clean(
    mode: CleanMode,
    options: { readonly dryRun?: boolean; readonly directories?: boolean; readonly paths?: readonly string[] } = {},
    signal?: AbortSignal,
  ): Promise<OperationResult> {
    return this.operations.execute(commands.clean(mode, options), undefined, signal);
  }
}
