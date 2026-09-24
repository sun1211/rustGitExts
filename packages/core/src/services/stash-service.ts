/** `StashService` (architect §4.6): save/apply/pop/drop, plus a listing for the stash panel. */
import type { Stash } from "../domain/models/stash.js";
import { commands, type StashSaveOptions } from "../git/commands/index.js";
import { parseStashListOutput } from "../git/parsers/log.js";
import type { GitRepository, OperationResult } from "../engines/git-repository.js";
import type { OperationService } from "./operation-service.js";

export class StashService {
  private readonly repository: GitRepository;
  private readonly operations: OperationService;

  constructor(repository: GitRepository, operations: OperationService) {
    this.repository = repository;
    this.operations = operations;
  }

  async list(): Promise<readonly Stash[]> {
    // stash list is a read, but goes through execute() here rather than GitModule directly since
    // GitRepository is the only surface this service is allowed to call (convention §11.5).
    const result = await this.repository.execute(commands.stashList());
    return parseStashListOutput(result.stdout);
  }

  save(options: StashSaveOptions = {}, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.stashSave(options), undefined, signal);
  }
  apply(name?: string, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.stashApply(name), undefined, signal);
  }
  pop(name?: string, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.stashPop(name), undefined, signal);
  }
  drop(name?: string, signal?: AbortSignal): Promise<OperationResult> {
    return this.operations.execute(commands.stashDrop(name), undefined, signal);
  }
}
