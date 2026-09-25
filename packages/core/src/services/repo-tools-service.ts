/**
 * `SubmoduleService`/`WorktreeService`/`SparseCheckoutService`/`ArchiveService`/`PatchService`/
 * `MaintenanceService` (architect §4.6): the remaining local repo-management operations —
 * submodules, worktrees, sparse checkout, format-patch/archive export, and gc/fsck.
 */
import { commands } from "../git/commands/index.js";
import type { OperationResult } from "../engines/git-repository.js";
import type { GitRepository } from "../engines/git-repository.js";
import type { Submodule, Worktree } from "../domain/models/submodule.js";
import type { OperationService } from "./operation-service.js";

export class SubmoduleService {
  private readonly repository: GitRepository;
  private readonly operations: OperationService;
  constructor(repository: GitRepository, operations: OperationService) {
    this.repository = repository;
    this.operations = operations;
  }
  list(): Promise<readonly Submodule[]> {
    return this.repository.getSubmodules();
  }
  add(remotePath: string, localPath: string, branch?: string, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.addSubmodule(remotePath, localPath, branch), undefined, signal);
  }
  /** `git submodule update --init --recursive`; `paths` empty = every submodule. */
  update(paths: readonly string[] = [], signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.submoduleUpdate(paths), undefined, signal);
  }
  sync(name?: string, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.submoduleSync(name), undefined, signal);
  }
}

export class WorktreeService {
  private readonly repository: GitRepository;
  private readonly operations: OperationService;
  constructor(repository: GitRepository, operations: OperationService) {
    this.repository = repository;
    this.operations = operations;
  }
  list(): Promise<readonly Worktree[]> {
    return this.repository.getWorktrees();
  }
  add(path: string, branch: string, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.worktreeAdd(path, branch), undefined, signal);
  }
  /** `force` is needed when the worktree has uncommitted changes (convention §11.4: caller confirms first). */
  remove(path: string, force = false, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.worktreeRemove(path, force), undefined, signal);
  }
  prune(signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.worktreePrune(), undefined, signal);
  }
}

export class SparseCheckoutService {
  private readonly operations: OperationService;
  constructor(operations: OperationService) {
    this.operations = operations;
  }
  init(cone = true, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.sparseCheckoutInit(cone), undefined, signal);
  }
  /** Replaces the whole pattern set (cone mode: directory prefixes). */
  set(patterns: readonly string[], signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.sparseCheckoutSet(patterns), undefined, signal);
  }
  disable(signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.sparseCheckoutDisable(), undefined, signal);
  }
  async list(signal?: AbortSignal): Promise<readonly string[]> {
    const result = await this.operations.execute(commands.sparseCheckoutList(), undefined, signal);
    if (result.kind !== "succeeded") {
      return [];
    }
    return result.stdout.split("\n").filter((line) => line.trim().length > 0);
  }
}

export class ArchiveService {
  private readonly operations: OperationService;
  constructor(operations: OperationService) {
    this.operations = operations;
  }
  /** `git archive` writes `outputFile` directly; no repoChanged (a read-shaped export, nothing in the repo changes). */
  create(revision: string, outputFile: string, format: "zip" | "tar" = "zip", subpath?: string, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.archive(revision, outputFile, format, subpath), undefined, signal);
  }
}

export class PatchService {
  private readonly operations: OperationService;
  constructor(operations: OperationService) {
    this.operations = operations;
  }
  /** `git format-patch -o <outputDir> <revisionRange>` — one `.patch` file per commit in the range. */
  formatPatch(revisionRange: string, outputDir: string, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.formatPatch(revisionRange, outputDir), undefined, signal);
  }
}

export class MaintenanceService {
  private readonly operations: OperationService;
  constructor(operations: OperationService) {
    this.operations = operations;
  }
  gc(aggressive = false, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.gc(aggressive), undefined, signal);
  }
  fsck(signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.fsck(), undefined, signal);
  }
}
