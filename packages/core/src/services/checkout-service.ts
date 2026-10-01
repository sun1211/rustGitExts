/** `CheckoutService` (architect §4.6): branch/revision checkout with a local-changes action. */
import { commands, type CheckoutBranchOptions, type LocalChangesAction } from "../git/commands/index.js";
import type { GitRepository, OperationResult } from "../engines/git-repository.js";
import type { OperationService } from "./operation-service.js";

export class CheckoutService {
  private readonly repository: GitRepository;
  private readonly operations: OperationService;

  constructor(repository: GitRepository, operations: OperationService) {
    this.repository = repository;
    this.operations = operations;
  }

  checkoutBranch(branchName: string, options: CheckoutBranchOptions = {}, signal?: AbortSignal): Promise<OperationResult> {
    return this.withStash(options.localChanges, () => this.operations.execute(commands.checkoutBranch(branchName, options), undefined, signal), signal);
  }

  checkoutRevision(revision: string, localChanges: LocalChangesAction = "dont-change", signal?: AbortSignal): Promise<OperationResult> {
    return this.withStash(localChanges, () => this.operations.execute(commands.checkoutRevision(revision, localChanges), undefined, signal), signal);
  }

  /**
   * "Stash" isn't a `git checkout` flag — there's no such thing, unlike `--merge`/`--force` for
   * merge/reset. It means: stash away any dirty working tree first (so the checkout itself always
   * runs clean), do the checkout, then pop the stash back on top of the new HEAD. If the pop
   * conflicts, git leaves the stash entry in place rather than dropping it, so nothing is lost
   * (convention §0.3) — the pop's own failure output becomes this operation's result, so the UI
   * shows the user there's a conflict to resolve, same as any other failed operation.
   */
  private async withStash(localChanges: LocalChangesAction | undefined, checkout: () => Promise<OperationResult>, signal?: AbortSignal): Promise<OperationResult> {
    if (localChanges !== "stash") {
      return checkout();
    }
    const status = await this.repository.getStatus();
    if (status.length === 0) {
      // Nothing to stash: same as "don't change" for a clean working tree.
      return checkout();
    }
    const stashResult = await this.operations.execute(commands.stashSave(), undefined, signal);
    if (stashResult.kind !== "succeeded") {
      return stashResult;
    }
    const checkoutResult = await checkout();
    if (checkoutResult.kind !== "succeeded") {
      return checkoutResult;
    }
    return this.operations.execute(commands.stashPop(), undefined, signal);
  }
}
