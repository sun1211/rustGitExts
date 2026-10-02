/**
 * `MergeService`/`RebaseService`/`CherryPickService`/`RevertService`/`ConflictService`
 * (architect §4.6): starting, continuing, and aborting the operations that can leave the
 * repository mid-merge with conflicts, plus listing/resolving those conflicts. Abort is always
 * available for any in-progress operation (convention §11.4 — the user can never get stuck).
 */
import { commands, type MergeOptions, type RebaseOptions } from "../git/commands/index.js";
import type { OperationResult } from "../engines/git-repository.js";
import type { GitRepository } from "../engines/git-repository.js";
import type { Conflict } from "../domain/models/conflict.js";
import { createConfigLookup, readToolConfig } from "../features/external-tools/index.js";
import type { OperationService } from "./operation-service.js";

export class MergeService {
  private readonly operations: OperationService;
  constructor(operations: OperationService) {
    this.operations = operations;
  }
  merge(branch: string, options: MergeOptions = {}, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.mergeBranch(branch, options), undefined, signal, { notifyOnFailure: true });
  }
  abort(signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.abortMerge(), undefined, signal);
  }
  /** Commits the merge once every conflict is resolved (Original: `git commit --no-edit` after a conflicted merge). */
  continue(signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.continueMerge(), undefined, signal);
  }
}

export class RebaseService {
  private readonly operations: OperationService;
  constructor(operations: OperationService) {
    this.operations = operations;
  }
  rebase(options: RebaseOptions, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.rebase(options), undefined, signal, { notifyOnFailure: true });
  }
  abort(signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.abortRebase(), undefined, signal);
  }
  continue(signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.continueRebase(), undefined, signal, { notifyOnFailure: true });
  }
  skip(signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.skipRebase(), undefined, signal, { notifyOnFailure: true });
  }
  /** Reopens the todo list in `$EDITOR` for an interactive rebase already in progress. */
  editTodo(signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.editTodoRebase(), undefined, signal);
  }
}

export class CherryPickService {
  private readonly operations: OperationService;
  constructor(operations: OperationService) {
    this.operations = operations;
  }
  cherryPick(objectId: string, options: { readonly commit?: boolean; readonly mainlineParent?: number; readonly addReference?: boolean } = {}, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.cherryPick(objectId, options), undefined, signal, { notifyOnFailure: true });
  }
  abort(signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.abortCherryPick(), undefined, signal);
  }
  /** A conflicted cherry-pick continues via a normal commit, same as a conflicted merge. */
  continue(signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.continueMerge(), undefined, signal);
  }
}

export class RevertService {
  private readonly operations: OperationService;
  constructor(operations: OperationService) {
    this.operations = operations;
  }
  revert(objectId: string, options: { readonly autoCommit?: boolean; readonly mainlineParent?: number } = {}, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.revert(objectId, options), undefined, signal, { notifyOnFailure: true });
  }
  abort(signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.abortRevert(), undefined, signal);
  }
  continue(signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.continueMerge(), undefined, signal);
  }
}

export class ApplyMailboxService {
  private readonly operations: OperationService;
  constructor(operations: OperationService) {
    this.operations = operations;
  }
  apply(patchFile: string, options: { readonly signOff?: boolean; readonly ignoreWhitespace?: boolean } = {}, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.applyMailboxPatch(patchFile, options), undefined, signal, { notifyOnFailure: true });
  }
  abort(signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.abortApplyMailbox(), undefined, signal);
  }
  continue(signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.continueApplyMailbox(), undefined, signal, { notifyOnFailure: true });
  }
  skip(signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.skipApplyMailbox(), undefined, signal, { notifyOnFailure: true });
  }
}

export class BisectService {
  private readonly operations: OperationService;
  constructor(operations: OperationService) {
    this.operations = operations;
  }
  start(signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.startBisect(), undefined, signal);
  }
  /** Marks `objectId` (default: HEAD) good; git checks out the next candidate to test. */
  markGood(objectId?: string, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.markBisectGood(objectId), undefined, signal, { notifyOnFailure: true });
  }
  markBad(objectId?: string, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.markBisectBad(objectId), undefined, signal, { notifyOnFailure: true });
  }
  skip(signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.skipBisect(), undefined, signal, { notifyOnFailure: true });
  }
  stop(signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.stopBisect(), undefined, signal);
  }
}

export type ConflictResolution = "ours" | "theirs" | "manual" | "delete";

export class ConflictService {
  private readonly repository: GitRepository;
  private readonly operations: OperationService;
  constructor(repository: GitRepository, operations: OperationService) {
    this.repository = repository;
    this.operations = operations;
  }
  list(): Promise<readonly Conflict[]> {
    return this.repository.getConflicts();
  }
  /** Opens the user's configured mergetool for `path` (or every conflict when omitted). */
  async startMergetool(path?: string, signal?: AbortSignal): Promise<OperationResult> {
    // git ignores the generic `mergetool.path`/`.cmd` the settings page edits; pass them as `-c` overrides
    const { overrides } = readToolConfig("mergetool", createConfigLookup(await this.repository.getConfigEntries()));
    return this.operations.execute(commands.mergetool(path, overrides), undefined, signal, { notifyOnFailure: true });
  }
  /**
   * Resolves one conflicted path. "ours"/"theirs" checks out that side's content into the
   * worktree then stages it; "manual" stages whatever the user already edited in the worktree;
   * "delete" removes the path entirely (the resolution for an add/delete conflict).
   */
  async resolve(path: string, resolution: ConflictResolution, signal?: AbortSignal): Promise<OperationResult> {
    if (resolution === "delete") {
      return this.operations.execute(commands.removeConflict(path), undefined, signal);
    }
    if (resolution === "ours" || resolution === "theirs") {
      const checkoutResult = await this.operations.execute(commands.checkoutFiles([path], resolution === "ours" ? "--ours" : "--theirs"), undefined, signal);
      if (checkoutResult.kind !== "succeeded") {
        return checkoutResult;
      }
    }
    return this.operations.execute(commands.resolveConflict(path), undefined, signal);
  }
}
