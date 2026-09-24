/** `CheckoutService` (architect §4.6): branch/revision checkout with a local-changes action. */
import { commands, type CheckoutBranchOptions, type LocalChangesAction } from "../git/commands/index.js";
import type { OperationResult } from "../engines/git-repository.js";
import type { OperationService } from "./operation-service.js";

export class CheckoutService {
  private readonly operations: OperationService;

  constructor(operations: OperationService) {
    this.operations = operations;
  }

  checkoutBranch(branchName: string, options: CheckoutBranchOptions = {}, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.checkoutBranch(branchName, options), undefined, signal);
  }

  checkoutRevision(revision: string, localChanges: LocalChangesAction = "dont-change", signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.checkoutRevision(revision, localChanges), undefined, signal);
  }
}
