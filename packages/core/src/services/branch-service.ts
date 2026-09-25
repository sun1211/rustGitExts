/**
 * `BranchService` / `TagService` (architect §4.6): create/rename/delete branches and tags.
 * Delete-branch safety (refuse current/worktree-checked-out branch, unmerged needs force +
 * confirmation — convention §11.4) is enforced by the caller (desktop UI) reading `GitRef`/
 * `Worktree` state before calling `deleteBranches`; this service issues the command once decided.
 */
import { commands, type CreateTagOptions } from "../git/commands/index.js";
import type { OperationResult } from "../engines/git-repository.js";
import type { OperationService } from "./operation-service.js";

export class BranchService {
  private readonly operations: OperationService;

  constructor(operations: OperationService) {
    this.operations = operations;
  }

  createBranch(name: string, startPoint: string, checkout = false, signal?: AbortSignal, force = false): Promise<OperationResult> {
    return this.operations.execute(commands.createBranch(name, startPoint, checkout, force), undefined, signal);
  }

  renameBranch(name: string, newName: string, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.renameBranch(name, newName), undefined, signal);
  }

  deleteBranches(names: readonly string[], options: { readonly force?: boolean; readonly isRemote?: boolean } = {}, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.deleteBranches(names, options), undefined, signal);
  }
}

export class TagService {
  private readonly operations: OperationService;

  constructor(operations: OperationService) {
    this.operations = operations;
  }

  createTag(name: string, objectId: string, options: CreateTagOptions, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.createTag(name, objectId, options), undefined, signal);
  }

  deleteTags(names: readonly string[], signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.deleteTags(names), undefined, signal);
  }
}
